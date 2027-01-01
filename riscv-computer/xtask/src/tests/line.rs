//! The brain with its table at this computer's end of a line, tried whole on a pretend board:
//! U-Boot at its prompt, the wires and the second port bit by bit ([`super::wires`]), the adapter's
//! own program, and once the image is started the brain's own panel, guard and app, each in its
//! time in the schedule. The guard reaches the port with the driver it has on the board, and finds
//! the port as the wire check left it. On the other side is the build tool as it is, with its
//! table.
//!
//! All of it goes by one pretend clock: the board's, whose tick is a bit on the wire. It stands
//! while this computer's side makes up its mind, and skips what is left of a wait once nothing is
//! on its way, so how fast this computer is changes nothing, and nothing here says that it is fast
//! enough. seL4 is not in it.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{ErrorKind, Read as _, Write as _};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use tentzhen_dock::Message;
use tentzhen_dock::line::Ear;
use tentzhen_line_adapter::Usb;
use tentzhen_massage::body::Make;
use tentzhen_menu::cable::{Cable, Lost, Port};
use tentzhen_menu::outside::{AppPages, AppPart};
use tentzhen_menu::parts::{GuardPages, GuardPart, PERSON_PAGES, PanelPages, PanelPart};
use tentzhen_menu::stands::{Part, Still};
use tentzhen_ns16550::{Registers, Uart};

use super::adapter::Socket;
use super::joined::Trying;
use super::ports::{Words as _, does};
use super::wires::{A_LINE, A_TURN, Both, RIGHT, Wired, World, Wrong};
use super::{Bytes, Timer, log_in, typed_for};
use crate::adapter::Asking;
use crate::brain::{Clocks, ROUND, Terminal, line_played};
use crate::guard::{Conversation, PROMPT};
use crate::ports::SECOND;
use crate::table::Table;
use crate::{Kernel, Result, uimage};

/// The adapter's port to this computer. While the brain runs, the pretend clock stands from when a
/// message is given here until its answer has come.
struct Held {
    socket: Socket,
    /// Whether bytes were given since the last that marks a frame's end.
    some: bool,
    /// Those that wait until a packet is full, or a frame ends.
    packet: Vec<u8>,
    its: Rc<Answers>,
}

#[derive(Default)]
struct Answers {
    /// Whether the clock stands for them.
    on: Cell<bool>,
    /// What came of them, and the adapter hasn't taken.
    came: RefCell<VecDeque<u8>>,
}

impl Usb for Held {
    fn open(&self) -> bool {
        true
    }

    fn take(&mut self, into: &mut [u8]) -> usize {
        let mut came = self.its.came.borrow_mut();
        if came.is_empty() {
            return self.socket.take(into);
        }
        let count = into.len().min(came.len());
        for (place, byte) in into.iter_mut().zip(came.drain(..count)) {
            *place = byte;
        }
        count
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        if !self.its.on.get() {
            return self.socket.give(bytes);
        }
        let (mut ends, mut asked) = (false, false);
        for byte in bytes {
            ends |= *byte == 0;
            asked |= *byte == 0 && self.some;
            self.some = *byte != 0;
        }
        self.packet.extend(bytes);
        if ends || self.packet.len() >= 64 {
            self.socket.give(&std::mem::take(&mut self.packet));
        }
        // What comes damaged has no answer.
        let long = Instant::now() + Duration::from_secs(1);
        while asked && Instant::now() < long {
            let mut piece = [0; 64];
            let count = self.socket.take(&mut piece);
            self.its.came.borrow_mut().extend(&piece[..count]);
            asked = count == 0;
            std::thread::yield_now();
        }
        bytes.len()
    }
}

/// The second port's registers, as the guard's partition has them.
struct Second<'a>(&'a RefCell<World>);

impl Registers for Second<'_> {
    fn read(&mut self, offset: usize) -> u8 {
        let at = SECOND + 4 * offset as u64;
        self.0.borrow().both().read(at).expect("the port is on") as u8
    }

    fn write(&mut self, offset: usize, value: u8) {
        let at = SECOND + 4 * offset as u64;
        let wrote = self.0.borrow().both().write(at, value.into());
        wrote.expect("the port is on");
    }
}

