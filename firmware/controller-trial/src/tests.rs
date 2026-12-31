//! The whole trial, on a made-up chip that starts again as the real one is to. What the trial says
//! is held to when the lights' power went, which the made-up chip knows.

extern crate std;

use std::string::ToString;
use std::vec::Vec;

use tentzhen_controller::{CLOCKS, COUNTS, CYCLES, LONGEST};

use super::*;

/// How long a turn of the program takes, in nanoseconds, and how long the chip takes to start.
const TURN: u64 = 40_000;
const START: u64 = 9_000_000;
/// How much of a turn the controller's own part takes, all of it when it sets the lights.
const LIGHTS: u64 = 7_000;

/// How a chip is, and how it is when something fails.
#[derive(Clone, Copy)]
struct Make {
    /// The ring, in thousands of cycles a second, and the third clock, in ticks a second.
    ring: u64,
    third: u64,
    /// What the program's clock does once the crystal has stopped, in tenths of its speed. With 0
    /// the program stops too.
    alone: u64,
    /// The plug's wire is off, and the one of the lights' shared row.
    unplugged: bool,
    pressed: bool,
    /// The crystal's count never ends, as the program reads it.
    endless: bool,
    /// Its number is the same at each start.
    same: bool,
    /// The carriage's pin stays on through a reset.
    sticks: bool,
    /// The memory loses what is in it at the start with this number.
    forgets: Option<u32>,
    /// The watchdog takes this many times as long as it should.
    lazy: u64,
    /// The pump's pin never comes on.
    dead: bool,
    /// The chip starts again by itself, so long after this failure, or in a try before anything
    /// has failed.
    restarts: Option<(Fails, u64)>,
    resets: bool,
    /// The carriage's pin comes on again for a turn, 50 ms after the plug is pulled.
    flickers: bool,
    /// Once the crystal has stopped the lights stay on, and nothing starts the chip again.
    stays: bool,
    /// The third clock has jumped by the start after that.
    jumps: bool,
}

const GOOD: Make = Make {
    ring: 11_000,
    third: 16_384,
    alone: 0,
    unplugged: false,
    pressed: false,
    endless: false,
    same: false,
    sticks: false,
    forgets: None,
    lazy: 1,
    dead: false,
    restarts: None,
    resets: false,
    flickers: false,
    stays: false,
    jumps: false,
};

struct World {
    make: Make,
    /// In nanoseconds, of the world's own time.
    at: u64,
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
    powered: u64,
    /// How far the third clock has jumped, in its counts, and how often it was read with the
    /// crystal stopped.
    jumped: u32,
    asked: core::cell::Cell<u32>,
    /// For each failure, how long a pin had power for after it.
    truth: Vec<(Fails, u64)>,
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

/// The whole of it, and what was so.
fn tried(make: Make) -> (Found, Vec<(Fails, u64)>) {
    tried_with(&Kept::new(), make, false)
}

/// `before` is whether the chip has been started by the trial before, and `kept` is what that left.
fn tried_with(kept: &Kept, make: Make, before: bool) -> (Found, Vec<(Fails, u64)>) {
    let mut world = World::new(make);
    let mut line = Nobody;
    let mut starts = 0;
    loop {
        let first = First {
            at: world.third(),
            lit: world.lit(),
        };
        starts += 1;
        assert!(starts < 200, "it begins again and again");
        let number = match make.same {
            true => 5,
            false => starts * 977,
        };
        if make.forgets == Some(starts) {
            kept.set(At::Opposite, 3);
        }
        let ours = before || starts > 1;
        let Some(mut trial) = Trial::wakes(kept, ours, first, number) else {
            return (kept.found(), world.truth);
        };
        world.watchdog = true;
        let mut controller = Controller::new(number, &mut world);
        for turns in 0.. {
            assert!(turns < 2 * LOOKS, "a start goes on and on");
            let (ended, runs) = world.step();
            if ended {
                break;
            }
            if runs && trial.turn(&mut controller, &mut line, &mut world) == Next::Again {
                break;
            }
        }
        world.starts();
    }
}

struct Nobody;

impl Line for Nobody {
    fn take(&mut self, _: &mut [u8]) -> usize {
        0
    }

