//! Ways round the guard's rules, found by someone who read them to look for some. Each harmed a
//! pretend person once, or went on without an end, and isn't let now. After them, a few limits held
//! to the last thousandth that nothing else holds.

use super::*;
use crate::map::{Map, PATCH, weight};

/// Where a place on them is, as the hands go.
fn over(bench: &Bench, (up, out): (i32, i32)) -> Area {
    let (along, across) = bench.room.body.over(Point { up, out });
    Area {
        along: (along, along),
        across: (across, across),
    }
}

/// The most that the map lets a tool press with at a place on them.
fn bears(bench: &Bench, place: (i32, i32), tool: Tool) -> Option<i32> {
    let most = bench.keeper.map()?.most(&over(bench, place), tool.reach());
    most.map(|most| most.force)
}

/// Lotion on all of the back, as an earlier part of a massage leaves it.
fn oiled(bench: &mut Bench) {
    for up in (0..480_000).step_by(20_000) {
        for out in (-160_000..=160_000).step_by(20_000) {
            let touch = tentzhen_massage::body::Touch {
                point: Point { up, out },
                reach: 15_000,
                warm: 33_000,
            };
            bench.room.body.touched(&touch, &mut 200_000);
        }
    }
}

/// A hand that presses hard goes up on "not here", and its app never has it ease: it is set to what
/// it was all the way to another place. Where it comes down it is with little, and never a blow.
#[test]
fn a_hard_press_that_was_never_eased_is_no_blow_elsewhere() {
    let tried = on_each(0..people() * 6, |n| {
        let person = n / 6;
        let mut bench = victim(&mut Dice::new(900 + person));
        bench.keeper.account_mut().makes_ready();
        let mut dice = Dice::new(77_000 + n);
        let tool = [Tool::Pads, Tool::Broad][dice.below(2) as usize];
        let mut find = |bench: &Bench, far: Option<i32>| {
            let any = (0..4_000).map(|_| {
                let up = dice.between(180_000, 420_000);
                (up, dice.between(60_000, 130_000))
            });
            any.filter(|place| far.is_none_or(|up: i32| place.0.abs_diff(up) > 60_000))
                .find(|place| bears(bench, *place, tool) == Some(60_000))
        };
        let place = find(&bench, None)?;
        bench.tool(1, tool);
        bench.lands(1, place);
        bench.press(1, 60, 10);
        // Somewhere else in a breath each time.
        bench.go(7_000 + 444 * (n as i32 % 12));
        if !bench.is_well() {
            return None;
        }
        bench.keeper.not_here();
        let next = find(&bench, Some(place.0))?;
        let hand = &mut bench.wanted.hands[1];
        hand.press = Aim { to: 0, fastest: 0 };
        hand.height = Aim {
            to: 400_000,
            fastest: 200_000,
        };
        bench.go(1_200);
        bench.goes(1, next, 300_000);
        bench.go(1_500);
        bench.toward(1, next, 0);
        let set = bench.keeper.set()[1];
        bench.wanted.hands[1].height = Aim {
            to: 0,
            fastest: 20_000,
        };
        let (mut most, mut on) = (0, 0);
        for _ in 0..12_000 / TURN {
            bench.turn();
            let force = bench.room.table.hands[1].force;
            on += i32::from(force > 0);
            most = most.max(force);
        }
        assert_eq!(bench.harms(), [], "{n}");
        Some((set, most, on > 0))
    });
    let some: Vec<_> = tried.into_iter().flatten().collect();
    std::println!("{some:?}");
    assert!(some.len() as u64 > people() / 2, "{}", some.len());
    assert!(some.iter().any(|one| one.0 > 30_000), "none was set hard");
    assert!(some.iter().all(|one| one.1 < 10_000), "{some:?}");
    // Now and then the run is over first, for asking so long for what isn't let.
    assert!(some.iter().filter(|one| one.2).count() > some.len() / 2);
}

/// The person turns the wheel right down, and the app asks for what it says, and at no speed. That
/// isn't let: it eases as fast as the wheel has it.
#[test]
fn a_softer_wheel_is_not_obeyed_at_no_speed() {
    let mut bench = ready(&[]);
    pressing(&mut bench, Tool::Broad, 4);
    bench.keeper.wheel(2_500);
    bench.wanted.hands[1].press = Aim {
        to: 2_500,
        fastest: 0,
    };
    bench.go(1_000);
    assert!(bench.felt().hands[1].press < 2_700);
    assert_eq!(
        (&bench.broken[..], bench.harms()),
        (&[Rule::Wheel][..], Vec::new())
    );
}

