//! The conductor: it says which smaller app has the hands, and joins what they ask into the one ask
//! the dock takes. Every smaller app begins and ends with both hands at rest or off the body.

use tentzhen_massage_parts::Wanted;
use tentzhen_touch::keeper::Holds;

use crate::strokes::LongStrokes;
use crate::{Sees, hand};

/// How warm the table and the lotion are kept, in thousandths of a degree.
const TABLE: i32 = 36_000;

/// What the person says to the app itself. "Rest", "go on" and "not here" go to the guard, and the
/// app only finds that they were said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// "More here."
    More,
    /// "Go on to the next part."
    Next,
}

pub struct Masseur {
    strokes: LongStrokes,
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
            strokes: LongStrokes::new(),
            rested: false,
        }
    }

    pub fn hears(&mut self, word: Word) {
        match word {
            Word::More => self.strokes.more(),
            Word::Next => self.strokes.next(),
        }
    }

    /// What it is doing, for the person to read.
    pub fn says(&self) -> (&'static str, &'static str) {
        ("long strokes", self.strokes.says())
    }

    /// What it asks now, or `None` once it is over.
    pub fn turn(&mut self, sees: &Sees) -> Option<Wanted> {
        let mut wanted = Wanted::away();
        (wanted.table, wanted.lotion) = (TABLE, TABLE);
        if let Some(holds) = sees.holds {
            // Nothing it asks is heard, and the time doesn't count.
            self.rested |= holds == Holds::Rest;
            wanted.hands = [0, 1].map(|hand| hand::rests(sees, hand));
            return Some(wanted);
        }
        if core::mem::take(&mut self.rested) {
            self.strokes.again();
        }
        wanted.hands = self.strokes.turn(sees)?;
        Some(wanted)
    }
}
