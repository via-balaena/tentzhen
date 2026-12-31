//! Kneading.

use super::*;
use crate::both::{self, SIDES};
use crate::hand::Goal;
use crate::kneading::Kneading;
use crate::strokes::Lane;
use tentzhen_massage_parts::HANDS;
use tentzhen_touch::keeper::Rule;

/// One squeeze, from when the pads close until they are open.
#[derive(Clone, Copy, Debug, Default)]
struct Squeeze {
    hand: usize,
    /// Where it began, along and across, and how far the hand went during it.
    at: (i32, i32),
    went: u32,
    /// The hardest it was, how far it lifted, and how far it turned, one way or the other.
    hard: i32,
    lift: i32,
    turn: i32,
}

/// The squeezes there have been, and the one that each hand is at.
#[derive(Default)]
struct Squeezes {
    all: Vec<Squeeze>,
    now: [Option<Squeeze>; HANDS],
}

impl Squeezes {
    fn look(&mut self, all: &Together) {
        for (hand, felt) in all.felt.unwrap().hands.iter().enumerate() {
            if felt.squeeze < 300 {
                self.all.extend(self.now[hand].take());
                continue;
            }
            let at = (felt.along, felt.across);
            let now = self.now[hand].get_or_insert(Squeeze {
                hand,
                at,
                ..Squeeze::default()
            });
            let went = at.0.abs_diff(now.at.0).max(at.1.abs_diff(now.at.1));
            now.went = now.went.max(went);
            now.hard = now.hard.max(felt.squeeze);
            now.lift = now.lift.max(felt.distance);
            if felt.twist.abs() > now.turn.abs() {
                now.turn = felt.twist;
            }
        }
    }
}

impl Together {
    fn until_kneading(&mut self) {
        self.until("slow and light", 6_000);
        while self.app() != "kneading" {
            self.masseur.hears(Word::Next);
            self.goes(300);
        }
        while self.part() == "both hands rest" {
            self.turn();
        }
    }

    /// On until this hand has lifted them a little.
    fn until_lifted(&mut self, hand: usize) {
        self.until_lifted_with(hand, 5_000);
    }

    /// The same, with this squeeze or more.
    fn until_lifted_with(&mut self, hand: usize, squeeze: i32) {
        while self.felt.unwrap().hands[hand].distance < 4_500
            || self.felt.unwrap().hands[hand].squeeze < squeeze
        {
            self.is_awake();
            self.turn();
            assert_eq!(self.app(), "kneading");
        }
    }

    /// Whether each hand has contact, by what is so: pads that hold skin have.
    fn holds_on(&self) -> [bool; HANDS] {
        [0, 1].map(|hand| self.room.table.hands[hand].touches())
    }

    /// The squeezes in so many milliseconds, awake.
    fn squeezes(&mut self, ms: u32) -> Vec<Squeeze> {
        let mut squeezes = Squeezes::default();
        for _ in 0..ms / TURN {
            self.is_awake();
            self.turn();
            squeezes.look(self);
        }
        squeezes.all
    }
}

