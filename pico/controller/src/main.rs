//! The machine's end on a Raspberry Pi Pico 2 W, on one of its RISC-V cores, with no operating
//! system and no interrupts: one loop (docs/machine-dock.md, "The machine's end, with lights"). What
//! it does is `firmware/controller`'s.
//!
//! | the Pico's pin | what it is |
//! |---|---|
//! | GP4 | out to the board's receiver |
//! | GP5 | in from the board's sender |
//! | GP6 | CTS: low says "send", high "wait". It is pulled high, so with no wire on it nothing is sent |
//! | GP10 | the dock's one wire: low while it is closed, and pulled high once it is open |
//! | GP11 | what the lights share, on its way to ground through the stop button: low while the button is out, and pulled high once it is in |
//! | GP12 | the carriage's light, on while the pin is high |
//! | GP13 | the pump's light, the same |
//!
//! What a pin does with no program is what it does at reset: nothing, pulled low, so both lights
//! are off. The watchdog brings that about, and it runs off the chip's ring, while the program and
//! its time run off the crystal.

#![no_std]
#![no_main]

use embedded_hal::digital::{InputPin, OutputPin, PinState};
use rp235x_hal as hal;
use tentzhen_controller::slider::Lights;
use tentzhen_controller::{BAUD, COUNTS, CYCLES, Chip, Controller, Line};

use hal::Clock;
use hal::clocks::{ClockSource, ClocksManager};
use hal::fugit::RateExtU32;
use hal::gpio::Interrupt::EdgeHigh;
use hal::gpio::bank0::{Gpio10, Gpio11, Gpio12, Gpio13};
use hal::gpio::{
    FunctionSioInput, FunctionSioOutput, FunctionUart, Pin, PinId, PullDown, PullNone, PullUp,
};
use hal::pac;
use hal::pll::{common_configs::PLL_SYS_150MHZ, setup_pll_blocking};
use hal::rosc::RingOscillator;
use hal::uart::{DataBits, StopBits, UartConfig, UartDevice, UartPeripheral, ValidUartPinout};
use hal::xosc::setup_xosc_blocking;

/// What the boot ROM reads to know that this is a program, and for which cores.
#[unsafe(link_section = ".start_block")]
#[used]
static IMAGE: hal::block::ImageDef = hal::block::ImageDef::secure_exe();

/// The board's crystal, in hertz.
const CRYSTAL: u32 = 12_000_000;
/// The processor's cycles in a microsecond, which is what its time is counted in.
const CYCLES_A_MICROSECOND: u64 = 150;
/// What the ring is made for, in hertz, with its divider at 8. Nothing goes by it.
const RING: u32 = 11_000_000;

/// The watchdog, which is not set any more, turns the lights off.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

struct Uart<D: UartDevice, P: ValidUartPinout<D>>(UartPeripheral<hal::uart::Enabled, D, P>);

impl<D: UartDevice, P: ValidUartPinout<D>> Line for Uart<D, P> {
    fn take(&mut self, into: &mut [u8]) -> usize {
        match self.0.read_raw(into) {
            Ok(count) => count,
            Err(nb::Error::WouldBlock) => 0,
            // A frame with a byte missing is no message, so nothing is said of it here.
            Err(nb::Error::Other(error)) => error.discarded.len(),
        }
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        match self.0.write_raw(bytes) {
            Ok(left) => bytes.len() - left.len(),
            Err(_) => 0,
        }
    }
}

/// A pin that is low while its wire goes to ground, and pulled high when it does not.
struct Closed<I: PinId>(Pin<I, FunctionSioInput, PullUp>);

impl<I: PinId> Closed<I> {
    fn new(pin: Pin<I, FunctionSioInput, PullUp>) -> Self {
        // The chip keeps each rise until it is cleared. No interrupt comes of it: the core's own
        // are never turned on.
        pin.set_interrupt_enabled(EdgeHigh, true);
        Self(pin)
    }

    /// Whether it is open, or was since this was last asked. The rise is cleared before the pin is
    /// read, so one that comes between the two is seen by either this look or the next.
    fn open(&mut self) -> bool {
        let rose = self.0.interrupt_status(EdgeHigh);
        if rose {
            self.0.clear_interrupt(EdgeHigh);
        }
        rose || self.0.is_high().unwrap_or(true)
    }
}

type Light<I> = Pin<I, FunctionSioOutput, PullDown>;

struct Pico {
    timer: pac::TIMER1,
    watchdog: pac::WATCHDOG,
    plug: Closed<Gpio10>,
    button: Closed<Gpio11>,
    carriage: Light<Gpio12>,
    pump: Light<Gpio13>,
}

impl Pico {
    /// Starts the watchdog. No debugger pauses it.
    fn watched(&mut self) {
        self.set();
        self.watchdog.ctrl().write(|w| {
            w.pause_dbg0().clear_bit();
            w.pause_dbg1().clear_bit();
            w.pause_jtag().clear_bit();
            w.enable().set_bit()
        });
    }
}

impl Chip for Pico {
    fn now(&self) -> u64 {
        let mut high = self.timer.timerawh().read().bits();
        loop {
            let low = self.timer.timerawl().read().bits();
            let again = self.timer.timerawh().read().bits();
            if again == high {
                return (u64::from(high) << 32 | u64::from(low)) / CYCLES_A_MICROSECOND;
            }
            high = again;
        }
    }

