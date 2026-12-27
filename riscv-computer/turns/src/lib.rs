//! A partition's measure of its own turns in seL4's domain schedule
//! (`docs/riscv-computer.md`, "The steps", step 3), and the lines it reports them in.
//!
//! seL4 runs one domain's threads at a time, each domain for the kernel ticks its entry in the
//! schedule gives it, and then the next (`timerTick`, `nextDomain`, `src/kernel/thread.c`, seL4
//! at 3338f802). A thread that does nothing but read a clock sees that from inside: its readings
//! come close together while its domain runs, and far apart across the others' turns. [`Measure`]
//! reads a clock over and over and takes two readings a threshold or more apart as a wait, the
//! end of one turn of its own and the start of the next. For each turn it keeps a [`Turn`]: how
//! long the turn ran, how long the wait after it was, the longest it went between two readings
//! inside the turn, and how far each other partition's count rose over the wait. Each of those
//! partitions counts for as long as it runs, in a page the measuring one reads ([`Counts`]), so
//! a count that rose over a wait is a partition that ran in it. It also counts every gap between
//! two readings inside a turn by its size, in powers of two ([`Measure::gaps`]).
//!
//! What it can't tell: what ran in a wait beyond those counts, the kernel and the firmware under
//! it included; a turn's true edges, which are up to one gap between readings inside what it
//! takes them for; and a stall inside a turn as long as the threshold, which it takes for a wait,
//! one in which no count rose.
//!
//! Its rules are the tests below, on a clock and counts that are scripts. That it measures a
//! kernel's turns is the build tool's to show, on QEMU and on the board
//! (`riscv-computer/xtask/src/turns.rs`).
#![cfg_attr(not(test), no_std)]

use core::fmt::{self, Write};

/// A count that goes up, at a rate its holder knows.
pub trait Clock {
    fn ticks(&mut self) -> u64;
}

/// The counts of `N` other partitions, each as it is now.
pub trait Counts<const N: usize> {
    fn counts(&mut self) -> [u64; N];
}

/// One turn of the measuring partition's, and the wait after it, in the clock's ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn<const N: usize> {
    /// From the turn's first reading of the clock to its last.
    pub ran: u64,
    /// From the turn's last reading to the next turn's first.
    pub waited: u64,
    /// The longest between two readings inside the turn.
    pub longest: u64,
    /// How far each other partition's count rose from this turn's first reading to the next
    /// turn's first.
    pub counted: [u64; N],
}

impl<const N: usize> Turn<N> {
    /// A turn of nothing: what a record holds before it is measured.
    pub const NONE: Self = Self {
        ran: 0,
        waited: 0,
        longest: 0,
        counted: [0; N],
    };
}

/// The clock gave one reading this many times running: it is taken to stand still.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped;

/// How many readings running may be the same before the clock is taken to stand still: more
/// than a clock that counts slower than the loop reads it gives, and few enough to say so in
/// about a second.
pub const STILL: u32 = 1 << 24;

/// How many sizes gaps are counted in: one for each power of two a `u64` has.
pub const SIZES: usize = 64;

/// Which of [`SIZES`] a gap is counted in: `n` for a gap from 2^n up to 2^(n+1), and 0 for a
/// gap of nothing too.
pub fn size(gap: u64) -> usize {
    gap.checked_ilog2().unwrap_or(0) as usize
}

/// The measure, between two turns: see the module's doc.
pub struct Measure<C, O, const N: usize> {
    clock: C,
    others: O,
    /// A gap between two readings this long, or longer, is a wait.
    wait: u64,
    /// The current turn's first reading.
    began: u64,
    /// The last reading.
    last: u64,
    /// The others' counts at the current turn's first reading.
    counts: [u64; N],
    gaps: [u64; SIZES],
}

impl<C: Clock, O: Counts<N>, const N: usize> Measure<C, O, N> {
    /// Reads the clock until two readings are `wait` apart or more: the later is the first of
    /// a turn, which the first call of [`Measure::turn`] measures. What ran before it, part of a
    /// turn, is not measured.
    pub fn begin(mut clock: C, mut others: O, wait: u64) -> Result<Self, Stopped> {
        let mut last = clock.ticks();
        let mut same = 0;
        loop {
            let now = clock.ticks();
            if now.saturating_sub(last) >= wait {
                let counts = others.counts();
                return Ok(Self {
                    clock,
                    others,
                    wait,
                    began: now,
                    last: now,
                    counts,
                    gaps: [0; SIZES],
                });
            }
            if now == last {
                same += 1;
                if same == STILL {
                    return Err(Stopped);
                }
            } else {
                same = 0;
            }
            last = last.max(now);
        }
    }

