//! The pulse measurement tried on a pretend board whose pin is on the meter's own loop
//! (`crate::pulses`, `tentzhen_pulse_meter::Meter`): the board's block counts and sets its pin as
//! its papers say, and the meter looks at the pin as its program does. The two have one clock,
//! their own, which goes on as the meter looks. It is what the papers say and not the chips.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tentzhen_jh7110_pulses as block;
use tentzhen_jh7110_watchdog::{Registers, Watchdog, counts};
use tentzhen_menu::outside::{AppPages, AppPart, TablePages, TablePart};
use tentzhen_menu::parts::{GuardPages, GuardPart, PERSON_PAGES, PanelPages, PanelPart};
use tentzhen_menu::stands::{RATES, falls, pulses as to_be_set};
use tentzhen_partition_abi as abi;
use tentzhen_pulse_meter::{Chip, Meter as Program, Port, Report, WINDOW, WINDOWS, hello};

use super::ports::{Words, does};
use super::{Bytes, log_in};
use crate::guard::{
    CLOCK_ON, Conversation, PROMPT, RESETS_ASSERTED_AT, RESETS_RELEASED_AT, TIMER_CLOCKS_AT,
    last_before_threads,
};
use crate::pulses::{
    self, AGAIN, CARRIES_PULSES, CLOCK_AT, CONTROL, COUNT, COUNTS, Found, HIGH_AT, LOW_AT, Meter,
    PIN, RESET, RUNS, Rate, STAYS, STEADY, STEP, Watched,
};
use crate::stop;
use crate::wires::{ALWAYS, CARRIES_AT, DRIVES_AT, NEVER, PAD_LISTENS, pad_at, with_byte};
use crate::{Kernel, Result};

/// How long the meter takes to look at its pin once, in picoseconds. Its own is not measured.
const LOOK: u64 = 700_000;
/// How long a pretend meter may take to tell the build tool a line, by this computer's clock. Its
/// time is its own, and a report of it is more than a million looks, so how long one takes to
/// come is how fast this computer runs the pretend, and says nothing of the meter. With the
/// tool's own three seconds, five tests failed on the Quality Gate's computer, each with no whole
/// line in that time (its run 53342625604), and passed where they were written.
pub(super) const TOLD_IN: Duration = Duration::from_secs(120);
const _: () = assert!((WINDOW as u64) * (WINDOWS as u64) * 1_000_000 / LOOK > 1_000_000);
/// The pin's byte in the words that hold GPIO60 to 63.
const PLACE: u32 = PIN - 60;
/// Where the block's count goes round.
const ROUND: u64 = 1 << 32;
/// How long a count of the watchdog's takes, in picoseconds: the oscillator's 24 MHz.
const DOG_TICK: u64 = 41_667;
/// How far apart the boot ROM's asks for a program are, in picoseconds.
const ASKS: u64 = 130_000_000_000;
/// How long the pretend waits for the build tool at the most, when it is the tool's turn.
const TURN: Duration = Duration::from_millis(500);
/// How long after U-Boot starts the brain's image its parts take their first turns, in
/// picoseconds. The board's own is not measured.
pub(super) const BOOTS: u64 = 300_000_000_000;
/// A round of the brain's schedule, in picoseconds.
const ROUND_PS: u64 = crate::brain::ROUND * 1_000_000_000;

/// The pretend's time as the build tool may look at it, in picoseconds, whether it has looked
/// since U-Boot last gave its prompt, and every time that it was given, in order.
#[derive(Debug, Default)]
pub(super) struct Clock {
    now: AtomicU64,
    looked: AtomicBool,
    pub(super) looks: Mutex<Vec<Duration>>,
}

impl Clock {
    /// The time, which is looked at.
    pub(super) fn looked_at(&self) -> Duration {
        let at = self.glanced_at();
        self.looks.lock().unwrap().push(at);
        at
    }

    /// The time, looked at with nothing kept of the look: for a tool that looks over and over
    /// while it waits for a screen.
    pub(super) fn glanced_at(&self) -> Duration {
        self.looked.store(true, Ordering::Relaxed);
        Duration::from_nanos(self.now.load(Ordering::Relaxed) / 1_000)
    }
}

/// What is wrong with the pretend's brain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum BrainIs {
    Right,
    /// Its guard goes on taking turns, and feeding, once a run has begun.
    NeverFalls,
    /// It is the brain for use: its guard holds no watchdog, and goes on.
    Unwatched,
    /// Its guard stops for good after so many turns, whatever is live.
    FallsAt(u64),
    /// It is right, and takes eight seconds from U-Boot's last line to its parts' first turns.
    SlowToStart,
    /// Its guard goes on as [`BrainIs::NeverFalls`], and at so many turns its panel is given
    /// the key that begins a run, which the build tool did not send.
    KeyedAt(u64),
    /// It is the brain whose table part holds the pulse block, and does this with it. Its guard
    /// holds no watchdog, and goes on.
    Pulsed(Sets),
}

/// What the pretend brain's table part tells of how many pulses went out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Tells {
    /// Nothing: the image is on the kernel that does not print.
    Not,
    /// What the brain's program has it tell, on the kernel that prints. So are the others, but
    /// for what is said of each.
    Right,
    /// Nothing, ever.
    Nothing,
    /// So many more than its driver counted, from the first.
    MoreFromTheFirst(u64),
    /// So many more than its driver counted, once any went out.
    More(u64),
    /// So many fewer than its driver counted, once any went out.
    Fewer(u64),
    /// A least that is so many under what its driver counted, and a most that is so many over,
    /// once any went out.
    Between(u64),
    /// That it does not know, once any went out.
    NotKnown,
    /// Nothing, once any went out.
    Silent,
    /// A byte that is no part of a count, at its first turn, and then what it is to.
    Stray,
}

impl Tells {
    /// What this table part has to tell, where the brain's program has `sent` to tell.
    fn of(self, sent: Option<Option<block::Sent>>) -> Option<Option<block::Sent>> {
        let any = matches!(sent, Some(Some(sent)) if sent.most > 0);
        let moved = |under: u64, over: u64, more: u64| {
            sent.map(|sent| {
                sent.map(|sent| block::Sent {
                    least: sent.least.saturating_sub(under) + more,
                    most: sent.most + over + more,
                })
            })
        };
        match self {
            Tells::Not | Tells::Nothing => None,
            Tells::Right => sent,
            Tells::MoreFromTheFirst(more) => moved(0, 0, more),
            Tells::More(more) if any => moved(0, 0, more),
            Tells::Fewer(fewer) if any => sent.map(|sent| {
                sent.map(|sent| block::Sent {
                    least: sent.least - fewer,
                    most: sent.most - fewer,
                })
            }),
            Tells::Between(by) if any => moved(by, by, 0),
            Tells::NotKnown if any => Some(None),
            Tells::Silent if any => None,
            _ => sent,
        }
    }
}

/// What the pretend brain's table part does with the pulse block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Sets {
    /// What the brain's program has it do.
    Right,
    /// It leaves the block as it finds it at its first turn.
    NotStillFirst,
    /// It never sets a rate.
    Nothing,
    /// It sets the first rate, and no other.
    OneRate,
    /// It sets the second rate where the third is to be, and the third where the second is.
    Swapped,
    /// It holds each rate for so long, in milliseconds, and not for four seconds.
    Holds(u64),
    /// It has the block stand still so long into a run, in milliseconds.
    EndsAt(u64),
    /// So long into a run, in milliseconds, it asks for no pulses at two turns, and then goes on
    /// as it is to.
    Pauses(u64),
    /// It goes on with the pulses when the run is over.
    GoesOn,
    /// It has the block stand still when the run is over, and sets a rate so long after, in
    /// milliseconds.
    Again(u64),
    /// With no run on and none before, it sets a rate from so long after its first turn, in
    /// milliseconds.
    EarlyAt(u64),
    /// With no run on and none before, it sets a rate from so long after the panel was given
    /// its first key, in milliseconds.
    AfterClean(u64),
    /// It writes the rate again at every turn, as the chip maker's driver writes one.
    Rewrites,
    /// It is right, and the brain takes eight seconds from U-Boot's last line to its parts'
    /// first turns.
    SlowToStart,
    /// It sets the first rate so long after the run began, in milliseconds, and each of the
    /// others as long after it is due.
    Late(u64),
    /// It never sets a rate, and so long after the panel was given its first key, in
    /// milliseconds, the panel is given the key that begins a run, which the build tool did not
    /// send.
    Keyed(u64),
    /// It is right, or goes on with the pulses when the run is over, and so long into a run, in
    /// milliseconds, the panel is given a key that stops it, which the build tool did not send.
    Stopped { at: u64, goes_on: bool },
}

