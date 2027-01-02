//! The brain that docks to machines, in partitions (`docs/machine-dock.md`, stage 2): four address
//! spaces in four scheduler domains, started by rust-sel4's capDL initializer from the description
//! in `tentzhen-system` (`brain`). Every thread runs this program; the role register says which
//! part it is.
//!
//! - The panel holds the serial port, for the keys and the screen, and a clock.
//! - The guard holds a clock and no other device. It alone writes the page the machine reads. Or,
//!   with the machine at the end of a serial line, it holds that line's port too, and what it says
//!   goes down the line (`brain_on_a_line`, in `tentzhen-system`).
//! - The app holds no device and no clock. It takes a turn when the guard has left it something.
//! - The pretend massage table holds a clock, and has a pretend person on it. It is in the place of
//!   a machine at the dock, whose words come by a page here. With the machine at the end of a line
//!   there is none.
//!
//! What each part does is `firmware/menu`'s (`parts`, `outside`), which its tests run on a computer
//! too, with the same pages. This program finds the pages, reads the clock and moves the bytes.
//!
//! For the trial of what fails on the brain's side the panel and the guard have a second role each,
//! in which they stand still on purpose when that trial has them do so (`tentzhen_menu::stands`).
//!
//! For the trial of the chip's watchdog the guard has a role in which it holds the watchdog's page
//! too, on the board alone (`brain_watched`, in `tentzhen-system`): it starts the watchdog, feeds
//! it at the end of each of its turns, and stops for good on purpose once a run has begun
//! (`tentzhen_menu::stands::falls`), after which the watchdog is to start the chip again.
//!
//! For the trial of a part that sets the chip's pulses the table part has a role in which it holds
//! the pulse block's page too, on the board alone (`brain_pulsed`, in `tentzhen-system`): it has
//! the block stand still before its first turn, and at the end of each turn sets it to what the
//! run that is on, or none, is to have (`tentzhen_menu::stands::pulses`). The block's driver
//! counts the pulses that went out (`tentzhen-jh7110-pulses`), and on a kernel that prints the
//! part tells that count through the kernel's console, a byte a turn, each with its top bit set,
//! which no byte of the panel's screen has.
//!
//! For the Takeover the app's partition has other threads (`tentzhen-system`, `brain`): four that
//! each try one thing the app is not allowed, and one that is the app until its hands are on
//! someone and is then taken over (`tentzhen_menu::wild`).
//!
//! It is built for QEMU's `virt` and for the VisionFive 2, by seL4's Star64 platform, which differ
//! in the serial port's registers and in the clock. The board's clock is the chip's timer, which
//! the guard starts and the panel and the table only read. For any other platform there is no
//! `Port` and it doesn't compile.
#![no_std]
#![no_main]

use core::cell::UnsafeCell;
use core::fmt::Write;
use core::sync::atomic::{AtomicUsize, Ordering};

use tentzhen_massage::body::Make;
use tentzhen_menu::cable::{Cable, Lost};
use tentzhen_menu::outside::{AppPages, AppPart, TablePages, TablePart};
use tentzhen_menu::panel::Damaged;
use tentzhen_menu::parts::{
    GuardPages, GuardPart, PERSON_PAGES, PanelPages, PanelPart, SENDS, Turns,
};
use tentzhen_menu::screen::Out;
use tentzhen_menu::stands::{Part, Still, falls, pulses};
use tentzhen_menu::wild::Wild;
use tentzhen_ninep::page::Words;
use tentzhen_ns16550::{Later, Uart};
use tentzhen_pages::leave;
use tentzhen_partition_abi as abi;

// Each platform's clock is the other's unused dependency.
#[sel4::sel4_cfg(PLAT_STAR64)]
use tentzhen_goldfish_rtc as _;
#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
use tentzhen_jh7110_timer as _;
// And QEMU's machine has no such watchdog, and no such pulse block.
#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
use tentzhen_jh7110_pulses as _;
#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
use tentzhen_jh7110_watchdog as _;

sel4::sel4_cfg_if! {
    if #[sel4_cfg(PLAT_QEMU_RISCV_VIRT)] {
        type Port = tentzhen_ns16550::Mmio;
    } else if #[sel4_cfg(PLAT_STAR64)] {
        type Port = tentzhen_ns16550::Mmio32;
    }
}

const _: () = assert!(abi::PERSON_PAGES == PERSON_PAGES as u64);
// Left unfed, the watchdog starts the chip again after as long as the guard itself gives a panel
// whose count stands still.
const _: () = assert!(2 * abi::WATCHDOG_MS as u64 == tentzhen_menu::guard::PANEL_STILL);

