//! The trial of the machine's end through the board's brain (`docs/machine-dock.md`, "The trial
//! through the board's brain"): the Pico makes its own program and clocks fail, one at a time,
//! while the brain on the board runs it over the four wires. The build tool is the person at the
//! brain's terminal, and presses a key for each run, since nobody else may start one.
//!
//! What is held is said by the two ends apart. The Pico says how soon its lights' pins were off
//! ([`crate::trial`]). The brain's screen says that the run was over, and why; and that none began
//! before a key was pressed, for as long as the build tool waits before it presses one.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use tentzhen_controller_trial::{Ask, Fails, Found, Goes, Leaves, TIMES};
use tentzhen_menu::panel::PICK;

use crate::adapter::Asking;
use crate::brain::{LINE_TURNS, ScreenClock, Sitting, run_after};
use crate::guard::Conversation;
use crate::table;
use crate::trial::{self, looks, says, watched};
use crate::wires::{self, Then};
use crate::{Env, Kernel, Machine, Result, System};

/// How many runs there are, one for each start of the chip's, in a trial that leaves these out.
pub(crate) fn tries(leaves: Leaves) -> usize {
    TIMES as usize * leaves.tried().count()
}

/// How long the keys are quiet before one is pressed, in milliseconds: the panel wants half a
/// second.
pub(crate) const QUIET: u64 = 700;
/// How long the Pico may take to say that it begins, and to be there again once all is over: as
/// long as it waits for its lights, and a little.
const SAID_WITHIN: Duration = Duration::from_secs(1);
pub(crate) const BACK_WITHIN: Duration = Duration::from_secs(45);
pub(crate) const BETWEEN: Duration = Duration::from_millis(300);

/// What the screen says of why a run was over, as the panel writes it (`firmware/menu`,
/// `panel.rs`).
pub(crate) const UNPLUGGED: &str = "it was unplugged";
const FAULT: &str = "the machine has a fault";
const SILENT: &str = "the machine stopped answering";
const LOST: &str = "the brain and the machine lost touch";
/// Those that it is to say of none.
const OTHERS: [&str; 7] = [
    "you pressed a key",
    "the panel stood still",
    "it won't start: reset its stop button or relay",
    "it couldn't start then",
    "the app asked for nothing more",
    "the stop button",
    "the machine's clock went back",
];

/// What the screen may say after each failure.
pub(crate) fn may_say(what: Fails) -> &'static [&'static str] {
    match what {
        // The chip starts again. The brain has no answer for as long as that takes, and then one
        // from a machine that isn't the one it had. Which it sees first is a matter of when.
        Fails::Nothing | Fails::Unwatched | Fails::Hung | Fails::Still | Fails::Crystal => {
            &[SILENT, LOST]
        }
        Fails::Plug => &[UNPLUGGED],
        Fails::Silent => &[SILENT],
        Fails::Watchdog | Fails::Ring => &[FAULT],
    }
}

/// What the brain's screen said, run by run, and the panel's and the guard's longest turns before
/// the last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Worked {
    pub(crate) whys: Vec<String>,
    pub(crate) longest: Option<[u32; 2]>,
    /// How often the guard's port lost bytes or had them damaged, and how many messages it cut.
    pub(crate) line: Option<[u32; 2]>,
}

pub(crate) fn is_ready(s: &Sitting) -> bool {
    s.terminal.says("slider with a pump") && s.terminal.says("Enter starts") && !s.runs()
}

/// Why the run was over, once the screen has all of it.
pub(crate) fn why(s: &Sitting) -> Option<&'static str> {
    let all = [UNPLUGGED, FAULT, SILENT, LOST].into_iter().chain(OTHERS);
    let mut all = all.filter(|why| s.terminal.says(&format!("stopped: {why}")));
    all.next()
}

