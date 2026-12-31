//! The map: how high the person is, in patches of 2 cm by 2 cm, and what kind of place each is.
//!
//! The guard makes it itself with the hands' distance sensors, well over the person ([`Scan`]). It
//! guesses three lines from the shape ([`Lines`]), and a helper says whether they are right. Until
//! then, and wherever it has not seen, nothing may touch. An app can add to what is kept off
//! ([`Map::keep_off`]), and nothing takes such a mark away.
//!
//! Places are in micrometres on the table, as `tentzhen_massage_parts` has them. The sizes of the
//! kinds are made up.

use tentzhen_dock::Aim;
use tentzhen_massage_parts::{FEET, Felt, HANDS, Tool, Wanted};
use tentzhen_pages::shared;

pub const PATCH: i32 = 20_000;
pub const ROWS: usize = 40;
pub const COLUMNS: usize = 24;
const FIRST: i32 = 100_000;
const LEFT: i32 = -240_000;

/// How near to what is kept off a hand may work. The lines may be 5 mm off, the person 5 more
/// before a shift is noticed, and then they go on while the hand lets go: in a tenth of a second
/// when it presses, and a third when it is a cup.
pub const LOOSE: i32 = 20_000;
const LOOSE_CUP: i32 = 35_000;
/// What is lower than this over the table is the table, or a cloth on it.
pub const LYING: i32 = 60_000;
/// How much higher than what lies nearer the middle an arm beside the body is, in micrometres. The
/// two sides of a back are higher than the spine between them by less.
const BESIDE: i32 = 25_000;
/// As high as anyone is, for where nothing was seen.
pub const UNSEEN: i32 = 340_000;
/// How high the hands are while they look.
const LOOKING: i32 = 400_000;

/// Part of the table: from and to, along and across.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub along: (i32, i32),
    pub across: (i32, i32),
}

impl Area {
    pub fn wider(self, by: i32) -> Self {
        Self {
            along: (self.along.0 - by, self.along.1 + by),
            across: (self.across.0 - by, self.across.1 + by),
        }
    }

    /// How far a place is from it, squared, in millimetres.
    fn far(&self, along: i32, across: i32) -> i32 {
        let off = |(from, to): (i32, i32), at: i32| ((from - at).max(at - to).max(0) + 999) / 1_000;
        let (up, over) = (off(self.along, along), off(self.across, across));
        up * up + over * over
    }
}

/// What may be done at the most in a place, with all that a tool covers counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Most {
    /// In thousandths of a newton, and in pascals.
    pub force: i32,
    pub pressure: i32,
    pub cups: bool,
}

const MUSCLE: Most = Most {
    force: 60_000,
    pressure: 30_000,
    cups: true,
};
const TOPS: Most = Most {
    force: 35_000,
    pressure: 21_000,
    cups: false,
};
/// Thin cover over bone, and the low back over the kidneys.
const THIN: Most = Most {
    force: 15_000,
    pressure: 13_000,
    cups: false,
};

impl Most {
    fn and(self, other: Self) -> Self {
        Self {
            force: self.force.min(other.force),
            pressure: self.pressure.min(other.pressure),
            cups: self.cups && other.cups,
        }
    }
}

/// The lines the rest is measured from: the hips' edge and the neck's, along, and the spine,
/// across.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lines {
    pub hips: i32,
    pub neck: i32,
    pub middle: i32,
}

/// Which rows of patches have changed since it was last asked, a bit for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rows(u64);

const _: () = assert!(ROWS < 64);

impl Rows {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self((1 << ROWS) - 1);

    pub(crate) fn add(&mut self, row: usize) {
        self.0 |= 1 << row;
    }

    pub fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn iter(self) -> impl Iterator<Item = usize> {
        (0..ROWS).filter(move |row| self.0 >> row & 1 == 1)
    }
}

/// One row of a map's: how high each patch is, whether it is kept off, and how far the body goes to
/// each side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    high: [Option<i32>; COLUMNS],
    kept_off: [bool; COLUMNS],
    sides: (i32, i32),
}

#[derive(Clone)]
pub struct Map {
    /// How high each patch is, once it is seen.
    high: [[Option<i32>; COLUMNS]; ROWS],
    kept_off: [[bool; COLUMNS]; ROWS],
    /// For each row, how far the body goes to each side.
    sides: [(i32, i32); ROWS],
    lines: Lines,
    /// How far the person has moved since, along and across.
    moved: (i32, i32),
    changed: Rows,
}