impl Sets {
    /// What this table part has the block set to at `now` of its clock, with a run on since
    /// `since` or none since then. `ran` is whether a run was on before, `was` what the block
    /// was last set to, and `cleaned` how long ago the panel was given its first key.
    fn wants(
        self,
        (run, since, now): (bool, u64, u64),
        ran: bool,
        was: Option<u32>,
        cleaned: Option<u64>,
    ) -> Option<u32> {
        let right = to_be_set(run, since, now);
        let into = now.saturating_sub(since);
        let stray = |so: bool| right.or(so.then_some(RATES[2]));
        match self {
            Sets::Right | Sets::NotStillFirst | Sets::Rewrites | Sets::SlowToStart => right,
            Sets::Late(ms) => to_be_set(run && into >= ms, since + ms, now),
            Sets::Stopped { goes_on, .. } => right.or(was.filter(|_| goes_on)),
            Sets::Nothing | Sets::Keyed(_) => None,
            Sets::OneRate => run.then_some(RATES[0]),
            Sets::Swapped => right.map(|counts| match counts {
                counts if counts == RATES[1] => RATES[2],
                counts if counts == RATES[2] => RATES[1],
                counts => counts,
            }),
            Sets::Holds(ms) => run.then(|| RATES[(into / ms) as usize % RATES.len()]),
            Sets::EndsAt(ms) => right.filter(|_| into < ms),
            Sets::Pauses(ms) => right.filter(|_| !(ms..ms + 24).contains(&into)),
            Sets::GoesOn => right.or(was),
            Sets::Again(ms) => stray(ran && into >= ms),
            Sets::EarlyAt(ms) => stray(!ran && now >= ms),
            Sets::AfterClean(ms) => stray(!ran && cleaned.is_some_and(|ago| ago >= ms)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Wrong {
    Nothing,
    /// The firmware left the block out of reset.
    OutOfReset,
    /// The pin drives already, and is high.
    InUse,
    /// The block's reset is never reported released.
    Held,
    /// The block's reset is reported released while it is held.
    SaysReleased,
    /// The block's reset is not held, and is not reported released.
    OutAndHeld,
    /// The wire is off, and the word that says when the pin drives keeps what it was first
    /// written.
    NoWireSticks,
    /// The block makes no pulse once its count was written while it runs, so many times and
    /// once more.
    DiesAgain(usize),
    /// The block makes no pulse: its pin stays low.
    Dead,
    /// The board hangs at this write to the block, counted from 0.
    Hangs(usize),
    /// The wire is off.
    NoWire,
    /// The meter's pin is on a ground.
    Grounded,
    /// Something else drives the meter's pin, with pulses.
    Busy,
    /// The meter is another, the one that did not count yet: it says so, and no more.
    Other,
    /// When the low count is lowered, the count is past the new one already.
    Past,
    /// The pulses end at this time, in picoseconds, as if the block were held in reset then.
    Ends(u64),
    /// The firmware left the watchdog's clocks on and its resets released.
    DogReady,
    /// The firmware left the watchdog on: this is its control.
    DogRuns(u32),
    /// The firmware left one of the watchdog's clocks on and one of its resets released, and the
    /// other reset is never reported released.
    DogHeld,
    /// As [`Wrong::DogHeld`], and the clock that was off stays on once it is switched on.
    Sticks,
    /// Once the chip has started again its pin reads low.
    LowAfter,
    /// The watchdog's count stands still.
    DogDead,
    /// A count of the watchdog's takes so long, in picoseconds, and not what its papers say.
    DogTick(u64),
    /// Once it counts, the watchdog is not stopped by a write.
    WontStop,
    /// The board hangs at the watchdog's words.
    DogHangs,
    /// The watchdog never starts the chip again.
    NoBite,
    /// The watchdog starts the chip again the first time it has counted to nothing.
    BitesOnce,
    /// The watchdog holds the block that makes the pulses in reset, and starts nothing again.
    OnlyPulses,
    /// The chip starts again, and pulses still come to the meter.
    BiteLeavesPulses,
    /// A second and a half after the chip started again, pulses come to the meter once more.
    ComesBack,
    /// The meter's fifth line, which is a report, never reaches the build tool.
    LosesAReport,
}

/// The board, the wire and the time.
#[derive(Clone, Debug)]
pub(super) struct Both {
    pub(super) wrong: Wrong,
    /// The time, in picoseconds.
    now: u64,
    /// How long a count of the block's clock takes, in picoseconds.
    tick: u64,
    /// The chip's words but the block's and the watchdog's.
    pub(super) words: BTreeMap<u64, u32>,
    /// Every word that was written, in order, and when each was.
    pub(super) wrote: Vec<(u64, u32)>,
    pub(super) wrote_at: Vec<Duration>,
    /// How many rises its meter's looks had found at each of those writes.
    pub(super) rose_at: Vec<u64>,
    /// Each read of the watchdog's count, and when it was.
    pub(super) counted: Vec<(u32, Duration)>,
    /// Each line that the meter told, and when it had.
    pub(super) told: Vec<(Duration, String)>,
    /// The block's words.
    high_at: u32,
    low_at: u32,
    control: u32,
    /// The block's count and its pin, as they were at `since`.
    since: u64,
    count: u64,
    level: bool,
    /// How often the block was written.
    block_writes: usize,
    /// Whether the board's pin drove against a ground.
    fought: bool,
    /// How many times the meter's pin has risen, which the meter's chip counts by itself, and
    /// what the pin read last. The pretend's meter is never away from its pin, so these are the
    /// rises that its looks found.
    pub(super) rose: u64,
    read: Option<bool>,
    /// Whether the block has stopped for good, and how often its count was written while it ran.
    died: bool,
    again: usize,
    /// The watchdog: what it counts down from, its control, whether its words may be written,
    /// whether it has counted to nothing since its count last began, and when that was. It is
    /// what the chip maker's two drivers say of it: it counts down with its clock, a write to its
    /// fourth word or to what it counts from begins the count again, and having counted to
    /// nothing twice with its second bit set it starts the chip again. Its own paper was not
    /// read.
    dog_load: u32,
    pub(super) dog_control: u32,
    dog_open: bool,
    dog_raised: bool,
    dog_since: u64,
    dog_tick: u64,
    /// When the chip started again, if it did: its words are as new then, U-Boot is gone, and
    /// its boot ROM asks for a program.
    pub(super) restarted: Option<u64>,
    /// How many keys were typed at the chip once it had started again.
    pub(super) unheard: usize,
    /// The CRC-32 of what is in the chip's RAM where an image is looked for, if anything is, and
    /// what is wrong with the brain that it is the image of.
    pub(super) image: Option<u32>,
    pub(super) brain: BrainIs,
    /// What the table part of the brain whose image it is tells of how many pulses went out.
    pub(super) tells: Tells,
    /// Every line that was typed at U-Boot, and every Ctrl-C, in order.
    pub(super) lines: Vec<String>,
    /// When U-Boot started the image, in picoseconds, if it did.
    pub(super) started: Option<u64>,
    /// Each key that the brain was given, and when.
    pub(super) keyed: Vec<(Duration, u8)>,
    /// When the brain's guard stopped for good, if it did.
    pub(super) fell: Option<Duration>,
    /// The time, for the build tool.
    pub(super) clock: Arc<Clock>,
}

impl Both {
    pub(super) fn new(wrong: Wrong) -> Self {
        let mut words = BTreeMap::from([
            (CLOCK_AT, 0),
            // The timer's two clocks are on, and its resets released, as the firmware built from
            // source was found to leave the first and this tool the second.
            (TIMER_CLOCKS_AT, CLOCK_ON),
            (TIMER_CLOCKS_AT + 4, CLOCK_ON),
            (stop::BUS_CLOCK_AT, 0),
            (stop::CORE_CLOCK_AT, 0),
            (RESETS_ASSERTED_AT, 0xff9f_f0ff),
            (DRIVES_AT, 0x0101_0101),
            (CARRIES_AT, 0),
            (pad_at(PIN), 0x01),
        ]);
        match wrong {
            Wrong::DogHeld | Wrong::Sticks => {
                words.insert(stop::BUS_CLOCK_AT, CLOCK_ON);
                words.insert(RESETS_ASSERTED_AT, 0xff9f_d0ff);
            }
            Wrong::DogReady | Wrong::DogRuns(_) => {
                words.insert(stop::BUS_CLOCK_AT, CLOCK_ON);
                words.insert(stop::CORE_CLOCK_AT, CLOCK_ON);
                words.insert(RESETS_ASSERTED_AT, 0xff9f_90ff);
            }
            Wrong::OutOfReset | Wrong::OutAndHeld => {
                words.insert(CLOCK_AT, CLOCK_ON);
                words.insert(RESETS_ASSERTED_AT, 0xff9f_e0ff);
            }
            Wrong::InUse => {
                words.insert(DRIVES_AT, 0x0001_0101);
                words.insert(CARRIES_AT, 0x0100_0000);
            }
            _ => {}
        }
        Self {
            wrong,
            now: 0,
            tick: 20_000,
            words,
            wrote: Vec::new(),
            wrote_at: Vec::new(),
            rose_at: Vec::new(),
            counted: Vec::new(),
            told: Vec::new(),
            high_at: 0,
            low_at: 0,
            control: 0,
            since: 0,
            count: 0,
            level: false,
            block_writes: 0,
            fought: false,
            rose: 0,
            read: None,
            died: false,
            again: 0,
            dog_load: u32::MAX,
            dog_control: match wrong {
                Wrong::DogRuns(control) => control,
                _ => 0,
            },
            dog_open: false,
            dog_raised: false,
            dog_since: 0,
            dog_tick: match wrong {
                Wrong::DogTick(tick) => tick,
                _ => DOG_TICK,
            },
            restarted: None,
            unheard: 0,
            image: None,
            brain: BrainIs::Right,
            tells: Tells::Not,
            lines: Vec::new(),
            started: None,
            keyed: Vec::new(),
            fell: None,
            clock: Arc::default(),
        }
    }

    /// With the brain's image in its RAM, whose CRC-32 there is `crc`, and whose brain is so.
    pub(super) fn with_image(mut self, crc: u32, brain: BrainIs) -> Self {
        (self.image, self.brain) = (Some(crc), brain);
        self
    }

    /// What U-Boot says to `line`, if it is one of those that start an image: nothing to the last,
    /// which starts it. With no image in its RAM it knows none of them.
    fn boots(&mut self, line: &str) -> Option<Option<String>> {
        let crc = self.image?;
        let words: Vec<&str> = line.split(' ').collect();
        let number = |n: &str| u64::from_str_radix(n.trim_start_matches("0x"), 16).unwrap();
        match words[..] {
            ["crc32", at, size] => {
                let (at, size) = (number(at), number(size));
                let to = at + size - 1;
                Some(Some(format!(
                    "crc32 for {at:08x} ... {to:08x} ==> {crc:08x}\r\n"
                )))
            }
            ["fdt", "move", ..] => Some(Some("Working FDT set to 46000000\r\n".into())),
            ["bootm", ..] => {
                self.started = Some(self.now);
                Some(None)
            }
            _ => None,
        }
    }

    /// As a run that went right leaves it.
    pub(super) fn left_on(wrong: Wrong) -> Self {
        Self::left_at(wrong, STAYS)
    }

    /// As a run that went right leaves it, but that a pulse takes `counts`.
    pub(super) fn left_at(wrong: Wrong, counts: u32) -> Self {
        let mut both = Self::new(wrong);
        both.words.insert(CLOCK_AT, CLOCK_ON);
        let asserted = both.words[&RESETS_ASSERTED_AT] & !RESET;
        both.words.insert(RESETS_ASSERTED_AT, asserted);
        both.words.insert(DRIVES_AT, 0x0001_0101);
        both.words.insert(CARRIES_AT, CARRIES_PULSES << 24);
        both.words.insert(pad_at(PIN), PAD_LISTENS);
        (both.high_at, both.low_at, both.control) = (counts / 2, counts, RUNS);
        both
    }

    /// The time as the build tool is given it ([`Clock::looked_at`]).
    fn at(&self) -> Duration {
        Duration::from_nanos(self.now / 1_000)
    }

    /// Whether the block has its clock and is out of reset.
    fn on(&self) -> bool {
        self.words[&CLOCK_AT] & CLOCK_ON != 0 && self.words[&RESETS_ASSERTED_AT] & RESET == 0
    }

    /// The block's count and its pin at a time from `since` on. The count goes up with the clock.
    /// Having been where the pin goes high, the pin is high. Having been where it goes low, the
    /// pin is low and the count begins again. A count that is past that goes all the way round.
    fn state(&self, at: u64) -> (u64, bool) {
        if !self.on() || self.control & 1 == 0 {
            return (self.count, self.level);
        }
        let ticks = (at - self.since) / self.tick;
        let (high, low) = (u64::from(self.high_at), u64::from(self.low_at));
        let first = if self.count <= low {
            low - self.count + 1
        } else {
            ROUND - self.count
        };
        if ticks < first {
            let count = self.count + ticks;
            return (count, self.level || self.count <= high && high < count);
        }
        let count = (ticks - first) % (low + 1);
        (count, high < count)
    }

    /// Whether the watchdog has its clocks and is out of reset.
    fn dog_on(&self) -> bool {
        let clocks = self.words[&stop::BUS_CLOCK_AT] & self.words[&stop::CORE_CLOCK_AT];
        clocks & CLOCK_ON != 0 && self.words[&RESETS_ASSERTED_AT] & stop::RESETS == 0
    }

    /// The watchdog's count now.
    fn dog_value(&self) -> u32 {
        if self.dog_control & stop::COUNTS == 0 || self.wrong == Wrong::DogDead {
            return self.dog_load;
        }
        let gone = (self.now - self.dog_since) / self.dog_tick;
        u64::from(self.dog_load).saturating_sub(gone) as u32
    }

    /// The watchdog's count, up to now: when it comes to nothing it begins again, and the second
    /// time since it was fed the chip starts again, if the watchdog is set to.
    fn bites(&mut self) {
        let counts = self.dog_control & stop::COUNTS != 0 && self.wrong != Wrong::DogDead;
        let span = (u64::from(self.dog_load) * self.dog_tick).max(1);
        if self.restarted.is_some() || !counts || self.now - self.dog_since < span {
            return;
        }
        if !self.dog_on() {
            // Without its clocks it does not count.
            self.dog_since = self.now;
            return;
        }
        self.dog_since += span;
        let set = self.dog_control & stop::STARTS_AGAIN != 0 && self.wrong != Wrong::NoBite;
        if !set || !(self.dog_raised || self.wrong == Wrong::BitesOnce) {
            self.dog_raised = true;
            return;
        }
        (self.high_at, self.low_at, self.control) = (0, 0, 0);
        (self.count, self.level) = (0, false);
        (self.dog_control, self.dog_open, self.dog_raised) = (0, false, false);
        if self.wrong == Wrong::OnlyPulses {
            let asserted = self.words[&RESETS_ASSERTED_AT] | RESET;
            self.words.insert(RESETS_ASSERTED_AT, asserted);
            return;
        }
        let new = Self::new(Wrong::Nothing);
        (self.words, self.dog_load) = (new.words, new.dog_load);
        self.restarted = Some(self.dog_since);
    }

    /// The count and the pin are as they are now, and the clock goes on as it went.
    fn settle(&mut self) {
        (self.count, self.level) = self.state(self.now);
        self.since += (self.now - self.since) / self.tick * self.tick;
    }

    /// What the meter's pin reads: pulled high at both ends if nothing drives it.
    fn pin(&mut self) -> bool {
        self.bites();
        let other = self.now / 25_000_000 % 2 == 0;
        match (self.wrong, self.restarted) {
            (Wrong::BiteLeavesPulses, Some(_)) => return other,
            (Wrong::LowAfter, Some(_)) => return false,
            (Wrong::ComesBack, Some(then)) if self.now >= then + 1_500_000_000_000 => {
                return other;
            }
            _ => {}
        }
        let drives = self.words[&DRIVES_AT] >> (8 * PLACE) & 0x3f == ALWAYS;
        let carries = match self.words[&CARRIES_AT] >> (8 * PLACE) & 0x7f {
            CARRIES_PULSES => self.wrong != Wrong::Dead && !self.died && self.state(self.now).1,
            // `GPOUT_LOW` and `GPOUT_HIGH`.
            0 => false,
            1 => true,
            other => panic!("the pin carries {other}"),
        };
        match self.wrong {
            Wrong::NoWire | Wrong::NoWireSticks => true,
            Wrong::Grounded => {
                self.fought |= drives && carries;
                false
            }
            Wrong::Busy => self.now / 25_000_000 % 2 == 0,
            Wrong::Ends(then) if self.now >= then => true,
            _ => !drives || carries,
        }
    }
}

impl Words for Both {
    fn typed(&mut self, _line: &str) {}

    fn read(&mut self, at: u64) -> Option<u32> {
        self.bites();
        if self.restarted.is_some() {
            return None;
        }
        match at {
            stop::LOAD | stop::VALUE | stop::CONTROL | stop::CLEAR | stop::LOCK => {
                if !self.dog_on() || self.wrong == Wrong::DogHangs {
                    return None;
                }
                Some(match at {
                    stop::LOAD => self.dog_load,
                    stop::VALUE => {
                        self.counted.push((self.dog_value(), self.at()));
                        self.dog_value()
                    }
                    stop::CONTROL => self.dog_control,
                    _ => 0,
                })
            }
            RESETS_RELEASED_AT => {
                let released = !self.words[&RESETS_ASSERTED_AT];
                Some(match self.wrong {
                    Wrong::Held | Wrong::OutAndHeld => released & !RESET,
                    Wrong::SaysReleased => released | RESET,
                    Wrong::DogHeld | Wrong::Sticks => released & !(1 << 14),
                    _ => released,
                })
            }
            COUNT | HIGH_AT | LOW_AT | CONTROL => {
                if !self.on() {
                    return None;
                }
                self.settle();
                Some(match at {
                    COUNT => self.count as u32,
                    HIGH_AT => self.high_at,
                    LOW_AT => self.low_at,
                    _ => self.control,
                })
            }
            _ => Some(*(self.words.get(&at)).unwrap_or_else(|| panic!("read {at:#x}"))),
        }
    }

    fn write(&mut self, at: u64, value: u32) -> Option<()> {
        self.bites();
        if self.restarted.is_some() {
            return None;
        }
        self.wrote.push((at, value));
        self.wrote_at.push(self.at());
        self.rose_at.push(self.rose);
        self.settle();
        match at {
            stop::LOAD | stop::CONTROL | stop::CLEAR | stop::LOCK => {
                if !self.dog_on() {
                    return None;
                }
                match at {
                    stop::LOCK => self.dog_open = value == stop::KEY,
                    // Locked, it takes nothing.
                    _ if !self.dog_open => {}
                    stop::LOAD => (self.dog_load, self.dog_since) = (value, self.now),
                    stop::CLEAR => (self.dog_raised, self.dog_since) = (false, self.now),
                    _ => {
                        let stops = self.dog_control & !value & stop::COUNTS != 0;
                        if value & !self.dog_control & stop::COUNTS != 0 {
                            (self.dog_raised, self.dog_since) = (false, self.now);
                        }
                        if !(stops && self.wrong == Wrong::WontStop) {
                            self.dog_control = value;
                        }
                    }
                }
            }
            stop::VALUE => panic!("it is only read"),
            COUNT | HIGH_AT | LOW_AT | CONTROL => {
                if !self.on() || self.wrong == Wrong::Hangs(self.block_writes) {
                    return None;
                }
                self.block_writes += 1;
                if at == COUNT && self.control & 1 != 0 {
                    self.died |= self.wrong == Wrong::DiesAgain(self.again);
                    self.again += 1;
                }
                match at {
                    COUNT => self.count = u64::from(value),
                    HIGH_AT => self.high_at = value,
                    LOW_AT => {
                        if self.wrong == Wrong::Past && value < self.low_at {
                            self.count = u64::from(value) + 1;
                        }
                        self.low_at = value;
                    }
                    _ => self.control = value,
                }
            }
            RESETS_RELEASED_AT => panic!("it is only read"),
            _ => {
                assert!(self.words.contains_key(&at), "wrote {at:#x}");
                let sticks = self.wrong == Wrong::NoWireSticks && at == DRIVES_AT;
                let stays = self.wrong == Wrong::Sticks
                    && at == stop::CORE_CLOCK_AT
                    && self.words[&at] & CLOCK_ON != 0;
                if !stays && (!sticks || self.words[&at] == 0x0101_0101) {
                    self.words.insert(at, value);
                }
                if !self.on() && at == RESETS_ASSERTED_AT {
                    // Held in reset, the block is as new.
                    (self.high_at, self.low_at, self.control) = (0, 0, 0);
                    (self.count, self.level) = (0, false);
                }
            }
        }
        Some(())
    }
}

/// How long after a line was typed U-Boot carries it out, in picoseconds: at the bench that is
/// whenever, and here it is so long into a stretch of the meter's, where the meter sees what
/// comes of it.
const CARRIED_OUT: u64 = 3_217_000_000;

/// A page of the brain's, or several: for as long as the test runs.
type Page = &'static [Cell<u32>];

/// The watchdog's control as the driver is to read it, and what the driver wrote of the
/// watchdog's words, by offset.
#[derive(Default)]
struct Wired {
    control: u32,
    wrote: Vec<(usize, u32)>,
}

/// What the pretend guard's driver reads and writes, kept until it is handed to the chip.
#[derive(Clone, Default)]
struct Wires(Rc<RefCell<Wired>>);

impl Registers for Wires {
    fn read(&mut self, offset: usize) -> u32 {
        assert_eq!(offset, tentzhen_jh7110_watchdog::CONTROL);
        self.0.borrow().control
    }

    fn write(&mut self, offset: usize, value: u32) {
        self.0.borrow_mut().wrote.push((offset, value));
    }
}

/// How long each thing takes that the pretend table part does with the pulse block, a write,
/// a read of its count or a look at the part's clock, in picoseconds. The board's own is not
/// measured.
const ACT: u64 = 100_000;

/// The pulse block as the pretend table part holds it, with that part's clock, which is the
/// pretend's own. The pretend's time goes on with each thing the part does, so its meter is
/// away from its pin for that long.
struct Held<'a>(&'a mut Both);

impl block::Block for Held<'_> {
    fn count(&mut self) -> u32 {
        self.0.now += ACT;
        let count = self.0.read(pulses::BLOCK + block::COUNT as u64);
        count.expect("the block gives its count")
    }

    fn write(&mut self, offset: usize, value: u32) {
        self.0.now += ACT;
        let took = self.0.write(pulses::BLOCK + offset as u64, value);
        assert!(took.is_some(), "the block took no write at {offset:#x}");
    }

    fn now(&mut self) -> u64 {
        self.0.now += ACT;
        self.0.now / 1_000
    }
}

/// A block that is not there: what is written to it goes nowhere.
struct Nowhere;

impl block::Block for Nowhere {
    fn count(&mut self) -> u32 {
        0
    }

    fn write(&mut self, _: usize, _: u32) {}

    fn now(&mut self) -> u64 {
        0
    }
}

/// The brain on the pretend chip, once U-Boot has started its image: its four parts, which are
/// the brain's own, a turn each in a round of 12 ms of the pretend's time. The guard holds the
/// watchdog through the brain's own driver, and does with it what the brain's program has its
/// guard do (`brain/src/main.rs`, read and not run): it starts it and feeds it before its first
/// turn, feeds it after each turn, and stops for good after the turn in which a run has begun.
/// Or the table part holds the pulse block through the brain's own driver, and does with it
/// what the brain's program has its table part do, read likewise: it has the block stand still
/// before its first turn, and after each turn sets it to what the run that is on, or none, is
/// to have ([`Brain::sets`]). It is not seL4 and not the chip: each part has its whole turn at
/// one moment.
struct Brain {
    panel: Box<PanelPart>,
    panel_pages: PanelPages<Page>,
    guard: Box<GuardPart>,
    guard_pages: GuardPages<Page>,
    app: Box<AppPart>,
    app_pages: AppPages<Page>,
    table: Box<TablePart>,
    table_pages: TablePages<Page>,
    wires: Wires,
    dog: Option<Watchdog<Wires>>,
    pulsed: Option<block::Pulses>,
    telling: block::Telling,
    /// Whether it has sent its stray byte, if it sends one.
    strayed: bool,
    /// Whether a run was on, and whether the panel was given a key that the tool did not send.
    ran: bool,
    stopped: bool,
    /// When its parts take their first turns, in picoseconds, and how many rounds they have had.
    began: u64,
    rounds: u64,
}

impl Brain {
    fn new(began: u64) -> Self {
        let memory = [1, 1, 1, 1, PERSON_PAGES, 1, 1, 1, 1].map(|pages| -> Page {
            Box::leak(vec![Cell::new(0); pages * 1_024].into_boxed_slice())
        });
        let [order, wheel, shown, look, person, said, answer, ask, canvas] = memory;
        Self {
            panel: Box::new(PanelPart::new()),
            panel_pages: PanelPages {
                order,
                wheel,
                shown,
                canvas,
            },
            guard: Box::new(GuardPart::new(1)),
            guard_pages: GuardPages {
                order,
                ask,
                answer,
                shown,
                look,
                person,
                said,
            },
            app: Box::new(AppPart::new()),
            app_pages: AppPages {
                look,
                wheel,
                person,
                ask,
                canvas,
            },
            table: Box::new(TablePart::new(
                tentzhen_massage::body::Make::USUAL,
                2,
                3_000,
            )),
            table_pages: TablePages { said, answer },
            wires: Wires::default(),
            dog: None,
            pulsed: None,
            telling: block::Telling::default(),
            strayed: false,
            ran: false,
            stopped: false,
            began,
            rounds: 0,
        }
    }

    /// When its next round is.
    fn next(&self) -> u64 {
        self.began + self.rounds * ROUND_PS
    }

    /// One round: the panel takes `keys` and sends what it does to `out`, then the guard, the
    /// app and the table.
    fn round(&mut self, both: &mut Both, keys: &mut Vec<u8>, out: &mut Vec<u8>) {
        // The first turn is at 0, as on the board, whose clock begins there.
        let now = self.rounds * crate::brain::ROUND;
        let mut sent = Bytes(match self.rounds {
            0 => b"\x1b[2J".to_vec(),
            _ => Vec::new(),
        });
        if both.brain == BrainIs::KeyedAt(self.rounds) {
            keys.push(tentzhen_menu::panel::PICK[0]);
        }
        let given = keys.drain(..).map(Ok);
        self.panel
            .turn(now, given, &mut self.panel_pages, &mut sent);
        out.extend(sent.0);
        let watched = !matches!(both.brain, BrainIs::Unwatched | BrainIs::Pulsed(_));
        if self.rounds == 0 && watched {
            self.wires.0.borrow_mut().control = both.dog_control;
            let mut dog = Watchdog::start(self.wires.clone(), counts(abi::WATCHDOG_MS));
            dog.feed();
            self.dog = Some(dog);
            self.hands(both);
        }
        if both.fell.is_none() {
            self.guard.turn(now, &mut self.guard_pages);
            if let Some(dog) = &mut self.dog {
                dog.feed();
            }
            self.hands(both);
            let stops = match both.brain {
                BrainIs::NeverFalls | BrainIs::Unwatched | BrainIs::KeyedAt(_) => false,
                BrainIs::Pulsed(_) => false,
                BrainIs::FallsAt(turns) => self.rounds + 1 >= turns,
                BrainIs::Right | BrainIs::SlowToStart => falls(&self.guard.guard.shown()),
            };
            if stops {
                both.fell.get_or_insert(both.at());
            }
        }
        self.app.turn(&mut self.app_pages);
        self.table.turn(now, &mut self.table_pages);
        if let BrainIs::Pulsed(sets) = both.brain {
            self.sets(both, sets, now, keys, out);
        }
        self.rounds += 1;
    }

    /// The table part with the pulse block, after its turn at `now`, in milliseconds: before
    /// its first the block was made to stand still, and now it is set to what `sets` has it
    /// set to, through the brain's own driver, which is given the pretend's chip and its time.
    /// Then, on a kernel that prints, a byte of how many pulses went out is sent, if there is
    /// one to send, as the brain's program has its table part send one.
    fn sets(
        &mut self,
        both: &mut Both,
        sets: Sets,
        now: u64,
        keys: &mut Vec<u8>,
        out: &mut Vec<u8>,
    ) {
        let hz = 1_000_000_000_000 / both.tick;
        let pulsed = self.pulsed.get_or_insert_with(|| match sets {
            Sets::NotStillFirst => block::Pulses::stopped(&mut Nowhere, hz),
            _ => block::Pulses::stopped(&mut Held(both), hz),
        });
        let diary = &self.table.diary;
        let (run, since) = (diary.run, diary.since);
        let cleaned = both
            .keyed
            .first()
            .map(|(at, _)| (both.at() - *at).as_millis() as u64);
        let want = sets.wants((run, since, now), self.ran, pulsed.counts(), cleaned);
        if let (Sets::Rewrites, Some(counts)) = (sets, want.filter(|_| pulsed.counts() == want)) {
            // Over the rate that runs, as the chip maker's driver writes one.
            for (offset, value) in [
                (block::CONTROL, 0),
                (block::HIGH_AT, counts / 2),
                (block::LOW_AT, counts),
                (block::COUNT, 0),
                (block::CONTROL, block::RUNS),
            ] {
                block::Block::write(&mut Held(both), offset, value);
            }
        }
        pulsed.set(&mut Held(both), want);
        let sent = (want.is_none() && pulsed.still()).then(|| pulsed.sent());
        if both.tells == Tells::Stray && !std::mem::replace(&mut self.strayed, true) {
            out.push(0x93);
        }
        if let Some(byte) = self.telling.next(both.tells.of(sent)) {
            out.push(byte);
        }
        self.ran |= run;
        let key = match sets {
            Sets::Stopped { at, .. } if run && now.saturating_sub(since) >= at => Some(b' '),
            Sets::Keyed(ms) if cleaned.is_some_and(|ago| ago >= ms) => {
                Some(tentzhen_menu::panel::PICK[0])
            }
            _ => None,
        };
        if let Some(key) = key
            && !std::mem::replace(&mut self.stopped, true)
        {
            keys.push(key);
        }
    }

    /// Hands the chip what the guard's driver wrote. A write to a watchdog without its clocks
    /// never ends, and the guard with it.
    fn hands(&mut self, both: &mut Both) {
        let wrote = std::mem::take(&mut self.wires.0.borrow_mut().wrote);
        for (offset, value) in wrote {
            if both.fell.is_none() && both.write(stop::WATCHDOG + offset as u64, value).is_none() {
                both.fell = Some(both.at());
            }
        }
    }
}

/// The meter's chip: each time it asks the time, a look has gone by. And U-Boot's line, if one
/// was typed: it is carried out when its time has come, and what U-Boot says to it is kept. And
/// the brain, once its image was started: a round of its parts when its time has come, with the
/// keys that came for it, and what its panel sends kept.
struct Looks<'a> {
    both: &'a mut Both,
    typed: &'a mut Option<(u64, String)>,
    said: &'a mut Option<Option<String>>,
    brain: &'a mut Option<Brain>,
    keys: &'a mut Vec<u8>,
    out: &'a mut Vec<u8>,
}

impl Chip for Looks<'_> {
    fn now(&mut self) -> u32 {
        self.both.now += LOOK;
        self.both.clock.now.store(self.both.now, Ordering::Relaxed);
        if matches!(self.typed, Some((at, _)) if *at <= self.both.now) {
            let (_, line) = self.typed.take().unwrap();
            self.both.lines.push(line.clone());
            *self.said = Some(match self.both.boots(&line) {
                Some(said) => said,
                None => does(self.both, &line),
            });
        }
        if let (Some(started), None) = (self.both.started, self.both.restarted) {
            let brain = self.brain.get_or_insert_with(|| {
                let loader = "\r\n## Booting kernel from Legacy Image at a0000000 ...\r\n";
                self.out.extend(loader.bytes());
                let kernel = match self.both.tells {
                    Tells::Not => Kernel::Verified,
                    _ => Kernel::Debug,
                };
                self.out.extend(last_before_threads(kernel).bytes());
                Brain::new(match self.both.brain {
                    BrainIs::SlowToStart | BrainIs::Pulsed(Sets::SlowToStart) => {
                        started + 8_000_000_000_000
                    }
                    _ => started + BOOTS,
                })
            });
            if self.both.now >= brain.next() {
                brain.round(self.both, self.keys, self.out);
            }
        }
        (self.both.now / 1_000_000) as u32
    }

