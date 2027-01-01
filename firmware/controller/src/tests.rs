//! The controller plugged into the brain, on a made-up chip and a made-up line, with what can fail
//! made to fail. What a test goes by is whether a light has power, and not what either end says.

extern crate std;

use std::collections::VecDeque;
use std::format;
use std::string::String;
use std::vec::Vec;

use tentzhen_dock::{Aim, Aims, Ended, Head, Said};
use tentzhen_menu::apps::{App, Apps, Canvas, Look};
use tentzhen_menu::care::Says;
use tentzhen_menu::guard::{Guard, Order, Place, Shown, Want, Why};
use tentzhen_menu::kinds::KINDS;
use tentzhen_menu::panel::{ON, Panel};
use tentzhen_menu::screen::Screen;
use tentzhen_menu::world::{Part, ROUND};

use super::*;

/// Something that fails.
type Fails = fn(&mut Bench);

/// How long a turn of the program takes, in nanoseconds: a guess from before it ran on the chip,
/// where the longest took 191,000. One of 200,000 has a test of its own.
const TURN: u64 = 20_000;
const MS: u64 = 1_000_000;
/// How long the brain says "send" for in each round (`docs/machine-dock.md`, "The second serial
/// port").
const LISTENS: u64 = 6 * MS;
/// What the chip holds of what has come, and of what is to go.
const HOLDS: usize = 32;

/// What the ring is tried at: its slowest, what it is made for, and its fastest.
const RINGS: [u32; 3] = [RING[0], 11_000, RING[1]];

/// The chip, and what is wired to it.
struct Pico {
    /// How long the program's clock has run, in nanoseconds of its own.
    time: u64,
    /// The crystal goes this many times as fast as it should, in tenths. 0 once it has stopped.
    crystal: u64,
    /// So does the program's clock, which goes as the crystal does unless this says otherwise.
    clock: Option<u64>,
    /// What the crystal has still to count, in nanoseconds of its own.
    count: u64,
    /// What reading the count says once the crystal has stopped, if not what it said then.
    stuck: Option<bool>,
    /// The ring, in thousands of cycles a second. 0 once it stands still.
    ring: u32,
    /// The ring's cycles since the watchdog was set, in thousandths of a thousandth.
    cycles: u64,
    watchdog: bool,
    pins: Lights,
    button: bool,
    open: bool,
    /// What each of the two was since it was last asked.
    pressed: bool,
    opened: bool,
}

impl Chip for Pico {
    fn now(&self) -> u64 {
        self.time / 1_000
    }

    fn count(&mut self, micros: u16) {
        self.count = u64::from(micros) * 1_000;
    }

    fn counts(&self) -> bool {
        match self.stuck {
            Some(says) if self.crystal == 0 => says,
            _ => self.count > 0,
        }
    }

    fn counted(&self) -> u32 {
        match self.watchdog {
            true => u32::try_from(self.cycles / 1_000_000 / u64::from(CYCLES)).unwrap(),
            false => 0,
        }
    }

    fn set(&mut self) {
        self.cycles = 0;
    }

    fn button(&mut self) -> bool {
        std::mem::take(&mut self.pressed) || self.button
    }

    fn open(&mut self) -> bool {
        std::mem::take(&mut self.opened) || self.open
    }

    fn light(&mut self, lights: Lights) {
        self.pins = lights;
    }
}

/// The chip's end of the line.
#[derive(Default)]
struct Uart {
    came: VecDeque<u8>,
    goes: VecDeque<u8>,
}

impl Line for Uart {
    fn take(&mut self, into: &mut [u8]) -> usize {
        let count = into.len().min(self.came.len());
        for (to, byte) in into.iter_mut().zip(self.came.drain(..count)) {
            *to = byte;
        }
        count
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        let count = bytes.len().min(HOLDS - self.goes.len());
        self.goes.extend(&bytes[..count]);
        count
    }
}

