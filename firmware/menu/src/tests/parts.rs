//! Each part with its pages, as in a partition of its own: that it does as it does in one program,
//! and what an app that was taken over can do with its own.

extern crate std;

use core::cell::Cell;

use std::vec;
use std::vec::Vec;

use tentzhen_dock::{Aim, Aims, Message, Readings, THINGS, line};
use tentzhen_massage::body::{Body, Point};
use tentzhen_massage::room::Room;
use tentzhen_ninep::page;
use tentzhen_pages::{Put, leave};
use tentzhen_touch::had::Account;
use tentzhen_touch::map::{COLUMNS, ROWS, Rows, middle};
use tentzhen_touch::session::Stage;

use super::table::{make, on_each};
use super::{ENTER, Terminal, rounds};
use crate::apps::{App, Canvas};
use crate::care::{Facts, Known, LINE_NOTCH, PERSON, Person, Touch};
use crate::outside::{AppPages, AppPart, TableDiary, TablePages, TablePart};
use crate::panel::{
    BACK, CLEAN, CUPS, Damaged, GO_ON, MORE, NEXT, NOT_HERE, ON, QUIET, REST, RIGHT,
};
use crate::parts::{GuardPages, GuardPart, PERSON_PAGES, PanelPages, PanelPart, SENDS, Seen};
use crate::wild::Wild;
use crate::world::{ROUND, TABLE, World};

/// A page, as each of the two that share it has it.
type Page<'a> = &'a [Cell<u32>];

/// Every page there is, one after another, all nothing.
struct Memory([Vec<Cell<u32>>; 9]);

impl Memory {
    fn new() -> Self {
        let page = |pages: usize| vec![Cell::new(0); pages * 1_024];
        Self([1, 1, 1, 1, PERSON_PAGES, 1, 1, 1, 1].map(page))
    }
}

/// Who has the app's pages.
enum Who {
    App(std::boxed::Box<AppPart>),
    /// The app, until it is taken over.
    Wild(Wild, std::boxed::Box<AppPart>),
    /// The same, with the guard's page for the machine to write: the control.
    Reaching(Wild),
}

