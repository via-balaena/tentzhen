//! The trial of what fails at the other end ([`crate::theirs`]), on the made-up chip, with a brain
//! at the other end of the line that does what a part of the board's brain would: it says Stop, or
//! falls silent for two seconds, once it has the word. A hand is the test's own. What the trial
//! says is held to when the lights' power went, which the made-up chip knows.
//!
//! The board's own brain, with its parts standing still, is
//! `riscv-computer/xtask/src/tests/stands.rs`'s.

use std::string::ToString;
use std::vec::Vec;

use tentzhen_dock::Ended;
use tentzhen_dock::brain::State;

use super::*;
use crate::theirs::{
    Came, FAR, GIVEN_UP, HAND_COMES_ON, HAND_GIVEN_UP, HAND_WATCHES, MIDDLE, NEVER, PULLS, STANDS,
    Since, Stood, TRIES, WATCHES, ended, far,
};

/// What the other end does in a try.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    /// The brain says Stop once it has the word, as its guard does when its panel stands still.
    Stops,
    /// It says nothing for two seconds from then, as when its guard stands still, and then goes on.
    Silent,
    /// The same, and then it begins a run again by itself, which no brain may.
    SilentAndBegins,
    /// It goes on as if it had no word.
    GoesOn,
    /// It goes on, with the pump off, and sends the carriage back to the middle of its rail, where
    /// both lights are off with the run still on. Then it goes out again, and says Stop once it is
    /// far for the second time.
    ThereAndBack,
    /// A hand pulls the plug's wire so long after both lights came on, and puts it back so long
    /// after that, in nanoseconds. With no second time it stays out.
    Pulls(u64, Option<u64>),
    /// No key is ever pressed.
    NoKey,
    /// After the word the carriage goes back to the middle with the pump off, and stays there:
    /// both lights off, the run on. The hand pulls 50 ms into that, and puts back 2 s after.
    DarkPull,
    /// The wire is out from the chip's start, and put back 0.3 s after; then as Pulls.
    OutFirst,
    /// The wire is out for 100 us, back for 100 us, out again, and back 2 s after.
    Bounce,
    /// The brain says Stop on the word, and the hand pulls 2 s after the lights came on.
    StopsThenPull,
}

/// What was so in a try, in nanoseconds of the made-up chip's time: when the brain had the word,
/// when the hand pulled, and when a pin last had power.
#[derive(Clone, Copy, Debug, Default)]
struct Was {
    word: Option<u64>,
    pulled: Option<u64>,
    powered: u64,
    /// When both lights were last off before the brain said Stop, and when it said so.
    dark: u64,
    off: Option<u64>,
}

const A_SECOND: u64 = 1_000_000_000;

/// The whole of it. `does` says what the other end does in each try, from 0.
fn goes_through(make: Make, does: impl Fn(u32) -> Does) -> (Stood, Vec<Was>, &'static Kept) {
    goes_through_from(0, make, does)
}

