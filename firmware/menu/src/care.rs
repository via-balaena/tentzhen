//! What the guard keeps while the machine is one that touches people: the rules' own session
//! ([`Session`]), and what the panel says that the person and the helper have said ([`Says`]).
//!
//! Every reading of the table's goes to the rules, in a run or not, and only the table's own. In a
//! run what is sent is what they let through or their own, and never what an app asks as it is.

use tentzhen_dock::Message;
use tentzhen_massage_parts::{Felt, Tool, Wanted};
use tentzhen_ninep::page::{Long, Words};
use tentzhen_pages::{Found, Strips, shared};
use tentzhen_touch::had::{Account, Had};
use tentzhen_touch::keeper::{End, Holds, Rule, Turn};
use tentzhen_touch::map::{COLUMNS, Lines, Map, ROWS, Row, Rows};
use tentzhen_touch::session::{Session, Stage};

/// How much a notch of the wheel is, in thousandths of a newton, and between what it goes.
pub const NOTCH: i32 = 2_500;
pub const SOFTEST: i32 = 2_500;
pub const HARDEST: i32 = 60_000;
/// How far a notch moves a line of the map, in micrometres, and how many of them it goes at the
/// most.
pub const LINE_NOTCH: i32 = 5_000;
pub const LINE_NOTCHES: i32 = 20;

/// What has been said at the panel since it started. They are counts, so that one that comes while
/// the guard isn't looking is still found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Says {
    /// Every key but a stop, each a sign that the person is awake. The panel can't tell whose hand
    /// pressed it.
    pub keys: u32,
    pub not_here: u32,
    /// How often "rest" or "go on" was said, and whether the last was "rest".
    pub rests: u32,
    pub rest: bool,
    /// The notches the wheel has turned, harder less softer.
    pub wheel: i32,
    /// How often a helper has said that every tool is clean.
    pub clean: u32,
    /// How often a helper has said yes or no to cups, and whether the last was yes.
    pub cups: u32,
    pub may_cup: bool,
    /// The map whose lines a helper has said are right, by its number, once they have moved each
    /// by this many notches: the hips' edge, the neck's, and the spine.
    pub agrees: Option<(u32, [i32; 3])>,
}

/// How it is, for the panel to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touch {
    pub stage: Stage,
    /// The number of the map there is or was last, and its lines.
    pub map: u32,
    pub lines: Option<Lines>,
    /// The most the person lets anything press with, in thousandths of a newton.
    pub most: i32,
    /// How long the last sign that they are awake still counts, in milliseconds.
    pub awake_for: u64,
    pub holds: Option<Holds>,
    /// Whether every tool is marked clean.
    pub clean: bool,
    /// Whether there may be cups: a helper has said yes to them for whoever lies there.
    pub cups: bool,
    /// Whether the rules let nothing do more than touch lightly, since they never saw the table
    /// empty.
    pub light_only: bool,
}

shared!(struct Says {
    keys, not_here, rests, rest, wheel, clean, cups, may_cup, agrees,
});
shared!(struct Touch {
    stage, map, lines, most, awake_for, holds, clean, cups, light_only,
});

/// What the app is let read of the person, besides the map and what each patch has had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// The most they let anything press with, and what each hand is set to, in thousandths of a
    /// newton.
    pub most: i32,
    pub set: [i32; 2],
    /// How long the last sign that they are awake still counts, in milliseconds.
    pub awake_for: u64,
    pub cups: bool,
    pub holds: Option<Holds>,
    /// The rule that what the app asked last broke, if it did.
    pub refused: Option<Rule>,
}

shared!(struct Facts { most, set, awake_for, cups, holds, refused });

impl Facts {
    /// Before there are any.
    pub const NONE: Self = Self {
        most: 0,
        set: [0; 2],
        awake_for: 0,
        cups: false,
        holds: None,
        refused: None,
    };
}

/// All that the app is let read of the person.
#[derive(Clone, Copy)]
pub struct Person<'a> {
    pub facts: Facts,
    pub had: &'a Account,
    /// There is none until a helper has said that it is right.
    pub map: Option<&'a Map>,
}

