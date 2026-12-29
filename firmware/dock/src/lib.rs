//! What the dock says (`docs/machine-dock.md`): the messages between a brain and the one machine
//! it is plugged into, as bytes, and both ends' rules about when the machine may move. Both ends
//! are built from this crate, with no allocation and no `unsafe`.
//!
//! - this file: the messages, and the writer of a frame;
//! - `reader.rs`: the reader of a frame, which Verus proves;
//! - [`line`]: where a frame starts and ends on a serial line;
//! - [`machine`]: the machine's end, which moves only inside a run;
//! - [`brain`]: the brain's end, which begins a run only when a person starts one.
//!
//! **A frame** is one byte that says which message it is, that message's fields, and a check value
//! of four bytes: the CRC-32C (RFC 3720, section 12.1) of all the bytes before it. Numbers are
//! least byte first, one below zero in two's complement. [`SHAPE`] lists every message's fields
//! and their widths, and [`VERSION`] is that text's own CRC-32C, which Hello carries. A Hello of
//! another version is refused, so the brain moves nothing. It gets that far only if the two ends
//! agree on Stop, Status and Who, since it asks who is there once a Status says the machine has
//! stopped; if they don't, it says Stop for ever.
//!
//! A frame is read as a message only when its check value is right, its first byte is one of the
//! seven, a Hello has this version, every list has [`THINGS`] at the most, each byte that stands
//! for a word is one of the listed, and nothing is left after the last field. So a frame that is
//! read has one writing. Verus proves that of the function [`Message::read`] is one call of, by
//! the layout `layout.rs` writes out. That [`Message::write`] writes that layout is tested, and
//! not proved.
//!
//! The files are kept apart by what each is to the proof, as 9P's are (`firmware/ninep`):
//! `reader.rs` is the code that is proved; `layout.rs` is what the proof is read against, and is
//! trusted; `spec.rs` and `lemmas.rs` are the proof's own text, which Verus checks. Nothing
//! proves this file, the line, or the two ends' rules.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

pub mod brain;
#[cfg(verus_keep_ghost)]
mod layout;
#[cfg(verus_keep_ghost)]
mod lemmas;
pub mod line;
pub mod machine;
mod reader;
#[cfg(verus_keep_ghost)]
mod spec;

use reader::{check, read};

/// The most things one machine can have: what it can move, switch and sense, together.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const THINGS: usize = 64;

/// The longest frame: a Hello of [`THINGS`] things.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const FRAME: usize = 922;

/// Every message's fields in order, each with its bytes, and every byte that stands for a word.
/// It is here to be read, and its CRC-32C is [`VERSION`], so a change to it is a new version. A
/// test holds the writer to it, field by field, and [`THINGS`] to its longest list.
pub const SHAPE: &str = "\
who 1: brain 4
how 2: head
hello 3: version 4, kind 2, serial 4, brain 4, machine 4, longest 2, things
start 4: head, hold 2
target 5: head, hold 2, aims
stop 6: head
status 7: head, answer 1, run 1, still 1, ended 1, fault 2, readings
head: brain 4, machine 4, kind 2, serial 4, count 4
things: count 1, each: does 1, unit 1, low 4, high 4, fastest 4
aims: count 1, each: to 4, fastest 4
readings: count 1, each: 4
a list: 64 at the most
does: move 1, switch 2, sense 3
unit: one 0, micrometre 1, millidegree 2, millivolt 3, milliamp 4, thousandth of a degree Celsius 5, pascal 6, thousandth 7, thousandth of a newton 8
answer: obeyed 0, machine 1, talk 2, count 3, run 4, held 5, limits 6
ended: none 0, stop 1, ran out 2, button 3, wire 4, fault 5, asked 6, clock 7
run, still: no 0, yes 1
then the CRC-32C of all before it 4
";

/// The CRC-32C of [`SHAPE`], which a test recomputes.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const VERSION: u32 = 0x1498_e2e8;

/// What a thing of a machine's is for.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    /// It goes to a place, at a speed: an axis.
    Move,
    /// It is set to a level: a pump, a valve, a lamp, a heater.
    Switch,
    /// It is only read.
    Sense,
}

/// What a thing's whole numbers count. A speed is in the same unit, each second.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Nothing but itself: a count, or off and on as 0 and 1.
    One,
    Micrometre,
    Millidegree,
    Millivolt,
    Milliamp,
    /// A thousandth of a degree Celsius.
    MilliCelsius,
    Pascal,
    /// A thousandth of the whole: a pump at half is 500.
    Thousandth,
    /// A thousandth of a newton: how hard something presses.
    Millinewton,
}

