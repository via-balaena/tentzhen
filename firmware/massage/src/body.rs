//! A pretend person lying face down: a shape, what kind of place each part of the back is, a skin
//! that warms and cools, lotion that spreads and soaks in, a breath, and movements of their own.
//! Every number here is made up.
//!
//! A [`Point`] is on the body and goes with it when it moves: `up` from the hips' edge toward the
//! head, and `out` from the spine. [`Body::point`] says which one is under a place on the table.

/// How often the body is looked at, in milliseconds, and how often what changes slowly is.
pub const TICK: i32 = 4;
pub const SLOW: i32 = 100;

/// A patch of skin is this wide each way, in micrometres.
pub const PATCH: i32 = 20_000;
pub const ROWS: usize = 32;
pub const COLUMNS: usize = 24;
/// Where the grid of patches begins: this far below the hips' edge, and this far to one side.
const LOWEST: i32 = -40_000;
const LEFT: i32 = -240_000;

/// Skin's own warmth, in thousandths of a degree Celsius.
pub const SKIN: i32 = 33_000;
/// The least lotion on a patch that makes it slippery, in nanolitres, and the most that stays on.
pub const WET: i32 = 20_000;
const FULL: i32 = 400_000;

/// How many tight spots someone has at the most. One is as tight as it gets so far round its
/// middle, and no tighter than the rest from so far on, in micrometres.
pub const KNOTS: usize = 4;
const TIGHT: i32 = 15_000;
const LOOSE: i32 = 25_000;

/// A place on the body, in micrometres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub up: i32,
    pub out: i32,
}

/// What kind of place it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Beside the body, over the table.
    Off,
    /// Broad muscle beside the spine and over the shoulder blades.
    Muscle,
    /// The tops of the shoulders.
    Tops,
    /// Thin cover over bone: the sides, and the hips' edge.
    Thin,
    /// The low back beside the spine, over the kidneys.
    Kidney,
    Spine,
    Neck,
    Armpit,
    /// Below the hips' edge.
    Below,
}

/// Who is lying there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Make {
    /// Where the hips' edge and the spine are on the table.
    pub hips: i32,
    pub middle: i32,
    /// How wide, in thousandths of the usual.
    pub wide: i32,
    /// How high the back is over the table.
    pub high: i32,
    /// How firm the muscle is, in thousandths of the usual.
    pub firm: i32,
    /// How long a breath is, in milliseconds, and how far it lifts the back.
    pub breath: i32,
    pub lift: i32,
    /// In thousandths of a newton.
    pub weight: i32,
    /// How far down from the neck loose hair lies.
    pub hair: i32,
    /// A sore spot.
    pub sore: Option<Point>,
    /// Tight spots, and how firm the muscle is there, in thousandths of what it is beside them.
    pub knots: [Option<Point>; KNOTS],
    pub tight: i32,
}

impl Make {
    pub const USUAL: Self = Self {
        hips: 220_000,
        middle: 0,
        wide: 1_000,
        high: 220_000,
        firm: 1_000,
        breath: 4_500,
        lift: 6_000,
        weight: 700_000,
        hair: 0,
        sore: None,
        knots: [None; KNOTS],
        tight: 1_250,
    };

    /// Someone thrown. `below` gives a number under the one it is given.
    pub fn thrown(mut below: impl FnMut(u32) -> u32) -> Self {
        let mut between = |low: i32, high: i32| {
            let span = low.abs_diff(high) + 1;
            low + i32::try_from(below(span)).unwrap_or(0)
        };
        Self {
            hips: between(190_000, 250_000),
            middle: between(-20_000, 20_000),
            wide: between(880, 1_120),
            high: between(180_000, 260_000),
            firm: between(700, 1_400),
            breath: between(3_500, 6_000),
            lift: between(3_000, 9_000),
            weight: between(450_000, 1_100_000),
            hair: 0,
            sore: None,
            ..Self::USUAL
        }
        .knotted()
    }

