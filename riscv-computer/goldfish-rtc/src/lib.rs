//! A reader of the Goldfish clock, the real-time clock of QEMU's `virt` machine: its device tree
//! lists `rtc@101000`, `compatible = "google,goldfish-rtc"`, `reg = <0x00 0x101000 0x00 0x1000>`
//! (the tree QEMU 11.1.3 gives seL4's build; `hw/riscv/virt.c` puts it there). It is the pump
//! guard's time on QEMU, read by polling (`docs/pump-guard.md`, "Open", "Time").
//!
//! The registers are QEMU's model of the device, `hw/rtc/goldfish_rtc.c` at v11.1.3 (qemu/qemu
//! 34105b22, read 2026-12-25): it takes only 32-bit accesses, little-endian as `virt` makes it;
//! register 0x00 read is the low half of the time in nanoseconds, and that read also keeps the
//! high half as it was then, which register 0x04 read gives. So the low half is read first, and
//! the two halves are of one moment. The time is the host's clock, which can be set back.
//!
//! **What is kept is the device's, and not a reader's.** Where more than one partition reads the
//! clock, one that is stopped between its two reads finds the high half as another's read left it.
//! Each time the low half comes round, every 4.3 seconds, that can be one more than its own low
//! half had: a time 4.3 seconds from now. Such a reader is to use [`Clock::nanoseconds_shared`].
//! The brain's parts, three of which read the one clock, were seen to be given such times before
//! they did (2026-12-30).
//!
//! The driver reads those two registers and writes none: the device's alarm and its interrupt, at
//! 0x08 to 0x1c, are left alone, and a mapping that can't be written is enough for it.
//!
//! The device is reached through [`Registers`], so the driver is tested on the host against a
//! model of it (the tests below) and runs on seL4 against the mapped device ([`Mmio`]), in the
//! pump guard's pump side and in step 3's timekeeper, whose runs give QEMU `-rtc clock=vm`.
#![cfg_attr(not(test), no_std)]

/// The low 32 bits of the time, read. The read keeps the high 32 for [`TIME_HIGH`].
pub const TIME_LOW: usize = 0x00;
/// The high 32 bits of the time, as they were at the last read of [`TIME_LOW`].
pub const TIME_HIGH: usize = 0x04;

/// The clock's two time registers, by offset in bytes.
pub trait Registers {
    fn read(&mut self, offset: usize) -> u32;
}

/// The registers, mapped into the partition's address space.
pub struct Mmio {
    base: *const u32,
}

impl Mmio {
    /// # Safety
    ///
    /// `base` is mapped, uncached, to a Goldfish clock's registers, for as long as this lives, and
    /// is a multiple of 4.
    pub unsafe fn new(base: *const u8) -> Self {
        Self { base: base.cast() }
    }
}

impl Registers for Mmio {
    fn read(&mut self, offset: usize) -> u32 {
        assert!(
            offset == TIME_LOW || offset == TIME_HIGH,
            "no time register at {offset:#x}"
        );
        // SAFETY: `new`'s caller mapped the registers, and the offset is one of the first two.
        unsafe { core::ptr::read_volatile(self.base.byte_add(offset)) }
    }
}

/// The clock.
pub struct Clock<R> {
    regs: R,
}

impl<R: Registers> Clock<R> {
    pub fn new(regs: R) -> Self {
        Self { regs }
    }

    /// The time now, in nanoseconds.
    pub fn nanoseconds(&mut self) -> u64 {
        let low = self.regs.read(TIME_LOW);
        let high = self.regs.read(TIME_HIGH);
        u64::from(high) << 32 | u64::from(low)
    }

