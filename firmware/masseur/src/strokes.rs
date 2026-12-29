//! Long strokes: both hands together, up one side of the spine and down again, from light to firm
//! and back to light. Contact is never lost by surprise: while one hand changes its tool the other
//! rests on them.

use tentzhen_massage_parts::{HANDS, HandWanted, Tool};
use tentzhen_touch::had::{Had, pressure};
use tentzhen_touch::keeper::AHEAD;
use tentzhen_touch::map::{Area, Map, covered};

use crate::hand::{self, Goal, REST};
use crate::{Sees, TURN};

/// How long a part goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Until {
    /// Every patch that is to have more than light strokes has had enough of light ones, or every
    /// one that is to have firm ones enough of moderate.
    Light,
    Moderate,
    /// So many strokes one way.
    Strokes(u32),
}

/// Which lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum On {
    Broad,
    Light,
    Moderate,
    Firm,
}

/// One part of it.
struct Part {
    name: &'static str,
    tool: Tool,
    on: On,
    /// In thousandths of a newton, and in micrometres each second.
    press: i32,
    speed: u32,
    until: Until,
}

/// A broad pad has no room for a hard stroke on most people, and a roller has, so the roller does
/// the firm ones. What it is to press hard has light strokes first, as the guard's rules have it.
const PARTS: [Part; 7] = [
    Part {
        name: "slow and light",
        tool: Tool::Broad,
        on: On::Broad,
        press: 8_000,
        speed: 60_000,
        until: Until::Light,
    },
    Part {
        name: "light",
        tool: Tool::Roller,
        on: On::Light,
        press: 8_000,
        speed: 80_000,
        until: Until::Light,
    },
    Part {
        name: "moderate",
        tool: Tool::Roller,
        on: On::Moderate,
        press: 25_000,
        speed: 80_000,
        until: Until::Moderate,
    },
    Part {
        name: "firm",
        tool: Tool::Roller,
        on: On::Firm,
        press: FIRM,
        speed: 60_000,
        until: Until::Strokes(12),
    },
    Part {
        name: "moderate again",
        tool: Tool::Roller,
        on: On::Moderate,
        press: 25_000,
        speed: 80_000,
        until: Until::Strokes(6),
    },
    Part {
        name: "light again",
        tool: Tool::Roller,
        on: On::Light,
        press: 8_000,
        speed: 80_000,
        until: Until::Strokes(4),
    },
    Part {
        name: "slow and light, to end with",
        tool: Tool::Broad,
        on: On::Broad,
        press: 8_000,
        speed: 50_000,
        until: Until::Strokes(8),
    },
];

/// A firm press goes from this to [`HARDEST`], as hard as the wheel says and the lane bears.
const FIRM: i32 = 40_000;
const HARDEST: i32 = 60_000;
/// No firm stroke goes on with less than this left of the last sign that they are awake, in
/// milliseconds.
const DOZES: u64 = 10_000;
/// How far apart the places are that a lane is judged at.
const STEP: i32 = 10_000;
/// How far ahead of a hand the guard looks at the fastest stroke here, in micrometres.
const AT_ONCE: i32 = 80_000 / 1_000 * AHEAD;
/// A lane shorter than this has no strokes, in micrometres.
const LEAST: i32 = 40_000;
/// How many short strokes "more here" is.
const MORE: u32 = 6;
/// More strokes than this in one part, and it goes on to the next whatever else.
const MOST: u32 = 80;
/// How long what it asks may be refused before it goes on to the next part, and how long it rests
/// after the first touch and before the last, in milliseconds.
const REFUSED: u32 = 1_500;
const SETTLES: u32 = 3_000;

/// Where the strokes go, on both sides alike: from and to, along, and how far out from the spine.
/// All as the map was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    pub along: (i32, i32),
    pub out: i32,
}

impl Lane {
    fn area(&self, map: &Map, side: i32) -> Area {
        let across = map.lines().middle + side * self.out;
        Area {
            along: self.along,
            across: (across, across),
        }
    }

    fn long(&self) -> i32 {
        self.along.1 - self.along.0
    }

    /// Whether a tool may press this hard all along it, on both sides. The guard judges the short
    /// way ahead of a hand, so this goes by short steps too.
    fn bears(&self, map: &Map, tool: Tool, press: i32) -> bool {
        let moved = map.moved();
        let bears = |side: i32, from: i32| {
            let across = self.area(map, side).across.0 + moved.1;
            let to = (from + STEP + AT_ONCE).min(self.along.1);
            let now = Area {
                along: (from + moved.0, to + moved.0),
                across: (across, across),
            };
            let most = map.most(&now, tool.reach());
            most.is_some_and(|most| {
                most.force >= press && most.pressure >= pressure(press, tool.area())
            })
        };
        let last = (self.along.1 - 1).max(self.along.0);
        let mut steps = (self.along.0..=last).step_by(STEP.unsigned_abs() as usize);
        steps.all(|from| SIDES.iter().all(|side| bears(*side, from)))
    }