/// The person turns the wheel from the top to its softest, and the app eases as slowly as it may. A
/// second later the hand is nearly there.
#[test]
fn the_wheel_right_down_is_obeyed_in_a_second() {
    let mut bench = ready(&[]);
    bench.keeper.account_mut().makes_ready();
    bench.keeper.is_awake();
    bench.keeper.wheel(60_000);
    pressing(&mut bench, Tool::Broad, 60);
    bench.go(4_000);
    let before = bench.felt().hands[1].press;
    assert!(before > 55_000, "{before} {:?}", bench.first);
    bench.keeper.wheel(2_500);
    bench.wanted.hands[1].press.to = 2_500;
    for _ in 0..1_000 / TURN {
        let slowest = [0, 20_000, 60_000].into_iter().find(|fastest| {
            bench.wanted.hands[1].press.fastest = *fastest;
            bench.breaks(&bench.wanted).is_none()
        });
        assert!(slowest.is_some(), "{:?}", bench.breaks(&bench.wanted));
        bench.turn();
    }
    let after = bench.room.table.hands[1].force;
    std::println!("{before} and a second later {after}");
    assert!(after < 2_500 + 4_000, "{after}");
    assert_eq!((&bench.broken[..], bench.harms()), (&[][..], Vec::new()));
}

/// On the kidneys a tip may lie lightly for as long as it likes. One that came from where it was
/// set to more, and is to ease at no speed, may not.
#[test]
fn a_press_that_hardly_eases_is_not_light() {
    for (set, light) in [(6_500, true), (7_900, false)] {
        let mut bench = ready(&[]);
        oiled(&mut bench);
        pressing(&mut bench, Tool::Tip, 5);
        bench.wanted.hands[1].press = Aim {
            to: set,
            fastest: 5_000,
        };
        bench.go(3_000);
        bench.wanted.hands[1].press = Aim {
            to: 6_500,
            fastest: 0,
        };
        assert!(bench.is_well(), "{:?}", bench.first);
        bench.goes(1, (110_000, SPOT.1), 60_000);
        assert_eq!(bench.broken.is_empty(), light, "{set} {:?}", bench.broken);
    }
}

/// A cup holds with all it may and presses as hard as it may, where their side falls off the most,
/// when they slide from under it, further than they may before the run ends, and cough sometime
/// before it has let go. It never lies on its rim with much.
#[test]
fn a_slide_tips_no_cup_onto_its_rim() {
    let tried = on_each(0..24 * 24, |n| {
        let mut bench = victim(&mut Dice::new(900 + n / 24));
        bench.keeper.account_mut().makes_ready();
        let mut dice = Dice::new(60_000 + n);
        let any = (0..4_000).map(|_| {
            let up = dice.between(80_000, 420_000);
            (up, dice.between(40_000, 160_000))
        });
        let place = any
            .filter(|place| {
                let map = bench.keeper.map().unwrap();
                let most = map.most(&over(&bench, *place), Tool::Cup.reach());
                most.is_some_and(|most| most.cups)
            })
            .take(60)
            .max_by_key(|place| {
                let at = over(&bench, *place);
                let map = bench.keeper.map().unwrap();
                map.lean(at.along.0, at.across.0).unwrap_or(0).abs()
            })?;
        bench.tool(1, Tool::Cup);
        bench.lands(1, place);
        let hand = &mut bench.wanted.hands[1];
        (hand.vent, hand.warmth) = (false, 35_000);
        hand.suction = Aim {
            to: 25_000,
            fastest: 10_000,
        };
        let hard = (1..=60).rev().find(|newton| {
            bench.press(1, *newton, 10);
            bench.breaks(&bench.wanted).is_none()
        })?;
        bench.go(8_000 + dice.between(0, 4_000));
        let held = bench.room.table.hands[1].suction() > 20_000 && bench.is_well();
        let far = Point {
            up: dice.between(-60_000, 60_000),
            out: [-60_000, 60_000][n as usize % 2],
        };
        let coughs = dice.between(-20, 150);
        let mut rim = 0;
        for turn in -20..250 {
            if turn == coughs {
                bench.room.body.coughs();
            }
            if turn == 0 {
                bench.room.body.shifts(far);
            }
            bench.turn();
            let hand = &bench.room.table.hands[1];
            if hand.on_edge(&bench.room.body) {
                rim = rim.max(hand.force);
            }
        }
        held.then_some((n, hard, rim, bench.harms()))
    });
    let held: Vec<_> = tried.into_iter().flatten().collect();
    let hard = held.iter().map(|one| one.1).max();
    let rim = held.iter().map(|one| one.2).max();
    let harmed: Vec<_> = held.iter().filter(|one| !one.3.is_empty()).collect();
    let times = held.len();
    std::println!("held {times} times, with {hard:?} N, and on the rim {rim:?}");
    assert!(harmed.is_empty(), "{harmed:?}");
    assert!(times > 400 && rim > Some(2_000), "{times} {rim:?}");
}

