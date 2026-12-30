//! The pretend table: the machine's end of the dock ([`tentzhen_dock::machine`]) with two hands
//! that are numbers. Every number of its own is made up.
//!
//! **It lets go by itself.** When a run ends, for whatever reason, each hand goes through one order
//! that no message can change:
//!
//! 1. the cup's vent opens and the squeezing pads open, each by a spring; the press goes to none;
//!    and the pump, the vacuum, the vibration and the heaters go off;
//! 2. it waits, slack, until the cup holds no more. Two gauges say so, and beside them the suction
//!    itself holds a latch on the lift, so that with no gauge, no program and no power it still
//!    can't pull a cup off;
//! 3. a weight carries it straight up;
//! 4. it goes to its place, sideways first and then along: only with power, no fault, and the relay
//!    not tripped.
//!
//! It is quick, but when a target only ran out: then the press goes to none over [`GENTLE`].
//!
//! **A hard squeeze of the bulb, or a leak in it, trips a relay** that cuts the power to all that
//! moves. That, a power cut and a fault each last until a person puts them right
//! ([`Table::reset`]), and until then nothing but the first three steps happens.

use tentzhen_dock::machine::{End, Sees};
use tentzhen_dock::{Aim, Ended, Message};

use crate::body::{Body, Place, Point, TICK, Touch, WET};
use crate::parts::{
    Felt, HAND, HANDS, HandFelt, HandWanted, KIND, LONGEST, PARKED, PARTS, READ, SET, Tool, Wanted,
    things,
};

/// The table looks and drives this often, in milliseconds.
pub const STEP: i32 = 2;
/// How long the press takes to go to none when a target only ran out, in milliseconds.
pub const GENTLE: i32 = 2_000;
/// How long it waits for a cup to let go before it calls someone, in milliseconds.
pub const CALLS: i32 = 10_000;

/// The bulb: at rest, squeezed lightly, and the least that is a hard squeeze. Under [`LEAK`] it
/// has a hole in it. In pascals.
pub const RESTING: i32 = 2_000;
pub const LIGHT: i32 = 6_000;
pub const HARD: i32 = 15_000;
pub const LEAK: i32 = 500;

/// What is wrong, as a Status says it.
pub mod fault {
    pub const POWER: u16 = 1;
    /// The two gauges of a cup's suction don't agree.
    pub const SUCTION: u16 = 2;
    /// A tool's heater and its face don't.
    pub const WARMTH: u16 = 3;
    /// Something touches a hand that isn't its tool's to touch.
    pub const ARM: u16 = 4;
    /// How hard the hands press isn't what the table's feet feel, or the person has got off.
    pub const WEIGHT: u16 = 5;
}

/// How far over the skin a hand has to be to change its tool, in micrometres.
const CLEAR: i32 = 60_000;
/// How far the skin gives before a cup that holds has pulled the hand's lift up short.
const GIVES: i32 = 5_000;
/// The most that two pads squeeze with and still let go of skin, in thousandths of a newton.
const HELD: i32 = 2_000;
/// The least suction that holds the lift's latch, in pascals, and the least the gauges call some.
const HOLDS: i32 = 1_000;
/// What a cup has whose rim lets air in, in pascals.
const LEAKS: i32 = 800;
/// The hardest a hand can press, whatever it is told: its motor is no stronger.
const STALLS: i32 = 120_000;
/// A vacuum past this is let out by a valve, and a heater past this cut off by a switch, both with
/// no program.
const RELIEF: i32 = 42_000;
const CUTS: i64 = 46_000_000;
/// The most lotion a tool carries, in nanolitres. What more comes drips.
const CARRIES: i32 = 5_000_000;
/// How warm tools are kept, and the room, in millionths of a degree.
const KEPT: i64 = 35_000_000;
const ROOM: i64 = 24_000_000;

// Where each of a hand's parts is in its list: `parts::HAND`.
const ALONG: usize = 0;
const ACROSS: usize = 1;
const HEIGHT: usize = 2;
const NOD: usize = 3;
const ROLL: usize = 4;
const PRESS: usize = 5;
const TWIST: usize = 6;
const SQUEEZE: usize = 7;
const SUCTION: usize = 10;

