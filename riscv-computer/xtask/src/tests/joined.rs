//! The trial of the machine's end through the board's brain (`crate::joined`), tried whole: the
//! brain's own parts on a pretend board ([`super::line`]), the wires bit by bit ([`super::wires`]),
//! and at their other end the trial's own program on the made-up chip that its own tests have,
//! which fails and starts again as the real one is to. The build tool finds the wires right, has
//! the Pico begin, presses the keys by what the screen says, and reads what the Pico found.
//!
//! It goes by the pretend board's clock, a bit on the wire at a time, so how fast this computer is
//! changes nothing. No chip and no seL4 is in it.

use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use tentzhen_controller_trial::made_up::{GOOD, Make, Pico, START, TURN, memory};
use tentzhen_controller_trial::{Between, Fails, Found, Leaves, Next, TIMES};
use tentzhen_line_adapter::{self as adapter, Usb};

use super::line::{Board, Left, With};
use super::log_in;
use super::trial::good as good_found;
use super::wires::{Its, Wrong};
use crate::adapter::Asking;
use crate::guard::Conversation;
use crate::joined::{Worked, held, may_say, played, wrong};
use crate::trial::ask;
use crate::{Kernel, Result, uimage};

/// In ticks of the line's, 1,500,000 a second: a turn of the program's, and a start of the chip's.
const A_TURN: u64 = TURN * 3 / 2_000;
const A_START: u64 = START * 3 / 2_000;

/// The Pico, at its end of the wires.
pub(super) struct Trying {
    pico: Pico,
    does: Does,
    /// Which of its own two wires is off while it doesn't run the trial.
    off: [bool; 2],
    /// How the chip is once it runs with the board.
    then: Make,
    /// How long it has had nothing to do for, in ticks.
    owed: u64,
    /// Whether its ports are there, and the second one for when they are again.
    there: Arc<AtomicBool>,
    again: Option<UnixStream>,
    hand: Hand,
}

/// A hand on the plug's wire, which does what it is told a while after.
pub(super) struct Hand {
    /// Whether it was told to have the wire out.
    pub(super) told: Arc<AtomicBool>,
    /// How long it takes, in ticks, and for how long it has known.
    pub(super) slow: u64,
    known: u64,
    out: bool,
}

impl Hand {
    pub(super) fn new(told: Arc<AtomicBool>, slow: u64) -> Self {
        Self {
            told,
            slow,
            known: 0,
            out: false,
        }
    }

    /// So many ticks go by. Whether the wire is out now, if that has changed.
    fn goes(&mut self, ticks: u64) -> Option<bool> {
        if self.told.load(Ordering::SeqCst) == self.out {
            self.known = 0;
            return None;
        }
        self.known += ticks;
        (self.known >= self.slow).then(|| {
            (self.out, self.known) = (!self.out, 0);
            self.out
        })
    }
}

/// Everything about a Pico at its end of the wires that a test chooses.
pub(super) struct Has {
    pub(super) pico: Pico,
    /// Which of its own two wires is off while it doesn't run the trial.
    pub(super) off: [bool; 2],
    /// How the chip is once it runs with the board.
    pub(super) then: Make,
    pub(super) there: Arc<AtomicBool>,
    pub(super) again: UnixStream,
    pub(super) hand: Hand,
}

enum Does {
    Between(Box<Between>),
    Runs,
    /// The chip starts.
    Starts,
}

/// The line, as the controller has it.
struct Line(Its);

impl tentzhen_controller::Line for Line {
    fn take(&mut self, into: &mut [u8]) -> usize {
        adapter::Line::take(&mut self.0, into).0
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        adapter::Line::give(&mut self.0, bytes)
    }
}

impl Trying {
    /// A Pico between two runs, whose ports are there.
    pub(super) fn new(has: Has) -> Self {
        Self {
            does: Does::Between(Box::new(Between::new(has.pico.kept))),
            pico: has.pico,
            off: has.off,
            then: has.then,
            owed: 0,
            there: has.there,
            again: Some(has.again),
            hand: has.hand,
        }
    }

