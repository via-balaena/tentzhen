//! A trial of the machine's end on its own chip (docs/machine-dock.md, "The trial of the Pico
//! alone"). The controller runs as it is, with a small brain beside it that keeps both lights on.
//! Or the board's brain does, at the other end of the line, and then nobody here starts a run: a
//! key there has to, after every start of the chip's ("The trial through the board's brain").
//! Between the two the chip is the line adapter ([`Between`]).
//!
//! A second trial, with the board's brain too, makes nothing fail here: it looks at the lights
//! while something fails at the other end ([`theirs`]).
//!
//! Then one thing fails, and what the lights' two pins read is looked at until they are off. The
//! chip then starts again from its memory, for the next. When all have been tried it says what it
//! found ([`Found`]).
//!
//! **Who holds the watch.** Where the program goes on and the crystal is right, its own time does.
//! Where the program or the crystal is what fails, the chip's third clock does: the low power
//! oscillator, which goes on through a watchdog's reset. It is only roughly right, so it is held to
//! the crystal first, in each start anew. It can't be asked while the ring is stopped, since its
//! counter is run by way of the ring.
//!
//! **Once the crystal has stopped no clock is trusted.** In the first run on a Pico the third one
//! read what can't be then, for a reason that is unknown. So the program only looks at the pins,
//! and starts the chip again as soon as they are off. The next start, whose crystal is right, asks
//! the third clock.
//!
//! After a reset the first that is seen of a pin is once the program runs again. So the time given
//! for it is the latest that it can have gone off, and has the chip's own start in it. How long a
//! start takes is measured by itself ([`Fails::Nothing`]).

#![no_std]
#![forbid(unsafe_code)]

mod between;
mod found;
mod kept;
#[cfg(any(test, feature = "made-up"))]
pub mod made_up;
pub mod theirs;

pub use between::{Ask, Between, Goes};
pub use found::{Blind, Found, NONE, Page, Result, Saw, Wrong};
pub use kept::{Kept, WORDS};
pub use theirs::{Stood, Theirs};

use kept::{At, FAR};
use tentzhen_controller::slider::Lights;
use tentzhen_controller::{Chip, Controller, Line};
use tentzhen_dock::brain::{End, State};
use tentzhen_dock::line::{Ear, LINE, put};
use tentzhen_dock::{Aim, Aims, Ended, FRAME, Message};

/// What is made to fail. What may leave the chip dead, if it isn't as its datasheet says, is last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fails {
    /// Nothing does. The chip is told to start again at once, which says how long that takes.
    Nothing,
    /// The program, with the watchdog off: a control. The lights have to stay on, or what the
    /// others show isn't the watchdog's doing.
    Unwatched,
    /// The program: it goes on only to look at the pins.
    Hung,
    /// The program's time stands still.
    Still,
    /// The plug: the program reads its wire as open.
    Plug,
    /// The brain says nothing any more.
    Silent,
    /// The watchdog is off, and the program goes on.
    Watchdog,
    /// The crystal stops.
    Crystal,
    /// The ring stops.
    Ring,
}

impl Fails {
    pub const ALL: [Fails; 9] = [
        Fails::Nothing,
        Fails::Unwatched,
        Fails::Hung,
        Fails::Still,
        Fails::Plug,
        Fails::Silent,
        Fails::Watchdog,
        Fails::Crystal,
        Fails::Ring,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Fails::Nothing => "nothing",
            Fails::Unwatched => "unwatched",
            Fails::Hung => "hung",
            Fails::Still => "still",
            Fails::Plug => "plug",
            Fails::Silent => "silent",
            Fails::Watchdog => "watchdog",
            Fails::Crystal => "crystal",
            Fails::Ring => "ring",
        }
    }

    /// Whether the third clock times it, and not the program's own.
    fn by_third(self) -> bool {
        matches!(
            self,
            Fails::Nothing | Fails::Hung | Fails::Still | Fails::Crystal
        )
    }

    /// Whether nothing is timed until the next start.
    fn blind(self) -> bool {
        self == Fails::Crystal
    }

    /// Whether the controller's program is what fails.
    fn hangs(self) -> bool {
        matches!(self, Fails::Unwatched | Fails::Hung)
    }
}

