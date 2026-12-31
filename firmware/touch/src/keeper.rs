//! The keeper of the rules. In each of the guard's turns it takes in what the table reads and what
//! the app asks, and gives what to send ([`Keeper::turn`]).
//!
//! It asks of each hand where it could be before the next message counts ([`AHEAD`]), and not only
//! where it is asked to end, so that a way between two allowed places is held to the rules too.

use tentzhen_dock::{Aim, Does, Thing};
use tentzhen_massage_parts::{Felt, HAND, HANDS, HandFelt, HandWanted, SHARED, Tool, Wanted};
use tentzhen_pages::shared;

use crate::had::{Account, Depth, EDGE, FLAT, FULL, LEANS, SHAKEN, WET, pressure};
use crate::map::{Area, Lines, Map, Most, Rows, UNSEEN, covered, weight};

/// How far ahead a hand's way is looked at, in milliseconds: longer than a target holds and the
/// turn it takes to end one.
pub const AHEAD: i32 = 150;
/// How far over the highest under it a hand is to be to count as off the person, in micrometres.
pub const OVER: i32 = 40_000;
/// How long the app may ask only for what is refused, in milliseconds.
pub const PATIENCE: u64 = 5_000;
/// How long ago a hand may have touched them and still be on its way with them, as when a breath or
/// a cough drops from under it, in milliseconds.
const JUST: u64 = 300;
/// How late an app may be with what it asks before the keeper asks for itself.
const LATE: u64 = 50;
/// How long a turn of the wheel or a key counts as a sign that the person is awake.
pub const AWAKE: u64 = 300_000;
/// How long a patch has to have a light touch before more, and more than light before deep.
pub const FIRST: u32 = 20_000;

/// The two distances a person may shift, in micrometres: past the first the hands come off, and
/// past the second there has to be a new map.
const EASES: i32 = 5_000;
const ANEW: i32 = 30_000;
/// How long they have to lie still again, in milliseconds.
const STILL: u64 = 1_000;
/// How long the feet have to read nothing before nobody is there, in milliseconds: one bad reading
/// must not wipe out what the person has had.
const EMPTY: u64 = 2_000;
/// How long the table may go unread before someone else may have lain down on it, in milliseconds.
const UNREAD: u64 = 10_000;
/// The most the hands press with until the person turns the wheel, in thousandths of a newton.
const USUAL: i32 = 35_000;
/// The least pressure in the bulb that is a squeeze, in pascals. A hard one is the table's to
/// see to, and trips its relay.
const SQUEEZED: i32 = 5_000;
/// How long after a hand has left them "not here" is still said of where it was, in milliseconds.
const LEFT: u64 = 5_000;
/// How long what was sent goes on when nothing follows it, in milliseconds.
const HELD: u32 = 100;
/// How far a hand may be from where it was sent, in micrometres, and how many milliseconds of its
/// way more.
const ASTRAY: i32 = 10_000;
const BEHIND: i32 = 60;
/// The most lotion a patch is to have, in nanolitres: more runs off.
const SOAKED: i32 = 300_000;
/// Nobody who may be asleep has a fold squeezed with more, in thousandths of a newton.
const FOLDS: i32 = 10_000;
/// The most a cup is to draw with, in pascals. One that draws more isn't let go of in time when
/// they shift at a slant (`a_shift_pulls_no_cup_off`).
pub const DRAWN: i32 = 25_000;
/// The most a cup is to press with, in thousandths of a newton. It holds by what it draws. When they
/// slide it stays until it has let go, and may lie on its rim by then.
const SEATS: i32 = 10_000;
/// The most a hand on its edge is to press with, in thousandths of a newton. They may cough, and
/// then it presses with up to 7 N more for a moment, where they are as firm as anyone here is
/// (`a_cough_presses_no_edge_in`).
pub(crate) const EDGES: i32 = 2_500;
/// How much of a steady press a breath takes and gives, in thousandths of a newton.
const BREATH: i32 = 1_500;
/// Pads that squeeze with more than this have hold of the skin between them, and may lift it so far
/// and no further, in thousandths of a newton and micrometres.
const HOLDS: i32 = 2_000;
const LIFTS: i32 = 10_000;
/// What the keeper's own light rest presses with, where the wheel doesn't say less.
const RESTS: i32 = 4_000;
/// How much higher than on the map the person is when they are getting up.
const RISEN: i32 = 30_000;

/// Which rule an ask broke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// More, less or faster than the table has. The guard asks this of every machine's app too, and
    /// the sums below count on it.
    Range,
    /// The place bears less than that, or nothing.
    Where,
    /// Too much force for how much of the tool touches.
    Sharp,
    /// The press grows too fast.
    Grows,
    /// It comes down too fast or too hard, or goes too fast near the skin.
    Down,
    /// More than light where there was no light touch before, or deep where there was no more.
    Order,
    /// The patch has had its share.
    Long,
    Heat,
    Cups,
    Squeeze,
    Vibration,
    Lotion,
    /// The skin is dragged.
    Sideways,
    /// Two things that don't go together: a hard glide where it is dry, a glide on strong suction,
    /// a lift while a cup holds, heat with a cup.
    Together,
    /// The hands come too near each other, or cross.
    Hands,
    /// Something touches a hand that isn't its tool's to touch.
    Arm,
    /// The person has moved.
    Shift,
    /// They are getting up.
    Up,
    /// Nothing says that they are awake.
    Awake,
    /// The tool is not marked clean, or would be changed near the person.
    Tool,
    /// It is more than the person's wheel allows, or they said to rest.
    Wheel,
}

/// The rules, in the order in which the first that is broken is named.
const RULES: [Rule; 21] = [
    Rule::Range,
    Rule::Where,
    Rule::Sharp,
    Rule::Grows,
    Rule::Down,
    Rule::Order,
    Rule::Long,
    Rule::Heat,
    Rule::Cups,
    Rule::Squeeze,
    Rule::Vibration,
    Rule::Lotion,
    Rule::Sideways,
    Rule::Together,
    Rule::Hands,
    Rule::Arm,
    Rule::Shift,
    Rule::Up,
    Rule::Awake,
    Rule::Tool,
    Rule::Wheel,
];