/// The brain: its parts, a turn each in every round, as its partitions have them.
struct Brain {
    panel: Panel,
    guard: Guard,
    apps: Apps,
    canvas: Canvas,
    order: Order,
    shown: Shown,
    asked: Option<(App, u32, Aims)>,
    ear: Ear,
    heard: Option<Message>,
    /// What it has to send, and what it sent last.
    goes: VecDeque<u8>,
    said: Option<Message>,
    hung: Option<Part>,
    /// Its power is cut.
    off: bool,
}

impl Brain {
    fn new() -> Self {
        let guard = Guard::new(KINDS, 77);
        Self {
            panel: Panel::new(),
            shown: guard.shown(),
            guard,
            apps: Apps::new(),
            canvas: Canvas::EMPTY,
            order: Order {
                beat: 0,
                want: Want::Stop,
                says: Says::default(),
            },
            asked: None,
            ear: Ear::new(),
            heard: None,
            goes: VecDeque::new(),
            said: None,
            hung: None,
            off: false,
        }
    }

    fn round(&mut self, now: u64, keys: &[u8]) {
        self.said = None;
        if self.off {
            return;
        }
        if self.hung != Some(Part::Panel) {
            for key in keys {
                self.panel.key(now, Ok(*key), &self.shown);
            }
            self.order = self.panel.turn(now, &self.shown);
        }
        if self.hung != Some(Part::Guard) {
            self.guard
                .look(now, self.heard.take().as_ref(), &self.order);
            if let Some((app, press, aims)) = self.asked.take() {
                let _ = self.guard.ask(app, press, &aims);
            }
            let says = self.guard.say();
            self.goes.extend(wire(&says));
            self.said = Some(says);
            self.shown = self.guard.shown();
        }
        if self.hung != Some(Part::App)
            && let Some((app, press)) = self.shown.live
        {
            let look = Look {
                press: Some(press),
                running: self.shown.open,
                readings: self.shown.readings,
                things: self.shown.things,
                wheel: self.panel.wheel(),
                more: 0,
                next: 0,
            };
            let asks = self.apps.turn(app, &look, None, &mut self.canvas);
            self.asked = asks.map(|aims| (app, press, aims));
        }
    }

    fn screen(&self) -> String {
        let mut screen = Screen::new();
        self.panel.draw(&self.shown, &self.canvas, &mut screen);
        let rows = screen.rows().iter();
        rows.map(|row| String::from_utf8_lossy(row).into_owned() + "\n")
            .collect()
    }
}

fn wire(message: &Message) -> Vec<u8> {
    let (mut frame, mut out) = ([0; FRAME], [0; LINE]);
    let long = message.write(&mut frame);
    let long = put(&frame[..long], &mut out).unwrap();
    out[..long].to_vec()
}

/// The two of them, and the wires between.
struct Bench {
    /// In nanoseconds, of the world's own time.
    at: u64,
    brain: Brain,
    pico: Pico,
    uart: Uart,
    /// The program, unless the watchdog has turned the chip off.
    runs: Option<Controller>,
    hung: bool,
    /// It takes this many times [`TURN`] for a turn.
    slow: u64,
    /// The serial line's three wires are cut. The dock's one wire is not one of them.
    cut: bool,
    /// What the last Status said.
    said: Option<Said>,
    /// How far along the byte on its way each way is.
    along: u64,
    keys: Vec<u8>,
    /// When a light last had power, and which have it now.
    lit: Option<u64>,
}

impl Bench {
    /// Everything just powered up and plugged in.
    fn new(ring: u32) -> Self {
        let mut pico = Pico {
            time: 0,
            crystal: 10,
            clock: None,
            count: 0,
            stuck: None,
            ring,
            cycles: 0,
            watchdog: true,
            pins: Lights::default(),
            button: false,
            open: false,
            pressed: false,
            opened: false,
        };
        Self {
            at: 0,
            brain: Brain::new(),
            uart: Uart::default(),
            runs: Some(Controller::new(1_000, &mut pico)),
            pico,
            hung: false,
            slow: 1,
            cut: false,
            said: None,
            along: 0,
            keys: Vec::new(),
            lit: None,
        }
    }

