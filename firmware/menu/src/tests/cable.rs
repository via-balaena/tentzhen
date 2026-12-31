//! The guard and the pretend table at the two ends of a serial line, as it is to be on the board: a
//! port that holds 16 bytes each way and loses what has no room, bytes that take their time, a
//! schedule that takes the processor from the guard wherever it is, and an adapter that is slow to
//! hold back. The guard's end is the one the board is to run ([`crate::cable`]), through the
//! port's own driver. The line, the port and the times are this file's.
//!
//! Of the port only what was measured or read is in it (`docs/machine-dock.md`, "The second serial
//! port"). How long the guard's turn, a look at the port, the adapter and the Mac take is not
//! known, so each is a number of [`Line`], and the tests say up to which it goes well.

extern crate std;

use core::cell::{Cell, RefCell};

use std::boxed::Box;
use std::collections::VecDeque;
use std::vec;
use std::vec::Vec;

use tentzhen_dock::line::{Ear, LINE, put};
use tentzhen_dock::{FRAME, Message};
use tentzhen_ninep::page;
use tentzhen_ns16550::{self as port, Uart};
use tentzhen_touch::session::Stage;

use super::parts::agrees;
use super::table::make;
use super::{ENTER, Terminal, rounds};
use crate::cable::{Cable, Lost, Port, TURN};
use crate::guard::Place;
use crate::outside::{AppPages, AppPart, TablePages, TablePart};
use crate::panel::{CLEAN, Damaged, NEXT};
use crate::parts::{GuardPages, GuardPart, LINE as SAYS_LINE, PERSON_PAGES, PanelPages, PanelPart};
use crate::world::ROUND;

/// A page, as each of the two that share it has it.
type Page<'a> = &'a [Cell<u32>];

// The model's times are in nanoseconds.
const US: u64 = 1_000;
const MS: u64 = 1_000_000;
/// The panel's time in each round, which comes before the guard's.
const PANEL: u64 = 2 * MS;
/// How often the table looks at its clock, whether or not anything was said to it.
const LOOKS: u64 = 4 * MS;
/// How many bytes the adapter keeps to send. An answer it has no room for is let go whole.
const ROOM: usize = 2_048;

/// What is wrong with the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wrong {
    Nothing,
    /// The wire that holds the table back is off, and the adapter sends as it likes.
    NoWire,
    /// The same wire says "wait" for ever.
    Waits,
    /// Nothing the guard sends comes to the table.
    ToTable,
    /// Nothing the table sends comes to the port.
    ToGuard,
    /// The adapter sends without end, whatever the wire says.
    Babbles,
    /// The port takes no more to send, and none of what it has goes out.
    Jammed,
}

/// What the line and both its ends are like.
#[derive(Clone, Copy, Debug)]
struct Line {
    baud: u64,
    /// How long the guard has the processor for in each round.
    turn: u64,
    /// How long the guard's own turn takes, but for the port.
    works: u64,
    /// How long each read or write of the port or the clock takes.
    access: u64,
    /// How long from a message's last byte to the first of its answer.
    answers: u64,
    wrong: Wrong,
    /// How long the adapter takes to do as the wire says, whichever way it changed.
    reacts: u64,
}

/// The guard's work is what its longest turn took on QEMU, and its time is what the table leaves.
const AS_PLANNED: Line = Line {
    baud: 1_500_000,
    turn: TURN * US,
    works: 600 * US,
    access: 500,
    answers: 2 * MS,
    wrong: Wrong::Nothing,
    reacts: 20 * US,
};

/// The port, the line, the adapter and the table, and the time all of them are at.
struct Model<'a> {
    at: u64,
    line: Line,
    /// When the guard's time in this round began, and how often it ran out in the middle of a turn.
    slot: u64,
    cuts: u32,
    // The port.
    rts: bool,
    came: VecDeque<u8>,
    lost: bool,
    losts: u32,
    going: VecDeque<u8>,
    /// The byte on its way out, and when it is gone.
    leaves: Option<(u64, u8)>,
    // The adapter: what it has to send and from when, what is on its way, and when the wire last
    // changed.
    has: VecDeque<(u64, u8)>,
    arrives: Option<(u64, u8)>,
    changed: u64,
    // The table.
    ear: Ear,
    messages: VecDeque<(u64, Vec<u8>)>,
    looks: u64,
    table: TablePart,
    pages: TablePages<Page<'a>>,
    found: u32,
    /// When a Stop first came to it since this was nothing, and when it was last seen driven.
    stopped: Option<u64>,
    driven: u64,
}

