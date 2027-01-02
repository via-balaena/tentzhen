//! The trial of the watchdog that the brain's guard feeds, tried on the pretend board of the
//! pulse measurement with the brain's own parts on it (`crate::watched`, `super::pulses`): U-Boot
//! starts the image, the parts take their turns, the guard starts the watchdog and feeds it
//! through the brain's own driver, and the meter looks at the pin as its program does. It is what
//! the papers say and what the brain's program was read to do, and not the chip or seL4.

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tentzhen_pulse_meter::{Report, hello};

use super::pulses::{BOOTS, Both, BrainIs, TOLD_IN, Wrong, goes, on};
use super::stop::Kept;
use crate::pulses::{Meter, Rate};
use crate::watched::{self, Fell, asks_at_the_end, by_the_papers};
use crate::{Result, uimage};

const IMAGE: &[u8] = b"the watched brain's image, as the build left it";

/// The trial on `both`, and the board after it.
fn tried(test: &str, both: Both) -> (Result<Fell>, Both) {
    tried_keeping(test, both, "watched-meter.raw")
}

/// The same, with what the meter told kept as `log` in the test's folder.
fn tried_keeping(test: &str, both: Both, log: &str) -> (Result<Fell>, Both) {
    let [(board, its_board), (meter, its_meter)] = [(); 2].map(|()| UnixStream::pair().unwrap());
    let (done, clock) = (Arc::new(AtomicBool::new(false)), both.clock.clone());
    let over = done.clone();
    let ends = std::thread::spawn(move || goes(both, its_board, its_meter, &over));
    let mut meter = Meter::given(on(test, meter, log), TOLD_IN);
    let screen = clock.clone();
    let found = watched::run(
        on(test, board, "brain-watched.raw"),
        &mut meter,
        IMAGE,
        &|| clock.looked_at(),
        Box::new(move |_| screen.glanced_at().as_millis() as u64),
        Duration::from_millis(1),
    );
    done.store(true, Ordering::Relaxed);
    (found, ends.join().unwrap())
}

/// A board as `board-pulses` leaves it, with the image in its RAM.
fn board(wrong: Wrong, brain: BrainIs) -> Both {
    Both::left_on(wrong).with_image(uimage::crc32(IMAGE), brain)
}

const UNLOCK: (u64, u32) = (0x1307_0c00, 0x1acc_e551);
const LOCKED: (u64, u32) = (0x1307_0c00, 0xe533_1aae);
/// The watchdog's clocks are switched on and its resets released, by U-Boot.
const READY: [(u64, u32); 3] = [
    (0x1302_01e8, 0x8000_0000),
    (0x1302_01ec, 0x8000_0000),
    (0x1302_0304, 0xff9f_80ff),
];
/// The guard starts the watchdog with 50 ms to count, which is 1,200,000 at 24 MHz, set to start
/// the chip again.
const START: [(u64, u32); 7] = [
    UNLOCK,
    (0x1307_0008, 0),
    (0x1307_0008, 2),
    (0x1307_000c, 1),
    (0x1307_0000, 1_200_000),
    (0x1307_0008, 3),
    LOCKED,
];
/// A feed of the guard's.
const FEED: [(u64, u32); 4] = [UNLOCK, (0x1307_000c, 1), (0x1307_0000, 1_200_000), LOCKED];
/// What is typed at U-Boot: the image is looked at, the timer's clocks and resets, the device
/// tree is moved, the watchdog's clocks are switched on and its resets released, its control is
/// read, and the image is started.
const TYPED: [&str; 17] = [
    "\x03",
    "crc32 0xa0000000 0x2f",
    "md.l 0x130201f0 2",
    "md.l 0x13020304 1",
    "md.l 0x13020314 1",
    "fdt move ${fdtcontroladdr} ${fdt_addr_r} 0x20000",
    "md.l 0x130201e8 1",
    "md.l 0x130201ec 1",
    "md.l 0x13020304 1",
    "mw.l 0x130201e8 0x80000000",
    "md.l 0x130201e8 1",
    "mw.l 0x130201ec 0x80000000",
    "md.l 0x130201ec 1",
    "mw.l 0x13020304 0xff9f80ff",
    "md.l 0x13020314 1",
    "md.l 0x13070008 1",
    "bootm 0xa0000000 - ${fdt_addr_r}",
];

