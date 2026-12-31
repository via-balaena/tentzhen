//! The guard's end of a serial line to the machine, for a port that holds a few bytes and loses the
//! rest (`docs/machine-dock.md`, "The second serial port"). It carries the two pages the guard and
//! a machine would share, [`said` and `answer`](crate::parts), over the line.
//!
//! The guard has the processor for one piece of each round ([`TURN`]), and what the machine sends
//! in the rest of it would be lost. So a wire says when the machine may send, and the guard holds
//! it back but while it listens. Each of its turns goes so:
//!
//! 1. it lets the machine send, and listens: until an answer has come and nothing after it, or for
//!    [`LISTENS`];
//! 2. it holds the machine back, and takes what still comes of what was on its way;
//! 3. the guard's own turn, with the answer if there was one;
//! 4. it sends what the guard says.
//!
//! An answer that comes late waits at the machine's end of the line, and is heard in the next turn.
//! A Hello is longer than the guard listens for, and comes in pieces. The guard asks who is there
//! under a new number each time, so after one Who it takes no turn of its own until the Hello is
//! there, or for [`WAITS`] turns. Answers to what it said before come first, and don't end the
//! wait. Nothing runs then, so no stop waits for it.

use tentzhen_dock::line::{Ear, LINE, put};
use tentzhen_dock::{FRAME, Message};
use tentzhen_ninep::page::{self, Words};
use tentzhen_pages::shared;

use crate::parts::GuardPages;

// All in microseconds.
/// How long the guard has the processor for in each round. With the pretend table on the same chip
/// it is 2 ms, and the table has 4. With the table at the other end of a line, those are the
/// guard's too.
pub const TURN: u64 = 6_000;
/// How long it listens in a turn, at the most.
pub const LISTENS: u64 = 3_000;
/// How long nothing has to come after an answer for it to be the last.
pub const QUIET: u64 = 100;
/// How long it takes what still comes, once it holds back a machine that was sending.
pub const SETTLES: u64 = 200;
/// How long after its turn began it gives up sending, so that a port that takes nothing doesn't
/// keep it past its time. The longest target takes 1.8 ms at 1,500,000 baud.
pub const SENDS: u64 = TURN - 200;
/// How many bytes the port holds.
const HOLDS: usize = 16;
/// How many turns go by after a Who, with no Hello, before the guard takes its next.
pub const WAITS: u32 = 3;

/// The port, and the guard's clock.
pub trait Port {
    /// The next byte that came, if one waits. `Err` when one was lost or came damaged.
    fn get(&mut self) -> Result<Option<u8>, Lost>;
    /// Takes the first of these bytes to send, as many as there is room for now, and says how many.
    fn fill(&mut self, bytes: &[u8]) -> usize;
    /// Tells the machine that it may send, or is to wait.
    fn lets_send(&mut self, may: bool);
    /// The time in microseconds.
    fn now(&mut self) -> u64;
}

/// A byte was lost, or came damaged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lost;

/// What it counts, for the screen ([`GuardPart::line`](crate::parts::GuardPart::line)).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Counts {
    /// The messages that came whole.
    pub heard: u32,
    /// How often the port said that bytes were lost or damaged.
    pub lost: u32,
    /// The messages that could not be sent whole in time.
    pub unsent: u32,
}

shared!(struct Counts { heard, lost, unsent });

pub struct Cable {
    ear: Ear,
    /// How many more turns the last Who has for its Hello.
    waits: u32,
    pub counts: Counts,
}

impl Cable {
    pub const fn new() -> Self {
        Self {
            ear: Ear::new(),
            waits: 0,
            counts: Counts {
                heard: 0,
                lost: 0,
                unsent: 0,
            },
        }
    }

    /// One turn, with `guard` as the guard's own
    /// ([`GuardPart::turn`](crate::parts::GuardPart::turn)), which is given the counts so far.
    pub fn turn<P: Port, W: Words>(
        &mut self,
        port: &mut P,
        pages: &mut GuardPages<W>,
        guard: impl FnOnce(&mut P, &mut GuardPages<W>, Counts),
    ) {
        let began = port.now();
        self.listens(port, &mut pages.answer, began);
        if self.waits > 0 {
            self.waits -= 1;
            return;
        }
        guard(port, pages, self.counts);
        self.says(port, &pages.said, began);
    }

    /// Listens, and leaves the last answer that came whole in `answer`.
    fn listens(&mut self, port: &mut impl Port, answer: &mut impl Words, began: u64) {
        port.lets_send(true);
        let before = self.counts.heard;
        let (mut now, mut came) = (began, began);
        while !past(began, LISTENS, now) {
            let any = self.takes(port, answer);
            now = port.now();
            if any {
                came = now;
            } else if self.counts.heard != before && past(came, QUIET, now) {
                break;
            }
        }
        port.lets_send(false);
        if past(came, QUIET, now) {
            // Nothing was on its way.
            return;
        }
        while !past(began, LISTENS + SETTLES, now) {
            self.takes(port, answer);
            now = port.now();
        }
    }

    /// Takes the bytes that wait, as many as the port holds at the most, so that a line that never
    /// ends doesn't keep it. Says whether there were any.
    fn takes(&mut self, port: &mut impl Port, answer: &mut impl Words) -> bool {
        for taken in 0..HOLDS {
            match port.get() {
                Ok(Some(byte)) => self.hears(byte, answer),
                Ok(None) => return taken > 0,
                // The message it was of is refused by its check value.
                Err(Lost) => self.counts.lost = self.counts.lost.wrapping_add(1),
            }
        }
        true
    }

    fn hears(&mut self, byte: u8, answer: &mut impl Words) {
        let Some(frame) = self.ear.take(byte) else {
            return;
        };
        let Ok(message) = Message::read(frame) else {
            return;
        };
        // The longest there is fits in a page (`parts`).
        let _ = page::send(answer, frame);
        self.counts.heard = self.counts.heard.wrapping_add(1);
        if let Message::Hello { .. } = message {
            self.waits = 0;
        }
    }

    /// Sends what the guard has left in `said`, which is new in each turn it takes.
    fn says(&mut self, port: &mut impl Port, said: &impl Words, began: u64) {
        let (mut frame, mut out) = ([0; FRAME], [0; LINE]);
        let Ok((_, frame)) = page::take(said, 0, &mut frame) else {
            return;
        };
        if matches!(Message::read(frame), Ok(Message::Who { .. })) {
            self.waits = WAITS;
        }
        let long = put(frame, &mut out).unwrap_or(0);
        let mut rest = out.get(..long).unwrap_or(&[]);
        while !rest.is_empty() {
            if past(began, SENDS, port.now()) {
                self.counts.unsent = self.counts.unsent.wrapping_add(1);
                return;
            }
            rest = rest.get(port.fill(rest)..).unwrap_or(&[]);
        }
    }
}

/// Whether it is so long since `from`. A clock that went back says nothing of how long it has been,
/// so it counts as long.
fn past(from: u64, long: u64, now: u64) -> bool {
    now.checked_sub(from).is_none_or(|since| since >= long)
}

impl Default for Cable {
    fn default() -> Self {
        Self::new()
    }
}
