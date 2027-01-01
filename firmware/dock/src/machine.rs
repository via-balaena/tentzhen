//! The machine's end of the dock: when the machine may move. It moves only inside a **run**, on
//! a target of that run, and nothing but a brain's Start begins one.
//!
//! - **It powers up stopped,** with no run and no talk. A **talk** is what a Who begins and a
//!   Hello answers. It has two numbers, the brain's and one of the machine's own, and the machine
//!   gives a new one to each. A message of another talk is refused.
//! - **Any stop ends the run:** a Stop, whatever its numbers or its count; a target whose time
//!   runs out, or a start's before a target came; the stop button; the dock's one wire, open for
//!   however short a time; a fault; a new Who; and a clock that goes back.
//! - **Each of them ends the talk too,** with a run on or not, and so does the button when it is
//!   let go, the wire when it closes and a fault when it clears. So a Start that was on its way
//!   when one came is refused when it arrives. The brain has to ask who the machine is again, and
//!   only a Start sent after that begins a run.
//! - **A message is heard once.** Its count has to be past the last one heard in its talk.
//! - **It keeps its own limits.** A target past one, or not for everything the machine can move
//!   or switch, is refused, and the last target goes on until its time runs out.
//!
//! **Stopping may take more than standing still.** A machine that presses on something, or holds it,
//! has to let go of it, by itself and in its own order, and that is a movement outside a run. No
//! message asks for it and none can change its order, though one may make it quicker. While it goes
//! on the machine says it is not `still`, so the brain goes on saying Stop, and no Start is taken
//! until it is done. [`End::ended`] says what ended the run, for a machine that lets go gently when
//! a target only ran out.
//!
//! What it asks of the controller that runs it, which nothing here can check, is on [`Sees`] and
//! [`End::new`]. The stop button cuts the motors' power by itself; this only learns of it.

use crate::{Aims, Answer, Does, Ended, Head, Message, Readings, Said, Things};

/// What the controller sees of its machine now. `button`, `open` and `fault` are to be set if they
/// were so at any moment since the last [`Sees`], however short, so the controller has to catch
/// what it could miss between two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sees {
    /// Milliseconds, on a clock that goes on, at its rate, and doesn't go back. A target's time
    /// is up by this clock alone, so if it stands still the last target drives for ever, with this
    /// program running as it should: what cuts the motors then has to run off another clock.
    pub now: u64,
    /// The stop button is in.
    pub button: bool,
    /// The dock's one wire is open.
    pub open: bool,
    /// A fault, by the machine's own number for it, or 0.
    pub fault: u16,
    /// The machine has stopped, by its own meaning of it: it coasts, brakes or holds, or has let go.
    pub still: bool,
    pub readings: Readings,
}

/// A talk: the brain's number for it, and the count of the last message heard in it. The
/// machine's number for it is the last one it gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Talk {
    brain: u32,
    count: u32,
}

/// A run: when it ends if no target comes, and the last target, if one has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    until: u64,
    aims: Option<Aims>,
}

/// The machine's end.
#[derive(Clone, Debug)]
pub struct End {
    kind: u16,
    serial: u32,
    longest: u16,
    things: Things,
    /// The last number of its own it gave.
    number: u32,
    /// The clock at the last look.
    last: u64,
    /// Whether the button was in, the wire open or a fault there at the last look.
    held: bool,
    talk: Option<Talk>,
    run: Option<Run>,
    ended: Ended,
}

impl End {
    /// A machine that has just powered up. `number` is to be one that an earlier power-up is not
    /// likely to have begun near: random, or kept and counted where a power cut doesn't lose it.
    /// It is what tells this talk's messages from an old one's. The brain's number doesn't do it,
    /// since an old Who brings back the one it had. `longest` is the longest it lets a start or a target hold, in milliseconds.
    pub const fn new(kind: u16, serial: u32, longest: u16, things: Things, number: u32) -> Self {
        Self {
            kind,
            serial,
            longest,
            things,
            number,
            last: 0,
            held: false,
            talk: None,
            run: None,
            ended: Ended::None,
        }
    }

    /// Looks at the machine and the clock, ends the run if either says so, and gives what to
    /// drive the motors to now. With `None` they are to stop, or to let go by the machine's own
    /// order. The controller calls it every time round, and drives to nothing it was not given this
    /// time.
    pub fn look(&mut self, sees: &Sees) -> Option<&Aims> {
        let held = sees.button || sees.open || sees.fault != 0;
        if held != self.held || sees.now < self.last {
            // It came or it went, or the clock went back: what was sent before is not to count
            // after.
            self.held = held;
            self.talk = None;
        }
        let why = if sees.button {
            Some(Ended::Button)
        } else if sees.open {
            Some(Ended::Wire)
        } else if sees.fault != 0 {
            Some(Ended::Fault)
        } else if sees.now < self.last {
            Some(Ended::Clock)
        } else if self.run.is_some_and(|run| sees.now >= run.until) {
            Some(Ended::RanOut)
        } else {
            None
        };
        self.last = sees.now;
        if let Some(why) = why {
            self.end(why);
        }
        self.run.as_ref()?.aims.as_ref()
    }

