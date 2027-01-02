//! The trial of the brain's part that sets the chip's pulses, tried on the pretend board of the
//! pulse measurement with the brain's own parts on it (`crate::pulsed`, `super::pulses`): U-Boot
//! starts the image, the parts take their turns, the table part sets the pretend block through
//! the brain's own driver, and the meter looks at the pin as its program does. It is what the
//! papers say and what the brain's program was read to do, and not the chip or seL4.

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tentzhen_pulse_meter::{Report, hello};

use super::pulses::{BOOTS, Both, BrainIs, Sets, TOLD_IN, Tells, Wrong, goes, on_kernel};
use super::stop::Kept;
use crate::pulsed::{self, Counted, Set, began, rate_of, times_at};
use crate::pulses::{Meter, Rate};
use crate::{Kernel, Result, uimage};

const IMAGE: &[u8] = b"the pulsed brain's image, as the build left it";

/// The trial on `both`, and the board after it.
fn tried(test: &str, both: Both) -> (Result<Set>, Both) {
    tried_keeping(test, both, "pulsed-meter.raw")
}

/// The same, with what the meter told kept as `log` in the test's folder.
fn tried_keeping(test: &str, both: Both, log: &str) -> (Result<Set>, Both) {
    let [(board, its_board), (meter, its_meter)] = [(); 2].map(|()| UnixStream::pair().unwrap());
    let (done, clock) = (Arc::new(AtomicBool::new(false)), both.clock.clone());
    // The image is on the kernel that prints, if its table part tells how many pulses went out.
    let kernel = match both.tells {
        Tells::Not => Kernel::Verified,
        _ => Kernel::Debug,
    };
    let over = done.clone();
    let ends = std::thread::spawn(move || goes(both, its_board, its_meter, &over));
    let mut meter = Meter::given(on_kernel(test, meter, log, Kernel::Verified), TOLD_IN);
    let screen = clock.clone();
    let found = pulsed::run(
        on_kernel(test, board, "brain-pulsed.raw", kernel),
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

/// What is typed at U-Boot: the image is looked at, the timer's clocks and resets, the device
/// tree is moved, and the image is started. Nothing is written.
const TYPED: [&str; 7] = [
    "\x03",
    "crc32 0xa0000000 0x2e",
    "md.l 0x130201f0 2",
    "md.l 0x13020304 1",
    "md.l 0x13020314 1",
    "fdt move ${fdtcontroladdr} ${fdt_addr_r} 0x20000",
    "bootm 0xa0000000 - ${fdt_addr_r}",
];

/// The block is made to stand still: its control is written to nothing.
const STILL: (u64, u32) = (0x120d_000c, 0);
/// The pulses are ended whole: the count at which the pin goes high is written to one that the
/// block never comes to.
const NO_MORE: (u64, u32) = (0x120d_0004, u32::MAX);

/// The block is made to stand still with its pin low, whatever it did: its control to nothing,
/// one count with the pin to go low at it and high never, and its control to nothing again.
const LOW: [(u64, u32); 6] = [
    STILL,
    NO_MORE,
    (0x120d_0008, 0),
    (0x120d_0000, 0),
    (0x120d_000c, 0x9),
    STILL,
];

/// A rate as the table part's driver begins it, with the block standing still: the count at
/// which the pin goes high, the count at which it goes low, the count to nothing, and the
/// control to run.
fn rate(counts: u32) -> [(u64, u32); 4] {
    [
        (0x120d_0004, counts / 2),
        (0x120d_0008, counts),
        (0x120d_0000, 0),
        (0x120d_000c, 0x9),
    ]
}

/// Where the meter said its name, among the lines that it told.
fn names(both: &Both) -> Vec<usize> {
    let name = hello();
    (0..both.told.len())
        .filter(|at| both.told[*at].1 == name.as_str())
        .collect()
}

/// The reports among the lines that the meter told from `from` up to `to`.
fn told(both: &Both, from: usize, to: usize) -> Vec<Report> {
    let lines = both.told[from..to].iter();
    lines.map(|(_, line)| Report::read(line).unwrap()).collect()
}

/// Which rate a report is wholly at, by what each rate's pulses take on a chip whose clock is
/// within a tenth of 50 MHz: about 1000, 200, 50 and 20 microseconds.
fn wholly_at(report: &Report) -> Option<usize> {
    let within = [(900, 1_100), (180, 220), (45, 56), (18, 22)];
    let at = within
        .iter()
        .position(|(least, most)| *least <= report.least && report.most <= *most);
    at.filter(|_| report.silent == 0 && report.times > 0)
}

/// How far `one` is from `other`.
fn apart(one: Duration, other: Duration) -> Duration {
    one.abs_diff(other)
}

/// The pretend's time goes on by one look of its meter's at once, which is 700 ns: a round of
/// its brain's is at the first look from when it is due.
const LOOK: Duration = Duration::from_micros(1);

/// What was written in a run that went right, all of it by the table part: the block made to
/// stand still with its pin low; each rate once, with the pulses of the rate before it ended
/// whole and the block made to stand still first; and the last rate's pulses ended whole, and
/// the block made to stand still.
fn written() -> Vec<(u64, u32)> {
    let mut wrote = LOW.to_vec();
    for (at, counts) in [50_000, 10_000, 2_500, 1_000].into_iter().enumerate() {
        if at > 0 {
            wrote.extend([NO_MORE, STILL]);
        }
        wrote.extend(rate(counts));
    }
    wrote.extend([NO_MORE, STILL]);
    wrote
}

/// What the tool found in a run that went right is what the pretend itself kept, to the
/// number: what the meter told before the image was started, while it was, and before the key;
/// when the pulses began and ended, within which is when they did; what the meter told in the
/// reports that were wholly at each rate; and how many reports there were from one rate to the
/// next, and at no one rate. Gives which of the run's reports was the first with a pulse.
fn is_as_the_pretend_kept_it(found: &Set, both: &Both) -> usize {
    assert_eq!(both.wrote, written());
    let at = &both.wrote_at;
    // The keys are the one that says every tool is clean, the one that begins a run, and the
    // one that stops it.
    let keys: Vec<u8> = both.keyed.iter().map(|(_, key)| *key).collect();
    assert_eq!(keys, b"c\r ");
    let (begins, stops) = (both.keyed[1].0, both.keyed[2].0);
    // The first rate's last write, which begins it, and the write that ends the last rate's.
    let (set, still) = (at[9], at[28]);

    // The meter said its name when it was opened, and each time it was had to begin again:
    // before its first report, once the reports it told unread were read, at the key that
    // begins a run, and at the key that stops it.
    let names = names(both);
    assert_eq!(names.len(), 5, "{names:?}");
    let left_on = told(both, names[1] + 1, names[1] + 2);
    assert_eq!(found.left_on, Rate::of(2_500, &left_on));
    assert!(found.left_on.silent == 0 && (49..=51).contains(&found.left_on.least));
    assert!((49..=51).contains(&found.left_on.most));

    // While the image was started: reports with pulses in every stretch, if that took so
    // long, one in which they ended, and then none.
    let unread = told(both, names[1] + 2, names[2]);
    let went_on = unread
        .iter()
        .take_while(|r| wholly_at(r) == Some(2))
        .count();
    assert_eq!((found.unread, found.went_on), (unread.len(), went_on));
    assert_eq!(found.before, Rate::of(2_500, &unread[..went_on]));
    assert!(unread.len() >= went_on + 3, "{found:?}");
    let ended = &unread[went_on];
    assert!(ended.times > 0 && ended.silent > 0, "{ended:?}");
    let none = |r: &Report| r.times == 0 && r.silent == 100;
    assert!(unread[went_on + 1..].iter().all(none));
    let still_reports = told(both, names[2] + 1, names[2] + 4);
    assert!(still_reports.iter().all(none));
    assert_eq!(
        found.still,
        (
            still_reports.iter().any(|r| r.high),
            still_reports.iter().any(|r| !r.high)
        )
    );

    // When the pulses began: what the pretend kept gives the same two numbers, and the moment
    // at which the first rate was written is within them.
    let kept = Kept::by(both);
    let run = told(both, names[3] + 1, names[4]);
    let first = run.iter().position(|r| r.times > 0).unwrap();
    assert!(run[..first].iter().all(none));
    let got = both.told[names[3] + 1 + first].0;
    let took = kept.after(got) - kept.before(begins);
    let silent = u64::from(run[first].silent);
    let least = ((first as u64 * 100 + silent) * 8).saturating_sub(2);
    let most = (took.as_millis() as u64 + 1).saturating_sub((99 - silent) * 8);
    assert_eq!(found.began, (least, most));
    let truth = set - kept.before(begins);
    let within = Duration::from_millis(least) <= truth + Duration::from_millis(2)
        && truth <= Duration::from_millis(most);
    assert!(within, "{truth:?} {found:?}");

    // Each rate: what the meter told in the reports that were wholly at it, of which the tool
    // takes all of the first three rates' and three of the last's. The report in which the
    // pulses began is none of them, whatever it holds.
    let wholly = |rate: usize| -> Vec<usize> {
        let after = (first + 1..run.len()).filter(|at| wholly_at(&run[*at]) == Some(rate));
        after.take(if rate == 3 { 3 } else { usize::MAX }).collect()
    };
    let firsts = [first, wholly(1)[0], wholly(2)[0], wholly(3)[0]];
    for (rate, counts) in [50_000, 10_000, 2_500, 1_000].into_iter().enumerate() {
        let reports: Vec<Report> = wholly(rate).iter().map(|at| run[*at]).collect();
        assert!(reports.len() >= 3, "{rate} {reports:?}");
        assert_eq!(found.rates[rate], Rate::of(counts, &reports), "{rate}");
        assert_eq!(found.rates[rate].silent, 0);
    }
    // A pulse takes one count more than the number written, at 20 ns a count.
    let each = found.rates.map(|rate| rate.each());
    for (each, ns) in each
        .iter()
        .zip([1_000_020.0, 200_020.0, 50_020.0, 20_020.0])
    {
        assert!((each * 1e3 / ns - 1.0).abs() < 2e-3, "{each} {ns}");
    }
    // From one rate's first report to the next's, and the reports that were at no one rate:
    // all that the tool read but the first and those wholly at a rate.
    let held = [1, 2, 3].map(|rate| firsts[rate] - firsts[rate - 1]);
    assert_eq!(found.held, held);
    assert!(held.iter().all(|held| (4..=7).contains(held)), "{held:?}");
    let last = wholly(3)[2];
    let at_a_rate: usize = (0..4).map(|rate| wholly(rate).len()).sum();
    assert_eq!(found.between, last - first - at_a_rate);
    assert!((1..=3).contains(&found.between), "{found:?}");
    // The stretches without two pulses are all in the reports that were at no one rate. The
    // 12 ms from one rate's pulses to the next's are in three stretches of 8 ms at the most,
    // and may be in two that each have two pulses besides.
    let at_none = (first + 1..last).filter(|at| wholly_at(&run[*at]).is_none());
    let gaps: u32 = at_none.map(|at| run[at].silent).sum();
    assert_eq!(found.gaps, gaps);
    assert!(gaps <= 9, "{found:?}");
    let silent: u32 = run[first + 1..=last].iter().map(|r| r.silent).sum();
    assert_eq!(silent, gaps);

    // When they ended.
    assert_eq!(found.ended, kept.ended_since(stops));
    let truth = still - kept.before(stops);
    let (least, most) = found.ended;
    let within = Duration::from_millis(least) <= truth && truth <= Duration::from_millis(most);
    assert!(within, "{truth:?} {found:?}");
    let after = told(both, names[4] + 2, names[4] + 5);
    assert!(after.iter().all(none));
    assert_eq!(
        found.after,
        (after.iter().any(|r| r.high), after.iter().any(|r| !r.high))
    );
    first
}

/// With the brain whose table part sets the pulses: the pulses that were left on end when the
/// parts take their first turns, and none comes until the key that begins a run; then they go
/// through the four rates, each for four seconds, and end at the key that stops the run.
///
/// U-Boot is typed what starts an image and no more, and writes nothing. The table part's
/// writes are the block made to stand still with its pin low at its first turn; each rate begun
/// once, the first within two rounds of the key; the pulses of each ended whole four seconds
/// after those of the one before, to a round, and the next rate begun a round later, once the
/// block was made to stand still; and the last rate's pulses ended whole within two rounds of
/// the key that stops the run, with the block made to stand still a round later. No rate is
/// begun twice.
///
/// What the tool says of when the pulses began and ended is what the pretend itself kept, to
/// the number, and when they did is within it. What it says of each rate is what the meter told
/// in the reports that were wholly at that rate.
#[test]
fn a_part_of_the_brain_sets_the_pulses_rate_and_they_end_when_the_run_does() {
    let test = "a_part_of_the_brain_sets_the_pulses";
    let (found, both) = tried(test, board(Wrong::Nothing, BrainIs::Pulsed(Sets::Right)));
    let found = found.unwrap();
    assert_eq!(both.lines, TYPED);
    let first = is_as_the_pretend_kept_it(&found, &both);
    // The pulses began in the meter's first report after the key, within its first stretches.
    assert!(first == 0 && found.began.1 <= 2 * 12 + 8 * 2, "{found:?}");

    let at = &both.wrote_at;
    let round = Duration::from_millis(12);
    let first_turn = Duration::from_nanos((both.started.unwrap() + BOOTS) / 1_000);
    assert!(apart(at[0], first_turn) <= LOOK);
    let (begins, stops) = (both.keyed[1].0, both.keyed[2].0);
    // What the part does in one turn takes microseconds.
    let turn = 5 * LOOK;
    assert!(at[5] - at[0] <= turn && at[9] - at[6] <= turn);
    let (set, still) = (at[9], at[28]);
    assert!(
        begins <= set && set - begins <= 2 * round + turn,
        "{begins:?} {set:?}"
    );
    assert!(
        stops <= still && still - stops <= 2 * round + turn,
        "{stops:?} {still:?}"
    );
    // The table part takes a turn each 12 ms: the first turn that is 4 s into the run is
    // 4.008 s in, the first that is 8 s in 8.004, and the first that is 12 s in 12. At that
    // turn the pulses are ended whole, and at the next the block is made to stand still and
    // the next rate is begun.
    for (rate, ms) in [(1, 4_008), (2, 8_004), (3, 12_000)] {
        let ends = 10 + 6 * (rate - 1);
        let after = at[ends] - set;
        assert!(
            apart(after, Duration::from_millis(ms)) <= turn,
            "{rate} {after:?}"
        );
        let next = at[ends + 1] - at[ends];
        assert!(apart(next, round) <= turn, "{rate} {next:?}");
        assert!(at[ends + 5] - at[ends + 1] <= turn, "{rate}");
    }
    // And the block is made to stand still a turn after the last rate's pulses are ended.
    assert!(apart(at[29] - still, round) <= turn);

    // What the meter told is kept, as far as the tool read it.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/xtask-tests");
    let recording = std::fs::read_to_string(dir.join(test).join("pulsed-meter.raw")).unwrap();
    let all: String = both.told.iter().map(|(_, line)| line.as_str()).collect();
    assert!(all.starts_with(&recording));
    assert_eq!(recording.matches(hello().as_str()).count(), 5);
    // On the kernel that does not print, nothing is told of how many pulses went out.
    assert_eq!(found.counted, None);
    assert_eq!(found.lines().len(), 12);
}

/// A board as `board-pulses` leaves it, with the image on the kernel that prints in its RAM,
/// whose table part tells so of how many pulses went out.
fn counting(tells: Tells) -> Both {
    let mut both = board(Wrong::Nothing, BrainIs::Pulsed(Sets::Right));
    both.tells = tells;
    both
}

/// How many pulses went out in the run, by the pretend's own record: how many rises its
/// meter's looks had found when the first rate was begun, with the pin low, and how many when
/// the block was last made to stand still, a turn after the last pulse.
fn went_out(both: &Both) -> u64 {
    both.rose_at[29] - both.rose_at[9]
}

/// On the kernel that prints, the table part tells among the screen's bytes how many pulses
/// went out, and the run goes as it does on the other kernel: the screen is read with those
/// bytes taken out of it.
///
/// What the part tells is one number, and is the number that the meter counted, which is the
/// pretend's own. It is what the rates give, too: each rate was held from the write that began
/// it to the one that ended its pulses whole, a pulse takes one count more than the number
/// written, at 20 ns a count, and a rate that is ended has as many rises as it had whole
/// pulses, or one more.
#[test]
fn the_brain_tells_how_many_pulses_went_out_and_the_meter_counted_as_many() {
    let test = "the_brain_tells_how_many_pulses_went_out";
    let (found, both) = tried(test, counting(Tells::Right));
    let found = found.unwrap();
    assert_eq!(both.lines, TYPED);
    is_as_the_pretend_kept_it(&found, &both);
    let sent = went_out(&both);
    let brain = tentzhen_jh7110_pulses::Sent {
        least: sent,
        most: sent,
    };
    assert_eq!(found.counted, Some(Counted { meter: sent, brain }));

    let at = &both.wrote_at;
    let mut whole = 0;
    for (rate, counts) in [50_000, 10_000, 2_500, 1_000].into_iter().enumerate() {
        let (begun, ended) = (at[9 + 6 * rate], at[10 + 6 * rate]);
        whole += (ended - begun).as_nanos() / (20 * (counts + 1));
    }
    assert!(
        (whole..=whole + 4).contains(&u128::from(sent)),
        "{whole} {sent}"
    );
    // About 4,000 at the first rate, 20,000 at the second and 80,000 at the third, and the
    // last rate's until the key.
    assert!(sent > 104_000, "{sent}");

    let lines = found.lines();
    assert_eq!(lines.len(), 13);
    assert_eq!(
        lines[11],
        format!(
            "of how many pulses went out in the run the table's part told that {sent} pulses \
             went out, by the block's own count, and the meter's pin rose {sent} times, by its \
             chip's own count: the same"
        )
    );
}

/// A table part that tells another number than the meter counted, or none, is said so, and
/// the run is refused. One that tells a least and a most with the meter's count within them is
/// said so, and is not.
///
/// - Nothing told, or a number that is not nothing, before any pulse went out: no key is
///   sent. Nor is one after a byte that is no part of a count.
/// - One more or one fewer than went out, that it does not know, or nothing, once the pulses
///   have ended: what it told is said beside what the meter counted.
/// - Two under and two over: the run is found as it went, with both numbers.
#[test]
fn a_count_that_is_not_the_meter_s_is_said_and_one_that_holds_it_is_told_as_it_is() {
    let test = |name: &str| format!("a_count_that_is_not_the_meter_s_{name}");
    let no_key = |name: &str, tells: Tells, told: &str| {
        let (said, both) = wrong(&test(name), counting(tells));
        let begins = format!(
            "the table's part was to tell that no pulse went out since it had the block stand \
             still, and {told}; no key was sent\n"
        );
        assert!(said.starts_with(&begins), "{name}: {said}");
        assert!(said.contains(LEFT_RUNNING), "{name}: {said}");
        // The key that says every tool is clean is the one key that was sent.
        assert_eq!(both.keyed.len(), 1, "{name}");
    };
    let differs = |name: &str, tells: Tells, told: &dyn Fn(u64) -> String| {
        let (said, both) = wrong(&test(name), counting(tells));
        let sent = went_out(&both);
        let begins = format!(
            "of how many pulses went out in the run the table's part {} once they had ended, \
             and the meter's pin rose {sent} times, by its chip's own count\n",
            told(sent)
        );
        assert!(said.starts_with(&begins), "{name}: {said}");
        assert!(said.contains(LEFT_RUNNING), "{name}: {said}");
        assert_eq!(both.keyed.len(), 3, "{name}");
    };
    std::thread::scope(|scope| {
        scope.spawn(|| no_key("nothing", Tells::Nothing, "told nothing"));
        scope.spawn(|| {
            no_key(
                "one_from_the_first",
                Tells::MoreFromTheFirst(1),
                "told that 1 pulses went out",
            )
        });
        scope.spawn(|| {
            differs("one_more", Tells::More(1), &|sent| {
                format!("told that {} pulses went out", sent + 1)
            })
        });
        scope.spawn(|| {
            differs("one_fewer", Tells::Fewer(1), &|sent| {
                format!("told that {} pulses went out", sent - 1)
            })
        });
        scope.spawn(|| {
            differs("not_known", Tells::NotKnown, &|_| {
                "told that it does not know how many pulses went out".into()
            })
        });
        scope.spawn(|| differs("silent", Tells::Silent, &|_| "told nothing".into()));
        scope.spawn(|| {
            // A byte with its highest bit set that is no part of a count: the run is ended
            // where the tool reads it, before any key.
            let (said, both) = wrong(&test("stray"), counting(Tells::Stray));
            let begins = "among the screen's bytes came 0x93, which is not as the table's part \
                          tells how many pulses went out\n";
            assert!(said.starts_with(begins), "{said}");
            assert!(said.contains(LEFT_RUNNING), "{said}");
            assert!(both.keyed.is_empty());
        });
        scope.spawn(|| {
            let (found, both) = tried(&test("between"), counting(Tells::Between(2)));
            let found = found.unwrap();
            is_as_the_pretend_kept_it(&found, &both);
            let sent = went_out(&both);
            let brain = tentzhen_jh7110_pulses::Sent {
                least: sent - 2,
                most: sent + 2,
            };
            assert_eq!(found.counted, Some(Counted { meter: sent, brain }));
            assert_eq!(
                found.lines()[11],
                format!(
                    "of how many pulses went out in the run the table's part told that {} to \
                     {} pulses went out, by the block's own count, and the meter's pin rose \
                     {sent} times, by its chip's own count, which is within that: the part was \
                     held up as it ended a rate",
                    sent - 2,
                    sent + 2
                )
            );
        });
    });
}

/// A brain that is slow to start, and a part that is late to set the first rate, are told as
/// they are, and are no reason to refuse a run.
///
/// - With eight seconds from U-Boot's last line to the parts' first turns, the pulses that
///   were left on go on for that long: the meter's reports of that time are all read, and the
///   tool tells how many had pulses in every stretch, and what those found.
/// - With the first rate set a second after the run began, the meter's first report after the
///   key has no pulse at all, and the tool says that the pulses began a second after the key.
#[test]
fn a_brain_that_is_slow_to_start_and_a_first_rate_that_comes_late_are_told_as_they_are() {
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let slow = board(Wrong::Nothing, BrainIs::Pulsed(Sets::SlowToStart));
            let (found, both) = tried("a_pulsed_brain_that_is_slow_to_start", slow);
            let found = found.unwrap();
            is_as_the_pretend_kept_it(&found, &both);
            assert!(found.went_on >= 9 && found.unread > 12, "{found:?}");
            assert!(found.before.times >= 9 * 15_000 && found.before.silent == 0);
            assert!(found.lines()[1].starts_with(&format!(
                "while the image was started and someone lay down the meter told {} reports: \
                 the first {} had pulses in every stretch ({} times between two pulses, each ",
                found.unread, found.went_on, found.before.times
            )));
        });
        scope.spawn(|| {
            let late = board(Wrong::Nothing, BrainIs::Pulsed(Sets::Late(1_000)));
            let (found, both) = tried("a_first_rate_that_comes_late", late);
            let found = found.unwrap();
            let first = is_as_the_pretend_kept_it(&found, &both);
            assert_eq!(first, 1);
            let (least, most) = found.began;
            assert!(990 <= least && most <= 1_000 + 3 * 12 + 2 * 8, "{found:?}");
        });
    });
}