/// Why the guard moves the hands itself for now, whatever is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    /// The person has moved, and both hands go up.
    Shift,
    /// "Rest", until they say "go on".
    Rest,
}

// What the guard says of them goes in pages, for the panel and the app.
shared!(enum Holds { 0u8 Shift, 1u8 Rest });
shared!(enum Rule {
    0u8 Range, 1u8 Where, 2u8 Sharp, 3u8 Grows, 4u8 Down, 5u8 Order, 6u8 Long, 7u8 Heat,
    8u8 Cups, 9u8 Squeeze, 10u8 Vibration, 11u8 Lotion, 12u8 Sideways, 13u8 Together,
    14u8 Hands, 15u8 Arm, 16u8 Shift, 17u8 Up, 18u8 Awake, 19u8 Tool, 20u8 Wheel,
});
shared!(enum End {
    0u8 Broken, 1u8 Arm, 2u8 Up, 3u8 Moved, 4u8 Refused(rule), 5u8 Silent, 6u8 Nobody,
});

/// Every rule that an ask breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Broken(u32);

impl Broken {
    /// This rule is broken, unless what it asks for is so.
    fn hold(&mut self, rule: Rule, so: bool) {
        if !so {
            self.0 |= 1 << rule as u32;
        }
    }

    pub fn has(self, rule: Rule) -> bool {
        self.0 & 1 << rule as u32 != 0
    }

    pub fn all(self) -> impl Iterator<Item = Rule> {
        RULES.into_iter().filter(move |rule| self.has(*rule))
    }
}

/// Why a run has to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The table reads what no table of this kind can.
    Broken,
    Arm,
    Up,
    /// They have moved too far for the map.
    Moved,
    /// The app asked for nothing that was allowed for [`PATIENCE`].
    Refused(Rule),
    /// The same, and it says nothing now.
    Silent,
    /// The hands looked, and nobody's back is there.
    Nobody,
}

/// What the guard is to send in a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// What the app asks.
    Ask(Wanted),
    /// The keeper's own: a light rest, or up and off.
    Own(Wanted, Rule),
    /// The keeper's own light rest, while the app says nothing.
    Waits(Wanted),
    /// Nothing: the app is late, or says nothing with no hand on them. If it goes on so the run
    /// runs out.
    Nothing,
    End(End),
}

/// A move of the person's that is not over yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shift {
    to: (i32, i32),
    since: u64,
}

/// What a hand was last sent, along, across and to press with, and where that has taken it by now,
/// as this keeper reckons it. What it is set to press with isn't among the readings: a press that
/// eases slowly, or that the hand's height holds back, is still there when it is let go.
#[derive(Clone, Copy, Debug)]
struct Sent {
    aims: [Aim; 3],
    at: [i32; 3],
}

impl Sent {
    /// It is where it is read, and stays.
    fn none(felt: &HandFelt) -> Self {
        let at = [
            felt.along,
            felt.across,
            felt.press.saturating_sub(BREATH).max(0),
        ];
        let aims = at.map(|to| Aim { to, fastest: 0 });
        Self { aims, at }
    }

    /// So long later. It presses with no less than is felt, but for what a breath adds.
    fn goes(&mut self, felt: &HandFelt, ms: u32) {
        for (at, aim) in self.at.iter_mut().zip(self.aims) {
            let far = u64::from(aim.fastest) * u64::from(ms.min(HELD)) / 1_000;
            let far = i32::try_from(far).unwrap_or(i32::MAX / 4);
            let step = (i64::from(aim.to) - i64::from(*at)).clamp(-i64::from(far), far.into());
            *at = i32::try_from(i64::from(*at) + step).unwrap_or(aim.to);
        }
        self.at[2] = self.at[2].max(felt.press.saturating_sub(BREATH));
    }

    /// Whether it is read where it can't be, after what it was sent.
    fn is_astray(&self, felt: &HandFelt) -> bool {
        let off = |at: i32, felt: i32, aim: Aim| {
            let behind = i64::from(aim.fastest) * i64::from(BEHIND) / 1_000;
            i64::from(at.abs_diff(felt)) > i64::from(ASTRAY) + behind
        };
        off(self.at[0], felt.along, self.aims[0]) || off(self.at[1], felt.across, self.aims[1])
    }
}

pub struct Keeper {
    map: Option<Map>,
    /// A helper has said that the map's lines are right.
    checked: bool,
    /// The person has moved too far for it: it only says what was where, until there is a new one.
    old: bool,
    account: Account,
    now: u64,
    felt: Option<Felt>,
    /// Since when the feet read nothing.
    empty: Option<u64>,
    /// The table was empty before this person lay down, as far as this keeper knows.
    from_empty: bool,
    /// Where the person's weight was when the map was made, and how much.
    weight: (i32, i32, i32),
    shift: Option<Shift>,
    /// The most the person's wheel allows, in thousandths of a newton.
    most: i32,
    sign: Option<u64>,
    rest: bool,
    /// The helper's yes to cups, and to each tool that is clean.
    cups: bool,
    clean: [bool; Tool::ALL.len()],
    /// The tools that have touched whoever lies there.
    used: [bool; Tool::ALL.len()],
    refused: Option<u64>,
    /// While a run is on, what each hand was sent.
    sent: Option<[Sent; HANDS]>,
    /// Where each hand last touched them, with what "not here" keeps off round it, as the map was
    /// made, and when.
    touched: [Option<(Area, u64)>; HANDS],
}

impl Default for Keeper {
    fn default() -> Self {
        Self::new()
    }
}

/// Where something could be before the next message counts: from, to, and where it would be then.
fn ahead(at: i32, aim: Aim) -> (i32, i32, i32) {
    let far = i64::from(aim.fastest) * i64::from(AHEAD) / 1_000;
    let far = i32::try_from(far).unwrap_or(i32::MAX / 4);
    let then = at + (aim.to.clamp(-10_000_000, 10_000_000) - at).clamp(-far, far);
    (at.min(then), at.max(then), then)
}