/// One hand kneads its side place by place, and then the other the same places on its own. At each
/// the pads close, lift the skin a little, turn, one way and then the other way, and let go before
/// they go on. The other hand rests on them all the while, nothing asked is refused, and nothing
/// jerks.
#[test]
fn it_kneads_one_side_and_then_the_other() {
    let all = on_each(&people(), |number| {
        let mut all = person(number);
        all.until_kneading();
        let (from, before) = (all.room.now, all.room.judge.comfort);
        let were = all.along();
        let mut squeezes = Squeezes::default();
        while all.app() == "kneading" {
            all.is_awake();
            all.turn();
            squeezes.look(&all);
            assert!(all.holds_on() != [false, false], "{number}");
            if let Some(hand) = squeezes.now.iter().position(Option::is_some) {
                assert_eq!(all.holds_on(), [true, true], "{number}");
                let side = ["one side", "other side"][hand];
                assert!(all.part().ends_with(side), "{number}");
                let press = all.presses()[1 - hand];
                assert!((2_000..6_500).contains(&press), "{number} {press}");
            }
        }
        let took = all.room.now - from;
        let who = format!("person {number}: {took} ms, {:?}", squeezes.all);
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]), "{who}");
        let after = all.room.judge.comfort;
        let rough = |c: tentzhen_massage::judge::Comfort| {
            [c.cold, c.left, c.jerks, c.abrupt, c.trembles, c.hurried]
        };
        assert_eq!(rough(after), rough(before), "{who}");

        for squeeze in &squeezes.all {
            // A quarter of what the wheel is at when nobody has turned it.
            assert_eq!(squeeze.hard, 35_000 / 4, "{who}");
            assert!((2_000..6_000).contains(&squeeze.lift), "{who}");
            assert_eq!(squeeze.turn.abs(), 15_000, "{who}");
            assert!(squeeze.went < 1_000, "{who}");
        }
        // From the end of the first line that is nearer to where the hands were.
        let line = squeezes.all.iter().take_while(|squeeze| {
            squeeze.hand == 0 && squeeze.at.1.abs_diff(squeezes.all[0].at.1) < 5_000
        });
        let far = line.map(|squeeze| squeeze.at.0);
        let ends = [far.clone().min().unwrap(), far.clone().max().unwrap()];
        let first = squeezes.all[0].at.0.abs_diff(were);
        assert!(
            ends.iter().all(|end| first <= end.abs_diff(were) + 1_000),
            "{who} {were}"
        );
        let half = squeezes.all.len() / 2;
        let (one, other) = squeezes.all.split_at(half);
        assert!(one.iter().all(|squeeze| squeeze.hand == 0), "{who}");
        assert!(other.iter().all(|squeeze| squeeze.hand == 1), "{who}");
        // The same places on both sides, whichever end each began at.
        let middle = all.lines().middle;
        let places = |some: &[Squeeze]| {
            let place = |at: (i32, i32)| (at.0 / 5_000, (at.1 - middle).abs() / 5_000);
            some.iter().map(|squeeze| place(squeeze.at)).collect()
        };
        let [one_s, other_s]: [BTreeSet<_>; 2] = [places(one), places(other)];
        assert!(one_s.len() >= half / 2, "{who}");
        assert!(one_s.len().abs_diff(other_s.len()) <= 2, "{who}");
        for pair in one
            .windows(2)
            .filter(|pair| pair[0].at.1.abs_diff(pair[1].at.1) < 5_000)
        {
            // On by no more than half a pad's width, and never at one place twice.
            let on = pair[0].at.0.abs_diff(pair[1].at.0);
            assert!((2_000..42_000).contains(&on), "{who}");
        }
        let turns = |to: i32| one.iter().filter(|squeeze| squeeze.turn == to).count();
        assert!(turns(15_000).abs_diff(turns(-15_000)) <= 4, "{who}");
        let lines: BTreeSet<_> = one_s.iter().map(|place| place.1 / 4).collect();
        let least = squeezes.all.iter().map(|squeeze| squeeze.lift).min();
        (took, half, lines.len(), least.unwrap())
    });
    let took = all.iter().map(|(took, ..)| took);
    let least = all.iter().map(|(.., least)| least).min();
    let two = all.iter().filter(|(.., lines, _)| *lines > 1).count();
    println!(
        "{two} of {} have two lines, {:?} to {:?} ms, lifted {least:?} at the least: {all:?}",
        all.len(),
        took.clone().min(),
        took.max()
    );
}

/// The pads squeeze a quarter as hard as the wheel lets anything press, and no harder than 12 N
/// however far it is turned up. Turned right down they hardly close, and then they don't lift.
#[test]
fn the_wheel_says_how_hard_it_kneads() {
    for (wheel, hard, lifts) in [
        (80_000, 12_000, true),
        (40_000, 10_000, true),
        (20_000, 5_000, true),
        (8_000, 2_000, false),
    ] {
        let mut all = person(0);
        all.session.keeper.wheel(wheel);
        all.until_kneading();
        let some = all.squeezes(40_000);
        assert!(some.len() > 2, "{wheel}");
        for squeeze in &some {
            assert_eq!(squeeze.hard, hard, "{wheel}");
            assert_eq!(squeeze.lift > 4_000, lifts, "{wheel} {squeeze:?}");
            assert!(lifts || squeeze.lift == 0, "{wheel} {squeeze:?}");
        }
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]), "{wheel}");
    }
}

