//! What the Pico is between two runs: the line adapter (`firmware/line-adapter`), so that the
//! computer can find the four wires to the board right, and besides that what tells the computer
//! what was found, and begins the run with the board.

use core::fmt;

use tentzhen_line_adapter::{Adapter, Chip, Line, Usb, Word};

use crate::found::numbers;
use crate::{Found, Kept, Next, Page, Watch};

/// What the computer can ask besides what an adapter answers, each a letter on its second port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Tell what was found. It answers with [`Found`].
    Tell,
    /// Begin the run with the board. It answers with [`Goes`].
    Goes,
}

impl Ask {
    pub const ALL: [Ask; 2] = [Ask::Tell, Ask::Goes];

    pub fn letter(self) -> u8 {
        match self {
            Ask::Tell => b't',
            Ask::Goes => b'g',
        }
    }

    fn of(letter: u8) -> Option<Ask> {
        Ask::ALL.into_iter().find(|ask| ask.letter() == letter)
    }
}

/// Whether the run with the board begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goes {
    /// It does, and both ports are gone in a moment.
    Yes,
    /// It doesn't: a wire goes to no ground, the plug's or that of the lights' shared row.
    Off { plug: bool, row: bool },
}

const YES: &str = "goes";
const OFF: [&str; 2] = ["plug", "row"];

impl fmt::Display for Goes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Goes::Yes => write!(f, "{YES}\r\n"),
            Goes::Off { plug, row } => {
                let [first, second] = OFF;
                let [plug, row] = [plug, row].map(|off| u32::from(*off));
                write!(f, "off; {first} {plug}; {second} {row}\r\n")
            }
        }
    }
}

impl Goes {
    /// Reads what [`Goes`] writes, without its line's end.
    pub fn read(line: &str) -> Option<Self> {
        if line == YES {
            return Some(Goes::Yes);
        }
        let [plug, row] = numbers(line, "off", OFF)?;
        (plug <= 1 && row <= 1 && plug + row > 0).then_some(Goes::Off {
            plug: plug == 1,
            row: row == 1,
        })
    }
}

/// How long the ports stay once the answer is with the chip's own, in microseconds.
const STAYS: u32 = 50_000;

/// The second port, of whose letters the adapter has only those it can do something with here. It
/// has no wires of its own.
struct Letters<'a, U: Usb> {
    port: &'a mut U,
    asked: Option<Ask>,
}

impl<U: Usb> Usb for Letters<'_, U> {
    fn open(&self) -> bool {
        self.port.open()
    }

    fn take(&mut self, into: &mut [u8]) -> usize {
        let count = self.port.take(into);
        let first = into.first().filter(|_| count > 0);
        self.asked = first.and_then(|letter| Ask::of(*letter));
        match first.and_then(|letter| Word::of(*letter)) {
            Some(Word::Say | Word::Board | Word::Low) => count,
            _ => 0,
        }
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        self.port.give(bytes)
    }
}

pub struct Between {
    adapter: Adapter,
    watch: Watch,
    found: Found,
    page: Page,
    /// How much of the page the computer has.
    gone: usize,
    /// When it was told to begin the run with the board.
    goes: Option<u32>,
}

impl Between {
    pub fn new(kept: &Kept) -> Self {
        Self {
            adapter: Adapter::default(),
            watch: Watch::default(),
            found: kept.found(),
            page: Page::of(""),
            gone: 0,
            goes: None,
        }
    }

    /// One turn. `off` is whether the plug's wire and the shared row's go to no ground, or did at
    /// all since the last turn. The chip is to start again for a run: one of the Pico alone that
    /// waited for a wire begins anew once both have been good for long enough, and one with the
    /// board when it is told to.
    pub fn turn(
        &mut self,
        kept: &Kept,
        line: &mut impl Line,
        port: &mut impl Usb,
        words: &mut impl Usb,
        chip: &mut impl Chip,
        off: [bool; 2],
    ) -> Next {
        let mut letters = Letters {
            port: words,
            asked: None,
        };
        self.adapter.turn(line, port, &mut letters, chip);
        let asked = letters.asked;
        let [plug, row] = off;
        if kept.waits() {
            (self.found.saw.open, self.found.saw.button) = (plug, row);
            if self.watch.good(chip.now(), plug || row) {
                kept.again(false);
                return Next::Again;
            }
        }
        if let Some(asked) = asked {
            self.gone = 0;
            self.page = match asked {
                Ask::Tell => Page::of(self.found),
                Ask::Goes if plug || row => Page::of(Goes::Off { plug, row }),
                Ask::Goes => {
                    self.goes = Some(chip.now());
                    Page::of(Goes::Yes)
                }
            };
        }
        let left = self.page.bytes().get(self.gone..).unwrap_or(&[]);
        if !left.is_empty() {
            let given = words.give(left);
            self.gone += given;
            return Next::Goes;
        }
        match self.goes {
            Some(told) if chip.now().wrapping_sub(told) >= STAYS => {
                kept.again(true);
                Next::Again
            }
            _ => Next::Goes,
        }
    }
}
