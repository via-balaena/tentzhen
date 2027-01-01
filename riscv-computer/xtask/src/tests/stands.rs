//! The trial of what fails on the brain's side (`crate::stands`), tried whole: the pretend board of
//! [`super::line`] with a brain whose panel and guard stand still as the board's do in that trial
//! (`tentzhen_menu::stands`), the wires bit by bit, and at their other end the Pico's program on
//! its made-up chip, which only looks on this time. A hand is on the plug's wire, and does what the
//! build tool says a while after it is told.
//!
//! It goes by the pretend board's clock, as [`super::joined`] does. No chip and no seL4 is in it.

use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use tentzhen_controller_trial::made_up::{GOOD, Make, Pico, memory};
use tentzhen_controller_trial::theirs::{self, Came, NEVER, PULLS, STANDS, Since, Stood, TRIES};
use tentzhen_controller_trial::{Saw, Wrong as Early};
use tentzhen_dock::Ended;
use tentzhen_menu::stands as still;

use super::joined::{Hand, Has, Trying};
use super::line::{Board, Left, With};
use super::log_in;
use crate::adapter::Asking;
use crate::guard::Conversation;
use crate::joined::Worked;
use crate::stands::{LIT, What, ask, asked_for, held, lines, played, wrong, wrong_said};
use crate::{Kernel, Result, uimage};

/// What the hand on the plug's wire does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hands {
    /// What it is told, so many milliseconds after.
    Does(u64),
    /// It never pulls.
    NeverPulls,
    /// It pulls, and never puts the wire back.
    LeavesItOut,
}

#[derive(Clone, Copy)]
struct Try {
    name: &'static str,
    with: With,
    /// The brain is the one whose parts stand still.
    stands: bool,
    /// How the chip is when it runs by itself, and with the board.
    make: Make,
    then: Make,
    hand: Hands,
}

const RIGHT: Try = Try {
    name: "right",
    with: With::Nothing,
    stands: true,
    make: GOOD,
    then: GOOD,
    hand: Hands::Does(700),
};

struct Nobody;

impl tentzhen_controller::Line for Nobody {
    fn take(&mut self, _: &mut [u8]) -> usize {
        0
    }

    fn give(&mut self, _: &[u8]) -> usize {
        0
    }
}

/// The Pico's run by itself, to its end, and then the build tool's whole run with the board. What
/// it said meanwhile comes after what is left.
fn ran(this: Try) -> (Result<Vec<String>>, Left, Vec<String>) {
    let mut pico = Pico::new(memory(), this.make, false);
    while pico.starts() {
        while !pico.turn(&mut Nobody) {}
    }
    let image = b"the brain's image, as the build left it";
    let [
        (board, its_board),
        (line, its_line),
        (words, its_words),
        (again, its_again),
    ] = [(); 4].map(|()| UnixStream::pair().unwrap());
    let (look, looks) = channel();
    let over = Arc::new(AtomicBool::new(false));
    let there = Arc::new(AtomicBool::new(true));
    let told = Arc::new(AtomicBool::new(false));
    let (its_there, its_over, its_told) = (there.clone(), over.clone(), told.clone());
    let slow = match this.hand {
        Hands::Does(ms) => ms * 1_500,
        _ => 1_050_000,
    };
    let pretend = move || {
        let pico = Trying::new(Has {
            pico,
            off: [false; 2],
            then: this.then,
            there: its_there,
            again: its_again,
            hand: Hand::new(its_told, slow),
        });
        let board = Board {
            with: this.with,
            stands: this.stands,
            crc: uimage::crc32(image) ^ u32::from(this.with == With::AnotherImage),
            board: its_board,
            line: its_line,
            words: its_words,
            pico: Some(pico),
            looks,
            said: 0,
            time: Arc::new(AtomicU64::new(0)),
            over: its_over,
        };
        board.runs()
    };
    let pretend = std::thread::spawn(pretend);
    let dir: PathBuf = log_in(&format!("stands_{}", this.name));
    let on = |stream: UnixStream, log: &str| {
        let to = stream.try_clone().unwrap();
        Conversation::over(None, to, stream, Kernel::Verified, dir.with_file_name(log))
    };
    let asking = Asking {
        line: on(line, "line.raw"),
        words: on(words, "words.raw"),
    };
    let mut again = on(again, "again.raw");
    let its_look = || there.load(Ordering::SeqCst).then(|| ask(&mut again));
    let screen = Box::new(move |came| {
        let (says, said) = channel();
        look.send((came, says)).expect("the board is there");
        said.recv().expect("the board goes on")
    });
    let port = on(board, "brain-stands.raw");
    let mut said = Vec::new();
    let went = played(
        port,
        asking,
        image,
        0xa5,
        (screen, Duration::ZERO),
        its_look,
        |now| {
            if now.contains("PULL THE PLUG'S WIRE NOW") && this.hand != Hands::NeverPulls {
                told.store(true, Ordering::SeqCst);
            }
            if now.contains("BACK IN") && this.hand != Hands::LeavesItOut {
                told.store(false, Ordering::SeqCst);
            }
            said.push(now.to_owned());
        },
    );
    over.store(true, Ordering::Relaxed);
    // What the Pico said when it was asked is kept as a file, as it came.
    if went.is_ok() {
        let kept = std::fs::read_to_string(dir.with_file_name("again.raw")).unwrap();
        assert!(kept.starts_with("stood; wrong 0; starts 33;") && kept.ends_with("end\r\n"));
        assert_eq!(kept.matches("\r\ntry; ").count(), TRIES as usize, "{kept}");
    }
    (went, pretend.join().unwrap(), said)
}

