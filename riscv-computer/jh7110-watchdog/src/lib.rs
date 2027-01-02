//! The JH7110's watchdog, the VisionFive 2's chip, for the one partition that is to feed it: seL4's
//! device tree for the Star64 lists `wdog@13070000` (`tools/dts/star64.dts`, seL4 at 3338f802). It
//! is what ends the chip's own pulses when the brain's guard runs no more
//! (`docs/massage-table.md`, "A table with no controllers, step by step").
//!
//! The watchdog is a count that goes down. A program begins it again in time, which is to feed
//! it. Left unfed, it starts the whole chip again.
//!
//! What each register is, its bits, its key, and the order they are written in, come from the
//! chip maker's two drivers, read and not copied (Linux v6.18, `drivers/watchdog/starfive-wdt.c`;
//! U-Boot v2026.10, `drivers/watchdog/starfive_wdt.c`; read 2027-01-02), and not from the
//! watchdog's own paper, which was not read: what it counts down from at 0x000; its count at
//! 0x004, read only; its control at 0x008, whose first bit has it count and whose second has it
//! start the chip again; the word at 0x00c, a write to which clears its interrupt "and reload[s]
//! the counter"; and its lock at 0xc00, which takes the other words' writes only after
//! [`KEY`] was written to it. Both drivers say it takes its count twice over to start the chip
//! again, and by how Linux's works out the time that is left, the first time it has counted to
//! nothing it begins again, and the second time it starts the chip again.
//!
//! [`Watchdog::start`] and [`Watchdog::feed`] write what those drivers write to start one and to
//! feed one, in their order. Neither touches the chip's clock controller or its reset
//! controller, which the partition is not given: a watchdog whose clocks are off, or which is
//! held in reset, does not count, and starts nothing again. There is nothing here that stops it.
//!
//! Read in those drivers or assumed: how fast it counts, which the drivers take from its clock,
//! the board's oscillator by their tables, 24 MHz ([`HZ`]); that the count begins again from what
//! was last written at 0x000; and what the chip's start by its watchdog does to the chip's other
//! blocks. No test here sees those. Two runs on the board bear on them: its count went down 23.9
//! to 24.1 million a second, and a watchdog that was fed no more ended the chip's own pulses when
//! its papers say (records `2027-01-02-vf2-pico2w-watchdog-stop` and
//! `2027-01-02-vf2-pico2w-watchdog-guard`).
//!
//! The device is reached through [`Registers`], so the driver is tested on the host against a
//! model of it (the tests below), written from the above, and runs on seL4 against the mapped
//! device ([`Mmio`]). It ran on the board once, in the guard of one brain (the second record).
#![cfg_attr(not(test), no_std)]

/// What it counts down from, written.
pub const LOAD: usize = 0x000;
/// Its control, read and written: [`COUNTS`] and [`STARTS_AGAIN`].
pub const CONTROL: usize = 0x008;
/// Written, it clears the watchdog's interrupt and begins the count again.
pub const CLEAR: usize = 0x00c;
/// Its lock, written: [`KEY`] lets the other words be written, and anything else locks them.
pub const LOCK: usize = 0xc00;

pub const KEY: u32 = 0x1acc_e551;
/// In [`CONTROL`]: it counts.
pub const COUNTS: u32 = 1 << 0;
/// In [`CONTROL`]: it starts the chip again when it has counted to nothing twice.
pub const STARTS_AGAIN: u32 = 1 << 1;

/// How many it counts in a second, by the papers.
pub const HZ: u32 = 24_000_000;

/// What it is to count for so many milliseconds to go by once: twice that, unfed, and the chip
/// starts again.
pub const fn counts(milliseconds: u32) -> u32 {
    HZ / 1_000 * milliseconds
}

/// The watchdog's registers, by offset in bytes.
pub trait Registers {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
}

/// The watchdog's registers, mapped into the partition's address space.
pub struct Mmio {
    base: *mut u32,
}