/// What a test breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Wrong {
    /// A reading, by its place among the table's parts, that stays at one value.
    pub reading: Option<(usize, i32)>,
    /// A vent that lotion has clogged: it opens and nothing gets in.
    pub vent: bool,
    /// Which hand's cup has a rim that lets air in, as over hair, so that it hardly holds.
    pub rims: [bool; 2],
    /// Heaters that stay on, and the switch that would cut them off, stuck.
    pub heaters: bool,
    pub cut_off: bool,
    /// A vacuum that draws on, and the valve that would let it out, stuck.
    pub vacuum: bool,
    pub relief: bool,
    /// Latches that don't hold.
    pub latch: bool,
    /// Lifts that have seized: a hand stays at the height it has.
    pub lift: bool,
}

/// One hand, as it is: not as its sensors say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hand {
    /// Where, how far or how much each part is that goes at a speed.
    at: [i32; SET],
    /// For each, the thousandths it is owed.
    owed: [u32; SET],
    /// How hard it is to press now, on its way to what is asked for.
    set: i32,
    pub vibration: i32,
    pub vent: bool,
    pub tool: Tool,
    pub light: bool,
    /// Milliseconds until its new tool is on.
    changing: i32,
    next: Tool,
    /// The heater's warmth and that of the tool's face, in millionths of a degree.
    heater: i64,
    face: i64,
    /// Lotion on the tool, in nanolitres.
    pub lotion: i32,
    /// How hard it presses, in thousandths of a newton.
    pub force: i32,
    /// How fast it goes along the skin, in micrometres each second, and how fast it turns, in
    /// thousandths of a degree.
    pub speed: i32,
    pub turning: i32,
    /// For how long it has been off the skin, in milliseconds.
    off: i32,
    pub sideways: i32,
    /// Its pads have closed on skin and hold it, on them or lifted a little.
    pub grips: bool,
    /// Something touches it that isn't its tool's to touch.
    pub arm: bool,
    /// The most suction a cup of its held when it was pulled off, in pascals.
    pub torn: i32,
}

impl Hand {
    fn new(hand: usize) -> Self {
        let mut at = [0; SET];
        (at[ALONG], at[ACROSS], at[HEIGHT]) = PARKED[hand];
        Self {
            at,
            owed: [0; SET],
            set: 0,
            vibration: 0,
            vent: true,
            tool: Tool::Broad,
            light: false,
            changing: 0,
            next: Tool::Broad,
            heater: KEPT,
            face: KEPT,
            lotion: 0,
            force: 0,
            speed: 0,
            turning: 0,
            off: 0,
            sideways: 0,
            grips: false,
            arm: false,
            torn: 0,
        }
    }

    pub fn along(&self) -> i32 {
        self.at[ALONG]
    }

    pub fn across(&self) -> i32 {
        self.at[ACROSS]
    }

    pub fn height(&self) -> i32 {
        self.at[HEIGHT]
    }

    pub fn squeeze(&self) -> i32 {
        self.at[SQUEEZE]
    }

    pub fn suction(&self) -> i32 {
        self.at[SUCTION]
    }

    pub fn point(&self, body: &Body) -> Point {
        body.point(self.along(), self.across())
    }

    /// Whether its tool is on fast.
    pub fn locked(&self) -> bool {
        self.changing == 0
    }

    /// The warmth of what touches the skin, in thousandths of a degree.
    pub fn face(&self) -> i32 {
        i32::try_from(self.face / 1_000).unwrap_or(i32::MAX)
    }

    pub fn touches(&self) -> bool {
        self.force > 0 || self.suction() > 0 || self.grips
    }

    /// Whether its tool lies on its edge: it leans more than a little from how the skin does.
    pub fn on_edge(&self, body: &Body) -> bool {
        let off = self.at[ROLL].abs_diff(body.lean(self.point(body)));
        self.tool != Tool::Tip && off.max(self.at[NOD].unsigned_abs()) > 8_000
    }

    /// How much of its tool touches, in square millimetres.
    pub fn area(&self, body: &Body) -> u32 {
        if self.on_edge(body) {
            500
        } else {
            self.tool.area()
        }
    }

    /// Takes one part toward a place, at a speed, for a step.
    fn go(&mut self, part: usize, aim: Aim) {
        self.owed[part] += aim.fastest * STEP.unsigned_abs();
        let step = i32::try_from(self.owed[part] / 1_000).unwrap_or(0);
        self.owed[part] %= 1_000;
        let at = self.at[part];
        self.at[part] = at + (aim.to - at).clamp(-step, step);
    }