    fn high(&mut self) -> bool {
        let reads = self.both.pin();
        self.both.rose += u64::from(reads && self.both.read == Some(false));
        self.both.read = Some(reads);
        reads
    }

    fn rises(&mut self) -> u16 {
        self.both.rose as u16
    }
}

/// The meter's port, which the build tool has open.
struct Usb {
    port: UnixStream,
    /// Whether the tool has sent something that the meter's program has not yet been told of.
    sent: bool,
    /// Whether the meter has told a whole line since this was last looked at.
    told: bool,
    /// What the meter has told that was not taken as a line yet.
    text: Vec<u8>,
    /// How many whole lines the meter has told, and which of them is lost on its way, if one is.
    given: usize,
    loses: Option<usize>,
}

impl Usb {
    /// Whether the build tool has sent something.
    fn heard(&mut self) -> bool {
        self.sent |= matches!(self.port.read(&mut [0; 64]), Ok(count) if count > 0);
        self.sent
    }

    /// The whole lines that the meter has told since this was last asked.
    fn lines(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        while let Some(end) = self.text.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.text.drain(..=end).collect();
            lines.push(String::from_utf8(line).unwrap());
        }
        lines
    }
}

impl Port for Usb {
    fn open(&self) -> bool {
        true
    }

    fn asked(&mut self) -> bool {
        self.heard() && std::mem::take(&mut self.sent)
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        let count = match self.loses == Some(self.given) {
            // Lost on its way: the meter is rid of it, and the build tool never has it.
            true => bytes.len(),
            false => match self.port.write(bytes) {
                Ok(count) => count,
                Err(e) if e.kind() == ErrorKind::WouldBlock => 0,
                // The build tool's end is gone at a run's end.
                Err(_) => bytes.len(),
            },
        };
        self.given += usize::from(bytes[..count].ends_with(b"\n"));
        self.told |= bytes[..count].ends_with(b"\n");
        self.text.extend(&bytes[..count]);
        count
    }
}

