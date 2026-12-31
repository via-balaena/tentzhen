//! One hand, on its way to where it is to be: with the tool that is wanted, warm, over the place,
//! and then softly down.

use tentzhen_dock::Aim;
use tentzhen_massage_parts::{HandWanted, Tool};
use tentzhen_touch::had::pressure;
use tentzhen_touch::keeper::{AHEAD, heeds};
use tentzhen_touch::map::{Area, Map};

use crate::{Sees, warmth};

/// Where a hand is to be, and how. The place is as the map was made, before any shift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Goal {
    pub tool: Tool,
    pub along: i32,
    pub across: i32,
    /// In thousandths of a newton.
    pub press: i32,
    /// In micrometres each second.
    pub speed: u32,
    /// How high over the table it comes down slowly from, if that is higher than it has to be.
    pub slow: i32,
}

/// What a hand presses with as it comes down, and as it rests.
pub const REST: i32 = 4_000;
/// How far over what is wanted a press may be for the hand to glide on.
const EASED: i32 = 4_000;
/// What it lands with: firm skin gives so little that more is there at once, as a knock.
pub const LANDS: i32 = 2_000;
/// How high it goes from place to place.
const HIGH: i32 = 400_000;
/// How warm the tool's face is to be before it touches.
const WARM: i32 = 33_000;

/// How far ahead of a hand the guard looks at the fastest stroke here, in micrometres.
pub const AT_ONCE: i32 = 80_000 / 1_000 * AHEAD;
/// How far apart the places are that a way is judged at.
pub const STEP: i32 = 10_000;

/// Whether a tool may press this hard all along a way, which is as the map was made, and hold there
/// if it is a cup. The guard judges the short way ahead of a hand, so this goes by short steps too,
/// and so far beyond each.
pub fn bears(map: &Map, tool: Tool, press: i32, way: &Area, beyond: i32) -> bool {
    steps(way, beyond).all(|step| bears_at_once(map, tool, press, &step))
}

/// The short steps that a way is judged by.
pub fn steps(way: &Area, beyond: i32) -> impl Iterator<Item = Area> + use<> {
    let way = *way;
    let (from, to) = way.along;
    let steps = (from..=(to - 1).max(from)).step_by(STEP.unsigned_abs() as usize);
    steps.map(move |from| Area {
        along: (from, (from + beyond).min(to)),
        ..way
    })
}

/// The same for one step. Where a tool may press on a step it may on any part of it.
pub fn bears_at_once(map: &Map, tool: Tool, press: i32, step: &Area) -> bool {
    let moved = map.moved();
    let now = Area {
        along: (step.along.0 + moved.0, step.along.1 + moved.0),
        across: (step.across.0 + moved.1, step.across.1 + moved.1),
    };
    let most = crate::most(map, &now, tool.reach());
    most.is_some_and(|most| {
        most.force >= press
            && most.pressure >= pressure(press, tool.area())
            && (most.cups || tool != Tool::Cup)
    })
}

/// How fast its press may go to what is wanted: this, or as fast as the wheel has to be obeyed. A
/// breath or a cough that presses it harder is no reason to go faster than that.
fn eases(sees: &Sees, hand: usize, usual: u32) -> u32 {
    let felt = sees.felt.hands[hand].press.min(sees.most + 1);
    heeds(sees.set[hand].max(felt), sees.most).max(usual)
}

pub fn touches(sees: &Sees, hand: usize) -> bool {
    sees.felt.hands[hand].press > 500
}

/// Whether it has this tool on them, on the lane that is wanted.
pub fn is_on(sees: &Sees, hand: usize, goal: &Goal) -> bool {
    let felt = &sees.felt.hands[hand];
    let across = goal.across + sees.map.moved().1;
    touches(sees, hand) && felt.tool == goal.tool.number() && felt.across.abs_diff(across) < 3_000
}

/// Whether it may go to its goal without leaving the skin: it has the tool on them, and everything
/// between bears it.
pub fn slides(sees: &Sees, hand: usize, goal: &Goal) -> bool {
    let has = sees.felt.hands[hand].tool == goal.tool.number() && touches(sees, hand);
    let here = sees.under(hand);
    let way = Area {
        along: (here.along.0.min(goal.along), here.along.0.max(goal.along)),
        across: (
            here.across.0.min(goal.across),
            here.across.0.max(goal.across),
        ),
    };
    has && bears(sees.map, goal.tool, goal.press, &way, AT_ONCE)
}

/// Lies still and light where it is, whatever tool it has.
pub fn rests(sees: &Sees, hand: usize) -> HandWanted {
    let felt = &sees.felt.hands[hand];
    let mut wanted = still(sees, hand);
    wanted.press = Aim {
        to: REST.min(sees.most),
        fastest: eases(sees, hand, if felt.press > REST { 20_000 } else { 8_000 }),
    };
    wanted.height = Aim {
        to: 0,
        fastest: 20_000,
    };
    wanted
}