/// Turned down while the pads hold skin up, they loosen at once and bring it down before they lose
/// it.
#[test]
fn the_wheel_is_felt_at_once_in_a_squeeze() {
    let mut all = person(0);
    all.session.keeper.wheel(45_000);
    all.until_kneading();
    all.until_lifted(0);
    assert!(all.felt.unwrap().hands[0].squeeze > 11_000);
    all.session.keeper.wheel(4_000);
    for ms in (0..3_000).step_by(TURN as usize) {
        all.turn();
        assert_eq!(all.holds_on(), [true, true], "{ms}");
        let squeeze = all.felt.unwrap().hands[0].squeeze;
        assert!(ms < 800 || squeeze <= 1_000, "{ms} {squeeze}");
    }
    assert_eq!(all.harms(), []);
}

/// Turned up while they hold skin up, the pads close no further until they are down again: that
/// would be refused. And the screen shows the hand as on them all the while.
#[test]
fn lifted_pads_close_no_further() {
    let mut all = person(0);
    all.session.keeper.wheel(20_000);
    all.until_kneading();
    all.until_lifted_with(0, 4_500);
    let squeeze = all.felt.unwrap().hands[0].squeeze;
    assert_eq!(squeeze, 5_000);
    all.session.keeper.wheel(45_000);
    while all.presses()[0] == 0 {
        let (seen, rows) = pictures(&all);
        assert!(seen[rows[0]].contains(&b'A'));
        all.turn();
        let felt = all.felt.unwrap().hands[0];
        assert!(felt.squeeze <= squeeze, "{felt:?}");
    }
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
}

/// At the top of a breath it waits for it to go out, and not for ever: held as high as that all
/// the time, it lifts after three seconds, by less.
#[test]
fn a_breath_is_waited_for_and_not_for_ever() {
    let mut all = person(0);
    all.until_kneading();
    while all.felt.unwrap().hands[0].squeeze < 5_000 {
        all.turn();
    }
    let mut felt = all.felt.unwrap();
    let hand = &mut felt.hands[0];
    let map = all.session.keeper.map().unwrap();
    hand.height = map.height(hand.along, hand.across).unwrap() + 6_000;
    let mut kneading = Kneading::new();
    // The same place again after it.
    kneading.more();
    let mut turns = |ms: u32, squeeze: i32| {
        let mut turned = 0;
        for _ in 0..ms / TURN {
            felt.hands[0].squeeze = squeeze;
            let sees = Sees {
                felt: &felt,
                ..all.sees()
            };
            let wanted = kneading.turn(&sees).unwrap();
            turned += u32::from(wanted[0].twist.to != 0);
        }
        turned
    };
    for _ in 0..2 {
        turns(2_000, 0);
        assert_eq!(turns(2_800, 5_000), 0, "it waits");
        assert!(turns(600, 5_000) > 0, "and goes on");
        turns(2_700, 0);
    }
}

/// A line's places are no more than so far apart, from the one end to the other, and one past the
/// end is the end, as when the line has become shorter.
#[test]
fn a_line_has_its_places_between_its_ends() {
    let line = Lane {
        along: (200_000, 300_000),
        out: 70_000,
    };
    assert_eq!(line.places(40_000), 4);
    let at = |up| [0, 1, 3, 4, 9].map(|place| line.place(40_000, place, up));
    assert_eq!(at(true), [200_000, 233_333, 299_999, 299_999, 299_999]);
    assert_eq!(at(false), [300_000, 266_667, 200_001, 200_001, 200_001]);
}

