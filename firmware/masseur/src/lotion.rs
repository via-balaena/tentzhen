//! Lotion: warm, and onto the pad before it is on them. There is one pump, so one hand spreads it
//! along its side while the other goes along the other side with it, light and dry, and then the
//! other way round. It goes by what the guard reckons each patch has, so begun again it tops up
//! what has soaked in. And [`Wipe`]: a warm towel in each hand takes it off again, wherever the
//! strokes have carried it.

use core::array::from_fn;
use core::task::{Poll, ready};

use tentzhen_massage_parts::{HANDS, HandWanted, Tool};
use tentzhen_touch::map::{COLUMNS, ROWS, covered};

use crate::both::{self, Refusal, Refused, SIDES};
use crate::finder::{Finder, Ways};
use crate::hand::{self, Goal, REST};
use crate::strokes::{Lane, NEAREST};
use crate::{Sees, TURN};

/// How warm the lotion is to be before any is pumped, in thousandths of a degree, and the longest
/// that is waited for, in milliseconds.
const WARM: i32 = 34_000;
const WAITS: u32 = 180_000;
/// How hard and how fast it is spread, in thousandths of a newton and micrometres each second.
const SPREADS: i32 = 6_000;
const SPEED: u32 = 60_000;
/// How much goes onto the pad in the air, in nanolitres, and how fast, in microlitres each second.
const LOAD: i32 = 2_000_000;
const POURS: i32 = 800;
/// The longest it is poured for, in milliseconds.
const POURING: u32 = 5_000;
/// How fast more comes while the pad is on them, where they have too little.
const TRICKLES: i32 = 300;
/// A side gets lotion if one of its patches has less than this, and then until each has enough, in
/// nanolitres.
const LITTLE: i32 = 50_000;
const ENOUGH: i32 = 80_000;
/// The most that is pumped in all, which leaves some for later, in nanolitres.
const ALL: i32 = 20_000_000;
/// More strokes than this on a side, and it goes on whatever each patch has.
const MOST: u32 = 12;

pub struct Lotion {
    lane: Option<Lane>,
    finder: Finder,
    /// The hand that spreads it, and once both have, more than there are.
    side: usize,
    /// Whether the pad has had its load, and how long it was poured for, in milliseconds.
    loaded: bool,
    poured: u32,
    up: bool,
    strokes: u32,
    /// Strokes that the person asked for, for when each patch has enough.
    more: u32,
    /// It waits until the lotion is warm, and how long it has, in milliseconds.
    waits: bool,
    waited: u32,
    refused: Refused,
}

impl Default for Lotion {
    fn default() -> Self {
        Self::new()
    }
}

impl Lotion {
    pub const fn new() -> Self {
        Self {
            lane: None,
            finder: Finder::new(),
            side: 0,
            loaded: false,
            poured: 0,
            up: true,
            strokes: 0,
            more: 0,
            waits: false,
            waited: 0,
            refused: Refused::new(),
        }
    }

