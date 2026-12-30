//! The brain's end of the dock: it begins a run only when a person starts one, and says Stop
//! until the machine says it has stopped.
//!
//! It speaks and the machine answers, one message at a time. Each of its turns it gives the one
//! message to send ([`End::say`]), and what comes back is given to it ([`End::hear`]). A turn is
//! to be longer than a message and its answer take, Hello above all, which is the longest: in a
//! talk only the last message's answer is heard, and only the last Who's Hello. With shorter turns
//! every answer is late, and the brain stops the machine, or asks who is there for ever.
//!
//! - **It begins by saying Stop,** so whatever is on the dock is stopped before it is asked who
//!   it is. Everything that goes wrong comes back to that.
//! - **It says Stop again until a Status that answers one says the machine has stopped.**
//! - **A start is a person's** ([`End::start`]). It is sent once. If it is lost or refused, no run
//!   begins, and the person has to start again.
//! - **It has one target on its way at a time** ([`End::target`]), so that ones a line has held
//!   back can't come one after another and add up. What was sent before a stop drives the machine
//!   for two holds after it at the most, whatever the line does.
//! - **It stops when the talk doesn't fit:** a Status of another machine or another talk, a run
//!   where there should be none, none where there should be one, or [`QUIET`] messages in a row
//!   with no answer.
//!
//! Not here: an app's limits, the check of a machine's kind against the brain's own files, and
//! whether the panel is alive. Those are the guard's (`docs/machine-dock.md`, stage 2), which is
//! to run this.

use crate::{Aims, Answer, Head, Message, Readings, Said, Things};

/// How many messages in a row may go with no answer before the brain stops the machine.
pub const QUIET: u8 = 3;

/// The machine on the dock, as its Hello said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Here {
    pub kind: u16,
    pub serial: u32,
    /// The longest it lets a start or a target hold, in milliseconds.
    pub longest: u16,
    pub things: Things,
    /// Its number for this talk.
    machine: u32,
}

/// Where the brain is with the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// It is saying Stop. `since` is the count of the first.
    Stopping { since: u32 },
    /// The last machine it stopped has stopped, and it is asking who is there.
    Asking,
    /// A machine is there, and no run is on.
    Ready,
    /// A person's start was sent, and whether a run is on is not yet known.
    Starting,
    /// A run is on, as far as the brain has heard.
    Running,
}

/// What a person or an app asked for can't be done now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotNow;

/// What is to be sent at the next turn, instead of a How.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// A target is the largest by its list of aims, and there is no heap to put it on.
#[allow(clippy::large_enum_variant)]
enum Next {
    Nothing,
    Start { hold: u16 },
    Target { hold: u16, aims: Aims },
}

/// The brain's end.
#[derive(Clone, Debug)]
pub struct End {
    /// Its number for this talk.
    number: u32,
    /// The count of the last message sent in this talk.
    count: u32,
    state: State,
    here: Option<Here>,
    next: Next,
    /// Whether the last message sent has had no answer yet, and how many before it in a row had
    /// none.
    waiting: bool,
    quiet: u8,
    last: Option<(Said, Readings)>,
}

