//! The JH7110's pulse block, the VisionFive 2's chip, for the one partition that is to set it:
//! seL4's device tree for the Star64 lists `pwm@120d0000` (`tools/dts/star64.dts`, seL4 at
//! 3338f802). It makes the pulses that a table with no controllers would step its motors with
//! (`docs/massage-table.md`, "A table with no controllers, step by step").
//!
//! The block's first output is a count that goes up with a clock, a pin that goes high when the
//! count reaches one number and low when it reaches another, where the count begins again. What
//! each register is and its bits come from the chip maker's driver, read and not copied
//! (`pwm-starfive-ptc.c` at 6d6aee0, read 2027-01-02): the count at 0x0, the count at which the
//! pin goes high at 0x4, the count at which it goes low at 0x8, and its control at 0xc, whose
//! first bit has it count and whose fourth lets its output out.
//!
//! [`Pulses::set`] writes what the build tool wrote from U-Boot's prompt when the block's pulses
//! were measured on the board (record `2027-01-02-vf2-pico2w-pulses`): the control to nothing,
//! the two numbers, the count to nothing, and the control to run, in that order, so that the
//! block stands still until all is written. That is the maker's driver's but for the order. A
//! pulse then took one count more than the number written, at each of four rates. It writes
//! nothing when the rate asked for is the one that is set: written again while it ran, the same
//! rate gave times of up to twice a pulse's (the same record).
//!
//! Nothing here touches the chip's clock controller, its reset controller or its pins, which the
//! partition is not given: a block whose clock is off, which is held in reset, or whose output
//! is on no pin, makes no pulse that leaves the chip.
//!
//! `unknown`: what the pin does while the block stands still, and that a partition's writes do
//! what U-Boot's did.
//!
//! The device is reached through [`Registers`], so the driver is tested on the host against a
//! model of it (the tests below), and is to run on seL4 against the mapped device ([`Mmio`]).
//! It has run on no chip.
#![cfg_attr(not(test), no_std)]

/// Its count, written.
pub const COUNT: usize = 0x0;
/// The count at which the pin goes high, written.
pub const HIGH_AT: usize = 0x4;
/// The count at which the pin goes low and the count begins again, written.
pub const LOW_AT: usize = 0x8;
/// Its control, written: [`RUNS`], or nothing.
pub const CONTROL: usize = 0xc;
/// In [`CONTROL`]: it counts, and its output is let out.
pub const RUNS: u32 = 1 << 0 | 1 << 3;

/// The block's registers, by offset in bytes. None is read.
pub trait Registers {
    fn write(&mut self, offset: usize, value: u32);
}

/// The block's registers, mapped into the partition's address space.
pub struct Mmio {
    base: *mut u32,
}

impl Mmio {
    /// # Safety
    ///
    /// `base` is mapped, uncached, to the registers of a JH7110's pulse block, to be written,
    /// for as long as this lives, and is a multiple of 4.
    pub unsafe fn new(base: *mut u8) -> Self {
        Self { base: base.cast() }
    }
}

impl Registers for Mmio {
    fn write(&mut self, offset: usize, value: u32) {
        assert!(
            [COUNT, HIGH_AT, LOW_AT, CONTROL].contains(&offset),
            "no register written at {offset:#x}"
        );
        // SAFETY: `new`'s caller mapped the registers, and the offset is one of the four.
        unsafe { core::ptr::write_volatile(self.base.byte_add(offset), value) }
    }
}

/// The block's first output, and the rate it was last set to: how many counts of its clock a
/// pulse is to take, or none while it stands still.
pub struct Pulses<R> {
    regs: R,
    counts: Option<u32>,
}

impl<R: Registers> Pulses<R> {
    /// The block, made to stand still whatever it did before.
    pub fn stopped(mut regs: R) -> Self {
        regs.write(CONTROL, 0);
        Self { regs, counts: None }
    }

    /// What it was last set to.
    pub fn counts(&self) -> Option<u32> {
        self.counts
    }

