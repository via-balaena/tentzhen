//! The chip's own watchdog, fed by the brain's guard on seL4, as what stops the chip's pulses once
//! that guard runs no more (`docs/massage-table.md`, "A table with no controllers, step by
//! step"), with the pulse meter looking on.
//!
//! The image is the brain's whose guard holds the watchdog's page (`brain-watched`). That guard
//! starts the watchdog with 50 ms to count, feeds it at the end of each of its turns, and stops
//! for good on purpose at the end of the turn in which a run has begun. By the chip maker's
//! drivers the watchdog starts the chip again once its count has gone by twice with no feed
//! ([`crate::stop`]). So the pulses are to go on for as long as the brain runs and nobody begins
//! a run, and to end a tenth of a second after the key that begins one.
//!
//! The guard's partition holds neither the watchdog's clocks nor its resets, so U-Boot is had
//! to switch the one on and release the other before it starts the image ([`stop::ready`]).
//!
//! What this cannot tell apart: a guard that did not stop, and a watchdog that started nothing
//! again. In both the pulses go on after the key.

use std::path::Path;
use std::time::{Duration, Instant};

use tentzhen_menu::panel::PICK;
use tentzhen_partition_abi as abi;
use tentzhen_pulse_meter::{Report, WINDOW, WINDOWS};

use crate::brain::{ScreenClock, Sitting, run_after};
use crate::guard::Conversation;
use crate::pulses::{Meter, Rate};
use crate::stop::{self, AFTER, ended};
use crate::{Env, Kernel, Machine, Result, System};

/// How many of the meter's reports the pulses are to go on for with the guard feeding the
/// watchdog and nothing else done, before the key: 24 seconds.
pub const FED: usize = 30;
/// How many reports the meter may have told, unread, while the image was started and someone
/// lay down on the pretend table: two minutes of them.
pub const UNREAD: usize = 150;
/// How many reports the pulses may go on for after the key before they are said not to end.
pub const UNFED: usize = 5;
/// How long the guard leaves the watchdog until it starts the chip again, in milliseconds: what
/// it gives it to count, twice over.
pub const UNFED_MS: u64 = 2 * abi::WATCHDOG_MS as u64;
/// How long the key may take from this computer to the end of the guard's turn in which the run
/// begins, in milliseconds. It is not measured. The key has the panel's next turn and then the
/// guard's, and a round of the brain's is 12 ms.
pub const KEY_IN: u64 = 50;
/// How many `C` the board's line is to end with for the chip's boot ROM to be said to ask for a
/// program. The brain's screen is written a place at a time, and it shows a `C` by itself for a
/// warmth (`tentzhen_menu::panel`): so one `C` at the end may be the screen's own.
pub const ASKS: usize = 2;

/// A report of the meter's, in milliseconds.
const REPORT_MS: u64 = WINDOW as u64 / 1_000 * WINDOWS as u64;
// The pulses are watched with the guard feeding for far longer than the watchdog is given unfed,
// and after the key for far longer than it takes to start the chip again.
const _: () = assert!(100 * UNFED_MS <= FED as u64 * REPORT_MS);
const _: () = assert!(10 * (UNFED_MS + KEY_IN) < UNFED as u64 * REPORT_MS);

/// What a run found.
#[derive(Clone, Debug, PartialEq)]
pub struct Fell {
    /// The pulses while the image was started and someone lay down, which the meter told unread,
    /// and how many reports that was.
    pub started: Rate,
    pub reports: usize,
    /// The pulses in the reports after that, with the guard feeding the watchdog.
    pub fed: Rate,
    /// How long after the key was sent the pulses ended, in milliseconds: the least and the most
    /// it can have been ([`ended`]).
    pub least: u64,
    pub most: u64,
    /// The meter's pin in the reports after that: whether any read high, and any low.
    pub high: bool,
    pub low: bool,
    /// How many `C` the board's line ended with, after all that ([`ASKS`]).
    pub asks: usize,
}

/// How long after the key the papers give the pulses, in milliseconds: the watchdog's count
/// twice over, a tenth either way for its rate, which is not taken here, and at the most the
/// key's way in besides.
pub fn by_the_papers() -> (u64, u64) {
    (UNFED_MS * 10 / 11, (UNFED_MS * 10).div_ceil(9) + KEY_IN)
}