    /// The hardest a tool may press all along it, from a press that it may.
    fn hardest(&self, map: &Map, tool: Tool, press: i32) -> i32 {
        let harder = (press..=HARDEST).step_by(1_000);
        let bears = harder.take_while(|press| self.bears(map, tool, *press));
        bears.last().unwrap_or(press)
    }

    /// The part of it within 5 cm of a place.
    fn near(&self, along: i32) -> Self {
        let within = |end: i32| end.clamp(along - 50_000, along + 50_000);
        Self {
            along: (within(self.along.0), within(self.along.1)),
            ..*self
        }
    }

    /// The longest there is for a tool and a press, this far out.
    fn longest_at(map: &Map, tool: Tool, press: i32, out: i32) -> Option<Self> {
        let lines = map.lines();
        let mut best: Option<Self> = None;
        let mut from = lines.hips;
        while from < lines.neck {
            let lane = |from, to| Self {
                along: (from, to),
                out,
            };
            // The last few steps say it for a longer lane, since the others bore it before.
            let mut to = from;
            while to < lines.neck && lane((to - 3 * STEP).max(from), to).bears(map, tool, press) {
                to += STEP;
            }
            let long = lane(from, to - STEP);
            if to > from && best.is_none_or(|best| long.long() > best.long()) {
                best = Some(long);
            }
            from = to.max(from + STEP);
        }
        best
    }

    /// The longest there is wherever it may be, the nearest to the spine of those as long.
    pub fn longest(map: &Map, tool: Tool, press: i32) -> Option<Self> {
        (40_000..130_000)
            .step_by(1_000)
            .filter_map(|out| Self::longest_at(map, tool, press, out))
            .rev()
            .max_by_key(Self::long)
    }

    /// The part of it that is well inside another: where that one only grazes, a patch gets too
    /// little time for more.
    fn inside(self, other: &Self) -> Option<Self> {
        const WELL: i32 = 20_000;
        let along = (
            self.along.0.max(other.along.0 + WELL),
            self.along.1.min(other.along.1 - WELL),
        );
        let inside = Self { along, ..self };
        (inside.long() >= LEAST).then_some(inside)
    }
}

/// The lanes for one person. The roller's three are the same way out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lanes {
    pub broad: Option<Lane>,
    pub light: Option<Lane>,
    pub moderate: Option<Lane>,
    pub firm: Option<Lane>,
}

impl Lanes {
    pub fn of(map: &Map) -> Self {
        let roller = Tool::Roller;
        let out = Lane::longest(map, roller, FIRM).map(|lane| lane.out);
        let at = |press| out.and_then(|out| Lane::longest_at(map, roller, press, out));
        let light = at(8_000).or_else(|| Lane::longest(map, roller, 8_000));
        let moderate = at(25_000)
            .zip(light)
            .and_then(|(own, light)| own.inside(&light));
        let firm = at(FIRM)
            .zip(moderate)
            .and_then(|(own, less)| own.inside(&less));
        Self {
            broad: Lane::longest(map, Tool::Broad, 8_000),
            light,
            moderate,
            firm,
        }
    }

    fn get(&self, on: On) -> Option<Lane> {
        match on {
            On::Broad => self.broad,
            On::Light => self.light,
            On::Moderate => self.moderate,
            On::Firm => self.firm,
        }
    }
}

const SIDES: [i32; HANDS] = [-1, 1];

/// Where it is in its parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doing {
    /// The part begins: its lane is to be found.
    Next,
    /// Both hands get there and rest. From one tool to another they go one at a time, so that a
    /// hand is always on them.
    Comes(Lane),
    Strokes(Lane),
    /// They rest a last time, and leave one after the other.
    Leaves,
    Over,
}

pub struct LongStrokes {
    part: usize,
    /// The name of the last part there was room for.
    says: &'static str,
    lanes: Option<Lanes>,
    doing: Doing,
    /// Whether they go up, and how many strokes there have been in this part.
    up: bool,
    strokes: u32,
    /// The hardest it may press in this part.
    hardest: i32,
    /// "More here" was said, and then: the short lane, and the strokes left on it.
    more: bool,
    here: Option<(Lane, u32)>,
    /// How long it has waited, and been refused, in milliseconds.
    waited: u32,
    refused: u32,
}

