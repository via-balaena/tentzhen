//! The brain's own file for each kind of machine it can move: its name, what it has, how far and
//! how fast the brain lets each thing go, and the apps for it. The machine states limits of its
//! own when it is plugged in, and the stricter of the two holds.
//!
//! Both kinds here are pretend ones ([`crate::pretend`]).

use tentzhen_dock::{Aim, Aims, Does, Thing, Things, Unit};

use crate::apps::App;

/// One thing of a kind's, as the brain lets it be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit {
    pub name: &'static str,
    pub does: Does,
    pub unit: Unit,
    pub low: i32,
    pub high: i32,
    /// In its unit each second. For what is switched or sensed, 0.
    pub fastest: u32,
}

/// One kind of machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    pub number: u16,
    pub name: &'static str,
    /// How long a start or a target holds, in milliseconds: what the machine goes on for when the
    /// brain falls silent.
    pub hold: u16,
    /// Its things, in the order its Hello lists them.
    pub limits: &'static [Limit],
    /// The apps for it. The checkup is for every machine and is not listed.
    pub apps: &'static [App],
}

/// A carriage on a rail with a pump on it.
pub const SLIDER: Kind = Kind {
    number: 1,
    name: "slider with a pump",
    hold: 100,
    limits: &[
        Limit {
            name: "carriage",
            does: Does::Move,
            unit: Unit::Micrometre,
            low: 10_000,
            high: 290_000,
            fastest: 120_000,
        },
        Limit {
            name: "pump",
            does: Does::Switch,
            unit: Unit::Thousandth,
            low: 0,
            high: 800,
            fastest: 0,
        },
        Limit {
            name: "pressure",
            does: Does::Sense,
            unit: Unit::Pascal,
            low: 0,
            high: 60_000,
            fastest: 0,
        },
    ],
    apps: &[App::BackAndForth],
};

/// Two axes over a sheet of paper, and a pen that is lifted by a third.
pub const PLOTTER: Kind = Kind {
    number: 2,
    name: "pen plotter",
    hold: 100,
    limits: &[
        Limit {
            name: "across",
            does: Does::Move,
            unit: Unit::Micrometre,
            low: 0,
            high: 200_000,
            fastest: 80_000,
        },
        Limit {
            name: "up",
            does: Does::Move,
            unit: Unit::Micrometre,
            low: 0,
            high: 200_000,
            fastest: 80_000,
        },
        Limit {
            name: "pen",
            does: Does::Move,
            unit: Unit::Micrometre,
            low: 0,
            high: 5_000,
            fastest: 40_000,
        },
    ],
    apps: &[App::Draw],
};

/// Every kind the brain can move.
pub const KINDS: &[Kind] = &[SLIDER, PLOTTER];

/// Whether one thing may be sent to one place, by the brain's limits and by the machine's. A
/// path's points can each be asked this, one after another.
pub fn place_allowed(ours: &Limit, theirs: &Thing, aim: &Aim) -> bool {
    ours.low <= aim.to
        && aim.to <= ours.high
        && aim.fastest <= ours.fastest
        && theirs.low <= aim.to
        && aim.to <= theirs.high
        && aim.fastest <= theirs.fastest
}

impl Kind {
    /// Whether a machine that says it is of this kind has the things this file says it has.
    pub fn fits(&self, things: &Things) -> bool {
        let things = things.list();
        things.len() == self.limits.len()
            && self
                .limits
                .iter()
                .zip(things)
                .all(|(ours, theirs)| (ours.does, ours.unit) == (theirs.does, theirs.unit))
    }

    /// Whether `aims` has one aim for each thing that can be moved or switched, and each is
    /// allowed ([`place_allowed`]).
    pub fn allows(&self, things: &Things, aims: &Aims) -> bool {
        let mut aims = aims.list().iter();
        let each = self
            .limits
            .iter()
            .zip(things.list())
            .filter(|(ours, _)| ours.does != Does::Sense)
            .all(|(ours, theirs)| {
                aims.next()
                    .is_some_and(|aim| place_allowed(ours, theirs, aim))
            });
        self.fits(things) && each && aims.next().is_none()
    }

    /// What an app is told its limits are: for each thing the stricter of the two.
    pub fn both(&self, things: &Things) -> Option<Things> {
        if !self.fits(things) {
            return None;
        }
        let mut both = [Thing {
            does: Does::Sense,
            unit: Unit::One,
            low: 0,
            high: 0,
            fastest: 0,
        }; tentzhen_dock::THINGS];
        for ((out, ours), theirs) in both.iter_mut().zip(self.limits).zip(things.list()) {
            *out = Thing {
                low: ours.low.max(theirs.low),
                high: ours.high.min(theirs.high),
                fastest: ours.fastest.min(theirs.fastest),
                ..*theirs
            };
        }
        Things::of(both.get(..self.limits.len())?)
    }
}
