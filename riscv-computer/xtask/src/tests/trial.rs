//! What the Mac makes of a trial of the machine's end: one that is as the plan has it, and each way
//! that one can be otherwise. The trials are made up here; `firmware/controller-trial`'s own tests
//! run one through.

use std::io::{Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use tentzhen_controller_trial::{
    Blind, Fails, Found, Leaves, NONE, Result as Came, Saw, TIMES, Wrong,
};

use super::log_in;
use crate::Kernel;
use crate::guard::Conversation;
use crate::trial::{ask, lines, watched, wrong};

/// Seen off by the program, or by a start, this late.
fn came(program: bool, latest: u32) -> Came {
    Came {
        times: TIMES,
        on: latest.saturating_sub(100),
        soonest: latest - latest / 10,
        latest,
        program: if program { TIMES } else { 0 },
        start: if program { 0 } else { TIMES },
        never: 0,
        faults: 0,
        lost: 0,
    }
}

pub(super) fn good() -> Found {
    let results = Fails::ALL.map(|what| match what {
        Fails::Nothing => came(false, 6_000),
        Fails::Unwatched => Came {
            never: TIMES,
            program: 0,
            ..came(true, 300_000)
        },
        Fails::Hung | Fails::Still | Fails::Crystal => came(false, 14_000),
        Fails::Plug => came(true, 40),
        Fails::Silent => came(true, 98_000),
        Fails::Watchdog | Fails::Ring => Came {
            faults: TIMES,
            ..came(true, 1_100)
        },
    });
    Found {
        far: false,
        leaves: Leaves::NOTHING,
        wrong: None,
        saw: Saw::default(),
        blind: Blind {
            read: NONE,
            start: 230,
        },
        starts: 90,
        same: 0,
        turn: 31,
        ring: [10_700, 10_900],
        results,
    }
}

fn at(found: &mut Found, what: Fails) -> &mut Came {
    let which = Fails::ALL.iter().position(|one| *one == what).unwrap();
    &mut found.results[which]
}

#[test]
fn a_controller_s_trial_is_held_to_the_plan() {
    assert_eq!(wrong(&good()), [""; 0]);
    let said = lines(&good());
    assert_eq!(said.last().unwrap(), "all of it is as the plan has it");
    // 14 ms, less the 5.4 that a start takes at the least.
    let hung = "the program hung: off within 8.60 ms; last seen on after 13.90 ms; seen off by the \
                program 0 times and by a start 10";
    assert!(said.iter().any(|line| line == hung), "{said:#?}");
    let crystal = "the crystal stopped: off within 8.60 ms, by the next start's word; seen off by \
                   the program 0 times and by a start 10";
    assert!(said.iter().any(|line| line == crystal), "{said:#?}");

    type Change = fn(&mut Found);
    let changes: [(&str, Change); 26] = [
        ("ended early", |f| f.wrong = Some(Wrong::Relit)),
        ("started 89 times", |f| f.starts = 89),
        ("1 of its starts", |f| f.same = 1),
        ("its ring", |f| f.ring[0] = 4_500),
        ("its ring", |f| f.ring[1] = 24_100),
        ("a turn took 214", |f| f.turn = 214),
        ("started again on purpose: tried 9", |f| {
            at(f, Fails::Nothing).times = 9;
        }),
        ("the others show nothing", |f| {
            at(f, Fails::Unwatched).never = 9;
        }),
        ("the program hung: the lights stayed on 1 times", |f| {
            at(f, Fails::Hung).never = 1;
        }),
        // The most is 20.868 ms and two counts, after a start's 5.4.
        ("the program hung: a light may have been on for", |f| {
            at(f, Fails::Hung).latest = 26_430;
        }),
        ("its time stood still: a light may have been on for", |f| {
            at(f, Fails::Still).latest = 26_430;
        }),
        ("the crystal stopped: a light may have been on for", |f| {
            at(f, Fails::Crystal).latest = 26_430;
        }),
        // By the next start's word too, where the program saw them off.
        ("the crystal stopped: a light may have been on for", |f| {
            *at(f, Fails::Crystal) = came(true, 26_430);
        }),
        ("the crystal stopped: 1 times the clock", |f| {
            at(f, Fails::Crystal).lost = 1;
        }),
        ("the program hung: 10 times the clock", |f| {
            at(f, Fails::Hung).lost = TIMES;
        }),
        // A start takes 5.4 ms at the least, and two counts are let go.
        ("the program hung: the program ran again after 5.24", |f| {
            at(f, Fails::Hung).soonest = 5_245;
        }),
        ("its time stood still: the program ran again after", |f| {
            *at(f, Fails::Still) = came(false, 122);
        }),
        ("the crystal stopped: the program ran again after", |f| {
            *at(f, Fails::Crystal) = came(true, 122);
        }),
        ("the program hung: the program turned them off 1", |f| {
            let hung = at(f, Fails::Hung);
            (hung.program, hung.start) = (1, 9);
        }),
        ("the plug was pulled: a light may have been on for", |f| {
            at(f, Fails::Plug).latest = 427;
        }),
        ("the plug was pulled: the program turned them off 9", |f| {
            let plug = at(f, Fails::Plug);
            (plug.program, plug.start) = (9, 1);
        }),
        ("the brain fell silent: a light may have been on for", |f| {
            at(f, Fails::Silent).latest = 101_427;
        }),
        ("the brain fell silent: they went off after", |f| {
            at(f, Fails::Silent).soonest = 49_999;
        }),
        ("the watchdog was off: a light may have been on for", |f| {
            at(f, Fails::Watchdog).latest = 2_853;
        }),
        ("the ring stopped: a light may have been on for", |f| {
            at(f, Fails::Ring).latest = 2_853;
        }),
        ("the ring stopped: it said that it had a fault 9", |f| {
            at(f, Fails::Ring).faults = 9;
        }),
    ];
    let mut soon = good();
    at(&mut soon, Fails::Hung).soonest = 5_246;
    assert_eq!(wrong(&soon), [""; 0]);
    for (why, change) in changes {
        let mut found = good();
        change(&mut found);
        let wrong = wrong(&found);
        assert_eq!(wrong.len(), 1, "{why}: {wrong:?}");
        assert!(wrong[0].contains(why), "{why}: {wrong:?}");
        assert!(lines(&found).last().unwrap().starts_with("NOT AS PLANNED"));
    }

    // The crystal's may be left out, as it is on a Pico, and no other.
    let left = |what: Fails| {
        let mut found = good();
        (found.leaves, found.starts) = (Leaves::one(what), 80);
        *at(&mut found, what) = Came {
            times: 0,
            program: 0,
            ..came(true, 0)
        };
        found.blind = Blind {
            read: NONE,
            start: NONE,
        };
        found
    };
    let out = left(Fails::Crystal);
    assert_eq!(wrong(&out), [""; 0]);
    let said = lines(&out);
    let crystal = "the crystal stopped: left out: held with its crystal stopped, a Pico told \
                   nothing more";
    assert_eq!(said.iter().filter(|line| *line == crystal).count(), 1);
    assert_eq!(said.last().unwrap(), "all of it is as the plan has it");
    let ninety = Found { starts: 90, ..out };
    assert_eq!(wrong(&ninety), ["it started 90 times and not 80"]);
    let mut tried = out;
    *at(&mut tried, Fails::Crystal) = came(false, 14_000);
    assert_eq!(
        wrong(&tried),
        ["the crystal stopped: it was left out, and tried 10 times"]
    );
    assert_eq!(
        wrong(&left(Fails::Plug)),
        ["the plug was pulled: it was left out, and the plan has it tried"]
    );
}

#[test]
fn a_trial_is_watched_until_its_wires_are_good_and_it_is_over() {
    let waits = |open: bool, button: bool| {
        let saw = Saw {
            open,
            button,
            heard: true,
            fault: 0,
        };
        Some(Ok(Found {
            wrong: Some(Wrong::Wires),
            saw,
            ..good()
        }))
    };
    let no = || Some(Err("no answer".to_owned()));
    let watch = |looks: Vec<Option<crate::Result<Found>>>| {
        let (mut looks, mut said) = (looks.into_iter(), Vec::new());
        // Longer than any of these takes, and none waits for it.
        let long = Duration::from_secs(60);
        let look = || looks.next().expect("it looks no more than it has to");
        let found = watched(look, |now| said.push(now.to_owned()), long, Duration::ZERO);
        (found, said)
    };
    let both = "it waits for its wires: the plug's wire, from GP10 (pin 14), goes to no ground; \
                the lights' shared row, at GP11 (pin 15), goes to no ground";
    let row = "it waits for its wires: the lights' shared row, at GP11 (pin 15), goes to no ground";
    let none = "it waits for its wires: both its wires go to a ground, and it has no fault";
    let gone = "the Pico's port isn't there: a trial takes about 50 seconds";

    let (found, said) = watch(vec![
        waits(true, true),
        waits(true, true),
        waits(false, true),
        waits(false, false),
        no(),
        no(),
        None,
        None,
        no(),
        Some(Ok(good())),
    ]);
    assert_eq!(
        (found, said),
        (
            Ok(good()),
            [both, row, none, gone]
                .iter()
                .map(|s| (*s).to_owned())
                .collect()
        )
    );
    // One that ended for another reason is over, and so is one that can't be read.
    let relit = Found {
        wrong: Some(Wrong::Relit),
        ..good()
    };
    assert_eq!(watch(vec![Some(Ok(relit))]).0, Ok(relit));
    // So is one with the board's brain, which waits for no wire.
    let Some(Ok(far)) = waits(true, false) else {
        unreachable!()
    };
    let far = Found { far: true, ..far };
    assert_eq!(watch(vec![Some(Ok(far))]).0, Ok(far));
    assert_eq!(watch(vec![no(), no(), no()]).0, Err("no answer".to_owned()));
    // It doesn't wait for ever.
    let ends = watched(
        || None,
        |_| (),
        Duration::from_millis(20),
        Duration::from_millis(1),
    );
    assert_eq!(ends, Err(format!("no trial came to its end: {gone}")));
}

/// The first run on a Pico ended so, and what it told then said no more than that.
#[test]
fn lights_that_never_come_on_are_told_with_what_the_controller_saw() {
    let not_tried = Came {
        times: 0,
        never: 0,
        ..came(true, 0)
    };
    let dark = |open: bool, button: bool, heard: bool, fault: u32| {
        let wrong = wrong(&Found {
            wrong: Some(Wrong::Dark),
            saw: Saw {
                open,
                button,
                heard,
                fault,
            },
            starts: 1,
            results: [not_tried; Fails::ALL.len()],
            ..good()
        });
        let [early, why] = <[String; 2]>::try_from(wrong).unwrap();
        assert_eq!(early, "it ended early: the lights never both came on");
        why
    };
    let (plug, row) = (
        "the plug's wire, from GP10 (pin 14), goes to no ground",
        "the lights' shared row, at GP11 (pin 15), goes to no ground",
    );
    let none = "both its wires go to a ground, and it has no fault";
    assert_eq!(dark(false, false, true, 0), none);
    assert_eq!(dark(true, false, true, 0), plug);
    assert_eq!(dark(false, true, true, 0), row);
    assert_eq!(dark(true, true, true, 0), format!("{plug}; {row}"));
    let fault = "the controller has the fault 1";
    assert_eq!(dark(true, false, true, 1), format!("{plug}; {fault}"));
    let deaf = "the brain never heard how it is";
    assert_eq!(dark(false, false, false, 0), deaf);
}

/// A Pico that says `text` once it is asked.
fn pico(text: String) -> crate::Result<Found> {
    let (ours, mut theirs) = UnixStream::pair().unwrap();
    let pico = std::thread::spawn(move || {
        let mut asked = [0; 1];
        theirs.read_exact(&mut asked).unwrap();
        assert_eq!(&asked, b"t");
        for piece in text.as_bytes().chunks(63) {
            theirs.write_all(piece).unwrap();
        }
        // The port stays, as a Pico's does.
        theirs
    });
    let to = Box::new(ours.try_clone().unwrap());
    let log = log_in("controller-trial");
    let mut port = Conversation::over(None, to, ours, Kernel::Verified, log);
    let found = ask(&mut port);
    drop(pico.join().unwrap());
    found
}

#[test]
fn a_trial_is_read_from_the_pico_whole_or_not_at_all() {
    let text = good().to_string();
    assert_eq!(pico(text.clone()), Ok(good()));
    let cut = pico(text[..700].to_owned()).unwrap_err();
    assert!(cut.contains("didn't say it to its end"), "{cut}");
    let other = pico(text.replace("plug", "slug")).unwrap_err();
    assert!(other.contains("is no trial's"), "{other}");
}

/// The first whole run on a Pico lost the crystal's times, and was told with one of 4,294,967 ms.
#[test]
fn a_crystal_s_try_is_told_by_what_is_known_of_it() {
    let says = |change: fn(&mut Found), begins: &str| {
        let mut found = good();
        change(&mut found);
        let lines = lines(&found);
        let of = |line: &&String| line.starts_with(begins);
        lines.iter().find(of).cloned().unwrap_or_default()
    };
    let stopped = "the crystal stopped: ";
    let lost = |f: &mut Found| {
        *at(f, Fails::Crystal) = Came {
            on: 0,
            soonest: u32::MAX,
            latest: 0,
            program: 0,
            start: 0,
            lost: TIMES,
            ..came(true, 0)
        };
    };
    assert_eq!(
        says(lost, stopped),
        "the crystal stopped: not timed: the clock that was to time it read what can't be, 10 \
         times of 10"
    );
    let never = |f: &mut Found| at(f, Fails::Crystal).never = 2;
    assert_eq!(
        says(never, stopped),
        "the crystal stopped: still on after 50000 looks at the pins, 2 times of 10"
    );
    let by_program = |f: &mut Found| *at(f, Fails::Crystal) = came(true, 6_400);
    assert_eq!(
        says(by_program, stopped),
        "the crystal stopped: off within 1.00 ms, by the next start's word; seen off by the \
         program 10 times and by a start 0"
    );

    let with = "in the crystal's last try the third clock";
    let rest = "once the lights were off, and read +230 counts from the failure at the next start; \
                a count is about 61 microseconds";
    let read = |f: &mut Found| {
        f.blind = Blind {
            read: u32::MAX - 69_999,
            start: 230,
        }
    };
    let before = "read -70000 counts from the failure";
    assert_eq!(says(read, with), format!("{with} {before} {rest}"));
    let by_start = |_: &mut Found| {};
    assert_eq!(says(by_start, with), format!("{with} wasn't asked {rest}"));
    let none = |f: &mut Found| {
        f.blind = Blind {
            read: NONE,
            start: NONE,
        }
    };
    assert_eq!(says(none, with), "");
}