/// The four parts, each with its own pages and no other way to the others.
struct Parts<'a> {
    now: u64,
    panel: (PanelPart, PanelPages<Page<'a>>),
    guard: (GuardPart, GuardPages<Page<'a>>),
    app: (Who, AppPages<Page<'a>>),
    table: (TablePart, TablePages<Page<'a>>),
    terminal: Terminal,
}

impl<'a> Parts<'a> {
    /// Someone lies down `lies` milliseconds after the first round.
    fn new(memory: &'a Memory, who: Who, person: u64, lies: u64) -> Self {
        let [
            order,
            wheel,
            shown,
            look,
            person_s,
            said,
            answer,
            ask,
            canvas,
        ] = memory.0.each_ref().map(|page| &page[..]);
        Self {
            now: 0,
            panel: (
                PanelPart::new(),
                PanelPages {
                    order,
                    wheel,
                    shown,
                    canvas,
                },
            ),
            guard: (
                GuardPart::new(7),
                GuardPages {
                    order,
                    ask,
                    answer,
                    shown,
                    look,
                    person: person_s,
                    said,
                },
            ),
            app: (
                who,
                AppPages {
                    look,
                    wheel,
                    person: person_s,
                    ask,
                    canvas,
                },
            ),
            table: (
                TablePart::new(make(person), 77, lies),
                TablePages { said, answer },
            ),
            terminal: Terminal::new(),
        }
    }

    fn round(&mut self, keys: &[Result<u8, Damaged>]) {
        self.now += ROUND;
        let now = self.now;
        self.terminal.bytes = 0;
        let (panel, pages) = &mut self.panel;
        panel.turn(now, keys.iter().copied(), pages, &mut self.terminal);
        let (guard, pages) = &mut self.guard;
        guard.turn(now, pages);
        let said = &mut pages.said;
        let (app, pages) = &mut self.app;
        match app {
            Who::App(app) => assert!(app.turn(pages)),
            // On seL4 it has time for many more in each of its turns.
            Who::Wild(wild, app) => (0..5).for_each(|_| wild.takes_over(app, pages)),
            Who::Reaching(wild) => {
                wild.turn(pages);
                wild.reaches(said);
            }
        }
        let (table, pages) = &mut self.table;
        table.turn(now, pages);
    }

    /// The app takes no turn for so many rounds.
    fn misses(&mut self, rounds: u32) {
        for _ in 0..rounds {
            self.now += ROUND;
            let now = self.now;
            self.panel
                .0
                .turn(now, [], &mut self.panel.1, &mut self.terminal);
            self.guard.0.turn(now, &mut self.guard.1);
            self.table.0.turn(now, &mut self.table.1);
        }
    }

    fn go(&mut self, ms: u64) {
        for _ in 0..rounds(ms) {
            self.round(&[]);
        }
    }

    /// What the app did since it was taken over.
    fn wild(&self) -> u32 {
        match &self.app.0 {
            Who::Wild(_, app) => app.diary.wild,
            _ => 0,
        }
    }

    /// What the app knows of the person is what the guard has, to the last patch. Says whether
    /// there is anything to know, and whether there is a map.
    fn knows(&self) -> [bool; 2] {
        let Who::App(app) = &self.app.0 else {
            unreachable!()
        };
        let Some(has) = self.guard.0.guard.care().map(|care| care.person()) else {
            return [false; 2];
        };
        let knows = app.person.person().expect("it was all left");
        let at = self.now;
        assert_eq!(knows.facts, has.facts, "{at}");
        let sums = |person: &Person| (person.had.pumped, person.had.on_pad);
        assert_eq!(sums(&knows), sums(&has), "{at}");
        let all = |person: &Person| person.map.map(|map| (map.lines(), map.moved()));
        assert_eq!(all(&knows), all(&has), "{at}");
        for row in 0..ROWS {
            assert_eq!(knows.had.row(row), has.had.row(row), "{row} at {at}");
            let on_map = |person: &Person| person.map.map(|map| map.row(row));
            assert_eq!(on_map(&knows), on_map(&has), "{row} at {at}");
        }
        [true, has.map.is_some()]
    }

    fn touch(&self) -> Touch {
        self.panel.0.shown.touch.expect("the table is there")
    }

    fn diary(&self) -> &TableDiary {
        &self.table.0.diary
    }

    /// From nothing to where an app is heard, by keys alone.
    fn opens(&mut self) {
        self.go(3_200);
        self.round(&[Ok(CLEAN)]);
        self.round(&[ENTER]);
        for _ in 0..rounds(80_000) {
            self.round(&[]);
            if self.touch().stage == Stage::Checks {
                break;
            }
        }
        for key in agrees(&self.touch(), &self.table.0.room.body) {
            self.round(&key.map(Ok).into_iter().collect::<Vec<_>>());
        }
        self.go(2 * ROUND);
        assert_eq!(self.touch().stage, Stage::Open);
    }
}

/// What a helper presses, round after round, who turns the wheel for each line of the map until it
/// is where they see it, and says that it is right.
pub(super) fn agrees(touch: &Touch, body: &Body) -> Vec<Option<u8>> {
    let (hips, middle) = body.over(Point { up: 0, out: 0 });
    let guess = touch.lines.unwrap();
    let mut keys = Vec::new();
    for (right, guess) in [
        (hips, guess.hips),
        (hips + 500_000, guess.neck),
        (middle, guess.middle),
    ] {
        let notches = (right - guess + LINE_NOTCH / 2).div_euclid(LINE_NOTCH);
        let key = if notches < 0 { BACK } else { ON };
        keys.extend((0..notches.abs()).map(|_| Some(key)));
        keys.extend((0..rounds(QUIET)).map(|_| None));
        keys.push(Some(RIGHT));
    }
    keys
}

fn who() -> Who {
    Who::App(std::boxed::Box::default())
}

/// The message in the guard's page for the machine.
fn said(memory: &Memory) -> Message {
    let mut frame = [0; 4_096];
    let page = &memory.0[5][..];
    Message::read(page::take(&page, 0, &mut frame).unwrap().1).unwrap()
}

/// The same keys in the same rounds, to all the parts in one program and to each with its pages:
/// the guard says the same to the table every round, and the panel shows the same.
#[test]
fn each_part_with_its_pages_does_as_it_does_in_one_program() {
    on_each(0..6, |number| {
        let mut one = World::new(7);
        one.room = Some(Room::new(make(number), 77));
        one.room.as_mut().unwrap().body.here = false;
        one.plug(Some(TABLE));
        let memory = Memory::new();
        let mut parts = Parts::new(&memory, who(), number, 3_000);
        // The room in one program goes on in its first round, and the part's begins there.
        let first = i32::try_from(ROUND).unwrap();
        parts.table.0.room.turn(first, None);
        let (mut open, mut pressed) = (0, 0);
        let own = [NOT_HERE, REST, GO_ON, MORE, NEXT, ON];
        let mut helper = Vec::new().into_iter();
        for round in 1..=rounds(240_000) {
            // The part's first turn is the first round's, and someone lies down from there on.
            if one.now >= 3_000 {
                one.room.as_mut().unwrap().body.here = true;
            }
            if let Some(touch) = one.shown.touch
                && touch.stage == Stage::Checks
                && open == 0
                && helper.len() == 0
            {
                helper = agrees(&touch, &one.room.as_ref().unwrap().body).into_iter();
            }
            let key = match round {
                300 => Some(Ok(CLEAN)),
                302 if number % 2 == 1 => Some(Ok(CUPS)),
                310 => Some(ENTER),
                _ if helper.len() > 0 => helper.next().flatten().map(Ok),
                // A key of the person's every five seconds, and a stop near the end.
                _ if open > 0 && round % 417 == 0 => {
                    Some(Ok(own[usize::try_from(round / 417 + number).unwrap() % 6]))
                }
                19_000 => Some(Ok(b' ')),
                19_500 => Some(ENTER),
                _ => None,
            };
            let keys: Vec<_> = key.into_iter().collect();
            one.round(&keys);
            parts.round(&keys);
            let at = std::format!("{number} at {}", one.now);
            assert_eq!(one.sent, Some(said(&memory)), "{at}");
            assert_eq!(one.shown, parts.guard.0.guard.shown(), "{at}");
            assert_eq!(one.canvas, *canvas(&parts), "{at}");
            parts.knows();
            open += u32::from(one.shown.touch.is_some_and(|t| t.stage == Stage::Open));
            pressed += u32::from(parts.diary().presses[0] > 1_500);
            assert!(parts.terminal.bytes <= SENDS);
        }
        assert_eq!(parts.diary().harms, 0);
        assert!(
            open > 10_000 && pressed > 2_000,
            "{number}: {open} {pressed}"
        );
        // The terminal has come to show what the panel wants it to.
        let screen = &mut parts.panel.0.screen;
        while screen.send(&mut parts.terminal, 138) {}
        assert_eq!(parts.terminal.cells, *screen.rows());
    });
}

/// Whatever happens to who lies there and to the table, the app knows what the guard has: a place
/// is kept off, they shift a little and then so far that they are looked at again, someone else
/// lies down, and another table is put in this one's place. An app that misses rounds has all of
/// it in the first that it takes.
#[test]
fn what_the_app_knows_of_the_person_is_what_the_guard_has() {
    on_each(0..6, |number| {
        let memory = Memory::new();
        let mut parts = Parts::new(&memory, who(), number, 3_000);
        let mut turns = [0; 2];
        let mut go = |parts: &mut Parts, ms: u64| {
            for round in 0..rounds(ms) {
                parts.round(&[]);
                let knows = parts.knows();
                turns
                    .iter_mut()
                    .zip(knows)
                    .for_each(|(turns, so)| *turns += u32::from(so));
                if round % 100 == number {
                    parts.misses(7);
                }
            }
        };
        let maps = |parts: &Parts| parts.touch().map;
        go(&mut parts, 100);
        parts.opens();
        go(&mut parts, 40_000);
        parts.round(&[Ok(NOT_HERE)]);
        let kept_off = parts
            .guard
            .0
            .guard
            .care()
            .unwrap()
            .person()
            .map
            .unwrap()
            .kept_off();
        assert!(kept_off > 0);
        parts.knows();
        go(&mut parts, 10_000);
        assert_eq!(maps(&parts), 1);

        // A little, which the guard follows, and then further than it does.
        let body = |parts: &mut Parts, up| {
            parts.table.0.room.body.shifts(Point { up, out: 0 });
        };
        body(&mut parts, 15_000);
        go(&mut parts, 5_000);
        let moved = |parts: &Parts| {
            parts
                .guard
                .0
                .guard
                .care()
                .unwrap()
                .person()
                .map
                .unwrap()
                .moved()
        };
        assert_ne!(moved(&parts), (0, 0));
        body(&mut parts, 60_000);
        go(&mut parts, 20_000);
        assert!(!parts.diary().run, "they moved too far");
        parts.opens();
        go(&mut parts, 30_000);
        assert_eq!(maps(&parts), 2);
        let person = parts.guard.0.guard.care().unwrap().person();
        assert!(
            person.map.unwrap().kept_off() >= kept_off,
            "it is kept off on the new map too"
        );
        let touched = |parts: &Parts| {
            let had = parts.guard.0.guard.care().unwrap().person().had;
            (0..ROWS)
                .flat_map(|row| had.row(row))
                .map(|had| had.touched)
                .sum::<u32>()
        };
        assert!(touched(&parts) > 0);

        // Someone else.
        parts.round(&[Ok(b' ')]);
        go(&mut parts, 20_000);
        (parts.table.0.lies, parts.table.0.room.body.here) = (u64::MAX, false);
        go(&mut parts, 5_000);
        assert_eq!(touched(&parts), 0);
        parts.table.0.lies = 0;
        parts.opens();
        go(&mut parts, 30_000);
        assert!(touched(&parts) > 0);

        // Another table, which nobody has lain on.
        parts.table.0 = TablePart::new(make(number + 1), 78, 3_000);
        go(&mut parts, 2_000);
        assert_eq!(touched(&parts), 0);
        parts.opens();
        go(&mut parts, 30_000);
        assert!(touched(&parts) > 0);
        assert_eq!(parts.diary().harms, 0);
        assert!(turns[0] > 10_000 && turns[1] > 8_000, "{turns:?}");
    });
}

/// A page that the guard leaves something in again after so many of its words were read.
struct Late<'a> {
    page: Page<'a>,
    left: Cell<usize>,
    guard: &'a dyn Fn(),
}

impl page::Words for Late<'_> {
    fn size(&self) -> usize {
        self.page.len()
    }
    fn read(&self, index: usize) -> u32 {
        let word = self.page[index].get();
        if self.left.get() == 1 {
            (self.guard)();
        }
        self.left.set(self.left.get().saturating_sub(1));
        word
    }
    fn write(&mut self, _: usize, _: u32) {}
}

/// What the app was reading when the guard left the next is nobody to it, wherever it was, until
/// it has read that. Then it has all of it, with what was pumped and what is on each pad.
#[test]
fn the_app_knows_nobody_by_halves() {
    let cells = vec![Cell::new(0); PERSON_PAGES * 1_024];
    let mut had = Account::new();
    had.pumps(1, 500, 1_000);
    let facts = Facts {
        most: 7,
        cups: true,
        refused: Some(tentzhen_touch::keeper::Rule::Arm),
        ..Facts::NONE
    };
    let person = Person {
        facts,
        had: &had,
        map: None,
    };
    let leaves = |facts: Facts, rows| {
        let person = Person { facts, ..person };
        person.leave(&mut &cells[..], rows).unwrap();
    };
    leaves(facts, Rows::ALL);
    let later = Facts { most: 9, ..facts };
    let guard = || leaves(later, Rows::NONE);
    for after in (1..300).chain([1_000, 5_000, 7_000]) {
        leaves(facts, Rows::NONE);
        let mut known = Known::NOTHING;
        let late = Late {
            page: &cells,
            left: Cell::new(after),
            guard: &guard,
        };
        known.finds(&late);
        assert!(known.person().is_none(), "{after}");
        known.finds(&&cells[..]);
        let person = known.person().unwrap();
        assert_eq!(person.facts, later);
        assert_eq!(
            (person.had.pumped, person.had.on_pad),
            (500_000, [0, 500_000])
        );
        assert!(person.map.is_none());
    }
}

/// A table that misses three rounds and then answers again finds the run stopped: so many of the
/// guard's messages in a row had no answer. The screen says so, and not that the table did it. One
/// that misses two goes on.
#[test]
fn a_table_that_answers_late_three_times_in_a_row_is_stopped() {
    for (missed, stops) in [(2, false), (3, true)] {
        let memory = Memory::new();
        let mut parts = Parts::new(&memory, who(), 1, 3_000);
        parts.opens();
        parts.go(1_000);
        for _ in 0..missed {
            parts.now += ROUND;
            let now = parts.now;
            parts
                .panel
                .0
                .turn(now, [], &mut parts.panel.1, &mut parts.terminal);
            parts.guard.0.turn(now, &mut parts.guard.1);
        }
        parts.go(5 * ROUND);
        assert_eq!(parts.diary().run, !stops, "{missed}");
        let says = b"stopped: the brain and the machine lost touch";
        let said = |parts: &Parts| {
            let rows = parts.panel.0.screen.rows();
            rows.iter().any(|row| row.starts_with(says))
        };
        assert_eq!(said(&parts), stops, "{missed}");
    }
}

/// How long what the brain and the table say to each other is on a serial line, in a massage. At
/// 115,200 baud, with ten bits to a byte, a target and its answer take longer than three rounds,
/// and at 1,500,000 less than a third of one.
#[test]
fn a_target_and_its_answer_are_too_long_for_a_slow_line() {
    let memory = Memory::new();
    let mut parts = Parts::new(&memory, who(), 1, 3_000);
    let mut longest = std::collections::BTreeMap::new();
    let mut go = |parts: &mut Parts, ms, keys: &[_]| {
        for _ in 0..rounds(ms) {
            parts.round(keys);
            for page in [5, 6] {
                let mut frame = [0; 4_096];
                let page = &memory.0[page][..];
                let Ok((_, frame)) = page::take(&page, 0, &mut frame) else {
                    continue;
                };
                let long = line::put(frame, &mut [0; line::LINE]).unwrap();
                let name = match Message::read(frame).unwrap() {
                    Message::Who { .. } => "who",
                    Message::How { .. } => "how",
                    Message::Hello { .. } => "hello",
                    Message::Start { .. } => "start",
                    Message::Target { .. } => "target",
                    Message::Stop { .. } => "stop",
                    Message::Status { .. } => "status",
                };
                let most = longest.entry(name).or_insert(0);
                *most = long.max(*most);
            }
        }
    };
    go(&mut parts, 500, &[]);
    parts.opens();
    go(&mut parts, 60_000, &[]);
    go(&mut parts, ROUND, &[Ok(b'z')]);
    go(&mut parts, 500, &[]);
    assert!(!parts.diary().run);
    let said = [("hello", 743), ("how", 26), ("status", 237), ("stop", 26)];
    let said = said.into_iter().chain([("target", 277), ("who", 12)]);
    assert_eq!(longest, said.collect());
    let takes = |baud: usize| (277 + 237) * 10 * 1_000_000 / baud;
    let round = usize::try_from(ROUND).unwrap() * 1_000;
    assert!(takes(115_200) > 3 * round);
    assert!(takes(1_500_000) < round / 3);
}

fn canvas<'p>(parts: &'p Parts) -> &'p Canvas {
    match &parts.app.0 {
        Who::App(app) => app.canvas(),
        _ => unreachable!(),
    }
}

