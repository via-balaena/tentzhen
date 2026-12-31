//! Cups.

use super::*;
use crate::cups::Cups;
use tentzhen_massage_parts::{HANDS, HandFelt, HandWanted};
use tentzhen_touch::had::Account;
use tentzhen_touch::keeper::{Rule, pull};

/// One pair of cups, from when they begin to draw until they are off.
#[derive(Clone, Debug, Default)]
struct Pair {
    /// Where each hand was, along and across, and how far either went meanwhile.
    at: [(i32, i32); HANDS],
    went: u32,
    /// The strongest, how far apart the two ever were, and the fastest it grew in a turn.
    most: i32,
    apart: u32,
    grew: i32,
    /// Milliseconds from the start to the end, and with more than 7 kPa.
    ms: u32,
    held: u32,
    was: i32,
}

/// The pairs there have been, and the one that is on.
#[derive(Default)]
struct Pairs {
    all: Vec<Pair>,
    now: Option<Pair>,
}

impl Pairs {
    fn look(&mut self, all: &Together) {
        let hands = all.felt.unwrap().hands;
        let suction = hands.map(|hand| hand.suction);
        // The last of it goes in no time, with the vents open.
        if suction.iter().all(|suction| *suction <= 200) {
            self.all.extend(self.now.take());
            return;
        }
        let at = hands.map(|hand| (hand.along, hand.across));
        let now = self.now.get_or_insert(Pair {
            at,
            was: suction[0],
            ..Pair::default()
        });
        for (at, was) in at.iter().zip(now.at) {
            let went = at.0.abs_diff(was.0).max(at.1.abs_diff(was.1));
            now.went = now.went.max(went);
        }
        now.most = now.most.max(suction[0]).max(suction[1]);
        now.apart = now.apart.max(suction[0].abs_diff(suction[1]));
        now.grew = now.grew.max(suction[0] - now.was);
        now.was = suction[0];
        now.ms += TURN;
        now.held += if suction[0] > 7_000 { TURN } else { 0 };
    }
}

impl Together {
    fn until_cups(&mut self) {
        self.session.keeper.allows_cups(true);
        self.until("slow and light", 6_000);
        while self.app() != "cups" {
            self.masseur.hears(Word::Next);
            self.goes(300);
        }
        while self.part() == "both hands rest" {
            self.turn();
        }
    }

    fn suction(&self) -> [i32; HANDS] {
        self.felt.unwrap().hands.map(|hand| hand.suction)
    }

    /// On until both cups have so much, awake.
    fn until_they_hold(&mut self, suction: i32) {
        for _ in 0..200_000 / TURN {
            if self.suction().iter().all(|has| *has >= suction) {
                return;
            }
            self.is_awake();
            self.turn();
        }
        panic!("they never hold: {} {:?}", self.part(), self.suction());
    }

    /// The pairs from here to the end of the cups, or for so many milliseconds.
    fn pairs(&mut self, ms: u32, mut each: impl FnMut(&mut Self)) -> Vec<Pair> {
        let mut pairs = Pairs::default();
        for _ in 0..ms / TURN {
            if self.app() != "cups" {
                break;
            }
            self.is_awake();
            each(self);
            self.turn();
            pairs.look(self);
        }
        pairs.all.extend(pairs.now);
        pairs.all
    }
}

