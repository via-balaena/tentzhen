//! The trial of what fails on the brain's side (`docs/machine-dock.md`, "The trial of the brain's
//! side"): the panel of the board's brain stands still, then its guard, then both, ten runs each,
//! and then a hand pulls the plug's wire in three. The Pico makes nothing fail this time. It looks
//! at its lights' pins, and says how long they were on after its own word that a part of the brain
//! stands still on, or after its wire was last read to go to a ground
//! (`firmware/controller-trial`'s `theirs`).
//!
//! The brain is the one whose panel and guard stand still on purpose (`brain-line-stands`), and no
//! other. As in [`crate::joined`] the build tool is the person at its terminal, what is held is
//! said by the two ends apart, and the hand is told when to pull and when to put the wire back.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tentzhen_controller_trial::theirs::{
    self, Came, HAND_COMES_ON, HAND_GIVEN_UP, NEVER, STANDS, Since, Stood, TRIES,
};
use tentzhen_controller_trial::{Ask, Wrong};
use tentzhen_dock::Ended;
use tentzhen_menu::guard::PANEL_STILL;
use tentzhen_menu::kinds::SLIDER;
use tentzhen_menu::panel::PICK;
use tentzhen_menu::stands::{FOR, Part, stands};

use crate::adapter::Asking;
use crate::brain::{LINE_TURNS, ROUND, ScreenClock, Sitting, run_after};
use crate::guard::Conversation;
use crate::joined::{self, BACK_WITHIN, BETWEEN, QUIET, UNPLUGGED, Worked};
use crate::trial::{self, AT_ONCE, TURN, ms};
use crate::wires::{self, Then};
use crate::{Env, Kernel, Machine, Result, System, table};

/// What the screen says of why a run was over, as the panel writes it (`firmware/menu`,
/// `panel.rs`).
const PANEL: &str = "the panel stood still";
const RAN_OUT: &str = "the app asked for nothing more";
const HELD: &str = "it won't start: reset its stop button or relay";

/// How long the Pico may take to say it all.
const SAID_WITHIN: Duration = Duration::from_secs(3);
/// How long the hand has to pull the wire, in milliseconds, which is a little more than the Pico
/// gives it, and how often a start is tried while the wire is still out.
const PULLS_WITHIN: u64 = theirs::HAND_GIVEN_UP as u64 / 1_000 + 5_000;
const STILL_OUT: usize = 20;
/// Which wire the hand is to pull, for someone who looks at the Pico and not at the plan.
const WIRE: &str = "two of the Pico's wires go from the Pico to the Pico. It is the one whose two \
                    ends are on pins next to each other, 13 and 14 (GP10). The other, from pin 15 \
                    to pin 18, stays on";

/// How long a run by hand has gone on for when the hand is told to pull, in milliseconds.
pub(crate) const LIT: u64 = 300;

/// What fails in a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum What {
    Panel,
    Guard,
    Both,
    Pulled,
}

impl What {
    pub(crate) const ALL: [What; 4] = [What::Panel, What::Guard, What::Both, What::Pulled];

    /// What fails in the run `index`, from 0: as the brain's parts have it for themselves
    /// (`firmware/menu`'s `stands`), and the Pico's program for the hand.
    pub(crate) fn of(index: u32) -> Option<What> {
        let parts = [Part::Panel, Part::Guard].map(|part| stands(part, index));
        match (index < STANDS, parts) {
            (true, [true, false]) => Some(What::Panel),
            (true, [false, true]) => Some(What::Guard),
            (true, [true, true]) => Some(What::Both),
            (false, [false, false]) if index < TRIES => Some(What::Pulled),
            _ => None,
        }
    }