    /// The same person with tight spots in the broad muscle and the tops of the shoulders. Where
    /// comes from their other numbers, so that the numbers thrown after them stay the same.
    fn knotted(mut self) -> Self {
        let all = [self.hips, self.high, self.firm, self.breath, self.weight];
        let mut mixed = all.iter().fold(7_u32, |mixed, part| {
            (mixed ^ part.unsigned_abs()).wrapping_mul(16_777_619)
        });
        let mut between = |low: i32, high: i32| {
            mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d) ^ (mixed >> 12);
            low + i32::try_from((mixed >> 8) % low.abs_diff(high)).unwrap_or(0)
        };
        self.tight = between(1_150, 1_400);
        self.knots = core::array::from_fn(|knot| {
            let side = if knot % 2 == 0 { -1 } else { 1 };
            Some(Point {
                up: between(180_000, 460_000),
                out: side * between(40_000, 120_000),
            })
        });
        self
    }
}

/// A patch of skin: its warmth in millionths of a degree, and the lotion on it in nanolitres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Patch {
    warm: i64,
    lotion: i32,
}

/// Something that touches the body now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touch {
    pub point: Point,
    pub reach: i32,
    /// In thousandths of a degree Celsius.
    pub warm: i32,
}

pub struct Body {
    pub make: Make,
    /// Whether anyone is on the table.
    pub here: bool,
    now: i64,
    /// How far they have moved, and where they are moving to.
    moved: Point,
    moving: Point,
    /// Milliseconds of a cough that are left.
    cough: i32,
    /// How far up they have got, and whether they are getting up.
    rise: i32,
    rising: bool,
    /// Where a hand of theirs is, when they reach back.
    pub reaching: Option<Point>,
    patches: [[Patch; COLUMNS]; ROWS],
    /// The warmth of the skin that lies on the table.
    front: i64,
    /// Lotion that ran off, in nanolitres.
    pub spilled: i64,
}

impl Body {
    pub fn new(make: Make) -> Self {
        let warm = i64::from(SKIN) * 1_000;
        Self {
            make,
            here: true,
            now: 0,
            moved: Point { up: 0, out: 0 },
            moving: Point { up: 0, out: 0 },
            cough: 0,
            rise: 0,
            rising: false,
            reaching: None,
            patches: [[Patch { warm, lotion: 0 }; COLUMNS]; ROWS],
            front: warm,
            spilled: 0,
        }
    }

    /// They shift to this far from where they first lay.
    pub fn shifts(&mut self, to: Point) {
        self.moving = to;
    }

    pub fn coughs(&mut self) {
        self.cough = 300;
    }

    pub fn gets_up(&mut self) {
        self.rising = true;
    }

    pub fn is_rising(&self) -> bool {
        self.rising
    }

    /// The point of the body under a place on the table.
    pub fn point(&self, along: i32, across: i32) -> Point {
        Point {
            up: along - self.make.hips - self.moved.up,
            out: across - self.make.middle - self.moved.out,
        }
    }

    /// Where on the table a point of the body is: along and across.
    pub fn over(&self, point: Point) -> (i32, i32) {
        (
            point.up + self.make.hips + self.moved.up,
            point.out + self.make.middle + self.moved.out,
        )
    }

    /// How far the body goes to each side of its middle, at this far up.
    pub fn half(&self, up: i32) -> i32 {
        let usual = match up {
            ..0 => 180_000,
            0..130_000 => 180_000 - up / 1_000 * 30_000 / 130,
            130_000..330_000 => 150_000 + (up - 130_000) / 1_000 * 60_000 / 200,
            330_000..500_000 => 210_000,
            500_000..560_000 => 70_000,
            560_000..800_000 => 90_000,
            _ => 0,
        };
        usual / 1_000 * self.make.wide
    }

    pub fn place(&self, point: Point) -> Place {
        let (up, out) = (point.up, point.out.abs());
        let half = self.half(up);
        if !self.here || out >= half {
            Place::Off
        } else if up < 0 {
            Place::Below
        } else if up >= 500_000 {
            Place::Neck
        } else if out < 15_000 {
            Place::Spine
        } else if up >= 430_000 && out < 70_000 {
            Place::Neck
        } else if up >= 380_000 && out > half - 45_000 {
            Place::Armpit
        } else if up >= 430_000 {
            Place::Tops
        } else if (40_000..160_000).contains(&up) && out < 110_000 {
            Place::Kidney
        } else if up < 30_000 || out > half - 30_000 {
            Place::Thin
        } else {
            Place::Muscle
        }
    }

    /// Whether a point is on, or beside, what the person said to leave alone.
    pub fn is_sore(&self, point: Point) -> bool {
        self.make.sore.is_some_and(|sore| {
            sore.up.abs_diff(point.up) < 15_000 && sore.out.abs_diff(point.out) < 15_000
        })
    }