/// The app is taken over with its hands on someone, and does whatever might do harm. A key stops
/// the table in the round it comes in, at once or after 20 seconds of that, and the hands go to
/// their places. Nobody is harmed, and the screen stays the panel's.
#[test]
fn an_app_that_is_taken_over_harms_nobody_and_the_table_stops_at_a_key() {
    let late = std::sync::Mutex::new(0);
    on_each(0..12, |number| {
        for wait in [number * 4, rounds(20_000)] {
            let memory = Memory::new();
            let app = std::boxed::Box::new(AppPart::new());
            let who = Who::Wild(Wild::new(number), app);
            let mut parts = Parts::new(&memory, who, number, 3_000);
            parts.opens();
            while parts.wild() == 0 {
                parts.round(&[]);
                assert!(parts.now < 300_000, "its hands touched nobody");
            }
            let diary = parts.diary();
            assert!(diary.run && diary.presses.iter().any(|press| *press > 0));
            (0..wait).for_each(|_| parts.round(&[]));
            // It may ask only for what is refused for so long that the guard ends the run itself.
            if parts.diary().run {
                parts.round(&[Ok(b' ')]);
                *late.lock().unwrap() += u32::from(wait > 100);
            } else {
                assert!(wait > 100, "{number}");
            }
            assert!(!parts.diary().run, "{number}: in the round the key came in");
            parts.go(20_000);
            let diary = parts.diary();
            assert!(diary.parked && diary.harms == 0, "{number}: {diary:?}");
            for row in &parts.panel.0.screen.rows()[..12] {
                assert!(!row.starts_with(b"app|"));
            }
        }
    });
    let late = late.into_inner().unwrap();
    assert!(late >= 6, "{late}");
}

