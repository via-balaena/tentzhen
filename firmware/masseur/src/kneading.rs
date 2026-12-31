//! Kneading: two soft pads squeeze together, lift a little with the skin between them, turn a
//! little, come down again and let go, and then go half a width on. One hand does it along its
//! side, near the spine and then further out, while the open pads of the other rest level with it,
//! and then the other way round. Both have the same tool, so neither has to leave to change it.

use core::task::{Poll, ready};

use tentzhen_dock::Aim;
use tentzhen_massage_parts::{HANDS, HandFelt, HandWanted, Tool};
use tentzhen_touch::had::FULL;
use tentzhen_touch::map::{Area, covered};

use crate::both::{self, Refusal, Refused, SIDES};
use crate::finder::{Finder, Ways};
use crate::hand::{self, Goal, LANDS, REST};
use crate::strokes::Lane;
use crate::{DOZES, Sees, TURN};

/// How hard the open pads sink in before they close, in thousandths of a newton, and how fast they
/// go from place to place, in micrometres each second.
const SINKS: i32 = 10_000;
const SPEED: u32 = 40_000;
/// The hardest they squeeze, and how fast it grows, in thousandths of a newton. The wheel says how
/// hard: a quarter of what anything may press with, and half of that for someone who may be asleep.
const HARDEST: i32 = 12_000;
const CLOSES: u32 = 10_000;
/// With less than this they don't lift: they would lose the skin, in thousandths of a newton.
const HOLDS: i32 = 3_000;
/// How far they lift, and the furthest over the skin as it is on the map, in micrometres, and how
/// fast. A breath comes on top of the map's.
const LIFTS: i32 = 5_000;
const HIGHEST: i32 = 9_000;
const SLOWLY: u32 = 15_000;
/// The longest they hold and wait for a breath to go out, when there is too little room for that at
/// the top of it, in milliseconds.
const BREATH: u32 = 3_000;
/// How far they turn, one way at one place and the other way at the next, in thousandths of a
/// degree, and how fast.
const TURNS: i32 = 15_000;
const TURNING: u32 = 20_000;
/// When they begin to close, lift, come down and open, and when the squeeze is over, in
/// milliseconds from when they are at a place.
const CLOSE: u32 = 800;
const LIFT: u32 = 2_100;
const LOWER: u32 = 3_100;
const OPEN: u32 = 4_000;
const OVER: u32 = 5_000;
/// Half a pad's width, from one place to the next, and at least so far from one line to the other,
/// in micrometres.
const APART: i32 = 40_000;
/// The lines on a side, and how often they go along each.
const LINES: usize = 2;
const WAYS: usize = 2;
const EACH: usize = LINES * WAYS;
/// Where so much was done before, the guard lets nothing squeeze any more, or would before long.
const ENOUGH: i64 = FULL / 20 * 19;
/// How many squeezes "more here" is.
const MORE: u32 = 2;

pub struct Kneading {
    /// Near the spine and further out. `None` until it has looked for them.
    lines: Option<[Option<Lane>; LINES]>,
    /// Whether they are to be looked for anew.
    changed: bool,
    finder: Finder,
    /// Which way of them all, first for one hand and then for the other.
    way: usize,
    up: bool,
    place: u32,
    /// How far this squeeze is, in milliseconds. At nothing they are on their way to a place.
    ms: u32,
    /// How long it has waited for a breath in it.
    waited: u32,
    /// Squeezes that the person asked for here.
    more: u32,
    over: bool,
    refused: Refused,
}

/// Whether they have let go and are straight again.
fn is_open(felt: &HandFelt) -> bool {
    felt.squeeze < 500 && felt.twist.abs() < 1_000
}

impl Default for Kneading {
    fn default() -> Self {
        Self::new()
    }
}

impl Kneading {
    pub const fn new() -> Self {
        Self {
            lines: None,
            changed: false,
            finder: Finder::new(),
            way: 0,
            up: true,
            place: 0,
            ms: 0,
            waited: 0,
            more: 0,
            over: false,
            refused: Refused::new(),
        }
    }