/// The board at U-Boot's prompt and the meter's program, until `done`: a stretch of the meter's,
/// in which the line that was typed is carried out, and then what was typed meanwhile.
///
/// The pretend's time goes on as fast as this computer makes it, which is faster than the build
/// tool's own. So once the watchdog has its clocks and U-Boot has given its prompt, and once the
/// watchdog counts, or the brain whose table part sets the pulses was started, and the meter has
/// told a line, it is the tool's turn: the time stands still
/// until the tool is heard from, by a key, by a byte to the meter or by a look at the clock,
/// [`TURN`] at the most. A tool that is slow to be run is then no watchdog left unfed, and the
/// time that the tool looks at is the time of what it has just been given.
pub(super) fn goes(
    mut both: Both,
    mut board: UnixStream,
    meter: UnixStream,
    done: &AtomicBool,
) -> Both {
    board.set_nonblocking(true).unwrap();
    meter.set_nonblocking(true).unwrap();
    let mut port = Usb {
        port: meter,
        sent: false,
        told: false,
        text: Vec::new(),
        given: 0,
        loses: (both.wrong == Wrong::LosesAReport).then_some(4),
    };
    let mut program = Program::default();
    if both.wrong == Wrong::Other {
        let other = hello().as_str().replace(" 2 ", " 1 ");
        assert_eq!(port.give(other.as_bytes()), other.len());
    }
    let (mut line, mut hangs, mut asks) = (String::new(), false, 0);
    let (mut typed, mut said) = (None, None);
    let (mut brain, mut for_brain, mut out) = (None, Vec::new(), Vec::new());
    let (mut turn, mut since) = (false, Instant::now());
    while !done.load(Ordering::Relaxed) {
        if turn {
            let looked = both.clock.looked.load(Ordering::Relaxed);
            turn = !(port.heard() || looked || since.elapsed() >= TURN);
            if turn {
                std::thread::sleep(Duration::from_micros(20));
            }
        } else {
            let mut looks = Looks {
                both: &mut both,
                typed: &mut typed,
                said: &mut said,
                brain: &mut brain,
                keys: &mut for_brain,
                out: &mut out,
            };
            if looks.both.wrong == Wrong::Other {
                // No meter looks, and the time goes on all the same.
                looks.now();
            } else {
                program.turn(&mut looks, &mut port);
            }
            sends(&mut board, &std::mem::take(&mut out));
            let at = both.at();
            both.told
                .extend(port.lines().into_iter().map(|line| (at, line)));
            let counts = both.dog_control & stop::COUNTS != 0 && both.restarted.is_none();
            // And once the brain whose table part sets the pulses was started.
            let pulsed = matches!(both.brain, BrainIs::Pulsed(_)) && both.started.is_some();
            if std::mem::take(&mut port.told) && (counts || pulsed) {
                both.clock.looked.store(false, Ordering::Relaxed);
                (turn, since) = (true, Instant::now());
            }
        }
        if let Some(said) = said.take() {
            hangs = said.is_none();
            both.clock.looked.store(false, Ordering::Relaxed);
            (turn, since) = (!hangs && both.dog_on(), Instant::now());
            let said = said.map_or(String::new(), |said| format!("\r\n{said}{PROMPT}"));
            // The build tool's end is gone at a run's end.
            let _ = board.write_all(said.as_bytes());
        }
        if both.restarted.is_some() {
            // U-Boot is gone, and the boot ROM asks for a program.
            hangs = true;
            if both.now >= asks {
                let _ = board.write_all(b"C");
                asks = both.now + ASKS;
            }
        }
        let mut keys = [0; 64];
        let count = match board.read(&mut keys) {
            Ok(count) => count,
            // The build tool's end is gone at a run's end: where a Mac says that nothing more
            // comes, Linux says a reset if bytes were left unread there.
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::ConnectionReset) => 0,
            Err(e) => panic!("{e}"),
        };
        turn &= count == 0;
        for key in &keys[..count] {
            if both.started.is_some() && both.restarted.is_none() {
                // The brain's, for its panel's next turn.
                both.keyed.push((both.at(), *key));
                for_brain.push(*key);
                continue;
            }
            let said = match key {
                _ if hangs => {
                    both.unheard += usize::from(both.restarted.is_some());
                    continue;
                }
                0x03 => {
                    line.clear();
                    both.lines.push("\x03".into());
                    format!("<INTERRUPT>\r\n{PROMPT}")
                }
                b'\r' => {
                    assert!(typed.is_none(), "a line before U-Boot's prompt");
                    typed = Some((both.now + CARRIED_OUT, std::mem::take(&mut line)));
                    continue;
                }
                key => {
                    line.push(char::from(*key));
                    char::from(*key).to_string()
                }
            };
            let _ = board.write_all(said.as_bytes());
        }
    }
    both
}

