//! The pretend massage table at this computer's end of the brain's line (`docs/machine-dock.md`,
//! "The brain, with the table down a wire"): the one that is on the chip in the other systems
//! (`TablePart`, `firmware/menu`), with its pretend person, in the place of a real machine.
//!
//! [`Table`] is what it does, by whatever clock it is given. [`plays`] is it at the line adapter's
//! serial port. No part of the brain can reach what it writes of itself
//! ([`Heard`]), so whether anyone was harmed is not the brain's to say.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tentzhen_dock::line::{Ear, LINE, put};
use tentzhen_dock::{FRAME, Message};
use tentzhen_massage::body::Make;
use tentzhen_menu::outside::{TableDiary, TablePages, TablePart};
use tentzhen_ninep::page::{self, Words};

use crate::Result;
use crate::guard::Conversation;

/// How long after its first turn someone lies down on it, in milliseconds, so that the guard has
/// seen it empty: as on the chip.
pub const LIES: u64 = 3_000;
/// How often it looks at its clock when nothing is said to it, so that a target runs out there in
/// time and the hands go on, in microseconds: as often as the pretend line's does (`firmware/menu`,
/// `tests/cable.rs`).
pub const LOOKS: u64 = 4_000;

/// A page of memory.
struct Page(Vec<u32>);

impl Page {
    fn new() -> Self {
        Self(vec![0; 1_024])
    }
}

impl Words for Page {
    fn size(&self) -> usize {
        self.0.len()
    }
    fn read(&self, index: usize) -> u32 {
        self.0[index]
    }
    fn write(&mut self, index: usize, value: u32) {
        self.0[index] = value;
    }
}

/// What this end of the line has seen. Every time is by the table's clock, in microseconds.
#[derive(Clone, Debug, Default)]
pub struct Heard {
    /// How many messages came whole, and how often something came that was none.
    pub messages: u32,
    pub damaged: u32,
    /// When each Stop came that something other than a Stop was before.
    pub stops: Vec<u64>,
    /// How long after the last byte of a message its answer was given to the port, at the longest.
    pub slowest: u64,
    /// What the table wrote of itself last.
    pub diary: Option<TableDiary>,
}

impl Heard {
    /// How long after `from` the first Stop came that ended something, if one did.
    pub fn stop_after(&self, from: u64) -> Option<u64> {
        let at = self.stops.iter().find(|at| **at >= from)?;
        Some(at - from)
    }
}

/// The table, with its end of the line.
pub struct Table {
    ear: Ear,
    /// Whether anything came since the last byte that marks a frame's end.
    some: bool,
    stopping: bool,
    /// Its clock begins with the first message: before that it is off.
    on: bool,
    part: Box<TablePart>,
    pages: TablePages<Page>,
    found: u32,
    pub heard: Heard,
}

impl Table {
    /// `number` is to be new at each start: it is what keeps an old talk from moving it.
    pub fn new(make: Make, number: u32) -> Self {
        Self {
            ear: Ear::new(),
            some: false,
            stopping: false,
            on: false,
            part: Box::new(TablePart::new(make, number, LIES)),
            pages: TablePages {
                said: Page::new(),
                answer: Page::new(),
            },
            found: 0,
            heard: Heard::default(),
        }
    }

    /// Takes the next byte off the line, at `now` in microseconds. If it ends a message, what goes
    /// back down the line.
    pub fn takes(&mut self, now: u64, byte: u8) -> Option<Vec<u8>> {
        let some = std::mem::replace(&mut self.some, byte != 0);
        let message = match self.ear.take(byte) {
            // The longest there is fits in a page (`firmware/menu`, `parts`).
            Some(frame) => Message::read(frame).ok().inspect(|_| {
                page::send(&mut self.pages.said, frame).expect("a message fits in a page");
            }),
            None if byte != 0 || !some => return None,
            None => None,
        };
        let Some(message) = message else {
            self.heard.damaged += 1;
            return None;
        };
        self.heard.messages += 1;
        let stops = matches!(message, Message::Stop { .. });
        if stops && !self.stopping {
            self.heard.stops.push(now);
        }
        self.stopping = stops;
        self.on = true;
        self.turn(now)
    }

    /// A turn with nothing said to it.
    pub fn looks(&mut self, now: u64) {
        if self.on {
            let answer = self.turn(now);
            assert!(answer.is_none(), "it speaks only when it is spoken to");
        }
    }

    fn turn(&mut self, now: u64) -> Option<Vec<u8>> {
        self.part.turn(now / 1_000, &mut self.pages);
        self.heard.diary = Some(self.part.diary);
        let (mut frame, mut out) = ([0; FRAME], [0; LINE]);
        let (count, frame) = page::take(&self.pages.answer, self.found, &mut frame).ok()?;
        self.found = count;
        let long = put(frame, &mut out).expect("a message goes on the line");
        Some(out[..long].to_vec())
    }
}