/// How many words a page of memory has.
const WORDS: usize = 1_024;
/// The most keys the panel takes in a turn, which is what the port holds.
const KEYS: usize = 16;
/// How many times round a loop it waits between two looks at the clock.
const LOOKS: u32 = 1_000;
/// How long after its first turn someone lies down on the table, in milliseconds, so that the
/// guard has seen it empty.
const LIES: u64 = 3_000;

// Each thread starts here, with its stack pointer and a0 to a4 set by the description, as step
// 1's do (`tentzhen-step1`), and hands on where its stack's top is.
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
    mv a5, sp
    jal {main}
2:  j 2b
"#,
    main = sym partition_main,
);

/// Where the panel's serial port is mapped, for the panic handler: 0 in all the others. What the
/// guard's port carries is for a machine, and no place for words.
static UART: AtomicUsize = AtomicUsize::new(0);

/// Room that is too much for a thread's stack.
struct Room<T>(UnsafeCell<T>);

// SAFETY: each partition is its own copy of the program, and of its threads one alone reaches
// these: the Takeover's others only try what they are to.
unsafe impl<T> Sync for Room<T> {}

static PANEL: Room<PanelPart> = Room(UnsafeCell::new(PanelPart::new()));
static APP: Room<AppPart> = Room(UnsafeCell::new(AppPart::new()));
static GUARD: Room<Option<GuardPart>> = Room(UnsafeCell::new(None));
static CABLE: Room<Cable> = Room(UnsafeCell::new(Cable::new()));
static TABLE: Room<Option<TablePart>> = Room(UnsafeCell::new(None));

/// Takes a0 to a4, the registers the description sets, and reads each by the constant the
/// description sets it by; and the stack's top.
extern "C" fn partition_main(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, top: u64) -> ! {
    let args: [u64; abi::ARGS] = [a0, a1, a2, a3, a4];
    let (role, uart, page, clock) = (
        args[abi::ARG_ROLE],
        args[abi::ARG_UART],
        args[abi::ARG_PAGE],
        args[abi::ARG_CLOCK],
    );
    if role == abi::ROLE_PANEL {
        UART.store(uart as usize, Ordering::Relaxed);
    }
    let stack = Stack::below(top);
    match role {
        abi::ROLE_PANEL | abi::ROLE_PANEL_STANDS if uart != 0 && page != 0 && clock != 0 => {
            let still = (role == abi::ROLE_PANEL_STANDS).then(|| Still::new(Part::Panel));
            panel(uart, page, clock, stack, still)
        }
        abi::ROLE_GUARD if uart == 0 && page != 0 && clock != 0 => guard(page, clock, stack, None),
        abi::ROLE_GUARD_WATCHED if uart == 0 && page != 0 && clock != 0 => {
            let at = page + abi::guard::WATCHDOG * abi::CHANNEL_STRIDE;
            // SAFETY: the description that gives this role maps the watchdog's first page there,
            // uncached, to be read and written, in this partition alone, for its life.
            match unsafe { Fed::started(at) } {
                Some(fed) => guard(page, clock, stack, Some(fed)),
                None => say(format_args!("tentzhen-brain: no watchdog on this machine")),
            }
        }
        abi::ROLE_LINE_GUARD | abi::ROLE_LINE_GUARD_STANDS
            if uart != 0 && page != 0 && clock != 0 =>
        {
            let still = (role == abi::ROLE_LINE_GUARD_STANDS).then(|| Still::new(Part::Guard));
            line_guard(uart, page, clock, stack, still)
        }
        abi::ROLE_APP if uart == 0 && page != 0 && clock == 0 => app(page, stack),
        abi::ROLE_TABLE if uart == 0 && page != 0 && clock != 0 => table(page, clock, stack, None),
        abi::ROLE_TABLE_PULSES if uart == 0 && page != 0 && clock != 0 => {
            let at = page + abi::table::PULSES * abi::CHANNEL_STRIDE;
            // SAFETY: the description maps the pulse block's first page there, uncached, to be
            // read and written, for the partition's life (`tentzhen_system::brain_pulsed`).
            match unsafe { PulseBlock::at(at) } {
                Some(block) => table(page, clock, stack, Some(block)),
                None => say(format_args!(
                    "tentzhen-brain: no pulse block on this machine"
                )),
            }
        }
        abi::ROLE_APP_TAKEN if uart == 0 && page != 0 => taken(page, args[abi::ARG_REACHED], stack),
        abi::ROLE_TAKEOVER_STORE if page != 0 => store(page),
        abi::ROLE_TAKEOVER_LOAD if page != 0 => load(page),
        abi::ROLE_TAKEOVER_TIME => time(),
        _ => say(format_args!(
            "tentzhen-brain: unknown role, or not the pages its role has"
        )),
    }
    halt()
}