/// The meter's reports from its last name but two to its last but one, and from there to its
/// last: what it told while the image was started, after the one report that was read before,
/// and what it told while the guard was watched.
fn reports(both: &Both) -> (Vec<Report>, Vec<Report>) {
    let name = hello();
    let names: Vec<usize> = (0..both.told.len())
        .filter(|at| both.told[*at].1 == name.as_str())
        .collect();
    let [.., first, second, third] = names[..] else {
        panic!("the meter said its name {} times", names.len())
    };
    let told = |from: usize, to: usize| -> Vec<Report> {
        let lines = both.told[from..to].iter();
        lines.map(|(_, line)| Report::read(line).unwrap()).collect()
    };
    (told(first + 2, second), told(second + 1, third))
}

/// How far `one` is from `other`.
fn apart(one: Duration, other: Duration) -> Duration {
    one.abs_diff(other)
}

/// The pretend's time goes on by one look of its meter's at once, which is 700 ns: a round of
/// its brain's is at the first look from when it is due.
const LOOK: Duration = Duration::from_micros(1);

/// The pretend guard's writes, after U-Boot's three: the watchdog's start, and feeds, each the
/// four words of one, and the time of each feed's last word.
fn feeds(both: &Both) -> Vec<Duration> {
    assert_eq!(both.wrote[..3], READY);
    assert_eq!(both.wrote[3..10], START);
    let (words, times) = (&both.wrote[10..], &both.wrote_at[10..]);
    assert!(words.len().is_multiple_of(4) && words.chunks(4).all(|feed| feed == FEED));
    times.chunks(4).map(|feed| feed[3]).collect()
}

/// With the brain whose guard feeds the watchdog, the pulses go on while the image is started,
/// while someone lies down, and for 24 seconds more; the key that begins a run is sent, and the
/// pulses end a tenth of a second after the guard's last feed, as the pretend has the papers.
///
/// U-Boot is typed what starts an image, and between the device tree's move and the start what
/// gives the watchdog its clocks and takes it out of reset, and none of the watchdog's own
/// words is written by it. The guard's are its start, a feed at once, and a feed 12 ms after
/// the last from then on, none left out. It stops within a round of the key, its last feed is
/// when it stops, and the chip starts again 100 ms after that feed.
///
/// What the tool says of when the pulses ended is what the pretend itself kept, to the number,
/// and when they did end is within it.
#[test]
fn the_guard_feeds_the_watchdog_and_the_pulses_end_once_it_has_stopped() {
    let test = "the_guard_feeds_the_watchdog";
    let (found, both) = tried(test, board(Wrong::Nothing, BrainIs::Right));
    let found = found.unwrap();
    assert_eq!(both.lines, TYPED);

    let fed = feeds(&both);
    assert_eq!(fed[0], fed[1], "it is fed at once");
    let round = Duration::from_millis(12);
    let nanosecond = Duration::from_nanos(1);
    for pair in fed[1..].windows(2) {
        assert!(apart(pair[1] - pair[0], round) <= LOOK, "{pair:?}");
    }
    let began = Duration::from_nanos((both.started.unwrap() + BOOTS) / 1_000);
    assert!(apart(fed[0], began) <= LOOK);

    // The keys are the one that says every tool is clean, and the one that begins a run.
    let keys: Vec<u8> = both.keyed.iter().map(|(_, key)| *key).collect();
    assert_eq!(keys, b"c\r");
    let (keyed, fell) = (both.keyed[1].0, both.fell.unwrap());
    assert!(keyed <= fell && fell - keyed <= round + LOOK);
    assert_eq!(*fed.last().unwrap(), fell);
    let restarted = Duration::from_nanos(both.restarted.unwrap() / 1_000);
    let unfed = Duration::from_nanos(100_000_800);
    assert!(apart(restarted - fell, unfed) <= nanosecond);
    assert_eq!(both.unheard, 0);

    // With the guard feeding, for 24 s by the meter, and for longer by the guard's own feeds.
    let (started, watched) = reports(&both);
    assert_eq!(
        (found.reports, &found.started),
        (started.len(), &Rate::of(0, &started))
    );
    let name = hello();
    // What the meter told is kept, as far as the tool read it: to the last of the three
    // reports with no pulse.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/xtask-tests");
    let kept = std::fs::read_to_string(dir.join(test).join("watched-meter.raw")).unwrap();
    let told: String = both.told.iter().map(|(_, line)| line.as_str()).collect();
    assert!(told.starts_with(&kept));
    let mut whole = kept
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'));
    let last = Report::read(whole.next_back().unwrap()).unwrap();
    assert_eq!((last.times, last.silent), (0, 100));
    assert_eq!(kept.matches(name.as_str()).count(), 4);
    assert!(found.reports >= 4 && found.started.silent == 0);
    assert!(watched.len() >= 30);
    assert_eq!(found.fed, Rate::of(0, &watched[..30]));
    assert!(found.fed.silent == 0 && found.fed.times >= 470_000);
    assert!((49..=51).contains(&found.fed.least) && (49..=51).contains(&found.fed.most));
    assert!(fell - fed[0] >= Duration::from_secs(24));

    let kept = Kept::by(&both);
    assert_eq!((found.least, found.most), kept.ended_since(keyed));
    let truth = restarted - kept.before(keyed);
    let (least, most) = (found.least, found.most);
    let within = Duration::from_millis(least) <= truth && truth <= Duration::from_millis(most);
    assert!(within, "{truth:?} {found:?}");
    assert_eq!(
        found.as_the_papers_say(),
        found.least <= 162 && 90 <= found.most
    );

    assert!(found.high && !found.low);
    assert!(found.asks >= 2);
    let said = found.lines();
    assert_eq!(said.len(), 6);
    assert!(said[2].starts_with(&format!(
        "the guard stopped at a key, and the pulses ended {least} to {most} ms after the key \
         was sent; the watchdog's 50 ms twice over and the key's way in take 90 to 162 ms, which"
    )));
}