    /// The same, a second into a run a person started, with both lights on.
    fn running(ring: u32) -> Self {
        let mut bench = Self::new(ring);
        bench.goes(1_200);
        assert_eq!(bench.lit, None, "nobody started anything");
        assert_eq!(
            bench.brain.shown.place,
            Place::Ready,
            "{}",
            bench.brain.screen()
        );
        bench.keys.push(b'\r');
        bench.goes(1_000);
        assert_eq!(
            bench.brain.shown.place,
            Place::Live,
            "{}",
            bench.brain.screen()
        );
        let both = Lights {
            carriage: true,
            pump: true,
        };
        assert_eq!(bench.lights(), both);
        bench
    }

    /// What has power: a pin that is on, unless the button is in, which cuts what they share.
    fn lights(&self) -> Lights {
        match self.pico.button {
            true => Lights::default(),
            false => self.pico.pins,
        }
    }

    fn goes(&mut self, ms: u64) {
        self.goes_on(ms * MS / TURN);
    }

    /// So many turns of the program's.
    fn goes_on(&mut self, turns: u64) {
        for _ in 0..turns {
            self.step();
        }
    }

    /// As long as one turn of the program's.
    fn step(&mut self) {
        let round = ROUND * MS;
        if self.at.is_multiple_of(round) {
            let keys = std::mem::take(&mut self.keys);
            self.brain.round(self.at / MS, &keys);
        }
        self.at += TURN;

        // A byte takes ten bits' time. With both ways as fast, one count does for both.
        self.along += TURN * u64::from(BAUD);
        let byte = 10 * 1_000 * MS;
        while self.along >= byte {
            self.along -= byte;
            if let Some(byte) = self.brain.goes.pop_front()
                && !self.cut
                && self.uart.came.len() < HOLDS
            {
                self.uart.came.push_back(byte);
            }
            let sends = self.at % round < LISTENS && !self.cut && !self.brain.off;
            if sends
                && let Some(byte) = self.uart.goes.pop_front()
                && let Some(frame) = self.brain.ear.take(byte)
                && let Ok(message) = Message::read(frame)
            {
                if let Message::Status { said, .. } = message {
                    self.said = Some(said);
                }
                self.brain.heard = Some(message);
            }
        }

        // The watchdog, which needs neither the program nor the crystal.
        self.pico.cycles += TURN * u64::from(self.pico.ring);
        let counts = self.pico.cycles / 1_000_000 / u64::from(CYCLES);
        if self.pico.watchdog && counts >= u64::from(COUNTS) {
            self.pico.pins = Lights::default();
            self.runs = None;
        }

        let Pico { crystal, clock, .. } = self.pico;
        self.pico.time += TURN * clock.unwrap_or(crystal) / 10;
        self.pico.count = self.pico.count.saturating_sub(TURN * crystal / 10);
        let turns = self.at.is_multiple_of(self.slow * TURN);
        if let Some(controller) = self.runs.as_mut().filter(|_| turns && !self.hung) {
            controller.turn(&mut self.uart, &mut self.pico);
        }
        if self.lights() != Lights::default() {
            self.lit = Some(self.at);
        }
    }

    /// How long a light still has power for after `fails`, in microseconds, looked at for a second.
    fn dark_after(&mut self, fails: impl FnOnce(&mut Self)) -> u64 {
        let from = self.at;
        fails(self);
        self.goes(1_000);
        self.lit.unwrap().saturating_sub(from) / 1_000
    }
}