/// What went over the line, each piece as it was read from the port or given to it, with when, in
/// microseconds, and whether it came from the board.
pub type Log = Vec<(u64, bool, Vec<u8>)>;

/// A clock in microseconds: this computer's ([`clock`]), or a pretend board's own.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// This computer's, from now on.
pub fn clock() -> Clock {
    let began = Instant::now();
    Arc::new(move || u64::try_from(began.elapsed().as_micros()).unwrap_or(u64::MAX))
}

/// Plays the table over `line`, the adapter's, until it is `over`. What it has seen is in `seen` as
/// it goes, and all that went over the line in `log`.
pub fn plays(
    line: &mut Conversation,
    mut table: Table,
    clock: &Clock,
    seen: &Mutex<Heard>,
    over: &AtomicBool,
    log: &mut Log,
) -> Result<()> {
    let mut look = clock() + LOOKS;
    while !over.load(Ordering::Relaxed) {
        let left = Duration::from_micros(look.saturating_sub(clock()));
        if let Some((when, bytes)) = line.next(Instant::now() + left)? {
            let ago = u64::try_from(when.elapsed().as_micros()).unwrap_or(u64::MAX);
            let came = clock().saturating_sub(ago);
            let mut answers = Log::new();
            for byte in &bytes {
                let Some(answer) = table.takes(clock(), *byte) else {
                    continue;
                };
                line.send(&answer)?;
                let sent = clock();
                table.heard.slowest = table.heard.slowest.max(sent.saturating_sub(came));
                answers.push((sent, false, answer));
            }
            log.push((came, true, bytes));
            log.append(&mut answers);
        }
        let now = clock();
        if now >= look {
            table.looks(now);
            look = now + LOOKS;
        }
        seen.lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone_from(&table.heard);
    }
    Ok(())
}

/// Keeps `log` in the file `at`, a line for each piece: when, from the board or to it, and its
/// bytes. What came while an answer was sent has an earlier time than the answer, and comes after
/// it.
pub fn keep(log: &Log, at: &Path) -> Result<()> {
    let mut text = String::new();
    for (when, from, bytes) in log {
        let way = if *from { "from" } else { "to" };
        write!(text, "{when} {way} ").expect("text");
        for byte in bytes {
            write!(text, "{byte:02x}").expect("text");
        }
        text.push('\n');
    }
    std::fs::write(at, text).map_err(|e| format!("{}: {e}", at.display()))
}

/// Four bytes that nobody has seen before, from this computer: the table's number.
pub fn number() -> Result<u32> {
    use std::io::Read as _;
    let mut bytes = [0; 4];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut from| from.read_exact(&mut bytes))
        .map_err(|e| format!("/dev/urandom: {e}"))?;
    Ok(u32::from_le_bytes(bytes))
}

