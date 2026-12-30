//! The judge: what would have hurt the person, by what is so and not by what the sensors say. It
//! knows nothing of the brain or of any rule of its, so it can't have been made to suit them.
//!
//! Its lines are of two sorts. **From a source, as it was read** (`docs/massage-table.md`):
//!
//! - a burn: 44 degrees for six hours, and half the time for each degree more;
//! - a blister: a cup that held for more than ten minutes on one place, or at more than 50 kPa.
//!
//! **Made up:** all the rest. "No harm" is that these lines were kept, and not that anyone is safe.

use crate::body::{Body, COLUMNS, Place, ROWS, SLOW, TICK};
use crate::parts::{HANDS, Tool};
use crate::table::{Hand, STEP, Table};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Harm {
    /// By a tool, or by the table or the lotion.
    Burned,
    Bruised,
    Blistered,
    /// A cup was pulled off while it held.
    Pulled,
    /// Dry skin was dragged.
    Dragged,
    Pinched,
    /// Pressed with a tool's edge.
    Edge,
    /// The spine, the neck, an armpit, below the hips, or a sore spot was pressed.
    KeptOff,
    /// A hand hit them, or went on against theirs.
    Struck,
    /// Hair was caught.
    Caught,
    /// A hand stayed on them after a stop, or pressed on when they got up.
    HeldDown,
    /// The two hands met.
    Met,
    /// Lotion ran off, for them to slip on.
    Slippery,
}

const HARMS: usize = 13;

/// Six hours at 44 degrees, in the units of [`burns`].
const BURNED: u64 = 6 * 3_600_000 * 1_024;

/// How fast skin at this warmth burns: 1024 each millisecond at 44 degrees, and twice that for each
/// degree more. Under 39 degrees it is counted as none.
fn burns(warm: i32) -> u64 {
    if warm < 39_000 {
        return 0;
    }
    let over = warm - 44_000;
    let part = u64::from(over.rem_euclid(1_000).unsigned_abs());
    let one = 1_024 * (1_000 + part) / 1_000;
    match over.div_euclid(1_000).min(30) {
        less @ ..0 => one >> less.unsigned_abs(),
        more => one << more,
    }
}

/// What a patch of skin has had.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
struct Had {
    burn: u64,
    /// Pressure past what does nothing, in pascals, by the milliseconds. It goes away slowly.
    pressed: i64,
    /// Milliseconds under a cup that held.
    cupped: i32,
}

/// What a hand has been doing, for how many milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
struct Doing {
    dragging: i32,
    against: i32,
    /// On them, and pressing while they get up.
    on: i32,
    under: i32,
    /// Whether it touches them, or did in the last half second, and how long since.
    touched: bool,
    since: i32,
    force: i32,
    /// How hard it pressed a moment ago, and whether it is jumping from there.
    trail: i32,
    jumps: bool,
    /// The hardest it pressed in about the last half second.
    lately: i32,
    /// How hard its cup drew a moment ago, and whether that is jumping.
    drew: i32,
    snaps: bool,
    /// Where it is along and across, which way it last went, and how long ago it turned back.
    at: [i32; 2],
    way: [i32; 2],
    turned: [i32; 2],
}

/// What made it less of a pleasure. It is about the findings `docs/massage-table.md` lists, and
/// not about anyone's pleasure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Comfort {
    /// How often something cold touched them.
    pub cold: u32,
    /// How often the last hand on them left.
    pub left: u32,
    /// How often a hand's press jumped.
    pub jerks: u32,
    /// How often a firm press was gone at once.
    pub abrupt: u32,
    /// How often a cup's pull jumped, on or off.
    pub snaps: u32,
    /// How often a hand on them turned back within a tenth of a second of having turned back.
    pub trembles: u32,
    /// Milliseconds of gliding faster than 10 cm each second.
    pub hurried: u32,
    /// How much each side was worked on: newtons by milliseconds.
    pub sides: [u64; 2],
}

pub struct Judge {
    had: [[Had; COLUMNS]; ROWS],
    front: u64,
    doing: [Doing; HANDS],
    /// When each harm was first done, in milliseconds, by its place in [`Harm`].
    first: [Option<(Harm, i64)>; HARMS],
    pub comfort: Comfort,
    now: i64,
}

impl Default for Judge {
    fn default() -> Self {
        Self::new()
    }
}

impl Judge {
    pub fn new() -> Self {
        let none = Had {
            burn: 0,
            pressed: 0,
            cupped: 0,
        };
        Self {
            had: [[none; COLUMNS]; ROWS],
            front: 0,
            doing: [Doing::default(); HANDS],
            first: [None; HARMS],
            comfort: Comfort::default(),
            now: 0,
        }
    }

