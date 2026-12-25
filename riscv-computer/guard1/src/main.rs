//! The pump guard's stage 1 partitions (`docs/pump-guard.md`, "The stages"): two address spaces
//! in two scheduler domains, started by rust-sel4's capDL initializer from the description in
//! `tentzhen-system` (`guard1`). Both threads run this program; the role register says which.
//!
//! - The pump side holds the controller's serial port and a clock, and maps the status page to
//!   write. It runs the pump side's watch (`tentzhen-pump-guard`), a turn after another, for as
//!   long as the system runs: the watch asks the controller for the tank's level and whether the
//!   pump runs, in the two frames on its list, and writes what it heard, or that it heard
//!   nothing, on the page. Everything this partition sends to its port goes through the watch:
//!   it prints no text there, not at its start and not in a panic, since the port is the
//!   controller's line.
//! - The outside program holds no device, and maps the status page to read. On a kernel that
//!   prints, the debug kernel, it says what the page holds each time its count has changed,
//!   through the kernel's console (`seL4_DebugPutChar`), which on QEMU is the controller's line
//!   too. So that no byte of its lines is a byte of one of the watch's frames, it writes the digit
//!   one as a capital I ([`NoOnes`]): the frames' bytes are 0x00, 0x01, 0x02, 0x04, 0x31, 0xB9 and
//!   0xCA, and 0x31 is the digit. Built for the verified kernel, which doesn't print, it reads the
//!   page and says nothing.
//!
//! There is no pause between the watch's rounds: a round begins as soon as the last has ended.
//! The watch's patience is [`PATIENCE_MS`], a number chosen here.
//!
//! Only QEMU's `virt` has the two devices this program is written for; for any other platform
//! there is no `Port`, and it doesn't compile.
#![no_std]
#![no_main]

use tentzhen_goldfish_rtc as goldfish;
use tentzhen_ns16550::Uart;
use tentzhen_partition_abi as abi;
use tentzhen_pump_guard::{Clock, Damaged, Port as Line, WORDS, Watch, Words};

sel4::sel4_cfg_if! {
    if #[sel4_cfg(PLAT_QEMU_RISCV_VIRT)] {
        type Port = tentzhen_ns16550::Mmio;
    }
}

/// How long the watch waits for a reply before it ends the round silent, in milliseconds.
const PATIENCE_MS: u64 = 500;

// Each thread starts here, with its stack pointer and a0 to a4 set by the description, as step
// 1's do (`tentzhen-step1`).
core::arch::global_asm!(
    r#"
    .section .text._start, "ax"
    .globl _start
_start:
    .option push
    .option norelax
1:  auipc gp, %pcrel_hi(__global_pointer$)
    addi gp, gp, %pcrel_lo(1b)
    .option pop
    jal {main}
2:  j 2b
"#,
    main = sym partition_main,
);

/// Takes a0 to a4, the registers the description sets, and reads each by the constant the
/// description sets it by.
extern "C" fn partition_main(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> ! {
    let args: [u64; abi::ARGS] = [a0, a1, a2, a3, a4];
    let (role, uart, page, clock) = (
        args[abi::ARG_ROLE],
        args[abi::ARG_UART],
        args[abi::ARG_PAGE],
        args[abi::ARG_CLOCK],
    );
    match role {
        abi::ROLE_PUMP_SIDE if uart != 0 && page != 0 && clock != 0 => pump_side(uart, page, clock),
        abi::ROLE_OUTSIDE if uart == 0 && page != 0 && clock == 0 => outside(page),
        _ => say(format_args!(
            "guard: unknown role, or not the pages its role has"
        )),
    }
    halt()
}

/// The controller's line: the serial port, through its driver. A report of the driver's, whatever
/// it reports, is the line's one report.
struct Controller(Uart<Port>);

impl Line for Controller {
    fn put(&mut self, byte: u8) {
        self.0.put(byte);
    }
    fn get(&mut self) -> Result<Option<u8>, Damaged> {
        self.0.get().map_err(|_| Damaged)
    }
}

/// The pump side's clock, in milliseconds.
struct Milliseconds(goldfish::Clock<goldfish::Mmio>);

impl Clock for Milliseconds {
    fn now(&mut self) -> u64 {
        self.0.nanoseconds() / 1_000_000
    }
}

/// The status page, where a partition maps it: its first [`WORDS`] words.
struct Page(*mut u32);

impl Words for Page {
    fn read(&self, index: usize) -> u32 {
        assert!(index < WORDS);
        // SAFETY: the description maps the page here, to be read, for the partition's life, and
        // the index is one of its first words.
        unsafe { core::ptr::read_volatile(self.0.add(index)) }
    }
    fn write(&mut self, index: usize, value: u32) {
        assert!(index < WORDS);
        // SAFETY: as in `read`. Only the pump side calls this, and it maps the page to be
        // written; in the outside program the write would fault, and stop the thread.
        unsafe { core::ptr::write_volatile(self.0.add(index), value) }
    }
}

/// The pump side: the watch, a turn after another.
fn pump_side(uart: u64, page: u64, clock: u64) -> ! {
    // SAFETY: the description maps the serial port's registers here, in this partition alone, for
    // its life, and the partition has one thread.
    let controller = Controller(Uart::new(unsafe { Port::new(uart as *mut u8) }));
    // SAFETY: the description maps the clock's registers here, to be read, in this partition
    // alone, for its life.
    let clock = Milliseconds(goldfish::Clock::new(unsafe {
        goldfish::Mmio::new(clock as *const u8)
    }));
    let mut page = Page(page as *mut u32);
    let mut watch = Watch::new(controller, clock, PATIENCE_MS);
    loop {
        watch.turn(&mut page);
    }
}

/// The outside program: what the page holds, said each time its count has changed.
fn outside(page: u64) -> ! {
    let page = Page(page as *mut u32);
    let mut said = None;
    loop {
        if let Ok(seen) = tentzhen_pump_guard::seen(&page)
            && said != Some(seen.count)
        {
            said = Some(seen.count);
            match seen.status {
                tentzhen_pump_guard::Status::Silent => {
                    say(format_args!("guard: page {}: silent", seen.count))
                }
                tentzhen_pump_guard::Status::Heard {
                    tank_millimetres,
                    pump_running,
                } => say(format_args!(
                    "guard: page {}: tank {} mm, pump {}",
                    seen.count,
                    tank_millimetres,
                    if pump_running { "on" } else { "off" }
                )),
            }
        }
        core::hint::spin_loop();
    }
}

/// Text with each digit one written as a capital I, so that none of its bytes is a byte of a
/// frame on the controller's line.
#[sel4::sel4_cfg(PRINTING)]
struct NoOnes;

#[sel4::sel4_cfg(PRINTING)]
impl core::fmt::Write for NoOnes {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for c in s.chars() {
            sel4::DebugWrite.write_char(if c == '1' { 'I' } else { c })?;
        }
        Ok(())
    }
}

/// A line through the kernel's console, on a kernel that prints.
#[sel4::sel4_cfg(PRINTING)]
fn say(line: core::fmt::Arguments) {
    use core::fmt::Write;
    let _ = writeln!(NoOnes, "{line}");
}

/// On a kernel that doesn't print, nothing.
#[sel4::sel4_cfg(not(PRINTING))]
fn say(_: core::fmt::Arguments) {}

fn halt() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

/// A panic says so through the kernel's console, where there is one, and never through the port.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    say(format_args!("guard: panic"));
    halt()
}
