//! Cups: both hands take one, and put them on at the same height, one on each side of the spine.
//! They draw slowly and alike, hold for a minute and a half, let go slowly, and go on to the next
//! place. Only when a helper has said yes to them, and never twice at one place.
//!
//! Between two places they lie on the skin with their vents open, and don't pull as they go: by the
//! guard's account the lotion has soaked in by now, and a cup that pulls drags dry skin.

use core::task::{Poll, ready};

use tentzhen_dock::Aim;
use tentzhen_massage_parts::{HANDS, HandWanted, Tool};
use tentzhen_touch::had::{FLAT, FULL, Had};
use tentzhen_touch::keeper::{DRAWN, pull};
use tentzhen_touch::map::{Area, covered};

use crate::both::{self, Refusal, Refused, SIDES};
use crate::finder::{Finder, Ways};
use crate::hand::{self, Goal, REST};
use crate::strokes::{Lane, NEAREST};
use crate::{DOZES, Sees, TURN};

/// How fast it draws and lets go, in pascals each second.
const DRAWS: u32 = 2_000;
const LETS_GO: u32 = 3_000;
/// With no more suction than the first it is off, and with no more than the second it hardly holds,
/// in pascals.
const OFF: i32 = 200;
const HARDLY: i32 = 2_000;
/// How long from when they begin to draw until they let go, in milliseconds. "More here" is until a
/// place has had this much by the guard's account, which has to last until they are off.
const HOLDS: u32 = 90_000;
const MOST: u32 = 108_000;
const ENOUGH: i64 = FULL / 10 * 9;
/// Where so much was done before, there is too little left for a cup.
const WORKED: i64 = FULL / 5 * 3;
/// A cup that has had less than half of what it is to have, or of this if that is less, for so long
/// isn't tight, in pascals and milliseconds.
const TIGHT: i32 = 8_000;
const LEAKS: u32 = 4_000;
/// They don't draw with less than this left of the last sign that the person is awake: it would be
/// for a moment only, in milliseconds.
const BEGINS: u64 = 40_000;
/// From one place to the next at least, so that no patch is under both, in micrometres.
const APART: i32 = 60_000;
/// How fast they go from place to place, in micrometres each second.
const SPEED: u32 = 30_000;

pub struct Cups {
    /// Where the places are. `None` until it has looked for them.
    lane: Option<Lane>,
    finder: Finder,
    /// Whether they go up, and which place it is from the end they began at.
    up: bool,
    place: i32,
    /// How long ago they began to draw here, in milliseconds. At nothing they are on their way.
    ms: u32,
    /// For how long one of them has had too little suction.
    loose: u32,
    lets_go: bool,
    more: bool,
    over: bool,
    refused: Refused,
}

impl Default for Cups {
    fn default() -> Self {
        Self::new()
    }
}

impl Cups {
    pub const fn new() -> Self {
        Self {
            lane: None,
            finder: Finder::new(),
            up: true,
            place: 0,
            ms: 0,
            loose: 0,
            lets_go: false,
            more: false,
            over: false,
            refused: Refused::new(),
        }
    }

