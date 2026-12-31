//! Knots: a small tip goes along one side and presses lightly at one place after another, to feel
//! how much the back gives there, while a broad pad rests on the other side and rises and falls
//! with the breath. Then it goes back to the two places that gave the least beside those around
//! them, presses slowly, deeper as each breath goes out, holds, and eases. It ends with the top
//! of the shoulder, which it can't tell anything of by feel: it is firmer than the back on
//! everyone. Then the other side.
//!
//! It doesn't say that anything is a knot. Someone who has none gets as many slow presses, and both
//! sides get the same.

use core::task::{Poll, ready};

use tentzhen_dock::Aim;
use tentzhen_massage_parts::{HANDS, HandWanted, Tool};
use tentzhen_touch::had::{FULL, Had};
use tentzhen_touch::map::{Area, Map, covered};

use crate::both::{self, NEAR, Refusal, Refused, SIDES};
use crate::finder::{Finder, Ways};
use crate::hand::{self, Goal};
use crate::strokes::Lane;
use crate::{DOZES, Sees, TURN};

/// What the tip lies on them with, and what it feels with, which is still a light touch, in
/// thousandths of a newton.
const LIES: i32 = 2_000;
const FEELS: i32 = 6_000;
/// The same for a moderate press and the hardest one. The wheel says how hard: two fifths of what
/// anything may press with.
const MODERATE: i32 = 10_000;
const HARDEST: i32 = 14_000;
/// How fast a press grows and eases, in thousandths of a newton each turn, which is 3 N each
/// second, and how much of it goes while a breath comes in.
const SLOWLY: i32 = 3 * TURN as i32;
const EASES: i32 = 1_000;
/// How fast the tip goes from place to place, in micrometres each second.
const SPEED: u32 = 40_000;
/// From one place to the next, and at least so far from one line to the other and between two
/// places that are pressed, in micrometres.
const APART: i32 = 25_000;
const LINES_APART: i32 = 40_000;
/// When it begins to press at a place, begins to ease, and is done, in milliseconds.
const LAIN: u32 = 480;
const FELT: u32 = 1_560;
const EASED: u32 = 2_040;
/// How far the hand at rest is from the tip at the least, across, in micrometres.
const FAR: i32 = NEAR as i32 + 4_000;
/// What is read is taken together for so long before the first two of those: once it lies still,
/// and once it presses as hard as it is to.
const READS: [u32; 2] = [240, 480];
/// The longest press, and how many breaths out it holds once it is as deep as it gets. "More here"
/// is so much longer, as many times as this in one press.
const LONGEST: u32 = 30_000;
const HOLDS: u32 = 3;
const LONGER: u32 = 15_000;
const MORES: u32 = 4;
/// A little more than the guard asks for before more, or before deep.
const PLENTY: u32 = 21_000;
/// It goes on once a place has had so much, as the guard counts it.
const ENOUGH: i64 = FULL / 4 * 3;
/// How strongly it shakes when the person asked for more here, in thousandths, how much that grows
/// each turn, and the most a place gets of it, in the account's milliseconds.
const SHAKES: i32 = 300;
const GROWS: i32 = 2;
const SHAKEN: u32 = 50_000 * 500;

/// How far down from the neck's line the tops of the shoulders go, in micrometres.
const TOPS: i32 = 70_000;

const LINES: usize = 2;
/// How many places are pressed on a side, how many of them are found by feel, and the most there
/// are on a line.
const PRESSES: usize = 3;
const BY_FEEL: usize = 2;
const PLACES: usize = 24;

/// A breath, by how high the hand is that rests on them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Breath {
    out: bool,
    /// The highest or the lowest since it last turned, in micrometres.
    turn: Option<i32>,
}

impl Breath {
    /// A breath turns once it has come back by this much, in micrometres.
    const BACK: i32 = 400;

    const fn new() -> Self {
        Self {
            out: false,
            turn: None,
        }
    }

