//! The apps. Each of its turns an app is given what the guard and the panel let it see
//! ([`Look`]), and may ask for one place for everything the machine can move or switch. It has no
//! clock, and nothing it asks for is trusted: the guard checks it ([`crate::guard`]).
//!
//! What it draws goes in a space of its own on the screen ([`Canvas`]), marked as the app's.

use tentzhen_dock::{Aim, Aims, Readings, Things};
use tentzhen_massage_parts::Felt;
use tentzhen_masseur::conductor::{Masseur, Word};
use tentzhen_masseur::{Sees, view};
use tentzhen_pages::{Eye, Pen, Put, Take, Words, shared};

use crate::care::Person;
use crate::path::{AXES, HOUSE, Stop};

/// Which app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App {
    /// For every machine: it reads, and can't ask for a move.
    Checkup,
    /// The slider's.
    BackAndForth,
    /// The plotter's.
    Draw,
    /// The massage table's.
    Massage,
}

shared!(enum App { 0u8 Checkup, 1u8 BackAndForth, 2u8 Draw, 3u8 Massage });

impl App {
    pub const ALL: [App; 4] = [App::Checkup, App::BackAndForth, App::Draw, App::Massage];

    pub fn name(self) -> &'static str {
        match self {
            App::Checkup => "checkup",
            App::BackAndForth => "back and forth",
            App::Draw => "draw a house",
            App::Massage => "massage",
        }
    }

    /// Whether it may ask for moves.
    pub fn moves(self) -> bool {
        self != App::Checkup
    }

    /// Whether it touches people, and so has the person's own keys.
    pub fn touches(self) -> bool {
        self == App::Massage
    }
}

/// What an app sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// The press that started it, while it is live.
    pub press: Option<u32>,
    /// Whether a run is on.
    pub running: bool,
    pub readings: Option<Readings>,
    /// The machine's things, with the limits that hold.
    pub things: Option<Things>,
    /// Notches the wheel has turned since the start, one way and back.
    pub wheel: i32,
    /// How often "more here" and "next" were said since the start.
    pub more: u32,
    pub next: u32,
}

/// An app's space on the screen.
pub const ROWS: usize = 12;
pub const COLUMNS: usize = 48;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas(pub [[u8; COLUMNS]; ROWS]);

impl Canvas {
    pub const EMPTY: Self = Self([[b' '; COLUMNS]; ROWS]);

    /// Writes `text` in a row, from a column on. What doesn't fit is left out.
    pub fn text(&mut self, row: usize, column: usize, text: &[u8]) {
        let Some(cells) = self.0.get_mut(row).and_then(|row| row.get_mut(column..)) else {
            return;
        };
        for (cell, byte) in cells.iter_mut().zip(text) {
            *cell = *byte;
        }
    }

    fn set(&mut self, row: usize, column: usize, byte: u8) {
        self.text(row, column, &[byte]);
    }
}

/// Four of its letters to a word.
impl Put for Canvas {
    fn put<W: Words>(&self, pen: &mut Pen<W>) {
        for four in self.0.as_flattened().as_chunks().0 {
            pen.word(u32::from_le_bytes(*four));
        }
    }
}

impl Take for Canvas {
    fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
        let mut canvas = Self::EMPTY;
        for four in canvas.0.as_flattened_mut().as_chunks_mut().0 {
            *four = eye.word()?.to_le_bytes();
        }
        Some(canvas)
    }
}

const _: () = assert!((ROWS * COLUMNS).is_multiple_of(4));

/// Every app there is, each with what it keeps from one turn to the next.
pub struct Apps {
    back_and_forth: BackAndForth,
    draw: Draw,
    massage: Massage,
}

impl Apps {
    pub const fn new() -> Self {
        Self {
            back_and_forth: BackAndForth::new(),
            draw: Draw::new(HOUSE),
            massage: Massage::new(),
        }
    }

    /// A turn for the one that is live: what it asks, if anything.
    pub fn turn(
        &mut self,
        app: App,
        look: &Look,
        person: Option<Person>,
        canvas: &mut Canvas,
    ) -> Option<Aims> {
        match app {
            App::Checkup => {
                Checkup.turn(look, canvas);
                None
            }
            App::BackAndForth => self.back_and_forth.turn(look, canvas),
            App::Draw => self.draw.turn(look, canvas),
            App::Massage => self.massage.turn(look, person, canvas),
        }
    }
}

impl Default for Apps {
    fn default() -> Self {
        Self::new()
    }
}

/// How many steps the wheel has, 0 being to stand still.
pub const FASTEST: u8 = 9;

/// A speed the wheel sets, from 0 to [`FASTEST`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Level {
    level: u8,
    wheel: i32,
}

impl Level {
    const fn new(level: u8) -> Self {
        Self { level, wheel: 0 }
    }

    /// Follows the wheel. A notch past either end is lost, so the next one back is felt at once.
    fn turn(&mut self, wheel: i32) {
        let to = i32::from(self.level).saturating_add(wheel.saturating_sub(self.wheel));
        self.level = u8::try_from(to.clamp(0, FASTEST.into())).unwrap_or(0);
        self.wheel = wheel;
    }

