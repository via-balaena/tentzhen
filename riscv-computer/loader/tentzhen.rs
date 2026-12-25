//! Our change to rust-sel4's kernel loader (`crates/sel4-kernel-loader`, rust-sel4 at f631577e):
//! a module of its RISC-V code, `src/arch/riscv/mod.rs`, whose `prepare_to_enter_kernel` calls
//! [`tentzhen_no_user_counters`] (the change: `change_loader` in `riscv-computer/xtask`).

/// Clears `scounteren` on the core it runs on, so that a read in user mode of any counter,
/// `cycle`, `time`, `instret` or `hpmcounter3` to `hpmcounter31`, raises an illegal-instruction
/// exception ("Counter-Enable (`scounteren`) Register", `src/priv/supervisor.adoc`,
/// riscv/riscv-isa-manual at bbc8ddc3). The loader runs it on each core just before it enters
/// seL4 (`common_epilogue`, `src/main.rs`), after OpenSBI has set that core up. seL4 reads `time`
/// itself, in supervisor mode, which `mcounteren` governs; this leaves `mcounteren` alone.
/// On the VisionFive 2, under the firmware it arrived with, a read of `time` in user mode returned
/// all the same (`docs/riscv-computer.md`, "Step 2 has begun").
pub(super) fn tentzhen_no_user_counters() {
    // SAFETY: writes one supervisor CSR, which governs only user mode's reads of the counters.
    unsafe { core::arch::asm!("csrw scounteren, zero", options(nostack)) };
}
