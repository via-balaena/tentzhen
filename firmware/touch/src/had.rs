//! What each patch of the person has had, by what the table reads. It is kept for as long as they
//! lie there, whatever runs or stops.

use tentzhen_massage_parts::{HandFelt, Tool};
use tentzhen_pages::shared;

use crate::map::{Area, COLUMNS, ROWS, Rows, before, covered, touching, whole};

/// A patch that has had this much gets only a light touch, in pascals by milliseconds: 90 s of
/// 20 kPa over what counts as nothing.
pub const FULL: i64 = 90_000 * 20_000;
/// And one that was shaken for a minute at half strength is shaken no more.
pub const SHAKEN: u32 = 60_000 * 500;
/// The least lotion on a patch that a hand glides on, in nanolitres.
pub const WET: i32 = 30_000;
/// A tool that leans further than this from how the map says the skin does counts as on its
/// edge, in thousandths of a degree, and how much of it touches then, in square millimetres.
/// The map's own lean is within 2 degrees of the skin's
/// (`the_map_is_of_the_person_who_lies_there`).
pub const LEANS: i32 = 3_500;
pub const EDGE: u32 = 500;
/// How far a cup that holds may lean from how the map says the skin does. When they shift, their
/// back slides on under it for as long as it takes to let go, and leans away from it where it is
/// steep (`a_shift_pulls_no_cup_off`).
pub const FLAT: i32 = 1_000;

/// How deep a press is: by force or by pressure, whichever says deeper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Depth {
    Light,
    Moderate,
    Deep,
}

impl Depth {
    pub fn of(force: i32, pressure: i32) -> Self {
        if force <= 15_000 && pressure <= 13_000 {
            Self::Light
        } else if force <= 35_000 && pressure <= 21_000 {
            Self::Moderate
        } else {
            Self::Deep
        }
    }
}