    /// So many ticks go by. When its ports go it gives the second one that is there after.
    pub(super) fn goes(
        &mut self,
        ticks: u64,
        its: &Its,
        port: &mut impl Usb,
        words: &mut impl Usb,
    ) -> Option<UnixStream> {
        self.owed += ticks;
        if let Some(out) = self.hand.goes(ticks) {
            self.pico.world.pulls(out);
        }
        match &mut self.does {
            Does::Between(between) => {
                self.owed = 0;
                let (mut wire, mut chip) = (its.clone(), its.clone());
                let kept = self.pico.kept;
                let next = between.turn(kept, &mut wire, port, words, &mut chip, self.off);
                if next == Next::Again {
                    self.there.store(false, Ordering::SeqCst);
                    self.pico.world.make = self.then;
                    self.does = Does::Starts;
                    its.goes(true);
                    return self.again.take();
                }
            }
            Does::Runs => {
                while self.owed >= A_TURN {
                    self.owed -= A_TURN;
                    if self.pico.turn(&mut Line(its.clone())) {
                        self.does = Does::Starts;
                        its.goes(true);
                        break;
                    }
                }
            }
            Does::Starts if self.owed < A_START => {}
            Does::Starts => {
                self.owed = 0;
                its.goes(false);
                self.does = if self.pico.starts() {
                    Does::Runs
                } else {
                    self.there.store(true, Ordering::SeqCst);
                    Does::Between(Box::new(Between::new(self.pico.kept)))
                };
            }
        }
        None
    }

    /// For how many ticks it does nothing.
    pub(super) fn skips(&self) -> u64 {
        match &self.does {
            Does::Between(_) => u64::MAX,
            Does::Runs => A_TURN.saturating_sub(self.owed),
            Does::Starts => A_START.saturating_sub(self.owed),
        }
    }
}

/// What is wrong, if anything is, with either end.
#[derive(Clone, Copy)]
struct Try {
    name: &'static str,
    with: With,
    /// How the chip is when it runs by itself, and with the board.
    make: Make,
    then: Make,
    off: [bool; 2],
    /// What the Pico tells at the end is of a run by itself.
    tells_alone: bool,
    /// It has had a run with the board too, in which nobody pressed a key.
    had: bool,
}

