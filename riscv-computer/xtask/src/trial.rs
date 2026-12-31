//! What the trial of the machine's end found on its own chip (`docs/machine-dock.md`, "The trial of
//! the Pico alone"), read from the Pico 2 W that ran `pico/controller-trial` and held to the plan.
//! It loads nothing.

use std::path::Path;
use std::time::{Duration, Instant};

use tentzhen_controller::{LONGEST, RING, SETS};
use tentzhen_controller_trial::{Fails, Found, HOLDS, Result as Came, Saw, TIMES, Wrong};

use crate::guard::Conversation;
use crate::{Env, Kernel, Result};

/// How long the Pico may take to say it all.
const SAID_WITHIN: Duration = Duration::from_secs(3);

/// The longest turn of the controller's in which its chip, which keeps 32 bytes, loses none, in
/// microseconds.
pub const TURN: u32 = 213;
/// How late the lights may go off, in microseconds, as the trial can tell: two of the third clock's
/// counts more than the plan has, with that clock at its slowest.
const COUNTS: u32 = 2 * 77;
/// Two turns: one in which it fails, and one in which that is seen.
const AT_ONCE: u32 = 2 * TURN;

/// Whether the watchdog's reset is what turns the lights off, and the latest that they may go off
/// once that is known.
fn most(what: Fails) -> u32 {
    match what {
        Fails::Nothing => u32::MAX,
        Fails::Hung | Fails::Still | Fails::Crystal => LONGEST + COUNTS,
        Fails::Plug => AT_ONCE,
        Fails::Silent => u32::from(HOLDS) * 1_000 + 1_000 + AT_ONCE,
        // By the second look.
        Fails::Watchdog | Fails::Ring => 2 * SETS as u32 + 2 * AT_ONCE,
        // The control, whose lights are not to go off.
        Fails::Unwatched => 0,
    }
}

pub fn says(what: Fails) -> &'static str {
    match what {
        Fails::Nothing => "started again on purpose",
        Fails::Unwatched => "the program hung, with the watchdog off",
        Fails::Hung => "the program hung",
        Fails::Still => "its time stood still",
        Fails::Plug => "the plug was pulled",
        Fails::Silent => "the brain fell silent",
        Fails::Watchdog => "the watchdog was off",
        Fails::Crystal => "the crystal stopped",
        Fails::Ring => "the ring stopped",
    }
}

/// How long the chip's own start takes, at the least, in microseconds. A light that only a start
/// saw off went off that much sooner.
fn start(found: &Found) -> u32 {
    let [nothing, ..] = &found.results;
    nothing.soonest
}

/// The latest that the lights can have gone off after `came`'s failure.
fn latest(found: &Found, came: &Came) -> u32 {
    match came.start {
        0 => came.latest,
        _ => came.latest.saturating_sub(start(found)),
    }
}

/// What isn't as the plan has it, or nothing.
pub fn wrong(found: &Found) -> Vec<String> {
    let mut wrong = Vec::new();
    if let Some(why) = found.wrong {
        wrong.push(format!("it ended early: {}", why.says()));
    }
    if found.wrong == Some(Wrong::Dark) {
        wrong.push(dark(&found.saw));
    }
    let all = TIMES * Fails::ALL.len() as u32;
    // One that ended early says why, and what it hadn't come to is no more than that.
    let early = found.wrong.is_some();
    if found.starts != all && !early {
        wrong.push(format!("it started {} times and not {all}", found.starts));
    }
    if found.same > 0 {
        wrong.push(format!(
            "{} of its starts had a number that one before had",
            found.same
        ));
    }
    let [slowest, fastest] = found.ring;
    if slowest < RING[0] || fastest > RING[1] {
        wrong.push(format!(
            "its ring went from {slowest} to {fastest} kHz, outside {} to {}",
            RING[0], RING[1]
        ));
    }
    if found.turn > TURN {
        wrong.push(format!("a turn took {} microseconds", found.turn));
    }
    for (what, came) in Fails::ALL.into_iter().zip(&found.results) {
        let mut say = |why: String| wrong.push(format!("{}: {why}", says(what)));
        if came.times != TIMES {
            if !early {
                say(format!("tried {} times and not {TIMES}", came.times));
            }
            continue;
        }
        if what == Fails::Unwatched {
            if came.never != TIMES {
                say("the lights went off by themselves, so the others show nothing".into());
            }
            continue;
        }
        if came.never > 0 {
            say(format!("the lights stayed on {} times", came.never));
            continue;
        }
        // Who turned them off.
        let by = match what {
            Fails::Nothing | Fails::Hung | Fails::Still => Some(came.start),
            Fails::Plug | Fails::Silent | Fails::Watchdog | Fails::Ring => Some(came.program),
            Fails::Crystal | Fails::Unwatched => None,
        };
        if by.is_some_and(|by| by != TIMES) {
            say(format!(
                "the program turned them off {} times and a start {}",
                came.program, came.start
            ));
        }
        if latest(found, came) > most(what) {
            say(format!(
                "a light may have been on for {}, and {} is the most",
                ms(latest(found, came)),
                ms(most(what))
            ));
        }
        let faults = matches!(what, Fails::Watchdog | Fails::Ring);
        if faults && came.faults != TIMES {
            say(format!("it said that it had a fault {} times", came.faults));
        }
        if what == Fails::Silent && came.soonest < 50_000 {
            say(format!(
                "they went off after {}, before the last target ran out",
                ms(came.soonest)
            ));
        }
    }
    wrong
}