/// One thing a machine can move, switch or sense, with its limits, as the machine states them.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thing {
    pub does: Does,
    pub unit: Unit,
    /// The lowest it may be told to be, or can read.
    pub low: i32,
    /// The highest.
    pub high: i32,
    /// The fastest it may go, in its unit each second. For what is switched or sensed, 0.
    pub fastest: u32,
}

/// Where one thing should be, and how fast it may get there.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aim {
    pub to: i32,
    /// In its unit each second. For what is switched, 0.
    pub fastest: u32,
}

/// A machine's things, in the order its Hello lists them: [`THINGS`] at the most.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Things {
    pub(crate) count: u8,
    /// The first `count`, and then [`empty::THING`].
    pub(crate) all: [Thing; THINGS],
}

/// One aim for each thing a machine can move or switch, in Hello's order.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aims {
    pub(crate) count: u8,
    /// The first `count`, and then [`empty::AIM`].
    pub(crate) all: [Aim; THINGS],
}

/// One reading for each of a machine's things, in Hello's order: where what it moves is, the
/// level of what it switches, and what it senses.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Readings {
    pub(crate) count: u8,
    /// The first `count`, and then 0.
    pub(crate) all: [i32; THINGS],
}

/// What every message after Hello carries: both sides' numbers, the machine it is for, and a
/// count. A Status carries the brain's number and the count of the message it answers, and the
/// rest of its own machine.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    /// The brain's number for this talk, new with each Who.
    pub brain: u32,
    /// The machine's number for this talk, new with each Hello.
    pub machine: u32,
    /// The machine's kind, and its serial number.
    pub kind: u16,
    pub serial: u32,
    /// One more with each message of a talk.
    pub count: u32,
}

/// Whether a message was obeyed, and if not, why.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Obeyed,
    /// It is for another machine: its kind or its serial number is not this one's.
    Machine,
    /// It is not of this talk: a number is another, or there is no talk, as after every stop.
    Talk,
    /// Its count is not past the last one heard.
    Count,
    /// It is a target, and no run is on.
    Run,
    /// It is a start, and the machine can't: its button is in, its wire open, it has a fault, it
    /// has not stopped, or a run is on.
    Held,
    /// It asks for more than the machine's own limits, or not for all of its things.
    Limits,
}

/// What ended the machine's last run.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// It has had none.
    None,
    /// A Stop.
    Stop,
    /// Its target's time ran out, or its start's before a target came.
    RanOut,
    /// The stop button.
    Button,
    /// The dock's one wire opened.
    Wire,
    /// A fault of the machine's.
    Fault,
    /// A brain asked who it is, so that brain's talk is a new one.
    Asked,
    /// The machine's clock went back.
    Clock,
}

/// What a Status says besides its head and its readings.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Said {
    pub answer: Answer,
    /// Whether a run is on.
    pub run: bool,
    /// Whether the machine has stopped, by its own meaning of it.
    pub still: bool,
    pub ended: Ended,
    /// The machine's own number for a fault, or 0.
    pub fault: u16,
}

/// What the dock says. The plan's six messages are seven here: its Ask is [`Message::Who`] and
/// [`Message::How`].
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// A Hello is the largest by its list of things. There is nowhere to put it but here: neither end
// has a heap.
#[allow(clippy::large_enum_variant)]
pub enum Message {
    /// The brain: who are you? `brain` is a new number of its own.
    Who { brain: u32 },
    /// The brain: how are you?
    How { head: Head },
    /// The machine: who it is, in answer to a Who, whose number it gives back with a new one of
    /// its own, and what it can do. `longest` is the longest that a start or a target may hold,
    /// in milliseconds.
    Hello {
        kind: u16,
        serial: u32,
        brain: u32,
        machine: u32,
        longest: u16,
        things: Things,
    },
    /// The brain: a person started an app, so begin a run. `hold` is how long the first target
    /// may take to come, in milliseconds.
    Start { head: Head, hold: u16 },
    /// The brain: where everything the machine can move or switch should be, and for how many
    /// milliseconds that holds.
    Target { head: Head, hold: u16, aims: Aims },
    /// The brain: stop, and end the run.
    Stop { head: Head },
    /// The machine: the answer to all but a Who.
    Status {
        head: Head,
        said: Said,
        readings: Readings,
    },
}