/// For the ring at each of its speeds, and for a failure at ten moments of the brain's round and of
/// the millisecond between two looks at the clocks, how long the lights stay on after it at the
/// most, in microseconds.
fn longest(fails: impl Fn(&mut Bench) + Sync) -> u64 {
    let after = |ring: u32, into: u64| {
        let mut bench = Bench::running(ring);
        bench.goes_on(into);
        let after = bench.dark_after(&fails);
        assert_eq!(bench.lights(), Lights::default());
        after
    };
    std::thread::scope(|all| {
        let mut each = Vec::new();
        for ring in RINGS {
            for into in [0, 9, 55, 104, 163, 262, 322, 419, 481, 597] {
                each.push(all.spawn(move || after(ring, into)));
            }
        }
        let each = each.into_iter().map(|one| one.join().unwrap());
        each.max().unwrap()
    })
}

/// A turn of the program's, in microseconds, and one more in which it was seen.
const TURNS: u64 = 2 * TURN / 1_000;

#[test]
fn a_person_starts_it_and_a_key_stops_it() {
    let mut bench = Bench::running(11_000);
    assert!(bench.brain.screen().contains("carriage"));
    let said = bench.said.unwrap();
    assert!(said.run && !said.still, "{said:?}");
    let round = ROUND * 1_000;
    let after = bench.dark_after(|bench| bench.keys.push(b' '));
    assert!(after <= 2 * round, "{after}");
    assert_eq!(bench.brain.shown.why, Some(Why::Key));
    assert_eq!(bench.brain.shown.place, Place::Ready);
    let said = bench.said.unwrap();
    assert!(!said.run && said.still, "{said:?}");
}

/// The chip holds 32 bytes of what comes, and the line brings that many in 213 microseconds.
#[test]
fn a_program_that_takes_200_microseconds_for_a_turn_keeps_up() {
    let mut bench = Bench::running(11_000);
    bench.slow = 10;
    for _ in 0..500 {
        bench.goes(10);
        assert_eq!(
            bench.brain.shown.place,
            Place::Live,
            "{}",
            bench.brain.screen()
        );
    }
    assert!(bench.lights().carriage);
    let after = bench.dark_after(|bench| bench.keys.push(b' '));
    assert!(after <= 2 * ROUND * 1_000, "{after}");
}

/// 12.3 mm at 20 mm a second, and whatever each look is apart.
#[test]
fn the_carriage_s_light_is_on_for_as_long_as_its_way_takes() {
    let aims = |to: i32, pump: i32| {
        let carriage = Aim {
            to,
            fastest: 20_000,
        };
        let pump = Aim {
            to: pump,
            fastest: 0,
        };
        Aims::of(&[carriage, pump]).unwrap()
    };
    for (to, passed) in [(162_300, 1), (137_700, 1), (162_300, 3), (137_700, 5)] {
        let mut slider = Slider::new();
        let mut lit = 0;
        while slider.goes(passed, Some(&aims(to, 0))).carriage {
            lit += passed;
            assert!(lit < 2_000 && !slider.still());
        }
        // Off in the look in which it arrives.
        assert_eq!(lit, 615 - passed);
        assert_eq!(slider.readings().list(), [to, 0, 0]);
        assert!(slider.still());
    }

    // The pump's pressure comes and goes, and it is off before that has gone.
    let mut slider = Slider::new();
    for _ in 0..3_000 {
        assert!(slider.goes(1, Some(&aims(150_000, 500))).pump);
    }
    let pressure = |slider: &Slider| slider.readings().list()[2];
    assert!((24_000..=25_000).contains(&pressure(&slider)));
    assert_eq!(slider.goes(1, None), Lights::default());
    assert!(slider.still() && pressure(&slider) > 20_000);
    slider.goes(5_000, None);
    assert_eq!(pressure(&slider), 0);
}

#[test]
fn a_whole_way_along_the_rail_and_back() {
    let mut bench = Bench::running(11_000);
    let (mut both, mut alone) = (0, 0);
    for _ in 0..2 {
        bench.keys.push(ON);
    }
    for _ in 0..8_000 {
        bench.goes(1);
        match bench.lights() {
            Lights {
                carriage: true,
                pump: true,
            } => both += 1,
            Lights { carriage: true, .. } => alone += 1,
            _ => {}
        }
        assert_eq!(
            bench.brain.shown.place,
            Place::Live,
            "{}",
            bench.brain.screen()
        );
    }
    // Out with the pump on, and back with it off.
    assert!(both > 2_000 && alone > 2_000, "{both} {alone}");
}

