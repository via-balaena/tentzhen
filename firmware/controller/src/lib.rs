//! A real machine's end (docs/machine-dock.md, "The machine's end, with lights"): what the
//! controller in a machine does with the brain's messages, its stop button, its plug and its
//! motors, each of which is a light for now. The machine is a slider with a pump ([`slider`]). When
//! it may move is the dock's to say ([`tentzhen_dock::machine`]). The program that runs this on the
//! chip is `pico/controller`, and what is here needs no chip, so that its tests run on a computer.
//!
//! **Two clocks watch each other.** The program and its time run off the board's crystal. The
//! chip's watchdog, which turns every pin off when it isn't set again in time, runs off a ring
//! inside the chip that needs no crystal. So:
//!
//! - when the program hangs, or the crystal stops, or the time stands still, nobody sets the
//!   watchdog, and it turns the lights off;
//! - when the ring stops, the watchdog can turn nothing off. The program sees that its count stands
//!   still, turns the lights off itself, and has a fault until it is powered up again.

#![no_std]
#![forbid(unsafe_code)]

pub mod slider;

use tentzhen_dock::line::{Ear, LINE, put};
use tentzhen_dock::machine::{End, Sees};
use tentzhen_dock::{FRAME, Message};

use slider::{Lights, Slider};

/// The line's speed, as the brain's end has it (`firmware/menu`'s `cable`).
pub const BAUD: u32 = 1_500_000;

/// The ring's slowest and fastest, in thousands of cycles a second, whatever the chip, its voltage
/// and its warmth (RP2350 datasheet, 8.3.1, with its divider at 8).
pub const RING: [u32; 2] = [4_600, 24_000];
/// How many of the ring's cycles the watchdog takes for one count: a microsecond's, at the 11 MHz
/// the ring is made for.
pub const CYCLES: u16 = 11;
/// What the watchdog is set to, and counts down from. With the ring at its fastest that is 4 ms,
/// and at its slowest [`LONGEST`].
pub const COUNTS: u32 = 4 * RING[1] / CYCLES as u32;
/// The longest the watchdog can take, in microseconds.
pub const LONGEST: u32 = COUNTS * CYCLES as u32 * 1_000 / RING[0];
/// How often the watchdog is looked at and set again, in microseconds.
pub const SETS: u64 = 1_000;

/// The one fault: the watchdog's count and the program's time don't fit each other.
pub const CLOCKS: u16 = 1;

/// The most bytes it takes from the line in a turn: all that the chip holds.
const PIECE: usize = 32;

/// The serial line to the brain. The chip itself holds back what is sent while the brain says
/// "wait".
pub trait Line {
    /// The bytes that have come, as many as fit in `into`. One that came damaged is left out.
    fn take(&mut self, into: &mut [u8]) -> usize;
    /// Gives it bytes to send, and says how many it had room for.
    fn give(&mut self, bytes: &[u8]) -> usize;
}

/// The rest of the chip.
pub trait Chip {
    /// Microseconds since it was powered up, off the crystal.
    fn now(&self) -> u64;
    /// How far the watchdog has counted, off the ring, since it was last set.
    fn counted(&self) -> u32;
    /// Sets the watchdog to [`COUNTS`] again.
    fn set(&mut self);
    /// Whether the stop button is in, or was at any moment since this was last asked.
    fn button(&mut self) -> bool;
    /// Whether the dock's one wire is open, or was at any moment since this was last asked.
    fn open(&mut self) -> bool;
    fn light(&mut self, lights: Lights);
}

/// The controller.
pub struct Controller {
    end: End,
    slider: Slider,
    ear: Ear,
    /// The last answer as it goes on the line, how long it is and how much of it has gone.
    answer: [u8; LINE],
    long: usize,
    gone: usize,
    /// When the watchdog was last set, in microseconds, and when the slider last went on, in
    /// milliseconds.
    set: u64,
    went: u64,
    fault: u16,
}

impl Controller {
    /// One that has just powered up, at `now` by [`Chip::now`], with the watchdog just set.
    /// `number` is to be a new one each time ([`End::new`]).
    pub fn new(number: u32, now: u64) -> Self {
        Self {
            end: slider::end(number),
            slider: Slider::new(),
            ear: Ear::new(),
            answer: [0; LINE],
            long: 0,
            gone: 0,
            set: now,
            went: now / 1_000,
            fault: 0,
        }
    }

    /// One turn, which waits for nothing. The lights come before what the brain said, so however
    /// much comes, they are never later than one turn.
    pub fn turn(&mut self, line: &mut impl Line, chip: &mut impl Chip) {
        let now = chip.now();
        self.watch(now, chip);
        let sees = Sees {
            now: now / 1_000,
            button: chip.button(),
            open: chip.open(),
            fault: self.fault,
            still: self.slider.still(),
            readings: self.slider.readings(),
        };
        let passed = sees.now.saturating_sub(self.went);
        self.went = sees.now;
        let lights = self.slider.goes(passed, self.end.look(&sees));
        chip.light(lights);

        let mut piece = [0; PIECE];
        let came = line.take(&mut piece);
        for byte in piece.iter().take(came) {
            if let Some(frame) = self.ear.take(*byte)
                && let Ok(message) = Message::read(frame)
                && let Some(answer) = self.end.hear(&sees, &message)
            {
                self.answers(&answer);
            }
        }
        let rest = self.answer.get(self.gone..self.long).unwrap_or(&[]);
        self.gone += line.give(rest);
    }

    /// Looks whether the watchdog counts as it should, and sets it again. If the program's time
    /// stands still or goes back this does nothing, and the watchdog ends it.
    fn watch(&mut self, now: u64, chip: &mut impl Chip) {
        let passed = now.saturating_sub(self.set);
        if passed < SETS {
            return;
        }
        if !fit(passed, chip.counted()) {
            self.fault = CLOCKS;
        }
        chip.set();
        self.set = now;
    }

    /// The last answer is the one that goes: one before it that is not all gone is cut short, and
    /// the brain lets that go as damaged.
    fn answers(&mut self, answer: &Message) {
        let mut frame = [0; FRAME];
        let long = answer.write(&mut frame);
        let long = frame
            .get(..long)
            .and_then(|frame| put(frame, &mut self.answer));
        (self.gone, self.long) = (0, long.unwrap_or(0));
    }
}

/// Whether the watchdog can have counted so far in `passed` microseconds, with the ring anywhere in
/// its range. Reading the two one after the other may put them a few counts apart.
fn fit(passed: u64, counted: u32) -> bool {
    const APART: u64 = 4;
    let cycles = |counts: u64| counts.saturating_mul(u64::from(CYCLES) * 1_000);
    let [slowest, fastest] = RING.map(|ring| passed.saturating_mul(u64::from(ring)));
    let counted = u64::from(counted);
    cycles(counted + APART) >= slowest && cycles(counted.saturating_sub(APART)) <= fastest
}

#[cfg(test)]
mod tests;