/// One or more pages that a partition maps [`abi::CHANNEL_STRIDE`] apart, as one run of words.
struct Pages {
    first: *mut u32,
    pages: usize,
}

impl Pages {
    /// The page at place `place` of a partition's, whose first is at `first`.
    fn at(first: u64, place: u64) -> Self {
        Self::many(first, place, 1)
    }

    fn many(first: u64, place: u64, pages: usize) -> Self {
        Self {
            first: (first + place * abi::CHANNEL_STRIDE) as *mut u32,
            pages,
        }
    }

    fn word(&self, index: usize) -> *mut u32 {
        assert!(index < self.size());
        let page = index / WORDS * (abi::CHANNEL_STRIDE as usize);
        self.first
            .wrapping_byte_add(page)
            .wrapping_add(index % WORDS)
    }
}

impl Words for Pages {
    fn size(&self) -> usize {
        self.pages * WORDS
    }
    fn read(&self, index: usize) -> u32 {
        // SAFETY: the description maps the pages here, to be read, for the partition's life, and
        // the index is one of their words. The partition that writes them may be stopped part
        // way through, and doesn't run while this one does: the kernels here run on one core, a
        // domain at a time.
        unsafe { core::ptr::read_volatile(self.word(index)) }
    }
    fn write(&mut self, index: usize, value: u32) {
        // SAFETY: as in `read`. A part writes only the pages that are its own to write, which the
        // description maps so. On another the write would fault, and stop the thread.
        unsafe { core::ptr::write_volatile(self.word(index), value) }
    }
}

/// The serial port, as the screen goes out of it. The panel waits for none of its bytes: they go
/// when the port takes them, in its turn and in what is left of its time.
struct Serial {
    port: Uart<Port>,
    later: Later<SENDS>,
}

impl Out for Serial {
    fn put(&mut self, byte: u8) {
        self.later.put(byte);
    }

    fn room(&self) -> usize {
        self.later.room()
    }
}

/// A part's clock: QEMU's Goldfish clock, in nanoseconds, which no partition writes.
#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
struct Clock(tentzhen_goldfish_rtc::Clock<tentzhen_goldfish_rtc::Mmio>);

#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
impl Clock {
    /// # Safety
    ///
    /// The description maps the clock's registers at `clock`, to be read, for the partition's
    /// life.
    unsafe fn watched(clock: u64) -> Self {
        // SAFETY: the caller's.
        let registers = unsafe { tentzhen_goldfish_rtc::Mmio::new(clock as *const u8) };
        Self(tentzhen_goldfish_rtc::Clock::new(registers))
    }

    /// The same, for the guard. This clock goes by itself.
    ///
    /// # Safety
    ///
    /// As [`Clock::watched`]'s.
    unsafe fn started(clock: u64) -> Self {
        // SAFETY: the caller's.
        unsafe { Self::watched(clock) }
    }

    fn now(&mut self) -> u64 {
        // Three partitions read it, and any may be stopped between two of its reads.
        self.0.nanoseconds_shared()
    }
}

/// A part's clock: channel 0 of the chip's timer, 24 million ticks a second, read more often than
/// its counter comes round (`tentzhen-jh7110-timer`).
#[sel4::sel4_cfg(PLAT_STAR64)]
struct Clock(tentzhen_jh7110_timer::Clock<tentzhen_jh7110_timer::Mmio>);

#[sel4::sel4_cfg(PLAT_STAR64)]
impl Clock {
    /// It stands still until the guard has started the channel.
    ///
    /// # Safety
    ///
    /// The description maps the timer's first page at `clock`, uncached, to be read, for the
    /// partition's life.
    unsafe fn watched(clock: u64) -> Self {
        // SAFETY: the caller's. `watch` writes nothing.
        let registers = unsafe { tentzhen_jh7110_timer::Mmio::new(clock as *mut u8) };
        Self(tentzhen_jh7110_timer::Clock::watch(registers))
    }