    /// How far a breath and a cough lift the back now.
    fn lifted(&self) -> i32 {
        let breath = i64::from(self.make.breath);
        // From -1000 to 1000 and back in a breath, with its corners rounded.
        let part = self.now.rem_euclid(breath) * 4_000 / breath;
        let line = if part < 2_000 {
            part - 1_000
        } else {
            3_000 - part
        };
        let round = line * (3_000_000 - line * line) / 2_000_000;
        let breath = i64::from(self.make.lift) * (1_000 + round) / 2_000;
        let cough = i64::from(self.cough * (300 - self.cough)) * 12_000 / 22_500;
        i32::try_from(breath + cough).unwrap_or(0)
    }

    /// How high the skin is over the table. Beside the body it is the table's top.
    pub fn height(&self, point: Point) -> i32 {
        let half = i64::from(self.half(point.up));
        let out = i64::from(point.out.abs());
        if !self.here || out >= half {
            return 0;
        }
        let high = i64::from(self.make.high);
        let part = out * 1_000 / half;
        let round = high - high * part * part / 3_000_000;
        let furrow = (15_000 - out).max(0) / 3;
        let skin = i32::try_from(round - furrow).unwrap_or(0);
        skin + self.lifted() + self.rise
    }

    /// How far the skin leans from side to side there, in thousandths of a degree.
    pub fn lean(&self, point: Point) -> i32 {
        let half = i64::from(self.half(point.up));
        let out = i64::from(point.out);
        if !self.here || out.abs() >= half {
            return 0;
        }
        // The slope, in thousandths, and the angle that is: to about a quarter of a degree.
        let slope = -2_000 * i64::from(self.make.high) * out / (3 * half * half);
        let slope = slope.clamp(-1_000, 1_000);
        let angle = slope * (45_000 + 15_640 * (1_000 - slope.abs()) / 1_000) / 1_000;
        i32::try_from(angle).unwrap_or(0)
    }

    /// How hard the body pushes back, in newtons for each metre pressed in, so that it needn't be
    /// rounded to whole ones for each millimetre.
    pub fn firm(&self, point: Point) -> i32 {
        let usual = match self.place(point) {
            Place::Off => 60_000,
            Place::Muscle | Place::Kidney => 4_000,
            Place::Tops => 5_000,
            Place::Thin | Place::Armpit | Place::Below => 12_000,
            Place::Spine | Place::Neck => 25_000,
        };
        let firm = usual * self.make.firm / 1_000;
        (firm + firm * self.knotted(point) / 1_000).max(1)
    }

    /// How much firmer a tight spot makes it, in thousandths.
    pub fn knotted(&self, point: Point) -> i32 {
        let far = |knot: &Point| {
            let far = knot.up.abs_diff(point.up).max(knot.out.abs_diff(point.out));
            i32::try_from(far).unwrap_or(LOOSE)
        };
        let nearest = self.make.knots.iter().flatten().map(far).min();
        let part = LOOSE - nearest.unwrap_or(LOOSE).clamp(TIGHT, LOOSE);
        (self.make.tight - 1_000) * (part / 10) / ((LOOSE - TIGHT) / 10)
    }

    /// Whether loose hair lies there.
    pub fn is_hair(&self, point: Point) -> bool {
        self.make.hair > 0 && point.up > 500_000 - self.make.hair && point.out.abs() < 90_000
    }

    /// The patches a round tool covers: each whose middle is under it, and the one its own middle
    /// is on. Each is a row, a column and its middle.
    pub fn covered(point: Point, reach: i32) -> impl Iterator<Item = (usize, usize, Point)> {
        let row = (point.up - LOWEST).div_euclid(PATCH);
        let column = (point.out - LEFT).div_euclid(PATCH);
        let near = reach / PATCH + 1;
        (row - near..=row + near)
            .flat_map(move |r| (column - near..=column + near).map(move |c| (r, c)))
            .filter_map(move |(r, c)| {
                let middle = Point {
                    up: LOWEST + r * PATCH + PATCH / 2,
                    out: LEFT + c * PATCH + PATCH / 2,
                };
                let up = i64::from(middle.up - point.up);
                let out = i64::from(middle.out - point.out);
                let reach = i64::from(reach);
                let under = up * up + out * out <= reach * reach || (r, c) == (row, column);
                let (r, c) = (usize::try_from(r).ok()?, usize::try_from(c).ok()?);
                (under && r < ROWS && c < COLUMNS).then_some((r, c, middle))
            })
    }