/// Gives the build tool's end all of `bytes`, unless that end is gone.
fn sends(board: &mut UnixStream, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        match board.write(bytes) {
            Ok(count) => bytes = &bytes[count..],
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_micros(20));
            }
            Err(_) => return,
        }
    }
}

/// A conversation over `stream`, whose bytes are kept as `log` in the test's folder.
pub(super) fn on(test: &str, stream: UnixStream, log: &str) -> Conversation {
    on_kernel(test, stream, log, Kernel::Verified)
}

/// The same, with a board whose image is on `kernel`.
pub(super) fn on_kernel(test: &str, stream: UnixStream, log: &str, kernel: Kernel) -> Conversation {
    let to = stream.try_clone().unwrap();
    let log = log_in(test).with_file_name(log);
    Conversation::over(None, to, stream, kernel, log)
}

/// The measurement on `both`, and the board after it.
fn tried(test: &str, both: Both) -> (Result<Found>, Both) {
    let [(board, its_board), (meter, its_meter)] = [(); 2].map(|()| UnixStream::pair().unwrap());
    let done = Arc::new(AtomicBool::new(false));
    let over = done.clone();
    let ends = std::thread::spawn(move || goes(both, its_board, its_meter, &over));
    let mut meter = Meter::given(on(test, meter, "pulse-meter.raw"), TOLD_IN);
    let found = pulses::asked(on(test, board, "board-pulses.raw"), &mut meter);
    done.store(true, Ordering::Relaxed);
    (found, ends.join().unwrap())
}