impl Mmio {
    /// # Safety
    ///
    /// `base` is mapped, uncached, to the registers of a JH7110's watchdog, to be read and
    /// written, for as long as this lives, and is a multiple of 4.
    pub unsafe fn new(base: *mut u8) -> Self {
        Self { base: base.cast() }
    }
}

impl Registers for Mmio {
    fn read(&mut self, offset: usize) -> u32 {
        assert!(offset == CONTROL, "no register read at {offset:#x}");
        // SAFETY: `new`'s caller mapped the registers, and the offset is the control's.
        unsafe { core::ptr::read_volatile(self.base.byte_add(offset)) }
    }

    fn write(&mut self, offset: usize, value: u32) {
        assert!(
            [LOAD, CONTROL, CLEAR, LOCK].contains(&offset),
            "no register written at {offset:#x}"
        );
        // SAFETY: `new`'s caller mapped the registers, and the offset is one of the four.
        unsafe { core::ptr::write_volatile(self.base.byte_add(offset), value) }
    }
}

/// The watchdog, once it is started.
pub struct Watchdog<R> {
    regs: R,
    count: u32,
}

impl<R: Registers> Watchdog<R> {
    /// Starts it with `count` to count, set to start the chip again: unlocked, stopped, set to
    /// start the chip again, cleared, given its count, set counting, and locked. From here on the
    /// chip starts again once `count` has gone by twice with no [`Watchdog::feed`].
    pub fn start(mut regs: R, count: u32) -> Self {
        regs.write(LOCK, KEY);
        let control = regs.read(CONTROL) & !COUNTS;
        regs.write(CONTROL, control);
        regs.write(CONTROL, control | STARTS_AGAIN);
        regs.write(CLEAR, 1);
        regs.write(LOAD, count);
        regs.write(CONTROL, control | STARTS_AGAIN | COUNTS);
        regs.write(LOCK, !KEY);
        Self { regs, count }
    }

