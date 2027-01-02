//! A part of the brain, on seL4, as what sets the rate of the chip's pulses
//! (`docs/massage-table.md`, "A table with no controllers, step by step"), with the pulse meter
//! looking on.
//!
//! The image is the brain's whose table part holds the pulse block's page (`brain-pulsed`). That
//! part makes the block stand still at its first turn. While a run is on it has the block make
//! pulses at four rates, one after another, each for four seconds, from when the run began; and
//! when the run is over it makes the block stand still again (`tentzhen_menu::stands::pulses`).
//! The rates are the four that were measured from U-Boot's prompt ([`crate::pulses`]). The
//! pulses of one rate are ended whole a turn of the part's before those of the next begin
//! (`tentzhen-jh7110-pulses`), so a change of rate has some 12 ms without a pulse in it.
//!
//! So the pulses that `board-pulses` left on are to end while the image is started; to begin
//! at the key that begins a run, at the first rate; to go through the four in their order; and
//! to end at the key that stops the run. How long after each key is told, and is held to
//! nothing: no paper gives it.
//!
//! What this cannot tell: how long a rate was held, but to one of the meter's reports, which is
//! 0.8 s, and a rate that is held for less than it is to be is refused only if it is not wholly
//! there for three reports; and, on the kernel that does not print, whether a pulse was lost
//! or added where a rate was changed, since the pulses are timed there and not counted.
//!
//! On the kernel that prints, the table part tells how many pulses went out, by the block's own
//! count, among the screen's bytes. That is held to how many times the meter's pin rose in the
//! run, by the meter's chip's own count ([`Counted`], `board-counted`).

use std::path::Path;
use std::time::{Duration, Instant};

use tentzhen_jh7110_pulses::Sent;
use tentzhen_menu::panel::PICK;
use tentzhen_menu::stands::{HOLDS, RATES};
use tentzhen_pulse_meter::{Report, WINDOW, WINDOWS};

use crate::brain::{ScreenClock, Sitting, run_after};
use crate::guard::Conversation;
use crate::pulses::{Meter, Rate, STAYS};
use crate::stop::{AFTER, ended};
use crate::watched::unread;
use crate::{Env, Kernel, Machine, Result, System};

/// The key that stops a run: any but the few that a run takes does.
pub const STOP: u8 = b' ';
/// What a time between two pulses may be as `board-pulses` leaves them, in microseconds: a tenth
/// either way of the 50 to 51 that it found on the board (record
/// `2027-01-02-vf2-pico2w-pulses`).
pub const LEFT: (u32, u32) = (45, 56);
/// How many of the meter's reports are to have no pulse in them before the key that begins a
/// run, once those it told unread are read.
pub const STILL: usize = 3;
/// How many reports the pulses may take to begin after that key.
pub const BEGINS: usize = 3;
/// How many reports in a row are to be wholly at each rate: a rate is held for five.
pub const WHOLLY: usize = 3;
/// How many reports in a row may be at no one rate, where the rate is changed.
pub const BETWEEN: usize = 2;
/// How many stretches of a report in which the rate is changed may be without two pulses. The
/// pulses of one rate are ended whole a turn of the table part's before those of the next
/// begin (`tentzhen-jh7110-pulses`): 12 ms and a pulse's time, and a stretch is 8 ms.
pub const GAP: u32 = 3;
/// How many reports there may be from the first of a rate to the first that is wholly at the
/// next, at the most. A rate is held for five, the change falls within one, and the first
/// rate's are counted from the report in which the pulses began. There is no least: a rate
/// that is not wholly there for [`WHOLLY`] reports is refused as it is.
pub const HELD: usize = 7;
/// How many reports the run's pulses are looked at for, at the most.
pub const RUN: usize = 40;
/// How many reports the pulses may go on for after the key that stops the run.
pub const ENDS: usize = 3;
/// How many listens the board's line is given to go quiet, at the most, before the screen is
/// asked whether a run is on.
pub const SETTLES: usize = 2_000;

/// How many listens in a row are to bring nothing from the board's line before the screen is
/// taken for what the brain shows. A listen waits a millisecond at the bench, so that is 50 ms
/// there. How long this lab's serial adapter holds back what the board sent was not measured.
pub const QUIET: usize = 50;
/// What is said after whatever went wrong once the image was started.
pub const LEFT_RUNNING: &str = "the brain still runs, and its pulses may be on: the board is to \
                                be reset before the meter loses its power";