/// A watch of `reports` reports on `both`.
fn watching(test: &str, both: Both, reports: usize) -> (Result<Watched>, String) {
    let [(board, its_board), (meter, its_meter)] = [(); 2].map(|()| UnixStream::pair().unwrap());
    let done = Arc::new(AtomicBool::new(false));
    let over = done.clone();
    let ends = std::thread::spawn(move || goes(both, its_board, its_meter, &over));
    let mut meter = Meter::given(on(test, meter, "pulse-watch.raw"), TOLD_IN);
    let log = log_in(test).with_file_name("pulse-watch.txt");
    let seen = pulses::watched(&mut meter, |told| told >= reports, &log);
    done.store(true, Ordering::Relaxed);
    ends.join().unwrap();
    drop(board);
    (seen, std::fs::read_to_string(log).unwrap())
}

/// The reports of a watch of `reports` reports on `both`, each with when it came, and what was
/// kept of them.
pub(super) fn telling(
    test: &str,
    both: Both,
    reports: usize,
) -> (Result<Vec<(u64, Report)>>, String) {
    let [(board, its_board), (meter, its_meter)] = [(); 2].map(|()| UnixStream::pair().unwrap());
    let done = Arc::new(AtomicBool::new(false));
    let over = done.clone();
    let ends = std::thread::spawn(move || goes(both, its_board, its_meter, &over));
    let mut meter = Meter::given(on(test, meter, "pin-watch.raw"), TOLD_IN);
    let log = log_in(test).with_file_name("pin-watch.txt");
    let told = pulses::told(&mut meter, |told| told >= reports, &log);
    done.store(true, Ordering::Relaxed);
    ends.join().unwrap();
    drop(board);
    (told, std::fs::read_to_string(log).unwrap())
}

/// What a run that goes right writes, in order, with the words as [`Both::new`] has them.
fn writes() -> Vec<(u64, u32)> {
    let rate = |counts: u32| {
        [
            (CONTROL, 0),
            (HIGH_AT, counts / 2),
            (LOW_AT, counts),
            (COUNT, 0),
            (CONTROL, 0x9),
        ]
    };
    let mut writes = vec![
        (0x1302_01e4, 0x8000_0000),
        (0x1302_0304, 0xff9f_e0ff),
        (0x120d_000c, 0),
        (0x1304_021c, 0x09),
        (0x1304_007c, 0x1800_0000),
        (0x1304_003c, 0x0001_0101),
    ];
    for counts in [50_000, 10_000, 2_500, 1_000, 2_500] {
        writes.extend(rate(counts));
    }
    for _ in 0..10 {
        writes.extend([(HIGH_AT, 1_250), (LOW_AT, 2_500), (COUNT, 0)]);
    }
    for _ in 0..5 {
        writes.extend([(LOW_AT, 2_600), (LOW_AT, 2_500)]);
    }
    writes.extend(rate(2_500));
    writes
}

/// The block's words are where its papers have them.
#[test]
fn the_block_s_words_are_where_its_papers_have_them() {
    assert_eq!(
        [COUNT, HIGH_AT, LOW_AT, CONTROL],
        [0x120d_0000, 0x120d_0004, 0x120d_0008, 0x120d_000c]
    );
    assert_eq!((CLOCK_AT, CLOCK_ON), (0x1302_01e4, 1 << 31));
    assert_eq!(
        (RESETS_ASSERTED_AT, RESETS_RELEASED_AT, RESET),
        (0x1302_0304, 0x1302_0314, 1 << 12)
    );
    assert_eq!(
        (PIN, pad_at(PIN), CARRIES_PULSES, RUNS),
        (63, 0x1304_021c, 24, 0x9)
    );
    assert_eq!(
        (COUNTS, STAYS, STEP, AGAIN),
        ([50_000, 10_000, 2_500, 1_000], 2_500, 100, 10)
    );
}

/// With a clock of 50 MHz, and of 49.5: the clock is found, and that a pulse takes one count more
/// than the number written, as this block's does; each rate is steady; and the pulses are left
/// on, with what was written just what a run is to write.
#[test]
fn the_chip_s_own_pulses_are_timed_and_left_on() {
    for (tick, hz) in [(20_000, 50e6), (20_202, 49.5e6)] {
        let mut both = Both::new(Wrong::Nothing);
        both.tick = tick;
        let (found, mut after) = tried(&format!("pulses-{tick}"), both);
        let found = found.unwrap();
        let (clock, beyond) = found.clock();
        assert!((clock / hz - 1.0).abs() < 1e-3, "{clock}");
        assert!((beyond - 1.0).abs() < 0.3, "{beyond}");
        for (rate, counts) in found.rates.iter().zip(COUNTS) {
            let us = f64::from(counts + 1) * tick as f64 / 1e6;
            assert_eq!(rate.counts, counts);
            assert!((rate.each() / us - 1.0).abs() < 1e-3, "{rate:?}");
            assert!(rate.steady() && rate.silent == 0, "{rate:?}");
            // Two reports of them, but for what falls between two stretches.
            let most = 1.6e6 / us;
            assert!(f64::from(rate.times) > most * 0.9 - 200.0, "{rate:?}");
            assert!(f64::from(rate.times) < most, "{rate:?}");
        }
        assert_eq!(found.reads, [25_000, 50_000, RUNS]);
        // Set again, this block makes one pulse that is longer, and less than two.
        let us = f64::from(STAYS + 1) * tick as f64 / 1e6;
        assert!(f64::from(found.again.least) > us - 2.0, "{:?}", found.again);
        assert!(
            f64::from(found.again.most) < 2.0 * us + 2.0,
            "{:?}",
            found.again
        );
        assert!(found.odd >= 1 && found.odd as usize <= AGAIN, "{found:#?}");
        // Twenty reports of them.
        let twenty = 20.0 * 0.8e6 / us;
        assert!(
            f64::from(found.again.times) > twenty * 0.98,
            "{:?}",
            found.again
        );
        assert!(f64::from(found.again.times) < twenty, "{:?}", found.again);
        // Moved, it makes none that is shorter, and none that is longer unless the count was
        // past the lower number, which it is one time in twenty-six.
        let moved = found.moved;
        assert!(f64::from(moved.least) > us - 2.0, "{moved:?}");
        assert!(
            moved.silent > 0 || f64::from(moved.most) < us * 1.04 + 2.0,
            "{moved:?}"
        );
        assert!(
            found.left.steady() && found.left.silent == 0,
            "{:?}",
            found.left
        );
        assert!(
            (found.left.each() / us - 1.0).abs() < 1e-3,
            "{:?}",
            found.left
        );

        assert_eq!(after.wrote, writes());
        // What each port gave is kept.
        let kept = |name: &str| {
            let dir =
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/xtask-tests");
            std::fs::read_to_string(dir.join(format!("pulses-{tick}")).join(name)).unwrap()
        };
        assert!(kept("pulse-meter.raw").starts_with(hello().as_str()));
        assert_eq!(
            kept("pulse-meter.raw").matches(hello().as_str()).count(),
            27
        );
        assert!(kept("board-pulses.raw").contains("mw.l 0x120d000c 0x9"));
        let left = Both::left_on(Wrong::Nothing);
        assert_eq!(after.words, left.words);
        assert_eq!(
            (after.high_at, after.low_at, after.control),
            (left.high_at, left.low_at, left.control)
        );
        // And they go on.
        let mut highs = 0;
        for _ in 0..1_000 {
            after.now += LOOK;
            highs += u32::from(after.pin());
        }
        assert!((400..600).contains(&highs), "{highs}");
        assert_eq!(found.lines().len(), 10);
    }
}