/// One hand's way ahead.
struct Way {
    area: Area,
    then: (i32, i32),
    /// How far over the table it gets at the lowest.
    low: i32,
    /// Whether it goes along the skin, or turns on it.
    goes: bool,
    /// Whether it drags on it, however slowly, and more than it settles.
    slides: bool,
    turns: bool,
}

impl Way {
    fn of(felt: &HandFelt, wanted: &HandWanted) -> Self {
        let along = ahead(felt.along, wanted.along);
        let across = ahead(felt.across, wanted.across);
        let twist = ahead(felt.twist, wanted.twist);
        let far = (along.1 - along.0).max(across.1 - across.0);
        Self {
            area: Area {
                along: (along.0, along.1),
                across: (across.0, across.1),
            },
            then: (along.2, across.2),
            low: ahead(felt.height, wanted.height).0,
            goes: far > 2_000,
            slides: far > 600,
            turns: twist.1 - twist.0 > 2_000,
        }
    }
}

/// Whether each reading is one that its part can have.
fn reads(felt: &Felt) -> bool {
    let parts = HAND.iter().chain(&HAND).chain(&SHARED);
    let fits = |(part, reading): (&Thing, i32)| (part.low..=part.high).contains(&reading);
    parts.zip(felt.all()).all(fits)
}

/// Whether each aim is one that its part can have.
fn has(wanted: &Wanted) -> bool {
    let parts = HAND.iter().chain(&HAND).chain(&SHARED);
    let sets = parts.filter(|part| part.does != Does::Sense);
    let fits = |(part, aim): (&Thing, &Aim)| {
        (part.low..=part.high).contains(&aim.to) && aim.fastest <= part.fastest
    };
    sets.zip(wanted.aims().list()).all(fits)
}

impl Keeper {
    /// A keeper that has just started. It knows nothing of who lies there or what they have had, so
    /// until it has seen the table empty it allows only a light touch.
    pub fn new() -> Self {
        Self {
            map: None,
            checked: false,
            old: false,
            account: const { Account::new() },
            now: 0,
            felt: None,
            empty: None,
            from_empty: false,
            weight: (0, 0, 0),
            shift: None,
            most: USUAL,
            sign: None,
            rest: false,
            cups: false,
            clean: [false; Tool::ALL.len()],
            used: [false; Tool::ALL.len()],
            refused: None,
            sent: None,
            touched: [None; HANDS],
        }
    }

    // What the helper does.

    /// The map the guard has made. If there was one before, it is the same person's, and what they
    /// said is kept off and what they have had go over to the new one.
    pub fn maps(&mut self, mut map: Map) {
        let now = self.felt.as_ref().map_or((0, 0, 0), weight);
        if let Some(old) = &self.map {
            let by = (now.1 - self.weight.1, now.2 - self.weight.2);
            map.keeps(old, by);
            self.account.moves(by);
        }
        (self.map, self.weight) = (Some(map), now);
        (self.checked, self.old, self.shift) = (false, false, None);
        self.touched = [None; HANDS];
    }

    /// The lines are here, and right.
    pub fn agrees(&mut self, lines: Lines) {
        if let Some(map) = self.map.as_mut().filter(|_| !self.old) {
            map.set_lines(lines);
            self.checked = true;
        }
    }

    /// The helper's yes to cups for whoever lies there, or that it holds no more.
    pub fn allows_cups(&mut self, may: bool) {
        self.cups = may;
    }

    pub fn is_clean(&mut self, tool: Tool) {
        self.clean[tool as usize] = true;
    }

    // What the person does. Each is a sign that they are awake.

    /// The wheel is turned to this, in thousandths of a newton.
    pub fn wheel(&mut self, most: i32) {
        (self.most, self.sign) = (most, Some(self.now));
    }

    /// "Rest", by the key or a light squeeze of the bulb, and "go on".
    pub fn rests(&mut self, rest: bool) {
        (self.rest, self.sign) = (rest, Some(self.now));
    }

    /// "Not here": where each hand touches them now, or did a moment ago, is kept off, and 3 cm
    /// round it.
    pub fn not_here(&mut self) {
        self.sign = Some(self.now);
        let Some(map) = &mut self.map else { return };
        for (area, then) in self.touched.iter().flatten() {
            if self.now.saturating_sub(*then) < LEFT {
                map.keep_off(area);
            }
        }
    }

    /// Any other sign that they are awake.
    pub fn is_awake(&mut self) {
        self.sign = Some(self.now);
    }

    pub fn map(&self) -> Option<&Map> {
        self.map.as_ref().filter(|_| self.checked)
    }

    /// The map that a helper is to look at, whether they have or not.
    pub fn map_to_check(&self) -> Option<&Map> {
        self.map.as_ref().filter(|_| !self.old)
    }

    /// Whether a helper has marked every tool clean, since the person before was last touched.
    pub fn all_clean(&self) -> bool {
        self.clean == [true; Tool::ALL.len()]
    }

    /// Whether nothing but a light touch is allowed, since the table was not seen empty before this
    /// person lay on it.
    pub fn is_light_only(&self) -> bool {
        !self.from_empty
    }

    /// Whether a cup may hold on this person, as far as what a helper said goes.
    pub fn takes_cups(&self) -> bool {
        self.cups && self.from_empty
    }

    /// Why it moves the hands itself, if it does.
    pub fn holds(&self) -> Option<Holds> {
        if self.shift.is_some() {
            Some(Holds::Shift)
        } else {
            self.rest.then_some(Holds::Rest)
        }
    }

    /// The most the person lets anything press with, in thousandths of a newton.
    pub fn most(&self) -> i32 {
        self.most
    }

    /// How long the last sign that the person is awake still counts, in milliseconds.
    pub fn awake_for(&self) -> u64 {
        let since = self.sign.and_then(|sign| self.now.checked_sub(sign));
        since.map_or(0, |since| AWAKE.saturating_sub(since))
    }