/// A stretch of the meter's, and a report, in milliseconds.
const STRETCH_MS: u64 = WINDOW as u64 / 1_000;
const REPORT_MS: u64 = STRETCH_MS * WINDOWS as u64;
// Each rate is held for a whole number of reports, which is what `WHOLLY` and `HELD` are of.
const _: () = assert!(HOLDS == 5 * REPORT_MS);
const _: () = assert!(WHOLLY < 5 && 5 < HELD);
const _: () = assert!(RUN > RATES.len() * (5 + BETWEEN) + WHOLLY);
// The rate that `board-pulses` leaves is one of them.
const _: () = assert!(RATES[2] == STAYS);

/// What a run found.
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    /// The pulses as `board-pulses` left them, in the meter's first report.
    pub left_on: Rate,
    /// The reports that the meter told unread while the image was started and someone lay down:
    /// how many there were, and how many of the first had pulses in every stretch, with what
    /// those found.
    pub unread: usize,
    pub went_on: usize,
    pub before: Rate,
    /// The meter's pin while the block stood still before the run: whether any report read it
    /// high, and any low.
    pub still: (bool, bool),
    /// How long after the key that begins a run the pulses began, in milliseconds: the least and
    /// the most it can have been ([`began`]).
    pub began: (u64, u64),
    /// What the reports that were wholly at each rate found, how many reports there were from
    /// the first of each rate to the first that was wholly at the next, how many were at no
    /// one rate, and how many stretches of those were without two pulses.
    pub rates: [Rate; RATES.len()],
    pub held: [usize; RATES.len() - 1],
    pub between: usize,
    pub gaps: u32,
    /// How long after the key that stops the run the pulses ended, in milliseconds
    /// ([`ended`]), and the meter's pin in the reports after.
    pub ended: (u64, u64),
    pub after: (bool, bool),
    /// On the kernel that prints: how many pulses went out in the run, by both counts.
    pub counted: Option<Counted>,
}

/// How many pulses went out in a run. `meter` is how many times the meter's pin rose from the
/// end of its last report before the key that begins a run to the end of its last report after
/// the pulses ended, by its chip's own count. `brain` is what the table's part told once the
/// pulses had ended: the least and the most that went out since it first had the block stand
/// still, by the block's own count, having told that none had before the key. The meter's is
/// within the part's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Counted {
    pub meter: u64,
    pub brain: Sent,
}

/// What the table's part told last of how many pulses went out, in words.
fn told(count: Option<&Option<Sent>>) -> String {
    match count {
        None => "told nothing".into(),
        Some(None) => "told that it does not know how many pulses went out".into(),
        Some(Some(Sent { least, most })) if least == most => {
            format!("told that {least} pulses went out")
        }
        Some(Some(Sent { least, most })) => format!("told that {least} to {most} pulses went out"),
    }
}

/// The least and the most that a time between two pulses may be found to be at `counts` of the
/// block's clock, in microseconds, where it was found to be `left.0` to `left.1` at [`STAYS`].
/// A pulse takes one count more than the number written (record
/// `2027-01-02-vf2-pico2w-pulses`), and the meter gives a time to the microsecond: so a pulse
/// at [`STAYS`] may take a microsecond less than the least that was found, or one more than the
/// most, and a time at `counts` may be found a microsecond either side of what a pulse takes.
pub fn times_at(left: (u32, u32), counts: u32) -> (u32, u32) {
    let (of, to) = (u64::from(counts) + 1, u64::from(STAYS) + 1);
    let least = (u64::from(left.0.saturating_sub(1)) * of / to).saturating_sub(1);
    let most = (u64::from(left.1 + 1) * of).div_ceil(to) + 1;
    (least as u32, most as u32)
}

/// Which of the rates a report is wholly at, if it is at one: every stretch of it had two
/// pulses, and every time between two was one that this rate gives ([`times_at`]).
pub fn rate_of(report: &Report, left: (u32, u32)) -> Option<usize> {
    let within = |counts: &u32| {
        let (least, most) = times_at(left, *counts);
        least <= report.least && report.most <= most
    };
    // A report with two pulses in every stretch has times.
    match report.silent == 0 {
        true => RATES.iter().position(within),
        false => None,
    }
}

