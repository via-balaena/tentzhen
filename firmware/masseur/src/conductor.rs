//! The conductor: it says which smaller app has the hands, and joins what they ask into the one ask
//! the dock takes. The hands go from one app to the next only at rest or off the body, so no app
//! has to know what came before it.

use tentzhen_massage_parts::{HANDS, HandWanted, Wanted};
use tentzhen_touch::keeper::Holds;

use crate::cups::Cups;
use crate::kneading::Kneading;
use crate::knots::Knots;
use crate::lotion::{Lotion, Wipe};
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
    Lotion(Lotion),
    Wipe(Wipe),
    Kneading(Kneading),
    Knots(Knots),
    Cups(Cups),
}

/// How many there are in a massage, one after another, and which is left out without a yes to it.
const APPS: usize = 10;
const CUPS: usize = 6;
/// How long the hands rest from one app to the next, in milliseconds.
const HANDS_OVER: u32 = 600;
/// How long an app may be refused without a break before the next one has the hands, in
/// milliseconds. The guard ends the run at five seconds.
const STUCK: u32 = 3_000;

/// The one that comes in this place.
const fn app(place: usize) -> Option<App> {
    Some(match place {
        0 => App::Strokes(LongStrokes::new(Piece::First)),
        1 => App::Warmth(Warmth::new()),
        2 => App::Lotion(Lotion::new()),
        3 => App::Strokes(LongStrokes::new(Piece::Strokes)),
        4 => App::Kneading(Kneading::new()),
        5 => App::Knots(Knots::new()),
        CUPS => App::Cups(Cups::new()),
        7 => App::Strokes(LongStrokes::new(Piece::Again)),
        8 => App::Wipe(Wipe::new()),
        9 => App::Strokes(LongStrokes::new(Piece::Last)),
        APPS.. => return None,
    })
}

impl App {
    /// What both hands are asked, and the pump.
    fn turn(&mut self, sees: &Sees) -> Option<([HandWanted; HANDS], i32)> {
        match self {
            Self::Strokes(strokes) => strokes.turn(sees).map(|hands| (hands, 0)),
            Self::Warmth(warmth) => warmth.turn(sees).map(|hands| (hands, 0)),
            Self::Lotion(lotion) => lotion.turn(sees),
            Self::Wipe(wipe) => wipe.turn(sees).map(|hands| (hands, 0)),
            Self::Kneading(kneading) => kneading.turn(sees).map(|hands| (hands, 0)),
            Self::Knots(knots) => knots.turn(sees).map(|hands| (hands, 0)),
            Self::Cups(cups) => cups.turn(sees).map(|hands| (hands, 0)),
        }
    }

    /// Looks on for where its hands may go, while they still rest.
    fn looks(&mut self, sees: &Sees) {
        let _ = match self {
            Self::Strokes(strokes) => strokes.looks(sees),
            Self::Warmth(warmth) => warmth.looks(sees),
            Self::Lotion(lotion) => lotion.looks(sees),
            Self::Wipe(wipe) => wipe.looks(sees),
            Self::Kneading(kneading) => kneading.looks(sees),
            Self::Knots(knots) => knots.looks(sees),
            Self::Cups(cups) => cups.looks(sees),
        };
    }

    fn hears(&mut self, word: Word) {
        match (self, word) {
            (Self::Strokes(strokes), Word::More) => strokes.more(),
            (Self::Strokes(strokes), Word::Next) => strokes.next(),
            (Self::Warmth(warmth), Word::More) => warmth.more(),
            (Self::Warmth(warmth), Word::Next) => warmth.next(),
            (Self::Lotion(lotion), Word::More) => lotion.more(),
            (Self::Lotion(lotion), Word::Next) => lotion.next(),
            (Self::Wipe(wipe), Word::More) => wipe.more(),
            (Self::Wipe(wipe), Word::Next) => wipe.next(),
            (Self::Kneading(kneading), Word::More) => kneading.more(),
            (Self::Kneading(kneading), Word::Next) => kneading.next(),
            (Self::Knots(knots), Word::More) => knots.more(),
            (Self::Knots(knots), Word::Next) => knots.next(),
            (Self::Cups(cups), Word::More) => cups.more(),
            (Self::Cups(cups), Word::Next) => cups.next(),
        }
    }

    fn again(&mut self) {
        match self {
            Self::Strokes(strokes) => strokes.again(),
            Self::Warmth(warmth) => warmth.again(),
            // What there is on them says where it is.
            Self::Lotion(_) | Self::Wipe(_) | Self::Cups(_) => {}
            Self::Kneading(kneading) => kneading.again(),
            Self::Knots(knots) => knots.again(),
        }
    }
}

pub struct Masseur {
    place: usize,
    app: Option<App>,
    /// How long the hands still rest before the app gets them, in milliseconds.
    rests: u32,
    /// How long all that was asked has been refused, in milliseconds.
    refused: u32,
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
            refused: 0,
            rested: false,
        }
    }

    pub fn hears(&mut self, word: Word) {
        if let Some(app) = &mut self.app {
            app.hears(word);
        }
    }

    /// Which of them has the hands, counted from the first.
    #[cfg(test)]
    pub(crate) const fn place(&self) -> usize {
        self.place
    }

    /// What it is doing, for the person to read.
    pub fn says(&self) -> (&'static str, &'static str) {
        let (app, part) = match &self.app {
            Some(App::Strokes(strokes)) => ("long strokes", strokes.says()),
            Some(App::Warmth(warmth)) => ("warmth", warmth.says()),
            Some(App::Lotion(lotion)) => ("lotion", lotion.says()),
            Some(App::Kneading(kneading)) => ("kneading", kneading.says()),
            Some(App::Knots(knots)) => ("knots", knots.says()),
            Some(App::Cups(cups)) => ("cups", cups.says()),
            Some(App::Wipe(_)) => ("lotion", "a warm towel takes it off"),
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
        self.refused = if sees.refused.is_some() {
            self.refused + TURN
        } else {
            0
        };
        // The time counts only once they are light.
        if both::are_light(sees) {
            self.rests = self.rests.saturating_sub(TURN);
        }
        if self.rests == 0 {
            if self.refused < STUCK
                && let Some((hands, pump)) = self.app.as_mut()?.turn(sees)
            {
                (wanted.hands, wanted.pump) = (hands, pump);
                return Some(wanted);
            }
            self.place += 1;
            if self.place == CUPS && !sees.cups {
                self.place += 1;
            }
            self.app = app(self.place);
            (self.rests, self.refused) = (HANDS_OVER, 0);
        }
        self.app.as_mut()?.looks(sees);
        wanted.hands = both::rest(sees);
        Some(wanted)
    }
}