    pub fn says(&self) -> &'static str {
        match (self.ms, self.lets_go) {
            (0, _) => "one for each side of the spine",
            (_, false) => "a slow pull, and they hold",
            (_, true) => "they let go slowly",
        }
    }

    /// Lets go first.
    pub fn next(&mut self) {
        (self.over, self.lets_go) = (true, true);
    }

    /// Holds here for as long as a cup may, or at the next place if they are on their way.
    pub fn more(&mut self) {
        self.more = true;
    }

    /// Where both hands are to be now, or `None` once it is over.
    pub fn turn(&mut self, sees: &Sees) -> Option<[HandWanted; HANDS]> {
        match self.refused.turn(sees, self.lane.is_none()) {
            Refusal::Begins => self.looks_again(sees),
            Refusal::Enough => self.goes_on(),
            Refusal::Goes | Refusal::None => {}
        }
        let looks = self.looks(sees);
        if !sees.cups || sees.awake_for <= DOZES {
            self.next();
        }
        let on = [0, 1].iter().all(|&hand| hand::touches(sees, hand));
        // As they stop they may come over where the map has another slope, and roll to that first.
        let flat = [0, 1].iter().all(|&hand| Self::lies_flat(sees, hand));
        if self.ms > 0 && on && flat {
            return Some(self.holds(sees));
        }
        self.ms = 0;
        if self.over {
            return None;
        }
        if looks.is_pending() {
            return Some(both::rest(sees));
        }
        let goals = self.goals(sees)?;
        if !both::are_there(sees, &goals) {
            return Some(both::come(sees, &goals));
        }
        if sees.awake_for >= BEGINS {
            (self.ms, self.loose, self.lets_go) = (TURN, 0, false);
        }
        Some(both::rest(sees))
    }

    /// One turn of drawing, holding or letting go.
    fn holds(&mut self, sees: &Sees) -> [HandWanted; HANDS] {
        self.ms += TURN;
        let to = Self::hard(sees);
        let suction = sees.felt.hands.map(|hand| hand.suction);
        let loose = |suction: i32| suction < to.min(TIGHT) / 2;
        self.loose = if suction.into_iter().any(loose) {
            self.loose + TURN
        } else {
            0
        };
        // Turned down to hardly anything, the place has had its cup.
        let hardly = to <= HARDLY && suction.iter().any(|suction| *suction > HARDLY);
        self.lets_go |= self.loose >= LEAKS
            || hardly
            || self.ms >= HOLDS && !self.more
            || self.has(sees, |had| {
                // Cupped by now, if the guard has let go of them.
                had.cupped || had.cup >= MOST || had.load >= ENOUGH
            });
        if self.lets_go && suction.iter().all(|suction| *suction <= OFF) {
            self.goes_on();
            return both::rest(sees);
        }
        let to = if self.lets_go { 0 } else { to };
        [0, 1].map(|hand| {
            let mut wanted = hand::rests(sees, hand);
            let fastest = if pull(suction[hand]) > sees.most {
                // The wheel is obeyed at once.
                10_000
            } else if to < suction[hand] {
                LETS_GO
            } else {
                DRAWS
            };
            (wanted.vent, wanted.suction) = (false, Aim { to, fastest });
            wanted
        })
    }

    /// Whether it lies as flat as a cup has to.
    fn lies_flat(sees: &Sees, hand: usize) -> bool {
        let felt = &sees.felt.hands[hand];
        let lean = sees.map.lean(felt.along, felt.across).unwrap_or(0);
        lean.abs_diff(felt.roll) <= FLAT.unsigned_abs()
    }

    /// The suction it holds with, in pascals. The wheel says how hard: a cup pulls with two thirds
    /// of what anything may press with.
    fn hard(sees: &Sees) -> i32 {
        (sees.most / 3 * 2 * 1_000 / pull(1_000)).min(DRAWN)
    }

    /// Both at the place that is next, of those that may still have a cup.
    fn goals(&mut self, sees: &Sees) -> Option<[Goal; HANDS]> {
        while self.place < Self::places(&self.lane?) {
            if !self.has(sees, |had| had.cupped || had.load >= WORKED) {
                return self.goals_here(sees);
            }
            self.place += 1;
        }
        None
    }

    fn goals_here(&self, sees: &Sees) -> Option<[Goal; HANDS]> {
        let lane = self.lane?;
        let along = self.along(&lane);
        Some([0, 1].map(|hand| Goal {
            tool: Tool::Cup,
            along,
            across: lane.area(sees.map, SIDES[hand]).across.0,
            press: REST,
            speed: SPEED,
            slow: 0,
        }))
    }

    /// Whether any patch under either of them has had this, where they are to be now.
    fn has(&self, sees: &Sees, this: fn(&Had) -> bool) -> bool {
        let Some(lane) = self.lane else {
            return false;
        };
        let along = self.along(&lane);
        SIDES.iter().any(|side| {
            let place = Area {
                along: (along, along),
                ..lane.area(sees.map, *side)
            };
            covered(&place, Tool::Cup.reach()).any(|(row, column)| this(sees.had.at(row, column)))
        })
    }

    /// How many places there are on a lane, from the one end to the other.
    fn places(lane: &Lane) -> i32 {
        1 + lane.long() / APART
    }

    /// Where the place is that is next.
    fn along(&self, lane: &Lane) -> i32 {
        let last = Self::places(lane) - 1;
        let far = lane.long() / last.max(1) * self.place;
        if self.up {
            lane.along.0 + far
        } else {
            lane.along.1 - far
        }
    }

    /// Looks on for the longest lane there is, if it has none, to go from the end that the hands
    /// are nearer to.
    pub fn looks(&mut self, sees: &Sees) -> Poll<()> {
        if self.lane.is_none() {
            self.finder.turn(sees.map);
            let ways = Ways::from(Tool::Cup, REST, NEAREST);
            self.lane = ready!(self.finder.longest(sees.map, 0, ways));
            if let Some(lane) = self.lane {
                let at = sees.along(0);
                self.up = at - lane.along.0 < lane.along.1 - at;
            }
            self.place = 0;
        }
        Poll::Ready(())
    }

    /// Something was refused: the person may have said "not here", and then the lane is another.
    /// The guard has the cups let go.
    fn looks_again(&mut self, sees: &Sees) {
        self.more = false;
        let bears = |lane: Lane| lane.bears(sees.map, Tool::Cup, REST);
        if !self.lane.is_some_and(bears) {
            (self.lane, self.finder) = (None, Finder::new());
        }
    }

    fn goes_on(&mut self) {
        (self.ms, self.place, self.more) = (0, self.place + 1, false);
    }
}
