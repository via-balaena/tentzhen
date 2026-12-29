//! The massage app (`docs/massage-table.md`, "One app, with smaller apps inside"), with no standard
//! library and no allocation:
//!
//! - [`conductor`]: says which smaller app has the hands. There is one so far;
//! - [`strokes`]: long strokes along both sides of the spine, from light to firm and back;
//! - [`hand`]: how a hand gets a tool on, warms it, comes down softly, and leaves;
//! - [`view`]: the back seen from above, for a screen.
//!
//! **Nothing here is trusted.** The guard's rules (`firmware/touch`) allow what it asks or refuse
//! it whole. It has no clock but its turns, and no memory of where the hands should be: each turn
//! it goes by what is read, so after a shift, a rest or a refusal it finds its own way back.

#![no_std]
#![forbid(unsafe_code)]

pub mod conductor;
pub mod hand;
pub mod strokes;
pub mod view;

use tentzhen_massage_parts::Felt;
use tentzhen_touch::had::Account;
use tentzhen_touch::keeper::{Holds, Rule};
use tentzhen_touch::map::Map;

/// How long a turn is, in milliseconds.
pub const TURN: u32 = 12;

/// What the app is let see.
#[derive(Clone, Copy)]
pub struct Sees<'a> {
    pub felt: &'a Felt,
    pub map: &'a Map,
    /// What each patch of them has had.
    pub had: &'a Account,
    /// The most the person lets anything press with.
    pub most: i32,
    /// How long the last sign that they are awake still counts, in milliseconds.
    pub awake_for: u64,
    /// Why the guard moves the hands itself, if it does.
    pub holds: Option<Holds>,
    /// The rule that what it asked last broke, if one was.
    pub refused: Option<Rule>,
}

#[cfg(test)]
mod tests;