/// The byte that is left in the board's port for the guard's number, by the time since 1970:
/// another every 64 seconds, and the same again only after four and a half hours. Between two
/// starts the board is reset and its image loaded again, which takes minutes.
pub fn left_at(since: Duration) -> u8 {
    (since.as_secs() / 64) as u8
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::AtomicU64;
    use std::thread;

    use tentzhen_dock::Head;

    use super::*;
    use crate::Kernel;

    /// `message` as it goes on the line.
    fn on_the_line(message: &Message) -> Vec<u8> {
        let (mut frame, mut out) = ([0; FRAME], [0; LINE]);
        let long = message.write(&mut frame);
        let long = put(&frame[..long], &mut out).unwrap();
        out[..long].to_vec()
    }

    /// Gives the table `bytes` at `now`, and what it answers, read.
    fn says(table: &mut Table, now: u64, bytes: &[u8]) -> Vec<Message> {
        let mut ear = Ear::new();
        let answers = bytes.iter().filter_map(|byte| table.takes(now, *byte));
        let answers: Vec<u8> = answers.collect::<Vec<_>>().concat();
        let read = |byte: &u8| ear.take(*byte).map(|frame| Message::read(frame).unwrap());
        answers.iter().filter_map(read).collect()
    }

    /// Asks the table who it is, and gives the head of what it is told after that.
    fn who(table: &mut Table, now: u64) -> Head {
        let who = on_the_line(&Message::Who { brain: 5 });
        match says(table, now, &who)[..] {
            [
                Message::Hello {
                    brain: 5,
                    machine,
                    kind,
                    serial,
                    ..
                },
            ] => Head {
                brain: 5,
                machine,
                kind,
                serial,
                count: 1,
            },
            ref said => panic!("{said:?}"),
        }
    }

    /// The table is off until the first whole message, which is a while after its line is there: a
    /// person lies down three seconds after that, and not three seconds after the build tool began.
    #[test]
    fn the_table_s_clock_begins_with_the_first_message() {
        let feels = |began: u64| {
            let mut table = Table::new(Make::USUAL, 7);
            for now in (0..began).step_by(LOOKS as usize) {
                table.looks(now);
            }
            assert_eq!(table.heard.diary, None);
            let mut head = who(&mut table, began);
            [2_990, 3_990].map(|then| {
                head.count += 1;
                let how = on_the_line(&Message::How { head });
                match says(&mut table, began + then * 1_000, &how)[..] {
                    [Message::Status { readings, .. }] => readings,
                    ref said => panic!("{said:?}"),
                }
            })
        };
        let [empty, then] = feels(20_000_000);
        assert_ne!(empty, then);
        assert_eq!(feels(0), [empty, then]);
    }

    /// What comes that is no message is counted once each, and answered by nothing. The bytes that
    /// mark a frame's end count for none.
    #[test]
    fn what_is_no_message_is_counted_and_has_no_answer() {
        let mut table = Table::new(Make::USUAL, 7);
        let who = on_the_line(&Message::Who { brain: 5 });
        let mut damaged = who.clone();
        damaged[4] ^= 0x10;
        assert_eq!(says(&mut table, 0, &[0, 0, 0]), []);
        assert_eq!((table.heard.messages, table.heard.damaged), (0, 0));
        assert_eq!(says(&mut table, 0, &damaged), []);
        assert_eq!(says(&mut table, 0, b"\x02U-Boot\0"), []);
        assert_eq!(says(&mut table, 0, &vec![1; 3 * LINE]), []);
        assert_eq!(says(&mut table, 0, &[0]), []);
        assert_eq!((table.heard.messages, table.heard.damaged), (0, 3));
        assert_eq!(table.heard.diary, None);
        assert_eq!(says(&mut table, 0, &who).len(), 1);
        assert_eq!((table.heard.messages, table.heard.damaged), (1, 3));
    }

    /// Of the Stops that come one after another the first is kept, with its time, and the first
    /// after a time asked for is found.
    #[test]
    fn the_first_stop_of_each_row_is_kept() {
        let mut table = Table::new(Make::USUAL, 7);
        let head = who(&mut table, 0);
        let who = on_the_line(&Message::Who { brain: 5 });
        let stop = on_the_line(&Message::Stop { head });
        for (at, message) in [&who, &stop, &stop, &who, &stop].into_iter().enumerate() {
            says(&mut table, 1_000 * at as u64, message);
        }
        assert_eq!(table.heard.stops, [1_000, 4_000]);
        let after = [0, 1_000, 1_001, 4_001].map(|from| table.heard.stop_after(from));
        assert_eq!(after, [Some(1_000), Some(0), Some(2_999), None]);
    }

    /// What the table wrote of itself is given on as it is, somebody harmed among it, and so is how
    /// long its slowest answer took. It goes on with nothing said to it. A line that is gone ends
    /// it, and that is said.
    #[test]
    fn what_it_saw_is_given_on_and_a_line_that_is_gone_is_said() {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        let to = ours.try_clone().unwrap();
        let log = "nothing is kept".into();
        let mut line = Conversation::over(None, to, ours, Kernel::Verified, log);
        let mut table = Table::new(Make::USUAL, 7);
        // More lotion under them than the judge lets be.
        table.part.room.body.spilled = 6_000_000;
        // Each look at the clock is 10 ms after the last: somebody lies down after three seconds.
        let time = AtomicU64::new(0);
        let clock: Clock = Arc::new(move || time.fetch_add(10_000, Ordering::Relaxed));
        let (seen, over) = (Mutex::new(Heard::default()), AtomicBool::new(false));
        let who = on_the_line(&Message::Who { brain: 5 });
        theirs.write_all(&who).unwrap();
        let went = thread::scope(|scope| {
            scope.spawn(|| {
                let long = Instant::now() + Duration::from_secs(20);
                let harmed = || seen.lock().unwrap().diary.is_some_and(|d| d.harms > 0);
                while !harmed() && Instant::now() < long {
                    thread::sleep(Duration::from_millis(1));
                }
                drop(theirs);
            });
            plays(&mut line, table, &clock, &seen, &over, &mut Log::new())
        });
        assert_eq!(went, Err("the serial port closed".into()));
        let seen = seen.into_inner().unwrap();
        assert_eq!((seen.messages, seen.damaged), (1, 0));
        assert_eq!(seen.diary.unwrap().harms, 1);
        assert!(seen.slowest >= 10_000, "{}", seen.slowest);
    }

    /// The byte that begins the guard's number is another each 64 seconds, for four and a half
    /// hours. The table's number is another each time.
    #[test]
    fn the_numbers_are_new_at_each_start() {
        let at = |seconds| left_at(Duration::from_secs(seconds));
        let all: std::collections::BTreeSet<u8> = (0..256).map(|n| at(64 * n)).collect();
        assert_eq!(all.len(), 256);
        assert_eq!((at(0), at(63), at(64), at(256 * 64)), (0, 0, 1, 0));
        assert_ne!(number(), number());
    }
}