    /// Whether it has begun to go out now.
    fn look(&mut self, height: i32) -> bool {
        let was = self.turn.unwrap_or(height);
        let turns = if self.out {
            height > was + Self::BACK
        } else {
            height < was - Self::BACK
        };
        self.turn = Some(match (turns, self.out) {
            (true, _) => height,
            (false, true) => was.min(height),
            (false, false) => was.max(height),
        });
        self.out ^= turns;
        turns && self.out
    }
}

/// A place that is to be pressed, as the map was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    along: i32,
    out: i32,
}

impl Spot {
    fn is_near(&self, other: &Self) -> bool {
        let far = self.along.abs_diff(other.along);
        far.max(self.out.abs_diff(other.out)) < LINES_APART.unsigned_abs() - 1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doing {
    /// On this line, at this place of it.
    Feels(usize, u32),
    /// One of the places that gave the least, or the top of the shoulder.
    Presses(usize),
    /// Where the person said "more here" while it felt its way, and where it goes on after.
    Here(Spot, usize, u32),
}

pub struct Knots {
    /// Near the spine and further out. `None` until it has looked for them.
    lines: Option<[Option<Lane>; LINES]>,
    /// What the other hand rests with, and where.
    rest: Option<(Tool, Spot)>,
    /// The place on the top of the shoulder.
    top: Option<Spot>,
    /// Whether all of those are to be looked for anew.
    changed: bool,
    finder: Finder,
    /// The hand that has the tip.
    on: usize,
    up: bool,
    doing: Doing,
    /// How far this place or press is, in milliseconds. At nothing it is on its way.
    ms: u32,
    /// The heights and presses that were read, one set lying and one feeling, added up.
    read: [(i32, i32); 2],
    /// How firm each place was, from the low end of its line, in newtons for each metre. Nothing
    /// where it wasn't felt.
    firm: [[i32; PLACES]; LINES],
    spots: [Option<Spot>; PRESSES],
    breath: Breath,
    /// What it is to press with now, in thousandths of a newton.
    level: i32,
    /// How many breaths have gone out since it was as deep as it gets.
    outs: u32,
    /// How often "more here" was said in this press.
    longer: u32,
    /// Whether it lets go now, and how strongly it shakes.
    eases: bool,
    more: bool,
    shakes: i32,
    over: bool,
    refused: Refused,
}

impl Default for Knots {
    fn default() -> Self {
        Self::new()
    }
}

impl Knots {
    pub const fn new() -> Self {
        Self {
            lines: None,
            rest: None,
            top: None,
            changed: false,
            finder: Finder::new(),
            on: 0,
            up: true,
            doing: Doing::Feels(0, 0),
            ms: 0,
            read: [(0, 0); 2],
            firm: [[0; PLACES]; LINES],
            spots: [None; PRESSES],
            breath: Breath::new(),
            level: LIES,
            outs: 0,
            longer: 0,
            eases: false,
            more: false,
            shakes: 0,
            over: false,
            refused: Refused::new(),
        }
    }

    pub fn says(&self) -> &'static str {
        match (self.doing, self.on) {
            (Doing::Feels(..), 0) => "feels for tight spots: one side",
            (Doing::Feels(..), _) => "feels for tight spots: other side",
            _ => "presses as you breathe out",
        }
    }

    /// Eases first.
    pub fn next(&mut self) {
        (self.over, self.eases, self.more) = (true, true, false);
    }

    /// Presses here, or stays for three breaths more, or half a press, and shakes softly.
    pub fn more(&mut self) {
        self.more = true;
    }

    /// Begins this place anew, as after a rest.
    pub fn again(&mut self) {
        self.begins();
    }

    fn begins(&mut self) {
        (self.ms, self.outs, self.longer) = (0, 0, 0);
        (self.eases, self.shakes) = (false, 0);
        (self.read, self.level) = ([(0, 0); 2], LIES);
    }

    /// Where both hands are to be now, or `None` once it is over.
    pub fn turn(&mut self, sees: &Sees) -> Option<[HandWanted; HANDS]> {
        match self
            .refused
            .turn(sees, self.lines.is_none() || self.changed)
        {
            Refusal::Begins => self.begins_again(sees),
            Refusal::Enough => self.goes_to_the_other_side(sees),
            Refusal::Goes | Refusal::None => {}
        }
        if !self.over && self.looks(sees).is_pending() {
            return Some(both::rest(sees));
        }
        if self.over && self.ms == 0 {
            return None;
        }
        let spot = self.spot()?;
        let goals = self.goals(sees, spot)?;
        let begins = self.breath.look(sees.felt.hands[1 - self.on].height);
        if self.ms == 0 && !both::are_there(sees, &goals) {
            return Some(both::come(sees, &goals));
        }
        if !hand::touches(sees, self.on) {
            // It was taken off: it comes down again, as at first.
            self.begins();
            return Some(both::come(sees, &goals));
        }
        self.ms += TURN;
        let mut hands = [0, 1].map(|hand| hand::rests(sees, hand));
        // The other hand may be the one from the next turn on.
        let on = self.on;
        hands[on] = if let Doing::Feels(line, place) = self.doing {
            self.feels(sees, &goals[on], line, place)
        } else {
            self.presses(sees, &goals[on], begins)
        };
        Some(hands)
    }

    /// Where the tip is to be now.
    fn spot(&self) -> Option<Spot> {
        match self.doing {
            Doing::Feels(line, place) => self.at(line, place, self.up),
            Doing::Presses(which) => self.spots[which],
            Doing::Here(spot, ..) => Some(spot),
        }
    }

    /// The tip there, and the other hand at rest.
    fn goals(&self, sees: &Sees, spot: Spot) -> Option<[Goal; HANDS]> {
        let (tool, rest) = self.rest?;
        let mut goals = [(tool, rest, hand::REST); HANDS];
        goals[self.on] = (Tool::Tip, spot, LIES);
        let middle = sees.map.lines().middle;
        Some([0, 1].map(|hand| {
            let (tool, spot, press) = goals[hand];
            Goal {
                tool,
                along: spot.along,
                across: middle + SIDES[hand] * spot.out,
                press,
                speed: SPEED,
                slow: 0,
            }
        }))
    }

    /// One turn of feeling how much a place gives.
    fn feels(&mut self, sees: &Sees, goal: &Goal, line: usize, place: u32) -> HandWanted {
        let felt = &sees.felt.hands[self.on];
        // With what a breath does to both hands taken away.
        let other = &sees.felt.hands[1 - self.on];
        let (height, press) = (felt.height - other.height, felt.press - other.press);
        for ((end, long), read) in [LAIN, FELT].into_iter().zip(READS).zip(&mut self.read) {
            if (end - long..end).contains(&self.ms) {
                *read = (read.0 + height, read.1 + press);
            }
        }
        let press = if (LAIN..FELT).contains(&self.ms) {
            FEELS.min(self.hard(sees))
        } else {
            LIES
        };
        let wanted = hand::glides(sees, self.on, &Goal { press, ..*goal });
        if self.ms >= EASED {
            // By the mean of each.
            let [lying, feeling] = self.read;
            let mean =
                |sum: i32, which: usize| i64::from(sum) * 1_000 / i64::from(READS[which] / TURN);
            let gave = mean(lying.0, 0) - mean(feeling.0, 1);
            let firm = (mean(feeling.1, 1) - mean(lying.1, 0)) * 1_000 / gave.max(1);
            let last = self.places(line).saturating_sub(1);
            let up = match (place as usize, self.up) {
                (place, true) => place,
                (place, false) => last.saturating_sub(place),
            };
            if let Some(was) = self.firm[line].get_mut(up) {
                *was = i32::try_from(firm).unwrap_or(0);
            }
            let spot = self.spot().filter(|_| core::mem::take(&mut self.more));
            if let Some(spot) = spot {
                self.begins();
                self.doing = Doing::Here(spot, line, place);
            } else {
                self.goes_on(sees);
            }
        }
        wanted
    }

    /// The most the wheel lets it press with.
    fn hard(&self, sees: &Sees) -> i32 {
        (sees.most / 5 * 2).clamp(LIES, HARDEST)
    }

    /// How deep it may go here now: by the wheel, by the place, and by what that has had. And
    /// whether it may go deeper once that has had more.
    fn deep(&self, sees: &Sees) -> (i32, bool) {
        let under = sees.under(self.on);
        // What the guard goes by for this is the middle of the tool.
        let any = |has: fn(&Had) -> bool| {
            let mut patches = covered(&under, Tool::Tip.reach() / 2);
            patches.any(|(row, column)| has(sees.had.at(row, column)))
        };
        let most = if sees.awake_for <= DOZES {
            MODERATE
        } else {
            HARDEST
        };
        let had = if any(|had| had.touched < PLENTY) {
            FEELS
        } else if any(|had| had.moderate < PLENTY) {
            MODERATE
        } else {
            HARDEST
        };
        let bears = |press: &i32| hand::bears(sees.map, Tool::Tip, *press, &under, 0);
        let mut bears = [HARDEST, MODERATE, FEELS].into_iter().filter(bears);
        let most = bears.find(|press| *press <= most).unwrap_or(LIES);
        let most = most.min(self.hard(sees));
        (most.min(had), had < most)
    }

    /// Whether this place has had so much that a little more is all the guard would let it have.
    fn has_enough(&self, sees: &Sees) -> bool {
        covered(&sees.under(self.on), Tool::Tip.reach())
            .any(|(row, column)| sees.had.at(row, column).load > ENOUGH)
    }

    /// One turn of a press.
    fn presses(&mut self, sees: &Sees, goal: &Goal, begins: bool) -> HandWanted {
        let felt = &sees.felt.hands[self.on];
        let (deep, held_back) = self.deep(sees);
        if begins && !held_back && self.level >= deep - EASES {
            self.outs += 1;
        }
        if core::mem::take(&mut self.more) && !self.over && self.longer < MORES {
            // Also as it eases, and it goes back to being as deep as it was.
            (self.longer, self.shakes, self.eases) = (self.longer + 1, self.shakes.max(1), false);
        }
        self.eases |= self.ms >= LONGEST + self.longer * LONGER
            || self.outs > HOLDS + self.longer * HOLDS
            || self.has_enough(sees);
        let to = if self.eases {
            LIES
        } else if self.breath.out {
            deep
        } else {
            // On the way in it goes no deeper, and eases a little.
            self.level.min((deep - EASES).max(LIES))
        };
        self.level += (to - self.level).clamp(-SLOWLY, SLOWLY);
        let press = self.level;
        let mut wanted = hand::glides(sees, self.on, &Goal { press, ..*goal });
        (wanted.along, wanted.across) = (still(felt.along), still(felt.across));
        wanted.vibration = self.shaken(sees);
        if self.eases && felt.press <= LIES + 500 {
            self.goes_on(sees);
        }
        wanted
    }

    /// How strongly it shakes now. Nobody who may be asleep is shaken.
    fn shaken(&mut self, sees: &Sees) -> i32 {
        let under = sees.under(self.on);
        let place = crate::most(sees.map, &under, Tool::Tip.reach());
        let may = place.is_some_and(|most| most.force >= 60_000)
            && sees.awake_for > DOZES
            && !self.eases
            && covered(&under, Tool::Tip.reach())
                .all(|(row, column)| sees.had.at(row, column).vibrated < SHAKEN);
        if self.shakes > 0 && may {
            self.shakes = (self.shakes + GROWS).min(SHAKES);
        } else {
            self.shakes = (self.shakes - 2 * GROWS).max(0);
        }
        self.shakes
    }

    /// On to what comes after this place or press.
    fn goes_on(&mut self, sees: &Sees) {
        self.begins();
        let (line, place) = match self.doing {
            Doing::Feels(line, place) | Doing::Here(_, line, place) => (line, place + 1),
            Doing::Presses(which) => {
                self.goes_to_press(which + 1, sees);
                return;
            }
        };
        if (place as usize) < self.places(line) {
            self.doing = Doing::Feels(line, place);
        } else {
            self.goes_to_line(line + 1, sees);
        }
    }

    fn lane(&self, line: usize) -> Option<Lane> {
        self.lines?[line]
    }

    /// How many places are felt on a line.
    fn places(&self, line: usize) -> usize {
        let places = self.lane(line).map_or(0, |lane| lane.places(APART));
        PLACES.min(places as usize)
    }

    /// To this line, or the first after it that there is, from the end that the tip is nearer to.
    /// After the last it presses.
    fn goes_to_line(&mut self, line: usize, sees: &Sees) {
        let Some(line) = (line..LINES).find(|line| self.lane(*line).is_some()) else {
            self.spots = self.tightest();
            self.spots[BY_FEEL] = self.top;
            self.goes_to_press(0, sees);
            return;
        };
        if let Some(lane) = self.lane(line) {
            let at = sees.along(self.on);
            self.up = at - lane.along.0 < lane.along.1 - at;
        }
        self.doing = Doing::Feels(line, 0);
    }

    /// To this press, or the first after it that there is. After the last comes the other side.
    fn goes_to_press(&mut self, which: usize, sees: &Sees) {
        if let Some(which) = (which..PRESSES).find(|which| self.spots[*which].is_some()) {
            self.doing = Doing::Presses(which);
        } else {
            self.goes_to_the_other_side(sees);
        }
    }

    /// After the second it is over.
    fn goes_to_the_other_side(&mut self, sees: &Sees) {
        self.begins();
        if self.on + 1 < HANDS {
            self.on += 1;
            self.goes_to_line(0, sees);
        } else {
            self.over = true;
        }
    }

    /// The places that gave the least beside those around them, and not two of them close together.
    fn tightest(&self) -> [Option<Spot>; PRESSES] {
        let mut spots = [None; PRESSES];
        for which in 0..BY_FEEL {
            let mut best = None;
            for line in 0..LINES {
                for place in 0..self.places(line) {
                    let spot = self.at(line, place as u32, true);
                    let is_near = |spot: &Spot| {
                        let near = |other: &Spot| other.is_near(spot);
                        spots.iter().flatten().any(near)
                    };
                    let over = self.over_beside(line, place);
                    if over > best.map(|(over, _)| over) && !spot.as_ref().is_some_and(is_near) {
                        best = over.zip(spot);
                    }
                }
            }
            spots[which] = best.map(|(_, spot)| spot);
        }
        spots
    }

    /// A place of a line, counted from its low end or its high one.
    fn at(&self, line: usize, place: u32, up: bool) -> Option<Spot> {
        self.lane(line).map(|lane| Spot {
            along: lane.place(APART, place, up),
            out: lane.out,
        })
    }

    /// How firm a place was, in thousandths of the softest of the two before it and the two after:
    /// a tight spot may lie under two places. `None` if it wasn't felt, or none of those was.
    fn over_beside(&self, line: usize, place: usize) -> Option<i64> {
        let firm = &self.firm[line][..self.places(line)];
        let felt = |place: usize| firm.get(place).copied().filter(|firm| *firm > 0);
        let near = (place.saturating_sub(2)..=place + 2).filter(|near| *near != place);
        let softest = near.filter_map(felt).min()?;
        Some(i64::from(felt(place)?) * 1_000 / i64::from(softest))
    }

    /// This place anew, and all the others too if a line or the other hand's place is no more. The
    /// top of the shoulder is looked at when it is to be pressed.
    fn begins_again(&mut self, sees: &Sees) {
        self.begins();
        let line = |lane: &Lane| lane.bears(sees.map, Tool::Tip, HARDEST);
        let rest = |(tool, spot): (Tool, Spot)| {
            let lane = Lane {
                along: (spot.along, spot.along),
                out: spot.out,
            };
            lane.bears(sees.map, tool, hand::REST)
        };
        if self.lines.iter().flatten().flatten().all(line) && self.rest.is_none_or(rest) {
            self.goes_by(sees, false);
        } else {
            (self.changed, self.finder) = (true, Finder::new());
        }
    }

    /// Looks on for the lines and the other places, if it has none or they are others now.
    pub fn looks(&mut self, sees: &Sees) -> Poll<()> {
        if self.lines.is_none() || self.changed {
            let (finder, map) = (&mut self.finder, sees.map);
            let ways = |from| Ways::from(Tool::Tip, HARDEST, from);
            finder.turn(map);
            let near = ready!(finder.longest(map, 0, ways(LINES_APART)));
            let (mut far, mut rest) = (None, None);
            if let Some(near) = near {
                far = ready!(finder.longest(map, 1, ways(near.out + LINES_APART)));
                rest = ready!(rests(finder, map, near.out));
            }
            self.top = ready!(top(finder, map));
            (self.rest, self.changed) = (rest, false);
            let lines = [near, far];
            let changed = self.lines.replace(lines) != Some(lines);
            self.begins();
            self.goes_by(sees, changed);
            self.over |= lines == [None; LINES];
        }
        Poll::Ready(())
    }

    /// Goes on with what is still there of the places it was to press, or from the first line if
    /// the lines have changed.
    fn goes_by(&mut self, sees: &Sees, changed: bool) {
        let bears = |spot: &Spot| {
            let across = sees.map.lines().middle + SIDES[self.on] * spot.out;
            let there = Area {
                along: (spot.along, spot.along),
                across: (across, across),
            };
            hand::bears(sees.map, Tool::Tip, FEELS, &there, 0)
        };
        self.spots = self.spots.map(|spot| spot.filter(bears));
        if let Doing::Presses(which) = self.doing {
            self.goes_to_press(which, sees);
        } else if changed {
            // What was felt so far is of other places than these lines'.
            self.goes_to_line(0, sees);
        }
    }
}

/// Where a hand rests while the other works as near the spine as this: with a broad pad, or with
/// the tip if there is no room for that, in the middle of the longest way there is.
fn rests(finder: &mut Finder, map: &Map, near: i32) -> Poll<Option<(Tool, Spot)>> {
    for (which, tool) in [(2, Tool::Broad), (3, Tool::Tip)] {
        let ways = Ways::from(tool, hand::REST, FAR - near);
        if let Some(lane) = ready!(finder.longest(map, which, ways)) {
            let along = i32::midpoint(lane.along.0, lane.along.1);
            let out = lane.out;
            return Poll::Ready(Some((tool, Spot { along, out })));
        }
    }
    Poll::Ready(None)
}

/// The highest place on the top of a shoulder that bears a moderate press, on both sides alike.
fn top(finder: &mut Finder, map: &Map) -> Poll<Option<Spot>> {
    let ways = Ways {
        by: 5_000,
        ..Ways::from(Tool::Tip, MODERATE, LINES_APART)
    };
    let tops = map.lines().neck - TOPS;
    let height = |lane: &Lane| (lane.along.1 > tops).then_some(lane.along.1);
    let lane = ready!(finder.best(map, 4, ways, height));
    Poll::Ready(lane.map(|lane| Spot {
        along: lane.along.1,
        out: lane.out,
    }))
}

fn still(to: i32) -> Aim {
    Aim { to, fastest: 0 }
}
