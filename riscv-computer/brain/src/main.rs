//! The brain that docks to machines, in partitions (`docs/machine-dock.md`, stage 2): four address
//! spaces in four scheduler domains, started by rust-sel4's capDL initializer from the description
//! in `tentzhen-system` (`brain`). Every thread runs this program; the role register says which
//! part it is.
//!
//! - The panel holds the serial port, for the keys and the screen, and a clock.
//! - The guard holds a clock and no other device. It alone writes the page the machine reads.
//! - The app holds no device and no clock. It takes a turn when the guard has left it something.
//! - The pretend massage table holds a clock, and has a pretend person on it. It is in the place of
//!   a machine at the dock, whose words come by a page here and are to come by a wire.
//!
//! What each part does is `firmware/menu`'s (`parts`, `outside`), which its tests run on a computer
//! too, with the same pages. This program finds the pages, reads the clock and moves the bytes.
//!
//! For the Takeover the app's partition has other threads (`tentzhen-system`, `brain`): four that
//! each try one thing the app is not allowed, and one that is the app until its hands are on
//! someone and is then taken over (`tentzhen_menu::wild`).
//!
//! It is written for QEMU's `virt`. For any other platform there is no `Port` and it doesn't
//! compile.
#![no_std]
#![no_main]

use core::cell::UnsafeCell;
use core::fmt::Write;
use core::sync::atomic::{AtomicUsize, Ordering};

use tentzhen_massage::body::Make;
use tentzhen_menu::outside::{AppPages, AppPart, TablePages, TablePart};
use tentzhen_menu::panel::Damaged;
use tentzhen_menu::parts::{GuardPages, GuardPart, PERSON_PAGES, PanelPages, PanelPart, Turns};
use tentzhen_menu::screen::Out;
use tentzhen_menu::wild::Wild;
use tentzhen_ninep::page::Words;
use tentzhen_ns16550::Uart;
use tentzhen_pages::leave;
use tentzhen_partition_abi as abi;

sel4::sel4_cfg_if! {
    if #[sel4_cfg(PLAT_QEMU_RISCV_VIRT)] {
        type Port = tentzhen_ns16550::Mmio;
    }
}

const _: () = assert!(abi::PERSON_PAGES == PERSON_PAGES as u64);

/// How many words a page of memory has.
const WORDS: usize = 1_024;
/// The most keys the panel takes in a turn, which is what the port holds.
const KEYS: usize = 16;
/// How long after the last turn began the next may, in nanoseconds: more than a partition's time in
/// the schedule, and less than a round. So a part takes one turn each time it runs.
const APART: u64 = 6_000_000;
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

/// Where the serial port is mapped, for the panic handler: 0 in all but the panel.
static UART: AtomicUsize = AtomicUsize::new(0);

/// Room that is too much for a thread's stack.
struct Room<T>(UnsafeCell<T>);

// SAFETY: each partition is its own copy of the program, and of its threads one alone reaches
// these: the Takeover's others only try what they are to.
unsafe impl<T> Sync for Room<T> {}

