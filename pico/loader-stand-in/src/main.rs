//! A stand-in for the serial loader in the chip's boot ROM, on a Raspberry Pi Pico 2 W, whose own
//! is on pins that go only to the board's flash (docs/massage-table.md, "Nothing kept on the
//! table"). It takes a program down a serial line the way the chip's datasheet has that loader
//! take one, and has the chip start it. What it does with the bytes is `firmware/loader`'s
//! (`rom`), which says where it is not the ROM's. It is on one of the chip's RISC-V cores with no
//! operating system, as the line adapter is and for its reasons (docs/machine-dock.md, "A Pico 2 W
//! as the adapter").
//!
//! | the Pico's pin | what it is |
//! |---|---|
//! | GP4 | out to the board's receiver |
//! | GP5 | in from the board's sender |
//!
//! It lies near the top of the chip's memory, and what it takes in goes below it, from the
//! memory's first byte, where the ROM's loader would put it (`build.rs`). A byte that comes
//! damaged is dropped and not answered, so the other end gives up.

#![no_std]
#![no_main]

use embedded_hal::digital::PinState;
use rp235x_hal as hal;
use tentzhen_loader::rom::{ROOM, Rom, START, Then};
use tentzhen_loader::{BAUD, FIRST};

use hal::Clock;
use hal::fugit::RateExtU32;
use hal::gpio::{FunctionUart, Pin, PullNone, PullUp};
use hal::uart::{DataBits, StopBits, UartConfig, UartPeripheral};
use hal::watchdog::ScratchRegister;

/// What the boot ROM reads to know that this is a program, and for which cores.
#[unsafe(link_section = ".start_block")]
#[used]
static IMAGE: hal::block::ImageDef = hal::block::ImageDef::secure_exe();

/// The board's crystal, in hertz.
const CRYSTAL: u32 = 12_000_000;

/// Nothing is said any more, and the chip is not started again. The other end gives up.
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

    let tx: Pin<_, FunctionUart, PullNone> = pins.gpio4.reconfigure();
    let rx: Pin<_, FunctionUart, PullUp> = pins.gpio5.reconfigure();
    let wires = hal::uart::Pins::default().tx(tx).rx(rx);
    let format = UartConfig::new(BAUD.Hz(), DataBits::Eight, None, StopBits::One);
    let line = UartPeripheral::new(chip.UART1, wires, &mut chip.RESETS)
        .enable(format, clocks.peripheral_clock.freq())
        .ok()
        .unwrap();

    // SAFETY: the linker's script gives the program none of this memory, neither for itself nor
    // for what it keeps while it runs (build.rs), and nothing else is on the chip. Whatever is in
    // it is as good a byte as any.
    let memory = unsafe { core::slice::from_raw_parts_mut(FIRST as *mut u8, ROOM) };
    loop {
        let (mut rom, ready) = Rom::begin(memory);
        line.write_full_blocking(&ready);
        let then = loop {
            let mut byte = [0];
            if !matches!(line.read_raw(&mut byte), Ok(1)) {
                continue;
            }
            let (says, then) = rom.hear(byte[0], memory);
            line.write_full_blocking(says.bytes());
            if then != Then::Listen {
                break then;
            }
        };
        // The answer is to be out of the chip before anything else is done.
        while line.uart_is_busy() {}
        if then == Then::Start {
            break;
        }
    }

    let registers = [
        ScratchRegister::Scratch2,
        ScratchRegister::Scratch3,
        ScratchRegister::Scratch4,
        ScratchRegister::Scratch5,
        ScratchRegister::Scratch6,
        ScratchRegister::Scratch7,
    ];
    for (register, word) in registers.into_iter().zip(START) {
        watchdog.write_scratch(register, word);
    }
    // The watchdog is to start again every stage that this register names but the two
    // oscillators'. By the datasheet that is a reset of the system and not of the chip, and it
    // leaves the memory and the watchdog's own registers as they are (RP2350 datasheet, 12.9.4
    // and 12.9.5; the memory, once, in lab/records/2027-01-01-pico2w-memory-trial.toml).
    // SAFETY: every bit of the register is one part's.
    chip.PSM.wdsel().write(|w| unsafe {
        w.bits(0x01ff_ffff);
        w.rosc().clear_bit();
        w.xosc().clear_bit()
    });
    // SAFETY: the one above that had it writes no more to it.
    let watchdog = unsafe { hal::pac::WATCHDOG::steal() };
    loop {
        watchdog.ctrl().modify(|_, w| w.trigger().set_bit());
    }
}
