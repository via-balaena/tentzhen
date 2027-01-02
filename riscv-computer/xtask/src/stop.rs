//! The chip's own watchdog as what stops the chip's pulses, tried from U-Boot's prompt with the
//! pulse meter looking on (`docs/massage-table.md`, "A table with no controllers, step by step"):
//! no image is loaded and none is started.
//!
//! The pulses that the chip makes by itself go on whatever its programs do ([`crate::pulses`]).
//! The chip has a watchdog as well: a count that goes down, which is to be begun again in time,
//! and which starts the whole chip again if it is not. This has U-Boot start that watchdog, feeds
//! it for a while, and then feeds it no more. The meter tells whether the pulses went on while it
//! was fed, and when they ended once it was not. A chip that has started again is in its boot ROM,
//! and everything that was loaded into it is gone.
//!
//! Where the watchdog is: Linux v6.18's `jh7110.dtsi`, `watchdog@13070000`. Its registers, their
//! bits, its key, and the order they are written in to start it, to feed it and to stop it: that
//! kernel's `starfive-wdt.c` and U-Boot v2026.10's `starfive_wdt.c`, which agree, and from which
//! nothing but those is taken. Both say that it takes its count twice over to start the chip
//! again. Its two clocks' switches and its two resets: the chip's manual, preliminary V2, tables
//! 123, 124, 194 and 198. That its count goes down with the oscillator, 24 MHz on this board:
//! Linux v6.18's `clk-starfive-jh7110-sys.c` and the board's device tree. Read 2027-01-02. The
//! watchdog's own paper was not read.

use std::path::Path;
use std::time::{Duration, Instant};

use tentzhen_pulse_meter::{Report, WINDOW, WINDOWS};

use crate::guard::{
    CLOCK_ON, Conversation, PROMPT_WITHIN, RESETS_ASSERTED_AT, RESETS_RELEASED_AT, run_and_log,
};
use crate::ports::{ECHO_WITHIN, word, write};
use crate::pulses::{Meter, Rate, set};
use crate::{Env, Kernel, Result};

/// The watchdog: what it counts down from, its count, its control, the word that begins the count
/// again, and its lock.
pub const WATCHDOG: u64 = 0x1307_0000;
pub const LOAD: u64 = WATCHDOG;
pub const VALUE: u64 = WATCHDOG + 0x4;
pub const CONTROL: u64 = WATCHDOG + 0x8;
pub const CLEAR: u64 = WATCHDOG + 0xc;
pub const LOCK: u64 = WATCHDOG + 0xc00;
/// Written to the lock, it lets the other words be written. Anything else locks them.
pub const KEY: u32 = 0x1acc_e551;
/// In the control: it counts; and it starts the chip again.
pub const COUNTS: u32 = 1 << 0;
pub const STARTS_AGAIN: u32 = 1 << 1;
/// The watchdog's two clocks, whose top bits switch them on.
pub const BUS_CLOCK_AT: u64 = 0x1302_0000 + 0x1e8;
pub const CORE_CLOCK_AT: u64 = 0x1302_0000 + 0x1ec;
/// Its two resets, in the words that hold the timer's ([`RESETS_ASSERTED_AT`]).
pub const RESETS: u32 = 1 << 13 | 1 << 14;

/// How fast its count is to go down, by the papers: the board's oscillator.
pub const HERTZ: u32 = 24_000_000;
/// What it is given to count while its rate is taken: the most there is.
pub const MOST: u32 = u32::MAX;
/// How long its count is left to go down for its rate.
pub const LEFT: Duration = Duration::from_secs(3);
/// What it is given to count once its rate is as the papers say, within a tenth: four seconds by
/// them, so eight until the chip starts again.
pub const HALF: u32 = 4 * HERTZ;
/// How many of the meter's reports it is fed for, once in each: three times as long as it takes
/// to start the chip again when it is not.
pub const FED: usize = 30;
/// How many reports it may go unfed before it is said not to start the chip again: twice what the
/// papers give it, and three.
pub const UNFED: usize = 23;
/// How many reports are taken once the pulses have ended.
pub const AFTER: usize = 3;
/// How long the board's line is listened to at the end. No test tells how long: a pretend board's
/// line has given its bytes before it is listened to.
pub(crate) const HEARD: Duration = Duration::from_secs(1);