    /// What each hand is set to press with now, by what it was sent, in thousandths of a newton.
    pub fn set(&self) -> [i32; HANDS] {
        self.sent
            .map_or([0; HANDS], |sent| sent.map(|sent| sent.at[2]))
    }

    /// The rows of patches of which the account or the map says something new since this was asked
    /// last. Someone new has all of them. So has a map each time it comes to be [`Self::map`], as
    /// what was asked before was of none.
    pub fn changed(&mut self) -> Rows {
        let shown = self.map().is_some();
        let map = self.map.as_mut().map_or(Rows::NONE, |map| {
            let changed = map.changed();
            if shown {
                changed
            } else {
                map.has_changed();
                Rows::NONE
            }
        });
        self.account.changed().or(map)
    }

    pub fn account(&self) -> &Account {
        &self.account
    }

    /// One turn of the guard's while a run is on.
    pub fn turn(&mut self, now: u64, felt: &Felt, ask: Option<&Wanted>) -> Turn {
        self.sent
            .get_or_insert([0, 1].map(|hand| Sent::none(&felt.hands[hand])));
        let turn = self.judges(now, felt, ask);
        match &turn {
            Turn::Ask(wanted) | Turn::Own(wanted, _) | Turn::Waits(wanted) => self.sends(wanted),
            Turn::Nothing => {}
            Turn::End(_) => self.sent = None,
        }
        turn
    }

    /// This goes to the hands.
    pub(crate) fn sends(&mut self, wanted: &Wanted) {
        for (sent, wanted) in self.sent.iter_mut().flatten().zip(&wanted.hands) {
            sent.aims = [wanted.along, wanted.across, wanted.press];
        }
    }

    fn judges(&mut self, now: u64, felt: &Felt, ask: Option<&Wanted>) -> Turn {
        if let Err(end) = self.takes_in(now, felt) {
            return Turn::End(end);
        }
        if self.shift.is_some() {
            self.refused = None;
            return Turn::Own(self.own(felt, true), Rule::Shift);
        }
        if self.rest {
            self.refused = None;
            return Turn::Own(self.own(felt, false), Rule::Wheel);
        }
        let broken = match ask.map(|ask| (ask, self.allow(ask))) {
            Some((ask, Ok(()))) => {
                self.refused = None;
                return Turn::Ask(*ask);
            }
            Some((_, Err(rule))) => Some(rule),
            None => None,
        };
        let since = *self.refused.get_or_insert(now);
        let long = now.checked_sub(since).unwrap_or(PATIENCE);
        match broken {
            // What it asked last goes on for longer than it is late.
            None if long < LATE || !felt.hands.iter().any(touches) => Turn::Nothing,
            _ if long >= PATIENCE => {
                self.refused = None;
                Turn::End(broken.map_or(End::Silent, End::Refused))
            }
            Some(rule) => Turn::Own(self.own(felt, false), rule),
            None => Turn::Waits(self.own(felt, false)),
        }
    }

    /// A run begins, and its app has all of its time.
    pub fn begins(&mut self) {
        self.refused = None;
    }

    /// Takes in what the table reads while no run is on. `now` is in milliseconds.
    pub fn look(&mut self, now: u64, felt: &Felt) -> Result<(), End> {
        self.sent = None;
        self.takes_in(now, felt)
    }

    /// The same, in a run or not. After [`UNREAD`] without a reading it doesn't know who lies
    /// there.
    fn takes_in(&mut self, now: u64, felt: &Felt) -> Result<(), End> {
        if !reads(felt) {
            // What was read last goes on counting, and nothing is allowed on it: the run is over.
            return Err(End::Broken);
        }
        // The time that went unread is counted as if what is read now had gone on for all of it,
        // and a clock that went back says nothing of how long that was.
        let ms = now.checked_sub(self.now).unwrap_or(UNREAD).min(UNREAD);
        if ms == UNREAD {
            (self.old, self.checked, self.shift) = (true, false, None);
            (self.from_empty, self.cups, self.sign) = (false, false, None);
            // It may be someone else. What it had for the one before, and "rest", hold for this one
            // too: they only ever let less be done.
            self.most = self.most.min(USUAL);
            self.uses();
        }
        let ms = u32::try_from(ms).unwrap_or(u32::MAX);
        (self.now, self.felt) = (now, Some(*felt));
        let mut astray = false;
        for (sent, hand) in self.sent.iter_mut().flatten().zip(&felt.hands) {
            sent.goes(hand, ms);
            astray |= sent.is_astray(hand);
        }
        let (all, along, across) = weight(felt);
        if all >= 100_000 {
            self.empty = None;
        } else if now.saturating_sub(*self.empty.get_or_insert(now)) >= EMPTY {
            // Nobody is there: whoever comes next has had nothing.
            self.account.begins_anew();
            (self.map, self.shift) = (None, None);
            (self.from_empty, self.checked, self.old) = (true, false, false);
            (self.cups, self.sign, self.rest) = (false, None, false);
            self.most = USUAL;
            self.uses();
        }
        if felt.bulb >= SQUEEZED {
            // Less, until they say "go on", however soon they let go of it.
            self.rests(true);
        }
        self.books(felt, ms);
        if felt.hands.iter().any(|hand| hand.arm != 0) {
            return Err(End::Arm);
        }
        let risen = felt.hands.iter().any(|hand| {
            let near = at(hand).wider(20_000);
            let map = self.map_to_check();
            let highest = map.map_or(UNSEEN, |map| map.highest(&near) + RISEN);
            hand.height - hand.distance > highest
        });
        let lighter = self.map_to_check().is_some() && all < self.weight.0 / 5 * 4;
        if risen || lighter {
            // They won't lie down again just as they did.
            (self.old, self.checked, self.shift) = (true, false, None);
            return Err(End::Up);
        }
        if astray || felt.hands.iter().any(|hand| self.is_blind(hand)) {
            return Err(End::Broken);
        }
        let Some(map) = self.map.as_mut().filter(|_| !self.old) else {
            return Ok(());
        };
        let gone = (along - self.weight.1, across - self.weight.2);
        let far = |a: (i32, i32), b: (i32, i32)| a.0.abs_diff(b.0).max(a.1.abs_diff(b.1));
        match &mut self.shift {
            None if far(gone, map.moved()) > EASES.unsigned_abs() => {
                self.shift = Some(Shift {
                    to: gone,
                    since: now,
                });
            }
            None => {}
            Some(shift) if far(gone, shift.to) > 1_000 => {
                (shift.to, shift.since) = (gone, now);
            }
            Some(shift) if now.saturating_sub(shift.since) >= STILL => {
                self.shift = None;
                if far(gone, (0, 0)) > ANEW.unsigned_abs() {
                    (self.old, self.checked) = (true, false);
                    return Err(End::Moved);
                }
                map.set_moved(gone);
            }
            Some(_) => {}
        }
        Ok(())
    }