/// Which of [`Fails::ALL`] a trial leaves out: one bit for each, in that order.
///
/// On a Pico the crystal's is left out. Held with its crystal stopped, the chip told nothing more,
/// and whether its lights' pins were on then is unknown
/// (`lab/records/2027-01-01-pico2w-controller-trial-silent.toml`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Leaves(u32);

impl Leaves {
    pub const NOTHING: Self = Self(0);

    pub const fn one(what: Fails) -> Self {
        Self(1 << what as u32)
    }

    /// Of what [`Leaves::bits`] gave, if that is of these failures alone.
    pub fn of(bits: u32) -> Option<Self> {
        (bits >> Fails::ALL.len() == 0).then_some(Self(bits))
    }

    pub fn bits(self) -> u32 {
        self.0
    }

    pub fn out(self, what: Fails) -> bool {
        self.0 & Self::one(what).0 != 0
    }

    /// Those that it tries, in their order.
    pub fn tried(self) -> impl Iterator<Item = Fails> {
        Fails::ALL.into_iter().filter(move |what| !self.out(*what))
    }
}

/// How often each is tried.
pub const TIMES: u32 = 10;
/// How long both lights are on before anything fails, how long the lights are looked at after, and
/// how long they may take to come on, in microseconds by the program's time.
pub const LIT: u32 = 300_000;
pub const WATCHES: u32 = 300_000;
pub const COMES_ON: u32 = 3_000_000;
/// The same with the board's brain, which starts up first, and waits for a key each time.
pub const FAR_COMES_ON: u32 = 30_000_000;
/// With the board's brain no light is to be on for so long after a start, in microseconds: whoever
/// presses the key there first finds the machine ready, and waits for longer.
pub const UNASKED: u32 = 500_000;
/// How often the pins are looked at when there is no clock to say how long.
pub const LOOKS: u32 = 50_000;
/// A time from here on, in microseconds, is none: the clock read what can't be.
pub const LOST: u32 = 10_000_000;
/// A round of the brain's, in microseconds, and how long what it says holds, in milliseconds.
pub const ROUND: u32 = 12_000;
pub const HOLDS: u16 = 100;

/// The chip, with what a trial does to it.
pub trait Bench: Chip {
    /// The third clock's count.
    fn third(&self) -> u32;
    /// What the lights' two pins read now.
    fn lit(&self) -> Lights;
    fn fails(&mut self, what: Fails);
    /// Whatever the chip needs to start again goes again.
    fn mend(&mut self);
}

/// What a start sees before it does anything.
#[derive(Clone, Copy, Debug)]
pub struct First {
    /// [`Bench::third`].
    pub at: u32,
    /// [`Bench::lit`].
    pub lit: Lights,
}

/// What the program is to do after a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Goes,
    /// Start the chip again.
    Again,
}

/// The trial, in one start of the chip's.
pub struct Trial<'a> {
    kept: &'a Kept,
    what: Fails,
    /// The brain is the board's, and the one in here says nothing: a message of its own would take
    /// its time from the line's.
    far: bool,
    brain: Brain,
    /// The third clock and the program's when it began.
    began: Option<(u32, u32)>,
    /// Since when both lights are on, by the program's time.
    lit: Option<u32>,
    /// When it failed, by the clock that times it.
    failed: Option<u32>,
    off: bool,
    /// How often the pins were looked at since.
    looks: u32,
}