/// Stays where it is in the air.
pub fn waits(sees: &Sees, hand: usize) -> HandWanted {
    still(sees, hand)
}

/// Leaves them over a few seconds: the press goes first.
pub fn leaves(sees: &Sees, hand: usize) -> HandWanted {
    let felt = &sees.felt.hands[hand];
    let mut wanted = still(sees, hand);
    if felt.press > 1_000 {
        wanted.press.fastest = eases(sees, hand, 1_500);
        wanted.height = Aim {
            to: 0,
            fastest: 20_000,
        };
    } else {
        wanted.height = Aim {
            to: HIGH,
            fastest: 60_000,
        };
    }
    wanted
}

/// The height over the table that a tool comes down slowly from at its place.
pub fn near(sees: &Sees, goal: &Goal) -> i32 {
    let moved = sees.map.moved();
    let (along, across) = (goal.along + moved.0, goal.across + moved.1);
    let here = Area {
        along: (along, along),
        across: (across, across),
    };
    sees.map.clear(&here.wider(goal.tool.reach())) + 60_000
}

/// Whether it is over its place with the tool on, and warm, to come down.
pub fn is_over(sees: &Sees, hand: usize, goal: &Goal) -> bool {
    let felt = &sees.felt.hands[hand];
    let moved = sees.map.moved();
    let along = felt.along.abs_diff(goal.along + moved.0);
    let across = felt.across.abs_diff(goal.across + moved.1);
    let fits = felt.tool == goal.tool.number() && felt.locked != 0;
    fits && felt.face >= WARM && along.max(across) < 1_000
}

/// One turn of its way to its goal along the skin.
pub fn glides(sees: &Sees, hand: usize, goal: &Goal) -> HandWanted {
    let moved = sees.map.moved();
    let press = sees.felt.hands[hand].press;
    let mut wanted = rests(sees, hand);
    wanted.press = Aim {
        to: goal.press.min(sees.most),
        fastest: eases(sees, hand, 8_000),
    };
    // It eases before it goes on: where it goes next may have had only light strokes.
    if press <= wanted.press.to + EASED {
        wanted.along = Aim {
            to: goal.along + moved.0,
            fastest: goal.speed,
        };
        wanted.across = Aim {
            to: goal.across + moved.1,
            fastest: 20_000,
        };
    }
    wanted
}

/// One turn of its way to its goal.
pub fn goes(sees: &Sees, hand: usize, goal: &Goal) -> HandWanted {
    let felt = &sees.felt.hands[hand];
    let moved = sees.map.moved();
    let place = (goal.along + moved.0, goal.across + moved.1);
    if slides(sees, hand, goal) {
        return glides(sees, hand, goal);
    }
    if touches(sees, hand) {
        return leaves(sees, hand);
    }
    let mut wanted = still(sees, hand);
    wanted.height = Aim {
        to: HIGH,
        fastest: 150_000,
    };
    if !is_over(sees, hand, goal) {
        // Up first, then to the place, changing its tool and warming it on the way.
        if felt.height >= HIGH - 20_000 {
            wanted.tool = goal.tool;
            wanted.along = Aim {
                to: place.0,
                fastest: 200_000,
            };
            wanted.across = Aim {
                to: place.1,
                fastest: 200_000,
            };
        }
    } else {
        // Slowly once it is near, and soft when it lands.
        let near = near(sees, goal).max(goal.slow);
        wanted.press = Aim {
            to: LANDS.min(sees.most),
            fastest: 8_000,
        };
        wanted.height = if felt.height > near + 1_000 {
            Aim {
                to: near,
                fastest: 100_000,
            }
        } else {
            Aim {
                to: 0,
                fastest: 20_000,
            }
        };
    }
    wanted
}

/// Where it is, with its tool warm and flat on the skin's lean, and all else off.
fn still(sees: &Sees, hand: usize) -> HandWanted {
    let felt = &sees.felt.hands[hand];
    let mut wanted = HandWanted::away(hand);
    // What is read is a turn old. At any speed a hand that is sent there goes back and forth, and
    // they feel it tremble.
    let stay = |to| Aim { to, fastest: 0 };
    (wanted.along, wanted.across) = (stay(felt.along), stay(felt.across));
    wanted.height = stay(felt.height);
    wanted.roll = Aim {
        to: sees.map.lean(felt.along, felt.across).unwrap_or(0),
        fastest: 60_000,
    };
    wanted.tool = Tool::of(felt.tool).unwrap_or(Tool::Broad);
    wanted.warmth = warmth::TOOL;
    wanted
}
