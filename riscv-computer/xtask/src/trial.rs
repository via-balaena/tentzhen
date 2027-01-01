//! What the trial of the machine's end found on its own chip (`docs/machine-dock.md`, "The trial of
//! the Pico alone"), read from the Pico 2 W that ran `pico/controller-trial` and held to the plan.
//! It loads nothing.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tentzhen_controller::{LONGEST, RING, SETS};
use tentzhen_controller_trial::{
    Ask, Blind, Fails, Found, HOLDS, LOOKS, NONE, Result as Came, Saw, TIMES, Wrong,
};

use crate::guard::Conversation;
use crate::{Env, Kernel, Result};

/// How long the Pico may take to say it all.
const SAID_WITHIN: Duration = Duration::from_secs(3);
/// How long a trial is waited for, its wires and all, and how long between two looks at it.
const WAITS: Duration = Duration::from_secs(900);
const BETWEEN: Duration = Duration::from_millis(300);
/// How many looks in a row may fail with the port there, which it is for a moment after a restart.
const FAILS: u32 = 3;

/// The longest turn of the controller's in which its chip, which keeps 32 bytes, loses none, in
/// microseconds.
pub const TURN: u32 = 213;
/// How late the lights may go off, in microseconds, as the trial can tell: two of the third clock's
/// counts more than the plan has, with that clock at its slowest.
const COUNTS: u32 = 2 * 77;
/// Two turns: one in which it fails, and one in which that is seen.
pub(crate) const AT_ONCE: u32 = 2 * TURN;

/// The latest that the lights may go off, in microseconds.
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