impl Model<'_> {
    /// How long a byte takes: a start, eight bits and a stop.
    fn byte(&self) -> u64 {
        10 * 1_000 * MS / self.line.baud
    }

    /// The guard spends so long. When its time in the round runs out, it goes on in the next.
    fn passes(&mut self, mut time: u64) {
        loop {
            let ends = self.slot + self.line.turn;
            let left = ends.saturating_sub(self.at);
            if time < left {
                return self.to(self.at + time);
            }
            time -= left;
            self.cuts += 1;
            self.slot += ROUND * MS;
            self.to(self.slot);
        }
    }

    /// When the adapter's next byte would set out, if it may.
    fn sets_out(&self) -> Option<u64> {
        if self.line.wrong == Wrong::Babbles && self.has.is_empty() {
            return self.arrives.is_none().then_some(self.at);
        }
        let (from, _) = self.has.front().filter(|_| self.arrives.is_none())?;
        let at = self.at.max(*from);
        let knows = self.changed + self.line.reacts;
        match (self.line.wrong, self.rts) {
            (Wrong::NoWire | Wrong::Babbles, _) => Some(at),
            (Wrong::Waits, _) => None,
            (_, true) => Some(at.max(knows)),
            (_, false) => (at < knows).then_some(at),
        }
    }

    /// All that happens until `then`, in its order.
    fn to(&mut self, then: u64) {
        loop {
            let next = [
                self.leaves.map(|(at, _)| at),
                self.arrives.map(|(at, _)| at),
                self.sets_out(),
                self.messages.front().map(|(at, _)| *at),
                Some(self.looks),
            ];
            let (Some(at), which) = next
                .into_iter()
                .zip(0..)
                .filter(|(at, _)| at.is_some())
                .min()
                .unwrap()
            else {
                unreachable!()
            };
            if at > then {
                break;
            }
            self.at = at;
            match which {
                0 => self.gone(),
                1 => {
                    let (_, byte) = self.arrives.take().unwrap();
                    if self.line.wrong == Wrong::ToGuard {
                    } else if self.came.len() < port::QUEUE {
                        self.came.push_back(byte);
                    } else {
                        self.lost = true;
                        self.losts += 1;
                    }
                }
                2 => {
                    let (_, byte) = self.has.pop_front().unwrap_or((at, 0x55));
                    self.arrives = Some((at + self.byte(), byte));
                }
                3 => {
                    let (_, frame) = self.messages.pop_front().unwrap();
                    if matches!(Message::read(&frame), Ok(Message::Stop { .. })) {
                        self.stopped.get_or_insert(at);
                    }
                    page::send(&mut self.pages.said, &frame).unwrap();
                    self.table();
                }
                _ => {
                    self.looks += LOOKS;
                    self.table();
                }
            }
        }
        self.at = then;
    }

    /// The byte on its way out is gone, and the next sets out.
    fn gone(&mut self) {
        if self.line.wrong == Wrong::Jammed {
            self.leaves = None;
            return;
        }
        if let Some((_, byte)) = self.leaves.take()
            && self.line.wrong != Wrong::ToTable
            && let Some(frame) = self.ear.take(byte)
        {
            let at = self.at + self.line.answers;
            self.messages.push_back((at, frame.to_vec()));
        }
        let next = self.going.pop_front();
        self.leaves = next.map(|byte| (self.at + self.byte(), byte));
    }

    fn table(&mut self) {
        self.table.turn(self.at / MS, &mut self.pages);
        let table = &self.table.room.table;
        if table.letting().is_none() && !table.parked() {
            self.driven = self.at;
        }
        let mut frame = [0; FRAME];
        if let Ok((count, frame)) = page::take(&self.pages.answer, self.found, &mut frame) {
            self.found = count;
            let mut out = [0; LINE];
            let long = put(frame, &mut out).unwrap();
            let at = self.at;
            if self.has.len() + long <= ROOM {
                self.has.extend(out[..long].iter().map(|byte| (at, *byte)));
            }
        }
    }
}

/// The port's registers, each four bytes of which the driver sees one.
struct Registers<'m, 'a>(&'m RefCell<Model<'a>>);

