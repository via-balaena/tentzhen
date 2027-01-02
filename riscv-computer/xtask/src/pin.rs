//! What a pin of the board's does while nothing of ours has set it: from the board's reset,
//! while its firmware is loaded and while a brain is started (`docs/massage-table.md`, "A table
//! with no controllers, step by step", step 4), with the pulse meter looking on.
//!
//! The meter tells in each report how many times its pin has risen, by its chip's own count,
//! and what the pin read at the report's end. So every rise is told, in whichever report it
//! came. A fall is told by what the pin read at a report's end, or by the rise that undid it.
//!
//! What this cannot tell: when in a report's 0.8 s the pin did a thing; whether a pin that reads
//! high is driven high or is let go, since the meter pulls its pin up; what the pin did before
//! the meter's first report, or while the board's power came on; and any pin but the one the
//! meter's wire is on.

use std::path::Path;
use std::time::Instant;

use tentzhen_pulse_meter::Report;

use crate::guard::Conversation;
use crate::pulses::{Meter, told};
use crate::{Env, Kernel, Result};

/// Some of the meter's reports, one after another, in which the pin did one thing: it did not
/// rise, and read the same at the end of each; or it rose in each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// The first and the last of them. The meter's first report is number 0, and is in no span:
    /// what the pin did in it is not told.
    pub from: usize,
    pub to: usize,
    /// When the last of them came, in milliseconds from when the meter began again, by this
    /// computer's clock.
    pub by: u64,
    /// How many times the pin rose in them.
    pub rises: u64,
    /// How many of them found the pin high at their end, and how many low.
    pub high: usize,
    pub low: usize,
}

/// What the pin did from the end of the meter's first report on. Each report is given with
/// when it came.
pub fn spans(told: &[(u64, Report)]) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    for (before, pair) in told.windows(2).enumerate() {
        let ((_, last), (by, report)) = (pair[0], pair[1]);
        let rises = report.rises.saturating_sub(last.rises);
        let (high, low) = (usize::from(report.high), usize::from(!report.high));
        let goes_on = |span: &Span| match rises {
            0 => span.rises == 0 && (span.high > 0) == report.high,
            _ => span.rises > 0,
        };
        match spans.last_mut().filter(|span| goes_on(span)) {
            Some(span) => {
                (span.to, span.by) = (before + 1, by);
                span.rises += rises;
                span.high += high;
                span.low += low;
            }
            None => spans.push(Span {
                from: before + 1,
                to: before + 1,
                by,
                rises,
                high,
                low,
            }),
        }
    }
    spans
}

/// What is printed of those reports.
pub fn lines(told: &[(u64, Report)]) -> Vec<String> {
    let seconds = |ms: u64| ms as f64 / 1e3;
    let level = |high: bool| if high { "high" } else { "low" };
    let Some((first, report)) = told.first() else {
        return vec!["the meter told no report".into()];
    };
    let mut lines = vec![format!(
        "report 0 came {:.1} s after the meter began again, and the pin read {} at its end: \
         what the pin did before that is not told",
        seconds(*first),
        level(report.high)
    )];
    let spans = spans(told);
    for span in &spans {
        let which = match span.from == span.to {
            true => format!("report {}, by {:.1} s", span.from, seconds(span.by)),
            false => format!(
                "reports {} to {}, by {:.1} s",
                span.from,
                span.to,
                seconds(span.by)
            ),
        };
        lines.push(match span.rises {
            0 => format!(
                "{which}: the pin did not rise, and read {} at the end of each",
                level(span.high > 0)
            ),
            rises => format!(
                "{which}: the pin rose {rises} times, and read high at the end of {} and low at \
                 the end of {}",
                span.high, span.low
            ),
        });
    }
    let rises: u64 = spans.iter().map(|span| span.rises).sum();
    lines.push(format!(
        "in the {} reports after the first the pin rose {rises} times in all, by the meter's \
         chip's own count",
        told.len() - 1
    ));
    lines
}

/// The meter's reports for so many seconds, over its first port, and what the pin did in them.
/// The reports are kept as `pin-watch.txt` in the build's folder, each with when it came, and
/// what the port gave as `pin-watch.raw`.
pub fn watch(meter: &Path, seconds: u64) -> Result<Vec<String>> {
    let (env, _) = Env::new()?;
    let port = Conversation::on(meter, Kernel::Verified, env.out.join("pin-watch.raw"))?;
    let mut meter = Meter::over(port);
    let log = env.out.join("pin-watch.txt");
    let began = Instant::now();
    let told = told(&mut meter, |_| began.elapsed().as_secs() >= seconds, &log);
    meter.keep()?;
    told.map(|told| lines(&told))
}