/// A stretch of the meter's, and a report, in milliseconds.
const STRETCH_MS: u64 = WINDOW as u64 / 1_000;
const REPORT_MS: u64 = STRETCH_MS * WINDOWS as u64;
/// What the papers give it until the chip starts again, in milliseconds.
const TWICE_MS: u64 = 2 * (HALF as u64 / HERTZ as u64) * 1_000;
const _: () = assert!(3 * TWICE_MS <= FED as u64 * REPORT_MS);
const _: () = assert!(2 * TWICE_MS < UNFED as u64 * REPORT_MS);
// A feed in each report leaves it most of its count, however far within a tenth its rate is.
const _: () = assert!(4 * REPORT_MS < TWICE_MS / 2);

/// What a run found.
#[derive(Clone, Debug, PartialEq)]
pub struct Stopped {
    /// How fast the watchdog's count went down, a second, by this computer's clock: the least and
    /// the most it can have been.
    pub slowest: u64,
    pub fastest: u64,
    /// The pulses while it was fed, and the most there was from one feed to the next, in
    /// milliseconds by this computer's clock.
    pub fed: Rate,
    pub apart: u64,
    /// How long after the last feed the pulses ended, in milliseconds: the least and the most it
    /// can have been ([`ended`]).
    pub least: u64,
    pub most: u64,
    /// The meter's pin in the reports after that: whether any read high, and any low.
    pub high: bool,
    pub low: bool,
    /// What the board's line gave from the last feed on: how many `C`, and how many other bytes.
    pub asks: usize,
    pub other: usize,
}

impl Stopped {
    /// How long the papers give it from a feed until the chip starts again, in milliseconds: its
    /// count twice over, at the rate that was found. The least and the most.
    pub fn by_the_papers(&self) -> (u64, u64) {
        let twice = 2 * u64::from(HALF) * 1_000;
        (twice / self.fastest, twice.div_ceil(self.slowest))
    }

    /// Whether the pulses ended when the papers say the chip starts again.
    pub fn as_the_papers_say(&self) -> bool {
        let (least, most) = self.by_the_papers();
        self.least <= most && least <= self.most
    }

    pub fn lines(&self) -> Vec<String> {
        let (least, most) = self.by_the_papers();
        let seconds = |ms: u64| ms as f64 / 1e3;
        vec![
            format!(
                "the watchdog's count went down {} to {} a second by this computer's clock; its \
                 papers give {HERTZ}",
                self.slowest, self.fastest
            ),
            format!(
                "given {HALF} to count and fed once in each of {FED} reports of the meter's, \
                 {:.1} s in all, its feeds {} ms apart at the most: {} times between two pulses, \
                 each {} to {} us, and no stretch without two",
                seconds(FED as u64 * REPORT_MS),
                self.apart,
                self.fed.times,
                self.fed.least,
                self.fed.most
            ),
            format!(
                "not fed, the pulses ended {:.2} to {:.2} s after the last feed; its count twice \
                 over takes {:.2} to {:.2} s at that rate, which is {}",
                seconds(self.least),
                seconds(self.most),
                seconds(least),
                seconds(most),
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
                "the board's line gave {} C and {} other bytes from the last feed on{}",
                self.asks,
                self.other,
                match (self.asks, self.other) {
                    (0, _) => ", and U-Boot answers no more",
                    (_, 0) => ": its boot ROM asks for a program",
                    _ => "",
                }
            ),
            "what was loaded into the board is gone: it is to be loaded again before anything \
             else is asked of it"
                .into(),
        ]
    }
}

/// How long after the last feed the pulses ended, in milliseconds: the least and the most it can
/// have been. The meter began again once that feed was done, and `pulsing` of its stretches had
/// two pulses from then on. The report with the first stretch that had none has `silent` such,
/// and was got `took` after that feed was begun, by this computer's clock.
///
/// A stretch is no shorter than the meter's program makes it, and how long it takes between two
/// is not known. So the pulses ended no earlier than the last stretch with two began, which is
/// `pulsing` less one stretches after the feed. And they ended in that stretch or at the very
/// beginning of the next, so all but one of the stretches without two went by after they ended
/// and before the report was got.
pub fn ended(pulsing: u64, silent: u32, took: Duration) -> (u64, u64) {
    let after = u64::from(silent).saturating_sub(1) * STRETCH_MS;
    (
        pulsing.saturating_sub(1) * STRETCH_MS,
        (took.as_millis() as u64 + 1).saturating_sub(after),
    )
}

