//! The brain that docks to machines (`docs/machine-dock.md`, stage 2), as the rules of each of its
//! parts, with no standard library and no allocation:
//!
//! - [`kinds`]: the brain's own file for each kind of machine it can move, with its limits and its
//!   apps, and the check of one place against them;
//! - [`guard`]: the only part that speaks to the machine. It checks what the live app asks and
//!   stops the machine when the panel says so, or stops saying anything;
//! - [`care`]: what the guard keeps besides for a machine that touches people;
//! - [`panel`]: the menu and the keys;
//! - [`apps`]: the checkup, one that goes back and forth, one that draws a [`path`], and the
//!   massage (`firmware/masseur`);
//! - [`screen`]: what the person sees, sent a few bytes at a time;
//! - [`pretend`]: two of the machines, which are made up, as the massage table is
//!   (`firmware/massage`);
//! - [`parts`] and [`outside`]: each part with the pages it shares with the others, as it runs in a
//!   partition of its own; and [`wild`], an app that was taken over;
//! - [`cable`]: the guard's end of a serial line to the machine, in the place of two of those
//!   pages;
//! - [`world`]: all of them in one program, a turn each, for the tests and for playing with on a
//!   computer (`cargo run -p tentzhen-menu --example play`);
//! - [`stands`]: a part that stands still on purpose, for a trial. No part above uses it.
//!
//! In [`world`] nothing keeps the parts apart but this program's own manners. That is seL4's to do
//! (`riscv-computer/brain`).

#![no_std]
#![forbid(unsafe_code)]

pub mod apps;
pub mod cable;
pub mod care;
pub mod guard;
pub mod kinds;
pub mod outside;
pub mod panel;
pub mod parts;
pub mod path;
pub mod pretend;
pub mod screen;
pub mod stands;
pub mod wild;
pub mod world;

#[cfg(test)]
mod tests;
