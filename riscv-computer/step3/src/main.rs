//! Step 3's partitions (`docs/riscv-computer.md`, "The steps"): three address spaces, a, b and c,
//! in three scheduler domains, started by rust-sel4's capDL initializer from the description in
//! `tentzhen-system` (`step3`). Their threads all run this program; the role register says which.
//!
//! - Partition a, the timekeeper, holds the serial port and a clock, and maps a page of each of
//!   the other two, to read. It says it is up, through its own driver (`tentzhen-ns16550`), and
//!   how many turns it is to measure by a clock of how many ticks a second. Then it reads the
//!   clock and nothing else, for that many turns of its own (`tentzhen-turns`), keeping each in
//!   memory: how long the turn ran, how long the wait after it was, the longest it went between
//!   two readings inside the turn, and how far each other partition's count rose by the next turn.
//!   It prints nothing while it measures. Then it says how many ticks the measuring took, a line
//!   for each turn, a line for each size of gap between two readings inside the turns, and that
//!   it is done; and spins.
//! - Partitions b and c, the turn takers, hold no device. Each counts, in a page of its own that
//!   a reads, for as long as it runs. A count is how often its loop came round, and is no time.
//!
//! It is written for two platforms' devices: QEMU's `virt`, with its serial port's registers a
//! byte apart and its Goldfish clock, which counts nanoseconds, and the board, as seL4's Star64
//! platform has it, with its serial port's registers four bytes apart and channel 0 of its
//! chip's timer, which counts at 24 MHz. For any other platform there is no `Port` and no
//! `Ticks`, and it doesn't compile.
//!
//! xtask reads what a prints, and holds it to the description's schedule
//! (`riscv-computer/xtask/src/turns.rs`).
#![no_std]
#![no_main]

use core::cell::UnsafeCell;
use core::fmt::Write;
use core::sync::atomic::{AtomicUsize, Ordering};

// A platform's build uses one of the two clocks' drivers. The other is named here, so that the
// build counts neither as a dependency nothing uses.
#[sel4::sel4_cfg(PLAT_STAR64)]
use tentzhen_goldfish_rtc as _;
#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
use tentzhen_jh7110_timer as _;
use tentzhen_ns16550::Uart;
use tentzhen_partition_abi as abi;
use tentzhen_turns::{Clock, Counts, Measure, Turn};

sel4::sel4_cfg_if! {
    if #[sel4_cfg(PLAT_QEMU_RISCV_VIRT)] {
        type Port = tentzhen_ns16550::Mmio;
        /// How many turns the timekeeper measures.
        const TURNS: usize = tentzhen_turns::QEMU_TURNS;
        /// How many ticks its clock counts in a second.
        const HZ: u64 = tentzhen_turns::QEMU_HZ;
    } else if #[sel4_cfg(PLAT_STAR64)] {
        type Port = tentzhen_ns16550::Mmio32;
        /// How many turns the timekeeper measures.
        const TURNS: usize = tentzhen_turns::BOARD_TURNS;
        /// How many ticks its clock counts in a second.
        const HZ: u64 = tentzhen_jh7110_timer::HZ;
    }
}

/// How many partitions count for the timekeeper.
const OTHERS: usize = abi::TURN_TAKERS;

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

/// Where the serial port is mapped, for the panic handler: 0 in partitions b and c, which have
/// none.
static UART: AtomicUsize = AtomicUsize::new(0);

/// The turns the timekeeper has measured, kept until it prints them.
struct Record(UnsafeCell<[Turn<OTHERS>; TURNS]>);

// SAFETY: only the timekeeper's thread reaches it, and its partition has no other thread.
unsafe impl Sync for Record {}

static RECORD: Record = Record(UnsafeCell::new([Turn::NONE; TURNS]));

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
    UART.store(uart as usize, Ordering::Relaxed);
    match role {
        abi::ROLE_TIMEKEEPER if uart != 0 && page != 0 && clock != 0 => {
            timekeeper(uart, page, clock)
        }
        abi::ROLE_TURN_TAKER if uart == 0 && page != 0 && clock == 0 => turn_taker(page),
        _ => say(format_args!(
            "tentzhen-step3: unknown role, or not the pages its role has"
        )),
    }
    halt()
}

/// The timekeeper's clock: on QEMU, the machine's Goldfish clock, in nanoseconds, which the
/// partition only reads.
#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
struct Ticks(tentzhen_goldfish_rtc::Clock<tentzhen_goldfish_rtc::Mmio>);

#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
impl Ticks {
    /// # Safety
    ///
    /// The description maps the clock's registers at `clock`, to be read, in this partition
    /// alone, for its life.
    unsafe fn at(clock: u64) -> Self {
        // SAFETY: the caller's.
        let registers = unsafe { tentzhen_goldfish_rtc::Mmio::new(clock as *const u8) };
        Self(tentzhen_goldfish_rtc::Clock::new(registers))
    }
}

#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
impl Clock for Ticks {
    fn ticks(&mut self) -> u64 {
        self.0.nanoseconds()
    }
}