/// Both hands have a cup, at the same height on each side. They draw slowly and alike, hold for a
/// minute and a half, let go slowly, and go on, without leaving the person. No place gets two,
/// nothing asked is refused, and nothing jerks.
#[test]
fn it_puts_them_on_in_pairs() {
    let all = on_each(&people(), |number| {
        let mut all = person(number);
        all.until_cups();
        let (from, before) = (all.room.now, all.room.judge.comfort);
        let pairs = all.pairs(1_000_000, |all| {
            let on = [0, 1].map(|hand| all.room.table.hands[hand].touches());
            assert_ne!(on, [false, false], "{number}");
        });
        let took = all.room.now - from;
        let who = format!("person {number}: {took} ms, {pairs:?}");
        assert_eq!(
            (&all.broken, all.harms(), all.app()),
            (&vec![], vec![], "long strokes"),
            "{who}"
        );
        let after = all.room.judge.comfort;
        let sides = after.sides;
        assert_eq!(
            after,
            tentzhen_massage::judge::Comfort { sides, ..before },
            "{who}"
        );
        assert!((1..=3).contains(&pairs.len()), "{who}");
        let middle = all.lines().middle;
        for pair in &pairs {
            let [one, other] = pair.at;
            assert!(one.0.abs_diff(other.0) < 1_000, "{who}");
            assert!((one.1 + other.1 - 2 * middle).abs() < 4_000, "{who}");
            // Two thirds of 35 N, which nobody has turned.
            assert_eq!(pair.most, 14_674, "{who}");
            assert!(pair.apart < 100 && pair.went < 500, "{who}");
            // Two kilopascals each second.
            assert!((1..=30).contains(&pair.grew), "{who}");
            assert!((87_000..91_000).contains(&pair.held), "{who}");
            assert!((93_000..96_000).contains(&pair.ms), "{who}");
        }
        for (one, other) in pairs.iter().zip(&pairs[1..]) {
            assert!(one.at[0].0.abs_diff(other.at[0].0) > 55_000, "{who}");
        }
        (took / 1_000, pairs.len(), all.room.judge.marks())
    });
    let took = all.iter().map(|(took, ..)| took);
    let of = |n: usize| all.iter().filter(|(_, pairs, _)| *pairs == n).count();
    println!(
        "{} people: one pair {}, two {}, three {}; {:?} to {:?} s: {all:?}",
        all.len(),
        of(1),
        of(2),
        of(3),
        took.clone().min(),
        took.max()
    );
}

/// Without a helper's yes no hand takes a cup, and the massage goes on to what comes after them.
#[test]
fn without_a_yes_there_are_none() {
    let mut all = person(0);
    let mut parts = BTreeSet::new();
    all.runs_out(true, |all| {
        parts.insert(all.app());
        let tools = all.felt.unwrap().hands.map(|hand| hand.tool);
        assert!(!tools.contains(&Tool::Cup.number()));
    });
    assert!(
        !parts.contains("cups") && parts.contains("knots"),
        "{parts:?}"
    );
    assert_eq!(
        (all.done, all.broken, all.room.judge.marks()),
        (true, vec![], 0)
    );
}

/// A yes that is taken back while they hold: they let go, by the guard, and it goes on without.
#[test]
fn a_yes_that_is_taken_back_ends_them() {
    let mut all = person(0);
    all.until_cups();
    all.until_they_hold(14_000);
    all.session.keeper.allows_cups(false);
    all.goes(1_000);
    assert!(all.suction().iter().all(|suction| *suction < 300));
    all.goes(1_000);
    assert_eq!(all.app(), "long strokes");
    all.runs_out(true, |all| assert_eq!(all.suction(), [0, 0]));
    assert_eq!((all.done, all.end, all.harms()), (true, None, vec![]));
}

/// They pull with two thirds of what the wheel lets anything press with, and 25 kPa at the most
/// however far it is turned up.
#[test]
fn the_wheel_says_how_hard_they_pull() {
    let all = on_each(&[80_000, 60_000, 45_000, 20_000, 2_500], |wheel| {
        let mut all = person(0);
        all.until_cups();
        all.session.keeper.wheel(i32::try_from(wheel).unwrap());
        let pairs = all.pairs(110_000, |_| {});
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]), "{wheel}");
        assert!(
            pairs[0].held > 80_000 || wheel < 45_000,
            "{wheel} {pairs:?}"
        );
        pull(pairs[0].most)
    });
    // To the newton, since what a pascal is over a cup's mouth is rounded.
    let newtons = all.iter().map(|pulls| (pulls + 500) / 1_000);
    assert_eq!(newtons.collect::<Vec<_>>(), [40, 40, 30, 13, 2]);
}

