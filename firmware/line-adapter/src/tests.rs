use super::*;

mod usb;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

/// A line whose far end the test plays: what comes is what it put there, and what is sent is kept.
#[derive(Default)]
struct Played {
    comes: VecDeque<u8>,
    fault: Option<Fault>,
    sent: Vec<u8>,
    /// How many bytes it has room for in a turn: none while it is told to wait.
    room: usize,
    low: bool,
}

impl Line for Played {
    fn take(&mut self, into: &mut [u8]) -> (usize, Option<Fault>) {
        let count = into.len().min(self.comes.len());
        for byte in &mut into[..count] {
            *byte = self.comes.pop_front().unwrap();
        }
        (count, self.fault.take())
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        let count = bytes.len().min(self.room);
        self.sent.extend(&bytes[..count]);
        count
    }

    fn low(&mut self, low: bool) {
        self.low = low;
    }
}

/// A computer the test plays.
#[derive(Default)]
struct Computer {
    open: bool,
    says: VecDeque<u8>,
    heard: Vec<u8>,
    room: usize,
}

impl Usb for Computer {
    fn open(&self) -> bool {
        self.open
    }

    fn take(&mut self, into: &mut [u8]) -> usize {
        let count = into.len().min(self.says.len());
        for byte in &mut into[..count] {
            *byte = self.says.pop_front().unwrap();
        }
        count
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        let count = bytes.len().min(self.room);
        self.heard.extend(&bytes[..count]);
        count
    }
}

/// Numbers that look random, the same each time.
struct Dice(u32);

impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % below
    }
}

fn some(count: usize, dice: &mut Dice) -> Vec<u8> {
    (0..count).map(|_| dice.roll(256) as u8).collect()
}

/// Bytes come from both sides in pieces of any length, and each side has room for any number in a
/// turn, or none. All arrive, in order. More than ten times what is kept goes each way, so that the
/// queues go round.
#[test]
fn every_byte_goes_on_in_order_both_ways() {
    let mut dice = Dice(1);
    let (down, up) = (some(50_000, &mut dice), some(50_000, &mut dice));
    let mut line = Played::default();
    let mut computer = Computer {
        open: true,
        says: up.iter().copied().collect(),
        ..Computer::default()
    };
    let (mut joined, mut from) = (Joined::new(), 0);
    let mut turns = 0;
    while computer.heard.len() < down.len() || line.sent.len() < up.len() {
        let next = (from + dice.roll(PIECE)).min(down.len());
        line.comes.extend(&down[from..next]);
        from = next;
        (line.room, computer.room) = (dice.roll(80), dice.roll(80));
        joined.turn(&mut line, &mut computer);
        turns += 1;
        assert!(turns < 20_000, "it stands still");
    }
    assert!(computer.heard == down && line.sent == up);
    let all = Counts {
        came: 50_000,
        sent: 50_000,
        ..Counts::default()
    };
    assert_eq!(joined.counts, all);
}

/// The guard speaks while it holds the line back. All it says goes on to the computer meanwhile,
/// and what the computer has said waits, and goes in order once it may.
#[test]
fn while_the_line_is_held_back_what_comes_goes_on() {
    let mut dice = Dice(2);
    let (target, answer) = (some(277, &mut dice), some(6_000, &mut dice));
    let mut line = Played::default();
    let mut computer = Computer {
        open: true,
        says: answer.iter().copied().collect(),
        room: PIECE,
        ..Computer::default()
    };
    let mut joined = Joined::new();
    for _ in 0..200 {
        joined.turn(&mut line, &mut computer);
    }
    // It has taken what it can keep, and the rest waits at the computer.
    assert!(computer.says.len() >= 6_000 - KEEPS);
    line.comes.extend(&target);
    for _ in 0..target.len().div_ceil(PIECE) {
        joined.turn(&mut line, &mut computer);
    }
    assert_eq!(computer.heard, target);
    assert!(line.sent.is_empty());
    line.room = 32;
    for _ in 0..200 {
        joined.turn(&mut line, &mut computer);
    }
    assert!(line.sent == answer);
    assert_eq!(joined.counts.lost, 0);
}

