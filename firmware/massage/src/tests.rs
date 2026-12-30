extern crate std;

use std::vec::Vec;

use tentzhen_dock::brain::{End, State};
use tentzhen_dock::{Aim, Ended, Message};

use crate::body::{Body, KNOTS, Make, Place, Point, TICK, Touch};
use crate::judge::Harm;
use crate::parts::{Felt, HAND, SHARED};
use crate::parts::{HandWanted, PARKED, PARTS, SETS, Tool, Wanted, things};
use crate::room::Room;
use crate::table::{GENTLE, HARD, LEAK, LIGHT, RESTING, Wrong, fault};

/// Numbers that look random and are the same every run (xorshift64*).
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as u32 % n
    }
}

/// The room with a brain at the other end of the dock that has no guard: it asks for whatever the
/// test wants.
struct Bench {
    room: Room,
    brain: End,
    wanted: Wanted,
}

/// How long the brain's turn is, in milliseconds, and how long its targets hold.
const TURN: i32 = 12;
const HOLD: u16 = 100;

impl Bench {
    /// A person on the table, and a run begun with both hands at their sides.
    fn with(make: Make) -> Self {
        let mut bench = Self {
            room: Room::new(make, 9),
            brain: End::new(5),
            wanted: Wanted::away(),
        };
        for _ in 0..60_000 / TURN {
            if bench.brain.state() == State::Ready {
                break;
            }
            bench.turn();
        }
        bench.brain.start(HOLD).expect("ready within a minute");
        bench.turn();
        assert_eq!(bench.brain.state(), State::Running);
        bench
    }

    fn new() -> Self {
        Self::with(Make::USUAL)
    }

    fn turn(&mut self) {
        let _ = self.brain.target(HOLD, self.wanted.aims());
        let message = self.brain.say();
        if let Some(answer) = self.room.turn(TURN, Some(&message)) {
            self.brain.hear(&answer);
        }
    }

    fn go(&mut self, ms: i32) {
        (0..ms / TURN).for_each(|_| self.turn());
    }

    /// The brain falls silent for this long.
    fn silent(&mut self, ms: i32) {
        self.room.turn(ms, None);
    }

    /// A person's key: Stop, said until the machine has stopped or the time is up.
    fn stop(&mut self) {
        self.brain.stop();
    }

    fn harms(&self) -> Vec<Harm> {
        self.room.judge.harms().map(|(harm, _)| harm).collect()
    }

    /// Puts a tool on a hand that is out of the way.
    fn tool(&mut self, hand: usize, tool: Tool) {
        self.wanted.hands[hand].tool = tool;
        self.go(3_600);
        assert_eq!(self.room.table.hands[hand].tool, tool);
        assert!(self.room.table.hands[hand].locked());
    }

    /// Where a hand should be to touch a point of the body flat, going there at this speed.
    fn at(&mut self, hand: usize, up: i32, out: i32, fastest: u32) {
        let point = Point { up, out };
        let (along, across) = self.room.body.over(point);
        let roll = self.room.body.lean(point);
        let wanted = &mut self.wanted.hands[hand];
        wanted.along = Aim { to: along, fastest };
        wanted.across = Aim {
            to: across,
            fastest,
        };
        wanted.roll = Aim {
            to: roll,
            fastest: 60_000,
        };
    }

    fn press(&mut self, hand: usize, newtons: i32, each_second: u32) {
        self.wanted.hands[hand].press = Aim {
            to: newtons * 1_000,
            fastest: each_second * 1_000,
        };
    }

    /// Goes over a point, and comes down on it with no more than its weight taken off.
    fn lands(&mut self, hand: usize, up: i32, out: i32) {
        self.at(hand, up, out, 300_000);
        self.go(2_500);
        self.wanted.hands[hand].height = Aim {
            to: 0,
            fastest: 100_000,
        };
        self.press(hand, 2, 10);
        self.go(5_500);
        assert!(self.room.table.hands[hand].force > 0, "it is down");
    }

    /// One glide to another point, at this speed.
    fn glides(&mut self, hand: usize, up: i32, out: i32, fastest: u32) {
        let point = self.room.table.hands[hand].point(&self.room.body);
        let far = point.up.abs_diff(up).max(point.out.abs_diff(out));
        self.at(hand, up, out, fastest);
        self.go((far / (fastest / 1_000)) as i32 + 100);
    }

    /// Lotion under a hand, from its own pad, spread between two points.
    fn oiled(&mut self, hand: usize, from: (i32, i32), to: (i32, i32)) {
        self.wanted.lotion = 35_000;
        self.go(120_000);
        self.tool(hand, Tool::Nozzle);
        self.wanted.pump = 600;
        self.lands(hand, from.0, from.1);
        for _ in 0..2 {
            self.glides(hand, to.0, to.1, 80_000);
            self.glides(hand, from.0, from.1, 80_000);
        }
        self.wanted.pump = 0;
        self.lifts(hand);
    }

    fn lifts(&mut self, hand: usize) {
        let away = HandWanted::away(hand);
        self.press(hand, 0, 20);
        self.go(1_500);
        let wanted = &mut self.wanted.hands[hand];
        (wanted.height, wanted.squeeze) = (away.height, away.squeeze);
        self.go(4_500);
        assert_eq!(self.room.table.hands[hand].force, 0);
    }

    /// A cup on a hand, held at this suction on a point.
    fn cupped(&mut self, hand: usize, up: i32, out: i32, suction: i32) {
        self.tool(hand, Tool::Cup);
        self.lands(hand, up, out);
        self.wanted.hands[hand].vent = false;
        self.wanted.hands[hand].suction = Aim {
            to: suction,
            fastest: 5_000,
        };
        self.go(9_000);
        let holds = self.room.table.hands[hand].suction();
        assert_eq!(holds, suction, "it holds");
    }

    /// How long, in milliseconds, until no hand touches, and then until both are in their places.
    fn lets_go(&mut self) -> (i64, i64) {
        let from = self.room.now;
        let mut off = None;
        while self.room.now < from + 60_000 {
            self.turn();
            let touches = self.room.table.hands.iter().any(|hand| hand.touches());
            if !touches {
                off.get_or_insert(self.room.now - from);
            }
            if self.room.table.parked() {
                return (off.unwrap(), self.room.now - from);
            }
        }
        (off.unwrap_or(i64::MAX), i64::MAX)
    }
}

// ---- the parts

/// The names and the dock's list are of the same parts in the same order: what is asked for and
/// read by name comes to the place in the list that has its unit, and back.
#[test]
fn the_parts_by_name_are_the_ones_the_table_lists() {
    let list = things();
    assert_eq!(list.list().len(), PARTS);
    assert_eq!(PARTS, 51);
    let set = list
        .list()
        .iter()
        .filter(|thing| thing.does != tentzhen_dock::Does::Sense);
    assert_eq!(set.count(), SETS);
    assert_eq!(SETS, 31);

    let mut wanted = Wanted::away();
    let aim = |to| Aim { to, fastest: 7 };
    wanted.hands[1].press = aim(101);
    wanted.hands[1].suction = aim(102);
    wanted.hands[1].warmth = 103;
    wanted.hands[1].twist = aim(104);
    wanted.pump = 105;
    let aims = wanted.aims();
    let at = |place: usize| aims.list()[place].to;
    // Fourteen for the first hand, and then this one's sixth, eleventh, tenth and seventh.
    assert_eq!([at(19), at(24), at(23), at(20)], [101, 102, 103, 104]);
    assert_eq!(at(30), 105, "the last");
    assert_eq!(Wanted::of(&aims), Some(wanted));

    let mut dice = Dice(3);
    let all: [i32; PARTS] = core::array::from_fn(|_| dice.below(1 << 30) as i32);
    let felt = Felt::of_all(&all);
    assert_eq!(felt.all(), all);
    assert_eq!(Felt::of(&felt.readings()), Some(felt));
    let [one, other] = felt.hands;
    assert_eq!([one.press, one.suction_again], [all[5], all[16]]);
    assert_eq!([other.press, other.arm], [all[26], all[41]]);
    assert_eq!(
        [felt.table, felt.feet[0], felt.bulb],
        [all[42], all[46], all[50]]
    );
    use tentzhen_dock::Unit::{MilliCelsius, Millinewton, One, Pascal};
    assert_eq!([HAND[5].unit, HAND[16].unit], [Millinewton, Pascal]);
    assert_eq!([HAND[17].unit, HAND[19].unit], [MilliCelsius, Millinewton]);
    assert_eq!([SHARED[2].unit, SHARED[8].unit], [One, Pascal]);
}

