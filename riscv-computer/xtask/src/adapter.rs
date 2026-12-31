//! The line adapter tried without a board (`docs/machine-dock.md`, "A Pico 2 W as the adapter"): a
//! Raspberry Pi Pico 2 W that runs `pico/line-adapter`, with one wire from its TX to its own RX and
//! one from its GP7 to its CTS. What this computer sends down the line comes back to it, and how
//! long that takes, less the bytes' own time, is what an answer of the pretend table's waits for
//! the adapter and this computer, both ways. It loads nothing.

use std::path::Path;
use std::time::{Duration, Instant};

use tentzhen_line_adapter::{BAUD, Status, Stopped, Wires, Word};

use crate::guard::Conversation;
use crate::{Env, Kernel, Result};

/// What the guard's end of the line can do with: an answer that begins this long after its
/// message's end, and an adapter that stops this long after it is told to (`docs/machine-dock.md`,
/// "How slow each end may be").
pub const ANSWERS_WITHIN: Duration = Duration::from_millis(7);
pub const STOPS_WITHIN: Duration = Duration::from_micros(250);
/// The longest turn of the adapter's in which its chip, which keeps 32 bytes, loses none.
pub const TURNS_WITHIN: Duration = Duration::from_micros(213);

/// The lengths a massage has on the line: a target's, and its answer's (`docs/machine-dock.md`).
pub const LENGTHS: [usize; 2] = [277, 237];
/// How many messages go round, one after another. They take about a minute if each takes 6 ms.
pub const MESSAGES: usize = 10_000;
/// How many bytes are sent at once, for the adapter to keep up with.
pub const AT_ONCE: usize = 100_000;
/// How often how soon the line stops is measured.
pub const STOPS: usize = 100;

/// How long nothing may come before what is still out counts as lost, and how long one of the
/// adapter's lines may take.
const LOST_AFTER: Duration = Duration::from_secs(2);
const SAID_WITHIN: Duration = Duration::from_millis(500);
const QUIET: Duration = Duration::from_millis(50);

/// What a run found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub messages: usize,
    /// How long a message was away, less its bytes' own time: the longest, and all together.
    pub longest: Duration,
    pub all: Duration,
    /// How many were away longer than [`ANSWERS_WITHIN`].
    pub late: usize,
    /// The latest that the line stopped, and the most bytes that came after it was told to.
    pub stopped: Stopped,
    /// What the adapter said of itself at the end.
    pub status: Status,
}

impl Found {
    /// Nothing yet, with what the adapter said of itself.
    pub fn new(status: Status) -> Self {
        Self {
            messages: 0,
            longest: Duration::ZERO,
            all: Duration::ZERO,
            late: 0,
            stopped: Stopped { after: 0, bytes: 0 },
            status,
        }
    }

    /// One more message, of `bytes` bytes, was back this long after it began to be sent.
    pub fn back(&mut self, bytes: usize, after: Duration) {
        let away = after.saturating_sub(on_the_line(bytes));
        self.messages += 1;
        self.longest = self.longest.max(away);
        self.all += away;
        self.late += usize::from(away > ANSWERS_WITHIN);
    }

    /// Once more, the line stopped so.
    pub fn stops(&mut self, stopped: Stopped) {
        self.stopped.after = self.stopped.after.max(stopped.after);
        self.stopped.bytes = self.stopped.bytes.max(stopped.bytes);
    }

    /// Why the guard's end of the line can't do with this adapter, or nothing.
    pub fn wrong(&self) -> Vec<String> {
        let mut wrong = Vec::new();
        let counts = self.status.counts;
        if !self.status.radio_off {
            wrong.push("its radio is on".into());
        }
        if self.late > 0 {
            wrong.push(format!(
                "{} of {} messages were away longer than {ANSWERS_WITHIN:?}",
                self.late, self.messages
            ));
        }
        if micros(self.stopped.after) > STOPS_WITHIN {
            wrong.push(format!("it stops later than {STOPS_WITHIN:?}"));
        }
        if counts.lost + counts.damaged > 0 {
            wrong.push(format!(
                "it lost bytes {} times, and {} came damaged",
                counts.lost, counts.damaged
            ));
        }
        if micros(self.status.longest) > TURNS_WITHIN {
            wrong.push(format!("a turn of its own took more than {TURNS_WITHIN:?}"));
        }
        wrong
    }

    pub fn lines(&self) -> Vec<String> {
        let average = self.all / self.messages.max(1) as u32;
        let mut lines = vec![
            format!(
                "{} messages went round, and each came back as it was; less its bytes' own time \
                 one was away {average:?} on average, and {:?} at the longest",
                self.messages, self.longest
            ),
            format!(
                "told to wait, the line's last byte came {:?} later at the latest, and at most {} \
                 came after it was told",
                micros(self.stopped.after),
                self.stopped.bytes
            ),
            format!("the adapter says: {}", self.status),
        ];
        let wrong = self.wrong();
        if wrong.is_empty() {
            lines.push("the guard's end of the line can do with that".into());
        }
        lines.extend(wrong.iter().map(|w| format!("NOT GOOD ENOUGH: {w}")));
        lines
    }
}

fn micros(count: u32) -> Duration {
    Duration::from_micros(count.into())
}

/// How long `bytes` bytes take on the line.
fn on_the_line(bytes: usize) -> Duration {
    Duration::from_nanos(bytes as u64 * 10 * 1_000_000_000 / u64::from(BAUD))
}