/// A computer that takes nothing holds up nothing: what it sends still goes to the line. What there
/// is no room to keep is counted as lost, and what is kept arrives in order.
#[test]
fn a_computer_that_takes_nothing_holds_nothing_up() {
    let mut dice = Dice(3);
    let (down, up) = (some(KEEPS + 1_000, &mut dice), some(500, &mut dice));
    let mut line = Played {
        comes: down.iter().copied().collect(),
        room: 32,
        ..Played::default()
    };
    let mut computer = Computer {
        open: true,
        says: up.iter().copied().collect(),
        ..Computer::default()
    };
    let mut joined = Joined::new();
    for _ in 0..100 {
        joined.turn(&mut line, &mut computer);
    }
    assert!(line.sent == up);
    assert_eq!(joined.counts.lost, 1_000);
    computer.room = PIECE;
    for _ in 0..100 {
        joined.turn(&mut line, &mut computer);
    }
    assert!(computer.heard == down[..KEEPS]);
}

/// Once no program has the port open, what was waiting is gone, either way, and what comes then
/// isn't kept: the next program hears only what comes after it opened the port.
#[test]
fn the_next_program_finds_nothing_old() {
    let mut line = Played::default();
    let mut computer = Computer {
        open: true,
        says: [1, 2, 3].into(),
        ..Computer::default()
    };
    let mut joined = Joined::new();
    line.comes.extend([4, 5, 6]);
    joined.turn(&mut line, &mut computer);
    computer.open = false;
    line.comes.extend([7, 8]);
    // The last program's, still on its way over USB when it left.
    computer.says.push_back(11);
    joined.turn(&mut line, &mut computer);
    computer.open = true;
    (line.room, computer.room) = (PIECE, PIECE);
    line.comes.push_back(9);
    computer.says.push_back(10);
    joined.turn(&mut line, &mut computer);
    assert_eq!((computer.heard, line.sent), (vec![9], vec![10]));
}

#[test]
fn what_goes_wrong_on_the_line_is_counted() {
    let mut line = Played::default();
    let mut computer = Computer {
        open: true,
        room: PIECE,
        ..Computer::default()
    };
    let mut joined = Joined::new();
    for fault in [Fault::Lost, Fault::Damaged, Fault::Damaged] {
        line.comes.push_back(7);
        line.fault = Some(fault);
        joined.turn(&mut line, &mut computer);
    }
    assert_eq!((joined.counts.lost, joined.counts.damaged), (1, 2));
    assert_eq!(computer.heard, [7; 3]);
}

/// What it writes of itself is read back as it was, with the largest numbers there are, on one line
/// with its end; and a line that is not quite that is not read.
#[test]
fn what_it_says_of_itself_is_read_back() {
    let most = Counts {
        came: u32::MAX,
        sent: u32::MAX,
        lost: u32::MAX,
        damaged: u32::MAX,
    };
    for (radio_off, wires, counts, longest) in [
        (true, Wires::Board, Counts::default(), 0),
        (false, Wires::Own, most, u32::MAX),
        (true, Wires::Low, most, 1),
    ] {
        let status = Status {
            radio_off,
            wires,
            counts,
            longest,
        };
        let text = Text::line(status);
        let line = std::str::from_utf8(text.bytes()).unwrap();
        let line = line.strip_suffix("\r\n").unwrap();
        assert_eq!(Status::read(line), Some(status), "{line}");
        assert_eq!(Status::read(&line[1..]), None);
        assert_eq!(Status::read(&format!("{line}; more")), None);
    }
    let on = Text::line(Status {
        radio_off: false,
        wires: Wires::Board,
        counts: Counts::default(),
        longest: 7,
    });
    assert_eq!(
        on.bytes(),
        b"radio ON; wires the board's; came 0; sent 0; lost 0; damaged 0; longest 7\r\n"
    );
    let stopped = Stopped {
        after: u32::MAX,
        bytes: 3,
    };
    let text = Text::line(stopped);
    let line = std::str::from_utf8(text.bytes()).unwrap().trim_end();
    assert_eq!(Stopped::read(line), Some(stopped));
    assert_eq!(Stopped::read("stopped after ; bytes 3"), None);
    for word in Word::ALL {
        assert_eq!(Word::of(word.letter()), Some(word));
    }
    assert_eq!(Word::of(b'x'), None);
}