impl Default for LongStrokes {
    fn default() -> Self {
        Self::new()
    }
}

impl LongStrokes {
    pub const fn new() -> Self {
        Self {
            part: 0,
            says: "",
            lanes: None,
            doing: Doing::Next,
            up: true,
            strokes: 0,
            hardest: 0,
            more: false,
            here: None,
            waited: 0,
            refused: 0,
        }
    }

    /// What it is doing, for the person to read.
    pub fn says(&self) -> &'static str {
        match self.doing {
            Doing::Leaves | Doing::Over => "resting, and then both hands leave",
            _ => self.says,
        }
    }

    /// Goes on to the next part, or to the end.
    pub fn next(&mut self) {
        if matches!(self.doing, Doing::Leaves | Doing::Over) {
            return;
        }
        self.part += 1;
        self.doing = if self.part < PARTS.len() {
            Doing::Next
        } else {
            Doing::Leaves
        };
        (self.strokes, self.waited, self.refused) = (0, 0, 0);
        (self.more, self.here) = (false, None);
    }

    /// Stays for a few short strokes where the hands are now.
    pub fn more(&mut self) {
        self.more = matches!(self.doing, Doing::Comes(_) | Doing::Strokes(_));
    }

    /// Begins again with light strokes, as after a rest.
    pub fn again(&mut self) {
        if matches!(self.doing, Doing::Comes(_) | Doing::Strokes(_)) {
            *self = Self::new();
        }
    }

    /// Where both hands are to be now, or `None` once they have left.
    pub fn turn(&mut self, sees: &Sees) -> Option<[HandWanted; HANDS]> {
        if sees.refused.is_some() {
            if self.refused == 0 {
                self.looks_again(sees);
            }
            self.refused += TURN;
            if self.refused >= REFUSED {
                self.next();
            }
        } else {
            self.refused = 0;
        }
        // No firm strokes for someone who may be asleep.
        let firm = PARTS.get(self.part).is_some_and(|part| part.press >= FIRM);
        if firm && sees.awake_for <= DOZES {
            self.next();
        }
        if self.doing == Doing::Next {
            self.finds(sees);
        }
        let part = PARTS.get(self.part);
        match (self.doing, part) {
            (Doing::Comes(lane), Some(part)) => Some(self.comes(sees, &lane, part)),
            (Doing::Strokes(lane), Some(part)) => Some(self.glides(sees, &lane, part)),
            (Doing::Over, _) => None,
            _ => self.leaves(sees),
        }
    }

    /// The lane for this part. A part there is no room for is left out.
    fn finds(&mut self, sees: &Sees) {
        let lanes = self.lanes.insert(Lanes::of(sees.map));
        while let Some(part) = PARTS.get(self.part) {
            if let Some(lane) = lanes.get(part.on) {
                (self.says, self.hardest) = (part.name, part.press);
                if part.on == On::Firm {
                    self.hardest = lane.hardest(sees.map, part.tool, part.press);
                }
                self.doing = Doing::Comes(lane);
                return;
            }
            self.part += 1;
        }
        self.doing = Doing::Leaves;
    }

    /// Something was refused: the person may have said "not here", and then the lane is another.
    fn looks_again(&mut self, sees: &Sees) {
        let (Doing::Comes(lane) | Doing::Strokes(lane)) = self.doing else {
            return;
        };
        let part = PARTS.get(self.part);
        if part.is_some_and(|part| Lanes::of(sees.map).get(part.on) != Some(lane)) {
            self.here = None;
            self.finds(sees);
        }
    }

    fn goal(&self, sees: &Sees, lane: &Lane, part: &Part, hand: usize, press: i32) -> Goal {
        Goal {
            tool: part.tool,
            along: if self.up { lane.along.1 } else { lane.along.0 },
            across: lane.area(sees.map, SIDES[hand]).across.0,
            press,
            speed: part.speed,
            slow: 0,
        }
    }

    fn comes(&mut self, sees: &Sees, lane: &Lane, part: &Part) -> [HandWanted; HANDS] {
        // They land at the end that the next stroke begins from.
        let goals = [0, 1].map(|hand| {
            let mut goal = self.goal(sees, lane, part, hand, REST);
            goal.along = if self.up { lane.along.0 } else { lane.along.1 };
            goal
        });
        let on = [0, 1].map(|hand| hand::is_on(sees, hand, &goals[hand]));
        let there = [0, 1].map(|hand| {
            let along = goals[hand].along + sees.map.moved().0;
            on[hand] && sees.felt.hands[hand].along.abs_diff(along) < 1_000
        });
        self.waited = if there == [true, true] {
            self.waited + TURN
        } else {
            0
        };
        if self.waited >= SETTLES {
            self.waited = 0;
            self.doing = Doing::Strokes(*lane);
        }
        let touch = [0, 1].map(|hand| hand::touches(sees, hand));
        // How far each has to go outward. After they have shifted one goes toward the other, and it
        // waits until that one is out of its way.
        let out = [0, 1].map(|hand| {
            let across = goals[hand].across + sees.map.moved().1;
            SIDES[hand] * (across - sees.felt.hands[hand].across)
        });
        let waits = |hand: usize| !touch[hand] && out[hand] < -1_000 && out[1 - hand] > 1_000;
        if let Some(hand) = [0, 1].into_iter().find(|hand| waits(*hand)) {
            let mut both = [0, 1].map(|hand| hand::goes(sees, hand, &goals[hand]));
            both[hand] = hand::waits(sees, hand);
            return both;
        }
        if touch == [false, false] {
            // Down together, once both are over their places, and slowly from the same height.
            let slow = hand::near(sees, &goals[0]).max(hand::near(sees, &goals[1]));
            let over = [0, 1].map(|hand| hand::is_over(sees, hand, &goals[hand]));
            let both = over == [true, true];
            return [0, 1].map(|hand| {
                if over[hand] && !both {
                    hand::waits(sees, hand)
                } else {
                    hand::goes(
                        sees,
                        hand,
                        &Goal {
                            slow,
                            ..goals[hand]
                        },
                    )
                }
            });
        }
        // One rests on them while the other changes its tool.
        [0, 1].map(|hand| {
            if hand == 0 || on[0] {
                hand::goes(sees, hand, &goals[hand])
            } else {
                hand::rests(sees, hand)
            }
        })
    }

    fn glides(&mut self, sees: &Sees, lane: &Lane, part: &Part) -> [HandWanted; HANDS] {
        if core::mem::take(&mut self.more) {
            let at = sees.felt.hands[0].along - sees.map.moved().0;
            self.here = Some((lane.near(at), MORE));
        }
        let now = self.here.map_or(*lane, |(short, _)| short);
        let goals = [0, 1].map(|hand| self.goal(sees, &now, part, hand, self.hardest));
        if ![0, 1]
            .iter()
            .all(|&hand| hand::is_on(sees, hand, &goals[hand]))
        {
            // They were taken off: they come down again, as at first.
            self.doing = Doing::Comes(*lane);
            return self.comes(sees, lane, part);
        }
        let along = goals[0].along + sees.map.moved().0;
        let there = |hand: usize| sees.felt.hands[hand].along.abs_diff(along) < 1_000;
        if there(0) && there(1) {
            self.up = !self.up;
            if let Some((short, left)) = self.here {
                self.here = (left > 1).then_some((short, left - 1));
            } else {
                self.strokes += 1;
                if self.enough(sees, part) {
                    self.next();
                }
            }
        }
        [0, 1].map(|hand| hand::goes(sees, hand, &goals[hand]))
    }

    fn enough(&self, sees: &Sees, part: &Part) -> bool {
        // A little more than the guard asks for before more, or before deep.
        const PLENTY: u32 = 21_000;
        let every = |on: On, has: fn(&Had) -> u32| {
            // Where nothing more is to come there is nothing to wait for but a few strokes.
            let Some(lane) = self.lanes.and_then(|lanes| lanes.get(on)) else {
                return self.strokes >= 8;
            };
            SIDES.iter().all(|side| {
                covered(&lane.area(sees.map, *side), Tool::Roller.reach() / 2)
                    .all(|(row, column)| has(sees.had.at(row, column)) >= PLENTY)
            })
        };
        self.strokes >= MOST
            || match part.until {
                Until::Light => self.strokes >= 2 && every(On::Moderate, |had| had.touched),
                Until::Moderate => every(On::Firm, |had| had.moderate),
                Until::Strokes(most) => self.strokes >= most,
            }
    }

    fn leaves(&mut self, sees: &Sees) -> Option<[HandWanted; HANDS]> {
        let on = [0, 1].map(|hand| hand::touches(sees, hand));
        self.waited += TURN;
        if on == [false, false] && sees.felt.hands.iter().all(|hand| hand.height > 380_000) {
            self.doing = Doing::Over;
            return None;
        }
        let rests = self.waited < SETTLES;
        Some([0, 1].map(|hand| {
            // One leaves once the other has.
            if on[hand] && (rests || hand == 0 && on[1]) {
                hand::rests(sees, hand)
            } else {
                hand::leaves(sees, hand)
            }
        }))
    }
}