/// All of it is as the plan has it, with a hand that is quick and one that takes four seconds.
///
/// The Pico's own times are held to what was so by its own tests (`firmware/controller-trial`).
/// Here it is held that the brain's parts stand still when the Pico has said its word, in the runs
/// that the plan has for each, that the machine stops each time and stays so when they go on, and
/// what the brain's screen says of it.
#[test]
fn the_brain_s_side_fails_and_the_machine_stops_each_time() {
    std::thread::scope(|all| {
        for (name, hand) in [("right", 700), ("slow_hand", 4_000)] {
            all.spawn(move || {
                let (went, left, said) = ran(Try {
                    name,
                    hand: Hands::Does(hand),
                    ..RIGHT
                });
                let went = went.unwrap();
                assert_eq!(
                    said[0],
                    "what the Pico says of its run by itself, or of its last with the board:"
                );
                let told = |what: &str| said.iter().filter(|line| line.contains(what)).count();
                assert_eq!(told("all of it is as the plan has it"), 1, "{said:#?}");
                assert_eq!(told("PULL THE PLUG'S WIRE NOW"), 3, "{said:#?}");
                assert_eq!(told("PUT THE WIRE BACK IN NOW"), 3, "{said:#?}");
                assert_eq!(told("still out"), 0, "{said:#?}");
                // Which wire it is, by its pins, is said twice: when the brain is up, and again
                // before the hand's first run. Both are before anyone is told to pull.
                let at = |what: &str| said.iter().position(|line| line.contains(what)).unwrap();
                let wire = "whose two ends are on pins next to each other, 13 and 14";
                assert_eq!(told(wire), 2, "{said:#?}");
                let [early, again, pull] = [
                    "Find the plug's wire now",
                    "the next three runs are by hand",
                    "PULL THE PLUG'S WIRE NOW",
                ]
                .map(at);
                assert!(early < again && again < pull, "{said:#?}");
                assert!(said[early].contains(wire) && said[again].contains(wire));
                let has = |line: &str| went.iter().filter(|one| *one == line).count();
                for once in [
                    "a key started each of 33 runs, and none began in the 700 ms before it, nor \
                     while the Pico still looked at its lights",
                    "the panel stood still: the screen said \"the panel stood still\" 10 times",
                    // The guard can't say that it stood still itself: the screen has no such
                    // words. What it finds when it goes on is a machine whose target ran out.
                    "the guard stood still: the screen said \"the app asked for nothing more\" 10 \
                     times",
                    "the panel and the guard stood still: the screen said \"the app asked for \
                     nothing more\" 10 times",
                    "a hand pulled the plug's wire: the screen said \"it was unplugged\" 3 times",
                    "what the Pico says:",
                ] {
                    assert_eq!(has(once), 1, "{once}: {went:#?}");
                }
                let begins = |with: &str| went.iter().filter(|one| one.starts_with(with)).count();
                for once in [
                    "33 starts, 0 of them with a number that one before had",
                    "the panel stood still: 10 of 10 timed; the lights were off 1",
                    "the guard stood still: 10 of 10 timed; the lights were off 10",
                    "the panel and the guard stood still: 10 of 10 timed; the lights were off 10",
                    "a hand pulled the plug's wire: 3 of 3 timed; the lights were off 0.04 ms to \
                     0.04 ms after the wire was last read to go to a ground; its run was ended by \
                     the plug's wire, as the controller says",
                ] {
                    assert_eq!(begins(once), 1, "{once}: {went:#?}");
                }
                // How soon, on this pretend board: the hundred milliseconds that the guard gives
                // its panel and a round or two, and the hundred that a target holds for.
                for (what, soonest, latest) in [
                    ("the panel stood still", 110.0, 135.0),
                    ("the guard stood still", 100.0, 105.0),
                    ("the panel and the guard stood still", 100.0, 105.0),
                ] {
                    let line = went.iter().find(|line| {
                        line.starts_with(&format!("{what}: 10 of 10 timed; the lights were off "))
                    });
                    let said = line.unwrap().split("were off ").nth(1).unwrap();
                    let words: Vec<&str> = said.split(' ').collect();
                    let [Ok(from), Ok(to)] = [words[0], words[3]].map(str::parse::<f64>) else {
                        panic!("{said}");
                    };
                    assert!(
                        soonest <= from && from <= to && to <= latest,
                        "{what}: {said}"
                    );
                }
                assert_eq!(went.last().unwrap(), "all of it is as the plan has it");
                assert_eq!(left.number, Some(0xa500_0000));
                assert!(left.typed.last().unwrap().starts_with("bootm"));
                // Nothing that either end says tells both standing still from the guard alone.
                // The pretend board counts it: each part did nothing in twenty runs, for two
                // seconds of rounds of 12 ms. That is 166 rounds, or 167 when the part's turn
                // ended more than 4 ms after it began.
                for (part, skipped) in ["the panel", "the guard"].into_iter().zip(left.skipped) {
                    assert!(
                        (20 * 166..=20 * 167).contains(&skipped),
                        "{name}: {part} did nothing in {skipped} rounds"
                    );
                }
                // Thirty runs of eight seconds and three of fifteen, or twenty with a slow hand.
                let took = left.took.as_secs();
                assert!((240..320).contains(&took), "{name}: {took} s");
            });
        }
    });
}