impl End {
    /// A brain that has just started. `number` is to be one that an earlier start is not likely
    /// to have begun near: random, or kept and counted where a power cut doesn't lose it. It keeps
    /// what the brain believes true: with one from before, an old answer can tell it that the
    /// machine has stopped. What keeps the machine still is the machine's own number
    /// ([`machine::End::new`](crate::machine::End::new)).
    pub const fn new(number: u32) -> Self {
        Self {
            number,
            count: 0,
            state: State::Stopping { since: 1 },
            here: None,
            next: Next::Nothing,
            waiting: false,
            quiet: 0,
            last: None,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// The machine that is there, once it has said who it is and until the brain stops it.
    pub fn here(&self) -> Option<&Here> {
        self.here.as_ref()
    }

    /// What the last Status said that this took, and its readings: none from a machine's Hello
    /// until it has answered a How, so it is of the machine that is [`here`](Self::here).
    pub fn last(&self) -> Option<&(Said, Readings)> {
        self.last.as_ref()
    }

    /// A person starts an app. `hold` is how long the first target may take to come. Refused but
    /// when a machine is there and no run is on or asked for.
    pub fn start(&mut self, hold: u16) -> Result<(), NotNow> {
        if self.state != State::Ready || self.next != Next::Nothing {
            return Err(NotNow);
        }
        self.next = Next::Start { hold };
        Ok(())
    }

    /// Where the live app wants everything to be, once the guard allows it. The last one asked for
    /// before a turn is the one sent. Refused but in a run whose last message has been answered.
    pub fn target(&mut self, hold: u16, aims: Aims) -> Result<(), NotNow> {
        if self.state != State::Running || self.waiting {
            return Err(NotNow);
        }
        self.next = Next::Target { hold, aims };
        Ok(())
    }

    /// Stop: a person's key, or anything else the brain stops for. What was asked for and not
    /// yet sent is let go.
    pub fn stop(&mut self) {
        self.next = Next::Nothing;
        self.here = None;
        self.waiting = false;
        self.quiet = 0;
        if !matches!(self.state, State::Stopping { .. }) {
            self.state = State::Stopping {
                since: self.count.saturating_add(1),
            };
        }
    }

    /// The next message to send, once a turn. If the last one has had no answer by now, that
    /// counts as one with none.
    pub fn say(&mut self) -> Message {
        if self.waiting {
            self.quiet = self.quiet.saturating_add(1);
            if self.quiet >= QUIET && self.state != State::Asking {
                self.stop();
            }
        }
        if self.count == u32::MAX {
            // No count is left in this talk, so end it, and say so under a new number.
            self.stop();
            (self.number, self.count) = (self.number.wrapping_add(1), 0);
            self.state = State::Stopping { since: 1 };
        }
        self.waiting = true;
        if self.state == State::Asking {
            (self.number, self.count) = (self.number.wrapping_add(1), 0);
            return Message::Who { brain: self.number };
        }
        self.count += 1;
        let head = self.head();
        if let State::Stopping { .. } = self.state {
            return Message::Stop { head };
        }
        match core::mem::replace(&mut self.next, Next::Nothing) {
            Next::Start { hold } => {
                self.state = State::Starting;
                Message::Start { head, hold }
            }
            Next::Target { hold, aims } => Message::Target { head, hold, aims },
            Next::Nothing => Message::How { head },
        }
    }

    /// What a message says it is of. With no machine there, a Stop is for whichever is.
    fn head(&self) -> Head {
        let (machine, kind, serial) = match &self.here {
            Some(here) => (here.machine, here.kind, here.serial),
            None => (0, 0, 0),
        };
        Head {
            brain: self.number,
            machine,
            kind,
            serial,
            count: self.count,
        }
    }

    /// Hears what came back. What answers nothing it is waiting on is let go.
    pub fn hear(&mut self, message: &Message) {
        match message {
            Message::Hello {
                kind,
                serial,
                brain,
                machine,
                longest,
                things,
            } if self.state == State::Asking && self.waiting && *brain == self.number => {
                self.here = Some(Here {
                    kind: *kind,
                    serial: *serial,
                    longest: *longest,
                    things: *things,
                    machine: *machine,
                });
                self.last = None;
                self.state = State::Ready;
                (self.waiting, self.quiet) = (false, 0);
            }
            Message::Status {
                head,
                said,
                readings,
            } if head.brain == self.number => self.status(head, said, readings),
            _ => {}
        }
    }

    fn status(&mut self, head: &Head, said: &Said, readings: &Readings) {
        if let State::Stopping { since } = self.state {
            // An answer to any of its Stops will do, by whichever machine is there.
            if since <= head.count && head.count <= self.count {
                self.last = Some((*said, *readings));
                (self.waiting, self.quiet) = (false, 0);
                if said.still && !said.run {
                    self.state = State::Asking;
                }
            }
            return;
        }
        if !self.waiting || head.count != self.count || self.state == State::Asking {
            return;
        }
        self.last = Some((*said, *readings));
        (self.waiting, self.quiet) = (false, 0);
        let same = Head {
            count: head.count,
            ..self.head()
        };
        let fits = *head == same && !matches!(said.answer, Answer::Machine | Answer::Talk);
        self.state = match (self.state, fits, said.run) {
            (State::Ready | State::Starting, true, false) => State::Ready,
            (State::Starting | State::Running, true, true) => State::Running,
            _ => return self.stop(),
        };
    }
}

/// Checked with Kani, from any state the brain's end can be in: `any_end` gives every one that
/// keeps the rule [`keeps`] says, and each check shows it kept.
#[cfg(kani)]
mod checks {
    use super::*;
    use crate::checks::{any_aims, any_head, any_things};
    use crate::{Ended, THINGS};

    /// A start waits to be sent only when no run is on, and a target only in a run whose last
    /// message has been answered; and a machine is there in both, and not while the brain stops
    /// it or asks.
    fn keeps(end: &End) -> bool {
        let there = !matches!(end.state, State::Stopping { .. } | State::Asking);
        there == end.here.is_some()
            && match end.next {
                Next::Nothing => true,
                Next::Start { .. } => end.state == State::Ready,
                Next::Target { .. } => end.state == State::Running && !end.waiting,
            }
    }

    /// Asking keeps it too: a start is taken only with a machine there and no run on, a target only
    /// in a run whose last message has been answered, and what is refused changes nothing.
    #[kani::proof]
    fn a_start_or_a_target_is_taken_only_when_it_may_be_sent() {
        let new = End::new(kani::any());
        assert!(keeps(&new) && matches!(new.state, State::Stopping { .. }));
        let (mut end, hold) = (any_end(), kani::any());
        let (state, waiting, next) = (end.state, end.waiting, end.next);
        let taken = if kani::any() {
            let taken = end.start(hold).is_ok();
            assert!(!taken || state == State::Ready && next == Next::Nothing);
            kani::cover!(taken);
            taken
        } else {
            let taken = end.target(hold, any_aims(THINGS)).is_ok();
            assert!(!taken || state == State::Running && !waiting);
            kani::cover!(taken);
            taken
        };
        assert!(keeps(&end) && end.state == state);
        assert!(taken || end.next == next);
        kani::cover!(!taken);
    }

    fn any_end() -> End {
        let end = End {
            number: kani::any(),
            count: kani::any(),
            state: match kani::any() {
                0_u8 => State::Stopping { since: kani::any() },
                1 => State::Asking,
                2 => State::Ready,
                3 => State::Starting,
                _ => State::Running,
            },
            here: kani::any::<bool>().then(|| Here {
                kind: kani::any(),
                serial: kani::any(),
                longest: kani::any(),
                things: any_things(THINGS),
                machine: kani::any(),
            }),
            next: match kani::any() {
                0_u8 => Next::Nothing,
                1 => Next::Start { hold: kani::any() },
                _ => Next::Target {
                    hold: kani::any(),
                    aims: any_aims(THINGS),
                },
            },
            waiting: kani::any(),
            quiet: kani::any(),
            last: None,
        };
        kani::assume(keeps(&end));
        end
    }

    /// It says a Start only when one was asked for, with a machine there and no run on, and then
    /// that one is asked for no more; a Target only when one was asked for in a run; and while it
    /// is stopping the machine, nothing but Stop.
    #[kani::proof]
    fn a_start_is_said_only_when_a_person_asked() {
        let mut end = any_end();
        let (state, waiting, next) = (end.state, end.waiting, end.next);
        let message = end.say();
        assert!(keeps(&end) && end.next == Next::Nothing);
        match message {
            Message::Start { hold, .. } => {
                assert!(state == State::Ready && next == Next::Start { hold });
                assert!(end.state == State::Starting);
                kani::cover!();
            }
            Message::Target { hold, aims, .. } => {
                assert!(state == State::Running && !waiting);
                assert!(next == Next::Target { hold, aims });
                kani::cover!();
            }
            Message::Who { .. } => assert!(state == State::Asking),
            _ => {}
        }
        if let State::Stopping { .. } = state {
            assert!(matches!(message, Message::Stop { .. }));
            kani::cover!();
        }
    }

    /// What a message from the machine may do, whatever it says: nothing asks for a start or a
    /// target but the brain's own side, only a Hello that is waited for makes a machine be there,
    /// and while the brain is stopping it, it goes on or begins to ask.
    fn hears(message: &Message) {
        let mut end = any_end();
        let (state, next) = (end.state, end.next);
        end.hear(message);
        assert!(keeps(&end));
        assert!(end.next == next || end.next == Next::Nothing);
        if state == State::Asking && end.state != State::Asking {
            assert!(end.state == State::Ready && matches!(message, Message::Hello { .. }));
        }
        if let State::Stopping { .. } = state {
            assert!(end.state == state || end.state == State::Asking);
        }
        kani::cover!(end.state != state);
    }

    #[kani::proof]
    fn a_hello_asks_for_no_start() {
        hears(&Message::Hello {
            kind: kani::any(),
            serial: kani::any(),
            brain: kani::any(),
            machine: kani::any(),
            longest: kani::any(),
            things: Things::of(&[]).unwrap(),
        });
    }

    #[kani::proof]
    fn a_status_asks_for_no_start() {
        let answer = match kani::any() {
            0_u8 => Answer::Obeyed,
            1 => Answer::Machine,
            2 => Answer::Talk,
            _ => Answer::Held,
        };
        hears(&Message::Status {
            head: any_head(),
            said: Said {
                answer,
                run: kani::any(),
                still: kani::any(),
                ended: Ended::None,
                fault: kani::any(),
            },
            readings: Readings::of(&[]).unwrap(),
        });
    }

    /// A stop lets go of whatever was waiting, and the next thing said is a Stop.
    #[kani::proof]
    fn after_a_stop_the_next_word_is_stop() {
        let mut end = any_end();
        end.stop();
        assert!(keeps(&end) && end.next == Next::Nothing);
        assert!(matches!(end.say(), Message::Stop { .. }));
        assert!(matches!(end.state, State::Stopping { .. }));
        kani::cover!();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Aim, Does, Ended, Thing, Unit};

    const THING: Thing = Thing {
        does: Does::Move,
        unit: Unit::One,
        low: 0,
        high: 9,
        fastest: 9,
    };

    fn hello(brain: u32) -> Message {
        Message::Hello {
            kind: 1,
            serial: 2,
            brain,
            machine: 51,
            longest: 1000,
            things: Things::of(&[THING]).unwrap(),
        }
    }

    fn aims(to: i32) -> Aims {
        Aims::of(&[Aim { to, fastest: 1 }]).unwrap()
    }

    fn head_of(message: &Message) -> Head {
        match message {
            Message::How { head }
            | Message::Start { head, .. }
            | Message::Target { head, .. }
            | Message::Stop { head } => *head,
            other => panic!("{other:?} has no head"),
        }
    }

    /// The machine's answer to `to`: what it says of the message, of a run and of having stopped.
    fn answer(to: &Message, answer: Answer, run: bool, still: bool) -> Message {
        Message::Status {
            head: Head {
                machine: 51,
                kind: 1,
                serial: 2,
                ..head_of(to)
            },
            said: Said {
                answer,
                run,
                still,
                ended: Ended::None,
                fault: 0,
            },
            readings: Readings::of(&[4]).unwrap(),
        }
    }

    /// A brain that has stopped what was there and been told who is.
    fn ready() -> End {
        let mut end = End::new(70);
        let stop = end.say();
        end.hear(&answer(&stop, Answer::Obeyed, false, true));
        assert_eq!(end.say(), Message::Who { brain: 71 });
        end.hear(&hello(71));
        assert_eq!(end.state(), State::Ready);
        end
    }

    /// A brain whose machine has a run on.
    fn running() -> End {
        let mut end = ready();
        end.start(500).unwrap();
        let start = end.say();
        assert!(matches!(start, Message::Start { hold: 500, .. }));
        assert_eq!(end.state(), State::Starting);
        end.hear(&answer(&start, Answer::Obeyed, true, true));
        assert_eq!(end.state(), State::Running);
        end
    }

    /// It says Stop, each time with the next count, until an answer to one of them says the
    /// machine has stopped with no run on, and only then asks who is there.
    #[test]
    fn a_brain_says_stop_until_the_machine_says_it_has_stopped() {
        let mut started = End::new(70);
        assert_eq!(started.state(), State::Stopping { since: 1 });
        let mut in_a_run = running();
        in_a_run.stop();
        for (end, first) in [(&mut started, 1), (&mut in_a_run, 2)] {
            let mut stops = [Message::Who { brain: 0 }; 9];
            for (stop, count) in stops.iter_mut().zip(first..) {
                *stop = end.say();
                assert!(matches!(stop, Message::Stop { .. }), "{stop:?}");
                assert_eq!(head_of(stop).count, count);
            }
            // Not to any it said, or not to this brain, or not stopped, or in a run.
            let one = answer(&stops[8], Answer::Obeyed, false, true);
            let Message::Status {
                head,
                said,
                readings,
            } = one
            else {
                panic!("{one:?}");
            };
            for (count, brain) in [
                (first - 1, head.brain),
                (first + 9, head.brain),
                (first, head.brain + 1),
            ] {
                let head = Head {
                    count,
                    brain,
                    ..head
                };
                end.hear(&Message::Status {
                    head,
                    said,
                    readings,
                });
                assert_eq!(end.state(), State::Stopping { since: first });
            }
            for (run, still) in [(true, true), (false, false), (true, false)] {
                end.hear(&answer(&stops[8], Answer::Obeyed, run, still));
                assert_eq!(end.state(), State::Stopping { since: first });
            }
            end.hear(&hello(head.brain));
            assert_eq!(end.state(), State::Stopping { since: first });
            end.hear(&answer(&stops[3], Answer::Obeyed, false, true));
            assert_eq!(end.state(), State::Asking, "a late one will do");
        }
    }

    /// Each Who has a new number, only a Hello with the last one's is heard, and what is sent
    /// after it is of that talk, for that machine, each with the next count.
    #[test]
    fn a_talk_has_the_numbers_of_its_own_hello() {
        let mut end = End::new(u32::MAX);
        let stop = end.say();
        end.hear(&answer(&stop, Answer::Obeyed, false, true));
        assert_eq!(end.say(), Message::Who { brain: 0 }, "past the last is 0");
        assert_eq!(end.say(), Message::Who { brain: 1 });
        end.hear(&hello(0));
        assert_eq!((end.state(), end.here()), (State::Asking, None));
        end.hear(&hello(1));
        assert_eq!(end.state(), State::Ready);
        let here = end.here().unwrap();
        assert_eq!((here.kind, here.serial, here.longest), (1, 2, 1000));
        assert_eq!(here.things.list(), [THING]);
        for count in 1..5 {
            let head = Head {
                brain: 1,
                machine: 51,
                kind: 1,
                serial: 2,
                count,
            };
            let how = end.say();
            assert_eq!(how, Message::How { head });
            end.hear(&answer(&how, Answer::Obeyed, false, true));
        }
    }

    /// Once a machine has said who it is, another Hello to the same Who changes nothing, whatever it
    /// says, in a run or not.
    #[test]
    fn a_second_hello_changes_nothing() {
        for (mut end, brain) in [(ready(), 71), (running(), 71)] {
            let (state, here) = (end.state(), *end.here().unwrap());
            end.say();
            end.hear(&Message::Hello {
                kind: 8,
                serial: 8,
                brain,
                machine: 8,
                longest: 8,
                things: Things::of(&[]).unwrap(),
            });
            assert_eq!((end.state(), end.here()), (state, Some(&here)));
        }
    }

    /// A start is taken when a machine is there with no run on, sent once, and not again if it is
    /// refused or lost.
    #[test]
    fn a_start_is_sent_once() {
        for (state, mut end) in [
            (State::Stopping { since: 1 }, End::new(70)),
            (State::Running, running()),
        ] {
            assert_eq!(end.state(), state);
            assert_eq!(end.start(500), Err(NotNow));
            assert!(!matches!(end.say(), Message::Start { .. }));
        }
        let mut end = ready();
        end.start(500).unwrap();
        assert_eq!(end.start(500), Err(NotNow), "one is asked for");
        let start = end.say();
        assert_eq!(end.start(500), Err(NotNow), "one is sent");
        // Refused.
        end.hear(&answer(&start, Answer::Held, false, true));
        assert_eq!(end.state(), State::Ready);
        assert_eq!(end.last().unwrap().0.answer, Answer::Held);
        let how = end.say();
        assert!(matches!(how, Message::How { .. }));
        // Lost: the next answer says no run is on.
        end.hear(&answer(&how, Answer::Obeyed, false, true));
        end.start(500).unwrap();
        end.say();
        let how = end.say();
        assert!(matches!(how, Message::How { .. }));
        assert_eq!(end.state(), State::Starting);
        end.hear(&answer(&how, Answer::Obeyed, false, true));
        assert_eq!(end.state(), State::Ready);
        // Only its answer lost: the next says one is.
        end.start(500).unwrap();
        end.say();
        let how = end.say();
        end.hear(&answer(&how, Answer::Obeyed, true, true));
        assert_eq!(end.state(), State::Running);
    }

    /// Targets go out in a run and at no other time, the last one asked for at each turn, and one
    /// that was asked for before a stop does not go out.
    #[test]
    fn a_target_is_sent_only_in_a_run() {
        for mut end in [End::new(70), ready()] {
            assert_eq!(end.target(100, aims(1)), Err(NotNow));
        }
        let mut end = running();
        end.target(100, aims(1)).unwrap();
        end.target(200, aims(2)).unwrap();
        let sent = end.say();
        let expected = Message::Target {
            head: head_of(&sent),
            hold: 200,
            aims: aims(2),
        };
        assert_eq!(sent, expected);
        end.hear(&answer(&sent, Answer::Limits, true, false));
        assert_eq!(end.state(), State::Running, "refused, and the run goes on");
        let how = end.say();
        assert!(matches!(how, Message::How { .. }), "and once");
        end.hear(&answer(&how, Answer::Obeyed, true, false));
        end.target(100, aims(3)).unwrap();
        end.stop();
        assert_eq!(end.target(100, aims(4)), Err(NotNow));
        assert!(matches!(end.say(), Message::Stop { .. }));
        // So does a start.
        let mut end = ready();
        end.start(500).unwrap();
        end.stop();
        let stop = end.say();
        assert!(matches!(stop, Message::Stop { .. }));
        end.hear(&answer(&stop, Answer::Obeyed, false, true));
        end.say();
        end.hear(&hello(72));
        assert!(matches!(end.say(), Message::How { .. }));
    }

    /// One target is on its way at a time: with the last message unanswered none is taken, and the
    /// next answer, to a later message, lets one be.
    #[test]
    fn a_target_waits_for_the_last_message_s_answer() {
        let mut end = running();
        end.target(100, aims(1)).unwrap();
        let sent = end.say();
        assert_eq!(end.target(100, aims(2)), Err(NotNow));
        let how = end.say();
        assert!(matches!(how, Message::How { .. }));
        end.hear(&answer(&sent, Answer::Obeyed, true, false));
        assert_eq!(end.target(100, aims(2)), Err(NotNow), "an answer too late");
        end.hear(&answer(&how, Answer::Obeyed, true, false));
        end.target(100, aims(2)).unwrap();
        assert!(matches!(end.say(), Message::Target { .. }));
    }

    /// What one machine said is not given beside another's name: its Status goes when a Hello
    /// comes.
    #[test]
    fn a_hello_lets_go_of_what_another_machine_said() {
        let mut end = End::new(70);
        let stop = end.say();
        end.hear(&answer(&stop, Answer::Obeyed, false, true));
        assert!(end.last().is_some() && end.here().is_none());
        end.say();
        end.hear(&hello(71));
        assert!(end.last().is_none() && end.here().is_some());
        let how = end.say();
        end.hear(&answer(&how, Answer::Obeyed, false, true));
        assert!(end.last().is_some());
    }

    /// Why this end's number has to be new at each start too. With the one it had before, an old
    /// answer, to the first Stop of the start before, passes for the answer to its own, and it asks
    /// who is there though the machine may be moving. Its Who ends the run.
    #[test]
    fn with_its_number_the_same_again_an_old_answer_ends_its_stops() {
        let old = answer(&End::new(70).say(), Answer::Obeyed, false, true);
        for (number, state) in [(70, State::Asking), (80, State::Stopping { since: 1 })] {
            let mut end = End::new(number);
            end.say();
            end.hear(&old);
            assert_eq!(end.state(), state);
        }
    }

    /// Each thing about an answer that doesn't fit the talk makes the brain stop the machine; an
    /// answer to another message, or to another brain, is let go.
    #[test]
    fn an_answer_that_does_not_fit_stops_the_machine() {
        type Change = fn(&mut Head, &mut Said);
        let changes: [(bool, Change); 9] = [
            (true, |head, _| head.machine += 1),
            (true, |head, _| head.kind += 1),
            (true, |head, _| head.serial += 1),
            (true, |_, said| said.answer = Answer::Machine),
            (true, |_, said| said.answer = Answer::Talk),
            (true, |_, said| said.run = !said.run),
            (false, |head, _| head.brain += 1),
            (false, |head, _| head.count += 1),
            (false, |head, _| head.count -= 1),
        ];
        for (stops, change) in changes {
            for (mut end, run) in [(ready(), false), (running(), true)] {
                let before = end.state();
                let how = end.say();
                let right = answer(&how, Answer::Obeyed, run, true);
                let Message::Status {
                    mut head,
                    mut said,
                    readings,
                } = right
                else {
                    panic!("{right:?}");
                };
                change(&mut head, &mut said);
                let (new, last) = (Readings::of(&[5]).unwrap(), end.last().copied());
                let changed = Message::Status {
                    head,
                    said,
                    readings: new,
                };
                end.hear(&changed);
                let kept = if stops { Some((said, new)) } else { last };
                assert_eq!(end.last().copied(), kept, "{changed:?}");
                if stops {
                    let since = head_of(&how).count + 1;
                    assert_eq!(end.state(), State::Stopping { since }, "{changed:?}");
                    assert_eq!(end.here(), None);
                } else {
                    assert_eq!(end.state(), before, "{changed:?}");
                    end.hear(&right);
                    assert_eq!(end.state(), before);
                    // It was answered, and a second answer to it is let go.
                    let head = Head {
                        serial: 9,
                        ..head_of(&how)
                    };
                    end.hear(&Message::Status {
                        head,
                        said,
                        readings,
                    });
                    assert_eq!(end.state(), before);
                }
            }
        }
    }

    /// Three messages in a row with no answer stop the machine, in a run or not, and an answer
    /// begins the count again.
    #[test]
    fn a_silence_stops_the_machine() {
        for (mut end, run) in [(ready(), false), (running(), true)] {
            for _ in 0..5 {
                end.say();
                end.say();
                let third = end.say();
                assert!(matches!(third, Message::How { .. }), "two had no answer");
                end.hear(&answer(&third, Answer::Obeyed, run, true));
            }
            end.say();
            end.say();
            end.say();
            assert!(matches!(end.say(), Message::Stop { .. }), "three had none");
        }
        // One that is asking goes on asking.
        let mut end = End::new(70);
        let stop = end.say();
        end.hear(&answer(&stop, Answer::Obeyed, false, true));
        for brain in 71..90 {
            assert_eq!(end.say(), Message::Who { brain });
        }
    }

    /// When a talk's counts are used up, the brain stops the machine under its next number.
    #[test]
    fn a_talk_out_of_counts_ends_in_a_stop() {
        let mut end = running();
        end.count = u32::MAX - 1;
        let how = end.say();
        assert_eq!(head_of(&how).count, u32::MAX);
        end.hear(&answer(&how, Answer::Obeyed, true, true));
        end.target(100, aims(1)).unwrap();
        for count in 1..4 {
            let stop = end.say();
            assert!(matches!(stop, Message::Stop { .. }), "{stop:?}");
            let head = head_of(&stop);
            assert_eq!((head.brain, head.count), (72, count));
        }
        let stop = end.say();
        end.hear(&answer(&stop, Answer::Obeyed, false, true));
        assert_eq!(end.state(), State::Asking);
    }
}