/// What went wrong on `both`, and the board after it.
fn wrong(test: &str, both: Both) -> (String, Both) {
    let (found, both) = tried(test, both);
    (found.expect_err("it went right"), both)
}

/// Nothing is typed at the board unless steady pulses come to the meter, and nothing is started
/// unless the image in RAM is the one built and the watchdog is ready and not on. Where
/// U-Boot's words were changed and the watchdog is then found not ready, they are put back.
#[test]
fn nothing_is_started_with_no_pulses_another_image_or_a_watchdog_that_is_on_or_held() {
    let test = |name: &str| format!("nothing_is_started_{name}");
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for (name, wrong_with) in [("dead", Wrong::Dead), ("no_wire", Wrong::NoWire)] {
                let (said, both) = wrong(&test(name), board(wrong_with, BrainIs::Right));
                assert_eq!(
                    said,
                    "no steady pulses come to the meter, and nothing was typed: board-pulses \
                     leaves them on, and is to be run first"
                );
                assert!(both.lines.is_empty() && both.wrote.is_empty());
            }
        });
        scope.spawn(|| {
            let (said, both) = wrong(&test("other"), board(Wrong::Other, BrainIs::Right));
            assert!(said.starts_with("the meter's first line is "), "{said}");
            assert!(both.lines.is_empty() && both.wrote.is_empty());
        });
        scope.spawn(|| {
            let another =
                Both::left_on(Wrong::Nothing).with_image(uimage::crc32(IMAGE) ^ 1, BrainIs::Right);
            let (said, both) = wrong(&test("another_image"), another);
            assert!(said.contains(": nothing was started ("), "{said}");
            assert_eq!(both.lines, TYPED[..2]);
            assert!(both.wrote.is_empty() && both.started.is_none());
        });
        scope.spawn(|| {
            let on_already = board(Wrong::DogRuns(3), BrainIs::Right);
            let words = on_already.words.clone();
            let (said, both) = wrong(&test("on_already"), on_already);
            assert!(
                said.starts_with(
                    "the watchdog is on already: 0x13070008 reads 00000003, and none of its \
                     words was written; what was written is as it was: nothing was started ("
                ),
                "{said}"
            );
            assert!(both.started.is_none() && both.words == words);
            // Its clocks were on and its resets released: the three words were written as they
            // were, and none of the watchdog's own.
            let as_they_were = [
                (0x1302_0304, 0xff9f_80ff),
                (0x1302_01ec, 0x8000_0000),
                (0x1302_01e8, 0x8000_0000),
            ];
            assert_eq!(both.wrote, as_they_were);
        });
        scope.spawn(|| {
            let mut held = board(Wrong::DogHeld, BrainIs::Right);
            // Its clocks' words hold more than their switch, which is off.
            held.words.insert(0x1302_01e8, 0x0000_0018);
            held.words.insert(0x1302_01ec, 0x0000_0003);
            let words = held.words.clone();
            let (said, both) = wrong(&test("held"), held);
            assert!(
                said.starts_with(
                    "the watchdog's resets are not both reported released: 0x13020314 reads "
                ),
                "{said}"
            );
            assert!(
                said.contains("; what was written is as it was: nothing was started ("),
                "{said}"
            );
            assert!(both.started.is_none() && both.words == words);
            // Each clock was switched on with the rest of its word kept, and switched off again.
            assert_eq!(
                both.wrote[..2],
                [(0x1302_01e8, 0x8000_0018), (0x1302_01ec, 0x8000_0003)]
            );
            assert!(both.wrote.iter().all(|(at, _)| *at < 0x1307_0000));
        });
    });
}