/// Nothing is started if the image in RAM is another, or if the Pico's run by itself ended early.
#[test]
fn a_trial_of_the_brain_s_side_with_something_off_starts_no_brain() {
    let dead = Make { dead: true, ..GOOD };
    std::thread::scope(|all| {
        for (name, with, make, why) in [
            (
                "another_image",
                With::AnotherImage,
                GOOD,
                "nothing was started",
            ),
            (
                "dead",
                With::Nothing,
                dead,
                "the Pico's run by itself ended early: the lights never both came on",
            ),
        ] {
            let this = Try {
                name,
                with,
                make,
                ..RIGHT
            };
            all.spawn(move || {
                let (went, left, _) = ran(this);
                let e = went.unwrap_err();
                assert!(e.contains(why), "{why}: {e}");
                assert!(!e.contains("stays on until it is reset"), "{e}");
                assert!(!left.typed.iter().any(|line| line.starts_with("bootm")));
                assert_eq!(left.number, None);
            });
        }
    });
}

/// What isn't as the plan has it is said, by the brain's screen or by the Pico, and both are asked
/// whichever it was: a brain whose parts never stand still, a run that nobody's key began, a hand
/// that never pulls, and one that leaves the wire out.
#[test]
fn a_trial_of_the_brain_s_side_that_goes_wrong_says_where() {
    let goes_on = Try {
        name: "goes_on",
        stands: false,
        ..RIGHT
    };
    // A key that nobody pressed, as soon as the Pico has started for its third try, and one right
    // after the second run, while the Pico still looks at its lights.
    let early_key = Try {
        name: "early_key",
        with: With::AnotherKey(5),
        ..RIGHT
    };
    let another_key = Try {
        name: "another_key",
        with: With::AnotherKey(4),
        ..RIGHT
    };
    let never_pulls = Try {
        name: "never_pulls",
        hand: Hands::NeverPulls,
        ..RIGHT
    };
    let left_out = Try {
        name: "left_out",
        hand: Hands::LeavesItOut,
        ..RIGHT
    };
    let stays_on = "try 1, the panel stood still: a light stayed on or the run went on, for 1000.";
    let lost_touch = "run 1, the panel stood still: the screen said \"the brain and the machine \
                      lost touch\"";
    let unasked = "it ended early, in its try 3: a light was on before anyone can have pressed a \
                   key";
    let relit = "it ended early, in its try 2: a light came on again after both had gone off";
    let never_open = "try 31, a hand pulled the plug's wire: the wire was never read open";
    let not_back = "try 31, a hand pulled the plug's wire: the wire wasn't back while the lights \
                    were still looked at";
    let dark = "it ended early, in its try 32: the lights never came on, and a wire that they \
                need goes to no ground";
    std::thread::scope(|all| {
        for (this, says, said_too, short) in [
            (goes_on, [lost_touch, stays_on], "", false),
            (early_key, ["run 3 of 33: ", unasked], "", true),
            // The Pico starts its chip again at once, so the screen never says that it runs.
            (another_key, ["run 3 of 33: ", relit], "", true),
            (
                never_pulls,
                ["run 31, a hand pulled", never_open],
                "",
                false,
            ),
            (
                left_out,
                [not_back, dark],
                "the plug's wire is still out",
                true,
            ),
        ] {
            all.spawn(move || {
                let (went, left, said) = ran(this);
                let e = went.unwrap_err();
                for says in says {
                    assert!(e.contains(says), "{}: {says}: {e}", this.name);
                }
                assert!(said.iter().any(|line| line.contains(said_too)), "{said:#?}");
                // One whose keys stopped short says how long the Pico is asked for.
                let asked = "the run stopped short: the Pico is asked for what it found for up to \
                             285 seconds";
                let told = said.iter().filter(|line| line.starts_with(asked)).count();
                assert_eq!(told, usize::from(short), "{}: {said:#?}", this.name);
                assert!(
                    e.contains("stays on until it is reset"),
                    "{}: {e}",
                    this.name
                );
                assert!(left.number.is_some());
            });
        }
    });
}

