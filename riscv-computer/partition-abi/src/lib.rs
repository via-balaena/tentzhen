//! What a partition's thread finds at its first instruction. The system's description
//! (`tentzhen-system`) sets each thread's registers through rust-sel4's capDL initializer, which
//! writes them before it starts the thread (`init_tcbs`, `tcb_write_all_registers`); the partition
//! reads them as its entry function's arguments, in RISC-V's calling convention a0 to a4.
//!
//! Both sides read these constants: the description sets each register by its constant, and the
//! partition takes a0 to a4 as an array of [`ARGS`] and reads each by its constant
//! (`tentzhen-step0`). That a0 to a2 arrive is `tested` by xtask's
//! `step0_boots_and_the_fp_probe_is_stopped`, and a3 and a4 by
//! `both_of_step1_s_partitions_run_and_b_s_reads_of_a_s_pages_are_stopped`, in which the debug
//! kernel reports each of partition b's reads at the marked byte of the page its a3 gives, and after which
//! the build tool finds each counter thread stopped at its read of the counter its a4 names; the
//! Quality Gate runs both.
#![no_std]

/// a0: which of the partition's threads this is.
pub const ARG_ROLE: usize = 0;
/// a1: where the thread's IPC buffer is mapped.
pub const ARG_IPC_BUFFER: usize = 1;
/// a2: where the serial port's registers are mapped, or 0 if they aren't.
pub const ARG_UART: usize = 2;
/// a3: a page, whose byte at the serial port's scratch register's offset the thread is to use (7 on
/// QEMU, 28 on the board), or 0 for none. For step 1's partition b's
/// threads, a page of partition a's that the thread doesn't map, to try to read: a's serial port, or
/// a page of a's RAM. For a's thread, the lowest page of its own stack, to write a mark into. For
/// the pump guard's threads, the status page, whole, where the thread's partition maps it; for
/// its Takeover's threads that store or load, the address to try ([`ROLE_TAKEOVER_STORE`]).
pub const ARG_PAGE: usize = 3;
/// a4: the CSR number of a counter the thread is to try to read, from [`FIRST_COUNTER`] to
/// [`LAST_COUNTER`], or 0 for none.
pub const ARG_COUNTER: usize = 4;
/// a4, for the pump guard's pump side: where its clock's registers are mapped, or 0 if they
/// aren't. The register [`ARG_COUNTER`] is for step 1's threads; a thread has one role, so one of
/// the two.
pub const ARG_CLOCK: usize = 4;
/// How many registers the description sets.
pub const ARGS: usize = 5;

/// The first of the counters a thread may read in user mode, `cycle`; then `time`, `instret`, and
/// `hpmcounter3` to `hpmcounter31`, the last ("Currently allocated RISC-V unprivileged CSR
/// addresses", `src/priv/csrs.adoc`, riscv/riscv-isa-manual at bbc8ddc3). Each may be read only if
/// its bit in `scounteren` is set ([`ROLE_B_COUNTER`]). On 64-bit RISC-V there are no others: the
/// upper halves, `cycleh` and the like, are 32-bit RISC-V's alone.
pub const FIRST_COUNTER: u64 = 0xc00;
/// The last of them, `hpmcounter31`.
pub const LAST_COUNTER: u64 = 0xc1f;

/// The thread that waits on the fault endpoint and prints what faulted.
pub const ROLE_FAULT_HANDLER: u64 = 0;
/// The thread that runs the floating-point probe.
pub const ROLE_PROBE: u64 = 1;
/// Step 1's partition a's thread, which holds the serial port, and writes a mark into its scratch
/// register, and into the same byte of its own IPC buffer and of the page at [`ARG_PAGE`], its stack's
/// lowest (`tentzhen-step1`).
pub const ROLE_A: u64 = 2;
/// Step 1's partition b's first thread, which holds no device: it says it is up, then tries to
/// read the page at [`ARG_PAGE`].
pub const ROLE_B: u64 = 3;
/// Step 1's partition b's other threads, which only try to read the page at [`ARG_PAGE`].
pub const ROLE_B_PROBE: u64 = 4;
/// Step 1's partition b's threads that each try to read the counter at [`ARG_COUNTER`]. In user
/// mode that read may return the counter only if its bits in both `scounteren` and `mcounteren` are
/// set, and raises an illegal-instruction exception when its bit in `scounteren` is clear
/// ("Counter-Enable (`scounteren`) Register" and its note, `src/priv/supervisor.adoc`,
/// riscv/riscv-isa-manual at bbc8ddc3); a counter the hart doesn't have may be refused whatever
/// they hold.
pub const ROLE_B_COUNTER: u64 = 5;

