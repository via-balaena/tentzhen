//! The trial of the machine's end on its own chip (docs/machine-dock.md, "The trial of the Pico
//! alone"). What it does is `firmware/controller-trial`'s, and the controller and its chip are the
//! ones `pico/controller` has. After each failure the chip starts this again from its memory, and
//! never what is in its flash: the watchdog's registers say so to the boot ROM (RP2350 datasheet,
//! 5.2.4 and 5.2.5). The last start sets nothing going but the USB, and tells a computer what was
//! found, again for each byte that the computer sends.

#![no_std]
#![no_main]

use controller::{CRYSTAL, Parts, Pico, Wires, number, resets_all, start, wires};
use rp235x_hal as hal;
use tentzhen_controller::slider::Lights;
use tentzhen_controller::{Chip, Controller};
use tentzhen_controller_trial::{Bench, Fails, First, Kept, Next, Page, Trial, WORDS, Watch};

use hal::gpio::InputOverride;
use hal::pac;
use hal::powman::{AotClockSource, FractionalFrequency, Powman};
use usb_device::{bus::UsbBusAllocator, prelude::*};
use usbd_serial::{SerialPort, USB_CLASS_CDC};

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
    let trial = Trial::wakes(kept, ours, first, number());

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
        let now = || time.get_counter_low();
        tell(kept, wires, now, &UsbBusAllocator::new(bus));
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

/// Tells what was found for each byte that comes, for as long as there is power. A trial that waits
/// for its wires tells how they are now, and this ends once both have been good for long enough: it
/// is to begin anew then.
fn tell(kept: &Kept, wires: Wires, now: impl Fn() -> u32, bus: &UsbBusAllocator<hal::usb::UsbBus>) {
    let mut found = kept.found();
    let (mut plug, mut button) = wires.sensed();
    let mut watch = Watch::default();
    let mut page = Page::of(found);
    let mut serial = SerialPort::new(bus);
    let names = StringDescriptors::default()
        .manufacturer("tentzhen.com")
        .product("Tentzhen controller trial");
    // The number is one of those V-USB lets any device of this kind use, as the line adapter's is
    // (`firmware/line-adapter`'s `ports`), and it is told apart by its names.
    let mut device = UsbDeviceBuilder::new(bus, UsbVidPid(0x16c0, 0x05e1))
        .strings(&[names])
        .unwrap()
        .device_class(USB_CLASS_CDC)
        .build();
    // Nothing is told before it is asked for.
    let mut gone = page.bytes().len();
    loop {
        device.poll(&mut [&mut serial]);
        if kept.waits() {
            (found.saw.open, found.saw.button) = (plug.open(), button.open());
            if watch.good(now(), found.saw.open || found.saw.button) {
                kept.again();
                return;
            }
        }
        let mut asked = [0; 16];
        if serial.read(&mut asked).is_ok_and(|count| count > 0) {
            page = Page::of(found);
            gone = 0;
        }
        let left = page.bytes().get(gone..).unwrap_or(&[]);
        if !left.is_empty()
            && let Ok(more) = serial.write(left)
        {
            gone += more;
        }
    }
}
