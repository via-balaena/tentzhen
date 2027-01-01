//! The trial of what fails at the other end of the wires (docs/machine-dock.md, "The trial of the
//! brain's side"): a part of the board's brain stands still, or a hand pulls the plug's wire.
//! Nothing is made to fail here. The controller runs as it is, with the board's brain at the other
//! end of the line, and what the lights' two pins read is looked at until they are off with the
//! run over, and for a while after, in which nothing is to bring them on again.
//!
//! **Off.** Both lights are off for a moment in a run that goes on, when the carriage is where it
//! was to go and the pump is to be off. So they count as off from the first turn in which both
//! pins read so and the controller has no run on ([`Controller::runs`]). A light that is on with
//! no run on is never taken for off.
//!
//! **From when.** The chip can't see a part of the brain stand still. It knows when it said the
//! word that the part stands still on: that its carriage is far from the middle of its rail
//! (`firmware/menu`'s `stands`). The part can't have that word before it is said. So the lights
//! were on for no longer after the part stood still than after the start of the turn in which the
//! last of the word went to the line. A pull of the plug's wire is timed from the start of the last
//! turn in which the wire was read to go to a ground.
//!
//! Each try is one start of the chip's, as in the other trial, and what came of each is kept by
//! itself ([`Came`]).

use core::fmt;

use tentzhen_controller::slider::Lights;
use tentzhen_controller::{Chip, Controller, Line};
use tentzhen_dock::{Ended, Readings};

use crate::found::numbers;
use crate::kept::{At, OURS, THEIRS};
use crate::{
    Bench, Brain, Ends, FAR_COMES_ON, First, Kept, Next, Saw, UNASKED, Wrong, any, micros,
};

/// How many tries there are in which a part of the brain stands still, and then in which a hand
/// pulls the plug's wire.
pub const STANDS: u32 = 30;
pub const PULLS: u32 = 3;
pub const TRIES: u32 = STANDS + PULLS;
/// The word that a part of the brain stands still on, as the brain's end has it (`firmware/menu`,
/// `stands`): the carriage is so far from where it is at a start, in micrometres.
pub const MIDDLE: i32 = 150_000;
pub const FAR: u32 = 16_000;
/// How long the lights are looked at once they are off, in microseconds: a second longer than a
/// part of the brain stands still. For a hand it is long enough to put the wire back in.
pub const WATCHES: u32 = 3_000_000;
pub const HAND_WATCHES: u32 = 10_000_000;
/// How long the lights may stay on before a try is given up, in microseconds: after the word, with
/// no word, and for a hand to pull the wire.
pub const GIVEN_UP: u32 = 1_000_000;
pub const NO_WORD: u32 = 10_000_000;
pub const HAND_GIVEN_UP: u32 = 120_000_000;
/// How long the lights may take to come on in a try by hand, in microseconds: the wire is to be
/// put back in first.
pub const HAND_COMES_ON: u32 = 120_000_000;
/// A time that is none: the lights never went off, or the controller never said why its run ended.
pub const NEVER: u32 = u32::MAX;

/// Its places in what is kept, after the other trial's.
pub(crate) const MODE: usize = OURS;
pub(crate) const STARTS: usize = OURS + 1;
const WRONG: usize = OURS + 2;
const GOES: usize = OURS + 3;
const TURN: usize = OURS + 4;
const SAME: usize = OURS + 5;
const SAW: usize = OURS + 6;
const NUMBERS: usize = SAW + 4;
const CAME: usize = NUMBERS + TRIES as usize;
const EACH: usize = 6;
pub(crate) const WORDS: usize = CAME + EACH * TRIES as usize - OURS;

/// Whether what the controller says of its carriage is the word.
pub(crate) fn far(readings: &Readings) -> bool {
    let carriage = readings.list().first();
    carriage.is_some_and(|at| at.abs_diff(MIDDLE) >= FAR)
}

/// Whether the next start is this trial's: it is to begin, or it goes on.
pub(crate) fn goes(kept: &Kept) -> bool {
    kept.get(At::Again) == THEIRS || kept.word(MODE) == 1
}

/// What a try's times are since.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Since {
    /// The try didn't come to its end.
    Nothing,
    /// The start of the turn in which the controller's word went to the line.
    Word,
    /// The start of the last turn in which the plug's wire was read to go to a ground.
    Wire,
    /// When both lights were first on: neither of those came before the lights were off.
    Lit,
}

