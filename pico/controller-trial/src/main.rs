//! The trial of the machine's end on its own chip (docs/machine-dock.md, "The trial of the Pico
//! alone"). What it does is `firmware/controller-trial`'s, and the controller and its chip are the
//! ones `pico/controller` has. After each failure the chip starts this again from its memory, and
//! never what is in its flash: the watchdog's registers say so to the boot ROM (RP2350 datasheet,
//! 5.2.4 and 5.2.5). Between two runs it is the line adapter, with a second port that also tells
//! what was found and begins the run with the board's brain, or the trial in which it only looks on
//! while something fails at the board's end (`firmware/controller-trial`'s `theirs`).

#![no_std]
#![no_main]

use controller::{CRYSTAL, Idle, Parts, Pico, number, resets_all, start, wires};
use rp235x_hal as hal;
use tentzhen_controller::slider::Lights;
use tentzhen_controller::{BAUD, Chip, Controller};
use tentzhen_controller_trial::{Bench, Between, Fails, First, Going, Kept, Leaves, Next, WORDS};
use tentzhen_line_adapter::{self as adapter, Fault, ports::Ports};

use hal::Clock;
use hal::fugit::RateExtU32;
use hal::gpio::InputOverride;
use hal::pac;
use hal::powman::{AotClockSource, FractionalFrequency, Powman};
use hal::timer::CopyableTimer0;
use hal::uart::{
    DataBits, Enabled, ReadErrorType, StopBits, UartConfig, UartPeripheral, ValidUartPinout,
};
use usb_device::bus::UsbBusAllocator;

/// What the boot ROM reads to know that this is a program, and for which cores.
#[unsafe(link_section = ".start_block")]
#[used]
static IMAGE: hal::block::ImageDef = hal::block::ImageDef::secure_exe();

/// The watchdog, if it is on, starts the chip again, and the trial says that it shouldn't have.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

/// The chip's ninth piece of memory, 4 kB that the linker's script gives to nothing.
const KEPT: *const Kept = 0x2008_0000 as *const Kept;
const _: () = assert!(4 * WORDS <= 4_096 && align_of::<Kept>() == 4);

/// Where the program lies, and how much of the memory after that the boot ROM is to look through
/// for it: what the linker's script calls its flash.
const PROGRAM: [u32; 2] = [0x2000_0000, 0x1_0000];
/// "Start the image in memory", as the boot ROM reads it: what makes the four words one of its
/// own, that with the entry folded in, which kind of start, and the entry, which is no address.
const AGAIN: u32 = 0xb007_c0d3;
const IN_MEMORY: [u32; 4] = [AGAIN, AGAIN ^ AGAIN.wrapping_neg(), 3, AGAIN];
/// The carriage's light and the pump's, as `controller` has them.
const LIGHTS: [usize; 2] = [12, 13];
/// What this trial leaves in a register that every start but its own clears.
const OURS: u32 = 0x7e57_ab1e;
/// What the trial leaves out on a real chip: the crystal's. Held with its crystal stopped, a Pico
/// told nothing more (`lab/records/2027-01-01-pico2w-controller-trial-silent.toml`).
const LEAVES: Leaves = Leaves::one(Fails::Crystal);

/// How fast the third clock's counter goes, as the chip is told: each two of the 32.768 the clock
/// is made for count as a millisecond, so a count is about 61 microseconds, and the crystal says
/// how many.
const THIRD: FractionalFrequency = FractionalFrequency::from_hz(2_000);

/// The chip, with its third clock.
struct Tried {
    pico: Pico,
    third: Powman,
}

impl Chip for Tried {
    fn now(&self) -> u64 {
        self.pico.now()
    }

    fn count(&mut self, micros: u16) {
        self.pico.count(micros);
    }

    fn counts(&self) -> bool {
        self.pico.counts()
    }

    fn counted(&self) -> u32 {
        self.pico.counted()
    }

    fn set(&mut self) {
        self.pico.set();
    }

    fn button(&mut self) -> bool {
        self.pico.button()
    }

    fn open(&mut self) -> bool {
        self.pico.open()
    }

    fn light(&mut self, lights: Lights) {
        self.pico.light(lights);
    }
}

impl Bench for Tried {
    fn third(&self) -> u32 {
        self.third.aot_get_time() as u32
    }