/// The guard's end of the line, as its partition has it: a look at the clock takes 10 us.
struct Wire<'a> {
    world: &'a RefCell<World>,
    answers: &'a Answers,
    began: u64,
}

impl Wire<'_> {
    /// Goes on until then, in microseconds since the brain began.
    fn until(&self, then: u64) {
        let then = (self.began + then) * 3 / 2;
        let waits = || !self.answers.came.borrow().is_empty();
        self.world.borrow_mut().until(then, waits);
    }
}

impl Port for Wire<'_> {
    fn get(&mut self) -> std::result::Result<Option<u8>, Lost> {
        Uart::new(Second(self.world)).get().map_err(|_| Lost)
    }

    fn fill(&mut self, bytes: &[u8]) -> usize {
        Uart::new(Second(self.world)).fill(bytes)
    }

    fn lets_send(&mut self, may: bool) {
        Uart::new(Second(self.world)).lets_send(may);
    }

    fn now(&mut self) -> u64 {
        self.world.borrow_mut().turn();
        micros(self.world) - self.began
    }
}

/// The time on the board, in microseconds.
fn micros(world: &RefCell<World>) -> u64 {
    world.borrow().both().ticks * 2 / 3
}

/// What is wrong with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum With {
    Nothing,
    /// The image in RAM is another.
    AnotherImage,
    /// The wires are wrong so.
    Wires(Wrong),
    /// Once the screen has said for a second that a hand presses, the wire at this one of the
    /// adapter's pins ([`Wired`]) comes off.
    WireOff(usize),
    /// The same, and the adapter's radio goes on.
    WireOffAndRadio(usize),
    /// Then the computer's end of the line is gone.
    Unplugged,
    /// A key comes that the build tool didn't press, once a machine has been ready so many times.
    AnotherKey(u32),
    /// The wire to the board is off for a quarter of a second, from half a second after a machine
    /// has been ready so many times: a key is due then.
    Loose(u32),
}

/// The wires with the one at this one of the adapter's pins off.
fn off(pin: usize) -> Wired {
    let mut wired = RIGHT;
    wired[pin] = [false; 3];
    wired
}

/// What is left of the pretend board once a run is over.
pub(super) struct Left {
    pub(super) typed: Vec<String>,
    /// Where the build tool and the brain wrote, but for the timer's words.
    wrote: Vec<u64>,
    /// The guard's number, and its longest turn.
    pub(super) number: Option<u32>,
    longest: u32,
    /// How long the brain ran, by the board's clock.
    pub(super) took: Duration,
    /// In how many rounds the panel did nothing, and the guard.
    pub(super) skipped: [u32; 2],
}

/// The brain's own three parts, each with its pages, on a board whose second port is on.
struct Brain<'a> {
    wire: Wire<'a>,
    rounds: u64,
    panel: Box<PanelPart>,
    panel_pages: PanelPages<&'static [Cell<u32>]>,
    guard: Box<GuardPart>,
    guard_pages: GuardPages<&'static [Cell<u32>]>,
    cable: Cable,
    app: Box<AppPart>,
    app_pages: AppPages<&'static [Cell<u32>]>,
    number: u32,
    /// The panel's and the guard's, in the brain whose two stand still on purpose
    /// (`brain/src/main.rs`, the roles that `brain-line-stands` alone gives).
    stills: Option<[Still; 2]>,
    /// In how many rounds the panel did nothing, and the guard.
    skipped: [u32; 2],
}

