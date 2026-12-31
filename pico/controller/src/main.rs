//! The machine's end on a Raspberry Pi Pico 2 W, on one of its RISC-V cores, with no operating
//! system and no interrupts: one loop (docs/machine-dock.md, "The machine's end, with lights"). What
//! it does is `firmware/controller`'s, and the chip it does it on is `lib.rs`'s, with its pins.

#![no_std]
#![no_main]

use controller::{Parts, number, start, wires};
use rp235x_hal as hal;
use tentzhen_controller::Controller;

/// What the boot ROM reads to know that this is a program, and for which cores.
#[unsafe(link_section = ".start_block")]
#[used]
static IMAGE: hal::block::ImageDef = hal::block::ImageDef::secure_exe();

/// The watchdog, which is not set any more, turns the lights off.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[hal::entry]
fn main() -> ! {
    let mut chip = hal::pac::Peripherals::take().unwrap();
    let wires = wires(chip.IO_BANK0, chip.PADS_BANK0, chip.SIO, &mut chip.RESETS);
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
    let (mut pico, mut line) = start(wires, parts);
    let mut controller = Controller::new(number(), &mut pico);
    loop {
        controller.turn(&mut line, &mut pico);
    }
}