impl Since {
    const ALL: [Since; 4] = [Since::Nothing, Since::Word, Since::Wire, Since::Lit];

    fn of(word: u32) -> Option<Self> {
        Since::ALL.into_iter().find(|since| *since as u32 == word)
    }
}

/// What came of one try. Times are in microseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Came {
    pub since: Since,
    /// The latest that a light was seen on.
    pub on: u32,
    /// When both were seen off with the run over, or [`NEVER`].
    pub off: u32,
    /// Why the controller's run ended, as the first thing it told the brain after that says, or
    /// [`NEVER`] if it told nothing.
    pub ended: u32,
    /// For how long the plug's wire had been read to go to a ground again when the lights were
    /// looked at last, or 0.
    pub back: u32,
    /// The fault that the controller told of last, or 0.
    pub fault: u32,
}

impl Came {
    const NONE: Came = Came {
        since: Since::Nothing,
        on: 0,
        off: 0,
        ended: 0,
        back: 0,
        fault: 0,
    };
}

/// [`Ended`], as a number in a line of text.
pub fn ended(why: Ended) -> u32 {
    match why {
        Ended::None => 0,
        Ended::Stop => 1,
        Ended::RanOut => 2,
        Ended::Button => 3,
        Ended::Wire => 4,
        Ended::Fault => 5,
        Ended::Asked => 6,
        Ended::Clock => 7,
    }
}

/// What the whole trial found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stood {
    pub wrong: Option<Wrong>,
    /// Of lights that never came on.
    pub saw: Saw,
    /// How many starts there were, and how many of their numbers had been given before.
    pub starts: u32,
    pub same: u32,
    /// The controller's longest turn, in microseconds.
    pub turn: u32,
    /// One for each start, in their order, and then those of no try.
    pub tries: [Came; TRIES as usize],
}

impl Stood {
    /// What is kept of it.
    pub fn of(kept: &Kept) -> Self {
        let tries = core::array::from_fn(|index| {
            let word = |at: usize| kept.word(CAME + EACH * index + at);
            Came {
                since: Since::of(word(0)).unwrap_or(Since::Nothing),
                on: word(1),
                off: word(2),
                ended: word(3),
                back: word(4),
                fault: word(5),
            }
        });
        Self {
            wrong: Wrong::of(kept.word(WRONG)),
            saw: Saw {
                open: kept.word(SAW) != 0,
                button: kept.word(SAW + 1) != 0,
                heard: kept.word(SAW + 2) != 0,
                fault: kept.word(SAW + 3),
            },
            starts: kept.word(STARTS).min(TRIES),
            same: kept.word(SAME),
            turn: kept.word(TURN),
            tries,
        }
    }

    /// Those that were begun.
    pub fn begun(&self) -> &[Came] {
        self.tries.get(..self.starts as usize).unwrap_or(&[])
    }

    /// Reads what [`Stood`] writes.
    pub fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let names = ["wrong", "starts", "same", "turn"];
        let [wrong, starts, same, turn] = numbers(lines.next()?, "stood", names)?;
        let names = ["open", "button", "heard", "fault"];
        let [open, button, heard, fault] = numbers(lines.next()?, "saw", names)?;
        let mut tries = [Came::NONE; TRIES as usize];
        for came in tries.get_mut(..starts as usize)? {
            let names = ["from", "on", "off", "ended", "back", "fault"];
            let [from, on, off, ended, back, fault] = numbers(lines.next()?, "try", names)?;
            *came = Came {
                since: Since::of(from)?,
                on,
                off,
                ended,
                back,
                fault,
            };
        }
        let of = Wrong::of(wrong);
        let whether = open <= 1 && button <= 1 && heard <= 1;
        let ends = lines.next()? == "end" && lines.next().is_none();
        let read = ends && whether && (wrong == 0) == of.is_none();
        read.then_some(Self {
            wrong: of,
            saw: Saw {
                open: open == 1,
                button: button == 1,
                heard: heard == 1,
                fault,
            },
            starts,
            same,
            turn,
            tries,
        })
    }
}

impl fmt::Display for Stood {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let wrong = self.wrong.map_or(0, |wrong| wrong as u32);
        write!(
            f,
            "stood; wrong {wrong}; starts {}; same {}; turn {}\r\n",
            self.starts, self.same, self.turn
        )?;
        write!(
            f,
            "saw; open {}; button {}; heard {}; fault {}\r\n",
            u32::from(self.saw.open),
            u32::from(self.saw.button),
            u32::from(self.saw.heard),
            self.saw.fault
        )?;
        for came in self.begun() {
            write!(
                f,
                "try; from {}; on {}; off {}; ended {}; back {}; fault {}\r\n",
                came.since as u32, came.on, came.off, came.ended, came.back, came.fault
            )?;
        }
        write!(f, "end\r\n")
    }
}