    pub fn says(&self) -> &'static str {
        match self.side {
            _ if self.waits => "resting until it is warm",
            0 => "warm, along the one side",
            _ => "warm, along the other side",
        }
    }

    pub fn next(&mut self) {
        self.side = HANDS;
    }

    /// Goes once more there and back on this side.
    pub fn more(&mut self) {
        self.more = 2;
    }

    /// Where both hands are to be now and how fast it is pumped, or `None` once it is over.
    pub fn turn(&mut self, sees: &Sees) -> Option<([HandWanted; HANDS], i32)> {
        match self.refused.turn(sees, self.lane.is_none()) {
            // The person may have said "not here", and the lane is another.
            Refusal::Begins => {
                let bears = |lane: Lane| lane.bears(sees.map, Tool::Nozzle, SPREADS);
                if !self.lane.is_some_and(bears) {
                    (self.lane, self.finder) = (None, Finder::new());
                }
            }
            Refusal::Enough => self.goes_on(),
            Refusal::Goes | Refusal::None => {}
        }
        if self.side >= HANDS {
            return None;
        }
        if self.looks(sees).is_pending() {
            return Some((both::rest(sees), 0));
        }
        let lane = self.lane?;
        let full = sees.had.pumped >= ALL;
        while self.side < HANDS && !self.loaded && (full || self.has(sees, &lane, LITTLE)) {
            self.goes_on();
        }
        if self.side >= HANDS {
            return None;
        }
        let (on, other) = (self.side, 1 - self.side);
        let goal = |hand: usize, tool, press, up| Goal {
            tool,
            along: if up { lane.along.1 } else { lane.along.0 },
            across: sees.map.lines().middle + SIDES[hand] * lane.out,
            press,
            speed: SPEED,
            slow: 0,
        };
        // It comes down at the end that the next stroke begins from.
        let lands = goal(on, Tool::Nozzle, SPREADS, !self.up);
        let rests = goal(other, Tool::Broad, REST, !self.up);
        let touch = [0, 1].map(|hand| hand::touches(sees, hand));
        self.waits = sees.felt.lotion < WARM && !self.loaded;
        if self.waits {
            self.waited += TURN;
            if self.waited >= WAITS {
                // Its heater is broken.
                self.next();
            }
            let both = [0, 1].map(|hand| goal(hand, Tool::Broad, REST, !self.up));
            let hands = if touch == [false, false] {
                both::come(sees, &both)
            } else {
                both::rest(sees)
            };
            return Some((hands, 0));
        }
        if hand::is_over(sees, on, &lands) && !touch[on] {
            self.loaded |= sees.had.on_pad[on] >= LOAD;
            if !self.loaded {
                self.poured += TURN;
                if self.poured >= POURING {
                    // The tank is empty, or the pump is broken.
                    self.next();
                }
                return Some((both::rest(sees), POURS));
            }
        }
        if touch == [false, false] {
            let mut goals = [lands; HANDS];
            goals[other] = rests;
            return Some((both::come(sees, &goals), 0));
        }
        let mut hands = both::rest(sees);
        // The other one is on them first, and with another pad: the pump feeds one.
        if sees.felt.hands[other].tool == Tool::Nozzle.number() || !touch[other] {
            hands[other] = hand::goes(sees, other, &rests);
            return Some((hands, 0));
        }
        if !hand::is_on(sees, on, &lands) {
            hands[on] = hand::goes(sees, on, &lands);
            return Some((hands, 0));
        }
        // Both go level, so that "not here" is one place along them and not two.
        let glide = |up: bool| {
            let mut goals = [goal(on, Tool::Nozzle, SPREADS, up); HANDS];
            goals[other] = goal(other, Tool::Broad, REST, up);
            goals
        };
        if both::are_there(sees, &glide(self.up)) {
            self.up = !self.up;
            self.strokes += 1;
            if self.strokes >= MOST || self.has(sees, &lane, ENOUGH) {
                if self.more == 0 {
                    self.goes_on();
                    return Some((hands, 0));
                }
                self.more -= 1;
            }
        }
        let goals = glide(self.up);
        let hands = [0, 1].map(|hand| hand::goes(sees, hand, &goals[hand]));
        Some((hands, self.trickles(sees, on)))
    }

    /// Looks on for the lane, if it has none.
    pub fn looks(&mut self, sees: &Sees) -> Poll<()> {
        if self.lane.is_none() {
            self.finder.turn(sees.map);
            let ways = Ways::from(Tool::Nozzle, SPREADS, NEAREST);
            self.lane = ready!(self.finder.longest(sees.map, 0, ways));
        }
        Poll::Ready(())
    }

    /// More where the pad is, if anything under it has too little and there is not much on the pad.
    fn trickles(&self, sees: &Sees, on: usize) -> i32 {
        let little = covered(&sees.under(on), Tool::Nozzle.reach())
            .any(|(row, column)| sees.had.at(row, column).lotion < ENOUGH);
        if little && sees.had.on_pad[on] <= LOAD / 4 && sees.had.pumped < ALL {
            TRICKLES
        } else {
            0
        }
    }

    /// Whether every patch along this side has so much, but for those that the rim only grazes.
    fn has(&self, sees: &Sees, lane: &Lane, least: i32) -> bool {
        covered(
            &lane.area(sees.map, SIDES[self.side]),
            Tool::Nozzle.reach() * 3 / 4,
        )
        .all(|(row, column)| sees.had.at(row, column).lotion >= least)
    }

    /// On to the other side.
    fn goes_on(&mut self) {
        self.side += 1;
        (self.loaded, self.poured) = (false, 0);
        self.strokes = 0;
    }
}

/// How hard and how fast the towels go.
const WIPES: i32 = 8_000;
const WIPING: u32 = 50_000;
/// A patch is dry that has less than one part in so many of what the wettest had when the towels
/// began. The guard reckons that lotion soaks in fast, so late in a massage it takes them all for
/// nearly dry, and they are not. What it has of each against the others stays right.
const DRY: i32 = 10;
/// How far inside its rim a towel has a patch well under it, and how far just so, though it stops a
/// millimetre short, in micrometres. The guard's account takes for dry whatever it gets to, but the
/// patches there are 2 cm and lie only roughly on the person.
const WELL: i32 = 10_000;
const JUST: i32 = 2_000;
/// How far out from the spine the towels go, and by what steps, in micrometres.
const OUT: (i32, i32) = (40_000, 160_000);
const BY: i32 = 5_000;