// The guard leaves them in a page for the app.
shared!(struct Lines { hips, neck, middle });
shared!(struct Row { high, kept_off, sides });

/// The middle of a patch.
pub fn middle(row: usize, column: usize) -> (i32, i32) {
    let at = |first: i32, n: usize| first + i32::try_from(n).unwrap_or(0) * PATCH + PATCH / 2;
    (at(FIRST, row), at(LEFT, column))
}

/// How well the feet say how far a person has moved, in micrometres.
const ROUGH: i32 = 5_000;

/// Where all that is on a patch now may have been, when the person has moved this far since.
pub(crate) fn before(row: usize, column: usize, by: (i32, i32)) -> Area {
    let (along, across) = middle(row, column);
    let at = (along - by.0, across - by.1);
    let own = Area {
        along: (at.0, at.0),
        across: (at.1, at.1),
    };
    own.wider(PATCH / 2 + ROUGH)
}

/// Whether all of an area is on the grid.
pub(crate) fn whole(area: &Area) -> bool {
    patch(area.along.0, area.across.0).is_some() && patch(area.along.1, area.across.1).is_some()
}

/// The patches whose middle is no further than `reach` from an area, and the one its own middle is
/// on: what a round tool covers when it goes through the area.
pub fn covered(area: &Area, reach: i32) -> impl Iterator<Item = (usize, usize)> + use<> {
    let area = *area;
    let own = patch(
        i32::midpoint(area.along.0, area.along.1),
        i32::midpoint(area.across.0, area.across.1),
    );
    let reach = reach / 1_000;
    touching(&area.wider(reach * 1_000)).filter(move |&(row, column)| {
        let (along, across) = middle(row, column);
        area.far(along, across) <= reach * reach || own == Some((row, column))
    })
}

/// Every patch any part of which is in an area.
pub(crate) fn touching(area: &Area) -> impl Iterator<Item = (usize, usize)> + use<> {
    let some = |(from, to): (i32, i32), first: i32, most: usize| {
        let at = |place: i32| usize::try_from((place - first).div_euclid(PATCH).max(0));
        let from = at(from).unwrap_or(0);
        let to = if to < first {
            0
        } else {
            (at(to).unwrap_or(0) + 1).min(most)
        };
        from..to
    };
    let columns = some(area.across, LEFT, COLUMNS);
    some(area.along, FIRST, ROWS).flat_map(move |row| columns.clone().map(move |c| (row, c)))
}

/// Where a back ends to one side of its highest patch: before the bare table, or before it goes up
/// again, which is an arm that lies beside it. A patch that was not seen says neither.
fn ends(high: &[Option<i32>; COLUMNS], out: impl Iterator<Item = usize>) -> Option<usize> {
    let (mut last, mut low) = (None, i32::MAX);
    for column in out {
        let Some(high) = high[column] else { continue };
        if high <= LYING || high > low.saturating_add(BESIDE) {
            break;
        }
        if high <= low {
            (last, low) = (Some(column), high);
        }
    }
    last
}

/// The patch a place is on.
fn patch(along: i32, across: i32) -> Option<(usize, usize)> {
    let row = usize::try_from((along - FIRST).div_euclid(PATCH)).ok()?;
    let column = usize::try_from((across - LEFT).div_euclid(PATCH)).ok()?;
    (row < ROWS && column < COLUMNS).then_some((row, column))
}