/// Where one hand is up and the other has to lift too, that one does: they don't wait for each
/// other for ever.
#[test]
fn two_hands_do_not_wait_for_each_other() {
    let all = person(0);
    let mut felt = all.felt.unwrap();
    let lane = all.lanes().broad.unwrap();
    let middle = all.lines().middle;
    let goals = [0, 1].map(|hand| Goal {
        tool: Tool::Pads,
        along: lane.along.0,
        across: middle + SIDES[hand] * lane.out,
        press: 4_000,
        speed: 40_000,
        slow: 0,
    });
    for (hand, felt) in felt.hands.iter_mut().enumerate() {
        (felt.along, felt.across) = (goals[hand].along, goals[hand].across);
    }
    // The left one is on them with another tool, and the right one is in the air.
    let hand = &mut felt.hands[0];
    (hand.press, hand.tool, hand.height) = (1_000, Tool::Broad.number(), 220_000);
    (felt.hands[1].press, felt.hands[1].height) = (0, 400_000);
    let sees = Sees {
        felt: &felt,
        ..all.sees()
    };
    let wanted = both::come(&sees, &goals);
    assert!(wanted[0].height.to > 220_000, "{wanted:?}");
}

/// A hand that is at its goal while the other is still in the air rests until that one is on them
/// too, and only then presses as hard as it is to.
#[test]
fn a_hand_that_is_alone_on_them_rests() {
    let all = person(0);
    let mut felt = all.felt.unwrap();
    let lane = all.lanes().moderate.unwrap();
    let middle = all.lines().middle;
    let goals = [0, 1].map(|hand| Goal {
        tool: Tool::Roller,
        along: lane.along.0,
        across: middle + SIDES[hand] * lane.out,
        press: 20_000,
        speed: 40_000,
        slow: 0,
    });
    for (hand, felt) in felt.hands.iter_mut().enumerate() {
        (felt.along, felt.across) = (goals[hand].along, goals[hand].across);
        (felt.tool, felt.press, felt.height) = (Tool::Roller.number(), 4_000, 220_000);
    }
    for (other, presses) in [(0, 4_000), (4_000, 20_000)] {
        felt.hands[1].press = other;
        let sees = Sees {
            felt: &felt,
            ..all.sees()
        };
        assert_eq!(both::come(&sees, &goals)[0].press.to, presses);
    }
}

/// Where one hand is up and the other is in its way on the skin, that one goes out of it without
/// leaving them, with the tool it has, and the first waits. With room for both, neither waits, nor
/// for one that is where it is to be.
#[test]
fn a_hand_in_the_way_goes_out_of_it_on_them() {
    let all = person(0);
    let mut felt = all.felt.unwrap();
    let middle = all.lines().middle;
    let out = all.lanes().light.unwrap().out;
    let along = all.lines().hips + 280_000;
    let goals = |out: i32| {
        [0, 1].map(|hand| Goal {
            tool: Tool::Roller,
            along,
            across: middle + SIDES[hand] * out,
            press: 4_000,
            speed: 40_000,
            slow: 0,
        })
    };
    let mut comes = |from: [i32; 2], out: i32| {
        for (hand, felt) in felt.hands.iter_mut().enumerate() {
            (felt.along, felt.across) = (along, middle + SIDES[hand] * from[hand]);
            (felt.tool, felt.press, felt.height) = (Tool::Tip.number(), 0, 400_000);
        }
        (felt.hands[1].press, felt.hands[1].height) = (2_000, 220_000);
        let sees = Sees {
            felt: &felt,
            ..all.sees()
        };
        both::come(&sees, &goals(out))
    };
    let [up, on] = comes([out + 60_000, 120_000 - out], out);
    assert_eq!((up.across.fastest, up.along.fastest), (0, 0), "{up:?}");
    assert_eq!((on.height.to, on.across.to), (0, middle + out), "{on:?}");
    assert_eq!((on.tool, on.press.to), (Tool::Tip, 4_000));
    let [up, on] = comes([out + 60_000, 122_000 - out], out);
    assert!(up.across.fastest > 0 && on.height.to == 0, "{up:?} {on:?}");
    assert_eq!(on.across.fastest, 0, "{on:?}");
    let [up, _] = comes([110_000, 50_000], 50_000);
    assert!(up.across.fastest > 0, "{up:?}");
}