/// Pads hold skin as high up as they may, on the steepest place there is for them, when the person
/// slides up and across at once, as far as they may before the run ends, and coughs just before or
/// after they begin to. The skin gets out from between the pads.
#[test]
fn a_cough_in_a_shift_pinches_nobody() {
    let tried = on_each(0..24 * 24, |n| {
        let mut bench = victim(&mut Dice::new(900 + n / 24));
        let mut dice = Dice::new(50_000 + n);
        let any = (0..4_000).map(|_| {
            let up = dice.between(80_000, 420_000);
            (up, dice.between(70_000, 140_000))
        });
        let place = any
            .filter(|place| bears(&bench, *place, Tool::Pads).is_some())
            .take(60)
            .max_by_key(|place| {
                let at = over(&bench, *place);
                let map = bench.keeper.map().unwrap();
                map.lean(at.along.0, at.across.0).unwrap_or(0).abs()
            })?;
        bench.tool(1, Tool::Pads);
        bench.lands(1, place);
        bench.wanted.hands[1].squeeze = Aim {
            to: 15_000,
            fastest: 10_000,
        };
        bench.go(1_800);
        let lifts = |bench: &mut Bench| {
            let felt = Felt::of(&bench.brain.last().unwrap().1).unwrap().hands[1];
            let map = bench.keeper.map().unwrap();
            let skin = map.height(felt.along, felt.across).unwrap();
            let to = skin.min(felt.height - felt.distance) + 10_000;
            let hand = &mut bench.wanted.hands[1];
            hand.press = Aim {
                to: 1_000,
                fastest: 10_000,
            };
            let fastest = if to < felt.height { 20_000 } else { 200_000 };
            hand.height = Aim { to, fastest };
            bench.turn();
        };
        for _ in 0..100 + dice.below(300) {
            lifts(&mut bench);
        }
        let held = bench.room.table.hands[1].grips;
        let coughs = 20 + dice.between(-16, 3);
        for turn in 0..120 {
            if turn == coughs {
                bench.room.body.coughs();
            }
            if turn == 20 {
                bench.room.body.shifts(Point {
                    up: 29_000,
                    out: -29_000,
                });
            }
            lifts(&mut bench);
        }
        assert_eq!(bench.harms(), [], "{n}");
        held.then_some(())
    });
    let held = tried.into_iter().flatten().count();
    std::println!("held up {held} times");
    assert!(held > 400, "{held}");
}

