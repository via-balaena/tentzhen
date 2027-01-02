//! The trial of what the chip's memory still holds once it has started again with its power kept
//! (docs/massage-table.md, "Nothing kept on the table"). What it does is `firmware/memory-trial`'s:
//! loaded, it fills the memory and has the watchdog start it again where it lies; started so, it
//! counts what is left and has the watchdog start the boot ROM's loader, which tells a computer
//! the count. It is on one of the chip's RISC-V cores with no operating system, as the line
//! adapter is and for its reasons (docs/machine-dock.md, "A Pico 2 W as the adapter"), and because
//! it is to be the only thing in the memory it counts.
//!
//! It drives one pin, the radio's switch, low. It has no USB, no line and no clock but the one the
//! chip starts with.

#![no_std]
#![no_main]

use embedded_hal::digital::PinState;
use rp235x_hal as hal;
use tentzhen_memory_trial::{FILLED, HAS_FILLED, Then, WORDS, fill, kept};

/// What the boot ROM reads to know that this is a program, and for which cores.
#[unsafe(link_section = ".start_block")]
#[used]
static IMAGE: hal::block::ImageDef = hal::block::ImageDef::secure_exe();

/// Nothing here starts the chip again. The computer then finds no loader, which is how it
/// knows.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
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

    let watchdog = chip.WATCHDOG;
    let has_filled = watchdog.scratch0().read().bits() == HAS_FILLED;
    // SAFETY: the linker's script gives the program none of this memory, neither for itself nor
    // for what it keeps while it runs (build.rs), and nothing else is on the chip. Whatever is in
    // it is as good a word as any.
    let words = unsafe { core::slice::from_raw_parts_mut(FILLED.0 as *mut u32, WORDS as usize) };
    let then = match has_filled {
        false => {
            fill(words, FILLED.0);
            Then::Again
        }
        true => Then::Loader {
            kept: kept(words, FILLED.0),
        },
    };

    let registers = [
        watchdog.scratch2().as_ptr(),
        watchdog.scratch3().as_ptr(),
        watchdog.scratch4().as_ptr(),
        watchdog.scratch5().as_ptr(),
        watchdog.scratch6().as_ptr(),
        watchdog.scratch7().as_ptr(),
        watchdog.scratch0().as_ptr(),
    ];
    for (register, word) in registers.into_iter().zip(then.words()) {
        // SAFETY: each is a register of the watchdog's that keeps any word, and does nothing else.
        unsafe { register.write_volatile(word) };
    }
    // The watchdog is to start again every stage that this register names but the two
    // oscillators'. By the datasheet that is a reset of the system and not of the chip: it leaves
    // the watchdog's own registers as they are (RP2350 datasheet, 12.9.4 and 12.9.5).
    // SAFETY: every bit of the register is one part's.
    chip.PSM.wdsel().write(|w| unsafe {
        w.bits(0x01ff_ffff);
        w.rosc().clear_bit();
        w.xosc().clear_bit()
    });
    loop {
        watchdog.ctrl().modify(|_, w| w.trigger().set_bit());
    }
}
