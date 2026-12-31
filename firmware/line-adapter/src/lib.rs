//! What the line adapter does (docs/machine-dock.md, "A Pico 2 W as the adapter"): it joins the
//! brain's second serial port to a computer's USB. The program that runs it on the chip is
//! `pico/line-adapter`, and what is here needs no chip, so that its tests run on a computer.
//!
//! It passes bytes both ways and reads none of them ([`Joined`]). It never waits for either side:
//! what the line sends is taken while the line's own sending is held back, which is when the guard
//! speaks. What stops the line's sending is the chip, before each byte, by a wire (CTS), and
//! [`stop_test`] measures how soon. The computer asks it things on a second serial port over the
//! same USB, a letter at a time ([`Word`]), and it answers with a line of text ([`Status`],
//! [`Stopped`]). [`Adapter`] is all of it, a turn at a time, and [`ports`] is the USB.

#![cfg_attr(not(test), no_std)]

use core::fmt::{self, Write};

pub mod ports;

/// The line's speed, in bits a second, with eight bits to a byte, no parity and one stop bit. It is
/// fixed: what speed the computer sets on the USB's port changes nothing.
pub const BAUD: u32 = 1_500_000;

/// How many bytes it keeps each way. The longest message of the dock's in a massage is 743 bytes on
/// the line (`tentzhen-menu`, `a_target_and_its_answer_are_too_long_for_a_slow_line`).
pub const KEEPS: usize = 4096;

/// The most bytes it takes from either side at once.
pub const PIECE: usize = 64;

/// Bytes that wait to go on, in the order they came.
pub struct Queue {
    bytes: [u8; KEEPS],
    from: usize,
    held: usize,
}

impl Queue {
    pub const fn new() -> Self {
        Self {
            bytes: [0; KEEPS],
            from: 0,
            held: 0,
        }
    }

    pub fn room(&self) -> usize {
        KEEPS - self.held
    }

    /// Takes what there is room for of `bytes`, and says how many that was.
    pub fn put(&mut self, bytes: &[u8]) -> usize {
        let taken = bytes.len().min(self.room());
        for byte in &bytes[..taken] {
            self.bytes[(self.from + self.held) % KEEPS] = *byte;
            self.held += 1;
        }
        taken
    }

    /// The next bytes to go, as many as lie together.
    pub fn next(&self) -> &[u8] {
        &self.bytes[self.from..(self.from + self.held).min(KEEPS)]
    }

    /// The first `count` of [`Queue::next`] have gone.
    pub fn gone(&mut self, count: usize) {
        let count = count.min(self.held);
        self.from = (self.from + count) % KEEPS;
        self.held -= count;
    }

    pub fn clear(&mut self) {
        (self.from, self.held) = (0, 0);
    }
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

/// What went wrong with a byte that came down the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// One came while the chip's own queue was full, and is lost.
    Lost,
    /// One came that was no whole byte: a stop bit was missing.
    Damaged,
}

/// The serial line.
pub trait Line {
    /// The bytes that have come, as many as fit in `into`, and what went wrong after the last of
    /// them, if anything did.
    fn take(&mut self, into: &mut [u8]) -> (usize, Option<Fault>);
    /// Gives it bytes to send, and says how many it had room for.
    fn give(&mut self, bytes: &[u8]) -> usize;
    /// Holds the wire it sends on low, or no longer.
    fn low(&mut self, low: bool);
}

/// The computer's port over USB.
pub trait Usb {
    /// Whether a program has it open.
    fn open(&self) -> bool;
    /// The bytes the computer has sent, as many as fit in `into`.
    fn take(&mut self, into: &mut [u8]) -> usize;
    /// Gives it bytes for the computer, and says how many it had room for.
    fn give(&mut self, bytes: &[u8]) -> usize;
}

/// What else of the chip it uses: a clock, and two pins that aren't the line's.
pub trait Chip {
    /// Microseconds, which may go round.
    fn now(&self) -> u32;
    /// Whether the pin that switches the radio on is low, read just now.
    fn radio_off(&mut self) -> bool;
    /// For a test with no board: drives the pin that is joined to the line's CTS, saying "send", or
    /// leaves it alone again.
    fn own(&mut self, own: bool);
    /// Says "wait" by that pin, or "send", while it is driven.
    fn wait(&mut self, wait: bool);
}