impl Map {
    /// The map of heights that were looked at, with the lines guessed. `None` when what lies there
    /// has no waist and no neck.
    fn of(high: [[Option<i32>; COLUMNS]; ROWS]) -> Option<Self> {
        let mut sides = [(0, 0); ROWS];
        for ((row, sides), high) in sides.iter_mut().enumerate().zip(&high) {
            let top = (0..COLUMNS).max_by_key(|column| high[*column]);
            let top = top.filter(|top| high[*top].is_some_and(|high| high > LYING));
            if let Some(top) = top {
                let first = ends(high, (0..top).rev()).unwrap_or(top);
                let last = ends(high, top + 1..COLUMNS).unwrap_or(top);
                // The edge is somewhere on the outermost patch, so it may be half of one in.
                *sides = (
                    middle(row, first).1 + PATCH / 2,
                    middle(row, last).1 - PATCH / 2,
                );
            }
        }
        let wide = |row: usize| sides[row].1 - sides[row].0;
        let widest = (0..ROWS).map(wide).max()?;
        let shoulders = (0..ROWS).rfind(|row| wide(*row) == widest)?;
        let neck = (shoulders..ROWS).find(|row| wide(*row) < widest * 6 / 10)?;
        // The waist is the narrowest between the first that is seen and the shoulders.
        let first = (0..ROWS).find(|row| wide(*row) > 0)?;
        let least = (first..shoulders).map(wide).min()?;
        let waist = (first..shoulders).filter(|row| wide(*row) == least);
        let (mut from, mut to, mut all, mut rows) = (shoulders, first, 0, 0);
        for row in waist {
            (from, to) = (from.min(row), to.max(row));
            all += i32::midpoint(sides[row].0, sides[row].1);
            rows += 1;
        }
        let waist = i32::midpoint(middle(from, 0).0, middle(to, 0).0);
        let neck = middle(neck, 0).0 - PATCH / 2;
        let lines = Lines {
            hips: waist - (neck - waist) * 35 / 100,
            neck,
            middle: all / rows,
        };
        (least > 100_000 && neck > waist + 200_000).then_some(Self {
            high,
            kept_off: [[false; COLUMNS]; ROWS],
            sides,
            lines,
            moved: (0, 0),
            changed: Rows::ALL,
        })
    }

    /// One on which nothing was seen, for who is told of another's row by row.
    pub const fn blank() -> Self {
        Self {
            high: [[None; COLUMNS]; ROWS],
            kept_off: [[false; COLUMNS]; ROWS],
            sides: [(0, 0); ROWS],
            lines: Lines {
                hips: 0,
                neck: 0,
                middle: 0,
            },
            moved: (0, 0),
            changed: Rows::ALL,
        }
    }

    pub fn row(&self, row: usize) -> Row {
        Row {
            high: self.high[row],
            kept_off: self.kept_off[row],
            sides: self.sides[row],
        }
    }

    /// Takes over a row of another map's, and what goes for all of that.
    pub fn set_row(&mut self, row: usize, to: Row) {
        (self.high[row], self.kept_off[row]) = (to.high, to.kept_off);
        self.sides[row] = to.sides;
        self.changed.add(row);
    }

    pub fn set_all(&mut self, lines: Lines, moved: (i32, i32)) {
        (self.lines, self.moved) = (lines, moved);
    }

    /// The rows that have changed since this was asked last: all of them on a new map.
    pub(crate) fn changed(&mut self) -> Rows {
        core::mem::replace(&mut self.changed, Rows::NONE)
    }

    /// All of it is as if it were new.
    pub(crate) fn has_changed(&mut self) {
        self.changed = Rows::ALL;
    }

    pub fn lines(&self) -> Lines {
        self.lines
    }

    /// A helper has looked where the hands' lights go, and says where the lines are.
    pub fn set_lines(&mut self, lines: Lines) {
        self.lines = lines;
    }

    pub fn moved(&self) -> (i32, i32) {
        self.moved
    }

    pub(crate) fn set_moved(&mut self, moved: (i32, i32)) {
        self.moved = moved;
    }

    /// The same area on the map as it was made.
    pub(crate) fn here(&self, area: &Area) -> Area {
        let back = |(from, to): (i32, i32), moved: i32| (from - moved, to - moved);
        Area {
            along: back(area.along, self.moved.0),
            across: back(area.across, self.moved.1),
        }
    }

    /// Keeps everything off an area from now on. It is one on the map as it was made ([`Self::here`]).
    pub fn keep_off(&mut self, here: &Area) {
        for (row, column) in touching(here) {
            self.kept_off[row][column] = true;
            self.changed.add(row);
        }
    }

    /// How many patches are kept off. It never gets less, so it says whether any was added.
    pub fn kept_off(&self) -> usize {
        self.kept_off.iter().flatten().filter(|off| **off).count()
    }

    /// Takes over what was kept off on the map before, of the same person, who has moved this far
    /// since that was made.
    pub(crate) fn keeps(&mut self, old: &Self, by: (i32, i32)) {
        for (row, kept_off) in self.kept_off.iter_mut().enumerate() {
            for (column, kept_off) in kept_off.iter_mut().enumerate() {
                *kept_off |= touching(&before(row, column, by)).any(|(r, c)| old.kept_off[r][c]);
            }
        }
    }

