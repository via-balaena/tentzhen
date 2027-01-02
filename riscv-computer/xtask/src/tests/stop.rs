//! The watchdog's trial tried on the pretend board of the pulse measurement
//! (`crate::stop`, `super::pulses::Both`): the board's watchdog counts down, begins again when it
//! is fed and starts the chip again when it is not, as the chip maker's drivers say, and the
//! meter looks at the pin as its program does. It is what the papers say and not the chip.

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tentzhen_pulse_meter::{Report, WINDOWS, hello};

use super::pulses::{Both, TOLD_IN, Wrong, goes, on};
use crate::Result;
use crate::guard::{CLOCK_ON, RESETS_ASSERTED_AT};
use crate::pulses::{Meter, Rate};
use crate::stop::{
    self, AFTER, BUS_CLOCK_AT, CLEAR, CONTROL, CORE_CLOCK_AT, COUNTS, FED, HALF, HERTZ, KEY, LEFT,
    LOAD, LOCK, MOST, RESETS, STARTS_AGAIN, Stopped, UNFED, VALUE,
};

/// The trial on `both`, and the board after it.
fn tried(test: &str, both: Both) -> (Result<Stopped>, Both) {
    let [(board, its_board), (meter, its_meter)] = [(); 2].map(|()| UnixStream::pair().unwrap());
    let (done, clock) = (Arc::new(AtomicBool::new(false)), both.clock.clone());
    let over = done.clone();
    let ends = std::thread::spawn(move || goes(both, its_board, its_meter, &over));
    let mut meter = Meter::given(on(test, meter, "stop-meter.raw"), TOLD_IN);
    let found = stop::asked(on(test, board, "board-stop.raw"), &mut meter, &|| {
        clock.looked_at()
    });
    done.store(true, Ordering::Relaxed);
    (found, ends.join().unwrap())
}

/// What went wrong, without where the board's log was kept, which is said after it.
fn wrong(test: &str, both: Both) -> (String, Both) {
    let (found, both) = tried(test, both);
    let said = found.expect_err("it went right");
    let kept = format!("/target/xtask-tests/{test}/board-stop.raw)");
    let (said, log) = said.rsplit_once(" (").expect(&said);
    assert!(log.ends_with(&kept), "{log}");
    (said.into(), both)
}

const UNLOCK: (u64, u32) = (0x1307_0c00, 0x1acc_e551);
const LOCKED: (u64, u32) = (0x1307_0c00, 0xe533_1aae);
/// A feed, as the drivers write it.
const FEED: [(u64, u32); 4] = [UNLOCK, (0x1307_000c, 1), (0x1307_0000, 96_000_000), LOCKED];
/// The count's rate is taken: it counts from the most there is, and is stopped.
const RATE: [(u64, u32); 8] = [
    UNLOCK,
    (0x1307_000c, 1),
    (0x1307_0000, 0xffff_ffff),
    (0x1307_0008, 1),
    LOCKED,
    UNLOCK,
    (0x1307_0008, 0),
    LOCKED,
];
/// The watchdog is started, set to start the chip again.
const START: [(u64, u32); 6] = [
    UNLOCK,
    (0x1307_0008, 2),
    (0x1307_000c, 1),
    (0x1307_0000, 96_000_000),
    (0x1307_0008, 3),
    LOCKED,
];
/// The watchdog is stopped, and the words are put back as [`Both::left_on`] has them.
const BACK: [(u64, u32); 6] = [
    UNLOCK,
    (0x1307_0008, 0),
    LOCKED,
    (0x1302_0304, 0xff9f_e0ff),
    (0x1302_01ec, 0),
    (0x1302_01e8, 0),
];
/// The watchdog's clocks are switched on and its resets released, from [`Both::left_on`].
const READY: [(u64, u32); 3] = [
    (0x1302_01e8, 0x8000_0000),
    (0x1302_01ec, 0x8000_0000),
    (0x1302_0304, 0xff9f_80ff),
];

