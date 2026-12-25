//! Step 0's partition (`docs/riscv-computer.md`, "The steps"): one address space and two threads,
//! started by rust-sel4's capDL initializer from the description in `tentzhen-system`.
//!
//! - The fault handler starts first (it has the higher priority), says so, and waits on the fault
//!   endpoint.
//! - The probe says it is starting, then runs one floating-point instruction. seL4 is built with
//!   the verified configuration's options, which leave the FPU out, so the instruction is to fault.
//!   seL4 sends the fault to the handler, which prints what faulted and where.
//!
//! The kernel has no printing in that configuration, so the partition prints through the serial
//! port itself, with its own driver (`tentzhen-ns16550`), built for the platform its kernel is
//! ([`Port`]). xtask's QEMU tests read what it prints:
//! `step0_boots_and_the_fp_probe_is_stopped`, and its control on a kernel with the FPU,
//! `the_fp_probe_runs_on_a_kernel_with_an_fpu`.
#![no_std]
#![no_main]

use core::fmt::Write;
use core::sync::atomic::{AtomicUsize, Ordering};

use tentzhen_ns16550::Uart;
use tentzhen_partition_abi as abi;

// How the platform's serial port has its registers: one byte apart on QEMU's `virt`, and four on
// the board. For any other platform there is no `Port`, and this program doesn't compile.
sel4::sel4_cfg_if! {
    if #[sel4_cfg(PLAT_QEMU_RISCV_VIRT)] {
        type Port = tentzhen_ns16550::Mmio;
    } else if #[sel4_cfg(PLAT_STAR64)] {
        type Port = tentzhen_ns16550::Mmio32;
    }
}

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

// The probe: `fmv.d.x f0, x0`, an RV64D instruction, written as its encoding because the
// partition's target has no F or D. With an FPU it moves zero into f0 and returns.
core::arch::global_asm!(
    r#"
    .section .text.tentzhen_fp_probe, "ax"
    .globl tentzhen_fp_probe
    .p2align 2
tentzhen_fp_probe:
    .4byte 0xf2000053
    ret
"#
);

unsafe extern "C" {
    fn tentzhen_fp_probe();
}

/// RISC-V's cause number for an illegal instruction.
const ILLEGAL_INSTRUCTION: u64 = 2;

/// Where the serial port is mapped, for the panic handler.
static UART: AtomicUsize = AtomicUsize::new(0);

type Out = Uart<Port>;

/// Takes a0 to a4, the registers the description sets, and reads each by the constant the
/// description sets it by, so the two can't disagree on which is which.
extern "C" fn partition_main(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> ! {
    let args: [u64; abi::ARGS] = [a0, a1, a2, a3, a4];
    let (role, ipc_buffer, uart) = (
        args[abi::ARG_ROLE],
        args[abi::ARG_IPC_BUFFER],
        args[abi::ARG_UART],
    );
    UART.store(uart as usize, Ordering::Relaxed);
    // SAFETY: the description maps the serial port's registers here for the partition's life.
    // That the CPU doesn't cache them is up to the chip, not the mapping (`tentzhen-system`): on
    // QEMU every write reached the port, and on the board it is `unknown`. Both threads print, but
    // never at once: the handler prints only before the probe runs and after it has stopped.
    let mut out = Uart::new(unsafe { Port::new(uart as *mut u8) });
    match role {
        abi::ROLE_FAULT_HANDLER => fault_handler(ipc_buffer, out),
        abi::ROLE_PROBE => probe(out),
        _ => {
            let _ = writeln!(out, "tentzhen-step0: unknown role {role}");
            halt()
        }
    }
}

fn probe(mut out: Out) -> ! {
    let _ = writeln!(out, "tentzhen-step0: fp probe start");
    // SAFETY: the probe reads and writes no memory.
    unsafe { tentzhen_fp_probe() };
    let _ = writeln!(out, "tentzhen-step0: fp probe NOT stopped");
    halt()
}

fn fault_handler(ipc_buffer: u64, mut out: Out) -> ! {
    // SAFETY: the description maps this thread's IPC buffer here, and no other thread uses it.
    let ipc = unsafe { &mut *(ipc_buffer as *mut sel4::IpcBuffer) };
    let endpoint = sel4::cap::Endpoint::from_bits(abi::FAULT_ENDPOINT_SLOT);
    let _ = writeln!(out, "tentzhen-step0: fault handler waiting");
    loop {
        let (info, _badge) = endpoint.with(&mut *ipc).recv(());
        match sel4::Fault::new(ipc, &info) {
            sel4::Fault::UserException(fault) => {
                let pc = fault.inner().get_FaultIP();
                let cause = fault.inner().get_Number();
                if cause == ILLEGAL_INSTRUCTION && pc == tentzhen_fp_probe as *const () as u64 {
                    let _ = writeln!(
                        out,
                        "tentzhen-step0: fp probe stopped: illegal instruction (cause 2) at the probe's address"
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "tentzhen-step0: unexpected user exception: cause {cause} at {pc:#x}"
                    );
                }
            }
            other => {
                let _ = writeln!(out, "tentzhen-step0: unexpected fault: {other:?}");
            }
        }
        // No reply, so the thread that faulted stays stopped.
    }
}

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
        let _ = writeln!(out, "tentzhen-step0: panic: {info}");
    }
    halt()
}