/// What has gone through since the count began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Bytes that came down the line.
    pub came: u32,
    /// Bytes given to the line to send.
    pub sent: u32,
    /// Times a byte was lost: in the chip, or here because the computer took none.
    pub lost: u32,
    /// Bytes that came damaged. They don't go on.
    pub damaged: u32,
}

/// The two sides, joined.
#[derive(Default)]
pub struct Joined {
    to_usb: Queue,
    to_line: Queue,
    pub counts: Counts,
}

impl Joined {
    pub const fn new() -> Self {
        Self {
            to_usb: Queue::new(),
            to_line: Queue::new(),
            counts: Counts {
                came: 0,
                sent: 0,
                lost: 0,
                damaged: 0,
            },
        }
    }

    /// One turn: takes from each side what has come, up to a piece, and gives each what it has
    /// room for. With no program at the computer nothing is kept for either side, so the next one
    /// to open the port finds nothing old here.
    pub fn turn(&mut self, line: &mut impl Line, usb: &mut impl Usb) {
        let mut piece = [0; PIECE];
        let (came, fault) = line.take(&mut piece);
        self.counts.came = self.counts.came.wrapping_add(came as u32);
        match fault {
            Some(Fault::Lost) => self.counts.lost = self.counts.lost.wrapping_add(1),
            Some(Fault::Damaged) => self.counts.damaged = self.counts.damaged.wrapping_add(1),
            None => {}
        }
        if !usb.open() {
            usb.take(&mut piece);
            self.clear();
            return;
        }
        let kept = self.to_usb.put(&piece[..came]);
        self.counts.lost = self.counts.lost.wrapping_add((came - kept) as u32);
        let given = usb.give(self.to_usb.next());
        self.to_usb.gone(given);

        // What the computer sends is taken only when all of it fits: until then USB has it wait.
        if self.to_line.room() >= PIECE {
            let sent = usb.take(&mut piece);
            self.to_line.put(&piece[..sent]);
        }
        let given = line.give(self.to_line.next());
        self.counts.sent = self.counts.sent.wrapping_add(given as u32);
        self.to_line.gone(given);
    }

    /// Forgets what waits to go on, either way.
    pub fn clear(&mut self) {
        self.to_usb.clear();
        self.to_line.clear();
    }
}

/// What the computer can ask, each a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// Say how it is: it answers with a [`Status`].
    Say,
    /// For a test with no board: say "send" on the wire that is joined to the adapter's own CTS,
    /// and begin the count anew. It answers with a [`Status`].
    Own,
    /// Leave that wire alone again, as with a board, and begin the count anew. It answers with a
    /// [`Status`].
    Board,
    /// With the wires its own: run [`stop_test`] once. It answers with [`Stopped`], or says what
    /// went wrong.
    Stop,
    /// Hold the wire to the board low until told [`Word::Board`], for the board to see which of its
    /// pins that wire is on, and begin the count anew. It answers with a [`Status`].
    Low,
}

impl Word {
    pub const ALL: [Word; 5] = [Word::Say, Word::Own, Word::Board, Word::Stop, Word::Low];

    pub fn letter(self) -> u8 {
        match self {
            Word::Say => b'?',
            Word::Own => b'o',
            Word::Board => b'b',
            Word::Stop => b's',
            Word::Low => b'l',
        }
    }

    pub fn of(letter: u8) -> Option<Word> {
        Word::ALL.into_iter().find(|w| w.letter() == letter)
    }
}

/// What the adapter's wires are for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wires {
    #[default]
    Board,
    /// Its own, for a test ([`Word::Own`]).
    Own,
    /// The board's, and the one it sends on is held low ([`Word::Low`]).
    Low,
}

impl Wires {
    const ALL: [Wires; 3] = [Wires::Board, Wires::Own, Wires::Low];

    fn says(self) -> &'static str {
        match self {
            Wires::Board => "the board's",
            Wires::Own => "its own",
            Wires::Low => "held low",
        }
    }
}

/// How the adapter is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// Whether the pin that switches the radio on was low when it was read just now.
    pub radio_off: bool,
    pub wires: Wires,
    pub counts: Counts,
    /// The longest there was from one turn's start to the next since the count began, in
    /// microseconds. The chip keeps 32 bytes that come, which take 213 microseconds, so a longer
    /// one may lose some.
    pub longest: u32,
}

