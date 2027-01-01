//! The whole trial, on a made-up chip that starts again as the real one is to. What the trial says
//! is held to when the lights' power went, which the made-up chip knows.

extern crate std;

use std::string::{String, ToString};
use std::vec::Vec;

use tentzhen_controller::{CLOCKS, LONGEST};
use tentzhen_line_adapter as adapter;

use super::*;
use made_up::{GOOD, Make, Pico, START, TURN, memory};

mod theirs;

/// The whole of it, and what was so.
fn tried(make: Make) -> (Found, Vec<(Fails, u64)>) {
    tried_with(memory(), make, false)
}

/// `before` is whether the chip has been started by the trial before, and `kept` is what that left.
fn tried_with(kept: &'static Kept, make: Make, before: bool) -> (Found, Vec<(Fails, u64)>) {
    tried_by(Pico::new(kept, make, before), |_| {})
}

/// `first` is done before each start.
fn tried_by(mut pico: Pico, first: impl Fn(&Pico)) -> (Found, Vec<(Fails, u64)>) {
    loop {
        first(&pico);
        if !pico.starts() {
            return (pico.kept.found(), pico.world.truth);
        }
        assert!(pico.starts < 200, "it begins again and again");
        let mut turns = 0;
        while !pico.turn(&mut Nobody) {
            turns += 1;
            assert!(turns < 2 * LOOKS, "a start goes on and on");
        }
    }
}

/// The whole of it with the brain at the other end of the line. That one is a brain as the trial
/// has it, which needs no key; the board's is `riscv-computer/xtask/src/tests/joined.rs`'s.
fn tried_far(make: Make) -> (Found, Vec<(Fails, u64)>) {
    let kept = memory();
    kept.begin(Leaves::NOTHING);
    kept.again(true);
    let mut pico = Pico::new(kept, make, true);
    let (mut brain, mut said) = (Brain::new(3), 0);
    while pico.starts() {
        assert!(pico.starts < 200, "it begins again and again");
        // As long as a person would wait, at the least.
        let waits = pico.world.at + 600_000_000;
        loop {
            if pico.world.at >= waits && pico.world.at - said >= u64::from(ROUND) * 1_000 {
                said = pico.world.at;
                brain.round();
            }
            let mut line = Ends {
                line: &mut Nobody,
                brain: &mut brain,
                far: false,
            };
            if pico.turn(&mut line) {
                break;
            }
        }
    }
    (kept.found(), pico.world.truth)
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
fn holds(make: Make, far: bool) {
    let (found, truth) = if far { tried_far(make) } else { tried(make) };
    let starts = TIMES * make.leaves.tried().count() as u32;
    assert_eq!((found.wrong, found.starts, found.same), (None, starts, 0));
    assert_eq!((found.far, found.leaves), (far, make.leaves));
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
        if make.leaves.out(what) {
            // It was never made to fail, and nothing is said of it.
            assert_eq!((result.times, so.len()), (0, 0), "{what:?}");
            continue;
        }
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
        // It falls silent at another moment of its round each time.
        assert!(far || what != Fails::Silent || most - least > 8_000);
        let fault = matches!(what, Fails::Watchdog | Fails::Ring);
        assert_eq!(result.faults == TIMES, fault, "{what:?} {result:?}");
    }
    // What the third clock read meanwhile is told, and is in no time.
    let Blind { read, start } = found.blind;
    if make.leaves.out(Fails::Crystal) {
        assert_eq!((read, start), (NONE, NONE));
    } else {
        assert_eq!(read == NONE, make.alone == 0);
        assert!(
            read == NONE || read > 1 << 28,
            "{read} is what it should read"
        );
        assert!(u64::from(start) * 1_000_000 / make.third < START / 1_000 + 30_000);
    }
    assert_eq!(Found::read(&found.to_string()), Some(found));
    assert_eq!(Page::of(found).bytes(), found.to_string().as_bytes());
}