/// With the brain `far`, at the other end of the line, it is the line that is cut and not the brain
/// that falls silent.
pub fn says(what: Fails, far: bool) -> &'static str {
    match what {
        Fails::Silent if far => "the line was cut",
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

/// The latest that the lights can have gone off after the failure `what`. A start times the
/// crystal's, whoever saw them off.
fn latest(found: &Found, what: Fails, came: &Came) -> u32 {
    match came.start {
        0 if what != Fails::Crystal => came.latest,
        _ => came.latest.saturating_sub(start(found)),
    }
}

/// What isn't as the plan has it, or nothing.
pub fn wrong(found: &Found) -> Vec<String> {
    let mut wrong = Vec::new();
    if let Some(why) = found.wrong {
        wrong.push(format!("it ended early: {}", why.says()));
    }
    if matches!(found.wrong, Some(Wrong::Dark | Wrong::Wires)) {
        wrong.push(dark(&found.saw));
    }
    let all = TIMES * found.leaves.tried().count() as u32;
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
        let mut say = |why: String| wrong.push(format!("{}: {why}", says(what, found.far)));
        if found.leaves.out(what) {
            // The plan has the crystal's left out on a Pico, and no other.
            if what != Fails::Crystal {
                say("it was left out, and the plan has it tried".into());
            }
            if came.times > 0 {
                say(format!("it was left out, and tried {} times", came.times));
            }
            continue;
        }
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
        if came.lost > 0 {
            say(format!(
                "{} times the clock that was to time it read what can't be",
                came.lost
            ));
            continue;
        }
        // It can't have run again sooner than it takes to: the clock that says so lost some time.
        let by_start = matches!(what, Fails::Hung | Fails::Still | Fails::Crystal);
        if by_start && came.soonest + COUNTS < start(found) {
            say(format!(
                "the program ran again after {}, sooner than it can, so its clock is wrong",
                ms(came.soonest)
            ));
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
        if latest(found, what, came) > most(what) {
            say(format!(
                "a light may have been on for {}, and {} is the most",
                ms(latest(found, what, came)),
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

/// Which of the controller's two wires goes to no ground.
pub(crate) fn off(plug: bool, row: bool) -> Vec<String> {
    let mut off = Vec::new();
    if plug {
        off.push("the plug's wire, from GP10 (pin 14), goes to no ground".to_owned());
    }
    if row {
        off.push("the lights' shared row, at GP11 (pin 15), goes to no ground".into());
    }
    off
}

/// What the controller saw while its lights stayed off.
pub(crate) fn dark(saw: &Saw) -> String {
    let mut seen = off(saw.open, saw.button);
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

/// What the third clock read once the crystal had stopped, for whoever would know why.
fn blind(blind: &Blind) -> Option<String> {
    let from = |count: u32| match count {
        NONE => "wasn't asked".to_owned(),
        // They go round: what is past the half of it is before the failure.
        count => format!("read {:+} counts from the failure", count.cast_signed()),
    };
    let none = Blind {
        read: NONE,
        start: NONE,
    };
    (*blind != none).then(|| {
        format!(
            "in the crystal's last try the third clock {} once the lights were off, and {} at the \
             next start; a count is about 61 microseconds",
            from(blind.read),
            from(blind.start)
        )
    })
}

pub(crate) fn ms(micros: u32) -> String {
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
            lost,
            ..
        } = came;
        let timed = times - lost - never;
        let how = match (what, *never) {
            _ if found.leaves.out(what) && what == Fails::Crystal => {
                "left out: held with its crystal stopped, a Pico told nothing more".into()
            }
            _ if found.leaves.out(what) => "left out".into(),
            _ if *times == 0 => "not tried".into(),
            (_, 0) if timed == 0 => format!(
                "not timed: the clock that was to time it read what can't be, {lost} times of {times}"
            ),
            (Fails::Nothing, _) => format!(
                "the program ran again after {} to {}",
                ms(came.soonest),
                ms(came.latest)
            ),
            (Fails::Crystal, 0) => format!(
                "off within {}, by the next start's word; seen off by the program {program} times \
                 and by a start {starts}",
                ms(latest(found, what, came))
            ),
            (Fails::Crystal, _) => {
                format!("still on after {LOOKS} looks at the pins, {never} times of {times}")
            }
            (_, 0) => format!(
                "off within {}; last seen on after {}; seen off by the program {program} times and \
                 by a start {starts}",
                ms(latest(found, what, came)),
                ms(*on)
            ),
            _ => format!("still on after {}, {never} times of {times}", ms(*on)),
        };
        lines.push(format!("{}: {how}", says(what, found.far)));
    }
    lines.extend(blind(&found.blind));
    let wrong = wrong(found);
    if wrong.is_empty() {
        lines.push("all of it is as the plan has it".into());
    }
    lines.extend(wrong.iter().map(|w| format!("NOT AS PLANNED: {w}")));
    lines
}

/// Asks the Pico for what it found, over the second of its two ports.
pub fn ask(port: &mut Conversation) -> Result<Found> {
    port.send(&[Ask::Tell.letter()])?;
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
    // What it said is kept as it came, whether or not it can be read: nothing else keeps it.
    port.keep()?;
    let text = String::from_utf8_lossy(&said);
    Found::read(&text).ok_or_else(|| format!("what the Pico said is no trial's: {text:?}"))
}

/// Looks at a trial until it is over, and gives what it found. `look` gives nothing while the Pico
/// isn't there, as it isn't while a trial goes on. One that waits for its wires is told of by
/// `say`, each time that what it sees of them is something else.
pub fn watched(
    mut look: impl FnMut() -> Option<Result<Found>>,
    mut say: impl FnMut(&str),
    long: Duration,
    between: Duration,
) -> Result<Found> {
    let until = Instant::now() + long;
    let (mut said, mut fails) = (String::new(), 0);
    loop {
        let now = match look() {
            Some(Ok(found)) if found.far || found.wrong != Some(Wrong::Wires) => return Ok(found),
            Some(Ok(found)) => {
                fails = 0;
                format!("it waits for its wires: {}", dark(&found.saw))
            }
            Some(Err(why)) => {
                fails += 1;
                if fails == FAILS {
                    return Err(why);
                }
                said.clone()
            }
            None => {
                fails = 0;
                "the Pico's port isn't there: a trial takes about 50 seconds".to_owned()
            }
        };
        if now != said {
            say(&now);
            said = now;
        }
        if Instant::now() >= until {
            return Err(format!("no trial came to its end: {said}"));
        }
        std::thread::sleep(between);
    }
}

/// Asks for it over the device file `port`, or gives nothing while that isn't there. What it says
/// is kept in the file `log`.
pub(crate) fn looks(port: &Path, log: PathBuf) -> impl FnMut() -> Option<Result<Found>> {
    // One conversation for as long as the port stays.
    let mut open = None;
    move || {
        if !port.exists() {
            open = None;
            return None;
        }
        let mut with = match open.take() {
            Some(with) => with,
            None => match Conversation::on(port, Kernel::Verified, log.clone()) {
                Ok(with) => with,
                Err(why) => return Some(Err(why)),
            },
        };
        let found = ask(&mut with);
        open = found.is_ok().then_some(with);
        Some(found)
    }
}

/// [`watched`] over the second of the Pico's serial ports, the device file `port`. It is an error
/// if what it found isn't as the plan has it, which it says.
pub fn board(port: &Path) -> Result<Vec<String>> {
    let (env, _) = Env::new()?;
    let look = looks(port, env.out.join("controller-trial.raw"));
    let found = watched(look, |now| println!("{now}"), WAITS, BETWEEN)?;
    match wrong(&found).is_empty() {
        true => Ok(lines(&found)),
        false => Err(lines(&found).join("\n")),
    }
}