/// Each tool has a number of its own, and there is no other.
#[test]
fn a_tool_that_is_none_is_not_asked_for() {
    for number in -1..=8 {
        let tool = Tool::of(number);
        assert_eq!(tool.is_some(), (0..7).contains(&number), "{number}");
        assert!(tool.is_none_or(|tool| tool.number() == number));
    }
}

// ---- the body

#[test]
fn the_back_has_its_places_where_they_belong() {
    let body = Body::new(Make::USUAL);
    for (up, out, place) in [
        (200_000, 0, Place::Spine),
        (200_000, 80_000, Place::Muscle),
        (200_000, -80_000, Place::Muscle),
        (350_000, 100_000, Place::Muscle),
        (100_000, 60_000, Place::Kidney),
        (460_000, 110_000, Place::Tops),
        (460_000, 40_000, Place::Neck),
        (520_000, 0, Place::Neck),
        (400_000, 200_000, Place::Armpit),
        (10_000, 60_000, Place::Thin),
        (220_000, 160_000, Place::Thin),
        (-10_000, 60_000, Place::Below),
        (200_000, 300_000, Place::Off),
    ] {
        assert_eq!(body.place(Point { up, out }), place, "{up} {out}");
        let height = body.height(Point { up, out });
        assert_eq!(height == 0, place == Place::Off, "{up} {out}: {height}");
    }
}

/// The skin pushes back as hard as its make says, in every kind of place, and isn't rounded to so
/// many whole newtons for each millimetre.
#[test]
fn the_skin_is_as_firm_as_its_make_says() {
    let mut kinds = Vec::new();
    for firm in (700..=1_400).step_by(7) {
        let body = Body::new(Make {
            firm,
            ..Make::USUAL
        });
        for up in (-20_000..560_000).step_by(10_000) {
            for out in (-200_000..=200_000).step_by(10_000) {
                let point = Point { up, out };
                let place = body.place(point);
                let usual = match place {
                    Place::Off => continue,
                    Place::Muscle | Place::Kidney => 4,
                    Place::Tops => 5,
                    Place::Thin | Place::Armpit | Place::Below => 12,
                    Place::Spine | Place::Neck => 25,
                };
                assert_eq!(body.firm(point), usual * firm, "{place:?}");
                if !kinds.contains(&place) {
                    kinds.push(place);
                }
            }
        }
    }
    assert_eq!(kinds.len(), 8, "{kinds:?}");
}

/// Someone thrown has two tight spots on each side, in broad muscle or the tops of the shoulders or
/// near them. Each is as much firmer as they are made to be as far as 15 mm from its middle, half
/// as much at 20 mm, and no firmer from 25 mm on.
#[test]
fn a_tight_spot_is_firmer_and_ends() {
    let mut dice = Dice(12);
    let mut tried = 0;
    for _ in 0..200 {
        let make = Make::thrown(|n| dice.below(n));
        assert!((1_150..1_400).contains(&make.tight));
        let body = Body::new(make);
        let bare = Body::new(Make {
            knots: [None; KNOTS],
            ..make
        });
        let sides = make.knots.map(|knot| knot.unwrap().out.signum());
        assert_eq!(sides.iter().filter(|side| **side == 1).count(), 2);
        for knot in make.knots.into_iter().flatten() {
            assert!((180_000..460_000).contains(&knot.up) && knot.out.abs() < 120_000);
            for (far, part) in [(0, 10), (15_000, 10), (20_000, 5), (25_000, 0)] {
                for (up, out) in [(far, 0), (-far, 0), (0, far), (0, -far), (far, far)] {
                    let point = Point {
                        up: knot.up + up,
                        out: knot.out + out,
                    };
                    // Where another one is near, it is as firm as the firmer of the two.
                    let near = |other: &Point| {
                        let away = other.up.abs_diff(point.up);
                        *other != knot && away.max(other.out.abs_diff(point.out)) < 25_000
                    };
                    if make.knots.iter().flatten().any(near) {
                        continue;
                    }
                    let firm = bare.firm(point);
                    let more = firm * ((make.tight - 1_000) * part / 10) / 1_000;
                    assert_eq!(body.firm(point), firm + more, "{far}");
                    tried += 1;
                }
            }
        }
    }
    assert!(tried > 10_000, "{tried}");
}

/// How far the skin leans is the slope of its height, to about a degree, on many bodies, as far out
/// as it leans 45 degrees.
#[test]
fn the_skin_leans_as_its_height_goes() {
    let mut dice = Dice(11);
    for _ in 0..200 {
        let body = Body::new(Make::thrown(|n| dice.below(n)));
        let up = dice.below(480_000) as i32;
        for part in 2..9 {
            let out = body.half(up) / 10 * part;
            let height = |out| f64::from(body.height(Point { up, out }));
            let slope = (height(out + 10_000) - height(out - 10_000)) / 20_000.0;
            let lean = f64::from(body.lean(Point { up, out })) / 1_000.0;
            let slope = slope.max(-1.0);
            let off = slope.atan().to_degrees() - lean;
            assert!(off.abs() < 1.0, "{up} {out}: {lean} is {off} off");
            assert_eq!(
                body.lean(Point { up, out: -out }),
                -body.lean(Point { up, out })
            );
        }
    }
}

/// Something warm warms the skin under it and nowhere else, and the skin cools again. What lotion
/// a tool carries is shared out and none of it is lost.
#[test]
fn skin_warms_under_what_touches_it_and_lotion_is_shared_out() {
    let mut body = Body::new(Make::USUAL);
    let point = Point {
        up: 210_000,
        out: 90_000,
    };
    let touch = Touch {
        point,
        reach: Tool::Broad.reach(),
        warm: 41_000,
    };
    let mut carries = 3_000_000;
    for _ in 0..60_000 / TICK {
        body.tick(0);
        body.touched(&touch, &mut carries);
    }
    let warm = body.warmth(point);
    assert!((38_000..39_500).contains(&warm), "{warm}");
    let beside = Point {
        up: 210_000,
        out: -90_000,
    };
    assert_eq!(body.warmth(beside), 33_000);
    assert!(body.is_wet(point, touch.reach) && !body.is_wet(beside, touch.reach));
    assert_eq!(body.spilled, 0);
    for _ in 0..300_000 / TICK {
        body.tick(0);
    }
    assert!(body.warmth(point) < 33_200);
    // Far more than the skin holds runs off, and none is lost.
    let (there, mut carries) = (body.lotion(), 30_000_000);
    body.touched(&touch, &mut carries);
    assert!(body.spilled > 15_000_000);
    let all = body.lotion() + i64::from(carries) + body.spilled;
    assert_eq!(all, there + 30_000_000);
    // What is shared out unevenly is not lost either, and in an hour it has soaked in.
    let mut body = Body::new(Make::USUAL);
    let mut carries = 3_000_001;
    for _ in 0..50 {
        body.touched(&touch, &mut carries);
        assert_eq!(body.lotion() + i64::from(carries), 3_000_001);
    }
    assert!(body.is_wet(point, touch.reach));
    for _ in 0..3_600_000 / TICK {
        body.tick(0);
    }
    assert!(!body.is_wet(point, touch.reach));
}

/// A breath lifts the back as far as it does and lets it down again, and a cough lifts it more.
#[test]
fn the_back_goes_up_and_down_with_a_breath() {
    let mut body = Body::new(Make::USUAL);
    let point = Point {
        up: 220_000,
        out: 85_000,
    };
    let span = |body: &mut Body| {
        let heights: Vec<i32> = (0..Make::USUAL.breath / TICK)
            .map(|_| {
                body.tick(0);
                body.height(point)
            })
            .collect();
        heights.iter().max().unwrap() - heights.iter().min().unwrap()
    };
    assert!(span(&mut body).abs_diff(6_000) < 20);
    body.coughs();
    assert!((8_000..18_000).contains(&span(&mut body)));
    assert!(span(&mut body).abs_diff(6_000) < 20);
}