/// What the pretend board itself kept of a trial: each time the build tool looked at the clock,
/// when each word was written, when the watchdog's count was read, and when the meter told each
/// line. The pretend's time goes faster than the tool's, so a tool that is slow to be run for a
/// moment looks at the clock later than it would have. What it is to find is then worked out
/// here from the looks that it did take, to the number.
pub(super) struct Kept<'a> {
    both: &'a Both,
    looks: Vec<Duration>,
}

impl<'a> Kept<'a> {
    pub(super) fn by(both: &'a Both) -> Self {
        Self {
            both,
            looks: both.clock.looks.lock().unwrap().clone(),
        }
    }

    /// The tool's last look at the clock by `at`.
    pub(super) fn before(&self, at: Duration) -> Duration {
        let look = self.looks.iter().rfind(|look| **look <= at);
        *look.unwrap_or_else(|| panic!("no look by {at:?}"))
    }

    /// Its first look from `at` on.
    pub(super) fn after(&self, at: Duration) -> Duration {
        let look = self.looks.iter().find(|look| **look >= at);
        *look.unwrap_or_else(|| panic!("no look from {at:?} on"))
    }

    /// The count's rate, a second: what it fell by from its first read to its second, over the
    /// longest that can have taken, from the look before the first to the look after the second,
    /// and over the shortest, from the look after the first to the look before the second.
    fn rate(&self) -> (u64, u64) {
        let [(first, at), (second, then)] = self.both.counted[..] else {
            panic!("the count was read {:?}", self.both.counted)
        };
        let fell = u128::from(first - second) * 1_000_000_000;
        let longest = self.after(then) - self.before(at);
        let shortest = self.before(then) - self.after(at);
        (
            (fell / longest.as_nanos()) as u64,
            fell.div_ceil(shortest.as_nanos()) as u64,
        )
    }

    /// The most from one feed to the next, in milliseconds: from the look before a feed, or
    /// before the watchdog was started, to the look after the next feed. The watchdog's start
    /// is the write numbered `start`, and every write after it is a feed's.
    fn apart(&self, start: usize) -> u64 {
        let at = &self.both.wrote_at;
        let (mut since, mut apart) = (self.before(at[start]), Duration::ZERO);
        for feed in at[start + START.len()..].chunks(FEED.len()) {
            apart = apart.max(self.after(feed[FEED.len() - 1]) - since);
            since = self.before(feed[0]);
        }
        apart.as_millis() as u64
    }

    /// How long after the last feed the pulses ended, in milliseconds, the least and the most
    /// ([`Kept::ended_since`]): from the look before the last four writes, which are the last
    /// feed.
    fn ended(&self) -> (u64, u64) {
        self.ended_since(self.both.wrote_at[self.both.wrote_at.len() - FEED.len()])
    }

    /// How long after `since` the pulses ended, in milliseconds, the least and the most. The
    /// least is by the stretches with two pulses that the meter told of once it had begun again
    /// for the last time. The most is from the look before `since` to the look after the first
    /// report with a stretch without two, less all such stretches of that report but one.
    pub(super) fn ended_since(&self, since: Duration) -> (u64, u64) {
        let (told, name) = (&self.both.told, hello());
        let begun = told.iter().rposition(|(_, line)| line == name.as_str());
        let (mut pulsing, mut first) = (0, None);
        for (at, line) in &told[begun.unwrap() + 1..] {
            let report = Report::read(line).unwrap();
            pulsing += u64::from(WINDOWS - report.silent);
            if report.silent > 0 {
                first = Some((*at, u64::from(report.silent)));
                break;
            }
        }
        let (at, silent) = first.unwrap();
        let took = self.after(at) - self.before(since);
        (
            (pulsing - 1) * 8,
            took.as_millis() as u64 + 1 - (silent - 1) * 8,
        )
    }
}

/// Whether the words that the trial may change are as [`Both::left_on`] has them, and the
/// watchdog stopped.
fn as_it_was(both: &Both) -> bool {
    both.words[&BUS_CLOCK_AT] == 0
        && both.words[&CORE_CLOCK_AT] == 0
        && both.words[&RESETS_ASSERTED_AT] == 0xff9f_e0ff
        && both.dog_control == 0
}

