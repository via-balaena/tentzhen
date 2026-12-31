//! The guard: the only part that speaks to the machine. In each of its turns it hears the
//! machine's answer and reads what the panel wants ([`Guard::look`]), takes what an app asks
//! ([`Guard::ask`]), and gives the one message to send ([`Guard::say`]).
//!
//! - **A run is the panel's to begin and to end.** The panel says what it wants every turn, and
//!   while that is a stop, nothing runs. Each start has a number, and one that is over is not
//!   begun again.
//! - **The panel has to be alive.** It raises a count each turn. When that stands still for
//!   [`PANEL_STILL`] the machine is stopped. After as long without a turn of its own the guard begins
//!   nothing that was asked for in that time.
//! - **Only the live app is heard,** and only for the run it was started for. What it asks is
//!   allowed or refused whole ([`Kind::allows`]), and never trimmed to fit.
//! - **The checkup moves nothing:** no run is begun for it, and what it asks is refused.
//! - **A machine that touches people has more rules** ([`crate::care`]), and what an app asks of it
//!   is held to them in the turn it would be sent in.

use tentzhen_dock::brain::{End, State};
use tentzhen_dock::{Aims, Answer, Ended, Message, Readings, Things};
use tentzhen_massage_parts::Wanted;
use tentzhen_pages::shared;
use tentzhen_touch::keeper;
use tentzhen_touch::map::Rows;

use crate::apps::App;
use crate::cable::Counts;
use crate::care::{Care, Says, Touch, past_all};
use crate::kinds::Kind;

/// How long the panel's count may stand still, in milliseconds.
pub const PANEL_STILL: u64 = 100;
/// How long nothing may be heard before the person is told nothing answers, in milliseconds.
pub const NOBODY: u64 = 500;

/// What the panel wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Stop,
    /// This app, started by the person's press of this number.
    Run {
        app: App,
        press: u32,
    },
}

/// What the panel says each turn: what it wants, a count it raises, and what the person and the
/// helper have said to a machine that touches people.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub beat: u32,
    pub want: Want,
    pub says: Says,
}

/// Why the last run is over, or didn't begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The panel said stop: a person's key.
    Key,
    /// The panel's count stood still.
    Panel,
    /// The machine ended it, and says why.
    Machine(Ended),
    /// The machine wouldn't begin: its stop button is in, or something is wrong with it.
    Held,
    /// The machine stopped answering, or its answers didn't fit.
    Silent,
    /// It was asked for when it couldn't begin.
    NotNow,
    /// Not every tool that touches people is marked clean.
    NotClean,
    /// The rules for a machine that touches people ended it, and say why.
    Touch(keeper::End),
}

/// Why what an app asked is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// It is not the live app, or it asks for another run than the one that is on.
    NotLive,
    /// It may not ask for a move.
    NoMoves,
    /// It is past a limit, or not for everything the machine can move or switch.
    Limits,
    /// The last message has not been answered, or no run is on yet.
    NotNow,
}

/// Where the guard is with the machine, for the panel to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Nothing answers.
    Nobody,
    /// It is stopping what is there, or asking who it is.
    Settling,
    /// A machine is there, and nothing runs.
    Ready,
    /// An app is live.
    Live,
}

/// What the guard tells the panel, and in part the live app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub place: Place,
    /// The machine's kind and serial number, as it says.
    pub machine: Option<(u16, u32)>,
    /// The brain's file for it. `None` when it has none, or the machine has other things than it
    /// says: then it can be looked at and not moved.
    pub kind: Option<&'static Kind>,
    /// Its things, with the stricter limits if there is a file for it.
    pub things: Option<Things>,
    pub readings: Option<Readings>,
    /// The live app, and its press.
    pub live: Option<(App, u32)>,
    /// Whether an ask would be taken now, as far as the machine goes.
    pub open: bool,
    /// The last press that is over, and why.
    pub done: u32,
    pub why: Option<Why>,
    /// Whether the machine said last that something is wrong with it, for a person to see to.
    pub fault: bool,
    /// How it is with the person, when the machine is one that touches them.
    pub touch: Option<Touch>,
    /// How long the guard's longest turn took, in microseconds, as its partition's program has
    /// timed them ([`Turns::longest`](crate::parts::Turns::longest)). The guard's rules have no
    /// clock so fine, and say 0.
    pub longest: u32,
    /// How its line to the machine has gone, when there is one
    /// ([`GuardPart::line`](crate::parts::GuardPart::line)). The guard's rules know of none.
    pub line: Option<Counts>,
}