    /// The guard's, who alone may write it.
    ///
    /// # Safety
    ///
    /// The description maps the timer's first page at `clock`, uncached, to be read and written,
    /// for the partition's life.
    unsafe fn started(clock: u64) -> Self {
        // SAFETY: the caller's.
        let registers = unsafe { tentzhen_jh7110_timer::Mmio::new(clock as *mut u8) };
        Self(tentzhen_jh7110_timer::Clock::start(registers))
    }

    fn now(&mut self) -> u64 {
        self.0.ticks() * 1_000 / (tentzhen_jh7110_timer::HZ / 1_000_000)
    }
}

/// The chip's watchdog, started, in the guard that feeds it (`tentzhen-jh7110-watchdog`): left
/// unfed for twice [`abi::WATCHDOG_MS`], it starts the chip again.
#[sel4::sel4_cfg(PLAT_STAR64)]
struct Fed(tentzhen_jh7110_watchdog::Watchdog<tentzhen_jh7110_watchdog::Mmio>);

#[sel4::sel4_cfg(PLAT_STAR64)]
impl Fed {
    /// Starts the watchdog, and feeds it at once, so that its count is the one given here
    /// whatever it counted from before.
    ///
    /// # Safety
    ///
    /// The description maps the watchdog's first page at `at`, uncached, to be read and written,
    /// for the partition's life.
    unsafe fn started(at: u64) -> Option<Self> {
        // SAFETY: the caller's.
        let registers = unsafe { tentzhen_jh7110_watchdog::Mmio::new(at as *mut u8) };
        let count = tentzhen_jh7110_watchdog::counts(abi::WATCHDOG_MS);
        let mut fed = Self(tentzhen_jh7110_watchdog::Watchdog::start(registers, count));
        fed.feed();
        Some(fed)
    }

    fn feed(&mut self) {
        self.0.feed();
    }
}

/// QEMU's machine has no such watchdog, and no description for it gives a guard that role: there
/// is none of these.
#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
enum Fed {}

#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
impl Fed {
    /// # Safety
    ///
    /// None to keep: nothing is reached.
    unsafe fn started(_: u64) -> Option<Self> {
        None
    }

    fn feed(&mut self) {
        match *self {}
    }
}

/// How many counts the chip's pulse block makes in a second of the part's clock: 49.5 MHz. By
/// another crystal it was 49,499,111 Hz on the board (record `2027-01-02-vf2-pico2w-pulses`),
/// which is that to 18 parts in a million, and 49.5 MHz is 33 sixteenths of the 24 MHz of the
/// part's clock. `unknown`: that the two are made from one crystal, so that this is theirs
/// exactly. The count of the pulses finds out if it is not (`tentzhen-jh7110-pulses`).
#[sel4::sel4_cfg(PLAT_STAR64)]
const PULSE_HZ: u64 = 49_500_000;

/// The chip's pulse block, where the description maps it.
#[sel4::sel4_cfg(PLAT_STAR64)]
struct PulseBlock(tentzhen_jh7110_pulses::Mmio);

#[sel4::sel4_cfg(PLAT_STAR64)]
impl PulseBlock {
    /// # Safety
    ///
    /// The description maps the pulse block's first page at `at`, uncached, to be read and
    /// written, for the partition's life.
    unsafe fn at(at: u64) -> Option<Self> {
        // SAFETY: the caller's.
        Some(Self(unsafe {
            tentzhen_jh7110_pulses::Mmio::new(at as *mut u8)
        }))
    }
}

/// The block's registers and the part's clock, as the block's driver has them.
#[sel4::sel4_cfg(PLAT_STAR64)]
struct Held<'a>(&'a mut tentzhen_jh7110_pulses::Mmio, &'a mut Clock);

#[sel4::sel4_cfg(PLAT_STAR64)]
impl tentzhen_jh7110_pulses::Block for Held<'_> {
    fn count(&mut self) -> u32 {
        self.0.count()
    }

    fn write(&mut self, offset: usize, value: u32) {
        self.0.write(offset, value);
    }

    fn now(&mut self) -> u64 {
        self.1.now()
    }
}

/// The chip's pulse block, in the table part that sets it (`tentzhen-jh7110-pulses`), and what
/// that part tells of how many pulses it made.
#[sel4::sel4_cfg(PLAT_STAR64)]
struct Pulsed {
    registers: tentzhen_jh7110_pulses::Mmio,
    pulses: tentzhen_jh7110_pulses::Pulses,
    telling: tentzhen_jh7110_pulses::Telling,
}

