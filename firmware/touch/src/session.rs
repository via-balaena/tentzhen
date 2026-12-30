//! One person's time on the table, as the guard has it: it looks them over itself, a helper says
//! whether the map's lines are right, and only then is an app heard.

use tentzhen_massage_parts::{Felt, Wanted};
use tentzhen_pages::shared;

use crate::keeper::{End, Keeper, Turn};
use crate::map::Scan;

/// How far it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The hands look, high over the person.
    Looks,
    /// The hands are away until a helper says that the map's lines are right.
    Checks,
    /// An app is heard.
    Open,
}

shared!(enum Stage { 0u8 Looks, 1u8 Checks, 2u8 Open });

pub struct Session {
    /// What the person and the helper do goes to it as it is.
    pub keeper: Keeper,
    scan: Scan,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self {
            keeper: Keeper::new(),
            scan: Scan::new(),
        }
    }

    pub fn stage(&self) -> Stage {
        if self.keeper.map().is_some() {
            Stage::Open
        } else if self.keeper.map_to_check().is_some() {
            Stage::Checks
        } else {
            Stage::Looks
        }
    }

    /// A run begins. A look that was not finished is begun again.
    pub fn begins(&mut self) {
        self.scan = Scan::new();
        self.keeper.begins();
    }

    /// One turn of the guard's while a run is on. What an app asks counts only once it is open.
    pub fn turn(&mut self, now: u64, felt: &Felt, ask: Option<&Wanted>) -> Turn {
        match self.stage() {
            Stage::Open => self.keeper.turn(now, felt, ask),
            Stage::Checks => self.keeper.turn(now, felt, Some(&Wanted::away())),
            Stage::Looks => {
                let wanted = self.scan.wanted(felt);
                let turn = self.keeper.turn(now, felt, Some(&wanted));
                match self.scan.look(felt) {
                    Some(Some(map)) => self.keeper.maps(map),
                    Some(None) => return Turn::End(End::Nobody),
                    None => {}
                }
                turn
            }
        }
    }
}
