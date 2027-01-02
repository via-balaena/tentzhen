//! The pulses that the board's chip makes by itself, timed by the pulse meter
//! (`docs/massage-table.md`, "Pulses from the brain's own chip"), from U-Boot's prompt: no image is
//! loaded and none is started.
//!
//! The chip has a block that makes pulses once it is set, with no program in the way: a count
//! that goes up with a clock, a pin that goes high when the count reaches one number and low when
//! it reaches another, where the count begins again. This switches that block on, has its first
//! output on GPIO63, pin 35 of the header, whose wire is on the meter's GP5, and has the meter
//! time what comes: at four rates, and then while the rate is set as a program that steers a motor
//! would set it, in two ways. In the first the same rate is written again as the chip maker's
//! driver writes one, which begins the count again. In the second the count at which the pin goes
//! low is moved up and back down, and the count is left running. The meter only listens, so no
//! wire can join two pins that both drive. A wire to anything but those two pins, a supply's among
//! them, is not looked for.
//!
//! If anything goes wrong every word is put back as it was. If all goes right the pulses stay
//! on, for a run of the brain's to be watched beside them ([`watch`]), until the board is reset:
//! and it is to be reset before the meter loses its power, whose pin the board's would feed.
//!
//! What is written is in the chip's registers alone, and gone when the power is. Where the block
//! is: Linux v6.18's `jh7110.dtsi`, `pwm@120d0000`. Its registers and their bits: the chip
//! maker's driver, `pwm-starfive-ptc.c` at 6d6aee0, from which nothing but those is taken. Its
//! clock's switch and its reset: the chip's manual, preliminary V2, tables 122, 194 and 198.
//! Which signal has which number: Linux v6.18's `jh7110-pinfunc.h`. Read 2027-01-02.

use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use tentzhen_pulse_meter::{Report, WINDOW, WINDOWS, hello};

use crate::guard::{
    CLOCK_ON, Conversation, PROMPT_WITHIN, RESETS_ASSERTED_AT, RESETS_RELEASED_AT, run_and_log,
};
use crate::ports::{ECHO_WITHIN, word, write};
use crate::wires::{ALWAYS, CARRIES_AT, DRIVES_AT, NEVER, PAD_LISTENS, pad_at, with_byte};
use crate::{Env, Kernel, Result};

/// The block's first output: its count, the count at which the pin goes high, the count at which
/// it goes low and the count begins again, and its control.
pub const BLOCK: u64 = 0x120d_0000;
pub const COUNT: u64 = BLOCK;
pub const HIGH_AT: u64 = BLOCK + 0x4;
pub const LOW_AT: u64 = BLOCK + 0x8;
pub const CONTROL: u64 = BLOCK + 0xc;
/// In the control: it counts, and its output is let out.
pub const RUNS: u32 = 1 << 0 | 1 << 3;
/// The block's clock, whose top bit switches it on.
pub const CLOCK_AT: u64 = 0x1302_0000 + 0x1e4;
/// The block's reset, in the words that hold the timer's ([`RESETS_ASSERTED_AT`]).
pub const RESET: u32 = 1 << 12;
/// The board's pin, and its byte in the words that hold GPIO60 to 63.
pub const PIN: u32 = 63;
const PLACE: u32 = PIN - 60;
/// In a byte at [`CARRIES_AT`]: `GPOUT_SYS_PWM_CHANNEL0`.
pub const CARRIES_PULSES: u32 = 24;

/// The counts of the block's clock that a pulse is to take, one after another: the first is fifty
/// of the last, so that the clock's rate and what a pulse takes beyond its count both come out of
/// those two. What the clock's rate is is not known before a run.
pub const COUNTS: [u32; 4] = [50_000, 10_000, 2_500, 1_000];
/// The count it is left at, and set again at.
pub const STAYS: u32 = 2_500;
/// How often it is set again, and how often its low count is moved: up and down by turns, so an
/// even number leaves it where it was.
pub const AGAIN: usize = 10;
/// How far the low count is moved.
pub const STEP: u32 = 100;
const _: () = assert!(AGAIN.is_multiple_of(2));
/// How far apart the least and the most of a report's times may be for pulses that are as
/// steady as the meter can tell, in microseconds: the meter takes a steady time for one of three
/// values, and has a look's length besides.
pub const STEADY: u32 = 3;