/// How long after the key the pulses began, in milliseconds: the least and the most it can have
/// been. The meter began again once the key was sent. `before` of its stretches went by in
/// reports with no pulse at all; the report with the first pulses had `silent` stretches
/// without two, which are taken to be its first, and was got `took` after the key's sending
/// was begun, by this computer's clock. `pulse` is how long the first rate's pulse takes at the
/// most, in milliseconds, rounded up.
///
/// A stretch is no shorter than the meter's program makes it. The last stretch without two
/// pulses ended no sooner than all of them take, and the first pulse came less than a pulse
/// before its end, or it would have had two: that is the least. And two pulses had come by the
/// end of the stretch after it, after which the report's other stretches went by before it was
/// got: that is the most.
pub fn began(before: u64, silent: u32, took: Duration, pulse: u64) -> (u64, u64) {
    let after = u64::from(WINDOWS.saturating_sub(silent + 1)) * STRETCH_MS;
    (
        ((before + u64::from(silent)) * STRETCH_MS).saturating_sub(pulse),
        (took.as_millis() as u64 + 1).saturating_sub(after),
    )
}

impl Set {
    pub fn lines(&self) -> Vec<String> {
        let seconds = |reports: usize| (reports as u64 * REPORT_MS) as f64 / 1e3;
        let pulses = |rate: &Rate| {
            format!(
                "{} times between two pulses, each {} to {} us",
                rate.times, rate.least, rate.most
            )
        };
        let pin = |(high, low): (bool, bool)| match (high, low) {
            (true, false) => "high",
            (false, true) => "low",
            _ => "high and low",
        };
        let mut lines = vec![
            format!(
                "before the image was started, as board-pulses left them: {}",
                pulses(&self.left_on)
            ),
            format!(
                "while the image was started and someone lay down the meter told {} reports: \
                 the first {} had pulses in every stretch ({}), and then the table's part had \
                 the block stand still",
                self.unread,
                self.went_on,
                pulses(&self.before)
            ),
            format!(
                "for {:.1} s more no pulse came, and the meter's pin read {}",
                seconds(STILL),
                pin(self.still)
            ),
            format!(
                "the pulses began {} to {} ms after the key that begins a run was sent",
                self.began.0, self.began.1
            ),
        ];
        let left = (self.left_on.least, self.left_on.most);
        for (at, (counts, rate)) in RATES.iter().zip(&self.rates).enumerate() {
            let (least, most) = times_at(left, *counts);
            let held = match self.held.get(at) {
                Some(held) => format!("; the next rate came {held} reports after this one"),
                None => String::new(),
            };
            lines.push(format!(
                "at {counts} counts, which is to give {least} to {most} us: {}{held}",
                pulses(rate)
            ));
        }
        lines.extend([
            format!(
                "{} reports were at no one rate, where the rate was changed, and {} stretches \
                 of theirs were without two pulses: the pulses of one rate are ended whole a \
                 turn of the part's before those of the next begin. No other stretch of the run \
                 was without two pulses once they had begun",
                self.between, self.gaps
            ),
            format!(
                "the pulses ended {} to {} ms after the key that stops the run was sent",
                self.ended.0, self.ended.1
            ),
            format!(
                "in the {AFTER} reports after that no pulse came, and the meter's pin read {}",
                pin(self.after)
            ),
        ]);
        if let Some(Counted { meter, brain }) = &self.counted {
            lines.push(format!(
                "of how many pulses went out in the run the table's part {}, by the block's own \
                 count, and the meter's pin rose {meter} times, by its chip's own count{}",
                told(Some(&Some(*brain))),
                match brain.least == brain.most {
                    true => ": the same",
                    false => ", which is within that: the part was held up as it ended a rate",
                }
            ));
        }
        lines.push(
            "the brain still runs, with its pulses off: the board is to be reset before the \
             meter loses its power"
                .into(),
        );
        lines
    }
}

