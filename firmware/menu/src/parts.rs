//! The panel and the guard, each with the pages it shares with the others, as it runs in a
//! partition of its own (`docs/machine-dock.md`, stage 2). [`crate::outside`] has the two that
//! aren't trusted, the app and the pretend table.
//!
//! A part takes its turns by a clock of its own, whatever the others do, so none can hold it up. In
//! each turn it finds what was left for it since the last, and keeps what it had where nothing new
//! is there. What an app left is found as any words there may be (`tentzhen_pages`).
//!
//! | page | left by | for |
//! |---|---|---|
//! | order | the panel | the guard: [`Order`] |
//! | wheel | the panel | the app: [`Turned`] |
//! | shown | the guard | the panel: [`Shown`] |
//! | look | the guard | the app: [`Seen`] |
//! | person | the guard | the app: [`Person`](crate::care::Person), in strips over [`PERSON_PAGES`] |
//! | said | the guard | the machine: a message of the dock's |
//! | answer | the machine | the guard: the same |
//! | ask | the app | the guard: which app, its press, and its aims |
//! | canvas | the app | the panel: [`Canvas`] |
//!
//! **A diary** is a page of a part's own that no other part maps. The part writes in it what it did
//! and when, for whoever looks at the computer's memory from outside.

use tentzhen_dock::{Aims, FRAME, Message, Readings, Things};
use tentzhen_ninep::page::{self, Long, Words};
use tentzhen_pages::{find, leave, shared};

use crate::apps::{App, Canvas};
use crate::cable::Counts;
use crate::care::{PERSON, Says};
use crate::guard::{Guard, Order, Shown, Want};
use crate::kinds::KINDS;
use crate::panel::{Damaged, Panel};
use crate::screen::{HEIGHT, Out, Screen};

/// The most bytes the panel sends to its terminal in a turn.
pub const SENDS: usize = 32;
/// How many pages of 4 KiB what an app may read of a person takes.
pub const PERSON_PAGES: usize = 11;

/// What the panel tells the app: the notches its wheel has turned, and how often "more here" and
/// "next" were said, since its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Turned {
    pub wheel: i32,
    pub more: u32,
    pub next: u32,
}

shared!(struct Turned { wheel, more, next });

/// What the guard tells the app of the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    /// The app that is live, and the press that started it.
    pub live: Option<(App, u32)>,
    /// Whether a run is on.
    pub open: bool,
    pub readings: Option<Readings>,
    pub things: Option<Things>,
    /// Whether what is on the person's pages is of now.
    pub person: bool,
}

shared!(struct Seen { live, open, readings, things, person });

/// What a part that has a clock writes in its diary of every turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Turns {
    pub turns: u32,
    /// When the last began, in milliseconds.
    pub now: u64,
    /// How long the longest but the first took, in microseconds.
    pub longest: u32,
    /// The most bytes of its stack it has used, as far as the partition's program has looked.
    pub stack: u32,
}

shared!(struct Turns { turns, now, longest, stack });

impl Turns {
    /// Counts one that began at `now`.
    pub fn began(&mut self, now: u64) {
        self.turns = self.turns.wrapping_add(1);
        self.now = now;
    }
}

/// The panel's diary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PanelDiary {
    pub turns: Turns,
    /// Whether it wants an app to run, and since when that is as it is, in milliseconds.
    pub wants: bool,
    pub since: u64,
}

shared!(struct PanelDiary { turns, wants, since });

/// The dock's message that was left in a page since the count was `last`, if there is one.
pub(crate) fn hear(page: &impl Words, last: &mut u32) -> Option<Message> {
    let mut room = [0; FRAME];
    let (count, frame) = page::take(page, *last, &mut room).ok()?;
    *last = count;
    Message::read(frame).ok()
}

/// Leaves a message of the dock's, and gives the page's new count. The longest there is fits in one
/// page (below).
pub(crate) fn say(page: &mut impl Words, message: &Message) -> Result<u32, Long> {
    let mut frame = [0; FRAME];
    let length = message.write(&mut frame);
    page::send(page, frame.get(..length).ok_or(Long)?)
}

const _: () = assert!(FRAME <= page::room(1024));
const _: () = assert!(PERSON.size() <= PERSON_PAGES * 1024);

/// The pages the panel shares.
pub struct PanelPages<W> {
    pub order: W,
    pub wheel: W,
    pub shown: W,
    pub canvas: W,
}

pub struct PanelPart {
    pub panel: Panel,
    pub shown: Shown,
    pub canvas: Canvas,
    pub screen: Screen,
    pub diary: PanelDiary,
    found: [u32; 2],
}

impl PanelPart {
    pub const fn new() -> Self {
        Self {
            panel: Panel::new(),
            shown: Shown::NOTHING,
            canvas: Canvas::EMPTY,
            screen: Screen::new(),
            diary: PanelDiary {
                turns: Turns {
                    turns: 0,
                    now: 0,
                    longest: 0,
                    stack: 0,
                },
                wants: false,
                since: 0,
            },
            found: [0; 2],
        }
    }