impl<'a> Trial<'a> {
    /// The chip has started. `ours` is whether this trial started it, so that `kept` is its own
    /// from before. Nothing if there is no more to try. `number` is what the boot ROM drew, and
    /// `leaves` is what a trial that begins here is to leave out.
    pub fn wakes(
        kept: &'a Kept,
        ours: bool,
        first: First,
        number: u32,
        leaves: Leaves,
    ) -> Option<Self> {
        match ours {
            false => kept.begin(leaves),
            true if !kept.whole() => {
                kept.begin(leaves);
                kept.wrong(Wrong::Forgot);
            }
            true if kept.get(At::Again) > 0 => {
                let far = kept.get(At::Again) == FAR;
                kept.begin(leaves);
                kept.set(At::Far, far.into());
            }
            true => {}
        }
        if any(first.lit) {
            kept.wrong(Wrong::StillLit);
        }
        if kept.get(At::Goes) == 1 {
            let seen = kept.get(At::IsOff) == 1;
            // No other is to end in a start, and one that the trial makes itself goes on no more.
            match kept.going() {
                Some(what) if kept.get(At::Failed) == 1 && what.by_third() => {
                    if !seen || what.blind() {
                        kept.set(At::Off, first.at);
                    }
                    if what.blind() {
                        kept.set(At::Start, first.at.wrapping_sub(kept.get(At::When)));
                    }
                    kept.close(seen, 0);
                }
                _ => kept.wrong(Wrong::Early),
            }
        }
        kept.set(At::Goes, 0);
        kept.set(At::Failed, 0);
        kept.set(At::Set, 0);
        let what = kept.next()?;
        kept.set(At::Goes, 1);
        kept.numbered(number);
        Some(Self {
            kept,
            what,
            far: kept.get(At::Far) == 1,
            brain: Brain::new(number),
            began: None,
            lit: None,
            failed: None,
            off: false,
            looks: 0,
        })
    }

    /// One turn of the controller's and one look at the pins.
    pub fn turn(
        &mut self,
        controller: &mut Controller,
        line: &mut impl Line,
        chip: &mut impl Bench,
    ) -> Next {
        let now = micros(chip);
        let (_, since) = *self.began.get_or_insert_with(|| (chip.third(), now));
        let last = self.brain.said;
        if !self.far && last.is_none_or(|said| now.wrapping_sub(said) >= ROUND) {
            self.brain.said = Some(now);
            self.brain.round();
        }
        if !(self.failed.is_some() && self.what.hangs()) {
            let mut ends = Ends {
                line,
                brain: &mut self.brain,
                far: self.far,
            };
            match self.failed {
                Some(_) => controller.turn(&mut ends, chip),
                None => {
                    let mut looks = Looks {
                        chip,
                        kept: self.kept,
                    };
                    let from = micros(&looks);
                    controller.turn(&mut ends, &mut looks);
                    self.kept.most(At::Turn, micros(chip).wrapping_sub(from));
                }
            }
        }
        match self.failed {
            None => self.before(since, chip),
            Some(failed) if self.what.blind() => self.blind(failed, chip),
            Some(failed) => self.after(failed, chip),
        }
    }

    /// Waits until both lights have been on for long enough, and has it fail then.
    fn before(&mut self, since: u32, chip: &mut impl Bench) -> Next {
        let now = micros(chip);
        let Lights { carriage, pump } = chip.lit();
        if self.far && (carriage || pump) && now.wrapping_sub(since) < UNASKED {
            self.kept.wrong(Wrong::Unasked);
            self.kept.set(At::Goes, 0);
            return Next::Again;
        }
        if !(carriage && pump) {
            self.lit = None;
            let long = if self.far { FAR_COMES_ON } else { COMES_ON };
            if now.wrapping_sub(since) > long {
                let wires = self.kept.get(At::Open) + self.kept.get(At::Button) > 0;
                self.kept.wrong(match wires {
                    true => Wrong::Wires,
                    false => Wrong::Dark,
                });
                let told = self.brain.told;
                self.kept.set(At::Heard, u32::from(told.is_some()));
                self.kept.set(At::Fault, self.brain.fault().into());
                self.kept.set(At::Goes, 0);
                return Next::Again;
            }
            return Next::Goes;
        }
        let lit = *self.lit.get_or_insert(now);
        // Another moment of the brain's round each time.
        let into = self.kept.get(At::Starts).wrapping_mul(1_300) % ROUND;
        if now.wrapping_sub(lit) < LIT + into {
            return Next::Goes;
        }
        let at = self.clock(chip);
        if self.what.by_third()
            && let Some((third, _)) = self.began
        {
            self.kept.set(At::Ticks, at.wrapping_sub(third));
            self.kept.set(At::Micros, now.wrapping_sub(since));
        } else {
            self.kept.set(At::Ticks, 1);
            self.kept.set(At::Micros, 1);
        }
        self.kept.set(At::When, at);
        self.kept.set(At::On, at);
        self.kept.set(At::IsOff, 0);
        self.kept.set(At::Failed, 1);
        self.failed = Some(at);
        match self.what {
            Fails::Nothing => return Next::Again,
            Fails::Silent => self.brain.silent = true,
            _ => {}
        }
        chip.fails(self.what);
        Next::Goes
    }

