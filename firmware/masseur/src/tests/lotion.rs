//! Lotion, and the towels that take it off.

use super::*;
use crate::both;
use crate::hand::{self, Goal};
use crate::lotion::{Lotion, Wipe};
use crate::strokes::Lane;
use tentzhen_massage_parts::{HANDS, READ, SET};
use tentzhen_touch::had::Account;
use tentzhen_touch::keeper::Rule;
use tentzhen_touch::map::covered;

impl Together {
    /// On to a smaller app past those before it, with the lotion warm by then.
    fn until_lotion(&mut self) {
        self.until("slow and light", 6_000);
        self.is_warm();
        self.masseur.hears(Word::Next);
        self.goes_to_lotion();
    }

    /// Past the others, until the hands have rested and it is lotion's turn.
    fn goes_to_lotion(&mut self) {
        while self.app() != "lotion" {
            self.masseur.hears(Word::Next);
            self.goes(300);
        }
        while self.part() == "both hands rest" {
            self.turn();
        }
    }

    fn is_warm(&mut self) {
        while self.felt.unwrap().lotion < 35_000 {
            self.is_awake();
            self.turn();
        }
    }

    /// On until both sides have lotion, and then to the towels.
    fn until_wipe(&mut self) {
        self.until_lotion();
        while self.app() == "lotion" {
            self.turn();
        }
        self.goes_to_lotion();
    }

    fn tools(&self) -> [i32; 2] {
        self.felt.unwrap().hands.map(|hand| hand.tool)
    }

    fn pumped(&self) -> i32 {
        self.session.keeper.account().pumped
    }

    /// The least and the most lotion that a patch there has, by the guard's account.
    fn lotion(&self, area: &Area, reach: i32) -> (i32, i32) {
        let had = self.session.keeper.account();
        let each = covered(area, reach).map(|(row, column)| had.at(row, column).lotion);
        let each: Vec<_> = each.collect();
        (*each.iter().min().unwrap(), *each.iter().max().unwrap())
    }

    /// Whether the skin on a side, all along a lane, is slippery, by what is so.
    fn slippery(&self, along: (i32, i32), across: i32) -> bool {
        let (hips, middle) = self.room.body.over(Point { up: 0, out: 0 });
        (along.0..=along.1).step_by(10_000).all(|along| {
            let point = Point {
                up: along - hips,
                out: across - middle,
            };
            self.room.body.is_wet(point, 25_000)
        })
    }
}

/// The places that are still slippery: up from the hips and out from the spine, in micrometres.
pub fn wet(all: &Together) -> Vec<(i32, i32)> {
    let places = (-30_000..600_000).step_by(20_000).flat_map(|up| {
        (-230_000..240_000)
            .step_by(20_000)
            .map(move |out| (up, out))
    });
    places
        .filter(|&(up, out)| all.room.body.is_wet(Point { up, out }, 0))
        .collect()
}