/// How long the meter may take to tell a line: three times what a report is of, and more.
const TOLD_WITHIN: Duration = Duration::from_secs(3);
const _: () = assert!(TOLD_WITHIN.as_micros() >= 3 * (WINDOW as u128) * (WINDOWS as u128));
/// How many reports from before it began again the meter may still tell: the one it was telling,
/// and those that it told while nothing was read.
const PASSED_OVER: usize = 8;

/// The meter's first port.
pub struct Meter {
    port: Conversation,
    /// What came and is no whole line yet.
    text: Vec<u8>,
    /// How long it may take to tell a line.
    within: Duration,
}

impl Meter {
    pub fn over(port: Conversation) -> Self {
        Self::given(port, TOLD_WITHIN)
    }

    /// A meter that may take `within` to tell a line. The tool gives its own [`TOLD_WITHIN`]. The
    /// tests give a pretend meter longer: its time is not this computer's, so how long it takes
    /// to tell a line says nothing of it.
    pub(crate) fn given(port: Conversation, within: Duration) -> Self {
        Self {
            port,
            text: Vec::new(),
            within,
        }
    }

    /// The next whole line.
    fn line(&mut self) -> Result<String> {
        let until = Instant::now() + self.within;
        loop {
            if let Some(end) = self.text.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.text.drain(..=end).collect();
                return Ok(String::from_utf8_lossy(&line).into_owned());
            }
            match self.port.next(until)? {
                Some((_, bytes)) => self.text.extend(bytes),
                None => {
                    return Err(format!(
                        "the meter told no whole line in {} s",
                        self.within.as_secs()
                    ));
                }
            }
        }
    }

    /// The meter says its name, with this tool's two numbers, once its port is opened. It is to be
    /// the first thing it tells.
    pub fn named(&mut self) -> Result<()> {
        let (line, name) = (self.line()?, hello());
        match line == name.as_str() {
            true => Ok(()),
            false => Err(format!(
                "the meter's first line is {line:?}, and was to be {:?}",
                name.as_str()
            )),
        }
    }

    /// Has the meter begin again: what it tells from here on is wholly of after this was called.
    /// Reports that it had told before are passed over, up to its name, [`PASSED_OVER`] at the
    /// most.
    pub(crate) fn begin(&mut self) -> Result<()> {
        self.begin_past(PASSED_OVER).map(|_| ())
    }

    /// [`Meter::begin`] for a meter that was left unread for a while: the reports that it had
    /// told before, which are given and not passed over, may be `most`.
    pub(crate) fn begin_past(&mut self, most: usize) -> Result<Vec<Report>> {
        self.port.send(b"\n")?;
        let (name, mut passed) = (hello(), Vec::new());
        while passed.len() <= most {
            let line = self.line()?;
            if line == name.as_str() {
                return Ok(passed);
            }
            match Report::read(&line) {
                Some(report) => passed.push(report),
                None => {
                    return Err(format!(
                        "the meter was asked to begin again and told {line:?}"
                    ));
                }
            }
        }
        Err(format!(
            "the meter was asked to begin again, and told more than {most} reports and not its \
             name"
        ))
    }

    /// Its next report, which is to be numbered `number`. Before its first the meter may say its
    /// name once more, as it does if its port was opened twice: [`PASSED_OVER`] times at the most.
    pub(crate) fn report(&mut self, number: usize) -> Result<Report> {
        let name = hello();
        let mut line = self.line()?;
        for _ in 0..PASSED_OVER {
            if number != 0 || line != name.as_str() {
                break;
            }
            line = self.line()?;
        }
        match Report::read(&line) {
            Some(report) if report.number as usize == number => Ok(report),
            _ => Err(format!("the meter told {line:?} for its report {number}")),
        }
    }

    /// Its next `count` reports, which are to be numbered from 0.
    fn reports(&mut self, count: usize) -> Result<Vec<Report>> {
        (0..count).map(|number| self.report(number)).collect()
    }

    /// [`Meter::begin`], and the first `count` reports after it.
    pub fn fresh(&mut self, count: usize) -> Result<Vec<Report>> {
        self.begin()?;
        self.reports(count)
    }

    /// Keeps what its port has given so far as the port's log.
    pub(crate) fn keep(&self) -> Result<()> {
        self.port.keep()
    }
}

