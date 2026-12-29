//! Warmth: both pads grow warmer and lie on one place after another, down the back and up again.
//! And how warm all else is kept, which goes on beside the other apps.

use tentzhen_massage_parts::{HANDS, HandWanted, Tool};

use crate::both::{self, Refusal, Refused, SIDES};
use crate::hand::Goal;
use crate::strokes::Lane;
use crate::{DOZES, Sees, TURN};

/// How warm the table and the lotion are kept, in thousandths of a degree, and a tool that isn't
/// there to warm anyone.
pub const TABLE: i32 = 36_000;
pub const LOTION: i32 = 36_000;
pub const TOOL: i32 = 37_000;

/// How warm the pads get, and how warm for someone who may be asleep.
const WARMEST: i32 = 41_000;
const ASLEEP: i32 = 37_500;
/// How much warmer they are asked to be each turn: a degree in twelve seconds.
const GROWS: i32 = 1;
/// How hard they lie there, in thousandths of a newton, and how fast they go on, in micrometres
/// each second.
const LIES: i32 = 8_000;
const SPEED: u32 = 30_000;
/// The furthest from one place to the next, so that nothing between is left out, in micrometres.
const APART: i32 = 60_000;
/// How long they lie in all, and the longest at one place each time, in milliseconds.
const ALL: u32 = 240_000;
const LONGEST: u32 = 40_000;
/// Once each way.
const WAYS: u32 = 2;

pub struct Warmth {
    /// Where the places are. `None` until it has looked for them.
    lane: Option<Lane>,
    /// Whether they go up, which place it is from the end they began at, and how many ways they
    /// have gone.
    up: bool,
    place: u32,
    ways: u32,
    /// How warm the pads are asked to be.
    warm: i32,
    /// How long they have lain at this place, in milliseconds.
    lain: u32,
    refused: Refused,
}

impl Default for Warmth {
    fn default() -> Self {
        Self::new()
    }
}

impl Warmth {
    pub const fn new() -> Self {
        Self {
            lane: None,
            up: false,
            place: 0,
            ways: 0,
            warm: TOOL,
            lain: 0,
            refused: Refused::new(),
        }
    }

    pub fn says(&self) -> &'static str {
        if self.ways == 0 {
            "warmer, one place after another"
        } else {
            "warm, and back again"
        }
    }

    pub fn next(&mut self) {
        self.ways = WAYS;
    }

    /// Stays at this place for as long again.
    pub fn more(&mut self) {
        self.lain = 0;
    }

    /// Grows warm anew, as after a rest.
    pub fn again(&mut self) {
        self.warm = TOOL;
    }

    /// Where both hands are to be now, or `None` once it is over.
    pub fn turn(&mut self, sees: &Sees) -> Option<[HandWanted; HANDS]> {
        match self.refused.turn(sees) {
            Refusal::Begins => self.looks_again(sees),
            Refusal::Enough => self.goes_on(),
            Refusal::Goes | Refusal::None => {}
        }
        if self.ways >= WAYS {
            return None;
        }
        if self.lane.is_none() {
            self.finds(sees);
        }
        // Nobody lies there without a place for a pad.
        let lane = self.lane?;
        let goals = [0, 1].map(|hand| Goal {
            tool: Tool::Broad,
            along: self.along(&lane),
            across: sees.map.lines().middle + SIDES[hand] * lane.out,
            press: LIES,
            speed: SPEED,
            slow: 0,
        });
        if both::are_there(sees, &goals) {
            self.lain += TURN;
            if self.lain >= Self::each(&lane) {
                self.goes_on();
            }
        }
        let most = if sees.awake_for <= DOZES {
            ASLEEP
        } else {
            WARMEST
        };
        self.warm = (self.warm + GROWS).min(most);
        let mut wanted = both::come(sees, &goals);
        for hand in &mut wanted {
            hand.warmth = self.warm;
        }
        Some(wanted)
    }

    /// The places from one end to the other.
    fn places(lane: &Lane) -> u32 {
        1 + lane.long().unsigned_abs().div_ceil(APART.unsigned_abs())
    }

    /// How long they lie at each, each time: at the far end once, and at the others twice.
    fn each(lane: &Lane) -> u32 {
        (ALL / (WAYS * Self::places(lane) - 1)).min(LONGEST)
    }

    fn along(&self, lane: &Lane) -> i32 {
        let last = Self::places(lane) as i32 - 1;
        let far = lane.long() / last.max(1) * self.place as i32;
        if self.up {
            lane.along.0 + far
        } else {
            lane.along.1 - far
        }
    }

    /// The longest way there is, from the end that the hands are nearer to.
    fn finds(&mut self, sees: &Sees) {
        self.lane = Lane::longest(sees.map, Tool::Broad, LIES);
        if let Some(lane) = self.lane {
            let at = sees.along(0);
            self.up = at - lane.along.0 < lane.along.1 - at;
        }
        (self.place, self.lain) = (0, 0);
    }

    fn looks_again(&mut self, sees: &Sees) {
        if self.lane != Lane::longest(sees.map, Tool::Broad, LIES) {
            self.finds(sees);
        }
    }

    /// On to the next place, and from the last one back the way they came.
    fn goes_on(&mut self) {
        let places = self.lane.map_or(1, |lane| Self::places(&lane));
        self.lain = 0;
        self.place += 1;
        if self.place >= places {
            (self.up, self.ways) = (!self.up, self.ways + 1);
            // They have just lain at the first of these.
            self.place = 1;
        }
    }
}
