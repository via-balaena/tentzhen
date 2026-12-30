//! Long strokes: both hands together, up beside the spine and down again, from light to firm and
//! back to light. They come in four pieces, with other apps between: the first touch, the strokes,
//! the strokes again, and the last touch.

use tentzhen_massage_parts::{HANDS, HandWanted, Tool};
use tentzhen_touch::had::{FULL, Had};
use tentzhen_touch::map::{Area, Map, covered};

use crate::both::{self, Refusal, Refused, SIDES};
use crate::hand::{self, AT_ONCE, Goal, REST, STEP};
use crate::{DOZES, Sees, TURN};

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

/// One part of a piece.
struct Part {
    name: &'static str,
    tool: Tool,
    on: On,
    /// In thousandths of a newton, and in micrometres each second.
    press: i32,
    speed: u32,
    until: Until,
}

/// Which of the four it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    First,
    Strokes,
    Again,
    /// The hands leave at the end of it.
    Last,
}

impl Piece {
    const fn parts(self) -> &'static [Part] {
        match self {
            Self::First => &FIRST,
            Self::Strokes => &STROKES,
            Self::Again => &AGAIN,
            Self::Last => &LAST,
        }
    }
}

const FIRST: [Part; 1] = [Part {
    name: "slow and light",
    tool: Tool::Broad,
    on: On::Broad,
    press: LIGHT,
    speed: 60_000,
    until: Until::Light,
}];

/// A broad pad has no room for a hard stroke on most people, and a roller has, so the roller does
/// the firm ones. What it is to press hard has light strokes first, as the guard's rules have it.
const STROKES: [Part; 3] = [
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
];

/// Over what was worked on, a little lighter each time.
const AGAIN: [Part; 2] = [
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
];

const LAST: [Part; 1] = [Part {
    name: "slow and light, to end with",
    tool: Tool::Broad,
    on: On::Broad,
    press: LIGHT,
    speed: 50_000,
    until: Until::Strokes(8),
}];

const LIGHT: i32 = 8_000;
/// A firm press goes from this to [`HARDEST`], as hard as the wheel says and the lane bears.
const FIRM: i32 = 40_000;
const HARDEST: i32 = 60_000;
/// A lane shorter than this has no strokes, in micrometres.
const LEAST: i32 = 40_000;
/// Where a patch has had so much, the guard lets only light strokes go over it before long.
const ENOUGH: i64 = FULL / 20 * 19;
/// How many short strokes "more here" is.
const MORE: u32 = 6;
/// More strokes than this in one part, and it goes on to the next whatever else.
const MOST: u32 = 80;
/// How long it rests after the first touch and before the last, in milliseconds.
const SETTLES: u32 = 3_000;

/// Where the strokes go, on both sides alike: from and to, along, and how far out from the spine.
/// All as the map was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    pub along: (i32, i32),
    pub out: i32,
}

impl Lane {
    pub fn area(&self, map: &Map, side: i32) -> Area {
        let across = map.lines().middle + side * self.out;
        Area {
            along: self.along,
            across: (across, across),
        }
    }

    pub fn long(&self) -> i32 {
        self.along.1 - self.along.0
    }

    /// How many places there are along it with no more than so much from one to the next.
    pub fn places(&self, apart: i32) -> u32 {
        1 + self.long().unsigned_abs().div_ceil(apart.unsigned_abs())
    }

    /// How far along one of them is, counted from the end that a hand going up or down begins at.
    pub fn place(&self, apart: i32, place: u32, up: bool) -> i32 {
        let last = self.places(apart) as i32 - 1;
        let far = self.long() / last.max(1) * last.min(place as i32);
        if up {
            self.along.0 + far
        } else {
            self.along.1 - far
        }
    }

    /// Whether a tool may press this hard all along it, on both sides.
    fn bears(&self, map: &Map, tool: Tool, press: i32) -> bool {
        let far = STEP + AT_ONCE;
        let bears = |side: &i32| hand::bears(map, tool, press, &self.area(map, *side), far);
        SIDES.iter().all(bears)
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

    /// Every one there is for a tool and a press, this far out, from the hips up.
    pub fn each_at(map: &Map, tool: Tool, press: i32, out: i32) -> impl Iterator<Item = Self> {
        let lines = map.lines();
        let mut from = lines.hips;
        core::iter::from_fn(move || {
            while from < lines.neck {
                let lane = |from, to| Self {
                    along: (from, to),
                    out,
                };
                // The last few steps say it for a longer lane, since the others bore it before.
                let mut to = from;
                while to < lines.neck && lane((to - 3 * STEP).max(from), to).bears(map, tool, press)
                {
                    to += STEP;
                }
                let found = (to > from).then(|| lane(from, to - STEP));
                from = to.max(from + STEP);
                if found.is_some() {
                    return found;
                }
            }
            None
        })
    }

    /// The longest of those, and the lowest if some are as long.
    fn longest_at(map: &Map, tool: Tool, press: i32, out: i32) -> Option<Self> {
        let longer = |best: Self, lane: Self| {
            if lane.long() > best.long() {
                lane
            } else {
                best
            }
        };
        Self::each_at(map, tool, press, out).reduce(longer)
    }

    /// The longest there is wherever it may be, the nearest to the spine of those as long.
    pub fn longest(map: &Map, tool: Tool, press: i32) -> Option<Self> {
        Self::longest_from(map, tool, press, 40_000)
    }

    /// The same of those that are at least so far out.
    pub fn longest_from(map: &Map, tool: Tool, press: i32, from: i32) -> Option<Self> {
        (from..130_000)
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
    /// Every part of the piece is done, and at the last of them the hands have left.
    Over,
}

pub struct LongStrokes {
    piece: Piece,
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
    /// How long it has waited, in milliseconds.
    waited: u32,
    refused: Refused,
}

impl LongStrokes {
    pub const fn new(piece: Piece) -> Self {
        Self {
            piece,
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
            refused: Refused::new(),
        }
    }

    /// What it is doing, for the person to read.
    pub fn says(&self) -> &'static str {
        match self.doing {
            Doing::Leaves => "resting, and then both hands leave",
            Doing::Over if self.piece == Piece::Last => "both hands have left",
            _ => self.says,
        }
    }

    fn part(&self) -> Option<&'static Part> {
        self.piece.parts().get(self.part)
    }

