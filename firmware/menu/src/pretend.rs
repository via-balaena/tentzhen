//! The pretend machines: the dock's own rules for a machine's end ([`tentzhen_dock::machine`]),
//! with motors, a pump and a gauge that are numbers. Every number here is made up.

use tentzhen_dock::machine::{End, Sees};
use tentzhen_dock::{Aims, Does, Message, Readings, THINGS, Thing, Things, Unit};

/// What the pressure goes toward with the pump full on, in pascals, and how many milliseconds it
/// takes to go most of the way: so it goes on pressing for a while after the pump is off.
const FULL: i64 = 50_000;
const SLOW: i64 = 300;

const fn thing(does: Does, unit: Unit, high: i32, fastest: u32) -> Thing {
    Thing {
        does,
        unit,
        low: 0,
        high,
        fastest,
    }
}

const SLIDER: [Thing; 3] = [
    thing(Does::Move, Unit::Micrometre, 300_000, 200_000),
    thing(Does::Switch, Unit::Thousandth, 1_000, 0),
    thing(Does::Sense, Unit::Pascal, 60_000, 0),
];
const PLOTTER: [Thing; 3] = [
    thing(Does::Move, Unit::Micrometre, 200_000, 100_000),
    thing(Does::Move, Unit::Micrometre, 200_000, 100_000),
    thing(Does::Move, Unit::Micrometre, 5_000, 50_000),
];

pub struct Machine {
    end: End,
    things: Things,
    /// Where each thing is, or its level, or what it reads.
    at: [i32; THINGS],
    /// For each thing, the thousandths of a unit it is owed.
    owed: [u64; THINGS],
    /// The gauge's reading, in thousandths of a pascal.
    pressure: i64,
    now: u64,
    still: bool,
    /// The stop button is in.
    pub button: bool,
    /// The dock's one wire is open: it is unplugged.
    pub open: bool,
}

impl Machine {
    fn new(kind: u16, serial: u32, things: &[Thing; 3], at: [i32; 3], number: u32) -> Self {
        let things = Things::of(things).expect("three things are fewer than the most");
        let mut all = [0; THINGS];
        for (all, at) in all.iter_mut().zip(at) {
            *all = at;
        }
        Self {
            end: End::new(kind, serial, 200, things, number),
            things,
            at: all,
            owed: [0; THINGS],
            pressure: 0,
            now: 0,
            still: true,
            button: false,
            open: true,
        }
    }

    /// A slider, unplugged, with its carriage in the middle.
    pub fn slider(number: u32) -> Self {
        Self::new(1, 4001, &SLIDER, [150_000, 0, 0], number)
    }

    /// A plotter, unplugged, with its pen up in a corner.
    pub fn plotter(number: u32) -> Self {
        Self::new(2, 7002, &PLOTTER, [0, 0, 3_000], number)
    }

    /// The slider under a kind's number the brain has no file for.
    pub fn stranger(number: u32) -> Self {
        Self::new(99, 1, &SLIDER, [150_000, 0, 0], number)
    }

    fn sees(&self) -> Sees {
        let count = self.things.list().len();
        Sees {
            now: self.now,
            button: self.button,
            open: self.open,
            fault: 0,
            still: self.still,
            readings: self
                .at
                .get(..count)
                .and_then(Readings::of)
                .expect("a reading for each thing"),
        }
    }

    /// Goes on to `now`, looking and driving once each millisecond, and then hears a message if
    /// one came. An unplugged one hears nothing.
    pub fn turn(&mut self, now: u64, message: Option<&Message>) -> Option<Message> {
        while self.now < now {
            self.now += 1;
            let sees = self.sees();
            let aims = self.end.look(&sees).copied();
            self.drive(aims.as_ref());
        }
        let message = message.filter(|_| !self.open)?;
        let sees = self.sees();
        self.end.hear(&sees, message)
    }

    /// A millisecond of motors. With no aims everything stands still and the pump is off.
    fn drive(&mut self, aims: Option<&Aims>) {
        let mut aims = aims.map(|aims| aims.list().iter());
        self.still = true;
        for ((thing, at), owed) in self
            .things
            .list()
            .iter()
            .zip(&mut self.at)
            .zip(&mut self.owed)
        {
            let aim = match thing.does {
                Does::Sense => {
                    *at = i32::try_from(self.pressure / 1_000).unwrap_or(i32::MAX);
                    continue;
                }
                _ => aims.as_mut().and_then(Iterator::next),
            };
            match (thing.does, aim) {
                (Does::Move, Some(aim)) => {
                    *owed += u64::from(aim.fastest);
                    let step = u32::try_from(*owed / 1_000).unwrap_or(u32::MAX);
                    *owed %= 1_000;
                    let far = at.abs_diff(aim.to);
                    let step = i32::try_from(step.min(far)).unwrap_or(i32::MAX);
                    *at = if aim.to >= *at {
                        *at + step
                    } else {
                        *at - step
                    };
                    if far == 0 {
                        *owed = 0;
                    } else {
                        self.still = false;
                    }
                }
                (Does::Move, None) => *owed = 0,
                (_, aim) => {
                    *at = aim.map_or(0, |aim| aim.to);
                    self.still &= *at == 0;
                    let toward = i64::from(*at) * FULL;
                    self.pressure += (toward - self.pressure) / SLOW;
                }
            }
        }
    }

    /// Where its things are, as they are: for a test to judge by.
    pub fn at(&self) -> &[i32] {
        self.at.get(..self.things.list().len()).unwrap_or(&[])
    }
}