    /// What ended the last run.
    pub fn ended(&self) -> Ended {
        self.ended
    }

    /// Whether a run is on, as of the last look or message.
    pub fn runs(&self) -> bool {
        self.run.is_some()
    }

    /// Ends the run, if one is on, and its talk with it.
    fn end(&mut self, why: Ended) {
        if self.run.take().is_some() {
            self.ended = why;
            self.talk = None;
        }
    }

    /// Hears a message, and gives the answer to it, which is the only time the machine speaks.
    /// It looks first ([`End::look`]), so a message that comes after the run's time is up finds
    /// no run.
    pub fn hear(&mut self, sees: &Sees, message: &Message) -> Option<Message> {
        self.look(sees);
        let (head, answer) = match message {
            Message::Who { brain } => {
                self.end(Ended::Asked);
                self.number = self.number.wrapping_add(1);
                self.talk = Some(Talk {
                    brain: *brain,
                    count: 0,
                });
                return Some(Message::Hello {
                    kind: self.kind,
                    serial: self.serial,
                    brain: *brain,
                    machine: self.number,
                    longest: self.longest,
                    things: self.things,
                });
            }
            Message::Stop { head } => {
                self.end(Ended::Stop);
                self.talk = None;
                (head, Answer::Obeyed)
            }
            Message::How { head } => (head, self.of_this_talk(head)),
            Message::Start { head, hold } => (head, self.start(sees, head, *hold)),
            Message::Target { head, hold, aims } => (head, self.target(sees, head, *hold, aims)),
            // A machine's own words, come back down the line.
            Message::Hello { .. } | Message::Status { .. } => return None,
        };
        Some(Message::Status {
            head: Head {
                brain: head.brain,
                machine: self.number,
                kind: self.kind,
                serial: self.serial,
                count: head.count,
            },
            said: Said {
                answer,
                run: self.run.is_some(),
                still: sees.still,
                ended: self.ended,
                fault: sees.fault,
            },
            readings: sees.readings,
        })
    }

    /// Whether a message is for this machine, of the talk that is on, and past the last one heard
    /// in it. If it is all three, it is now the last one heard.
    fn of_this_talk(&mut self, head: &Head) -> Answer {
        if (head.kind, head.serial) != (self.kind, self.serial) {
            return Answer::Machine;
        }
        match &mut self.talk {
            Some(talk) if (head.brain, head.machine) == (talk.brain, self.number) => {
                if head.count <= talk.count {
                    return Answer::Count;
                }
                talk.count = head.count;
                Answer::Obeyed
            }
            _ => Answer::Talk,
        }
    }

    fn start(&mut self, sees: &Sees, head: &Head, hold: u16) -> Answer {
        match self.of_this_talk(head) {
            Answer::Obeyed => {}
            refused => return refused,
        }
        if self.held || !sees.still || self.run.is_some() {
            return Answer::Held;
        }
        let Some(until) = self.until(sees, hold) else {
            return Answer::Limits;
        };
        self.run = Some(Run { until, aims: None });
        Answer::Obeyed
    }

    fn target(&mut self, sees: &Sees, head: &Head, hold: u16, aims: &Aims) -> Answer {
        match self.of_this_talk(head) {
            Answer::Obeyed => {}
            refused => return refused,
        }
        let until = self.until(sees, hold);
        let allowed = allows(&self.things, aims);
        match (&mut self.run, until) {
            (None, _) => Answer::Run,
            (Some(run), Some(until)) if allowed => {
                *run = Run {
                    until,
                    aims: Some(*aims),
                };
                Answer::Obeyed
            }
            _ => Answer::Limits,
        }
    }

    /// When a hold from now ends. `None` when it is none, or past the longest.
    fn until(&self, sees: &Sees, hold: u16) -> Option<u64> {
        if hold == 0 || hold > self.longest {
            return None;
        }
        sees.now.checked_add(u64::from(hold))
    }
}

/// Whether `aims` has one aim for each of the `things` that can be moved or switched, and each is
/// inside that thing's limits.
pub fn allows(things: &Things, aims: &Aims) -> bool {
    let mut aims = aims.list().iter();
    let mut each = true;
    for thing in things.list() {
        if thing.does == Does::Sense {
            continue;
        }
        each &= aims.next().is_some_and(|aim| {
            thing.low <= aim.to && aim.to <= thing.high && aim.fastest <= thing.fastest
        });
    }
    each && aims.next().is_none()
}