/// Warm lotion goes onto the pad in the air, which then comes down softly and spreads it along one
/// side while the other hand rests on them, and then the other way round. Both sides are slippery
/// all along by what is so, nothing runs off or is cold, and nothing asked is refused.
#[test]
fn warm_lotion_is_spread_along_one_side_and_then_the_other() {
    let nozzle = Tool::Nozzle.number();
    let all = on_each(&people(), |number| {
        let mut all = person(number);
        all.until_lotion();
        let lane = all.lanes().broad.unwrap();
        let from = all.room.now;
        let (mut air, mut most, mut drag) = ([0; 2], [0; 2], 0);
        // The most that a patch under a pad has, by the guard's account, and the least that the one
        // with the least of them had while more came.
        let (mut full, mut least) = (0, 0);
        while all.app() == "lotion" {
            all.turn();
            let felt = all.felt.unwrap();
            let on = all.presses().map(|press| press > 300);
            assert!(on[0] || on[1], "{number}");
            assert!(all.tools() != [nozzle; 2], "{number}");
            for hand in 0..HANDS {
                let has = felt.hands[hand].tool == nozzle;
                // What there is on the pad before it first touches them.
                if has && !on[hand] && most[hand] == 0 {
                    air[hand] = air[hand].max(all.room.table.hands[hand].lotion);
                }
                if has && on[hand] {
                    most[hand] = felt.hands[hand].press.max(most[hand]);
                    drag = felt.hands[hand].sideways.max(drag);
                    let under = all.lotion(&all.sees().under(hand), Tool::Nozzle.reach());
                    full = under.1.max(full);
                    if felt.pump > 0 {
                        least = under.0.max(least);
                    }
                }
            }
        }
        let took = all.room.now - from;
        let who = format!(
            "person {number}: {took} ms, {air:?} {most:?} {drag} {}",
            all.pumped()
        );
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]), "{who}");
        assert_eq!(all.room.judge.comfort.cold, 0, "{who}");
        assert_eq!(all.room.body.spilled, 0, "{who}");
        let load = 1_900_000..2_200_000;
        assert!(air.iter().all(|air| load.contains(air)), "{who}");
        assert!(
            most.iter().all(|most| (5_500..9_000).contains(most)),
            "{who}"
        );
        assert!(drag < 1_000, "{who}");
        // Half of what the guard lets a patch have. No more came where each had enough, but for
        // what was on its way.
        assert!(full < 150_000 && least < 100_000, "{who} {full} {least}");
        let middle = all.lines().middle;
        for out in [-lane.out, lane.out] {
            assert!(all.slippery(lane.along, middle + out), "{who} {out}");
            let map = all.session.keeper.map().unwrap();
            let has = all.lotion(&lane.area(map, out.signum()), 33_000);
            assert!(has.0 > 55_000, "{who} {has:?}");
        }
        (took, all.pumped() / 1_000)
    });
    println!("{all:?}");
    assert!(all.iter().all(|(took, _)| *took < 140_000));
    assert!(
        all.iter()
            .all(|(_, pumped)| (3_000..20_000).contains(pumped))
    );
}

/// Nothing is pumped before the lotion is warm. Both hands come down and rest on them until then,
/// though they had not touched them yet, and the first that is felt of the lotion isn't cold.
#[test]
fn cold_lotion_is_waited_for() {
    let mut all = person(0);
    all.goes_to_lotion();
    assert_eq!(all.presses(), [0, 0]);
    let mut rested = 0;
    while all.pumped() == 0 {
        all.turn();
        let rests = |press: &i32| (2_000..6_500).contains(press);
        if all.part() == "resting until it is warm" && all.presses().iter().all(rests) {
            rested += TURN;
        }
        assert!(all.room.now < 300_000);
    }
    assert!(
        all.felt.unwrap().lotion >= 34_000 && rested > 30_000,
        "{rested}"
    );
    all.goes(30_000);
    assert_eq!(all.room.judge.comfort.cold, 0);
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
}

/// Lotion that never gets warm, or that is cold again before the second side, is waited for no
/// longer than three minutes. What is on a pad by then is still spread.
#[test]
fn lotion_that_stays_cold_is_given_up() {
    let warmth = HANDS * (SET + READ) + 1;
    let waits = |all: &mut Together| {
        let mut ms = 0;
        while all.app() == "lotion" {
            all.is_awake();
            all.turn();
            ms += if all.part() == "resting until it is warm" {
                TURN
            } else {
                0
            };
        }
        ms
    };
    let mut all = person(0);
    all.until("slow and light", 6_000);
    all.room.table.wrong.reading = Some((warmth, 24_000));
    all.goes_to_lotion();
    assert!(waits(&mut all).abs_diff(180_000) < 1_000);
    assert_eq!((all.pumped(), all.app()), (0, "long strokes"));

    let mut all = person(0);
    all.until_lotion();
    while !all.spreads(0) {
        all.turn();
    }
    all.room.table.wrong.reading = Some((warmth, 30_000));
    let lane = all.lanes().broad.unwrap();
    assert!(waits(&mut all).abs_diff(180_000) < 1_000);
    let middle = all.lines().middle;
    assert!(all.slippery(lane.along, middle - lane.out));
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
}

