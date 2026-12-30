//! What the brain's guard holds a machine that touches people to (`docs/massage-table.md`, "What
//! the guard has to learn"), with no standard library and no allocation:
//!
//! - [`map`]: how high the person is and what kind of place each patch of them is, made by the
//!   guard itself and checked by a helper;
//! - [`had`]: what each patch has had, of pressure, suction, heat, vibration and lotion;
//! - [`keeper`]: a rule for everything that can be asked, and what ends a run;
//! - [`session`]: that the person is looked over and the map checked before an app is heard.
//!
//! **An app's ask is allowed or refused whole,** and never trimmed. While one is refused the keeper
//! asks for a light rest itself, so that a bad ask is not a hand gone at once.
//!
//! The numbers are made up but where they say where they are from. That no rule was broken says
//! that these numbers were kept, and nothing of what is safe for a person.

#![no_std]
#![forbid(unsafe_code)]

pub mod had;
pub mod keeper;
pub mod map;
pub mod session;

#[cfg(test)]
mod tests;