impl Fell {
    /// Whether the pulses ended when the papers say the chip starts again.
    pub fn as_the_papers_say(&self) -> bool {
        let (least, most) = by_the_papers();
        self.least <= most && least <= self.most
    }

    pub fn lines(&self) -> Vec<String> {
        let (least, most) = by_the_papers();
        let seconds = |reports: usize| (reports as u64 * REPORT_MS) as f64 / 1e3;
        let pulses = |rate: &Rate| {
            format!(
                "{} times between two pulses, each {} to {} us, and no stretch without two",
                rate.times, rate.least, rate.most
            )
        };
        vec![
            format!(
                "while the image was started and someone lay down, {:.1} s by the meter's \
                 reports: {}",
                seconds(self.reports),
                pulses(&self.started)
            ),
            format!(
                "for {:.1} s more, with the guard feeding the watchdog and nothing else done: {}",
                seconds(FED),
                pulses(&self.fed)
            ),
            format!(
                "the guard stopped at a key, and the pulses ended {} to {} ms after the key was \
                 sent; the watchdog's {} ms twice over and the key's way in take {least} to \
                 {most} ms, which is {}",
                self.least,
                self.most,
                abi::WATCHDOG_MS,
                match self.as_the_papers_say() {
                    true => "when its papers say the chip starts again",
                    false => "NOT when its papers say the chip starts again",
                }
            ),
            format!(
                "in the {AFTER} reports after that no pulse came, and the meter's pin read {}",
                match (self.high, self.low) {
                    (true, false) => "high",
                    (false, true) => "low",
                    _ => "high and low",
                }
            ),
            format!(
                "the board's line ended with {} C{}",
                self.asks,
                match self.asks {
                    0 => ": nothing asks for a program",
                    asks if asks < ASKS =>
                        ", which the brain's own screen can end with: whether the chip's boot \
                         ROM asks for a program is not told",
                    _ => ": its boot ROM asks for a program",
                }
            ),
            "what was loaded into the board is gone: it is to be loaded again before anything \
             else is asked of it"
                .into(),
        ]
    }
}

/// How many `C` these bytes end with, which is what the chip's boot ROM asks for a program
/// with, and how many bytes come before those.
pub fn asks_at_the_end(bytes: &[u8]) -> (usize, usize) {
    let asks = bytes.iter().rev().take_while(|byte| **byte == b'C').count();
    (asks, bytes.len() - asks)
}

/// Starts the image, which is to be in the board's RAM already, with U-Boot at its prompt and
/// the chip's pulses on, and the meter looking on. `time` is this computer's clock, and `clock`
/// the same in milliseconds for the screen's waits; each look at the board's port waits `waits`.
///
/// Nothing is typed unless steady pulses come to the meter, and nothing is started unless the
/// watchdog has its clocks, is out of reset and is not on ([`stop::ready`]). Then, by the
/// screen, someone lies down on the pretend table and every tool is said to be clean, so that
/// the next key begins a run. What the meter told meanwhile, and what it tells in the [`FED`]
/// reports after, is to have no stretch without two pulses. The key is sent, and the pulses are
/// to end within [`UNFED`] reports and not to come again.
pub fn run(
    board: Conversation,
    meter: &mut Meter,
    image: &[u8],
    time: &dyn Fn() -> Duration,
    clock: ScreenClock,
    waits: Duration,
) -> Result<Fell> {
    let went = steady(meter).and_then(|()| {
        let by = |s: &mut Sitting| by(s, meter, time);
        run_after(board, image, stop::ready, clock, None, waits, by)
    });
    let kept = meter.keep();
    let fell = went?;
    kept?;
    Ok(fell)
}

/// The meter is the one this tool reads, and its first report has no stretch without two
/// pulses.
fn steady(meter: &mut Meter) -> Result<()> {
    meter.named()?;
    match Rate::of(0, &meter.fresh(1)?).silent {
        0 => Ok(()),
        _ => Err(
            "no steady pulses come to the meter, and nothing was typed: board-pulses leaves \
             them on, and is to be run first"
                .into(),
        ),
    }
}

