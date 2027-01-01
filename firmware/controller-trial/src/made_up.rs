//! A made-up chip that starts again as the real one is to, for tests alone: those of the trial
//! here, and those of the build tool, with the board's brain at the end of a pretend line
//! (`riscv-computer/xtask/src/tests/joined.rs`).

extern crate std;

use std::boxed::Box;
use std::vec::Vec;

use tentzhen_controller::slider::Lights;
use tentzhen_controller::{COUNTS, CYCLES, Chip, Controller, Line};

use crate::{Bench, Fails, First, Going, Kept, Leaves, Next, Theirs, Trial};

/// How long a turn of the program takes, in nanoseconds, and how long the chip takes to start.
pub const TURN: u64 = 40_000;
pub const START: u64 = 9_000_000;
/// How much of a turn the controller's own part takes, all of it when it sets the lights.
const LIGHTS: u64 = 7_000;

/// How a chip is, and how it is when something fails.
#[derive(Clone, Copy)]
pub struct Make {
    /// The ring, in thousands of cycles a second, and the third clock, in ticks a second.
    pub ring: u64,
    pub third: u64,
    /// What the program's clock does once the crystal has stopped, in tenths of its speed. With 0
    /// the program stops too.
    pub alone: u64,
    /// The plug's wire is off, and the one of the lights' shared row.
    pub unplugged: bool,
    pub pressed: bool,
    /// The crystal's count never ends, as the program reads it.
    pub endless: bool,
    /// Its number is the same at each start.
    pub same: bool,
    /// The carriage's pin stays on through a reset.
    pub sticks: bool,
    /// The watchdog takes this many times as long as it should.
    pub lazy: u64,
    /// The pump's pin never comes on.
    pub dead: bool,
    /// The chip starts again by itself, so long after this failure, or in a try before anything
    /// has failed.
    pub restarts: Option<(Fails, u64)>,
    pub resets: bool,
    /// The carriage's pin comes on again for a turn, 50 ms after the plug is pulled.
    pub flickers: bool,
    /// A light comes on by itself a tenth of a second after each start, for a quarter of one.
    pub unasked: bool,
    /// Once the crystal has stopped the lights stay on, and nothing starts the chip again.
    pub stays: bool,
    /// The third clock has jumped by the start after that.
    pub jumps: bool,
    /// What its trial leaves out.
    pub leaves: Leaves,
}

pub const GOOD: Make = Make {
    ring: 11_000,
    third: 16_384,
    alone: 0,
    unplugged: false,
    pressed: false,
    endless: false,
    same: false,
    sticks: false,
    lazy: 1,
    dead: false,
    restarts: None,
    resets: false,
    flickers: false,
    unasked: false,
    stays: false,
    jumps: false,
    leaves: Leaves::NOTHING,
};

pub struct World {
    pub make: Make,
    /// In nanoseconds, of the world's own time.
    pub at: u64,
    /// The program's own.
    time: u64,
    crystal: bool,
    ring: bool,
    still: bool,
    count: u64,
    /// The ring's cycles since the watchdog was set, in millionths.
    cycles: u64,
    watchdog: bool,
    open: bool,
    pins: Lights,
    /// When it last failed, and what; when a pin last had power.
    failed: Option<(Fails, u64)>,
    pub powered: u64,
    /// How far the third clock has jumped, in its counts, and how often it was read with the
    /// crystal stopped.
    jumped: u32,
    asked: core::cell::Cell<u32>,
    /// For each failure, how long a pin had power for after it.
    pub truth: Vec<(Fails, u64)>,
}

impl World {
    fn new(make: Make) -> Self {
        Self {
            make,
            at: 77_000_000,
            time: 0,
            crystal: true,
            ring: true,
            still: false,
            count: 0,
            cycles: 0,
            watchdog: false,
            open: make.unplugged,
            pins: Lights::default(),
            failed: None,
            powered: 0,
            jumped: 0,
            asked: core::cell::Cell::new(0),
            truth: Vec::new(),
        }
    }

    /// The chip starts again: its pins are off at once, and its program runs only later. A crystal
    /// that was stopped is started by the program, a ring by nobody.
    fn starts(&mut self) {
        assert!(self.ring, "the chip can't start with no ring");
        if let Some((what, at)) = self.failed.take() {
            self.truth.push((what, self.powered.saturating_sub(at)));
        }
        self.pins = Lights {
            carriage: self.make.sticks && self.pins.carriage,
            pump: false,
        };
        self.at += START;
        if self.make.jumps && !self.crystal {
            // By 20 seconds.
            self.jumped += 20 * self.make.third as u32;
        }
        (self.time, self.count, self.cycles) = (0, 0, 0);
        (self.crystal, self.still, self.watchdog) = (true, false, true);
        self.open = self.make.unplugged;
    }

    /// A hand pulls the plug's wire, or puts it back, and it stays so through a start.
    pub fn pulls(&mut self, open: bool) {
        (self.make.unplugged, self.open) = (open, open);
    }

    /// How fast the program's clock goes, in tenths.
    fn speed(&self) -> u64 {
        match self.crystal {
            true => 10,
            false => self.make.alone,
        }
    }

    /// So many nanoseconds go by.
    fn goes(&mut self, long: u64) {
        self.at += long;
        if !self.still {
            self.time += long * self.speed() / 10;
        }
        if self.crystal {
            self.count = self.count.saturating_sub(long);
        }
        if self.ring && self.watchdog {
            self.cycles += long * self.make.ring / self.make.lazy;
        }
        if self.pins != Lights::default() {
            self.powered = self.at;
        }
    }

