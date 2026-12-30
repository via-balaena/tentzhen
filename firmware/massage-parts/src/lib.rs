//! The table's parts: 21 for each of its two hands and 9 they share, 51 in all, of which 31 can be
//! set. Here each is a thing of the dock's ([`things`]), in the order its Hello lists them, and by
//! name: what is asked for ([`Wanted`]) and what is read ([`Felt`]).
//!
//! Places are in micrometres on the table: `along` from its foot, `across` from its middle, and
//! `height` over its top. The limits are the machine's own, and made up.
//!
//! Both ends use it: the pretend table (`firmware/massage`) and the guard's rules for it
//! (`firmware/touch`), and it is all they share.

#![no_std]
#![forbid(unsafe_code)]

use tentzhen_dock::{Aim, Aims, Does, Readings, Thing, Things, Unit};

/// The kind the table says it is.
pub const KIND: u16 = 3;
/// The longest a start or a target may hold, in milliseconds.
pub const LONGEST: u16 = 200;

pub const HANDS: usize = 2;
/// A hand's parts that can be set, and then those that are only read.
pub const SET: usize = 14;
pub const READ: usize = 7;
/// The shared ones.
pub const SHARED_SET: usize = 3;
pub const SHARED_READ: usize = 6;

pub const SETS: usize = HANDS * SET + SHARED_SET;
pub const PARTS: usize = HANDS * (SET + READ) + SHARED_SET + SHARED_READ;

/// What is on a hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// A broad soft pad, as a palm is.
    Broad,
    /// Two soft pads that squeeze together.
    Pads,
    Roller,
    /// A small round tip, as a thumb is.
    Tip,
    Cup,
    /// A broad pad that lotion comes out through.
    Nozzle,
    /// A small pad with a warm towel on it. It is no wider than the roller, so that it fits
    /// wherever that has carried lotion.
    Towel,
}

impl Tool {
    pub const ALL: [Self; 7] = [
        Self::Broad,
        Self::Pads,
        Self::Roller,
        Self::Tip,
        Self::Cup,
        Self::Nozzle,
        Self::Towel,
    ];

    pub fn number(self) -> i32 {
        self as i32
    }

    pub fn of(number: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.number() == number)
    }

    /// How much of it touches when it lies flat, in square millimetres.
    pub const fn area(self) -> u32 {
        match self {
            Self::Broad | Self::Nozzle => 6_000,
            Self::Pads => 3_000,
            Self::Roller => 1_500,
            Self::Tip => 500,
            Self::Cup => 1_590,
            Self::Towel => 2_800,
        }
    }

    /// How far it goes from its middle, in micrometres.
    pub const fn reach(self) -> i32 {
        match self {
            Self::Broad | Self::Nozzle => 44_000,
            Self::Pads => 40_000,
            Self::Roller | Self::Towel => 30_000,
            Self::Tip => 13_000,
            Self::Cup => 27_000,
        }
    }
}

const fn part(does: Does, unit: Unit, low: i32, high: i32, fastest: u32) -> Thing {
    Thing {
        does,
        unit,
        low,
        high,
        fastest,
    }
}

/// A hand's parts, in order: [`HandWanted`]'s fields and then [`HandFelt`]'s own.
pub const HAND: [Thing; SET + READ] = [
    part(Does::Move, Unit::Micrometre, 0, 1_000_000, 400_000),
    part(Does::Move, Unit::Micrometre, -400_000, 400_000, 400_000),
    part(Does::Move, Unit::Micrometre, 0, 500_000, 200_000),
    part(Does::Move, Unit::Millidegree, -45_000, 45_000, 60_000),
    part(Does::Move, Unit::Millidegree, -45_000, 45_000, 60_000),
    part(Does::Move, Unit::Millinewton, 0, 80_000, 60_000),
    part(Does::Move, Unit::Millidegree, -60_000, 60_000, 180_000),
    part(Does::Move, Unit::Millinewton, 0, 30_000, 200_000),
    part(Does::Switch, Unit::Thousandth, 0, 1_000, 0),
    part(Does::Switch, Unit::MilliCelsius, 0, 45_000, 0),
    part(Does::Move, Unit::Pascal, 0, 40_000, 20_000),
    part(Does::Switch, Unit::One, 0, 1, 0),
    part(Does::Switch, Unit::One, 0, 6, 0),
    part(Does::Switch, Unit::One, 0, 1, 0),
    part(Does::Sense, Unit::Micrometre, 0, 500_000, 0),
    part(Does::Sense, Unit::One, 0, 1, 0),
    part(Does::Sense, Unit::Pascal, 0, 60_000, 0),
    part(Does::Sense, Unit::MilliCelsius, 0, 80_000, 0),
    part(Does::Sense, Unit::MilliCelsius, 0, 60_000, 0),
    part(Does::Sense, Unit::Millinewton, 0, 100_000, 0),
    part(Does::Sense, Unit::One, 0, 1, 0),
];