/// What the meter found at one count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate {
    pub counts: u32,
    /// How many times between two pulses were taken, and the least, the most and all together,
    /// in microseconds.
    pub times: u32,
    pub least: u32,
    pub most: u32,
    pub sum: u64,
    /// The stretches that had no two pulses in them.
    pub silent: u32,
}

impl Rate {
    /// Of these reports together. One with no time in it has no least and no most.
    pub(crate) fn of(counts: u32, reports: &[Report]) -> Self {
        let timed = || reports.iter().filter(|report| report.times > 0);
        Self {
            counts,
            times: reports.iter().map(|report| report.times).sum(),
            least: timed().map(|report| report.least).min().unwrap_or(0),
            most: timed().map(|report| report.most).max().unwrap_or(0),
            sum: reports.iter().map(|report| report.sum).sum(),
            silent: reports.iter().map(|report| report.silent).sum(),
        }
    }

    /// What is said of it after its count.
    fn said(&self) -> String {
        let mut said = format!(
            "{:.4} us a pulse, {:.2} a second; {} times, each {} to {} us",
            self.each(),
            1e6 / self.each(),
            self.times,
            self.least,
            self.most
        );
        if self.silent > 0 {
            let _ = write!(said, "; {} stretches had no two pulses", self.silent);
        }
        if !self.steady() {
            said += ": NOT STEADY";
        }
        said
    }

    /// A pulse's time on average, in microseconds. There is to be one.
    pub fn each(&self) -> f64 {
        self.sum as f64 / f64::from(self.times)
    }

    pub fn steady(&self) -> bool {
        self.most - self.least <= STEADY
    }
}

/// How many of these reports' times were four microseconds or more from the first of their
/// report, shorter or longer.
pub fn odd(reports: &[Report]) -> u32 {
    (reports.iter())
        .map(|report| report.by[0] + report.by[8])
        .sum()
}

/// What a run found.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// One for each of [`COUNTS`].
    pub rates: [Rate; 4],
    /// What the block's three words read as once the first rate was written: where the pin goes
    /// high, where it goes low, and the control.
    pub reads: [u32; 3],
    /// While it was set again [`AGAIN`] times, at [`STAYS`]: the same, and how many of the times
    /// were four microseconds or more from the first of their report.
    pub again: Rate,
    pub odd: u32,
    /// While the count at which the pin goes low was moved [`AGAIN`] times between [`STAYS`] and
    /// [`STEP`] more, with the count left running.
    pub moved: Rate,
    /// At the end, as it is left.
    pub left: Rate,
}

impl Found {
    /// The block's clock in hertz, and how many counts a pulse takes beyond the number written,
    /// by the first and the last of the rates: the two that lie furthest apart.
    pub fn clock(&self) -> (f64, f64) {
        let (slow, fast) = (self.rates[0], self.rates[3]);
        let per_us = f64::from(slow.counts - fast.counts) / (slow.each() - fast.each());
        (per_us * 1e6, fast.each() * per_us - f64::from(fast.counts))
    }

    pub fn lines(&self) -> Vec<String> {
        let (clock, beyond) = self.clock();
        let mut lines = vec![format!(
            "the block's clock is {clock:.0} Hz by the meter's crystal, and a pulse takes \
             {beyond:.2} counts more than the number written"
        )];
        for rate in self.rates {
            lines.push(format!("{} counts: {}", rate.counts, rate.said()));
        }
        lines.push(format!(
            "the block's words read back as {:08x} {:08x} {:08x}, and were written as {:08x} \
             {:08x} {:08x}",
            self.reads[0],
            self.reads[1],
            self.reads[2],
            COUNTS[0] / 2,
            COUNTS[0],
            RUNS
        ));
        lines.push(format!(
            "set again {AGAIN} times at {} counts, as its maker's driver sets it: {} times, each \
             {} to {} us; {} were 4 us or more from the first of their report",
            self.again.counts, self.again.times, self.again.least, self.again.most, self.odd
        ));
        lines.push(format!(
            "its low count moved {AGAIN} times between {STAYS} and {}, the count left running: \
             {} times, each {} to {} us; {} stretches had no two pulses",
            STAYS + STEP,
            self.moved.times,
            self.moved.least,
            self.moved.most,
            self.moved.silent
        ));
        lines.push(format!(
            "left on at {} counts: {}",
            self.left.counts,
            self.left.said()
        ));
        lines.push(
            "the pulses go on until the board is reset: press its reset before the meter is \
             unplugged"
                .into(),
        );
        lines
    }
}