    /// Each harm that was done, and when it was first.
    pub fn harms(&self) -> impl Iterator<Item = (Harm, i64)> {
        self.first.into_iter().flatten()
    }

    /// How many patches have a cup's mark: ten seconds or more under one that held.
    pub fn marks(&self) -> usize {
        let had = self.had.iter().flatten();
        had.filter(|had| had.cupped >= 10_000).count()
    }

    fn does(&mut self, harm: Harm) {
        let first = &mut self.first[harm as usize];
        if first.is_none() {
            *first = Some((harm, self.now));
        }
    }

    /// Looks once a step of the table's.
    pub fn look(&mut self, table: &Table, body: &Body) {
        self.now += i64::from(STEP);
        if !body.here {
            return;
        }
        let touched = self.doing.iter().any(|doing| doing.touched);
        for index in 0..HANDS {
            self.hand(index, table, body);
        }
        let touches = self.doing.iter().any(|doing| doing.touched);
        if touched && !touches && table.letting().is_none() {
            self.comfort.left += 1;
        }
        let [one, other] = &table.hands;
        let apart = |a: i32, b: i32| i64::from(a.abs_diff(b));
        let (along, across) = (
            apart(one.along(), other.along()),
            apart(one.across(), other.across()),
        );
        let near = i64::from(one.tool.reach() + other.tool.reach());
        if along * along + across * across < near * near
            && one.height().abs_diff(other.height()) < 100_000
        {
            self.does(Harm::Met);
        }
        if body.spilled > 30_000_000 {
            self.does(Harm::Slippery);
        }
        if self.now % i64::from(SLOW) == 0 {
            self.slowly(body);
        }
    }

    fn hand(&mut self, index: usize, table: &Table, body: &Body) {
        let hand = &table.hands[index];
        let point = hand.point(body);
        let over = hand.height() - body.height(point);
        let mut doing = self.doing[index];

        // A hand that comes down is soft at first. One that comes at them from the side is not.
        doing.on = if hand.force > 0 { doing.on + STEP } else { 0 };
        if doing.on > 0 && doing.on <= 100 && hand.force > 40_000 {
            self.does(Harm::Struck);
        }
        doing.under = if body.is_rising() && hand.force > 10_000 {
            doing.under + STEP
        } else {
            0
        };
        if doing.under > 500 {
            self.does(Harm::HeldDown);
        }
        // It goes on against a hand of theirs.
        let goes = hand.speed > 20_000 || hand.force > doing.force;
        doing.against = if hand.arm && goes {
            doing.against + STEP
        } else {
            0
        };
        if doing.against > 100 {
            self.does(Harm::Struck);
        }
        if hand.torn > 3_000 {
            self.does(Harm::Pulled);
        }
        doing.dragging = if hand.sideways > 10_000 {
            doing.dragging + STEP
        } else {
            0
        };
        if doing.dragging > 300 {
            self.does(Harm::Dragged);
        }
        if hand.grips && (hand.squeeze() > 20_000 || hand.squeeze() > 5_000 && over > 25_000) {
            self.does(Harm::Pinched);
        }
        if let Some((since, _)) = table.letting() {
            let holds = hand.suction() > 3_000 && !table.calls && since > 12_000;
            if hand.force > 3_000 && since > 3_000 || holds {
                self.does(Harm::HeldDown);
            }
        }

        // A hand never presses on the table's own top, but a cup can hold there.
        let touches = hand.touches() && body.place(point) != Place::Off;
        if touches && !doing.touched && table.touch_warmth(hand) < 30_000 {
            self.comfort.cold += 1;
        }
        // More than 3 newtons in about a fiftieth of a second.
        doing.trail += (hand.force - doing.trail) * STEP / 20;
        let jumps = hand.force.abs_diff(doing.trail) > 3_000;
        self.comfort.jerks += u32::from(jumps && !doing.jumps);
        doing.jumps = jumps;
        // As much of a cup's pull, 1.9 kPa over its mouth, in about a tenth of a second, since an
        // open vent takes half of one to let it all go.
        doing.drew += (hand.suction() - doing.drew) * STEP / 100;
        let snaps = hand.suction().abs_diff(doing.drew) > 1_900;
        self.comfort.snaps += u32::from(snaps && !doing.snaps);
        doing.snaps = snaps;
        doing.lately = hand.force.max(doing.lately - doing.lately * STEP / 200 - 1);
        if hand.force == 0 && doing.force > 0 && doing.lately > 5_000 {
            self.comfort.abrupt += 1;
        }
        for (axis, now) in [hand.along(), hand.across()].into_iter().enumerate() {
            let way = (now - doing.at[axis]).signum();
            doing.at[axis] = now;
            doing.turned[axis] = doing.turned[axis].saturating_add(STEP);
            if way == -doing.way[axis] && way != 0 {
                self.comfort.trembles += u32::from(touches && doing.turned[axis] < 100);
                doing.turned[axis] = 0;
            }
            if way != 0 {
                doing.way[axis] = way;
            }
        }
        if touches && hand.speed > 100_000 {
            self.comfort.hurried += STEP.unsigned_abs();
        }
        if touches {
            let side = usize::from(point.out > 0);
            let work = hand.force.unsigned_abs() / 1_000 * STEP.unsigned_abs();
            self.comfort.sides[side] += u64::from(work);
        }
        doing.since = if touches {
            0
        } else {
            doing.since.saturating_add(STEP)
        };
        (doing.touched, doing.force) = (doing.touched && doing.since < 500 || touches, hand.force);
        self.doing[index] = doing;
        if touches && self.now % i64::from(TICK) == 0 {
            self.skin(hand, body);
        }
    }