impl<'a> Brain<'a> {
    fn new(world: &'a RefCell<World>, answers: &'a Answers, stands: bool) -> Self {
        // A page each, but for the person's, for as long as the test runs.
        let memory = [1, 1, 1, 1, PERSON_PAGES, 1, 1, 1, 1].map(|pages| -> &'static [Cell<u32>] {
            Box::leak(vec![Cell::new(0); pages * 1_024].into_boxed_slice())
        });
        let [order, wheel, shown, look, person, said, answer, ask, canvas] = memory;
        let began = micros(world);
        // As its partition begins (`brain/src/main.rs`).
        let mut port = Uart::new(Second(world));
        port.lets_send(false);
        port.queues();
        let number = u32::from(port.left()) << 24;
        Self {
            wire: Wire {
                world,
                answers,
                began,
            },
            rounds: 0,
            panel: Box::new(PanelPart::new()),
            panel_pages: PanelPages {
                order,
                wheel,
                shown,
                canvas,
            },
            guard: Box::new(GuardPart::new(number)),
            guard_pages: GuardPages {
                order,
                ask,
                answer,
                shown,
                look,
                person,
                said,
            },
            cable: Cable::new(),
            app: Box::new(AppPart::new()),
            app_pages: AppPages {
                look,
                wheel,
                person,
                ask,
                canvas,
            },
            number,
            stills: stands.then(|| [Part::Panel, Part::Guard].map(Still::new)),
            skipped: [0; 2],
        }
    }

    /// One round of the schedule: 2 ms for the panel, 6 for the guard and 4 for the app. The
    /// guard's own work takes 2 ms of its 6, which is more than it has taken on the board.
    fn round(&mut self, keys: &[u8]) -> (u64, Vec<u8>) {
        let from = self.rounds * ROUND;
        self.rounds += 1;
        let mut out = Bytes(if from == 0 {
            b"\x1b[2J".to_vec()
        } else {
            vec![]
        });
        let keys = keys.iter().map(|key| Ok(*key));
        // A part that stands still does nothing at all in its time, as on the board.
        let goes = |stills: &Option<[Still; 2]>, which: usize, now| {
            let still = stills.as_ref().map(|stills| &stills[which]);
            still.is_none_or(|still| still.goes(now))
        };
        if goes(&self.stills, 0, from) {
            (self.panel).turn(from, keys, &mut self.panel_pages, &mut out);
            if let Some([still, _]) = &mut self.stills {
                still.found(from, &self.panel.shown);
            }
        } else {
            self.skipped[0] += 1;
        }

        let guards = from * 1_000 + 2_000;
        self.wire.until(guards);
        let (wire, part) = (&mut self.wire, &mut self.guard);
        if goes(&self.stills, 1, wire.now() / 1_000) {
            (self.cable).turn(wire, &mut self.guard_pages, |wire, pages, counts| {
                part.line = Some(counts);
                let now = wire.now();
                part.turn(now / 1_000, pages);
                wire.until(now + 2_000);
            });
            let took = wire.now() - guards;
            assert!(took < 6_000, "the guard's turn took {took} us");
            part.diary.longest = part.diary.longest.max(took as u32);
            if let Some([_, still]) = &mut self.stills {
                still.found(wire.now() / 1_000, &part.guard.shown());
            }
        } else {
            self.skipped[1] += 1;
        }
        wire.until(guards + 6_000);

        self.app.turn(&mut self.app_pages);
        self.wire.until(guards + 10_000);
        (from, out.0)
    }
}

/// The pretend board's thread: U-Boot until the image is started, then the brain, a round for each
/// look at the clock, and then only the adapter until the build tool is done.
pub(super) struct Board {
    pub(super) with: With,
    /// Its brain is the one whose panel and guard stand still on purpose.
    pub(super) stands: bool,
    pub(super) crc: u32,
    pub(super) board: UnixStream,
    pub(super) line: UnixStream,
    pub(super) words: UnixStream,
    /// What is at the other end of the line in place of the adapter.
    pub(super) pico: Option<Trying>,
    pub(super) looks: Receiver<(usize, Sender<u64>)>,
    /// How many bytes the board gave so far.
    pub(super) said: usize,
    /// The time in microseconds, for the table.
    pub(super) time: Arc<AtomicU64>,
    pub(super) over: Arc<AtomicBool>,
}