/// What went wrong on `both`, and the board after it.
fn wrong(test: &str, both: Both) -> (String, Both) {
    let (found, both) = tried(test, both);
    (found.expect_err("it went right"), both)
}

/// What is said last of anything that went wrong once the image was started.
const LEFT_RUNNING: &str = "\nthe brain still runs, and its pulses may be on: the board is to be \
                            reset before the meter loses its power (";

/// Nothing is typed at the board unless steady pulses come to the meter as `board-pulses`
/// leaves them, and nothing is started unless the image in RAM is the one built.
#[test]
fn nothing_is_started_with_no_pulses_pulses_at_another_rate_or_another_image() {
    let test = |name: &str| format!("nothing_is_set_{name}");
    let right = BrainIs::Pulsed(Sets::Right);
    let no_pulses = "no steady pulses come to the meter as board-pulses leaves them, and nothing \
                     was typed: ";
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for (name, wrong_with) in [("dead", Wrong::Dead), ("no_wire", Wrong::NoWire)] {
                let (said, both) = wrong(&test(name), board(wrong_with, right));
                assert_eq!(
                    said,
                    format!(
                        "{no_pulses}0 times, each 0 to 0 us, and 100 stretches without two. It \
                         is to be run first"
                    )
                );
                assert!(both.lines.is_empty() && both.wrote.is_empty());
            }
        });
        scope.spawn(|| {
            // Left on at another of the four rates, as a run of this tool that went wrong may
            // leave them.
            let another = Both::left_at(Wrong::Nothing, 10_000);
            let another = another.with_image(uimage::crc32(IMAGE), right);
            let (said, both) = wrong(&test("another_rate"), another);
            assert!(said.starts_with(no_pulses), "{said}");
            assert!(said.contains(" times, each 199 to 201 us, and 0 stretches without two. "));
            assert!(both.lines.is_empty() && both.wrote.is_empty());
        });
        scope.spawn(|| {
            let (said, both) = wrong(&test("other"), board(Wrong::Other, right));
            assert!(said.starts_with("the meter's first line is "), "{said}");
            assert!(both.lines.is_empty() && both.wrote.is_empty());
        });
        scope.spawn(|| {
            let another = Both::left_on(Wrong::Nothing).with_image(uimage::crc32(IMAGE) ^ 1, right);
            let (said, both) = wrong(&test("another_image"), another);
            assert!(said.contains(": nothing was started ("), "{said}");
            assert!(!said.contains("the brain still runs"), "{said}");
            assert_eq!(both.lines, TYPED[..2]);
            assert!(both.wrote.is_empty() && both.started.is_none());
        });
    });
}