    /// Reads the clock until the current turn has ended and the next has begun, and gives the
    /// one that ended. A reading earlier than the one before it is a gap of nothing.
    pub fn turn(&mut self) -> Result<Turn<N>, Stopped> {
        let mut longest = 0;
        let mut same = 0;
        loop {
            let now = self.clock.ticks();
            let gap = now.saturating_sub(self.last);
            if gap >= self.wait {
                let counts = self.others.counts();
                let turn = Turn {
                    ran: self.last - self.began,
                    waited: gap,
                    longest,
                    counted: core::array::from_fn(|i| counts[i].wrapping_sub(self.counts[i])),
                };
                self.began = now;
                self.last = now;
                self.counts = counts;
                return Ok(turn);
            }
            if now == self.last {
                same += 1;
                if same == STILL {
                    return Err(Stopped);
                }
            } else {
                same = 0;
            }
            self.gaps[size(gap)] += 1;
            longest = longest.max(gap);
            self.last = self.last.max(now);
        }
    }

    /// How many gaps between two readings inside a turn were of each size ([`size`]), over every
    /// turn measured so far. A wait is no gap inside a turn, and is not among them.
    pub fn gaps(&self) -> &[u64; SIZES] {
        &self.gaps
    }

    /// A reading of the clock, which the measure doesn't keep: for a span of the caller's own.
    pub fn reading(&mut self) -> u64 {
        self.clock.ticks()
    }
}

/// How many turns step 3's timekeeper measures on QEMU (`tentzhen-step3`): a second of them, by
/// its schedule's 20 ms round (`STEP3_TICKS`, in `tentzhen-system`).
pub const QEMU_TURNS: usize = 50;
/// How many ticks its clock there counts in a second: QEMU's Goldfish clock counts nanoseconds
/// (`tentzhen-goldfish-rtc`).
pub const QEMU_HZ: u64 = 1_000_000_000;
/// How many turns it measures on the board: a minute of them.
pub const BOARD_TURNS: usize = 3_000;

/// The threshold step 3's timekeeper gives [`Measure`]: a gap between two readings of a
/// thousandth of a second or more, by a clock of `hz` ticks a second, is a wait. A kernel tick
/// here is 2 ms and the shortest turn of another domain two of them (`STEP3_TICKS`); what the
/// kernel and the firmware take inside a turn is `unknown` until it is measured, and a stall
/// this long would be taken for a wait.
pub const fn wait(hz: u64) -> u64 {
    hz / 1_000
}

/// The measuring partition's first line.
pub const UP: &str = "tentzhen-step3: partition a up";
/// Its last line.
pub const DONE: &str = "tentzhen-step3: done";
/// Its last line when its clock stands still, in place of everything after [`UP`] or
/// [`measuring`]'s line.
pub const STOPPED: &str = "tentzhen-step3: the clock stands still";

/// The line before it measures: how many turns it is to measure, and how many ticks its clock
/// counts in a second.
pub fn measuring(out: &mut impl Write, turns: usize, hz: u64) -> fmt::Result {
    writeln!(
        out,
        "tentzhen-step3: measuring {turns} turns by a clock of {hz} Hz"
    )
}

/// The line after it has measured: how many of the clock's ticks passed from when
/// [`measuring`]'s line was written to when this one is.
pub fn measured(out: &mut impl Write, span: u64) -> fmt::Result {
    writeln!(out, "tentzhen-step3: measured in {span} ticks")
}

/// A turn's line: which turn it is, counted from 0, and what [`Turn`] holds of it.
pub fn turn_line<const N: usize>(
    out: &mut impl Write,
    index: usize,
    turn: &Turn<N>,
) -> fmt::Result {
    write!(
        out,
        "turn {index}: ran {}, waited {}, longest {}, counted",
        turn.ran, turn.waited, turn.longest
    )?;
    for count in turn.counted {
        write!(out, " {count}")?;
    }
    writeln!(out)
}