#[test]
fn the_plug_pulled_for_a_moment_turns_the_lights_off_at_once() {
    let after = longest(|bench| bench.pico.open = true);
    assert!(after <= TURNS, "{after}");
    // Pulled and back again between two looks, with the targets still coming.
    let after = longest(|bench| bench.pico.opened = true);
    assert!(after <= TURNS, "{after}");
}

#[test]
fn the_button_cuts_the_lights_with_no_program_in_the_way() {
    let after = longest(|bench| bench.pico.button = true);
    assert_eq!(after, 0);
    let after = longest(|bench| {
        bench.pico.button = true;
        (bench.hung, bench.pico.watchdog) = (true, false);
    });
    assert_eq!(after, 0, "with the program and the watchdog both dead");

    // And let go again, it starts nothing.
    let mut bench = Bench::running(11_000);
    bench.dark_after(|bench| (bench.pico.button, bench.pico.pressed) = (true, true));
    let after = bench.dark_after(|bench| bench.pico.button = false);
    assert_eq!(after, 0);
    assert_eq!(bench.brain.shown.why, Some(Why::Machine(Ended::Button)));
}

#[test]
fn with_the_line_cut_or_the_brain_dead_the_last_target_runs_out() {
    // What the brain's file for the slider says a target holds for.
    let holds = 1_000 * u64::from(KINDS[0].hold);
    let cut = longest(|bench| bench.cut = true);
    let dead = longest(|bench| bench.brain.off = true);
    for after in [cut, dead] {
        assert!(after <= holds + TURNS, "{after}");
        assert!(
            after > holds - 2 * 1_000 * ROUND,
            "{after}: something else ended it"
        );
    }
}

#[test]
fn with_a_part_of_the_brain_hung_the_lights_go_off() {
    for part in [Part::Panel, Part::Guard, Part::App] {
        let after = longest(|bench| bench.brain.hung = Some(part));
        assert!(after <= 124_000, "{part:?}: {after}");
        assert!(after > 50_000, "{part:?}: {after}: it wasn't on");
    }
}

/// The three ways the program can stop looking at the watchdog.
#[test]
fn with_the_program_hung_or_its_clock_stopped_the_watchdog_turns_the_lights_off() {
    let ways: [(&str, Fails); 3] = [
        ("the program hangs", |bench| bench.hung = true),
        ("the crystal stops, and the program with it", |bench| {
            (bench.pico.crystal, bench.hung) = (0, true);
        }),
        ("the time stands still", |bench| bench.pico.clock = Some(0)),
    ];
    for (way, fails) in ways {
        let after = longest(fails);
        assert!(after <= u64::from(LONGEST) + TURNS, "{way}: {after}");

        // Its control: with no watchdog the lights stay on.
        let mut bench = Bench::running(11_000);
        bench.pico.watchdog = false;
        let after = bench.dark_after(fails);
        assert!(after > 900_000, "{way}, and no watchdog: {after}");
    }
}

#[test]
fn with_the_watchdog_s_clock_stopped_the_program_turns_the_lights_off() {
    let ways: [(&str, Fails); 2] = [
        ("the ring stops", |bench| bench.pico.ring = 0),
        ("the watchdog is off", |bench| bench.pico.watchdog = false),
    ];
    for (way, fails) in ways {
        // One that stops just before a look has counted enough for it, and is seen in the next.
        let after = longest(fails);
        assert!(after <= 2 * (SETS + TURNS), "{way}: {after}");
    }
    let mut bench = Bench::running(11_000);
    bench.dark_after(|bench| bench.pico.ring = 0);
    assert!(bench.brain.shown.fault, "{}", bench.brain.screen());
    // The ring goes again, and a person tries to start it. It stays a fault.
    bench.pico.ring = 11_000;
    let after = bench.dark_after(|bench| bench.keys.push(b'\r'));
    assert_eq!(after, 0);
    assert!(bench.brain.shown.fault);
}