    fn lit(&self) -> Lights {
        self.pico.lit()
    }

    fn fails(&mut self, what: Fails) {
        let pico = &mut self.pico;
        match what {
            // The trial does these itself.
            Fails::Nothing | Fails::Hung | Fails::Silent => {}
            Fails::Unwatched | Fails::Watchdog => {
                pico.watchdog.ctrl().modify(|_, w| w.enable().clear_bit());
            }
            Fails::Still => {
                pico.timer.pause().write(|w| w.pause().set_bit());
            }
            Fails::Plug => pico.plug.0.set_input_override(InputOverride::AlwaysHigh),
            Fails::Crystal => {
                pico.crystal.ctrl().modify(|_, w| w.enable().disable());
            }
            Fails::Ring => {
                pico.ring.ctrl().modify(|_, w| w.enable().disable());
            }
        }
    }

    fn mend(&mut self) {
        self.pico.ring.ctrl().modify(|_, w| w.enable().enable());
        while self.pico.ring.status().read().stable().bit_is_clear() {}
    }
}

/// What the lights' two pins are at as this start found them. It is to come before anything takes
/// the pins: the chip's library resets them all then, so a light that the watchdog had left on
/// would be off by its hand. This drives nothing.
fn left(sio: &pac::SIO, pads: &pac::PADS_BANK0, resets: &mut pac::RESETS) -> Lights {
    // A part that is held in reset comes up as a reset leaves it. One that isn't stays as it is.
    resets.reset().modify(|_, w| {
        w.io_bank0().clear_bit();
        w.pads_bank0().clear_bit()
    });
    while {
        let done = resets.reset_done().read();
        done.io_bank0().bit_is_clear() || done.pads_bank0().bit_is_clear()
    } {}
    let [carriage, pump] = LIGHTS.map(|pin| {
        // A reset leaves a pin that can't be read. The datasheet has the pad follow this at once
        // but at a first power-up (9.7), when nothing has driven it.
        pads.gpio(pin).modify(|_, w| w.ie().set_bit());
        hal::arch::delay(100);
        sio.gpio_in().read().bits() & 1 << pin != 0
    });
    Lights { carriage, pump }
}

#[hal::entry]
fn main() -> ! {
    let mut chip = pac::Peripherals::take().unwrap();
    let lit = left(&chip.SIO, &chip.PADS_BANK0, &mut chip.RESETS);
    let wires = wires(chip.IO_BANK0, chip.PADS_BANK0, chip.SIO, &mut chip.RESETS);
    let mut third = Powman::new(chip.POWMAN, None);
    let ours = chip.WATCHDOG.scratch0().read().bits() == OURS;
    if !ours {
        let set = third.aot_set_clock(AotClockSource::Lposc(THIRD));
        set.ok().unwrap();
        third.aot_start();
    }
    // By now they were off, if they were.
    let at = third.aot_get_time() as u32;
    let first = First { at, lit };
    // SAFETY: nothing else has this piece of the chip's memory, it is as long and as aligned as
    // the constants above say, and whatever is in it is as good a word as any.
    let kept = unsafe { &*KEPT };
    let trial = Going::wakes(kept, ours, first, number(), LEAVES);

    let words = [
        chip.WATCHDOG.scratch2().as_ptr(),
        chip.WATCHDOG.scratch3().as_ptr(),
        chip.WATCHDOG.scratch4().as_ptr(),
        chip.WATCHDOG.scratch5().as_ptr(),
        chip.WATCHDOG.scratch6().as_ptr(),
        chip.WATCHDOG.scratch7().as_ptr(),
        chip.WATCHDOG.scratch0().as_ptr(),
    ];
    let [from, long] = PROGRAM;
    let [magic, folded, kind, entry] = IN_MEMORY;
    for (word, is) in words
        .into_iter()
        .zip([from, long, magic, folded, kind, entry, OURS])
    {
        // SAFETY: each is a register of the watchdog's that keeps any word, and does nothing else.
        unsafe { word.write_volatile(is) };
    }

    let Some(mut trial) = trial else {
        let clocks = hal::clocks::init_clocks_and_plls(
            CRYSTAL,
            chip.XOSC,
            chip.CLOCKS,
            chip.PLL_SYS,
            chip.PLL_USB,
            &mut chip.RESETS,
            &mut hal::Watchdog::new(chip.WATCHDOG),
        );
        let clocks = clocks.ok().unwrap();
        let time = hal::Timer::new_timer0(chip.TIMER0, &mut chip.RESETS, &clocks);
        let bus = hal::usb::UsbBus::new(
            chip.USB,
            chip.USB_DPRAM,
            clocks.usb_clock,
            true,
            &mut chip.RESETS,
        );
        let (pins, idle) = wires.idle();
        let format = UartConfig::new(BAUD.Hz(), DataBits::Eight, None, StopBits::One);
        let uart = UartPeripheral::new(chip.UART1, pins, &mut chip.RESETS)
            .enable(format, clocks.peripheral_clock.freq());
        let line = Uart(uart.ok().unwrap());
        between(kept, line, Rest { time, idle }, &UsbBusAllocator::new(bus));
        resets_all(&chip.PSM);
        // SAFETY: what had it, for the clocks' setup, is gone.
        let watchdog = unsafe { pac::WATCHDOG::steal() };
        loop {
            watchdog.ctrl().modify(|_, w| w.trigger().set_bit());
        }
    };

    let parts = Parts {
        clocks: chip.CLOCKS,
        crystal: chip.XOSC,
        ring: chip.ROSC,
        pll: chip.PLL_SYS,
        ticks: chip.TICKS,
        psm: chip.PSM,
        timer: chip.TIMER1,
        uart: chip.UART1,
        watchdog: chip.WATCHDOG,
        resets: chip.RESETS,
    };
    let (pico, mut line) = start(wires, parts);
    let mut tried = Tried { pico, third };
    let mut controller = Controller::new(number(), &mut tried);
    while trial.turn(&mut controller, &mut line, &mut tried) == Next::Goes {}
    let watchdog = &tried.pico.watchdog;
    loop {
        watchdog.ctrl().modify(|_, w| w.trigger().set_bit());
    }
}