    /// The same of how hard it is to press.
    fn go_press(&mut self, aim: Aim) {
        self.owed[PRESS] += aim.fastest * STEP.unsigned_abs();
        let step = i32::try_from(self.owed[PRESS] / 1_000).unwrap_or(0);
        self.owed[PRESS] %= 1_000;
        self.set += (aim.to - self.set).clamp(-step, step);
    }

    /// Goes up or down for a step. It goes no lower than `lowest`, and on the skin it goes as far
    /// as makes it press as hard as it is set to, by what `felt` says. A cup that holds keeps it
    /// down by its latch.
    fn settle(&mut self, body: &Body, lowest: i32, fastest: u32, felt: i32, wrong: &Wrong) {
        let point = self.point(body);
        let (skin, firm) = (body.height(point), body.firm(point));
        let at = self.at[HEIGHT];
        let step = i32::try_from(fastest * STEP.unsigned_abs() / 1_000).unwrap_or(0);
        let mut to = if at <= skin {
            // Up at 400 mm each second at the most, and down at 100, or 40 when it has just come.
            let down = if self.off == 0 { 100 } else { 40 };
            at - deep(self.set - felt, firm).clamp(-400 * STEP, down * STEP)
        } else {
            // Within 30 mm of the skin it is slow.
            let step = if at - skin < 30_000 {
                step.min(40 * STEP)
            } else {
                step
            };
            (at - step).max(skin - deep(self.set, firm))
        };
        to = to.max(at.saturating_add(step).min(lowest));
        if !wrong.latch && self.suction() > HOLDS {
            to = to.min(skin + GIVES);
        }
        if wrong.lift {
            to = at;
        }
        let force = i64::from((skin - to).max(0)) * i64::from(firm) / 1_000;
        self.force = i32::try_from(force).unwrap_or(STALLS).min(STALLS);
        if self.force == STALLS {
            to = skin - deep(STALLS, firm);
        }
        self.off = if self.force > 0 {
            0
        } else {
            self.off.saturating_add(STEP)
        };
        self.at[HEIGHT] = to;
    }

    /// The heater, the tool's face and the suction, for a step. `warmth` is what the heater is set
    /// to, and `vacuum` what the pump draws down to and how fast.
    fn change(&mut self, body: &Body, warmth: i32, vacuum: Aim, wrong: &Wrong) {
        let step = i64::from(STEP);
        let set = i64::from(warmth) * 1_000;
        if (self.heater < set || wrong.heaters) && (self.heater < CUTS || wrong.cut_off) {
            self.heater += 500 * step;
        } else {
            self.heater -= (self.heater - ROOM) * step / 60_000;
        }
        self.face += (self.heater - self.face) * step / 5_000;

        let sealed = self.tool == Tool::Cup
            && self.at[HEIGHT] <= body.height(self.point(body)) + GIVES
            && !self.on_edge(body);
        if !sealed {
            self.torn = self.torn.max(self.at[SUCTION]);
            self.at[SUCTION] = 0;
        } else if self.vent {
            // It lets go in about half a second, unless it is clogged.
            if !wrong.vent {
                self.at[SUCTION] -= self.at[SUCTION] * STEP / 100 + 1;
                self.at[SUCTION] = self.at[SUCTION].max(0);
            }
        } else {
            let on = Aim {
                to: 100_000,
                fastest: 10_000,
            };
            self.go(SUCTION, if wrong.vacuum { on } else { vacuum });
            if !wrong.relief {
                self.at[SUCTION] = self.at[SUCTION].min(RELIEF);
            }
        }
    }

    fn parked(&self, hand: usize) -> bool {
        (self.at[ALONG], self.at[ACROSS], self.at[HEIGHT]) == PARKED[hand] && !self.touches()
    }
}

/// How far the table is with letting go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Letting {
    gentle: bool,
    /// For how long, in milliseconds.
    since: i32,
    /// How hard each hand was set to press.
    from: [i32; HANDS],
}

pub struct Table {
    end: End,
    pub hands: [Hand; HANDS],
    now: u64,
    /// The dock's one wire is open.
    pub open: bool,
    pub power: bool,
    /// The relay the bulb trips.
    tripped: bool,
    bulb: i32,
    fault: u16,
    letting: Option<Letting>,
    /// Someone is called: a cup won't let go.
    pub calls: bool,
    /// The table's warmth and the lotion's, in millionths of a degree, and the lotion left, in
    /// nanolitres.
    warm: i64,
    lotion_warm: i64,
    lotion_left: i64,
    pumping: i32,
    /// What the feet felt when no hand pressed, and whether that is to be felt anew.
    bare: i32,
    anew: bool,
    /// For how long each two readings have not agreed, in milliseconds.
    apart: [i32; 3],
    pub wrong: Wrong,
}