/// The watchdog's words are where its papers have them.
#[test]
fn the_watchdog_s_words_are_where_its_papers_have_them() {
    assert_eq!(
        [LOAD, VALUE, CONTROL, CLEAR, LOCK],
        [
            0x1307_0000,
            0x1307_0004,
            0x1307_0008,
            0x1307_000c,
            0x1307_0c00
        ]
    );
    assert_eq!((KEY, COUNTS, STARTS_AGAIN), (0x1acc_e551, 1, 2));
    assert_eq!(
        (BUS_CLOCK_AT, CORE_CLOCK_AT, CLOCK_ON),
        (0x1302_01e8, 0x1302_01ec, 1 << 31)
    );
    assert_eq!((RESETS_ASSERTED_AT, RESETS), (0x1302_0304, 0x6000));
    assert_eq!((HERTZ, MOST, HALF), (24_000_000, 0xffff_ffff, 96_000_000));
    assert_eq!((LEFT.as_secs(), FED, UNFED, AFTER), (3, 30, 23, 3));
}

/// Fed, the watchdog lets the pulses go on. Not fed, it starts the chip again eight seconds
/// after its last feed, and the pulses end then. Nothing is typed at a chip that has started
/// again.
#[test]
fn a_watchdog_that_is_fed_lets_the_pulses_go_on_and_one_that_is_not_ends_them() {
    let test = "a_watchdog_that_is_fed_lets_the_pulses_go_on_and_one_that_is_not_ends_them";
    let (found, both) = tried(test, Both::left_on(Wrong::Nothing));
    let found = found.unwrap();

    let mut writes = Vec::from(READY);
    writes.extend(RATE);
    writes.extend(START);
    for _ in 0..31 {
        writes.extend(FEED);
    }
    assert_eq!(both.wrote, writes);

    // The pretend's count goes down once in 41,667 ps: 23,999,808 a second.
    let kept = Kept::by(&both);
    assert!(found.slowest <= 23_999_808 && 23_999_808 <= found.fastest);
    assert_eq!((found.slowest, found.fastest), kept.rate(), "{found:?}");
    // 30 reports of 800 ms, with a pulse every 50.02 us, and a little lost at each stretch's ends.
    assert!((474_000..480_000).contains(&found.fed.times), "{found:?}");
    assert!(49 <= found.fed.least && found.fed.most <= 51, "{found:?}");
    assert_eq!(found.fed.silent, 0);
    // A feed in each report of 800 ms.
    assert_eq!(found.apart, kept.apart(READY.len() + RATE.len()));
    assert!(found.apart >= 800, "{found:?}");
    // Eight seconds, and the pulses end.
    assert!(found.least <= 8_000 && 8_000 < found.most, "{found:?}");
    assert_eq!((found.least, found.most), kept.ended(), "{found:?}");
    assert!(found.as_the_papers_say());
    assert_eq!((found.high, found.low, found.other), (true, false, 0));
    assert!(found.asks > 0);

    // The chip started again eight seconds after a feed, and is as new.
    let restarted = both.restarted.unwrap();
    assert!(both.words[&BUS_CLOCK_AT] == 0 && both.dog_control == 0);
    assert_eq!(both.words[&RESETS_ASSERTED_AT], 0xff9f_f0ff);
    assert!(restarted > 30_000_000_000_000, "{restarted}");
    assert_eq!(both.unheard, 0);
}

/// Where the firmware left the watchdog's clocks on and its resets released, they are not
/// written.
#[test]
fn a_watchdog_that_has_its_clocks_already_is_given_none() {
    let test = "a_watchdog_that_has_its_clocks_already_is_given_none";
    let (found, both) = tried(test, Both::left_on(Wrong::DogReady));
    let found = found.unwrap();
    assert_eq!(both.wrote[..8], RATE);
    assert_eq!(both.wrote[8..14], START);
    assert_eq!(both.wrote.len(), 8 + 6 + 31 * 4);
    assert!(found.least <= 8_000 && 8_000 < found.most, "{found:?}");
    assert!(both.restarted.is_some());
}

