//! A clock from channel 0 of the JH7110's timer, the VisionFive 2's chip: seL4's device tree for
//! the Star64 lists `timer@13050000`, `compatible = "starfive,jh7110-timers"`,
//! `reg = <0x00 0x13050000 0x00 0x10000>`, `clock-frequency = <0x16e3600>`, 24 MHz
//! (`tools/dts/star64.dts`, seL4 at 3338f802). It is the pump guard's time on the board, read by
//! polling, with no interrupt (`docs/pump-guard.md`, "Open", "Time"), and step 3's there too.
//!
//! The timer has four channels, each a 32-bit counter with registers of its own, 0x40 bytes
//! apart; this driver holds the first. What each register is comes from sDDF's driver for the
//! same timer, read and not copied (au-ts/sddf at 94cdb7e3e, `drivers/timer/jh7110/timer.c`,
//! BSD-2-Clause, read 2026-12-25), not from the chip's manual: the control register at 0x04, 0
//! for a counter that runs on and 1 for one that runs once; the value loaded into the counter at
//! 0x08; the enable at 0x10; the counter's value at 0x18, read only, which "counts down from the
//! load value"; and the interrupt's mask at 0x24, 1 for masked.
//!
//! On the board, at U-Boot's prompt on the firmware it arrived with, channel 0 was found with
//! control 0, load 0xffffffff, enable 0 and the interrupt masked; with its enable written to 1
//! its value fell at about 24 MHz by the Mac's clock, and stopped where it was when the enable
//! was written back to 0 (`measured`, `lab/records/2026-12-25-vf2-timer-clocked.toml`).
//!
//! [`Clock::start`] writes those four settings itself, and the enable last, so it counts on
//! nothing the firmware left in them. It doesn't touch the chip's clock controller or its reset
//! controller, which the guard's partition is not given: a timer whose clocks are off, or which
//! is held in reset, doesn't count, and this clock then stands still.
//!
//! [`Clock::watch`] is for a partition that may only read the page: it writes nothing, and counts
//! from when it first sees the counter move, which another partition's [`Clock::start`] sets going.
//! All four channels are in one page, so a partition that may write one may write them all.
//!
//! The counter is 32 bits and falls 24 million a second, so it comes round every 2^32 ticks,
//! about 179 s. [`Clock::ticks`] adds, at each call, how far the counter fell since the call
//! before, so the count it gives is 64 bits and goes on past the counter's own round. That holds
//! while it is called more often than the counter comes round; a call that comes later loses
//! whole rounds, so the clock then reads less time than passed, and never an earlier time than
//! it read before.
//!
//! `unknown`, each read in sDDF's driver or assumed, and not measured: that the counter, at
//! zero, goes on from 0xffffffff, so that a round is 2^32 ticks and not one more or fewer; that a
//! read of the value while the counter runs gives one moment's value whole; what a write of the
//! enable does to the value when the counter had run before. The count here starts at the first
//! value read after the enable, whatever that is.
//!
//! The device is reached through [`Registers`], so the driver is tested on the host against a
//! model of it (the tests below), written from the above, and is to run on seL4 against the
//! mapped device ([`Mmio`]). On the board it has told the guard's patience with the timer out
//! of reset, and nothing else of it is measured (`docs/pump-guard.md`, "Stage 1 for the board").
#![cfg_attr(not(test), no_std)]

/// The control register, written: [`CONTINUOUS`] for a counter that runs on.
pub const CTRL: usize = 0x04;
/// The value the counter is loaded with, written.
pub const LOAD: usize = 0x08;
/// The enable, written: 1 and the counter runs, 0 and it stops where it is.
pub const ENABLE: usize = 0x10;
/// The counter's value, read. It falls.
pub const VALUE: usize = 0x18;
/// The interrupt's mask, written: [`MASKED`] and the channel raises none.
pub const INT_MASK: usize = 0x24;

/// In [`CTRL`]: the counter runs on when it has come to zero.
pub const CONTINUOUS: u32 = 0;
/// In [`INT_MASK`]: the channel's interrupt is masked.
pub const MASKED: u32 = 1;

/// How many ticks the counter falls in a second: the timer's `clock-frequency` in seL4's device
/// tree for the Star64, 24 MHz.
pub const HZ: u64 = 24_000_000;

/// One channel's registers, by offset in bytes.
pub trait Registers {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
}

/// Channel 0's registers, mapped into the partition's address space.
pub struct Mmio {
    base: *mut u32,
}