/// Whether a count that goes down so many a second at the least, and so many at the most, is
/// within a tenth of what its papers give.
pub fn within_a_tenth(slowest: u64, fastest: u64) -> bool {
    let tenth = u64::from(HERTZ) / 10;
    9 * tenth <= slowest && fastest <= 11 * tenth
}

/// How many of these bytes are `C`, which is what the chip's boot ROM asks for a program with,
/// and how many are not.
pub fn asks(bytes: &[u8]) -> (usize, usize) {
    let asks = bytes.iter().filter(|byte| **byte == b'C').count();
    (asks, bytes.len() - asks)
}

/// The words of the chip's that may be changed, as they were.
struct Before {
    bus: u32,
    core: u32,
    asserted: u32,
}

impl Before {
    /// The words as they are, with U-Boot at its prompt.
    fn of(board: &mut Conversation) -> Result<Self> {
        Ok(Self {
            bus: word(board, BUS_CLOCK_AT)?,
            core: word(board, CORE_CLOCK_AT)?,
            asserted: word(board, RESETS_ASSERTED_AT)?,
        })
    }
}

/// Has the watchdog start the chip again with its pulses on and the meter looking on, U-Boot at
/// its prompt. `clock` is this computer's. The pulses are to be coming, or nothing is written,
/// and the watchdog is not to be on, or none of its words is. It is set to start the chip again
/// only if its count was first seen to go down as fast as its papers say, within a tenth. If
/// anything goes wrong while U-Boot still answers, the watchdog is stopped and every word is put
/// back.
pub fn ask(
    board: &mut Conversation,
    meter: &mut Meter,
    clock: &dyn Fn() -> Duration,
) -> Result<Stopped> {
    meter.named()?;
    // A stretch that had no two pulses is one too many: a report with no time in it is all such.
    if Rate::of(0, &meter.fresh(1)?).silent > 0 {
        return Err(
            "no steady pulses come to the meter, and nothing was written: board-pulses leaves \
             them on, and is to be run first"
                .into(),
        );
    }
    board.typed("\x03", PROMPT_WITHIN)?;
    let before = Before::of(board)?;

    let mut control = None;
    let wrong = match tried(board, meter, clock, &before, &mut control) {
        Ok(found) => return Ok(found),
        Err(wrong) => wrong,
    };
    let (asks, other) = heard(board)?;
    Err(match board.typed("\x03", ECHO_WITHIN) {
        Err(_) => format!(
            "{wrong}; and U-Boot answers no more, so nothing was put back: the board's line gave \
             {asks} C and {other} other bytes meanwhile"
        ),
        Ok(_) => match let_go(board, &before, control) {
            Ok(()) => format!("{wrong}; what was written is as it was"),
            Err(e) => format!("{wrong}; and {e}"),
        },
    })
}

/// The count begins again, as the chip maker's drivers have it begin: the lock opened, the fourth
/// word written, what it counts from written once more, and the lock shut.
fn feed(board: &mut Conversation) -> Result<()> {
    write(board, LOCK, KEY)?;
    write(board, CLEAR, 1)?;
    write(board, LOAD, HALF)?;
    write(board, LOCK, !KEY)
}