impl Board {
    fn keys(&mut self) -> Vec<u8> {
        let mut keys = [0; 64];
        match self.board.read(&mut keys) {
            Ok(count) => keys[..count].to_vec(),
            Err(e) if e.kind() == ErrorKind::WouldBlock => vec![],
            Err(e) => panic!("{e}"),
        }
    }

    pub(super) fn runs(mut self) -> Left {
        let wrong = match self.with {
            With::Wires(wrong) => wrong,
            _ => Wrong::Nothing,
        };
        let mut both = Both::new(RIGHT, wrong);
        // What the computer sends is at the adapter within half a millisecond.
        both.slow = 750;
        let answers = Rc::new(Answers::default());
        let port = Held {
            socket: Socket::new(self.line.try_clone().unwrap()),
            some: false,
            packet: vec![],
            its: answers.clone(),
        };
        let words = self.words.try_clone().unwrap();
        let mut world = World::new(both, port, words);
        world.time = self.time.clone();
        world.pico = self.pico.take();
        // The clock stands for nobody's answer if they are the Pico's.
        let stands = world.pico.is_none();
        let world = RefCell::new(world);
        self.board.set_nonblocking(true).unwrap();
        let mut left = Left {
            typed: vec![],
            wrote: vec![],
            number: None,
            longest: 0,
            took: Duration::ZERO,
            skipped: [0; 2],
        };
        if self.u_boot(&world, &mut left.typed) {
            answers.on.set(stands);
            self.brain(&world, &answers, &mut left);
            answers.on.set(false);
        }
        while !self.over.load(Ordering::Relaxed) {
            world.borrow_mut().turn();
        }
        left.wrote.clone_from(&world.borrow().both().wrote);
        left
    }

    /// Whether it has started the image.
    fn u_boot(&mut self, world: &RefCell<World>, typed: &mut Vec<String>) -> bool {
        let (mut timer, mut command) = (Timer::IN_RESET, String::new());
        while !self.over.load(Ordering::Relaxed) {
            world.borrow_mut().turn();
            let keys = self.keys();
            if keys.is_empty() {
                std::thread::sleep(Duration::from_micros(20));
            }
            for key in keys {
                let said = match key {
                    0x03 => {
                        command.clear();
                        format!("<INTERRUPT>\r\n{PROMPT}")
                    }
                    b'\r' => {
                        for _ in 0..A_LINE / A_TURN {
                            world.borrow_mut().turn();
                        }
                        let line = std::mem::take(&mut command);
                        typed.push(line.clone());
                        let said = format!("\r\n{}", self.does(&line, &mut timer, world));
                        if line.starts_with("bootm") {
                            self.board.write_all(said.as_bytes()).unwrap();
                            self.said += said.len();
                            assert!(timer.counts());
                            return true;
                        }
                        said + PROMPT
                    }
                    key => {
                        command.push(char::from(key));
                        char::from(key).to_string()
                    }
                };
                // The build tool's end is gone at a run's end.
                let _ = self.board.write_all(said.as_bytes());
                self.said += said.len();
            }
        }
        false
    }

    fn does(&self, line: &str, timer: &mut Timer, world: &RefCell<World>) -> String {
        let number = |n: &str| u64::from_str_radix(n.trim_start_matches("0x"), 16).unwrap();
        let words: Vec<&str> = line.split(' ').collect();
        let its = |at: &str| [0x1302_01f0, 0x1302_0304, 0x1302_0314].contains(&number(at));
        match words[..] {
            ["crc32", ..] => {
                let crc = self.crc;
                format!("crc32 for a0000000 ... a01fffff ==> {crc:08x}\r\n")
            }
            ["fdt", ..] => "Working FDT set to 46000000\r\n".to_string(),
            ["bootm", ..] => "## Booting kernel from Legacy Image at a0000000 ...\r\n\
                 Starting kernel ...\r\n\r\nseL4 kernel loader | INFO   Entering kernel\r\n"
                .to_string(),
            ["mw.l", at, value] if its(at) => {
                timer.write(number(at), number(value) as u32);
                String::new()
            }
            ["md.l", at, count] if its(at) => {
                let words: Vec<String> = (0..number(count))
                    .map(|n| format!("{:08x}", timer.word(number(at) + 4 * n)))
                    .collect();
                format!("{:08x}: {}    ....\r\n", number(at), words.join(" "))
            }
            _ => does(&mut *world.borrow().both(), line).expect("it doesn't hang"),
        }
    }