const RADIO: [&str; 2] = ["ON", "off"];

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Counts {
            came,
            sent,
            lost,
            damaged,
        } = self.counts;
        write!(
            f,
            "radio {}; wires {}; came {came}; sent {sent}; lost {lost}; damaged {damaged}; \
             longest {}",
            RADIO[usize::from(self.radio_off)],
            self.wires.says(),
            self.longest
        )
    }
}

/// The number that ends `field`, after `name`.
fn number(field: Option<&str>, name: &str) -> Option<u32> {
    word(field, name)?.parse().ok()
}

/// The word that ends `field`, after `name`.
fn word<'a>(field: Option<&'a str>, name: &str) -> Option<&'a str> {
    field?.strip_prefix(name)?.strip_prefix(' ')
}

impl Status {
    /// Reads what [`Status`] writes, without the line's end.
    pub fn read(line: &str) -> Option<Self> {
        let mut fields = line.split("; ");
        let radio = word(fields.next(), "radio")?;
        let wires = word(fields.next(), "wires")?;
        let status = Self {
            radio_off: RADIO.iter().position(|r| *r == radio)? == 1,
            wires: Wires::ALL.into_iter().find(|w| w.says() == wires)?,
            counts: Counts {
                came: number(fields.next(), "came")?,
                sent: number(fields.next(), "sent")?,
                lost: number(fields.next(), "lost")?,
                damaged: number(fields.next(), "damaged")?,
            },
            longest: number(fields.next(), "longest")?,
        };
        fields.next().is_none().then_some(status)
    }
}

/// How soon the line stopped once it was told to wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped {
    /// How long after it was told the last byte came, in microseconds.
    pub after: u32,
    /// How many bytes came after it was told.
    pub bytes: u32,
}

impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "stopped after {}; bytes {}", self.after, self.bytes)
    }
}

impl Stopped {
    /// Reads what [`Stopped`] writes, without the line's end.
    pub fn read(line: &str) -> Option<Self> {
        let mut fields = line.split("; ");
        let stopped = Self {
            after: number(fields.next(), "stopped after")?,
            bytes: number(fields.next(), "bytes")?,
        };
        fields.next().is_none().then_some(stopped)
    }
}

/// Why [`stop_test`] measured nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoTest {
    /// The wires aren't its own ([`Word::Own`]).
    Board,
    /// Too few bytes came back before the line was told to wait: a wire is off, or it was told to
    /// wait all along.
    Silent,
    /// The bytes that came back weren't the ones sent, in order.
    Changed,
    /// Not all of them came back once the line might send again.
    Short,
}

impl NoTest {
    pub fn says(self) -> &'static str {
        match self {
            NoTest::Board => "the wires are the board's",
            NoTest::Silent => "nothing comes back: is a wire off?",
            NoTest::Changed => "what came back is not what was sent",
            NoTest::Short => "not all came back after the wait",
        }
    }
}

/// How many bytes [`stop_test`] sends, and after how many it says "wait".
pub const TEST: usize = 400;
pub const TOLD_AFTER: usize = 200;
/// How long nothing has to come for the line to have stopped, in microseconds: at [`BAUD`] a byte
/// takes 6.7.
pub const QUIET: u32 = 500;

/// How far a [`stop_test`] is.
struct Heard {
    given: usize,
    heard: usize,
}

impl Heard {
    fn sent(at: usize) -> u8 {
        (at % 251) as u8
    }

    /// Gives and takes until `enough` have been heard, or nothing has come for [`QUIET`] since the
    /// last, or since `from`. Says when the last came, or `from`.
    fn until(
        &mut self,
        line: &mut impl Line,
        enough: usize,
        from: u32,
        chip: &impl Chip,
    ) -> Result<u32, NoTest> {
        let mut last = from;
        while self.heard < enough && chip.now().wrapping_sub(last) < QUIET {
            while self.given < TEST && line.give(&[Self::sent(self.given)]) == 1 {
                self.given += 1;
            }
            let mut piece = [0; PIECE];
            let (came, fault) = line.take(&mut piece);
            if came > 0 {
                last = chip.now();
            }
            for byte in &piece[..came] {
                if self.heard == TEST || *byte != Self::sent(self.heard) {
                    return Err(NoTest::Changed);
                }
                self.heard += 1;
            }
            if fault.is_some() {
                return Err(NoTest::Changed);
            }
        }
        Ok(last)
    }
}