/// Presses the key for each of `tries` runs, once the brain finds the machine ready and has for a
/// while.
fn works(s: &mut Sitting, tries: usize) -> Result<Worked> {
    s.until("every part takes turns", 10_000, Sitting::is_up)?;
    let mut seen = Worked {
        whys: Vec::new(),
        longest: None,
        line: None,
    };
    while seen.whys.len() < tries {
        let which = seen.whys.len();
        let of = |e: String| format!("run {} of {tries}: {e}", which + 1);
        s.until("the machine is ready", 10_000, is_ready)
            .map_err(of)?;
        let to = s.now + QUIET;
        s.until("time passes", QUIET + 1_000, |s| s.now >= to || s.runs())?;
        if s.runs() {
            return Err(of(format!("it began, and nobody pressed a key\n{s}")));
        }
        // What was there may have been the last of a machine that has gone since.
        if !is_ready(s) {
            continue;
        }
        seen.longest = s.terminal.longest().or(seen.longest);
        seen.line = s.terminal.line().or(seen.line);
        s.key(PICK[0])?;
        s.until("it runs", 2_000, Sitting::runs).map_err(of)?;
        s.until("the run is over", 5_000, |s| !s.runs())
            .map_err(of)?;
        s.until("the screen says why", 1_000, |s| why(s).is_some())
            .map_err(of)?;
        seen.whys.extend(why(s).map(str::to_owned));
    }
    // The Pico is the adapter again, which says nothing by itself.
    s.until("the brain finds nobody there", 5_000, |s| {
        s.terminal.says("nothing answers: plug a machine in")
    })?;
    Ok(seen)
}

/// What isn't as the plan has it, of what the screen said in a trial that leaves these out.
pub(crate) fn wrong(seen: &Worked, leaves: Leaves) -> Vec<String> {
    let mut wrong = Vec::new();
    let tries = tries(leaves);
    if seen.whys.len() != tries {
        let runs = seen.whys.len();
        wrong.push(format!("there were {runs} runs and not {tries}"));
    }
    for (what, whys) in by_kind(&seen.whys, leaves) {
        for (why, times) in whys.iter().filter(|(why, _)| !may_say(what).contains(why)) {
            let what = says(what, true);
            wrong.push(format!("{what}: the screen said {why:?} {times} times"));
        }
    }
    match seen.longest {
        None => wrong.push("the screen had no longest turns".into()),
        Some(longest) if longest.iter().zip(LINE_TURNS).any(|(t, has)| *t >= has) => {
            wrong.push(format!(
                "a turn of the brain's took too long: {longest:?} us"
            ));
        }
        Some(_) => {}
    }
    wrong
}

/// How often the screen said what, for each kind of failure that was tried.
fn by_kind(whys: &[String], leaves: Leaves) -> Vec<(Fails, BTreeMap<&str, usize>)> {
    let kinds = leaves.tried().zip(whys.chunks(TIMES as usize));
    kinds
        .map(|(what, whys)| {
            let mut times = BTreeMap::new();
            for why in whys {
                *times.entry(why.as_str()).or_default() += 1;
            }
            (what, times)
        })
        .collect()
}

/// What both ends say, and what of it isn't as the plan has it, for each of which it is an error.
pub(crate) fn held(seen: &Worked, found: &Found) -> Result<Vec<String>> {
    let mut lines = vec![format!(
        "a key started each of {} runs, and none began in the {QUIET} ms before it",
        seen.whys.len()
    )];
    for (what, whys) in by_kind(&seen.whys, found.leaves) {
        let said = whys.iter().map(|(why, n)| format!("{why:?} {n} times"));
        let said: Vec<String> = said.collect();
        lines.push(format!(
            "{}: the screen said {}",
            says(what, true),
            said.join(" and ")
        ));
    }
    if let Some([panel, guard]) = seen.longest {
        lines.push(format!(
            "the longest turns: {panel} us for the panel, {guard} for the guard"
        ));
    }
    if let Some([lost, cut]) = seen.line {
        // At each start of the chip's nothing drives the wire to the board for a while.
        lines.push(format!(
            "the guard's port lost bytes or had them damaged {lost} times, and it cut {cut} messages"
        ));
    }
    lines.push("what the Pico says:".into());
    lines.extend(trial::lines(found));
    let mut bad = wrong(seen, found.leaves);
    if !found.far {
        bad.push("what the Pico told is of a run without the board".into());
    }
    lines.extend(bad.iter().map(|w| format!("NOT AS PLANNED: {w}")));
    match bad.is_empty() && trial::wrong(found).is_empty() {
        true => Ok(lines),
        false => Err(lines.join("\n")),
    }
}

/// Tells the Pico to begin a run with the board, with the letter that is `ask`'s. Its ports are gone
/// after.
pub(crate) fn begins(asking: &mut Asking, ask: Ask) -> Result<()> {
    asking.words.send(&[ask.letter()])?;
    let until = Instant::now() + SAID_WITHIN;
    let mut said = Vec::new();
    while !said.ends_with(b"\r\n") {
        match asking.words.next(until)? {
            Some((_, bytes)) => said.extend(bytes),
            None => break,
        }
    }
    let said = String::from_utf8_lossy(&said);
    match Goes::read(said.trim_end()) {
        Some(Goes::Yes) => Ok(()),
        Some(Goes::Off { plug, row }) => Err(format!(
            "the Pico doesn't begin: {}",
            trial::off(plug, row).join("; ")
        )),
        None => Err(format!("the Pico said {said:?} when it was told to begin")),
    }
}