/// The chip as the controller has it, with what it reads of its two wires in a turn.
struct Wires<'a, C: Chip> {
    chip: &'a mut C,
    open: bool,
    button: bool,
}

impl<C: Chip> Chip for Wires<'_, C> {
    fn now(&self) -> u64 {
        self.chip.now()
    }

    fn count(&mut self, micros: u16) {
        self.chip.count(micros);
    }

    fn counts(&self) -> bool {
        self.chip.counts()
    }

    fn counted(&self) -> u32 {
        self.chip.counted()
    }

    fn set(&mut self) {
        self.chip.set();
    }

    fn button(&mut self) -> bool {
        self.button = self.chip.button();
        self.button
    }

    fn open(&mut self) -> bool {
        self.open = self.chip.open();
        self.open
    }

    fn light(&mut self, lights: Lights) {
        self.chip.light(lights);
    }
}

/// The trial, in one start of the chip's.
pub struct Theirs<'a> {
    kept: &'a Kept,
    /// Which try this is, from 0.
    index: u32,
    pub(crate) brain: Brain,
    /// The program's time when it began, and when both lights were first on.
    began: Option<u32>,
    lit: Option<u32>,
    /// The start of the turn in which the last of the word went to the line.
    word: Option<u32>,
    /// The start of the last turn in which the plug's wire went to a ground, of that one as it
    /// was when the wire first didn't, and of the last turn in which it didn't.
    closed: Option<u32>,
    pulled: Option<u32>,
    open: Option<u32>,
    /// When a light was last seen on, and when both were first seen off.
    on: u32,
    off: Option<u32>,
}

impl<'a> Theirs<'a> {
    /// The chip has started, and the trial is to begin here or goes on ([`goes`]). Nothing if there
    /// is no more to try. `number` is what the boot ROM drew.
    pub(crate) fn wakes(kept: &'a Kept, first: First, number: u32) -> Option<Self> {
        if kept.get(At::Again) == THEIRS {
            kept.set(At::Again, 0);
            for at in OURS..OURS + WORDS {
                kept.put(at, 0);
            }
            kept.put(MODE, 1);
        }
        let wrong = |what: Wrong| {
            if kept.word(WRONG) == 0 {
                kept.put(WRONG, what as u32);
            }
        };
        if any(first.lit) {
            wrong(Wrong::StillLit);
        }
        // Each try is seen to its end by the program, so a start in the middle of one is no try's.
        if kept.word(GOES) == 1 {
            wrong(Wrong::Early);
        }
        kept.put(GOES, 0);
        let index = kept.word(STARTS);
        if kept.word(WRONG) != 0 || index >= TRIES {
            kept.put(MODE, 0);
            return None;
        }
        if (0..index as usize).any(|one| kept.word(NUMBERS + one) == number) {
            kept.put(SAME, kept.word(SAME) + 1);
        }
        kept.put(NUMBERS + index as usize, number);
        kept.put(STARTS, index + 1);
        kept.put(GOES, 1);
        Some(Self {
            kept,
            index,
            brain: Brain::new(number),
            began: None,
            lit: None,
            word: None,
            closed: None,
            pulled: None,
            open: None,
            on: 0,
            off: None,
        })
    }

    /// Whether a hand is to pull the plug's wire in this try.
    fn by_hand(&self) -> bool {
        self.index >= STANDS
    }

    fn wrong(&self, what: Wrong) {
        if self.kept.word(WRONG) == 0 {
            self.kept.put(WRONG, what as u32);
        }
    }

    /// One turn of the controller's and one look at the pins.
    pub fn turn(
        &mut self,
        controller: &mut Controller,
        line: &mut impl Line,
        chip: &mut impl Bench,
    ) -> Next {
        let now = micros(chip);
        let since = *self.began.get_or_insert(now);
        let mut ends = Ends {
            line,
            brain: &mut self.brain,
            far: true,
        };
        let mut wires = Wires {
            chip,
            open: false,
            button: false,
        };
        controller.turn(&mut ends, &mut wires);
        let (open, button) = (wires.open, wires.button);
        let took = micros(chip).wrapping_sub(now);
        self.kept.put(TURN, self.kept.word(TURN).max(took));
        if self.brain.far && self.word.is_none() {
            self.word = Some(now);
        }
        match open {
            false => self.closed = Some(now),
            true => {
                self.open = Some(now);
                if self.pulled.is_none() {
                    self.pulled = Some(self.closed.unwrap_or(since));
                }
            }
        }
        match self.lit {
            None => self.before(now, since, [open, button], chip),
            Some(lit) => self.after(lit, chip, controller.runs()),
        }
    }