/// The same from the try `from` on. What was so is of those tries alone.
fn goes_through_from(
    from: u32,
    make: Make,
    does: impl Fn(u32) -> Does,
) -> (Stood, Vec<Was>, &'static Kept) {
    let kept = memory();
    kept.begin(over());
    match from {
        0 => kept.again_theirs(),
        _ => begun_at(kept, from),
    }
    let mut pico = Pico::new(kept, make, true);
    let mut all = Vec::new();
    while pico.starts() {
        let index = from + all.len() as u32;
        assert!(index < 2 * TRIES, "it begins again and again");
        let does = does(index);
        let mut brain = Brain::new(3 + index);
        let (mut said, mut began, mut silent) = (0, false, None);
        let mut was = Was::default();
        let (mut lit, mut back) = (None, None);
        let mut dark_since: Option<u64> = None;
        let mut put_back = false;
        if does == Does::OutFirst {
            pico.world.pulls(true);
        }
        let began_at = pico.world.at;
        // As long as a person would wait, at the least.
        let key = pico.world.at + 600_000_000;
        loop {
            let at = pico.world.at;
            let quiet = silent.is_some_and(|until| at < until);
            let due = at >= key && at - said >= u64::from(ROUND) * 1_000;
            if due && !quiet && does != Does::NoKey {
                said = at;
                let again = does == Does::SilentAndBegins && silent.is_some();
                match brain.end.state() {
                    State::Ready if !began || again => {
                        began = true;
                        let _ = brain.end.start(HOLDS);
                    }
                    State::Running => {
                        let back = does == Does::ThereAndBack;
                        let (to, level) = match was.word.map(|word| at - word) {
                            Some(_) if does == Does::DarkPull => (150_000, 0),
                            Some(since) if back && since < 2 * A_SECOND / 5 => (150_000, 0),
                            Some(_) if back => (290_000, 0),
                            _ => (290_000, 500),
                        };
                        let carriage = Aim {
                            to,
                            fastest: 100_000,
                        };
                        let pump = Aim {
                            to: level,
                            fastest: 0,
                        };
                        let aims = Aims::of(&[carriage, pump]).unwrap();
                        let _ = brain.end.target(HOLDS, aims);
                    }
                    _ => {}
                }
                let mut frame = [0; FRAME];
                let long = brain.end.say().write(&mut frame);
                let long = put(&frame[..long], &mut brain.goes).unwrap();
                (brain.gone, brain.long) = (0, long);
            }
            let mut line = Ends {
                line: &mut Nobody,
                brain: &mut brain,
                far: false,
            };
            if pico.turn(&mut line) {
                break;
            }
            let at = pico.world.at;
            let lights = pico.world.lit();
            if lit.is_none() && lights.carriage && lights.pump {
                lit = Some(at);
            }
            if was.word.is_none() && brain.far {
                was.word = Some(at);
                match does {
                    Does::Stops | Does::StopsThenPull => brain.end.stop(),
                    Does::Silent | Does::SilentAndBegins => silent = Some(at + 2 * A_SECOND),
                    _ => {}
                }
            }
            let lights = pico.world.lit();
            let dark = !lights.carriage && !lights.pump;
            if does == Does::ThereAndBack && lit.is_some() && was.off.is_none() && dark {
                was.dark = was.dark.max(at);
            }
            let late = |word: u64| at >= word + 11 * A_SECOND / 20;
            if does == Does::ThereAndBack && was.off.is_none() && was.word.is_some_and(late) {
                brain.end.stop();
                was.off = Some(at);
            }
            if does == Does::OutFirst && !put_back && at >= began_at + 300_000_000 {
                pico.world.pulls(false);
                put_back = true;
            }
            if does == Does::DarkPull {
                if lit.is_some() && was.word.is_some() && dark && was.pulled.is_none() {
                    let since = *dark_since.get_or_insert(at);
                    if at >= since + A_SECOND / 20 {
                        pico.world.pulls(true);
                        was.pulled = Some(at);
                        back = Some(at + 2 * A_SECOND);
                    }
                }
                if back.is_some_and(|back| at >= back) {
                    pico.world.pulls(false);
                    back = None;
                }
            }
            if let (Does::Bounce, Some(lit)) = (does, lit) {
                let t = at - lit;
                let out = (A_SECOND..A_SECOND + 100_000).contains(&t)
                    || (A_SECOND + 200_000..3 * A_SECOND).contains(&t);
                if out && was.pulled.is_none() {
                    was.pulled = Some(at);
                }
                pico.world.pulls(out);
            }
            let pulls = match does {
                Does::Pulls(after, puts_back) => Some((after, puts_back)),
                Does::OutFirst => Some((A_SECOND, Some(2 * A_SECOND))),
                Does::StopsThenPull => Some((2 * A_SECOND, Some(2 * A_SECOND))),
                _ => None,
            };
            if let (Some((after, puts_back)), Some(lit)) = (pulls, lit) {
                if was.pulled.is_none() && at >= lit + after {
                    pico.world.pulls(true);
                    was.pulled = Some(at);
                    back = puts_back.map(|long| at + long);
                }
                if back.is_some_and(|back| at >= back) {
                    pico.world.pulls(false);
                    back = None;
                }
            }
        }
        was.powered = pico.world.powered;
        // The wire is back by the next try, whatever the hand did.
        pico.world.pulls(false);
        all.push(was);
    }
    (Stood::of(kept), all, kept)
}

/// Begins the trial at the try `index`, as its first start would at the first: for a test that is
/// about the later tries alone.
fn begun_at(kept: &Kept, index: u32) {
    use crate::kept::{At, OURS};
    use crate::theirs::{MODE, STARTS, WORDS};
    kept.set(At::Again, 0);
    for at in OURS..OURS + WORDS {
        kept.put(at, 0);
    }
    kept.put(MODE, 1);
    kept.put(STARTS, index);
}

/// A trial of the Pico alone that is over, as there is one before this: it leaves everything out.
fn over() -> Leaves {
    Leaves::of((1 << Fails::ALL.len()) - 1).unwrap()
}