impl Table {
    /// A table that has just been switched on, with its hands at their sides. `number` is
    /// [`End::new`]'s.
    pub fn new(number: u32) -> Self {
        Self {
            end: End::new(KIND, 301, LONGEST, things(), number),
            hands: [Hand::new(0), Hand::new(1)],
            now: 0,
            open: false,
            power: true,
            tripped: false,
            bulb: RESTING,
            fault: 0,
            letting: None,
            calls: false,
            warm: ROOM,
            lotion_warm: ROOM,
            lotion_left: 200_000_000,
            pumping: 0,
            bare: 0,
            anew: false,
            apart: [0; 3],
            wrong: Wrong::default(),
        }
    }

    /// The bulb is squeezed this hard, in pascals. A hard squeeze, or a leak, trips the relay.
    pub fn squeezed(&mut self, bulb: i32) {
        self.bulb = bulb;
        self.tripped |= !(LEAK..HARD).contains(&bulb);
    }

    /// A person has seen to what was wrong, and says the hands may go to their places. It does
    /// nothing while the bulb is still squeezed, and what is still wrong is found again. Whoever
    /// lay there may have left since, so the weight is taken as it is now.
    pub fn reset(&mut self) {
        if (LEAK..HARD).contains(&self.bulb) {
            (self.tripped, self.fault, self.apart) = (false, 0, [0; 3]);
            self.anew = true;
        }
    }

    /// The cord that frees both cups from their hands.
    pub fn pulls_the_cord(&mut self) {
        for hand in &mut self.hands {
            hand.at[SUCTION] = 0;
        }
        self.calls = false;
    }

    /// How warm the table's top is, in thousandths of a degree.
    pub fn warm(&self) -> i32 {
        i32::try_from(self.warm / 1_000).unwrap_or(0)
    }

    pub fn lotion_warm(&self) -> i32 {
        i32::try_from(self.lotion_warm / 1_000).unwrap_or(0)
    }

    /// How warm what a hand touches the skin with is: its tool's face, or the lotion on it.
    pub fn touch_warmth(&self, hand: &Hand) -> i32 {
        if hand.tool == Tool::Nozzle && hand.lotion > WET {
            self.lotion_warm()
        } else {
            hand.face()
        }
    }

    pub fn fault(&self) -> u16 {
        self.fault
    }

    /// How long it has been letting go, in milliseconds, and whether gently. `None` while it is
    /// driven, and once its hands are in their places.
    pub fn letting(&self) -> Option<(i32, bool)> {
        self.letting.map(|letting| (letting.since, letting.gentle))
    }

    /// Whether both hands are in their places.
    pub fn parked(&self) -> bool {
        let [one, other] = &self.hands;
        one.parked(0) && other.parked(1)
    }

    /// What its sensors say.
    pub fn felt(&self, body: &Body) -> Felt {
        let (weight, along, across) = body.weight();
        // Its feet are 1.8 m apart one way and 0.6 the other. What a hand presses with is added,
        // since the hands stand on the floor.
        let mut feet = [0; 4];
        let hands = self
            .hands
            .iter()
            .map(|h| (h.force, h.along(), h.across()))
            .filter(|(force, ..)| *force > 0);
        for (weight, along, across) in hands.chain([(weight, along, across)]) {
            let head = i64::from(along + 800_000).clamp(0, 1_800_000);
            let left = i64::from(across + 300_000).clamp(0, 600_000);
            let share = |a: i64, b: i64| {
                i32::try_from(i64::from(weight) * a / 1_800_000 * b / 600_000).unwrap_or(0)
            };
            feet[0] += share(1_800_000 - head, 600_000 - left);
            feet[1] += share(1_800_000 - head, left);
            feet[2] += share(head, 600_000 - left);
            feet[3] += share(head, left);
        }
        let felt = Felt {
            hands: self.hands.map(|hand| {
                let point = hand.point(body);
                HandFelt {
                    along: hand.at[ALONG],
                    across: hand.at[ACROSS],
                    height: hand.at[HEIGHT],
                    nod: hand.at[NOD],
                    roll: hand.at[ROLL],
                    press: hand.force,
                    twist: hand.at[TWIST],
                    squeeze: hand.at[SQUEEZE],
                    vibration: hand.vibration,
                    warmth: i32::try_from(hand.heater / 1_000).unwrap_or(0),
                    suction: hand.at[SUCTION],
                    vent: hand.vent.into(),
                    tool: hand.tool.number(),
                    light: hand.light.into(),
                    distance: (hand.at[HEIGHT] - body.height(point)).max(0),
                    locked: hand.locked().into(),
                    suction_again: hand.at[SUCTION],
                    face: hand.face(),
                    skin: body.warmth(point),
                    sideways: hand.sideways,
                    arm: hand.arm.into(),
                }
            }),
            table: self.warm(),
            lotion: self.lotion_warm(),
            pump: self.pumping,
            lotion_left: i32::try_from(self.lotion_left / 1_000).unwrap_or(0),
            feet,
            bulb: self.bulb,
        };
        match self.wrong.reading {
            Some((part, value)) if part < PARTS => {
                let mut all = felt.all();
                all[part] = value;
                Felt::of_all(&all)
            }
            _ => felt,
        }
    }