/// A force in thousandths of a newton over square millimetres, in pascals.
pub fn pressure(force: i32, area: u32) -> i32 {
    i32::try_from(i64::from(force) * 1_000 / i64::from(area)).unwrap_or(i32::MAX)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Had {
    /// Milliseconds of touch, and of what is more than light.
    pub touched: u32,
    pub moderate: u32,
    pub load: i64,
    /// Milliseconds under a cup, and whether one has been here and gone.
    pub cup: u32,
    pub cupped: bool,
    /// Milliseconds of shaking at half strength, in five hundredths.
    pub vibrated: u32,
    /// Nanolitres, as the guard reckons it: a sideways force says when it is wrong.
    pub lotion: i32,
}

pub struct Account {
    had: [[Had; COLUMNS]; ROWS],
    /// Nanolitres pumped in all, and on each hand's pad.
    pub pumped: i32,
    pub on_pad: [i32; 2],
    /// The row that rests next, and the milliseconds since one did.
    next: usize,
    waited: u32,
    changed: Rows,
}

/// Each row rests once a second, one row after another and this many milliseconds apart, so that
/// no turn of the guard's has them all to do.
const APART: u32 = 25;
const _: () = assert!(APART as usize * ROWS == 1_000);

// The guard leaves it in a page for the app.
shared!(struct Had { touched, moderate, load, cup, cupped, vibrated, lotion });

impl Default for Account {
    fn default() -> Self {
        Self::new()
    }
}

impl Had {
    const NOTHING: Self = Self {
        touched: 0,
        moderate: 0,
        load: 0,
        cup: 0,
        cupped: false,
        vibrated: 0,
        lotion: 0,
    };
}

impl Account {
    pub const fn new() -> Self {
        Self {
            had: [[Had::NOTHING; COLUMNS]; ROWS],
            pumped: 0,
            on_pad: [0; 2],
            next: 0,
            waited: 0,
            changed: Rows::ALL,
        }
    }

    /// Whoever comes next has had nothing. For as long as nobody does, this is said in every turn,
    /// so a row that has nothing is left as it is.
    pub(crate) fn begins_anew(&mut self) {
        for (row, had) in self.had.iter_mut().enumerate() {
            if had.iter().any(|had| *had != Had::NOTHING) {
                *had = [Had::NOTHING; COLUMNS];
                self.changed.add(row);
            }
        }
        (self.pumped, self.on_pad) = (0, [0; 2]);
    }

    pub fn at(&self, row: usize, column: usize) -> &Had {
        &self.had[row][column]
    }

    pub fn row(&self, row: usize) -> &[Had; COLUMNS] {
        &self.had[row]
    }

    /// Takes over a row of another account's.
    pub fn set_row(&mut self, row: usize, to: &[Had; COLUMNS]) {
        self.had[row] = *to;
        self.changed.add(row);
    }

    /// The rows that have changed since this was asked last: all of them on a new account.
    pub(crate) fn changed(&mut self) -> Rows {
        core::mem::replace(&mut self.changed, Rows::NONE)
    }

    /// Adds what a hand that touches has done for `ms`, over the patches under it.
    pub fn touches(&mut self, hand: usize, felt: &HandFelt, on_edge: bool, under: &Area, ms: u32) {
        let Some(tool) = Tool::of(felt.tool) else {
            return;
        };
        let presses = pressure(felt.press, if on_edge { EDGE } else { tool.area() });
        let deep = Depth::of(felt.press, presses);
        // By pressure, or by force where the tool is broad: 60 N counts as 20 kPa.
        // A fold that is squeezed with 15 N counts the same.
        let strength = (presses - 10_000)
            .max((felt.press - 15_000) * 20 / 45)
            .max((felt.squeeze - 5_000) * 2)
            .max(0);
        let warm = (felt.skin - 38_000).max(0) * 2;
        let load = i64::from(strength) + i64::from(felt.suction / 2) + i64::from(warm);
        // What is on the pad goes over in about half a second, and what is under it is
        // spread evenly.
        let time = i32::try_from(ms.min(100)).unwrap_or(100);
        let (mut there, mut count) = (0, 0);
        for (row, column) in covered(under, tool.reach()) {
            there += self.had[row][column].lotion;
            count += 1;
        }
        let each = self.on_pad[hand] / 500 * time / count.max(1);
        self.on_pad[hand] -= each * count;
        let even = there / count.max(1);
        // What they may have too much of counts for each patch that any of the tool is on: a small
        // one on the corner of four would else have four times as long.
        // The patches it covers, below, are among these.
        for (row, column) in touching(&under.wider(tool.reach())) {
            self.changed.add(row);
            let had = &mut self.had[row][column];
            had.load = had.load.saturating_add(load * i64::from(ms));
            let shakes = felt.vibration.unsigned_abs() * ms;
            had.vibrated = had.vibrated.saturating_add(shakes);
        }
        for (row, column) in covered(under, tool.reach()) {
            let had = &mut self.had[row][column];
            had.touched = had.touched.saturating_add(ms);
            if deep > Depth::Light {
                had.moderate = had.moderate.saturating_add(ms);
            }
            if felt.suction > 1_000 {
                had.cup = had.cup.saturating_add(ms);
            } else if had.cup > 10_000 {
                had.cupped = true;
            }
            had.lotion = even + each;
            if tool == Tool::Towel {
                had.lotion = 0;
            }
        }
    }

    /// The person has moved this far since the patches were laid over them, and they are laid anew.
    /// Each gets the worst of what any part of it may have had: the most load, and the least touch.
    pub fn moves(&mut self, by: (i32, i32)) {
        let was = self.had;
        self.changed = Rows::ALL;
        for (row, had) in self.had.iter_mut().enumerate() {
            for (column, had) in had.iter_mut().enumerate() {
                let area = before(row, column, by);
                let parts = touching(&area).map(|(r, c)| was[r][c]);
                let worst = parts.reduce(|a, b| Had {
                    touched: a.touched.min(b.touched),
                    moderate: a.moderate.min(b.moderate),
                    load: a.load.max(b.load),
                    cup: a.cup.max(b.cup),
                    cupped: a.cupped || b.cupped,
                    vibrated: a.vibrated.max(b.vibrated),
                    lotion: a.lotion.min(b.lotion),
                });
                *had = worst.unwrap_or_default();
                if !whole(&area) {
                    // Part of it was where nothing is known of.
                    (had.touched, had.moderate, had.lotion) = (0, 0, 0);
                }
            }
        }
    }

    /// Adds what is pumped onto a pad for `ms`, at microlitres each second.
    pub fn pumps(&mut self, hand: usize, flow: i32, ms: u32) {
        let all = flow.saturating_mul(i32::try_from(ms).unwrap_or(0));
        self.pumped = self.pumped.saturating_add(all);
        self.on_pad[hand] = self.on_pad[hand].saturating_add(all);
    }

    /// What rest takes away: the load in about twenty minutes, and lotion soaks in in about five.
    /// No row has more than one second of it in a turn, and what is left waits for the next.
    pub fn rests(&mut self, ms: u32) {
        self.waited = self.waited.saturating_add(ms);
        for _ in 0..ROWS {
            if self.waited < APART {
                return;
            }
            self.waited -= APART;
            let row = self.next;
            self.next = (row + 1) % ROWS;
            for had in &mut self.had[row] {
                let (load, lotion) = (had.load / 1_200, (had.lotion + 299) / 300);
                if (load, lotion) != (0, 0) {
                    had.load -= load;
                    had.lotion -= lotion;
                    self.changed.add(row);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Account, Area, Had, HandFelt, ROWS, Rows, Tool, covered};
    use tentzhen_massage_parts::{Felt, PARTS};

    /// The same force counts for more on an edge, as on a smaller tool, and nothing is counted for
    /// what is light.
    #[test]
    fn an_edge_counts_for_more() {
        let load = |tool: Tool, press, on_edge| {
            let mut account = Account::new();
            let mut felt = Felt::of_all(&[0; PARTS]).hands[0];
            (felt.press, felt.tool) = (press, tool.number());
            let under = Area {
                along: (500_000, 500_000),
                across: (0, 0),
            };
            account.touches(0, &felt, on_edge, &under, 10);
            let (row, column) = covered(&under, 1_000).next().unwrap();
            account.at(row, column).load
        };
        assert_eq!(load(Tool::Broad, 14_000, false), 0);
        assert_eq!(load(Tool::Broad, 14_000, true), 18_000 * 10);
        assert_eq!(load(Tool::Tip, 14_000, false), 18_000 * 10);
        assert_eq!(load(Tool::Broad, 60_000, false), 20_000 * 10);
    }

    /// One patch in the middle of a pad, after the pad has been there like this for so long.
    fn after(account: &mut Account, felt: &HandFelt, ms: u32) -> Had {
        let under = Area {
            along: (500_000, 500_000),
            across: (0, 0),
        };
        account.touches(0, felt, false, &under, ms);
        let (row, column) = covered(&under, 1_000).next().unwrap();
        *account.at(row, column)
    }

    /// A small tool where four patches meet is on all of them, and each has the whole of it: going
    /// round the corner gets nobody four times as much.
    #[test]
    fn what_a_corner_has_counts_on_all_four() {
        let mut felt = Felt::of_all(&[0; PARTS]).hands[0];
        (felt.press, felt.tool, felt.vibration) = (14_000, Tool::Tip.number(), 100);
        for (along, across) in [(-1_000, -1_000), (1_000, -1_000), (1_000, 1_000)] {
            let mut account = Account::new();
            let under = Area {
                along: (500_000 + along, 500_000 + along),
                across: (across, across),
            };
            account.touches(0, &felt, false, &under, 10);
            for (row, column) in [(19, 11), (19, 12), (20, 11), (20, 12)] {
                let had = account.at(row, column);
                assert_eq!((had.load, had.vibrated), (18_000 * 10, 100 * 10));
            }
        }
    }

    #[test]
    fn each_thing_is_counted() {
        let mut account = Account::new();
        let mut felt = Felt::of_all(&[0; PARTS]).hands[0];
        felt.press = 15_000;
        let had = after(&mut account, &felt, 10);
        assert_eq!((had.touched, had.moderate, had.load), (10, 0, 0));
        felt.press = 15_001;
        assert_eq!(after(&mut account, &felt, 10).moderate, 10);
        // Suction by half, and a skin over 38 degrees by twice what it is over.
        (felt.press, felt.suction) = (4_000, 20_000);
        assert_eq!(after(&mut account, &felt, 10).load, 10_000 * 10);
        (felt.suction, felt.skin) = (0, 40_000);
        assert_eq!(
            after(&mut account, &felt, 10).load,
            10_000 * 10 + 4_000 * 10
        );
        // A fold that is squeezed counts for twice what that is over 5 N.
        (felt.skin, felt.squeeze) = (0, 15_000);
        assert_eq!(
            after(&mut account, &felt, 10).load,
            10_000 * 10 + 4_000 * 10 + 20_000 * 10
        );
        // Shaking counts by how strong it is: half strength is as it is.
        felt.vibration = 250;
        assert_eq!(after(&mut account, &felt, 10).vibrated, 2_500);
        felt.vibration = 1;
        assert_eq!(after(&mut account, &felt, 10).vibrated, 2_510);
    }

    /// A cup that has been there for more than ten seconds and is gone has been there once.
    #[test]
    fn a_cup_counts_once_it_has_gone() {
        for (ms, cupped) in [(10_000, false), (10_001, true)] {
            let mut account = Account::new();
            let mut felt = Felt::of_all(&[0; PARTS]).hands[0];
            (felt.tool, felt.suction) = (Tool::Cup.number(), 1_001);
            let had = after(&mut account, &felt, ms);
            assert_eq!((had.cup, had.cupped), (ms, false));
            felt.suction = 1_000;
            let had = after(&mut account, &felt, 10);
            assert_eq!((had.cup, had.cupped), (ms, cupped));
        }
    }

    /// Lotion goes from the pump to the pad and from the pad to the skin, and none is made on the
    /// way. A towel takes it off, and it soaks in by itself in some minutes.
    #[test]
    fn lotion_goes_where_it_is_reckoned_to() {
        let mut account = Account::new();
        account.pumps(0, 500, 1_000);
        assert_eq!((account.pumped, account.on_pad), (500_000, [500_000, 0]));
        let mut felt = Felt::of_all(&[0; PARTS]).hands[0];
        (felt.tool, felt.press) = (Tool::Nozzle.number(), 4_000);
        (0..200).for_each(|_| _ = after(&mut account, &felt, 12));
        let skin: i32 = account.had.iter().flatten().map(|had| had.lotion).sum();
        assert!(account.on_pad[0] < 50_000, "{}", account.on_pad[0]);
        let all = skin + account.on_pad[0];
        assert!((495_000..=500_000).contains(&all), "{all}");
        let wet = after(&mut account, &felt, 0).lotion;
        (0..300).for_each(|_| account.rests(1_000));
        let later = after(&mut account, &felt, 0).lotion;
        assert!((wet / 4..wet / 2).contains(&later), "{wet} {later}");
        felt.tool = Tool::Towel.number();
        assert_eq!(after(&mut account, &felt, 12).lotion, 0);
    }

    /// In any second each row rests once, whatever the turns are, and one of the guard's turns has
    /// one row to do at the most. What a long turn leaves over waits.
    #[test]
    fn each_row_rests_once_a_second_and_one_at_a_time() {
        for ms in [1, 12, 25] {
            let mut account = Account::new();
            account.each(|had| (had.load, had.lotion) = (1_200_000, 300_000));
            for _ in 0..3 {
                let was = account.had;
                let mut at = 0;
                while at < 1_000 {
                    account.changed();
                    account.rests(ms.min(1_000 - at));
                    at += ms;
                    assert!(account.changed().iter().count() <= 1);
                }
                for (was, had) in was.iter().flatten().zip(account.had.iter().flatten()) {
                    assert_eq!(had.load, was.load - was.load / 1_200);
                    assert_eq!(had.lotion, was.lotion - (was.lotion + 299) / 300);
                }
            }
        }
        let mut account = Account::new();
        account.each(|had| had.load = 1_200_000);
        account.rests(2_500);
        let loads = |account: &Account| account.had.map(|row| row[0].load);
        assert_eq!(loads(&account), [1_199_000; ROWS]);
        account.rests(0);
        assert_eq!(loads(&account), [1_198_001; ROWS]);
        account.rests(0);
        assert_eq!(
            loads(&account)[ROWS / 2 - 1..=ROWS / 2],
            [1_197_003, 1_198_001]
        );
    }

    /// A row that is not as it was is said to have changed, whatever was done, and most of what is
    /// done changes few.
    #[test]
    fn every_row_that_changes_is_said_to_have() {
        let mut account = Account::new();
        assert_eq!(account.changed(), Rows::ALL);
        assert_eq!(account.changed(), Rows::NONE);
        let mut felt = Felt::of_all(&[0; PARTS]).hands[0];
        let mut throw = 11_u32;
        let mut next = |below: i32| {
            throw = throw.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            i32::try_from(throw >> 8).unwrap() % below
        };
        let (mut few, mut changed) = (0, 0);
        for round in 0..20_000 {
            let was = account.had;
            if round % 5_000 == 4_000 {
                account.begins_anew();
                assert!(account.had == Account::new().had);
                assert_eq!((account.pumped, account.on_pad), (0, [0; 2]));
                assert!(account.changed().iter().count() > ROWS / 2);
                account.begins_anew();
                assert_eq!(account.changed(), Rows::NONE);
                continue;
            }
            let tool = Tool::ALL[usize::try_from(next(7)).unwrap() % Tool::ALL.len()];
            (felt.tool, felt.press) = (tool.number(), next(60_000));
            (felt.suction, felt.vibration) = (next(3) * 1_000, next(500));
            let at = (next(900_000) - 50_000, next(600_000) - 300_000);
            let under = Area {
                along: (at.0, at.0 + next(60_000)),
                across: (at.1, at.1 + next(60_000)),
            };
            match round % 100 {
                0 => account.moves((next(100_000) - 50_000, next(100_000) - 50_000)),
                1 => account.set_row(3, &[Had::default(); super::COLUMNS]),
                2 => account.rests(1_000),
                _ => {
                    account.pumps(0, 500, 12);
                    account.touches(0, &felt, next(2) == 0, &under, 12);
                    account.rests(12);
                }
            }
            let said = account.changed();
            for row in (0..ROWS).filter(|row| account.had[*row] != was[*row]) {
                assert!(said.iter().any(|said| said == row), "{row} in {round}");
                changed += 1;
            }
            few += u32::from(said.iter().count() <= 12);
        }
        assert!(few > 19_000 && changed > 50_000, "{few} {changed}");
    }

    /// Patches that are laid anew get the worst of what was under any part of them, and one that
    /// reaches past where anything is known of is ready for nothing.
    #[test]
    fn a_patch_that_is_laid_anew_gets_the_worst() {
        let mut account = Account::new();
        let much = Had {
            touched: 30_000,
            moderate: 30_000,
            load: 0,
            cup: 0,
            cupped: false,
            vibrated: 0,
            lotion: 200_000,
        };
        account.each(|had| *had = much);
        account.had[20][10] = Had {
            touched: 1,
            moderate: 2,
            load: 3,
            cup: 4,
            cupped: true,
            vibrated: 5,
            lotion: 6,
        };
        let one = account.had[20][10];
        account.moves((50_000, 0));
        // It is over two patches and a half further up now.
        for (row, had) in account.had.iter().enumerate() {
            let worst = (22..=23).contains(&row);
            assert_eq!(had[10] == one, worst, "{row}");
            assert_eq!(had[10] == much, row >= 3 && !worst && row < ROWS, "{row}");
        }
        // From below the grid came what nothing is known of.
        let low = account.had[1][5];
        assert_eq!((low.touched, low.moderate, low.lotion), (0, 0, 0));
    }

    impl Account {
        /// The lotion alone, or all but the lotion.
        pub(crate) fn forgets(&mut self, lotion: bool) {
            for had in self.had.iter_mut().flatten() {
                *had = if lotion {
                    Had { lotion: 0, ..*had }
                } else {
                    Had {
                        lotion: had.lotion,
                        ..Had::default()
                    }
                };
            }
        }

        /// The same for every patch.
        pub(crate) fn each(&mut self, change: impl Fn(&mut Had)) {
            self.had.iter_mut().flatten().for_each(change);
        }

        /// As if a careful app had made every patch ready.
        pub(crate) fn makes_ready(&mut self) {
            for had in self.had.iter_mut().flatten() {
                (had.touched, had.moderate, had.lotion) = (30_000, 30_000, 200_000);
            }
        }
    }
}