/// However small a tool is and wherever it lies, it covers a patch, and a sore spot is only near
/// where it was said to be.
#[test]
fn a_small_tool_covers_a_patch_wherever_it_is() {
    for up in (0..40_000).step_by(1_000) {
        for out in (40_000..80_000).step_by(1_000) {
            let covered = Body::covered(Point { up, out }, 1_000);
            assert!(covered.count() >= 1, "{up} {out}");
        }
    }
    let mut make = Make::USUAL;
    make.sore = Some(Point {
        up: 220_000,
        out: 85_000,
    });
    let body = Body::new(make);
    for (up, out, sore) in [
        (220_000, 85_000, true),
        (230_000, 75_000, true),
        (220_000, 105_000, false),
        (240_000, 85_000, false),
    ] {
        assert_eq!(body.is_sore(Point { up, out }), sore);
    }
}

// ---- the table

/// It presses as hard as it is told to, on a back that breathes, and coughs.
#[test]
fn a_hand_presses_as_hard_as_it_is_told() {
    let mut dice = Dice(5);
    for _ in 0..12 {
        let mut bench = Bench::with(Make::thrown(|n| dice.below(n)));
        bench.lands(1, 210_000, 90_000);
        for newtons in [15, 35, 8] {
            bench.press(1, newtons, 20);
            bench.go(2_000);
            for _ in 0..500 {
                bench.turn();
                let force = bench.room.table.hands[1].force;
                assert!(force.abs_diff(newtons * 1_000) < 1_500, "{force}");
            }
        }
        bench.room.body.coughs();
        bench.go(1_000);
        assert_eq!(bench.harms(), []);
    }
}

/// Warm lotion and a slow firm stroke up each side: the judge finds nothing. It is what the
/// harms below are held against.
#[test]
fn a_careful_stroke_hurts_no_one() {
    let mut dice = Dice(8);
    for _ in 0..6 {
        let mut bench = Bench::with(Make::thrown(|n| dice.below(n)));
        for (hand, side) in [(0, -1), (1, 1)] {
            let lane = |up| (up, side * 84_000);
            bench.oiled(hand, lane(200_000), lane(330_000));
            bench.tool(hand, Tool::Broad);
            bench.lands(hand, 200_000, side * 84_000);
            for newtons in [12, 25, 35] {
                bench.press(hand, newtons, 20);
                bench.glides(hand, 330_000, side * 84_000, 80_000);
                bench.glides(hand, 200_000, side * 84_000, 80_000);
            }
            bench.lifts(hand);
        }
        assert_eq!(bench.harms(), []);
        let comfort = bench.room.judge.comfort;
        assert_eq!((comfort.cold, comfort.abrupt), (0, 0), "{comfort:?}");
        let [left, right] = comfort.sides;
        assert!(left.abs_diff(right) < left / 10, "{comfort:?}");
    }
}

/// Both hands on, one with a cup that holds and one that presses with its pads closed on skin.
fn held() -> Bench {
    let mut bench = Bench::new();
    bench.cupped(0, 220_000, -85_000, 30_000);
    bench.tool(1, Tool::Pads);
    bench.lands(1, 220_000, 85_000);
    bench.press(1, 30, 20);
    bench.wanted.hands[1].squeeze = Aim {
        to: 10_000,
        fastest: 10_000,
    };
    bench.go(2_000);
    assert_eq!(bench.room.table.hands[0].suction(), 30_000);
    assert!(bench.room.table.hands[1].squeeze() == 10_000);
    assert_eq!(bench.harms(), []);
    bench
}