const RIGHT: Try = Try {
    name: "right",
    with: With::Nothing,
    make: GOOD,
    then: GOOD,
    off: [false; 2],
    tells_alone: false,
    had: false,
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
/// it says of the Pico's last run comes after what is left.
fn ran(this: Try) -> (Result<Vec<String>>, Left, Vec<String>) {
    let mut pico = Pico::new(memory(), this.make, false);
    for again in [false, true] {
        if again && !this.had {
            break;
        }
        if again {
            pico.kept.again(true);
        }
        while pico.starts() {
            while !pico.turn(&mut Nobody) {}
        }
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
    let (its_there, its_over) = (there.clone(), over.clone());
    let pretend = move || {
        let pico = Trying::new(Has {
            pico,
            off: this.off,
            then: this.then,
            there: its_there,
            again: its_again,
            // Nobody touches the wire.
            hand: Hand::new(Arc::default(), 0),
        });
        let board = Board {
            with: this.with,
            stands: false,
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
    let dir: PathBuf = log_in(&format!("joined_{}", this.name));
    let on = |stream: UnixStream, log: &str| {
        let to = stream.try_clone().unwrap();
        Conversation::over(None, to, stream, Kernel::Verified, dir.with_file_name(log))
    };
    let asking = Asking {
        line: on(line, "line.raw"),
        words: on(words, "words.raw"),
    };
    let mut again = on(again, "again.raw");
    let its_look = || {
        let there = there.load(Ordering::SeqCst);
        let mut found = there.then(|| ask(&mut again));
        if let Some(Ok(found)) = &mut found {
            found.far &= !this.tells_alone;
        }
        found
    };
    let screen = Box::new(move |came| {
        let (says, said) = channel();
        look.send((came, says)).expect("the board is there");
        said.recv().expect("the board goes on")
    });
    let port = on(board, "brain-controller.raw");
    let mut said = Vec::new();
    let went = played(
        port,
        asking,
        image,
        0xa5,
        (screen, Duration::ZERO),
        its_look,
        |now| said.push(now.to_owned()),
    );
    over.store(true, Ordering::Relaxed);
    // What the Pico said when it was asked is kept as a file, as it came.
    if went.is_ok() {
        let kept = std::fs::read_to_string(dir.with_file_name("again.raw")).unwrap();
        assert!(kept.ends_with("end\r\n") && kept.len() > 100, "{kept}");
    }
    (went, pretend.join().unwrap(), said)
}

/// All of it is as the plan has it, with the program stopped by the crystal or going on without it,
/// and with the wire to the board high or low while the chip starts and drives none. A wire that is
/// off for a moment right before a key would have been pressed is waited for. What the Pico found
/// in its last run is said first, and only one by itself that ended early is a reason to stop.
///
/// The Pico's own times are held to what was so by its own tests. Here it is held that each failure
/// is told on the brain's screen, by the reason that is its own, and that a key started each run.
#[test]
fn a_controller_s_trial_goes_through_the_board_s_brain() {
    std::thread::scope(|all| {
        let on = Make { alone: 5, ..GOOD };
        let lazy = Make { lazy: 5, ..GOOD };
        // As the Pico's program is: the crystal's is left out, here on a chip that would go no
        // further once its crystal had stopped.
        let out = Make {
            leaves: Leaves::one(Fails::Crystal),
            stays: true,
            alone: 0,
            ..GOOD
        };
        let all_right = "all of it is as the plan has it";
        for (name, make, then, with, had, before) in [
            ("stops", GOOD, GOOD, With::Nothing, false, all_right),
            ("left_out", out, out, With::Nothing, false, all_right),
            (
                "goes_on",
                on,
                on,
                With::Wires(Wrong::LowWhileGone),
                false,
                all_right,
            ),
            ("loose", on, on, With::Loose(3), false, all_right),
            // The second try with the board, after one in which nobody pressed a key.
            (
                "again",
                GOOD,
                GOOD,
                With::Nothing,
                true,
                "it ended early: the lights never both came on",
            ),
            // A chip that wasn't right by itself is told of, and tried all the same.
            (
                "was_lazy",
                lazy,
                GOOD,
                With::Nothing,
                false,
                "the program hung: a light may have been on for",
            ),
        ] {
            all.spawn(move || {
                let (went, left, said) = ran(Try {
                    name,
                    with,
                    make,
                    then,
                    had,
                    ..RIGHT
                });
                let went = went.unwrap();
                assert_eq!(said[0], "what the Pico says of its last run:");
                assert!(said.iter().any(|line| line.contains(before)), "{said:#?}");
                let right = said.iter().any(|line| line == all_right);
                assert_eq!(right, before == all_right, "{said:#?}");
                let has = |line: &str| went.iter().filter(|one| *one == line).count();
                let runs = TIMES as usize * then.leaves.tried().count();
                let keys = format!(
                    "a key started each of {runs} runs, and none began in the 700 ms before it"
                );
                // The screen's word of the crystal's and the Pico's, or the Pico's alone.
                let crystal = |line: &&String| line.starts_with("the crystal stopped: ");
                let crystal = went.iter().filter(crystal).count();
                let left_out = "the crystal stopped: left out: held with its crystal stopped, a \
                                Pico told nothing more";
                match name {
                    "left_out" => assert_eq!((runs, crystal, has(left_out)), (80, 1, 1)),
                    _ => assert_eq!((runs, crystal, has(left_out)), (90, 2, 0)),
                }
                for once in [
                    keys.as_str(),
                    "the plug was pulled: the screen said \"it was unplugged\" 10 times",
                    "the line was cut: the screen said \"the machine stopped answering\" 10 times",
                    "the watchdog was off: the screen said \"the machine has a fault\" 10 times",
                    "the ring stopped: the screen said \"the machine has a fault\" 10 times",
                ] {
                    assert_eq!(has(once), 1, "{once}: {went:#?}");
                }
                assert_eq!(went.last().unwrap(), "all of it is as the plan has it");
                assert_eq!(left.number, Some(0xa500_0000));
                assert!(left.typed.last().unwrap().starts_with("bootm"));
                // The two and a half minutes that the command's words have, or less by a ninth.
                let took = left.took.as_secs();
                let within = if runs == 90 { 130..170 } else { 115..152 };
                assert!(within.contains(&took), "{name}: {took} s");
            });
        }
    });
}

/// Nothing is started if the image in RAM is another, if a wire isn't right, if one of the Pico's
/// own two is off, or if its run by itself ended early.
#[test]
fn a_controller_s_trial_with_a_wire_off_starts_no_brain() {
    let refused = |this: Try, why: &str, stays: bool| {
        let (went, left, _) = ran(this);
        let e = went.unwrap_err();
        assert!(e.contains(why), "{why}: {e}");
        assert_eq!(e.contains("stays on until it is reset"), stays, "{e}");
        assert!(!left.typed.iter().any(|line| line.starts_with("bootm")));
        assert_eq!(left.number, None);
    };
    let dead = Make { dead: true, ..GOOD };
    let unplugged = Make {
        unplugged: true,
        ..GOOD
    };
    let row = "the Pico doesn't begin: the lights' shared row, at GP11 (pin 15), goes to no ground";
    std::thread::scope(|all| {
        for (name, with, make, off, why, stays) in [
            (
                "another_image",
                With::AnotherImage,
                GOOD,
                [false; 2],
                "nothing was started",
                false,
            ),
            (
                "never_waits",
                With::Wires(Wrong::NeverWaits),
                GOOD,
                [false; 2],
                "the adapter sent all the same",
                false,
            ),
            ("row_off", With::Nothing, GOOD, [false, true], row, true),
            (
                "dead",
                With::Nothing,
                dead,
                [false; 2],
                "ended early: the lights never both came on",
                false,
            ),
            (
                "waits",
                With::Nothing,
                unplugged,
                [true, false],
                "ended early: the lights never came on, and a wire that they need goes to no ground",
                false,
            ),
        ] {
            let this = Try {
                name,
                with,
                make,
                off,
                ..RIGHT
            };
            all.spawn(move || refused(this, why, stays));
        }
    });
}

/// What isn't as the plan has it is said, by the brain's screen or by the Pico, and both are asked
/// whichever it was.
#[test]
fn a_controller_s_trial_that_goes_wrong_with_the_brain_says_where() {
    let lazy = Make { lazy: 5, ..GOOD };
    let dead = Make { dead: true, ..GOOD };
    let restarts = Make {
        restarts: Some((Fails::Silent, 20_000_000)),
        ..GOOD
    };
    let flickers = Make {
        flickers: true,
        ..GOOD
    };
    let never = "it ended early: the lights never both came on";
    let early = "it ended early: the chip started again where it shouldn't have";
    let relit = "it ended early: a light came on again after both had gone off";
    std::thread::scope(|all| {
        for (name, with, then, tells_alone, says) in [
            (
                "lazy",
                With::Nothing,
                lazy,
                false,
                ["the program hung: a light may have been on for", ""],
            ),
            (
                "tells_alone",
                With::Nothing,
                GOOD,
                true,
                ["what the Pico told is of a run without the board", ""],
            ),
            // The other pin is on, and the brain has no way to know.
            (
                "one_light",
                With::Nothing,
                dead,
                false,
                ["run 1 of 90: ", never],
            ),
            (
                "another_key",
                With::AnotherKey(5),
                GOOD,
                false,
                ["run 5 of 90: it began, and nobody pressed a key", ""],
            ),
            (
                "restarts",
                With::Nothing,
                restarts,
                false,
                ["run 52 of 90: ", early],
            ),
            (
                "flickers",
                With::Nothing,
                flickers,
                false,
                ["run 42 of 90: ", relit],
            ),
        ] {
            let this = Try {
                name,
                with,
                then,
                tells_alone,
                ..RIGHT
            };
            all.spawn(move || {
                let (went, left, _) = ran(this);
                let e = went.unwrap_err();
                for says in says {
                    assert!(e.contains(says), "{name}: {says}: {e}");
                }
                assert!(e.contains("stays on until it is reset"), "{name}: {e}");
                assert!(left.number.is_some());
            });
        }
    });
}

/// Each kind of failure has its own words on the screen, and any other is said to be wrong.
#[test]
fn what_the_brain_s_screen_says_of_a_trial_is_held_to_the_plan() {
    let good = || Worked {
        whys: Fails::ALL
            .into_iter()
            .flat_map(|what| vec![may_say(what)[0].to_owned(); TIMES as usize])
            .collect(),
        longest: Some([500, 3_000]),
        line: Some([2, 1]),
    };
    assert_eq!(wrong(&good(), Leaves::NOTHING), [""; 0]);
    let all = [
        "it was unplugged",
        "the machine has a fault",
        "the machine stopped answering",
        "the brain and the machine lost touch",
        "you pressed a key",
    ];
    for (which, what) in Fails::ALL.into_iter().enumerate() {
        // The program is what goes on and tells of these, so there is one answer to each.
        let one = matches!(
            what,
            Fails::Plug | Fails::Silent | Fails::Watchdog | Fails::Ring
        );
        assert_eq!(may_say(what).len(), if one { 1 } else { 2 });
        for why in all {
            let mut seen = good();
            seen.whys[10 * which + 7] = why.to_owned();
            let wrong = wrong(&seen, Leaves::NOTHING);
            assert_eq!(wrong.is_empty(), may_say(what).contains(&why), "{wrong:?}");
            assert!(wrong.len() <= 1 && wrong.iter().all(|w| w.contains(why)));
        }
    }
    type Change = fn(&mut Worked);
    let changes: [(&str, Change); 4] = [
        ("89 runs", |s| drop(s.whys.pop())),
        ("no longest turns", |s| s.longest = None),
        ("took too long", |s| s.longest = Some([2_000, 3_000])),
        ("took too long", |s| s.longest = Some([500, 6_000])),
    ];
    for (why, change) in changes {
        let mut seen = good();
        change(&mut seen);
        let wrong = wrong(&seen, Leaves::NOTHING);
        assert_eq!(wrong.len(), 1, "{why}: {wrong:?}");
        assert!(wrong[0].contains(why), "{why}: {wrong:?}");
        assert!(held(&seen, &far()).unwrap_err().contains(why));
    }

    // With the crystal's left out there are 80 runs, and the last ten are the ring's.
    let leaves = Leaves::one(Fails::Crystal);
    let mut fewer = good();
    fewer.whys.drain(70..80);
    assert_eq!(wrong(&fewer, leaves), [""; 0]);
    let whole = wrong(&good(), leaves);
    assert_eq!(whole[0], "there were 90 runs and not 80");
    fewer.whys[75] = "the machine stopped answering".to_owned();
    assert_eq!(
        wrong(&fewer, leaves),
        ["the ring stopped: the screen said \"the machine stopped answering\" 1 times"]
    );

    // Both ends are held, each whatever the other says.
    assert!(held(&good(), &far()).is_ok());
    let late = Found {
        starts: 89,
        ..far()
    };
    let e = held(&good(), &late).unwrap_err();
    assert!(e.contains("started 89 times"), "{e}");
    let e = held(&good(), &good_found()).unwrap_err();
    assert!(e.contains("of a run without the board"), "{e}");
}

/// As the plan has it, with the board's brain.
fn far() -> Found {
    Found {
        far: true,
        ..good_found()
    }
}
