//! All of it in one program: the pretend room at one end of the dock, and at the other the guard's
//! session with the app behind it.

extern crate std;

use std::vec::Vec;

use super::Dice;
use crate::conductor::Masseur;
use crate::{Sees, TURN};
use tentzhen_dock::brain::{End as Brain, State};
use tentzhen_massage::body::{Make, Point};
use tentzhen_massage::room::Room;
use tentzhen_massage_parts::{Felt, Tool, Wanted};
use tentzhen_touch::keeper::{End, Rule, Turn};
use tentzhen_touch::map::Lines;
use tentzhen_touch::session::{Session, Stage};

/// How long a start or an ask holds, in milliseconds.
const HOLD: u16 = 100;

pub struct Together {
    pub room: Room,
    pub brain: Brain,
    pub session: Session,
    pub masseur: Masseur,
    pub felt: Option<Felt>,
    /// Why the guard ended the last run, if it did, and whether the app was done by itself.
    pub end: Option<End>,
    pub done: bool,
    /// The rule that the last ask broke, and how many turns each was broken in.
    pub refused: Option<Rule>,
    pub broken: Vec<(Rule, u32)>,
    /// What a hostile twin makes of the app's ask, from what is read, the hips' edge and the spine.
    pub twist: fn(&mut Wanted, &Felt, &Lines),
    /// There is no guard once the app is open: what is asked is sent, whatever it breaks.
    pub trusts: bool,
    /// How far off each height, in micrometres, and each press, in thousandths of a newton, may
    /// be that the app reads.
    pub blur: (i32, i32),
    dice: Dice,
}

impl Together {
    /// An empty table, then someone who lies down on it, and every tool clean.
    pub fn new(make: Make, number: u32) -> Self {
        let mut all = Self {
            room: Room::new(make, number),
            brain: Brain::new(number.wrapping_add(1)),
            session: Session::new(),
            masseur: Masseur::new(),
            felt: None,
            end: None,
            done: false,
            refused: None,
            broken: Vec::new(),
            twist: |_, _, _| {},
            trusts: false,
            blur: (0, 0),
            dice: Dice::new(number.into()),
        };
        all.room.body.here = false;
        all.goes(2_500);
        all.room.body.here = true;
        for tool in Tool::ALL {
            all.session.keeper.is_clean(tool);
        }
        all
    }

    /// The person at the panel starts a run, if the table is ready for one.
    pub fn starts(&mut self) -> bool {
        let starts = self.brain.start(HOLD).is_ok();
        if starts {
            self.session.begins();
            // An app begins anew with each run, and the guard's account goes on.
            self.masseur = Masseur::new();
            (self.end, self.done, self.refused) = (None, false, None);
        }
        starts
    }

    pub fn runs(&self) -> bool {
        self.brain.state() == State::Running
    }

    /// Where the lines are, as a helper sees them.
    pub fn lines(&self) -> Lines {
        let (hips, middle) = self.room.body.over(Point { up: 0, out: 0 });
        Lines {
            hips,
            neck: hips + 500_000,
            middle,
        }
    }

    /// The helper sets the lines right and says yes.
    pub fn agrees(&mut self) {
        let lines = self.lines();
        self.session.keeper.agrees(lines);
    }

    /// One turn of everything.
    pub fn turn(&mut self) {
        if let Some((_, readings)) = self.brain.last() {
            let felt = Felt::of(readings).expect("the table's own readings");
            self.felt = Some(felt);
            let now = self.room.now as u64;
            if self.runs() {
                self.guard(now, &felt);
            } else {
                let _ = self.session.keeper.look(now, &felt);
            }
        }
        let message = self.brain.say();
        if let Some(answer) = self.room.turn(TURN as i32, Some(&message)) {
            self.brain.hear(&answer);
        }
    }

    fn guard(&mut self, now: u64, felt: &Felt) {
        let seen = self.blurred(*felt);
        let keeper = &self.session.keeper;
        let ask: Option<Wanted> = match keeper.map() {
            Some(map) if !self.done => {
                let sees = Sees {
                    felt: &seen,
                    map,
                    had: keeper.account(),
                    most: keeper.most(),
                    set: keeper.set(),
                    awake_for: keeper.awake_for(),
                    cups: keeper.takes_cups(),
                    holds: keeper.holds(),
                    refused: self.refused,
                };
                let ask = self.masseur.turn(&sees);
                self.done = ask.is_none();
                ask.map(|mut ask| {
                    (self.twist)(&mut ask, felt, &map.lines());
                    ask
                })
            }
            _ => None,
        };
        let open = self.session.stage() == Stage::Open;
        self.refused = None;
        if self.trusts && open {
            // The keeper only keeps its account, for the app to see.
            let _ = self.session.keeper.look(now, felt);
            if let Some(ask) = ask {
                let _ = self.brain.target(HOLD, ask.aims());
            }
            return;
        }
        match self.session.turn(now, felt, ask.as_ref()) {
            Turn::Ask(wanted) => {
                let _ = self.brain.target(HOLD, wanted.aims());
            }
            Turn::Own(wanted, rule) => {
                if open && self.session.keeper.holds().is_none() {
                    self.refused = Some(rule);
                    match self.broken.iter_mut().find(|(broken, _)| *broken == rule) {
                        Some((_, turns)) => *turns += 1,
                        None => self.broken.push((rule, 1)),
                    }
                }
                let _ = self.brain.target(HOLD, wanted.aims());
            }
            Turn::Waits(wanted) => {
                let _ = self.brain.target(HOLD, wanted.aims());
            }
            // The app is done, and the run is left to run out.
            Turn::Nothing => {}
            Turn::End(end) => {
                self.end = Some(end);
                self.brain.stop();
            }
        }
    }

    fn blurred(&mut self, mut felt: Felt) -> Felt {
        let mut off = |most: i32| self.dice.below(most.unsigned_abs() * 2 + 1) as i32 - most;
        for hand in &mut felt.hands {
            if self.blur != (0, 0) && hand.press > 0 {
                hand.height += off(self.blur.0);
                hand.press = (hand.press + off(self.blur.1)).max(0);
            }
        }
        felt
    }

    pub fn goes(&mut self, ms: u32) {
        (0..ms / TURN).for_each(|_| self.turn());
    }
}