/// Starts the image, which is to be in the board's RAM already, with U-Boot at its prompt and
/// the chip's pulses on as `board-pulses` leaves them, and the meter looking on. `time` is this
/// computer's clock, and `clock` the same in milliseconds for the screen's waits; each look at
/// the board's port waits `waits`.
///
/// Nothing is typed unless steady pulses come to the meter at the rate they were left at. Then
/// the image is started, and by the screen someone lies down on the pretend table and every
/// tool is said to be clean. By then the pulses are to have ended, and not to have come again.
/// The key that begins a run is sent, and the pulses are to begin, to go through the four rates
/// in their order, each held as long as it is to be, with no stretch without two pulses but
/// where the rate is changed ([`GAP`]). The key that stops the run is sent, and the pulses are
/// to end and not to come again. On the kernel that prints, the table part is to have told that
/// no pulse went out before the first key, and to tell how many did once they have ended, which
/// is held to the meter's count ([`Counted`]).
pub fn run(
    board: Conversation,
    meter: &mut Meter,
    image: &[u8],
    time: &dyn Fn() -> Duration,
    clock: ScreenClock,
    waits: Duration,
) -> Result<Set> {
    let went = left_on(meter).and_then(|left_on| {
        let by = |s: &mut Sitting| {
            by(s, meter, time, left_on, waits).map_err(|e| format!("{e}\n{LEFT_RUNNING}"))
        };
        run_after(board, image, |_| Ok(()), clock, None, waits, by)
    });
    let kept = meter.keep();
    let set = went?;
    kept?;
    Ok(set)
}

/// Whether pulses are as `board-pulses` leaves them: two in every stretch, as far apart as
/// [`LEFT`] has it, and as steady as the meter can tell. A report with no time in it has a
/// least of nothing.
pub fn as_left(rate: &Rate) -> bool {
    rate.silent == 0 && LEFT.0 <= rate.least && rate.most <= LEFT.1 && rate.steady()
}

/// What the pin read at the end of each of some reports: whether any found it high, and
/// whether any found it low.
pub fn levels(reports: &[Report]) -> (bool, bool) {
    (
        reports.iter().any(|report| report.high),
        reports.iter().any(|report| !report.high),
    )
}

/// The meter is the one this tool reads, and its first report is of pulses as `board-pulses`
/// leaves them ([`as_left`]).
fn left_on(meter: &mut Meter) -> Result<Rate> {
    meter.named()?;
    let rate = Rate::of(STAYS, &meter.fresh(1)?);
    match as_left(&rate) {
        true => Ok(rate),
        false => Err(format!(
            "no steady pulses come to the meter as board-pulses leaves them, and nothing was \
             typed: {} times, each {} to {} us, and {} stretches without two. It is to be run \
             first",
            rate.times, rate.least, rate.most, rate.silent
        )),
    }
}

/// Whether a run is on, as the screen has it once the board's line has given all it has: it
/// is listened to until [`QUIET`] listens in a row have brought nothing, or for [`SETTLES`]
/// listens, each of which waits `waits`. A look takes one read of the port's, and a brain with a
/// run on writes more than that between two of the meter's reports: by looks alone, one a
/// report, the screen falls behind the brain.
fn runs(s: &mut Sitting, waits: Duration) -> Result<bool> {
    let mut quiet = 0;
    for _ in 0..SETTLES {
        quiet = match s.port.listen(Instant::now() + waits)? {
            true => 0,
            false => quiet + 1,
        };
        if quiet == QUIET {
            break;
        }
    }
    s.look()?;
    Ok(s.runs())
}