    pub(crate) fn says(self) -> &'static str {
        match self {
            What::Panel => "the panel stood still",
            What::Guard => "the guard stood still",
            What::Both => "the panel and the guard stood still",
            What::Pulled => "a hand pulled the plug's wire",
        }
    }

    fn by_hand(self) -> bool {
        self == What::Pulled
    }

    /// What the screen may say after it.
    pub(crate) fn may_say(self) -> &'static [&'static str] {
        match self {
            What::Panel => &[PANEL],
            // The guard goes on after two seconds, and finds a machine whose last target ran out
            // long ago. That it stood still itself is not among the words the screen has.
            What::Guard => &[RAN_OUT],
            // Whichever of the two the guard looks at first when it goes on.
            What::Both => &[PANEL, RAN_OUT],
            What::Pulled => &[UNPLUGGED],
        }
    }

    /// What its time is from, in words.
    fn from(self) -> &'static str {
        match self.by_hand() {
            true => "the wire was last read to go to a ground",
            false => "the controller's word",
        }
    }

    /// What the Pico times it from, and why its controller is to say that its run ended.
    fn since(self) -> Since {
        match self {
            What::Pulled => Since::Wire,
            _ => Since::Word,
        }
    }

    fn ended(self) -> Ended {
        match self {
            // The guard says Stop.
            What::Panel => Ended::Stop,
            // Nobody says anything, and the last target runs out.
            What::Guard | What::Both => Ended::RanOut,
            What::Pulled => Ended::Wire,
        }
    }

    /// The soonest and the latest that the lights may go off, in microseconds from what the Pico
    /// times it from.
    ///
    /// **The latest.** The Pico's word has gone to its end of the line, and the guard has it by
    /// the end of its next turn: a round and a turn of its own later at the most. The guard's last
    /// target is sent in that turn, and holds for as long as the slider's file says. The panel has
    /// the word from the guard in its next turn, a round after. The guard counts its panel as
    /// still from its own next look, a round after that, and looks once a round.
    ///
    /// **The soonest.** No part has the word before the Pico has said it. A target holds from when
    /// the controller has it, which is no sooner than two of its turns before the word's last byte
    /// went. Both ends count in whole milliseconds.
    pub(crate) fn within(self) -> [u32; 2] {
        let [_, guards] = LINE_TURNS;
        let round = ROUND as u32 * 1_000;
        let guard_has = round + guards;
        let hold = u32::from(SLIDER.hold) * 1_000;
        let still = PANEL_STILL as u32 * 1_000;
        // A millisecond for the line, and for the controller's count of them.
        let line = 1_000 + AT_ONCE;
        match self {
            // The panel is to have stood still for as long as it may, whole rounds of it as the
            // guard counts them from its next look, and then the guard's Stop is to come.
            What::Panel => [
                still - 1_000,
                guard_has + round + round + still.div_ceil(round) * round + guards + line,
            ],
            // The last target runs out, and no sooner.
            What::Guard | What::Both => [hold - 1_000 - AT_ONCE, guard_has + hold + line],
            What::Pulled => [0, AT_ONCE],
        }
    }
}

/// What the controller says ended its run, in words.
fn ended_says(number: u32) -> String {
    let all = [
        (Ended::None, "nothing"),
        (Ended::Stop, "a Stop"),
        (Ended::RanOut, "a target that ran out"),
        (Ended::Button, "the stop button"),
        (Ended::Wire, "the plug's wire"),
        (Ended::Fault, "a fault"),
        (Ended::Asked, "a brain that asked who it is"),
        (Ended::Clock, "its clock going back"),
    ];
    let says = all.iter().find(|(why, _)| theirs::ended(*why) == number);
    match (says, number) {
        (Some((_, says)), _) => (*says).to_owned(),
        (None, NEVER) => "it didn't say".to_owned(),
        (None, number) => format!("the number {number}"),
    }
}