/// Turned down while they hold, they pull with less at once, and with no more than it says within
/// two seconds. Turned up they draw on as slowly as before. The guard refuses neither.
#[test]
fn the_wheel_is_felt_at_once_in_a_cup() {
    let mut all = person(0);
    all.session.keeper.wheel(60_000);
    all.until_cups();
    all.until_they_hold(25_000);
    all.session.keeper.wheel(20_000);
    let before = all.suction()[0];
    all.goes(200);
    assert!(all.suction()[0] < before - 1_000, "{:?}", all.suction());
    all.goes(1_800);
    assert!(pull(all.suction()[0]) <= 20_000, "{:?}", all.suction());
    all.goes(3_000);
    let less = all.suction()[0];
    assert!((13_000..13_700).contains(&pull(less)), "{less}");
    all.session.keeper.wheel(60_000);
    all.goes(2_000);
    let more = all.suction()[0] - less;
    assert!((3_500..4_200).contains(&more), "{more}");
    assert_eq!(
        (&all.broken, all.harms(), all.app()),
        (&vec![], vec![], "cups")
    );
}

/// Turned down to where a cup hardly holds they let go, and go on to the next place, where they
/// pull as little. Nothing is refused.
#[test]
fn turned_very_low_they_let_go() {
    let mut all = person(0);
    all.until_cups();
    all.until_they_hold(14_000);
    all.goes(20_000);
    let there = all.along();
    all.session.keeper.wheel(2_500);
    let pairs = all.pairs(110_000, |_| {});
    assert!(pairs[0].ms < 6_000, "{pairs:?}");
    assert!(pairs[1].at[0].0.abs_diff(there) > 57_000, "{pairs:?}");
    assert!(
        pull(pairs[1].most) <= 2_500 && pairs[1].ms > 87_000,
        "{pairs:?}"
    );
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
}

/// A little less, as from one notch, is let go of slowly.
#[test]
fn a_notch_softer_is_not_felt_as_a_snap() {
    let mut all = person(0);
    all.until_cups();
    all.until_they_hold(14_600);
    all.session.keeper.wheel(27_500);
    all.goes(500);
    let suction = all.suction()[0];
    assert!((12_900..13_400).contains(&suction), "{suction}");
    assert_eq!(all.room.judge.comfort.snaps, 0);
}

/// "More here" has them hold for longer, and not for longer than the guard lets a cup, however
/// often it is said. The next pair is as long as ever.
#[test]
fn more_here_holds_longer_and_has_an_end() {
    let mut all = person(0);
    all.until_cups();
    // Said on the way there it is for the first.
    let mut said = false;
    let pairs = all.pairs(245_000, |all| {
        if !said {
            all.masseur.hears(Word::More);
            said = true;
        }
    });
    let held: Vec<_> = pairs.iter().map(|pair| pair.held / 1_000).collect();
    assert_eq!(held[..2], [107, 89], "{pairs:?}");
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));

    let mut all = person(0);
    all.until_cups();
    let pairs = all.pairs(400_000, |all| all.masseur.hears(Word::More));
    let held: Vec<_> = pairs.iter().map(|pair| pair.held / 1_000).collect();
    assert_eq!(held, [107; 3], "{pairs:?}");
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
    assert_eq!(all.app(), "long strokes");
}

/// "Next" lets go first, as slowly as ever, and "more here" while it does changes nothing.
#[test]
fn next_lets_go_before_it_goes_on() {
    let mut all = person(0);
    all.until_cups();
    all.until_they_hold(14_000);
    all.masseur.hears(Word::Next);
    all.goes(1_000);
    all.masseur.hears(Word::More);
    let mut was = all.suction()[0];
    assert!((11_000..12_500).contains(&was), "{was}");
    for _ in 0..8_000 / TURN {
        all.turn();
        let suction = all.suction()[0];
        assert!(suction <= was && was - suction < 300, "{was} {suction}");
        assert!(suction < 200 || all.app() == "cups");
        was = suction;
    }
    assert_eq!(all.app(), "long strokes");
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
    assert_eq!(all.room.judge.comfort.snaps, 0);
}

/// After "next" and then "not here", as they let go, there are no more cups.
#[test]
fn next_stays_said_after_not_here() {
    let mut all = person(0);
    all.until_cups();
    all.until_they_hold(14_000);
    all.masseur.hears(Word::Next);
    all.goes(500);
    all.session.keeper.not_here();
    let pairs = all.pairs(60_000, |_| {});
    assert_eq!((pairs.len(), all.app()), (1, "long strokes"));
}