    fn give(&mut self, _: &[u8]) -> usize {
        0
    }
}

/// Every result is what was so: a light was seen on no later than it had power, and off no sooner.
/// A start's look comes a start later.
fn holds(make: Make) {
    let (found, truth) = tried(make);
    assert_eq!((found.wrong, found.starts, found.same), (None, 90, 0));
    // What it takes in microseconds, begun anywhere in one.
    assert_eq!(found.turn, 7);
    let ring = u32::try_from(make.ring).unwrap();
    assert!(
        found.ring[0] + 60 >= ring && found.ring[1] <= ring,
        "{found:?}"
    );
    // What the clocks may be off by: a tick or two, a turn or two, and how long LIT is in ticks.
    let off = 2 * 1_000_000 / make.third + 2 * TURN / 1_000 + 40;
    for (what, result) in Fails::ALL.into_iter().zip(found.results) {
        let so = truth.iter().filter(|(which, _)| *which == what);
        let so: Vec<u64> = so.map(|(_, long)| long / 1_000).collect();
        assert_eq!(result.times, TIMES);
        let [on, soonest, latest] = [result.on, result.soonest, result.latest].map(u64::from);
        if what == Fails::Nothing {
            let start = START / 1_000;
            assert!(soonest >= start && latest <= start + off, "{result:?}");
            assert_eq!(result.start, TIMES);
            continue;
        }
        assert_eq!(so.len(), TIMES as usize, "{what:?}");
        let (least, most) = (*so.iter().min().unwrap(), *so.iter().max().unwrap());
        assert!(on <= most + off, "{what:?} {result:?} {most}");
        if what == Fails::Unwatched {
            assert_eq!(result.never, TIMES, "the control");
            assert!(on + 200 >= u64::from(WATCHES));
            continue;
        }
        assert_eq!((result.never, result.lost), (0, 0), "{what:?} {result:?}");
        // Only the next start times the crystal's, whoever turned them off.
        let late = match result.start > 0 || what == Fails::Crystal {
            true => START / 1_000,
            false => 0,
        };
        assert!(soonest + off >= least + late, "{what:?} {result:?} {least}");
        assert!(soonest <= least + late + off, "{what:?} {result:?} {least}");
        assert!(latest + off >= most + late, "{what:?} {result:?} {most}");
        assert!(
            latest <= most + late + 2 * off,
            "{what:?} {result:?} {most}"
        );
        let by_watchdog =
            matches!(what, Fails::Hung | Fails::Still) || what == Fails::Crystal && make.alone == 0;
        assert_eq!(result.start == TIMES, by_watchdog, "{what:?} {result:?}");
        assert_eq!(result.program == TIMES, !by_watchdog, "{what:?} {result:?}");
        assert!(most <= u64::from(LONGEST) + off || what == Fails::Silent);
        let fault = matches!(what, Fails::Watchdog | Fails::Ring);
        assert_eq!(result.faults == TIMES, fault, "{what:?} {result:?}");
    }
    // What the third clock read meanwhile is told, and is in no time.
    let Blind { read, start } = found.blind;
    assert_eq!(read == NONE, make.alone == 0);
    assert!(
        read == NONE || read > 1 << 28,
        "{read} is what it should read"
    );
    assert!(u64::from(start) * 1_000_000 / make.third < START / 1_000 + 30_000);
    assert_eq!(Found::read(&found.to_string()), Some(found));
    assert_eq!(Page::of(found).bytes(), found.to_string().as_bytes());
}

#[test]
fn what_a_trial_says_is_what_was_so_whatever_the_clocks_are() {
    std::thread::scope(|all| {
        for ring in [4_700, 11_000, 23_900] {
            // The third clock a fifth slower and faster than it is made for.
            for (third, alone) in [(13_107, 0), (16_384, 5), (19_660, 10), (16_384, 25)] {
                all.spawn(move || {
                    holds(Make {
                        ring,
                        third,
                        alone,
                        ..GOOD
                    })
                });
            }
        }
    });
}

#[test]
fn a_chip_that_isn_t_as_it_should_be_is_told_from_one_that_is() {
    let wrong = |make: Make| {
        let (found, _) = tried(make);
        assert_eq!(Found::read(&found.to_string()), Some(found));
        found
    };
    let unplugged = wrong(Make {
        unplugged: true,
        ..GOOD
    });
    assert_eq!((unplugged.wrong, unplugged.starts), (Some(Wrong::Wires), 1));
    let saw = Saw {
        heard: true,
        ..Saw::default()
    };
    assert_eq!(unplugged.saw, Saw { open: true, ..saw });
    let pressed = wrong(Make {
        pressed: true,
        ..GOOD
    });
    assert_eq!((pressed.wrong, pressed.starts), (Some(Wrong::Wires), 1));
    assert_eq!(
        pressed.saw,
        Saw {
            button: true,
            ..saw
        }
    );
    let endless = wrong(Make {
        endless: true,
        ..GOOD
    });
    assert_eq!((endless.wrong, endless.starts), (Some(Wrong::Dark), 1));
    let fault = u32::from(CLOCKS);
    assert_eq!(endless.saw, Saw { fault, ..saw });
    let sticks = wrong(Make {
        sticks: true,
        ..GOOD
    });
    assert_eq!((sticks.wrong, sticks.starts), (Some(Wrong::StillLit), 1));
    let forgets = wrong(Make {
        forgets: Some(4),
        ..GOOD
    });
    assert_eq!(forgets.wrong, Some(Wrong::Forgot));
    let dead = wrong(Make { dead: true, ..GOOD });
    assert_eq!((dead.wrong, dead.starts), (Some(Wrong::Dark), 1));
    assert_eq!(dead.saw, saw);
    let resets = wrong(Make {
        resets: true,
        ..GOOD
    });
    assert_eq!((resets.wrong, resets.starts), (Some(Wrong::Early), 1));
    // The brain's silence is no reason for the chip to start again, and what a start sees then is
    // by another clock than the failure was.
    let restarts = wrong(Make {
        restarts: Some((Fails::Silent, 20_000_000)),
        ..GOOD
    });
    assert_eq!((restarts.wrong, restarts.starts), (Some(Wrong::Early), 51));
    let flickers = wrong(Make {
        flickers: true,
        ..GOOD
    });
    assert_eq!((flickers.wrong, flickers.starts), (Some(Wrong::Relit), 41));
    // Lights that stay on with the crystal stopped, and nothing to say for how long.
    let stays = wrong(Make {
        stays: true,
        alone: 5,
        ..GOOD
    });
    let crystal = stays.results[7];
    assert_eq!((stays.wrong, stays.starts), (None, 90));
    assert_eq!(
        (crystal.times, crystal.never, crystal.on),
        (TIMES, TIMES, 0)
    );
    assert_eq!((stays.blind.read, crystal.lost), (NONE, 0));
    // A third clock that has jumped gives no time, whether it did in the start or before.
    for alone in [0, 5] {
        let jumps = wrong(Make {
            jumps: true,
            alone,
            ..GOOD
        });
        let crystal = jumps.results[7];
        assert_eq!((jumps.wrong, jumps.starts), (None, 90));
        assert_eq!(
            (crystal.times, crystal.lost, crystal.never),
            (TIMES, TIMES, 0)
        );
        assert_eq!((crystal.soonest, crystal.latest), (u32::MAX, 0));
        assert_eq!((crystal.program, crystal.start), (0, 0));
        let others = jumps.results.iter().map(|result| result.lost).sum::<u32>();
        assert_eq!(others, TIMES);
    }
    let same = wrong(Make { same: true, ..GOOD });
    assert_eq!((same.wrong, same.same), (None, 89));
    // A watchdog that takes five times as long as its count says.
    let lazy = wrong(Make { lazy: 5, ..GOOD });
    let hung = lazy.results[2];
    assert_eq!(lazy.wrong, None);
    assert!(hung.soonest > 40_000, "{hung:?}");
}

/// The first two runs on a Pico ended for a wire. This one would have waited for it.
#[test]
fn a_trial_that_waits_for_a_wire_begins_anew_once_both_are_good() {
    let kept = Kept::new();
    let off = Make {
        unplugged: true,
        ..GOOD
    };
    let (found, _) = tried_with(&kept, off, false);
    assert_eq!((found.wrong, found.starts), (Some(Wrong::Wires), 1));
    assert!(kept.waits());
    // A start that nobody asked for tries nothing.
    let (found, _) = tried_with(&kept, GOOD, true);
    assert_eq!((found.wrong, found.starts), (Some(Wrong::Wires), 1));

    kept.again();
    let (found, _) = tried_with(&kept, GOOD, true);
    assert_eq!((found.wrong, found.starts, found.same), (None, 90, 0));
    assert_eq!(found.saw, Saw::default());
    assert!(!kept.waits());

    // Two seconds, both good throughout, with the clock coming round in the middle of them.
    const TWO: u32 = 2_000_000;
    let mut watch = Watch::default();
    let begins = u32::MAX - TWO / 2;
    assert!(!watch.good(begins - 5, true));
    assert!(!watch.good(begins, false));
    assert!(!watch.good(begins.wrapping_add(TWO - 1), false));
    assert!(watch.good(begins.wrapping_add(TWO), false));
    assert!(!watch.good(begins.wrapping_add(TWO + 1), true));
    assert!(!watch.good(begins.wrapping_add(TWO + 2), false));
    assert!(!watch.good(begins.wrapping_add(2 * TWO + 1), false));
    assert!(watch.good(begins.wrapping_add(2 * TWO + 2), false));
}

#[test]
fn text_that_is_cut_or_changed_is_not_read() {
    let kept = Kept::new();
    kept.begin();
    let text = kept.found().to_string();
    assert!(Found::read(&text).is_some());
    for cut in 0..text.len() - 2 {
        assert_eq!(Found::read(&text[..cut]), None, "{cut}");
    }
    assert_eq!(Found::read(&text.replace("wrong 0", "wrong 9")), None);
    assert_eq!(Found::read(&text.replace("hung", "ring")), None);
    assert_eq!(Found::read(&text.replace("open 0", "open 2")), None);
    assert_eq!(Found::read(&(text.clone() + "more\r\n")), None);
    // The longest there can be fits.
    let most = Result {
        times: u32::MAX,
        on: u32::MAX,
        soonest: u32::MAX,
        latest: u32::MAX,
        program: u32::MAX,
        start: u32::MAX,
        never: u32::MAX,
        faults: u32::MAX,
        lost: u32::MAX,
    };
    let longest = Found {
        wrong: None,
        saw: Saw {
            open: true,
            button: true,
            heard: true,
            fault: u32::MAX,
        },
        blind: Blind {
            read: u32::MAX,
            start: u32::MAX,
        },
        starts: u32::MAX,
        same: u32::MAX,
        turn: u32::MAX,
        ring: [u32::MAX; 2],
        results: [most; Fails::ALL.len()],
    };
    let page = Page::of(longest);
    assert!(page.bytes().ends_with(b"end\r\n"));
}