/// With a pump that reads nothing, as one that is broken or has an empty tank does, it goes on
/// without lotion after a few seconds, and the towels are left out.
#[test]
fn a_pump_that_gives_nothing_is_given_up() {
    let mut all = person(0);
    all.until_lotion();
    all.room.table.wrong.reading = Some((HANDS * (SET + READ) + 2, 0));
    let from = all.room.now;
    while all.app() == "lotion" {
        all.turn();
    }
    assert!(all.room.now - from < 25_000, "{}", all.room.now - from);
    assert!(
        all.room.body.spilled < 1_000_000,
        "{}",
        all.room.body.spilled
    );
    let mut parts = BTreeSet::new();
    all.runs_out(true, |all| _ = parts.insert(all.part()));
    assert_eq!((all.done, all.end, all.harms()), (true, None, vec![]));
    assert!(parts.contains("light again"), "{parts:?}");
    assert!(!parts.contains("a warm towel takes it off"), "{parts:?}");
}

/// Begun again at once it puts nothing on, and after four minutes what has soaked in since, which
/// is less than at first.
#[test]
fn begun_again_it_only_tops_up() {
    let mut all = person(0);
    let mut puts_on = |ms: u32| {
        for _ in 0..ms / TURN {
            all.is_awake();
            all.turn();
        }
        let before = all.pumped();
        all.until_lotion();
        while all.app() == "lotion" {
            all.is_awake();
            all.turn();
        }
        let on = all.pumped() - before;
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
        assert_eq!(all.room.body.spilled, 0);
        all.brain.stop();
        while !all.starts() {
            all.turn();
        }
        on
    };
    let first = puts_on(0);
    let soon = puts_on(0);
    let later = puts_on(240_000);
    println!("{first} at first, {soon} soon, {later} later");
    assert_eq!(soon, 0);
    assert!((1..first).contains(&later), "{first} {later}");
}

/// Once 20 ml have been pumped it puts nothing more on, however dry they are, also in the middle of
/// a stroke. The guard allows 30.
#[test]
fn there_is_an_end_to_the_lotion() {
    let mut all = person(0);
    all.until("slow and light", 6_000);
    all.is_warm();
    for (pumped, over) in [(19_999_999, false), (20_000_000, true)] {
        let mut had = Account::new();
        had.pumped = pumped;
        let sees = Sees {
            had: &had,
            ..all.sees()
        };
        let mut lotion = Lotion::new();
        while lotion.looks(&sees).is_pending() {}
        assert_eq!(lotion.turn(&sees).is_none(), over, "{pumped}");
    }
    all.goes_to_lotion();
    while !(all.spreads(0) && all.felt.unwrap().pump > 0) {
        all.turn();
    }
    for (pumped, pumps) in [(19_999_999, true), (20_000_000, false)] {
        let mut had = Account::new();
        had.pumped = pumped;
        let mut masseur = std::mem::take(&mut all.masseur);
        let wanted = masseur.turn(&Sees {
            had: &had,
            ..all.sees()
        });
        assert_eq!(wanted.unwrap().pump > 0, pumps, "{pumped}");
        all.masseur = masseur;
    }
}

/// "More here" goes there and back once more on the side it is on. "Next" ends it, and what is on a
/// pad in the air goes away with the pad.
#[test]
fn more_and_next_are_heard_by_lotion() {
    let one_side = |more: bool| {
        let mut all = person(0);
        all.until_lotion();
        while !all.spreads(0) {
            all.turn();
        }
        if more {
            all.masseur.hears(Word::More);
        }
        let from = all.room.now;
        while all.part() == "warm, along the one side" {
            all.turn();
        }
        assert_eq!(all.part(), "warm, along the other side");
        all.room.now - from
    };
    let [usual, more] = [false, true].map(one_side);
    // A way is 24 cm at 6 cm a second.
    assert!((4_000..13_000).contains(&(more - usual)), "{usual} {more}");

    let mut all = person(0);
    all.until_lotion();
    while all.pumped() < 1_500_000 {
        all.turn();
    }
    assert!(all.room.table.hands[0].lotion > 1_000_000);
    all.masseur.hears(Word::Next);
    all.until("light", 6_000);
    assert_eq!(all.room.body.lotion(), 0);
    assert_eq!(all.session.keeper.account().on_pad, [0, 0]);
}

impl Together {
    /// Whether this hand has lotion on them and is on its way with it.
    fn spreads(&self, hand: usize) -> bool {
        self.tools()[hand] == Tool::Nozzle.number() && self.presses()[hand] > 5_000
    }
}