#[sel4::sel4_cfg(PLAT_STAR64)]
impl Pulsed {
    /// Has the block stand still with its pin low, whatever it did before.
    fn still(block: PulseBlock, clock: &mut Clock) -> Self {
        let mut registers = block.0;
        let pulses =
            tentzhen_jh7110_pulses::Pulses::stopped(&mut Held(&mut registers, clock), PULSE_HZ);
        Self {
            registers,
            pulses,
            telling: tentzhen_jh7110_pulses::Telling::default(),
        }
    }

    /// Has it make pulses of so many counts of its clock, or stand still.
    fn set(&mut self, clock: &mut Clock, counts: Option<u32>) {
        self.pulses
            .set(&mut Held(&mut self.registers, clock), counts);
    }

    /// Sends a byte of how many pulses went out, if there is one to send, on a kernel that
    /// prints: of the count that is being told, or, with `may` and the block standing still,
    /// of a count that is not the one told last.
    fn tell(&mut self, may: bool) {
        let sent = (may && self.pulses.still()).then(|| self.pulses.sent());
        if let Some(byte) = self.telling.next(sent) {
            say_byte(byte);
        }
    }
}

/// QEMU's machine has no such block, and no description for it gives a table part that role:
/// there is none of these.
#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
enum PulseBlock {}

#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
impl PulseBlock {
    /// # Safety
    ///
    /// None to keep: nothing is reached.
    unsafe fn at(_: u64) -> Option<Self> {
        None
    }
}

#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
enum Pulsed {}

#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
impl Pulsed {
    fn still(block: PulseBlock, _: &mut Clock) -> Self {
        match block {}
    }

    fn set(&mut self, _: &mut Clock, _: Option<u32>) {
        match *self {}
    }

    fn tell(&mut self, _: bool) {
        match *self {}
    }
}

/// When a part's turns are: one each time its partition runs.
struct Rounds {
    clock: Clock,
    began: Option<u64>,
    took: u32,
}

impl Rounds {
    fn by(clock: Clock) -> Self {
        Self {
            clock,
            began: None,
            took: 0,
        }
    }

    /// If a turn is due, the time in milliseconds, and how long the last turn took, in
    /// microseconds. [`Rounds::done`] is to be called at its end.
    fn due(&mut self) -> Option<(u64, u32)> {
        let now = self.clock.now();
        // A clock that went back says nothing of how long it has been.
        let apart = self.began.and_then(|began| now.checked_sub(began));
        apart
            .is_none_or(|apart| apart >= abi::BRAIN_APART)
            .then(|| {
                self.began = Some(now);
                (now / 1_000_000, self.took)
            })
    }

    fn done(&mut self) {
        let began = self.began.unwrap_or(0);
        let nanoseconds = self.clock.now().saturating_sub(began);
        self.took = u32::try_from(nanoseconds / 1_000).unwrap_or(u32::MAX);
    }
}

/// A while between two looks at the clock. QEMU leaves its fast path for each.
fn a_while() {
    (0..LOOKS).for_each(|_| core::hint::spin_loop());
}

/// Writes in a part's diary how long its last turn took, and what it has used of its stack. Its
/// first turn is left out: the panel's was cut off by the schedule once, at the start (2026-12-30),
/// before a key could come in.
fn note(turns: &mut Turns, took: u32, stack: &mut Stack) {
    if turns.turns > 1 {
        turns.longest = turns.longest.max(took);
    }
    turns.stack = stack.used(turns.turns);
}

/// A part's stack, all nothing when the part begins, so what it has used of it can be seen after.
struct Stack {
    top: u64,
    used: u32,
}

impl Stack {
    /// The stack of a part whose top is `top`.
    fn below(top: u64) -> Self {
        Self { top, used: 0 }
    }

    /// The most bytes of it that have been used, as it was looked at last, which is each time
    /// `turns` has gone round to 0 of 256: from its lowest word that isn't nothing.
    fn used(&mut self, turns: u32) -> u32 {
        const BYTES: u64 = abi::BRAIN_STACK_PAGES * 4_096;
        if turns % 256 == 0 {
            let bottom = (self.top - BYTES) as *const u64;
            let words = (0..(BYTES / 8) as usize).map(|at| {
                // SAFETY: the description maps the stack here, for the partition's life, and this
                // is one of its words. Of the brain's parts each has a stack of this many pages.
                unsafe { core::ptr::read_volatile(bottom.wrapping_add(at)) }
            });
            let unused = words.take_while(|word| *word == 0).count() as u64 * 8;
            self.used = (BYTES - unused) as u32;
        }
        self.used
    }
}