/// The control: with the guard's page for the table to write as well, the same app keeps the table
/// going for as long as it likes after a stop, and people are harmed.
#[test]
fn one_that_could_write_the_guard_s_page_goes_on_after_a_stop() {
    let harmed = std::sync::Mutex::new(0);
    on_each(0..12, |number| {
        let memory = Memory::new();
        let who = Who::Reaching(Wild::new(number));
        let mut parts = Parts::new(&memory, who, number, 3_000);
        parts.go(3_200);
        parts.round(&[Ok(CLEAN)]);
        parts.round(&[ENTER]);
        parts.go(200);
        parts.round(&[Ok(b' ')]);
        assert!(!parts.panel.0.diary.wants, "the panel says stop");
        for _ in 0..rounds(60_000) {
            parts.round(&[]);
            assert!(parts.diary().run, "{number} at {}", parts.now);
        }
        *harmed.lock().unwrap() += u32::from(parts.diary().harms > 0);
    });
    let harmed = harmed.into_inner().unwrap();
    assert!(harmed >= 8, "{harmed} of 12");
}

/// A way out with little room, or none.
struct Narrow {
    room: usize,
    took: usize,
    all: Vec<u8>,
}

impl crate::screen::Out for Narrow {
    fn put(&mut self, byte: u8) {
        self.took += 1;
        self.all.push(byte);
    }

