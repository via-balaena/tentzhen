//! The machine's end on a Raspberry Pi Pico 2 W: the chip as `firmware/controller` has it, and how
//! it is set up (docs/machine-dock.md, "The machine's end, with lights"). The controller's program
//! (`main.rs`) runs on this, and so does the trial of it (`pico/controller-trial`).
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

use embedded_hal::digital::{InputPin, OutputPin, PinState};
use rp235x_hal as hal;
use tentzhen_controller::slider::Lights;
use tentzhen_controller::{BAUD, COUNTS, CYCLES, Chip, Line};

use hal::Clock;
use hal::clocks::{ClockSource, ClocksManager};
use hal::fugit::RateExtU32;
use hal::gpio::Interrupt::EdgeHigh;
use hal::gpio::bank0::{Gpio4, Gpio5, Gpio6, Gpio10, Gpio11, Gpio12, Gpio13, Gpio23};
use hal::gpio::{
    FunctionNull, FunctionSioInput, FunctionSioOutput, FunctionUart, Pin, PinId, PullDown,
    PullNone, PullUp,
};
use hal::pac;
use hal::pll::{common_configs::PLL_SYS_150MHZ, setup_pll_blocking};
use hal::rosc::RingOscillator;
use hal::uart::{DataBits, StopBits, UartConfig, UartDevice, UartPeripheral, ValidUartPinout};
use hal::xosc::setup_xosc_blocking;

/// The board's crystal, in hertz.
pub const CRYSTAL: u32 = 12_000_000;
/// The processor's cycles in a microsecond, which is what its time is counted in.
const CYCLES_A_MICROSECOND: u64 = 150;
/// What the ring is made for, in hertz, with its divider at 8. Nothing goes by it.
const RING: u32 = 11_000_000;

/// The line to the board.
pub struct Uart<D: UartDevice, P: ValidUartPinout<D>>(UartPeripheral<hal::uart::Enabled, D, P>);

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
pub struct Closed<I: PinId>(pub Pin<I, FunctionSioInput, PullUp>);

impl<I: PinId> Closed<I> {
    fn new(pin: Pin<I, FunctionSioInput, PullUp>) -> Self {
        // The chip keeps each rise until it is cleared. No interrupt comes of it: the core's own
        // are never turned on.
        pin.set_interrupt_enabled(EdgeHigh, true);
        Self(pin)
    }

    /// Whether it is open, or was since this was last asked. The rise is cleared before the pin is
    /// read, so one that comes between the two is seen by either this look or the next.
    pub fn open(&mut self) -> bool {
        let rose = self.0.interrupt_status(EdgeHigh);
        if rose {
            self.0.clear_interrupt(EdgeHigh);
        }
        rose || self.0.is_high().unwrap_or(true)
    }
}

type Light<I> = Pin<I, FunctionSioOutput, PullDown>;

/// The chip. The trial stops its clocks, which nothing here does.
pub struct Pico {
    pub timer: pac::TIMER1,
    pub watchdog: pac::WATCHDOG,
    pub crystal: pac::XOSC,
    pub ring: pac::ROSC,
    pub plug: Closed<Gpio10>,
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

