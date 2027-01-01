//! The adapter's test tried on a pretend adapter: its own loop (`tentzhen_line_adapter::Adapter`),
//! with a pretend chip whose line comes back to it. What is pretended is the chip, its wires and
//! USB, so how long a real one takes is not in it. The chip's clock goes as this computer's does,
//! but stands while the thread is kept from running, which no chip is.

use std::collections::VecDeque;
use std::io::{ErrorKind, Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tentzhen_line_adapter::{Adapter, BAUD, Chip, Fault, Line, Stopped, Usb, Wires};

use super::log_in;
use crate::adapter::{Asking, Found, ask};
use crate::guard::Conversation;
use crate::{Kernel, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wrong {
    Nothing,
    Radio,
    /// The wire from TX to RX is off, or the one from GP7 to CTS.
    WireBack,
    WireWait,
    /// This one of the line's bytes comes back as another, or not at all.
    Changes(usize),
    Loses(usize),
    /// The chip says of this one that it lost it, and it comes all the same.
    SaysLost(usize),
    /// It sends this many more once it is told to wait.
    Late(usize),
    /// What goes to the computer waits this long first.
    Slow(Duration),
    /// Once, a turn takes this long.
    Stands(Duration),
    /// It says nothing.
    Silent,
    /// Nothing is, but bytes are still in the chip that were for a board.
    Held,
}

struct Played {
    wrong: Wrong,
    now: Duration,
    looked: Instant,
    to_send: VecDeque<u8>,
    came: VecDeque<u8>,
    /// When the byte on the wire is there whole.
    whole: Duration,
    on_wire: Option<u8>,
    waits: bool,
    left: usize,
    count: usize,
}

const BYTE: Duration = Duration::from_nanos(10_000_000_000 / BAUD as u64);
/// The most the chip's clock goes on between two looks at it.
const STEP: Duration = Duration::from_micros(20);

impl Played {
    fn goes_on(&mut self) {
        let looked = Instant::now();
        self.now += (looked - self.looked).min(STEP);
        self.looked = looked;
        loop {
            if let Some(byte) = self.on_wire {
                if self.now < self.whole {
                    return;
                }
                self.on_wire = None;
                let at = self.count;
                self.count += 1;
                match self.wrong {
                    Wrong::WireBack => {}
                    Wrong::Changes(one) if one == at => self.came.push_back(!byte),
                    Wrong::Loses(one) if one == at => {}
                    _ => self.came.push_back(byte),
                }
            } else {
                self.whole = self.now;
            }
            if self.waits && self.left == 0 {
                return;
            }
            let Some(byte) = self.to_send.pop_front() else {
                return;
            };
            self.left = self.left.saturating_sub(1);
            self.on_wire = Some(byte);
            self.whole += BYTE;
        }
    }

    fn says_wait(&mut self, waits: bool) {
        self.goes_on();
        self.waits = waits || self.wrong == Wrong::WireWait;
        self.left = match self.wrong {
            Wrong::Late(more) if waits => more,
            _ => 0,
        };
    }
}

/// The line and the pins are one chip's, so both borrow it for a moment at a time.
#[derive(Clone)]
struct Pretend(std::rc::Rc<std::cell::RefCell<Played>>);

impl Line for Pretend {
    fn take(&mut self, into: &mut [u8]) -> (usize, Option<Fault>) {
        let mut p = self.0.borrow_mut();
        p.goes_on();
        let count = into.len().min(p.came.len());
        for byte in &mut into[..count] {
            *byte = p.came.pop_front().unwrap();
        }
        match p.wrong {
            Wrong::SaysLost(one) if p.count > one => {
                p.wrong = Wrong::Nothing;
                (count, Some(Fault::Lost))
            }
            _ => (count, None),
        }
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        let mut p = self.0.borrow_mut();
        p.goes_on();
        let count = bytes.len().min(32 - p.to_send.len());
        p.to_send.extend(&bytes[..count]);
        count
    }

    /// Nothing in this test asks for it.
    fn low(&mut self, low: bool) {
        assert!(!low);
    }
}

impl Chip for Pretend {
    fn now(&self) -> u32 {
        let mut p = self.0.borrow_mut();
        p.goes_on();
        p.now.as_micros() as u32
    }

    fn radio_off(&mut self) -> bool {
        self.0.borrow().wrong != Wrong::Radio
    }

    fn own(&mut self, own: bool) {
        self.wait(!own);
    }

    fn wait(&mut self, wait: bool) {
        self.0.borrow_mut().says_wait(wait);
    }
}

/// A port over USB, as one end of a pair of sockets. It takes all it is given, and keeps what this
/// computer hasn't read yet.
pub(super) struct Socket {
    stream: UnixStream,
    after: Duration,
    waits: VecDeque<(Instant, Vec<u8>)>,
}

impl Socket {
    pub(super) fn new(stream: UnixStream) -> Self {
        stream.set_nonblocking(true).unwrap();
        Self {
            stream,
            after: Duration::ZERO,
            waits: VecDeque::new(),
        }
    }
}

impl Usb for Socket {
    fn open(&self) -> bool {
        true
    }

    fn take(&mut self, into: &mut [u8]) -> usize {
        match self.stream.read(into) {
            Ok(count) => count,
            Err(e) if e.kind() == ErrorKind::WouldBlock => 0,
            // The build tool's end is closed: it closes both of the Pico's ports once a run with
            // the board has begun (`joined::played`), and this end is read after that. On a Mac
            // such a read takes nothing. On Linux it fails with this, when bytes that this end
            // gave were never read (`a_port_whose_other_end_is_closed_takes_nothing`).
            Err(e) if e.kind() == ErrorKind::ConnectionReset => 0,
            Err(e) => panic!("{e}"),
        }
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        if !bytes.is_empty() {
            self.waits
                .push_back((Instant::now() + self.after, bytes.to_vec()));
        }
        while let Some((when, bytes)) = self.waits.front_mut() {
            if Instant::now() < *when {
                break;
            }
            match self.stream.write(bytes) {
                Ok(count) if count < bytes.len() => drop(bytes.drain(..count)),
                // This computer's side is slow to read: what is left waits, and none is lost.
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                // All of it went, or the build tool's end is gone, at a run's end.
                _ => drop(self.waits.pop_front()),
            }
        }
        bytes.len()
    }
}

/// A port whose other end is closed takes nothing more, whether or not that end had read all it was
/// given. The build tool closes its ports to the Pico while the Pico's program still runs, so the
/// tests' port has to stand that on each system they run on: on Linux the gate's run 53104185127
/// failed in two tests for it.
#[test]
fn a_port_whose_other_end_is_closed_takes_nothing() {
    let mut into = [0; 8];
    // What the system itself says of a socket so left, which is why `take` is as it is.
    let (mut ours, theirs) = UnixStream::pair().unwrap();
    ours.set_nonblocking(true).unwrap();
    ours.write_all(b"unread").unwrap();
    drop(theirs);
    let says = ours.read(&mut into).map_err(|e| e.kind());
    if cfg!(target_os = "linux") {
        assert_eq!(says, Err(ErrorKind::ConnectionReset));
    } else if cfg!(target_os = "macos") {
        assert_eq!(says, Ok(0));
    }

    for unread in [&b"unread"[..], &[]] {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let mut port = Socket::new(ours);
        assert_eq!(port.give(unread), unread.len());
        drop(theirs);
        assert_eq!(port.take(&mut into), 0, "{unread:?}");
        assert_eq!(port.take(&mut into), 0, "{unread:?}");
        // And what it is given then is dropped, as at a run's end.
        assert_eq!(port.give(b"more"), 4);
        assert_eq!(port.take(&mut into), 0, "{unread:?}");
    }
}

/// The adapter's test, small, on a pretend adapter with this wrong with it.
fn tried(test: &str, wrong: Wrong) -> Result<Found> {
    let [(line, its_line), (words, its_words)] = [(); 2].map(|()| UnixStream::pair().unwrap());
    let done = Arc::new(AtomicBool::new(false));
    let over = done.clone();
    let adapter = std::thread::spawn(move || {
        let mut chip = Pretend(std::rc::Rc::new(std::cell::RefCell::new(Played {
            wrong,
            now: Duration::ZERO,
            looked: Instant::now(),
            to_send: match wrong {
                Wrong::Held => [1, 2, 3].into(),
                _ => VecDeque::new(),
            },
            came: VecDeque::new(),
            whole: Duration::ZERO,
            on_wire: None,
            waits: true,
            left: 0,
            count: 0,
        })));
        let [mut port, mut words] = [its_line, its_words].map(Socket::new);
        if let Wrong::Slow(after) = wrong {
            port.after = after;
        }
        let (mut adapter, mut line) = (Adapter::default(), chip.clone());
        while !over.load(Ordering::Relaxed) {
            if wrong == Wrong::Silent {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
            adapter.turn(&mut line, &mut port, &mut words, &mut chip);
            let mut p = chip.0.borrow_mut();
            if let Wrong::Stands(how_long) = p.wrong
                && p.count > 5_000
            {
                p.wrong = Wrong::Nothing;
                p.now += how_long;
            }
        }
    });
    let log = log_in(test);
    let on = |stream: UnixStream| {
        let to = stream.try_clone().unwrap();
        Conversation::over(None, to, stream, Kernel::Verified, log.clone())
    };
    let mut asking = Asking {
        line: on(line),
        words: on(words),
    };
    let found = ask(&mut asking, 40, 10_000, 5);
    done.store(true, Ordering::Relaxed);
    adapter.join().unwrap();
    found
}

/// One that works is found to: every message is back, the line stops at once, and the counts are of
/// all that went round. What this computer's own schedule does to the times is in them, so only
/// what can't be is held here. Bytes that were in the chip for a board are not taken for the first
/// message's, nor counted.
#[test]
fn an_adapter_that_works_is_found_to() {
    let found = tried("adapter_works", Wrong::Held).unwrap();
    assert_eq!(found.messages, 40);
    let counts = found.status.counts;
    let sent = 20 * (277 + 237) + 10_000;
    assert_eq!((counts.came, counts.sent), (sent, sent));
    assert_eq!((counts.lost, counts.damaged), (0, 0));
    assert_eq!(found.status.wires, Wires::Own);
    assert!(found.status.radio_off);
    assert!(found.longest * 40 >= found.all && found.longest < Duration::from_secs(1));
}

/// Each thing that can be wrong is said, and the ones that leave nothing to measure end the run.
#[test]
fn what_is_wrong_with_an_adapter_is_said() {
    let ends = [
        (Wrong::Silent, "gave \"\" to '?'"),
        (Wrong::Radio, "radio is on: nothing was tried"),
        (
            Wrong::WireBack,
            "message 1: nothing came back: is a wire off?",
        ),
        (
            Wrong::WireWait,
            "message 1: nothing came back: is a wire off?",
        ),
        (Wrong::Changes(600), "message 3: what came back"),
        (Wrong::Loses(600), "message 3: what came back"),
        (Wrong::Loses(276), "message 1: 276 of 277 bytes came back"),
        (
            Wrong::Changes(15_000),
            "10000 bytes at once: what came back",
        ),
        (
            Wrong::Changes(20_500),
            "how soon the line stops was not measured",
        ),
    ];
    at_once(&ends, |at, (wrong, says)| {
        let said = tried(&format!("adapter_wrong_{at}"), wrong).expect_err("it was found to work");
        assert!(said.contains(says), "{wrong:?}: {said}");
    });
    let falls_short = [
        (
            Wrong::SaysLost(600),
            "it lost bytes 1 times, and 0 came damaged",
        ),
        (Wrong::Late(60), "it stops later than 250\u{b5}s"),
        (
            Wrong::Slow(Duration::from_millis(8)),
            "40 of 40 messages were away longer than 7ms",
        ),
        (
            Wrong::Stands(Duration::from_millis(3)),
            "a turn of its own took more than 213\u{b5}s",
        ),
    ];
    at_once(&falls_short, |at, (wrong, says)| {
        let found = tried(&format!("adapter_short_{at}"), wrong).unwrap();
        let said = found.lines().join("\n");
        assert!(
            said.contains(&format!("NOT GOOD ENOUGH: {says}")),
            "{wrong:?}: {said}"
        );
        assert!(!said.contains("can do with that"));
    });
}

/// Tries each, three at a time: a pretend adapter keeps a processor busy.
fn at_once(all: &[(Wrong, &str)], one: impl Fn(usize, (Wrong, &str)) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(each) = all.get(at) else { break };
                    one(at, *each);
                }
            });
        }
    });
}

