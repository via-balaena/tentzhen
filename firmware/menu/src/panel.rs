//! The panel: the menu, and the keys.
//!
//! - **While an app is live any key is Stop,** but for the two that turn its wheel ([`BACK`] and
//!   [`ON`]). A byte that came in damaged is a Stop too.
//! - **Otherwise** the same two move along the menu, and [`PICK`] starts what is picked.
//! - **After a run is over the keys have to be quiet** for [`QUIET`] before one does anything, so
//!   that a key hit over and over stops the machine and doesn't start it again. The same when
//!   another machine is there, so that a key meant for the menu before it starts nothing.
//!
//! - **A machine that touches people has five keys more that aren't a Stop** ([`NOT_HERE`] and the
//!   others). They and the wheel go to the guard, and only "more here" and "next" to the app. While
//!   a helper is to look at the lines of the map, the wheel moves a line and [`RIGHT`] says that it
//!   is right. [`PICK`] is a Stop then, so that one hit over and over to start says nothing of a map.
//! - **What a helper says yes to is said once** by a key that is held down ([`RIGHT`] and
//!   [`CUPS`]).
//!
//! The wheel's keys are one byte each. An arrow key sends several, and the first would be a Stop.

use tentzhen_dock::{Does, Ended, Unit};

use tentzhen_touch::keeper::{End, Holds};
use tentzhen_touch::session::Stage;

use crate::apps::{App, Canvas, ROWS};
use crate::care::{LINE_NOTCHES, Says, Touch, moved};
use crate::guard::{Order, Place, Shown, Want, Why};
use crate::screen::{Screen, WIDTH};

pub const BACK: u8 = b',';
pub const ON: u8 = b'.';
pub const PICK: [u8; 2] = *b"\r\n";
/// The person's own, on a machine that touches them.
pub const NOT_HERE: u8 = b'n';
pub const REST: u8 = b'r';
pub const GO_ON: u8 = b'g';
pub const MORE: u8 = b'm';
pub const NEXT: u8 = b'x';
/// A helper says that a line of the map is right.
pub const RIGHT: u8 = b'k';
/// A helper says that every tool is clean, while nothing runs.
pub const CLEAN: u8 = b'c';
/// A helper says yes to cups for whoever lies there, or takes that back, while nothing runs.
pub const CUPS: u8 = b'y';
/// The panel asks whether they are awake with this much left of the last sign, in milliseconds.
/// Cups don't begin with less than 40 seconds left, so it asks before that.
pub const ASKS: u64 = 60_000;
/// How long the keys have to be quiet, in milliseconds.
pub const QUIET: u64 = 500;

/// A byte that came in damaged, or in place of ones that were lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damaged;