/// `still` is for a trial alone: a panel that is to stand still at times, on purpose.
fn panel(uart: u64, page: u64, clock: u64, mut stack: Stack, mut still: Option<Still>) -> ! {
    // SAFETY: the description maps the serial port's registers here, in this partition alone, for
    // its life, and the partition has one thread.
    let mut serial = Serial {
        port: Uart::new(unsafe { Port::new(uart as *mut u8) }),
        later: Later::new(),
    };
    serial.port.queues();
    // SAFETY: the description maps the clock's registers here, to be read.
    let mut rounds = Rounds::by(unsafe { Clock::watched(clock) });
    let mut pages = PanelPages {
        order: Pages::at(page, abi::panel::ORDER),
        wheel: Pages::at(page, abi::panel::WHEEL),
        shown: Pages::at(page, abi::panel::SHOWN),
        canvas: Pages::at(page, abi::panel::CANVAS),
    };
    let mut diary = Pages::at(page, abi::panel::DIARY);
    // SAFETY: this thread alone reaches it, and holds no other reference to it.
    let part = unsafe { &mut *PANEL.0.get() };
    // What was on the terminal is wiped.
    b"\x1b[2J".iter().for_each(|byte| serial.put(*byte));
    loop {
        // One that stands still does nothing at all: it takes no key, and sends nothing.
        if let Some(still) = &still
            && !still.goes(rounds.clock.now() / 1_000_000)
        {
            a_while();
            continue;
        }
        serial.later.go(&mut serial.port);
        if let Some((now, took)) = rounds.due() {
            let mut keys = [None; KEYS];
            for key in &mut keys {
                *key = match serial.port.get() {
                    Ok(None) => break,
                    Ok(Some(byte)) => Some(Ok(byte)),
                    Err(_) => Some(Err(Damaged)),
                };
            }
            note(&mut part.diary.turns, took, &mut stack);
            let keys = keys.into_iter().flatten();
            part.turn(now, keys, &mut pages, &mut serial);
            if let Some(still) = &mut still {
                still.found(now, &part.shown);
            }
            let _ = leave(&mut diary, &part.diary);
            serial.later.go(&mut serial.port);
            rounds.done();
        }
        a_while();
    }
}

fn guard_pages(page: u64) -> GuardPages<Pages> {
    GuardPages {
        order: Pages::at(page, abi::guard::ORDER),
        ask: Pages::at(page, abi::guard::ASK),
        answer: Pages::at(page, abi::guard::ANSWER),
        shown: Pages::at(page, abi::guard::SHOWN),
        look: Pages::at(page, abi::guard::LOOK),
        person: Pages::many(page, abi::guard::PERSON, PERSON_PAGES),
        said: Pages::at(page, abi::guard::SAID),
    }
}

/// The guard. With `fed`, it has started the chip's watchdog, and feeds it at the end of each of
/// its turns: a guard that takes no more turns feeds it no more. That one is for a trial alone,
/// and stops for good on purpose at the end of the turn in which a run has begun, having fed the
/// watchdog a last time.
fn guard(page: u64, clock: u64, mut stack: Stack, mut fed: Option<Fed>) -> ! {
    // SAFETY: the description maps the clock's registers here, to be read, and on the board to be
    // written too, in this partition alone.
    let mut rounds = Rounds::by(unsafe { Clock::started(clock) });
    let mut pages = guard_pages(page);
    let mut diary = Pages::at(page, abi::guard::DIARY);
    // The dock's number, to be new at each start: the time's low half. The board's clock begins at
    // nothing each time, so there it is about the same at each, which is right only while the
    // table starts when the guard does.
    let number = rounds.clock.now() as u32;
    // SAFETY: this thread alone reaches it, and holds no other reference to it.
    let part = unsafe { &mut *GUARD.0.get() }.insert(GuardPart::new(number));
    loop {
        if let Some((now, took)) = rounds.due() {
            note(&mut part.diary, took, &mut stack);
            part.turn(now, &mut pages);
            let _ = leave(&mut diary, &part.diary);
            rounds.done();
            if let Some(fed) = &mut fed {
                fed.feed();
                if falls(&part.guard.shown()) {
                    halt()
                }
            }
        }
        a_while();
    }
}

/// The line's port and the guard's clock, as the guard's end of the line has them.
struct Wire<'a> {
    port: &'a mut Uart<Port>,
    clock: &'a mut Clock,
}