/// What the Pico would find with everything as planned.
fn good() -> Stood {
    let mut tries = [Came {
        since: Since::Nothing,
        on: 0,
        off: 0,
        ended: 0,
        back: 0,
        fault: 0,
    }; TRIES as usize];
    for (index, came) in (0..).zip(&mut tries) {
        let what = What::of(index).unwrap();
        let (since, off, why, back) = match what {
            What::Panel => (Since::Word, 122_600, Ended::Stop, 0),
            What::Guard | What::Both => (Since::Word, 102_000, Ended::RanOut, 0),
            What::Pulled => (Since::Wire, 40, Ended::Wire, 8_000_000),
        };
        *came = Came {
            since,
            // A light is seen on a turn of the program's before both are seen off.
            on: off - 33,
            off,
            ended: theirs::ended(why),
            back,
            fault: 0,
        };
    }
    Stood {
        wrong: None,
        saw: Saw::default(),
        starts: TRIES,
        same: 0,
        turn: 31,
        tries,
    }
}

/// What the screen would say of it.
fn good_said() -> Worked {
    Worked {
        whys: (0..TRIES)
            .map(|index| What::of(index).unwrap().may_say()[0].to_owned())
            .collect(),
        longest: Some([500, 3_000]),
        line: Some([0, 0]),
    }
}