/// How it lies in its pages: what goes for the whole of them in the head, and a strip for each row
/// of patches, with what they have had and what the map says of them.
pub(crate) const PERSON: Strips<ROWS> = Strips {
    head: 32,
    room: 8 * COLUMNS + 1 + 3 * COLUMNS + 2,
};

impl Person<'_> {
    /// Leaves it for the app, with those rows that have `changed` since it was left last.
    pub(crate) fn leave(&self, page: &mut impl Words, changed: Rows) -> Result<u32, Long> {
        let Self { facts, had, map } = self;
        let all = map.map(|map| (map.lines(), map.moved()));
        let head = (*facts, (had.pumped, had.on_pad), all);
        PERSON.leave(page, &head, changed.iter(), |row| {
            (had.row(row), map.map(|map| map.row(row)))
        })
    }
}

/// What the app knows of the person: what the guard let it read last, put together again.
pub(crate) struct Known {
    facts: Facts,
    had: Account,
    map: Map,
    /// Whether there is a map, and whether what is here is all there.
    mapped: bool,
    whole: bool,
    found: Found<ROWS>,
}

impl Known {
    pub(crate) const NOTHING: Self = Self {
        facts: Facts::NONE,
        had: Account::new(),
        map: Map::blank(),
        mapped: false,
        whole: false,
        found: Found::NOTHING,
    };

    /// Takes in what the guard has left since the last time, if it has.
    pub(crate) fn finds(&mut self, page: &impl Words) {
        type Head = (Facts, (i32, [i32; 2]), Option<(Lines, (i32, i32))>);
        let Self { had, map, .. } = self;
        let strip = |row, (new, on_map): ([Had; COLUMNS], Option<Row>)| {
            had.set_row(row, &new);
            if let Some(on_map) = on_map {
                map.set_row(row, on_map);
            }
        };
        let Some(head) = PERSON.find::<Head, _>(page, &mut self.found, strip) else {
            return;
        };
        self.whole = head.is_some();
        if let Some((facts, (pumped, on_pad), all)) = head {
            self.facts = facts;
            (self.had.pumped, self.had.on_pad) = (pumped, on_pad);
            self.mapped = all.is_some();
            if let Some((lines, moved)) = all {
                self.map.set_all(lines, moved);
            }
        }
    }

    pub(crate) fn person(&self) -> Option<Person<'_>> {
        self.whole.then_some(Person {
            facts: self.facts,
            had: &self.had,
            map: self.mapped.then_some(&self.map),
        })
    }
}

pub struct Care {
    /// The table's kind and serial number.
    pub(crate) of: (u16, u32),
    session: Session,
    heard: Says,
    /// What the table read, if it was heard since the last turn.
    felt: Option<Felt>,
    refused: Option<Rule>,
    maps: u32,
}

/// What no table can do, for the rules to refuse in place of an ask that is past the limits or
/// isn't for all of a table's parts.
pub(crate) fn past_all() -> Wanted {
    Wanted {
        table: i32::MAX,
        ..Wanted::away()
    }
}

/// A line, moved by a helper.
pub fn moved(at: i32, notches: i32) -> i32 {
    at.saturating_add(notches.clamp(-LINE_NOTCHES, LINE_NOTCHES) * LINE_NOTCH)
}

impl Care {
    /// For this table. What was said before it was there is not for it, and its maps have other
    /// numbers than the last that a helper said yes to.
    pub(crate) fn new(of: (u16, u32), says: &Says) -> Self {
        Self {
            of,
            session: Session::new(),
            heard: *says,
            felt: None,
            refused: None,
            maps: says.agrees.map_or(0, |(map, _)| map),
        }
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// The rows of patches that are not as they were when this was asked last.
    pub(crate) fn changed(&mut self) -> Rows {
        self.session.keeper.changed()
    }

    /// What the app is let read.
    pub fn person(&self) -> Person<'_> {
        let keeper = &self.session.keeper;
        Person {
            facts: Facts {
                most: keeper.most(),
                set: keeper.set(),
                awake_for: keeper.awake_for(),
                cups: keeper.takes_cups(),
                holds: keeper.holds(),
                refused: self.refused,
            },
            had: keeper.account(),
            map: keeper.map(),
        }
    }