/// The shared ones: the table's warmth, the lotion's, and the pump in microlitres each second; the
/// lotion left in microlitres, the weight on each of the table's feet, and the bulb's pressure.
pub const SHARED: [Thing; SHARED_SET + SHARED_READ] = [
    part(Does::Switch, Unit::MilliCelsius, 0, 40_000, 0),
    part(Does::Switch, Unit::MilliCelsius, 0, 42_000, 0),
    part(Does::Switch, Unit::One, 0, 2_000, 0),
    part(Does::Sense, Unit::One, 0, 200_000, 0),
    part(Does::Sense, Unit::Millinewton, 0, 2_000_000, 0),
    part(Does::Sense, Unit::Millinewton, 0, 2_000_000, 0),
    part(Does::Sense, Unit::Millinewton, 0, 2_000_000, 0),
    part(Does::Sense, Unit::Millinewton, 0, 2_000_000, 0),
    part(Does::Sense, Unit::Pascal, 0, 60_000, 0),
];

/// Every part, as the table's Hello lists them: one hand's, the other's, and the shared ones.
pub fn things() -> Things {
    let mut all = [SHARED[0]; PARTS];
    let parts = HAND.iter().chain(&HAND).chain(&SHARED);
    for (place, part) in all.iter_mut().zip(parts) {
        *place = *part;
    }
    Things::of(&all).expect("51 are fewer than the most")
}

/// What a hand is asked for. What moves has a speed, and what is switched has a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandWanted {
    pub along: Aim,
    pub across: Aim,
    /// The lowest it is to go. On its way down it stops where it presses as hard as [`press`]
    /// says.
    ///
    /// [`press`]: Self::press
    pub height: Aim,
    /// Its tilt, head to foot, and side to side.
    pub nod: Aim,
    pub roll: Aim,
    pub press: Aim,
    pub twist: Aim,
    pub squeeze: Aim,
    pub vibration: i32,
    pub warmth: i32,
    pub suction: Aim,
    /// Whether the cup's vent is open.
    pub vent: bool,
    pub tool: Tool,
    pub light: bool,
}

/// What the whole table is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub hands: [HandWanted; HANDS],
    /// The table's warmth and the lotion's.
    pub table: i32,
    pub lotion: i32,
    /// Microlitres each second.
    pub pump: i32,
}

/// A level, for what is switched.
const fn level(to: i32) -> Aim {
    Aim { to, fastest: 0 }
}

impl HandWanted {
    /// Up and to its side, with everything off.
    pub fn away(hand: usize) -> Self {
        let slack = |fastest| Aim { to: 0, fastest };
        Self {
            along: Aim {
                to: PARKED[hand].0,
                fastest: 200_000,
            },
            across: Aim {
                to: PARKED[hand].1,
                fastest: 200_000,
            },
            height: Aim {
                to: PARKED[hand].2,
                fastest: 100_000,
            },
            nod: slack(30_000),
            roll: slack(30_000),
            press: slack(60_000),
            twist: slack(60_000),
            squeeze: slack(200_000),
            vibration: 0,
            warmth: 0,
            suction: slack(20_000),
            vent: true,
            tool: Tool::Broad,
            light: false,
        }
    }

    fn aims(&self) -> [Aim; SET] {
        [
            self.along,
            self.across,
            self.height,
            self.nod,
            self.roll,
            self.press,
            self.twist,
            self.squeeze,
            level(self.vibration),
            level(self.warmth),
            self.suction,
            level(self.vent.into()),
            level(self.tool.number()),
            level(self.light.into()),
        ]
    }

    fn of(aims: &[Aim; SET]) -> Option<Self> {
        let [
            along,
            across,
            height,
            nod,
            roll,
            press,
            twist,
            squeeze,
            vibration,
            warmth,
            suction,
            vent,
            tool,
            light,
        ] = *aims;
        Some(Self {
            along,
            across,
            height,
            nod,
            roll,
            press,
            twist,
            squeeze,
            vibration: vibration.to,
            warmth: warmth.to,
            suction,
            vent: vent.to != 0,
            tool: Tool::of(tool.to)?,
            light: light.to != 0,
        })
    }
}

/// Where the table's four feet are, along and across, in the order it reads them.
pub const FEET: [(i32, i32); 4] = [
    (-800_000, -300_000),
    (-800_000, 300_000),
    (1_000_000, -300_000),
    (1_000_000, 300_000),
];

/// Where each hand rests at its side, out of the way: along, across and up.
pub const PARKED: [(i32, i32, i32); HANDS] =
    [(500_000, -380_000, 400_000), (500_000, 380_000, 400_000)];

impl Wanted {
    /// Both hands away, and everything off.
    pub fn away() -> Self {
        Self {
            hands: [HandWanted::away(0), HandWanted::away(1)],
            table: 0,
            lotion: 0,
            pump: 0,
        }
    }