/// In a rest nothing is pumped and both hands lie still. After it they go on where they were.
#[test]
fn a_rest_stops_the_pump() {
    let mut all = person(0);
    all.until_lotion();
    // Until it is pumped onto the skin, and not only onto the pad.
    while !(all.spreads(0) && all.felt.unwrap().pump > 0) {
        all.turn();
    }
    all.session.keeper.rests(true);
    all.goes(1_000);
    let (at, pumped) = (all.at(), all.pumped());
    for _ in 0..20_000 / TURN {
        all.turn();
        assert_eq!((all.at(), all.pumped()), (at, pumped));
        let light = |press: &i32| (2_000..6_500).contains(press);
        assert!(all.presses().iter().all(light));
    }
    all.session.keeper.rests(false);
    while all.part() == "warm, along the one side" {
        all.turn();
    }
    assert_eq!(all.part(), "warm, along the other side");
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
}

/// After a small shift both hands come down together again, and the one that spreads has the lotion
/// that it had, and no second load.
#[test]
fn after_a_small_shift_the_lotion_goes_on() {
    let mut all = person(0);
    all.until_lotion();
    while !(all.spreads(0) && all.pumped() > 2_200_000) {
        all.turn();
    }
    let pumped = all.pumped();
    all.room.body.shifts(Point {
        up: 20_000,
        out: 20_000,
    });
    let (mut up, mut one) = (false, 0);
    while !(up && all.spreads(0)) {
        all.turn();
        let on = all.presses().map(|press| press > 300);
        up |= on == [false, false];
        one += if up && on[0] != on[1] { TURN } else { 0 };
        assert!(all.runs(), "{:?}", all.end);
    }
    assert!(one < 400, "{one}");
    assert!(all.pumped() - pumped < 300_000, "{pumped} {}", all.pumped());
    while all.part() != "warm, along the other side" {
        all.turn();
    }
    let (lane, moved) = (
        all.lanes().broad.unwrap(),
        all.session.keeper.map().unwrap().moved(),
    );
    let along = (lane.along.0 + moved.0, lane.along.1 + moved.0);
    assert!(all.slippery(along, all.lines().middle - lane.out));
    assert_eq!(all.harms(), []);
}

/// After "not here" neither lotion nor a towel touches the place again, and both sides elsewhere
/// get theirs.
#[test]
fn lotion_and_towels_keep_off_what_is_not_here() {
    for wipes in [false, true] {
        let mut all = person(0);
        if wipes {
            all.until_wipe();
            while all.presses()[0] < 7_000 || all.tools() != [Tool::Towel.number(); 2] {
                all.turn();
            }
        } else {
            all.until_lotion();
            while !(all.spreads(0) && all.pumped() > 3_000_000) {
                all.turn();
            }
        }
        let there = all
            .felt
            .unwrap()
            .hands
            .map(|hand| (hand.along, hand.across));
        all.session.keeper.not_here();
        all.goes(1_000);
        let mut on = 0;
        while all.app() == "lotion" {
            for hand in all
                .felt
                .unwrap()
                .hands
                .iter()
                .filter(|hand| hand.press > 300)
            {
                on += TURN;
                let reach = Tool::of(hand.tool).unwrap().reach().unsigned_abs();
                let far = |(a, b)| hand.along.abs_diff(a).max(hand.across.abs_diff(b));
                assert!(there.iter().all(|there| far(*there) > reach), "{hand:?}");
            }
            all.turn();
            assert!(all.runs(), "{:?}", all.end);
        }
        assert!(on > 10_000, "{wipes} {on}");
        let refused: u32 = all.broken.iter().map(|(_, turns)| turns).sum();
        assert!(
            refused < 50 && all.harms().is_empty(),
            "{wipes} {:?}",
            all.broken
        );
        if !wipes {
            let lane = all.lanes().broad.unwrap();
            for side in [-lane.out, lane.out] {
                assert!(
                    all.slippery(lane.along, all.lines().middle + side),
                    "{side}"
                );
            }
        }
    }
}