/// As the plan has the trial: the panel's part, the guard's, both, and then a hand.
fn as_planned(index: u32) -> Does {
    match index {
        0..10 => Does::Stops,
        10..STANDS => Does::Silent,
        _ => Does::Pulls(A_SECOND, Some(2 * A_SECOND)),
    }
}

/// Microseconds of the made-up chip's nanoseconds.
fn micros_of(nanos: u64) -> u32 {
    u32::try_from(nanos / 1_000).unwrap()
}

/// Every try is told as it was: the lights were on for no longer after the brain had the word, or
/// after the hand pulled, than the trial says, and the trial says no more than that by four turns
/// of the program's. Why the controller's run ended is its own word: a Stop, a target that ran out,
/// the wire. Nothing came on again, neither when the brain went on nor when the wire was put back.
/// What the other trial found is as it was.
#[test]
fn what_fails_at_the_other_end_is_timed_from_the_controller_s_own_word_or_its_wire() {
    let before = {
        let kept = memory();
        kept.begin(over());
        kept.found()
    };
    let (stood, was, kept) = goes_through(GOOD, as_planned);
    assert_eq!((stood.wrong, stood.starts, stood.same), (None, TRIES, 0));
    assert_eq!(was.len(), TRIES as usize);
    assert_eq!(kept.found(), before);
    assert!(
        stood.turn > 0 && stood.turn <= (TURN / 1_000) as u32,
        "{}",
        stood.turn
    );
    let turns = 4 * (TURN / 1_000) as u32;
    for (index, (came, was)) in (0..).zip(stood.begun().iter().zip(&was)) {
        let does = as_planned(index);
        let (since, from, why) = match does {
            Does::Stops => (Since::Word, was.word.unwrap(), Ended::Stop),
            Does::Silent => (Since::Word, was.word.unwrap(), Ended::RanOut),
            _ => (Since::Wire, was.pulled.unwrap(), Ended::Wire),
        };
        assert_eq!((came.since, came.ended), (since, ended(why)), "{index}");
        assert_eq!(came.fault, 0);
        let powered = micros_of(was.powered - from);
        assert!(came.on <= powered + turns, "{index}: {came:?} {powered}");
        assert!(came.off >= powered, "{index}: {came:?} {powered}");
        assert!(came.off <= powered + turns, "{index}: {came:?} {powered}");
        // How soon, as the controller's rules have it.
        let within = match does {
            // At the brain's next round.
            Does::Stops => 0..13_000,
            // The last target holds for 100 ms, and is up to a round old.
            Does::Silent => 87_000..101_000,
            _ => 0..200,
        };
        assert!(within.contains(&came.off), "{index}: {came:?}");
        // The wire was back for the last eight of the ten seconds, and nothing came on.
        let back = match does {
            Does::Pulls(..) => 7_900_000..8_100_000,
            _ => 0..1,
        };
        assert!(back.contains(&came.back), "{index}: {came:?}");
    }
    // It is over: the next start is the adapter's.
    let mut pico = Pico::new(kept, GOOD, true);
    assert!(!pico.starts());
    assert_eq!(Stood::of(kept), stood);
}

/// Both lights are off for a moment in a run that goes on: the carriage is where it was to go, and
/// the pump is off. That is neither the lights going off nor, when the carriage goes on, a light
/// that came on again. They are off once the run is over.
#[test]
fn lights_that_are_off_for_a_moment_in_a_run_that_goes_on_are_not_off() {
    let (stood, was, _) = goes_through(GOOD, |index| match index {
        0 => Does::ThereAndBack,
        _ => Does::NoKey,
    });
    let [came, ..] = stood.tries;
    let [was, ..] = was[..] else {
        panic!("there was a try");
    };
    let (word, stop) = (was.word.unwrap(), was.off.unwrap());
    // They were both off for a while, a fifth of a second and more before the Stop.
    assert!(
        was.dark > word && was.dark + A_SECOND / 10 < stop,
        "{was:?}"
    );
    assert_eq!((came.since, came.ended), (Since::Word, ended(Ended::Stop)));
    let powered = micros_of(was.powered - word);
    let turns = 4 * (TURN / 1_000) as u32;
    assert!(
        came.off >= powered && came.off <= powered + turns,
        "{came:?} {powered}"
    );
    assert!(came.off >= micros_of(stop - word), "{came:?}");
    assert!(came.on + 200 >= came.off, "{came:?}");
    // The next has no key, which ends the trial, and nothing else does.
    assert_eq!((stood.wrong, stood.starts), (Some(Wrong::Dark), 2));
}