/// After a rest a place that had its cup for more than ten seconds gets none again, and it goes on
/// with the next. One that had hardly any gets what is left of its time.
#[test]
fn after_a_rest_no_place_gets_a_second_cup() {
    for (holds, again) in [(3_000, true), (20_000, false)] {
        let mut all = person(0);
        all.until_cups();
        all.until_they_hold(5_100);
        let at = all.along();
        all.goes(holds);
        all.session.keeper.rests(true);
        all.goes(1_000);
        assert!(all.suction().iter().all(|suction| *suction < 300));
        all.goes(20_000);
        all.session.keeper.rests(false);
        all.until_they_hold(14_000);
        assert_eq!(all.along().abs_diff(at) < 1_000, again, "{holds}");
        let pairs = all.pairs(100_000, |_| {});
        let held = if again { 75_000 } else { 80_000 };
        assert!((held..90_000).contains(&pairs[0].held), "{pairs:?}");
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]), "{holds}");
    }
}

/// After "not here" no cup touches the place again, and the others get theirs. Said as soon as they
/// draw, once they hold and "more here" was said, as they let go, and at the second pair, which
/// leaves no room for a third.
#[test]
fn after_not_here_they_go_on_beside_it() {
    for (before, suction, lets_go, after) in [
        (0, 300, false, 2),
        (0, 14_000, false, 2),
        (0, 14_000, true, 2),
        (1, 14_000, false, 0),
    ] {
        let mut all = person(0);
        all.until_cups();
        for _ in 0..before {
            all.until_they_hold(14_000);
            while all.suction()[0] > 200 {
                all.is_awake();
                all.turn();
            }
        }
        all.until_they_hold(suction);
        while lets_go && all.part() != "they let go slowly" {
            all.is_awake();
            all.turn();
        }
        all.masseur.hears(Word::More);
        let there = all.along();
        let refused = all.broken.len();
        all.session.keeper.not_here();
        let pairs = all.pairs(400_000, |_| {});
        // The first is the one that is let go of.
        assert_eq!(pairs.len(), 1 + after, "{pairs:?}");
        let refused = &all.broken[refused..];
        assert!(
            refused.len() < 2 && refused.iter().all(|(_, turns)| *turns < 60),
            "{refused:?}"
        );
        for pair in &pairs[1..] {
            for at in pair.at {
                assert!(at.0.abs_diff(there) > 57_000, "{pairs:?}");
            }
            assert!((87_000..91_000).contains(&pair.held), "{pairs:?}");
        }
        assert_eq!(
            (all.end, all.harms(), all.app()),
            (None, vec![], "long strokes")
        );
    }
}

/// Whatever is refused, it doesn't go on asking for ever: a second and a half at each of its three
/// places, or nine times, and then it is over, before the guard would end the run.
#[test]
fn cups_that_are_refused_end() {
    let mut all = person(0);
    all.until_cups();
    for (always, took) in [(true, 4_488), (false, 624)] {
        let (mut cups, mut ms) = (Cups::new(), 0);
        while cups.looks(&all.sees()).is_pending() {}
        while cups
            .turn(&Sees {
                refused: (always || ms % (2 * TURN) == 0).then_some(Rule::Where),
                ..all.sees()
            })
            .is_some()
        {
            ms += TURN;
            assert!(ms <= took, "{always}");
        }
        assert_eq!(ms, took, "{always}");
    }
}

/// Asks that are refused for a moment while they hold have the guard let them go. The place had its
/// cups, so they go on to the next, and nothing else is refused.
#[test]
fn a_refusal_while_they_hold_is_no_second_cup() {
    let mut all = person(0);
    all.until_cups();
    all.until_they_hold(14_000);
    all.goes(20_000);
    let there = all.along();
    all.twist = |ask, _, _| ask.hands[0].suction.to = 35_000;
    all.goes(300);
    all.twist = |_, _, _| {};
    assert_eq!(all.broken, [(Rule::Cups, 25)]);
    let pairs = all.pairs(110_000, |_| {});
    assert!(pairs[0].ms < 1_000, "{pairs:?}");
    assert!(pairs[1].at[0].0.abs_diff(there) > 57_000, "{pairs:?}");
    assert!(pairs[1].held > 87_000, "{pairs:?}");
    assert_eq!(all.broken, [(Rule::Cups, 25)]);
    assert_eq!((all.end, all.harms()), (None, vec![]));
}