    /// Whether a hand's eye says that the skin is further off than it can be: the hand presses on
    /// it, or the map has it nearer everywhere round there. While they shift the map says nothing.
    fn is_blind(&self, hand: &HandFelt) -> bool {
        let lies = !self.old && self.shift.is_none();
        let map = self.map_to_check().filter(|_| lies);
        let lowest = map.and_then(|map| map.lowest(&at(hand).wider(20_000)));
        let deeper = lowest.is_some_and(|lowest| hand.height - hand.distance < lowest - RISEN);
        presses(hand) && hand.distance > RISEN || !presses(hand) && deeper
    }

    /// What touched the one before isn't clean for the next.
    fn uses(&mut self) {
        for (clean, used) in self.clean.iter_mut().zip(&mut self.used) {
            *clean &= !core::mem::take(used);
        }
    }

    fn books(&mut self, felt: &Felt, ms: u32) {
        for (hand, on_pad) in felt.hands.iter().zip(&mut self.account.on_pad) {
            // What was on a pad went with it when that was changed for another tool.
            if hand.tool != Tool::Nozzle.number() {
                *on_pad = 0;
            }
        }
        let fed = felt
            .hands
            .iter()
            .position(|hand| hand.tool == Tool::Nozzle.number());
        if let Some(hand) = fed {
            self.account.pumps(hand, felt.pump, ms);
        }
        let touching = felt.hands.iter().filter(|hand| touches(hand));
        for tool in touching.filter_map(|hand| Tool::of(hand.tool)) {
            self.used[tool as usize] = true;
        }
        if let Some(map) = &self.map {
            for (index, hand) in felt.hands.iter().enumerate().filter(|(_, h)| touches(h)) {
                if self.shift.is_none() {
                    let reach = Tool::of(hand.tool).map_or(0, Tool::reach);
                    let here = map.here(&at(hand).wider(reach + 30_000));
                    self.touched[index] = Some((here, self.now));
                }
                let on_edge = leans(map, hand, (hand.along, hand.across), hand.roll, LEANS);
                let under = map.here(&at(hand));
                self.account.touches(index, hand, on_edge, &under, ms);
            }
        }
        self.account.rests(ms);
    }

    /// Whether what an app asks keeps every rule, or the first that it breaks.
    pub fn allow(&self, wanted: &Wanted) -> Result<(), Rule> {
        // By the set, and not by the list of names, so that a rule that is missing in that is still
        // held.
        match self.breaks(wanted) {
            Broken(0) => Ok(()),
            broken => Err(broken.all().next().unwrap_or(Rule::Range)),
        }
    }

    /// Every rule that what an app asks breaks. What is out of the table's range is asked nothing
    /// more.
    pub fn breaks(&self, wanted: &Wanted) -> Broken {
        let mut broken = Broken::default();
        broken.hold(Rule::Range, has(wanted));
        let Some(felt) = self.felt.as_ref().filter(|_| !broken.has(Rule::Range)) else {
            broken.hold(Rule::Where, self.felt.is_some());
            return broken;
        };
        let warm = wanted.table <= 38_000 && wanted.lotion <= 40_000;
        broken.hold(Rule::Heat, warm);
        self.pumps(&mut broken, felt, wanted);
        let ways = [0, 1].map(|hand| Way::of(&felt.hands[hand], &wanted.hands[hand]));
        broken.hold(Rule::Hands, apart(&ways));
        for (hand, way) in ways.iter().enumerate() {
            let (felt, wanted) = (&felt.hands[hand], &wanted.hands[hand]);
            let sent = self.sent.map(|sent| sent[hand]);
            let set = sent.unwrap_or_else(|| Sent::none(felt)).at[2];
            // Another hand's touch is long over when it comes down again.
            let off = self.touched[hand].is_none_or(|(_, then)| self.now - then > JUST);
            self.hand(
                &mut broken,
                felt,
                wanted,
                way,
                (set, off, self.account.on_pad[hand]),
            );
        }
        broken
    }

    /// Lotion goes on the pad that is made for it, a little at a time. With such a pad on
    /// both hands the table's one pump feeds the first, whichever was meant, so then none
    /// is pumped.
    fn pumps(&self, broken: &mut Broken, felt: &Felt, wanted: &Wanted) {
        if wanted.pump <= 0 {
            return;
        }
        let on = felt.hands.iter().zip(&wanted.hands).position(|(f, w)| {
            f.tool == Tool::Nozzle.number() && f.locked != 0 && w.tool == Tool::Nozzle
        });
        let fits = on.is_some_and(|hand| {
            let mut under = covered(&at(&felt.hands[hand]), Tool::Nozzle.reach());
            let full = |(r, c): (usize, usize)| self.account.at(r, c).lotion > SOAKED;
            self.account.on_pad[hand] < 3_000_000
                && !(touches(&felt.hands[hand]) && under.any(full))
        });
        let pads = felt
            .hands
            .iter()
            .filter(|hand| hand.tool == Tool::Nozzle.number());
        let fits = fits && pads.count() == 1;
        let much = wanted.pump <= 1_000 && self.account.pumped < 30_000_000;
        broken.hold(Rule::Lotion, fits && much);
    }