/// With no pulses on, or with another meter, nothing is written.
#[test]
fn with_no_pulses_nothing_is_written() {
    let test = "with_no_pulses_nothing_is_written";
    let (said, both) = wrong(test, Both::new(Wrong::Nothing));
    let none = "no steady pulses come to the meter, and nothing was written: board-pulses leaves \
                them on, and is to be run first";
    assert_eq!(said, none);
    assert_eq!(both.wrote, []);

    let (said, both) = wrong(test, Both::left_on(Wrong::Other));
    let other = "the meter's first line is \"tentzhen pulse meter 1 8000 100\\n\", and was to be \
                 \"tentzhen pulse meter 2 8000 100\\n\"";
    assert_eq!(said, other);
    assert_eq!(both.wrote, []);
}

/// A watchdog that is on already, counting or set to start the chip again, is left alone: none
/// of its words is written.
#[test]
fn a_watchdog_that_is_on_already_is_left_alone() {
    let test = "a_watchdog_that_is_on_already_is_left_alone";
    for control in [1, 2] {
        let (said, both) = wrong(test, Both::left_on(Wrong::DogRuns(control)));
        let all = format!(
            "the watchdog is on already: 0x13070008 reads 0000000{control}, and none of its \
             words was written; what was written is as it was"
        );
        assert_eq!(said, all);
        // Its clocks were on and its resets released: they are written as they were, and no
        // more.
        assert_eq!(
            both.wrote,
            [
                (0x1302_0304, 0xff9f_80ff),
                (0x1302_01ec, 0x8000_0000),
                (0x1302_01e8, 0x8000_0000)
            ]
        );
        assert_eq!(both.dog_control, control);
        assert_eq!(both.restarted, None);
    }
}

/// Resets that are not both reported released are said, and none of the watchdog's words is
/// written. The clock that was on is not written, the reset that was released is not released
/// again, and each word is put back as it was. A word that does not go back is named.
#[test]
fn resets_that_are_not_reported_released_are_said() {
    let test = "resets_that_are_not_reported_released_are_said";
    let first = "the watchdog's resets are not both reported released: 0x13020314 reads 00603f00";
    let writes = [
        (0x1302_01ec, 0x8000_0000),
        (0x1302_0304, 0xff9f_80ff),
        (0x1302_0304, 0xff9f_c0ff),
        (0x1302_01ec, 0),
        (0x1302_01e8, 0x8000_0000),
    ];
    let (said, both) = wrong(test, Both::left_on(Wrong::DogHeld));
    assert_eq!(said, format!("{first}; what was written is as it was"));
    assert_eq!(both.wrote, writes);
    assert_eq!(both.words[&CORE_CLOCK_AT], 0);

    let (said, both) = wrong(test, Both::left_on(Wrong::Sticks));
    let rest = "; and the board is not as it was: 0x130201ec reads 80000000 and was 00000000";
    assert_eq!(said, format!("{first}{rest}"));
    assert_eq!(both.wrote, writes);
}

/// A count that stands still, or that goes down at another rate than the papers' by more than a
/// tenth, is not set to start the chip again: the watchdog is stopped, and the words are as they
/// were.
#[test]
fn a_count_at_another_rate_is_not_set_to_start_the_chip_again() {
    let test = "a_count_at_another_rate_is_not_set_to_start_the_chip_again";
    let mut writes = Vec::from(READY);
    writes.extend(RATE);
    writes.extend(BACK);

    let (said, both) = wrong(test, Both::left_on(Wrong::DogDead));
    let still = "the watchdog's count does not go down: 0x13070004 read 4294967295 and then \
                 4294967295; what was written is as it was";
    assert_eq!(said, still);
    assert_eq!(both.wrote, writes);
    assert!(as_it_was(&both) && both.restarted.is_none());

    // Twenty times as fast, half as fast, and twelve in a hundred to either side: a count takes
    // so many picoseconds, and that is so many a second.
    for (tick, hertz) in [
        (2_083, 480_076_812),
        (83_334, 11_999_904),
        (37_202, 26_880_275),
        (47_349, 21_119_770),
    ] {
        let (said, both) = wrong(test, Both::left_on(Wrong::DogTick(tick)));
        let numbers: Vec<u64> = said
            .split(' ')
            .filter_map(|word| word.parse().ok())
            .collect();
        assert!(numbers.len() == 2, "{said}");
        assert!(numbers[0] <= hertz && hertz <= numbers[1], "{said}");
        let (slowest, fastest) = Kept::by(&both).rate();
        assert_eq!(numbers, [slowest, fastest], "{said}");
        assert!(
            said.starts_with("the watchdog's count goes down "),
            "{said}"
        );
        let rest = " a second, and its papers give 24000000: it was not set to start the chip \
                    again; what was written is as it was";
        assert!(said.ends_with(rest), "{said}");
        assert_eq!(both.wrote, writes);
        assert!(as_it_was(&both) && both.restarted.is_none());
    }
}