    fn sees(&self, felt: &Felt) -> Sees {
        Sees {
            now: self.now,
            button: self.tripped,
            open: self.open,
            fault: self.fault,
            still: self.parked(),
            readings: felt.readings(),
        }
    }

    /// Hears a message, if its wire is closed, and gives the answer.
    pub fn hear(&mut self, body: &Body, message: &Message) -> Option<Message> {
        if self.open || !self.power {
            return None;
        }
        if let (Message::Stop { .. }, Some(letting)) = (message, &mut self.letting) {
            letting.gentle = false;
        }
        let sees = self.sees(&self.felt(body));
        self.end.hear(&sees, message)
    }

    /// Goes on for a step: looks, drives or lets go, and touches the body.
    pub fn step(&mut self, body: &mut Body) {
        self.now += u64::from(STEP.unsigned_abs());
        let felt = self.felt(body);
        self.agrees(&felt);
        let sees = self.sees(&felt);
        let aims = self.end.look(&sees).copied();
        let wanted = aims.as_ref().and_then(Wanted::of);
        match &wanted {
            Some(wanted) => {
                (self.letting, self.calls) = (None, false);
                self.drive(body, wanted, &felt);
            }
            None => self.lets_go(body, &felt),
        }
        let still = i32::try_from(self.now % u64::from(TICK.unsigned_abs())).unwrap_or(0);
        let shared = wanted.map_or([0; 3], |w| [w.table, w.lotion, w.pump]);
        self.shared(body, shared);
        let warm = [0, 1].map(|hand| self.touch_warmth(&self.hands[hand]));
        for ((hand, warm), leaks) in self.hands.iter_mut().zip(warm).zip(self.wrong.rims) {
            if leaks {
                hand.at[SUCTION] = hand.at[SUCTION].min(LEAKS);
            }
            hand.touch(body, warm, still == 0);
        }
    }

    /// Whether each two readings that should agree do. Two that don't, for a time, are a fault.
    fn agrees(&mut self, felt: &Felt) {
        let feet: i32 = felt.feet.iter().sum();
        let press: i32 = felt.hands.iter().map(|hand| hand.press).sum();
        if self.parked() || core::mem::take(&mut self.anew) {
            self.bare = feet;
        }
        let any = |apart: fn(&HandFelt) -> bool| felt.hands.iter().any(apart);
        let suction = any(|hand| hand.suction.abs_diff(hand.suction_again) > 5_000);
        let warmth = any(|hand| hand.warmth.abs_diff(hand.face) > 8_000);
        let weight = (feet - self.bare).abs_diff(press) > 12_000;
        let long = [
            (suction, 100, fault::SUCTION),
            (warmth, 1_000, fault::WARMTH),
            (weight, 24, fault::WEIGHT),
        ];
        let mut found = 0;
        for ((apart, most, number), since) in long.into_iter().zip(&mut self.apart) {
            *since = if apart { *since + STEP } else { 0 };
            if *since > most {
                found = number;
            }
        }
        if any(|hand| hand.arm != 0) {
            found = fault::ARM;
        }
        if !self.power {
            found = fault::POWER;
        }
        // The first stays until a person has seen to it.
        if self.fault == 0 {
            self.fault = found;
        }
    }