    /// Begins its count again: unlocked, cleared, given its count once more, and locked.
    pub fn feed(&mut self) {
        self.regs.write(LOCK, KEY);
        self.regs.write(CLEAR, 1);
        self.regs.write(LOAD, self.count);
        self.regs.write(LOCK, !KEY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model of the watchdog, written from what the module's comment says of it. Its count
    /// goes down by what [`Model::pass`] is told while it counts. Locked, it takes no write but
    /// to its lock. At nothing its count begins again, and the second time since it was cleared
    /// the chip starts again, if it is set to. With `load_begins`, a write of what it counts
    /// from begins the count again from that, as does setting it counting; without, only a write
    /// of its clear does, from what it counts from then. Which the chip does is `unknown`, and
    /// the driver is to be right either way.
    struct Model {
        load: u32,
        value: u32,
        control: u32,
        open: bool,
        raised: bool,
        starts_again: bool,
        load_begins: bool,
        written: Vec<(usize, u32)>,
    }

    impl Model {
        /// A watchdog as U-Boot leaves it: stopped and locked, with `control` in its control
        /// and `load` to count from.
        fn found(control: u32, load: u32, load_begins: bool) -> Self {
            Self {
                load,
                value: load,
                control,
                open: false,
                raised: false,
                starts_again: false,
                load_begins,
                written: Vec::new(),
            }
        }

        /// So many counts go by.
        fn pass(&mut self, mut counts: u64) {
            while self.control & COUNTS != 0 && !self.starts_again && counts > 0 {
                let step = counts.min(u64::from(self.value));
                self.value -= step as u32;
                counts -= step;
                if self.value == 0 {
                    self.starts_again = self.raised && self.control & STARTS_AGAIN != 0;
                    self.raised = true;
                    self.value = self.load;
                    if self.load == 0 {
                        return;
                    }
                }
            }
        }
    }

    impl Registers for Model {
        fn read(&mut self, offset: usize) -> u32 {
            assert_eq!(offset, CONTROL, "register {offset:#x} is not read");
            self.control
        }

        fn write(&mut self, offset: usize, value: u32) {
            self.written.push((offset, value));
            match offset {
                LOCK => self.open = value == KEY,
                _ if !self.open => {}
                LOAD => {
                    self.load = value;
                    if self.load_begins {
                        self.value = value;
                    }
                }
                CLEAR => (self.raised, self.value) = (false, self.load),
                CONTROL => {
                    if value & !self.control & COUNTS != 0 && self.load_begins {
                        (self.raised, self.value) = (false, self.load);
                    }
                    self.control = value;
                }
                _ => panic!("register {offset:#x} is not written"),
            }
        }
    }

    const UNLOCK: (usize, u32) = (0xc00, 0x1acc_e551);
    const LOCKED: (usize, u32) = (0xc00, 0xe533_1aae);

    #[test]
    fn the_words_are_where_the_drivers_have_them() {
        assert_eq!([LOAD, CONTROL, CLEAR, LOCK], [0x000, 0x008, 0x00c, 0xc00]);
        assert_eq!((KEY, COUNTS, STARTS_AGAIN), (0x1acc_e551, 1, 2));
        assert_eq!((HZ, counts(50), counts(1)), (24_000_000, 1_200_000, 24_000));
    }

    /// Starting writes what the drivers write, in their order, and keeps the control's other
    /// bits.
    #[test]
    fn starting_stops_it_sets_it_and_has_it_count_last() {
        for found in [0, 1, 3, 0xf0, 0xf1] {
            let other = found & !3;
            let dog = Watchdog::start(Model::found(found, 0x1234, true), 1_200_000);
            assert_eq!(
                dog.regs.written,
                [
                    UNLOCK,
                    (0x008, found & !1),
                    (0x008, other | found & 2 | 2),
                    (0x00c, 1),
                    (0x000, 1_200_000),
                    (0x008, other | 3),
                    LOCKED,
                ],
                "{found:#x}"
            );
            let m = &dog.regs;
            assert_eq!((m.control, m.load, m.open), (other | 3, 1_200_000, false));
        }
    }

    /// Feeding writes what the drivers write, in their order.
    #[test]
    fn feeding_clears_it_and_gives_it_its_count_once_more() {
        let mut dog = Watchdog::start(Model::found(0, u32::MAX, true), 1_200_000);
        dog.regs.written.clear();
        dog.feed();
        assert_eq!(
            dog.regs.written,
            [UNLOCK, (0x00c, 1), (0x000, 1_200_000), LOCKED]
        );
    }

    /// Fed before its count has gone by twice, it never starts the chip again, however long it
    /// goes on: whichever write it is that begins the count again.
    #[test]
    fn a_watchdog_that_is_fed_in_time_starts_nothing_again() {
        for load_begins in [true, false] {
            let mut dog = Watchdog::start(Model::found(0, u32::MAX, load_begins), 1_200_000);
            for _ in 0..1_000 {
                dog.feed();
                // A feed, and then one count short of twice over.
                dog.regs.pass(2 * 1_200_000 - 1);
                assert!(!dog.regs.starts_again, "{load_begins}");
            }
        }
    }

    /// Not fed, it starts the chip again when its count has gone by twice since its last feed,
    /// and not a count sooner.
    #[test]
    fn a_watchdog_that_is_not_fed_starts_the_chip_again_at_twice_its_count() {
        for load_begins in [true, false] {
            let mut dog = Watchdog::start(Model::found(0, u32::MAX, load_begins), 1_200_000);
            dog.feed();
            dog.regs.pass(2 * 1_200_000 - 1);
            assert!(!dog.regs.starts_again);
            dog.regs.pass(1);
            assert!(dog.regs.starts_again, "{load_begins}");
        }
    }

    /// Started and never fed, it starts the chip again by twice its count where a write of its
    /// count begins the count again. Where only its clear does, it counts first from what was
    /// there before: so a guard is to feed it as soon as it has started it.
    #[test]
    fn a_watchdog_that_is_started_and_never_fed_starts_the_chip_again() {
        let mut dog = Watchdog::start(Model::found(0, u32::MAX, true), 1_200_000);
        dog.regs.pass(2 * 1_200_000 - 1);
        assert!(!dog.regs.starts_again);
        dog.regs.pass(1);
        assert!(dog.regs.starts_again);

        let mut dog = Watchdog::start(Model::found(0, u32::MAX, false), 1_200_000);
        dog.regs.pass(2 * 1_200_000);
        assert!(!dog.regs.starts_again);
        // What was there before, once, and then its own count.
        dog.regs
            .pass(u64::from(u32::MAX) - 2 * 1_200_000 + 1_200_000);
        assert!(dog.regs.starts_again);
    }

    /// A watchdog that is locked takes nothing: the driver unlocks it first.
    #[test]
    fn a_locked_watchdog_takes_no_write() {
        let mut model = Model::found(0, 0x1234, true);
        for (offset, value) in [(LOAD, 7), (CONTROL, 3), (CLEAR, 1)] {
            model.write(offset, value);
        }
        assert_eq!((model.load, model.control, model.open), (0x1234, 0, false));
    }

    /// As many words as reach the lock, each holding where it is, so that a read or a write of
    /// a wrong word shows.
    const WORDS: usize = LOCK / 4 + 1;

    fn words() -> [u32; WORDS] {
        core::array::from_fn(|i| 0xa000_0000 | (4 * i as u32))
    }

    #[test]
    fn the_mapped_registers_are_words_at_their_offsets() {
        let mut page = words();
        // SAFETY: as many words as reach the lock, for as long as the test runs.
        let mut mmio = unsafe { Mmio::new(page.as_mut_ptr().cast()) };
        assert_eq!(mmio.read(CONTROL), 0xa000_0008);
        for (n, offset) in [LOAD, CONTROL, CLEAR, LOCK].into_iter().enumerate() {
            mmio.write(offset, 0x5500 + n as u32);
        }
        let mut want = words();
        for (n, word) in [0, 2, 3, 0x300].into_iter().enumerate() {
            want[word] = 0x5500 + n as u32;
        }
        assert_eq!(page, want);
    }

    /// The mapped registers take the driver's one read and its four writes, and refuse every
    /// other: the count at 0x004 among them, and every offset that is not a word's.
    #[test]
    fn the_mapped_registers_refuse_every_other_read_and_write() {
        for offset in 0..4 * WORDS {
            // The words reach the lock, so a read or a write the assertion let through would be
            // in bounds.
            let read = std::panic::catch_unwind(|| {
                let mut page = words();
                // SAFETY: as many words as reach the lock, for as long as the closure runs.
                let mut mmio = unsafe { Mmio::new(page.as_mut_ptr().cast()) };
                mmio.read(offset)
            });
            assert_eq!(read.is_ok(), offset == 0x008, "a read at {offset:#x}");
            if let Err(refused) = read {
                let message = *refused.downcast::<String>().unwrap();
                assert_eq!(message, format!("no register read at {offset:#x}"));
            }
            let written = std::panic::catch_unwind(|| {
                let mut page = words();
                // SAFETY: as above.
                let mut mmio = unsafe { Mmio::new(page.as_mut_ptr().cast()) };
                mmio.write(offset, 0);
            });
            let listed = [0x000, 0x008, 0x00c, 0xc00].contains(&offset);
            assert_eq!(written.is_ok(), listed, "a write at {offset:#x}");
            if let Err(refused) = written {
                let message = *refused.downcast::<String>().unwrap();
                assert_eq!(message, format!("no register written at {offset:#x}"));
            }
        }
    }
}