/// Why a frame is no message.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// It ends before its last field does.
    Short,
    /// It goes on after its last field.
    Long,
    /// Its check value is not that of its bytes.
    Damaged,
    /// Its first byte is no message's.
    Kind,
    /// It is a Hello of another version.
    Version,
    /// A list has more than [`THINGS`].
    Many,
    /// A byte that stands for a word is none of the listed.
    Word,
}

impl Things {
    /// A list of these, or `None` when there are more than [`THINGS`].
    pub fn of(things: &[Thing]) -> Option<Self> {
        let mut all = [empty::THING; THINGS];
        all.get_mut(..things.len())?.copy_from_slice(things);
        let count = u8::try_from(things.len()).ok()?;
        Some(Self { count, all })
    }

    pub fn list(&self) -> &[Thing] {
        listed(&self.all, self.count)
    }
}

impl Aims {
    /// A list of these, or `None` when there are more than [`THINGS`].
    pub fn of(aims: &[Aim]) -> Option<Self> {
        let mut all = [empty::AIM; THINGS];
        all.get_mut(..aims.len())?.copy_from_slice(aims);
        let count = u8::try_from(aims.len()).ok()?;
        Some(Self { count, all })
    }

    pub fn list(&self) -> &[Aim] {
        listed(&self.all, self.count)
    }
}

impl Readings {
    /// A list of these, or `None` when there are more than [`THINGS`].
    pub fn of(readings: &[i32]) -> Option<Self> {
        let mut all = [0; THINGS];
        all.get_mut(..readings.len())?.copy_from_slice(readings);
        let count = u8::try_from(readings.len()).ok()?;
        Some(Self { count, all })
    }

    pub fn list(&self) -> &[i32] {
        listed(&self.all, self.count)
    }
}

/// The first `count` of a list's places. No list says it has more than its places: `of` makes
/// none that does, and the reader refuses one.
fn listed<T>(all: &[T; THINGS], count: u8) -> &[T] {
    all.get(..usize::from(count)).unwrap_or(all)
}

impl Message {
    /// Reads the message that `frame` is: all of it, from the byte that says which message to the
    /// end of the check value. It is one call of the function Verus proves, `read`, and carries
    /// no contract itself.
    pub fn read(frame: &[u8]) -> Result<Self, Refused> {
        read(frame)
    }

    /// Writes the message's frame at the start of `out`, and gives the frame's length.
    pub fn write(&self, out: &mut [u8; FRAME]) -> usize {
        let mut w = Writer { out, at: 0 };
        match self {
            Self::Who { brain } => {
                w.u8(code::WHO);
                w.u32(*brain);
            }
            Self::How { head } => {
                w.u8(code::HOW);
                w.head(head);
            }
            Self::Hello {
                kind,
                serial,
                brain,
                machine,
                longest,
                things,
            } => {
                w.u8(code::HELLO);
                w.u32(VERSION);
                w.u16(*kind);
                w.u32(*serial);
                w.u32(*brain);
                w.u32(*machine);
                w.u16(*longest);
                w.u8(things.count);
                for thing in things.list() {
                    w.u8(thing.does.code());
                    w.u8(thing.unit.code());
                    w.i32(thing.low);
                    w.i32(thing.high);
                    w.u32(thing.fastest);
                }
            }
            Self::Start { head, hold } => {
                w.u8(code::START);
                w.head(head);
                w.u16(*hold);
            }
            Self::Target { head, hold, aims } => {
                w.u8(code::TARGET);
                w.head(head);
                w.u16(*hold);
                w.u8(aims.count);
                for aim in aims.list() {
                    w.i32(aim.to);
                    w.u32(aim.fastest);
                }
            }
            Self::Stop { head } => {
                w.u8(code::STOP);
                w.head(head);
            }
            Self::Status {
                head,
                said,
                readings,
            } => {
                w.u8(code::STATUS);
                w.head(head);
                w.u8(said.answer.code());
                w.u8(u8::from(said.run));
                w.u8(u8::from(said.still));
                w.u8(said.ended.code());
                w.u16(said.fault);
                w.u8(readings.count);
                for reading in readings.list() {
                    w.i32(*reading);
                }
            }
        }
        w.end()
    }
}

/// What fills a list's places after its last.
mod empty {
    use crate::{Aim, Does, Thing, Unit};
    #[cfg(verus_keep_ghost)]
    use vstd::prelude::*;

    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const THING: Thing = Thing {
        does: Does::Sense,
        unit: Unit::One,
        low: 0,
        high: 0,
        fastest: 0,
    };

    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const AIM: Aim = Aim { to: 0, fastest: 0 };
}

