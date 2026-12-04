//! Step 1's partitions (`docs/riscv-computer.md`, "The steps"): two address spaces, a and b, each
//! with one thread, in two scheduler domains, started by rust-sel4's capDL initializer from the
//! description in `tentzhen-system` (`step1`). Both run this program; the role register says which.
//!
//! - Partition a holds the serial port, and says it is up through its own driver
//!   (`tentzhen-ns16550`).
//! - Partition b holds no device. On a kernel that prints, the debug kernel, it says it is up
//!   through the kernel's console (`seL4_DebugPutChar`, which takes no capability:
//!   `handleUnknownSyscall`, `src/api/syscall.c`, seL4 at 3338f802). rust-sel4 offers that call only
//!   on a kernel that prints (`sel4_cfg(PRINTING)`, `crates/sel4/src/lib.rs`), so built for the
//!   verified kernel, which doesn't, this program's `say` is empty, and b says nothing.
//!
//! Each then spins, in each of its domain's turns, for as long as the system runs. xtask's QEMU
//! tests read what they print: `step1_boots_on_the_verified_kernel_and_partition_a_says_it_is_up` on the verified kernel,
//! and `both_of_step1_s_partitions_run` on the debug kernel.
#![no_std]
#![no_main]

use core::fmt::Write;
use core::sync::atomic::{AtomicUsize, Ordering};

use tentzhen_ns16550::{Mmio, Uart};
use tentzhen_partition_abi as abi;

// Each thread starts here, with its stack pointer and a0 to a2 set by the description. As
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

/// Takes a0, a1 and a2, the registers the description sets, and reads each by the constant the
/// description sets it by, so the two can't disagree on which is which.
extern "C" fn partition_main(a0: u64, a1: u64, a2: u64) -> ! {
    let args: [u64; abi::ARGS] = [a0, a1, a2];
    let (role, uart) = (args[abi::ARG_ROLE], args[abi::ARG_UART]);
    UART.store(uart as usize, Ordering::Relaxed);
    match role {
        abi::ROLE_A if uart != 0 => {
            // SAFETY: the description maps the serial port's registers here, in partition a alone,
            // for the partition's life, and a has one thread.
            let mut out = Uart::new(unsafe { Mmio::new(uart as *mut u8) });
            let _ = writeln!(out, "tentzhen-step1: partition a up");
        }
        abi::ROLE_B => say("tentzhen-step1: partition b up"),
        _ => say("tentzhen-step1: unknown role, or no serial port"),
    }
    halt()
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