fn by(s: &mut Sitting, meter: &mut Meter, time: &dyn Fn() -> Duration) -> Result<Fell> {
    let silent = |reports: &[Report]| reports.iter().position(|report| report.silent > 0);
    if let Err(e) = s.lies_down() {
        // A chip that started again meanwhile shows no menu: the meter tells whether it did.
        let ended = meter
            .begin_past(UNREAD)
            .is_ok_and(|told| silent(&told).is_some());
        return Err(match ended {
            true => format!("the pulses ended while the image was started, and {e}"),
            false => e,
        });
    }
    let started = unread(meter)?;
    if let Some(at) = silent(&started) {
        return Err(format!(
            "the pulses ended while the image was started, before the guard was watched: {:?}",
            started[at].line().as_str()
        ));
    }

    let mut fed = Vec::new();
    for number in 0..FED {
        let report = meter.report(number)?;
        if report.silent > 0 {
            return Err(format!(
                "the pulses ended while the guard was to feed the watchdog, in the meter's \
                 report {number}: {:?}",
                report.line().as_str()
            ));
        }
        fed.push(report);
        s.look()?;
    }
    if !s.terminal.says("every tool is clean") {
        return Err(format!("the menu is gone, and no key was sent\n{s}"));
    }

    // The key that begins a run, at which this guard stops. The meter begins again once it is
    // sent, so its stretches from here on are all after it.
    let from = time();
    s.key(PICK[0])?;
    meter.begin()?;
    let (mut pulsing, mut number) = (0, 0);
    let (silent, took) = loop {
        if number == UNFED {
            let went_on = format!(
                "the pulses went on for {:.1} s after the key",
                (number as u64 * REPORT_MS) as f64 / 1e3
            );
            let asks = heard(s)?;
            if asks >= ASKS {
                return Err(format!(
                    "{went_on}, and the board's line ended with {asks} C: the chip started \
                     again, and its pulses did not end"
                ));
            }
            // What the screen says then, if it can still be read.
            let _ = s.look();
            return Err(format!(
                "{went_on}: either the guard did not stop, or the watchdog started nothing \
                 again. The brain still runs, with a guard that may have stopped: the board is \
                 to be reset by hand\n{s}"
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
    let asks = heard(s)?;
    let (least, most) = ended(pulsing, silent, took);
    Ok(Fell {
        started: Rate::of(0, &started),
        reports: started.len(),
        fed: Rate::of(0, &fed),
        least,
        most,
        high: after.iter().any(|report| report.high),
        low: after.iter().any(|report| !report.high),
        asks,
    })
}

/// What the meter told while it was left unread, since its first report, which was numbered 0:
/// [`UNREAD`] reports at the most, which are to follow one another. The meter begins again.
pub(crate) fn unread(meter: &mut Meter) -> Result<Vec<Report>> {
    let started = meter.begin_past(UNREAD)?;
    let follow = (1..)
        .zip(&started)
        .all(|(number, report)| report.number == number);
    match follow {
        true => Ok(started),
        false => {
            Err("the meter's reports while the image was started do not follow one another".into())
        }
    }
}

/// How many `C` the board's line ends with, once it has been listened to for a second more
/// ([`asks_at_the_end`]).
fn heard(s: &mut Sitting) -> Result<usize> {
    let until = Instant::now() + stop::HEARD;
    while s.port.next(until)?.is_some() {}
    Ok(asks_at_the_end(s.port.raw()).0)
}

/// [`run`] over the board's serial port and the meter's first, by their device files, with the
/// image as `cargo xtask board brain-watched` last built it: it builds nothing, so that the file
/// is the one that was loaded. It loads nothing into the board, and starts what is loaded. What
/// the board's port gave is kept as `brain-watched.raw` beside the image, and the meter's as
/// `watched-meter.raw`.
pub fn board(board: &Path, meter: &Path) -> Result<Vec<String>> {
    let kernel = Kernel::Verified;
    let (env, _) = Env::new()?;
    let dir = System::BrainWatched.dir(&env, kernel, Machine::Star64);
    let image = crate::image_in(&dir)?;
    let c = Conversation::on(board, kernel, dir.join("brain-watched.raw"))?;
    let meter = Conversation::on(meter, kernel, dir.join("watched-meter.raw"))?;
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
    .map(|fell| fell.lines())
}