/// What isn't as the plan has it in one try, or nothing.
fn wrong_in(what: What, came: &Came) -> Vec<String> {
    let [least, most] = what.within();
    let unmarked = match what.by_hand() {
        true => "the lights went off before the wire was read open",
        false => "the lights went off before the controller said its word",
    };
    // A try whose time is wrong is held to nothing more: what it says besides is of another try
    // than the plan's.
    let time = match (came.since, came.off) {
        (Since::Nothing, _) => Some("it didn't come to its end".to_owned()),
        (Since::Lit, NEVER) if what.by_hand() => Some("the wire was never read open".to_owned()),
        (_, NEVER) => Some(format!(
            "a light stayed on or the run went on, for {} and more",
            ms(came.on)
        )),
        (since, _) if since != what.since() => Some(unmarked.to_owned()),
        // A hand that pulls in the moment both lights are off, with the run still on, is timed
        // from the wire all the same. Only this tells it.
        _ if came.on == 0 => Some(format!(
            "no light was seen on after {}, so there was nothing to time",
            what.from()
        )),
        (_, off) if off > most => Some(format!(
            "a light may have been on for {}, and {} is the most",
            ms(off),
            ms(most)
        )),
        (_, off) if off < least => Some(format!(
            "the lights went off after {}, sooner than the {} that it takes",
            ms(off),
            ms(least)
        )),
        _ => None,
    };
    if let Some(time) = time {
        return vec![time];
    }
    // The rest is each by itself. At the bench on 2027-01-01 a try had two of them, and only the
    // first was told.
    let mut wrong = Vec::new();
    if came.ended != theirs::ended(what.ended()) {
        wrong.push(format!(
            "the controller says its run was ended by {}, and not by {}",
            ended_says(came.ended),
            ended_says(theirs::ended(what.ended()))
        ));
    }
    if came.fault != 0 {
        wrong.push(format!("the controller told of the fault {}", came.fault));
    }
    if what.by_hand() && came.back == 0 {
        wrong.push("the wire wasn't back while the lights were still looked at".to_owned());
    }
    wrong
}

/// What isn't as the plan has it, of what the Pico found, or nothing.
pub(crate) fn wrong(stood: &Stood) -> Vec<String> {
    let mut wrong = Vec::new();
    if let Some(why) = stood.wrong {
        wrong.push(format!(
            "it ended early, in its try {}: {}",
            stood.starts,
            why.says()
        ));
    }
    if matches!(stood.wrong, Some(Wrong::Dark | Wrong::Wires)) {
        wrong.push(trial::dark(&stood.saw));
    }
    // One that ended early says why, and what it hadn't come to is no more than that.
    if stood.starts != TRIES && stood.wrong.is_none() {
        wrong.push(format!("it started {} times and not {TRIES}", stood.starts));
    }
    if stood.same > 0 {
        wrong.push(format!(
            "{} of its starts had a number that one before had",
            stood.same
        ));
    }
    if stood.turn > TURN {
        wrong.push(format!("a turn took {} microseconds", stood.turn));
    }
    // The last try of one that ended early is the one that went wrong, and is told above.
    let whole = stood
        .begun()
        .len()
        .saturating_sub(usize::from(stood.wrong.is_some()));
    for (index, came) in (0..).zip(stood.begun().iter().take(whole)) {
        let Some(what) = What::of(index) else {
            wrong.push(format!("try {}: the plan has no such try", index + 1));
            continue;
        };
        for why in wrong_in(what, came) {
            wrong.push(format!("try {}, {}: {why}", index + 1, what.says()));
        }
    }
    wrong
}

/// What the Pico found, in lines, and whether it is as the plan has it.
pub(crate) fn lines(stood: &Stood) -> Vec<String> {
    let mut lines = vec![format!(
        "{} starts, {} of them with a number that one before had; the longest turn took {} \
         microseconds",
        stood.starts, stood.same, stood.turn
    )];
    // The last try of one that ended early is the one that went wrong, and is told below.
    let whole = stood
        .begun()
        .len()
        .saturating_sub(usize::from(stood.wrong.is_some()));
    for what in What::ALL {
        let of = |index: &u32| What::of(*index) == Some(what);
        let tries = (0..).zip(stood.begun().iter().take(whole));
        let tries: Vec<&Came> = tries
            .filter(|(index, _)| of(index))
            .map(|(_, c)| c)
            .collect();
        let timed = tries
            .iter()
            .filter(|came| came.since == what.since() && came.off != NEVER);
        let offs: Vec<u32> = timed.map(|came| came.off).collect();
        let (Some(soonest), Some(latest)) = (offs.iter().min(), offs.iter().max()) else {
            lines.push(format!("{}: none of {} timed", what.says(), tries.len()));
            continue;
        };
        let from = what.from();
        let whys: Vec<u32> = tries.iter().map(|came| came.ended).collect();
        let why = match whys.iter().all(|why| *why == whys[0]) {
            true => ended_says(whys[0]),
            false => "not the same each time".to_owned(),
        };
        let mut line = format!(
            "{}: {} of {} timed; the lights were off {} to {} after {from}; its run was ended by \
             {why}, as the controller says",
            what.says(),
            offs.len(),
            tries.len(),
            ms(*soonest),
            ms(*latest)
        );
        let ons = tries.iter().map(|came| came.on);
        let (first, last) = (ons.clone().min().unwrap_or(0), ons.max().unwrap_or(0));
        line += &format!("; a light was last seen on {first} to {last} microseconds after it");
        if what.by_hand() {
            let back = tries.iter().map(|came| came.back).min().unwrap_or(0);
            line += &format!(
                "; the wire was back for the last {} and more of the time the lights were looked \
                 at",
                ms(back)
            );
        }
        lines.push(line);
    }
    let wrong = wrong(stood);
    if wrong.is_empty() {
        lines.push("all of it is as the plan has it".into());
    }
    lines.extend(wrong.iter().map(|w| format!("NOT AS PLANNED: {w}")));
    lines
}