    /// One step toward what is wanted.
    fn drive(&mut self, body: &Body, wanted: &Wanted, felt: &Felt) {
        for ((hand, wanted), felt) in self.hands.iter_mut().zip(&wanted.hands).zip(&felt.hands) {
            hand.drive(body, wanted, felt, &self.wrong);
        }
    }

    /// One step of letting go.
    fn lets_go(&mut self, body: &Body, felt: &Felt) {
        if self.parked() {
            self.letting = None;
            return;
        }
        let moves = !self.tripped && self.fault == 0;
        // A hand that is over the person has nothing to let go of, and must not come down to them.
        let from = self
            .hands
            .map(|hand| if hand.force > 0 { hand.set } else { 0 });
        let letting = self.letting.get_or_insert(Letting {
            gentle: true,
            since: 0,
            from,
        });
        letting.gentle &= moves && !self.open && self.end.ended() == Ended::RanOut;
        letting.since = letting.since.saturating_add(STEP);
        let Letting {
            gentle,
            since,
            from,
        } = *letting;
        let mut holds = false;
        for (index, hand) in self.hands.iter_mut().enumerate() {
            let felt = &felt.hands[index];
            let left = if gentle { (GENTLE - since).max(0) } else { 0 };
            let press = i64::from(from[index]) * i64::from(left) / i64::from(GENTLE);
            hand.set = hand.set.min(i32::try_from(press).unwrap_or(0));
            let some = felt.suction.max(felt.suction_again) > HOLDS;
            holds |= some;
            // With a fault, which may be a gauge's, or no power, the latch alone holds it.
            let up = hand.set == 0 && !(some && moves);
            hand.lets_go(body, index, felt, &self.wrong, up, moves);
        }
        self.calls = holds && since > CALLS;
    }

    /// What the hands share, for a step.
    fn shared(&mut self, body: &mut Body, [table, lotion, pump]: [i32; 3]) {
        let step = i64::from(STEP);
        for (warm, set) in [(&mut self.warm, table), (&mut self.lotion_warm, lotion)] {
            if *warm < i64::from(set) * 1_000 {
                *warm += 100 * step;
            } else {
                *warm -= (*warm - ROOM) * step / 300_000;
            }
        }
        // It comes out only through the pad that is made for it.
        let through = self
            .hands
            .iter_mut()
            .find(|hand| hand.tool == Tool::Nozzle && hand.locked());
        self.pumping = 0;
        if let Some(hand) = through
            && pump > 0
            && self.lotion_left > 0
        {
            self.pumping = pump;
            let flow = pump * STEP;
            self.lotion_left -= i64::from(flow);
            hand.lotion += flow;
            body.spilled += i64::from((hand.lotion - CARRIES).max(0));
            hand.lotion = hand.lotion.min(CARRIES);
        }
    }
}

impl Hand {
    /// One step toward what is wanted of it.
    fn drive(&mut self, body: &Body, wanted: &HandWanted, felt: &HandFelt, wrong: &Wrong) {
        let (along, across, twist) = (self.at[ALONG], self.at[ACROSS], self.at[TWIST]);
        self.go(ALONG, wanted.along);
        self.go(ACROSS, wanted.across);
        self.go(NOD, wanted.nod);
        self.go(ROLL, wanted.roll);
        self.go(TWIST, wanted.twist);
        self.moved(along, across, twist);
        self.go_press(wanted.press);
        if self.tool == Tool::Pads {
            self.go(SQUEEZE, wanted.squeeze);
        }
        (self.vibration, self.vent) = (wanted.vibration, wanted.vent);
        self.light = wanted.light;

        let skin = body.height(self.point(body));
        let mut lowest = wanted.height.to;
        if self.changing > 0 {
            lowest = lowest.max(skin + CLEAR);
            self.changes();
        } else if wanted.tool != self.tool && self.at[HEIGHT] > skin + CLEAR {
            (self.changing, self.next) = (3_000, wanted.tool);
            self.at[SQUEEZE] = 0;
        }
        self.settle(body, lowest, wanted.height.fastest, felt.press, wrong);
        self.change(body, wanted.warmth, wanted.suction, wrong);
    }