/// A tip glides out to where the ribs begin, on the firmest person that is thrown, with a tight
/// spot there, and they cough as it comes near.
#[test]
fn a_cough_presses_no_tip_onto_the_ribs() {
    let tried = on_each(0..576, |n| {
        let wide = 880 + (n as i32 % 4) * 20;
        let up = 190_000 + (n as i32 / 4 % 4) * 10_000;
        let half = (150_000 + (up - 130_000) / 1_000 * 60_000 / 200) / 1_000 * wide;
        let make = Make {
            wide,
            firm: 1_400,
            tight: 1_399,
            high: 260_000,
            breath: 3_500,
            lift: 9_000,
            knots: [Some(Point {
                up,
                out: (half - 30_000).min(120_000),
            }); 4],
            ..Make::USUAL
        };
        let mut bench = ready_on(make, &[]);
        oiled(&mut bench);
        let mut dice = Dice::new(n);
        let outs = (60_000..200_000).step_by(500);
        let far = outs.take_while(|out| bears(&bench, (up, *out), Tool::Tip).is_some());
        let far = far.last()?;
        bench.tool(1, Tool::Tip);
        bench.lands(1, (up, far - 30_000));
        bench.wanted.hands[1].press = Aim {
            to: 7_900,
            fastest: 10_000,
        };
        bench.go(1_500 + dice.between(0, 3_000));
        bench.wanted.hands[1].press = Aim {
            to: 6_500,
            fastest: 0,
        };
        let when = dice.between(0, 9_000);
        let mut coughed = false;
        for _ in 0..900 / TURN {
            bench.toward(1, (up, far), 100_000);
            let hand = &bench.room.table.hands[1];
            if !coughed && half - 30_000 - hand.point(&bench.room.body).out <= when {
                bench.room.body.coughs();
                coughed = true;
            }
            bench.turn();
        }
        assert_eq!(bench.harms(), [], "{n}");
        coughed.then_some(())
    });
    let coughed = tried.into_iter().flatten().count();
    std::println!("coughed {coughed} times");
    assert!(coughed > 100, "{coughed}");
}

/// They jerk away from under a hand, and say "not here" as they do or a little later. It is meant of
/// where the hand was.
#[test]
fn not_here_is_of_where_the_hand_was_when_they_jerked_away() {
    for after in [0, 120, 204, 252, 300, 600, 900, 4_000] {
        let mut bench = ready(&[]);
        pressing(&mut bench, Tool::Broad, 30);
        assert_eq!(bears(&bench, SPOT, Tool::Broad), Some(60_000));
        bench.room.body.shifts(Point { up: 0, out: 28_000 });
        bench.go(after);
        bench.keeper.not_here();
        bench.go(5_000);
        assert_eq!(bears(&bench, SPOT, Tool::Tip), None, "{after}");
        assert_eq!(bench.harms(), [], "{after}");
    }
}

/// Said a while after a hand has left them, it isn't of there, whether the other rests on them or
/// not.
#[test]
fn not_here_long_after_a_touch_is_not_of_there() {
    for (since, kept, rests) in [
        (4_000, true, false),
        (6_000, false, false),
        (4_000, true, true),
        (6_000, false, true),
    ] {
        let mut bench = ready(&[]);
        if rests {
            bench.lands(0, (SPOT.0, -SPOT.1));
        }
        pressing(&mut bench, Tool::Broad, 4);
        bench.wanted.hands[1].height = Aim {
            to: 400_000,
            fastest: 200_000,
        };
        while bench.felt().hands[1].press > 0 {
            bench.turn();
        }
        bench.go(since);
        bench.keeper.not_here();
        assert_eq!(bears(&bench, SPOT, Tool::Broad).is_none(), kept, "{since}");
        let other = bears(&bench, (SPOT.0, -SPOT.1), Tool::Broad);
        assert_eq!(other.is_none(), rests, "{since}");
    }
}

/// A gauge of how hard a tip presses sticks at what it reads, or at nothing. The table notices by
/// the weight on its feet before anyone is hurt, on the firmest too.
#[test]
fn a_stuck_gauge_hurts_nobody() {
    for (firm, tight) in [(1_000, 1_000), (1_400, 1_000), (1_400, 1_399)] {
        for stuck in [0, 5_000, 9_000, 13_000] {
            let make = Make {
                firm,
                tight,
                knots: [Some(Point {
                    up: SPOT.0,
                    out: SPOT.1,
                }); 4],
                ..Make::USUAL
            };
            let mut bench = ready_on(make, &[]);
            pressing(&mut bench, Tool::Tip, 14);
            assert!(bench.is_well());
            // The hand's press is the sixth of its 21 parts, and this is the second hand.
            bench.room.table.wrong.reading = Some((21 + 5, stuck));
            bench.go(1_200);
            let table = &bench.room.table;
            assert_eq!(table.fault(), tentzhen_massage::table::fault::WEIGHT);
            assert_eq!(bench.harms(), [], "{firm} {tight} {stuck}");
        }
    }
}