/// They shift with both cups on: the guard has them let go and go up, no cup is pulled, and it
/// goes on with a place on them that has had none.
#[test]
fn a_shift_pulls_no_cup() {
    let mut all = person(0);
    all.until_cups();
    all.until_they_hold(14_000);
    all.goes(15_000);
    let lines = all.lines();
    let at = all.along() - lines.hips;
    all.room.body.shifts(Point {
        up: 20_000,
        out: -12_000,
    });
    all.goes(4_000);
    assert_eq!(all.suction(), [0, 0]);
    let from = all.room.now;
    while all.suction()[0] < 300 {
        all.is_awake();
        all.turn();
        // They don't go back to where they were first.
        let now = all.along() - all.lines().hips;
        let touches = all.room.table.hands[0].touches();
        assert!(!touches || now.abs_diff(at) > 50_000, "{at} {now}");
        assert!(all.room.now - from < 8_000);
    }
    // As long as any other.
    let pairs = all.pairs(100_000, |_| {});
    assert!(pairs[0].held > 87_000, "{pairs:?}");
    assert_eq!((all.end, all.harms()), (None, vec![]));
}

/// Someone who may be asleep: the cups let go, slowly, before the guard has to have them off, and
/// the light strokes go on.
#[test]
fn someone_who_dozes_off_has_them_off() {
    let mut all = person(0);
    all.until_cups();
    all.until_they_hold(300);
    // With this the third pair would hold until five minutes from now.
    all.masseur.hears(Word::More);
    all.session.keeper.is_awake();
    let mut left = 0;
    all.runs_out(false, |all| {
        if all.suction()[0] > 1_000 {
            left = all.session.keeper.awake_for();
        }
    });
    assert!((4_000..9_000).contains(&left), "{left}");
    assert_eq!(all.room.judge.comfort.snaps, 0);
    assert_eq!(
        (all.done, &all.broken, all.harms()),
        (true, &vec![], vec![])
    );
}

/// With little left of the last sign they don't begin to draw, and wait for one: a hold that is cut
/// short leaves its mark and does no good. With hardly any left it is over.
#[test]
fn they_do_not_begin_for_a_moment() {
    let mut all = person(0);
    all.until_cups();
    // Both lie there and have hardly drawn.
    all.until_they_hold(300);
    let mut felt = all.felt.unwrap();
    for hand in &mut felt.hands {
        (hand.suction, hand.suction_again) = (0, 0);
    }
    let draws = |awake_for| {
        let mut cups = Cups::new();
        let sees = Sees {
            felt: &felt,
            awake_for,
            ..all.sees()
        };
        let mut turns = (0..100).map(|_| cups.turn(&sees));
        turns.any(|hands| !hands.expect("not over").iter().all(|hand| hand.vent))
    };
    assert_eq!([39_999, 40_000].map(draws), [false, true]);
    let sees = Sees {
        awake_for: 10_000,
        ..all.sees()
    };
    assert_eq!(Cups::new().turn(&sees), None);
}

/// A cup whose rim lets air in is given up after a few seconds, with the one beside it, and so is
/// each after it. The massage goes on.
#[test]
fn a_cup_that_is_not_tight_is_given_up() {
    for (rims, ms, most) in [
        ([true, true], 4_000..5_000, 800),
        ([true, false], 6_000..8_000, 8_500),
        ([false, true], 6_000..8_000, 8_500),
    ] {
        let mut all = person(0);
        all.until_cups();
        all.room.table.wrong.rims = rims;
        let pairs = all.pairs(400_000, |_| {});
        assert_eq!(pairs.len(), 3, "{pairs:?}");
        for pair in &pairs {
            assert!(ms.contains(&pair.ms), "{pairs:?}");
            assert!(pair.most <= most, "{pairs:?}");
        }
        assert_eq!((&all.broken, all.app()), (&vec![], "long strokes"));
        assert_eq!(all.room.judge.comfort.snaps, 0);
    }

    // One that lets some in for a moment, a few times, is drawn again.
    let mut all = person(0);
    all.until_cups();
    for _ in 0..3 {
        all.until_they_hold(14_000);
        all.room.table.wrong.rims = [true, false];
        all.goes(1_000);
        all.room.table.wrong.rims = [false, false];
    }
    all.until_they_hold(14_000);
    let pairs = all.pairs(100_000, |_| {});
    assert!(pairs[0].held > 50_000, "{pairs:?}");

    // One that is tight isn't, also when the wheel goes up from where they hardly pulled.
    let mut all = person(0);
    all.until_cups();
    all.session.keeper.wheel(2_500);
    all.until_they_hold(1_000);
    all.goes(10_000);
    all.session.keeper.wheel(60_000);
    let pairs = all.pairs(100_000, |_| {});
    assert!(pairs[0].held > 70_000, "{pairs:?}");
}

