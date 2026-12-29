//! All the parts in one program, a turn each, round and round: the panel, the guard, the apps and
//! the machines. It stands in for the partitions, each of which is to have its turn of 2 ms
//! (`docs/riscv-computer.md`, "Step 3 has begun"), and for the hands that plug a machine in.
//!
//! A part passes the next one what it would leave on a page: the panel its order, the guard what
//! it shows, the live app its ask, the machine its answer.

use tentzhen_dock::{Aims, Message};

use crate::apps::{App, BackAndForth, Canvas, Checkup, Draw, Look};
use crate::guard::{Guard, Order, Refused, Shown, Want};
use crate::kinds::KINDS;
use crate::panel::{Damaged, Panel};
use crate::path::HOUSE;
use crate::pretend::Machine;
use crate::screen::Screen;

/// How long a round is, in milliseconds: six parts of 2 ms each.
pub const ROUND: u64 = 12;

/// A part that can be hung, for a test: it does nothing in its turn, and what it left stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Panel,
    Guard,
    App,
}

pub struct World {
    pub now: u64,
    pub panel: Panel,
    pub guard: Guard,
    /// The machines, one of which can be plugged in.
    pub machines: [Machine; 3],
    pub plugged: Option<usize>,
    pub hung: Option<Part>,
    pub shown: Shown,
    /// The last message sent, which a test judges.
    pub sent: Option<Message>,
    /// What the guard said to the live app's last ask.
    pub answered: Option<Result<(), Refused>>,
    order: Order,
    answer: Option<Message>,
    asked: Option<(App, u32, Aims)>,
    back_and_forth: BackAndForth,
    draw: Draw,
    canvas: Canvas,
}

impl World {
    /// Everything just started and nothing plugged in. The numbers are the brain's and the
    /// machines' own, which are to be new at each start.
    pub fn new(number: u32) -> Self {
        let guard = Guard::new(KINDS, number);
        Self {
            now: 0,
            panel: Panel::new(),
            shown: guard.shown(),
            guard,
            machines: [
                Machine::slider(number.wrapping_add(1_000_000)),
                Machine::plotter(number.wrapping_add(2_000_000)),
                Machine::stranger(number.wrapping_add(3_000_000)),
            ],
            plugged: None,
            hung: None,
            sent: None,
            answered: None,
            order: Order {
                beat: 0,
                want: Want::Stop,
            },
            answer: None,
            asked: None,
            back_and_forth: BackAndForth::new(),
            draw: Draw::new(HOUSE),
            canvas: Canvas::EMPTY,
        }
    }

    /// Plugs in the machine at this place in the list, or none, and unplugs the one before.
    pub fn plug(&mut self, machine: Option<usize>) {
        self.plugged = machine;
        for (index, each) in self.machines.iter_mut().enumerate() {
            each.open = Some(index) != machine;
        }
        // What was on the wire goes with it.
        self.answer = None;
    }

    /// One turn for each part, with the keys that came since the last.
    pub fn round(&mut self, keys: &[Result<u8, Damaged>]) {
        self.now += ROUND;
        if self.hung != Some(Part::Panel) {
            for key in keys {
                self.panel.key(self.now, *key, &self.shown);
            }
            self.order = self.panel.turn(self.now, &self.shown);
        }

        self.sent = None;
        if self.hung != Some(Part::Guard) {
            self.guard
                .look(self.now, self.answer.take().as_ref(), &self.order);
            if let Some((app, press, aims)) = self.asked.take() {
                self.answered = Some(self.guard.ask(app, press, &aims));
            }
            self.sent = Some(self.guard.say());
            self.shown = self.guard.shown();
        }

        if self.hung != Some(Part::App)
            && let Some((app, press)) = self.shown.live
        {
            let look = Look {
                press: Some(press),
                running: self.shown.open,
                readings: self.shown.readings,
                things: self.shown.things,
                wheel: self.panel.wheel(),
            };
            let canvas = &mut self.canvas;
            let asks = match app {
                App::Checkup => {
                    Checkup.turn(&look, canvas);
                    None
                }
                App::BackAndForth => self.back_and_forth.turn(&look, canvas),
                App::Draw => self.draw.turn(&look, canvas),
            };
            self.asked = asks.map(|aims| (app, press, aims));
        }

        for (index, machine) in self.machines.iter_mut().enumerate() {
            let message = self.sent.as_ref().filter(|_| self.plugged == Some(index));
            if let Some(answer) = machine.turn(self.now, message) {
                self.answer = Some(answer);
            }
        }
    }

    /// Draws what the person sees.
    pub fn draw(&self, screen: &mut Screen) {
        self.panel.draw(&self.shown, &self.canvas, screen);
    }
}