    /// The rules for one hand.
    fn hand(
        &self,
        broken: &mut Broken,
        felt: &HandFelt,
        wanted: &HandWanted,
        way: &Way,
        (set, off, on_pad): (i32, bool, i32),
    ) {
        let Some(on) = Tool::of(felt.tool) else {
            broken.hold(Rule::Tool, false);
            return;
        };
        let changes = wanted.tool != on || felt.locked == 0;
        broken.hold(Rule::Tool, self.clean[wanted.tool as usize]);
        broken.hold(Rule::Heat, wanted.warmth <= 42_000);
        let reach = on.reach().max(wanted.tool.reach());
        let map = self.map();
        let highest = map.map_or(UNSEEN, |map| map.clear(&way.area.wider(reach)));
        if way.low >= highest + OVER && !touches(felt) {
            // Off the person, only what would come down with it matters. A press
            // that is asked for in the air is there at once on the skin.
            broken.hold(Rule::Down, wanted.press.to <= 5_000);
            broken.hold(Rule::Squeeze, wanted.squeeze.to == 0);
            broken.hold(Rule::Vibration, wanted.vibration == 0);
            broken.hold(Rule::Cups, wanted.vent && wanted.suction.to == 0);
            return;
        }
        broken.hold(Rule::Tool, !changes);
        let Some(map) = map else {
            broken.hold(Rule::Where, false);
            return;
        };
        let most = map.most(&way.area, reach);
        broken.hold(Rule::Where, most.is_some());
        // Where nothing may touch, that is the one thing to say of the place.
        let most = most.unwrap_or(Most {
            force: i32::MAX,
            pressure: i32::MAX,
            cups: true,
        });
        let hand = Near {
            felt,
            wanted,
            way,
            on,
            set,
            on_pad,
            most,
            map,
        };
        // One that comes down brings all that it is set to.
        broken.hold(Rule::Grows, !off || touches(felt) || set <= 5_000);
        self.presses(broken, &hand);
        self.patches(broken, &hand);
        self.cup(broken, &hand);
        self.rest_of_it(broken, &hand);
    }

    /// Where, how sharp, how fast it grows and comes down, and the person's own most.
    fn presses(&self, broken: &mut Broken, hand: &Near) {
        let (felt, wanted, way) = (hand.felt, hand.wanted, hand.way);
        let force = hand.force();
        broken.hold(Rule::Where, force <= hand.most.force);
        // Turned down, it is obeyed at once and not as slowly as the app likes.
        let quick = wanted.press.fastest >= heeds(hand.set, self.most);
        broken.hold(Rule::Wheel, wanted.press.to <= self.most && quick);
        if hand.on_edge() {
            // As it presses now, too: what is to fall may fall as slowly as the app likes. And it
            // hardly moves, since it presses much harder where the skin rises.
            let light = wanted.press.to <= EDGES && hand.set <= EDGES + 400;
            let creeps = |aim: Aim, at| aim.fastest <= 10_000 || aim.to == at;
            let still = creeps(wanted.along, felt.along) && creeps(wanted.across, felt.across);
            broken.hold(Rule::Sharp, light && still);
        }
        broken.hold(Rule::Sharp, hand.pressure() <= hand.most.pressure);
        // A breath takes some of a steady press away and gives it back.
        let grows = wanted.press.to > felt.press + BREATH;
        let fastest = if way.goes { 40_000 } else { 10_000 };
        broken.hold(Rule::Grows, !grows || wanted.press.fastest <= fastest);
        // A press that the height holds back would be there at once when that is let go. So it is
        // eased before the hand lifts, by what is felt and not only by what is asked for next.
        let skin = hand.map.height(felt.along, felt.across).unwrap_or(0);
        let free = wanted.height.to <= skin - OVER;
        let eased = wanted.press.to <= 5_000 && hand.set <= 5_000;
        broken.hold(Rule::Grows, eased || free);
        if !presses(felt) {
            let slow = wanted.height.to >= felt.height || wanted.height.fastest <= 20_000;
            broken.hold(Rule::Down, slow && wanted.press.to <= 5_000);
            // For a moment it presses with more than twice what it is to when it lands.
            broken.hold(Rule::Sharp, !hand.on_edge() || wanted.press.to <= 2_500);
        }
        let speed = wanted.along.fastest.max(wanted.across.fastest);
        broken.hold(Rule::Down, !way.goes || speed <= 100_000);
        broken.hold(Rule::Sideways, felt.sideways <= 8_000);
    }

    /// What the patches on its way have had.
    fn patches(&self, broken: &mut Broken, hand: &Near) {
        let (wanted, way) = (hand.wanted, hand.way);
        let depth = Depth::of(hand.force(), hand.pressure());
        let squeezes = hand.felt.squeeze.max(wanted.squeeze.to);
        broken.hold(Rule::Awake, squeezes <= FOLDS || self.awake());
        for (row, column) in covered(&hand.map.here(&way.area), hand.on.reach()) {
            let had = self.account.at(row, column);
            let light = depth == Depth::Light && squeezes <= 5_000;
            broken.hold(Rule::Long, light || had.load < FULL);
            let shakes = wanted.vibration > 0;
            broken.hold(Rule::Vibration, !shakes || had.vibrated < SHAKEN);
            let warms = wanted.warmth > 38_000;
            broken.hold(Rule::Together, !(warms && had.cup > 0));
            if hand.sucks() {
                // One that lets go slowly has been here once by now, and isn't a second.
                let lets_go = wanted.suction.to == 0 && wanted.suction.fastest >= 1_000;
                let once = (!had.cupped || lets_go) && had.cup < 120_000;
                broken.hold(Rule::Cups, once);
                broken.hold(Rule::Long, had.load < FULL);
            }
        }
        if hand.on == Tool::Nozzle && !touches(hand.felt) {
            // What is on the pad goes over where it comes down, and would run off if they have
            // much there.
            let (mut there, mut patches) = (hand.on_pad, 0);
            for (row, column) in covered(&hand.map.here(&way.area), hand.on.reach()) {
                there += self.account.at(row, column).lotion;
                patches += 1;
            }
            broken.hold(Rule::Lotion, there <= patches * SOAKED);
        }
        // What the rim only grazes gets hardly any, and hardly drags.
        let mut middle = covered(&hand.map.here(&way.area), hand.on.reach() * 3 / 4);
        let wet = middle.all(|(row, column)| self.account.at(row, column).lotion >= WET);
        // The middle half of the tool, since a stroke's two ends and its sides get less time.
        for (row, column) in covered(&hand.map.here(&way.area), hand.on.reach() / 2) {
            let had = self.account.at(row, column);
            let ready = match depth {
                Depth::Light => true,
                Depth::Moderate => had.touched >= FIRST,
                Depth::Deep => had.touched >= FIRST && had.moderate >= FIRST,
            };
            broken.hold(Rule::Order, ready);
        }
        broken.hold(Rule::Order, depth == Depth::Light || self.from_empty);
        broken.hold(Rule::Awake, depth < Depth::Deep || self.awake());
        let dry = match hand.on {
            _ if wet => i32::MAX,
            Tool::Roller => i32::MAX,
            Tool::Towel => 30_000,
            _ => 15_000,
        };
        // A cup holds on to the skin with what it pulls, too.
        let holds = hand.force() + pull(hand.felt.suction.max(wanted.suction.to));
        broken.hold(Rule::Together, !way.turns || holds <= dry);
        // So do pads with what they squeeze, on both sides of a fold. It turns with them, but they
        // would drag along it.
        broken.hold(Rule::Together, !way.slides || holds + 2 * squeezes <= dry);
    }