/// A run in which the pulses do not end when the image is started, or come before the key that
/// begins a run, is no finding: it is refused, and says which, and the key is not sent.
///
/// - The brain for use, whose table part holds no block, and a part that does not have the
///   block stand still first: the pulses that were left on go on. So do pulses that something
///   else puts on the meter's pin.
/// - A part that sets a rate with no run on: while someone lies down, and after.
/// - A report of the meter's that is lost on its way.
/// - A run that began by a key the tool did not send, with no pulse.
#[test]
fn a_run_whose_pulses_do_not_end_at_the_start_or_come_before_the_key_is_refused() {
    let test = |name: &str| format!("a_start_is_refused_{name}");
    let not_sent = |both: &Both| {
        let keys: Vec<u8> = both.keyed.iter().map(|(_, key)| *key).collect();
        assert_eq!(keys, b"c", "the key that begins a run was not sent");
    };
    std::thread::scope(|scope| {
        for (name, wrong_with, brain) in [
            ("the_brain_for_use", Wrong::Nothing, BrainIs::Unwatched),
            (
                "not_still_first",
                Wrong::Nothing,
                BrainIs::Pulsed(Sets::NotStillFirst),
            ),
            // Something else drives the meter's pin, with pulses as far apart as the chip's.
            ("busy", Wrong::Busy, BrainIs::Pulsed(Sets::Right)),
        ] {
            scope.spawn(move || {
                let (said, both) = wrong(&test(name), board(wrong_with, brain));
                assert!(
                    said.starts_with(
                        "the pulses went on while the image was started and someone lay down, \
                         in all "
                    ),
                    "{said}"
                );
                assert!(
                    said.contains(
                        " reports that the meter told: the table's part did not have the block \
                         stand still\n"
                    ),
                    "{said}"
                );
                assert!(said.contains(LEFT_RUNNING), "{said}");
                // The part whose block's pulses are not the ones on the pin wrote its one word.
                assert_eq!(both.wrote.len(), 6 * usize::from(wrong_with == Wrong::Busy));
                not_sent(&both);
            });
        }
        scope.spawn(|| {
            let early = board(Wrong::Nothing, BrainIs::Pulsed(Sets::EarlyAt(1_500)));
            let (said, both) = wrong(&test("early"), early);
            assert!(
                said.starts_with(
                    "pulses came once the table's part had the block stand still, before any \
                     key: \""
                ),
                "{said}"
            );
            assert!(said.contains(LEFT_RUNNING), "{said}");
            not_sent(&both);
        });
        scope.spawn(|| {
            let later = board(Wrong::Nothing, BrainIs::Pulsed(Sets::AfterClean(1_000)));
            let (said, both) = wrong(&test("after_clean"), later);
            assert!(
                said.starts_with("pulses came with no run on, in the meter's report "),
                "{said}"
            );
            assert!(said.contains(LEFT_RUNNING), "{said}");
            not_sent(&both);
        });
        scope.spawn(|| {
            let loses = board(Wrong::LosesAReport, BrainIs::Pulsed(Sets::Right));
            let (said, both) = wrong(&test("loses_a_report"), loses);
            assert_eq!(
                said.split('\n').next().unwrap(),
                "the meter's reports while the image was started do not follow one another"
            );
            not_sent(&both);
        });
        scope.spawn(|| {
            let keyed = board(Wrong::Nothing, BrainIs::Pulsed(Sets::Keyed(1_000)));
            let (said, both) = wrong(&test("keyed_by_another"), keyed);
            assert!(
                said.starts_with("the menu is gone, and no key was sent\n"),
                "{said}"
            );
            assert!(said.contains(LEFT_RUNNING), "{said}");
            not_sent(&both);
        });
    });
}