/// Checked with Kani, from any state the machine's end can be in: `any_end` gives every one that
/// keeps the one rule [`keeps`] says, and each check shows it kept. So what they show of one look
/// or one message holds after any number of them.
#[cfg(kani)]
mod checks {
    use super::*;
    use crate::THINGS;
    use crate::checks::{any_aims, any_head, any_readings, any_things};

    fn any_sees() -> Sees {
        Sees {
            now: kani::any(),
            button: kani::any(),
            open: kani::any(),
            fault: kani::any(),
            still: kani::any(),
            readings: any_readings(),
        }
    }

    /// There is no run without a talk, and none while the button is in, the wire open or a fault
    /// there.
    fn keeps(end: &End) -> bool {
        end.run.is_none() || (end.talk.is_some() && !end.held)
    }

    fn any_end() -> End {
        any_end_of(THINGS)
    }

    /// Any state whose lists have `most` at the most.
    fn any_end_of(most: usize) -> End {
        let talk = Talk {
            brain: kani::any(),
            count: kani::any(),
        };
        let run = Run {
            until: kani::any(),
            aims: kani::any::<bool>().then(|| any_aims(most)),
        };
        let end = End {
            kind: kani::any(),
            serial: kani::any(),
            longest: kani::any(),
            things: any_things(most),
            number: kani::any(),
            last: kani::any(),
            held: kani::any(),
            talk: kani::any::<bool>().then_some(talk),
            run: kani::any::<bool>().then_some(run),
            ended: Ended::None,
        };
        kani::assume(keeps(&end));
        end
    }

    /// Whether what the machine sees lets a run go on.
    fn clear(end: &End, sees: &Sees) -> bool {
        !sees.button && !sees.open && sees.fault == 0 && sees.now >= end.last
    }

    /// A machine that has powered up has no run, and a look begins none. It gives something to
    /// drive only in a run that was on, with its button out, its wire closed and no fault, on a
    /// clock that did not go back, before the run's time is up, and that is the run's own target.
    #[kani::proof]
    fn a_look_drives_only_in_a_run_that_was_on() {
        let new = End::new(
            kani::any(),
            kani::any(),
            kani::any(),
            any_things(THINGS),
            kani::any(),
        );
        assert!(new.run.is_none() && keeps(&new));
        let (mut end, sees) = (any_end(), any_sees());
        let before = end.clone();
        let drives = end.look(&sees).is_some();
        assert!(keeps(&end));
        match (&before.run, &end.run) {
            (Some(was), Some(is)) => {
                assert!(clear(&before, &sees) && sees.now < was.until);
                assert!(was == is && drives == was.aims.is_some());
                kani::cover!(drives);
            }
            (_, None) => assert!(!drives),
            (None, Some(_)) => unreachable!(),
        }
        let held = sees.button || sees.open || sees.fault != 0;
        assert!(end.held == held && end.last == sees.now);
        let over = before.run.is_some() && end.run.is_none();
        if over || held != before.held || sees.now < before.last {
            assert!(end.talk.is_none());
        } else {
            assert!(end.talk == before.talk);
        }
        kani::cover!(before.run.is_some() && !drives);
        kani::cover!(before.run.is_none() && end.talk.is_some());
    }

    /// After a Stop, whatever its head says, there is no run and no talk, and nothing to drive.
    #[kani::proof]
    fn a_stop_always_ends_the_run() {
        let (mut end, sees) = (any_end(), any_sees());
        kani::cover!(end.run.is_some());
        let answer = end.hear(&sees, &Message::Stop { head: any_head() });
        assert!(end.run.is_none() && end.talk.is_none());
        let Some(Message::Status { said, .. }) = answer else {
            unreachable!();
        };
        assert!(said.answer == Answer::Obeyed && !said.run);
        assert!(end.look(&sees).is_none());
    }

    /// Whether a message is for this machine, of its talk, and past the last heard in it.
    fn of_the_talk(end: &End, head: &Head) -> bool {
        (head.kind, head.serial, head.machine) == (end.kind, end.serial, end.number)
            && end
                .talk
                .is_some_and(|t| t.brain == head.brain && t.count < head.count)
    }

