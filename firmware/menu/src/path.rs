//! A path: a list of places to go through, each with how fast to go to it. It is data, and the app
//! that draws it ([`crate::apps::Draw`]) knows nothing of what it draws. A printer's path would be
//! the same list with more in each place.

/// How many axes a path is for.
pub const AXES: usize = 3;

/// One place, and the speed along the line to it from the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stop {
    /// Across, up, and the pen's height, in micrometres.
    pub to: [i32; AXES],
    /// In micrometres each second.
    pub speed: u32,
}

const LIFTED: i32 = 3_000;
const TRAVEL: u32 = 80_000;
const DRAWN: u32 = 40_000;

const fn over(x: i32, y: i32) -> Stop {
    Stop {
        to: [x * 1_000, y * 1_000, LIFTED],
        speed: TRAVEL,
    }
}

const fn on(x: i32, y: i32) -> Stop {
    Stop {
        to: [x * 1_000, y * 1_000, 0],
        speed: DRAWN,
    }
}

/// A house with a door, 140 mm wide.
pub const HOUSE: &[Stop] = &[
    over(30, 20),
    on(30, 20),
    on(170, 20),
    on(170, 110),
    on(100, 180),
    on(30, 110),
    on(30, 20),
    over(30, 20),
    over(30, 110),
    on(30, 110),
    on(170, 110),
    over(170, 110),
    over(85, 20),
    on(85, 20),
    on(85, 70),
    on(115, 70),
    on(115, 20),
    over(115, 20),
    over(0, 0),
];