/// What isn't as it should be is told, and ends the trial or is in the try's own line.
#[test]
fn what_goes_wrong_at_the_other_end_is_told() {
    let first = |does: Does| move |index: u32| if index == 0 { does } else { as_planned(index) };
    // A brain that goes on: the lights never go off, and the try is given up a second after.
    let (stood, ..) = goes_through(GOOD, |index| match index {
        0 => Does::GoesOn,
        _ => Does::NoKey,
    });
    let [came, ..] = stood.tries;
    assert_eq!(
        (came.since, came.off, came.ended),
        (Since::Word, NEVER, NEVER)
    );
    assert!((GIVEN_UP..GIVEN_UP + 100).contains(&came.on), "{came:?}");
    // The next has no key, which ends it. Nobody asked the controller how it is.
    assert_eq!((stood.wrong, stood.starts), (Some(Wrong::Dark), 2));
    assert_eq!(stood.saw, Saw::default());

    // A brain that begins again by itself once it goes on.
    let (stood, ..) = goes_through(GOOD, first(Does::SilentAndBegins));
    assert_eq!((stood.wrong, stood.starts), (Some(Wrong::Relit), 1));
    let [came, ..] = stood.tries;
    assert_eq!(came.since, Since::Word);
    assert!((87_000..101_000).contains(&came.off), "{came:?}");

    // A hand that never pulls, in the first try by hand.
    let (stood, was, _) = goes_through_from(STANDS, GOOD, |index| match index {
        STANDS => Does::GoesOn,
        _ => as_planned(index),
    });
    assert_eq!((stood.wrong, stood.starts), (None, TRIES));
    let came = stood.tries[STANDS as usize];
    assert_eq!((came.since, came.off), (Since::Lit, NEVER));
    assert!((HAND_GIVEN_UP..HAND_GIVEN_UP + 100).contains(&came.on));
    assert!(was[0].pulled.is_none());

    // A wire that stays out: the next try waits two minutes for its lights, and no longer.
    let (stood, ..) = goes_through_from(STANDS, GOOD, |index| match index {
        STANDS => Does::Pulls(A_SECOND, None),
        _ => Does::NoKey,
    });
    assert_eq!((stood.wrong, stood.starts), (Some(Wrong::Dark), STANDS + 2));
    let came = stood.tries[STANDS as usize];
    assert_eq!(
        (came.since, came.ended, came.back),
        (Since::Wire, ended(Ended::Wire), 0)
    );
    const _: () = assert!(HAND_COMES_ON > HAND_WATCHES && WATCHES > GIVEN_UP && PULLS > 0);

    // A chip that starts again by itself in a try, and one with a light that comes on before
    // anyone can have pressed a key.
    for (make, wrong) in [
        (
            Make {
                resets: true,
                ..GOOD
            },
            Wrong::Early,
        ),
        (
            Make {
                unasked: true,
                ..GOOD
            },
            Wrong::Unasked,
        ),
    ] {
        let (stood, ..) = goes_through(make, as_planned);
        assert_eq!(stood.wrong, Some(wrong));
        assert!(stood.starts <= 2, "{wrong:?}: {}", stood.starts);
    }

    // And one with a light on at a start, before the program has done anything.
    let kept = memory();
    kept.begin(over());
    kept.again_theirs();
    let first = First {
        at: 0,
        lit: Lights {
            carriage: true,
            pump: false,
        },
    };
    assert!(Going::wakes(kept, true, first, 5, Leaves::NOTHING).is_none());
    let stood = Stood::of(kept);
    assert_eq!((stood.wrong, stood.starts), (Some(Wrong::StillLit), 0));
}