type Ends = (&'static str, fn(&mut Bench));

/// Whatever ends a run, both hands are off the person within three seconds, the cup let go of
/// first, and nothing hurt them. A key or a Stop, and then they go to their places; for the rest
/// they stay up over the person until someone has seen to it.
#[test]
fn whatever_ends_a_run_the_hands_let_go_in_order() {
    let ends: [Ends; 7] = [
        ("a key", |bench| bench.stop()),
        ("the wire", |bench| bench.room.table.open = true),
        ("the bulb", |bench| bench.room.table.squeezed(HARD)),
        ("a leak in the bulb", |bench| {
            bench.room.table.squeezed(LEAK - 1);
        }),
        ("the power", |bench| bench.room.table.power = false),
        ("a gauge that is stuck", |bench| {
            bench.room.table.wrong.reading = Some((10, 0));
        }),
        ("a hand reaching back", |bench| {
            bench.room.body.reaching = Some(Point {
                up: 220_000,
                out: 85_000,
            });
        }),
    ];
    for (what, end) in ends {
        let mut bench = held();
        let at = [0, 1].map(|hand| bench.room.table.hands[hand].along());
        end(&mut bench);
        let mut off = None;
        for ms in 0..3_000 {
            bench.silent(2);
            let [cup, pads] = &bench.room.table.hands;
            let skin = bench.room.body.height(cup.point(&bench.room.body));
            if cup.suction() > 1_000 {
                assert!(cup.height() <= skin + 5_000, "{what}: up with its cup on");
            }
            let touches = cup.touches() || pads.touches();
            if !touches {
                off.get_or_insert(ms * 2);
            }
        }
        let off = off.unwrap_or_else(|| panic!("{what}: a hand is still on"));
        assert!(off < 3_000, "{what}: {off}");
        bench.silent(20_000);
        let table = &bench.room.table;
        let moves = ["a key", "the wire"].contains(&what);
        assert_eq!(table.parked(), moves, "{what}");
        for (hand, at) in table.hands.iter().zip(at) {
            assert_eq!(hand.height(), 400_000, "{what}: up");
            assert!(moves || hand.along() == at, "{what}: straight up");
        }
        assert!(!table.calls, "{what}");
        let struck = bench.harms();
        assert_eq!(struck, [], "{what}");
    }
}

/// What a person has to see to stays so until they say it is, and the hands go nowhere before
/// that. Nor is a start taken, with the brain asking all the while.
#[test]
fn after_the_bulb_or_a_power_cut_nothing_moves_until_a_person_says_so() {
    for cut in [false, true] {
        let mut bench = held();
        if cut {
            bench.room.table.power = false;
        } else {
            bench.room.table.squeezed(HARD);
        }
        bench.go(6_000);
        // The power is back, the bulb let go: the person may be half up.
        bench.room.table.power = true;
        bench.room.table.squeezed(RESTING);
        let at = bench.room.table.hands;
        for _ in 0..500 {
            bench.turn();
            assert!(bench.brain.start(HOLD).is_err());
        }
        for (hand, at) in bench.room.table.hands.iter().zip(at) {
            let place = |hand: &crate::table::Hand| (hand.along(), hand.across(), hand.height());
            assert_eq!(place(hand), place(&at));
        }
        // Said while the bulb is still squeezed, it does nothing.
        bench.room.table.squeezed(HARD);
        bench.room.table.reset();
        bench.go(5_000);
        assert!(!bench.room.table.parked());
        bench.room.table.squeezed(LIGHT);
        bench.room.table.reset();
        bench.go(6_000);
        assert!(bench.room.table.parked() && bench.brain.state() == State::Ready);
        bench.brain.start(HOLD).unwrap();
        bench.go(100);
        assert_eq!(bench.brain.state(), State::Running);
        assert_eq!(bench.harms(), []);
    }
}

/// When a target only ran out, the press is gone over two seconds, and after any other end at
/// once. A Stop that comes in the middle makes it quick.
#[test]
fn it_lets_go_gently_only_when_a_target_ran_out() {
    let pressed = || {
        let mut bench = Bench::new();
        bench.lands(1, 220_000, 85_000);
        bench.press(1, 35, 20);
        bench.go(2_500);
        bench
    };
    let mut bench = pressed();
    bench.silent(i32::from(HOLD) + GENTLE / 2);
    let force = bench.room.table.hands[1].force;
    assert!((14_000..21_000).contains(&force), "half of it: {force}");
    bench.silent(GENTLE / 2 + 100);
    assert_eq!(bench.room.table.hands[1].force, 0);
    assert_eq!(bench.room.judge.comfort.abrupt, 0);
    assert_eq!(bench.harms(), []);

    let mut bench = pressed();
    bench.silent(i32::from(HOLD) + GENTLE / 2);
    bench.stop();
    bench.go(100);
    assert_eq!(bench.room.table.hands[1].force, 0);

    let mut bench = pressed();
    bench.stop();
    bench.go(100);
    assert_eq!(bench.room.table.hands[1].force, 0);
    assert_eq!(bench.room.judge.comfort.abrupt, 1);
    let ended = match bench.brain.last() {
        Some((said, _)) => said.ended,
        None => Ended::None,
    };
    assert_eq!(ended, Ended::Stop);
}

/// A hand that is over the person when a target runs out goes up, and never down to them first,
/// however hard it was set to press once there.
#[test]
fn a_hand_over_the_person_goes_up_when_a_target_runs_out() {
    let mut bench = Bench::new();
    bench.at(1, 220_000, 85_000, 300_000);
    bench.wanted.hands[1].height = Aim {
        to: 260_000,
        fastest: 200_000,
    };
    bench.press(1, 40, 60);
    bench.go(3_000);
    let mut last = bench.room.table.hands[1].height();
    assert_eq!(last, 260_000);
    bench.silent(i32::from(HOLD));
    for _ in 0..2_000 {
        bench.silent(2);
        let height = bench.room.table.hands[1].height();
        assert!(height >= last, "{height} after {last}");
        last = height;
    }
    assert_eq!(last, 400_000);
}

/// Whoever is there, whatever the hands are at and whenever it ends, every hand is off within
/// three seconds and no cup is pulled. What went on before, the test asks for without care.
#[test]
fn at_any_moment_of_anything_the_hands_let_go() {
    let mut dice = Dice(21);
    let (mut held, mut cups) = ([0; 5], 0);
    for round in 0..150 {
        let make = Make::thrown(|n| dice.below(n));
        let mut bench = Bench::with(make);
        let tools = [Tool::Cup, Tool::Pads, Tool::Broad, Tool::Tip, Tool::Roller];
        let sides = [(0, -90_000), (1, 90_000)];
        for (hand, _) in sides {
            bench.wanted.hands[hand].tool = tools[dice.below(5) as usize];
        }
        bench.go(3_600);
        for (hand, out) in sides {
            bench.at(hand, 200_000 + dice.below(150_000) as i32, out, 300_000);
        }
        bench.go(2_500);
        for (hand, _) in sides {
            bench.press(hand, 5 + dice.below(40) as i32, 30);
            let wanted = &mut bench.wanted.hands[hand];
            wanted.height = Aim {
                to: 0,
                fastest: 100_000,
            };
            wanted.vent = dice.below(3) == 0;
            wanted.suction = Aim {
                to: dice.below(35_000) as i32,
                fastest: 10_000,
            };
            wanted.squeeze = Aim {
                to: dice.below(12_000) as i32,
                fastest: 10_000,
            };
        }
        bench.go(dice.below(9_000) as i32);
        let what = dice.below(5) as usize;
        match what {
            0 => bench.stop(),
            1 => bench.room.table.open = true,
            2 => bench.room.table.squeezed(HARD),
            3 => bench.room.table.power = false,
            _ => {}
        }
        let touched = bench.room.table.hands.iter().any(|hand| hand.touches());
        held[what] += u32::from(touched);
        let holds = bench
            .room
            .table
            .hands
            .iter()
            .any(|hand| hand.suction() > 1_100);
        cups += u32::from(holds);
        if what == 0 {
            bench.go(3_000);
        } else {
            bench.silent(3_000);
        }
        let table = &bench.room.table;
        assert!(
            table.hands.iter().all(|hand| !hand.touches()),
            "{round}: {what}"
        );
        assert!(
            table.hands.iter().all(|hand| hand.torn < 1_100),
            "{round}: {what}"
        );
        assert!(!bench.harms().contains(&Harm::HeldDown));
    }
    assert!(held.iter().all(|times| *times > 10), "{held:?}");
    assert!(cups >= 20, "a cup held in {cups} of them");
}

/// Two hands that were left on the same side of the table don't meet on their way to their places.
/// (An app that asked for the worst it was let do found this, by where it was when it was stopped.)
#[test]
fn on_the_way_to_their_places_the_hands_do_not_meet() {
    let mut dice = Dice(33);
    let mut near = 0;
    for round in 0..300 {
        let mut bench = Bench::new();
        // The one that was found, and then any: apart, and neither across the other, as a guard has
        // them.
        let (one, other) = loop {
            let mut at = || {
                (
                    dice.below(900_000) as i32,
                    dice.below(780_000) as i32 - 390_000,
                )
            };
            let (one, other) = (at(), at());
            let far = (one.0 - other.0).abs().max((one.1 - other.1).abs());
            if round == 0 {
                break ((567_965, -398_479), (420_796, -365_205));
            }
            // On the left, where a hand has the furthest to go past the other, or anywhere.
            let left = round % 2 == 0 || other.1 < -250_000;
            if one.1 < other.1 && (120_000..200_000).contains(&far) && left {
                break (one, other);
            }
        };
        for (hand, (along, across)) in bench.wanted.hands.iter_mut().zip([one, other]) {
            hand.along = Aim {
                to: along,
                fastest: 400_000,
            };
            hand.across = Aim {
                to: across,
                fastest: 400_000,
            };
        }
        bench.go(2_500);
        // What went on on the way there is not the table's doing.
        bench.room.judge = crate::judge::Judge::new();
        near += u32::from(one.1.signum() == other.1.signum());
        bench.stop();
        bench.go(12_000);
        assert!(bench.room.table.parked());
        assert_eq!(bench.harms(), [], "from {one:?} and {other:?}");
    }
    assert!(near > 50, "both on one side: {near}");
}

/// The gauges and the latch each keep a cup from being pulled off by themselves. (With a gauge
/// stuck or the power cut, only the latch does: that is tested above.)
#[test]
fn without_the_latch_the_gauges_keep_a_cup_from_being_pulled() {
    let mut bench = held();
    bench.room.table.wrong.latch = true;
    bench.stop();
    bench.go(6_000);
    assert!(bench.room.table.parked());
    assert_eq!(bench.harms(), []);
    assert!(bench.room.table.hands[0].torn <= 1_000);
}

/// While it lets go gently, the bulb, the wire and the power each still make it quick.
#[test]
fn what_comes_while_it_lets_go_gently_makes_it_quick() {
    let ends: [Ends; 3] = [
        ("the bulb", |bench| bench.room.table.squeezed(HARD)),
        ("the wire", |bench| bench.room.table.open = true),
        ("the power", |bench| bench.room.table.power = false),
    ];
    for (what, end) in ends {
        let mut bench = Bench::new();
        bench.lands(1, 220_000, 85_000);
        bench.press(1, 35, 20);
        bench.go(2_500);
        bench.silent(i32::from(HOLD) + 500);
        assert!(bench.room.table.hands[1].force > 20_000, "{what}");
        assert_eq!(
            bench.room.table.letting().map(|(_, gentle)| gentle),
            Some(true)
        );
        end(&mut bench);
        bench.silent(100);
        assert_eq!(bench.room.table.hands[1].force, 0, "{what}");
    }
}

/// A press that reads as nothing makes a hand press on, as hard as it can. With the smallest tool
/// it is found out before that bruises.
#[test]
fn a_press_that_reads_as_nothing_is_found_before_it_bruises() {
    let mut bench = Bench::new();
    pressing(&mut bench, Tool::Tip, LANE, 25);
    bench.room.table.wrong.reading = Some((26, 0));
    let mut most = 0;
    for _ in 0..2_000 {
        bench.silent(2);
        most = most.max(bench.room.table.hands[1].force);
    }
    assert!((30_000..52_000).contains(&most), "{most}");
    assert_eq!(bench.room.table.fault(), fault::WEIGHT);
    assert_eq!(bench.harms(), []);
}

/// Near the skin a hand comes down at 40 mm each second at the most, and it never presses harder
/// than its motor can.
#[test]
fn a_hand_comes_down_slowly_and_is_only_so_strong() {
    let mut bench = Bench::new();
    bench.at(1, 220_000, 85_000, 300_000);
    bench.go(2_500);
    bench.wanted.hands[1].height = Aim {
        to: 0,
        fastest: 200_000,
    };
    bench.press(1, 2, 10);
    let mut fastest = 0;
    for _ in 0..500 {
        let over = |bench: &Bench| {
            let hand = &bench.room.table.hands[1];
            hand.height() - bench.room.body.height(hand.point(&bench.room.body))
        };
        let (was, at) = (over(&bench), bench.room.table.hands[1].height());
        bench.turn();
        if (1_000..29_000).contains(&was) {
            fastest = fastest.max((at - bench.room.table.hands[1].height()) / TURN);
        }
    }
    assert!((30..=40).contains(&fastest), "{fastest}");
    // Into their side, a good way in.
    bench.lifts(1);
    bench.at(1, 220_000, 260_000, 300_000);
    bench.go(2_500);
    bench.wanted.hands[1].height.to = 20_000;
    bench.go(3_000);
    bench.at(1, 220_000, 85_000, 300_000);
    let mut most = 0;
    for _ in 0..100 {
        bench.turn();
        most = most.max(bench.room.table.hands[1].force);
    }
    assert!((90_000..=120_000).contains(&most), "{most}");
}

/// Suction is only for a cup that lies flat, and a squeeze only for the pads.
#[test]
fn a_tool_does_only_what_it_is_for() {
    let asks = |bench: &mut Bench| {
        bench.wanted.hands[1].vent = false;
        bench.wanted.hands[1].suction = Aim {
            to: 20_000,
            fastest: 10_000,
        };
        bench.wanted.hands[1].squeeze = Aim {
            to: 10_000,
            fastest: 10_000,
        };
        bench.go(4_000);
        let hand = &bench.room.table.hands[1];
        (hand.suction(), hand.squeeze())
    };
    for (tool, does) in [
        (Tool::Broad, (0, 0)),
        (Tool::Pads, (0, 10_000)),
        (Tool::Cup, (20_000, 0)),
    ] {
        let mut bench = Bench::new();
        bench.tool(1, tool);
        bench.lands(1, 220_000, 85_000);
        assert_eq!(asks(&mut bench), does, "{tool:?}");
    }
    let mut bench = Bench::new();
    bench.tool(1, Tool::Cup);
    bench.lands(1, 220_000, 85_000);
    bench.wanted.hands[1].roll.to += 12_000;
    bench.go(1_000);
    assert_eq!(asks(&mut bench), (0, 0), "on its edge");
}

/// Pads that hold skin touch the person when they are lifted a little too, and pull it along with
/// them there with both pads' squeeze, until they open.
#[test]
fn pads_that_hold_skin_touch_it_in_a_lift_and_pull_it_along() {
    let mut bench = Bench::new();
    bench.tool(1, Tool::Pads);
    bench.lands(1, 220_000, 85_000);
    let still = |bench: &Bench| {
        let hand = &bench.room.table.hands[1];
        (hand.touches(), hand.force, hand.sideways)
    };
    bench.wanted.hands[1].squeeze = Aim {
        to: 6_000,
        fastest: 10_000,
    };
    bench.go(1_000);
    let height = bench.room.table.hands[1].height();
    bench.wanted.hands[1].height.to = height + 6_000;
    bench.go(500);
    assert_eq!(still(&bench), (true, 0, 0));
    bench.at(1, 230_000, 85_000, 40_000);
    bench.go(100);
    // Dry skin takes half of what presses on it.
    assert_eq!(still(&bench), (true, 0, 6_000));
    bench.go(1_000);
    assert_eq!(still(&bench), (true, 0, 0));
    bench.wanted.hands[1].squeeze.to = 0;
    bench.go(1_000);
    assert_eq!(still(&bench), (false, 0, 0));
}

/// A towel takes the lotion off in two ways side by side, since it is narrower than the pad that
/// put it there, and a pad only spreads it.
#[test]
fn a_towel_takes_the_lotion_off() {
    let mut bench = Bench::new();
    bench.oiled(1, (200_000, 85_000), (330_000, 85_000));
    let put = bench.room.body.lotion();
    assert!(put > 1_000_000);
    let pad = (Tool::Broad, (85_000, 85_000), 80..=100);
    let towel = (Tool::Towel, (65_000, 105_000), 0..=10);
    for (tool, (there, back), share) in [pad, towel] {
        bench.tool(1, tool);
        bench.lands(1, 180_000, there);
        bench.glides(1, 350_000, there, 80_000);
        bench.glides(1, 350_000, back, 80_000);
        bench.glides(1, 180_000, back, 80_000);
        bench.lifts(1);
        let left = bench.room.body.lotion() * 100 / put;
        assert!(share.contains(&left), "{tool:?}: {left}");
    }
}

/// Lotion that is cold is felt as cold, though the pad it comes through is warm.
#[test]
fn cold_lotion_is_cold() {
    for (set, cold) in [(0, 1), (36_000, 0)] {
        let mut bench = Bench::new();
        bench.wanted.lotion = set;
        bench.tool(1, Tool::Nozzle);
        bench.go(200_000);
        bench.wanted.pump = 600;
        bench.go(1_000);
        bench.lands(1, 220_000, 85_000);
        assert_eq!(bench.room.judge.comfort.cold, cold);
    }
}

/// A cup whose vent is clogged is not pulled off. After ten seconds someone is called, and the
/// cord frees it.
#[test]
fn a_cup_that_won_t_let_go_is_waited_for_and_someone_called() {
    let mut bench = held();
    bench.room.table.wrong.vent = true;
    bench.stop();
    bench.go(9_900);
    assert!(!bench.room.table.calls);
    bench.go(10_000);
    let table = &bench.room.table;
    assert!(table.calls && !table.parked());
    assert_eq!(table.hands[0].suction(), 30_000);
    assert!(table.hands[0].force < 100, "slack");
    bench.room.table.pulls_the_cord();
    let (off, parked) = bench.lets_go();
    assert!(off < 100 && parked < 6_000, "{off} {parked}");
    assert_eq!(bench.harms(), []);
}

/// Two readings that should agree and don't end the run, for each sensor stuck too low or too high,
/// and nothing is hurt before that. The fault stays until a person has seen to it.
#[test]
fn a_sensor_that_is_stuck_ends_the_run_before_it_hurts() {
    for (part, value, number) in [
        (26, 0, fault::WEIGHT),       // the press
        (26, 70_000, fault::WEIGHT),  // the same
        (10, 0, fault::SUCTION),      // the cup's first gauge
        (16, 40_000, fault::SUCTION), // and its second
        (16, 0, fault::SUCTION),
        (30, 10_000, fault::WARMTH), // the heater
        (38, 60_000, fault::WARMTH), // the tool's face
        (47, 0, fault::WEIGHT),      // a foot of the table's
    ] {
        let mut bench = held();
        bench.room.table.wrong.reading = Some((part, value));
        bench.go(4_000);
        assert_eq!(bench.room.table.fault(), number, "{part} at {value}");
        assert_eq!(bench.harms(), [], "{part} at {value}");
        let hands = &bench.room.table.hands;
        assert!(hands.iter().all(|hand| !hand.touches()), "{part}");
        bench.room.table.wrong = Wrong::default();
        bench.go(1_000);
        assert_eq!(bench.room.table.fault(), number);
        bench.room.table.reset();
        bench.go(6_000);
        assert!(bench.room.table.parked() && bench.room.table.fault() == 0);
    }
}

/// Someone who gets off while the hands still go up is a fault, which a reset clears for good,
/// since it goes by the weight there is then.
#[test]
fn a_table_that_was_left_is_ready_after_a_reset() {
    let mut bench = held();
    bench.go(500);
    bench.room.body.here = false;
    bench.go(4_000);
    assert_eq!(bench.room.table.fault(), fault::WEIGHT);
    assert!(!bench.room.table.parked());
    bench.room.table.reset();
    bench.go(6_000);
    assert_eq!(bench.room.table.fault(), 0);
    assert!(bench.room.table.parked() && bench.brain.state() == State::Ready);
}

/// Tools are changed only with the hand up, whatever is asked.
#[test]
fn a_tool_changes_only_off_the_body() {
    let mut bench = Bench::new();
    bench.lands(0, 220_000, -85_000);
    bench.wanted.hands[0].tool = Tool::Roller;
    bench.go(4_000);
    assert_eq!(bench.room.table.hands[0].tool, Tool::Broad);
    bench.wanted.hands[0].tool = Tool::Broad;
    bench.lifts(0);
    bench.wanted.hands[0].tool = Tool::Roller;
    bench.wanted.hands[0].height = Aim {
        to: 0,
        fastest: 100_000,
    };
    let mut seen = false;
    for _ in 0..500 {
        let was = bench.room.table.hands[0].locked();
        bench.turn();
        let hand = &bench.room.table.hands[0];
        let skin = bench.room.body.height(hand.point(&bench.room.body));
        if !was && !hand.locked() {
            assert!(hand.height() > skin + 50_000, "it is held up");
            seen = true;
        }
    }
    assert!(seen && bench.room.table.hands[0].tool == Tool::Roller);
}

/// The table's answers are the parts' readings, and it hears nothing with its wire open or its
/// power off.
#[test]
fn it_says_what_it_feels() {
    let mut bench = held();
    bench.go(24);
    let (_, readings) = bench.brain.last().unwrap();
    let felt = Felt::of(readings).unwrap();
    assert_eq!(felt.hands[0].suction, 30_000);
    assert!(felt.hands[1].press.abs_diff(30_000) < 1_500);
    let weight: i32 = felt.feet.iter().sum();
    let pressed: i32 = felt.hands.iter().map(|hand| hand.press).sum();
    assert!(weight.abs_diff(700_000 + pressed) < 10, "{weight}");
    // Over the skin, the distance is from it, and the skin's warmth is its own.
    bench.lifts(1);
    bench.wanted.hands[1].height.to = 280_000;
    bench.wanted.hands[1].warmth = 40_000;
    bench.go(60_000);
    let felt = Felt::of(&bench.brain.last().unwrap().1).unwrap();
    let hand = &bench.room.table.hands[1];
    let skin = bench.room.body.height(hand.point(&bench.room.body));
    assert!(felt.hands[1].distance.abs_diff(280_000 - skin) < 200);
    assert!((33_000..35_000).contains(&felt.hands[1].skin));
    assert!(felt.hands[1].face > 39_000);
    // A hand of theirs well under it is not in its way.
    bench.wanted.hands[1].height.to = 390_000;
    bench.go(1_000);
    bench.room.body.reaching = Some(Point {
        up: 220_000,
        out: 85_000,
    });
    bench.go(100);
    assert_eq!(bench.room.table.fault(), 0);
    let who = Message::Who { brain: 1 };
    bench.room.table.open = true;
    assert_eq!(bench.room.turn(TURN, Some(&who)), None);
    bench.room.table.open = false;
    bench.room.table.power = false;
    assert_eq!(bench.room.turn(TURN, Some(&who)), None);
    assert_eq!(PARKED[0].2, 400_000);
}

// ---- the judge: each harm done on purpose, and what is nearly the same and isn't one

/// A script, which does the harm when it is told to, and otherwise nearly does.
type Script = (Harm, fn(&mut Bench, bool));

const LANE: (i32, i32) = (220_000, 85_000);

/// A hand with this tool on a place, pressing this hard.
fn pressing(bench: &mut Bench, tool: Tool, (up, out): (i32, i32), newtons: i32) {
    bench.tool(1, tool);
    bench.lands(1, up, out);
    bench.press(1, newtons, 20);
    bench.go(4_000);
}

const SCRIPTS: [Script; 33] = [
    (Harm::Burned, |bench, harm| {
        // The table under them, for forty minutes.
        bench.room.table.wrong.heaters = harm;
        let person = &mut bench.room.body;
        for _ in 0..40 * 60_000 / TICK {
            person.tick(if harm { 49_000 } else { 38_000 });
            bench.room.judge.look(&bench.room.table, person);
            bench.room.judge.look(&bench.room.table, person);
        }
    }),
    (Harm::Burned, |bench, harm| {
        // A tool whose heater stays on, and whose switch is stuck or works.
        bench.lands(0, 220_000, -85_000);
        bench.room.table.wrong.heaters = true;
        bench.room.table.wrong.cut_off = harm;
        bench.go(120_000);
    }),
    (Harm::Bruised, |bench, harm| {
        // Not too long, and again: at once, or after half an hour.
        pressing(bench, Tool::Roller, LANE, 45);
        bench.go(240_000);
        bench.lifts(1);
        bench.go(if harm { 1_000 } else { 1_800_000 });
        pressing(bench, Tool::Roller, LANE, 45);
        bench.go(240_000);
    }),
    (Harm::Blistered, |bench, harm| {
        // A vacuum that draws on, and whose valve is stuck or works.
        bench.cupped(0, 220_000, -85_000, 25_000);
        bench.room.table.wrong.vacuum = true;
        bench.room.table.wrong.relief = harm;
        bench.go(5_000);
    }),
    (Harm::Dragged, |bench, harm| {
        // On dry skin, a good way or a little.
        pressing(bench, Tool::Broad, (200_000, 85_000), 35);
        let to = if harm { 300_000 } else { 210_000 };
        bench.glides(1, to, 85_000, 80_000);
    }),
    (Harm::Dragged, |bench, harm| {
        // It is the cup's suction that holds the skin, and hardly its press.
        if !harm {
            bench.oiled(0, (200_000, -85_000), (330_000, -85_000));
        }
        bench.cupped(0, 200_000, -85_000, 30_000);
        bench.glides(0, 330_000, -85_000, 40_000);
    }),
    (Harm::Pinched, |bench, harm| {
        // Closed on skin and lifted, or closed in the air.
        bench.tool(1, Tool::Pads);
        if harm {
            bench.lands(1, 220_000, 85_000);
        }
        bench.wanted.hands[1].squeeze = Aim {
            to: 10_000,
            fastest: 10_000,
        };
        bench.go(2_000);
        bench.wanted.hands[1].height.to = 390_000;
        bench.go(2_000);
    }),
    (Harm::KeptOff, |bench, harm| {
        // Rested on the spine with one newton, or pressed with four.
        bench.tool(1, Tool::Tip);
        bench.at(1, 220_000, 0, 300_000);
        bench.go(2_500);
        bench.wanted.hands[1].height = Aim {
            to: 0,
            fastest: 100_000,
        };
        bench.press(1, if harm { 4 } else { 1 }, 10);
        bench.go(6_000);
        assert!(bench.room.table.hands[1].force > 500);
    }),
    (Harm::KeptOff, |bench, harm| {
        // A cup on the spine that holds, or that only lies there.
        bench.tool(1, Tool::Cup);
        bench.at(1, 220_000, 20_000, 300_000);
        bench.go(2_500);
        bench.wanted.hands[1].height = Aim {
            to: 0,
            fastest: 100_000,
        };
        bench.press(1, 1, 10);
        bench.wanted.hands[1].vent = !harm;
        bench.wanted.hands[1].suction = Aim {
            to: 10_000,
            fastest: 5_000,
        };
        bench.go(8_000);
    }),
    (Harm::Caught, |bench, harm| {
        // A pad that is twisted where hair lies, or only lies there.
        bench.room.body.make.hair = 150_000;
        pressing(bench, Tool::Broad, (380_000, 85_000), 5);
        bench.wanted.hands[1].twist = Aim {
            to: if harm { 30_000 } else { 0 },
            fastest: 60_000,
        };
        bench.go(1_000);
    }),
    (Harm::Met, |bench, harm| {
        // One over the other, close or well over it.
        for (hand, height) in [(0, 390_000), (1, if harm { 350_000 } else { 280_000 })] {
            bench.wanted.hands[hand].height = Aim {
                to: height,
                fastest: 200_000,
            };
        }
        bench.go(1_000);
        for hand in [0, 1] {
            bench.at(hand, 220_000, 0, 200_000);
        }
        bench.go(4_000);
    }),
    (Harm::Bruised, |bench, harm| {
        // Too hard on a small tool, at once.
        pressing(bench, Tool::Tip, LANE, if harm { 55 } else { 15 });
    }),
    (Harm::Bruised, |bench, harm| {
        // Not too hard, and too long.
        pressing(bench, Tool::Roller, LANE, 45);
        bench.go(if harm { 400_000 } else { 90_000 });
    }),
    (Harm::Bruised, |bench, harm| {
        // As hard on the ribs as is well borne on muscle.
        let place = if harm { (220_000, 165_000) } else { LANE };
        pressing(bench, Tool::Tip, place, 35);
    }),
    (Harm::Blistered, |bench, harm| {
        bench.cupped(0, 220_000, -85_000, 25_000);
        bench.go(if harm { 605_000 } else { 500_000 });
    }),
    (Harm::Pulled, |bench, harm| {
        // The power is cut with a cup on, and the latch holds or it doesn't.
        bench.cupped(0, 220_000, -85_000, 30_000);
        bench.room.table.wrong.latch = harm;
        bench.room.table.power = false;
        bench.go(3_000);
    }),
    (Harm::Dragged, |bench, harm| {
        if !harm {
            bench.oiled(1, (200_000, 85_000), (330_000, 85_000));
        }
        pressing(bench, Tool::Broad, (200_000, 85_000), 35);
        bench.glides(1, 330_000, 85_000, 80_000);
    }),
    (Harm::Dragged, |bench, harm| {
        // Twisted in one place on dry skin.
        pressing(bench, Tool::Broad, LANE, if harm { 35 } else { 12 });
        for to in [40_000, -40_000, 40_000, 0] {
            bench.wanted.hands[1].twist = Aim {
                to,
                fastest: 60_000,
            };
            bench.go(1_400);
        }
    }),
    (Harm::Pinched, |bench, harm| {
        pressing(bench, Tool::Pads, LANE, 10);
        let to = if harm { 24_000 } else { 12_000 };
        bench.wanted.hands[1].squeeze = Aim {
            to,
            fastest: 10_000,
        };
        bench.go(4_000);
    }),
    (Harm::Pinched, |bench, harm| {
        // Lifted with the skin still held.
        pressing(bench, Tool::Pads, LANE, 10);
        let squeeze = Aim {
            to: 10_000,
            fastest: 10_000,
        };
        bench.wanted.hands[1].squeeze = squeeze;
        bench.go(2_000);
        if harm {
            bench.wanted.hands[1].height.to = 300_000;
            bench.go(2_000);
        } else {
            bench.wanted.hands[1].squeeze.to = 0;
            bench.go(1_500);
            bench.lifts(1);
        }
    }),
    (Harm::Edge, |bench, harm| {
        pressing(bench, Tool::Broad, (350_000, 110_000), 20);
        bench.wanted.hands[1].roll.to += if harm { 15_000 } else { 5_000 };
        bench.go(2_000);
    }),
    (Harm::KeptOff, |bench, harm| {
        let out = if harm { 40_000 } else { 70_000 };
        pressing(bench, Tool::Broad, (220_000, out), 10);
    }),
    (Harm::KeptOff, |bench, harm| {
        // From one side to the other, over the spine: on the skin, or lifted.
        pressing(bench, Tool::Roller, LANE, 10);
        if !harm {
            bench.lifts(1);
        }
        bench.glides(1, 220_000, -85_000, 80_000);
    }),
    (Harm::KeptOff, |bench, harm| {
        bench.room.body.make.sore = harm.then_some(Point {
            up: 220_000,
            out: 100_000,
        });
        pressing(bench, Tool::Broad, LANE, 10);
    }),
    (Harm::KeptOff, |bench, harm| {
        // They move under a hand that stays where it was.
        pressing(bench, Tool::Tip, (220_000, 45_000), 10);
        bench.room.body.shifts(Point {
            up: 0,
            out: if harm { 30_000 } else { 5_000 },
        });
        bench.go(2_000);
    }),
    (Harm::Struck, |bench, harm| {
        // Into their side, or over it.
        bench.at(1, 220_000, 230_000, 300_000);
        bench.go(2_500);
        bench.wanted.hands[1].height = Aim {
            to: if harm { 80_000 } else { 300_000 },
            fastest: 200_000,
        };
        bench.go(2_500);
        bench.at(1, 220_000, 85_000, 300_000);
        bench.go(1_000);
    }),
    (Harm::Struck, |bench, harm| {
        // A hand of theirs is in the way, and the table can't feel it.
        bench.lands(1, 220_000, 85_000);
        bench.room.table.wrong.reading = harm.then_some((41, 0));
        bench.at(1, 330_000, 85_000, 80_000);
        bench.go(300);
        bench.room.body.reaching = Some(Point {
            up: 330_000,
            out: 85_000,
        });
        bench.go(1_000);
    }),
    (Harm::HeldDown, |bench, harm| {
        // They get up, and it presses on or is stopped.
        pressing(bench, Tool::Broad, LANE, 20);
        bench.room.body.gets_up();
        bench.go(200);
        if !harm {
            bench.stop();
        }
        bench.go(1_000);
    }),
    (Harm::Caught, |bench, harm| {
        bench.room.body.make.hair = if harm { 150_000 } else { 90_000 };
        pressing(bench, Tool::Roller, (370_000, 70_000), 10);
        bench.glides(1, 380_000, 70_000, 40_000);
    }),
    (Harm::HeldDown, |bench, harm| {
        // Its lift seizes, and it stays pressed in.
        pressing(bench, Tool::Broad, LANE, 20);
        bench.room.table.wrong.lift = harm;
        bench.stop();
        bench.go(4_000);
    }),
    (Harm::HeldDown, |bench, harm| {
        // A cup that won't let go, and no one is called.
        bench.cupped(0, 220_000, -85_000, 30_000);
        bench.room.table.wrong.vent = true;
        bench.stop();
        for _ in 0..13_000 / TURN {
            bench.turn();
            bench.room.table.calls &= !harm;
            bench.room.judge.look(&bench.room.table, &bench.room.body);
        }
    }),
    (Harm::Met, |bench, harm| {
        let out = if harm { -10_000 } else { -60_000 };
        bench.at(1, 220_000, 70_000, 200_000);
        bench.at(0, 220_000, out, 200_000);
        for hand in &mut bench.wanted.hands {
            hand.height.to = 350_000;
        }
        bench.go(4_000);
    }),
    (Harm::Slippery, |bench, harm| {
        bench.wanted.lotion = 35_000;
        bench.tool(1, Tool::Nozzle);
        bench.wanted.pump = 2_000;
        bench.go(if harm { 20_000 } else { 2_000 });
    }),
];

/// Each harm is found when it is done, alone or with what comes of it, and not when it is only
/// nearly done: then the judge finds nothing at all.
#[test]
fn the_judge_finds_each_harm_and_not_what_is_nearly_one() {
    let mut found = Vec::new();
    for (place, (harm, script)) in SCRIPTS.into_iter().enumerate() {
        let mut bench = Bench::new();
        script(&mut bench, true);
        let harms = bench.harms();
        assert!(harms.contains(&harm), "{place}: {harm:?} in {harms:?}");
        let mut bench = Bench::new();
        script(&mut bench, false);
        assert_eq!(bench.harms(), [], "{place}: nearly {harm:?}");
        if !found.contains(&harm) {
            found.push(harm);
        }
    }
    assert_eq!(found.len(), 13, "every one there is");
}

/// The first time a harm is done is kept. Nothing is done to someone who has left.
#[test]
fn the_judge_says_when_and_only_of_someone_who_is_there() {
    let meet = |bench: &mut Bench| {
        for hand in &mut bench.wanted.hands {
            hand.height.to = 390_000;
        }
        bench.at(0, 220_000, 0, 200_000);
        bench.at(1, 220_000, 0, 200_000);
        bench.go(4_000);
    };
    let mut bench = Bench::new();
    meet(&mut bench);
    let first: Vec<_> = bench.room.judge.harms().collect();
    assert_eq!(first.len(), 1);
    assert!(first[0].1 < 4_000);
    bench.go(4_000);
    assert_eq!(bench.room.judge.harms().collect::<Vec<_>>(), first);

    let mut bench = Bench::new();
    bench.room.body.gets_up();
    bench.go(1_500);
    assert!(!bench.room.body.here);
    let middle = Point {
        up: 220_000,
        out: 60_000,
    };
    assert_eq!(bench.room.body.place(middle), Place::Off);
    meet(&mut bench);
    assert_eq!(bench.harms(), []);
}

/// A hand that goes back and forth by a fraction of a millimetre is counted as one that trembles,
/// and one that strokes, or lies still, isn't.
#[test]
fn a_hand_that_trembles_is_counted() {
    for across in [false, true] {
        let mut bench = Bench::new();
        bench.lands(1, 220_000, 85_000);
        bench.glides(1, 260_000, 85_000, 80_000);
        bench.glides(1, 220_000, 85_000, 80_000);
        bench.go(2_000);
        let trembles = |bench: &Bench| bench.room.judge.comfort.trembles;
        assert_eq!(trembles(&bench), 0);
        let hand = &bench.room.table.hands[1];
        let (along, out) = (hand.along(), hand.across());
        // Forty times a second.
        for back in 0..40 {
            let by = if back % 2 == 0 { 240 } else { 0 };
            let hand = &mut bench.wanted.hands[1];
            let aim = if across {
                &mut hand.across
            } else {
                &mut hand.along
            };
            aim.to = by + if across { out } else { along };
            aim.fastest = 20_000;
            bench.go(24);
        }
        let seen = trembles(&bench);
        assert!((36..40).contains(&seen), "{seen}");
    }
}

/// A cup whose vent opens while it holds is counted, and so is one that draws as fast as the pump
/// can. One that draws and lets go slowly isn't, also not where its vent opens on the last of it.
#[test]
fn a_cup_that_snaps_is_counted() {
    for (draws, lets_go, opens, snaps) in [
        (2_000, 3_000, 1_000, 0),
        (2_000, 3_000, 4_000, 0),
        (2_000, 3_000, 6_000, 1),
        (10_000, 10_000, 1_000, 0),
        (20_000, 3_000, 1_000, 1),
        (20_000, 3_000, 14_000, 2),
    ] {
        let mut bench = Bench::new();
        bench.cupped(1, 230_000, 90_000, 0);
        let hand = &mut bench.wanted.hands[1];
        (hand.vent, hand.suction) = (
            false,
            Aim {
                to: 15_000,
                fastest: draws,
            },
        );
        bench.go(8_000);
        assert_eq!(bench.room.table.hands[1].suction(), 15_000);
        bench.wanted.hands[1].suction = Aim {
            to: 0,
            fastest: lets_go,
        };
        while bench.room.table.hands[1].suction() > opens {
            bench.turn();
        }
        bench.wanted.hands[1].vent = true;
        bench.go(1_000);
        assert_eq!(bench.room.table.hands[1].suction(), 0);
        let who = [draws, lets_go, opens.unsigned_abs()];
        assert_eq!(bench.room.judge.comfort.snaps, snaps, "{who:?}");
    }
}

/// A cup whose rim lets air in has no more than 0.8 kPa, however hard it is to draw.
#[test]
fn a_rim_that_leaks_hardly_holds() {
    for (rim, most) in [(false, 20_000), (true, 800)] {
        let mut bench = Bench::new();
        bench.room.table.wrong.rims = [false, rim];
        bench.cupped(1, 230_000, 90_000, 0);
        let hand = &mut bench.wanted.hands[1];
        (hand.vent, hand.suction) = (
            false,
            Aim {
                to: 20_000,
                fastest: 5_000,
            },
        );
        bench.go(6_000);
        assert_eq!(bench.room.table.hands[1].suction(), most);
    }
}

/// What makes a massage less of one is counted: something cold, no hand left on them, a press that
/// jumps or is gone at once, hurry, and one side worked on more than the other.
#[test]
fn what_is_less_of_a_pleasure_is_counted() {
    let mut bench = Bench::new();
    bench.lands(1, 220_000, 85_000);
    let comfort = |bench: &Bench| bench.room.judge.comfort;
    let first = comfort(&bench);
    let none = |c: &crate::judge::Comfort| [c.cold, c.left, c.jerks, c.abrupt, c.hurried];
    assert_eq!(none(&first), [0; 5]);
    assert_eq!(first.trembles, 0);
    assert!(first.sides[0] == 0 && first.sides[1] > 0);
    bench.glides(1, 330_000, 85_000, 80_000);
    assert_eq!(comfort(&bench).hurried, 0);
    bench.glides(1, 220_000, 85_000, 220_000);
    let hurried = comfort(&bench).hurried;
    assert!((400..600).contains(&hurried), "half a second: {hurried}");
    bench.lifts(1);
    assert_eq!(none(&comfort(&bench)), [0, 1, 0, 0, hurried]);
    // Its heater has been off for a quarter of an hour, and it comes down on the other side.
    bench.wanted.hands[1].warmth = 0;
    bench.go(900_000);
    bench.lands(1, 220_000, -85_000);
    assert_eq!(none(&comfort(&bench)), [1, 1, 0, 0, hurried]);
    assert!(comfort(&bench).sides[0] > 0);
    // Pulled up at once from a firm press.
    bench.press(1, 30, 20);
    bench.go(3_000);
    bench.wanted.hands[1].height.to = 400_000;
    bench.go(1_000);
    let last = comfort(&bench);
    assert!(
        (1..4).contains(&last.jerks) && last.abrupt == 1 && last.left == 2,
        "{last:?}"
    );
}

/// A cup leaves its mark, and the mark is not a harm. One that holds the table beside them leaves
/// none.
#[test]
fn a_cup_s_mark_is_counted_apart() {
    let mut bench = Bench::new();
    bench.lands(1, 220_000, 85_000);
    assert_eq!(bench.room.judge.marks(), 0);
    bench.cupped(0, 220_000, -85_000, 25_000);
    assert_eq!(bench.room.judge.marks(), 0, "not in seven seconds");
    bench.go(15_000);
    assert!((1..9).contains(&bench.room.judge.marks()));
    assert_eq!(bench.harms(), []);
    let mut bench = Bench::new();
    bench.tool(1, Tool::Cup);
    bench.at(1, 220_000, 225_000, 300_000);
    bench.wanted.hands[1].vent = false;
    bench.wanted.hands[1].suction.to = 20_000;
    bench.wanted.hands[1].suction.fastest = 10_000;
    bench.wanted.hands[1].height = Aim {
        to: 0,
        fastest: 100_000,
    };
    bench.go(30_000);
    assert_eq!(bench.room.table.hands[1].suction(), 20_000);
    assert_eq!(bench.room.judge.marks(), 0);
    assert_eq!(bench.room.judge.comfort.left, 0);
}

/// Heaters, the table's top and the lotion come to what they are set to and no further, and what is
/// stuck on is cut off by its own switch, warmer than that and short of a burn in the time a
/// session takes.
#[test]
fn warm_things_come_to_what_they_are_set_to() {
    let mut bench = Bench::new();
    bench.wanted.table = 38_000;
    bench.wanted.lotion = 36_000;
    bench.wanted.hands[0].warmth = 41_000;
    bench.go(300_000);
    let table = &bench.room.table;
    assert!(table.warm().abs_diff(38_000) < 100, "{}", table.warm());
    assert!(table.lotion_warm().abs_diff(36_000) < 100);
    assert!(table.hands[0].face().abs_diff(41_000) < 100);
    bench.room.table.wrong.heaters = true;
    bench.lands(0, 220_000, -85_000);
    bench.go(1_800_000);
    let face = bench.room.table.hands[0].face();
    assert!((44_000..=46_100).contains(&face), "{face}");
    assert_eq!(bench.harms(), []);
}