/// The timekeeper's clock: on the board, channel 0 of the chip's timer, which the partition
/// sets and starts here, and then reads, far more often than its counter comes round
/// (`tentzhen-jh7110-timer`).
#[sel4::sel4_cfg(PLAT_STAR64)]
struct Ticks(tentzhen_jh7110_timer::Clock<tentzhen_jh7110_timer::Mmio>);

#[sel4::sel4_cfg(PLAT_STAR64)]
impl Ticks {
    /// # Safety
    ///
    /// The description maps the timer's first page at `clock`, to be read and written, in this
    /// partition alone, for its life.
    unsafe fn at(clock: u64) -> Self {
        // SAFETY: the caller's; channel 0's registers are the page's first.
        let registers = unsafe { tentzhen_jh7110_timer::Mmio::new(clock as *mut u8) };
        Self(tentzhen_jh7110_timer::Clock::start(registers))
    }
}

#[sel4::sel4_cfg(PLAT_STAR64)]
impl Clock for Ticks {
    fn ticks(&mut self) -> u64 {
        self.0.ticks()
    }
}

/// The other partitions' counts: the first eight bytes of each of [`OTHERS`] pages, the first at
/// the address here and each next one [`abi::COUNT_STRIDE`] on.
struct Pages(u64);

impl Counts<OTHERS> for Pages {
    fn counts(&mut self) -> [u64; OTHERS] {
        core::array::from_fn(|i| {
            let page = self.0 + i as u64 * abi::COUNT_STRIDE;
            // SAFETY: the description maps each of the pages here, to be read, for the
            // partition's life. The partition that writes one doesn't run while this one does:
            // the kernels here run on one core, a domain at a time.
            unsafe { core::ptr::read_volatile(page as *const u64) }
        })
    }
}

/// The timekeeper: says it is up, measures [`TURNS`] of its turns, and says them.
fn timekeeper(uart: u64, page: u64, clock: u64) -> ! {
    // SAFETY: the description maps the serial port's registers here, in this partition alone, for
    // its life, and the partition has one thread.
    let mut out = Uart::new(unsafe { Port::new(uart as *mut u8) });
    let _ = writeln!(out, "{}", tentzhen_turns::UP);
    // SAFETY: the description maps the clock's registers here, in this partition alone, for its
    // life: to be read on QEMU, and on the board to be written too.
    let mut clock = unsafe { Ticks::at(clock) };
    let _ = tentzhen_turns::measuring(&mut out, TURNS, HZ);
    let from = clock.ticks();
    let Ok(mut measure) = Measure::begin(clock, Pages(page), tentzhen_turns::wait(HZ)) else {
        stopped(out)
    };
    // SAFETY: this thread alone reaches the record, and holds no other reference to it.
    let record = unsafe { &mut *RECORD.0.get() };
    for turn in record.iter_mut() {
        match measure.turn() {
            Ok(measured) => *turn = measured,
            Err(tentzhen_turns::Stopped) => stopped(out),
        }
    }
    let span = measure.reading().saturating_sub(from);
    let _ = tentzhen_turns::measured(&mut out, span);
    for (index, turn) in record.iter().enumerate() {
        let _ = tentzhen_turns::turn_line(&mut out, index, turn);
    }
    for (size, &count) in measure.gaps().iter().enumerate() {
        if count != 0 {
            let _ = tentzhen_turns::gaps_line(&mut out, size, count);
        }
    }
    let _ = writeln!(out, "{}", tentzhen_turns::DONE);
    halt()
}

/// The timekeeper's clock stands still: it says so, and measures nothing.
fn stopped(mut out: Uart<Port>) -> ! {
    let _ = writeln!(out, "{}", tentzhen_turns::STOPPED);
    halt()
}

/// A turn taker: counts in its page, for as long as it runs.
fn turn_taker(page: u64) -> ! {
    let count = page as *mut u64;
    let mut n: u64 = 0;
    loop {
        n = n.wrapping_add(1);
        // SAFETY: the description maps the page here, to be read and written, for the
        // partition's life, and the partition has one thread.
        unsafe { core::ptr::write_volatile(count, n) };
    }
}

/// A line through the kernel's console, on a kernel that prints.
#[sel4::sel4_cfg(PRINTING)]
fn say(line: core::fmt::Arguments) {
    let _ = writeln!(sel4::DebugWrite, "{line}");
}

/// On a kernel that doesn't print, nothing.
#[sel4::sel4_cfg(not(PRINTING))]
fn say(_: core::fmt::Arguments) {}

fn halt() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    let uart = UART.load(Ordering::Relaxed);
    if uart != 0 {
        // SAFETY: as in `timekeeper`. A panic may interrupt a line the thread was printing.
        let mut out = Uart::new(unsafe { Port::new(uart as *mut u8) });
        let _ = writeln!(out, "tentzhen-step3: panic: {info}");
    } else {
        say(format_args!("tentzhen-step3: panic"));
    }
    halt()
}