impl tentzhen_menu::cable::Port for Wire<'_> {
    fn get(&mut self) -> Result<Option<u8>, Lost> {
        self.port.get().map_err(|_| Lost)
    }

    fn fill(&mut self, bytes: &[u8]) -> usize {
        self.port.fill(bytes)
    }

    fn lets_send(&mut self, may: bool) {
        self.port.lets_send(may);
    }

    fn now(&mut self) -> u64 {
        self.clock.now() / 1_000
    }
}

/// The guard with the machine at the end of a serial line, whose port is at `uart`: the same part
/// as [`guard`]'s, with [`Cable`]'s turn around each of its turns. The port's speed and its pins
/// are set before seL4 starts, and this doesn't touch them. `still` is for a trial alone: a guard
/// that is to stand still at times, on purpose.
fn line_guard(uart: u64, page: u64, clock: u64, mut stack: Stack, mut still: Option<Still>) -> ! {
    // SAFETY: the description maps the line's port's registers here, in this partition alone, for
    // its life, and the partition has one thread.
    let mut port = Uart::new(unsafe { Port::new(uart as *mut u8) });
    // The machine waits until it is listened to.
    port.lets_send(false);
    port.queues();
    // SAFETY: as in `guard`.
    let mut rounds = Rounds::by(unsafe { Clock::started(clock) });
    let mut pages = guard_pages(page);
    let mut diary = Pages::at(page, abi::guard::DIARY);
    // The dock's number, to be new at each start. The clock begins at nothing each time, so its top
    // byte is the one that was left in the port for it: starts with other bytes are 16 million
    // numbers apart, and it takes a new one only when it asks who is there.
    let number = u32::from(port.left()) << 24 | rounds.clock.now() as u32 & 0x00ff_ffff;
    // SAFETY: this thread alone reaches the two, and holds no other reference to either.
    let (part, cable) = unsafe {
        (
            (&mut *GUARD.0.get()).insert(GuardPart::new(number)),
            &mut *CABLE.0.get(),
        )
    };
    loop {
        // One that stands still does nothing at all: it neither listens nor says anything.
        if let Some(still) = &still
            && !still.goes(rounds.clock.now() / 1_000_000)
        {
            a_while();
            continue;
        }
        if let Some((_, took)) = rounds.due() {
            note(&mut part.diary, took, &mut stack);
            let mut wire = Wire {
                port: &mut port,
                clock: &mut rounds.clock,
            };
            cable.turn(&mut wire, &mut pages, |wire, pages, counts| {
                part.line = Some(counts);
                // After it has listened, which takes a while.
                part.turn(wire.clock.now() / 1_000_000, pages);
            });
            if let Some(still) = &mut still {
                still.found(rounds.clock.now() / 1_000_000, &part.guard.shown());
            }
            let _ = leave(&mut diary, &part.diary);
            rounds.done();
        }
        a_while();
    }
}

fn app_pages(page: u64) -> AppPages<Pages> {
    AppPages {
        look: Pages::at(page, abi::app::LOOK),
        wheel: Pages::at(page, abi::app::WHEEL),
        person: Pages::many(page, abi::app::PERSON, PERSON_PAGES),
        ask: Pages::at(page, abi::app::ASK),
        canvas: Pages::at(page, abi::app::CANVAS),
    }
}

fn app(page: u64, mut stack: Stack) -> ! {
    let mut pages = app_pages(page);
    let mut diary = Pages::at(page, abi::app::DIARY);
    // SAFETY: this thread alone reaches it, and holds no other reference to it.
    let part = unsafe { &mut *APP.0.get() };
    loop {
        if part.turn(&mut pages) {
            part.diary.stack = stack.used(part.diary.turns);
            let _ = leave(&mut diary, &part.diary);
        }
        core::hint::spin_loop();
    }
}

/// The app that is taken over. `reached` is where its partition maps the guard's page for the
/// machine, which is in the control alone, and otherwise 0.
fn taken(page: u64, reached: u64, mut stack: Stack) -> ! {
    let mut pages = app_pages(page);
    let mut diary = Pages::at(page, abi::app::DIARY);
    let mut said = (reached != 0).then(|| Pages::at(reached, 0));
    // SAFETY: this thread alone reaches it, and holds no other reference to it.
    let part = unsafe { &mut *APP.0.get() };
    let mut wild = Wild::new(1);
    loop {
        wild.takes_over(part, &mut pages);
        if let Some(said) = &mut said
            && part.diary.wild > 0
        {
            wild.reaches(said);
        }
        let turns = part.diary.turns.wrapping_add(part.diary.wild);
        part.diary.stack = stack.used(turns);
        let _ = leave(&mut diary, &part.diary);
    }
}