    /// The time now, in nanoseconds, where others read the same clock and may do so between any two
    /// of this one's reads. It reads both halves until the high one is the same twice. The second
    /// low half was read between those two, and the high half only ever rises, so it is that one's
    /// too.
    pub fn nanoseconds_shared(&mut self) -> u64 {
        let mut before = None;
        loop {
            let now = self.nanoseconds();
            if before == Some(now >> 32) {
                return now;
            }
            before = Some(now >> 32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// QEMU's model of the clock (`goldfish_rtc_read`), on a clock that goes on by `step` at
    /// every read: the low register gives the time's low half and keeps its high half, and the
    /// high register gives what was kept.
    struct Model {
        now: u64,
        step: u64,
        kept_high: u32,
        read: Vec<usize>,
    }

    impl Model {
        fn at(now: u64, step: u64) -> Self {
            Self {
                now,
                step,
                // What no read has kept yet: a value no time below has in its high half.
                kept_high: 0xdead_beef,
                read: Vec::new(),
            }
        }
    }

    impl Registers for Model {
        fn read(&mut self, offset: usize) -> u32 {
            self.read.push(offset);
            let now = self.now;
            self.now = now.wrapping_add(self.step);
            match offset {
                TIME_LOW => {
                    self.kept_high = (now >> 32) as u32;
                    now as u32
                }
                TIME_HIGH => self.kept_high,
                _ => panic!("register {offset:#x} is not read"),
            }
        }
    }

    #[test]
    fn the_time_is_its_two_halves_low_read_first() {
        for now in [
            0,
            1,
            0xffff_ffff,
            0x1_0000_0000,
            0x1234_5678_9abc_def0,
            // 2026-12-25 in nanoseconds since 1970, about what QEMU's clock gives.
            1_798_156_800_000_000_000,
            u64::MAX,
        ] {
            let mut clock = Clock::new(Model::at(now, 0));
            assert_eq!(clock.nanoseconds(), now, "{now:#x}");
            assert_eq!(clock.regs.read, [TIME_LOW, TIME_HIGH], "{now:#x}");
        }
    }

    /// The clock goes over a 32-bit boundary between the two reads: the time given is the moment
    /// of the first, not a low half from before the boundary under a high half from after it.
    #[test]
    fn the_two_halves_are_of_one_moment() {
        let mut clock = Clock::new(Model::at(0x0000_0007_ffff_ffff, 1));
        assert_eq!(clock.nanoseconds(), 0x0000_0007_ffff_ffff);
        assert_eq!(clock.nanoseconds(), 0x0000_0008_0000_0001);
    }

    /// A clock that others read too: after this one's `stopped`th read time goes on by `away`, and
    /// another reads the low half.
    struct Shared {
        clock: Model,
        stopped: usize,
        away: u64,
    }

    impl Registers for Shared {
        fn read(&mut self, offset: usize) -> u32 {
            let half = self.clock.read(offset);
            if self.clock.read.len() == self.stopped {
                self.clock.now += self.away;
                self.clock.read(TIME_LOW);
            }
            half
        }
    }

    /// Wherever a reader is stopped, and for however long, the time it gives is one between when it
    /// began and when it was done. With two reads alone it is not: that is what this is for.
    #[test]
    fn a_time_is_right_wherever_another_reads_the_clock_meanwhile() {
        let shared = |now, stopped, away| Shared {
            clock: Model::at(now, 1),
            stopped,
            away,
        };
        let mut wrong = 0;
        for from in 0x7_ffff_fff0..=0x8_0000_0004_u64 {
            for stopped in 1..=6 {
                for away in [
                    0,
                    1,
                    7,
                    0x1000_0000,
                    0xffff_ffff,
                    0x1_0000_0000,
                    0x3_0000_0005,
                ] {
                    let mut clock = Clock::new(shared(from, stopped, away));
                    let given = clock.nanoseconds_shared();
                    let done = clock.regs.clock.now;
                    assert!(
                        (from..=done).contains(&given),
                        "{from:#x} {stopped} {away:#x}"
                    );

                    let mut clock = Clock::new(shared(from, stopped, away));
                    let given = clock.nanoseconds();
                    wrong += u32::from(given > clock.regs.clock.now);
                }
            }
        }
        assert!(wrong > 0);
    }

    #[test]
    fn each_call_reads_the_clock_again() {
        let mut clock = Clock::new(Model::at(1_000, 500));
        assert_eq!(
            [
                clock.nanoseconds(),
                clock.nanoseconds(),
                clock.nanoseconds()
            ],
            [1_000, 2_000, 3_000]
        );
        assert_eq!(clock.regs.read.len(), 6);
    }

    #[test]
    fn the_mapped_registers_are_read_as_words_four_bytes_apart() {
        // The words past the first two stand for the alarm's, which are not read; there are
        // enough of them that a read at four words, not four bytes, would be in bounds.
        let words: [u32; 5] = [
            0x9abc_def0,
            0x1234_5678,
            0x5555_5555,
            0xaaaa_aaaa,
            0x3333_3333,
        ];
        // SAFETY: five words, for as long as the test runs.
        let mut clock = Clock::new(unsafe { Mmio::new(words.as_ptr().cast()) });
        assert_eq!(clock.nanoseconds(), 0x1234_5678_9abc_def0);
    }

    #[test]
    fn the_mapped_registers_refuse_every_offset_but_the_two() {
        // The alarm's registers first: were one let through, its read would be a word in bounds.
        let alarms = (0x08..0x24).step_by(4);
        for offset in alarms.chain((0..0x24).filter(|o| o % 4 != 0)) {
            let refused = std::panic::catch_unwind(|| {
                // Ten words, so a read the assertion let through would be in bounds.
                let words = [0u32; 10];
                // SAFETY: ten words, for as long as the closure runs.
                let mut mmio = unsafe { Mmio::new(words.as_ptr().cast()) };
                mmio.read(offset)
            });
            let message = *refused.unwrap_err().downcast::<String>().unwrap();
            assert_eq!(message, format!("no time register at {offset:#x}"));
        }
    }
}