/// What isn't as the plan has it, of what the screen said.
pub(crate) fn wrong_said(seen: &Worked) -> Vec<String> {
    let mut wrong = Vec::new();
    if seen.whys.len() != TRIES as usize {
        let runs = seen.whys.len();
        wrong.push(format!("there were {runs} runs and not {TRIES}"));
    }
    for (index, why) in (0..).zip(&seen.whys) {
        let Some(what) = What::of(index) else {
            continue;
        };
        if !what.may_say().contains(&why.as_str()) {
            wrong.push(format!(
                "run {}, {}: the screen said {why:?}",
                index + 1,
                what.says()
            ));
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

/// What both ends say, and what of it isn't as the plan has it, for each of which it is an error.
pub(crate) fn held(seen: &Worked, stood: &Stood) -> Result<Vec<String>> {
    let mut lines = vec![format!(
        "a key started each of {} runs, and none began in the {QUIET} ms before it, nor while the \
         Pico still looked at its lights",
        seen.whys.len()
    )];
    for what in What::ALL {
        let of = |index: &u32| What::of(*index) == Some(what);
        let whys = (0..).zip(&seen.whys).filter(|(index, _)| of(index));
        let mut times = std::collections::BTreeMap::new();
        for (_, why) in whys {
            *times.entry(why.as_str()).or_insert(0) += 1;
        }
        let said = times.iter().map(|(why, n)| format!("{why:?} {n} times"));
        let said: Vec<String> = said.collect();
        lines.push(format!(
            "{}: the screen said {}",
            what.says(),
            said.join(" and ")
        ));
    }
    if let Some([panel, guard]) = seen.longest {
        lines.push(format!(
            "the longest turns: {panel} us for the panel, {guard} for the guard"
        ));
    }
    if let Some([lost, cut]) = seen.line {
        lines.push(format!(
            "the guard's port lost bytes or had them damaged {lost} times, and it cut {cut} messages"
        ));
    }
    lines.push("what the Pico says:".into());
    lines.extend(self::lines(stood));
    let bad = wrong_said(seen);
    lines.extend(bad.iter().map(|w| format!("NOT AS PLANNED: {w}")));
    match bad.is_empty() && wrong(stood).is_empty() {
        true => Ok(lines),
        false => Err(lines.join("\n")),
    }
}

/// Lets `ms` pass by the run's clock, in which no run may begin.
fn quiet(s: &mut Sitting, ms: u64, run: &str) -> Result<()> {
    let to = s.now + ms;
    s.until("time passes", ms + 1_000, |s| s.now >= to || s.runs())?;
    match s.runs() {
        true => Err(format!("{run}: it began, and nobody pressed a key\n{s}")),
        false => Ok(()),
    }
}

/// Presses the key for each run, once the brain finds the machine ready and has for a while, and
/// tells the hand what to do in those that are its own.
fn works(s: &mut Sitting, say: &mut dyn FnMut(&str)) -> Result<Worked> {
    s.until("every part takes turns", 10_000, Sitting::is_up)?;
    let mut seen = Worked {
        whys: Vec::new(),
        longest: None,
        line: None,
    };
    let tries = TRIES as usize;
    // Said before the first run: at the bench on 2027-01-01 it was said a second before the first
    // pull, as "the short one", and the person there did not know which wire was meant.
    say(&format!(
        "the last three of the {tries} runs are by hand, in about four minutes. Find the plug's \
         wire now: {WIRE}"
    ));
    let (mut told, mut out) = (false, 0);
    while seen.whys.len() < tries {
        let which = seen.whys.len();
        let hand = which >= STANDS as usize;
        let run = format!("run {} of {tries}", which + 1);
        let of = |e: String| format!("{run}: {e}");
        s.until("the machine is ready", 10_000, |s| {
            joined::is_ready(s) || s.runs()
        })
        .map_err(of)?;
        quiet(s, QUIET, &run)?;
        // What was there may have been the last of a machine that has gone since.
        if !joined::is_ready(s) {
            continue;
        }
        seen.longest = s.terminal.longest().or(seen.longest);
        seen.line = s.terminal.line().or(seen.line);
        if hand && !told {
            told = true;
            say(&format!("the next three runs are by hand: {WIRE}"));
        }
        s.key(PICK[0])?;
        // With the wire still out the controller begins nothing, and no light came on. The screen
        // may have said that it runs for a moment, or not.
        let began = s.until("it runs", 2_000, Sitting::runs);
        if began.is_ok() {
            let to = s.now + LIT;
            s.until("time passes", LIT + 1_000, |s| s.now >= to || !s.runs())?;
        }
        if hand && !s.runs() && joined::why(s) == Some(HELD) && out < STILL_OUT {
            out += 1;
            say(&format!(
                "{run}: the plug's wire is still out: PUT IT BACK IN"
            ));
            quiet(s, 3_000, &run)?;
            continue;
        }
        began.map_err(of)?;
        if hand && s.runs() {
            say(&format!("{run}: PULL THE PLUG'S WIRE NOW"));
        }
        let long = if hand { PULLS_WITHIN } else { 6_000 };
        s.until("the run is over", long, |s| !s.runs())
            .map_err(of)?;
        s.until("the screen says why", 1_000, |s| joined::why(s).is_some())
            .map_err(of)?;
        let why = joined::why(s).unwrap_or_default();
        seen.whys.push(why.to_owned());
        if hand {
            say(&format!("{run}: PUT THE WIRE BACK IN NOW"));
        }
        // The Pico looks at its lights for a while yet, and starts its chip again only then. A key
        // before that would bring them on again.
        let looks = match hand {
            true => theirs::HAND_WATCHES,
            false => theirs::WATCHES,
        };
        quiet(s, u64::from(looks) / 1_000 + 1_000, &run)?;
    }
    // The Pico is the adapter again, which says nothing by itself.
    s.until("the brain finds nobody there", 5_000, |s| {
        s.terminal.says("nothing answers: plug a machine in")
    })?;
    Ok(seen)
}

/// Asks the Pico for what this trial found, over the second of its two ports.
pub fn ask(port: &mut Conversation) -> Result<Stood> {
    port.send(&[Ask::TellTheirs.letter()])?;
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
    Stood::read(&text).ok_or_else(|| format!("what the Pico said is no such trial's: {text:?}"))
}

/// Asks for it over the device file `port`, or gives nothing while that isn't there. What it says
/// is kept in the file `log`.
fn looks(port: &Path, log: PathBuf) -> impl FnMut() -> Option<Result<Stood>> {
    move || {
        if !port.exists() {
            return None;
        }
        let with = Conversation::on(port, Kernel::Verified, log.clone());
        Some(with.and_then(|mut with| ask(&mut with)))
    }
}

/// Looks until the Pico's port is there again and it has said what it found. `look` gives nothing
/// while the port isn't there, as it isn't while the trial goes on.
fn watched(
    mut look: impl FnMut() -> Option<Result<Stood>>,
    long: Duration,
    between: Duration,
) -> Result<Stood> {
    let until = Instant::now() + long;
    let mut last = "the Pico's port isn't there".to_owned();
    loop {
        match look() {
            Some(Ok(stood)) => return Ok(stood),
            // The port is there for a moment before it answers.
            Some(Err(why)) => last = why,
            None => {}
        }
        if Instant::now() >= until {
            return Err(format!("the Pico didn't say what it found: {last}"));
        }
        std::thread::sleep(between);
    }
}

/// How long the Pico is asked for what it found, once the brain's run is over. After one that
/// stopped `short` the Pico is in a try still: a hand's gives up only after two minutes, and the
/// one after it waits as long for its lights before the trial ends.
pub(crate) fn asked_for(short: bool) -> Duration {
    let its_try = match short {
        true => Duration::from_micros((HAND_GIVEN_UP + HAND_COMES_ON).into()),
        false => Duration::from_millis(FOR),
    };
    its_try + BACK_WITHIN
}

/// The trial's run, over the board's serial port and the Pico's two, with the image as
/// `cargo xtask board brain-line-stands` last built it: it builds nothing. The Pico runs
/// `pico/controller-trial`, and its run by itself is over. The wires are found right first, as
/// `board-wires` does, by the Pico as the adapter, and then the board's second port stays on. It is
/// an error if anything isn't as the plan has it, which it says.
///
/// What the board's first port gave is kept as `brain-stands.raw` beside the image.
pub fn board(port: &Path, line: &Path, words: &Path) -> Result<Vec<String>> {
    let kernel = Kernel::Verified;
    let (env, _) = Env::new()?;
    let dir = System::BrainOnALineStands.dir(&env, kernel, Machine::Star64);
    let image = crate::image_in(&dir)?;
    let port = Conversation::on(port, kernel, dir.join("brain-stands.raw"))?;
    let asking = Asking::on(line, words)?;
    let since = std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH);
    let left = table::left_at(since.unwrap_or_default());
    let began = Instant::now();
    let clock = move |_| u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
    let look = looks(words, env.out.join("controller-stands.raw"));
    let clocks = (Box::new(clock) as ScreenClock, Duration::from_millis(1));
    played(port, asking, &image, left, clocks, look, |now| {
        println!("{now}");
    })
}

/// [`board`], with the ports open. `left` is the byte left for the guard's number. `look` asks the
/// Pico for what it found once its port is there again, and `say` tells of it meanwhile, and tells
/// the hand what to do.
pub(crate) fn played(
    port: Conversation,
    mut asking: Asking,
    image: &[u8],
    left: u8,
    (screen, waits): (ScreenClock, Duration),
    look: impl FnMut() -> Option<Result<Stood>>,
    mut say: impl FnMut(&str),
) -> Result<Vec<String>> {
    // Its run by itself is to be over, and as planned.
    let before = trial::ask(&mut asking.words)?;
    say("what the Pico says of its run by itself, or of its last with the board:");
    trial::lines(&before).iter().for_each(|line| say(line));
    if let Some(why) = before.wrong.filter(|_| !before.far) {
        return Err(format!(
            "nothing was started: the Pico's run by itself ended early: {}",
            why.says()
        ));
    }
    let (mut wires_right, mut begun) = (None, false);
    let (its_wires, its_begun) = (&mut wires_right, &mut begun);
    let last = move |c: &mut Conversation| {
        *its_wires = Some(wires::ask(c, &mut asking, Then::StaysOn(left))?);
        joined::begins(&mut asking, Ask::GoesTheirs)?;
        *its_begun = true;
        Ok(())
    };
    let ran = run_after(port, image, last, screen, None, waits, |s| {
        works(s, &mut say)
    });
    let stays = "the board's second port stays on until it is reset";
    if !begun {
        // The error is the start's: the image in RAM, a wire, or the Pico's own no.
        let why = ran.err().unwrap_or_else(|| "nothing was started".into());
        return Err(match wires_right {
            Some(_) => format!("{why}; {stays}"),
            None => why,
        });
    }
    // One that stopped short is asked all the same, once it has given up its try.
    let long = asked_for(ran.is_err());
    if ran.is_err() {
        say(&format!(
            "the run stopped short: the Pico is asked for what it found for up to {} seconds, \
             which is how long it can take to give up a hand's try",
            long.as_secs()
        ));
    }
    let found = watched(look, long, BETWEEN);
    let (seen, stood) = match (ran, found) {
        (Ok(seen), Ok(stood)) => (seen, stood),
        (ran, found) => {
            let pico = match &found {
                Ok(stood) => lines(stood).join("\n"),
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
    match held(&seen, &stood) {
        Ok(lines) => Ok([all, lines].concat()),
        Err(lines) => Err(format!("{}\n{lines}\n{stays}", all.join("\n"))),
    }
}