/// A run in which the pulses do not go on as long as the guard is to feed the watchdog, or do
/// not end once it has stopped, is no finding: it is refused, and says which.
///
/// - The pulses end while the image is started: the meter's reports of that time are read and
///   not passed over.
/// - A guard that stops by itself, with nothing live, while the image is started or while it
///   is watched: the watchdog starts the chip again, and the pulses end before the key.
/// - A guard that goes on after the key; the brain for use, whose guard holds no watchdog; and
///   a watchdog that starts nothing again: the pulses go on, and these the tool cannot tell
///   apart.
/// - A chip that started again and whose pulses go on: the board's line tells that one.
/// - A guard that stops by itself where the watchdog starts nothing again: early, the menu
///   never gets to where a key begins a run, and that is what is said; later, the pulses go on
///   after the key as with the three above.
/// - Pulses that end and come again.
#[test]
fn a_run_whose_pulses_end_early_or_go_on_or_come_again_is_refused() {
    let test = |name: &str| format!("a_run_is_refused_{name}");
    let went_on = "the pulses went on for 4.0 s after the key: either the guard did not stop, \
                   or the watchdog started nothing again. The brain still runs, with a guard \
                   that may have stopped: the board is to be reset by hand\n";
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let ends = board(Wrong::Ends(2_000_000_000_000), BrainIs::Right);
            let (said, both) = wrong(&test("ends_at_the_start"), ends);
            assert!(
                said.starts_with(
                    "the pulses ended while the image was started, before the guard was \
                     watched: \""
                ),
                "{said}"
            );
            assert_eq!(
                both.keyed.len(),
                1,
                "the key that begins a run was not sent"
            );
        });
        scope.spawn(|| {
            let stops = board(Wrong::Nothing, BrainIs::FallsAt(100));
            let (said, both) = wrong(&test("falls_at_the_start"), stops);
            let early = "the pulses ended while the image was started, and ";
            assert!(said.starts_with(early), "{said}");
            assert!(both.restarted.is_some() && both.keyed.len() <= 1);
        });
        scope.spawn(|| {
            let stops = board(Wrong::Nothing, BrainIs::FallsAt(1_200));
            let (said, both) = wrong(&test("falls_while_watched"), stops);
            assert!(
                said.starts_with(
                    "the pulses ended while the guard was to feed the watchdog, in the meter's \
                     report "
                ),
                "{said}"
            );
            // 100 ms after the turn at which it stopped, with nothing live.
            let (fell, restarted) = (both.fell.unwrap(), both.restarted.unwrap());
            let unfed = Duration::from_nanos(restarted / 1_000) - fell;
            assert!(apart(unfed, Duration::from_nanos(100_000_800)) <= Duration::from_nanos(1));
            assert_eq!(
                both.keyed.len(),
                1,
                "the key that begins a run was not sent"
            );
        });
        for (name, wrong_with, brain) in [
            ("never_falls", Wrong::Nothing, BrainIs::NeverFalls),
            ("unwatched", Wrong::Nothing, BrainIs::Unwatched),
            ("no_bite", Wrong::NoBite, BrainIs::Right),
        ] {
            scope.spawn(move || {
                let (said, both) = wrong(&test(name), board(wrong_with, brain));
                assert!(said.starts_with(went_on), "{said}");
                assert!(both.restarted.is_none() && both.keyed.len() == 2);
                assert_eq!(both.fell.is_some(), brain == BrainIs::Right);
                // The brain for use writes none of the watchdog's words.
                assert_eq!(both.wrote.len() == 3, brain == BrainIs::Unwatched);
            });
        }
        scope.spawn(|| {
            let loses = board(Wrong::LosesAReport, BrainIs::Right);
            let (said, both) = wrong(&test("loses_a_report"), loses);
            assert_eq!(
                said.split(" (").next().unwrap(),
                "the meter's reports while the image was started do not follow one another"
            );
            assert_eq!(
                both.keyed.len(),
                1,
                "the key that begins a run was not sent"
            );
        });
        scope.spawn(|| {
            // A run that began by a key the tool did not send, under a guard that goes on.
            let keyed = board(Wrong::Nothing, BrainIs::KeyedAt(1_200));
            let (said, both) = wrong(&test("keyed_by_another"), keyed);
            assert!(
                said.starts_with("the menu is gone, and no key was sent\n"),
                "{said}"
            );
            assert_eq!(
                both.keyed.len(),
                1,
                "the key that begins a run was not sent"
            );
            assert!(both.restarted.is_none());
        });
        // A guard that stops by itself where the watchdog starts nothing again.
        scope.spawn(|| {
            let dead = board(Wrong::NoBite, BrainIs::FallsAt(100));
            let (said, both) = wrong(&test("dead_guard_at_the_start"), dead);
            // The menu never gets to where a key begins a run, and no pulse is said to have
            // ended.
            assert!(said.starts_with("not within "), "{said}");
            assert!(said.contains(" ms of this computer's clock: the tools are clean\n"));
            assert!(!said.contains("the pulses"), "{said}");
            assert!(both.restarted.is_none() && both.keyed.len() <= 1);
        });
        scope.spawn(|| {
            let dead = board(Wrong::NoBite, BrainIs::FallsAt(1_200));
            let (said, both) = wrong(&test("dead_guard_while_watched"), dead);
            // The key goes to a brain whose guard is gone already, and it reads as the others.
            assert!(said.starts_with(went_on), "{said}");
            assert!(both.restarted.is_none() && both.keyed.len() == 2);
            assert!(both.fell.unwrap() < both.keyed[1].0);
        });
        scope.spawn(|| {
            let pulses_on = board(Wrong::BiteLeavesPulses, BrainIs::Right);
            let (said, both) = wrong(&test("bite_leaves_pulses"), pulses_on);
            assert!(
                said.starts_with(
                    "the pulses went on for 4.0 s after the key, and the board's line ended \
                     with "
                ),
                "{said}"
            );
            assert!(
                said.contains(" C: the chip started again, and its pulses did not end ("),
                "{said}"
            );
            assert!(both.restarted.is_some());
        });
        scope.spawn(|| {
            let (said, both) = wrong(&test("comes_back"), board(Wrong::ComesBack, BrainIs::Right));
            assert!(
                said.starts_with("the pulses ended and came again, within 3 reports ("),
                "{said}"
            );
            assert!(both.restarted.is_some());
        });
    });
}