/// A count that is past the lower number when the low count is lowered goes all the way round,
/// which takes this block 86 s: the run says how many stretches had no pulses, and leaves the
/// pulses on and steady all the same.
#[test]
fn a_count_that_goes_all_the_way_round_is_told_and_the_pulses_are_left_on() {
    let (found, after) = tried("pulses-past", Both::new(Wrong::Past));
    let found = found.unwrap();
    assert!(found.moved.silent > 8 * WINDOWS, "{:?}", found.moved);
    // A report with no time in it has no least.
    assert!(found.moved.least >= 49, "{:?}", found.moved);
    assert!(
        found.left.steady() && found.left.silent == 0,
        "{:?}",
        found.left
    );
    assert_eq!(after.wrote, writes());
    let said = found.lines().join("\n");
    assert!(said.contains(&format!(
        "{} stretches had no two pulses",
        found.moved.silent
    )));
}

/// Nothing is written to a board that was not left as a run is to find it, nor with a meter whose
/// pin is not high and still, nor with another meter.
#[test]
fn nothing_is_written_where_a_run_is_not_to_begin() {
    for (wrong, says) in [
        (Wrong::OutOfReset, "out of reset"),
        (Wrong::SaysReleased, "out of reset"),
        (Wrong::OutAndHeld, "out of reset"),
        (Wrong::InUse, "GPIO63 is in use"),
        (Wrong::Grounded, "is to read high and still"),
        (Wrong::Busy, "is to read high and still"),
        (Wrong::Other, "the meter's first line is"),
    ] {
        let (found, after) = tried(&format!("pulses-{wrong:?}"), Both::new(wrong));
        let e = found.unwrap_err();
        assert!(e.contains(says), "{wrong:?}: {e}");
        assert!(after.wrote.is_empty(), "{wrong:?}: {:x?}", after.wrote);
        assert!(!after.fought, "{wrong:?}");
    }
}

/// With no wire, with a block that makes no pulse, or with a reset that is not reported released,
/// every word is put back, the pin's first, and the block is held in reset as it was.
#[test]
fn what_goes_wrong_after_the_first_write_has_every_word_put_back() {
    for (wrong, says) in [
        (
            Wrong::NoWire,
            "is the wire from pin 35 on the meter's GP5? Its pin reads high",
        ),
        (
            Wrong::Dead,
            "no pulse came to the meter at 50000 counts: is the wire from pin 35 on the meter's \
             GP5? Its pin reads low",
        ),
        (
            Wrong::DiesAgain(0),
            "no pulse came to the meter once 2500 counts were set again",
        ),
        (
            Wrong::DiesAgain(9),
            "no pulse came to the meter once 2500 counts were set again",
        ),
        (Wrong::Held, "the block's reset is not reported released"),
    ] {
        let (found, after) = tried(&format!("pulses-{wrong:?}"), Both::new(wrong));
        let e = found.unwrap_err();
        assert!(e.contains(says), "{wrong:?}: {e}");
        assert!(!e.contains("; and "), "{wrong:?}: {e}");
        assert_eq!(after.words, Both::new(wrong).words, "{wrong:?}");
        // The pin is the first to be put back, so that it drives nothing meanwhile.
        let back = [
            (0x1304_003c, 0x0101_0101),
            (0x1304_007c, 0),
            (0x1304_021c, 0x01),
            (0x1302_0304, 0xff9f_f0ff),
            (0x1302_01e4, 0),
        ];
        assert_eq!(after.wrote[after.wrote.len() - 5..], back, "{wrong:?}");
        assert_eq!(
            (after.high_at, after.low_at, after.control),
            (0, 0, 0),
            "{wrong:?}"
        );
        assert!(!after.on(), "{wrong:?}");
    }
}

/// A word that is not as it was once all were put back is named, after what went wrong first.
#[test]
fn a_word_that_is_not_as_it_was_is_named() {
    let (found, after) = tried("pulses-sticks", Both::new(Wrong::NoWireSticks));
    let e = found.unwrap_err();
    // And then where the board's bytes are kept.
    let says = "no pulse came to the meter at 50000 counts: is the wire from pin 35 on the \
                meter's GP5? Its pin reads high; and the board is not as it was: 0x1304003c reads \
                00010101 and was 01010101 (";
    assert!(e.starts_with(says), "{e}");
    // The others were put back all the same.
    let mut left = Both::new(Wrong::Nothing).words;
    left.insert(DRIVES_AT, 0x0001_0101);
    assert_eq!(after.words, left);
}

/// A board that hangs is said to need its reset, at whichever write to the block it hangs.
#[test]
fn a_board_that_hangs_is_said_to_need_its_reset() {
    for at in [0, 1, 5, 27, 40] {
        let (found, after) = tried(&format!("pulses-hangs-{at}"), Both::new(Wrong::Hangs(at)));
        let e = found.unwrap_err();
        assert!(
            e.contains("the board doesn't answer, and nothing was put back: reset it"),
            "{e}"
        );
        assert_eq!(after.block_writes, at);
    }
}

/// A meter that tells `lines` and no more. Its end is to be kept until the test's.
fn told(test: &str, lines: &str) -> (Meter, UnixStream) {
    let (ours, mut its) = UnixStream::pair().unwrap();
    its.write_all(lines.as_bytes()).unwrap();
    (Meter::over(on(test, ours, "pulse-meter.raw")), its)
}

fn report(number: u32, times: u32) -> Report {
    Report {
        number,
        times,
        first: 50,
        least: 49,
        most: 51,
        sum: 50 * u64::from(times),
        by: [0, 0, 0, 1, times - 1, 0, 0, 0, 0],
        silent: 0,
        high: true,
        rises: u64::from(number + 1) * u64::from(times + 100),
    }
}

/// The meter is held to its name, and its reports to their numbers. Reports from before it began
/// again are passed over, and nothing else is.
#[test]
fn the_meter_is_held_to_its_name_and_its_reports_to_their_numbers() {
    let name = hello();
    let (name, p) = (name.as_str(), |number| report(number, 100).line());
    let (p0, p1, p2, p7) = (p(0), p(1), p(2), p(7));
    let (p0, p1, p2, p7) = (p0.as_str(), p1.as_str(), p2.as_str(), p7.as_str());
    let first = |lines: &str| {
        let (mut meter, its) = told("pulses-told", lines);
        let went = meter.named().and_then(|()| meter.fresh(2));
        drop(its);
        went
    };
    let right = first(&format!("{name}{p0}{p7}{name}{p0}{p1}{p2}")).unwrap();
    assert_eq!(right, [report(0, 100), report(1, 100)]);
    // A port that was opened twice has the meter say its name twice.
    let twice = first(&format!("{name}{name}{name}{p0}{p1}")).unwrap();
    assert_eq!(twice, right);
    let names = |count: usize| name.repeat(count);
    assert_eq!(first(&format!("{}{p0}{p1}", names(10))).unwrap(), right);
    for (lines, says) in [
        (format!("{p0}{name}{p0}{p1}"), "the meter's first line is"),
        (
            format!("tentzhen pulse meter 2 {WINDOW} 99\n{name}{p0}{p1}"),
            "the meter's first line is",
        ),
        (
            format!("{name}{p0}x\n{name}{p0}{p1}"),
            "was asked to begin again and told \"x\\n\"",
        ),
        (format!("{name}{name}{p1}{p2}"), "for its report 0"),
        (format!("{name}{name}{p0}{p2}"), "for its report 1"),
        (format!("{name}{name}{p0}{name}"), "for its report 1"),
        (format!("{}{p0}{p1}", names(11)), "for its report 0"),
        (
            format!("{name}{name}{p0}{}", &p1[..p1.len() - 2]),
            "the meter told no whole line in 3 s",
        ),
    ] {
        let e = first(&lines).unwrap_err();
        assert!(e.contains(says), "{lines:?}: {e}");
    }
}