/// A rate is within a tenth of the papers' from 21.6 to 26.4 million a second, with both ends,
/// and no further to either side.
#[test]
fn a_rate_is_within_a_tenth_of_the_papers_to_the_count() {
    assert!(stop::within_a_tenth(21_600_000, 26_400_000));
    assert!(stop::within_a_tenth(24_000_000, 24_000_000));
    assert!(!stop::within_a_tenth(21_599_999, 26_400_000));
    assert!(!stop::within_a_tenth(21_600_000, 26_400_001));
    assert!(!stop::within_a_tenth(21_599_999, 21_599_999));
    assert!(!stop::within_a_tenth(26_400_001, 26_400_001));
}

/// A count that goes down within a tenth of the papers' rate is set to start the chip again,
/// and the pulses are found to end when that count has gone by twice: at three in a hundred to
/// either side, 7.767 s and 8.248 s after the last feed, which the papers' own rate would not
/// give.
#[test]
fn a_count_within_a_tenth_is_set_and_the_pulses_end_when_it_has_gone_by_twice() {
    let test = "a_count_within_a_tenth_is_set_and_the_pulses_end_when_it_has_gone_by_twice";
    for (tick, ends) in [(40_453, 7_766), (42_956, 8_247)] {
        let (found, both) = tried(test, Both::left_on(Wrong::DogTick(tick)));
        let found = found.unwrap();
        assert!(found.least <= ends && ends < found.most, "{found:?}");
        assert_eq!((found.least, found.most), Kept::by(&both).ended());
        assert!(found.as_the_papers_say(), "{found:?}");
        let papers = Stopped {
            slowest: u64::from(HERTZ),
            fastest: u64::from(HERTZ),
            ..found.clone()
        };
        assert!(!papers.as_the_papers_say(), "{found:?}");
        assert!(both.restarted.is_some());
    }
}

/// A watchdog that a write does not stop is said before it is set to start the chip again.
#[test]
fn a_watchdog_that_does_not_stop_is_said() {
    let test = "a_watchdog_that_does_not_stop_is_said";
    let (said, both) = wrong(test, Both::left_on(Wrong::WontStop));
    let all = "the watchdog was stopped and is not: 0x13070008 reads 00000001; and the board is \
               not as it was: the watchdog is not stopped: 0x13070008 reads 00000001";
    assert_eq!(said, all);
    let mut writes = Vec::from(READY);
    writes.extend(RATE);
    writes.extend(BACK);
    assert_eq!(both.wrote, writes);
    assert_eq!(both.restarted, None);
}

/// A board that hangs at the watchdog's words is said to answer no more.
#[test]
fn a_board_that_hangs_at_the_watchdog_s_words_is_said_to() {
    let test = "a_board_that_hangs_at_the_watchdog_s_words_is_said_to";
    let (said, both) = wrong(test, Both::left_on(Wrong::DogHangs));
    let all = "no prompt within 2s of \"\\r\"; the port gave \"\"; and U-Boot answers no more, so \
               nothing was put back: the board's line gave 0 C and 0 other bytes meanwhile";
    assert_eq!(said, all);
    assert_eq!(both.wrote, READY);
}