    /// The skin's warmth at a point, in thousandths of a degree.
    pub fn warmth(&self, point: Point) -> i32 {
        let patch = Self::covered(point, 0)
            .next()
            .map(|(r, c, _)| self.patches[r][c]);
        patch.map_or(SKIN, |patch| {
            i32::try_from(patch.warm / 1_000).unwrap_or(SKIN)
        })
    }

    /// The same of a patch, and of the skin that lies on the table.
    pub fn patch_warmth(&self, row: usize, column: usize) -> i32 {
        i32::try_from(self.patches[row][column].warm / 1_000).unwrap_or(SKIN)
    }

    pub fn front_warmth(&self) -> i32 {
        i32::try_from(self.front / 1_000).unwrap_or(SKIN)
    }

    /// Whether every patch a tool covers has lotion on it.
    pub fn is_wet(&self, point: Point, reach: i32) -> bool {
        Self::covered(point, reach).all(|(r, c, _)| self.patches[r][c].lotion >= WET)
    }

    /// All the lotion on the skin, in nanolitres.
    pub fn lotion(&self) -> i64 {
        let patches = self.patches.iter().flatten();
        patches.map(|patch| i64::from(patch.lotion)).sum()
    }

    /// Something touches it for a tick: the skin goes toward its warmth, and the lotion that is
    /// there and that it carries is shared out under it.
    pub fn touched(&mut self, touch: &Touch, carries: &mut i32) {
        // What the skin's own top comes to is between the two.
        let toward = i64::from(SKIN + (touch.warm - SKIN) / 10 * 8) * 1_000;
        let (mut pool, mut patches) = (i64::from(*carries), 0);
        for (r, c, _) in Self::covered(touch.point, touch.reach) {
            let patch = &mut self.patches[r][c];
            patch.warm += (toward - patch.warm) * i64::from(TICK) / 8_000;
            pool += i64::from(patch.lotion);
            patches += 1;
        }
        if patches == 0 {
            return;
        }
        *carries = i32::try_from(pool / 8).unwrap_or(0);
        let left = pool - i64::from(*carries);
        let each = i32::try_from(left / patches).unwrap_or(FULL).min(FULL);
        for (r, c, _) in Self::covered(touch.point, touch.reach) {
            self.patches[r][c].lotion = each;
        }
        // What the skin can't hold runs off, and what doesn't share out evenly stays on the tool.
        let over = left - i64::from(each) * patches;
        if each == FULL {
            self.spilled += over;
        } else {
            *carries += i32::try_from(over).unwrap_or(0);
        }
    }

    /// Where the weight is: how much of it, and its middle on the table.
    pub fn weight(&self) -> (i32, i32, i32) {
        let (along, across) = self.over(Point {
            up: 200_000,
            out: 0,
        });
        (if self.here { self.make.weight } else { 0 }, along, across)
    }

    /// Goes on for a tick. `table` is how warm the table's top is.
    pub fn tick(&mut self, table: i32) {
        self.now += i64::from(TICK);
        self.cough = (self.cough - TICK).max(0);
        // They shift at 60 mm each second, and get up at 300.
        let step = 60 * TICK;
        let toward = |at: i32, to: i32| at + (to - at).clamp(-step, step);
        self.moved = Point {
            up: toward(self.moved.up, self.moving.up),
            out: toward(self.moved.out, self.moving.out),
        };
        if self.rising {
            self.rise += 300 * TICK;
            if self.rise > 400_000 {
                self.here = false;
            }
        }
        if self.now % i64::from(SLOW) == 0 {
            self.slowly(table);
        }
    }

    fn slowly(&mut self, table: i32) {
        let own = i64::from(SKIN) * 1_000;
        for patch in self.patches.iter_mut().flatten() {
            patch.warm += (own - patch.warm) * i64::from(SLOW) / 60_000;
            patch.lotion -= patch.lotion / 6_000;
        }
        let toward = i64::from(table.max(SKIN)) * 1_000;
        self.front += (toward - self.front) * i64::from(SLOW) / 120_000;
    }
}