/// A meter that goes on with its reports and never says its name again is not waited for.
#[test]
fn a_meter_that_never_begins_again_is_not_waited_for() {
    let name = hello();
    let reports = |count: u32| (0..count).map(|n| report(n, 100).line().as_str().to_owned());
    let lines = |count| format!("{}{}", name.as_str(), reports(count).collect::<String>());
    let (mut meter, _its) = told("pulses-goes-on", &(lines(8) + name.as_str()));
    meter.named().unwrap();
    assert_eq!(meter.fresh(0).unwrap(), []);
    let (mut meter, _its) = told("pulses-goes-on", &(lines(9) + name.as_str()));
    meter.named().unwrap();
    let e = meter.fresh(0).unwrap_err();
    assert!(
        e.contains("told more than 8 reports and not its name"),
        "{e}"
    );
}

/// A watch holds the reports to their numbers, and keeps those that came before one that was
/// wrong.
#[test]
fn a_watch_keeps_the_reports_that_came_before_a_wrong_one() {
    let name = hello();
    let (name, p) = (name.as_str(), |number| report(number, 100).line());
    let (p0, p1, p3) = (p(0), p(1), p(3));
    let (p0, p1, p3) = (p0.as_str(), p1.as_str(), p3.as_str());
    let (mut meter, _its) = told("pulses-watch-wrong", &format!("{name}{name}{p0}{p1}{p3}"));
    let log = log_in("pulses-watch-wrong").with_file_name("pulse-watch.txt");
    let e = pulses::watched(&mut meter, |_| false, &log).unwrap_err();
    assert!(e.contains("for its report 2"), "{e}");
    let kept = std::fs::read_to_string(log).unwrap();
    let lines: Vec<&str> = kept.split_inclusive('\n').collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].ends_with(&format!(" {p0}")) && lines[1].ends_with(&format!(" {p1}")));
}

/// What is counted of reports: the times that are four microseconds or more from their report's
/// first, shorter or longer; and of a watch's reports, those with a silent stretch, those with
/// such a time, and those whose least and most are more than three apart.
#[test]
fn what_is_counted_of_the_reports() {
    let mut short = report(0, 100);
    (short.by, short.least) = ([2, 0, 0, 0, 98, 0, 0, 0, 0], 40);
    let mut long = report(1, 100);
    (long.by, long.most) = ([0, 0, 0, 0, 97, 0, 0, 0, 3], 90);
    let mut wide = report(2, 100);
    (wide.by, wide.least, wide.most) = ([0, 0, 50, 0, 0, 0, 0, 50, 0], 48, 53);
    let mut silent = report(3, 100);
    silent.silent = 7;
    let even = report(4, 100);
    assert_eq!(pulses::odd(&[short, long, wide, silent, even]), 5);
    assert_eq!(pulses::odd(&[wide, silent, even]), 0);
    let seen = Watched::of(&[short, long, wide, silent, even, even]).unwrap();
    assert_eq!(
        (seen.reports, seen.silent, seen.odd, seen.unsteady),
        (6, 1, 2, 3)
    );
    assert_eq!(
        (seen.all.times, seen.all.least, seen.all.most),
        (600, 40, 90)
    );
    assert_eq!((seen.all.sum, seen.all.silent), (30_000, 7));
    let none = Report {
        times: 0,
        by: [0; 9],
        ..report(0, 1)
    };
    assert_eq!(
        Watched::of(&[none, none]).unwrap_err(),
        "no pulse came in 2 reports"
    );
}

/// Pulses that go on are watched report by report, and each report is kept with when it came.
#[test]
fn pulses_that_go_on_are_watched_report_by_report() {
    let (seen, log) = watching("pulses-watched", Both::left_on(Wrong::Nothing), 6);
    let seen = seen.unwrap();
    assert_eq!(
        (seen.reports, seen.silent, seen.odd, seen.unsteady),
        (6, 0, 0, 0)
    );
    assert!((seen.all.each() - 50.02).abs() < 0.01, "{:?}", seen.all);
    assert!(seen.all.most - seen.all.least <= STEADY);
    let lines: Vec<&str> = log.split_inclusive('\n').collect();
    assert_eq!(lines.len(), 6);
    let mut last = 0;
    for (number, line) in lines.iter().enumerate() {
        let (ms, told) = line.split_once(' ').unwrap();
        let ms: u64 = ms.parse().unwrap();
        assert!(ms >= last);
        last = ms;
        assert_eq!(Report::read(told).unwrap().number as usize, number);
    }
    // From the end of the first report to the end of the last. A stretch has one rise more
    // than it has times between two, and a rise that falls between two stretches is counted
    // as well: there is one look between two.
    let first = Report::read(lines[0].split_once(' ').unwrap().1).unwrap();
    let (times, stretches) = (
        u64::from(seen.all.times - first.times),
        5 * u64::from(WINDOWS),
    );
    let counted = times + stretches..=times + 2 * stretches;
    assert!(counted.contains(&seen.rises), "{} {times}", seen.rises);
    assert_eq!(seen.lines().len(), 4);
}

/// Pulses that end while they are watched are told: the reports after it have stretches with no
/// pulses. And with none at all the watch fails, with its reports kept all the same.
#[test]
fn pulses_that_end_while_they_are_watched_are_told() {
    let ends = Both::left_on(Wrong::Ends(2_000_000_000_000));
    let (seen, log) = watching("pulses-end", ends, 6);
    let seen = seen.unwrap();
    // The first two reports are over by then, and the third is not.
    assert_eq!((seen.reports, seen.silent), (6, 4), "{log}");
    let (seen, log) = watching("pulses-none", Both::new(Wrong::Nothing), 3);
    assert_eq!(seen.unwrap_err(), "no pulse came in 3 reports");
    assert_eq!(log.lines().count(), 3);
    // And another meter is not watched.
    let (seen, log) = watching("pulses-watch-other", Both::new(Wrong::Other), 1);
    let e = seen.unwrap_err();
    assert!(e.contains("the meter's first line is"), "{e}");
    assert_eq!(log, "");
}

/// What a run found is said so.
#[test]
fn what_a_run_found_is_said_so() {
    let rate = |counts, times, least, most, sum, silent| Rate {
        counts,
        times,
        least,
        most,
        sum,
        silent,
    };
    let found = Found {
        rates: [
            rate(50_000, 1_400, 999, 1_001, 1_400_028, 0),
            rate(10_000, 7_800, 199, 201, 1_560_000, 0),
            rate(2_500, 31_800, 49, 51, 1_590_636, 0),
            rate(1_000, 79_600, 19, 27, 1_593_592, 2),
        ],
        reads: [25_000, 50_000, 9],
        again: rate(2_500, 318_000, 49, 97, 15_906_360, 0),
        odd: 9,
        moved: rate(2_500, 300_000, 49, 53, 15_300_000, 100),
        left: rate(2_500, 31_800, 49, 51, 1_590_636, 0),
    };
    assert_eq!(
        found.lines(),
        [
            "the block's clock is 50000000 Hz by the meter's crystal, and a pulse takes 1.00 \
             counts more than the number written",
            "50000 counts: 1000.0200 us a pulse, 999.98 a second; 1400 times, each 999 to 1001 us",
            "10000 counts: 200.0000 us a pulse, 5000.00 a second; 7800 times, each 199 to 201 us",
            "2500 counts: 50.0200 us a pulse, 19992.00 a second; 31800 times, each 49 to 51 us",
            "1000 counts: 20.0200 us a pulse, 49950.05 a second; 79600 times, each 19 to 27 us; 2 \
             stretches had no two pulses: NOT STEADY",
            "the block's words read back as 000061a8 0000c350 00000009, and were written as \
             000061a8 0000c350 00000009",
            "set again 10 times at 2500 counts, as its maker's driver sets it: 318000 times, each \
             49 to 97 us; 9 were 4 us or more from the first of their report",
            "its low count moved 10 times between 2500 and 2600, the count left running: 300000 \
             times, each 49 to 53 us; 100 stretches had no two pulses",
            "left on at 2500 counts: 50.0200 us a pulse, 19992.00 a second; 31800 times, each 49 \
             to 51 us",
            "the pulses go on until the board is reset: press its reset before the meter is \
             unplugged",
        ]
    );
    let seen = Watched {
        reports: 200,
        all: rate(0, 3_180_000, 49, 51, 159_063_600, 0),
        silent: 1,
        odd: 2,
        unsteady: 3,
        rises: 3_200_345,
    };
    assert_eq!(
        seen.lines(),
        [
            "200 reports, one after another, of 100 stretches of 8 ms each",
            "3180000 times between two pulses, 50.0200 us each on average, each 49 to 51 us",
            "reports with a stretch that had no two pulses: 1; with a time 4 us or more from \
             their first: 2; with times more than 3 us apart: 3",
            "from the end of the first report to the end of the last the pin rose 3200345 times, \
             by the meter's chip's own count, watched or not",
        ]
    );
    let _ = (NEVER, with_byte);
}