/// A run whose pulses do not begin at the key, are not at the four rates in their order, are
/// not held as long as they are to be, end with the run on, stand still and go on at the rate
/// they were at, or go on or come again once the run is over, is refused, and says which. So is
/// one whose run was over by itself.
#[test]
fn a_run_whose_pulses_are_not_the_four_rates_from_one_key_to_the_other_is_refused() {
    let test = |name: &str| format!("a_run_is_not_set_{name}");
    let pulsed = |sets: Sets| board(Wrong::Nothing, BrainIs::Pulsed(sets));
    let begins_with = |name: &str, sets: Sets, begins: &str| {
        let (said, both) = wrong(&test(name), pulsed(sets));
        assert!(said.starts_with(begins), "{name}: {begins:?}\n{said}");
        assert!(said.contains(LEFT_RUNNING), "{name}: {said}");
        both
    };
    let not_in_order = "the pulses are not at the rates in their order: after 50000 counts, \"";
    let by_itself = "the run was over by itself";
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let both = begins_with(
                "nothing",
                Sets::Nothing,
                "no pulse came in 2.4 s after the key that begins a run: the table's part set \
                 no rate\n",
            );
            assert_eq!(both.wrote, LOW);
        });
        scope.spawn(|| {
            begins_with(
                "one_rate",
                Sets::OneRate,
                "the pulses did not go through the 4 rates in 40 reports: they were at 50000 \
                 counts last\n",
            );
        });
        scope.spawn(|| {
            begins_with("swapped", Sets::Swapped, not_in_order);
        });
        scope.spawn(|| {
            // Written again each 12 ms, as the chip maker's driver writes one: every report
            // has a time of more than a pulse's in it.
            let both = begins_with("rewrites", Sets::Rewrites, not_in_order);
            assert!(both.wrote.len() > 100);
        });
        scope.spawn(|| {
            begins_with("held_for_2_s", Sets::Holds(2_000), not_in_order);
        });
        scope.spawn(|| {
            let (said, _) = wrong(&test("held_for_8_s"), pulsed(Sets::Holds(8_000)));
            let held = said.strip_prefix("50000 counts were held for ");
            let held = held
                .and_then(|rest| rest.split_once(" reports, and were to be for 7 at the most\n"));
            let reports: usize = held.expect(&said).0.parse().unwrap();
            assert!((10..=11).contains(&reports), "{said}");
        });
        scope.spawn(|| {
            begins_with(
                "ends_at_6_s",
                Sets::EndsAt(6_000),
                "the pulses ended with the run on, at 10000 counts: \"",
            );
        });
        // Two turns with none, 24 ms, which holds two or three of the meter's stretches whole
        // wherever it falls, and then the same rate again: in the second rate, and in the last,
        // each two seconds in, when a report has been wholly at it. If a fourth stretch was
        // left with one pulse, the pulses are said to have ended.
        for (name, ms, counts) in [
            ("pauses_at_6_s", 6_000, 10_000),
            ("pauses_at_14_s", 14_000, 1_000),
        ] {
            scope.spawn(move || {
                let (said, _) = wrong(&test(name), pulsed(Sets::Pauses(ms)));
                let stood = format!(
                    "the pulses stood still and went on at {counts} counts, which is no change \
                     of rate: \""
                );
                let ended = format!("the pulses ended with the run on, at {counts} counts: \"");
                assert!(
                    said.starts_with(&stood) || said.starts_with(&ended),
                    "{name}: {said}"
                );
                assert!(said.contains(LEFT_RUNNING), "{name}: {said}");
            });
        }
        scope.spawn(|| {
            let stopped = Sets::Stopped {
                at: 6_000,
                goes_on: false,
            };
            let both = begins_with(
                "stopped_at_6_s",
                stopped,
                &format!(
                    "{by_itself} at 10000 counts, before its pulses had gone through the rates\n"
                ),
            );
            assert_eq!(both.keyed.len(), 2, "the key that stops a run was not sent");
        });
        scope.spawn(|| {
            let stopped = Sets::Stopped {
                at: 13_000,
                goes_on: true,
            };
            let both = begins_with(
                "stopped_at_13_s",
                stopped,
                &format!("{by_itself}, before the key that stops it\n"),
            );
            assert_eq!(both.keyed.len(), 2, "the key that stops a run was not sent");
        });
        scope.spawn(|| {
            begins_with(
                "goes_on",
                Sets::GoesOn,
                "the pulses went on for 2.4 s after the key that stops a run: the table's part \
                 did not have the block stand still\n",
            );
        });
        scope.spawn(|| {
            begins_with(
                "again",
                Sets::Again(1_200),
                "the pulses ended and came again, within 3 reports\n",
            );
        });
        scope.spawn(|| {
            // What the meter told can't be kept: the run, which went right, is not given.
            let right = pulsed(Sets::Right);
            let log = "no-such-folder/pulsed-meter.raw";
            let (found, both) = tried_keeping("a_pulsed_recording_that_is_not_kept", right, log);
            let said = found.expect_err("it was given");
            assert!(said.contains("no-such-folder/pulsed-meter.raw: "), "{said}");
            assert_eq!(both.keyed.len(), 3);
        });
    });
}