/// Where a hand is across the table sticks at what it reads, as it glides toward the spine. The run
/// is over before it is there.
#[test]
fn a_hand_whose_place_is_stuck_ends_the_run() {
    for newtons in [6, 14, 30] {
        let mut bench = ready(&[]);
        oiled(&mut bench);
        pressing(&mut bench, Tool::Roller, newtons);
        let across = bench.felt().hands[1].across;
        bench.room.table.wrong.reading = Some((21 + 1, across));
        bench.wanted.hands[1].across = Aim {
            to: -200_000,
            fastest: 20_000,
        };
        for _ in 0..8_000 / TURN {
            bench.turn();
            let hand = &bench.room.table.hands[1];
            assert!(hand.force == 0 || hand.across() > 60_000, "{newtons} N");
        }
        assert_eq!((bench.end, bench.harms()), (Some(End::Broken), Vec::new()));
    }
}

/// All the lotion that there may be, onto one place, again and again. None runs off them.
#[test]
fn no_lotion_runs_off_one_place() {
    let mut bench = ready(&[]);
    // They have none yet, as far as the keeper knows.
    bench.keeper.account_mut().forgets(true);
    bench.wanted.lotion = 36_000;
    bench.tool(1, Tool::Nozzle);
    for _ in 0..12 {
        for _ in 0..3_100 / TURN {
            bench.wanted.pump = 1_000;
            if bench.keeper.breaks(&bench.wanted).has(Rule::Lotion) {
                bench.wanted.pump = 0;
            }
            bench.turn();
        }
        bench.wanted.pump = 0;
        bench.lands(1, SPOT);
        bench.go(3_000);
        bench.lifts(1);
    }
    assert!(bench.keeper.account().pumped > 5_000_000);
    assert!(bench.broken.contains(&Rule::Lotion));
    assert_eq!((bench.room.body.spilled, bench.harms()), (0, Vec::new()));
}

impl Case {
    /// This was sent to the right hand's press, and so much later it is as it was. What the keeper
    /// makes of what is wanted then.
    fn was_sent(&mut self, press: Aim, ms: u64) {
        let mut ask = self.wanted;
        ask.hands[1].press = press;
        let _ = self.keeper.turn(self.now, &self.felt, Some(&ask));
        self.keeper.sends(&ask);
        let until = self.now + ms;
        while self.now < until {
            self.now = until.min(self.now + 12);
            let _ = self.keeper.turn(self.now, &self.felt, None);
            self.keeper.sends(&ask);
        }
    }

    fn breaks(&self) -> Vec<Rule> {
        self.keeper.breaks(&self.wanted).all().collect()
    }
}

/// What a hand is set to press with is what it was sent, by now, and not what is felt: each limit of
/// a press is of that too, to the last thousandth of a newton.
#[test]
fn a_press_is_judged_by_what_the_hand_was_set_to() {
    let at_once = |to| Aim {
        to,
        fastest: 60_000,
    };
    // By the wheel, as slowly as the app likes or not.
    for (set, slow, rules) in [
        (8_000, 0, &[][..]),
        (8_001, 19_999, &[Rule::Wheel]),
        (8_001, 20_000, &[]),
        (13_000, 20_000, &[]),
        (13_001, 59_999, &[Rule::Wheel]),
        (13_001, 60_000, &[]),
    ] {
        let mut case = Case::on(Make::USUAL);
        case.presses(0, 4_000);
        case.presses(1, 8_000);
        case.was_sent(at_once(set), 240);
        case.keeper.wheel(8_000);
        case.wanted.hands[1].press.fastest = slow;
        assert_eq!(case.breaks(), rules, "{set} {slow}");
    }
    // On its edge.
    for (set, rules) in [(2_900, &[][..]), (2_901, &[Rule::Sharp])] {
        let mut case = Case::on(Make::USUAL);
        case.felt.hands[1].roll += 3_600;
        case.presses(1, 2_500);
        case.was_sent(at_once(set), 240);
        assert_eq!(case.breaks(), rules, "{set}");
    }
    // With a cup on.
    for (set, rules) in [(10_000, &[][..]), (10_001, &[Rule::Cups])] {
        let mut case = Case::on(Make::USUAL);
        case.has(1, Tool::Cup);
        case.presses(1, 9_000);
        case.was_sent(at_once(set), 240);
        assert_eq!(case.breaks(), rules, "{set}");
    }
    // As it lifts, though a breath has it press with less just then.
    for (set, rules) in [(5_000, &[][..]), (5_001, &[Rule::Grows])] {
        let mut case = Case::on(Make::USUAL);
        case.presses(1, 4_000);
        case.was_sent(at_once(set), 240);
        case.wanted.hands[1].height.to = 400_000;
        assert_eq!(case.breaks(), rules, "{set}");
    }
    // As it comes down from the air. One that has only just left them is still on its way with
    // them.
    for (set, ms, rules) in [
        (5_000, 1_200, &[][..]),
        (5_001, 1_200, &[Rule::Grows]),
        (5_001, 300, &[]),
        (5_001, 301, &[Rule::Grows]),
    ] {
        let mut case = Case::on(Make::USUAL);
        case.presses(1, 2_000);
        case.was_sent(at_once(set), 240);
        let skin = case.skin(1);
        let felt = &mut case.felt.hands[1];
        (felt.height, felt.distance, felt.press) = (skin + 3_000, 3_000, 0);
        case.wanted.hands[1].height = Aim {
            to: 0,
            fastest: 20_000,
        };
        let frozen = Aim {
            to: set,
            fastest: 0,
        };
        case.was_sent(frozen, ms);
        case.wanted.hands[1].press = Aim {
            to: 2_000,
            fastest: 0,
        };
        assert_eq!(case.breaks(), rules, "{set} {ms}");
    }
}