    /// What there is once its parts are done.
    fn end(&self) -> Doing {
        if self.piece == Piece::Last {
            Doing::Leaves
        } else {
            Doing::Over
        }
    }

    /// Goes on to the next part, or to the end.
    pub fn next(&mut self) {
        if matches!(self.doing, Doing::Leaves | Doing::Over) {
            return;
        }
        self.part += 1;
        self.doing = if self.part().is_some() {
            Doing::Next
        } else {
            self.end()
        };
        (self.strokes, self.waited) = (0, 0);
        (self.more, self.here) = (false, None);
    }

    /// Stays for a few short strokes where the hands are now.
    pub fn more(&mut self) {
        self.more = matches!(self.doing, Doing::Comes(_) | Doing::Strokes(_));
    }

    /// Begins again with the piece's light strokes, as after a rest.
    pub fn again(&mut self) {
        if matches!(self.doing, Doing::Comes(_) | Doing::Strokes(_)) {
            let parts = self.piece.parts();
            let light = parts.iter().position(|part| part.press <= LIGHT);
            *self = Self {
                part: light.unwrap_or(0),
                ..Self::new(self.piece)
            };
        }
    }

    /// Where both hands are to be now, or `None` once it is over.
    pub fn turn(&mut self, sees: &Sees) -> Option<[HandWanted; HANDS]> {
        match self.refused.turn(sees) {
            Refusal::Begins => self.looks_again(sees),
            Refusal::Enough => self.next(),
            Refusal::Goes | Refusal::None => {}
        }
        // No firm strokes for someone who may be asleep.
        let firm = self.part().is_some_and(|part| part.press >= FIRM);
        if firm && sees.awake_for <= DOZES {
            self.next();
        }
        if self.doing == Doing::Next {
            self.finds(sees);
        }
        match (self.doing, self.part()) {
            (Doing::Comes(lane), Some(part)) => Some(self.comes(sees, &lane, part)),
            (Doing::Strokes(lane), Some(part)) => Some(self.glides(sees, &lane, part)),
            (Doing::Over, _) => None,
            _ => self.leaves(sees),
        }
    }

    /// The lane for this part. A part there is no room for is left out, and so are moderate strokes
    /// where the light ones were cut short, and all but light ones where so much was done before.
    fn finds(&mut self, sees: &Sees) {
        let lanes = Lanes::of(sees.map);
        self.lanes = Some(lanes);
        while let Some(part) = self.piece.parts().get(self.part) {
            let ready = |lane: &Lane| {
                let light = part.press <= LIGHT || !worn(sees, lane);
                light && (part.on != On::Moderate || every(sees, lane, |had| had.touched))
            };
            if let Some(lane) = lanes.get(part.on).filter(ready) {
                (self.says, self.hardest) = (part.name, part.press);
                if part.on == On::Firm {
                    self.hardest = lane.hardest(sees.map, part.tool, part.press);
                }
                self.doing = Doing::Comes(lane);
                return;
            }
            self.part += 1;
        }
        self.doing = self.end();
    }

    /// Something was refused: the person may have said "not here", and then the lane is another.
    fn looks_again(&mut self, sees: &Sees) {
        let (Doing::Comes(lane) | Doing::Strokes(lane)) = self.doing else {
            return;
        };
        if self
            .part()
            .is_some_and(|part| Lanes::of(sees.map).get(part.on) != Some(lane))
        {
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
        self.waited = if both::are_there(sees, &goals) {
            self.waited + TURN
        } else {
            0
        };
        if self.waited >= SETTLES {
            self.waited = 0;
            self.doing = Doing::Strokes(*lane);
        }
        both::come(sees, &goals)
    }

    fn glides(&mut self, sees: &Sees, lane: &Lane, part: &Part) -> [HandWanted; HANDS] {
        if core::mem::take(&mut self.more) {
            self.here = Some((lane.near(sees.along(0)), MORE));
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
        let every = |on: On, has: fn(&Had) -> u32| {
            // Where nothing more is to come there is nothing to wait for but a few strokes.
            let lane = self.lanes.and_then(|lanes| lanes.get(on));
            lane.map_or(self.strokes >= 8, |lane| every(sees, &lane, has))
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

/// Whether any patch that the roller goes over on a lane has had so much that it is to have only
/// light strokes.
fn worn(sees: &Sees, lane: &Lane) -> bool {
    SIDES.iter().any(|side| {
        covered(&lane.area(sees.map, *side), Tool::Roller.reach())
            .any(|(row, column)| sees.had.at(row, column).load > ENOUGH)
    })
}

/// Whether every patch the roller's middle goes over on a lane has had a little more than the guard
/// asks for before more, or before deep.
fn every(sees: &Sees, lane: &Lane, has: fn(&Had) -> u32) -> bool {
    const PLENTY: u32 = 21_000;
    SIDES.iter().all(|side| {
        covered(&lane.area(sees.map, *side), Tool::Roller.reach() / 2)
            .all(|(row, column)| has(sees.had.at(row, column)) >= PLENTY)
    })
}