    /// Takes in what the machine answered. A Status says whose it is, and another machine's is not
    /// this table's.
    pub(crate) fn hears(&mut self, message: &Message) {
        if let Message::Status { head, readings, .. } = message
            && (head.kind, head.serial) == self.of
        {
            self.felt = Felt::of(readings);
        }
    }

    /// Takes in what has been said since the last time.
    pub(crate) fn told(&mut self, says: &Says) {
        let was = core::mem::replace(&mut self.heard, *says);
        let keeper = &mut self.session.keeper;
        // A panel that has begun anew counts from none again, and has said nothing.
        if says.clean.wrapping_sub(was.clean).cast_signed() > 0 {
            Tool::ALL.into_iter().for_each(|tool| keeper.is_clean(tool));
        }
        if says.cups != was.cups {
            keeper.allows_cups(says.may_cup);
        }
        if says.not_here != was.not_here {
            keeper.not_here();
        }
        if says.rests != was.rests {
            keeper.rests(says.rest);
        }
        if says.wheel != was.wheel {
            let by = says.wheel.wrapping_sub(was.wheel).saturating_mul(NOTCH);
            let most = keeper.most().saturating_add(by);
            keeper.wheel(most.clamp(SOFTEST, HARDEST));
        }
        if says.keys != was.keys {
            keeper.is_awake();
        }
        if let Some((map, [hips, neck, middle])) = says.agrees
            && says.agrees != was.agrees
            && map == self.maps
            && self.session.stage() == Stage::Checks
            && let Some(guess) = self.lines()
        {
            self.session.keeper.agrees(Lines {
                hips: moved(guess.hips, hips),
                neck: moved(guess.neck, neck),
                middle: moved(guess.middle, middle),
            });
        }
    }

    fn lines(&self) -> Option<Lines> {
        self.session.keeper.map_to_check().map(|map| map.lines())
    }

    /// Whether a run may begin.
    pub(crate) fn ready(&self) -> bool {
        self.session.keeper.all_clean()
    }

    pub(crate) fn begins(&mut self) {
        self.session.begins();
        self.refused = None;
    }

    /// Takes in a reading, if one was heard, when no run is on.
    pub(crate) fn looks(&mut self, now: u64) {
        if let Some(felt) = self.felt.take() {
            // Whatever it finds, there is no run to end.
            let _ = self.session.keeper.look(now, &felt);
        }
    }

    /// A turn while a run is on: what to send, if anything, or why the run has to end.
    pub(crate) fn turn(&mut self, now: u64, ask: Option<&Wanted>) -> Result<Option<Wanted>, End> {
        let Some(felt) = self.felt.take() else {
            return Ok(None);
        };
        let stage = self.session.stage();
        let turn = self.session.turn(now, &felt, ask);
        if stage == Stage::Looks && self.session.stage() != stage {
            self.maps = self.maps.wrapping_add(1);
        }
        self.refused = None;
        match turn {
            Turn::Ask(wanted) => Ok(Some(wanted)),
            Turn::Own(wanted, rule) => {
                let asked = stage == Stage::Open && self.session.keeper.holds().is_none();
                self.refused = asked.then_some(rule);
                Ok(Some(wanted))
            }
            Turn::Waits(wanted) => Ok(Some(wanted)),
            Turn::Nothing => Ok(None),
            Turn::End(end) => Err(end),
        }
    }

    pub(crate) fn shown(&self) -> Touch {
        let keeper = &self.session.keeper;
        Touch {
            stage: self.session.stage(),
            map: self.maps,
            lines: self.lines(),
            most: keeper.most(),
            awake_for: keeper.awake_for(),
            holds: keeper.holds(),
            clean: keeper.all_clean(),
            cups: keeper.takes_cups(),
            light_only: keeper.is_light_only(),
        }
    }
}
