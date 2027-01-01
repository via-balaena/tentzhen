//! What a trial found, and the lines of text that carry it to a computer.

use core::fmt::{self, Write};

use crate::{Fails, Leaves};

/// What came of one kind of failure, over all its tries. Times are in microseconds from the
/// failure, and say what the pins read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Result {
    pub times: u32,
    /// The latest that a light was seen on.
    pub on: u32,
    /// How soon, and how late, both were seen off.
    pub soonest: u32,
    pub latest: u32,
    /// How often the program saw them go off, how often only the next start did, and how often they
    /// never went off while they were looked at.
    pub program: u32,
    pub start: u32,
    pub never: u32,
    /// How often the controller said that it had a fault, at the end. It isn't asked where the chip
    /// starts again at once.
    pub faults: u32,
    /// How often the clock that was to time it read what can't be ([`LOST`](crate::LOST)). Those
    /// are in none of the times.
    pub lost: u32,
}

/// Why a trial ended before it had tried everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// The lights never came on, or not both.
    Dark = 1,
    /// The chip started again where it shouldn't have.
    Early,
    /// A light was on at a start, before the program had done anything.
    StillLit,
    /// A light came on again after both had gone off.
    Relit,
    /// The memory didn't keep what was in it.
    Forgot,
    /// The lights never came on, and a wire that they need goes to no ground. It waits for both.
    Wires,
    /// With the board's brain, a light was on before anyone there can have pressed a key.
    Unasked,
}

impl Wrong {
    const ALL: [Wrong; 7] = [
        Wrong::Dark,
        Wrong::Early,
        Wrong::StillLit,
        Wrong::Relit,
        Wrong::Forgot,
        Wrong::Wires,
        Wrong::Unasked,
    ];

    pub fn of(word: u32) -> Option<Self> {
        Wrong::ALL.into_iter().find(|wrong| *wrong as u32 == word)
    }

    pub fn says(self) -> &'static str {
        match self {
            Wrong::Dark => "the lights never both came on",
            Wrong::Early => "the chip started again where it shouldn't have",
            Wrong::StillLit => "a light was on at a start, before the program had done anything",
            Wrong::Relit => "a light came on again after both had gone off",
            Wrong::Forgot => "the memory didn't keep what was in it through a start",
            Wrong::Unasked => "a light was on before anyone can have pressed a key",
            Wrong::Wires => "the lights never came on, and a wire that they need goes to no ground",
        }
    }
}

/// What the controller saw of its wires in its last turn before a failure. The other two are of
/// lights that never came on alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Saw {
    /// The plug's wire, at GP10, goes to no ground.
    pub open: bool,
    /// Nor does the lights' shared row, at GP11: its wire is off, or the button is in.
    pub button: bool,
    /// The brain has heard how the controller is.
    pub heard: bool,
    pub fault: u32,
}

/// What the third clock read in the last try with the crystal stopped, in its counts from the
/// failure, which go round: once both lights were off, and at the start after that. [`NONE`] is
/// that it wasn't asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blind {
    pub read: u32,
    pub start: u32,
}

/// Half way round, as far from the failure as it goes.
pub const NONE: u32 = 1 << 31;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// The brain was the board's, and not the one in here.
    pub far: bool,
    /// What it left out, whose results are of no try.
    pub leaves: Leaves,
    pub wrong: Option<Wrong>,
    pub saw: Saw,
    pub blind: Blind,
    /// How many starts there were, and how many of their numbers had been given before.
    pub starts: u32,
    pub same: u32,
    /// The controller's longest turn, in microseconds.
    pub turn: u32,
    /// The ring at its slowest and its fastest, in thousands of cycles a second.
    pub ring: [u32; 2],
    /// One for each of [`Fails::ALL`].
    pub results: [Result; Fails::ALL.len()],
}

/// The last line.
const END: &str = "end";