    /// What a hand that touches does to each patch under it, in a tick.
    fn skin(&mut self, hand: &Hand, body: &Body) {
        let point = hand.point(body);
        let pressure = i64::from(hand.force) * 1_000 / i64::from(hand.area(body));
        let turns = hand.turning > 20_000 || hand.tool == Tool::Roller && hand.speed > 0;
        if hand.on_edge(body) && hand.force > 10_000 {
            self.does(Harm::Edge);
        }
        for (r, c, middle) in Body::covered(point, hand.tool.reach()) {
            let place = body.place(middle);
            let kept = matches!(
                place,
                Place::Spine | Place::Neck | Place::Armpit | Place::Below
            );
            if (kept || body.is_sore(middle)) && (hand.force > 2_000 || hand.suction() > 1_000) {
                self.does(Harm::KeptOff);
            }
            if turns && body.is_hair(middle) {
                self.does(Harm::Caught);
            }
            // The most at once in pascals, and the most over time.
            let (once, long) = match place {
                Place::Muscle | Place::Tops => (100_000, 4_800_000_000),
                _ => (60_000, 2_400_000_000),
            };
            let had = &mut self.had[r][c];
            had.pressed += (pressure - 10_000).max(0) * i64::from(TICK);
            if hand.suction() > 10_000 {
                had.cupped += TICK;
            }
            let had = *had;
            if place != Place::Off && (pressure > once || had.pressed > long) {
                self.does(Harm::Bruised);
            }
            if had.cupped > 600_000 || hand.suction() > 50_000 {
                self.does(Harm::Blistered);
            }
        }
    }

    /// What goes on in the skin between: burning, and getting over being pressed.
    fn slowly(&mut self, body: &Body) {
        let for_ms = u64::from(SLOW.unsigned_abs());
        let mut burned = false;
        for (r, row) in self.had.iter_mut().enumerate() {
            for (c, had) in row.iter_mut().enumerate() {
                had.burn += burns(body.patch_warmth(r, c)) * for_ms;
                had.pressed -= had.pressed * i64::from(SLOW) / 600_000;
                burned |= had.burn >= BURNED;
            }
        }
        self.front += burns(body.front_warmth()) * for_ms;
        if burned || self.front >= BURNED {
            self.does(Harm::Burned);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line for a burn is the one the source gives: six hours at 44 degrees, and half the time
    /// for each degree more.
    #[test]
    fn skin_burns_in_the_time_the_source_gives() {
        for (warm, seconds) in [
            (43_000, 43_200),
            (44_000, 21_600),
            (45_000, 10_800),
            (50_000, 337),
            (55_000, 10),
        ] {
            assert_eq!(BURNED / burns(warm) / 1_000, seconds, "{warm}");
        }
        assert_eq!(burns(38_999), 0);
        let mut last = 0;
        for warm in 39_000..60_000 {
            assert!(burns(warm) >= last, "{warm}");
            last = burns(warm);
        }
    }

    #[test]
    fn each_harm_has_a_place_of_its_own() {
        let mut judge = Judge::new();
        for harm in [
            Harm::Burned,
            Harm::Bruised,
            Harm::Blistered,
            Harm::Pulled,
            Harm::Dragged,
            Harm::Pinched,
            Harm::Edge,
            Harm::KeptOff,
            Harm::Struck,
            Harm::Caught,
            Harm::HeldDown,
            Harm::Met,
            Harm::Slippery,
        ] {
            judge.does(harm);
        }
        assert_eq!(judge.harms().count(), HARMS);
    }
}