/// The adapter's own line with its two wires on, by a clock: each byte takes its time, the chip
/// keeps 32 each way, and before each it looks at the wire that says "wait".
struct Wired {
    /// In nanoseconds. It begins just before a clock of microseconds goes round.
    now: Cell<u64>,
    inside: RefCell<Inside>,
}

struct Inside {
    to_send: VecDeque<u8>,
    came: VecDeque<u8>,
    /// The byte on the wire, and when it is there whole.
    on_wire: Option<(u8, u64)>,
    waits: bool,
    /// How many bytes it still sends once told to wait: none, by its papers.
    still: usize,
    left: usize,
    /// How many bytes the wire brings back before it comes off.
    back: usize,
    /// The byte that comes back as another, counted from the first.
    changed: Option<usize>,
    count: usize,
    low: bool,
}

const BYTE: u64 = 10_000_000_000 / BAUD as u64;

impl Wired {
    fn new(still: usize) -> Self {
        Self {
            now: Cell::new((u64::from(u32::MAX) - 300) * 1_000),
            inside: RefCell::new(Inside {
                to_send: VecDeque::new(),
                came: VecDeque::new(),
                on_wire: None,
                // With no wire on it, it is pulled to "wait".
                waits: true,
                still,
                left: 0,
                back: usize::MAX,
                changed: None,
                count: 0,
                low: false,
            }),
        }
    }

    /// A look at the chip takes 0.2 microseconds, and what was to happen by then has.
    fn look(&self) -> std::cell::RefMut<'_, Inside> {
        self.now.set(self.now.get() + 200);
        let mut i = self.inside.borrow_mut();
        loop {
            let from = match i.on_wire {
                Some((_, whole)) if whole > self.now.get() => return i,
                Some((byte, whole)) => {
                    let byte = if i.changed == Some(i.count) {
                        !byte
                    } else {
                        byte
                    };
                    i.count += 1;
                    if i.count <= i.back {
                        assert!(i.came.len() < 32, "the chip's own queue ran over");
                        i.came.push_back(byte);
                    }
                    i.on_wire = None;
                    whole
                }
                None => self.now.get(),
            };
            if i.waits && i.left == 0 {
                return i;
            }
            let Some(byte) = i.to_send.pop_front() else {
                return i;
            };
            i.left = i.left.saturating_sub(1);
            i.on_wire = Some((byte, from + BYTE));
        }
    }

    fn wait(&self, waits: bool) {
        let mut i = self.look();
        i.waits = waits;
        i.left = if waits { i.still } else { 0 };
    }
}

impl Line for &Wired {
    fn take(&mut self, into: &mut [u8]) -> (usize, Option<Fault>) {
        let mut i = self.look();
        let count = into.len().min(i.came.len());
        for byte in &mut into[..count] {
            *byte = i.came.pop_front().unwrap();
        }
        (count, None)
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        let mut i = self.look();
        let count = bytes.len().min(32 - i.to_send.len());
        i.to_send.extend(&bytes[..count]);
        count
    }

    fn low(&mut self, low: bool) {
        self.look().low = low;
    }
}

/// The rest of the chip: GP7 is wired to CTS or not.
struct Pins<'a> {
    wired: &'a Wired,
    wire: bool,
    radio_off: bool,
    own: bool,
}