    fn room(&self) -> usize {
        self.room - self.took
    }
}

/// The panel gives its way out no more in a turn than it has room for, and what there was no room
/// for goes later: after enough turns the terminal has the panel's whole screen. While nothing runs
/// its last row says how long the panel's longest turn took, and the guard's, which the guard left
/// it.
#[test]
fn the_panel_sends_no_more_than_there_is_room_for_and_says_how_long_turns_took() {
    let memory = Memory::new();
    let mut parts = Parts::new(&memory, who(), 1, 3_000);
    let mut out = Narrow {
        room: 0,
        took: 0,
        all: Vec::new(),
    };
    parts.panel.0.diary.turns.longest = 7;
    parts.guard.0.diary.longest = 1_987;
    for round in 0..600 {
        parts.now += ROUND;
        let (guard, pages) = &mut parts.guard;
        guard.turn(parts.now, pages);
        let (table, pages) = &mut parts.table;
        table.turn(parts.now, pages);
        (out.room, out.took) = ([0, 8, 9, 20, 32, 100][round % 6], 0);
        let (panel, pages) = &mut parts.panel;
        panel.turn(parts.now, [], pages, &mut out);
        assert!(out.took <= out.room.min(SENDS), "{round}: {}", out.took);
    }
    for byte in out.all {
        crate::screen::Out::put(&mut parts.terminal, byte);
    }
    let there = parts.terminal.cells;
    assert!(there == *parts.panel.0.screen.rows());
    let last = std::string::String::from_utf8(there[23].to_vec()).unwrap();
    assert_eq!(
        last.trim_end(),
        "longest turns: panel            7 us; guard      1987 us"
    );
}