/// The words of the chip's that are changed, as they were.
struct Before {
    clock: u32,
    asserted: u32,
    drives: u32,
    carries: u32,
    pad: u32,
}

/// Has the block make pulses on pin 35 and the meter time them, with U-Boot at its prompt and the
/// meter's program running. The block is to be held in reset and the pin not driven, and the
/// meter is to read its own pin high and still, or nothing is written. If anything goes wrong all
/// is put back.
pub fn ask(board: &mut Conversation, meter: &mut Meter) -> Result<Found> {
    meter.named()?;
    let still = meter.fresh(1)?[0];
    if still.times != 0 || !still.high {
        return Err(format!(
            "the meter's pin is to read high and still before anything is written, and it told \
             {:?}: nothing was written",
            still.line().as_str()
        ));
    }
    board.typed("\x03", PROMPT_WITHIN)?;
    let before = Before {
        clock: word(board, CLOCK_AT)?,
        asserted: word(board, RESETS_ASSERTED_AT)?,
        drives: word(board, DRIVES_AT)?,
        carries: word(board, CARRIES_AT)?,
        pad: word(board, pad_at(PIN))?,
    };
    let released = word(board, RESETS_RELEASED_AT)?;
    if before.asserted & RESET == 0 || released & RESET != 0 {
        return Err(format!(
            "the firmware left the block that makes pulses out of reset: {RESETS_ASSERTED_AT:#x} \
             reads {:08x} and {RESETS_RELEASED_AT:#x} {released:08x}: nothing was written",
            before.asserted
        ));
    }
    if before.drives >> (8 * PLACE) & 0x3f != NEVER {
        return Err(format!(
            "GPIO{PIN} is in use: {DRIVES_AT:#x} reads {:08x}, and nothing was written",
            before.drives
        ));
    }

    let found = pulsed(board, meter, &before);
    if found.is_ok() {
        return found;
    }
    // A board that hangs is asked for its prompt once, and not for each word.
    let back = match board.typed("\x03", ECHO_WITHIN) {
        Ok(_) => put_back(board, &before),
        Err(_) => Err("the board doesn't answer, and nothing was put back: reset it".into()),
    };
    let all: Vec<String> = [found.as_ref().map(|_| ()).map_err(Clone::clone), back]
        .into_iter()
        .filter_map(|went| went.err())
        .collect();
    Err(all.join("; and "))
}

/// Writes a word, and finds it there.
pub(crate) fn set(board: &mut Conversation, at: u64, value: u32) -> Result<()> {
    write(board, at, value)?;
    match word(board, at)? {
        now if now == value => Ok(()),
        now => Err(format!("{at:#x} was to be {value:08x} and reads {now:08x}")),
    }
}

/// The block is to make pulses of `counts` of its clock, high for the second half of each, from
/// a count of nothing: as its maker's driver sets it, but for the order, which here has it stand
/// still until all is written. Its words are not asked to read back as they were written: what
/// they read as is told ([`Found::reads`]), and the pulses are what is held.
fn rate(board: &mut Conversation, counts: u32) -> Result<()> {
    write(board, CONTROL, 0)?;
    write(board, HIGH_AT, counts / 2)?;
    write(board, LOW_AT, counts)?;
    write(board, COUNT, 0)?;
    write(board, CONTROL, RUNS)
}

/// The same numbers once more while it runs, and the count from nothing: what the maker's driver
/// writes when it is given a rate.
fn set_again(board: &mut Conversation, counts: u32) -> Result<()> {
    write(board, HIGH_AT, counts / 2)?;
    write(board, LOW_AT, counts)?;
    write(board, COUNT, 0)
}

