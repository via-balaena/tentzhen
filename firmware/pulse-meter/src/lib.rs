//! What Tentzhen's pulse meter does (`docs/massage-table.md`, "Pulses from the brain's own
//! chip"): it times the pulses on one pin, from one rise to the next, by a clock that counts
//! microseconds, and tells a computer what it found, a report at a time. The program that runs it
//! on a Raspberry Pi Pico 2 W is `pico/pulse-meter`.
//!
//! It watches the pin for a stretch ([`WINDOW`]) and looks at nothing else meanwhile. Between two
//! stretches its USB is looked after, which the USB's library asks for every 10 ms. A report is of
//! [`WINDOWS`] stretches. So what it can't see: a pulse between two stretches, and the time from
//! the last rise of one stretch to the first of the next. And what it sees is only as fine as its
//! clock: a rise is timed to the microsecond it was found in, so a time between two rises is
//! within one microsecond of what the meter gives, and no nearer.
//!
//! Besides the times it tells how many times the pin rose, by a count of the chip's own that
//! misses none, whether the pin was being watched or not: each report has how many there were
//! from when the meter first told its name to that report's end. So how many there were between
//! two reports is what the one has more than the other.
//!
//! Anything the computer sends begins the reports again: the line that is being told is told
//! to its end, then the name, and then a report that is the first, of stretches that all began
//! after that. So a computer that changes what is on the pin can have a report that is wholly of
//! after the change, with no clock of its own in it. The count of the pin's rises goes on.
//!
//! It drives no pin.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use core::fmt::{self, Write};

/// How long the pin is watched at a stretch, in microseconds.
pub const WINDOW: u32 = 8_000;
/// How many stretches a report is of.
pub const WINDOWS: u32 = 100;
/// The places a report counts its times in, by how far each is from the report's first: four
/// microseconds or more under it, three, two, one, the same, and so on up to four or more over.
pub const PLACES: usize = 9;
/// The longest line it tells, in bytes.
pub const LINE: usize = 224;
/// What it tells first of a port that was opened, with its two numbers after it.
pub const NAME: &str = "tentzhen pulse meter 2";

/// The chip's clock and the pin.
pub trait Chip {
    /// Microseconds, which may go round.
    fn now(&mut self) -> u32;
    /// Whether the pin reads high.
    fn high(&mut self) -> bool;
    /// How many times the pin has risen, by a count of the chip's own that misses none. It goes
    /// round at 65,536, so it is to be asked before the pin has risen that often again: the meter
    /// asks each turn.
    fn rises(&mut self) -> u16;
}

/// The computer's end.
pub trait Port {
    /// Whether a program has it open.
    fn open(&self) -> bool;
    /// Whether the computer has sent anything since this was last asked. What it sent is dropped.
    fn asked(&mut self) -> bool;
    /// Gives it bytes for the computer, and says how many it had room for.
    fn give(&mut self, bytes: &[u8]) -> usize;
}

/// What [`WINDOWS`] stretches found. The times are from one rise to the next, in microseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Which report it is since the port was opened, from 0.
    pub number: u32,
    /// How many times between two rises were taken.
    pub times: u32,
    /// The first of them, and the least and the most.
    pub first: u32,
    pub least: u32,
    pub most: u32,
    /// All of them together.
    pub sum: u64,
    /// How many were how far from the first ([`PLACES`]).
    pub by: [u32; PLACES],
    /// The stretches in which the pin didn't rise twice.
    pub silent: u32,
    /// Whether the pin read high at the end.
    pub high: bool,
    /// How many times the pin rose from when the meter first told its name to the end of this
    /// report, by the chip's own count, watched or not.
    pub rises: u64,
}

impl Report {
    fn took(&mut self, time: u32) {
        if self.times == 0 {
            (self.first, self.least, self.most) = (time, time, time);
        }
        self.times += 1;
        self.least = self.least.min(time);
        self.most = self.most.max(time);
        self.sum += u64::from(time);
        let far = i64::from(time) - i64::from(self.first);
        self.by[(far.clamp(-4, 4) + 4) as usize] += 1;
    }

    /// The report as a line of text.
    pub fn line(&self) -> Text {
        let mut text = Text::default();
        let Self {
            number,
            times,
            first,
            least,
            most,
            sum,
            by,
            silent,
            high,
            rises,
        } = self;
        let _ = write!(text, "p {number} {times} {first} {least} {most} {sum}");
        for count in by {
            let _ = write!(text, " {count}");
        }
        let _ = writeln!(text, " {silent} {} {rises}", if *high { 'h' } else { 'l' });
        text
    }

