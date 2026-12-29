//! A pretend massage table (`docs/massage-table.md`), with no standard library and no allocation.
//! Its parts by name are in a crate of their own, `firmware/massage-parts`. Here are:
//!
//! - [`body`]: a pretend person lying on it, who breathes, moves, warms up, and can be harmed;
//! - [`table`]: the machine's end of the dock with its two hands, which let go by themselves;
//! - [`judge`]: what would have hurt the person. It sees what is so and not what the sensors say,
//!   and it takes nothing from the brain;
//! - [`room`]: the three together, for the tests.
//!
//! **Every number of the body's and the table's is made up,** and most of the judge's lines are
//! too: each says so, or says where it is from. So "no harm" here says that the judge's lines were
//! kept, and nothing of what is safe for a person.
//!
//! The brain's side, its guard's rules for this table, is `firmware/touch`. No app is written yet.

#![no_std]
#![forbid(unsafe_code)]

pub mod body;
pub mod judge;
pub mod room;
pub mod table;

pub use tentzhen_massage_parts as parts;

#[cfg(test)]
mod tests;