    /// How high the person is at a place, where it was seen.
    pub fn height(&self, along: i32, across: i32) -> Option<i32> {
        let (row, column) = patch(along - self.moved.0, across - self.moved.1)?;
        self.high[row][column]
    }

    /// The highest in an area. What was not seen, and what is past the grid's ends and
    /// sides, may be as high as anyone is: a person who lies to one side reaches past it,
    /// and so do arms. Each patch was read at its middle, and their sides are steep, so
    /// between two middles the higher counts.
    pub fn highest(&self, area: &Area) -> i32 {
        self.top(area, |high| high)
    }

    /// The lowest in an area, if all of it was seen.
    pub fn lowest(&self, area: &Area) -> Option<i32> {
        let here = self.here(area);
        let mut high = touching(&here.wider(PATCH / 2)).map(|(row, column)| self.high[row][column]);
        let all = whole(&here).then(|| high.try_fold(i32::MAX, |low, high| Some(low.min(high?))));
        all.flatten()
    }

    /// What a hand has to be over to be out of their way in an area. The bare table counts
    /// as high as anyone is: they may slide over it, and into the side of what is low
    /// there.
    pub fn clear(&self, area: &Area) -> i32 {
        self.top(area, |high| if high > LYING { high } else { UNSEEN })
    }

    fn top(&self, area: &Area, counts: impl Fn(i32) -> i32) -> i32 {
        let here = self.here(area);
        if !whole(&here) {
            return UNSEEN;
        }
        let between = here.wider(PATCH / 2);
        let high = touching(&between).map(|(row, column)| self.high[row][column]);
        high.map(|high| high.map_or(UNSEEN, &counts))
            .max()
            .unwrap_or(UNSEEN)
    }

    /// How far the skin leans from side to side at a place, in thousandths of a degree, from the
    /// patches beside it.
    pub fn lean(&self, along: i32, across: i32) -> Option<i32> {
        let (row, column) = patch(along - self.moved.0, across - self.moved.1)?;
        // Where the place is between two patches' middles, it leans as much as is between theirs.
        let lean = |column: usize| {
            let high = |column: usize| *self.high[row].get(column)?;
            let (left, right) = (high(column.checked_sub(1)?)?, high(column + 1)?);
            let slope = ((right - left) / (2 * PATCH / 1_000)).clamp(-1_000, 1_000);
            Some(slope * (45_000 + 15_640 * (1_000 - slope.abs()) / 1_000) / 1_000)
        };
        let off = across - self.moved.1 - middle(row, column).1;
        let beside = if off < 0 {
            column.checked_sub(1)?
        } else {
            column + 1
        };
        let (own, next) = (lean(column)?, lean(beside).or_else(|| lean(column))?);
        Some(own + (next - own) * (off.abs() / 20) / 1_000)
    }

    /// What may be done with a tool that goes through an area: what every place it covers bears.
    /// `None` where nothing may touch.
    pub fn most(&self, area: &Area, reach: i32) -> Option<Most> {
        let here = self.here(area).wider(reach);
        let Lines { hips, neck, middle } = self.lines;
        let up = (here.along.0 - hips, here.along.1 - hips);
        let shoulders = neck - hips;
        let out = (here.across.0 - middle, here.across.1 - middle);
        // Whether it comes nearer the spine than this.
        let within = |far: i32| out.0 < far && out.1 > -far;
        if up.0 < LOOSE || up.1 > shoulders - LOOSE || within(15_000 + LOOSE) {
            return None;
        }
        if up.1 > shoulders - 70_000 - LOOSE && within(70_000 + LOOSE) {
            return None;
        }
        let mut most = MUSCLE;
        if up.0 < 30_000 || up.1 > 40_000 && up.0 < 160_000 && within(110_000) {
            most = most.and(THIN);
        }
        if up.1 > shoulders - 70_000 {
            most = most.and(TOPS);
        }
        let beside_neck = up.1 > shoulders - 70_000 - LOOSE_CUP && within(70_000 + LOOSE_CUP);
        most.cups &= !beside_neck && !within(15_000 + LOOSE_CUP);
        for (row, column) in touching(&here) {
            self.high[row][column].filter(|_| !self.kept_off[row][column])?;
            let (left, right) = self.sides[row];
            let armpit = if up.1 > shoulders - 120_000 - LOOSE {
                45_000 + LOOSE
            } else {
                0
            };
            if here.across.0 < left + armpit || here.across.1 > right - armpit {
                return None;
            }
            if here.across.0 < left + 30_000 || here.across.1 > right - 30_000 {
                most = most.and(THIN);
            }
        }
        whole(&here).then_some(most)
    }
}