    /// The report that a line tells, if it is one, whole.
    pub fn read(line: &str) -> Option<Self> {
        let mut words = line.strip_suffix('\n')?.split(' ');
        if words.next()? != "p" {
            return None;
        }
        let mut number = || words.next()?.parse::<u64>().ok();
        let small = |n: u64| u32::try_from(n).ok();
        let mut report = Self {
            number: small(number()?)?,
            times: small(number()?)?,
            first: small(number()?)?,
            least: small(number()?)?,
            most: small(number()?)?,
            sum: number()?,
            ..Self::default()
        };
        for count in &mut report.by {
            *count = small(number()?)?;
        }
        report.silent = small(number()?)?;
        report.high = match words.next()? {
            "h" => true,
            "l" => false,
            _ => return None,
        };
        report.rises = words.next()?.parse().ok()?;
        let whole = words.next().is_none() && report.by.iter().sum::<u32>() == report.times;
        (whole && report.line().as_str() == line).then_some(report)
    }
}

/// What it tells first: its name and its two numbers.
pub fn hello() -> Text {
    let mut text = Text::default();
    let _ = writeln!(text, "{NAME} {WINDOW} {WINDOWS}");
    text
}

/// A line of text, as it waits to be told.
#[derive(Clone, Copy)]
pub struct Text {
    bytes: [u8; LINE],
    count: usize,
}

impl Default for Text {
    fn default() -> Self {
        Self {
            bytes: [0; LINE],
            count: 0,
        }
    }
}

impl Text {
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.count]).unwrap_or("")
    }
}

impl Write for Text {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let room = self.bytes.get_mut(self.count..self.count + text.len());
        room.ok_or(fmt::Error)?.copy_from_slice(text.as_bytes());
        self.count += text.len();
        Ok(())
    }
}

/// The meter, between two looks after its USB.
#[derive(Default)]
pub struct Meter {
    /// Whether the port was open at the last turn, and the name was told since.
    named: bool,
    /// Whether the computer has sent anything since the name was last told.
    again: bool,
    /// What waits to be told, and how much of it was.
    tells: Text,
    told: usize,
    report: Report,
    /// The stretches of the report so far.
    windows: u32,
    /// The pin's rises since the meter first told its name, and what the chip's count read when
    /// they were last added up.
    rises: u64,
    counted: u16,
}

impl Meter {
    /// One turn. With a port that nobody has open it does nothing, and begins again when one does.
    /// With something to tell it gives the port what the port takes. Once the computer has sent
    /// anything it begins again with its name, and its count of the pin's rises goes on.
    /// Otherwise it watches the pin for one stretch, and after the last of a report has that to
    /// tell.
    pub fn turn(&mut self, chip: &mut impl Chip, port: &mut impl Port) {
        if !port.open() {
            *self = Self::default();
            return;
        }
        self.count(chip);
        self.again |= port.asked();
        if self.told < self.tells.count {
            self.told += port.give(&self.tells.bytes[self.told..self.tells.count]);
            return;
        }
        if self.again || !self.named {
            *self = Self {
                named: true,
                counted: self.counted,
                // What came before its name was first told is not counted.
                rises: if self.named { self.rises } else { 0 },
                ..Self::default()
            };
            self.tell(hello());
            return;
        }
        let (times, high) = watch(chip, &mut self.report);
        self.count(chip);
        self.report.silent += u32::from(times == 0);
        self.report.high = high;
        self.report.rises = self.rises;
        self.windows += 1;
        if self.windows == WINDOWS {
            self.tell(self.report.line());
            self.windows = 0;
            self.report = Report {
                number: self.report.number.wrapping_add(1),
                ..Report::default()
            };
        }
    }

    /// Adds the rises that the chip has counted since this was last done.
    fn count(&mut self, chip: &mut impl Chip) {
        let now = chip.rises();
        self.rises += u64::from(now.wrapping_sub(self.counted));
        self.counted = now;
    }

    fn tell(&mut self, text: Text) {
        (self.tells, self.told) = (text, 0);
    }
}

/// Watches the pin for one stretch, and adds each time between two rises in it to `report`. Gives
/// how many those were, and whether the pin read high last.
fn watch(chip: &mut impl Chip, report: &mut Report) -> (u32, bool) {
    let began = chip.now();
    let mut high = chip.high();
    let (mut rose, mut times) = (None, 0);
    loop {
        let now = chip.now();
        let reads = chip.high();
        if reads && !high {
            if let Some(rose) = rose {
                report.took(now.wrapping_sub(rose));
                times += 1;
            }
            rose = Some(now);
        }
        high = reads;
        if now.wrapping_sub(began) >= WINDOW {
            return (times, high);
        }
    }
}

#[cfg(test)]
mod tests;