static PANEL: Room<PanelPart> = Room(UnsafeCell::new(PanelPart::new()));
static APP: Room<AppPart> = Room(UnsafeCell::new(AppPart::new()));
static GUARD: Room<Option<GuardPart>> = Room(UnsafeCell::new(None));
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
    UART.store(uart as usize, Ordering::Relaxed);
    let stack = Stack::below(top);
    match role {
        abi::ROLE_PANEL if uart != 0 && page != 0 && clock != 0 => panel(uart, page, clock, stack),
        abi::ROLE_GUARD if uart == 0 && page != 0 && clock != 0 => guard(page, clock, stack),
        abi::ROLE_APP if uart == 0 && page != 0 && clock == 0 => app(page, stack),
        abi::ROLE_TABLE if uart == 0 && page != 0 && clock != 0 => table(page, clock, stack),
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

/// The serial port, as the screen goes out of it.
struct Serial(Uart<Port>);

impl Out for Serial {
    fn put(&mut self, byte: u8) {
        self.0.put(byte);
    }
}

/// A part's clock: QEMU's Goldfish clock, in nanoseconds, which the partition only reads.
struct Clock(tentzhen_goldfish_rtc::Clock<tentzhen_goldfish_rtc::Mmio>);

impl Clock {
    /// # Safety
    ///
    /// The description maps the clock's registers at `clock`, to be read, for the partition's
    /// life.
    unsafe fn at(clock: u64) -> Self {
        // SAFETY: the caller's.
        let registers = unsafe { tentzhen_goldfish_rtc::Mmio::new(clock as *const u8) };
        Self(tentzhen_goldfish_rtc::Clock::new(registers))
    }

    fn now(&mut self) -> u64 {
        // Three partitions read it, and any may be stopped between two of its reads.
        self.0.nanoseconds_shared()
    }

    /// Takes `turn` each time the partition runs, for ever, with the time in milliseconds. It is
    /// given how long the last one took, in microseconds.
    fn turns(&mut self, mut turn: impl FnMut(u64, u32)) -> ! {
        let mut began: Option<u64> = None;
        let mut took = 0;
        loop {
            let now = self.now();
            // A clock that went back says nothing of how long it has been.
            let apart = began.and_then(|began| now.checked_sub(began));
            if apart.is_none_or(|apart| apart >= APART) {
                began = Some(now);
                turn(now / 1_000_000, took);
                let nanoseconds = self.now().saturating_sub(now);
                took = u32::try_from(nanoseconds / 1_000).unwrap_or(u32::MAX);
            }
            // A while between two looks at the clock. QEMU leaves its fast path for each.
            (0..LOOKS).for_each(|_| core::hint::spin_loop());
        }
    }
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

fn panel(uart: u64, page: u64, clock: u64, mut stack: Stack) -> ! {
    // SAFETY: the description maps the serial port's registers here, in this partition alone, for
    // its life, and the partition has one thread.
    let mut serial = Serial(Uart::new(unsafe { Port::new(uart as *mut u8) }));
    // SAFETY: the description maps the clock's registers here, to be read.
    let mut clock = unsafe { Clock::at(clock) };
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
    clock.turns(|now, took| {
        let mut keys = [None; KEYS];
        for key in &mut keys {
            *key = match serial.0.get() {
                Ok(None) => break,
                Ok(Some(byte)) => Some(Ok(byte)),
                Err(_) => Some(Err(Damaged)),
            };
        }
        note(&mut part.diary.turns, took, &mut stack);
        let keys = keys.into_iter().flatten();
        part.turn(now, keys, &mut pages, &mut serial);
        let _ = leave(&mut diary, &part.diary);
    })
}

fn guard(page: u64, clock: u64, mut stack: Stack) -> ! {
    // SAFETY: the description maps the clock's registers here, to be read.
    let mut clock = unsafe { Clock::at(clock) };
    let mut pages = GuardPages {
        order: Pages::at(page, abi::guard::ORDER),
        ask: Pages::at(page, abi::guard::ASK),
        answer: Pages::at(page, abi::guard::ANSWER),
        shown: Pages::at(page, abi::guard::SHOWN),
        look: Pages::at(page, abi::guard::LOOK),
        person: Pages::many(page, abi::guard::PERSON, PERSON_PAGES),
        said: Pages::at(page, abi::guard::SAID),
    };
    let mut diary = Pages::at(page, abi::guard::DIARY);
    // The dock's number, new at each start: the time's low half.
    let number = clock.now() as u32;
    // SAFETY: this thread alone reaches it, and holds no other reference to it.
    let part = unsafe { &mut *GUARD.0.get() }.insert(GuardPart::new(number));
    clock.turns(|now, took| {
        note(&mut part.diary, took, &mut stack);
        part.turn(now, &mut pages);
        let _ = leave(&mut diary, &part.diary);
    })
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

fn table(page: u64, clock: u64, mut stack: Stack) -> ! {
    // SAFETY: the description maps the clock's registers here, to be read.
    let mut clock = unsafe { Clock::at(clock) };
    let mut pages = TablePages {
        said: Pages::at(page, abi::table::SAID),
        answer: Pages::at(page, abi::table::ANSWER),
    };
    let mut diary = Pages::at(page, abi::table::DIARY);
    let number = clock.now() as u32;
    // SAFETY: this thread alone reaches it, and holds no other reference to it.
    let part = unsafe { &mut *TABLE.0.get() }.insert(TablePart::new(Make::USUAL, number, LIES));
    clock.turns(|now, took| {
        note(&mut part.diary.turns, took, &mut stack);
        part.turn(now, &mut pages);
        let _ = leave(&mut diary, &part.diary);
    })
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
