//! Step 1's partitions (`docs/riscv-computer.md`, "The steps"): two address spaces, a and b, in two
//! scheduler domains, started by rust-sel4's capDL initializer from the description in
//! `tentzhen-system` (`step1`). Their threads all run this program; the role register says which.
//!
//! - Partition a holds the serial port. Its one thread writes a mark into the port's scratch
//!   register, which keeps it ([`tentzhen_ns16550::SCR`]), and into the same byte of its own IPC
//!   buffer and of its stack's lowest page, which the description puts at fixed physical addresses,
//!   then says it is up through its own driver (`tentzhen-ns16550`), and spins, in each of its
//!   domain's turns, for as long as the system runs.
//! - Partition b holds no device. On a kernel that prints, the debug kernel, its first thread says
//!   it is up through the kernel's console (`seL4_DebugPutChar`, which takes no capability:
//!   `handleUnknownSyscall`, `src/api/syscall.c`, seL4 at 3338f802). rust-sel4 offers that call
//!   only on a kernel that prints (`sel4_cfg(PRINTING)`, `crates/sel4/src/lib.rs`), so built for
//!   the verified kernel, which doesn't, this program's `say` is empty, and b says nothing. Then
//!   each of b's first five threads tries to read the marked byte of a page of a's where the
//!   description says it is, which b doesn't map ([`probe`]): the port's scratch register, or a's mark in its
//!   IPC buffer or its stack's lowest page. A thread whose read returned would say so, through the
//!   console and through what it reached, which prints on either kernel if it is the port.
//! - Each of b's other 32 threads tries to read one of the counters a thread may read in user mode
//!   ([`count`]). One whose read returns says what it read, through the console, reads it again
//!   and says that too, and stops itself.
//!
//! xtask's QEMU tests read what they print: `step1_boots_on_the_verified_kernel_and_partition_a_says_it_is_up`
//! on the verified kernel, and `both_of_step1_s_partitions_run_and_b_s_reads_of_a_s_pages_are_stopped`
//! on the debug kernel, which reports each of b's reads stopped as a fault no handler takes, its
//! counter reads among them, none of which is to return.
#![no_std]
#![no_main]

use core::fmt::Write;
use core::sync::atomic::{AtomicUsize, Ordering};

use tentzhen_ns16550::{SCR, Uart};
use tentzhen_partition_abi as abi;

// How the platform's serial port has its registers, and what one is read and written as: a byte each
// on QEMU's `virt`, and 32 bits on the board. For any other platform there is no `Port`, and this
// program doesn't compile.
sel4::sel4_cfg_if! {
    if #[sel4_cfg(PLAT_QEMU_RISCV_VIRT)] {
        type Port = tentzhen_ns16550::Mmio;
        type Cell = u8;
    } else if #[sel4_cfg(PLAT_STAR64)] {
        type Port = tentzhen_ns16550::Mmio32;
        type Cell = u32;
    }
}

/// How far into its page the port's scratch register is, and the mark in each of a's pages.
const MARKED: usize = Port::at(SCR);

// Each thread starts here, with its stack pointer and a0 to a4 set by the description. As
// rust-sel4's own runtime does (`call_rust_entrypoint`, crates/sel4-runtime-common/src/start.rs),
// it sets the global pointer first.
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

/// Where the serial port is mapped, for the panic handler: 0 in partition b, which has none.
static UART: AtomicUsize = AtomicUsize::new(0);

/// What partition a writes into the port's scratch register, its IPC buffer and its stack's lowest
/// page: not 0, what the register holds from reset.
const MARK: u8 = 0xa5;