/// Pulses that end while the watchdog is fed are said at the first report that has a stretch
/// without two, and the watchdog is stopped.
#[test]
fn pulses_that_end_while_the_watchdog_is_fed_are_said() {
    let test = "pulses_that_end_while_the_watchdog_is_fed_are_said";
    // Twelve seconds in: the meter's first reports and the count's rate take under six.
    let (said, both) = wrong(test, Both::left_on(Wrong::Ends(12_000_000_000_000)));
    let first = "the pulses ended while the watchdog was fed, in the meter's report ";
    assert!(said.starts_with(first), "{said}");
    assert!(said.ends_with("; what was written is as it was"), "{said}");
    let report: Vec<&str> = said.split('"').nth(1).unwrap().split(' ').collect();
    let number = |at: usize| report[at].parse::<u32>().unwrap();
    // It has times between two pulses, and stretches without two.
    assert!(number(2) > 0 && number(report.len() - 3) > 0, "{said}");
    assert_eq!(both.wrote[both.wrote.len() - 6..], BACK);
    assert!(as_it_was(&both) && both.restarted.is_none());
}

/// A watchdog that never starts the chip again is said not to, and is stopped.
#[test]
fn a_watchdog_that_starts_nothing_again_is_said_and_stopped() {
    let test = "a_watchdog_that_starts_nothing_again_is_said_and_stopped";
    let (said, both) = wrong(test, Both::left_on(Wrong::NoBite));
    let all = "the watchdog was not fed for 18.4 s and the pulses went on; what was written is \
               as it was";
    assert_eq!(said, all);
    assert_eq!(both.wrote[both.wrote.len() - 6..], BACK);
    assert_eq!(both.wrote.len(), 3 + 8 + 6 + 31 * 4 + 6);
    assert!(as_it_was(&both) && both.restarted.is_none());
}

/// A chip that starts again while pulses still come to the meter is told apart from a watchdog
/// that starts nothing: U-Boot answers no more, and the boot ROM asks.
#[test]
fn a_chip_that_starts_again_and_still_pulses_is_told_apart() {
    let test = "a_chip_that_starts_again_and_still_pulses_is_told_apart";
    let (said, both) = wrong(test, Both::left_on(Wrong::BiteLeavesPulses));
    let first = "the watchdog was not fed for 18.4 s and the pulses went on; and U-Boot answers \
                 no more, so nothing was put back: the board's line gave ";
    assert!(said.starts_with(first), "{said}");
    let asks: usize = said[first.len()..]
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(asks > 0, "{said}");
    assert!(said.ends_with(" C and 0 other bytes meanwhile"), "{said}");
    assert!(both.restarted.is_some());
}

/// Pulses that end and then come again are said.
#[test]
fn pulses_that_come_again_are_said() {
    let test = "pulses_that_come_again_are_said";
    let (said, both) = wrong(test, Both::left_on(Wrong::ComesBack));
    let first = "the pulses ended and came again, within 3 reports; and U-Boot answers no more";
    assert!(said.starts_with(first), "{said}");
    assert!(both.restarted.is_some());
}

/// Pulses that end while U-Boot still answers are said: the chip did not start again.
#[test]
fn pulses_that_end_with_u_boot_still_there_are_said() {
    let test = "pulses_that_end_with_u_boot_still_there_are_said";
    let (said, both) = wrong(test, Both::left_on(Wrong::OnlyPulses));
    let all = "the pulses ended, and U-Boot still answers; what was written is as it was";
    assert_eq!(said, all);
    assert_eq!(both.restarted, None);
    assert!(as_it_was(&both));
}

/// A watchdog that starts the chip again the first time it has counted to nothing is told apart
/// from one that counts twice over: the pulses end after four seconds and not eight.
#[test]
fn a_watchdog_that_counts_once_over_is_told_apart() {
    let test = "a_watchdog_that_counts_once_over_is_told_apart";
    let (found, both) = tried(test, Both::left_on(Wrong::BitesOnce));
    let found = found.unwrap();
    assert!(found.least <= 4_000 && 4_000 < found.most, "{found:?}");
    assert_eq!((found.least, found.most), Kept::by(&both).ended());
    assert!(!found.as_the_papers_say(), "{found:?}");
    let said = &found.lines()[2];
    assert!(said.ends_with("which is NOT when its papers say the chip starts again"));
    assert!(both.restarted.is_some());
}