    /// One step of letting go. `up` is whether its weight may carry it up now, and `moves` whether
    /// its motors may move it once it is.
    fn lets_go(
        &mut self,
        body: &Body,
        index: usize,
        felt: &HandFelt,
        wrong: &Wrong,
        up: bool,
        moves: bool,
    ) {
        (self.vent, self.vibration, self.light) = (true, 0, true);
        self.at[SQUEEZE] = (self.at[SQUEEZE] - 500 * STEP).max(0);
        let (along, across, twist) = (self.at[ALONG], self.at[ACROSS], self.at[TWIST]);
        let (side, over, top) = PARKED[index];
        if moves && self.at[HEIGHT] == top {
            let slow = |to| Aim {
                to,
                fastest: 200_000,
            };
            // To its side first, and only then along it: two hands that were left on one side would
            // meet on the straight way.
            self.go(ACROSS, slow(over));
            if self.at[ACROSS] == over {
                self.go(ALONG, slow(side));
            }
            for part in [NOD, ROLL, TWIST] {
                let to = Aim {
                    to: 0,
                    fastest: 60_000,
                };
                self.go(part, to);
            }
        }
        self.moved(along, across, twist);
        // It is off the body, and finishes.
        self.changes();
        let lowest = if up { top } else { 0 };
        self.settle(body, lowest, 150_000, felt.press, wrong);
        let off = Aim { to: 0, fastest: 0 };
        self.change(body, 0, off, wrong);
    }

    /// Goes on changing its tool, if it is, for a step. The new one is warm and has no lotion on
    /// it.
    fn changes(&mut self) {
        if self.changing > 0 {
            self.changing -= STEP;
            if self.changing == 0 {
                self.tool = self.next;
                (self.heater, self.face, self.lotion) = (KEPT, KEPT, 0);
            }
        }
    }

    /// How fast it went and turned in this step.
    fn moved(&mut self, along: i32, across: i32, twist: i32) {
        let up = i64::from(self.at[ALONG] - along);
        let out = i64::from(self.at[ACROSS] - across);
        let far = (up * up + out * out).isqrt();
        self.speed = i32::try_from(far).unwrap_or(0) * 1_000 / STEP;
        self.turning = (self.at[TWIST] - twist).abs() * 1_000 / STEP;
    }

    /// What touching does: to the skin once a tick, and to the hand.
    fn touch(&mut self, body: &mut Body, warm: i32, now: bool) {
        let point = self.point(body);
        // A hand or an elbow of the person's, in the way.
        self.arm = body.reaching.is_some_and(|there| {
            let near = |a: i32, b: i32| a.abs_diff(b) < self.tool.reach().unsigned_abs() + 60_000;
            near(there.up, point.up)
                && near(there.out, point.out)
                && self.at[HEIGHT] < body.height(there) + 80_000
        });
        self.sideways = 0;
        self.grips = self.squeeze() > HELD && (self.grips || self.force > 0);
        if !self.touches() || body.place(point) == Place::Off {
            return;
        }
        if now {
            let touch = Touch {
                point,
                reach: self.tool.reach(),
                warm,
            };
            body.touched(&touch, &mut self.lotion);
            if self.tool == Tool::Towel {
                self.lotion = 0;
            }
        }
        if self.speed > 5_000 || self.turning > 20_000 {
            // How hard the skin holds on, in thousandths of how hard it is pressed.
            let grips = match self.tool {
                Tool::Roller => 50,
                _ if body.is_wet(point, self.tool.reach()) => 80,
                Tool::Towel => 250,
                _ => 500,
            };
            let holds = i64::from(self.at[SUCTION]) * i64::from(self.tool.area()) / 1_000;
            // Each of the two pads holds on to the skin between them.
            let squeezed = if self.grips { 2 * self.squeeze() } else { 0 };
            let pressed = i64::from(self.force + squeezed) + holds;
            self.sideways = i32::try_from(pressed * grips / 1_000).unwrap_or(i32::MAX);
        }
    }
}

// The two lists the table's parts are written in have the same order: `parts::HAND` and the names
// above.
const _: () = {
    use tentzhen_dock::Unit;
    assert!(HAND.len() == SET + READ);
    assert!(matches!(HAND[PRESS].unit, Unit::Millinewton));
    assert!(matches!(HAND[TWIST].unit, Unit::Millidegree));
    assert!(matches!(HAND[SQUEEZE].unit, Unit::Millinewton));
    assert!(matches!(HAND[SUCTION].unit, Unit::Pascal));
};

/// How far in a force presses, in micrometres, where the body pushes back with so many newtons for
/// each metre.
fn deep(force: i32, firm: i32) -> i32 {
    i32::try_from(i64::from(force) * 1_000 / i64::from(firm)).unwrap_or(0)
}
