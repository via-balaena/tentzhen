//! The line adapter on a Raspberry Pi Pico 2 W, on one of its RISC-V cores, with no operating
//! system and no interrupts: one loop (docs/machine-dock.md, "A Pico 2 W as the adapter"). What it
//! does with the bytes is `firmware/line-adapter`'s.
//!
//! | the Pico's pin | what it is |
//! |---|---|
//! | GP4 | out to the board's receiver |
//! | GP5 | in from the board's sender |
//! | GP6 | CTS: low says "send", high "wait". It is pulled high, so with no wire on it nothing is sent |
//! | GP7 | for a test with no board: joined to GP6, it says "send" or "wait". Otherwise it drives nothing |
//!
//! The computer finds two serial ports. The first is the line, and the second takes the letters of
//! `Word` there.

#![no_std]
#![no_main]

use embedded_hal::digital::{InputPin, OutputPin, PinState};
use rp235x_hal as hal;
use tentzhen_line_adapter::{Adapter, BAUD, Chip, Fault, Line, ports::Ports};

use hal::Clock;
use hal::fugit::RateExtU32;
use hal::gpio::bank0::{Gpio7, Gpio23};
use hal::gpio::{
    FunctionSioInput, FunctionSioOutput, FunctionUart, Pin, PullDown, PullNone, PullUp,
};
use hal::uart::{DataBits, StopBits, UartConfig, UartDevice, UartPeripheral, ValidUartPinout};
use usb_device::bus::UsbBusAllocator;

/// What the boot ROM reads to know that this is a program, and for which cores.
#[unsafe(link_section = ".start_block")]
#[used]
static IMAGE: hal::block::ImageDef = hal::block::ImageDef::secure_exe();

/// The board's crystal, in hertz.
const CRYSTAL: u32 = 12_000_000;

/// Nothing is said and nothing is sent any more. The pins stay as they are, the radio's among them.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

struct Uart<D: UartDevice, P: ValidUartPinout<D>>(UartPeripheral<hal::uart::Enabled, D, P>);

impl<D: UartDevice, P: ValidUartPinout<D>> Line for Uart<D, P> {
    fn take(&mut self, into: &mut [u8]) -> (usize, Option<Fault>) {
        use hal::uart::ReadErrorType;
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

/// GP7. It has no pull of its own, which would work against GP6's when the two are joined.
enum Told {
    Nothing(Pin<Gpio7, FunctionSioInput, PullNone>),
    By(Pin<Gpio7, FunctionSioOutput, PullNone>),
    /// Only while it goes from one to the other.
    Between,
}

struct Pins {
    timer: hal::Timer<hal::timer::CopyableTimer0>,
    radio: Pin<Gpio23, FunctionSioOutput, PullDown>,
    told: Told,
}

impl Chip for Pins {
    fn now(&self) -> u32 {
        self.timer.get_counter_low()
    }

    fn radio_off(&mut self) -> bool {
        self.radio.as_input().is_low().unwrap_or(false)
    }

    fn own(&mut self, own: bool) {
        self.told = match (core::mem::replace(&mut self.told, Told::Between), own) {
            (Told::Nothing(pin), true) => {
                Told::By(pin.into_push_pull_output_in_state(PinState::Low))
            }
            (Told::By(pin), false) => Told::Nothing(pin.into_function()),
            (as_it_is, _) => as_it_is,
        };
        self.wait(false);
    }

    fn wait(&mut self, wait: bool) {
        if let Told::By(pin) = &mut self.told {
            let _ = pin.set_state(PinState::from(wait));
        }
    }
}

#[hal::entry]
fn main() -> ! {
    let mut chip = hal::pac::Peripherals::take().unwrap();
    let sio = hal::Sio::new(chip.SIO);
    let pins = hal::gpio::Pins::new(
        chip.IO_BANK0,
        chip.PADS_BANK0,
        sio.gpio_bank0,
        &mut chip.RESETS,
    );
    // Before anything else: this pin feeds both switches of the radio's chip, the Wi-Fi's and the
    // Bluetooth's, and low is off. Nothing below drives it.
    let radio = pins.gpio23.into_push_pull_output_in_state(PinState::Low);

    let mut watchdog = hal::Watchdog::new(chip.WATCHDOG);
    let clocks = hal::clocks::init_clocks_and_plls(
        CRYSTAL,
        chip.XOSC,
        chip.CLOCKS,
        chip.PLL_SYS,
        chip.PLL_USB,
        &mut chip.RESETS,
        &mut watchdog,
    )
    .ok()
    .unwrap();
    let timer = hal::Timer::new_timer0(chip.TIMER0, &mut chip.RESETS, &clocks);

    let tx: Pin<_, FunctionUart, PullNone> = pins.gpio4.reconfigure();
    let rx: Pin<_, FunctionUart, PullUp> = pins.gpio5.reconfigure();
    let cts: Pin<_, FunctionUart, PullUp> = pins.gpio6.reconfigure();
    let wires = hal::uart::Pins::default().tx(tx).rx(rx).cts(cts);
    let format = UartConfig::new(BAUD.Hz(), DataBits::Eight, None, StopBits::One);
    let uart = UartPeripheral::new(chip.UART1, wires, &mut chip.RESETS)
        .enable(format, clocks.peripheral_clock.freq());
    let mut line = Uart(uart.ok().unwrap());
    let mut rest = Pins {
        timer,
        radio,
        told: Told::Nothing(pins.gpio7.reconfigure()),
    };

    let bus = UsbBusAllocator::new(hal::usb::UsbBus::new(
        chip.USB,
        chip.USB_DPRAM,
        clocks.usb_clock,
        true,
        &mut chip.RESETS,
    ));
    let mut ports = Ports::new(&bus).ok().unwrap();

    let mut adapter = Adapter::default();
    loop {
        ports.poll();
        adapter.turn(&mut line, &mut ports.line, &mut ports.words, &mut rest);
    }
}