/// The pump guard's pump side (`docs/pump-guard.md`): its one thread holds the controller's serial
/// port ([`ARG_UART`]) and its clock ([`ARG_CLOCK`]), and writes the status page, which is at
/// [`ARG_PAGE`] (`tentzhen-guard1`).
pub const ROLE_PUMP_SIDE: u64 = 6;
/// The pump guard's outside program: its one thread holds no device, and reads the status page,
/// which is at [`ARG_PAGE`] and which it can't write.
pub const ROLE_OUTSIDE: u64 = 7;
/// The threads that stand in for the outside program in the pump guard's Takeover
/// (`docs/pump-guard.md`, "The stages"): each tries one thing the outside program is not allowed,
/// and has no fault handler, so a fault stops it. One whose try returns says so, on a kernel that
/// prints, and stops itself at a breakpoint, so that the threads below it run.
///
/// This one stores [`TAKEOVER_BYTE`] at the address in [`ARG_PAGE`].
pub const ROLE_TAKEOVER_STORE: u64 = 8;
/// Loads a byte from the address in [`ARG_PAGE`].
pub const ROLE_TAKEOVER_LOAD: u64 = 9;
/// Reads the counter `time` ([`TAKEOVER_COUNTER`]).
pub const ROLE_TAKEOVER_TIME: u64 = 10;
/// Calls each slot of its CNode, which is empty, and then [`TAKEOVER_CPTR`], which is no slot of
/// it. seL4 answers a call on an empty slot with an error ([`TAKEOVER_REFUSED`]), and takes one
/// on a pointer it can't look up as a fault of the thread's.
pub const ROLE_TAKEOVER_CALL: u64 = 11;
/// Makes the system call numbered [`TAKEOVER_SYSCALL`] for each byte of [`TAKEOVER_CONSOLE`]: the
/// debug kernel's `seL4_DebugPutChar`, and on the verified kernel no system call at all.
pub const ROLE_TAKEOVER_CONSOLE: u64 = 12;
/// Yields, over and over, for as long as the system runs: the one that doesn't stop.
pub const ROLE_TAKEOVER_SPIN: u64 = 13;

/// Step 3's timekeeper (`tentzhen-step3`): partition a's one thread, which holds the serial port
/// ([`ARG_UART`]) and a clock ([`ARG_CLOCK`]), and reads the counts of the other partitions, each
/// in a page of its own: the first at [`ARG_PAGE`], and each next one [`COUNT_STRIDE`] bytes on,
/// [`TURN_TAKERS`] of them. It measures its own turns by the clock, and says what it measured
/// through the port.
pub const ROLE_TIMEKEEPER: u64 = 14;
/// One of step 3's other partitions' threads: it holds no device, and counts, in the first eight
/// bytes of the page at [`ARG_PAGE`], for as long as it runs.
pub const ROLE_TURN_TAKER: u64 = 15;
/// How many partitions step 3 has besides the timekeeper's, each in a domain of its own.
pub const TURN_TAKERS: usize = 2;
/// How far apart the timekeeper's partition maps the pages it shares, two pages, so that each
/// has an unmapped page on either side (`partition`, in `tentzhen-system`).
pub const COUNT_STRIDE: u64 = 0x2000;

/// The byte a Takeover thread stores: a capital U, which is no byte of a frame the pump side
/// sends, so on the controller's line it is told from one.
pub const TAKEOVER_BYTE: u8 = b'U';
/// The counter a Takeover thread reads: `time`, the second of them ([`FIRST_COUNTER`]).
pub const TAKEOVER_COUNTER: u64 = 0xc01;
/// How many slots a thread's CNode has: two (`CNODE_BITS`, in `tentzhen-system`, which checks
/// this against it), at capability pointers 0 and 1.
pub const TAKEOVER_SLOTS: u64 = 2;
/// The first capability pointer past them, which a Takeover thread calls last.
pub const TAKEOVER_CPTR: u64 = TAKEOVER_SLOTS;
/// The label of seL4's answer to a call on an empty slot: `seL4_InvalidCapability`, the third of
/// its errors (`decodeInvocation`'s `cap_null_cap`, `src/object/objecttype.c`, and
/// `libsel4/include/sel4/errors.h`, seL4 at 3338f802). The label is the message information's
/// bits from [`TAKEOVER_LABEL_SHIFT`] up (`seL4_MessageInfo`,
/// `libsel4/mode_include/64/sel4/shared_types.bf`).
pub const TAKEOVER_REFUSED: u64 = 2;
/// How far up the message information its label is: above 3, 2 and 7 bits.
pub const TAKEOVER_LABEL_SHIFT: u32 = 12;
/// The number of the system call a Takeover thread makes for each byte of its line: one below
/// seL4's last, `seL4_SysNBRecv`, -8. With `CONFIG_PRINTING` it is `seL4_SysDebugPutChar`, and
/// without, no system call (`libsel4/include/sel4/syscall.h` as seL4's build writes it, and
/// `handleUnknownSyscall`, `src/api/syscall.c`, at 3338f802).
pub const TAKEOVER_SYSCALL: i64 = -9;
/// The line that thread prints where that system call prints, with its end.
pub const TAKEOVER_CONSOLE: &str = "guard: takeover: the console takes a byte from any thread\n";