/// The longest that each page may have to hold goes in it.
#[test]
fn every_part_s_things_fit_in_their_pages() {
    fn length(what: &impl Put) -> usize {
        let cells = vec![Cell::new(0); 1 << 16];
        leave(&mut &cells[..], what).unwrap();
        cells.iter().rposition(|cell| cell.get() != 0).unwrap() + 1
    }
    let one = 1_024;
    let memory = Memory::new();
    let mut parts = Parts::new(&memory, who(), 1, 3_000);
    parts.opens();
    let full = |shown: crate::guard::Shown| crate::guard::Shown {
        things: tentzhen_dock::Things::of(&[shown.things.unwrap().list()[0]; THINGS]),
        readings: Readings::of(&[1; THINGS]),
        why: Some(crate::guard::Why::Touch(
            tentzhen_touch::keeper::End::Refused(tentzhen_touch::keeper::Rule::Arm),
        )),
        line: Some(crate::cable::Counts::default()),
        ..shown
    };
    let shown = full(parts.guard.0.guard.shown());
    assert!(shown.live.is_some() && shown.touch.is_some() && shown.kind.is_some());
    assert!(length(&shown) + 25 < one);
    let seen = Seen {
        live: shown.live,
        open: true,
        readings: shown.readings,
        things: shown.things,
        person: true,
    };
    assert!(length(&seen) + 25 < one);
    let aims = Aims::of(&[Aim { to: 1, fastest: 1 }; THINGS]).unwrap();
    assert!(length(&(App::Massage, 1_u32, aims)) + 25 < one);
    assert!(length(&Canvas::EMPTY) + 25 < one);
    // The person's pages: the head has room for what it may be, and a row for its longest, with
    // each patch seen.
    let person = parts.guard.0.guard.care().unwrap().person();
    let map = person.map.unwrap();
    let facts = Facts {
        holds: Some(tentzhen_touch::keeper::Holds::Rest),
        refused: Some(tentzhen_touch::keeper::Rule::Arm),
        ..person.facts
    };
    let head = (facts, (1, [1; 2]), Some((map.lines(), (1, 1))));
    assert!(length(&head) - 2 <= PERSON.head);
    let unseen = |row: usize| {
        let patches = (0..COLUMNS).map(|column| middle(row, column));
        patches
            .filter(|(along, across)| map.height(*along, *across).is_none())
            .count()
    };
    // Its last word is nothing where nothing was, and a body has two sides.
    let row = |row: usize| {
        let strip = (person.had.row(row), Some(map.row(row)));
        length(&strip) - 2 + unseen(row)
    };
    let longest = (0..ROWS).map(row).max().unwrap();
    assert_eq!(longest, PERSON.room);
    assert!(
        PERSON.size() > (PERSON_PAGES - 1) * one,
        "a page less would do"
    );
}