/// The numbers a run is for: a message's time is without its bytes' own, which is 10 bits for each
/// at 1,500,000 a second, and what is kept is the longest of them all, their sum, how many were
/// away for longer than 7 ms, and the latest and the most of the stops.
#[test]
fn what_a_run_found_is_added_up() {
    let mut found = tried("adapter_sums", Wrong::Nothing).unwrap();
    found = Found::new(found.status);
    let own = Duration::from_micros(2_000);
    for away in [3_000, 9_000, 7_000, 7_001, 1_000] {
        found.back(300, own + Duration::from_micros(away));
    }
    found.back(300, Duration::from_micros(1_999));
    assert_eq!((found.messages, found.late), (6, 2));
    assert_eq!(found.longest, Duration::from_micros(9_000));
    assert_eq!(found.all, Duration::from_micros(27_001));
    for (after, bytes) in [(5, 1), (12, 0), (7, 2)] {
        found.stops(Stopped { after, bytes });
    }
    assert_eq!(
        found.stopped,
        Stopped {
            after: 12,
            bytes: 2
        }
    );
}

/// The lines of one that is good enough say so, at the limits themselves and not past them.
#[test]
fn an_adapter_at_the_limits_is_good_enough() {
    let mut found = tried("adapter_limits", Wrong::Nothing).unwrap();
    (found.late, found.longest) = (0, crate::adapter::ANSWERS_WITHIN);
    (found.stopped.after, found.status.longest) = (250, 213);
    assert_eq!(found.wrong(), Vec::<String>::new());
    assert!(found.lines().last().unwrap().contains("can do with that"));
    found.stopped.after = 251;
    assert_eq!(found.wrong().len(), 1);
    found.status.longest = 214;
    assert_eq!(found.wrong().len(), 2);
}
