//! What a partition's thread finds at its first instruction. The system's description
//! (`tentzhen-system`) sets each thread's registers through rust-sel4's capDL initializer, which
//! writes them before it starts the thread (`init_tcbs`, `tcb_write_all_registers`); the partition
//! reads them as its entry function's arguments, in RISC-V's calling convention a0, a1, a2.
//!
//! Both sides read these constants: the description sets each register by its constant, and the
//! partition takes a0 to a2 as an array of [`ARGS`] and reads each by its constant
//! (`tentzhen-step0`). That the values arrive is `tested` by xtask's
//! `step0_boots_and_the_fp_probe_is_stopped`, which the Quality Gate runs.
#![no_std]

/// a0: which of the partition's threads this is.
pub const ARG_ROLE: usize = 0;
/// a1: where the thread's IPC buffer is mapped.
pub const ARG_IPC_BUFFER: usize = 1;
/// a2: where the serial port's registers are mapped.
pub const ARG_UART: usize = 2;
/// How many registers the description sets.
pub const ARGS: usize = 3;

/// The thread that waits on the fault endpoint and prints what faulted.
pub const ROLE_FAULT_HANDLER: u64 = 0;
/// The thread that runs the floating-point probe.
pub const ROLE_PROBE: u64 = 1;
/// Step 1's partition a's thread, which holds the serial port (`tentzhen-step1`).
pub const ROLE_A: u64 = 2;
/// Step 1's partition b's thread, which holds no device.
pub const ROLE_B: u64 = 3;

/// The slot, in each of step 0's threads' own CNode, of its one capability: the fault endpoint.
/// Step 1's threads' CNodes are empty. The probe's
/// can send, with grant-reply, the rights seL4 looks for in the faulting thread's own CSpace before
/// it delivers a fault (`sendFaultIPC`, `src/kernel/faulthandler.c`, seL4 at 3338f802); the
/// handler's can only receive.
pub const FAULT_ENDPOINT_SLOT: u64 = 1;