    /// A Start begins a run only when it is of this machine's talk and new in it, with nothing
    /// held, the machine stopped, and no run on; and the run has no target yet.
    #[kani::proof]
    fn a_start_begins_a_run_only_in_this_talk_with_nothing_held() {
        let (mut end, sees, head, hold) = (any_end(), any_sees(), any_head(), kani::any());
        let before = end.clone();
        end.hear(&sees, &Message::Start { head, hold });
        assert!(keeps(&end));
        match (&before.run, &end.run) {
            (None, Some(run)) => {
                assert!(of_the_talk(&before, &head) && !before.held);
                assert!(clear(&before, &sees) && sees.still);
                assert!(run.aims.is_none() && run.until == sees.now + u64::from(hold));
                assert!(0 < hold && hold <= end.longest);
                kani::cover!();
            }
            // One that is on goes on as it was, unless the look before the hearing ended it.
            (Some(was), Some(is)) => {
                assert!(was == is);
                kani::cover!();
            }
            (Some(was), None) => assert!(!clear(&before, &sees) || sees.now >= was.until),
            (None, None) => {}
        }
    }

    /// A How begins no run and changes none, and after a Who there is none.
    #[kani::proof]
    fn a_question_begins_no_run() {
        let (mut end, sees, head) = (any_end(), any_sees(), any_head());
        let before = end.clone();
        end.hear(&sees, &Message::How { head });
        assert!(keeps(&end) && (end.run.is_none() || end.run == before.run));
        kani::cover!(end.run.is_some());
        end.hear(&sees, &Message::Who { brain: kani::any() });
        assert!(keeps(&end) && end.run.is_none());
    }

    /// What only a machine says, a Hello and then a Status, does to it what a look does and no
    /// more.
    #[kani::proof]
    fn a_machine_s_own_words_are_only_a_look() {
        let (mut end, sees) = (any_end(), any_sees());
        let mut looked = end.clone();
        looked.look(&sees);
        let hello = Message::Hello {
            kind: kani::any(),
            serial: kani::any(),
            brain: kani::any(),
            machine: kani::any(),
            longest: kani::any(),
            things: Things::of(&[]).unwrap(),
        };
        assert!(end.hear(&sees, &hello).is_none());
        let status = Message::Status {
            head: any_head(),
            said: Said {
                answer: Answer::Obeyed,
                run: kani::any(),
                still: kani::any(),
                ended: Ended::None,
                fault: kani::any(),
            },
            readings: Readings::of(&[]).unwrap(),
        };
        assert!(end.hear(&sees, &status).is_none());
        assert!(end.run == looked.run && end.talk == looked.talk);
        assert!(end.held == looked.held && end.number == looked.number && keeps(&end));
        kani::cover!(end.run.is_some());
    }

    /// Whether two runs are alike in their time, how many aims they have, and the aim at one place.
    /// Asked of any place, it is asked of them all, with no list gone along.
    fn alike(one: &Run, other: &Run, at: usize) -> bool {
        one.until == other.until
            && match (&one.aims, &other.aims) {
                (None, None) => true,
                (Some(one), Some(other)) => {
                    one.count == other.count && one.all[at] == other.all[at]
                }
                _ => false,
            }
    }

