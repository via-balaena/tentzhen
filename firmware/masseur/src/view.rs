//! The back seen from above, in characters: the head to the right, and the first hand's side at the
//! top.

use tentzhen_massage_parts::HandFelt;
use tentzhen_touch::keeper::touches;
use tentzhen_touch::map::{self, Area, LYING};

use crate::Sees;

pub const ROWS: usize = 11;
pub const COLUMNS: usize = 40;

/// How far a character goes, along and across, in micrometres, and how much of them is shown before
/// the hips' edge.
const WIDE: i32 = 16_000;
const HIGH: i32 = 36_000;
const BEFORE: i32 = 60_000;

/// What a cell shows. The later ones go over the earlier.
pub const BARE: u8 = b' ';
pub const SKIN: u8 = b'.';
/// Touched for ten seconds, and for a minute.
pub const TOUCHED: u8 = b':';
pub const WORKED: u8 = b'+';
/// Nothing may touch it: the spine, a sore place, or where the person said "not here".
pub const KEPT_OFF: u8 = b'x';
/// The hands, over them and on them.
pub const OVER: [u8; 2] = *b"ab";
pub const ON: [u8; 2] = *b"AB";

pub fn draw(sees: &Sees) -> [[u8; COLUMNS]; ROWS] {
    let lines = sees.map.lines();
    let moved = sees.map.moved();
    let index = |n: usize| i32::try_from(n).unwrap_or(0);
    let middle = index(ROWS / 2);
    let mut cells = [[BARE; COLUMNS]; ROWS];
    for (row, line) in cells.iter_mut().enumerate() {
        for (column, cell) in line.iter_mut().enumerate() {
            let along = lines.hips + moved.0 - BEFORE + index(column) * WIDE + WIDE / 2;
            let across = lines.middle + moved.1 + (index(row) - middle) * HIGH;
            *cell = skin(sees, along, across);
        }
    }
    for (hand, felt) in sees.felt.hands.iter().enumerate() {
        let (row, column) = place(sees, felt);
        let shows = if touches(felt) { ON } else { OVER };
        let cell = cells.get_mut(row).and_then(|line| line.get_mut(column));
        if let (Some(cell), Some(shows)) = (cell, shows.get(hand)) {
            *cell = *shows;
        }
    }
    cells
}

/// The cell a hand is in, or the nearest at the edge.
pub fn place(sees: &Sees, felt: &HandFelt) -> (usize, usize) {
    let lines = sees.map.lines();
    let moved = sees.map.moved();
    let along = (felt.along - lines.hips - moved.0 + BEFORE).div_euclid(WIDE);
    let across = (felt.across - lines.middle - moved.1 + HIGH / 2).div_euclid(HIGH);
    let within = |at: i32, most: usize| usize::try_from(at.max(0)).unwrap_or(0).min(most - 1);
    let middle = i32::try_from(ROWS / 2).unwrap_or(0);
    (within(across + middle, ROWS), within(along, COLUMNS))
}

fn skin(sees: &Sees, along: i32, across: i32) -> u8 {
    let here = Area {
        along: (along, along),
        across: (across, across),
    };
    let lies = sees.map.height(along, across);
    if lies.is_none_or(|high| high <= LYING) {
        return BARE;
    }
    if crate::most(sees.map, &here, 0).is_none() {
        return KEPT_OFF;
    }
    let moved = sees.map.moved();
    let then = Area {
        along: (along - moved.0, along - moved.0),
        across: (across - moved.1, across - moved.1),
    };
    let touched = map::covered(&then, 0).map(|(row, column)| sees.had.at(row, column).touched);
    match touched.max() {
        Some(60_000..) => WORKED,
        Some(10_000..) => TOUCHED,
        _ => SKIN,
    }
}
