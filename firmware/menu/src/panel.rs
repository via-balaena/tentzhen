//! The panel: the menu, and the keys.
//!
//! - **While an app is live any key is Stop,** but for the two that turn its wheel ([`BACK`] and
//!   [`ON`]). A byte that came in damaged is a Stop too.
//! - **Otherwise** the same two move along the menu, and [`PICK`] starts what is picked.
//! - **After a run is over the keys have to be quiet** for [`QUIET`] before one does anything, so
//!   that a key hit over and over stops the machine and doesn't start it again. The same when
//!   another machine is there, so that a key meant for the menu before it starts nothing.
//!
//! The wheel's keys are one byte each. An arrow key sends several, and the first would be a Stop.

use tentzhen_dock::{Does, Ended, Unit};

use crate::apps::{App, Canvas, ROWS};
use crate::guard::{Order, Place, Shown, Want, Why};
use crate::screen::{Screen, WIDTH};

pub const BACK: u8 = b',';
pub const ON: u8 = b'.';
pub const PICK: [u8; 2] = *b"\r\n";
/// How long the keys have to be quiet, in milliseconds.
pub const QUIET: u64 = 500;

/// A byte that came in damaged, or in place of ones that were lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damaged;

pub struct Panel {
    beat: u32,
    press: u32,
    want: Want,
    /// Which line of the menu is picked.
    pick: usize,
    wheel: i32,
    /// While the keys have to be quiet: when the last thing came that they are to be quiet after.
    hush: Option<u64>,
    /// The machine the menu is for.
    machine: Option<(u16, u32)>,
}

impl Panel {
    pub const fn new() -> Self {
        Self {
            beat: 0,
            press: 0,
            want: Want::Stop,
            pick: 0,
            wheel: 0,
            hush: Some(0),
            machine: None,
        }
    }

    /// The apps for the machine that is there: its kind's, and then the checkup.
    pub fn menu(shown: &Shown) -> impl Iterator<Item = App> {
        let apps = shown.kind.map_or(&[][..], |kind| kind.apps);
        let checkup = shown.machine.map(|_| App::Checkup);
        apps.iter().copied().chain(checkup)
    }

    /// Takes a key.
    pub fn key(&mut self, now: u64, key: Result<u8, Damaged>, shown: &Shown) {
        if let Want::Run { .. } = self.want {
            match key {
                Ok(BACK) => self.wheel = self.wheel.saturating_sub(1),
                Ok(ON) => self.wheel = self.wheel.saturating_add(1),
                _ => self.stop(now),
            }
            return;
        }
        if self.hush.is_some() {
            self.hush = Some(now);
            return;
        }
        match key {
            Ok(BACK) => self.pick = self.pick.saturating_sub(1),
            Ok(ON) if self.pick + 1 < Self::menu(shown).count() => self.pick += 1,
            Ok(key) if PICK.contains(&key) && shown.place == Place::Ready => {
                // If this machine is new to the panel, `turn` stops this again before it is wanted.
                if let Some(app) = Self::menu(shown).nth(self.pick) {
                    self.press = self.press.wrapping_add(1);
                    self.wheel = 0;
                    self.want = Want::Run {
                        app,
                        press: self.press,
                    };
                }
            }
            _ => {}
        }
    }

    fn stop(&mut self, now: u64) {
        self.want = Want::Stop;
        self.hush = Some(now);
    }

    /// What it wants now. It is to be called every turn: the count it raises is what tells the
    /// guard the panel is alive.
    pub fn turn(&mut self, now: u64, shown: &Shown) -> Order {
        if let Want::Run { press, .. } = self.want
            && shown.done == press
        {
            self.stop(now);
        }
        if shown.machine.is_some() && shown.machine != self.machine {
            (self.machine, self.pick) = (shown.machine, 0);
            self.stop(now);
        }
        if let Some(since) = self.hush
            && now.checked_sub(since).is_none_or(|quiet| quiet >= QUIET)
        {
            // A clock that went back begins the wait again.
            self.hush = (now < since).then_some(now);
        }
        self.beat = self.beat.wrapping_add(1);
        Order {
            beat: self.beat,
            want: self.want,
        }
    }

    /// The notches the live app's wheel has turned.
    pub fn wheel(&self) -> i32 {
        self.wheel
    }

