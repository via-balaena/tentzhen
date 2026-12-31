//! Where the hands may go, looked for a few ways a turn.
//!
//! There are some hundreds of ways to judge, and to judge them all at once took longer than an app
//! may be silent for on a slow computer: then the machine stops (`docs/machine-dock.md`, "What
//! running it apart found"). So an app asks a [`Finder`] in each turn until it has the answer, and
//! the hands rest meanwhile. What was found so far is kept from turn to turn, so an app asks for
//! all it wants from the first, each time, and gets as far as the first thing that isn't found yet.

use core::task::Poll;

use tentzhen_massage_parts::Tool;
use tentzhen_touch::map::{Lines, Map};

use crate::strokes::Lane;

/// How many ways out from the spine are judged in a turn, all along on both sides.
pub const EACH: u32 = 5;
/// The most things one app looks for.
const LOOKS: usize = 5;

/// The ways there are for a tool and a press: so far out from the spine, by such steps, in
/// micrometres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ways {
    pub tool: Tool,
    pub press: i32,
    pub out: (i32, i32),
    pub by: i32,
}

impl Ways {
    /// Every one from so far out.
    pub const fn from(tool: Tool, press: i32, out: i32) -> Self {
        Self {
            tool,
            press,
            out: (out, 130_000),
            by: 1_000,
        }
    }

    /// Only those that are so far out.
    pub const fn at(tool: Tool, press: i32, out: i32) -> Self {
        Self {
            tool,
            press,
            out: (out, out + 1),
            by: 1_000,
        }
    }
}

/// How far one look has come.
#[derive(Clone, Copy, Debug)]
struct Look {
    ways: Ways,
    /// How far out it goes on.
    out: i32,
    /// The best so far, and what it is worth.
    best: Option<(i32, Lane)>,
}

#[derive(Clone, Copy, Debug)]
pub struct Finder {
    looks: [Option<Look>; LOOKS],
    /// How many ways out are left to judge in this turn.
    left: u32,
    /// What the map was like when it began.
    map: Option<(Lines, usize)>,
}

impl Default for Finder {
    fn default() -> Self {
        Self::new()
    }
}

impl Finder {
    pub const fn new() -> Self {
        Self {
            looks: [None; LOOKS],
            left: 0,
            map: None,
        }
    }

    /// A turn begins. If the map is another than when it began, so does all of it.
    pub fn turn(&mut self, map: &Map) {
        let now = Some((map.lines(), map.kept_off()));
        if self.map != now {
            *self = Self {
                map: now,
                ..Self::new()
            };
        }
        self.left = EACH;
    }

    /// The one of these ways that is worth the most, the nearest to the spine of those worth as
    /// much, and the lowest of those. What is worth nothing at all is no way. `which` says which of
    /// the things it looks for this is.
    pub fn best(
        &mut self,
        map: &Map,
        which: usize,
        ways: Ways,
        worth: impl Fn(&Lane) -> Option<i32>,
    ) -> Poll<Option<Lane>> {
        let begins = Look {
            ways,
            out: ways.out.0,
            best: None,
        };
        let look = self.looks[which].get_or_insert(begins);
        if look.ways != ways {
            *look = begins;
        }
        while look.out < ways.out.1 {
            if self.left == 0 {
                return Poll::Pending;
            }
            self.left -= 1;
            for lane in Lane::each_at(map, ways.tool, ways.press, look.out) {
                let worth = worth(&lane);
                if worth > look.best.map(|(worth, _)| worth) {
                    look.best = worth.map(|worth| (worth, lane));
                }
            }
            look.out += ways.by;
        }
        Poll::Ready(look.best.map(|(_, lane)| lane))
    }

    /// The longest of them.
    pub fn longest(&mut self, map: &Map, which: usize, ways: Ways) -> Poll<Option<Lane>> {
        self.best(map, which, ways, |lane| Some(lane.long()))
    }
}