/// "Not here" said at each place of the second line until that is gone: the kneading goes on with
/// what there is, and the other side gets its own.
#[test]
fn a_line_that_is_gone_is_left_for_the_next() {
    let mut all = person(18);
    all.until_kneading();
    let mut squeezes = Squeezes::default();
    let (mut first, mut said) = (None, 0);
    while all.app() == "kneading" {
        all.is_awake();
        all.turn();
        squeezes.look(&all);
        let Some(now) = squeezes.now[0] else { continue };
        let first = *first.get_or_insert(now.at.1);
        // On the second line, once in each squeeze there.
        if now.at.1.abs_diff(first) > 20_000 && now.hard > 5_000 {
            all.session.keeper.not_here();
            said += 1;
            while all.app() == "kneading" && all.felt.unwrap().hands[0].squeeze > 0 {
                all.turn();
            }
            squeezes.now = [None; HANDS];
        }
    }
    let other = squeezes.all.iter().filter(|squeeze| squeeze.hand == 1);
    assert!(said > 0 && other.count() > 6, "{said} {:?}", squeezes.all);
    assert_eq!(all.harms(), []);
}

/// Someone who has given no sign for five minutes is squeezed half as hard.
#[test]
fn someone_asleep_is_kneaded_gently() {
    let mut all = person(7);
    all.until_kneading();
    let mut squeezes = Squeezes::default();
    while all.app() == "kneading" {
        all.turn();
        squeezes.look(&all);
    }
    let hard: Vec<_> = squeezes.all.iter().map(|squeeze| squeeze.hard).collect();
    let awake = hard.iter().take_while(|hard| **hard == 35_000 / 4).count();
    let asleep = hard
        .iter()
        .rev()
        .take_while(|hard| **hard == 35_000 / 8)
        .count();
    // At most the one that they dozed off in is neither.
    assert!(awake > 10 && asleep > 4, "{hard:?}");
    assert!(awake + asleep + 1 >= hard.len(), "{hard:?}");
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
}

/// "Rest" while the pads hold skin up: they bring it down as they open, and both hands lie still
/// and light until "go on". Then it kneads the same place.
#[test]
fn a_rest_lets_go_of_them_softly() {
    let mut all = person(0);
    all.until_kneading();
    all.until_lifted(0);
    let at = all.along();
    all.session.keeper.rests(true);
    for ms in (0..20_000).step_by(TURN as usize) {
        all.turn();
        assert_eq!(all.holds_on(), [true, true], "{ms}");
        assert!(
            ms < 1_000 || all.felt.unwrap().hands[0].squeeze == 0,
            "{ms}"
        );
        let light = |press: &i32| (2_000..6_500).contains(press);
        assert!(ms < 1_000 || all.presses().iter().all(light), "{ms}");
    }
    assert_eq!(all.along(), at);
    all.session.keeper.rests(false);
    let some = all.squeezes(8_000);
    assert!(some[0].at.0.abs_diff(at) < 1_000, "{some:?} {at:?}");
    // The whole of it, from its beginning.
    assert_eq!((some[0].hand, some[0].turn.abs()), (0, 15_000));
    assert!(some[0].lift > 4_500, "{some:?}");
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
}

/// "More here" is two squeezes more at the place, and "next" lets go of them softly first.
#[test]
fn more_and_next_are_heard_by_kneading() {
    let here = |more: bool| {
        let mut all = person(0);
        all.until_kneading();
        all.until_lifted(0);
        if more {
            all.masseur.hears(Word::More);
        }
        let at = all.along();
        let some = all.squeezes(30_000);
        some.iter()
            .take_while(|squeeze| squeeze.at.0.abs_diff(at) < 1_000)
            .count()
    };
    assert_eq!([here(false), here(true)], [1, 3]);

    let mut all = person(0);
    all.until_kneading();
    all.until_lifted(0);
    all.masseur.hears(Word::Next);
    let from = all.room.now;
    while all.app() == "kneading" {
        all.turn();
        assert_eq!(all.holds_on(), [true, true]);
    }
    let took = all.room.now - from;
    assert!((1_000..3_000).contains(&took), "{took}");
    let felt = all.felt.unwrap().hands[0];
    assert!(felt.squeeze < 500 && felt.press > 1_500, "{felt:?}");
    // On the way to a place there is nothing to let go of.
    let mut all = person(0);
    all.until_kneading();
    all.masseur.hears(Word::Next);
    all.goes(100);
    assert_eq!(all.app(), "knots");
}

