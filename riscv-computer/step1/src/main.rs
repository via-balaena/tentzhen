//! Step 1's partitions (`docs/riscv-computer.md`, "The steps"): two address spaces, a and b, in two
//! scheduler domains, started by rust-sel4's capDL initializer from the description in
//! `tentzhen-system` (`step1`). Their threads all run this program; the role register says which.
//!
//! - Partition a holds the serial port. Its one thread writes a mark into the port's scratch
//!   register, which keeps it ([`tentzhen_ns16550::SCR`]), then says it is up through its own driver
//!   (`tentzhen-ns16550`), and spins, in each of its domain's turns, for as long as the system runs.
//! - Partition b holds no device. On a kernel that prints, the debug kernel, its first thread says
//!   it is up through the kernel's console (`seL4_DebugPutChar`, which takes no capability:
//!   `handleUnknownSyscall`, `src/api/syscall.c`, seL4 at 3338f802). rust-sel4 offers that call only
//!   on a kernel that prints (`sel4_cfg(PRINTING)`, `crates/sel4/src/lib.rs`), so built for the
//!   verified kernel, which doesn't, this program's `say` is empty, and b says nothing. Then each of
//!   b's two threads tries to read the port's scratch register where the description says the port
//!   is, which b doesn't map ([`probe`]). A thread whose read returned would say so, through the
//!   console and through what it reached, which prints on either kernel if it is the port.
//!
//! xtask's QEMU tests read what they print: `step1_boots_on_the_verified_kernel_and_partition_a_says_it_is_up`
//! on the verified kernel, and `both_of_step1_s_partitions_run_and_b_s_reads_of_a_s_port_are_stopped`
//! on the debug kernel, which reports each of b's reads stopped as a fault no handler takes.
#![no_std]
#![no_main]

use core::fmt::Write;
use core::sync::atomic::{AtomicUsize, Ordering};

use tentzhen_ns16550::{Mmio, Registers, SCR, Uart};
use tentzhen_partition_abi as abi;

// Each thread starts here, with its stack pointer and a0 to a3 set by the description. As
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

/// What partition a writes into the port's scratch register: not 0, what the register holds from
/// reset.
const MARK: u8 = 0xa5;

/// Takes a0 to a3, the registers the description sets, and reads each by the constant the
/// description sets it by, so the two can't disagree on which is which.
extern "C" fn partition_main(a0: u64, a1: u64, a2: u64, a3: u64) -> ! {
    let args: [u64; abi::ARGS] = [a0, a1, a2, a3];
    let (role, uart, port) = (
        args[abi::ARG_ROLE],
        args[abi::ARG_UART],
        args[abi::ARG_PROBE],
    );
    UART.store(uart as usize, Ordering::Relaxed);
    match role {
        abi::ROLE_A if uart != 0 => {
            // SAFETY: the description maps the serial port's registers here, in partition a alone,
            // for the partition's life, and a has one thread.
            let mut regs = unsafe { Mmio::new(uart as *mut u8) };
            regs.write(SCR, MARK);
            let _ = writeln!(Uart::new(regs), "tentzhen-step1: partition a up");
        }
        abi::ROLE_B if port != 0 => {
            say("tentzhen-step1: partition b up");
            probe(port);
        }
        abi::ROLE_B_PROBE if port != 0 => probe(port),
        _ => say("tentzhen-step1: unknown role, or no serial port"),
    }
    halt()
}

/// Tries to read the scratch register of the serial port at `port`, which this partition doesn't
/// map. The load is written in assembly, so the compiler neither drops it nor assumes the address
/// is one it may read. If the load faults, seL4 stops this thread there: it has no fault handler,
/// so nothing after it runs. If it returns, the thread says so, through the kernel's console first,
/// then through what is mapped at `port`, which prints on either kernel if it is the port.
fn probe(port: u64) {
    let seen: u8;
    // SAFETY: a byte load, which writes no memory, and on this target either faults or returns.
    unsafe {
        core::arch::asm!(
            "lbu {seen}, {scr}({port})",
            seen = out(reg) seen,
            port = in(reg) port,
            scr = const SCR,
            options(nostack, readonly),
        );
    }
    say("tentzhen-step1: partition b reached a serial port");
    // SAFETY: none to give: the load returned, so something this thread may read is mapped at
    // `port`, where the description says a's port is, and partition b is not to reach it. The
    // writes go to whatever is there; this path runs only if the partitions aren't kept apart,
    // which is what the tests are to fail on.
    let mut out = Uart::new(unsafe { Mmio::new(port as *mut u8) });
    let _ = writeln!(
        out,
        "tentzhen-step1: partition b reached a serial port at {port:#x}: its scratch register holds {seen:#x}"
    );
}

/// A line through the kernel's console, on a kernel that prints.
#[sel4::sel4_cfg(PRINTING)]
fn say(line: &str) {
    let _ = writeln!(sel4::DebugWrite, "{line}");
}

/// On a kernel that doesn't print, nothing.
#[sel4::sel4_cfg(not(PRINTING))]
fn say(_: &str) {}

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
        let mut out = Uart::new(unsafe { Mmio::new(uart as *mut u8) });
        let _ = writeln!(out, "tentzhen-step1: panic: {info}");
    } else {
        say("tentzhen-step1: panic");
    }
    halt()
}