/// The weight on the table without what the hands press with: how much, and its middle.
pub(crate) fn weight(felt: &Felt) -> (i32, i32, i32) {
    let feet = felt.feet.iter().zip(FEET).map(|(on, at)| (*on, at));
    let hands = felt.hands.iter().map(|h| (-h.press, (h.along, h.across)));
    let (mut all, mut along, mut across) = (0, 0, 0);
    for (on, at) in feet.chain(hands) {
        let on = i64::from(on);
        all += on;
        along += on * i64::from(at.0);
        across += on * i64::from(at.1);
    }
    let part = |sum: i64| i32::try_from(sum / all.max(1)).unwrap_or(0);
    (i32::try_from(all).unwrap_or(0), part(along), part(across))
}

/// How the hands look: each goes over its own side in lanes, from the outside in, while the other
/// stays still over the person, so that a breath can be told from a shape.
pub struct Scan {
    high: [[Option<i32>; COLUMNS]; ROWS],
    /// The hand that looks, its lane, and whether it is on its way through it.
    hand: usize,
    lane: usize,
    through: bool,
    /// The least and the most the still hand has read in this half.
    breath: Option<(i32, i32)>,
    /// Where the person's weight was when it began.
    lay: Option<(i32, i32)>,
}

/// How far a person may move while they are looked over, by the feet, in micrometres. If it is more
/// it begins again, or half of the map would be of where they were.
const STIRS: u32 = 5_000;
/// How near a patch's middle it is read: at 400 mm each second and a turn of 12 ms there is a
/// reading every 4.8 mm.
const NEAR: u32 = 3_000;
const LANES: usize = COLUMNS / HANDS;
const LAST: i32 = FIRST + ROWS as i32 * PATCH - PATCH / 2;
/// Where the other hand stays: along, and out from the table's middle. It has to be over them, also
/// when they lie 2 cm to one side, or it can't tell their breath; and 12 cm from the lanes.
const STILL: (i32, i32) = (520_000, 130_000);

impl Default for Scan {
    fn default() -> Self {
        Self::new()
    }
}

impl Scan {
    pub fn new() -> Self {
        Self {
            high: [[None; COLUMNS]; ROWS],
            hand: 0,
            lane: 0,
            through: false,
            breath: None,
            lay: None,
        }
    }

    fn side(hand: usize) -> i32 {
        if hand == 0 { -1 } else { 1 }
    }

    fn column(&self) -> usize {
        if self.hand == 0 {
            self.lane
        } else {
            COLUMNS - 1 - self.lane
        }
    }

    /// Takes in what is read. Once all is seen it gives the map, or `None` in it when nobody's
    /// back is there.
    pub fn look(&mut self, felt: &Felt) -> Option<Option<Map>> {
        let (_, along, across) = weight(felt);
        let lay = self.lay.get_or_insert((along, across));
        if along.abs_diff(lay.0).max(across.abs_diff(lay.1)) > STIRS {
            *self = Self::new();
            return None;
        }
        let (looks, still) = (&felt.hands[self.hand], &felt.hands[1 - self.hand]);
        let place = (STILL.0, STILL.1 * Self::side(1 - self.hand));
        if looks.height != LOOKING
            || (still.along, still.across, still.height) != (place.0, place.1, LOOKING)
        {
            return None;
        }
        let back = LOOKING - still.distance;
        let (least, most) = self.breath.unwrap_or((back, back));
        self.breath = Some((least.min(back), most.max(back)));
        let column = self.column();
        if looks.across != middle(0, column).1 {
            return None;
        }
        let ends = [middle(0, 0).0, LAST];
        // It goes up one lane and down the next.
        let (from, to) = (ends[self.lane % 2], ends[1 - self.lane % 2]);
        self.through |= looks.along == from;
        if self.through
            && let Some((row, _)) = patch(looks.along, looks.across)
        {
            // Near the patch's middle, or the lanes beside each other, gone through one up and one
            // down, would be read at its two ends. It is over the still hand's own height now,
            // until the half is done.
            if looks.along.abs_diff(middle(row, column).0) <= NEAR {
                self.high[row][column] = Some(LOOKING - looks.distance - back);
            }
        }
        if !(self.through && looks.along == to) {
            return None;
        }
        (self.lane, self.through) = (self.lane + 1, false);
        if self.lane < LANES {
            return None;
        }
        let half = i32::midpoint(least, most);
        let own = if self.hand == 0 {
            0..LANES
        } else {
            LANES..COLUMNS
        };
        for row in &mut self.high {
            for high in row[own.clone()].iter_mut().flatten() {
                *high = (*high + half).max(0);
            }
        }
        (self.hand, self.lane, self.breath) = (self.hand + 1, 0, None);
        if self.hand < HANDS {
            return None;
        }
        self.hand = 0;
        Some(Map::of(self.high))
    }