/// Takes a0 to a4, the registers the description sets, and reads each by the constant the
/// description sets it by, so the two can't disagree on which is which.
extern "C" fn partition_main(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> ! {
    let args: [u64; abi::ARGS] = [a0, a1, a2, a3, a4];
    let (role, ipc_buffer, uart, page, counter) = (
        args[abi::ARG_ROLE],
        args[abi::ARG_IPC_BUFFER],
        args[abi::ARG_UART],
        args[abi::ARG_PAGE],
        args[abi::ARG_COUNTER],
    );
    UART.store(uart as usize, Ordering::Relaxed);
    match role {
        abi::ROLE_A if uart != 0 && page != 0 => {
            // SAFETY: the description maps the serial port's registers here, in partition a alone,
            // for the partition's life, and a has one thread.
            unsafe { mark(uart) };
            // SAFETY: the description maps the thread's IPC buffer here, a page of its own, for the
            // partition's life; a has one thread, which makes no call that uses the buffer.
            unsafe { mark(ipc_buffer) };
            // SAFETY: the description maps the lowest page of this thread's stack here, for the
            // partition's life. At this write the only frame on the stack is this function's, at
            // its top, three pages above this page: 160 bytes in the debug build and 96 in the
            // verified one (`partition_main`'s prologue, objdump, 2026-12-05). A frame that later
            // reached this byte would overwrite the mark, not memory in use.
            unsafe { mark(page) };
            // SAFETY: as for the port's mark.
            let mut out = Uart::new(unsafe { Port::new(uart as *mut u8) });
            let _ = writeln!(out, "tentzhen-step1: partition a up");
        }
        abi::ROLE_B if page != 0 => {
            say(format_args!("tentzhen-step1: partition b up"));
            probe(page);
        }
        abi::ROLE_B_PROBE if page != 0 => probe(page),
        abi::ROLE_B_COUNTER if (abi::FIRST_COUNTER..=abi::LAST_COUNTER).contains(&counter) => {
            count(counter)
        }
        _ => say(format_args!(
            "tentzhen-step1: unknown role, or no serial port, page or counter"
        )),
    }
    halt()
}

/// Writes [`MARK`] into the page at `page` as the driver writes the port's scratch register.
///
/// # Safety
///
/// The page is mapped, to be written, and nothing else uses its [`Cell`] at [`MARKED`].
unsafe fn mark(page: u64) {
    // SAFETY: the caller's, and `MARKED` is a register's offset, so a multiple of a `Cell`'s size.
    unsafe { core::ptr::write_volatile((page as usize + MARKED) as *mut Cell, Cell::from(MARK)) };
}

/// What a thread of b's whose read returned prints: where it read, and the byte it found.
macro_rules! reached {
    () => {
        "tentzhen-step1: partition b reached a page of a's at {:#x}: its byte {} holds {:#x}"
    };
}

/// Tries to read the byte at the serial port's scratch register's offset ([`MARKED`]) of the page at
/// `page`, one of partition a's, which this partition doesn't map, with a load as wide as the
/// driver's own ([`Cell`]). The load is written in assembly, so the compiler neither drops it nor assumes the address is one it may read. If the load faults, seL4
/// stops this thread there: it has no fault handler, so nothing after it runs. If it returns, the
/// thread says so, through the kernel's console first, then through what is mapped at `page` as if
/// it were the port, which prints on either kernel if it is.
fn probe(page: u64) {
    let seen: u32;
    // SAFETY: a load, which writes no memory, and on this target either faults or returns.
    unsafe {
        core::arch::asm!(
            ".if {size} == 1",
            "lbu {seen}, {marked}({page})",
            ".else",
            "lw {seen}, {marked}({page})",
            ".endif",
            size = const size_of::<Cell>(),
            seen = out(reg) seen,
            page = in(reg) page,
            marked = const MARKED,
            options(nostack, readonly),
        );
    }
    let seen = seen as u8;
    say(format_args!(reached!(), page, MARKED, seen));
    // SAFETY: none to give: the load returned, so something this thread may read is mapped at
    // `page`, where the description says one of a's pages is, and partition b is not to reach it.
    // The writes go to whatever is there; this path runs only if the partitions aren't kept apart,
    // which is what the tests are to fail on.
    let mut out = Uart::new(unsafe { Port::new(page as *mut u8) });
    let _ = writeln!(out, reached!(), page, MARKED, seen);
}

/// Tries to read the counter whose CSR number is `csr`, one of [`abi::FIRST_COUNTER`] to
/// [`abi::LAST_COUNTER`] ([`partition_main`] checks). If the read faults, seL4 stops this thread
/// there, as it does [`probe`]'s. If it returns, the thread says what it read, reads it again and
/// says that too, so the two show whether the counter runs, and then stops itself at an `ebreak`:
/// seL4 takes the breakpoint as a fault of the thread's, exception 3, where a refused read is an
/// illegal instruction, 2 (`c_handle_exception`, `src/arch/riscv/c_traps.c`, seL4 at 3338f802).
/// Without it the thread would spin, and b's threads below it would never run.
fn count(csr: u64) {
    let Some(first) = read_counter(csr) else {
        return;
    };
    say(format_args!(
        "tentzhen-step1: partition b read counter {csr:#x}: {first:#x}"
    ));
    let again = read_counter(csr).unwrap_or_default();
    say(format_args!(
        "tentzhen-step1: partition b read counter {csr:#x} again: {again:#x}"
    ));
    // SAFETY: a breakpoint, which writes nothing. With no fault handler, seL4 stops the thread.
    unsafe { core::arch::asm!("ebreak", options(nomem, nostack)) };
}

/// A read of each counter: its CSR number is part of the instruction, so each has its own. `csrr`
/// is `csrrs` with `x0`, which sets no bit: it reads and writes nothing. The block is not `pure`,
/// so the compiler neither drops a read nor merges two.
macro_rules! counters {
    ($($csr:literal)+) => {
        /// The counter whose CSR number is `csr`, or `None` if `csr` isn't one of them.
        fn read_counter(csr: u64) -> Option<u64> {
            match csr {
                $($csr => {
                    let value: u64;
                    // SAFETY: a read of a counter, which either returns or faults.
                    unsafe {
                        core::arch::asm!(
                            "csrr {value}, {csr}",
                            value = out(reg) value,
                            csr = const $csr,
                            options(nomem, nostack),
                        );
                    }
                    Some(value)
                })+
                _ => None,
            }
        }
    };
}

counters!(
    0xc00 0xc01 0xc02 0xc03 0xc04 0xc05 0xc06 0xc07 0xc08 0xc09 0xc0a 0xc0b 0xc0c 0xc0d 0xc0e 0xc0f
    0xc10 0xc11 0xc12 0xc13 0xc14 0xc15 0xc16 0xc17 0xc18 0xc19 0xc1a 0xc1b 0xc1c 0xc1d 0xc1e 0xc1f
);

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
        // SAFETY: as in `partition_main`. A panic may interrupt a line the thread was printing.
        let mut out = Uart::new(unsafe { Port::new(uart as *mut u8) });
        let _ = writeln!(out, "tentzhen-step1: panic: {info}");
    } else {
        say(format_args!("tentzhen-step1: panic"));
    }
    halt()
}