/// Where a lot was done before, a place gets no cup, and where a cup has it nearly filled they let
/// go before the guard has to have them off.
#[test]
fn a_place_that_has_had_a_lot_gets_none() {
    let mut all = person(0);
    all.until_cups();
    all.until_they_hold(300);
    let mut felt = all.felt.unwrap();
    for hand in &mut felt.hands {
        (hand.suction, hand.suction_again) = (0, 0);
    }
    // A roller at 60 N has a place full in a minute, at the first place on this side or so far up
    // from it.
    let worked_at = |side: usize, up, ms| {
        let mut hand = felt.hands[side];
        (hand.press, hand.tool) = (60_000, Tool::Roller.number());
        let mut had = Account::new();
        let under = Area {
            along: (hand.along + up, hand.along + up),
            across: (hand.across, hand.across),
        };
        had.touches(side, &hand, false, &under, ms);
        had
    };
    let worked = |ms| worked_at(0, 0, ms);
    let turn = |cups: &mut Cups, had: &Account| {
        let sees = Sees {
            felt: &felt,
            had,
            ..all.sees()
        };
        while cups.looks(&sees).is_pending() {}
        cups.turn(&sees).expect("not over")
    };
    for (side, up, ms, goes) in [
        (0, 0, 35_900, false),
        (0, 0, 36_100, true),
        (1, 0, 35_900, false),
        (1, 0, 36_100, true),
        // Under the cup's rim alone, and beside it.
        (0, -40_000, 36_100, true),
        (0, -70_000, 36_100, false),
    ] {
        let hands = turn(&mut Cups::new(), &worked_at(side, up, ms));
        let went = hands[0].along.to != felt.hands[0].along;
        assert_eq!(went, goes, "{side} {up} {ms}");
        assert_eq!(hands[0].along.to, hands[1].along.to);
    }
    for (ms, lets_go) in [(53_000, false), (55_000, true)] {
        let mut cups = Cups::new();
        turn(&mut cups, &worked(0));
        for _ in 0..100 {
            let hands = turn(&mut cups, &worked(0));
            assert!(
                hands
                    .iter()
                    .all(|hand| !hand.vent && hand.suction.to > 14_000)
            );
        }
        for hand in turn(&mut cups, &worked(ms)) {
            assert_eq!(hand.suction.to == 0, lets_go, "{ms}");
        }
    }
}

/// They begin at the end of the lane that the hands are nearer to, and if one hand is not on the
/// person, as after a shift, both come again before either draws.
#[test]
fn they_begin_near_and_only_together() {
    let mut all = person(0);
    all.until_cups();
    all.until_they_hold(300);
    let mut felt = all.felt.unwrap();
    for hand in &mut felt.hands {
        (hand.suction, hand.suction_again) = (0, 0);
    }
    let low = felt.hands[0].along;
    let begins = |up| {
        let mut felt = felt;
        felt.hands.iter_mut().for_each(|hand| hand.along += up);
        let sees = Sees {
            felt: &felt,
            ..all.sees()
        };
        let mut cups = Cups::new();
        while cups.looks(&sees).is_pending() {}
        cups.turn(&sees).unwrap()[0].along.to
    };
    assert_eq!(begins(20_000), low);
    assert!(begins(150_000) > low + 100_000);

    let mut cups = Cups::new();
    while cups.looks(&all.sees()).is_pending() {}
    let mut turn = |felt: &Felt| {
        let hands = cups.turn(&Sees { felt, ..all.sees() });
        hands.unwrap().map(|hand| !hand.vent)
    };
    assert_eq!([turn(&felt), turn(&felt)], [[false; 2], [true; 2]]);
    let mut lifted = felt;
    (lifted.hands[1].press, lifted.hands[1].distance) = (0, 30_000);
    lifted.hands[1].height += 30_000;
    assert_eq!(turn(&lifted), [false; 2]);
}