fn by(
    s: &mut Sitting,
    meter: &mut Meter,
    time: &dyn Fn() -> Duration,
    left_on: Rate,
    waits: Duration,
) -> Result<Set> {
    let left = (left_on.least, left_on.most);
    let stays = RATES.iter().position(|counts| *counts == STAYS);
    s.lies_down()?;
    // What the meter told unread: the pulses as they were left on, then their end, then none.
    let started = unread(meter)?;
    let went_on = started
        .iter()
        .take_while(|report| rate_of(report, left) == stays)
        .count();
    let rest = &started[went_on..];
    let still = match rest.split_first() {
        None => {
            return Err(format!(
                "the pulses went on while the image was started and someone lay down, in all \
                 {} reports that the meter told: the table's part did not have the block stand \
                 still\n{s}",
                started.len()
            ));
        }
        // The report in which they ended, or the first with none if they ended between two.
        Some((_, still)) => still,
    };
    if let Some(again) = still.iter().find(|report| report.times > 0) {
        return Err(format!(
            "pulses came once the table's part had the block stand still, before any key: {:?}",
            again.line().as_str()
        ));
    }
    let mut stood = Vec::new();
    for number in 0..STILL {
        let report = meter.report(number)?;
        if report.times > 0 {
            return Err(format!(
                "pulses came with no run on, in the meter's report {number}: {:?}",
                report.line().as_str()
            ));
        }
        stood.push(report);
        s.look()?;
    }
    if !s.terminal.says("every tool is clean") {
        return Err(format!("the menu is gone, and no key was sent\n{s}"));
    }
    // On the kernel that prints, the table's part has told by now that no pulse went out since
    // it had the block stand still. The meter's count at the end of its last report is what
    // the run's pulses are counted from: the meter's count goes on when it begins again.
    let from_count = match s.counting() {
        false => None,
        true => {
            runs(s, waits)?;
            let none = Sent { least: 0, most: 0 };
            if s.counts.last() != Some(&Some(none)) {
                return Err(format!(
                    "the table's part was to tell that no pulse went out since it had the block \
                     stand still, and {}; no key was sent\n{s}",
                    told(s.counts.last())
                ));
            }
            Some((
                s.counts.len(),
                stood.last().map_or(0, |report| report.rises),
            ))
        }
    };

    // The key that begins a run. The meter begins again once it is sent, so its stretches from
    // here on are all after it.
    let from = time();
    s.key(PICK[0])?;
    meter.begin()?;
    let (mut number, mut before) = (0, 0);
    let (first, took) = loop {
        if number == BEGINS {
            let _ = s.look();
            return Err(format!(
                "no pulse came in {:.1} s after the key that begins a run: the table's part \
                 set no rate\n{s}",
                (number as u64 * REPORT_MS) as f64 / 1e3
            ));
        }
        let report = meter.report(number)?;
        let got = time();
        number += 1;
        s.look()?;
        if report.times > 0 {
            break (report, got - from);
        }
        before += u64::from(WINDOWS);
    };
    let pulse = u64::from(times_at(left, RATES[0]).1).div_ceil(1_000);
    let began = began(before, first.silent, took, pulse);

    // The four rates, in their order. The report in which the pulses began is the first rate's
    // first, whatever it holds.
    let mut wholly: [Vec<Report>; RATES.len()] = Default::default();
    let mut held = [0; RATES.len() - 1];
    let (mut at, mut since) = (0, number - 1);
    let (mut odd, mut between, mut gaps) = (0, 0, 0);
    // Whether a report since the last that was at a rate had a stretch without two pulses.
    let mut gap = false;
    while at + 1 < RATES.len() || wholly[at].len() < WHOLLY {
        if number == RUN {
            return Err(format!(
                "the pulses did not go through the {} rates in {RUN} reports: they were at {} \
                 counts last\n{s}",
                RATES.len(),
                RATES[at]
            ));
        }
        let report = meter.report(number)?;
        number += 1;
        s.look()?;
        // A stretch without two pulses is where the rate is changed, and nowhere else: the
        // first report after it that is wholly at a rate is to be at the next one.
        let again = gap && rate_of(&report, left) == Some(at);
        if report.silent > GAP || again {
            return Err(match runs(s, waits)? {
                true if again => format!(
                    "the pulses stood still and went on at {} counts, which is no change of \
                     rate: {:?}\n{s}",
                    RATES[at],
                    report.line().as_str()
                ),
                true => format!(
                    "the pulses ended with the run on, at {} counts: {:?}\n{s}",
                    RATES[at],
                    report.line().as_str()
                ),
                false => format!(
                    "the run was over by itself at {} counts, before its pulses had gone \
                     through the rates\n{s}",
                    RATES[at]
                ),
            });
        }
        match rate_of(&report, left) {
            Some(rate) if rate == at => {}
            Some(rate) if rate == at + 1 && wholly[at].len() >= WHOLLY => {
                held[at] = number - 1 - since;
                if held[at] > HELD {
                    return Err(format!(
                        "{} counts were held for {} reports, and were to be for {HELD} at the \
                         most",
                        RATES[at], held[at]
                    ));
                }
                (at, since, gap) = (rate, number - 1, false);
            }
            _ => {
                (odd, between) = (odd + 1, between + 1);
                gap |= report.silent > 0;
                gaps += report.silent;
                if odd > BETWEEN {
                    return Err(format!(
                        "the pulses are not at the rates in their order: after {} counts, {:?}",
                        RATES[at],
                        report.line().as_str()
                    ));
                }
                continue;
            }
        }
        odd = 0;
        wholly[at].push(report);
    }
    if !runs(s, waits)? {
        return Err(format!(
            "the run was over by itself, before the key that stops it\n{s}"
        ));
    }

    // The key that stops the run.
    let from = time();
    s.key(STOP)?;
    meter.begin()?;
    let (mut pulsing, mut number) = (0, 0);
    let (silent, took) = loop {
        if number == ENDS {
            let _ = s.look();
            return Err(format!(
                "the pulses went on for {:.1} s after the key that stops a run: the table's \
                 part did not have the block stand still\n{s}",
                (number as u64 * REPORT_MS) as f64 / 1e3
            ));
        }
        let report = meter.report(number)?;
        let got = time();
        number += 1;
        pulsing += u64::from(WINDOWS - report.silent);
        if report.silent > 0 {
            break (report.silent, got - from);
        }
    };
    let after: Vec<Report> = (number..number + AFTER)
        .map(|number| meter.report(number))
        .collect::<Result<_>>()?;
    if after.iter().any(|report| report.times > 0) {
        return Err(format!(
            "the pulses ended and came again, within {AFTER} reports"
        ));
    }
    // What the table's part told once the pulses had ended, and what the meter counted.
    let counted = match from_count {
        None => None,
        Some((before, from)) => {
            runs(s, waits)?;
            let to = after.last().map_or(0, |report| report.rises);
            let meter = to.saturating_sub(from);
            match s.counts[before..].last() {
                Some(Some(brain)) if brain.least <= meter && meter <= brain.most => Some(Counted {
                    meter,
                    brain: *brain,
                }),
                count => {
                    return Err(format!(
                        "of how many pulses went out in the run the table's part {} once they \
                         had ended, and the meter's pin rose {meter} times, by its chip's own \
                         count\n{s}",
                        told(count)
                    ));
                }
            }
        }
    };
    let mut rates = wholly.iter().zip(RATES);
    Ok(Set {
        left_on,
        unread: started.len(),
        went_on,
        before: Rate::of(STAYS, &started[..went_on]),
        still: levels(&stood),
        began,
        rates: std::array::from_fn(|_| {
            let (reports, counts) = rates.next().expect("as many as there are rates");
            Rate::of(counts, reports)
        }),
        held,
        between,
        gaps,
        ended: ended(pulsing, silent, took),
        after: levels(&after),
        counted,
    })
}

