//! What a pin did, report by report (`crate::pin`): tried on reports made by hand, and on the
//! pretend board of the pulse measurement with its meter looking on (`super::pulses`).

use tentzhen_pulse_meter::Report;

use super::pulses::{Both, Wrong, telling};
use crate::pin::{Span, lines, spans};

/// A report that came at `at`, at whose end the pin had risen `rises` times in all and read so.
fn told(at: u64, rises: u64, high: bool) -> (u64, Report) {
    let report = Report {
        number: 0,
        times: 0,
        first: 0,
        least: 0,
        most: 0,
        sum: 0,
        by: [0; tentzhen_pulse_meter::PLACES],
        silent: 100,
        high,
        rises,
    };
    (at, report)
}

/// The reports in which the pin did not rise and read the same are one span, and so are those,
/// one after another, in which it rose. The first report is in none: what it has risen by its
/// end is what the others are counted from.
#[test]
fn what_a_pin_did_is_told_span_by_span() {
    let reports = [
        // Seven rises before the first report's end, which are in no span.
        told(800, 7, true),
        told(1_600, 7, true),
        told(2_400, 7, true),
        // It fell, and did not rise.
        told(3_200, 7, false),
        told(4_000, 7, false),
        // One rise, and low again by the report's end: a pulse.
        told(4_800, 8, false),
        told(5_600, 8, false),
        // Pulses, in three reports.
        told(6_400, 1_008, true),
        told(7_200, 2_008, false),
        told(8_000, 2_010, true),
        // None, and high.
        told(8_800, 2_010, true),
    ];
    let span = |from, to, by, rises, high, low| Span {
        from,
        to,
        by,
        rises,
        high,
        low,
    };
    assert_eq!(
        spans(&reports),
        [
            span(1, 2, 2_400, 0, 2, 0),
            span(3, 4, 4_000, 0, 0, 2),
            span(5, 5, 4_800, 1, 0, 1),
            span(6, 6, 5_600, 0, 0, 1),
            span(7, 9, 8_000, 2_002, 2, 1),
            span(10, 10, 8_800, 0, 1, 0),
        ]
    );
    assert_eq!(
        lines(&reports),
        [
            "report 0 came 0.8 s after the meter began again, and the pin read high at its end: \
             what the pin did before that is not told",
            "reports 1 to 2, by 2.4 s: the pin did not rise, and read high at the end of each",
            "reports 3 to 4, by 4.0 s: the pin did not rise, and read low at the end of each",
            "report 5, by 4.8 s: the pin rose 1 times, and read high at the end of 0 and low at \
             the end of 1",
            "report 6, by 5.6 s: the pin did not rise, and read low at the end of each",
            "reports 7 to 9, by 8.0 s: the pin rose 2002 times, and read high at the end of 2 \
             and low at the end of 1",
            "report 10, by 8.8 s: the pin did not rise, and read high at the end of each",
            "in the 10 reports after the first the pin rose 2003 times in all, by the meter's \
             chip's own count",
        ]
    );
    // With pulses to the end, the rises of the last span are in what is said of them all.
    assert_eq!(
        lines(&reports[..10]).last().unwrap(),
        "in the 9 reports after the first the pin rose 2003 times in all, by the meter's chip's \
         own count"
    );
    // One report is of nothing but itself, and none is said.
    assert_eq!(spans(&reports[..1]), []);
    assert_eq!(lines(&reports[..1]).len(), 2);
    assert_eq!(lines(&[]), ["the meter told no report"]);
}

/// On a board whose pin nothing has set, the pin does not rise, and reads high, pulled up by
/// the meter: one span, of every report after the first.
#[test]
fn a_pin_that_nothing_has_set_does_not_rise_and_reads_high() {
    let (told, _) = telling("a-pin-not-set", Both::new(Wrong::Nothing), 5);
    let told = told.unwrap();
    assert_eq!(told.len(), 5);
    let spans = spans(&told);
    assert_eq!(spans.len(), 1, "{spans:?}");
    let span = spans[0];
    assert_eq!(
        (span.from, span.to, span.rises, span.high, span.low),
        (1, 4, 0, 4, 0)
    );
    assert_eq!(span.by, told[4].0);
    let lines = lines(&told);
    assert_eq!(lines.len(), 3);
    assert!(
        lines[1].starts_with("reports 1 to 4, by ")
            && lines[1].ends_with(" s: the pin did not rise, and read high at the end of each"),
        "{lines:?}"
    );
    assert_eq!(
        lines[2],
        "in the 4 reports after the first the pin rose 0 times in all, by the meter's chip's own \
         count"
    );
}

/// On a board whose pulses are on, every report is in one span, with the rises of them all:
/// what the last report has more than the first. Each report is kept as a line with when it
/// came, by this computer's clock, which goes on while the pretend makes the five.
#[test]
fn a_pin_with_pulses_on_it_is_one_span_of_all_its_rises() {
    let (told, kept) = telling("a-pin-with-pulses", Both::left_on(Wrong::Nothing), 5);
    let told = told.unwrap();
    let lines: Vec<String> = (told.iter())
        .map(|(at, report)| format!("{at} {}", report.line().as_str()))
        .collect();
    assert_eq!(kept, lines.concat());
    assert!(told[4].0 > told[0].0, "{told:?}");
    assert!(told.windows(2).all(|pair| pair[0].0 <= pair[1].0));
    let spans = spans(&told);
    assert_eq!(spans.len(), 1, "{spans:?}");
    let span = spans[0];
    assert_eq!((span.from, span.to, span.high + span.low), (1, 4, 4));
    assert_eq!(span.rises, told[4].1.rises - told[0].1.rises);
    // Four reports of 800 ms, with a pulse each 50.02 us.
    assert!((63_000..65_000).contains(&span.rises), "{span:?}");
}