shared!(enum Want { 0u8 Stop, 1u8 Run { app, press } });
shared!(struct Order { beat, want, says });
shared!(enum Why {
    0u8 Key, 1u8 Panel, 2u8 Machine(ended), 3u8 Held, 4u8 Silent, 5u8 NotNow, 6u8 NotClean,
    7u8 Touch(end),
});
shared!(enum Place { 0u8 Nobody, 1u8 Settling, 2u8 Ready, 3u8 Live });
shared!(struct Shown {
    place, machine, kind, things, readings, live, open, done, why, fault, touch, longest, line,
});

impl Shown {
    /// Before the guard has said anything.
    pub const NOTHING: Self = Self {
        place: Place::Nobody,
        machine: None,
        kind: None,
        things: None,
        readings: None,
        live: None,
        open: false,
        done: 0,
        why: None,
        fault: false,
        touch: None,
        longest: 0,
        line: None,
    };
}

pub struct Guard {
    kinds: &'static [Kind],
    end: End,
    beat: u32,
    beat_at: u64,
    heard_at: u64,
    now: u64,
    live: Option<(App, u32)>,
    /// Whether the machine has begun the live app's run.
    began: bool,
    done: u32,
    why: Option<Why>,
    /// The last machine that was there, by its kind and serial number.
    last: Option<(u16, u32)>,
    care: Option<Care>,
    /// What the live app asks of a machine that touches people, until the rules have judged it.
    asked: Option<Wanted>,
}

impl Guard {
    /// A guard that has just started, for these kinds. `number` is [`End::new`]'s.
    pub fn new(kinds: &'static [Kind], number: u32) -> Self {
        Self {
            kinds,
            end: End::new(number),
            beat: 0,
            beat_at: 0,
            heard_at: 0,
            now: 0,
            live: None,
            began: false,
            done: 0,
            why: None,
            last: None,
            care: None,
            asked: None,
        }
    }

    /// What it keeps while the machine is one that touches people, which its app is let read.
    pub fn care(&self) -> Option<&Care> {
        self.care.as_ref()
    }

    /// The rows of the person's patches that are not as they were when this was asked last.
    pub(crate) fn changed(&mut self) -> Rows {
        self.care.as_mut().map_or(Rows::NONE, Care::changed)
    }