/// The line, as the adapter has it. A copy of `pico/line-adapter`'s, which is left as it was when
/// it was tried on the board.
struct Uart<P: ValidUartPinout<pac::UART1>>(UartPeripheral<Enabled, pac::UART1, P>);

impl<P: ValidUartPinout<pac::UART1>> adapter::Line for Uart<P> {
    fn take(&mut self, into: &mut [u8]) -> (usize, Option<Fault>) {
        match self.0.read_raw(into) {
            Ok(count) => (count, None),
            Err(nb::Error::WouldBlock) => (0, None),
            Err(nb::Error::Other(e)) => {
                let fault = match e.err_type {
                    ReadErrorType::Overrun => Fault::Lost,
                    _ => Fault::Damaged,
                };
                (e.discarded.len(), Some(fault))
            }
        }
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        match self.0.write_raw(bytes) {
            Ok(left) => bytes.len() - left.len(),
            Err(_) => 0,
        }
    }

    fn low(&mut self, low: bool) {
        match low {
            true => self.0.lowlevel_break_start(),
            false => self.0.lowlevel_break_stop(),
        }
    }
}

/// The rest of the chip, as the adapter has it. It has no wires of its own, and drives none.
struct Rest {
    time: hal::Timer<CopyableTimer0>,
    idle: Idle,
}

impl adapter::Chip for Rest {
    fn now(&self) -> u32 {
        self.time.get_counter_low()
    }

    fn radio_off(&mut self) -> bool {
        self.idle.radio_off()
    }

    fn own(&mut self, _: bool) {}

    fn wait(&mut self, _: bool) {}
}

/// Is the adapter, tells what was found, and begins the next run, for as long as there is power
/// ([`Between`]). It ends when the chip is to start again for one.
fn between(
    kept: &Kept,
    mut line: impl adapter::Line,
    mut rest: Rest,
    bus: &UsbBusAllocator<hal::usb::UsbBus>,
) {
    let mut ports = Ports::named(bus, "Tentzhen controller trial").ok().unwrap();
    let mut between = Between::new(kept);
    loop {
        ports.poll();
        let off = [rest.idle.plug.open(), rest.idle.button.open()];
        let Ports {
            line: port, words, ..
        } = &mut ports;
        if between.turn(kept, &mut line, port, words, &mut rest, off) == Next::Again {
            return;
        }
    }
}