/// The byte a frame begins with, by its message.
mod code {
    #[cfg(verus_keep_ghost)]
    use vstd::prelude::*;

    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const WHO: u8 = 1;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const HOW: u8 = 2;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const HELLO: u8 = 3;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const START: u8 = 4;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TARGET: u8 = 5;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const STOP: u8 = 6;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const STATUS: u8 = 7;
}

impl Does {
    fn code(self) -> u8 {
        match self {
            Self::Move => 1,
            Self::Switch => 2,
            Self::Sense => 3,
        }
    }
}

impl Unit {
    fn code(self) -> u8 {
        match self {
            Self::One => 0,
            Self::Micrometre => 1,
            Self::Millidegree => 2,
            Self::Millivolt => 3,
            Self::Milliamp => 4,
            Self::MilliCelsius => 5,
            Self::Pascal => 6,
            Self::Thousandth => 7,
            Self::Millinewton => 8,
        }
    }
}

impl Answer {
    fn code(self) -> u8 {
        match self {
            Self::Obeyed => 0,
            Self::Machine => 1,
            Self::Talk => 2,
            Self::Count => 3,
            Self::Run => 4,
            Self::Held => 5,
            Self::Limits => 6,
        }
    }
}

impl Ended {
    fn code(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Stop => 1,
            Self::RanOut => 2,
            Self::Button => 3,
            Self::Wire => 4,
            Self::Fault => 5,
            Self::Asked => 6,
            Self::Clock => 7,
        }
    }
}

/// A frame as it is written. The longest a message comes to is [`FRAME`] bytes, so none runs out
/// of room.
struct Writer<'a> {
    out: &'a mut [u8; FRAME],
    at: usize,
}

impl Writer<'_> {
    fn bytes(&mut self, bytes: &[u8]) {
        let end = self.at + bytes.len();
        self.out[self.at..end].copy_from_slice(bytes);
        self.at = end;
    }

    fn u8(&mut self, value: u8) {
        self.bytes(&[value]);
    }

    fn u16(&mut self, value: u16) {
        self.bytes(&value.to_le_bytes());
    }

    fn u32(&mut self, value: u32) {
        self.bytes(&value.to_le_bytes());
    }

    fn i32(&mut self, value: i32) {
        self.bytes(&value.to_le_bytes());
    }

    fn head(&mut self, head: &Head) {
        self.u32(head.brain);
        self.u32(head.machine);
        self.u16(head.kind);
        self.u32(head.serial);
        self.u32(head.count);
    }

    /// The check value of what is written, after it, and the frame's length.
    fn end(mut self) -> usize {
        let sum = check(&self.out[..self.at]);
        self.u32(sum);
        self.at
    }
}

/// What the Kani checks of the two ends begin from.
#[cfg(kani)]
mod checks {
    use super::*;

    fn any_does() -> Does {
        match kani::any() {
            0_u8 => Does::Move,
            1 => Does::Switch,
            _ => Does::Sense,
        }
    }

    /// Any list of things there can be, of `most` at the most. No rule looks at a unit, so they
    /// have one.
    pub(crate) fn any_things(most: usize) -> Things {
        let count = kani::any_where(|&count| usize::from(count) <= most);
        let mut all = [empty::THING; THINGS];
        for thing in all.iter_mut().take(most) {
            *thing = Thing {
                does: any_does(),
                unit: Unit::One,
                low: kani::any(),
                high: kani::any(),
                fastest: kani::any(),
            };
        }
        Things { count, all }
    }

    pub(crate) fn any_aims(most: usize) -> Aims {
        let count = kani::any_where(|&count| usize::from(count) <= most);
        let mut all = [empty::AIM; THINGS];
        for aim in all.iter_mut().take(most) {
            *aim = Aim {
                to: kani::any(),
                fastest: kani::any(),
            };
        }
        Aims { count, all }
    }

    pub(crate) fn any_readings() -> Readings {
        let count = kani::any_where(|&count| usize::from(count) <= THINGS);
        Readings {
            count,
            all: kani::any(),
        }
    }

    pub(crate) fn any_head() -> Head {
        Head {
            brain: kani::any(),
            machine: kani::any(),
            kind: kani::any(),
            serial: kani::any(),
            count: kani::any(),
        }
    }
}

#[cfg(test)]
mod tests;