    /// Has it make pulses of `counts` of its clock, high for the second half of each, or stand
    /// still. Nothing is written if that is what it was last set to: pulses that are to go on
    /// are not begun again.
    pub fn set(&mut self, counts: Option<u32>) {
        if counts == self.counts {
            return;
        }
        self.regs.write(CONTROL, 0);
        if let Some(counts) = counts {
            self.regs.write(HIGH_AT, counts / 2);
            self.regs.write(LOW_AT, counts);
            self.regs.write(COUNT, 0);
            self.regs.write(CONTROL, RUNS);
        }
        self.counts = counts;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model of the block's first output, written from what the module's comment says of it.
    /// While it runs its count goes up by what [`Model::pass`] is told. The pin goes high when
    /// the count reaches one number, and low when it has reached the other, where the count
    /// begins again with the next count of the clock: so a pulse takes one count more than the
    /// number written, as it did on the board. Each time the pin goes high is kept, by how many
    /// counts had gone by. Whether the pin leaves the chip is the control's fourth bit.
    #[derive(Default)]
    struct Model {
        count: u32,
        high_at: u32,
        low_at: u32,
        control: u32,
        /// How many counts have gone by, and at which of them the pin went high.
        gone: u64,
        rose: Vec<u64>,
        written: Vec<(usize, u32)>,
    }

    impl Model {
        /// So many counts of the block's clock go by.
        fn pass(&mut self, counts: u64) {
            for _ in 0..counts {
                self.gone += 1;
                if self.control & 1 == 0 {
                    continue;
                }
                if self.count >= self.low_at {
                    self.count = 0;
                    continue;
                }
                self.count += 1;
                if self.count == self.high_at && self.control & 1 << 3 != 0 {
                    self.rose.push(self.gone);
                }
            }
        }

        /// How far apart the pin's rises were, in counts.
        fn apart(&self) -> Vec<u64> {
            self.rose.windows(2).map(|pair| pair[1] - pair[0]).collect()
        }
    }

    impl Registers for Model {
        fn write(&mut self, offset: usize, value: u32) {
            self.written.push((offset, value));
            match offset {
                COUNT => self.count = value,
                HIGH_AT => self.high_at = value,
                LOW_AT => self.low_at = value,
                CONTROL => self.control = value,
                _ => panic!("register {offset:#x} is not written"),
            }
        }
    }

    #[test]
    fn the_words_are_where_the_driver_has_them() {
        assert_eq!([COUNT, HIGH_AT, LOW_AT, CONTROL], [0x0, 0x4, 0x8, 0xc]);
        assert_eq!(RUNS, 0b1001);
    }

    /// A block that ran is made to stand still by one write, and makes no pulse from then on.
    #[test]
    fn the_block_is_made_to_stand_still_first() {
        let mut found = Model::default();
        for (offset, value) in [(HIGH_AT, 1_250), (LOW_AT, 2_500), (CONTROL, RUNS)] {
            found.write(offset, value);
        }
        found.pass(10_000);
        assert_eq!(found.apart(), [2_501; 3]);
        found.written.clear();
        let mut pulses = Pulses::stopped(found);
        assert_eq!(pulses.regs.written, [(0xc, 0)]);
        assert_eq!(pulses.counts(), None);
        pulses.regs.pass(10_000);
        assert_eq!(pulses.regs.rose.len(), 4);
    }

    /// A rate is written with the block standing still: the control to nothing, the two
    /// numbers, the count to nothing, and the control to run. Its pulses are then one count
    /// further apart than the number written, by this model, and the pin goes high half the
    /// number into each.
    #[test]
    fn a_rate_is_written_with_the_block_standing_still_and_its_pulses_are_that_far_apart() {
        for counts in [50_000, 10_000, 2_500, 1_000, 7] {
            let mut pulses = Pulses::stopped(Model::default());
            pulses.regs.written.clear();
            pulses.set(Some(counts));
            assert_eq!(
                pulses.regs.written,
                [
                    (0xc, 0),
                    (0x4, counts / 2),
                    (0x8, counts),
                    (0x0, 0),
                    (0xc, 0b1001),
                ]
            );
            assert_eq!(pulses.counts(), Some(counts));
            pulses.regs.pass(5 * u64::from(counts));
            assert_eq!(pulses.regs.rose[0], u64::from(counts / 2));
            assert_eq!(pulses.regs.apart(), [u64::from(counts) + 1; 4]);
        }
    }

    /// The rate that is set already is not written again, so pulses that are to go on are not
    /// begun again: not a word is written, however often it is asked for.
    #[test]
    fn the_rate_that_is_set_is_not_written_again() {
        let mut pulses = Pulses::stopped(Model::default());
        pulses.set(Some(2_500));
        pulses.regs.pass(1_000);
        pulses.regs.written.clear();
        for _ in 0..100 {
            pulses.set(Some(2_500));
            pulses.regs.pass(1_000);
        }
        assert!(pulses.regs.written.is_empty());
        assert!(pulses.regs.apart().iter().all(|apart| *apart == 2_501));
        assert_eq!(pulses.regs.rose.len(), 40);

        let mut still = Pulses::stopped(Model::default());
        still.regs.written.clear();
        still.set(None);
        assert!(still.regs.written.is_empty());
    }

    /// From one rate to another the block stands still while the new one is written, and from a
    /// rate to none it is made to stand still by one write and makes no pulse more.
    #[test]
    fn another_rate_is_written_as_the_first_was_and_none_is_one_write() {
        let mut pulses = Pulses::stopped(Model::default());
        pulses.set(Some(2_500));
        pulses.regs.pass(6_000);
        pulses.regs.written.clear();
        pulses.set(Some(1_000));
        assert_eq!(
            pulses.regs.written,
            [(0xc, 0), (0x4, 500), (0x8, 1_000), (0x0, 0), (0xc, 0b1001)]
        );
        pulses.regs.pass(3_000);
        // Two at the first rate, and three at the second, whose first is half its number on.
        assert_eq!(pulses.regs.rose, [1_250, 3_751, 6_500, 7_501, 8_502]);

        pulses.regs.written.clear();
        pulses.set(None);
        assert_eq!(pulses.regs.written, [(0xc, 0)]);
        assert_eq!(pulses.counts(), None);
        pulses.regs.pass(10_000);
        assert_eq!(pulses.regs.rose.len(), 5);
    }

    /// Eight words, each holding where it is, so that a write of a wrong word shows.
    fn words() -> [u32; 8] {
        core::array::from_fn(|i| 0xa000_0000 | (4 * i as u32))
    }

    #[test]
    fn the_mapped_registers_are_words_at_their_offsets() {
        let mut page = words();
        // SAFETY: eight words, for as long as the test runs.
        let mut mmio = unsafe { Mmio::new(page.as_mut_ptr().cast()) };
        for (n, offset) in [COUNT, HIGH_AT, LOW_AT, CONTROL].into_iter().enumerate() {
            mmio.write(offset, 0x5500 + n as u32);
        }
        let mut want = words();
        for (n, word) in want.iter_mut().take(4).enumerate() {
            *word = 0x5500 + n as u32;
        }
        assert_eq!(page, want);
    }

    /// The mapped registers take the driver's four writes and refuse every other: the block's
    /// second output, which begins at 0x10, among them.
    #[test]
    fn the_mapped_registers_refuse_every_other_write() {
        for offset in 0..0x20 {
            // Eight words, so a write the assertion let through would be in bounds.
            let written = std::panic::catch_unwind(|| {
                let mut page = words();
                // SAFETY: eight words, for as long as the closure runs.
                let mut mmio = unsafe { Mmio::new(page.as_mut_ptr().cast()) };
                mmio.write(offset, 0);
            });
            let listed = [0x0, 0x4, 0x8, 0xc].contains(&offset);
            assert_eq!(written.is_ok(), listed, "a write at {offset:#x}");
            if let Err(refused) = written {
                let message = *refused.downcast::<String>().unwrap();
                assert_eq!(message, format!("no register written at {offset:#x}"));
            }
        }
    }
}