    fn stays(&self) -> bool {
        self.make.stays && !self.crystal
    }

    /// As long as a turn. Whether the watchdog ends it, and whether the program runs.
    fn step(&mut self) -> (bool, bool) {
        self.goes(TURN - LIGHTS);
        let counts = self.cycles / 1_000_000 / u64::from(CYCLES);
        let by_itself = match (self.make.restarts, self.failed) {
            (Some((what, after)), Some((which, at))) => what == which && self.at - at > after,
            _ => false,
        } || self.make.resets && self.time > 200_000_000;
        let ends = counts >= u64::from(COUNTS) && !self.stays() || by_itself;
        (ends, self.speed() > 0)
    }
}

impl Chip for World {
    fn now(&self) -> u64 {
        self.time / 1_000
    }

    fn count(&mut self, micros: u16) {
        self.count = u64::from(micros) * 1_000;
    }

    fn counts(&self) -> bool {
        self.count > 0 || self.make.endless
    }

    fn counted(&self) -> u32 {
        u32::try_from(self.cycles * self.make.lazy / 1_000_000 / u64::from(CYCLES)).unwrap()
    }

    fn set(&mut self) {
        self.cycles = 0;
    }

    fn button(&mut self) -> bool {
        self.make.pressed
    }

    fn open(&mut self) -> bool {
        self.open
    }

    fn light(&mut self, lights: Lights) {
        self.goes(LIGHTS);
        if !self.stays() {
            self.pins = lights;
        }
        self.pins.pump &= !self.make.dead;
        let since = |what: Fails| match self.failed {
            Some((which, at)) if which == what => Some(self.at - at),
            _ => None,
        };
        let again = 50_000_000..50_000_000 + TURN;
        self.pins.carriage |=
            self.make.flickers && since(Fails::Plug).is_some_and(|long| again.contains(&long));
        self.pins.carriage |= self.make.unasked && (100_000_000..350_000_000).contains(&self.time);
    }
}

impl Bench for World {
    fn third(&self) -> u32 {
        assert!(self.ring, "the third clock can't be asked with no ring");
        let count = u32::try_from(self.at / 1_000 * self.make.third / 1_000_000).unwrap();
        let count = count.wrapping_add(self.jumped);
        if self.crystal {
            return count;
        }
        // As the real one's did: before the failure, or far past it.
        self.asked.set(self.asked.get() + 1);
        match self.asked.get() % 2 {
            0 => count.wrapping_sub(70_000),
            _ => count.wrapping_add(1 << 29),
        }
    }

    fn lit(&self) -> Lights {
        self.pins
    }

    fn fails(&mut self, what: Fails) {
        self.failed = Some((what, self.at));
        match what {
            Fails::Unwatched | Fails::Watchdog => {
                (self.watchdog, self.cycles) = (false, 0);
            }
            Fails::Still => self.still = true,
            Fails::Plug => self.open = true,
            Fails::Crystal => self.crystal = false,
            Fails::Ring => self.ring = false,
            Fails::Nothing | Fails::Hung | Fails::Silent => {}
        }
    }

    fn mend(&mut self) {
        self.ring = true;
    }
}

/// The chip with the trial's program in it, from one start to the next.
pub struct Pico {
    pub kept: &'static Kept,
    pub world: World,
    /// How often it has started, and whether the trial started it the first time.
    pub starts: u32,
    before: bool,
    pub runs: Option<(Trial<'static>, Controller)>,
    /// The trial of what fails at the other end, when that is the one that goes on.
    pub theirs: Option<(Theirs<'static>, Controller)>,
}

impl Pico {
    pub fn new(kept: &'static Kept, make: Make, before: bool) -> Self {
        Self {
            kept,
            world: World::new(make),
            starts: 0,
            before,
            runs: None,
            theirs: None,
        }
    }

    /// The program begins. Whether there is anything to try.
    pub fn starts(&mut self) -> bool {
        let first = First {
            at: self.world.third(),
            lit: self.world.lit(),
        };
        self.starts += 1;
        let number = match self.world.make.same {
            true => 5,
            false => self.starts * 977,
        };
        let ours = self.before || self.starts > 1;
        let going = Going::wakes(self.kept, ours, first, number, self.world.make.leaves);
        (self.runs, self.theirs) = (None, None);
        if going.is_some() {
            self.world.watchdog = true;
        }
        match going {
            Some(Going::Ours(trial)) => {
                self.runs = Some((trial, Controller::new(number, &mut self.world)));
            }
            Some(Going::Theirs(trial)) => {
                self.theirs = Some((trial, Controller::new(number, &mut self.world)));
            }
            None => {}
        }
        self.runs.is_some() || self.theirs.is_some()
    }

    /// As long as a turn of the program's. Whether the chip starts again then: its pins are off,
    /// and [`START`] goes by before its program runs.
    pub fn turn(&mut self, line: &mut impl Line) -> bool {
        let (ended, runs) = self.world.step();
        let world = &mut self.world;
        let again = ended
            || runs
                && (self.runs.as_mut().is_some_and(|(trial, controller)| {
                    trial.turn(controller, line, world) == Next::Again
                }) || self.theirs.as_mut().is_some_and(|(trial, controller)| {
                    trial.turn(controller, line, world) == Next::Again
                }));
        if again {
            self.world.starts();
        }
        again
    }
}

/// Memory that no start touches.
pub fn memory() -> &'static Kept {
    Box::leak(Box::new(Kept::new()))
}