    /// Looks at the pins. A time is taken before a pin that is on is read, and after one that is
    /// off.
    fn after(&mut self, failed: u32, chip: &mut impl Bench) -> Next {
        let before = self.clock(chip);
        if any(chip.lit()) {
            if self.off {
                self.kept.wrong(Wrong::Relit);
            }
            self.kept.set(At::On, before);
        } else if !self.off {
            self.off = true;
            self.kept.set(At::Off, self.clock(chip));
            self.kept.set(At::IsOff, 1);
        }
        let watched = self.kept.long(before.wrapping_sub(failed));
        if watched < WATCHES {
            return Next::Goes;
        }
        self.kept.close(true, self.brain.fault());
        self.kept.set(At::Goes, 0);
        chip.mend();
        Next::Again
    }

    /// Looks at the pins with no clock, and starts the chip again once both are off. What the third
    /// clock reads then is kept to be told, and times nothing.
    fn blind(&mut self, failed: u32, chip: &impl Bench) -> Next {
        self.looks += 1;
        let lit = any(chip.lit());
        if lit && self.looks < LOOKS {
            return Next::Goes;
        }
        if lit {
            self.kept.close(true, self.brain.fault());
            self.kept.set(At::Goes, 0);
        } else {
            self.kept.set(At::IsOff, 1);
            self.kept.set(At::Read, chip.third().wrapping_sub(failed));
        }
        Next::Again
    }

    fn clock(&self, chip: &impl Bench) -> u32 {
        match self.what.by_third() {
            true => chip.third(),
            false => micros(chip),
        }
    }
}

/// The trial that goes on in this start of the chip's: the one that makes things fail here, or the
/// one that looks on while something fails at the other end ([`theirs`]).
pub enum Going<'a> {
    Ours(Trial<'a>),
    Theirs(Theirs<'a>),
}

impl<'a> Going<'a> {
    /// The chip has started. Nothing if there is no more to try. The rest is [`Trial::wakes`]'s.
    pub fn wakes(
        kept: &'a Kept,
        ours: bool,
        first: First,
        number: u32,
        leaves: Leaves,
    ) -> Option<Self> {
        if ours && kept.whole() && theirs::goes(kept) {
            return Theirs::wakes(kept, first, number).map(Going::Theirs);
        }
        Trial::wakes(kept, ours, first, number, leaves).map(Going::Ours)
    }

    /// One turn of the controller's and one look at the pins.
    pub fn turn(
        &mut self,
        controller: &mut Controller,
        line: &mut impl Line,
        chip: &mut impl Bench,
    ) -> Next {
        match self {
            Going::Ours(trial) => trial.turn(controller, line, chip),
            Going::Theirs(trial) => trial.turn(controller, line, chip),
        }
    }
}

/// For how long both wires are to have been good before a trial that waits for them begins anew, in
/// microseconds.
pub const STEADY: u32 = 2_000_000;

/// Watches the two wires for a trial that waits for them.
#[derive(Default)]
pub struct Watch {
    /// Since when both have been good.
    since: Option<u32>,
}

impl Watch {
    /// Whether to begin anew. `now` is in microseconds, and `open` is whether either wire goes to
    /// no ground, or did at all since this was last asked.
    pub fn good(&mut self, now: u32, open: bool) -> bool {
        if open {
            self.since = None;
            return false;
        }
        now.wrapping_sub(*self.since.get_or_insert(now)) >= STEADY
    }
}

fn any(lights: Lights) -> bool {
    lights.carriage || lights.pump
}

/// The program's time. No start goes on for as long as this takes to come round.
fn micros(chip: &impl Chip) -> u32 {
    chip.now() as u32
}

/// The chip as the controller has it, with what is learned on the way: how fast the ring goes, as
/// the watchdog's count and the program's time have it, and what its two wires read.
struct Looks<'a, C: Chip> {
    chip: &'a mut C,
    kept: &'a Kept,
}