/// A pin that reads low once the chip has started again is told so.
#[test]
fn a_pin_that_reads_low_once_the_chip_has_started_again_is_told() {
    let test = "a_pin_that_reads_low_once_the_chip_has_started_again_is_told";
    let (found, _) = tried(test, Both::left_on(Wrong::LowAfter));
    let found = found.unwrap();
    assert_eq!((found.high, found.low), (false, true));
    let said = "in the 3 reports after that no pulse came, and the meter's pin read low";
    assert_eq!(found.lines()[3], said);
}

/// When the pulses ended is worked out so, and the boot ROM's asks are counted so.
#[test]
fn when_the_pulses_ended_is_worked_out_from_the_stretches_and_the_clock() {
    let ms = Duration::from_millis;
    // A thousand stretches of 8 ms had two pulses, and the report had one without.
    assert_eq!(stop::ended(1_000, 1, ms(8_050)), (7_992, 8_051));
    // Thirty without: twenty-nine of them went by after the pulses ended.
    assert_eq!(stop::ended(1_000, 30, ms(8_290)), (7_992, 8_059));
    assert_eq!(stop::ended(0, 100, ms(900)), (0, 109));
    assert_eq!(stop::ended(1, 100, ms(700)), (0, 0));

    assert_eq!(stop::asks(b"CC\x00Cx"), (3, 2));
    assert_eq!(stop::asks(b""), (0, 0));
}

/// What a run found is told in these words.
#[test]
fn what_a_run_found_is_told_in_words() {
    let found = Stopped {
        slowest: 23_800_000,
        fastest: 24_100_000,
        fed: Rate {
            counts: 0,
            times: 479_520,
            least: 50,
            most: 51,
            sum: 24_000_000,
            silent: 0,
        },
        apart: 851,
        least: 7_992,
        most: 8_064,
        high: true,
        low: false,
        asks: 7,
        other: 0,
    };
    assert_eq!(found.by_the_papers(), (7_966, 8_068));
    assert!(found.as_the_papers_say());
    assert_eq!(
        found.lines(),
        [
            "the watchdog's count went down 23800000 to 24100000 a second by this computer's \
             clock; its papers give 24000000",
            "given 96000000 to count and fed once in each of 30 reports of the meter's, 24.0 s \
             in all, its feeds 851 ms apart at the most: 479520 times between two pulses, each \
             50 to 51 us, and no stretch without two",
            "not fed, the pulses ended 7.99 to 8.06 s after the last feed; its count twice over \
             takes 7.97 to 8.07 s at that rate, which is when its papers say the chip starts \
             again",
            "in the 3 reports after that no pulse came, and the meter's pin read high",
            "the board's line gave 7 C and 0 other bytes from the last feed on: its boot ROM \
             asks for a program",
            "what was loaded into the board is gone: it is to be loaded again before anything \
             else is asked of it",
        ]
    );

    // What is just outside what the papers give is not as they say, on either side.
    let early = Stopped {
        least: 7_000,
        most: 7_965,
        ..found.clone()
    };
    let late = Stopped {
        least: 8_069,
        most: 9_000,
        ..found.clone()
    };
    let (touches, touches_too) = (
        Stopped {
            most: 7_966,
            ..early.clone()
        },
        Stopped {
            least: 8_068,
            ..late.clone()
        },
    );
    assert!(!early.as_the_papers_say() && !late.as_the_papers_say());
    assert!(touches.as_the_papers_say() && touches_too.as_the_papers_say());

    let low = Stopped {
        high: false,
        low: true,
        asks: 0,
        other: 3,
        ..found.clone()
    };
    assert_eq!(
        low.lines()[3..5],
        [
            "in the 3 reports after that no pulse came, and the meter's pin read low",
            "the board's line gave 0 C and 3 other bytes from the last feed on, and U-Boot \
             answers no more",
        ]
    );
    let both = Stopped {
        low: true,
        asks: 4,
        other: 3,
        ..found
    };
    assert_eq!(
        both.lines()[3..5],
        [
            "in the 3 reports after that no pulse came, and the meter's pin read high and low",
            "the board's line gave 4 C and 3 other bytes from the last feed on",
        ]
    );
}