    /// Whether a key would do something now.
    pub fn listens(&self) -> bool {
        self.hush.is_none()
    }

    /// Draws everything: what the guard says, the menu or the live app's line, and the live app's
    /// own space with a mark down its side.
    pub fn draw(&self, shown: &Shown, canvas: &Canvas, screen: &mut Screen) {
        screen.clear();
        screen.text(0, 0, b"TENTZHEN BRAIN");
        let state: &[u8] = match (shown.place, shown.kind, shown.machine) {
            (Place::Nobody, ..) => b"nothing answers: plug a machine in",
            (Place::Settling, ..) => b"stopping it, and asking who it is",
            (_, Some(kind), _) => kind.name.as_bytes(),
            (_, None, _) => b"a machine I don't know: look only",
        };
        screen.text(0, 18, state);
        screen.fill(1, b'-');

        let mut row = 2;
        if let Want::Run { app, .. } = self.want {
            screen.text(row, 0, b"running:");
            screen.text(row, 9, app.name().as_bytes());
            screen.text(
                row + 1,
                0,
                b", and . turn the wheel    ANY OTHER KEY STOPS IT",
            );
        } else {
            for (line, app) in Self::menu(shown).enumerate() {
                if line == self.pick {
                    screen.text(row, 0, b">");
                }
                screen.text(row, 2, app.name().as_bytes());
                row += 1;
            }
            if let Some(why) = shown.why {
                screen.text(5, 0, b"stopped:");
                screen.text(5, 9, why_text(why));
            }
            let help: &[u8] = match (shown.place, self.listens()) {
                (Place::Ready, true) => b", and . choose    Enter starts",
                (Place::Ready, false) => b"wait...",
                _ => b"",
            };
            screen.text(6, 0, help);
        }

        if let (Some(things), Some(readings)) = (shown.things, shown.readings) {
            let names = shown.kind.map_or(&[][..], |kind| kind.limits);
            for (line, (thing, at)) in things.list().iter().zip(readings.list()).enumerate() {
                let row = 8 + line;
                // The app's space begins below.
                if row >= APP {
                    break;
                }
                let name = names.get(line).map_or("?", |limit| limit.name);
                screen.text(row, 0, name.as_bytes());
                screen.bar(row, 10, *at, thing.low, thing.high);
                let (tenths, unit) = tenths(*at, thing.unit);
                screen.number(row, 35, tenths);
                screen.text(row, 46, unit);
                if thing.does == Does::Sense {
                    screen.text(row, 52, b"(read)");
                }
            }
        }
        if let Want::Run { .. } = self.want {
            for (line, cells) in canvas.0.iter().enumerate() {
                screen.text(APP + line, 0, b"app|");
                screen.text(APP + line, 5, cells);
            }
        }
    }
}

/// The row the app's space begins on.
const APP: usize = 12;
const _: () = assert!(APP + ROWS <= crate::screen::HEIGHT);
const _: () = assert!(5 + crate::apps::COLUMNS <= WIDTH);

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

fn why_text(why: Why) -> &'static [u8] {
    match why {
        Why::Key => b"you pressed a key",
        Why::Panel => b"the panel stood still",
        Why::Silent => b"the machine stopped answering",
        Why::NotNow => b"it couldn't start then",
        Why::Machine(ended) => match ended {
            Ended::RanOut => b"the app asked for nothing more",
            Ended::Button => b"the stop button",
            Ended::Wire => b"it was unplugged",
            Ended::Fault => b"the machine has a fault",
            Ended::Clock => b"the machine's clock went back",
            Ended::Asked | Ended::Stop | Ended::None => b"the machine refused",
        },
    }
}

/// A reading in tenths of a unit people use, and that unit.
fn tenths(at: i32, unit: Unit) -> (i32, &'static [u8]) {
    match unit {
        Unit::One => (at.saturating_mul(10), b""),
        Unit::Micrometre => (at / 100, b"mm"),
        Unit::Millidegree => (at / 100, b"deg"),
        Unit::Millivolt => (at / 100, b"V"),
        Unit::Milliamp => (at / 100, b"A"),
        Unit::MilliCelsius => (at / 100, b"C"),
        Unit::Pascal => (at / 100, b"kPa"),
        Unit::Thousandth => (at, b"%"),
        Unit::Millinewton => (at / 100, b"N"),
    }
}