#[derive(Clone)]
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
    says: Says,
    /// How often "more here" and "next" were said since the start.
    more: u32,
    next: u32,
    /// The map whose lines a helper is looking at, which line it is, and how far each was moved.
    lines: (u32, usize, [i32; 3]),
    /// When a key last came that says something once however long it is held down.
    once: Option<u64>,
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
            says: Says {
                keys: 0,
                not_here: 0,
                rests: 0,
                rest: false,
                wheel: 0,
                clean: 0,
                cups: 0,
                may_cup: false,
                agrees: None,
            },
            more: 0,
            next: 0,
            lines: (0, 0, [0; 3]),
            once: None,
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
        if let Want::Run { app, .. } = self.want {
            if let (true, Some(touch), Ok(key)) = (app.touches(), &shown.touch, key)
                && self.says(now, key, touch)
            {
                self.says.keys = self.says.keys.wrapping_add(1);
                return;
            }
            match key {
                Ok(BACK) => self.wheel = self.wheel.saturating_sub(1),
                Ok(ON) => self.wheel = self.wheel.saturating_add(1),
                _ => self.stop(now),
            }
            return;
        }
        // A machine that is new to the panel is to find the keys quiet, too.
        if self.hush.is_some() || shown.machine.is_some() && shown.machine != self.machine {
            self.hush = Some(now);
            return;
        }
        let ready = shown.place == Place::Ready;
        match key {
            Ok(BACK) => self.pick = self.pick.saturating_sub(1),
            Ok(ON) if self.pick + 1 < Self::menu(shown).count() => self.pick += 1,
            Ok(CLEAN) if ready && shown.touch.is_some() => {
                self.says.clean = self.says.clean.wrapping_add(1);
            }
            Ok(CUPS)
                if let Some(touch) = &shown.touch
                    && ready
                    && self.first(now) =>
            {
                self.says.cups = self.says.cups.wrapping_add(1);
                self.says.may_cup = !touch.cups;
            }
            Ok(key) if PICK.contains(&key) && ready => {
                if let Some(app) = Self::menu(shown).nth(self.pick) {
                    self.press = self.press.wrapping_add(1);
                    (self.wheel, self.more, self.next) = (0, 0, 0);
                    // If the map is the same, where a helper had moved its lines to still holds, and
                    // each is asked for again.
                    self.lines.1 = 0;
                    self.says.keys = self.says.keys.wrapping_add(1);
                    self.want = Want::Run {
                        app,
                        press: self.press,
                    };
                }
            }
            _ => {}
        }
    }

    /// Whether such a key says something now, or is only held down.
    fn first(&mut self, now: u64) -> bool {
        let last = self.once.replace(now);
        last.is_none_or(|last| now.checked_sub(last).is_some_and(|quiet| quiet >= QUIET))
    }

    /// Takes a key while an app that touches people is live, if it is one that isn't a Stop.
    fn says(&mut self, now: u64, key: u8, touch: &Touch) -> bool {
        if key == RIGHT && !self.first(now) {
            return true;
        }
        let one = |count: &mut u32| *count = count.wrapping_add(1);
        let checks = touch.stage == Stage::Checks;
        if checks && self.lines.0 != touch.map {
            self.lines = (touch.map, 0, [0; 3]);
        }
        let (map, line, by) = &mut self.lines;
        match (key, by.get_mut(*line).filter(|_| checks)) {
            (BACK, Some(by)) => *by = (*by - 1).max(-LINE_NOTCHES),
            (ON, Some(by)) => *by = (*by + 1).min(LINE_NOTCHES),
            (RIGHT, Some(_)) => {
                *line += 1;
                if *line == by.len() {
                    self.says.agrees = Some((*map, *by));
                }
            }
            (BACK, None) => self.says.wheel = self.says.wheel.wrapping_sub(1),
            (ON, None) => self.says.wheel = self.says.wheel.wrapping_add(1),
            (NOT_HERE, _) => one(&mut self.says.not_here),
            (REST | GO_ON, _) => {
                one(&mut self.says.rests);
                self.says.rest = key == REST;
            }
            (MORE, _) => one(&mut self.more),
            (NEXT, _) => one(&mut self.next),
            _ => return false,
        }
        true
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
            self.lines = (0, 0, [0; 3]);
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
            says: self.says,
        }
    }

    /// The notches the live app's wheel has turned.
    pub fn wheel(&self) -> i32 {
        self.wheel
    }

    /// How often "more here" and "next" were said since the live app's start.
    pub fn more_and_next(&self) -> (u32, u32) {
        (self.more, self.next)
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
            (Place::Settling, ..) if shown.fault => b"it has a fault: see to it, and reset it",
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
            match &shown.touch {
                Some(touch) if app.touches() => self.person(touch, screen),
                _ => screen.text(
                    row + 1,
                    0,
                    b", and . turn the wheel    ANY OTHER KEY STOPS IT",
                ),
            }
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
            if let (Place::Ready, Some(touch)) = (shown.place, &shown.touch) {
                let light: &[u8] = b"only lightly: I haven't seen it empty";
                match (touch.clean, touch.light_only) {
                    (false, _) => screen.text(7, 0, b"c every tool is clean"),
                    (true, true) => screen.text(7, 0, light),
                    (true, false) => screen.text(7, 0, b"every tool is clean"),
                }
                match (touch.cups, touch.light_only) {
                    (_, true) => {}
                    (false, false) => screen.text(7, 26, b"y a helper says yes to cups"),
                    (true, false) => screen.text(7, 26, b"yes to cups  y takes it back"),
                }
            }
        }

        if let (Some(things), Some(readings)) = (shown.things, shown.readings) {
            let names = shown.kind.map_or(&[][..], |kind| kind.limits);
            let all = things.list().iter().zip(readings.list()).enumerate();
            let shows = |(place, _): &(usize, _)| {
                let kind = shown.kind;
                kind.is_none_or(|kind| kind.shows.contains(place))
            };
            // The app's space begins below them.
            for (row, (place, (thing, at))) in (8..APP).zip(all.filter(shows)) {
                let name = names.get(place).map_or("?", |limit| limit.name);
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

/// What a line of the map is called.
const LINES: [&[u8]; 3] = [b"the hips' edge", b"the neck's edge", b"the spine"];

impl Panel {
    /// The lines for whoever is being touched, and for the helper.
    fn person(&self, touch: &Touch, screen: &mut Screen) {
        let stage: &[u8] = match touch.stage {
            Stage::Looks => b"the hands look you over",
            Stage::Checks => b"a helper checks the map",
            Stage::Open => b"",
        };
        screen.text(2, 26, stage);
        screen.text(5, 0, b"ANY OTHER KEY STOPS IT");
        if let (Stage::Checks, Some(lines)) = (touch.stage, touch.lines) {
            let (_, line, by) = match self.lines {
                lines if lines.0 == touch.map => lines,
                _ => (0, 0, [0; 3]),
            };
            let at = [lines.hips, lines.neck, lines.middle];
            if let (Some(name), Some(at), Some(by)) = (LINES.get(line), at.get(line), by.get(line))
            {
                screen.text(3, 0, name);
                screen.text(3, 16, b"is at");
                screen.number(3, 21, moved(*at, *by) / 100);
                screen.text(3, 32, b"mm?");
            }
            screen.text(4, 0, b", and . move it    k that is right");
            return;
        }
        screen.text(3, 0, b"n not here  r rest  g go on  m more here  x next");
        screen.text(4, 0, b", softer  . harder    at most");
        screen.number(4, 29, touch.most / 100);
        screen.text(4, 40, b"N");
        let now: &[u8] = match (touch.holds, touch.stage) {
            (Some(Holds::Shift), _) => b"you moved: the hands wait",
            (Some(Holds::Rest), _) => b"resting, until you say go on",
            // Asked by the panel alone, and never by an app.
            (None, Stage::Open) if touch.awake_for == 0 => {
                b"still awake? any key above says so. It stays light"
            }
            (None, Stage::Open) if touch.awake_for < ASKS => b"still awake? any key above says so",
            _ => b"",
        };
        screen.text(6, 0, now);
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
        Why::Held => b"it won't start: reset its stop button or relay",
        Why::Silent => b"the machine stopped answering",
        Why::NotNow => b"it couldn't start then",
        Why::NotClean => b"say that every tool is clean first",
        Why::Touch(end) => match end {
            End::Broken => b"the table's readings make no sense",
            End::Arm => b"something touches a hand",
            End::Up => b"you are getting up",
            End::Moved => b"you moved far: it has to look again",
            End::Refused(_) => b"the app asked for what isn't allowed",
            End::Silent => b"the app asked for nothing more",
            End::Nobody => b"nobody's back is there",
        },
        Why::Machine(ended) => match ended {
            Ended::RanOut => b"the app asked for nothing more",
            Ended::Button => b"the stop button",
            Ended::Wire => b"it was unplugged",
            Ended::Fault => b"the machine has a fault",
            Ended::Clock => b"the machine's clock went back",
            // The guard's own end of the wire has stopped it: too many of its messages in a row had
            // no answer yet when it came to the next, or one had an answer that made no sense.
            Ended::Asked | Ended::Stop | Ended::None => b"the brain and the machine lost touch",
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