    /// What the lights' two pins read, whatever drives them.
    pub fn lit(&self) -> Lights {
        Lights {
            carriage: self.carriage.as_input().is_high().unwrap_or(true),
            pump: self.pump.as_input().is_high().unwrap_or(true),
        }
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

    fn count(&mut self, micros: u16) {
        let cycles = micros.saturating_mul((CRYSTAL / 1_000_000) as u16);
        // SAFETY: the field takes any 16 bits.
        self.crystal
            .count()
            .write(|w| unsafe { w.count().bits(cycles) });
    }

    fn counts(&self) -> bool {
        self.crystal.count().read().count().bits() != 0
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

type Unused<I> = Pin<I, FunctionNull, PullDown>;

/// The pins that have a wire, as a reset leaves them, and the radio's, which is held low.
pub struct Wires {
    tx: Unused<Gpio4>,
    rx: Unused<Gpio5>,
    cts: Unused<Gpio6>,
    plug: Unused<Gpio10>,
    button: Unused<Gpio11>,
    carriage: Unused<Gpio12>,
    pump: Unused<Gpio13>,
    radio: Pin<Gpio23, FunctionSioOutput, PullDown>,
}

/// To be called before anything else.
pub fn wires(
    io: pac::IO_BANK0,
    pads: pac::PADS_BANK0,
    sio: pac::SIO,
    resets: &mut pac::RESETS,
) -> Wires {
    let pins = hal::gpio::Pins::new(io, pads, hal::Sio::new(sio).gpio_bank0, resets);
    // Before anything else: this pin feeds both switches of the radio's chip, the Wi-Fi's and the
    // Bluetooth's, and low is off. Nothing below drives it.
    let radio = pins.gpio23.into_push_pull_output_in_state(PinState::Low);
    Wires {
        tx: pins.gpio4,
        rx: pins.gpio5,
        cts: pins.gpio6,
        plug: pins.gpio10,
        button: pins.gpio11,
        carriage: pins.gpio12,
        pump: pins.gpio13,
        radio,
    }
}

/// The line's three pins, for the chip's serial port.
fn joined(
    tx: Unused<Gpio4>,
    rx: Unused<Gpio5>,
    cts: Unused<Gpio6>,
) -> impl ValidUartPinout<pac::UART1> {
    let tx: Pin<_, FunctionUart, PullNone> = tx.reconfigure();
    let rx: Pin<_, FunctionUart, PullUp> = rx.reconfigure();
    let cts: Pin<_, FunctionUart, PullUp> = cts.reconfigure();
    hal::uart::Pins::default().tx(tx).rx(rx).cts(cts)
}

/// What is left of the pins while no controller has them, besides the line's. The lights' two are
/// as a reset leaves them, and drive nothing.
pub struct Idle {
    pub plug: Closed<Gpio10>,
    pub button: Closed<Gpio11>,
    radio: Pin<Gpio23, FunctionSioOutput, PullDown>,
}

impl Wires {
    /// The pins with no controller: the line's three for the serial port, and the rest. The radio's
    /// is held low as before, and can only be read.
    pub fn idle(self) -> (impl ValidUartPinout<pac::UART1>, Idle) {
        let idle = Idle {
            plug: Closed::new(self.plug.reconfigure()),
            button: Closed::new(self.button.reconfigure()),
            radio: self.radio,
        };
        (joined(self.tx, self.rx, self.cts), idle)
    }
}

impl Idle {
    /// Whether the pin that switches the radio on is low, read just now.
    pub fn radio_off(&mut self) -> bool {
        self.radio.as_input().is_low().unwrap_or(false)
    }
}

/// When the watchdog runs out everything is to be reset but the two clocks themselves.
pub fn resets_all(psm: &pac::PSM) {
    // SAFETY: every bit of the register is one part's.
    psm.wdsel().write(|w| unsafe {
        w.bits(0x01ff_ffff);
        w.rosc().clear_bit();
        w.xosc().clear_bit()
    });
}

/// The parts of the chip that a controller needs besides its pins.
pub struct Parts {
    pub clocks: pac::CLOCKS,
    pub crystal: pac::XOSC,
    pub ring: pac::ROSC,
    pub pll: pac::PLL_SYS,
    pub ticks: pac::TICKS,
    pub psm: pac::PSM,
    pub timer: pac::TIMER1,
    pub uart: pac::UART1,
    pub watchdog: pac::WATCHDOG,
    pub resets: pac::RESETS,
}

/// Sets the chip up and starts the watchdog: the chip, and its line to the board.
pub fn start(wires: Wires, mut parts: Parts) -> (Pico, impl Line) {
    // The program and its line run off the crystal, by way of a PLL.
    let mut clocks = ClocksManager::new(parts.clocks);
    let crystal = setup_xosc_blocking(parts.crystal, CRYSTAL.Hz())
        .ok()
        .unwrap();
    let pll = setup_pll_blocking(
        parts.pll,
        crystal.operating_frequency(),
        PLL_SYS_150MHZ,
        &mut clocks,
        &mut parts.resets,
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
    parts
        .ring
        .div()
        .write(|w| unsafe { w.div().bits(0xaa00 + 8) });
    let ring = RingOscillator::new(parts.ring).initialize_with_freq(RING.Hz());
    let reference = clocks.reference_clock.configure_clock(&ring, RING.Hz());
    reference.ok().unwrap();
    let tick = parts.ticks.tickwatchdog();
    tick.ctrl().write(|w| w.enable().clear_bit());
    // SAFETY: the field takes any nine bits, and `CYCLES` is fewer.
    tick.cycles()
        .write(|w| unsafe { w.proc0_cycles().bits(CYCLES) });
    tick.ctrl().write(|w| w.enable().set_bit());
    resets_all(&parts.psm);

    // The time counts the processor's own cycles.
    parts.resets.reset().modify(|_, w| w.timer1().clear_bit());
    while parts.resets.reset_done().read().timer1().bit_is_clear() {}
    parts.timer.source().write(|w| w.clk_sys().clk_sys());

    let joined = joined(wires.tx, wires.rx, wires.cts);
    let format = UartConfig::new(BAUD.Hz(), DataBits::Eight, None, StopBits::One);
    let uart = UartPeripheral::new(parts.uart, joined, &mut parts.resets)
        .enable(format, clocks.peripheral_clock.freq());

    let mut pico = Pico {
        timer: parts.timer,
        watchdog: parts.watchdog,
        crystal: crystal.free(),
        ring: ring.free(),
        plug: Closed::new(wires.plug.reconfigure()),
        button: Closed::new(wires.button.reconfigure()),
        carriage: wires.carriage.into_push_pull_output_in_state(PinState::Low),
        pump: wires.pump.into_push_pull_output_in_state(PinState::Low),
    };
    pico.watched();
    (pico, Uart(uart.ok().unwrap()))
}

/// A new number each time, which the boot ROM drew at this start.
pub fn number() -> u32 {
    let number = hal::rom_data::sys_info_api::boot_random();
    number.ok().flatten().unwrap().0 as u32
}