/// Sends [`TEST`] bytes out of the line, which a wire brings back in, and says "wait" in the middle
/// of them, which another wire brings to its CTS. It says how long after that the last byte came.
/// Then it says "send", and all the others are to come. However it ends, "send" is what was said
/// last.
pub fn stop_test(line: &mut impl Line, chip: &mut impl Chip) -> Result<Stopped, NoTest> {
    let mut test = Heard { given: 0, heard: 0 };
    chip.wait(false);
    test.until(line, TOLD_AFTER, chip.now(), chip)?;
    let before = test.heard;
    if before < TOLD_AFTER {
        return Err(NoTest::Silent);
    }
    let told = chip.now();
    chip.wait(true);
    let last = test.until(line, TEST, told, chip);
    chip.wait(false);
    let stopped = Stopped {
        after: last?.wrapping_sub(told),
        bytes: (test.heard - before) as u32,
    };
    test.until(line, TEST, chip.now(), chip)?;
    match test.heard {
        TEST => Ok(stopped),
        _ => Err(NoTest::Short),
    }
}

/// A line of text for the computer, which fits every line there is.
pub struct Text {
    bytes: [u8; 160],
    length: usize,
}

impl Text {
    /// `what`, and the line's end.
    pub fn line(what: impl fmt::Display) -> Self {
        let mut text = Self {
            bytes: [0; 160],
            length: 0,
        };
        // It fails only on a line that doesn't fit, whose end is then missing.
        let _ = write!(text, "{what}\r\n");
        text
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}

impl Write for Text {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.length + s.len();
        let room = self.bytes.get_mut(self.length..end).ok_or(fmt::Error)?;
        room.copy_from_slice(s.as_bytes());
        self.length = end;
        Ok(())
    }
}

/// All the adapter does, a turn at a time.
#[derive(Default)]
pub struct Adapter {
    joined: Joined,
    answers: Queue,
    wires: Wires,
    longest: u32,
    /// When the last turn began, if nothing was asked in it.
    last: Option<u32>,
}

impl Adapter {
    /// One turn: bytes go on both ways, and the computer is answered if it asked something on its
    /// second port, `words`. Of what comes there at once the first letter counts alone.
    pub fn turn(
        &mut self,
        line: &mut impl Line,
        port: &mut impl Usb,
        words: &mut impl Usb,
        chip: &mut impl Chip,
    ) {
        let began = chip.now();
        if let Some(last) = self.last.replace(began) {
            self.longest = self.longest.max(began.wrapping_sub(last));
        }
        self.joined.turn(line, port);

        let mut letters = [0; PIECE];
        let asked = match words.take(&mut letters) {
            0 => None,
            _ => Word::of(letters[0]),
        };
        if !words.open() {
            self.answers.clear();
        }
        let given = words.give(self.answers.next());
        self.answers.gone(given);
        if let Some(asked) = asked {
            let answer = self.answer(asked, line, chip);
            self.answers.put(answer.bytes());
            self.last = None;
        }
    }

    fn answer(&mut self, asked: Word, line: &mut impl Line, chip: &mut impl Chip) -> Text {
        match asked {
            Word::Stop => {
                let tested = match self.wires {
                    Wires::Own => stop_test(line, chip),
                    _ => Err(NoTest::Board),
                };
                return match tested {
                    Ok(stopped) => Text::line(stopped),
                    Err(why) => Text::line(why.says()),
                };
            }
            Word::Own | Word::Board | Word::Low => {
                self.wires = match asked {
                    Word::Own => Wires::Own,
                    Word::Low => Wires::Low,
                    _ => Wires::Board,
                };
                chip.own(self.wires == Wires::Own);
                line.low(self.wires == Wires::Low);
                self.joined = Joined::new();
                self.longest = 0;
            }
            Word::Say => {}
        }
        Text::line(Status {
            radio_off: chip.radio_off(),
            wires: self.wires,
            counts: self.joined.counts,
            longest: self.longest,
        })
    }
}

#[cfg(test)]
mod tests;