/// [`run`] over the board's serial port and the meter's first, by their device files, with the
/// image as `cargo xtask board brain-pulsed` last built it: it builds nothing, so that the file
/// is the one that was loaded. It loads nothing into the board, and starts what is loaded. What
/// the board's port gave is kept as `brain-pulsed.raw` beside the image, and the meter's as
/// `pulsed-meter.raw`.
pub fn board(board: &Path, meter: &Path) -> Result<Vec<String>> {
    board_on(Kernel::Verified, board, meter)
}

/// The same with the image as `cargo xtask board-debug brain-pulsed` last built it, on the
/// kernel that prints: the table's part tells how many pulses went out among the screen's
/// bytes, which is held to what the meter counted.
pub fn counted(board: &Path, meter: &Path) -> Result<Vec<String>> {
    board_on(Kernel::Debug, board, meter)
}

fn board_on(kernel: Kernel, board: &Path, meter: &Path) -> Result<Vec<String>> {
    let (env, _) = Env::new()?;
    let dir = System::BrainPulsed.dir(&env, kernel, Machine::Star64);
    let image = crate::image_in(&dir)?;
    let c = Conversation::on(board, kernel, dir.join("brain-pulsed.raw"))?;
    let meter = Conversation::on(meter, kernel, dir.join("pulsed-meter.raw"))?;
    let began = Instant::now();
    let clock = move |_| u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
    let waits = Duration::from_millis(1);
    let time = || began.elapsed();
    run(
        c,
        &mut Meter::over(meter),
        &image,
        &time,
        Box::new(clock),
        waits,
    )
    .map(|set| set.lines())
}
