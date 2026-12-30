//! The brain's own file for each kind of machine it can move: its name, what it has, how far and
//! how fast the brain lets each thing go, and the apps for it. The machine states limits of its
//! own when it is plugged in, and the stricter of the two holds.
//!
//! All the kinds here are pretend ones ([`crate::pretend`], and `firmware/massage`).

use tentzhen_dock::{Aim, Aims, Does, Thing, Things, Unit};
use tentzhen_massage_parts::{HAND, PARTS, SHARED};
use tentzhen_pages::{Eye, Pen, Put, Take, Words};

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
    /// Which of its things the panel shows, by their places in the list.
    pub shows: &'static [usize],
    /// Whether it touches people, and is held to the rules for that ([`crate::care`]) besides.
    pub touches: bool,
}

/// In a page a kind is its number, since both ends have the same files.
impl Put for Kind {
    fn put<W: Words>(&self, pen: &mut Pen<W>) {
        self.number.put(pen);
    }
}

impl Take for &'static Kind {
    fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
        let number = u16::take(eye)?;
        KINDS.iter().find(|kind| kind.number == number)
    }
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
    shows: &[0, 1, 2],
    touches: false,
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
    shows: &[0, 1, 2],
    touches: false,
};

/// The names of a hand's parts, in the order of [`HAND`].
macro_rules! hand {
    ($hand:literal) => {
        [
            concat!($hand, " along"),
            concat!($hand, " across"),
            concat!($hand, " height"),
            concat!($hand, " nod"),
            concat!($hand, " roll"),
            concat!($hand, " presses"),
            concat!($hand, " twist"),
            concat!($hand, " squeeze"),
            concat!($hand, " shakes"),
            concat!($hand, " heater"),
            concat!($hand, " suction"),
            concat!($hand, " vent"),
            concat!($hand, " tool"),
            concat!($hand, " light"),
            concat!($hand, " off skin"),
            concat!($hand, " tool on"),
            concat!($hand, " suction again"),
            concat!($hand, " is warm"),
            concat!($hand, " skin"),
            concat!($hand, " sideways"),
            concat!($hand, " arm"),
        ]
    };
}

/// The table's own file: every part, as far and as fast as the machine itself has it. What keeps a
/// person safe is not in here but in the rules, which go by who lies there.
const TABLE_LIMITS: [Limit; PARTS] = {
    let hands = [hand!("a"), hand!("b")];
    let shared = [
        "table", "lotion", "pump", "left", "foot 1", "foot 2", "foot 3", "foot 4", "bulb",
    ];
    let mut all = [SLIDER.limits[0]; PARTS];
    let mut at = 0;
    while at < PARTS {
        let (hand, own) = (at / HAND.len(), at % HAND.len());
        let (name, part) = if hand < hands.len() {
            (hands[hand][own], &HAND[own])
        } else {
            (shared[own], &SHARED[own])
        };
        all[at] = Limit {
            name,
            does: part.does,
            unit: part.unit,
            low: part.low,
            high: part.high,
            fastest: part.fastest,
        };
        at += 1;
    }
    all
};

/// A massage table with two hands, `a` and `b` (`docs/massage-table.md`).
pub const TABLE: Kind = Kind {
    number: tentzhen_massage_parts::KIND,
    name: "massage table",
    hold: 100,
    limits: &TABLE_LIMITS,
    apps: &[App::Massage],
    // How hard each hand presses, and how warm what it touches with is.
    shows: &[5, 26, 17, 38],
    touches: true,
};

/// Every kind the brain can move.
pub const KINDS: &[Kind] = &[SLIDER, PLOTTER, TABLE];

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