/// What a time between two pulses may be found to be at each rate is by what was found at the
/// rate the pulses were left at, a microsecond more either way for what the meter cannot tell,
/// times one count more than the number written over 2501, and a microsecond more either way
/// again. What was found on the board at each rate is within that (record
/// `2027-01-02-vf2-pico2w-pulses`), and no time is within two rates' at once. A report is
/// wholly at a rate if it has no stretch without two pulses and its least and most are both
/// that rate's.
#[test]
fn a_report_is_at_a_rate_if_all_its_times_are_what_that_rate_gives() {
    assert_eq!(tentzhen_menu::stands::RATES, [50_000, 10_000, 2_500, 1_000]);
    assert_eq!(tentzhen_menu::stands::HOLDS, 4_000);
    assert_eq!(crate::pulses::STAYS, 2_500);
    assert_eq!(pulsed::LEFT, (45, 56));
    let counts = [50_000, 10_000, 2_500, 1_000];
    assert_eq!(
        counts.map(|counts| times_at((50, 51), counts)),
        [(978, 1_041), (194, 209), (48, 53), (18, 22)]
    );
    // What the board gave at each, by the record.
    let on_the_board = [(1_010, 1_011), (201, 203), (50, 51), (20, 21)];
    for (counts, (least, most)) in counts.into_iter().zip(on_the_board) {
        let (from, to) = times_at((50, 51), counts);
        assert!(from <= least && most <= to, "{counts}");
    }
    // The widest that pulses may be left at, and the narrowest: no two rates' times meet.
    for left in [(45, 56), (45, 45), (56, 56), (50, 50)] {
        let times = counts.map(|counts| times_at(left, counts));
        for pair in times.windows(2) {
            assert!(pair[1].1 < pair[0].0, "{left:?} {times:?}");
        }
    }
    assert_eq!(times_at((50, 50), 2_500), (48, 52));
    assert_eq!(times_at((1, 1), 1_000), (0, 2));

    let report = |least, most, silent, times| Report {
        times,
        least,
        most,
        silent,
        ..Report::default()
    };
    let left = (50, 51);
    for (least, most, silent, times, at) in [
        (1_010, 1_011, 0, 700, Some(0)),
        (978, 1_041, 0, 700, Some(0)),
        (977, 1_041, 0, 700, None),
        (978, 1_042, 0, 700, None),
        (201, 203, 0, 3_900, Some(1)),
        (50, 51, 0, 15_800, Some(2)),
        (20, 21, 0, 39_000, Some(3)),
        // Two rates in one report, and a rate written again while it ran.
        (201, 1_011, 0, 2_000, None),
        (50, 101, 0, 15_000, None),
        // A stretch without two pulses, and no pulse at all.
        (50, 51, 1, 15_600, None),
        (0, 0, 0, 0, None),
        (0, 0, 100, 0, None),
    ] {
        let found = rate_of(&report(least, most, silent, times), left);
        assert_eq!(found, at, "{least} {most} {silent} {times}");
    }
}