/// The two ends count the same runs and go by the same word: the brain's parts by themselves
/// (`firmware/menu`), the Pico's program by itself (`firmware/controller-trial`), and the build
/// tool by both.
#[test]
fn both_ends_of_the_trial_of_the_brain_s_side_go_by_the_same_plan() {
    assert_eq!(STANDS, 3 * still::TIMES);
    assert_eq!((theirs::MIDDLE, theirs::FAR), (still::MIDDLE, still::FAR));
    let kinds: Vec<Option<What>> = (0..TRIES + 2).map(What::of).collect();
    let tens = [What::Panel, What::Guard, What::Both].map(|what| vec![Some(what); 10]);
    let by_hand = vec![Some(What::Pulled); PULLS as usize];
    assert_eq!(kinds, [tens.concat(), by_hand, vec![None; 2]].concat());
    // A part stands still for twice as long as the Pico waits for its lights to go off, so a
    // machine that stops only when the part goes on again is found out.
    assert!(still::FOR * 1_000 >= u64::from(2 * theirs::GIVEN_UP));
    for what in What::ALL {
        let [least, most] = what.within();
        assert!(least < most && most < theirs::GIVEN_UP, "{what:?}");
    }
    // The hold of a target, and no more than a round and a half of the brain's and a bit over it.
    assert_eq!(What::Guard.within(), [98_574, 119_426]);
    assert_eq!(What::Both.within(), What::Guard.within());
    // The hundred milliseconds that the guard gives its panel, and no more than five rounds over.
    assert_eq!(What::Panel.within(), [99_000, 157_426]);
    assert_eq!(What::Pulled.within(), [0, 426]);
    // The plan's other numbers: a part stands still for two seconds, ten times, on a word said 16
    // mm from the middle of the rail. The Pico looks on for three seconds, and ten after a hand.
    // The hand is told to pull 0.3 seconds into its run.
    assert_eq!((still::TIMES, still::FOR, still::FAR), (10, 2_000, 16_000));
    assert_eq!(
        (theirs::WATCHES, theirs::HAND_WATCHES),
        (3_000_000, 10_000_000)
    );
    assert_eq!((STANDS, PULLS, TRIES, LIT), (30, 3, 33, 300));
    // And its words, which the other tests take from the code.
    let says = |what: What| what.may_say().to_vec();
    assert_eq!(says(What::Panel), ["the panel stood still"]);
    assert_eq!(says(What::Guard), ["the app asked for nothing more"]);
    assert_eq!(
        says(What::Both),
        ["the panel stood still", "the app asked for nothing more"]
    );
    assert_eq!(says(What::Pulled), ["it was unplugged"]);
    // A run that stopped short leaves the Pico in a try, and a hand's is the longest: two minutes
    // until it is given up, and two more in the next for lights that never come on.
    let gives_up = u64::from(theirs::HAND_GIVEN_UP + theirs::HAND_COMES_ON);
    assert!(asked_for(true) > Duration::from_micros(gives_up));
    assert_eq!(
        [asked_for(false), asked_for(true)].map(|long| long.as_secs()),
        [47, 285]
    );
}

