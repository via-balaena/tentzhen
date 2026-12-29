//! The guard: the only part that speaks to the machine. In each of its turns it hears the
//! machine's answer and reads what the panel wants ([`Guard::look`]), takes what an app asks
//! ([`Guard::ask`]), and gives the one message to send ([`Guard::say`]).
//!
//! - **A run is the panel's to begin and to end.** The panel says what it wants every turn, and
//!   while that is a stop, nothing runs. Each start has a number, and one that is over is not
//!   begun again.
//! - **The panel has to be alive.** It raises a count each turn. When that stands still for
//!   [`PANEL_STILL`] the machine is stopped.
//! - **Only the live app is heard,** and only for the run it was started for. What it asks is
//!   allowed or refused whole ([`Kind::allows`]), and never trimmed to fit.
//! - **The checkup moves nothing:** no run is begun for it, and what it asks is refused.

use tentzhen_dock::brain::{End, State};
use tentzhen_dock::{Aims, Ended, Message, Readings, Things};

use crate::apps::App;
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

/// What the panel says each turn: what it wants, and a count it raises.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub beat: u32,
    pub want: Want,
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
    /// The machine stopped answering, or its answers didn't fit.
    Silent,
    /// It was asked for when it couldn't begin.
    NotNow,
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
}

pub struct Guard {
    kinds: &'static [Kind],
    end: End,
    beat: u32,
    beat_at: u64,
    heard_at: u64,
    now: u64,
    live: Option<(App, u32)>,
    done: u32,
    why: Option<Why>,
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
            done: 0,
            why: None,
        }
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
        self.now = now;

        if let Some((app, press)) = self.live {
            let on = matches!(self.end.state(), State::Starting | State::Running);
            let over = if !alive {
                Some(Why::Panel)
            } else if order.want != (Want::Run { app, press }) {
                Some(Why::Key)
            } else if app.moves() && !on || self.end.here().is_none() {
                Some(match (heard, self.end.last()) {
                    (Some(_), Some((said, _))) => Why::Machine(said.ended),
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
            if self.begin(app) {
                self.live = Some((app, press));
                self.why = None;
            } else {
                (self.done, self.why) = (press, Some(Why::NotNow));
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

    /// Begins a run for `app`, or says that it can't.
    fn begin(&mut self, app: App) -> bool {
        if !app.moves() {
            return self.end.here().is_some();
        }
        match self.kind() {
            Some(kind) if kind.apps.contains(&app) => self.end.start(kind.hold).is_ok(),
            _ => false,
        }
    }

    /// Takes where the app `app`, in the run of press `press`, wants everything to be. The last
    /// one taken in a turn is the one sent.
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
        if !kind.allows(&here.things, aims) {
            return Err(Refused::Limits);
        }
        self.end
            .target(kind.hold, *aims)
            .map_err(|_| Refused::NotNow)
    }

    /// The one message of this turn.
    pub fn say(&mut self) -> Message {
        self.end.say()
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
        }
    }
}