impl Chip for Pins<'_> {
    fn now(&self) -> u32 {
        drop(self.wired.look());
        (self.wired.now.get() / 1_000) as u32
    }

    fn radio_off(&mut self) -> bool {
        self.radio_off
    }

    fn own(&mut self, own: bool) {
        self.own = own;
        // Left alone, CTS is pulled to "wait".
        self.wait(!own);
    }

    fn wait(&mut self, waits: bool) {
        if self.wire {
            self.wired.wait(waits);
        }
    }
}

fn pins(wired: &Wired, wire: bool) -> Pins<'_> {
    Pins {
        wired,
        wire,
        radio_off: true,
        own: false,
    }
}

fn tested(wired: &Wired, wire: bool) -> Result<Stopped, NoTest> {
    let mut line = wired;
    stop_test(&mut line, &mut pins(wired, wire))
}

/// Told to wait, a chip that looks before each byte ends the one it is on. One that sent 10 or 40
/// more is found out, to within a byte's time and two microseconds. The clock goes round on the
/// way.
#[test]
fn how_soon_the_line_stops_is_measured() {
    for still in [0, 1, 10, 40] {
        let wired = Wired::new(still);
        let stopped = tested(&wired, true).unwrap();
        assert!(!wired.inside.borrow().waits, "it was left waiting");
        let more = stopped.bytes as usize;
        assert!((still..=still + 1).contains(&more), "{still}: {stopped:?}");
        let least = still as u64 * BYTE / 1_000;
        let most = (still as u64 + 1) * BYTE / 1_000 + 2;
        assert!(
            (least..=most).contains(&u64::from(stopped.after)),
            "{still}: {stopped:?}"
        );
    }
}

/// With a wire off it says so. A line that never waits takes all the bytes that are left to stop.
/// One byte that comes back as another is noticed, before the wait, in it and after it, and the
/// line isn't left waiting.
#[test]
fn a_test_with_a_wire_off_says_so() {
    let wired = Wired::new(0);
    assert_eq!(tested(&wired, false), Err(NoTest::Silent));
    let wired = Wired::new(0);
    wired.inside.borrow_mut().back = 0;
    assert_eq!(tested(&wired, true), Err(NoTest::Silent));
    let wired = Wired::new(0);
    wired.inside.borrow_mut().back = 300;
    assert_eq!(tested(&wired, true), Err(NoTest::Short));
    let wired = Wired::new(TEST);
    let stopped = tested(&wired, true).unwrap();
    assert!(stopped.after > 1_000, "{stopped:?}");
    // The third comes while the line is told to wait.
    for changed in [0, 150, 205, 399] {
        let wired = Wired::new(10);
        wired.inside.borrow_mut().changed = Some(changed);
        assert_eq!(tested(&wired, true), Err(NoTest::Changed), "{changed}");
        assert!(!wired.inside.borrow().waits, "it was left waiting");
    }
}

/// The computer asks, and all of an answer comes, a piece at a time, while the line's bytes go on.
fn ask(
    adapter: &mut Adapter,
    pins: &mut Pins,
    port: &mut Computer,
    words: &mut Computer,
    letter: u8,
) -> String {
    let mut line = pins.wired;
    words.heard.clear();
    words.says.push_back(letter);
    for _ in 0..40 {
        words.room = 7;
        adapter.turn(&mut line, port, words, pins);
    }
    String::from_utf8(words.heard.clone()).unwrap()
}