impl<C: Chip> Chip for Looks<'_, C> {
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
        let counted = self.chip.counted();
        self.kept.ring(counted, micros(self.chip));
        counted
    }

    fn set(&mut self) {
        self.chip.set();
        self.kept.set(At::Set, micros(self.chip));
    }

    fn button(&mut self) -> bool {
        let button = self.chip.button();
        self.kept.set(At::Button, u32::from(button));
        button
    }

    fn open(&mut self) -> bool {
        let open = self.chip.open();
        self.kept.set(At::Open, u32::from(open));
        open
    }

    fn light(&mut self, lights: Lights) {
        self.chip.light(lights);
    }
}

/// A brain with one thing to say: go to the end of the rail, with the pump on. It hears what the
/// controller says to the board's brain too.
struct Brain {
    end: End,
    ear: Ear,
    /// The fault that the controller told of last, or 0, if it has told how it is.
    told: Option<u16>,
    goes: [u8; LINE],
    long: usize,
    gone: usize,
    /// When its last round was, by the program's time.
    said: Option<u32>,
    silent: bool,
    /// Whether the controller has told that its carriage is far from the middle of its rail
    /// ([`theirs::far`]).
    far: bool,
    /// From when this is so, why the controller's run ended is wanted: what the first thing it
    /// tells after that says, of a run that is over.
    after: bool,
    ended: Option<Ended>,
}

impl Brain {
    fn new(number: u32) -> Self {
        Self {
            end: End::new(number),
            ear: Ear::new(),
            told: None,
            goes: [0; LINE],
            long: 0,
            gone: 0,
            said: None,
            silent: false,
            far: false,
            after: false,
            ended: None,
        }
    }

    /// It starts a run whenever the machine is there with none on, after a failure too: the lights
    /// are to stay off all the same.
    fn round(&mut self) {
        if self.silent {
            return;
        }
        // Three times as long as the lights are to be on, at the least.
        let carriage = Aim {
            to: 300_000,
            fastest: 100_000,
        };
        let pump = Aim {
            to: 500,
            fastest: 0,
        };
        let _ = match (self.end.state(), Aims::of(&[carriage, pump])) {
            (State::Ready, _) => self.end.start(HOLDS),
            (State::Running, Some(aims)) => self.end.target(HOLDS, aims),
            _ => Ok(()),
        };
        let mut frame = [0; FRAME];
        let long = self.end.say().write(&mut frame);
        let long = frame.get(..long).and_then(|f| put(f, &mut self.goes));
        (self.gone, self.long) = (0, long.unwrap_or(0));
    }

    fn hears(&mut self, bytes: &[u8]) {
        for byte in bytes {
            if let Some(frame) = self.ear.take(*byte)
                && let Ok(message) = Message::read(frame)
            {
                if let Message::Status { said, readings, .. } = &message {
                    self.told = Some(said.fault);
                    self.far |= theirs::far(readings);
                    if self.after && self.ended.is_none() && !said.run {
                        self.ended = Some(said.ended);
                    }
                }
                self.end.hear(&message);
            }
        }
    }

    fn fault(&self) -> u16 {
        self.told.unwrap_or(0)
    }
}

/// The line, whose other end is the brain in here, or the board's. With the one in here the real
/// line is asked too, and what comes there is let go, so that a turn takes no less than it would.
struct Ends<'a, L: Line> {
    line: &'a mut L,
    brain: &'a mut Brain,
    far: bool,
}

impl<L: Line> Line for Ends<'_, L> {
    fn take(&mut self, into: &mut [u8]) -> usize {
        let came = self.line.take(into);
        if self.far {
            // One that is silent is cut off here: what it says comes, and nobody hears it.
            return if self.brain.silent { 0 } else { came };
        }
        let Brain {
            goes, long, gone, ..
        } = self.brain;
        let rest = goes.get(*gone..*long).unwrap_or(&[]);
        let count = rest.len().min(into.len());
        for (to, byte) in into.iter_mut().zip(rest) {
            *to = *byte;
        }
        *gone += count;
        count
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        let gone = match self.far {
            true => self.line.give(bytes),
            false => bytes.len(),
        };
        self.brain.hears(bytes.get(..gone).unwrap_or(bytes));
        gone
    }
}

#[cfg(test)]
mod tests;