    /// One turn, with the keys that came since the last. What it draws goes to `out`.
    pub fn turn<W: Words>(
        &mut self,
        now: u64,
        keys: impl IntoIterator<Item = Result<u8, Damaged>>,
        pages: &mut PanelPages<W>,
        out: &mut impl Out,
    ) {
        self.diary.turns.began(now);
        let [shown, canvas] = &mut self.found;
        if let Some(found) = find(&pages.shown, shown) {
            self.shown = found;
        }
        if let Some(found) = find(&pages.canvas, canvas) {
            self.canvas = found;
        }
        for key in keys {
            self.panel.key(now, key, &self.shown);
        }
        let order = self.panel.turn(now, &self.shown);
        // Each fits in its page (`every_part_s_things_fit_in_their_pages`).
        let _ = leave(&mut pages.order, &order);
        let wants = order.want != Want::Stop;
        if wants != self.diary.wants {
            (self.diary.wants, self.diary.since) = (wants, now);
        }
        let (more, next) = self.panel.more_and_next();
        let turned = Turned {
            wheel: self.panel.wheel(),
            more,
            next,
        };
        let _ = leave(&mut pages.wheel, &turned);
        self.panel.draw(&self.shown, &self.canvas, &mut self.screen);
        if !wants {
            self.speed();
        }
        let most = SENDS.min(out.room());
        self.screen.send(out, most);
    }

    /// While nothing runs, the last row says how long the panel's longest turn took, and the
    /// guard's: how near each is to its time in the schedule. The row above it says how the line to
    /// the machine has gone, when there is one.
    fn speed(&mut self) {
        let row = HEIGHT - 1;
        for (column, text) in [(0, SPEED), (34, b"us; guard"), (54, b"us")] {
            self.screen.text(row, column, text);
        }
        self.screen.count(row, 23, self.diary.turns.longest);
        self.screen.count(row, 43, self.shown.longest);
        if let Some(line) = &self.shown.line {
            for (column, text) in [(0, LINE), (31, b"; messages cut")] {
                self.screen.text(row - 1, column, text);
            }
            self.screen.count(row - 1, 21, line.lost);
            self.screen.count(row - 1, 47, line.unsent);
        }
    }
}

/// How the row that says how long the longest turns took begins.
pub const SPEED: &[u8] = b"longest turns: panel";
/// How the row begins that says how often the guard's port lost bytes, or had them damaged, and how
/// many messages it could not send whole.
pub const LINE: &[u8] = b"the line: bytes lost";

impl Default for PanelPart {
    fn default() -> Self {
        Self::new()
    }
}

/// The pages the guard shares.
pub struct GuardPages<W> {
    pub order: W,
    pub ask: W,
    pub answer: W,
    pub shown: W,
    pub look: W,
    pub person: W,
    pub said: W,
}

pub struct GuardPart {
    pub guard: Guard,
    pub diary: Turns,
    /// How its line to the machine has gone, when the machine is at the end of one
    /// ([`crate::cable`]): the panel is told, and shows it.
    pub line: Option<Counts>,
    order: Order,
    found: [u32; 3],
}

impl GuardPart {
    /// `number` is [`Guard::new`]'s.
    pub fn new(number: u32) -> Self {
        Self {
            guard: Guard::new(KINDS, number),
            diary: Turns::default(),
            line: None,
            order: Order {
                beat: 0,
                want: Want::Stop,
                says: Says::default(),
            },
            found: [0; 3],
        }
    }

    /// One turn. What it says to the machine is left before all else.
    pub fn turn<W: Words>(&mut self, now: u64, pages: &mut GuardPages<W>) {
        self.diary.began(now);
        let [order, answer, ask] = &mut self.found;
        if let Some(found) = find(&pages.order, order) {
            self.order = found;
        }
        let answer = hear(&pages.answer, answer);
        self.guard.look(now, answer.as_ref(), &self.order);
        if let Some((app, press, aims)) = find::<(App, u32, Aims)>(&pages.ask, ask) {
            // One that is refused is refused: the app is told of it by the rules, if at all.
            let _ = self.guard.ask(app, press, &aims);
        }
        let _ = say(&mut pages.said, &self.guard.say());

        let shown = Shown {
            longest: self.diary.longest,
            line: self.line,
            ..self.guard.shown()
        };
        let changed = self.guard.changed();
        let person = self.guard.care().map(|care| care.person());
        if let Some(person) = &person {
            let _ = person.leave(&mut pages.person, changed);
        }
        // After the person's, so that an app that finds this finds the other of the same turn.
        let seen = Seen {
            live: shown.live,
            open: shown.open,
            readings: shown.readings,
            things: shown.things,
            person: person.is_some(),
        };
        let _ = leave(&mut pages.look, &seen);
        let _ = leave(&mut pages.shown, &shown);
    }
}