/// A watchdog that starts the chip again the first time it has counted to nothing ends the
/// pulses half as long after the guard's last feed; and a pin that reads low once the chip has
/// started again is told as low. Both are findings, which the tool gives as the pretend kept
/// them.
#[test]
fn a_watchdog_that_bites_at_once_and_a_pin_that_reads_low_after_are_told_as_they_are() {
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let once = board(Wrong::BitesOnce, BrainIs::Right);
            let (found, both) = tried("a_watchdog_that_bites_at_once", once);
            let found = found.unwrap();
            let (keyed, fell) = (both.keyed[1].0, both.fell.unwrap());
            let restarted = Duration::from_nanos(both.restarted.unwrap() / 1_000);
            let unfed = Duration::from_nanos(50_000_400);
            assert!(apart(restarted - fell, unfed) <= Duration::from_nanos(1));
            let kept = Kept::by(&both);
            assert_eq!((found.least, found.most), kept.ended_since(keyed));
            assert_eq!(
                found.as_the_papers_say(),
                found.least <= 162 && 90 <= found.most
            );
            assert!(found.least <= 50 + 12 + 8, "{found:?}");
        });
        scope.spawn(|| {
            // A brain that takes eight seconds to start: the meter has told more reports by
            // then than it may be passed over at any other time, and they are all read.
            let slow = board(Wrong::Nothing, BrainIs::SlowToStart);
            let (found, both) = tried("a_brain_that_is_slow_to_start", slow);
            let found = found.unwrap();
            let (started, _) = reports(&both);
            assert!(found.reports > 12, "{found:?}");
            assert_eq!(
                (found.reports, &found.started),
                (started.len(), &Rate::of(0, &started))
            );
            assert_eq!(found.started.silent, 0);
        });
        scope.spawn(|| {
            // What the meter told can't be kept: the run, which went right, is not given.
            let right = board(Wrong::Nothing, BrainIs::Right);
            let log = "no-such-folder/watched-meter.raw";
            let (found, both) = tried_keeping("a_recording_that_is_not_kept", right, log);
            let said = found.expect_err("it was given");
            assert!(
                said.contains("no-such-folder/watched-meter.raw: "),
                "{said}"
            );
            assert!(both.restarted.is_some());
        });
        scope.spawn(|| {
            let low = board(Wrong::LowAfter, BrainIs::Right);
            let (found, _) = tried("a_pin_that_reads_low_after", low);
            let found = found.unwrap();
            assert!(!found.high && found.low);
            assert_eq!(
                found.lines()[3],
                "in the 3 reports after that no pulse came, and the meter's pin read low"
            );
        });
    });
}