/// How fast the watchdog's count goes down, a second: the least and the most it can be, by
/// `clock`. It counts from the most there is, not set to start the chip again, and is stopped
/// after. `control` is its control as it was.
fn rate(
    board: &mut Conversation,
    clock: &dyn Fn() -> Duration,
    control: u32,
) -> Result<(u64, u64)> {
    write(board, LOCK, KEY)?;
    write(board, CLEAR, 1)?;
    write(board, LOAD, MOST)?;
    write(board, CONTROL, control | COUNTS)?;
    write(board, LOCK, !KEY)?;
    // Its count, which was read somewhere between the two times.
    let mut read = || -> Result<(Duration, u32, Duration)> {
        let from = clock();
        let value = word(board, VALUE)?;
        Ok((from, value, clock()))
    };
    let (from, first, to) = read()?;
    while clock() < to + LEFT {
        std::thread::sleep(Duration::from_millis(1));
    }
    let (then, second, at_last) = read()?;
    write(board, LOCK, KEY)?;
    write(board, CONTROL, control)?;
    write(board, LOCK, !KEY)?;
    let now = word(board, CONTROL)?;
    if now != control {
        return Err(format!(
            "the watchdog was stopped and is not: {CONTROL:#x} reads {now:08x}"
        ));
    }
    if second >= first {
        return Err(format!(
            "the watchdog's count does not go down: {VALUE:#x} read {first} and then {second}"
        ));
    }
    let fell = u128::from(first - second) * 1_000_000_000;
    let slowest = fell / (at_last - from).as_nanos();
    let fastest = fell.div_ceil((then - to).as_nanos());
    Ok((slowest as u64, fastest as u64))
}

/// Has U-Boot give the watchdog its clocks, where they were off, and release its resets, where
/// they were held, before a word of its own is read: its control, which is what this gives, is
/// then to say that it is not on.
fn made_ready(board: &mut Conversation, before: &Before) -> Result<u32> {
    for (at, was) in [(BUS_CLOCK_AT, before.bus), (CORE_CLOCK_AT, before.core)] {
        if was & CLOCK_ON == 0 {
            set(board, at, was | CLOCK_ON)?;
        }
    }
    if before.asserted & RESETS != 0 {
        write(board, RESETS_ASSERTED_AT, before.asserted & !RESETS)?;
    }
    let released = word(board, RESETS_RELEASED_AT)?;
    if released & RESETS != RESETS {
        return Err(format!(
            "the watchdog's resets are not both reported released: {RESETS_RELEASED_AT:#x} reads \
             {released:08x}"
        ));
    }
    let control = word(board, CONTROL)?;
    if control & (COUNTS | STARTS_AGAIN) != 0 {
        return Err(format!(
            "the watchdog is on already: {CONTROL:#x} reads {control:08x}, and none of its words \
             was written"
        ));
    }
    Ok(control)
}

/// The watchdog made ready for a program that is to start it itself and that holds neither its
/// clocks nor its resets, with U-Boot at its prompt ([`made_ready`]): none of the watchdog's own
/// words is written. If that goes wrong, every word that was changed is put back.
pub(crate) fn ready(board: &mut Conversation) -> Result<()> {
    let before = Before::of(board)?;
    let Err(wrong) = made_ready(board, &before) else {
        return Ok(());
    };
    Err(match let_go(board, &before, None) {
        Ok(()) => format!("{wrong}; what was written is as it was"),
        Err(e) => format!("{wrong}; and {e}"),
    })
}