    pub fn aims(&self) -> Aims {
        let mut all = [level(0); SETS];
        let shared = [level(self.table), level(self.lotion), level(self.pump)];
        let [one, other] = self.hands.map(|hand| hand.aims());
        for (place, aim) in all
            .iter_mut()
            .zip(one.into_iter().chain(other).chain(shared))
        {
            *place = aim;
        }
        Aims::of(&all).expect("31 are fewer than the most")
    }

    /// What the aims ask for. `None` when there are more or fewer than the table has parts to set,
    /// or a tool there is none of.
    pub fn of(aims: &Aims) -> Option<Self> {
        let all: &[Aim; SETS] = aims.list().try_into().ok()?;
        let (one, rest) = all.split_first_chunk::<SET>()?;
        let (other, shared) = rest.split_first_chunk::<SET>()?;
        let [table, lotion, pump] = shared else {
            return None;
        };
        Some(Self {
            hands: [HandWanted::of(one)?, HandWanted::of(other)?],
            table: table.to,
            lotion: lotion.to,
            pump: pump.to,
        })
    }
}

/// What a hand reads: where or how much each part is that can be set, and what is only sensed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandFelt {
    pub along: i32,
    pub across: i32,
    pub height: i32,
    pub nod: i32,
    pub roll: i32,
    pub press: i32,
    pub twist: i32,
    pub squeeze: i32,
    pub vibration: i32,
    /// The heater's temperature.
    pub warmth: i32,
    pub suction: i32,
    pub vent: i32,
    pub tool: i32,
    pub light: i32,
    /// How far the skin is under it.
    pub distance: i32,
    /// Whether its tool is on fast.
    pub locked: i32,
    /// The second gauge of the suction.
    pub suction_again: i32,
    /// The warmth of what touches the skin, and of the skin beside it.
    pub face: i32,
    pub skin: i32,
    pub sideways: i32,
    /// Whether anything touches it but its tool's face.
    pub arm: i32,
}

/// What the whole table reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Felt {
    pub hands: [HandFelt; HANDS],
    pub table: i32,
    pub lotion: i32,
    pub pump: i32,
    pub lotion_left: i32,
    pub feet: [i32; 4],
    pub bulb: i32,
}

impl HandFelt {
    fn all(&self) -> [i32; SET + READ] {
        [
            self.along,
            self.across,
            self.height,
            self.nod,
            self.roll,
            self.press,
            self.twist,
            self.squeeze,
            self.vibration,
            self.warmth,
            self.suction,
            self.vent,
            self.tool,
            self.light,
            self.distance,
            self.locked,
            self.suction_again,
            self.face,
            self.skin,
            self.sideways,
            self.arm,
        ]
    }

    fn of(all: &[i32; SET + READ]) -> Self {
        let [
            along,
            across,
            height,
            nod,
            roll,
            press,
            twist,
            squeeze,
            vibration,
            warmth,
            suction,
            vent,
            tool,
            light,
            distance,
            locked,
            suction_again,
            face,
            skin,
            sideways,
            arm,
        ] = *all;
        Self {
            along,
            across,
            height,
            nod,
            roll,
            press,
            twist,
            squeeze,
            vibration,
            warmth,
            suction,
            vent,
            tool,
            light,
            distance,
            locked,
            suction_again,
            face,
            skin,
            sideways,
            arm,
        }
    }
}

impl Felt {
    /// Every reading, in the order of [`things`].
    pub fn all(&self) -> [i32; PARTS] {
        let mut all = [0; PARTS];
        let [a, b, c, d] = self.feet;
        let shared = [
            self.table,
            self.lotion,
            self.pump,
            self.lotion_left,
            a,
            b,
            c,
            d,
            self.bulb,
        ];
        let [one, other] = self.hands.map(|hand| hand.all());
        for (place, reading) in all
            .iter_mut()
            .zip(one.into_iter().chain(other).chain(shared))
        {
            *place = reading;
        }
        all
    }

    pub fn of_all(all: &[i32; PARTS]) -> Self {
        const EACH: usize = SET + READ;
        let hand = |at: usize| {
            let mut own = [0; EACH];
            for (place, reading) in own.iter_mut().zip(all.iter().skip(at * EACH)) {
                *place = *reading;
            }
            HandFelt::of(&own)
        };
        let shared = |at: usize| all[HANDS * EACH + at];
        Self {
            hands: [hand(0), hand(1)],
            table: shared(0),
            lotion: shared(1),
            pump: shared(2),
            lotion_left: shared(3),
            feet: [shared(4), shared(5), shared(6), shared(7)],
            bulb: shared(8),
        }
    }

    pub fn readings(&self) -> Readings {
        Readings::of(&self.all()).expect("51 are fewer than the most")
    }

    /// What a Status's readings are. `None` when there are more or fewer than the table has parts.
    pub fn of(readings: &Readings) -> Option<Self> {
        Some(Self::of_all(readings.list().try_into().ok()?))
    }
}