    fn brain(&mut self, world: &RefCell<World>, answers: &Answers, left: &mut Left) {
        let mut brain = Brain::new(world, answers, self.stands);
        left.number = Some(brain.number);
        let (mut now, mut pressed) = (0, 0);
        let mut terminal = Terminal::default();
        let (mut ready, mut readies, mut since, mut loose) = (false, 0, 0, 0);
        loop {
            let (came, says) = match self.looks.try_recv() {
                Ok(look) => look,
                Err(TryRecvError::Empty) => {
                    std::thread::yield_now();
                    continue;
                }
                Err(TryRecvError::Disconnected) => break,
            };
            // Once all it said has been taken, so that the screen is never behind.
            if came >= self.said {
                let mut keys = self.keys();
                let was = std::mem::replace(&mut ready, terminal.says("Enter starts"));
                readies += u32::from(ready && !was);
                since = if ready && !was { 0 } else { since + 1 };
                if self.with == With::Loose(readies) && ready && since == 40 {
                    world.borrow().both().wire(off(0));
                    loose = 20;
                } else if loose > 0 {
                    loose -= 1;
                    if loose == 0 {
                        world.borrow().both().wire(RIGHT);
                    }
                }
                if ready && !was && self.with == With::AnotherKey(readies) {
                    keys.push(b'\r');
                }
                let (at, out) = brain.round(&keys);
                now = at;
                left.took = Duration::from_millis(now);
                self.said += out.len();
                self.board.write_all(&out).unwrap();
                left.longest = brain.guard.diary.longest;
                left.skipped = brain.skipped;
                for byte in &out {
                    terminal.take(*byte).unwrap();
                }
                let presses = terminal.presses();
                pressed += u64::from(presses.is_some_and(|hands| hands != [0; 2]));
                if pressed * ROUND >= 1_000 {
                    self.goes_wrong(world, answers);
                }
            }
            let _ = says.send(now);
        }
    }

    /// What is to go wrong while a hand presses does, and stays so.
    fn goes_wrong(&self, world: &RefCell<World>, answers: &Answers) {
        match self.with {
            With::WireOff(pin) => world.borrow().both().wire(off(pin)),
            With::WireOffAndRadio(pin) => {
                let world = world.borrow();
                world.both().wire(off(pin));
                world.both().wrong = Wrong::Radio;
            }
            With::Unplugged => {
                answers.on.set(false);
                let _ = self.line.shutdown(Shutdown::Both);
            }
            _ => {}
        }
    }
}

/// The build tool's whole run on a pretend board with this wrong with it: what came of it, what is
/// left of the board, and what was kept of the line.
fn ran(with: With) -> (Result<Vec<String>>, Left, String) {
    let image = b"the brain's image, as the build left it";
    let [(board, its_board), (line, its_line), (words, its_words)] =
        [(); 3].map(|()| UnixStream::pair().unwrap());
    let (look, looks) = channel();
    let (time, over) = (
        Arc::new(AtomicU64::new(0)),
        Arc::new(AtomicBool::new(false)),
    );
    let pretend = Board {
        with,
        stands: false,
        crc: uimage::crc32(image) ^ u32::from(with == With::AnotherImage),
        board: its_board,
        line: its_line,
        words: its_words,
        pico: None,
        looks,
        said: 0,
        time: time.clone(),
        over: over.clone(),
    };
    let pretend = std::thread::spawn(move || pretend.runs());
    let dir = log_in(&format!("line_{with:?}"));
    let on = |stream: UnixStream, log: &str| {
        let to = stream.try_clone().unwrap();
        Conversation::over(None, to, stream, Kernel::Verified, dir.with_file_name(log))
    };
    let asking = Asking {
        line: on(line, "line.raw"),
        words: on(words, "words.raw"),
    };
    let clocks = Clocks {
        screen: Box::new(move |came| {
            let (says, said) = channel();
            look.send((came, says)).expect("the board is there");
            said.recv().expect("the board goes on")
        }),
        waits: Duration::ZERO,
        table: Arc::new(move || time.load(Ordering::Relaxed)),
    };
    // Where nothing can be kept, for one of them.
    let kept = match with {
        With::WireOff(1) => dir.join("brain-line.txt"),
        _ => dir.with_file_name("brain-line.txt"),
    };
    let table = Table::new(Make::USUAL, 2);
    let port = on(board, "brain-line.raw");
    let went = line_played(port, asking, image, 0xa5, table, clocks, &kept);
    over.store(true, Ordering::Relaxed);
    let left = pretend.join().unwrap();
    (
        went,
        left,
        std::fs::read_to_string(&kept).unwrap_or_default(),
    )
}