fn tried(
    board: &mut Conversation,
    meter: &mut Meter,
    clock: &dyn Fn() -> Duration,
    before: &Before,
    its: &mut Option<u32>,
) -> Result<Stopped> {
    let control = made_ready(board, before)?;
    *its = Some(control);
    let (slowest, fastest) = rate(board, clock, control)?;
    if !within_a_tenth(slowest, fastest) {
        return Err(format!(
            "the watchdog's count goes down {slowest} to {fastest} a second, and its papers give \
             {HERTZ}: it was not set to start the chip again"
        ));
    }

    // Started as its maker's drivers start it.
    let mut since = clock();
    write(board, LOCK, KEY)?;
    write(board, CONTROL, control | STARTS_AGAIN)?;
    write(board, CLEAR, 1)?;
    write(board, LOAD, HALF)?;
    write(board, CONTROL, control | STARTS_AGAIN | COUNTS)?;
    write(board, LOCK, !KEY)?;

    // Fed once in each report: a report is a fifth of what its count takes once. A feed falls
    // somewhere between when it was begun and when it was done.
    meter.begin()?;
    let (mut fed, mut apart) = (Vec::new(), Duration::ZERO);
    let mut feeds = |board: &mut Conversation| -> Result<Duration> {
        let from = clock();
        feed(board)?;
        apart = apart.max(clock() - since);
        since = from;
        Ok(from)
    };
    for number in 0..FED {
        feeds(board)?;
        let report = meter.report(number)?;
        if report.silent > 0 {
            return Err(format!(
                "the pulses ended while the watchdog was fed, in the meter's report {number}: \
                 {:?}",
                report.line().as_str()
            ));
        }
        fed.push(report);
    }

    // Fed once more, and no more. The meter begins again once that feed is done, so its
    // stretches from here on are all after the feed.
    let from = feeds(board)?;
    meter.begin()?;
    let (mut pulsing, mut number) = (0, 0);
    let (silent, took) = loop {
        if number == UNFED {
            return Err(format!(
                "the watchdog was not fed for {:.1} s and the pulses went on",
                (number as u64 * REPORT_MS) as f64 / 1e3
            ));
        }
        let report = meter.report(number)?;
        let got = clock();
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
    let (asks, other) = heard(board)?;
    if asks == 0 && board.typed("\x03", ECHO_WITHIN).is_ok() {
        return Err("the pulses ended, and U-Boot still answers".into());
    }
    let (least, most) = ended(pulsing, silent, took);
    Ok(Stopped {
        slowest,
        fastest,
        fed: Rate::of(0, &fed),
        apart: apart.as_millis() as u64,
        least,
        most,
        high: after.iter().any(|report| report.high),
        low: after.iter().any(|report| !report.high),
        asks,
        other,
    })
}

/// What the board's line has given and gives in the next second ([`asks`]).
fn heard(board: &mut Conversation) -> Result<(usize, usize)> {
    let (until, mut all) = (Instant::now() + HEARD, Vec::new());
    while let Some((_, bytes)) = board.next(until)? {
        all.extend(bytes);
    }
    Ok(asks(&all))
}

/// The watchdog is stopped, if its words were written, and every word that was changed is as it
/// was: its resets before its clocks. `control` is its control as it was, if it was read.
fn let_go(board: &mut Conversation, before: &Before, control: Option<u32>) -> Result<()> {
    let mut wrong = Vec::new();
    if let Some(control) = control {
        for (at, value) in [(LOCK, KEY), (CONTROL, control), (LOCK, !KEY)] {
            wrong.extend(write(board, at, value).err());
        }
        match word(board, CONTROL) {
            Ok(now) if now == control => {}
            Ok(now) => wrong.push(format!(
                "the watchdog is not stopped: {CONTROL:#x} reads {now:08x}"
            )),
            Err(e) => wrong.push(e),
        }
    }
    let words = [
        (RESETS_ASSERTED_AT, before.asserted),
        (CORE_CLOCK_AT, before.core),
        (BUS_CLOCK_AT, before.bus),
    ];
    for (at, was) in words {
        match write(board, at, was).and_then(|()| word(board, at)) {
            Ok(now) if now == was => {}
            Ok(now) => wrong.push(format!("{at:#x} reads {now:08x} and was {was:08x}")),
            Err(e) => wrong.push(e),
        }
    }
    match wrong.is_empty() {
        true => Ok(()),
        false => Err(format!("the board is not as it was: {}", wrong.join(", "))),
    }
}

/// [`ask`] over the board's serial port and the meter's first, by their device files. What the
/// board's gave is kept as `board-stop.raw` in the build's folder, and the meter's as
/// `stop-meter.raw`.
pub fn board(board: &Path, meter: &Path) -> Result<Vec<String>> {
    let (env, _) = Env::new()?;
    let c = Conversation::on(board, Kernel::Verified, env.out.join("board-stop.raw"))?;
    let meter = Conversation::on(meter, Kernel::Verified, env.out.join("stop-meter.raw"))?;
    let began = Instant::now();
    asked(c, &mut Meter::over(meter), &|| began.elapsed()).map(|found| found.lines())
}

/// [`ask`], with what the two ports gave kept as the conversations' logs, whatever came of it.
pub fn asked(
    mut c: Conversation,
    meter: &mut Meter,
    clock: &dyn Fn() -> Duration,
) -> Result<Stopped> {
    let log = c.log.clone();
    let mut found = None;
    let went = ask(&mut c, meter, clock).map(|all| found = Some(all));
    let kept = meter.keep();
    run_and_log(went, c.end_raw(), &log)?;
    kept?;
    found.ok_or_else(|| "nothing was found".into())
}