    pub fn says(&self) -> &'static str {
        if self.way < EACH {
            "squeeze, lift, let go: one side"
        } else {
            "squeeze, lift, let go: other side"
        }
    }

    /// Lets go of them first, if it has hold of them.
    pub fn next(&mut self) {
        self.over = true;
        if self.ms > 0 {
            self.ms = self.ms.max(LOWER);
        }
    }

    /// Stays at this place for a few squeezes more.
    pub fn more(&mut self) {
        self.more = MORE;
    }

    /// Begins this squeeze anew, as after a rest, when the pads have opened.
    pub fn again(&mut self) {
        self.ms = 0;
    }

    /// Where both hands are to be now, or `None` once it is over.
    pub fn turn(&mut self, sees: &Sees) -> Option<[HandWanted; HANDS]> {
        match self
            .refused
            .turn(sees, self.lines.is_none() || self.changed)
        {
            Refusal::Begins => self.begins_again(sees),
            Refusal::Enough => self.goes_to((self.way / EACH + 1) * EACH, sees),
            Refusal::Goes | Refusal::None => {}
        }
        if !self.over && self.looks(sees).is_pending() {
            return Some(both::rest(sees));
        }
        if self.over && self.ms == 0 {
            return None;
        }
        while self.ms == 0 && self.has_enough(sees) {
            self.goes_on(sees);
            if self.over {
                return None;
            }
        }
        let on = self.way / EACH;
        let lane = self.lane()?;
        let goals = [0, 1].map(|hand| Goal {
            tool: Tool::Pads,
            along: lane.place(APART, self.place, self.up),
            across: sees.map.lines().middle + SIDES[hand] * lane.out,
            press: REST,
            speed: SPEED,
            slow: 0,
        });
        let felt = &sees.felt.hands[on];
        if self.ms == 0 {
            if !is_open(felt) {
                // They open before they go anywhere.
                return Some(both::rest(sees));
            }
            if !both::are_there(sees, &goals) {
                return Some(both::come(sees, &goals));
            }
        }
        if self.ms < CLOSE {
            self.waited = 0;
        }
        let most = sees.map.height(felt.along, felt.across).unwrap_or(0) + HIGHEST;
        let full = felt.height + LIFTS > most;
        if self.ms + TURN >= LIFT && self.ms < LIFT && full && self.waited < BREATH {
            self.waited += TURN;
        } else {
            self.ms += TURN;
        }
        let mut hands = [0, 1].map(|hand| hand::rests(sees, hand));
        hands[on] = self.kneads(sees, on, &goals[on]);
        if self.ms >= OVER {
            self.ms = 0;
            if self.more > 0 {
                self.more -= 1;
            } else {
                self.goes_on(sees);
            }
        }
        Some(hands)
    }

    /// One turn of a squeeze.
    fn kneads(&self, sees: &Sees, on: usize, goal: &Goal) -> HandWanted {
        let felt = &sees.felt.hands[on];
        let quarter = (sees.most / 4).min(HARDEST);
        let hard = if sees.awake_for <= DOZES {
            quarter / 2
        } else {
            quarter
        };
        let closes = (CLOSE..OPEN).contains(&self.ms);
        let press = match self.ms {
            ..CLOSE => SINKS,
            // As it lands: with more, its going is felt as a jerk where the skin is firm.
            CLOSE..OPEN => LANDS,
            _ => REST,
        };
        let mut wanted = hand::glides(sees, on, &Goal { press, ..*goal });
        wanted.squeeze = Aim {
            to: if closes { hard } else { 0 },
            // The wheel is obeyed at once.
            fastest: if felt.squeeze > sees.most {
                20_000
            } else {
                CLOSES
            },
        };
        let lifts = (LIFT..LOWER).contains(&self.ms);
        if lifts {
            let way = if self.place.is_multiple_of(2) { 1 } else { -1 };
            wanted.twist.to = way * SIDES[on] * TURNS;
        }
        wanted.twist.fastest = TURNING;
        if lifts && hard >= HOLDS && felt.squeeze >= HOLDS {
            // Over the skin as it is now, so that it goes with the breath.
            let skin = felt.height - felt.distance;
            let map = sees.map.height(felt.along, felt.across).unwrap_or(0);
            wanted.height = Aim {
                to: (skin + LIFTS).min(map + HIGHEST),
                fastest: SLOWLY,
            };
        }
        if !hand::touches(sees, on) {
            // In the air they close no further.
            wanted.squeeze.to = wanted.squeeze.to.min(felt.squeeze);
        }
        wanted
    }

    /// Whether the place that is next has had so much that it isn't to be squeezed.
    fn has_enough(&self, sees: &Sees) -> bool {
        self.lane().is_some_and(|lane| {
            let along = lane.place(APART, self.place, self.up);
            let across = sees.map.lines().middle + SIDES[self.way / EACH] * lane.out;
            let place = Area {
                along: (along, along),
                across: (across, across),
            };
            covered(&place, Tool::Pads.reach())
                .any(|(row, column)| sees.had.at(row, column).load > ENOUGH)
        })
    }

    fn lane(&self) -> Option<Lane> {
        self.lines?[self.way % EACH / WAYS]
    }

    /// This squeeze anew, and the lines too if one of them is no more.
    fn begins_again(&mut self, sees: &Sees) {
        self.ms = 0;
        let bears = |lane: &Lane| lane.bears(sees.map, Tool::Pads, SINKS);
        if !self.lines.iter().flatten().flatten().all(bears) {
            (self.changed, self.finder) = (true, Finder::new());
        }
    }

    /// Looks on for the lines, if it has none or they are others now.
    pub fn looks(&mut self, sees: &Sees) -> Poll<()> {
        if self.lines.is_none() || self.changed {
            let map = sees.map;
            let ways = |from| Ways::from(Tool::Pads, SINKS, from);
            self.finder.turn(map);
            let near = ready!(self.finder.longest(map, 0, ways(APART)));
            let far = match near {
                Some(near) => ready!(self.finder.longest(map, 1, ways(near.out + APART))),
                None => None,
            };
            // A shorter one would be squeezed twice at nearly one place.
            let far = far.filter(|far| far.long() >= APART);
            let first = self.lines.replace([near, far]).is_none();
            self.changed = false;
            if first || self.lane().is_none() {
                self.goes_to(self.way, sees);
            }
        }
        Poll::Ready(())
    }

    /// On to the next place, and from the last one back or to the next line.
    fn goes_on(&mut self, sees: &Sees) {
        let places = self.lane().map_or(0, |lane| lane.places(APART));
        self.place += 1;
        if self.place >= places {
            self.goes_to(self.way + 1, sees);
        }
    }

    /// To this way, or the first after it that there is, from the end that the hands are nearer to.
    fn goes_to(&mut self, way: usize, sees: &Sees) {
        let was = self.lane();
        self.way = way;
        while self.way < HANDS * EACH && self.lane().is_none() {
            self.way += 1;
        }
        self.over |= self.way >= HANDS * EACH;
        self.way = self.way.min(HANDS * EACH - 1);
        if let Some(lane) = self.lane() {
            let at = sees.along(0);
            self.up = at - lane.along.0 < lane.along.1 - at;
            // Back along the same line, it has just been at the first place.
            self.place = u32::from(!way.is_multiple_of(WAYS) && was == Some(lane));
        }
    }
}