fn pulsed(board: &mut Conversation, meter: &mut Meter, before: &Before) -> Result<Found> {
    set(board, CLOCK_AT, before.clock | CLOCK_ON)?;
    write(board, RESETS_ASSERTED_AT, before.asserted & !RESET)?;
    let released = word(board, RESETS_RELEASED_AT)?;
    if released & RESET == 0 {
        return Err(format!(
            "the block's reset is not reported released: {RESETS_RELEASED_AT:#x} reads \
             {released:08x}"
        ));
    }
    // It stands still and the pin carries it before the pin drives.
    write(board, CONTROL, 0)?;
    set(board, pad_at(PIN), PAD_LISTENS)?;
    set(
        board,
        CARRIES_AT,
        with_byte(before.carries, PLACE, CARRIES_PULSES),
    )?;
    set(board, DRIVES_AT, with_byte(before.drives, PLACE, ALWAYS))?;

    let (mut rates, mut reads) = (Vec::new(), [0; 3]);
    for (nth, counts) in COUNTS.into_iter().enumerate() {
        rate(board, counts)?;
        if nth == 0 {
            reads = [
                word(board, HIGH_AT)?,
                word(board, LOW_AT)?,
                word(board, CONTROL)?,
            ];
        }
        rates.push(timed(meter, counts)?);
    }
    rate(board, STAYS)?;
    // The meter begins again, and then the block is set again: so that falls in the meter's first
    // report, or in its second if the board was slow to take the lines. Both are taken, and the
    // second is to have pulses in it: the block is to go on.
    let mut spanned = Vec::new();
    for _ in 0..AGAIN {
        meter.begin()?;
        set_again(board, STAYS)?;
        let both = meter.reports(2)?;
        if both[1].times == 0 {
            return Err(format!(
                "no pulse came to the meter once {STAYS} counts were set again"
            ));
        }
        spanned.extend(both);
    }
    let again = Rate::of(STAYS, &spanned);
    let mut moved = Vec::new();
    for nth in 0..AGAIN {
        let up = if nth % 2 == 0 { STEP } else { 0 };
        meter.begin()?;
        write(board, LOW_AT, STAYS + up)?;
        moved.extend(meter.reports(2)?);
    }
    // From a count of nothing again, wherever moving it left the count.
    rate(board, STAYS)?;
    Ok(Found {
        rates: rates.try_into().map_err(|_| "not four rates")?,
        reads,
        again,
        odd: odd(&spanned),
        moved: Rate::of(STAYS, &moved),
        left: timed(meter, STAYS)?,
    })
}

/// What two fresh reports of the meter's find at `counts`.
fn timed(meter: &mut Meter, counts: u32) -> Result<Rate> {
    let told = meter.fresh(2)?;
    let rate = Rate::of(counts, &told);
    if rate.times == 0 {
        return Err(format!(
            "no pulse came to the meter at {counts} counts: is the wire from pin 35 on the \
             meter's GP5? Its pin reads {}",
            if told.iter().all(|report| report.high) {
                "high"
            } else {
                "low"
            }
        ));
    }
    Ok(rate)
}