    /// Waits until both lights are on. Only a key at the board's brain can bring them on, and
    /// nobody presses one so soon after a start.
    fn before(
        &mut self,
        now: u32,
        since: u32,
        [open, button]: [bool; 2],
        chip: &impl Bench,
    ) -> Next {
        let Lights { carriage, pump } = chip.lit();
        let waited = now.wrapping_sub(since);
        if (carriage || pump) && waited < UNASKED {
            self.wrong(Wrong::Unasked);
            self.kept.put(GOES, 0);
            return Next::Again;
        }
        if !(carriage && pump) {
            let long = match self.by_hand() {
                true => HAND_COMES_ON,
                false => FAR_COMES_ON,
            };
            if waited > long {
                self.wrong(match open || button {
                    true => Wrong::Wires,
                    false => Wrong::Dark,
                });
                let saw = [
                    u32::from(open),
                    u32::from(button),
                    u32::from(self.brain.told.is_some()),
                    self.brain.fault().into(),
                ];
                for (at, word) in saw.into_iter().enumerate() {
                    self.kept.put(SAW + at, word);
                }
                self.kept.put(GOES, 0);
                return Next::Again;
            }
            return Next::Goes;
        }
        // What the wire did before the run is nothing to it.
        (self.lit, self.on) = (Some(now), now);
        (self.pulled, self.open) = (None, None);
        Next::Goes
    }

    /// Looks at the pins until they have been off for long enough, with the run over (`runs` is
    /// whether one is on). A time is taken before a pin that is on is read, and after one that is
    /// off.
    fn after(&mut self, lit: u32, chip: &impl Bench, runs: bool) -> Next {
        let before = micros(chip);
        if any(chip.lit()) {
            if self.off.is_some() {
                self.wrong(Wrong::Relit);
                self.close(lit, before);
                return Next::Again;
            }
            self.on = before;
        } else if self.off.is_none() && !runs {
            self.off = Some(micros(chip));
            // Why its run ended is what the controller tells next.
            self.brain.after = true;
        }
        let hand = self.by_hand();
        let (from, most) = match (self.off, hand, self.word) {
            (Some(off), true, _) => (off, HAND_WATCHES),
            (Some(off), false, _) => (off, WATCHES),
            (None, true, _) => (lit, HAND_GIVEN_UP),
            (None, false, Some(word)) => (word, GIVEN_UP),
            (None, false, None) => (lit, NO_WORD),
        };
        if before.wrapping_sub(from) < most {
            return Next::Goes;
        }
        self.close(lit, before);
        Next::Again
    }

    /// Keeps what came of the try, at `now`.
    fn close(&mut self, lit: u32, now: u32) {
        /// Whether `this` is no later than `that`, both in times that go round.
        fn by(this: u32, that: u32) -> bool {
            that.wrapping_sub(this) < 1 << 31
        }
        let mark = match self.by_hand() {
            true => self.pulled.map(|at| (Since::Wire, at)),
            false => self.word.map(|at| (Since::Word, at)),
        };
        // One that came only once the lights were off says nothing of them.
        let mark = mark.filter(|(_, at)| self.off.is_none_or(|off| by(*at, off)));
        let (since, zero) = mark.unwrap_or((Since::Lit, lit));
        let on = match by(zero, self.on) {
            true => self.on.wrapping_sub(zero),
            false => 0,
        };
        // The wire goes to a ground now, and has since the turn after the last in which it didn't.
        let back = match (self.pulled, self.open, self.closed) {
            (Some(_), Some(open), Some(closed)) if by(open, closed) => now.wrapping_sub(open),
            _ => 0,
        };
        let came = [
            since as u32,
            on,
            self.off.map_or(NEVER, |off| off.wrapping_sub(zero)),
            self.brain.ended.map_or(NEVER, ended),
            back,
            self.brain.fault().into(),
        ];
        for (at, word) in came.into_iter().enumerate() {
            self.kept.put(CAME + EACH * self.index as usize + at, word);
        }
        self.kept.put(GOES, 0);
    }
}