    fn digit(self) -> u8 {
        b'0' + self.level
    }

    /// This much of `whole`.
    fn of(self, whole: u32) -> u32 {
        u32::try_from(u64::from(whole) * u64::from(self.level) / u64::from(FASTEST)).unwrap_or(0)
    }
}

/// How many columns of the canvas a machine's way is shown on.
const WIDE: usize = 40;

/// Which of `cells` columns or rows the place `at` is in, of the way from `low` to `high`.
fn cell(at: i32, low: i32, high: i32, cells: usize) -> usize {
    let span = i64::from(high) - i64::from(low);
    let last = i64::try_from(cells).unwrap_or(1) - 1;
    if span <= 0 {
        return 0;
    }
    let along = (i64::from(at) - i64::from(low)).clamp(0, span);
    usize::try_from(along * last / span).unwrap_or(0)
}

/// Runs the carriage from one end to the other and back, with the pump on one way. The wheel sets
/// how fast, and the pump follows, so the bead is as thick at any speed.
#[derive(Clone, Debug)]
pub struct BackAndForth {
    press: Option<u32>,
    out: bool,
    level: Level,
    /// The columns the pump was on over.
    bead: u64,
}

impl BackAndForth {
    pub const fn new() -> Self {
        Self {
            press: None,
            out: true,
            level: Level::new(4),
            bead: 0,
        }
    }

    pub fn turn(&mut self, look: &Look, canvas: &mut Canvas) -> Option<Aims> {
        if look.press != self.press {
            *self = Self {
                press: look.press,
                ..Self::new()
            };
        }
        self.level.turn(look.wheel);
        let (things, readings) = (look.things?, look.readings?);
        let [carriage, pump, ..] = things.list() else {
            return None;
        };
        let [at, on, ..] = readings.list() else {
            return None;
        };
        if *at >= carriage.high {
            self.out = false;
        } else if *at <= carriage.low {
            if !self.out {
                self.bead = 0;
            }
            self.out = true;
        }
        let here = cell(*at, carriage.low, carriage.high, WIDE);
        if *on > 0 {
            self.bead |= 1 << here;
        }

        *canvas = Canvas::EMPTY;
        canvas.text(1, 0, b"carriage");
        canvas.set(2, here, b'V');
        for column in 0..WIDE {
            let bead = self.bead >> column & 1 != 0;
            canvas.set(3, column, if bead { b'=' } else { b'.' });
        }
        canvas.text(5, 0, b"speed 0 of 9");
        canvas.set(5, 6, self.level.digit());

        let speed = self.level.of(carriage.fastest);
        let to = match (speed, self.out) {
            (0, _) => (*at).clamp(carriage.low, carriage.high),
            (_, true) => carriage.high,
            (_, false) => carriage.low,
        };
        let flow = if self.out {
            i32::try_from(self.level.of(pump.high.unsigned_abs())).unwrap_or(0)
        } else {
            0
        };
        look.running.then_some(())?;
        Aims::of(&[
            Aim { to, fastest: speed },
            Aim {
                to: flow.clamp(pump.low, pump.high),
                fastest: 0,
            },
        ])
    }
}

impl Default for BackAndForth {
    fn default() -> Self {
        Self::new()
    }
}

/// How near a place counts as there, in micrometres.
pub const NEAR: u32 = 100;
/// The wheel's step at which a path is drawn at its own speed.
const AS_WRITTEN: u8 = 5;

/// Goes through a path's places, one after another, with every axis arriving at once. It waits to
/// read that it is at one before it asks for the next. At the end it asks for nothing more, and
/// the run is over when the last target's time is up.
#[derive(Clone, Debug)]
pub struct Draw {
    path: &'static [Stop],
    press: Option<u32>,
    next: usize,
    level: Level,
    /// The cells the pen was down over, a row each.
    ink: [u64; ROWS],
}

impl Draw {
    pub const fn new(path: &'static [Stop]) -> Self {
        Self {
            path,
            press: None,
            next: 0,
            level: Level::new(AS_WRITTEN),
            ink: [0; ROWS],
        }
    }

