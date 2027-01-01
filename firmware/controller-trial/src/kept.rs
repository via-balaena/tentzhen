//! What a trial keeps from one start of the chip's to the next, in a piece of memory that no start
//! touches: whole words, so that one that is cut short leaves none half written.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use crate::found::{Blind, Found, NONE, Result, Saw, Wrong};
use crate::{Fails, LOST, Leaves, TIMES};
use tentzhen_controller::CYCLES;

/// A place in it.
#[derive(Clone, Copy)]
pub(crate) enum At {
    /// It is this trial's, as [`MARK`] and its opposite say.
    Mark,
    Opposite,
    /// How many starts there were, and what was wrong first.
    Starts,
    Wrong,
    /// A try is going on.
    Goes,
    /// Of the one that goes on: whether it has failed, and when; when a light was last seen on;
    /// whether both were seen off, and when. Each is by the clock that times it, and so many of
    /// that clock's ticks were so many microseconds.
    Failed,
    When,
    On,
    IsOff,
    Off,
    Ticks,
    Micros,
    /// The controller's longest turn, in microseconds, when it last set the watchdog, and the
    /// ring's slowest and fastest, in thousands of cycles a second.
    Turn,
    Set,
    Slowest,
    Fastest,
    /// How many starts were given a number that one before had.
    Same,
    /// What the controller saw of the plug's wire and the button's in its last turn before the
    /// failure, and, when the lights never came on, whether the brain heard it and what fault it
    /// told of.
    Open,
    Button,
    Heard,
    Fault,
    /// The next start is to begin anew, with the brain in here, or with the board's ([`FAR`]), or
    /// the trial of what fails at the other end ([`THEIRS`]).
    Again,
    /// The brain is the board's.
    Far,
    /// Which kinds of failure are left out ([`Leaves::bits`]).
    Left,
    /// What the third clock read once the crystal had stopped and the pins were off, and at the
    /// start after that, both from the failure on.
    Read,
    Start,
    /// The results, [`EACH`] words for each of [`Fails::ALL`], and then the numbers.
    Results,
}

/// In [`At::Again`].
pub(crate) const FAR: u32 = 2;
pub(crate) const THEIRS: u32 = 3;

const MARK: u32 = 0x7e57_ab1e;
const EACH: usize = 9;
const TRIED: usize = Fails::ALL.len();
const NUMBERS: usize = At::Results as usize + EACH * TRIED;
/// Where the words of the trial of what fails at the other end begin ([`crate::theirs`]).
pub(crate) const OURS: usize = NUMBERS + TRIED * TIMES as usize;
pub const WORDS: usize = OURS + crate::theirs::WORDS;

/// The memory.
pub struct Kept([AtomicU32; WORDS]);

impl Kept {
    pub const fn new() -> Self {
        Self([const { AtomicU32::new(0) }; WORDS])
    }

    pub(crate) fn word(&self, at: usize) -> u32 {
        self.0.get(at).map_or(0, |word| word.load(Relaxed))
    }

    pub(crate) fn put(&self, at: usize, word: u32) {
        if let Some(place) = self.0.get(at) {
            place.store(word, Relaxed);
        }
    }

    pub(crate) fn get(&self, at: At) -> u32 {
        self.word(at as usize)
    }

    pub(crate) fn set(&self, at: At, word: u32) {
        self.put(at as usize, word);
    }

    pub(crate) fn most(&self, at: At, word: u32) {
        self.set(at, self.get(at).max(word));
    }

    /// Everything anew, for a trial that leaves these out.
    pub(crate) fn begin(&self, leaves: Leaves) {
        for word in &self.0 {
            word.store(0, Relaxed);
        }
        self.set(At::Left, leaves.bits());
        self.set(At::Slowest, u32::MAX);
        self.set(At::Read, NONE);
        self.set(At::Start, NONE);
        self.set(At::Mark, MARK);
        self.set(At::Opposite, !MARK);
    }

    /// Whether it is still what a trial kept.
    pub(crate) fn whole(&self) -> bool {
        self.get(At::Mark) == MARK && self.get(At::Opposite) == !MARK
    }

    /// The first that is wrong ends the trial.
    pub(crate) fn wrong(&self, what: Wrong) {
        if self.get(At::Wrong) == 0 {
            self.set(At::Wrong, what as u32);
        }
    }

    /// Whether it waits for a wire. Once both are good, [`again`](Self::again) and a start of the
    /// chip's begin it anew. One with the board's brain waits for none: the computer that works
    /// that brain is to be there when it begins.
    pub fn waits(&self) -> bool {
        self.get(At::Wrong) == Wrong::Wires as u32 && self.get(At::Far) == 0
    }

    /// The next start begins anew: with the board's brain if it is `far`, or with the one in here.
    pub fn again(&self, far: bool) {
        self.set(At::Again, if far { FAR } else { 1 });
    }

