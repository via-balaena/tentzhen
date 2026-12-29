//! The conductor: it says which smaller app has the hands, and joins what they ask into the one ask
//! the dock takes. The hands go from one app to the next only at rest or off the body, so no app
//! has to know what came before it.

use tentzhen_massage_parts::{HANDS, HandWanted, Wanted};
use tentzhen_touch::keeper::Holds;

use crate::strokes::{LongStrokes, Piece};
use crate::warmth::{self, Warmth};
use crate::{Sees, TURN, both};

/// What the person says to the app itself. "Rest", "go on" and "not here" go to the guard, and the
/// app only finds that they were said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// "More here."
    More,
    /// "Go on to the next part."
    Next,
}

/// The smaller app that has the hands.
enum App {
    Strokes(LongStrokes),
    Warmth(Warmth),
}

/// How many there are in a massage, one after another.
const APPS: usize = 5;
/// How long the hands rest from one app to the next, in milliseconds.
const HANDS_OVER: u32 = 600;

/// The one that comes in this place.
const fn app(place: usize) -> Option<App> {
    Some(match place {
        0 => App::Strokes(LongStrokes::new(Piece::First)),
        1 => App::Warmth(Warmth::new()),
        2 => App::Strokes(LongStrokes::new(Piece::Strokes)),
        3 => App::Strokes(LongStrokes::new(Piece::Again)),
        4 => App::Strokes(LongStrokes::new(Piece::Last)),
        APPS.. => return None,
    })
}

impl App {
    fn turn(&mut self, sees: &Sees) -> Option<[HandWanted; HANDS]> {
        match self {
            Self::Strokes(strokes) => strokes.turn(sees),
            Self::Warmth(warmth) => warmth.turn(sees),
        }
    }

    fn hears(&mut self, word: Word) {
        match (self, word) {
            (Self::Strokes(strokes), Word::More) => strokes.more(),
            (Self::Strokes(strokes), Word::Next) => strokes.next(),
            (Self::Warmth(warmth), Word::More) => warmth.more(),
            (Self::Warmth(warmth), Word::Next) => warmth.next(),
        }
    }

    fn again(&mut self) {
        match self {
            Self::Strokes(strokes) => strokes.again(),
            Self::Warmth(warmth) => warmth.again(),
        }
    }
}

pub struct Masseur {
    place: usize,
    app: Option<App>,
    /// How long the hands still rest before the app gets them, in milliseconds.
    rests: u32,
    /// The person has said "rest", and not yet "go on".
    rested: bool,
}

impl Default for Masseur {
    fn default() -> Self {
        Self::new()
    }
}

impl Masseur {
    pub const fn new() -> Self {
        Self {
            place: 0,
            app: app(0),
            rests: 0,
            rested: false,
        }
    }

    pub fn hears(&mut self, word: Word) {
        if let Some(app) = &mut self.app {
            app.hears(word);
        }
    }

    /// What it is doing, for the person to read.
    pub fn says(&self) -> (&'static str, &'static str) {
        let (app, part) = match &self.app {
            Some(App::Strokes(strokes)) => ("long strokes", strokes.says()),
            Some(App::Warmth(warmth)) => ("warmth", warmth.says()),
            None => ("", "both hands have left"),
        };
        (
            app,
            if self.rests > 0 {
                "both hands rest"
            } else {
                part
            },
        )
    }

    /// What it asks now, or `None` once it is over.
    pub fn turn(&mut self, sees: &Sees) -> Option<Wanted> {
        let mut wanted = Wanted::away();
        (wanted.table, wanted.lotion) = (warmth::TABLE, warmth::LOTION);
        if let Some(holds) = sees.holds {
            // Nothing it asks is heard, and the time doesn't count.
            self.rested |= holds == Holds::Rest;
            wanted.hands = both::rest(sees);
            return Some(wanted);
        }
        if core::mem::take(&mut self.rested)
            && let Some(app) = &mut self.app
        {
            app.again();
        }
        // The time counts only once they are light.
        if both::are_light(sees) {
            self.rests = self.rests.saturating_sub(TURN);
        }
        if self.rests == 0 {
            if let Some(hands) = self.app.as_mut()?.turn(sees) {
                wanted.hands = hands;
                return Some(wanted);
            }
            self.place += 1;
            self.app = app(self.place);
            self.app.as_ref()?;
            self.rests = HANDS_OVER;
        }
        wanted.hands = both::rest(sees);
        Some(wanted)
    }
}