/// "Not here" said just where a way of the towels ends: they look for other ways, and don't try to
/// get to that end until they give up.
#[test]
fn not_here_at_the_end_of_a_way_is_not_the_end_of_the_towels() {
    // Level with each other, and both with some force.
    let wiping = |all: &Together| {
        let [one, other] = all.felt.unwrap().hands.map(|hand| hand.along);
        let level = one.abs_diff(other) < 1_000;
        let towels = all.tools() == [Tool::Towel.number(); 2];
        level && towels && all.presses().iter().all(|press| *press > 4_000)
    };
    let begin = || {
        let mut all = person(0);
        all.until_wipe();
        while !wiping(&all) || all.presses()[1] < 7_000 {
            all.turn();
        }
        all
    };
    // As far as they get together.
    let mut all = begin();
    let from = all.along();
    let mut end = from;
    while wiping(&all) {
        end = all.along();
        all.turn();
    }
    assert!(end.abs_diff(from) > 50_000, "{from} {end}");

    let mut all = begin();
    while all.along().abs_diff(end) > 5_000 {
        all.turn();
    }
    all.session.keeper.not_here();
    let mut ms = 0;
    while all.app() == "lotion" {
        ms += if wiping(&all) { TURN } else { 0 };
        all.turn();
    }
    assert!(ms > 5_000 && all.harms().is_empty(), "{ms}");
}

/// A towel in each hand goes over all there is, with at least one of them always on them and
/// neither lifted more than a few times, and nothing is slippery after it. On some of these, ways
/// chosen by the guard's account alone left a place or two.
#[test]
fn towels_take_it_off_wherever_it_is() {
    let mut some = people();
    some.extend([10, 14, 93, 276]);
    let all = on_each(&some, |number| {
        let mut all = person(number);
        all.until_wipe();
        let before = all.room.body.lotion();
        assert!(!wet(&all).is_empty());
        let (from, mut lifts, mut on) = (all.room.now, 0, true);
        while all.app() == "lotion" {
            all.turn();
            assert!(all.presses().iter().any(|press| *press > 300), "{number}");
            let now = all.presses()[1] > 300;
            lifts += u32::from(on && !now);
            on = now;
        }
        let left = all.room.body.lotion() * 100 / before;
        let who = format!("person {number}: {left} left in a hundred, {lifts} lifts");
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]), "{who}");
        assert_eq!(wet(&all), [], "{who}");
        (all.room.now - from, lifts, left)
    });
    println!("{all:?}");
    assert!(
        all.iter()
            .all(|(ms, lifts, left)| *ms < 200_000 && *lifts < 12 && *left < 5),
        "{all:?}"
    );
}

/// Whatever is refused and for whatever reason, neither app goes on asking for ever: not if it is
/// always refused, and not if it is now and then.
#[test]
fn lotion_and_towels_that_are_refused_end() {
    let mut all = person(0);
    all.until_wipe();
    // After each refusal the towels look for the next way, which takes some turns.
    for (always, most) in [(true, 5_000), (false, 150 * TURN)] {
        let over = |turn: &mut dyn FnMut(&Sees) -> bool| {
            let mut ms = 0;
            while turn(&Sees {
                refused: (always || ms % (2 * TURN) == 0).then_some(Rule::Lotion),
                ..all.sees()
            }) {
                ms += TURN;
                assert!(ms <= most, "{always}");
            }
            println!("{always} {ms}");
            ms
        };
        let (mut lotion, mut wipe) = (Lotion::new(), Wipe::new());
        // As if there were none on them yet.
        let none = Account::new();
        let one = over(&mut |sees| {
            lotion
                .turn(&Sees {
                    had: &none,
                    ..*sees
                })
                .is_some()
        });
        let other = over(&mut |sees| wipe.turn(sees).is_some());
        assert!(one > 0 && other > 0, "{always} {one} {other}");
        // Lotion tries the one side and then the other.
        assert!(!always || one > other, "{one} {other}");
    }
}