    pub fn turn(&mut self, look: &Look, canvas: &mut Canvas) -> Option<Aims> {
        if look.press != self.press {
            *self = Self {
                press: look.press,
                ..Self::new(self.path)
            };
        }
        self.level.turn(look.wheel);
        let (things, readings) = (look.things?, look.readings?);
        let axes = things.list().first_chunk::<AXES>()?;
        let at = readings.list().first_chunk::<AXES>()?;

        let [across, up, _] = axes;
        let [x, y, pen] = *at;
        let column = cell(x, across.low, across.high, WIDE);
        // The paper's top is the furthest up.
        let row = (ROWS - 1).saturating_sub(cell(y, up.low, up.high, ROWS));
        if pen <= 0
            && let Some(ink) = self.ink.get_mut(row)
        {
            *ink |= 1 << column;
        }
        *canvas = Canvas::EMPTY;
        for (row, ink) in self.ink.iter().enumerate() {
            for column in 0..WIDE {
                let inked = ink >> column & 1 != 0;
                canvas.set(row, column, if inked { b'#' } else { b'.' });
            }
        }
        canvas.set(row, column, if pen <= 0 { b'O' } else { b'o' });
        canvas.text(0, WIDE + 1, b"speed");
        canvas.set(1, WIDE + 1, self.level.digit());

        look.running.then_some(())?;
        while let Some(stop) = self.path.get(self.next)
            && far(at, &stop.to).iter().all(|far| *far <= NEAR)
        {
            self.next += 1;
        }
        let stop = self.path.get(self.next)?;
        let speed = u64::from(stop.speed) * u64::from(self.level.level) / u64::from(AS_WRITTEN);
        let limits = axes.map(|axis| axis.fastest);
        let fastest = together(at, &stop.to, speed, &limits);
        let to = if self.level.level == 0 { at } else { &stop.to };
        let mut aims = [Aim { to: 0, fastest: 0 }; AXES];
        for (((aim, to), fastest), axis) in aims.iter_mut().zip(to).zip(fastest).zip(axes) {
            *aim = Aim {
                to: (*to).clamp(axis.low, axis.high),
                fastest,
            };
        }
        Aims::of(&aims)
    }
}

/// How far each axis is from where it is going.
fn far(at: &[i32; AXES], to: &[i32; AXES]) -> [u32; AXES] {
    let mut far = [0; AXES];
    for ((far, at), to) in far.iter_mut().zip(at).zip(to) {
        *far = at.abs_diff(*to);
    }
    far
}

/// How fast each axis is to go so that all of them arrive at once, at `speed` along the line or
/// as near it as the axes' own limits let the whole line go.
pub fn together(
    at: &[i32; AXES],
    to: &[i32; AXES],
    speed: u64,
    limits: &[u32; AXES],
) -> [u32; AXES] {
    let far = far(at, to).map(u64::from);
    // An axis goes 2^32 at the most, so three squares fit in 128 bits, and the root in 64.
    let square: u128 = far.iter().map(|far| u128::from(*far).pow(2)).sum();
    let line = u64::try_from(square.isqrt()).unwrap_or(u64::MAX).max(1);
    let mut speed = speed;
    for (far, limit) in far.iter().zip(limits) {
        if let Some(most) = (u64::from(*limit) * line).checked_div(*far) {
            speed = speed.min(most);
        }
    }
    let mut each = [0; AXES];
    for ((each, far), limit) in each.iter_mut().zip(far).zip(limits) {
        // Rounded up, so that an axis with any way to go doesn't stand still.
        let own = (far.saturating_mul(speed)).div_ceil(line);
        *each = u32::try_from(own).unwrap_or(u32::MAX).min(*limit);
    }
    each
}

/// The massage: the app itself is `firmware/masseur`, and here it is given what it may see. It
/// begins anew with each press.
#[derive(Default)]
pub struct Massage {
    press: Option<u32>,
    masseur: Masseur,
    more: u32,
    next: u32,
}

impl Massage {
    pub const fn new() -> Self {
        Self {
            press: None,
            masseur: Masseur::new(),
            more: 0,
            next: 0,
        }
    }

    /// `person` is what the guard lets it read of them.
    pub fn turn(
        &mut self,
        look: &Look,
        person: Option<Person>,
        canvas: &mut Canvas,
    ) -> Option<Aims> {
        if look.press != self.press {
            *self = Self {
                press: look.press,
                ..Self::new()
            };
        }
        for (said, heard, word) in [
            (look.more, &mut self.more, Word::More),
            (look.next, &mut self.next, Word::Next),
        ] {
            if said != *heard {
                self.masseur.hears(word);
                *heard = said;
            }
        }
        *canvas = Canvas::EMPTY;
        let (person, felt) = (person?, Felt::of(look.readings.as_ref()?)?);
        let facts = person.facts;
        let sees = Sees {
            felt: &felt,
            map: person.map?,
            had: person.had,
            most: facts.most,
            set: facts.set,
            awake_for: facts.awake_for,
            cups: facts.cups,
            holds: facts.holds,
            refused: facts.refused,
        };
        let wanted = self.masseur.turn(&sees);
        for (row, cells) in view::draw(&sees).iter().enumerate() {
            canvas.text(row, 0, cells);
        }
        let (app, part) = self.masseur.says();
        canvas.text(view::ROWS, 0, app.as_bytes());
        canvas.text(view::ROWS, 14, part.as_bytes());
        wanted.map(|wanted| wanted.aims())
    }
}

const _: () = assert!(view::ROWS < ROWS && view::COLUMNS <= COLUMNS);

/// Reads, and asks for nothing.
#[derive(Clone, Debug, Default)]
pub struct Checkup;

impl Checkup {
    pub fn turn(&mut self, look: &Look, canvas: &mut Canvas) {
        *canvas = Canvas::EMPTY;
        let read = look.readings.is_some();
        canvas.text(
            1,
            0,
            if read {
                b"reading, and moving nothing"
            } else {
                b"nothing read yet"
            },
        );
    }
}