/// Bytes that look random, the same each run, so that one lost or moved is noticed.
struct Dice(u32);

impl Dice {
    fn bytes(&mut self, count: usize) -> Vec<u8> {
        let mut roll = || {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            (self.0 >> 24) as u8
        };
        (0..count).map(|_| roll()).collect()
    }
}

/// Both of the adapter's ports.
pub struct Asking {
    pub line: Conversation,
    pub words: Conversation,
}

impl Asking {
    /// Over the adapter's two serial ports, the device files `line` and `words`.
    pub fn on(line: &Path, words: &Path) -> Result<Self> {
        let (env, _) = Env::new()?;
        let on = |port, name: &str| Conversation::on(port, Kernel::Verified, env.out.join(name));
        // The line first: once the words are answered, the adapter knows that both are open.
        let line = on(line, "adapter-line.raw")?;
        let words = on(words, "adapter-words.raw")?;
        Ok(Self { line, words })
    }

    /// The adapter's answer to a letter.
    fn asks(&mut self, word: Word) -> Result<String> {
        self.words.send(&[word.letter()])?;
        let until = Instant::now() + SAID_WITHIN;
        let mut said = Vec::new();
        while !said.ends_with(b"\n") {
            let Some((_, bytes)) = self.words.next(until)? else {
                return Err(format!(
                    "the adapter's second port gave {:?} to {:?}",
                    String::from_utf8_lossy(&said),
                    char::from(word.letter())
                ));
            };
            said.extend(bytes);
        }
        Ok(String::from_utf8_lossy(&said).trim_end().to_owned())
    }

    pub(crate) fn status(&mut self, word: Word) -> Result<Status> {
        let said = self.asks(word)?;
        Status::read(&said).ok_or_else(|| format!("the adapter said {said:?} of itself"))
    }

    /// It answers, and its radio is off, or nothing is to be tried.
    pub(crate) fn is_there(&mut self) -> Result<()> {
        // The first time it may not have heard yet that the port is open.
        let first = (0..3).find_map(|_| self.status(Word::Say).ok());
        let first = match first {
            Some(status) => status,
            None => self.status(Word::Say)?,
        };
        match first.radio_off {
            true => Ok(()),
            false => Err("the adapter's radio is on: nothing was tried".into()),
        }
    }

    /// Takes what still comes down the line, until nothing has for [`QUIET`].
    pub(crate) fn drained(&mut self) -> Result<()> {
        while self.line.next(Instant::now() + QUIET)?.is_some() {}
        Ok(())
    }

    /// Sends `bytes` down the line and has them back: how long that took.
    fn round(&mut self, bytes: &[u8]) -> Result<Duration> {
        let began = Instant::now();
        self.line.send(bytes)?;
        let (mut back, mut last) = (0, began);
        while back < bytes.len() {
            let Some((when, came)) = self.line.next(last + LOST_AFTER)? else {
                return Err(match back {
                    0 => "nothing came back: is a wire off?".into(),
                    _ => format!("{back} of {} bytes came back", bytes.len()),
                });
            };
            let end = back + came.len();
            if bytes.get(back..end) != Some(&came[..]) {
                return Err(format!(
                    "what came back after {back} bytes of {} is not what was sent",
                    bytes.len()
                ));
            }
            (back, last) = (end, when);
        }
        Ok(last.saturating_duration_since(began))
    }
}

/// Tries the adapter with its two wires on, by `messages` messages, `at_once` bytes at once and
/// `stops` stops. Whatever comes of it, the adapter's wires are then left alone again.
pub fn ask(a: &mut Asking, messages: usize, at_once: usize, stops: usize) -> Result<Found> {
    a.is_there()?;
    let went = tried(a, messages, at_once, stops);
    let left = a.status(Word::Board);
    let found = went?;
    match left? {
        status if status.wires != Wires::Board => {
            Err("the adapter didn't leave its wires alone again".into())
        }
        _ => Ok(found),
    }
}

fn tried(a: &mut Asking, messages: usize, at_once: usize, stops: usize) -> Result<Found> {
    // What was left in the chip goes out with the first, and the second begins the count.
    a.status(Word::Own)?;
    a.drained()?;
    let status = a.status(Word::Own)?;
    if status.wires != Wires::Own {
        return Err("the adapter didn't take its wires".into());
    }
    let mut found = Found::new(status);

    let mut dice = Dice(1);
    for message in 0..messages {
        let bytes = dice.bytes(LENGTHS[message % LENGTHS.len()]);
        let after = a
            .round(&bytes)
            .map_err(|e| format!("message {}: {e}", message + 1))?;
        found.back(bytes.len(), after);
    }
    a.round(&dice.bytes(at_once))
        .map_err(|e| format!("{at_once} bytes at once: {e}"))?;
    found.status = a.status(Word::Say)?;

    for _ in 0..stops {
        let said = a.asks(Word::Stop)?;
        let stopped = Stopped::read(&said)
            .ok_or_else(|| format!("how soon the line stops was not measured: {said}"))?;
        found.stops(stopped);
    }
    Ok(found)
}

/// [`ask`] over the adapter's two serial ports, the device files `line` and `words`. It is an error
/// if the guard's end of the line can't do with what was found, which it says.
pub fn board(line: &Path, words: &Path) -> Result<Vec<String>> {
    let found = ask(&mut Asking::on(line, words)?, MESSAGES, AT_ONCE, STOPS)?;
    match found.wrong().is_empty() {
        true => Ok(found.lines()),
        false => Err(found.lines().join("\n")),
    }
}