/// The PLL may go on without the crystal, at any speed, and the program with it. What the crystal's
/// count reads then is not known, so it is tried with each of the two it can read.
#[test]
fn with_the_crystal_stopped_and_the_program_going_on_the_lights_go_off() {
    let tried = |clock: u64, stuck: Option<bool>| {
        let after = longest(|bench| {
            (bench.pico.crystal, bench.pico.clock) = (0, Some(clock));
            bench.pico.stuck = stuck;
            // A slower clock makes slower turns.
            bench.slow = 10 / clock.min(10);
        });
        // Three looks by its own clock at the most, or the watchdog before that.
        let looks = 3 * (SETS + TURNS) * 10 / clock;
        let most = looks.min(u64::from(LONGEST)) + 10 * TURNS;
        assert!(after <= most.min(21_000), "{clock} {stuck:?}: {after}");
    };
    for clock in [1, 2, 3, 5, 7, 9, 10, 11, 15, 20, 30, 60] {
        for stuck in [None, Some(false), Some(true)] {
            tried(clock, stuck);
        }
    }
}

/// The program's clock, held to the crystal: with the crystal right, one that is wrong by more than
/// this is found out.
#[test]
fn a_program_s_clock_a_fifth_too_fast_or_four_tenths_too_slow_is_found_out() {
    for clock in [1, 2, 4, 6, 12, 15, 20, 50, 60] {
        let after = longest(|bench| bench.pico.clock = Some(clock));
        let looks = 3 * (SETS + TURNS) * 10 / clock;
        assert!(after <= looks, "{clock}: {after}");
    }
    // One less wrong passes, and with the brain dead the last target drives for that much longer.
    let mut bench = Bench::running(11_000);
    bench.pico.clock = Some(7);
    let after = bench.dark_after(|bench| bench.brain.off = true);
    assert!((120_000..=145_000).contains(&after), "{after}");
}

/// The crystal itself is held only to the ring, whose range is five times wide.
#[test]
fn a_crystal_six_times_too_fast_or_ten_times_too_slow_is_found_out() {
    let after = longest(|bench| bench.pico.crystal = 60);
    assert!(after <= 2 * (SETS + TURNS), "{after}");
    let after = longest(|bench| bench.pico.crystal = 1);
    assert!(after <= 20 * (SETS + TURNS), "{after}");

    // One five times too slow, with the ring at its slowest: nobody notices, and with the brain
    // dead the last target drives for five times as long.
    let mut bench = Bench::running(RING[0]);
    bench.pico.crystal = 2;
    let after = bench.dark_after(|bench| bench.brain.off = true);
    assert!((400_000..=510_000).contains(&after), "{after}");
}

#[test]
fn the_ring_may_be_anywhere_in_its_range_and_the_program_as_slow_as_three_milliseconds() {
    for ring in [RING[0], 5_000, 8_000, 11_000, 15_000, 20_000, RING[1]] {
        for passed in SETS..=3_000 {
            let counted = passed * u64::from(ring) / 1_000 / u64::from(CYCLES);
            let counted = u32::try_from(counted).unwrap();
            assert!(counted < COUNTS, "the watchdog would have ended it");
            assert!(fit(passed, counted), "{ring} {passed}");
        }
    }
    for passed in [1_000, 2_000, 3_000] {
        assert!(!fit(passed, 0));
        let counted = |ring: u64| u32::try_from(passed * ring / 1_000 / 11).unwrap();
        assert!(!fit(passed, counted(4_400)));
        assert!(!fit(passed, counted(24_300)));
    }
}