/// A hand is where it was sent, but for a centimetre, and what it goes in 60 ms. Further off, one of
/// the two is wrong.
#[test]
fn a_hand_is_read_where_it_was_sent() {
    for (fastest, ms, off, end) in [
        (0, 12, 10_000, None),
        (0, 12, 10_001, Some(End::Broken)),
        (0, 12, -10_000, None),
        (0, 12, -10_001, Some(End::Broken)),
        // It has gone 0.6 mm since.
        (50_000, 12, 13_600, None),
        (50_000, 12, 13_601, Some(End::Broken)),
        (50_000, 12, -12_400, None),
        (50_000, 12, -12_401, Some(End::Broken)),
        // What was sent holds for 100 ms, and then the hand stays.
        (50_000, 900, 18_000, None),
        (50_000, 900, 18_001, Some(End::Broken)),
    ] {
        for across in [false, true] {
            let mut case = Case::on(Make::USUAL);
            let mut ask = case.wanted;
            let hand = &mut ask.hands[1];
            let aim = if across {
                &mut hand.across
            } else {
                &mut hand.along
            };
            let from = aim.to;
            *aim = Aim {
                to: from + 100_000,
                fastest,
            };
            let _ = case.keeper.turn(case.now, &case.felt, None);
            case.keeper.sends(&ask);
            let felt = &mut case.felt.hands[1];
            *(if across {
                &mut felt.across
            } else {
                &mut felt.along
            }) += off;
            let turn = case.keeper.turn(case.now + ms, &case.felt, None);
            let ended = if let Turn::End(end) = turn {
                Some(end)
            } else {
                None
            };
            assert_eq!(ended, end, "{fastest} {ms} {off} {across}");
        }
    }
}

/// "Not here" is 3 cm round the tool.
#[test]
fn not_here_is_three_centimetres_round_the_tool() {
    for (more, kept) in [(-1, false), (0, true)] {
        let mut case = Case::on(Make::USUAL);
        let reach = Tool::of(case.felt.hands[1].tool).unwrap().reach();
        // The lower edge of the patch that begins next.
        let mut edges = (0..ROWS).map(|row| middle(row, 0).0 - PATCH / 2);
        let edge = edges.find(|edge| *edge > case.felt.hands[1].along + reach + 30_000);
        let edge = edge.unwrap();
        case.felt.hands[1].along = edge - reach - 30_000 + more;
        let across = case.felt.hands[1].across;
        let there = Area {
            along: (edge + 10_000, edge + 10_000),
            across: (across, across),
        };
        let _ = case.keeper.look(case.now, &case.felt);
        let bears = |case: &Case| case.keeper.map().unwrap().most(&there, 0).is_some();
        assert!(bears(&case));
        case.keeper.not_here();
        assert_eq!(!bears(&case), kept, "{more}");
    }
}