    /// Where the hands are to be now.
    pub fn wanted(&self, felt: &Felt) -> Wanted {
        let mut wanted = Wanted::away();
        for (hand, wanted) in wanted.hands.iter_mut().enumerate() {
            let fast = |to| Aim {
                to,
                fastest: 400_000,
            };
            (wanted.tool, wanted.light) = (Tool::Broad, true);
            wanted.height = Aim {
                to: LOOKING,
                fastest: 100_000,
            };
            // Each keeps to its own side, so they are never in each other's way.
            if hand == self.hand {
                wanted.across = fast(middle(0, self.column()).1);
                let on = felt.hands[hand].across == wanted.across.to;
                let from = self.lane.is_multiple_of(2) == self.through;
                let end = if from { LAST } else { middle(0, 0).0 };
                wanted.along = fast(if on { end } else { felt.hands[hand].along });
            } else {
                wanted.across = fast(STILL.1 * Self::side(hand));
                wanted.along = fast(STILL.0);
            }
        }
        wanted
    }
}

#[cfg(test)]
mod tests {
    use super::{COLUMNS, Map, ROWS};

    /// What is as long and as wide as this, in patches, and as high all over.
    fn lies(long: usize, wide: usize) -> Option<Map> {
        let mut high = [[Some(0); COLUMNS]; ROWS];
        for row in high.iter_mut().skip(5).take(long) {
            for high in row.iter_mut().skip(4).take(wide) {
                *high = Some(150_000);
            }
        }
        Map::of(high)
    }

    /// Arms that lie at someone's sides are no part of the back, a patch away from it, or right
    /// beside it and higher than it is there: it ends where it does without them.
    #[test]
    fn arms_at_the_sides_are_no_ribs() {
        let shape = |arms: Option<(usize, [i32; 2])>| {
            let mut high = [[Some(0); COLUMNS]; ROWS];
            for (row, high) in high.iter_mut().enumerate().skip(5).take(30) {
                // The hips, the waist, the ribs, the shoulders and the neck: so many patches to
                // each side.
                let half = match row {
                    5..=9 => 7,
                    10..=16 => 6,
                    17..=26 => 8,
                    27..=30 => 9,
                    _ => 3,
                };
                for (column, high) in high.iter_mut().enumerate() {
                    let out = if column < 12 {
                        11 - column
                    } else {
                        column - 12
                    };
                    if out < half {
                        // Lower and lower from beside the spine.
                        *high = Some(200_000 - out as i32 * 7_000);
                    }
                    let arm = arms.filter(|_| row <= 26);
                    let arm =
                        arm.and_then(|(gap, arm)| arm.get(out.checked_sub(half + gap)?).copied());
                    *high = arm.or(*high);
                }
            }
            Map::of(high).unwrap()
        };
        let without = shape(None);
        for arms in [
            (0, [195_000, 195_000]),
            // Lower than the ribs' edge on its far side.
            (0, [195_000, 130_000]),
            (1, [195_000, 195_000]),
            (1, [90_000, 90_000]),
        ] {
            let with = shape(Some(arms));
            assert_eq!(
                (with.sides, with.lines),
                (without.sides, without.lines),
                "{arms:?}"
            );
        }
    }

    /// Something too short or too narrow to be a back gets no map. A box that is as long and as
    /// wide as one does: that is for the helper to see.
    #[test]
    fn a_cushion_gets_no_map() {
        assert!(lies(30, 15).is_some());
        assert!(lies(30, 5).is_none(), "narrow");
        assert!(lies(18, 15).is_none(), "short");
        assert!(lies(0, 0).is_none(), "nobody");
    }

    impl Map {
        /// As if this patch had not been seen.
        pub(crate) fn misses(&mut self, row: usize, column: usize) {
            self.high[row][column] = None;
        }
    }
}