pub struct Wipe {
    /// Which patches had lotion when it began and have not been well under a towel since: a bit for
    /// each column.
    wet: Option<[u32; ROWS]>,
    /// A patch with less than this is dry, in nanolitres.
    dry: i32,
    /// The way they are on, and whether they have come to where it begins.
    lane: Option<Lane>,
    finder: Finder,
    goes: bool,
    up: bool,
    /// Back over it once more, since the person asked.
    more: bool,
    over: bool,
    refused: Refused,
}

impl Default for Wipe {
    fn default() -> Self {
        Self::new()
    }
}

impl Wipe {
    pub const fn new() -> Self {
        Self {
            wet: None,
            dry: 0,
            lane: None,
            finder: Finder::new(),
            goes: false,
            up: true,
            more: false,
            over: false,
            refused: Refused::new(),
        }
    }

    pub fn next(&mut self) {
        self.over = true;
    }

    pub fn more(&mut self) {
        self.more = true;
    }

    /// Where both hands are to be now, or `None` once it is over.
    pub fn turn(&mut self, sees: &Sees) -> Option<[HandWanted; HANDS]> {
        match self.refused.turn(sees, self.lane.is_none()) {
            Refusal::Begins => (self.lane, self.finder) = (None, Finder::new()),
            Refusal::Enough => self.over = true,
            Refusal::Goes | Refusal::None => {}
        }
        let looks = self.looks(sees);
        if self.over {
            return None;
        }
        if looks.is_pending() {
            return Some(both::rest(sees));
        }
        let lane = self.lane?;
        let goals = |up: bool| {
            [0, 1].map(|hand| Goal {
                tool: Tool::Towel,
                along: if up { lane.along.1 } else { lane.along.0 },
                across: sees.map.lines().middle + SIDES[hand] * lane.out,
                press: WIPES,
                speed: WIPING,
                slow: 0,
            })
        };
        let to = goals(if self.goes { self.up } else { !self.up });
        if both::are_there(sees, &to) {
            if !self.goes {
                self.goes = true;
            } else if core::mem::take(&mut self.more) {
                self.up = !self.up;
            } else {
                self.lane = None;
            }
        }
        Some(both::come(sees, &to))
    }

    /// Looks on for the next way, if it is on none: the one that has the most of what is left well
    /// under the towels, on both sides together, from its nearer end. Once there is none, the rim
    /// gets to what it can. Each way leaves less, so there is an end to them.
    pub fn looks(&mut self, sees: &Sees) -> Poll<()> {
        const { assert!(COLUMNS <= 32) };
        if self.lane.is_some() || self.over {
            return Poll::Ready(());
        }
        if self.wet.is_none() {
            let patches = (0..ROWS).flat_map(|row| (0..COLUMNS).map(move |column| (row, column)));
            let most = patches.map(|(row, column)| sees.had.at(row, column).lotion);
            self.dry = (most.max().unwrap_or(0) / DRY).max(1);
        }
        let dry = self.dry;
        let lotion = |(row, column): (usize, usize)| sees.had.at(row, column).lotion >= dry;
        let wet = self.wet.get_or_insert_with(|| {
            from_fn(|row| {
                let columns = (0..COLUMNS).filter(|column| lotion((row, *column)));
                columns.fold(0, |bits, column| bits | 1 << column)
            })
        });
        let under = |lane: &Lane, inside: i32| {
            SIDES
                .map(|side| covered(&lane.area(sees.map, side), Tool::Towel.reach() - inside))
                .into_iter()
                .flatten()
        };
        // The further out of two that have as much.
        let worth = |left: usize, lane: &Lane| {
            let left = i32::try_from(left).ok().filter(|left| *left > 0)?;
            Some(left * 1_000 + lane.out / 1_000)
        };
        let ways = Ways {
            tool: Tool::Towel,
            press: WIPES,
            out: OUT,
            by: BY,
        };
        self.finder.turn(sees.map);
        let well = |lane: &Lane| {
            let is_left = |(row, column): &(usize, usize)| wet[*row] >> column & 1 == 1;
            worth(under(lane, WELL).filter(is_left).count(), lane)
        };
        self.lane = ready!(self.finder.best(sees.map, 0, ways, well));
        if let Some(lane) = &self.lane {
            under(lane, WELL).for_each(|(row, column)| wet[row] &= !(1 << column));
        } else {
            let just = |lane: &Lane| {
                let is_left = |patch: &(usize, usize)| lotion(*patch);
                worth(under(lane, JUST).filter(is_left).count(), lane)
            };
            self.lane = ready!(self.finder.best(sees.map, 1, ways, just));
        }
        self.finder = Finder::new();
        self.over = self.lane.is_none();
        if let Some(lane) = self.lane {
            let at = sees.along(0);
            self.up = at - lane.along.0 < lane.along.1 - at;
        }
        self.goes = false;
        Poll::Ready(())
    }
}