    /// A cup, and what holds while one does.
    fn cup(&self, broken: &mut Broken, hand: &Near) {
        let (felt, wanted, way) = (hand.felt, hand.wanted, hand.way);
        broken.hold(Rule::Cups, hand.on != Tool::Cup || hand.force() <= SEATS);
        if hand.sucks() {
            let may = self.takes_cups() && hand.most.cups && hand.on == Tool::Cup;
            broken.hold(Rule::Cups, may && wanted.suction.to <= DRAWN);
            broken.hold(
                Rule::Cups,
                wanted.suction.fastest <= 10_000 && hand.lies_flat(),
            );
            broken.hold(Rule::Awake, self.awake());
            let warm = wanted.warmth.max(felt.warmth).max(felt.face);
            broken.hold(Rule::Together, warm <= 38_000);
        }
        // What it pulls with is a force like any other, and the wheel is obeyed at once.
        let holds = felt.suction.max(felt.suction_again);
        let quick = pull(holds) <= self.most || wanted.vent || wanted.suction.fastest >= 10_000;
        broken.hold(Rule::Wheel, pull(wanted.suction.to) <= self.most && quick);
        if holds > 1_000 {
            // As long as it does, and not only while it is to: on its edge it would be torn off.
            broken.hold(
                Rule::Together,
                wanted.height.to <= felt.height && !way.turns && hand.lies_flat(),
            );
        }
        let strong = felt.suction.max(wanted.suction.to) > 10_000;
        broken.hold(Rule::Together, !(way.slides && strong));
    }

    /// Squeezing, twisting, shaking and warming.
    fn rest_of_it(&self, broken: &mut Broken, hand: &Near) {
        let (felt, wanted) = (hand.felt, hand.wanted);
        if wanted.squeeze.to > 0 {
            let may = hand.on == Tool::Pads && wanted.squeeze.to <= 15_000;
            let looser = wanted.squeeze.to <= felt.squeeze;
            let slow = looser || wanted.squeeze.fastest <= 10_000;
            // Lifted, they press on nobody and still have hold of them, and may not close further.
            let on = presses(felt) || touches(felt) && looser;
            broken.hold(Rule::Squeeze, may && slow && on);
        }
        // The wheel is for this too, and is obeyed at once.
        let quick = felt.squeeze <= self.most || wanted.squeeze.fastest >= 20_000;
        broken.hold(Rule::Wheel, wanted.squeeze.to <= self.most && quick);
        if felt.squeeze > HOLDS {
            let skin = held(felt, hand.map.height(felt.along, felt.across), 0);
            broken.hold(Rule::Squeeze, wanted.height.to <= skin + LIFTS);
        }
        let twist = wanted.twist;
        let turns = twist.to.abs() <= 30_000 && twist.fastest <= 60_000;
        broken.hold(
            Rule::Squeeze,
            turns || !hand.way.turns && twist.to == felt.twist,
        );
        if wanted.vibration > 0 {
            let may = wanted.vibration <= 500 && hand.most.force >= 60_000;
            broken.hold(Rule::Vibration, may);
        }
        broken.hold(Rule::Heat, felt.face <= 42_500 && felt.skin <= 41_000);
        broken.hold(Rule::Awake, wanted.warmth <= 38_000 || self.awake());
    }

    fn awake(&self) -> bool {
        self.awake_for() > 0
    }