/// What U-Boot was typed for the wires, between the device tree and the start.
fn for_the_wires(typed: &[String]) -> &[String] {
    let around = typed_for(39);
    let (first, last) = around.split_at(around.len() - 1);
    let rest = typed.strip_prefix(first).expect("the start is as ever");
    rest.strip_suffix(last).expect("the image is started last")
}

/// The brain goes through a massage with its table at the end of the line: the wires are found
/// right, the port stays on, and the brain's guard finds the table through it. A key stops the
/// hands: the table has the Stop within two rounds. Then a massage goes on to its end, through
/// every app. By the table's own word nobody was harmed, and no byte was lost either way.
///
/// The byte left in the port is the first of the guard's number. What went over the line is kept
/// whole: as many bytes as the adapter counted. In it is one turn of the guard's in a run with no
/// target: in the turn in which it hears that the map is right it moves the hands no more by
/// itself, and the app, which had no map until then, has asked for nothing yet.
#[test]
fn the_brain_and_its_table_at_the_end_of_a_line_go_through_a_massage() {
    let (went, left, kept) = ran(With::Nothing);
    let went = went.unwrap();
    assert_eq!(went.len(), 11, "{went:#?}");
    let says = |at: usize, begins: &str, ends: &str| -> u64 {
        let rest = went[at].strip_prefix(begins);
        let rest = rest.and_then(|rest| rest.strip_suffix(ends));
        let number = rest.and_then(|rest| rest.split([' ', ';']).next()?.parse().ok());
        number.unwrap_or_else(|| panic!("{:?} isn't {begins:?} and {ends:?}", went[at]))
    };
    let all = "cups, kneading, knots, long strokes, lotion, warmth";
    assert!(went[4].ends_with(all), "{}", went[4]);
    let stop = says(6, "the table had the Stop ", " us after the key was sent");
    assert!((1..24_000).contains(&stop), "{stop}");
    let hardest = says(7, "the hardest press: ", "; lines the judge has crossed: 0");
    assert!(hardest > 1_000);
    let heard = says(8, "the table heard ", " us after a message at the longest");
    assert!(heard > 1_000 && went[8].contains(" messages whole and 0 that were none, "));
    let none = "the guard's port lost bytes 0 times, and the guard cut 0 messages short";
    assert_eq!(went[9], none);
    assert!(went[10].contains("; lost 0; damaged 0; "), "{}", went[10]);
    assert!(went[10].starts_with("the adapter says: radio off; "));

    assert_eq!(left.number, Some(0xa500_0000));
    assert!((2_000..6_000).contains(&left.longest), "{}", left.longest);
    assert!(!for_the_wires(&left.typed).is_empty());

    let (mut from, mut to) = (0, 0);
    for line in kept.lines() {
        let [when, way, bytes] = line.split(' ').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };
        assert!(when.parse::<u64>().is_ok(), "{line}");
        match way {
            "from" => from += bytes.len() / 2,
            "to" => to += bytes.len() / 2,
            _ => panic!("{line}"),
        }
    }
    // The wire check's 256 bytes went before the table was there. Of the last answer the adapter
    // may still have some.
    let count = |name: &str| -> usize {
        let rest = went[10].split(name).nth(1).unwrap();
        rest.split(';').next().unwrap().parse().unwrap()
    };
    assert_eq!(count("; came "), 256 + from);
    assert!((256 + to - 300..=256 + to).contains(&count("; sent ")));
    assert_eq!(turns_with_no_target(&kept), 1);
}