/// The text is read back as it was, and not when it is cut, nor after each of eleven changes to
/// its words, its counts and its fields. A changed digit in a time is read as another time.
#[test]
fn what_the_other_trial_says_is_read_back_and_not_when_it_is_cut() {
    let came = |since, on, off| Came {
        since,
        on,
        off,
        ended: 2,
        back: 7,
        fault: 1,
    };
    let mut stood = Stood::of(memory());
    assert_eq!(Stood::read(&stood.to_string()), Some(stood));
    stood.starts = 3;
    stood.tries[0] = came(Since::Word, 5, 99_000);
    stood.tries[1] = came(Since::Wire, 0, NEVER);
    stood.tries[2] = came(Since::Lit, u32::MAX, u32::MAX);
    stood.wrong = Some(Wrong::Relit);
    stood.saw.open = true;
    let text = stood.to_string();
    assert_eq!(Stood::read(&text), Some(stood));
    // But for the end of its last line, which the computer waits for.
    for cut in 0..text.len() - 2 {
        assert_eq!(Stood::read(&text[..cut]), None, "{cut}");
    }
    for (old, new) in [
        ("stood;", "trial;"),
        ("wrong 4", "wrong 9"),
        ("starts 3", "starts 2"),
        ("starts 3", "starts 4"),
        ("starts 3", "starts 34"),
        ("open 1", "open 2"),
        ("button 0", "button 2"),
        ("heard 0", "heard 2"),
        // A field more than a line has.
        ("\r\n", "; more 1\r\n"),
        ("from 1", "from 4"),
        ("end\r\n", "end\r\nend\r\n"),
    ] {
        assert!(text.contains(old), "{old}");
        assert_eq!(Stood::read(&text.replacen(old, new, 1)), None, "{old}");
    }
    // The text carries no check of its own: a changed digit in a time is read as another time.
    assert!(text.contains("off 99000"));
    let changed = Stood::read(&text.replacen("off 99000", "off 99001", 1)).unwrap();
    assert_eq!(changed.tries[0].off, 99_001);
    assert_ne!(changed, stood);
    // The longest there is fits in a page.
    let mut full = stood;
    full.starts = TRIES;
    full.tries = [came(Since::Lit, u32::MAX, u32::MAX); TRIES as usize];
    full.tries.iter_mut().for_each(|came| {
        (came.ended, came.back, came.fault) = (u32::MAX, u32::MAX, u32::MAX);
    });
    (full.same, full.turn, full.saw.fault) = (u32::MAX, u32::MAX, u32::MAX);
    let page = Page::of(full);
    assert_eq!(
        Stood::read(core::str::from_utf8(page.bytes()).unwrap()),
        Some(full)
    );
}

/// The word is a carriage 16 mm from the middle of its rail or further, on either side, as the
/// brain's end has it (`firmware/menu`, `stands::far`).
#[test]
fn the_word_is_a_carriage_16_mm_from_the_middle_on_either_side() {
    let at = |carriage: i32| far(&tentzhen_dock::Readings::of(&[carriage, 0]).unwrap());
    assert_eq!((MIDDLE, FAR), (150_000, 16_000));
    for side in [-1, 1] {
        assert!(at(MIDDLE + side * 16_000) && at(MIDDLE + side * 150_000));
        assert!(!at(MIDDLE + side * 15_999));
    }
    assert!(!at(MIDDLE));
    assert!(!far(&tentzhen_dock::Readings::of(&[]).unwrap()));
}

/// What a hand does at the edges is told as it was. A pull while both lights are off, with the run
/// still on, has nothing to time, and the try says so: no light was seen on after the wire last
/// read closed. A wire that is out at the chip's start and put back before the run is nothing to
/// the run. A wire that goes back for a moment once the lights are off is told as a pull with no
/// such moment is. And a pull that comes only once a Stop has turned the lights off is no pull's
/// try: it is told from when the lights came on.
#[test]
fn a_pull_in_the_dark_a_wire_out_at_the_start_a_bounce_and_a_late_pull_are_told_as_they_were() {
    let came = |does: Does| {
        let (stood, _, _) = goes_through_from(STANDS, GOOD, |index| match index {
            STANDS => does,
            _ => as_planned(index),
        });
        assert_eq!((stood.wrong, stood.starts), (None, TRIES), "{does:?}");
        stood.tries[STANDS as usize]
    };
    let wire = ended(Ended::Wire);
    let dark = came(Does::DarkPull);
    assert_eq!(
        (dark.since, dark.on, dark.ended),
        (Since::Wire, 0, wire),
        "{dark:?}"
    );
    for does in [Does::OutFirst, Does::Bounce] {
        let came = came(does);
        assert_eq!(
            (came.since, came.ended),
            (Since::Wire, wire),
            "{does:?}: {came:?}"
        );
        // A turn of the program's is under a tenth of a millisecond here.
        assert!(
            0 < came.on && came.on < came.off && came.off < 100,
            "{does:?}: {came:?}"
        );
        assert!(came.back > 0, "{does:?}: {came:?}");
    }
    let late = came(Does::StopsThenPull);
    assert_eq!(
        (late.since, late.ended),
        (Since::Lit, ended(Ended::Stop)),
        "{late:?}"
    );
}
