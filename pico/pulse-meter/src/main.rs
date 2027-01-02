//! Tentzhen's pulse meter on a Raspberry Pi Pico 2 W, on one of its RISC-V cores, with no
//! operating system and no interrupts: one loop (docs/massage-table.md, "Pulses from the brain's
//! own chip"). What it does with what it reads is `firmware/pulse-meter`'s.
//!
//! | the Pico's pin | what it is |
//! |---|---|
//! | GP5 | in: the pulses. It is pulled high, so with no wire on it it reads high and still |
//!
//! It drives no pin but the one that keeps the radio off. The computer finds the line adapter's
//! two serial ports under another name. The first tells what the meter found, and begins again
//! when it is sent anything. The second is not read.

#![no_std]
#![no_main]

use embedded_hal::digital::{InputPin, PinState};
use rp235x_hal as hal;
use tentzhen_line_adapter::{PIECE, Usb, ports::Ports};
use tentzhen_pulse_meter::{Chip, Meter, Port};

use hal::gpio::bank0::Gpio5;
use hal::gpio::{FunctionSioInput, Pin, PullUp};
use usb_device::bus::UsbBusAllocator;

/// What the boot ROM reads to know that this is a program, and for which cores.
#[unsafe(link_section = ".start_block")]
#[used]
static IMAGE: hal::block::ImageDef = hal::block::ImageDef::secure_exe();

/// The board's crystal, in hertz.
const CRYSTAL: u32 = 12_000_000;

/// Nothing is told any more. The pins stay as they are, the radio's among them.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

/// The clock, which counts the crystal's microseconds, and the pin.
struct Watched {
    timer: hal::Timer<hal::timer::CopyableTimer0>,
    pin: Pin<Gpio5, FunctionSioInput, PullUp>,
}

impl Chip for Watched {
    fn now(&mut self) -> u32 {
        self.timer.get_counter_low()
    }

    fn high(&mut self) -> bool {
        self.pin.is_high().unwrap_or(false)
    }
}

/// The first of the two serial ports.
struct To<'a, U: Usb>(&'a mut U);

impl<U: Usb> Port for To<'_, U> {
    fn open(&self) -> bool {
        self.0.open()
    }

    fn asked(&mut self) -> bool {
        self.0.take(&mut [0; PIECE]) > 0
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        self.0.give(bytes)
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
    let _radio = pins.gpio23.into_push_pull_output_in_state(PinState::Low);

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
    let mut watched = Watched {
        timer: hal::Timer::new_timer0(chip.TIMER0, &mut chip.RESETS, &clocks),
        pin: pins.gpio5.reconfigure(),
    };

    let bus = UsbBusAllocator::new(hal::usb::UsbBus::new(
        chip.USB,
        chip.USB_DPRAM,
        clocks.usb_clock,
        true,
        &mut chip.RESETS,
    ));
    let mut ports = Ports::named(&bus, "Tentzhen pulse meter").ok().unwrap();

    let mut meter = Meter::default();
    loop {
        ports.poll();
        meter.turn(&mut watched, &mut To(&mut ports.line));
    }
}
