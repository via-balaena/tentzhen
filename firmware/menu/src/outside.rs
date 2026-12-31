//! The two parts nothing rests on, each with the pages it shares, as it runs in a partition of its
//! own: the apps, and the pretend massage table that stands in for a machine at the dock.
//! [`crate::parts`] says what each page holds.

use tentzhen_dock::{Ended, Message};
use tentzhen_massage::body::Make;
use tentzhen_massage::room::Room;
use tentzhen_massage::table::STEP;
use tentzhen_ninep::page::Words;
use tentzhen_pages::{find, find_over, leave, shared};
use tentzhen_touch::had::Account;
use tentzhen_touch::map::Map;

use crate::apps::{Apps, Canvas, Look};
use crate::care::{Facts, Person};
use crate::parts::{Seen, Turned, Turns, hear, say};

/// The pages the app shares.
pub struct AppPages<W> {
    pub look: W,
    pub wheel: W,
    pub person: W,
    pub ask: W,
    pub canvas: W,
}

/// The app's diary. It has no clock, so it counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct AppDiary {
    pub turns: u32,
    /// The turns in which a person's map was open to it, so that what it asked was heard.
    pub heard: u32,
    /// What it did after it was taken over ([`crate::wild`]).
    pub wild: u32,
    /// The most bytes of its stack it has used, as in [`Turns::stack`].
    pub stack: u32,
}

shared!(struct AppDiary { turns, heard, wild, stack });

/// All the apps, of which one at the most is live. It has no clock: it takes a turn when the guard
/// has left it something new.
pub struct AppPart {
    apps: Apps,
    canvas: Canvas,
    turned: Turned,
    /// What the guard let it read of the person last, and whether it is all there.
    person: (Facts, Account, Option<Map>),
    whole: bool,
    pub diary: AppDiary,
    found: [u32; 3],
}

impl AppPart {
    pub const fn new() -> Self {
        Self {
            apps: Apps::new(),
            canvas: Canvas::EMPTY,
            turned: Turned {
                wheel: 0,
                more: 0,
                next: 0,
            },
            person: (Facts::NONE, Account::new(), None),
            whole: false,
            diary: AppDiary {
                turns: 0,
                heard: 0,
                wild: 0,
                stack: 0,
            },
            found: [0; 3],
        }
    }

    /// What it has drawn.
    pub fn canvas(&self) -> &Canvas {
        &self.canvas
    }

    /// A turn, if there is anything new to take one for. Says whether there was.
    pub fn turn<W: Words>(&mut self, pages: &mut AppPages<W>) -> bool {
        let [look, wheel, person] = &mut self.found;
        let Some(seen) = find::<Seen>(&pages.look, look) else {
            return false;
        };
        self.diary.turns = self.diary.turns.wrapping_add(1);
        if let Some(found) = find(&pages.wheel, wheel) {
            self.turned = found;
        }
        if let Some(whole) = find_over(&pages.person, person, &mut self.person) {
            self.whole = whole;
        }
        let Some((app, press)) = seen.live else {
            return true;
        };
        let look = Look {
            press: Some(press),
            running: seen.open,
            readings: seen.readings,
            things: seen.things,
            wheel: self.turned.wheel,
            more: self.turned.more,
            next: self.turned.next,
        };
        let (facts, had, map) = &self.person;
        let person = (self.whole && seen.person).then_some(Person {
            facts: *facts,
            had,
            map: map.as_ref(),
        });
        if person.is_some_and(|person| person.map.is_some()) {
            self.diary.heard = self.diary.heard.wrapping_add(1);
        }
        // The ask first: what is drawn can wait.
        if let Some(aims) = self.apps.turn(app, &look, person, &mut self.canvas) {
            let _ = leave(&mut pages.ask, &(app, press, aims));
        }
        let _ = leave(&mut pages.canvas, &self.canvas);
        true
    }
}

impl Default for AppPart {
    fn default() -> Self {
        Self::new()
    }
}

/// The pages the table shares.
pub struct TablePages<W> {
    pub said: W,
    pub answer: W,
}

/// The table's diary: what is so in the pretend room, and not what the brain was told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableDiary {
    pub turns: Turns,
    /// Whether a run is on, by the table's last answer, since when that is as it is, in
    /// milliseconds, and what ended the last one.
    pub run: bool,
    pub since: u64,
    pub ended: Ended,
    /// What each hand presses with, in thousandths of a newton, the most either has, and when one
    /// last touched them, in milliseconds.
    pub presses: [i32; 2],
    pub hardest: i32,
    pub touched: u64,
    /// Whether both hands are in their places.
    pub parked: bool,
    /// How many of the judge's lines were crossed.
    pub harms: u32,
}

shared!(struct TableDiary {
    turns, run, since, ended, presses, hardest, touched, parked, harms,
});

/// The pretend table with nobody on it, until someone lies down.
pub struct TablePart {
    pub room: Room,
    pub diary: TableDiary,
    /// How long after its first turn they do, in milliseconds.
    lies: u64,
    first: Option<u64>,
    /// The time the room has come to.
    at: u64,
    found: u32,
}

impl TablePart {
    /// `number` is to be new at each start, as the machine's own of the dock's.
    pub fn new(make: Make, number: u32, lies: u64) -> Self {
        let mut room = Room::new(make, number);
        room.body.here = false;
        Self {
            room,
            diary: TableDiary {
                turns: Turns::default(),
                run: false,
                since: 0,
                ended: Ended::None,
                presses: [0; 2],
                hardest: 0,
                touched: 0,
                parked: false,
                harms: 0,
            },
            lies,
            first: None,
            at: 0,
            found: 0,
        }
    }

    /// One turn: the room goes on to `now`, and then the table hears what was said to it.
    pub fn turn<W: Words>(&mut self, now: u64, pages: &mut TablePages<W>) {
        self.diary.turns.began(now);
        let first = *self.first.get_or_insert_with(|| {
            self.at = now;
            now
        });
        if now.saturating_sub(first) >= self.lies {
            self.room.body.here = true;
        }
        // In whole steps. What is left over is for the next turn.
        let step = u64::from(STEP.unsigned_abs());
        let steps = now.saturating_sub(self.at) / step;
        self.at += steps * step;
        let ms = i32::try_from(steps * step).unwrap_or(i32::MAX);
        let message = hear(&pages.said, &mut self.found);
        let answer = self.room.turn(ms, message.as_ref());
        if let Some(answer) = &answer {
            let _ = say(&mut pages.answer, answer);
        }
        self.writes(now, answer.as_ref());
    }

    fn writes(&mut self, now: u64, answer: Option<&Message>) {
        let diary = &mut self.diary;
        if let Some(Message::Status { said, .. }) = answer {
            if said.run != diary.run {
                (diary.run, diary.since) = (said.run, now);
            }
            diary.ended = said.ended;
        }
        let hands = &self.room.table.hands;
        diary.presses = hands.each_ref().map(|hand| hand.force);
        diary.hardest = diary.presses.into_iter().fold(diary.hardest, i32::max);
        if hands.iter().any(|hand| hand.touches()) {
            diary.touched = now;
        }
        diary.parked = self.room.table.parked();
        diary.harms = u32::try_from(self.room.judge.harms().count()).unwrap_or(u32::MAX);
    }
}