/// The trial's run with the board's brain, over the board's serial port and the Pico's two, with
/// the image as `cargo xtask board brain-line` last built it: it builds nothing. The Pico runs
/// `pico/controller-trial`, and its run by itself is over. The wires are found right first, as
/// `board-wires` does, by the Pico as the adapter, and then the board's second port stays on. It is
/// an error if anything isn't as the plan has it, which it says.
///
/// What the board's first port gave is kept as `brain-controller.raw` beside the image.
pub fn board(port: &Path, line: &Path, words: &Path) -> Result<Vec<String>> {
    let kernel = Kernel::Verified;
    let (env, _) = Env::new()?;
    let dir = System::BrainOnALine.dir(&env, kernel, Machine::Star64);
    let image = crate::image_in(&dir)?;
    let port = Conversation::on(port, kernel, dir.join("brain-controller.raw"))?;
    let asking = Asking::on(line, words)?;
    let since = std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH);
    let left = table::left_at(since.unwrap_or_default());
    let began = Instant::now();
    let clock = move |_| u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
    let look = looks(words, env.out.join("controller-trial.raw"));
    let clocks = (Box::new(clock) as ScreenClock, Duration::from_millis(1));
    played(port, asking, &image, left, clocks, look, |now| {
        println!("{now}");
    })
}

/// [`board`], with the ports open. `left` is the byte left for the guard's number. `look` asks the
/// Pico for what it found once its port is there again, and `say` tells of it meanwhile.
pub(crate) fn played(
    port: Conversation,
    mut asking: Asking,
    image: &[u8],
    left: u8,
    (screen, waits): (ScreenClock, Duration),
    look: impl FnMut() -> Option<Result<Found>>,
    mut say: impl FnMut(&str),
) -> Result<Vec<String>> {
    // The Pico forgets it once the next begins.
    let before = trial::ask(&mut asking.words)?;
    say("what the Pico says of its last run:");
    trial::lines(&before).iter().for_each(|line| say(line));
    // One with the board may be tried again. What only wasn't as planned is no reason to stop.
    if let Some(why) = before.wrong.filter(|_| !before.far) {
        return Err(format!(
            "nothing was started: the Pico's run by itself ended early: {}",
            why.says()
        ));
    }
    // The Pico's program leaves out the same in each of its runs.
    let tries = tries(before.leaves);
    let (mut wires_right, mut begun) = (None, false);
    let (its_wires, its_begun) = (&mut wires_right, &mut begun);
    let last = move |c: &mut Conversation| {
        *its_wires = Some(wires::ask(c, &mut asking, Then::StaysOn(left))?);
        begins(&mut asking, Ask::Goes)?;
        *its_begun = true;
        Ok(())
    };
    let ran = run_after(port, image, last, screen, None, waits, |s| works(s, tries));
    let stays = "the board's second port stays on until it is reset";
    if !begun {
        // The error is the start's: the image in RAM, a wire, or the Pico's own no.
        let why = ran.err().unwrap_or_else(|| "nothing was started".into());
        return Err(match wires_right {
            Some(_) => format!("{why}; {stays}"),
            None => why,
        });
    }
    let found = watched(look, say, BACK_WITHIN, BETWEEN);
    let (seen, found) = match (ran, found) {
        (Ok(seen), Ok(found)) => (seen, found),
        (ran, found) => {
            let pico = match &found {
                Ok(found) => trial::lines(found).join("\n"),
                Err(e) => format!("the Pico: {e}"),
            };
            let brain = ran
                .err()
                .unwrap_or_else(|| "the brain went to its end".into());
            return Err(format!("{brain}\n{pico}\n{stays}"));
        }
    };
    let mut all = wires_right.map_or(vec![], |found| found.lines());
    // What the adapter said of itself before the brain began is no news.
    all.pop();
    match held(&seen, &found) {
        Ok(lines) => Ok([all, lines].concat()),
        Err(lines) => Err(format!("{}\n{lines}\n{stays}", all.join("\n"))),
    }
}
