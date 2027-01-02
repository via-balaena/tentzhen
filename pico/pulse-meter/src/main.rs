//! Tentzhen's pulse meter on a Raspberry Pi Pico 2 W, on one of its RISC-V cores, with no
//! operating system and no interrupts: one loop (docs/massage-table.md, "Pulses from the brain's
//! own chip"). What it does with what it reads is `firmware/pulse-meter`'s.
//!
//! | the Pico's pin | what it is |
//! |---|---|
//! | GP5 | in: the pulses. It is pulled high, so with no wire on it it reads high and still |
//!
//! The pin's rises are counted by the chip itself, besides: GP5 is the second pin of one of the
//! chip's own pulse blocks, which is set to count once for each rise on that pin, and then takes
//! the pin as an input (RP2350 datasheet, build-date 2026-11-19, 12.5.2.5). The pin's own switch
//! is set never to drive, whatever that block does. The count is the chip's, of what its pin
//! takes for a rise: it can't tell a pulse from noise on the wire.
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
use hal::gpio::{FunctionPwm, OutputEnableOverride, Pin, PullUp};
use hal::pwm::{CountRisingEdge, Pwm2, Slice, Slices};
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

/// The clock, which counts the crystal's microseconds, the pin, and the chip's count of the
/// pin's rises.
struct Watched {
    timer: hal::Timer<hal::timer::CopyableTimer0>,
    pin: Pin<Gpio5, FunctionPwm, PullUp>,
    counter: Slice<Pwm2, CountRisingEdge>,
}

impl Chip for Watched {
    fn now(&mut self) -> u32 {
        self.timer.get_counter_low()
    }

    fn high(&mut self) -> bool {
        self.pin.as_input().is_high().unwrap_or(false)
    }

    fn rises(&mut self) -> u16 {
        self.counter.get_counter()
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
    // The count of the pin's rises. The block is set to count rises before the pin is its own,
    // so it takes the pin as an input from the first. The pin's own switch is set never to drive
    // straight after, and not before: the chip's library sets that switch back when it gives a
    // pin to a block (`rp235x-hal` 0.4.0, `gpio/pin.rs`, `set_function`). The count begins last.
    let mut counter = Slices::new(chip.PWM, &mut chip.RESETS)
        .pwm2
        .into_mode::<CountRisingEdge>();
    counter.set_div_int(1);
    counter.set_div_frac(0);
    counter.set_top(u16::MAX);
    let mut pin = counter.input_from(pins.gpio5.into_pull_type::<PullUp>());
    pin.set_output_enable_override(OutputEnableOverride::Disable);
    counter.enable();
    let mut watched = Watched {
        timer: hal::Timer::new_timer0(chip.TIMER0, &mut chip.RESETS, &clocks),
        pin,
        counter,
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