    /// The brain's file for the machine that is there, if it has one and the machine's things are
    /// the ones it says.
    fn kind(&self) -> Option<&'static Kind> {
        let here = self.end.here()?;
        self.kinds
            .iter()
            .find(|kind| kind.number == here.kind && kind.fits(&here.things))
    }

    /// Hears what came back, if anything did, and does what the panel wants. `now` is in
    /// milliseconds, on a clock no app can read.
    pub fn look(&mut self, now: u64, heard: Option<&Message>, order: &Order) {
        if let Some(message) = heard {
            self.end.hear(message);
            self.heard_at = now;
        }
        if order.beat != self.beat {
            (self.beat, self.beat_at) = (order.beat, now);
        }
        // A clock that went back says nothing of how long it has been, so it counts as too long.
        let alive = now
            .checked_sub(self.beat_at)
            .is_some_and(|still| still < PANEL_STILL);
        let slept = now
            .checked_sub(self.now)
            .is_none_or(|slept| slept >= PANEL_STILL);
        self.now = now;
        self.cares(heard, &order.says);
        let here = self.end.here().map(|here| (here.kind, here.serial));
        if here.is_some() && here != self.last {
            // Why the last run ended is nothing to this one.
            (self.last, self.why) = (here, None);
        }
        self.began |= self.end.state() == State::Running;

        if let Some((app, press)) = self.live {
            let on = matches!(self.end.state(), State::Starting | State::Running);
            let over = if !alive {
                Some(Why::Panel)
            } else if order.want != (Want::Run { app, press }) {
                Some(Why::Key)
            } else if app.moves() && !on || self.end.here().is_none() {
                Some(match (heard, self.end.last()) {
                    (Some(_), Some((said, _))) if self.began => Why::Machine(said.ended),
                    // What it says ended a run is of one before.
                    (Some(_), Some((said, _))) if said.answer == Answer::Held => Why::Held,
                    _ => Why::Silent,
                })
            } else {
                None
            };
            if let Some(why) = over {
                self.over(press, why);
            }
        }

        if let Want::Run { app, press } = order.want
            && alive
            && self.live.is_none()
            && press != self.done
        {
            let begun = if slept {
                Err(Why::NotNow)
            } else {
                self.begin(app)
            };
            match begun {
                Ok(()) => {
                    (self.live, self.why, self.began) = (Some((app, press)), None, false);
                }
                Err(why) => (self.done, self.why) = (press, Some(why)),
            }
        }
    }

    /// Ends the live app's run.
    fn over(&mut self, press: u32, why: Why) {
        if self.live.take().is_some_and(|(app, _)| app.moves()) {
            self.end.stop();
        }
        (self.done, self.why) = (press, Some(why));
    }

    /// Begins a run for `app`, or says why it can't.
    fn begin(&mut self, app: App) -> Result<(), Why> {
        if !app.moves() {
            return self.end.here().map(|_| ()).ok_or(Why::NotNow);
        }
        let kind = self.kind().filter(|kind| kind.apps.contains(&app));
        let kind = kind.ok_or(Why::NotNow)?;
        if self.care.as_ref().is_some_and(|care| !care.ready()) {
            return Err(Why::NotClean);
        }
        self.end.start(kind.hold).map_err(|_| Why::NotNow)?;
        if let Some(care) = &mut self.care {
            care.begins();
        }
        Ok(())
    }

    /// Keeps what a machine that touches people needs kept, for as long as no other machine comes.
    fn cares(&mut self, heard: Option<&Message>, says: &Says) {
        let touches = self.kind().is_some_and(|kind| kind.touches);
        if let Some(here) = self.end.here() {
            let of = (here.kind, here.serial);
            if self
                .care
                .as_ref()
                .is_some_and(|care| !touches || care.of != of)
            {
                self.care = None;
            }
            if touches && self.care.is_none() {
                self.care = Some(Care::new(of, says));
            }
        }
        if let Some(care) = &mut self.care {
            care.told(says);
            if let Some(message) = heard {
                care.hears(message);
            }
        }
    }

    /// Takes where the app `app`, in the run of press `press`, wants everything to be. The last
    /// one taken in a turn is the one sent, or, when it is for a machine that touches people, the
    /// one judged ([`Care::turn`]).
    pub fn ask(&mut self, app: App, press: u32, aims: &Aims) -> Result<(), Refused> {
        if self.live != Some((app, press)) {
            return Err(Refused::NotLive);
        }
        if !app.moves() {
            return Err(Refused::NoMoves);
        }
        let (Some(kind), Some(here)) = (self.kind(), self.end.here()) else {
            return Err(Refused::NotNow);
        };
        let allowed = kind.allows(&here.things, aims);
        if self.care.is_some() {
            let wanted = Wanted::of(aims).filter(|_| allowed);
            self.asked = Some(wanted.unwrap_or_else(past_all));
            return wanted.map(|_| ()).ok_or(Refused::Limits);
        }
        if !allowed {
            return Err(Refused::Limits);
        }
        self.end
            .target(kind.hold, *aims)
            .map_err(|_| Refused::NotNow)
    }

    /// The one message of this turn.
    pub fn say(&mut self) -> Message {
        self.touch();
        self.end.say()
    }

    /// A turn of the rules for a machine that touches people, if it is one.
    fn touch(&mut self) {
        let asked = self.asked.take();
        let kind = self.kind();
        let Some(care) = &mut self.care else {
            return;
        };
        let (Some((_, press)), Some(kind), State::Running) = (self.live, kind, self.end.state())
        else {
            return care.looks(self.now);
        };
        match care.turn(self.now, asked.as_ref()) {
            Ok(Some(wanted)) => {
                // One that can't be sent now is left out, and the run runs out if it goes on so.
                let _ = self.end.target(kind.hold, wanted.aims());
            }
            Ok(None) => {}
            Err(end) => self.over(press, Why::Touch(end)),
        }
    }

    /// What the panel is to show.
    pub fn shown(&self) -> Shown {
        let here = self.end.here();
        let kind = self.kind();
        let quiet = self
            .now
            .checked_sub(self.heard_at)
            .is_none_or(|quiet| quiet >= NOBODY);
        Shown {
            place: match here {
                _ if quiet => Place::Nobody,
                None => Place::Settling,
                Some(_) if self.live.is_some() => Place::Live,
                Some(_) => Place::Ready,
            },
            machine: here.map(|here| (here.kind, here.serial)),
            kind,
            things: here.and_then(|here| match kind {
                Some(kind) => kind.both(&here.things),
                None => Some(here.things),
            }),
            readings: here.and(self.end.last()).map(|(_, readings)| *readings),
            live: self.live,
            open: self.end.state() == State::Running,
            done: self.done,
            why: self.why,
            fault: self.end.last().is_some_and(|(said, _)| said.fault != 0),
            touch: self.care.as_ref().map(Care::shown),
            longest: 0,
            line: None,
        }
    }
}