/// Everything a person's hands and a bad line can do, at any time. A light has power only after a
/// person started a run, with neither the button nor the plug touched since, and only while a
/// target the brain sent can hold.
#[test]
fn whatever_the_hands_and_the_line_do_the_lights_are_on_only_in_a_run() {
    let mut random = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |below: u64| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        random % below
    };
    let mut bench = Bench::new(11_000);
    let (mut started, mut target): (Option<u64>, Option<u64>) = (None, None);
    let (mut lit, mut starts) = (0_u64, 0);
    let holds = MS * u64::from(KINDS[0].hold);
    for _ in 0..3_000_000 {
        match next(200_000) {
            0..=9 => bench.keys.push(b'\r'),
            10 => bench.keys.push(b' '),
            11 | 12 => (bench.pico.button, bench.pico.pressed) = (true, true),
            13..=29 => bench.pico.button = false,
            30 => bench.pico.opened = true,
            31 => (bench.pico.open, bench.pico.opened) = (true, true),
            32..=49 => bench.pico.open = false,
            50 => bench.cut = true,
            51..=69 => bench.cut = false,
            70..=139 => {
                let at = usize::try_from(next(32)).unwrap();
                if let Some(byte) = bench.uart.came.get_mut(at) {
                    *byte ^= 1 << next(8);
                }
            }
            140..=149 => bench.uart.came.extend([0, 5, 1, 2, 3, 4, 0]),
            _ => {}
        }
        if bench.pico.button || bench.pico.open || bench.pico.opened {
            started = None;
        }
        bench.step();
        match bench.brain.said.take() {
            Some(Message::Start { .. }) => {
                (started, target) = (Some(bench.at), None);
                starts += 1;
            }
            Some(Message::Target { .. }) => target = Some(bench.at),
            _ => {}
        }
        if bench.lights() != Lights::default() {
            lit += 1;
            assert!(started.is_some(), "lit with no run at {}", bench.at);
            // It leaves in the brain's round and is heard at most a round later.
            let since = bench.at - target.expect("lit before a target");
            assert!(
                since <= holds + ROUND * MS,
                "lit {since} after the last target"
            );
        }
    }
    assert!(
        starts > 20 && lit > 100_000,
        "{starts} starts, lit for {lit}"
    );
}

/// Every power-up gives the brain another number, so what was said before one is refused after it.
#[test]
fn a_number_of_its_own_tells_one_power_up_from_the_next() {
    let quiet = || Bench::new(11_000).pico;
    let answer = |number: u32, says: &[Message]| -> Message {
        let (mut chip, mut line) = (quiet(), Uart::default());
        let mut controller = Controller::new(number, &mut chip);
        let mut ear = Ear::new();
        let mut last = None;
        for message in says {
            for piece in wire(message).chunks(PIECE) {
                line.came.extend(piece);
                controller.turn(&mut line, &mut chip);
            }
            for _ in 0..40 {
                for byte in line.goes.drain(..) {
                    if let Some(frame) = ear.take(byte) {
                        last = Some(Message::read(frame).unwrap());
                    }
                }
                controller.turn(&mut line, &mut chip);
            }
        }
        last.unwrap()
    };
    let who = Message::Who { brain: 5 };
    let Message::Hello {
        kind,
        serial,
        machine,
        ..
    } = answer(300, &[who])
    else {
        panic!("no Hello");
    };
    assert_eq!((kind, serial, machine), (slider::KIND, slider::SERIAL, 301));
    let start = Message::Start {
        head: Head {
            brain: 5,
            machine,
            kind,
            serial,
            count: 1,
        },
        hold: 100,
    };
    let run = |number: u32| match answer(number, &[who, start]) {
        Message::Status { said, .. } => said.run,
        other => panic!("{other:?}"),
    };
    assert!(run(300));
    assert!(!run(9_000), "a Start from before this power-up began a run");
}

#[test]
fn the_watchdog_s_times_are_what_the_plan_says() {
    assert_eq!((COUNTS, LONGEST), (8_727, 20_868));
    let shortest = COUNTS * u32::from(CYCLES) / (RING[1] / 1_000);
    assert_eq!(format!("{shortest}"), "3999");
}