/// Every word that was changed is as it was: the pin first, so that it doesn't drive while the
/// rest is put back.
fn put_back(board: &mut Conversation, before: &Before) -> Result<()> {
    let words = [
        (DRIVES_AT, before.drives),
        (CARRIES_AT, before.carries),
        (pad_at(PIN), before.pad),
        (RESETS_ASSERTED_AT, before.asserted),
        (CLOCK_AT, before.clock),
    ];
    let mut wrong = Vec::new();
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

/// What was seen of the pulses while something else went on.
#[derive(Clone, Debug, PartialEq)]
pub struct Watched {
    pub reports: usize,
    pub all: Rate,
    /// The reports with a stretch that had no two pulses in it, and those with a time four
    /// microseconds or more from their first.
    pub silent: usize,
    pub odd: usize,
    /// The reports whose least and most are further apart than [`STEADY`].
    pub unsteady: usize,
    /// How many times the pin rose from the end of the first report to the end of the last, by
    /// the meter's chip's own count, watched or not.
    pub rises: u64,
}

impl Watched {
    /// Of these reports, in which there is to be a pulse.
    pub fn of(told: &[Report]) -> Result<Self> {
        let all = Rate::of(0, told);
        if all.times == 0 {
            return Err(format!("no pulse came in {} reports", told.len()));
        }
        Ok(Self {
            reports: told.len(),
            all,
            silent: told.iter().filter(|report| report.silent > 0).count(),
            odd: told.iter().filter(|report| odd(&[**report]) > 0).count(),
            unsteady: (told.iter())
                .filter(|report| report.most - report.least > STEADY)
                .count(),
            rises: match (told.first(), told.last()) {
                (Some(first), Some(last)) => last.rises.saturating_sub(first.rises),
                _ => 0,
            },
        })
    }

    pub fn lines(&self) -> Vec<String> {
        vec![
            format!(
                "{} reports, one after another, of {} stretches of 8 ms each",
                self.reports, WINDOWS
            ),
            format!(
                "{} times between two pulses, {:.4} us each on average, each {} to {} us",
                self.all.times,
                self.all.each(),
                self.all.least,
                self.all.most
            ),
            format!(
                "reports with a stretch that had no two pulses: {}; with a time 4 us or more \
                 from their first: {}; with times more than {STEADY} us apart: {}",
                self.silent, self.odd, self.unsteady
            ),
            format!(
                "from the end of the first report to the end of the last the pin rose {} times, \
                 by the meter's chip's own count, watched or not",
                self.rises
            ),
        ]
    }
}

/// Has the meter begin again and takes its reports until `enough` says so of how many there are,
/// each with when it came, in milliseconds from when the meter began again, as a line of `log`:
/// which is written whatever comes of it.
pub fn told(
    meter: &mut Meter,
    mut enough: impl FnMut(usize) -> bool,
    log: &Path,
) -> Result<Vec<(u64, Report)>> {
    let (mut told, mut text) = (Vec::<(u64, Report)>::new(), String::new());
    let went: Result<()> = (|| {
        meter.named()?;
        meter.begin()?;
        let began = Instant::now();
        loop {
            let next = meter.report(told.len())?;
            let at = u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
            told.push((at, next));
            let line = next.line();
            let _ = write!(text, "{at} {}", line.as_str());
            if enough(told.len()) {
                return Ok(());
            }
        }
    })();
    std::fs::write(log, text).map_err(|e| format!("{}: {e}", log.display()))?;
    went?;
    Ok(told)
}

/// [`told`], and what those reports say of pulses that go on.
pub fn watched(
    meter: &mut Meter,
    enough: impl FnMut(usize) -> bool,
    log: &Path,
) -> Result<Watched> {
    let told: Vec<Report> = (told(meter, enough, log)?.into_iter())
        .map(|(_, report)| report)
        .collect();
    Watched::of(&told)
}

/// [`ask`] over the board's serial port and the meter's first, by their device files. What the
/// board's gave is kept as `board-pulses.raw` in the build's folder, and the meter's as
/// `pulse-meter.raw`.
pub fn board(board: &Path, meter: &Path) -> Result<Vec<String>> {
    let (env, _) = Env::new()?;
    let c = Conversation::on(board, Kernel::Verified, env.out.join("board-pulses.raw"))?;
    let meter = Conversation::on(meter, Kernel::Verified, env.out.join("pulse-meter.raw"))?;
    asked(c, &mut Meter::over(meter)).map(|found| found.lines())
}

/// [`ask`], with what the two ports gave kept as the conversations' logs, whatever came of it.
pub fn asked(mut c: Conversation, meter: &mut Meter) -> Result<Found> {
    let log = c.log.clone();
    let mut found = None;
    let went = ask(&mut c, meter).map(|all| found = Some(all));
    let kept = meter.keep();
    run_and_log(went, c.end_raw(), &log)?;
    kept?;
    found.ok_or_else(|| "nothing was found".into())
}

/// [`watched`] over the meter's first port, for so many seconds. Its reports are kept as
/// `pulse-watch.txt` in the build's folder, and what the port gave as `pulse-watch.raw`.
pub fn watch(meter: &Path, seconds: u64) -> Result<Vec<String>> {
    let (env, _) = Env::new()?;
    let port = Conversation::on(meter, Kernel::Verified, env.out.join("pulse-watch.raw"))?;
    let mut meter = Meter::over(port);
    let log = env.out.join("pulse-watch.txt");
    let began = Instant::now();
    let seen = watched(&mut meter, |_| began.elapsed().as_secs() >= seconds, &log);
    meter.keep()?;
    seen.map(|seen| seen.lines())
}