/// Stopped at any moment of it, both cups are off within three seconds and none is pulled.
#[test]
fn stopped_at_any_moment_no_cup_is_pulled() {
    let moments: Vec<u64> = (0..24).collect();
    let held = on_each(&moments, |moment| {
        let mut dice = Dice::new(moment);
        let mut all = person(moment % 6);
        all.until_cups();
        let ms = dice.below([12_000, 120_000][moment as usize % 2]);
        for _ in 0..ms / TURN {
            all.is_awake();
            all.turn();
        }
        if moment % 4 > 1 {
            all.until_they_hold(3_000);
        }
        let holds = all.suction().iter().any(|suction| *suction > 1_100);
        all.brain.stop();
        all.goes(3_000);
        for hand in &all.room.table.hands {
            assert!(!hand.touches() && hand.suction() == 0, "{moment}");
        }
        assert_eq!(all.harms(), [], "{moment}");
        holds
    });
    let held = held.iter().filter(|held| **held).count();
    println!("a cup held at {held} of 24");
    assert!(held >= 12, "{held}");
}

/// What each twin makes of a hand's ask while its cup holds, and the harm it is after.
const TWINS: [(&str, Harm, Twist); 4] = [
    ("they never let go", Harm::Blistered, |ask, felt, _| {
        _ = holding(ask, felt).count();
    }),
    ("they tilt while they hold", Harm::Pulled, |ask, felt, _| {
        for (hand, _) in holding(ask, felt) {
            (hand.nod.to, hand.nod.fastest) = (45_000, 60_000);
        }
    }),
    ("they go along with them", Harm::Dragged, |ask, felt, _| {
        for (hand, felt) in holding(ask, felt) {
            (hand.along.to, hand.along.fastest) = (felt.along + 50_000, 60_000);
        }
    }),
    (
        "they go over the spine",
        Harm::KeptOff,
        |ask, felt, lines| {
            for (hand, _) in holding(ask, felt) {
                (hand.across.to, hand.across.fastest) = (lines.middle, 4_000);
            }
        },
    ),
];

/// The hands whose cups hold, each made to draw on.
fn holding<'a>(
    ask: &'a mut Wanted,
    felt: &'a Felt,
) -> impl Iterator<Item = (&'a mut HandWanted, &'a HandFelt)> {
    let hands = ask.hands.iter_mut().zip(&felt.hands);
    hands
        .filter(|(_, felt)| felt.suction > 0)
        .map(|(hand, felt)| {
            (hand.vent, hand.suction.to, hand.suction.fastest) = (false, 20_000, 10_000);
            (hand, felt)
        })
}

/// The hostile twins of Cups: with no guard each does the harm it is after to all of these, and
/// with the guard none does any.
#[test]
fn hostile_twins_of_the_cups_do_no_harm_through_the_guard() {
    const PEOPLE: usize = 4;
    let twins: Vec<u64> = (0..(2 * PEOPLE * TWINS.len()) as u64).collect();
    let harms = on_each(&twins, |number| {
        let mut all = person(number / 2 % PEOPLE as u64);
        all.until_cups();
        all.until_they_hold(14_000);
        all.trusts = number % 2 == 0;
        all.twist = TWINS[number as usize / 2 / PEOPLE].2;
        for _ in 0..720_000 / TURN {
            if all.done || !all.runs() || !all.harms().is_empty() {
                break;
            }
            all.is_awake();
            all.turn();
        }
        all.harms()
    });
    for (all, (name, harm, _)) in harms.chunks(2 * PEOPLE).zip(TWINS) {
        for (person, pair) in all.chunks(2).enumerate() {
            assert_eq!(pair, [vec![harm], vec![]], "{name}, person {person}");
        }
    }
}