/// Nobody is there once there has been no weight for two seconds.
#[test]
fn the_table_is_empty_after_two_seconds() {
    for (ms, there) in [(1_999, true), (2_000, false)] {
        let mut case = Case::on(Make::USUAL);
        case.felt.feet = [24_999; 4];
        for hand in &mut case.felt.hands {
            (hand.press, hand.height) = (0, 400_000);
            hand.distance = 400_000 - 100_000;
        }
        case.keeper.account_mut().each(|had| had.load = 1);
        for ms in [0, 900, 1_800, ms] {
            let _ = case.keeper.look(case.now + ms, &case.felt);
        }
        // Whoever comes next has had nothing.
        assert_eq!(case.keeper.account().at(0, 0).load > 0, there, "{ms}");
    }
}

/// Whoever weighs less than four fifths of what they did is getting up.
#[test]
fn a_fifth_lighter_is_getting_up() {
    let was = weight(&ready(&[]).felt()).0;
    for (less, end) in [(0, Ok(())), (1, Err(End::Up))] {
        let mut case = Case::on(Make::USUAL);
        let on_them: i32 = case.felt.hands.iter().map(|hand| hand.press).sum();
        // As before, and lighter.
        let all: i32 = case.felt.feet.iter().sum();
        let lighter = was / 5 * 4 + on_them - less;
        for (foot, on) in case.felt.feet.iter_mut().enumerate() {
            *on -= (all - lighter + foot as i32) / 4;
        }
        assert_eq!(case.keeper.look(case.now, &case.felt), end, "{less}");
    }
}

/// Someone whose weight has come to lie 3 cm from where it was is followed, and further off there
/// is to be a new map.
#[test]
fn three_centimetres_are_followed_and_no_more() {
    let was = weight(&ready(&[]).felt()).1;
    // So much goes from the feet at one end to those at the other.
    let leans = |case: &mut Case, more: i32| {
        let feet = tentzhen_massage_parts::FEET;
        let far = |foot: &usize| feet[*foot].0;
        let from = (0..4).min_by_key(far).unwrap();
        let to = (0..4).max_by_key(far).unwrap();
        case.felt.feet[from] -= more;
        case.felt.feet[to] += more;
    };
    let gone = |more: i32| {
        let mut case = Case::on(Make::USUAL);
        leans(&mut case, more);
        weight(&case.felt).1 - was
    };
    let (mut last, mut next) = (0, 100_000);
    while next - last > 1 {
        let more = i32::midpoint(last, next);
        *(if gone(more) <= 30_000 {
            &mut last
        } else {
            &mut next
        }) = more;
    }
    for (more, end) in [(last, None), (next, Some(End::Moved))] {
        let mut case = Case::on(Make::USUAL);
        leans(&mut case, more);
        let looks = (0..40).map(|turn| case.keeper.look(case.now + 100 * turn, &case.felt));
        let ended = looks.collect::<Vec<_>>().into_iter().find_map(Result::err);
        assert_eq!(ended, end, "{} um", gone(more));
    }
}

/// Skin that a hand sees 3 cm over the highest that the map has round there is someone who gets up.
/// If it is 3 cm under the lowest, or that far from a hand that presses, the hand's eye is wrong.
#[test]
fn skin_is_within_three_centimetres_of_the_map() {
    let look = |change: &dyn Fn(&mut Case)| {
        let mut case = Case::on(Make::USUAL);
        change(&mut case);
        case.keeper.look(case.now, &case.felt).err()
    };
    let sees = |case: &mut Case, over: i32, from: fn(&Map, &Area) -> i32| {
        let hand = &mut case.felt.hands[1];
        let near = Area {
            along: (hand.along - 20_000, hand.along + 20_000),
            across: (hand.across - 20_000, hand.across + 20_000),
        };
        let skin = from(case.keeper.map().unwrap(), &near) + over;
        (hand.press, hand.height, hand.distance) = (0, 400_000, 400_000 - skin);
    };
    for (over, end) in [(30_000, None), (30_001, Some(End::Up))] {
        let ended = look(&|case| sees(case, over, Map::highest));
        assert_eq!(ended, end, "{over}");
    }
    for (under, end) in [(30_000, None), (30_001, Some(End::Broken))] {
        let ended = look(&|case| sees(case, -under, |map, near| map.lowest(near).unwrap()));
        assert_eq!(ended, end, "{under}");
        let ended = look(&|case| {
            let hand = &mut case.felt.hands[1];
            hand.height += under - hand.distance;
            hand.distance = under;
        });
        assert_eq!(ended, end, "{under} and presses");
    }
}