    fn counted(&self) -> u32 {
        COUNTS.saturating_sub(self.watchdog.ctrl().read().time().bits())
    }

    fn set(&mut self) {
        // SAFETY: the field takes any 24 bits, and `COUNTS` is fewer.
        self.watchdog
            .load()
            .write(|w| unsafe { w.load().bits(COUNTS) });
    }

    fn button(&mut self) -> bool {
        self.button.open()
    }

    fn open(&mut self) -> bool {
        self.plug.open()
    }

    fn light(&mut self, lights: Lights) {
        let _ = self.carriage.set_state(PinState::from(lights.carriage));
        let _ = self.pump.set_state(PinState::from(lights.pump));
    }
}

#[hal::entry]
fn main() -> ! {
    let mut chip = pac::Peripherals::take().unwrap();
    let sio = hal::Sio::new(chip.SIO);
    let pins = hal::gpio::Pins::new(
        chip.IO_BANK0,
        chip.PADS_BANK0,
        sio.gpio_bank0,
        &mut chip.RESETS,
    );
    // Before anything else: this pin feeds both switches of the radio's chip, the Wi-Fi's and the
    // Bluetooth's, and low is off. Nothing below drives it.
    let _radio = pins.gpio23.into_push_pull_output_in_state(PinState::Low);

    // The program and its line run off the crystal, by way of a PLL.
    let mut clocks = ClocksManager::new(chip.CLOCKS);
    let crystal = setup_xosc_blocking(chip.XOSC, CRYSTAL.Hz()).ok().unwrap();
    let pll = setup_pll_blocking(
        chip.PLL_SYS,
        crystal.operating_frequency(),
        PLL_SYS_150MHZ,
        &mut clocks,
        &mut chip.RESETS,
    );
    let pll = pll.ok().unwrap();
    let system = clocks.system_clock.configure_clock(&pll, pll.get_freq());
    system.ok().unwrap();
    let speed = clocks.system_clock.freq();
    let peripheral = clocks
        .peripheral_clock
        .configure_clock(&clocks.system_clock, speed);
    peripheral.ok().unwrap();

    // The ring, by way of the reference clock, runs the watchdog's ticks. Its divider is put at 8,
    // which is what its range is given for: a later chip's boot ROM leaves it at 2.
    // SAFETY: 0xaa00 and a divider from 1 to 255 is what the register takes.
    chip.ROSC
        .div()
        .write(|w| unsafe { w.div().bits(0xaa00 + 8) });
    let ring = RingOscillator::new(chip.ROSC).initialize_with_freq(RING.Hz());
    let reference = clocks.reference_clock.configure_clock(&ring, RING.Hz());
    reference.ok().unwrap();
    let tick = chip.TICKS.tickwatchdog();
    tick.ctrl().write(|w| w.enable().clear_bit());
    // SAFETY: the field takes any nine bits, and `CYCLES` is fewer.
    tick.cycles()
        .write(|w| unsafe { w.proc0_cycles().bits(CYCLES) });
    tick.ctrl().write(|w| w.enable().set_bit());
    // When the watchdog runs out everything is to be reset but the two clocks themselves.
    // SAFETY: every bit of the register is one part's.
    chip.PSM.wdsel().write(|w| unsafe {
        w.bits(0x01ff_ffff);
        w.rosc().clear_bit();
        w.xosc().clear_bit()
    });

    // The time counts the processor's own cycles.
    chip.RESETS.reset().modify(|_, w| w.timer1().clear_bit());
    while chip.RESETS.reset_done().read().timer1().bit_is_clear() {}
    chip.TIMER1.source().write(|w| w.clk_sys().clk_sys());

    let tx: Pin<_, FunctionUart, PullNone> = pins.gpio4.reconfigure();
    let rx: Pin<_, FunctionUart, PullUp> = pins.gpio5.reconfigure();
    let cts: Pin<_, FunctionUart, PullUp> = pins.gpio6.reconfigure();
    let wires = hal::uart::Pins::default().tx(tx).rx(rx).cts(cts);
    let format = UartConfig::new(BAUD.Hz(), DataBits::Eight, None, StopBits::One);
    let uart = UartPeripheral::new(chip.UART1, wires, &mut chip.RESETS)
        .enable(format, clocks.peripheral_clock.freq());
    let mut line = Uart(uart.ok().unwrap());

    // A new number each time, which the boot ROM drew.
    let number = hal::rom_data::sys_info_api::boot_random();
    let number = number.ok().flatten().unwrap().0 as u32;

    let mut pico = Pico {
        timer: chip.TIMER1,
        watchdog: chip.WATCHDOG,
        plug: Closed::new(pins.gpio10.reconfigure()),
        button: Closed::new(pins.gpio11.reconfigure()),
        carriage: pins.gpio12.into_push_pull_output_in_state(PinState::Low),
        pump: pins.gpio13.into_push_pull_output_in_state(PinState::Low),
    };
    pico.watched();
    let mut controller = Controller::new(number, pico.now());
    loop {
        controller.turn(&mut line, &mut pico);
    }
}