impl Mmio {
    /// # Safety
    ///
    /// `base` is mapped, uncached, to the registers of a JH7110 timer's channel, for as long as
    /// this lives, and is a multiple of 4: to be read, and for [`Clock::start`] to be written too.
    pub unsafe fn new(base: *mut u8) -> Self {
        Self { base: base.cast() }
    }
}

impl Registers for Mmio {
    fn read(&mut self, offset: usize) -> u32 {
        assert!(offset == VALUE, "no register read at {offset:#x}");
        // SAFETY: `new`'s caller mapped the registers, and the offset is the value's.
        unsafe { core::ptr::read_volatile(self.base.byte_add(offset)) }
    }

    fn write(&mut self, offset: usize, value: u32) {
        assert!(
            [CTRL, LOAD, ENABLE, INT_MASK].contains(&offset),
            "no register written at {offset:#x}"
        );
        // SAFETY: `new`'s caller mapped the registers, and the offset is one of the four.
        unsafe { core::ptr::write_volatile(self.base.byte_add(offset), value) }
    }
}

/// The clock.
pub struct Clock<R> {
    regs: R,
    /// The counter's value at the last read of it.
    last: u32,
    /// How far the counter has fallen, over all the reads since [`Clock::start`], or since
    /// [`Clock::watch`] first saw it move.
    ticks: u64,
    /// Whether it counts: a channel that another starts isn't counted until it moves.
    counts: bool,
}

impl<R: Registers> Clock<R> {
    /// Stops the channel, sets it to run on from 0xffffffff with its interrupt masked, and starts
    /// it. The count starts here, at nothing.
    pub fn start(mut regs: R) -> Self {
        regs.write(ENABLE, 0);
        regs.write(CTRL, CONTINUOUS);
        regs.write(LOAD, u32::MAX);
        regs.write(INT_MASK, MASKED);
        regs.write(ENABLE, 1);
        let last = regs.read(VALUE);
        Self {
            regs,
            last,
            ticks: 0,
            counts: true,
        }
    }

    /// A clock from a channel that another sets and starts. It writes nothing. The first move of
    /// the counter's that it sees isn't counted, since the start may load the counter anew: the
    /// count is nothing until then, and goes on from there.
    pub fn watch(mut regs: R) -> Self {
        let last = regs.read(VALUE);
        Self {
            regs,
            last,
            ticks: 0,
            counts: false,
        }
    }

    /// How many ticks the counter has fallen since [`Clock::start`], or since [`Clock::watch`]
    /// first saw it move, [`HZ`] of them a second, if this is called more often than the counter
    /// comes round.
    pub fn ticks(&mut self) -> u64 {
        let now = self.regs.read(VALUE);
        if self.counts {
            self.ticks += u64::from(self.last.wrapping_sub(now));
        } else {
            self.counts = now != self.last;
        }
        self.last = now;
        self.ticks
    }