impl port::Registers for Registers<'_, '_> {
    fn read(&mut self, offset: usize) -> u8 {
        let mut model = self.0.borrow_mut();
        let access = model.line.access;
        model.passes(access);
        match offset {
            port::RBR => model.came.pop_front().expect("a byte waits"),
            port::LSR => {
                let lost = if std::mem::take(&mut model.lost) {
                    2
                } else {
                    0
                };
                let empty = if model.going.is_empty() {
                    port::LSR_THRE
                } else {
                    0
                };
                u8::from(!model.came.is_empty()) | lost | empty
            }
            port::MCR => {
                if model.rts {
                    port::MCR_RTS
                } else {
                    0
                }
            }
            _ => panic!("read {offset}"),
        }
    }

    fn write(&mut self, offset: usize, value: u8) {
        let mut model = self.0.borrow_mut();
        let access = model.line.access;
        model.passes(access);
        match offset {
            port::THR => {
                assert!(model.going.len() < port::QUEUE, "a byte with no room");
                model.going.push_back(value);
                if model.leaves.is_none() {
                    model.gone();
                }
            }
            port::MCR => {
                model.rts = value & port::MCR_RTS != 0;
                model.changed = model.at;
            }
            _ => panic!("wrote {offset}"),
        }
    }
}

/// The driver and a clock, as the guard has them.
struct Guards<'m, 'a> {
    uart: Uart<Registers<'m, 'a>>,
    model: &'m RefCell<Model<'a>>,
}

impl Port for Guards<'_, '_> {
    fn get(&mut self) -> Result<Option<u8>, Lost> {
        let byte = self.uart.get().map_err(|_| Lost)?;
        if byte.is_none() {
            // So that a run doesn't take for ever, it looks again only every five microseconds.
            self.model.borrow_mut().passes(5 * US);
        }
        Ok(byte)
    }
    fn fill(&mut self, bytes: &[u8]) -> usize {
        self.uart.fill(bytes)
    }
    fn lets_send(&mut self, may: bool) {
        self.uart.lets_send(may);
    }
    fn now(&mut self) -> u64 {
        let mut model = self.model.borrow_mut();
        let access = model.line.access;
        model.passes(access);
        model.at / US
    }
}

/// Every page there is but the two the table has for itself, one after another, all nothing.
struct Memory([Vec<Cell<u32>>; 11]);

impl Memory {
    fn new() -> Self {
        let page = |pages: usize| vec![Cell::new(0); pages * 1_024];
        Self([1, 1, 1, 1, PERSON_PAGES, 1, 1, 1, 1, 1, 1].map(page))
    }
}

/// The brain's three parts on the board, and the table at the end of the line.
struct Board<'m, 'a> {
    round: u64,
    panel: (PanelPart, PanelPages<Page<'a>>),
    guard: (GuardPart, GuardPages<Page<'a>>, Cable, Guards<'m, 'a>),
    app: (Box<AppPart>, AppPages<Page<'a>>),
    model: &'m RefCell<Model<'a>>,
    terminal: Terminal,
}

fn model(memory: &Memory, line: Line, person: u64) -> RefCell<Model<'_>> {
    let [.., said, answer] = memory.0.each_ref().map(|page| &page[..]);
    RefCell::new(Model {
        at: 0,
        line,
        slot: 0,
        cuts: 0,
        rts: false,
        came: VecDeque::new(),
        lost: false,
        losts: 0,
        going: VecDeque::new(),
        leaves: None,
        has: VecDeque::new(),
        arrives: None,
        changed: 0,
        ear: Ear::new(),
        messages: VecDeque::new(),
        looks: 0,
        table: TablePart::new(make(person), 77, 3_000),
        pages: TablePages { said, answer },
        found: 0,
        stopped: None,
        driven: 0,
    })
}

impl<'m, 'a> Board<'m, 'a> {
    fn new(memory: &'a Memory, model: &'m RefCell<Model<'a>>) -> Self {
        let [
            order,
            wheel,
            shown,
            look,
            person,
            said,
            answer,
            ask,
            canvas,
            ..,
        ] = memory.0.each_ref().map(|page| &page[..]);
        Self {
            round: 0,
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
                    person,
                    said,
                },
                Cable::new(),
                Guards {
                    uart: Uart::new(Registers(model)),
                    model,
                },
            ),
            app: (
                Box::default(),
                AppPages {
                    look,
                    wheel,
                    person,
                    ask,
                    canvas,
                },
            ),
            model,
            terminal: Terminal::new(),
        }
    }