/// What the papers give is 90 to 162 ms after the key: the watchdog's 50 ms twice over, a tenth
/// either way, and 50 ms more at the most for the key's way in. That is as long as the guard
/// itself gives a panel whose count stands still. Pulses that ended with any of that time
/// within their least and most are said to have ended when the papers say, and no others.
#[test]
fn the_pulses_end_when_the_papers_say_if_90_to_162_ms_is_within_what_was_found() {
    assert_eq!(by_the_papers(), (90, 162));
    assert_eq!(tentzhen_partition_abi::WATCHDOG_MS, 50);
    assert_eq!((watched::UNFED_MS, watched::KEY_IN), (100, 50));
    assert_eq!(tentzhen_menu::guard::PANEL_STILL, 100);
    assert_eq!(
        (watched::FED, watched::UNFED, watched::UNREAD),
        (30, 5, 150)
    );

    let rate = |times, least, most| Rate {
        counts: 0,
        times,
        least,
        most,
        sum: 0,
        silent: 0,
    };
    let fell = |least, most| Fell {
        started: rate(110_000, 50, 52),
        reports: 7,
        fed: rate(475_000, 49, 51),
        least,
        most,
        high: true,
        low: false,
        asks: 2,
    };
    for (least, most, says) in [
        (104, 121, true),
        (0, 90, true),
        (0, 89, false),
        (56, 73, false),
        (162, 400, true),
        (163, 400, false),
        (0, 5_000, true),
    ] {
        assert_eq!(
            fell(least, most).as_the_papers_say(),
            says,
            "{least} {most}"
        );
    }
    let said = fell(56, 73).lines();
    assert_eq!(
        said,
        [
            "while the image was started and someone lay down, 5.6 s by the meter's reports: \
             110000 times between two pulses, each 50 to 52 us, and no stretch without two",
            "for 24.0 s more, with the guard feeding the watchdog and nothing else done: 475000 \
             times between two pulses, each 49 to 51 us, and no stretch without two",
            "the guard stopped at a key, and the pulses ended 56 to 73 ms after the key was \
             sent; the watchdog's 50 ms twice over and the key's way in take 90 to 162 ms, which \
             is NOT when its papers say the chip starts again",
            "in the 3 reports after that no pulse came, and the meter's pin read high",
            "the board's line ended with 2 C: its boot ROM asks for a program",
            "what was loaded into the board is gone: it is to be loaded again before anything \
             else is asked of it",
        ]
    );
    let silent = Fell {
        asks: 0,
        low: true,
        ..fell(104, 121)
    };
    let said = silent.lines();
    assert!(said[2].ends_with(", which is when its papers say the chip starts again"));
    assert!(said[3].ends_with("the meter's pin read high and low"));
    assert_eq!(
        said[4],
        "the board's line ended with 0 C: nothing asks for a program"
    );
    // One C the brain's own screen can end with, which shows one by itself for a warmth.
    let one = Fell {
        asks: 1,
        ..fell(104, 121)
    };
    assert_eq!(
        one.lines()[4],
        "the board's line ended with 1 C, which the brain's own screen can end with: whether the \
         chip's boot ROM asks for a program is not told"
    );
    assert_eq!(watched::ASKS, 2);
    assert_eq!(asks_at_the_end(b"\x1b[7;31H4\x1b[7;33HC").0, 1);
}

/// The `C` that the chip's boot ROM asks for a program with are counted at the end of what the
/// board's line gave, and whatever came before them is counted apart, a `C` in it too.
#[test]
fn the_boot_rom_s_asks_are_the_c_at_the_end_of_what_the_line_gave() {
    assert_eq!(asks_at_the_end(b""), (0, 0));
    assert_eq!(asks_at_the_end(b"CCC"), (3, 0));
    assert_eq!(asks_at_the_end(b"\x1b[3;1HCUPS and C"), (1, 15));
    assert_eq!(asks_at_the_end(b"running: CCC\r\n"), (0, 14));
    assert_eq!(asks_at_the_end(b"C running\r\nCC"), (2, 11));
}