    /// The same in whole milliseconds.
    pub fn milliseconds(&mut self) -> u64 {
        self.ticks() / (HZ / 1000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model of one channel, written from what the module's comment says of it: a counter that
    /// has fallen by `step` ticks at each read of its value, since the read or the write before,
    /// while it is enabled and its clock is on, and stands still otherwise. With `reloads`, a
    /// write of 1 to the enable loads the counter; without, the counter goes on from where it
    /// was. Which the chip does is `unknown`, and the driver is to be right either way.
    struct Model {
        ctrl: u32,
        load: u32,
        enable: u32,
        mask: u32,
        value: u32,
        step: u64,
        clocked: bool,
        reloads: bool,
        written: Vec<(usize, u32)>,
        reads: usize,
    }

    impl Model {
        /// A channel as the board's was found: stopped, at `value`, with settings the driver is
        /// to replace.
        fn found_at(value: u32, step: u64) -> Self {
            Self {
                ctrl: 1,
                load: 0x1234,
                enable: 0,
                mask: 0,
                value,
                step,
                clocked: true,
                reloads: false,
                written: Vec::new(),
                reads: 0,
            }
        }
    }

    impl Registers for Model {
        fn read(&mut self, offset: usize) -> u32 {
            assert_eq!(offset, VALUE, "register {offset:#x} is not read");
            self.reads += 1;
            if self.enable == 1 && self.clocked {
                assert_eq!(self.ctrl, CONTINUOUS, "the model runs on, or not at all");
                assert_eq!(self.load, u32::MAX, "the model comes round at 2^32 alone");
                self.value = self.value.wrapping_sub(self.step as u32);
            }
            self.value
        }

        fn write(&mut self, offset: usize, value: u32) {
            self.written.push((offset, value));
            match offset {
                CTRL => self.ctrl = value,
                LOAD => self.load = value,
                INT_MASK => self.mask = value,
                ENABLE => {
                    if value == 1 && self.enable == 0 && self.reloads {
                        self.value = self.load;
                    }
                    self.enable = value;
                }
                _ => panic!("register {offset:#x} is not written"),
            }
        }
    }

    #[test]
    fn starting_stops_the_channel_sets_it_and_enables_it_last() {
        let clock = Clock::start(Model::found_at(0xfa39_54dc, 7));
        assert_eq!(
            clock.regs.written,
            [
                (ENABLE, 0),
                (CTRL, CONTINUOUS),
                (LOAD, u32::MAX),
                (INT_MASK, MASKED),
                (ENABLE, 1)
            ]
        );
        assert_eq!(clock.regs.reads, 1);
        let m = &clock.regs;
        assert_eq!(
            (m.ctrl, m.load, m.enable, m.mask),
            (CONTINUOUS, u32::MAX, 1, MASKED)
        );
    }

    #[test]
    fn the_count_goes_up_as_the_counter_goes_down() {
        let mut clock = Clock::start(Model::found_at(u32::MAX, 1_000));
        assert_eq!(
            [clock.ticks(), clock.ticks(), clock.ticks()],
            [1_000, 2_000, 3_000]
        );
        // One read at the start, and one for each call.
        assert_eq!(clock.regs.reads, 4);
        assert_eq!(clock.regs.written.len(), 5);
    }

    /// The count starts at nothing wherever the counter was when it was enabled: at the value the
    /// board's was left at after its measurement, whether or not the enable loads it again.
    #[test]
    fn the_count_starts_at_nothing_wherever_the_counter_starts() {
        for value in [0xfa39_54dc, u32::MAX, 0, 1, 0x8000_0000] {
            for reloads in [false, true] {
                let mut model = Model::found_at(value, 24_000);
                model.reloads = reloads;
                let mut clock = Clock::start(model);
                assert_eq!(clock.ticks(), 24_000, "{value:#x}, {reloads}");
                assert_eq!(clock.ticks(), 48_000, "{value:#x}, {reloads}");
            }
        }
    }

    /// The counter goes through zero between two reads: the count goes on by what passed, and
    /// past 32 bits after enough of them.
    #[test]
    fn the_count_goes_on_past_the_counter_s_round() {
        let mut clock = Clock::start(Model::found_at(15, 10));
        // The start read 5, and the next read is past zero.
        assert_eq!(clock.last, 5);
        assert_eq!(clock.ticks(), 10);
        assert_eq!(clock.last, 0xffff_fffb);
        assert_eq!(clock.ticks(), 20);

        // Three quarters of a round a read: the count passes 2^32 at the second.
        let step = 0xc000_0000_u64;
        let mut clock = Clock::start(Model::found_at(u32::MAX, step));
        assert_eq!(
            [clock.ticks(), clock.ticks(), clock.ticks()],
            [step, 2 * step, 3 * step]
        );
        assert!(2 * step > u64::from(u32::MAX));
    }

    /// Read less often than the counter comes round, the clock loses each whole round: it reads
    /// less than passed, and not less than it read before.
    #[test]
    fn a_clock_read_too_seldom_loses_whole_rounds_and_never_goes_back() {
        let round = 1_u64 << 32;
        let mut clock = Clock::start(Model::found_at(u32::MAX, round + 5));
        assert_eq!([clock.ticks(), clock.ticks()], [5, 10]);
        let mut clock = Clock::start(Model::found_at(u32::MAX, 3 * round));
        assert_eq!([clock.ticks(), clock.ticks()], [0, 0]);
        // One tick short of a round is still counted whole.
        let mut clock = Clock::start(Model::found_at(u32::MAX, round - 1));
        assert_eq!([clock.ticks(), clock.ticks()], [round - 1, 2 * (round - 1)]);
    }

    /// A timer whose clock is off doesn't count, and the driver makes no time up.
    #[test]
    fn a_counter_that_stands_still_gives_a_clock_that_does() {
        let mut model = Model::found_at(u32::MAX, 1_000);
        model.clocked = false;
        let mut clock = Clock::start(model);
        assert_eq!([clock.ticks(), clock.ticks(), clock.milliseconds()], [0; 3]);
    }

    #[test]
    fn a_millisecond_is_twenty_four_thousand_ticks() {
        assert_eq!(HZ, 0x16e_3600);
        let mut clock = Clock::start(Model::found_at(u32::MAX, 23_999));
        assert_eq!(clock.milliseconds(), 0);
        clock.regs.step = 1;
        assert_eq!(clock.milliseconds(), 1);
        // A second, and then an hour, which is more than twenty of the counter's rounds.
        clock.regs.step = HZ - 24_000;
        assert_eq!(clock.milliseconds(), 1_000);
        clock.regs.step = HZ;
        for _ in 0..3_600 {
            clock.ticks();
        }
        assert_eq!(clock.ticks(), 3_602 * HZ);
        clock.regs.step = 0;
        assert_eq!(clock.milliseconds(), 3_602_000);
    }

    /// One channel that more than one clock has.
    impl Registers for &core::cell::RefCell<Model> {
        fn read(&mut self, offset: usize) -> u32 {
            self.borrow_mut().read(offset)
        }
        fn write(&mut self, offset: usize, value: u32) {
            self.borrow_mut().write(offset, value)
        }
    }

    /// A clock that watches a channel writes nothing. It reads nothing until another has started
    /// the channel, wherever the counter was and whether or not the start loads it, and from then
    /// on it counts as the starter's does.
    #[test]
    fn a_clock_that_watches_counts_from_when_the_channel_moves_and_writes_nothing() {
        for value in [0xfa39_54dc, u32::MAX, 0, 1, 0x8000_0000] {
            for reloads in [false, true] {
                let mut model = Model::found_at(value, 24_000);
                model.reloads = reloads;
                let model = core::cell::RefCell::new(model);
                let mut watch = Clock::watch(&model);
                assert_eq!([watch.ticks(), watch.ticks()], [0, 0]);
                assert_eq!(model.borrow().written, []);

                let mut clock = Clock::start(&model);
                let written = model.borrow().written.len();
                // The first move is not counted, and each read after it is.
                assert_eq!(watch.ticks(), 0, "{value:#x}, {reloads}");
                assert_eq!(clock.ticks(), 48_000, "{value:#x}, {reloads}");
                assert_eq!(watch.ticks(), 48_000, "{value:#x}, {reloads}");
                assert_eq!(clock.ticks(), 96_000, "{value:#x}, {reloads}");
                assert_eq!(model.borrow().written.len(), written);
            }
        }
    }

    /// A channel that never moves gives one that watches no time.
    #[test]
    fn a_clock_that_watches_a_channel_nobody_starts_stands_still() {
        let mut watch = Clock::watch(Model::found_at(0x1234, 1_000));
        for _ in 0..1_000 {
            assert_eq!(watch.ticks(), 0);
        }
        assert_eq!(watch.regs.written, []);
    }

    /// The words of a page's start, each holding its own offset, so that a read or a write at a
    /// wrong word shows.
    fn words() -> [u32; 16] {
        core::array::from_fn(|i| 0xa000_0000 | (4 * i as u32))
    }

    #[test]
    fn the_mapped_registers_are_words_at_their_offsets() {
        let mut page = words();
        // SAFETY: sixteen words, for as long as the test runs.
        let mut mmio = unsafe { Mmio::new(page.as_mut_ptr().cast()) };
        assert_eq!(mmio.read(VALUE), 0xa000_0018);
        for (n, offset) in [CTRL, LOAD, ENABLE, INT_MASK].into_iter().enumerate() {
            mmio.write(offset, 0x5500 + n as u32);
        }
        let mut want = words();
        for (n, word) in [1, 2, 4, 9].into_iter().enumerate() {
            want[word] = 0x5500 + n as u32;
        }
        assert_eq!(page, want);
    }

    #[test]
    fn the_mapped_registers_refuse_every_other_read_and_write() {
        for offset in 0..0x40 {
            // Sixteen words, so a read or a write the assertion let through would be in bounds.
            let read = std::panic::catch_unwind(|| {
                let mut page = words();
                // SAFETY: sixteen words, for as long as the closure runs.
                let mut mmio = unsafe { Mmio::new(page.as_mut_ptr().cast()) };
                mmio.read(offset)
            });
            assert_eq!(read.is_ok(), offset == VALUE, "a read at {offset:#x}");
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
            let listed = [CTRL, LOAD, ENABLE, INT_MASK].contains(&offset);
            assert_eq!(written.is_ok(), listed, "a write at {offset:#x}");
            if let Err(refused) = written {
                let message = *refused.downcast::<String>().unwrap();
                assert_eq!(message, format!("no register written at {offset:#x}"));
            }
        }
    }
}