impl fmt::Display for Found {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let wrong = self.wrong.map_or(0, |wrong| wrong as u32);
        let [slowest, fastest] = self.ring;
        write!(
            f,
            "trial; far {}; leaves {}; wrong {wrong}; starts {}; same {}; turn {}; slowest \
             {slowest}; fastest {fastest}\r\n",
            u32::from(self.far),
            self.leaves.bits(),
            self.starts,
            self.same,
            self.turn
        )?;
        write!(
            f,
            "saw; open {}; button {}; heard {}; fault {}\r\n",
            u32::from(self.saw.open),
            u32::from(self.saw.button),
            u32::from(self.saw.heard),
            self.saw.fault
        )?;
        write!(
            f,
            "blind; read {}; start {}\r\n",
            self.blind.read, self.blind.start
        )?;
        for (what, r) in Fails::ALL.iter().zip(&self.results) {
            write!(
                f,
                "{}; times {}; on {}; soonest {}; latest {}; program {}; start {}; never {}; \
                 faults {}; lost {}\r\n",
                what.name(),
                r.times,
                r.on,
                r.soonest,
                r.latest,
                r.program,
                r.start,
                r.never,
                r.faults,
                r.lost
            )?;
        }
        write!(f, "{END}\r\n")
    }
}

/// The numbers of `line`, which begins with `name` and has one after each of `names`.
pub(crate) fn numbers<const N: usize>(
    line: &str,
    name: &str,
    names: [&str; N],
) -> Option<[u32; N]> {
    let mut fields = line.split("; ");
    let mut numbers = [0; N];
    if fields.next()? != name {
        return None;
    }
    for (number, name) in numbers.iter_mut().zip(names) {
        let field = fields.next()?.strip_prefix(name)?.strip_prefix(' ')?;
        *number = field.parse().ok()?;
    }
    fields.next().is_none().then_some(numbers)
}

impl Found {
    /// Reads what [`Found`] writes.
    pub fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let names = [
            "far", "leaves", "wrong", "starts", "same", "turn", "slowest", "fastest",
        ];
        let [far, leaves, wrong, starts, same, turn, slowest, fastest] =
            numbers(lines.next()?, "trial", names)?;
        let leaves = Leaves::of(leaves)?;
        let names = ["open", "button", "heard", "fault"];
        let [open, button, heard, fault] = numbers(lines.next()?, "saw", names)?;
        let [read, start] = numbers(lines.next()?, "blind", ["read", "start"])?;
        let blind = Blind { read, start };
        let mut results = [Result {
            times: 0,
            on: 0,
            soonest: 0,
            latest: 0,
            program: 0,
            start: 0,
            never: 0,
            faults: 0,
            lost: 0,
        }; Fails::ALL.len()];
        for (what, result) in Fails::ALL.iter().zip(&mut results) {
            let names = [
                "times", "on", "soonest", "latest", "program", "start", "never", "faults", "lost",
            ];
            let [
                times,
                on,
                soonest,
                latest,
                program,
                start,
                never,
                faults,
                lost,
            ] = numbers(lines.next()?, what.name(), names)?;
            *result = Result {
                times,
                on,
                soonest,
                latest,
                program,
                start,
                never,
                faults,
                lost,
            };
        }
        let of = Wrong::of(wrong);
        let whether = far <= 1 && open <= 1 && button <= 1 && heard <= 1;
        let ends = lines.next()? == END && lines.next().is_none();
        let read = ends && whether && (wrong == 0) == of.is_none();
        read.then_some(Self {
            far: far == 1,
            leaves,
            wrong: of,
            saw: Saw {
                open: open == 1,
                button: button == 1,
                heard: heard == 1,
                fault,
            },
            blind,
            starts,
            same,
            turn,
            ring: [slowest, fastest],
            results,
        })
    }
}

/// Text for the computer. Every [`Found`] fits, and every [`Stood`](crate::Stood).
pub struct Page {
    bytes: [u8; 3_584],
    length: usize,
}

impl Page {
    pub fn of(what: impl fmt::Display) -> Self {
        let mut page = Self {
            bytes: [0; 3_584],
            length: 0,
        };
        // It fails only on what doesn't fit, whose end is then missing.
        let _ = write!(page, "{what}");
        page
    }

    pub fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.length).unwrap_or(&[])
    }
}

impl Write for Page {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.length + s.len();
        let room = self.bytes.get_mut(self.length..end).ok_or(fmt::Error)?;
        room.copy_from_slice(s.as_bytes());
        self.length = end;
        Ok(())
    }
}