    /// What the keeper asks for itself: each hand that touches rests lightly where it is,
    /// with all else off, and one that doesn't stays where it is. In a place that nothing
    /// may touch it goes up, and with `off` both do, over all there is of the person. A cup
    /// that holds lets go first, or it would pull.
    pub fn own(&self, felt: &Felt, off: bool) -> Wanted {
        let mut wanted = Wanted::away();
        for (felt, wanted) in felt.hands.iter().zip(&mut wanted.hands) {
            let stay = |to| Aim { to, fastest: 0 };
            let tool = Tool::of(felt.tool).unwrap_or(Tool::Broad);
            (wanted.along, wanted.across) = (stay(felt.along), stay(felt.across));
            (wanted.nod, wanted.roll) = (stay(felt.nod), stay(felt.roll));
            (wanted.twist, wanted.tool) = (stay(felt.twist), tool);
            wanted.warmth = 35_000;
            let holds = felt.suction.max(felt.suction_again) > 1_000;
            let map = self.map();
            let on_edge = felt.nod.abs() > LEANS
                || map.is_some_and(|map| {
                    leans(map, felt, (felt.along, felt.across), felt.roll, LEANS)
                });
            let rest = if on_edge { EDGES } else { RESTS }.min(self.most);
            let may = map.and_then(|map| map.most(&at(felt), tool.reach()));
            // Pads that have lifted skin come down with it as they open.
            let on = touches(felt);
            let rests = on && !off && may.is_some();
            // The map is out of date while they shift, so then it is over all there is of them.
            let over = map
                .filter(|_| !off)
                .map_or(UNSEEN, |map| map.clear(&at(felt).wider(tool.reach())));
            if holds || rests {
                // The same for as long as it lasts, and not what is read at the moment.
                wanted.press = Aim {
                    to: rest,
                    fastest: if felt.press > rest { 60_000 } else { 10_000 },
                };
                wanted.height = Aim {
                    to: 0,
                    fastest: 20_000,
                };
                wanted.squeeze.fastest = 30_000;
            } else if on || off || may.is_none() && felt.height < over + OVER {
                wanted.press.to = 0;
                // Pads that still hold skin open first, and the hand waits just off it.
                let holds = felt.squeeze > HOLDS;
                let skin = map.and_then(|map| map.height(felt.along, felt.across));
                wanted.height = Aim {
                    to: if holds {
                        // Someone who shifts slides higher or lower under it than the map has.
                        held(felt, skin, if off { RISEN } else { 0 }) + 8_000
                    } else {
                        (over + 2 * OVER).max(felt.height)
                    },
                    fastest: 200_000,
                };
            } else {
                wanted.press.to = 0;
                wanted.height = stay(felt.height);
            }
        }
        (wanted.table, wanted.lotion) = (36_000, 36_000);
        wanted
    }
}

/// Whether a hand touches the person, by what it reads: it presses on them, or its pads have lifted
/// a little with skin between them. High in the air a gauge that says so is broken.
pub fn touches(hand: &HandFelt) -> bool {
    presses(hand) || hand.squeeze > HOLDS && hand.distance <= 2 * LIFTS
}

/// How high the skin is that a hand's pads hold, by what the hand sees under it, and no more than
/// so far over what the map has: a hand's eye may be broken.
fn held(hand: &HandFelt, map: Option<i32>, over: i32) -> i32 {
    let sees = hand.height - hand.distance;
    map.map_or(UNSEEN, |map| map + over).min(sees).max(0)
}

/// Whether it presses on them, or a cup of its holds.
fn presses(hand: &HandFelt) -> bool {
    hand.press > 300 || hand.suction.max(hand.suction_again) > 500
}

/// How fast a hand has to ease when it is set to more than the wheel says, in thousandths of a
/// newton each second: as fast as the table can, and slower for the last 5 N.
pub fn heeds(set: i32, most: i32) -> u32 {
    match set.saturating_sub(most) {
        ..=0 => 0,
        1..=5_000 => 20_000,
        _ => 60_000,
    }
}

/// What a cup pulls the skin with at a suction in pascals, in thousandths of a newton.
pub fn pull(suction: i32) -> i32 {
    suction * Tool::Cup.area().cast_signed() / 1_000
}

/// The hands stay 12 cm from each other, and each on its own side of the other.
fn apart([one, other]: &[Way; HANDS]) -> bool {
    let gap = |a: (i32, i32), b: (i32, i32)| (a.0 - b.1).max(b.0 - a.1).max(0) / 1_000;
    let along = gap(one.area.along, other.area.along);
    let across = gap(one.area.across, other.area.across);
    let far = along * along + across * across >= 120 * 120;
    far && one.area.across.1 < other.area.across.0
}

/// The place a hand is at.
fn at(hand: &HandFelt) -> Area {
    Area {
        along: (hand.along, hand.along),
        across: (hand.across, hand.across),
    }
}

/// Whether a hand at a place, rolled so far, lies on its tool's edge.
fn leans(map: &Map, hand: &HandFelt, (along, across): (i32, i32), roll: i32, most: i32) -> bool {
    let skin = map.lean(along, across).unwrap_or(0);
    hand.tool != Tool::Tip.number()
        && roll.abs_diff(skin).max(hand.nod.unsigned_abs()) > most.unsigned_abs()
}

/// A hand on or near the person, and what is asked of it.
struct Near<'a> {
    felt: &'a HandFelt,
    wanted: &'a HandWanted,
    way: &'a Way,
    on: Tool,
    /// What it is set to press with now, and the lotion on its pad.
    set: i32,
    on_pad: i32,
    most: Most,
    map: &'a Map,
}

impl Near<'_> {
    /// The most it presses with on its way: what it is to press with, or what it is set to now.
    fn force(&self) -> i32 {
        self.wanted.press.to.max(self.set)
    }

    /// Whether it lies on its edge now, or would.
    fn on_edge(&self) -> bool {
        self.leans(LEANS)
    }

    /// Whether it lies as flat as a cup has to.
    fn lies_flat(&self) -> bool {
        !self.leans(FLAT)
    }

    fn leans(&self, most: i32) -> bool {
        let now = (self.felt.along, self.felt.across);
        let roll = ahead(self.felt.roll, self.wanted.roll).2;
        let nod = self.on != Tool::Tip && self.wanted.nod.to.abs() > most;
        nod || leans(self.map, self.felt, now, self.felt.roll, most)
            || leans(self.map, self.felt, self.way.then, roll, most)
    }

    fn pressure(&self) -> i32 {
        pressure(
            self.force(),
            if self.on_edge() { EDGE } else { self.on.area() },
        )
    }

    /// Whether a cup is asked to hold.
    fn sucks(&self) -> bool {
        !self.wanted.vent || self.wanted.suction.to > 0
    }
}

#[cfg(test)]
mod tests {
    use super::{Account, Keeper, Map};

    impl Keeper {
        pub(crate) fn account_mut(&mut self) -> &mut Account {
            &mut self.account
        }

        pub(crate) fn map_mut(&mut self) -> &mut Map {
            self.map.as_mut().unwrap()
        }

        /// Whether this tool is marked clean.
        pub(crate) fn takes(&self, tool: super::Tool) -> bool {
            self.clean[tool as usize]
        }

        /// As if it had started with the person there already.
        pub(crate) fn came_late(&mut self) {
            self.from_empty = false;
        }
    }
}