    /// The panel, the guard and the app, each in its time. A turn of the guard's that is cut off
    /// goes on in the next round, and the other two miss theirs in between.
    fn round(&mut self, keys: &[Result<u8, Damaged>]) {
        self.round += 1;
        let began = (self.round * ROUND * MS).max(self.model.borrow().at);
        self.round = began / (ROUND * MS);
        let began = self.round * ROUND * MS;
        let (panel, pages) = &mut self.panel;
        let (at, keys) = (began / MS, keys.iter().copied());
        panel.turn(at, keys, pages, &mut self.terminal);
        let works = {
            let mut model = self.model.borrow_mut();
            model.slot = began + PANEL;
            let slot = model.slot.max(model.at);
            model.to(slot);
            model.line.works
        };
        let (guard, pages, cable, port) = &mut self.guard;
        cable.turn(port, pages, |port, pages, counts| {
            port.model.borrow_mut().passes(works);
            guard.line = Some(counts);
            guard.turn(port.now() / 1_000, pages);
        });
        let (app, pages) = &mut self.app;
        app.turn(pages);
    }

    fn go(&mut self, ms: u64) {
        let until = self.round + rounds(ms);
        while self.round < until {
            self.round(&[]);
        }
    }

    /// What the screen says of the line, while nothing runs: how often the port lost bytes, and
    /// how many messages were cut.
    fn says_of_the_line(&self) -> [u32; 2] {
        let row = self.terminal.cells[crate::screen::HEIGHT - 2];
        let row = std::str::from_utf8(&row).unwrap();
        let says = row
            .strip_prefix(std::str::from_utf8(SAYS_LINE).unwrap())
            .unwrap();
        let (lost, cut) = says.split_once("; messages cut").unwrap();
        [lost, cut].map(|count| count.trim().parse().unwrap())
    }

    /// Whether the run is on for so long, with the key for the next part every five seconds.
    fn goes_on(&mut self, ms: u64) -> bool {
        (0..ms / 5_000).all(|_| {
            self.go(5_000);
            let on = self.model.borrow().table.diary.run;
            self.round(&[Ok(NEXT)]);
            on
        })
    }

    /// From nothing to where an app is heard, by keys alone. Says whether it came to that.
    fn opens(&mut self) -> bool {
        self.go(3_500);
        self.round(&[Ok(CLEAN)]);
        self.round(&[ENTER]);
        let stage = |board: &Self| board.panel.0.shown.touch.map(|touch| touch.stage);
        for _ in 0..rounds(80_000) {
            self.round(&[]);
            if stage(self) == Some(Stage::Checks) {
                break;
            }
            if self.panel.0.shown.why.is_some() {
                return false;
            }
        }
        let Some(touch) = self
            .panel
            .0
            .shown
            .touch
            .filter(|t| t.stage == Stage::Checks)
        else {
            return false;
        };
        let keys = agrees(&touch, &self.model.borrow().table.room.body);
        for key in keys {
            self.round(&key.map(Ok).into_iter().collect::<Vec<_>>());
        }
        self.go(2 * ROUND);
        stage(self) == Some(Stage::Open)
    }
}

/// What came of a run.
#[derive(Debug, PartialEq, Eq)]
struct Came {
    how: How,
    /// The bytes the port lost, the messages the guard couldn't send, and the turns of its that
    /// were cut off.
    lost: u32,
    unsent: u32,
    cuts: u32,
}

#[derive(Debug, PartialEq, Eq)]
enum How {
    /// The brain never came to know the table.
    Unknown,
    /// It did, and no run went on for as long as is asked here.
    Stopped,
    /// The massage was still on when a key stopped it. So long after the panel's turn that took the
    /// key the table had the Stop, in microseconds.
    WentOn { key: u64 },
}

const WENT_WELL: [u32; 3] = [0; 3];