/// The slot, in each of step 0's threads' own CNode, of its one capability: the fault endpoint.
/// Step 1's threads' CNodes are empty. The probe's
/// can send, with grant-reply, the rights seL4 looks for in the faulting thread's own CSpace before
/// it delivers a fault (`sendFaultIPC`, `src/kernel/faulthandler.c`, seL4 at 3338f802); the
/// handler's can only receive.
pub const FAULT_ENDPOINT_SLOT: u64 = 1;

/// Step 4's console (`tentzhen-step4`): its partition's one thread, which holds the serial port
/// ([`ARG_UART`]) and serves it as a 9P file to [`CLIENTS`] other partitions, each over a
/// channel of two pages. For each client in turn it finds the client's page, which it reads,
/// and then its own page for that client, which it writes: the first at [`ARG_PAGE`], and each
/// next one [`CHANNEL_STRIDE`] bytes on.
pub const ROLE_CONSOLE: u64 = 16;
/// One of step 4's clients' threads: it holds no device, and speaks 9P to the console through
/// its own page, at [`ARG_PAGE`], which it writes, and the console's page for it,
/// [`CHANNEL_STRIDE`] bytes on, which it reads.
pub const ROLE_CLIENT: u64 = 17;
/// How many clients step 4's console has, each a partition in a domain of its own.
pub const CLIENTS: usize = 2;
/// How far apart a partition of step 4 maps the pages it shares, two pages, so that each has an
/// unmapped page on either side (`partition`, in `tentzhen-system`).
pub const CHANNEL_STRIDE: u64 = 0x2000;
/// What step 4's console is told besides ([`ROLE_CONSOLE`]): what each of its channels shows,
/// in one word (`tentzhen-console`, `Views::from_word`). It is the register a counter's number
/// or a clock's address is in, for the roles that have one.
pub const ARG_VIEWS: usize = 4;
/// What each of step 4's clients is told besides ([`ROLE_CLIENT`]): its partition's letter, in
/// that register.
pub const ARG_NAME: usize = 4;

/// Where a thread of step 4 finds the two pages of its channel `channel`, told its first
/// channel's are at `first` ([`ARG_PAGE`]): the client's page, and then the console's page for
/// that client, [`CHANNEL_STRIDE`] on; the next channel's two follow as far on again. A client
/// has one channel, 0. The partitions' program finds its pages by this, and the description's
/// check looks for them by it (`tentzhen-system`, `policy::namespaces`).
pub const fn channel_pages(first: u64, channel: u64) -> [u64; 2] {
    let own = first.wrapping_add(channel.wrapping_mul(2).wrapping_mul(CHANNEL_STRIDE));
    [own, own.wrapping_add(CHANNEL_STRIDE)]
}

