//! The machine: a carriage on a rail with a pump on it, of the kind the brain has a file and an app
//! for (`firmware/menu`'s `kinds::SLIDER`). It has no motors yet. A light is on while the
//! carriage's would turn, another while the pump's would, and where they would have got to is
//! counted here, so the brain reads a slider that moves. Every number is made up.

use tentzhen_dock::machine::End;
use tentzhen_dock::{Aims, Does, Readings, Thing, Things, Unit};

pub const KIND: u16 = 1;
/// This one's own number, which no other of its kind has.
pub const SERIAL: u32 = 4_101;
/// The longest it goes on for on one message, in milliseconds.
pub const HOLDS: u16 = 200;

pub const THINGS: [Thing; 3] = [
    Thing {
        does: Does::Move,
        unit: Unit::Micrometre,
        low: 0,
        high: 300_000,
        fastest: 200_000,
    },
    Thing {
        does: Does::Switch,
        unit: Unit::Thousandth,
        low: 0,
        high: 1_000,
        fastest: 0,
    },
    Thing {
        does: Does::Sense,
        unit: Unit::Pascal,
        low: 0,
        high: 60_000,
        fastest: 0,
    },
];

/// What the pressure goes toward with the pump full on, in pascals, and how many milliseconds it
/// takes to go most of the way.
const FULL: i64 = 50_000;
const SLOW: i64 = 300;

/// The dock's end for it.
pub(crate) fn end(number: u32) -> End {
    let things = Things::of(&THINGS).expect("three things are fewer than the most");
    End::new(KIND, SERIAL, HOLDS, things, number)
}

/// A light for each motor: on while it would turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Lights {
    pub carriage: bool,
    pub pump: bool,
}

pub struct Slider {
    /// Where the carriage is, in micrometres, and the thousandths of one it is owed.
    at: i32,
    owed: u64,
    /// The pump's level, in thousandths.
    level: i32,
    /// In thousandths of a pascal.
    pressure: i64,
    lights: Lights,
}

impl Slider {
    /// At the middle of its rail, with everything off.
    pub const fn new() -> Self {
        Self {
            at: 150_000,
            owed: 0,
            level: 0,
            pressure: 0,
            lights: Lights {
                carriage: false,
                pump: false,
            },
        }
    }

    /// Goes on for `passed` milliseconds, and says which motors are to turn now. With no aims none
    /// is, and that is its way to stop: the carriage stands and the pump is off.
    pub fn goes(&mut self, passed: u64, aims: Option<&Aims>) -> Lights {
        let (carriage, pump) = match aims.map(Aims::list) {
            Some([carriage, pump]) => (Some(carriage), pump.to),
            _ => (None, 0),
        };
        let mut turns = false;
        if let Some(aim) = carriage.filter(|aim| aim.fastest > 0 && aim.to != self.at) {
            self.owed += u64::from(aim.fastest).saturating_mul(passed);
            let far = self.at.abs_diff(aim.to);
            let step = u32::try_from(self.owed / 1_000).map_or(far, |step| step.min(far));
            self.owed %= 1_000;
            self.at = match aim.to > self.at {
                true => self.at.saturating_add_unsigned(step),
                false => self.at.saturating_sub_unsigned(step),
            };
            turns = step < far;
        }
        if !turns {
            self.owed = 0;
        }
        self.level = pump;
        let toward = i64::from(self.level) * FULL;
        let passed = i64::try_from(passed).map_or(SLOW, |passed| passed.min(SLOW));
        self.pressure += (toward - self.pressure) * passed / SLOW;
        self.lights = Lights {
            carriage: turns,
            pump: self.level > 0,
        };
        self.lights
    }

    /// Whether it has stopped: the pressure may still be going down.
    pub fn still(&self) -> bool {
        self.lights == Lights::default()
    }

    pub fn readings(&self) -> Readings {
        let pressure = i32::try_from(self.pressure / 1_000).unwrap_or(i32::MAX);
        Readings::of(&[self.at, self.level, pressure]).expect("three are fewer than the most")
    }
}

impl Default for Slider {
    fn default() -> Self {
        Self::new()
    }
}