/// From nothing to a massage, which goes on for 40 s with the key for the next part every five
/// seconds, and then a key that stops it. Nobody is harmed, whatever comes of it.
fn massage(line: Line, person: u64) -> Came {
    let memory = Memory::new();
    let model = model(&memory, line, person);
    let mut board = Board::new(&memory, &model);
    board.go(3_000);
    let how = if board.panel.0.shown.place != Place::Ready {
        How::Unknown
    } else if !board.opens() || !board.goes_on(40_000) {
        How::Stopped
    } else {
        model.borrow_mut().stopped = None;
        let at = (board.round + 1) * ROUND * MS;
        board.round(&[Ok(b'z')]);
        board.go(500);
        assert!(!model.borrow().table.diary.run);
        // The screen is drawn a few cells at a time.
        board.go(1_000);
        let [lost, unsent] = board.says_of_the_line();
        let counts = board.guard.2.counts;
        assert_eq!([lost, unsent], [counts.lost, counts.unsent], "{line:?}");
        let stopped = model.borrow().stopped.unwrap();
        How::WentOn {
            key: (stopped - at) / US,
        }
    };
    let model = model.borrow();
    assert_eq!(model.table.diary.harms, 0, "{line:?}");
    Came {
        how,
        lost: model.losts,
        unsent: board.guard.2.counts.unsent,
        cuts: model.cuts,
    }
}

/// Each on a thread of its own.
fn all<T: Sync>(cases: &[T], on: impl Fn(&T) + Sync) {
    std::thread::scope(|scope| {
        for case in cases {
            scope.spawn(|| on(case));
        }
    });
}

/// Over a line at 1,500,000 baud, with the wire that holds the table back, a massage goes on with
/// every part in it. No byte is lost, no turn of the guard's is cut off, and the table has the Stop
/// within a round of the panel's turn that took the key.
#[test]
fn over_a_line_that_is_held_back_a_massage_goes_on_and_a_key_stops_it() {
    all(&[0, 1, 2, 3, 4, 5], |person| {
        let came = massage(AS_PLANNED, *person);
        let How::WentOn { key } = came.how else {
            panic!("{person}: {came:?}");
        };
        assert!(key < ROUND * MS / US, "{person}: {key}");
        assert_eq!([came.lost, came.unsent, came.cuts], WENT_WELL, "{person}");
    });
}

/// How far each thing may be from the plan, alone, with the others as planned: at the first of each
/// two all goes as well, and at the second no massage goes on. In between is not looked at.
///
/// The answer's is the round's: the guard's listening to its end, its work, its message, the wait
/// and the answer have to fit in one. If they don't, each answer comes later in the guard's turn
/// than the one before, until one is missed.
#[test]
fn how_slow_each_end_of_the_line_may_be() {
    let plan = AS_PLANNED;
    let answers = |ms| Line {
        answers: ms * MS,
        ..plan
    };
    let reacts = |us| Line {
        reacts: us * US,
        ..plan
    };
    let access = |ns| Line { access: ns, ..plan };
    let works = |us| Line {
        works: us * US,
        ..plan
    };
    let turn = |us| Line {
        turn: us * US,
        ..plan
    };
    let baud = |baud| Line { baud, ..plan };
    let cases = [
        (answers(7), answers(8)),
        (reacts(250), reacts(300)),
        (access(3_000), access(5_000)),
        (works(2_000), works(4_000)),
        (turn(4_500), turn(4_000)),
        // The port has no speed between these two.
        (baud(1_500_000), baud(750_000)),
    ];
    all(&cases, |(well, not)| {
        let came = massage(*well, 1);
        assert!(matches!(came.how, How::WentOn { .. }), "{well:?}: {came:?}");
        assert_eq!([came.lost, came.unsent, came.cuts], WENT_WELL, "{well:?}");
        let came = massage(*not, 1);
        assert!(!matches!(came.how, How::WentOn { .. }), "{not:?}: {came:?}");
    });
}

/// The control: without the wire the port loses what the table says while the guard is away, and
/// the brain never comes to know the table.
#[test]
fn without_the_wire_the_brain_never_knows_the_table() {
    let wrong = Wrong::NoWire;
    let came = massage(
        Line {
            wrong,
            ..AS_PLANNED
        },
        1,
    );
    assert_eq!(came.how, How::Unknown);
    assert!(came.lost > 10_000, "{came:?}");
}