    /// The next start begins the trial of what fails at the other end, with the board's brain.
    pub fn again_theirs(&self) {
        self.set(At::Again, THEIRS);
    }

    /// What it leaves out. A word that is of no trial's leaves nothing out.
    pub(crate) fn leaves(&self) -> Leaves {
        Leaves::of(self.get(At::Left)).unwrap_or(Leaves::NOTHING)
    }

    /// What is to fail next, unless all have been tried or something was wrong.
    pub(crate) fn next(&self) -> Option<Fails> {
        let tried = self.get(At::Starts) as usize;
        match self.get(At::Wrong) {
            0 => self.leaves().tried().nth(tried / TIMES as usize),
            _ => None,
        }
    }

    /// What the last start was to have fail.
    pub(crate) fn going(&self) -> Option<Fails> {
        let one = (self.get(At::Starts) as usize).checked_sub(1)?;
        self.leaves().tried().nth(one / TIMES as usize)
    }

    /// One more start, with this number.
    pub(crate) fn numbered(&self, number: u32) {
        let starts = self.get(At::Starts) as usize;
        if (0..starts).any(|one| self.word(NUMBERS + one) == number) {
            self.set(At::Same, self.get(At::Same) + 1);
        }
        self.put(NUMBERS + starts, number);
        self.set(At::Starts, starts as u32 + 1);
    }

    /// The watchdog has `counted` so far by `now`, since it was last set.
    pub(crate) fn ring(&self, counted: u32, now: u32) {
        let passed = u64::from(now.wrapping_sub(self.get(At::Set)));
        let cycles = u64::from(counted) * u64::from(CYCLES) * 1_000;
        // The first look has nothing before it.
        if self.get(At::Set) == 0 || passed == 0 {
            return;
        }
        let ring = (cycles / passed) as u32;
        self.most(At::Fastest, ring);
        self.set(At::Slowest, self.get(At::Slowest).min(ring));
    }

    /// So many ticks of the clock that times this one, in microseconds.
    pub(crate) fn long(&self, ticks: u32) -> u32 {
        let micros = u64::from(ticks) * u64::from(self.get(At::Micros));
        let ticks = u64::from(self.get(At::Ticks)).max(1);
        u32::try_from(micros / ticks).unwrap_or(u32::MAX)
    }

    /// The one that went on is over. `program` says that the program saw it to its end, and not a
    /// start after it. A tick either way is what the clock may be off by.
    pub(crate) fn close(&self, program: bool, fault: u16) {
        let Some(what) = self.going() else {
            return;
        };
        let which = what as usize;
        let mut result = self.result(which);
        let when = self.get(At::When);
        let on = self.long(self.get(At::On).wrapping_sub(when).saturating_sub(1));
        let never = program && self.get(At::IsOff) == 0;
        let off = match never {
            true => 0,
            false => self.long(self.get(At::Off).wrapping_sub(when).saturating_add(1)),
        };
        result.times += 1;
        if on.max(off) >= LOST {
            result.lost += 1;
        } else if never {
            result.on = result.on.max(on);
            result.never += 1;
        } else {
            result.on = result.on.max(on);
            result.soonest = result.soonest.min(off);
            result.latest = result.latest.max(off);
            match program {
                true => result.program += 1,
                false => result.start += 1,
            }
        }
        result.faults += u32::from(fault != 0);
        self.results(which, &result);
        self.set(At::Failed, 0);
    }

    fn result(&self, which: usize) -> Result {
        let word = |at: usize| self.word(At::Results as usize + EACH * which + at);
        Result {
            times: word(0),
            on: word(1),
            // Kept as its opposite, so that nothing yet is the latest there is.
            soonest: !word(2),
            latest: word(3),
            program: word(4),
            start: word(5),
            never: word(6),
            faults: word(7),
            lost: word(8),
        }
    }

    fn results(&self, which: usize, result: &Result) {
        let words = [
            result.times,
            result.on,
            !result.soonest,
            result.latest,
            result.program,
            result.start,
            result.never,
            result.faults,
            result.lost,
        ];
        for (at, word) in words.into_iter().enumerate() {
            self.put(At::Results as usize + EACH * which + at, word);
        }
    }

    pub fn found(&self) -> Found {
        Found {
            far: self.get(At::Far) == 1,
            leaves: self.leaves(),
            wrong: Wrong::of(self.get(At::Wrong)),
            starts: self.get(At::Starts),
            same: self.get(At::Same),
            saw: Saw {
                open: self.get(At::Open) != 0,
                button: self.get(At::Button) != 0,
                heard: self.get(At::Heard) != 0,
                fault: self.get(At::Fault),
            },
            blind: Blind {
                read: self.get(At::Read),
                start: self.get(At::Start),
            },
            turn: self.get(At::Turn),
            ring: [self.get(At::Slowest), self.get(At::Fastest)],
            results: core::array::from_fn(|which| self.result(which)),
        }
    }
}

impl Default for Kept {
    fn default() -> Self {
        Self::new()
    }
}