/// What the controller saw while its lights stayed off.
fn dark(saw: &Saw) -> String {
    let mut seen = Vec::new();
    if saw.open {
        seen.push("the plug's wire, from GP10 (pin 14), goes to no ground".to_owned());
    }
    if saw.button {
        seen.push("the lights' shared row, at GP11 (pin 15), goes to no ground".into());
    }
    if saw.fault > 0 {
        seen.push(format!("the controller has the fault {}", saw.fault));
    }
    if !saw.heard {
        seen.push("the brain never heard how it is".into());
    }
    match seen.is_empty() {
        true => "both its wires go to a ground, and it has no fault".into(),
        false => seen.join("; "),
    }
}

fn ms(micros: u32) -> String {
    format!("{}.{:02} ms", micros / 1_000, micros % 1_000 / 10)
}

pub fn lines(found: &Found) -> Vec<String> {
    let [slowest, fastest] = found.ring;
    let mut lines = vec![format!(
        "{} starts, {} of them with a number that one before had; the longest turn took {} \
         microseconds; the ring went at {slowest} to {fastest} kHz",
        found.starts, found.same, found.turn
    )];
    for (what, came) in Fails::ALL.into_iter().zip(&found.results) {
        let Came {
            times,
            on,
            program,
            start: starts,
            never,
            ..
        } = came;
        let how = match (what, *never) {
            _ if *times == 0 => "not tried".into(),
            (Fails::Nothing, _) => format!(
                "the program ran again after {} to {}",
                ms(came.soonest),
                ms(came.latest)
            ),
            (_, 0) => format!(
                "off within {}; last seen on after {}; seen off by the program {program} times and \
                 by a start {starts}",
                ms(latest(found, came)),
                ms(*on)
            ),
            _ => format!("still on after {}, {never} times of {times}", ms(*on)),
        };
        lines.push(format!("{}: {how}", says(what)));
    }
    let wrong = wrong(found);
    if wrong.is_empty() {
        lines.push("all of it is as the plan has it".into());
    }
    lines.extend(wrong.iter().map(|w| format!("NOT AS PLANNED: {w}")));
    lines
}

/// Asks the Pico for what it found.
pub fn ask(port: &mut Conversation) -> Result<Found> {
    port.send(b"?")?;
    let until = Instant::now() + SAID_WITHIN;
    let mut said = Vec::new();
    while !said.ends_with(b"end\r\n") {
        let Some((_, bytes)) = port.next(until)? else {
            return Err(format!(
                "the Pico didn't say it to its end: {:?}",
                String::from_utf8_lossy(&said)
            ));
        };
        said.extend(bytes);
    }
    let text = String::from_utf8_lossy(&said);
    Found::read(&text).ok_or_else(|| format!("what the Pico said is no trial's: {text:?}"))
}

/// [`ask`] over the Pico's serial port, the device file `port`. It is an error if what it found
/// isn't as the plan has it, which it says.
pub fn board(port: &Path) -> Result<Vec<String>> {
    let (env, _) = Env::new()?;
    let log = env.out.join("controller-trial.raw");
    let found = ask(&mut Conversation::on(port, Kernel::Verified, log)?)?;
    match wrong(&found).is_empty() {
        true => Ok(lines(&found)),
        false => Err(lines(&found).join("\n")),
    }
}