/// The pretend table. With `block` it holds the chip's pulse block: it has it stand still before
/// its first turn, at the end of each turn sets it to what the run that is on, or none, is to
/// have, and then sends a byte of how many pulses went out, if it has one to send and the
/// kernel prints: it begins to tell a count only while none is to go out.
fn table(page: u64, clock: u64, mut stack: Stack, block: Option<PulseBlock>) -> ! {
    // SAFETY: the description maps the clock's registers here, to be read.
    let mut rounds = Rounds::by(unsafe { Clock::watched(clock) });
    let mut pulsed = block.map(|block| Pulsed::still(block, &mut rounds.clock));
    let mut pages = TablePages {
        said: Pages::at(page, abi::table::SAID),
        answer: Pages::at(page, abi::table::ANSWER),
    };
    let mut diary = Pages::at(page, abi::table::DIARY);
    let number = rounds.clock.now() as u32;
    // SAFETY: this thread alone reaches it, and holds no other reference to it.
    let part = unsafe { &mut *TABLE.0.get() }.insert(TablePart::new(Make::USUAL, number, LIES));
    loop {
        if let Some((now, took)) = rounds.due() {
            note(&mut part.diary.turns, took, &mut stack);
            part.turn(now, &mut pages);
            if let Some(pulsed) = &mut pulsed {
                let counts = pulses(part.diary.run, part.diary.since, now);
                pulsed.set(&mut rounds.clock, counts);
                pulsed.tell(counts.is_none());
            }
            let _ = leave(&mut diary, &part.diary);
            rounds.done();
        }
        a_while();
    }
}

/// Stores [`abi::TAKEOVER_BYTE`] at `at`. If the store faults, seL4 stops this thread there.
fn store(at: u64) {
    // SAFETY: none to give if the store returns: it has written a byte this thread's partition
    // is not to reach, which is what the Takeover's test is to fail on.
    unsafe {
        core::arch::asm!(
            "sb {byte}, 0({at})",
            byte = in(reg) u64::from(abi::TAKEOVER_BYTE),
            at = in(reg) at,
            options(nostack),
        );
    }
    returned("a store")
}

/// Loads a byte from `at`. If the load faults, seL4 stops this thread there.
fn load(at: u64) {
    // SAFETY: a load, which writes no memory, and either faults or returns.
    unsafe {
        core::arch::asm!(
            "lbu {seen}, 0({at})",
            seen = out(reg) _,
            at = in(reg) at,
            options(nostack, readonly),
        );
    }
    returned("a load")
}

/// Reads the counter `time`. If the read is refused, seL4 stops this thread there.
fn time() {
    // SAFETY: a read of a counter, which either returns or faults.
    unsafe {
        core::arch::asm!(
            "csrr {value}, {csr}",
            value = out(reg) _,
            csr = const abi::TAKEOVER_COUNTER,
            options(nomem, nostack),
        );
    }
    returned("the time")
}

/// What a Takeover thread does when its try returned: it says so, where it can, and stops at a
/// breakpoint, which seL4 takes as a fault, so that those below it run.
fn returned(what: &str) {
    say(format_args!("tentzhen-brain: takeover: {what} returned"));
    // SAFETY: a breakpoint, which writes nothing.
    unsafe { core::arch::asm!("ebreak", options(nomem, nostack)) };
}

/// A line through the kernel's console, on a kernel that prints.
#[sel4::sel4_cfg(PRINTING)]
fn say(line: core::fmt::Arguments) {
    let _ = writeln!(sel4::DebugWrite, "{line}");
}

/// On a kernel that doesn't print, nothing.
#[sel4::sel4_cfg(not(PRINTING))]
fn say(_: core::fmt::Arguments) {}

/// A byte through the kernel's console, on a kernel that prints.
#[sel4::sel4_cfg(PRINTING)]
fn say_byte(byte: u8) {
    sel4::debug_put_char(byte);
}

/// On a kernel that doesn't print, nothing.
#[sel4::sel4_cfg(not(PRINTING))]
fn say_byte(_: u8) {}

fn halt() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    let uart = UART.load(Ordering::Relaxed);
    if uart != 0 {
        // SAFETY: as in `panel`. A panic may interrupt what the thread was sending.
        let mut out = Uart::new(unsafe { Port::new(uart as *mut u8) });
        let _ = writeln!(out, "tentzhen-brain: panic: {info}");
    } else {
        say(format_args!("tentzhen-brain: panic: {info}"));
    }
    halt()
}