/// What the Pico found is held to the plan, try by try, and what isn't as planned is said.
#[test]
fn what_the_pico_found_of_the_brain_s_side_is_held_to_the_plan() {
    assert_eq!(wrong(&good()), [""; 0]);
    assert_eq!(
        lines(&good()).last().unwrap(),
        "all of it is as the plan has it"
    );
    type Change = fn(&mut Stood);
    let changes: [(&str, Change); 24] = [
        (
            "try 31, a hand pulled the plug's wire: no light was seen on after the wire was last \
             read to go to a ground, so there was nothing to time",
            |s| {
                s.tries[30].on = 0;
            },
        ),
        (
            "try 7, the panel stood still: no light was seen on after the controller's word",
            |s| {
                s.tries[6].on = 0;
            },
        ),
        (
            "try 31, a hand pulled the plug's wire: the controller says its run was ended by a \
             Stop, and not by the plug's wire",
            |s| {
                s.tries[30].ended = theirs::ended(Ended::Stop);
            },
        ),
        (
            "try 11, the guard stood still: the lights went off after 98.57 ms, sooner",
            |s| {
                s.tries[10].off = 98_573;
            },
        ),
        (
            "try 11, the guard stood still: the lights went off before the controller said",
            |s| {
                s.tries[10].since = Since::Lit;
            },
        ),
        (
            "try 21, the panel and the guard stood still: the lights went off before the",
            |s| {
                s.tries[20].since = Since::Wire;
            },
        ),
        (
            "try 21, the panel and the guard stood still: a light may have been on for 119.42 ms",
            |s| {
                s.tries[20].off = 119_427;
            },
        ),
        (
            "try 1, the panel stood still: a light may have been on for 157.42 ms",
            |s| {
                s.tries[0].off = 157_427;
            },
        ),
        (
            "try 1, the panel stood still: the lights went off after 98.99 ms, sooner",
            |s| {
                s.tries[0].off = 98_999;
            },
        ),
        (
            "try 11, the guard stood still: a light may have been on for 119.42 ms",
            |s| {
                s.tries[10].off = 119_427;
            },
        ),
        (
            "try 30, the panel and the guard stood still: the lights went off after 98.57",
            |s| {
                s.tries[29].off = 98_573;
            },
        ),
        (
            "try 31, a hand pulled the plug's wire: a light may have been on for 0.42 ms",
            |s| {
                s.tries[30].off = 427;
            },
        ),
        (
            "try 5, the panel stood still: a light stayed on or the run went on, for 1000.",
            |s| {
                (s.tries[4].on, s.tries[4].off) = (1_000_000, NEVER);
            },
        ),
        (
            "try 5, the panel stood still: the lights went off before the controller said",
            |s| {
                s.tries[4].since = Since::Lit;
            },
        ),
        (
            "try 32, a hand pulled the plug's wire: the lights went off before the wire",
            |s| {
                s.tries[31].since = Since::Lit;
            },
        ),
        (
            "try 32, a hand pulled the plug's wire: the wire was never read open",
            |s| {
                (s.tries[31].since, s.tries[31].off) = (Since::Lit, NEVER);
            },
        ),
        (
            "try 33, a hand pulled the plug's wire: the wire wasn't back",
            |s| {
                s.tries[32].back = 0;
            },
        ),
        (
            "try 2, the panel stood still: the controller says its run was ended by a target \
          that ran out, and not by a Stop",
            |s| {
                s.tries[1].ended = theirs::ended(Ended::RanOut);
            },
        ),
        (
            "try 12, the guard stood still: the controller says its run was ended by it didn't \
          say, and not by a target that ran out",
            |s| {
                s.tries[11].ended = NEVER;
            },
        ),
        (
            "try 3, the panel stood still: the controller told of the fault 7",
            |s| {
                s.tries[2].fault = 7;
            },
        ),
        (
            "try 4, the panel stood still: it didn't come to its end",
            |s| {
                s.tries[3].since = Since::Nothing;
            },
        ),
        ("it started 32 times and not 33", |s| s.starts = 32),
        ("2 of its starts had a number that one before had", |s| {
            s.same = 2
        }),
        ("a turn took 214 microseconds", |s| s.turn = 214),
    ];
    for (why, change) in changes {
        let mut stood = good();
        change(&mut stood);
        let wrong = wrong(&stood);
        assert_eq!(wrong.len(), 1, "{why}: {wrong:?}");
        assert!(wrong[0].starts_with(why), "{why}: {wrong:?}");
        let lines = lines(&stood);
        assert_eq!(
            lines.last().unwrap(),
            &format!("NOT AS PLANNED: {}", wrong[0])
        );
        assert!(held(&good_said(), &stood).unwrap_err().contains(why));
    }
    // A try with two things wrong says both, as the third pull at the bench on 2027-01-01 had: the
    // controller didn't say why its run ended, and the wire wasn't read back.
    let mut two = good();
    (two.tries[32].ended, two.tries[32].back) = (NEVER, 0);
    let both = wrong(&two);
    assert_eq!(both.len(), 2, "{both:?}");
    assert!(
        both[0].contains("try 33") && both[0].contains("it didn't say"),
        "{both:?}"
    );
    assert!(
        both[1].contains("try 33") && both[1].contains("the wire wasn't back"),
        "{both:?}"
    );
    let told = held(&good_said(), &two).unwrap_err();
    assert!(
        told.contains("it didn't say") && told.contains("the wire wasn't back"),
        "{told}"
    );
    // One whose time is wrong says that alone.
    (two.tries[32].since, two.tries[32].off) = (Since::Lit, NEVER);
    assert_eq!(wrong(&two).len(), 1);
    // One that ended at its first start, with a light on, has no try: it says why, and nothing
    // is taken from nothing.
    let mut first = good();
    (first.starts, first.wrong) = (0, Some(Early::StillLit));
    let [says] = &wrong(&first)[..] else {
        panic!("{:?}", wrong(&first));
    };
    assert!(says.starts_with("it ended early, in its try 0: "), "{says}");
    assert!(
        lines(&first)
            .last()
            .unwrap()
            .starts_with("NOT AS PLANNED: ")
    );
    // One that ended early says why and in which try, and that try is held to nothing more.
    let mut early = good();
    (early.starts, early.wrong) = (12, Some(Early::Relit));
    early.tries[11].off = NEVER;
    let says = "it ended early, in its try 12: a light came on again after both had gone off";
    assert_eq!(wrong(&early), [says]);
    assert!(
        lines(&early)
            .iter()
            .any(|line| line.starts_with("the guard stood still: 1 of 1 "))
    );
    early.wrong = Some(Early::Dark);
    early.saw.open = true;
    let [says, saw] = &wrong(&early)[..] else {
        panic!("what it saw is said too");
    };
    assert!(
        says.ends_with("the lights never both came on") && saw.contains("wire"),
        "{saw}"
    );
}