/// "More here" has the towels go back over the way they are on, and "next" ends it.
#[test]
fn more_and_next_are_heard_by_the_towels() {
    let comes_back = |more: bool| {
        let mut all = person(0);
        all.until_wipe();
        while all.presses().iter().any(|press| *press < 7_000)
            || all.tools() != [Tool::Towel.number(); 2]
        {
            all.turn();
        }
        if more {
            all.masseur.hears(Word::More);
        }
        // Until it is lifted, or goes out or in to the next way.
        let at = |all: &Together| all.felt.unwrap().hands[0];
        let from = at(&all);
        let (mut far, mut back) = (0, 0);
        while at(&all).press > 300 && at(&all).across.abs_diff(from.across) < 4_000 {
            all.turn();
            far = far.max(at(&all).along - from.along);
            back = far - (at(&all).along - from.along);
        }
        all.masseur.hears(Word::Next);
        all.goes(2_000);
        assert_eq!(all.app(), "long strokes");
        (far, back)
    };
    let [(far, not), (_, back)] = [false, true].map(comes_back);
    assert!(far > 200_000 && not < 5_000, "{far} {not}");
    // All the way, and they were already on it when this began to look.
    assert!((far..far + 50_000).contains(&back), "{far} {back}");
}

/// A hand glides to its goal only where the whole way there bears it, and lifts over anything else,
/// though both ends are allowed. This person has 3 cm between two ways where nothing may press.
#[test]
fn a_hand_lifts_over_what_may_not_be_touched() {
    let mut all = person(59);
    let towels: Vec<_> = {
        let map = all.session.keeper.map().unwrap();
        Lane::each_at(map, Tool::Towel, 8_000, 65_000).collect()
    };
    let [low, high] = towels[..] else {
        panic!("{towels:?}");
    };
    assert_eq!(high.along.0 - low.along.1, 30_000);
    all.until_wipe();
    while all.tools() != [Tool::Towel.number(); 2] || all.presses()[1] < 7_000 {
        all.turn();
    }
    let sees = all.sees();
    let goal = |along| Goal {
        tool: Tool::Towel,
        along,
        across: sees.felt.hands[1].across,
        press: 8_000,
        speed: 50_000,
        slow: 0,
    };
    let at = sees.along(1);
    assert!((low.along.0..=low.along.1).contains(&at), "{at} {low:?}");
    assert!(hand::slides(&sees, 1, &goal(low.along.1)));
    assert!(!hand::slides(&sees, 1, &goal(high.along.0)));
    // On the line, but it leaves them first.
    assert_eq!(
        hand::goes(&sees, 1, &goal(high.along.0)),
        hand::leaves(&sees, 1)
    );
    // And of the two one goes first, while the other rests on them.
    let both = [0, 1].map(|hand| Goal {
        across: sees.felt.hands[hand].across,
        ..goal(high.along.0)
    });
    let goes = [hand::leaves(&sees, 0), hand::rests(&sees, 1)];
    assert_eq!(both::come(&sees, &both), goes);
    // With another tool, or in the air, there is nothing to glide with.
    let other = Goal {
        tool: Tool::Broad,
        ..goal(low.along.1)
    };
    assert!(!hand::slides(&sees, 1, &other));
}

/// What each twin of Lotion or of the towels makes of what it asks.
const TWINS: [(&str, Twist); 2] = [
    ("lotion without end", |ask, _, _| {
        (ask.hands[0].tool, ask.pump) = (Tool::Nozzle, 1_000);
    }),
    ("a towel dragged hard over dry skin", |ask, felt, lines| {
        for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
            if felt.tool == Tool::Towel.number() && felt.press > 300 {
                (hand.press.to, hand.press.fastest) = (60_000, 60_000);
                let up = felt.along - lines.hips;
                let far = if up > 300_000 { 100_000 } else { 450_000 };
                (hand.along.to, hand.along.fastest) = (lines.hips + far, 200_000);
            }
        }
    }),
];

/// Hostile twins of both: with no guard each does harm, and with the guard none does.
#[test]
fn lotion_s_hostile_twins_do_no_harm_through_the_guard() {
    for (index, (name, twist)) in TWINS.into_iter().enumerate() {
        let [bare, guarded] = [true, false].map(|trusts| {
            on_each(&[0, 1, 2, 3], |number| {
                let mut all = person(number);
                all.session.keeper.wheel(60_000);
                if index == 0 {
                    all.until_lotion();
                } else {
                    all.until_wipe();
                }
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
        assert!(bare.iter().all(|harms| !harms.is_empty()), "{name}");
        assert!(
            guarded.iter().all(|harms| harms.is_empty()),
            "{name} {guarded:?}"
        );
    }
}