/// When the pulses began is between two numbers. The least: the stretches that went by with
/// no two pulses, 8 ms each, less the 2 ms that a pulse of the first rate takes, since one
/// pulse may have come at the very end of the last of them. The most: how long the report with
/// the first pulses took to come, less the stretches of it that went by once two pulses had
/// come.
#[test]
fn the_pulses_began_between_the_last_stretch_without_two_and_the_first_with_two() {
    let ms = Duration::from_millis;
    // The first stretch had two pulses already: at the most 800 ms less 99 stretches.
    assert_eq!(began(0, 0, ms(815), 2), (0, 24));
    // Two stretches without: no sooner than 14 ms, and 97 stretches went by after.
    assert_eq!(began(0, 2, ms(815), 2), (14, 40));
    // A report with no pulse, and then three stretches: 103 stretches without.
    assert_eq!(began(100, 3, ms(1_640), 2), (822, 873));
    // All but the last stretch without.
    assert_eq!(began(0, 99, ms(815), 2), (790, 816));
    // A report that was got sooner than its stretches take is no time before the key.
    assert_eq!(began(0, 0, ms(700), 2), (0, 0));
    assert_eq!(began(0, 0, Duration::from_micros(815_999), 2), (0, 24));
    assert_eq!(began(0, 1, ms(815), 9), (0, 32));
}