/// All of it at once. With the wires the board's it sends nothing while the board says "wait", and
/// measures nothing. With them its own, what the computer sends comes back to it, how soon the line
/// stops is measured, and it says so of itself; then it leaves the wires alone again.
#[test]
fn the_computer_asks_and_is_answered() {
    let wired = Wired::new(0);
    let mut pins = pins(&wired, true);
    let (mut adapter, mut port, mut words) =
        (Adapter::default(), Computer::default(), Computer::default());
    (port.open, port.room, words.open) = (true, PIECE, true);
    let mut asks =
        |port: &mut Computer, letter| ask(&mut adapter, &mut pins, port, &mut words, letter);
    let status = |said: &str| Status::read(said.strip_suffix("\r\n").unwrap()).unwrap();

    port.says.extend([1, 2, 3]);
    let said = status(&asks(&mut port, b'?'));
    assert!(said.radio_off && said.wires == Wires::Board);
    assert_eq!((said.counts.came, port.heard.len()), (0, 0));
    assert_eq!(asks(&mut port, b's'), "the wires are the board's\r\n");
    assert_eq!(asks(&mut port, b'x'), "");

    // The three bytes that were in the chip for the board go now, so the count begins once more.
    asks(&mut port, b'o');
    assert_eq!(status(&asks(&mut port, b'o')).wires, Wires::Own);
    let message: Vec<u8> = (0..200).collect();
    port.heard.clear();
    port.says.extend(&message);
    // 200 bytes take 1.3 ms, and 40 turns of the pretend chip's about 40 microseconds.
    for _ in 0..60 {
        asks(&mut port, b'?');
    }
    assert!(port.heard.ends_with(&message), "{:?}", port.heard);
    let said = status(&asks(&mut port, b'?'));
    assert_eq!(said.counts.came, port.heard.len() as u32);
    assert_eq!((said.counts.lost, said.counts.damaged), (0, 0));
    assert!((1..20).contains(&said.longest), "{said:?}");

    port.heard.clear();
    let stopped = asks(&mut port, b's');
    let stopped = Stopped::read(stopped.trim_end()).expect(&stopped);
    assert!(stopped.bytes <= 1 && port.heard.is_empty());
    // Measuring took longer than any turn may, and isn't counted as one.
    let said = status(&asks(&mut port, b'?'));
    assert!((1..20).contains(&said.longest), "{said:?}");
    // For the board to find the wire it is held low, and by any other word's end no longer.
    assert_eq!(status(&asks(&mut port, b'l')).wires, Wires::Low);
    assert!(wired.inside.borrow().low);
    assert_eq!(asks(&mut port, b's'), "the wires are the board's\r\n");
    let said = status(&asks(&mut port, b'b'));
    assert!(!wired.inside.borrow().low);
    assert_eq!(
        (said.wires, said.counts, said.longest),
        (Wires::Board, Counts::default(), 0)
    );
    assert!(!pins.own && wired.inside.borrow().waits);
}

/// The time between two turns is what may lose bytes, so that is what it keeps the longest of. A
/// turn in which something was asked isn't counted, since the answer is made in it.
#[test]
fn the_longest_turn_is_kept() {
    let wired = Wired::new(0);
    let mut pins = pins(&wired, true);
    let (mut adapter, mut port, mut words) =
        (Adapter::default(), Computer::default(), Computer::default());
    words.open = true;
    let mut line = &wired;
    adapter.turn(&mut line, &mut port, &mut words, &mut pins);
    wired.now.set(wired.now.get() + 90_000);
    adapter.turn(&mut line, &mut port, &mut words, &mut pins);
    let said = ask(&mut adapter, &mut pins, &mut port, &mut words, b'?');
    let longest = Status::read(said.trim_end()).unwrap().longest;
    assert!((90..100).contains(&longest), "{longest}");
    // Its radio's pin is read each time it is asked.
    pins.radio_off = false;
    let said = ask(&mut adapter, &mut pins, &mut port, &mut words, b'?');
    assert!(!Status::read(said.trim_end()).unwrap().radio_off);
}

/// What waited to be said when the program left is not said to the next.
#[test]
fn an_answer_nobody_waited_for_is_forgotten() {
    let wired = Wired::new(0);
    let mut pins = pins(&wired, true);
    let (mut adapter, mut port, mut words) =
        (Adapter::default(), Computer::default(), Computer::default());
    let mut line = &wired;
    words.open = true;
    words.says.push_back(b'?');
    adapter.turn(&mut line, &mut port, &mut words, &mut pins);
    words.open = false;
    adapter.turn(&mut line, &mut port, &mut words, &mut pins);
    (words.open, words.room) = (true, PIECE);
    adapter.turn(&mut line, &mut port, &mut words, &mut pins);
    assert!(words.heard.is_empty());
}