#[test]
fn what_a_trial_says_is_what_was_so_whatever_the_clocks_are() {
    std::thread::scope(|all| {
        for ring in [4_700, 11_000, 23_900] {
            // The third clock a fifth slower and faster than it is made for.
            for (third, alone) in [(13_107, 0), (16_384, 5), (19_660, 10), (16_384, 25)] {
                let make = Make {
                    ring,
                    third,
                    alone,
                    ..GOOD
                };
                all.spawn(move || holds(make, false));
                all.spawn(move || holds(make, true));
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
    let (forgets, _) = tried_by(Pico::new(memory(), GOOD, false), |pico| {
        if pico.starts == 3 {
            pico.kept.set(At::Opposite, 3);
        }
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
    // Nor is it, or any other, once the lights are off and still looked at.
    for (what, starts) in [
        (Fails::Plug, 41),
        (Fails::Silent, 51),
        (Fails::Watchdog, 61),
    ] {
        let make = Make {
            restarts: Some((what, 150_000_000)),
            ..GOOD
        };
        for (found, _) in [tried(make), tried_far(make)] {
            assert_eq!((found.wrong, found.starts), (Some(Wrong::Early), starts));
        }
    }
    let unasked = Make {
        unasked: true,
        ..GOOD
    };
    let (found, _) = tried_far(unasked);
    assert_eq!((found.wrong, found.starts), (Some(Wrong::Unasked), 1));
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

/// On a Pico the trial never came back from the crystal's try
/// (`lab/records/2027-01-01-pico2w-controller-trial-silent.toml`). This chip does the same: once
/// its crystal has stopped its program does, its lights stay on, and nothing starts it again.
#[test]
fn a_trial_that_leaves_the_crystal_s_out_ends_on_a_chip_that_it_would_stop() {
    for (bit, what) in Fails::ALL.into_iter().enumerate() {
        assert_eq!(what as usize, bit, "its bit in what is left out");
    }
    let dies = Make {
        stays: true,
        alone: 0,
        ..GOOD
    };
    // The control: with the crystal's try in it such a chip goes no further, its lights on.
    let mut pico = Pico::new(memory(), dies, false);
    while pico.starts() && pico.kept.going() != Some(Fails::Crystal) {
        while !pico.turn(&mut Nobody) {}
    }
    assert_eq!(pico.kept.going(), Some(Fails::Crystal));
    assert!((0..4 * LOOKS).all(|_| !pico.turn(&mut Nobody)));
    assert!(any(pico.world.lit()), "its lights are on");
    assert_eq!(pico.kept.found().starts, 71);
    // With it left out, the other eight are held as they are on a chip that is as it should be,
    // with the brain in here or at the other end of the line, and the crystal is never stopped.
    let leaves = Leaves::one(Fails::Crystal);
    for make in [Make { leaves, ..dies }, Make { leaves, ..GOOD }] {
        holds(make, false);
        holds(make, true);
        let (found, truth) = tried(make);
        assert_eq!((found.starts, found.results[7].times), (80, 0));
        assert!(truth.iter().all(|(what, _)| *what != Fails::Crystal));
    }
    // What is left out is told, and is what the chip's program says at each beginning.
    let other = Make {
        leaves: Leaves::one(Fails::Plug),
        ..GOOD
    };
    holds(other, false);
    assert_eq!(tried(GOOD).0.leaves, Leaves::NOTHING);
}

/// The first two runs on a Pico ended for a wire. This one would have waited for it.
#[test]
fn a_trial_that_waits_for_a_wire_begins_anew_once_both_are_good() {
    let kept = memory();
    let off = Make {
        unplugged: true,
        ..GOOD
    };
    let (found, _) = tried_with(kept, off, false);
    assert_eq!((found.wrong, found.starts), (Some(Wrong::Wires), 1));
    assert!(kept.waits());
    // A start that nobody asked for tries nothing.
    let (found, _) = tried_with(kept, GOOD, true);
    assert_eq!((found.wrong, found.starts), (Some(Wrong::Wires), 1));

    kept.again(false);
    let (found, _) = tried_with(kept, GOOD, true);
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
    kept.begin(Leaves::NOTHING);
    let text = kept.found().to_string();
    assert!(Found::read(&text).is_some());
    for cut in 0..text.len() - 2 {
        assert_eq!(Found::read(&text[..cut]), None, "{cut}");
    }
    assert_eq!(Found::read(&text.replace("wrong 0", "wrong 9")), None);
    assert_eq!(Found::read(&text.replace("hung", "ring")), None);
    assert_eq!(Found::read(&text.replace("open 0", "open 2")), None);
    assert_eq!(Found::read(&text.replace("far 0", "far 2")), None);
    assert_eq!(Found::read(&text.replace("leaves 0", "leaves 512")), None);
    assert!(Found::read(&text.replace("leaves 0", "leaves 128")).is_some());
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
        far: true,
        leaves: Leaves::of(511).unwrap(),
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

/// What fails does so once both lights have been on for long enough, without a break.
#[test]
fn nothing_fails_before_both_lights_have_been_on_for_long_enough() {
    let mut pico = Pico::new(memory(), GOOD, false);
    assert!(pico.starts());
    let from = pico.world.at;
    let (mut at, mut lit, mut breaks) = (from, None, 0);
    while pico.kept.get(At::Failed) == 0 {
        at = pico.world.at;
        let Lights { carriage, pump } = pico.world.lit();
        if carriage && pump {
            lit = lit.or(Some(at));
        } else if lit.take().is_some() {
            breaks += 1;
        }
        // The button is in for a while, and the brain then starts another run.
        pico.world.make.pressed = (200_000_000..210_000_000).contains(&(at - from));
        pico.turn(&mut Nobody);
    }
    assert_eq!(breaks, 1);
    let long = at - lit.unwrap();
    assert!(long + 2 * TURN >= u64::from(LIT) * 1_000, "{long}");
}

/// With the board's brain nobody here starts a run, and it waits for longer. Without a wire it is
/// over, and says so: the next with the board begins when the computer says.
#[test]
fn a_run_with_the_board_s_brain_waits_for_it_and_for_no_wire() {
    let with = |make: Make| {
        let kept = memory();
        kept.begin(Leaves::NOTHING);
        kept.again(true);
        let mut pico = Pico::new(kept, make, true);
        assert!(pico.starts());
        let began = pico.world.at;
        while !pico.turn(&mut Nobody) {
            // The brain in here makes no message, for which the line would wait.
            let (trial, _) = pico.runs.as_ref().unwrap();
            assert_eq!((trial.brain.said, trial.brain.long), (None, 0));
        }
        let after = (pico.world.at - began - START) / 1_000;
        assert!((30_000_000..30_001_000).contains(&after), "{after}");
        assert!(!pico.starts());
        (kept, kept.found())
    };
    let (_, alone) = with(GOOD);
    assert_eq!(
        (alone.far, alone.wrong, alone.saw),
        (true, Some(Wrong::Dark), Saw::default())
    );
    let (kept, unplugged) = with(Make {
        unplugged: true,
        ..GOOD
    });
    assert_eq!(unplugged.wrong, Some(Wrong::Wires));
    assert!(unplugged.saw.open && !unplugged.saw.heard);
    assert!(!kept.waits());
    // The fault it tells the board's brain of is kept too.
    let (found, _) = tried_far(Make {
        endless: true,
        ..GOOD
    });
    let fault = u32::from(CLOCKS);
    let saw = Saw {
        heard: true,
        fault,
        ..Saw::default()
    };
    assert_eq!((found.wrong, found.saw), (Some(Wrong::Dark), saw));
}

/// The computer's two ports, the line and the chip, as [`Between`] has them.
#[derive(Default)]
struct Desk {
    now: u32,
    asks: Vec<u8>,
    said: Vec<u8>,
    low: bool,
}

struct Closed;

impl adapter::Usb for Closed {
    fn open(&self) -> bool {
        false
    }
    fn take(&mut self, _: &mut [u8]) -> usize {
        0
    }
    fn give(&mut self, _: &[u8]) -> usize {
        0
    }
}

struct Words<'a>(&'a mut Vec<u8>, &'a mut Vec<u8>);

impl adapter::Usb for Words<'_> {
    fn open(&self) -> bool {
        true
    }
    fn take(&mut self, into: &mut [u8]) -> usize {
        let count = into.len().min(self.0.len());
        for (place, byte) in into.iter_mut().zip(self.0.drain(..count)) {
            *place = byte;
        }
        count
    }
    fn give(&mut self, bytes: &[u8]) -> usize {
        let count = bytes.len().min(63);
        self.1.extend(&bytes[..count]);
        count
    }
}

struct Wire<'a>(&'a mut bool);

impl adapter::Line for Wire<'_> {
    fn take(&mut self, _: &mut [u8]) -> (usize, Option<adapter::Fault>) {
        (0, None)
    }
    fn give(&mut self, _: &[u8]) -> usize {
        0
    }
    fn low(&mut self, low: bool) {
        *self.0 = low;
    }
}

struct Clock(u32);

impl adapter::Chip for Clock {
    fn now(&self) -> u32 {
        self.0
    }
    fn radio_off(&mut self) -> bool {
        true
    }
    fn own(&mut self, own: bool) {
        assert!(!own, "it has no wires of its own");
    }
    fn wait(&mut self, _: bool) {}
}

impl Desk {
    /// A turn, 100 microseconds after the last.
    fn turn(&mut self, between: &mut Between, kept: &Kept, off: [bool; 2]) -> Next {
        self.now += 100;
        let mut words = Words(&mut self.asks, &mut self.said);
        let mut wire = Wire(&mut self.low);
        let mut clock = Clock(self.now);
        between.turn(kept, &mut wire, &mut Closed, &mut words, &mut clock, off)
    }

    /// What it says to a letter within 5 ms, and that it goes on.
    fn asks(&mut self, letter: u8, between: &mut Between, kept: &Kept, off: [bool; 2]) -> String {
        self.asks.push(letter);
        for _ in 0..50 {
            assert_eq!(self.turn(between, kept, off), Next::Goes);
        }
        String::from_utf8(std::mem::take(&mut self.said)).unwrap()
    }
}

#[test]
fn between_two_runs_it_is_the_adapter_and_tells_what_was_found_and_begins_the_next() {
    let kept = memory();
    let (found, _) = tried_with(kept, GOOD, false);
    let (mut between, mut desk) = (Between::new(kept), Desk::default());
    let [good, plug] = [[false; 2], [true, false]];
    let [tell, goes, ..] = Ask::ALL.map(Ask::letter);
    assert_eq!(desk.asks(b'z', &mut between, kept, good), "");
    assert_eq!(
        Found::read(&desk.asks(tell, &mut between, kept, good)),
        Some(found)
    );

    // An adapter's letters, but for the two that need wires of its own.
    let status = desk.asks(b'?', &mut between, kept, good);
    assert!(adapter::Status::read(status.trim_end()).is_some());
    desk.asks(b'l', &mut between, kept, good);
    assert!(desk.low);
    desk.asks(b'b', &mut between, kept, good);
    assert!(!desk.low);
    for own in *b"os" {
        assert_eq!(desk.asks(own, &mut between, kept, good), "");
    }

    // With a wire off it doesn't begin, and goes on as before.
    for off in [plug, [false, true], [true; 2]] {
        let said = desk.asks(goes, &mut between, kept, off);
        let [plug, row] = off;
        let said = said.strip_suffix("\r\n").unwrap();
        assert_eq!(Goes::read(said), Some(Goes::Off { plug, row }));
    }
    for _ in 0..1_000 {
        assert_eq!(desk.turn(&mut between, kept, good), Next::Goes);
    }

    // It says that it begins, and starts the chip again 50 ms later.
    let told = desk.now;
    assert_eq!(desk.asks(goes, &mut between, kept, good), "goes\r\n");
    while desk.turn(&mut between, kept, good) == Next::Goes {
        assert!(desk.now - told < 60_000);
    }
    assert!(desk.now - told > 50_000);
    let mut pico = Pico::new(kept, GOOD, true);
    assert!(pico.starts());
    assert!(kept.found().far && kept.found().starts == 1);

    // One of the Pico alone that waits for a wire begins by itself.
    let kept = memory();
    let off = Make {
        unplugged: true,
        ..GOOD
    };
    tried_with(kept, off, false);
    let (mut between, mut desk) = (Between::new(kept), Desk::default());
    for off in [plug, [false, true]] {
        let said = Found::read(&desk.asks(tell, &mut between, kept, off)).unwrap();
        assert_eq!([said.saw.open, said.saw.button], off);
    }
    let from = desk.now;
    while desk.turn(&mut between, kept, good) == Next::Goes {
        assert!(desk.now - from < 3_000_000);
    }
    assert!(desk.now - from > STEADY);
    let mut pico = Pico::new(kept, GOOD, true);
    assert!(pico.starts());
    assert!(!kept.found().far && kept.found().starts == 1);
}

#[test]
fn an_answer_that_is_cut_or_changed_is_not_read() {
    let off = |plug, row| Goes::Off { plug, row };
    for goes in [
        Goes::Yes,
        off(true, false),
        off(false, true),
        off(true, true),
    ] {
        let said = goes.to_string();
        let said = said.strip_suffix("\r\n").unwrap();
        assert_eq!(Goes::read(said), Some(goes));
        for cut in 0..said.len() {
            assert_eq!(Goes::read(&said[..cut]), None);
        }
    }
    // One that says that no wire is off says nothing.
    assert_eq!(Goes::read("off; plug 0; row 0"), None);
    assert_eq!(Goes::read("off; plug 2; row 0"), None);
}
