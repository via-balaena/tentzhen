//! A part of the brain that stands still on purpose, for the trial of what fails on the brain's
//! side (`docs/machine-dock.md`, "The trial of the brain's side"). No brain that is for use has a
//! part that does: the brain's program takes this only in two roles, which one system's
//! description alone gives (`tentzhen_system::brain_on_a_line_stands`).
//!
//! **Which part** is by how many runs have begun since the brain started: the panel in the first
//! [`TIMES`], the guard in the next, both in those after, and none from then on. Each part counts
//! the runs by itself, from what the guard shows, and is told nothing more.
//!
//! **When** is by the machine's own word: the first turn of that run in which the part finds the
//! slider's carriage [`FAR`] from the middle of its rail, where a slider that has just started is.
//! The part has done that turn whole. From then it does nothing at all for [`FOR`], and then goes on
//! as if nothing had been. The machine knows when it said that word, so it can say how long after
//! it was still driven.
//!
//! For the trial of the chip's watchdog a guard stops for good instead ([`falls`]). And for the
//! trial of a part that sets the chip's pulses, a table part is given what to set them to
//! ([`pulses`]).

use tentzhen_dock::Readings;

use crate::guard::Shown;

/// How many runs in a row each is tried in.
pub const TIMES: u32 = 10;
/// How long a part stands still, in milliseconds: many times as long as anything waits for it.
pub const FOR: u64 = 2_000;
/// Where the slider's carriage is when its controller starts, and how far from there it is to say
/// it is, in micrometres. At the speed the slider's app begins with, that is 0.3 s into a run.
pub const MIDDLE: i32 = 150_000;
pub const FAR: u32 = 16_000;

/// A part that can stand still. The app can say nothing to the machine by itself, so with both of
/// these still the whole brain is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Panel,
    Guard,
}

/// Whether `part` stands still in the run that is number `run` since the brain started, from 0.
pub fn stands(part: Part, run: u32) -> bool {
    match run / TIMES {
        0 => part == Part::Panel,
        1 => part == Part::Guard,
        2 => true,
        _ => false,
    }
}

/// Whether a guard that is to stop for good on purpose stops now, having done its turn: it does
/// once a run is live. That is for the trial of the chip's watchdog, which is to start the chip
/// again when the guard runs no more (`docs/massage-table.md`, "A table with no controllers, step
/// by step"). No brain that is for use has such a guard: the brain's program takes this only in
/// one role, which one system's description alone gives (`tentzhen_system::brain_watched`).
pub fn falls(shown: &Shown) -> bool {
    shown.live.is_some()
}

/// The rates that a table part which holds the chip's pulse block sets it to while a run is on,
/// one after another, in counts of the block's clock to a pulse: the four that were measured
/// from U-Boot's prompt (`docs/massage-table.md`, "Pulses from the brain's own chip").
pub const RATES: [u32; 4] = [50_000, 10_000, 2_500, 1_000];
/// How long each is held, in milliseconds.
pub const HOLDS: u64 = 4_000;

/// What a table part that holds the chip's pulse block is to set it to at `now`: nothing, so
/// that it stands still, while no run is on; and while one is, which began at `since`, each of
/// [`RATES`] for [`HOLDS`], round again after the last. That is for the trial of a part of the
/// brain setting the pulses (`docs/massage-table.md`, "A table with no controllers, step by
/// step"), and is no way to move a motor: no brain that is for use has such a part
/// (`tentzhen_system::brain_pulsed`).
pub fn pulses(run: bool, since: u64, now: u64) -> Option<u32> {
    let held = now.saturating_sub(since) / HOLDS;
    run.then(|| RATES[(held % RATES.len() as u64) as usize])
}

/// Whether what the machine says is the word that a part stands still on.
pub fn far(readings: &Readings) -> bool {
    let carriage = readings.list().first();
    carriage.is_some_and(|at| at.abs_diff(MIDDLE) >= FAR)
}

/// One part's own count of the runs, and until when it stands still.
pub struct Still {
    part: Part,
    /// The press that began the last run it saw, and how many it has seen begin.
    press: Option<u32>,
    runs: u32,
    /// In that run, whether the carriage has been seen near the middle, and whether the part has
    /// stood still.
    near: bool,
    stood: bool,
    until: u64,
}

impl Still {
    pub const fn new(part: Part) -> Self {
        Self {
            part,
            press: None,
            runs: 0,
            near: false,
            stood: false,
            until: 0,
        }
    }

    /// Whether the part goes on at `now`, in milliseconds. While it doesn't, it is to do nothing.
    pub fn goes(&self, now: u64) -> bool {
        now >= self.until
    }

    /// The part has done a turn, at `now`, and this is what the guard shows by the end of it. The
    /// carriage has to have been seen near the middle in this run first: what is shown when a run
    /// begins may be of the one before.
    pub fn found(&mut self, now: u64, shown: &Shown) {
        let Some((_, press)) = shown.live else {
            return;
        };
        if self.press != Some(press) {
            self.press = Some(press);
            self.runs = self.runs.saturating_add(1);
            (self.near, self.stood) = (false, false);
        }
        let Some(readings) = &shown.readings else {
            return;
        };
        if !far(readings) {
            self.near = true;
        } else if self.near && !self.stood && stands(self.part, self.runs - 1) {
            self.stood = true;
            self.until = now.saturating_add(FOR);
        }
    }
}