/// Pulses are as `board-pulses` leaves them if every stretch had two, each time between two was
/// 45 to 56 us, and the least and the most of them are no more than 3 us apart.
#[test]
fn pulses_are_as_they_were_left_if_they_are_steady_and_that_far_apart() {
    let rate = |least, most, silent| Rate {
        counts: 2_500,
        times: 15_800,
        least,
        most,
        sum: 0,
        silent,
    };
    assert_eq!(pulsed::LEFT, (45, 56));
    for (least, most) in [(50, 51), (45, 48), (53, 56), (49, 52)] {
        assert!(pulsed::as_left(&rate(least, most, 0)), "{least} {most}");
    }
    // A stretch without two, a shorter time, a longer one, times too far apart, and none.
    let none = Rate {
        times: 0,
        ..rate(0, 0, 0)
    };
    let not = [
        rate(50, 51, 1),
        rate(44, 46, 0),
        rate(55, 57, 0),
        rate(47, 51, 0),
        rate(45, 56, 0),
        rate(0, 0, 100),
        none,
    ];
    for rate in not {
        assert!(!pulsed::as_left(&rate), "{rate:?}");
    }
}

/// What the pin read is told by the end of every report: high, low, or both.
#[test]
fn the_pin_is_told_as_every_report_found_it() {
    let report = |high| Report {
        silent: 100,
        high,
        ..Report::default()
    };
    let (high, low) = (report(true), report(false));
    assert_eq!(pulsed::levels(&[high, high, high]), (true, false));
    assert_eq!(pulsed::levels(&[low, low, low]), (false, true));
    assert_eq!(pulsed::levels(&[high, low, low]), (true, true));
    assert_eq!(pulsed::levels(&[low, low, high]), (true, true));
    assert_eq!(pulsed::levels(&[]), (false, false));
}

