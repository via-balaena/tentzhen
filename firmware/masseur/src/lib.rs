//! The massage app (`docs/massage-table.md`, "One app, with smaller apps inside"), with no standard
//! library and no allocation:
//!
//! - [`conductor`]: says which smaller app has the hands, and hands them over at rest;
//! - [`strokes`]: long strokes along both sides of the spine, from light to firm and back, and the
//!   first touch and the last;
//! - [`kneading`]: two pads that squeeze, lift a little, turn and let go, place by place;
//! - [`knots`]: a small tip that feels for the places that give least, and presses them slowly;
//! - [`cups`]: a cup on each side of the spine, that draws slowly, holds, and lets go slowly;
//! - [`lotion`]: warm lotion, spread along one side and then the other;
//! - [`warmth`]: warm pads that lie on one place after another, and how warm all is kept;
//! - [`finder`]: where the hands may go, looked for a few ways a turn;
//! - [`both`]: how both hands come to where they are to be, one always on them;
//! - [`hand`]: how a hand gets a tool on, warms it, comes down softly, and leaves;
//! - [`view`]: the back seen from above, for a screen.
//!
//! **Nothing here is trusted.** The guard's rules (`firmware/touch`) allow what it asks or refuse
//! it whole. It has no clock but its turns, and no memory of where the hands should be: each turn
//! it goes by what is read, so after a shift, a rest or a refusal it finds its own way back.

#![no_std]
#![forbid(unsafe_code)]

pub mod both;
pub mod conductor;
pub mod cups;
pub mod finder;
pub mod hand;
pub mod kneading;
pub mod knots;
pub mod lotion;
pub mod strokes;
pub mod view;
pub mod warmth;

use tentzhen_massage_parts::Felt;
use tentzhen_touch::had::Account;
use tentzhen_touch::keeper::{Holds, Rule};
use tentzhen_touch::map::{Area, Map, Most};

/// How long a turn is, in milliseconds.
pub const TURN: u32 = 12;
/// Nothing strong goes on with less than this left of the last sign that they are awake, in
/// milliseconds.
const DOZES: u64 = 10_000;

/// What the app is let see.
#[derive(Clone, Copy)]
pub struct Sees<'a> {
    pub felt: &'a Felt,
    pub map: &'a Map,
    /// What each patch of them has had.
    pub had: &'a Account,
    /// The most the person lets anything press with.
    pub most: i32,
    /// What each hand is set to press with now, as the guard reckons it. A breath has it press with
    /// a little more or less.
    pub set: [i32; 2],
    /// How long the last sign that they are awake still counts, in milliseconds.
    pub awake_for: u64,
    /// Whether a helper has said yes to cups.
    pub cups: bool,
    /// Why the guard moves the hands itself, if it does.
    pub holds: Option<Holds>,
    /// The rule that what it asked last broke, if one was.
    pub refused: Option<Rule>,
}

impl Sees<'_> {
    /// How far along a hand is on the person, as the map was made, before any shift.
    fn along(&self, hand: usize) -> i32 {
        self.felt.hands[hand].along - self.map.moved().0
    }

    /// The place on the person that is under a hand, as the map was made.
    fn under(&self, hand: usize) -> Area {
        let along = self.along(hand);
        let across = self.felt.hands[hand].across - self.map.moved().1;
        Area {
            along: (along, along),
            across: (across, across),
        }
    }
}

/// What may be done at a place at the most, for a tool that reaches so far ([`Map::most`]). Nearly
/// all that a long turn does is this, so the tests count it.
fn most(map: &Map, place: &Area, reach: i32) -> Option<Most> {
    #[cfg(test)]
    tests::finder::judges(place, reach);
    map.most(place, reach)
}

#[cfg(test)]
mod tests;