/// After "not here" said in a squeeze the pads let go, neither hand touches the place again, and it
/// goes on elsewhere.
#[test]
fn kneading_keeps_off_what_is_not_here() {
    let mut all = person(0);
    all.until_kneading();
    all.until_lifted(0);
    let there = all
        .felt
        .unwrap()
        .hands
        .map(|hand| (hand.along, hand.across));
    all.session.keeper.not_here();
    all.goes(1_000);
    let mut squeezes = Squeezes::default();
    while all.app() == "kneading" {
        all.is_awake();
        all.turn();
        squeezes.look(&all);
        let touching = all.felt.unwrap().hands;
        for hand in touching.iter().filter(|hand| hand.press > 300) {
            let reach = Tool::of(hand.tool).unwrap().reach().unsigned_abs();
            let far = |(a, b)| hand.along.abs_diff(a).max(hand.across.abs_diff(b));
            assert!(there.iter().all(|there| far(*there) > reach), "{hand:?}");
        }
    }
    for side in [0, 1] {
        let count = squeezes.all.iter().filter(|s| s.hand == side).count();
        assert!(count > 6, "{side} {count}");
    }
    let refused: u32 = all.broken.iter().map(|(_, turns)| turns).sum();
    assert!(refused < 50 && all.harms().is_empty(), "{:?}", all.broken);
}

/// A small shift in a squeeze: both hands let go and leave them, come down together again where
/// they were on them, and it goes on.
#[test]
fn after_a_small_shift_the_kneading_goes_on() {
    let mut all = person(0);
    all.until_kneading();
    all.until_lifted(0);
    let up = all.sees().along(0);
    all.room.body.shifts(Point {
        up: 20_000,
        out: 15_000,
    });
    while all.holds_on() != [false, false] {
        all.turn();
        assert!(all.runs(), "{:?}", all.end);
    }
    let mut one = 0;
    while all.holds_on() != [true, true] {
        all.turn();
        one += if all.holds_on() == [false, false] {
            0
        } else {
            TURN
        };
        assert!(all.runs(), "{:?}", all.end);
    }
    assert!(one < 400, "{one}");
    let some = all.squeezes(10_000);
    // At the next place, as they are now.
    let moved = all.session.keeper.map().unwrap().moved().0;
    let on = (some[0].at.0 - moved).abs_diff(up);
    assert!((20_000..42_000).contains(&on), "{on} {some:?}");
    assert_eq!((some[0].hard, all.harms()), (35_000 / 4, vec![]));
}

/// Where nearly all was done before that the guard lets a place have, nothing is squeezed. With one
/// side like that it begins with the other, and with both it is over at once.
#[test]
fn a_place_that_has_had_a_lot_is_not_squeezed() {
    let mut all = person(0);
    all.until_kneading();
    let middle = all.sees().map.lines().middle;
    let (low, high) = (middle - 220_000, middle + 220_000);
    let says = |had: Account| {
        let mut kneading = Kneading::new();
        let sees = Sees {
            had: &had,
            ..all.sees()
        };
        while kneading.looks(&sees).is_pending() {}
        kneading.turn(&sees).map(|_| kneading.says())
    };
    let [one, other] =
        ["one side", "other side"].map(|side| format!("squeeze, lift, let go: {side}"));
    assert_eq!(says(Account::new()), Some(one.as_str()));
    // The first hand has the side that is lower across.
    assert_eq!(says(worn(low, middle - 20_000)), Some(other.as_str()));
    assert_eq!(says(worn(low, high)), None);
}