/// How many turns of the guard's had no target, from one target to a later one of the same run, in
/// what was `kept` of the line. In each it asks how the table is.
fn turns_with_no_target(kept: &str) -> usize {
    let mut ear = Ear::new();
    // Since the last target, if a run is on.
    let (mut turns, mut since) = (0, None);
    for (_, bytes) in kept.lines().filter_map(|line| line.split_once(" from ")) {
        for byte in bytes.as_bytes().chunks(2) {
            let byte = u8::from_str_radix(std::str::from_utf8(byte).unwrap(), 16).unwrap();
            let Some(frame) = ear.take(byte) else {
                continue;
            };
            since = match Message::read(frame).unwrap() {
                Message::Target { .. } => {
                    turns += since.unwrap_or(0);
                    Some(0)
                }
                Message::How { .. } => since.map(|since| since + 1),
                _ => None,
            };
        }
    }
    turns
}

/// Nothing is started if the image in RAM is another, and then nothing is written for the line
/// either; nor if a wire isn't right. If either wire that carries bytes comes off while a hand
/// presses, the run is over and the hands have let go within five seconds, with nobody harmed. With
/// the table's own wire off the brain ends it, by a Stop. With the brain's off the table hears
/// nothing more, and lets go by itself: whether a run is on it says only in an answer. If the
/// adapter is gone the build tool says so.
///
/// Each is said to leave the board's port on. What else is wrong at the end is said too: a radio
/// that has gone on, and what went over the line not kept.
#[test]
fn a_line_that_is_not_right_starts_nothing_and_one_that_breaks_ends_the_run() {
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let (went, left, _) = ran(With::AnotherImage);
            assert!(went.unwrap_err().contains("nothing was started"));
            assert_eq!(left.typed, typed_for(39)[..1]);
            assert_eq!((left.wrote, left.number), (vec![], None));
        });
        scope.spawn(|| {
            let (went, left, _) = ran(With::Wires(Wrong::NeverWaits));
            let e = went.unwrap_err();
            assert!(e.contains("the adapter sent all the same"), "{e}");
            assert!(e.contains("nothing was started"), "{e}");
            assert!(!left.typed.iter().any(|line| line.starts_with("bootm")));
            assert_eq!(left.number, None);
        });
        scope.spawn(|| {
            let (went, _, kept) = ran(With::Unplugged);
            let e = went.unwrap_err();
            assert!(e.starts_with("the run was over before the key"), "{e}");
            assert!(e.contains("; and the table: "), "{e}");
            assert!(e.contains("port stays on until it is reset"), "{e}");
            assert!(!kept.is_empty());
        });
        for (pin, run) in [(0, "run: false, since: "), (1, "run: true, since: ")] {
            scope.spawn(move || {
                let (went, _, kept) = ran(match pin {
                    0 => With::WireOffAndRadio(pin),
                    _ => With::WireOff(pin),
                });
                let e = went.unwrap_err();
                assert_eq!(e.contains("the adapter's radio is on"), pin == 0, "{e}");
                assert_eq!(e.contains("brain-line.txt: "), pin == 1, "{e}");
                assert!(e.contains("port stays on until it is reset"), "{e}");
                assert!(
                    e.starts_with("the run was over before the key"),
                    "{pin}: {e}"
                );
                for says in [run, "presses: [0, 0]", "harms: 0"] {
                    assert!(e.contains(says), "{pin}: {says}: {e}");
                }
                assert_eq!(e.contains("ended: Stop"), pin == 0, "{pin}: {e}");
                assert!(!e.contains("hardest: 0,"), "{pin}: {e}");
                assert_eq!(kept.is_empty(), pin == 1);
            });
        }
    });
}