/// A line for one size of gap ([`size`]): how many gaps inside the turns were of it.
pub fn gaps_line(out: &mut impl Write, size: usize, count: u64) -> fmt::Result {
    writeln!(out, "gaps from 2^{size}: {count}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clock that gives the readings it is scripted, in order, and fails the test past them.
    struct Script(Box<dyn Iterator<Item = u64>>);

    impl Script {
        fn of(readings: impl IntoIterator<Item = u64> + 'static) -> Self {
            Self(Box::new(readings.into_iter()))
        }
    }

    impl Clock for Script {
        fn ticks(&mut self) -> u64 {
            self.0.next().expect("a reading past the script")
        }
    }

    /// Counts as scripted, each given once, in order, and a failed test past them.
    struct Others<const N: usize>(Vec<[u64; N]>);

    impl<const N: usize> Others<N> {
        fn of(counts: impl IntoIterator<Item = [u64; N]>) -> Self {
            let mut counts: Vec<_> = counts.into_iter().collect();
            counts.reverse();
            Self(counts)
        }
    }

    impl<const N: usize> Counts<N> for &mut Others<N> {
        fn counts(&mut self) -> [u64; N] {
            self.0.pop().expect("a count past the script")
        }
    }

    /// One other partition, whose count stays at nothing, read up to `reads` times.
    fn idle(reads: usize) -> Others<1> {
        Others::of(std::iter::repeat_n([0], reads))
    }

    /// Readings `step` apart, from `from`, `count` of them.
    fn run(from: u64, step: u64, count: u64) -> impl Iterator<Item = u64> {
        (0..count).map(move |i| from + i * step)
    }

    /// A turn is from the first reading after a wait to the last before the next; what ran
    /// before the first wait is not one. The counts are read once as the measure begins and once
    /// as each turn ends, and a turn's are how far they rose between.
    #[test]
    fn a_turn_runs_from_one_wait_to_the_next() {
        // Part of a turn; a wait of 5,000; a turn of 101 readings 10 apart, but for one gap of
        // 40 among them; a wait of 7,000; a turn of 51 readings; a wait of 5,000.
        let readings = run(100, 10, 30)
            .chain(run(5_390, 10, 60))
            .chain(run(6_020, 10, 41))
            .chain(run(13_420, 10, 51))
            .chain([18_920]);
        let mut others = Others::of([[7, 70], [10, 75], [10, 95], [99, 99]]);
        let mut m = Measure::begin(Script::of(readings), &mut others, 1_000).unwrap();
        assert_eq!(
            m.turn(),
            Ok(Turn {
                ran: 6_420 - 5_390,
                waited: 7_000,
                longest: 40,
                counted: [3, 5],
            })
        );
        assert_eq!(
            m.turn(),
            Ok(Turn {
                ran: 500,
                waited: 5_000,
                longest: 10,
                counted: [0, 20],
            })
        );
        // Every reading was taken, and the counts were read three times.
        assert!(m.clock.0.next().is_none());
        assert_eq!(m.others.0, [[99, 99]]);

        // A count that came round is still how far it rose.
        let mut others = Others::of([[u64::MAX], [2]]);
        let readings = [0, 1_000, 1_001, 2_001];
        let mut m = Measure::begin(Script::of(readings), &mut others, 1_000).unwrap();
        assert_eq!(m.turn().unwrap().counted, [3]);
    }

    /// Two readings are a wait from the threshold on, and a gap inside the turn below it. The
    /// timekeeper's threshold is a thousandth of a second of its clock.
    #[test]
    fn a_gap_is_a_wait_from_the_threshold_on() {
        assert_eq!([wait(QEMU_HZ), wait(24_000_000)], [1_000_000, 24_000]);
        let mut others = idle(3);
        let readings = [0, 999, 1_999, 2_998, 3_998, 3_999, 5_000];
        let mut m = Measure::begin(Script::of(readings), &mut others, 1_000).unwrap();
        // The measure began at 1,999: 999 was no wait, and 1,000 was.
        assert_eq!(m.began, 1_999);
        assert_eq!(
            m.turn(),
            Ok(Turn {
                ran: 999,
                waited: 1_000,
                longest: 999,
                counted: [0],
            })
        );
        assert_eq!(
            m.turn(),
            Ok(Turn {
                ran: 1,
                waited: 1_001,
                longest: 1,
                counted: [0],
            })
        );
    }

    /// Each gap inside a turn is counted by its power of two; a wait is counted in none.
    #[test]
    fn gaps_inside_a_turn_are_counted_by_their_size() {
        assert_eq!(
            [0, 1, 2, 3, 4, 7, 8, 1 << 20, (1 << 21) - 1, u64::MAX].map(size),
            [0, 0, 1, 1, 2, 2, 3, 20, 20, 63]
        );
        let mut others = idle(3);
        // After the first wait: gaps of 0, 1, 2, 3, 600 and 4, a wait, a gap of 5, a wait.
        let readings = [
            0, 5_000, 5_000, 5_001, 5_003, 5_006, 5_606, 5_610, 9_000, 9_005, 12_000,
        ];
        let mut m = Measure::begin(Script::of(readings), &mut others, 1_000).unwrap();
        assert_eq!(m.turn().unwrap().longest, 600);
        let mut want = [0; SIZES];
        (want[0], want[1], want[2], want[9]) = (2, 2, 1, 1);
        assert_eq!(m.gaps(), &want);
        m.turn().unwrap();
        want[2] = 2;
        assert_eq!(m.gaps(), &want);
        assert_eq!(m.gaps().iter().sum::<u64>(), 7);
    }

    /// A clock that gives one reading [`STILL`] times running, after the first, is reported, as
    /// the measure begins and inside a turn; one time fewer is not, and at another reading the
    /// count of the same starts again.
    #[test]
    fn a_clock_that_stands_still_is_reported() {
        let still = STILL as usize;
        let stuck = |at: u64, times: usize| std::iter::repeat_n(at, times);
        let mut others = idle(5);
        let began = Measure::begin(Script::of(stuck(40, still + 1)), &mut others, 1_000);
        assert_eq!(began.err(), Some(Stopped));
        // One fewer of the same, the same of another, and then it goes on.
        let readings = stuck(40, still)
            .chain(stuck(41, still))
            .chain([2_000, 2_001, 4_000]);
        let mut m = Measure::begin(Script::of(readings), &mut others, 1_000).unwrap();
        assert_eq!(m.turn().unwrap().ran, 1);

        let readings = [0].into_iter().chain(stuck(1_000, still + 1));
        let mut m = Measure::begin(Script::of(readings), &mut others, 1_000).unwrap();
        assert_eq!(m.turn(), Err(Stopped));
        let readings = [0]
            .into_iter()
            .chain(stuck(1_000, still))
            .chain(stuck(1_001, still))
            .chain([3_000]);
        let mut m = Measure::begin(Script::of(readings), &mut others, 1_000).unwrap();
        assert_eq!(
            m.turn(),
            Ok(Turn {
                ran: 1,
                waited: 1_999,
                longest: 1,
                counted: [0],
            })
        );
        // The gaps of nothing, and the one of 1.
        assert_eq!(m.gaps()[0], 2 * u64::from(STILL) - 1);
    }

    /// A reading earlier than the one before it is a gap of nothing, and the next gap is from
    /// the later of the two.
    #[test]
    fn a_clock_that_goes_back_is_a_gap_of_nothing() {
        let mut others = idle(2);
        let readings = [50, 10, 1_049, 2_049, 3_000, 2_001, 3_001, 4_001];
        let mut m = Measure::begin(Script::of(readings), &mut others, 1_000).unwrap();
        // 1,049 was no wait, as it would have been from 10, and 2,049 was.
        assert_eq!(m.began, 2_049);
        // 3,001 was no wait, as it would have been from 2,001.
        assert_eq!(
            m.turn(),
            Ok(Turn {
                ran: 3_001 - 2_049,
                waited: 1_000,
                longest: 951,
                counted: [0],
            })
        );
    }

    /// The lines, as the build tool reads them.
    #[test]
    fn the_report_s_lines_are_these() {
        let mut out = String::new();
        measuring(&mut out, 3_000, 24_000_000).unwrap();
        measured(&mut out, 1_440_000_123).unwrap();
        let turn = Turn {
            ran: 239_871,
            waited: 240_131,
            longest: 190,
            counted: [601_234, 400_812],
        };
        turn_line(&mut out, 2_999, &turn).unwrap();
        turn_line(&mut out, 0, &Turn::<0>::NONE).unwrap();
        gaps_line(&mut out, 7, 12_000).unwrap();
        assert_eq!(
            out,
            "tentzhen-step3: measuring 3000 turns by a clock of 24000000 Hz\n\
             tentzhen-step3: measured in 1440000123 ticks\n\
             turn 2999: ran 239871, waited 240131, longest 190, counted 601234 400812\n\
             turn 0: ran 0, waited 0, longest 0, counted\n\
             gaps from 2^7: 12000\n"
        );
        assert_eq!(
            [UP, DONE, STOPPED],
            [
                "tentzhen-step3: partition a up",
                "tentzhen-step3: done",
                "tentzhen-step3: the clock stands still"
            ]
        );
    }
}