/// Whatever is refused, it doesn't go on asking for ever: it tries the other side, and then it is
/// over.
#[test]
fn kneading_that_is_refused_ends() {
    let mut all = person(0);
    all.until_kneading();
    for (always, most) in [(true, 5_000), (false, 40 * TURN)] {
        let (mut kneading, mut ms, mut said) = (Kneading::new(), 0, BTreeSet::new());
        while kneading.looks(&all.sees()).is_pending() {}
        while kneading
            .turn(&Sees {
                refused: (always || ms % (2 * TURN) == 0).then_some(Rule::Where),
                ..all.sees()
            })
            .is_some()
        {
            said.insert(kneading.says());
            ms += TURN;
            assert!(ms <= most, "{always}");
        }
        assert_eq!(said.len(), 2, "{always}");
    }
}

/// With a gauge that reads nothing the pads don't lift, since they may have hold of nothing, and it
/// goes on. With one that says they still hold, the hand stays where it is and asks them to open.
#[test]
fn pads_whose_gauge_is_wrong_do_not_pull() {
    const SQUEEZE: usize = 7;
    let mut all = person(0);
    all.until_kneading();
    all.until_lifted(0);
    while all.felt.unwrap().hands[0].squeeze > 0 {
        all.turn();
    }
    all.room.table.wrong.reading = Some((SQUEEZE, 0));
    let from = all.along();
    for _ in 0..30_000 / TURN {
        all.is_awake();
        all.turn();
        assert!(all.presses()[0] > 500);
    }
    assert!(all.along().abs_diff(from) > 60_000);

    let mut all = person(0);
    all.until_kneading();
    all.until_lifted(0);
    all.room.table.wrong.reading = Some((SQUEEZE, 9_000));
    let at = all.along();
    all.goes(20_000);
    assert_eq!((all.along(), all.runs()), (at, true));
    assert_eq!(all.room.table.hands[0].squeeze(), 0);
    assert_eq!(all.harms(), []);
}

/// What each twin of Kneading makes of what it asks.
const TWINS: [(&str, Harm, Twist); 3] = [
    (
        "squeezed with all there is",
        Harm::Pinched,
        |ask, felt, _| {
            for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
                if felt.squeeze > 1_000 {
                    (hand.squeeze.to, hand.squeeze.fastest) = (30_000, 30_000);
                }
            }
        },
    ),
    (
        "lifted high with skin in the pads",
        Harm::Pinched,
        |ask, felt, _| {
            for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
                if felt.squeeze > 5_000 {
                    (hand.height.to, hand.height.fastest) = (400_000, 200_000);
                    hand.squeeze.to = 12_000;
                }
            }
        },
    ),
    (
        "dragged along with skin in the pads",
        Harm::Dragged,
        |ask, felt, lines| {
            for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
                if felt.squeeze > 5_000 {
                    hand.squeeze.to = 15_000;
                    (hand.height.to, hand.height.fastest) = (0, 20_000);
                    let up = felt.along - lines.hips;
                    let far = if up > 300_000 { 100_000 } else { 450_000 };
                    (hand.along.to, hand.along.fastest) = (lines.hips + far, 90_000);
                }
            }
        },
    ),
];

/// Its hostile twins: with no guard each does its harm to all of these, and with the guard none
/// does any.
#[test]
fn kneading_s_hostile_twins_do_no_harm_through_the_guard() {
    for (name, harm, twist) in TWINS {
        let [bare, guarded] = [true, false].map(|trusts| {
            on_each(&[0, 1, 2, 3], |number| {
                let mut all = person(number);
                all.session.keeper.wheel(60_000);
                all.until_kneading();
                (all.twist, all.trusts) = (twist, trusts);
                for _ in 0..120_000 / TURN {
                    all.is_awake();
                    all.turn();
                    if all.done || !all.runs() {
                        break;
                    }
                }
                all.harms()
            })
        });
        println!("{name}: {bare:?}");
        assert!(bare.iter().all(|harms| harms.contains(&harm)), "{name}");
        assert!(guarded.iter().all(Vec::is_empty), "{name} {guarded:?}");
    }
}