/// What the tool says of a run that went right: each thing that was found, in its order, and
/// last that the brain still runs.
#[test]
fn what_is_said_of_pulses_that_a_part_of_the_brain_set() {
    assert_eq!(
        (pulsed::STILL, pulsed::BEGINS, pulsed::ENDS, pulsed::RUN),
        (3, 3, 3, 40)
    );
    assert_eq!(
        (pulsed::WHOLLY, pulsed::BETWEEN, pulsed::HELD, pulsed::STOP),
        (3, 2, 7, b' ')
    );
    let rate = |counts, times, least, most| Rate {
        counts,
        times,
        least,
        most,
        sum: 0,
        silent: 0,
    };
    let set = Set {
        left_on: rate(2_500, 15_800, 50, 51),
        unread: 9,
        went_on: 4,
        before: rate(2_500, 63_200, 50, 52),
        still: (true, false),
        began: (6, 17),
        rates: [
            rate(50_000, 2_800, 1_010, 1_011),
            rate(10_000, 15_600, 201, 203),
            rate(2_500, 63_500, 50, 51),
            rate(1_000, 119_500, 20, 21),
        ],
        held: [6, 5, 5],
        between: 3,
        gaps: 6,
        ended: (8, 21),
        after: (false, true),
        counted: None,
    };
    assert_eq!(
        set.lines(),
        [
            "before the image was started, as board-pulses left them: 15800 times between two \
             pulses, each 50 to 51 us",
            "while the image was started and someone lay down the meter told 9 reports: the \
             first 4 had pulses in every stretch (63200 times between two pulses, each 50 to 52 \
             us), and then the table's part had the block stand still",
            "for 2.4 s more no pulse came, and the meter's pin read high",
            "the pulses began 6 to 17 ms after the key that begins a run was sent",
            "at 50000 counts, which is to give 978 to 1041 us: 2800 times between two pulses, \
             each 1010 to 1011 us; the next rate came 6 reports after this one",
            "at 10000 counts, which is to give 194 to 209 us: 15600 times between two pulses, \
             each 201 to 203 us; the next rate came 5 reports after this one",
            "at 2500 counts, which is to give 48 to 53 us: 63500 times between two pulses, each \
             50 to 51 us; the next rate came 5 reports after this one",
            "at 1000 counts, which is to give 18 to 22 us: 119500 times between two pulses, \
             each 20 to 21 us",
            "3 reports were at no one rate, where the rate was changed, and 6 stretches of \
             theirs were without two pulses: the pulses of one rate are ended whole a turn of \
             the part's before those of the next begin. No other stretch of the run was without \
             two pulses once they had begun",
            "the pulses ended 8 to 21 ms after the key that stops the run was sent",
            "in the 3 reports after that no pulse came, and the meter's pin read low",
            "the brain still runs, with its pulses off: the board is to be reset before the \
             meter loses its power",
        ]
    );
    let both = Set {
        still: (true, true),
        counted: Some(Counted {
            meter: 104_321,
            brain: tentzhen_jh7110_pulses::Sent {
                least: 104_321,
                most: 104_321,
            },
        }),
        ..set
    };
    let lines = both.lines();
    assert!(lines[2].ends_with("the meter's pin read high and low"));
    assert_eq!(lines.len(), 13);
    assert_eq!(
        lines[11],
        "of how many pulses went out in the run the table's part told that 104321 pulses went \
         out, by the block's own count, and the meter's pin rose 104321 times, by its chip's \
         own count: the same"
    );
    assert!(lines[12].starts_with("the brain still runs, with its pulses off"));
}