/// The line fails in the middle of a massage, in each way it can here. The table is driven no
/// longer than a target holds and a round, both hands go to their places, and nobody is harmed. No
/// turn of the guard's is longer than its time. Once the line is well again the brain knows the
/// table, and no run begins by itself.
#[test]
fn a_line_that_fails_ends_the_run_and_none_begins_by_itself() {
    let cases = [
        Wrong::NoWire,
        Wrong::Waits,
        Wrong::ToTable,
        Wrong::ToGuard,
        Wrong::Babbles,
        Wrong::Jammed,
    ];
    all(&cases, |wrong| {
        let memory = Memory::new();
        let model = model(&memory, AS_PLANNED, 1);
        let mut board = Board::new(&memory, &model);
        board.go(3_000);
        assert!(board.opens() && board.goes_on(20_000), "{wrong:?}");
        assert!(!model.borrow().table.diary.parked, "{wrong:?}");
        model.borrow_mut().line.wrong = *wrong;
        let failed = model.borrow().at;
        board.go(10_000);
        {
            let model = model.borrow();
            let diary = &model.table.diary;
            assert!(diary.parked, "{wrong:?}");
            let on = (model.driven - failed) / MS;
            assert!((1..=100 + ROUND).contains(&on), "{wrong:?}: {on}");
            assert_eq!((diary.harms, model.cuts), (0, 0), "{wrong:?}");
        }
        assert!(board.panel.0.shown.live.is_none(), "{wrong:?}");
        {
            let mut model = model.borrow_mut();
            model.line.wrong = Wrong::Nothing;
            if *wrong == Wrong::Jammed {
                model.gone();
            }
        }
        board.go(1_000);
        assert_eq!(board.panel.0.shown.place, Place::Ready, "{wrong:?}");
        assert!(!model.borrow().table.diary.run, "{wrong:?}");
        // And the screen says what of it the port could tell.
        let [lost, unsent] = board.says_of_the_line();
        assert_eq!(
            [lost > 0, unsent > 0],
            [
                matches!(wrong, Wrong::NoWire | Wrong::Babbles),
                *wrong == Wrong::Jammed
            ],
            "{wrong:?}: {lost} {unsent}"
        );
    });
}

/// The Hello is lost on its way, and the brain asks again and knows the table.
#[test]
fn a_hello_that_is_lost_is_asked_for_again() {
    let memory = Memory::new();
    let model = model(&memory, AS_PLANNED, 1);
    let mut board = Board::new(&memory, &model);
    let asks = |board: &Board| {
        let mut frame = [0; FRAME];
        let said = page::take(&board.guard.1.said, 0, &mut frame);
        said.is_ok_and(|(_, frame)| matches!(Message::read(frame), Ok(Message::Who { .. })))
    };
    while !asks(&board) {
        board.round(&[]);
        assert!(board.round < 20);
    }
    model.borrow_mut().line.wrong = Wrong::ToGuard;
    board.go(3 * ROUND);
    model.borrow_mut().line.wrong = Wrong::Nothing;
    assert_ne!(board.panel.0.shown.place, Place::Ready);
    board.go(10 * ROUND);
    assert_eq!(board.panel.0.shown.place, Place::Ready);
}

/// A line that never ends, on a port so slow that a byte is there each time the guard looks. The
/// guard still takes its turn in each round, inside its time.
#[test]
fn a_line_that_never_ends_doesn_t_keep_the_guard() {
    let line = Line {
        wrong: Wrong::Babbles,
        access: 4_000,
        ..AS_PLANNED
    };
    let memory = Memory::new();
    let model = model(&memory, line, 1);
    let mut board = Board::new(&memory, &model);
    board.go(1_200);
    assert_eq!(u64::from(board.guard.0.diary.turns), rounds(1_200));
    assert_eq!(model.borrow().cuts, 0);
}

/// A clock that goes back in the middle of a turn, and stands. The turn ends.
#[test]
fn a_clock_that_goes_back_ends_the_turn() {
    struct Back(u64);
    impl Port for Back {
        fn get(&mut self) -> Result<Option<u8>, Lost> {
            Ok(None)
        }
        fn fill(&mut self, _: &[u8]) -> usize {
            0
        }
        fn lets_send(&mut self, _: bool) {}
        fn now(&mut self) -> u64 {
            std::mem::take(&mut self.0)
        }
    }
    let memory = Memory::new();
    let model = model(&memory, AS_PLANNED, 1);
    let mut board = Board::new(&memory, &model);
    let (guard, pages, cable, _) = &mut board.guard;
    cable.turn(&mut Back(1_000), pages, |_, pages, _| guard.turn(12, pages));
    assert_eq!((guard.diary.turns, cable.counts.unsent), (1, 1));
}