/// Each kind has its own words on the screen, and any other is said to be wrong.
#[test]
fn what_the_screen_says_of_the_brain_s_side_is_held_to_the_plan() {
    assert_eq!(wrong_said(&good_said()), [""; 0]);
    assert!(held(&good_said(), &good()).is_ok());
    let all = [
        "the panel stood still",
        "the app asked for nothing more",
        "it was unplugged",
        "the machine stopped answering",
        "the brain and the machine lost touch",
        "it won't start: reset its stop button or relay",
    ];
    for (which, what) in [
        (3, What::Panel),
        (13, What::Guard),
        (23, What::Both),
        (31, What::Pulled),
    ] {
        assert_eq!(What::of(which as u32), Some(what));
        for why in all {
            let mut seen = good_said();
            seen.whys[which] = why.to_owned();
            let wrong = wrong_said(&seen);
            assert_eq!(wrong.is_empty(), what.may_say().contains(&why), "{wrong:?}");
            assert!(wrong.len() <= 1 && wrong.iter().all(|w| w.contains(why)));
            assert_eq!(held(&seen, &good()).is_ok(), wrong.is_empty());
        }
    }
    // With both still, whichever of the two the guard finds first when it goes on.
    assert_eq!(What::Both.may_say().len(), 2);
    type Change = fn(&mut Worked);
    let changes: [(&str, Change); 4] = [
        ("32 runs", |s| drop(s.whys.pop())),
        ("no longest turns", |s| s.longest = None),
        ("took too long", |s| s.longest = Some([2_000, 3_000])),
        ("took too long", |s| s.longest = Some([500, 6_000])),
    ];
    for (why, change) in changes {
        let mut seen = good_said();
        change(&mut seen);
        let wrong = wrong_said(&seen);
        assert_eq!(wrong.len(), 1, "{why}: {wrong:?}");
        assert!(wrong[0].contains(why), "{why}: {wrong:?}");
        assert!(held(&seen, &good()).unwrap_err().contains(why));
    }
}