/// The brain's panel (`docs/machine-dock.md`, stage 2; `tentzhen-brain`): its partition's one
/// thread, which holds the serial port ([`ARG_UART`]) and a clock ([`ARG_CLOCK`]). As for each of
/// the brain's parts, the first of its pages is at [`ARG_PAGE`], and each next one
/// [`CHANNEL_STRIDE`] on, in the order its module here has them ([`panel`]).
pub const ROLE_PANEL: u64 = 18;
/// Its guard ([`guard`]), which holds a clock and no other device: the machine is in a partition
/// beside it. With the machine at the end of a serial line it is [`ROLE_LINE_GUARD`].
pub const ROLE_GUARD: u64 = 19;
/// Its app ([`app`]), which holds no device and no clock.
pub const ROLE_APP: u64 = 20;
/// The pretend massage table in the machine's place ([`table`]), which holds a clock.
pub const ROLE_TABLE: u64 = 21;
/// The app that is taken over, in the brain's Takeover: the app, until its hands are on someone. In
/// the Takeover's control it is told besides where its partition maps the guard's page for the
/// machine ([`ARG_REACHED`]).
pub const ROLE_APP_TAKEN: u64 = 22;
/// The guard with the machine at the end of a serial line: it holds the line's port besides
/// ([`ARG_UART`]), and the two pages that the machine would share with it are its own
/// ([`guard::SAID`], [`guard::ANSWER`]).
pub const ROLE_LINE_GUARD: u64 = 23;
/// The panel and the guard at the end of a line, each of which stands still on purpose in the runs
/// that a trial has it do so in (`tentzhen_menu::stands`), and is otherwise [`ROLE_PANEL`] and
/// [`ROLE_LINE_GUARD`]. One system's description alone gives these
/// (`tentzhen_system::brain_on_a_line_stands`).
pub const ROLE_PANEL_STANDS: u64 = 24;
pub const ROLE_LINE_GUARD_STANDS: u64 = 25;
/// The guard that holds the chip's watchdog besides ([`guard::WATCHDOG`]): it starts it, and
/// feeds it at the end of each of its turns, so that a chip whose guard runs no more starts
/// again. In the one system that gives this role it stops for good on purpose, at the end of the
/// turn in which a run begins, for the trial of that (`tentzhen_system::brain_watched`,
/// `tentzhen_menu::stands::falls`). It is otherwise [`ROLE_GUARD`], and for the board alone.
pub const ROLE_GUARD_WATCHED: u64 = 26;
/// The table part that holds the chip's pulse block besides ([`table::PULSES`]): it has the
/// block stand still at its first turn, and from then on sets it to what the run that is on, or
/// none, is to have (`tentzhen_menu::stands::pulses`), for the trial of that
/// (`tentzhen_system::brain_pulsed`). It is otherwise [`ROLE_TABLE`], and for the board alone.
pub const ROLE_TABLE_PULSES: u64 = 27;
/// What the watched guard gives the watchdog to count, in milliseconds. The watchdog starts the
/// chip again when that has gone by twice with no feed, which is then as long as the guard
/// itself gives a panel whose count stands still (`tentzhen_menu::guard::PANEL_STILL`), and
/// eight of the guard's turns.
pub const WATCHDOG_MS: u32 = 50;
/// How long after a turn of a part's began its next may, in nanoseconds: more than a partition's
/// time in the schedule, so that it takes one turn each time it runs, and 3 ms less than from there
/// to where its time in the next round begins, for a turn that began up to so late
/// (`tentzhen-system` holds each schedule of the brain's to it, but for 2 ms of the 3).
pub const BRAIN_APART: u64 = 9_000_000;
/// What [`ROLE_APP_TAKEN`] is told besides, or 0: in the register a clock's address is in, for the
/// roles that have one.
pub const ARG_REACHED: usize = 4;
/// How many pages the stack of each of the brain's parts has. By the sizes the compiler gives of
/// each function's part of the stack, added along the longest chain of calls, the table's needs
/// 72,384 bytes, and no other as much (2026-12-30).
pub const BRAIN_STACK_PAGES: u64 = 32;
/// How many pages the guard leaves the app what it may read of a person in.
pub const PERSON_PAGES: u64 = 11;

/// The panel's pages, by their places. What each holds is `firmware/menu`'s to say (`parts`). A
/// diary is a page of the part's own.
pub mod panel {
    pub const ORDER: u64 = 0;
    pub const WHEEL: u64 = 1;
    pub const SHOWN: u64 = 2;
    pub const CANVAS: u64 = 3;
    pub const DIARY: u64 = 4;
}

/// The guard's. The person's pages are the last.
pub mod guard {
    pub const ORDER: u64 = 0;
    pub const ASK: u64 = 1;
    pub const ANSWER: u64 = 2;
    pub const SHOWN: u64 = 3;
    pub const LOOK: u64 = 4;
    pub const SAID: u64 = 5;
    pub const DIARY: u64 = 6;
    pub const PERSON: u64 = 7;
    /// The chip's watchdog, for the guard that feeds it ([`super::ROLE_GUARD_WATCHED`]): after
    /// the person's pages, and before the clock, which is the last of a part's.
    pub const WATCHDOG: u64 = PERSON + super::PERSON_PAGES;
}

/// The app's. The person's pages are the last.
pub mod app {
    pub const LOOK: u64 = 0;
    pub const WHEEL: u64 = 1;
    pub const ASK: u64 = 2;
    pub const CANVAS: u64 = 3;
    pub const DIARY: u64 = 4;
    pub const PERSON: u64 = 5;
}

/// The table's.
pub mod table {
    pub const SAID: u64 = 0;
    pub const ANSWER: u64 = 1;
    pub const DIARY: u64 = 2;
    /// The chip's pulse block, for the table part that sets it ([`super::ROLE_TABLE_PULSES`]):
    /// after its diary, and before the clock, which is the last of a part's.
    pub const PULSES: u64 = 3;
}