    /// A target begins no run. It changes one only when it is of this machine's talk and new in it,
    /// with its aims inside the machine's limits and its hold no longer than the longest, and then
    /// the run is that target, for that long from now. Every list has eight at the most: with
    /// [`THINGS`] it had not ended in nine minutes, and with sixteen it read 15.6 GB of memory. A test
    /// has a machine of [`THINGS`]
    /// (`each_of_as_many_things_as_there_can_be_is_held_to_its_own_limits`).
    #[kani::proof]
    #[kani::unwind(10)]
    fn a_target_changes_only_a_run_that_is_on() {
        let (mut end, sees, head) = (any_end_of(8), any_sees(), any_head());
        let (hold, aims) = (kani::any(), any_aims(8));
        let before = end.clone();
        end.hear(&sees, &Message::Target { head, hold, aims });
        assert!(keeps(&end));
        assert!(before.run.is_some() || end.run.is_none());
        let place = || kani::any_where(|&at| at < THINGS);
        if let (Some(was), Some(is)) = (&before.run, &end.run) {
            assert!(clear(&before, &sees) && sees.now < was.until);
            if !alike(was, is, place()) {
                assert!(of_the_talk(&before, &head));
                assert!(0 < hold && hold <= end.longest);
                let asked = Run {
                    until: sees.now + u64::from(hold),
                    aims: Some(aims),
                };
                assert!(alike(is, &asked, place()));
                assert!(allows(&end.things, &aims));
                kani::cover!();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Aim, Thing, Unit};

    const THINGS: [Thing; 4] = [
        Thing {
            does: Does::Move,
            unit: Unit::Micrometre,
            low: -100,
            high: 200,
            fastest: 50,
        },
        Thing {
            does: Does::Sense,
            unit: Unit::MilliCelsius,
            low: 0,
            high: 0,
            fastest: 0,
        },
        Thing {
            does: Does::Switch,
            unit: Unit::One,
            low: 0,
            high: 1,
            fastest: 0,
        },
        Thing {
            does: Does::Sense,
            unit: Unit::One,
            low: 0,
            high: 0,
            fastest: 0,
        },
    ];
    const LONGEST: u16 = 1000;
    const BRAIN: u32 = 70;

    fn machine() -> End {
        End::new(1, 2, LONGEST, Things::of(&THINGS).unwrap(), 50)
    }

    fn at(now: u64) -> Sees {
        Sees {
            now,
            button: false,
            open: false,
            fault: 0,
            still: true,
            readings: Readings::of(&[1, 2, 3, 4]).unwrap(),
        }
    }

    fn aims(to: i32) -> Aims {
        Aims::of(&[Aim { to, fastest: 50 }, Aim { to: 1, fastest: 0 }]).unwrap()
    }

    fn head(count: u32) -> Head {
        Head {
            brain: BRAIN,
            machine: 51,
            kind: 1,
            serial: 2,
            count,
        }
    }

    fn start(count: u32, hold: u16) -> Message {
        let head = head(count);
        Message::Start { head, hold }
    }

    fn target(count: u32, hold: u16, to: i32) -> Message {
        let (head, aims) = (head(count), aims(to));
        Message::Target { head, hold, aims }
    }

    /// The answer to a message, with whether a run is on and what ended the last one.
    fn said(end: &mut End, sees: &Sees, message: &Message) -> (Answer, bool, Ended) {
        match end.hear(sees, message) {
            Some(Message::Status { said, .. }) => (said.answer, said.run, said.ended),
            other => panic!("{other:?}"),
        }
    }

    /// A machine asked who it is at 0, started at 10 and told where to be at 20 for 100 ms.
    fn moving() -> End {
        let mut end = machine();
        end.hear(&at(0), &Message::Who { brain: BRAIN });
        let on = (Answer::Obeyed, true, Ended::None);
        assert_eq!(said(&mut end, &at(10), &start(1, 500)), on);
        assert_eq!(end.look(&at(10)), None, "started, and no target yet");
        assert_eq!(said(&mut end, &at(20), &target(2, 100, 7)), on);
        assert_eq!(end.look(&at(20)), Some(&aims(7)));
        end
    }

    #[test]
    fn a_machine_powers_up_stopped_and_moves_only_when_started() {
        let mut end = machine();
        assert_eq!(end.look(&at(0)), None);
        for message in [start(1, 500), target(2, 100, 7)] {
            let refused = (Answer::Talk, false, Ended::None);
            assert_eq!(said(&mut end, &at(0), &message), refused);
        }
        let hello = end.hear(&at(0), &Message::Who { brain: BRAIN });
        let things = Things::of(&THINGS).unwrap();
        let expected = Message::Hello {
            kind: 1,
            serial: 2,
            brain: BRAIN,
            machine: 51,
            longest: LONGEST,
            things,
        };
        assert_eq!(hello, Some(expected));
        // A target with no start before it.
        let refused = (Answer::Run, false, Ended::None);
        assert_eq!(said(&mut end, &at(0), &target(1, 100, 7)), refused);
        assert_eq!(end.look(&at(0)), None);
        moving();
    }

    /// The answer says which message it is to, by its count and its brain's number, and the rest
    /// is this machine's: who it is, and what it sees.
    #[test]
    fn an_answer_is_this_machine_s_own() {
        let mut end = moving();
        let other = Head {
            brain: 1,
            machine: 2,
            kind: 3,
            serial: 4,
            count: 5,
        };
        let sees = Sees {
            still: false,
            ..at(30)
        };
        let answer = end.hear(&sees, &Message::How { head: other }).unwrap();
        let expected = Message::Status {
            head: Head {
                brain: 1,
                machine: 51,
                kind: 1,
                serial: 2,
                count: 5,
            },
            said: Said {
                answer: Answer::Machine,
                run: true,
                still: false,
                ended: Ended::None,
                fault: 0,
            },
            readings: sees.readings,
        };
        assert_eq!(answer, expected);
        // Its own words, come back, it doesn't answer, and goes on.
        let hello = machine().hear(&at(0), &Message::Who { brain: BRAIN });
        for own in [answer, hello.unwrap()] {
            assert_eq!(end.hear(&sees, &own), None);
            assert_eq!(end.look(&sees), Some(&aims(7)));
        }
    }

    /// Each thing that ends a run ends it at once. After it no target and no start of that talk is
    /// obeyed, with the machine as it was before; a new Who and a new Start begin another.
    #[test]
    fn every_stop_ends_the_run_and_only_a_new_start_begins_another() {
        type Stop = (Ended, fn(&mut End));
        let stops: [Stop; 7] = [
            (Ended::Button, |end| {
                let sees = Sees {
                    button: true,
                    ..at(30)
                };
                assert_eq!(end.look(&sees), None);
            }),
            (Ended::Wire, |end| {
                let sees = Sees {
                    open: true,
                    ..at(30)
                };
                assert_eq!(end.look(&sees), None);
            }),
            (Ended::Fault, |end| {
                let sees = Sees { fault: 9, ..at(30) };
                assert_eq!(end.look(&sees), None);
            }),
            (Ended::RanOut, |end| {
                assert!(end.look(&at(119)).is_some(), "until its last millisecond");
                assert_eq!(end.look(&at(120)), None);
            }),
            (Ended::Clock, |end| assert_eq!(end.look(&at(19)), None)),
            (Ended::Stop, |end| {
                let stop = Message::Stop { head: head(3) };
                let stopped = (Answer::Obeyed, false, Ended::Stop);
                assert_eq!(said(end, &at(30), &stop), stopped);
            }),
            (Ended::Asked, |end| {
                end.hear(&at(30), &Message::Who { brain: BRAIN });
            }),
        ];
        for (why, stop) in stops {
            let mut end = moving();
            stop(&mut end);
            assert_eq!(end.look(&at(200)), None, "{why:?}");
            assert_eq!(end.ended(), why);
            for message in [target(10, 100, 8), start(11, 500), target(12, 100, 8)] {
                let refused = (Answer::Talk, false, why);
                assert_eq!(said(&mut end, &at(200), &message), refused, "{why:?}");
                assert_eq!(end.look(&at(200)), None, "{why:?}");
            }
            let hello = end.hear(&at(210), &Message::Who { brain: 71 });
            let Some(Message::Hello { machine, .. }) = hello else {
                panic!("{hello:?}");
            };
            assert!(machine > 51, "a new number of its own");
            let head = Head {
                brain: 71,
                machine,
                ..head(1)
            };
            let begun = said(&mut end, &at(210), &Message::Start { head, hold: 500 });
            assert_eq!(begun, (Answer::Obeyed, true, why));
        }
    }

    /// A start's own time runs out too, if no target comes in it.
    #[test]
    fn a_start_with_no_target_runs_out() {
        for (now, answer) in [(509, Answer::Obeyed), (510, Answer::Talk)] {
            let mut end = machine();
            end.hear(&at(0), &Message::Who { brain: BRAIN });
            end.hear(&at(10), &start(1, 500));
            assert_eq!(said(&mut end, &at(now), &target(2, 100, 7)).0, answer);
        }
    }

    /// A clock that goes back with no run on ends the talk, as it does with one.
    #[test]
    fn a_start_from_before_the_clock_went_back_is_refused() {
        let mut end = machine();
        end.hear(&at(9), &Message::Who { brain: BRAIN });
        assert_eq!(said(&mut end, &at(8), &start(1, 500)).0, Answer::Talk);
        end.hear(&at(8), &Message::Who { brain: BRAIN });
        let (head, hold) = (
            Head {
                machine: 52,
                ..head(1)
            },
            500,
        );
        let again = Message::Start { head, hold };
        assert_eq!(said(&mut end, &at(8), &again).0, Answer::Obeyed);
    }

    /// The button, the wire and a fault, each come and gone between a start's being sent and its
    /// arriving, with no run on: the start is refused. So it is when it was sent while the thing
    /// was there and arrives once it is gone, and when it arrives while it is there.
    #[test]
    fn a_start_from_before_a_button_was_let_go_is_refused() {
        for (button, open, fault) in [(true, false, 0), (false, true, 0), (false, false, 5)] {
            let there = |now| Sees {
                button,
                open,
                fault,
                ..at(now)
            };
            // Come and gone.
            let mut end = machine();
            end.hear(&at(0), &Message::Who { brain: BRAIN });
            end.look(&there(5));
            assert_eq!(said(&mut end, &at(6), &start(1, 500)).0, Answer::Talk);
            // There, as far as the controller caught it, when the start comes in.
            let mut end = machine();
            end.hear(&at(0), &Message::Who { brain: BRAIN });
            assert_eq!(said(&mut end, &there(5), &start(1, 500)).0, Answer::Talk);
            // There when the talk began: it is held while it stays, and refused once it goes.
            let mut end = machine();
            end.look(&there(0));
            end.hear(&there(1), &Message::Who { brain: BRAIN });
            let how = Message::How { head: head(1) };
            assert_eq!(said(&mut end, &there(2), &how).0, Answer::Obeyed);
            assert_eq!(said(&mut end, &there(3), &start(2, 500)).0, Answer::Held);
            assert_eq!(said(&mut end, &at(4), &start(3, 500)).0, Answer::Talk);
        }
    }

    /// A start is refused while the machine has not stopped, and while a run is on, which goes on.
    #[test]
    fn a_start_waits_for_the_machine_to_have_stopped() {
        let mut end = machine();
        end.hear(&at(0), &Message::Who { brain: BRAIN });
        let sees = Sees {
            still: false,
            ..at(1)
        };
        assert_eq!(said(&mut end, &sees, &start(1, 500)).0, Answer::Held);
        assert_eq!(said(&mut end, &at(2), &start(2, 500)).0, Answer::Obeyed);
        let again = said(&mut end, &at(400), &start(3, 500));
        assert_eq!(again, (Answer::Held, true, Ended::None));
        assert!(
            !said(&mut end, &at(502), &target(4, 100, 7)).1,
            "and is no longer"
        );
    }

    /// A message is refused for each thing about it that is not this machine's talk, and one heard
    /// before is refused. The run goes on through each, to the end of its target's time.
    #[test]
    fn a_message_of_another_talk_or_machine_or_heard_before_is_refused() {
        let right = head(3);
        for (wrong, answer) in [
            (Head { kind: 9, ..right }, Answer::Machine),
            (Head { serial: 9, ..right }, Answer::Machine),
            (Head { brain: 9, ..right }, Answer::Talk),
            (
                Head {
                    machine: 9,
                    ..right
                },
                Answer::Talk,
            ),
            (Head { count: 2, ..right }, Answer::Count),
            (Head { count: 1, ..right }, Answer::Count),
            (Head { count: 0, ..right }, Answer::Count),
        ] {
            let (hold, new) = (100, aims(8));
            for message in [
                Message::How { head: wrong },
                Message::Start { head: wrong, hold },
                Message::Target {
                    head: wrong,
                    hold,
                    aims: new,
                },
            ] {
                let mut end = moving();
                let said = said(&mut end, &at(60), &message);
                assert_eq!(said, (answer, true, Ended::None), "{message:?}");
                assert_eq!(end.look(&at(119)), Some(&aims(7)));
                assert_eq!(end.look(&at(120)), None, "{message:?} made it no longer");
            }
            // Stop is obeyed whichever it is of.
            let mut end = moving();
            let stop = Message::Stop { head: wrong };
            let stopped = (Answer::Obeyed, false, Ended::Stop);
            assert_eq!(said(&mut end, &at(60), &stop), stopped);
            assert_eq!(end.look(&at(60)), None);
        }
        // A How moves the count on, and makes no target last longer.
        let mut end = moving();
        let how = Message::How { head: head(5) };
        assert_eq!(said(&mut end, &at(60), &how).0, Answer::Obeyed);
        assert_eq!(said(&mut end, &at(60), &target(5, 100, 8)).0, Answer::Count);
        assert_eq!(end.look(&at(120)), None);
    }

    /// A target past a limit, or not for each thing the machine can move or switch and no other,
    /// or held for no time or too long, is refused, and the last goes on until its time is up. On
    /// each limit it is obeyed.
    #[test]
    fn the_machine_keeps_its_own_limits() {
        let one = |to, fastest| Aim { to, fastest };
        let (axis, lamp) = (one(200, 50), one(1, 0));
        for (aims, hold, allowed) in [
            (&[axis, lamp][..], LONGEST, true),
            (&[one(-100, 0), one(0, 0)], 1, true),
            (&[one(201, 50), lamp], 100, false),
            (&[one(-101, 50), lamp], 100, false),
            (&[one(0, 51), lamp], 100, false),
            (&[axis, one(2, 0)], 100, false),
            (&[axis, one(-1, 0)], 100, false),
            (&[axis, one(1, 1)], 100, false),
            (&[axis], 100, false),
            (&[], 100, false),
            (&[axis, lamp, lamp], 100, false),
            (&[axis, lamp], 0, false),
            (&[axis, lamp], LONGEST + 1, false),
        ] {
            let mut end = moving();
            let aims = Aims::of(aims).unwrap();
            let head = head(3);
            let message = Message::Target { head, hold, aims };
            let said = said(&mut end, &at(60), &message);
            if allowed {
                assert_eq!(said.0, Answer::Obeyed, "{message:?}");
                let last = 60 + u64::from(hold) - 1;
                assert_eq!(end.look(&at(last)), Some(&aims));
                assert_eq!(end.look(&at(last + 1)), None);
            } else {
                assert_eq!(said, (Answer::Limits, true, Ended::None), "{message:?}");
                assert_eq!(end.look(&at(119)), Some(&super::tests::aims(7)));
                assert_eq!(end.look(&at(120)), None);
            }
        }
        for (hold, answer) in [
            (0, Answer::Limits),
            (1, Answer::Obeyed),
            (LONGEST, Answer::Obeyed),
            (LONGEST + 1, Answer::Limits),
        ] {
            let mut end = machine();
            end.hear(&at(0), &Message::Who { brain: BRAIN });
            assert_eq!(said(&mut end, &at(0), &start(1, hold)).0, answer);
        }
    }

    /// As many things as there can be, of all three sorts, each with limits of its own. A target on
    /// every limit is allowed. With any one of them one past any of its limits it is not, nor with
    /// one aim too few or too many.
    #[test]
    fn each_of_as_many_things_as_there_can_be_is_held_to_its_own_limits() {
        let things: [Thing; crate::THINGS] = core::array::from_fn(|at| {
            let n = i32::try_from(at).unwrap();
            Thing {
                does: [Does::Move, Does::Sense, Does::Switch, Does::Move][at % 4],
                unit: Unit::Millinewton,
                low: -1000 * n,
                high: 1000 * n + 7,
                fastest: at as u32 * 10,
            }
        });
        let list = Things::of(&things).unwrap();
        let set = || things.iter().filter(|thing| thing.does != Does::Sense);
        let count = set().count();
        assert_eq!(count, 48);
        let mut aims = [Aim { to: 0, fastest: 0 }; crate::THINGS];
        for (low, fast) in [(true, true), (false, true), (true, false)] {
            for (aim, thing) in aims.iter_mut().zip(set()) {
                *aim = Aim {
                    to: if low { thing.low } else { thing.high },
                    fastest: if fast { thing.fastest } else { 0 },
                };
            }
            let allowed = |aims: &[Aim]| allows(&list, &Aims::of(aims).unwrap());
            assert!(allowed(&aims[..count]));
            assert!(!allowed(&aims[..count - 1]) && !allowed(&aims[..=count]));
            for (at, thing) in set().enumerate() {
                for past in [
                    Aim {
                        to: thing.low - 1,
                        fastest: 0,
                    },
                    Aim {
                        to: thing.high + 1,
                        fastest: 0,
                    },
                    Aim {
                        to: thing.low,
                        fastest: thing.fastest + 1,
                    },
                ] {
                    let mut one = aims;
                    one[at] = past;
                    assert!(!allowed(&one[..count]), "{at}: {past:?}");
                }
            }
        }
    }

    /// Why this end's number has to be new at each power-up (`End::new`). With the one it had
    /// before, a machine takes an old Who, Start and Target that a line says again for new ones,
    /// though the brain that is there now has another number and no person has started anything.
    /// With a new one it refuses them, whatever the brain's is.
    #[test]
    fn with_its_number_the_same_again_an_old_talk_moves_the_machine() {
        let old = [start(1, 500), target(2, 100, 7)];
        let mut end = machine();
        end.hear(&at(0), &Message::Who { brain: BRAIN });
        for message in &old {
            assert_eq!(said(&mut end, &at(0), message).0, Answer::Obeyed);
        }
        assert_eq!(end.look(&at(0)), Some(&aims(7)));
        let things = Things::of(&THINGS).unwrap();
        for (number, now) in [(50, BRAIN + 9), (60, BRAIN + 9), (60, BRAIN)] {
            let mut end = End::new(1, 2, LONGEST, things, number);
            end.hear(&at(0), &Message::Who { brain: now });
            // Without the old Who, they are of no talk that is on.
            for message in &old {
                assert_eq!(said(&mut end, &at(0), message).0, Answer::Talk);
            }
            let mut end = End::new(1, 2, LONGEST, things, number);
            end.hear(&at(0), &Message::Who { brain: BRAIN });
            for message in &old {
                end.hear(&at(0), message);
            }
            let moved = (number == 50).then(|| aims(7));
            assert_eq!(end.look(&at(0)).copied(), moved, "{number}");
        }
    }

    /// Why the clock has to go on ([`Sees::now`]): while it stands still no time is up.
    #[test]
    fn on_a_clock_that_stands_still_a_target_never_runs_out() {
        let mut end = machine();
        end.hear(&at(0), &Message::Who { brain: BRAIN });
        for message in [start(1, 500), target(2, 100, 7)] {
            assert_eq!(said(&mut end, &at(5), &message).0, Answer::Obeyed);
        }
        for _ in 0..10_000 {
            assert_eq!(end.look(&at(5)), Some(&aims(7)));
        }
        assert_eq!(end.look(&at(105)), None);
    }
}
