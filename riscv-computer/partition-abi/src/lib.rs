//! What a partition's thread finds at its first instruction. The system's description
//! (`tentzhen-system`) sets each thread's registers through rust-sel4's capDL initializer, which
//! writes them before it starts the thread (`init_tcbs`, `tcb_write_all_registers`); the partition
//! reads them as its entry function's arguments, in RISC-V's calling convention a0 to a3.
//!
//! Both sides read these constants: the description sets each register by its constant, and the
//! partition takes a0 to a3 as an array of [`ARGS`] and reads each by its constant
//! (`tentzhen-step0`). That a0 to a2 arrive is `tested` by xtask's
//! `step0_boots_and_the_fp_probe_is_stopped`, and a3 by
//! `both_of_step1_s_partitions_run_and_b_s_reads_of_a_s_pages_are_stopped`, in which the debug
//! kernel reports each of partition b's reads at byte 7 of the page its a3 gives; the Quality Gate
//! runs both.
#![no_std]

/// a0: which of the partition's threads this is.
pub const ARG_ROLE: usize = 0;
/// a1: where the thread's IPC buffer is mapped.
pub const ARG_IPC_BUFFER: usize = 1;
/// a2: where the serial port's registers are mapped, or 0 if they aren't.
pub const ARG_UART: usize = 2;
/// a3: a page, whose byte 7 the thread is to use, or 0 for none. For step 1's partition b's
/// threads, a page of partition a's that the thread doesn't map, to try to read: a's serial port, or
/// a page of a's RAM. For a's thread, the lowest page of its own stack, to write a mark into.
pub const ARG_PAGE: usize = 3;
/// How many registers the description sets.
pub const ARGS: usize = 4;

/// The thread that waits on the fault endpoint and prints what faulted.
pub const ROLE_FAULT_HANDLER: u64 = 0;
/// The thread that runs the floating-point probe.
pub const ROLE_PROBE: u64 = 1;
/// Step 1's partition a's thread, which holds the serial port, and writes a mark into its scratch
/// register, and into byte 7 of its own IPC buffer and of the page at [`ARG_PAGE`], its stack's
/// lowest (`tentzhen-step1`).
pub const ROLE_A: u64 = 2;
/// Step 1's partition b's first thread, which holds no device: it says it is up, then tries to
/// read the page at [`ARG_PAGE`].
pub const ROLE_B: u64 = 3;
/// Step 1's partition b's other threads, which only try to read the page at [`ARG_PAGE`].
pub const ROLE_B_PROBE: u64 = 4;

/// The slot, in each of step 0's threads' own CNode, of its one capability: the fault endpoint.
/// Step 1's threads' CNodes are empty. The probe's
/// can send, with grant-reply, the rights seL4 looks for in the faulting thread's own CSpace before
/// it delivers a fault (`sendFaultIPC`, `src/kernel/faulthandler.c`, seL4 at 3338f802); the
/// handler's can only receive.
pub const FAULT_ENDPOINT_SLOT: u64 = 1;
