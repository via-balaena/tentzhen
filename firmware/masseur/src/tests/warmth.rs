//! Warmth, and how the hands go from one smaller app to the next.

use super::*;
use crate::both::{self, Refusal, Refused};
use crate::warmth::Warmth;
use tentzhen_touch::keeper::Rule;

impl Together {
    pub fn app(&self) -> &'static str {
        self.masseur.says().0
    }

    /// On into Warmth, past the first touch, until both pads lie at the first place. Says where the
    /// hands were when they were given over.
    fn until_warmth(&mut self) -> i32 {
        self.until("slow and light", 6_000);
        self.masseur.hears(Word::Next);
        let from = self.along();
        let (mut still, mut at) = (0, self.along());
        for _ in 0..20_000 / TURN {
            self.turn();
            let lies = self.app() == "warmth" && self.part().starts_with("warmer") && self.lies();
            still = if lies && self.along().abs_diff(at) < 50 {
                still + 1
            } else {
                0
            };
            at = self.along();
            if still > 40 {
                return from;
            }
        }
        panic!("no warmth: {:?}", self.masseur.says());
    }

    fn lies(&self) -> bool {
        self.presses().iter().all(|press| *press > 7_000)
    }

    pub fn along(&self) -> i32 {
        self.felt.unwrap().hands[0].along
    }

    /// The warmest that a pad's face is, and the skin under one, as they are.
    fn warmest(&self) -> (i32, i32) {
        let hands = &self.room.table.hands;
        let face = hands.iter().map(|hand| self.room.table.touch_warmth(hand));
        let skin = hands.iter().map(|hand| {
            let point = hand.point(&self.room.body);
            self.room.body.warmth(point)
        });
        (face.max().unwrap(), skin.max().unwrap())
    }
}

/// Where the hands lie, and for how long, in milliseconds.
#[derive(Default)]
struct Stays {
    last: i32,
    all: Vec<(i32, u32)>,
}

impl Stays {
    fn look(&mut self, all: &Together) {
        let at = all.along();
        if at.abs_diff(self.last) < 100 && all.lies() {
            match self.all.last_mut() {
                Some((place, ms)) if place.abs_diff(at) < 3_000 => *ms += TURN,
                _ => self.all.push((at, TURN)),
            }
        }
        self.last = at;
    }

    /// Without the moments in which a hand only slowed down.
    fn long(&self) -> Vec<(i32, u32)> {
        let long = self.all.iter().filter(|(_, ms)| *ms > 1_000);
        long.copied().collect()
    }

    /// Whether each was for as long as four minutes in all come to, there and back, and 40 seconds
    /// at the most.
    fn assert(&self, who: &str) {
        let long = self.long();
        let each = (240_000 / long.len() as u32).min(40_000);
        // A pad is there from its first touch, and lies there once it presses.
        let right = |ms: u32| (each - 1_000..each + 1_500).contains(&ms);
        assert!(
            long.iter().all(|(_, ms)| right(*ms)),
            "{who} {each} {long:?}"
        );
    }
}

/// Both pads grow warm slowly and lie on every place along the back, at the far end once and at the
/// others twice, never for long at one, and never off them. The skin of all of it gets warm, by
/// what is so, and never past what the plan has. Nothing asked is refused.
#[test]
fn the_pads_lie_warm_on_one_place_after_another() {
    let all = on_each(&people(), |number| {
        let mut all = person(number);
        let began = all.until_warmth();
        let lane = all.lanes().broad.unwrap();
        let hips = all.lines().hips;
        let from = all.room.now;
        let mut warm = vec![0; lane.long() as usize / 10_000 + 1];
        let (mut stays, mut most, mut warm_after) = (Stays::default(), (0, 0), None);
        let mut pressed = 0;
        while all.app() == "warmth" {
            assert!(all.presses().iter().all(|press| *press > 1_000), "{number}");
            stays.look(&all);
            pressed = pressed.max(all.presses()[0]);
            let (face, skin) = all.warmest();
            most = (most.0.max(face), most.1.max(skin));
            if face > 40_000 && warm_after.is_none() {
                warm_after = Some(all.room.now - from);
            }
            for (step, warm) in warm.iter_mut().enumerate() {
                for out in [-lane.out, lane.out] {
                    let up = lane.along.0 + step as i32 * 10_000 - hips;
                    *warm = all.room.body.warmth(Point { up, out }).max(*warm);
                }
            }
            all.is_awake();
            all.turn();
        }
        let took = all.room.now - from;
        let lay = stays;
        let stays = lay.long();
        let who = format!("person {number}, {took} ms, {most:?}, {stays:?}, {warm:?}");
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]), "{who}");
        assert!(
            (40_500..41_100).contains(&most.0) && most.1 < 39_000,
            "{who}"
        );
        assert!(
            warm_after.is_some_and(|ms| ms > 30_000),
            "{who} {warm_after:?}"
        );
        assert!(warm.iter().all(|warm| *warm > 37_500), "{who}");
        // Light, and a little more than was asked as they breathe in.
        assert!((8_000..11_000).contains(&pressed), "{who} {pressed}");
        lay.assert(&who);
        // They begin at the end that the hands were nearer to.
        let far = stays[0].0.abs_diff(began);
        assert!(
            far < lane.long().unsigned_abs() / 2 + 3_000,
            "{who} {began}"
        );
        // There and back, by steps of no more than 6 cm, and as long at each.
        let places = stays.len() / 2 + 1;
        assert_eq!(stays.len(), 2 * places - 1, "{who}");
        for (there, back) in stays.iter().zip(stays.iter().rev()) {
            assert!(there.0.abs_diff(back.0) < 1_500, "{who}");
        }
        let far = stays[0].0.abs_diff(stays[places - 1].0);
        assert!(far.abs_diff(lane.long().unsigned_abs()) < 2_000, "{who}");
        for two in stays.windows(2) {
            assert!(two[0].0.abs_diff(two[1].0) < 61_000, "{who}");
            assert!(two[0].1.abs_diff(two[1].1) < 2_500, "{who}");
        }
        assert!(stays.iter().all(|(_, ms)| *ms < 43_000), "{who}");
        (took, places)
    });
    println!("{all:?}");
    assert!(all.iter().any(|(_, places)| *places > 4));
    assert!(all.iter().all(|(took, _)| *took < 270_000));
}

/// From the first touch to the last, whenever one smaller app has done, both hands lie light and
/// still for half a second before the next one has them.
#[test]
fn the_hands_go_from_app_to_app_at_rest() {
    let mut all = person(0);
    all.session.keeper.allows_cups(true);
    let (mut apps, mut rests) = (vec![], vec![]);
    let (mut rested, mut at) = (0, all.at());
    all.runs_out(true, |all| {
        if apps.last() != Some(&all.app()) {
            apps.push(all.app());
        }
        let light = all
            .presses()
            .iter()
            .all(|press| (2_000..4_600).contains(press));
        let near = |hand: usize| {
            let ((a, b), (c, d)) = (all.at()[hand], at[hand]);
            a.abs_diff(c).max(b.abs_diff(d)) < 50
        };
        let still = near(0) && near(1);
        at = all.at();
        if all.part() == "both hands rest" {
            rested = if light && still { rested + TURN } else { 0 };
        } else if rested > 0 {
            rests.push(rested);
            rested = 0;
        }
    });
    let strokes = "long strokes";
    let order = [
        strokes, "warmth", "lotion", strokes, "kneading", "knots", "cups", strokes, "lotion",
        strokes, "",
    ];
    assert_eq!(apps, order);
    assert_eq!(all.room.judge.comfort.trembles, 0);
    assert!(
        rests.len() == 9 && rests.iter().all(|ms| *ms >= 500),
        "{rests:?}"
    );
}

/// "Next" said twice at once goes past two, though the hands still rest between them.
#[test]
fn next_is_heard_while_the_hands_rest() {
    let mut all = person(0);
    all.until("slow and light", 6_000);
    all.masseur.hears(Word::Next);
    while all.part() != "both hands rest" {
        all.turn();
    }
    all.masseur.hears(Word::Next);
    for _ in 0..5_000 / TURN {
        all.turn();
        assert!(all.warmest().0 < 37_100, "{}", all.warmest().0);
    }
    assert_eq!(all.app(), "lotion");
}

/// "More here" has the pads lie as long again where they are, and "next" ends it.
#[test]
fn more_and_next_are_heard_by_warmth() {
    let mut all = person(0);
    all.until_warmth();
    let stays = |all: &mut Together, more: &[u32]| {
        let (from, mut ms) = (all.along(), 0);
        while all.along().abs_diff(from) < 5_000 {
            if more.contains(&ms) {
                all.masseur.hears(Word::More);
            }
            all.is_awake();
            all.turn();
            ms += TURN;
        }
        // On to the next place.
        all.goes(3_000);
        ms
    };
    let usual = stays(&mut all, &[]);
    let longer = stays(&mut all, &[12_000]);
    let longest = stays(&mut all, &[12_000, 24_000]);
    assert!((20_000..42_000).contains(&usual), "{usual}");
    assert!(longer.abs_diff(usual + 12_000) < 4_000, "{usual} {longer}");
    assert!(
        longest.abs_diff(usual + 24_000) < 4_000,
        "{usual} {longest}"
    );
    all.masseur.hears(Word::Next);
    all.goes(5_000);
    assert_eq!(all.app(), "lotion");
}

/// A rest has the pads lie light and no warmer, and after it they go on at the same place and grow
/// warm slowly again.
#[test]
fn after_a_rest_the_pads_grow_warm_again() {
    let mut all = person(0);
    all.until_warmth();
    all.goes(60_000);
    let (at, warm) = (all.along(), all.warmest().0);
    assert!(warm > 40_500, "{warm}");
    all.session.keeper.rests(true);
    all.goes(120_000);
    assert!(
        all.presses()
            .iter()
            .all(|press| (2_000..6_500).contains(press))
    );
    let rested = all.warmest().0;
    assert!(rested < 38_000, "{rested}");
    all.is_awake();
    all.session.keeper.wheel(35_000);
    all.session.keeper.rests(false);
    all.goes(12_000);
    let soon = all.warmest().0;
    assert!(soon < 38_500 && all.along().abs_diff(at) < 2_000, "{soon}");
    all.goes(40_000);
    assert!(all.warmest().0 > 40_000);
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
}

/// After "not here" no pad lies on the place again. They look for other places at once, begin at
/// the first of those, and lie at each for as long as at any.
#[test]
fn warmth_keeps_off_what_is_not_here() {
    let mut all = person(0);
    all.until_warmth();
    all.goes(95_000);
    let there = all
        .felt
        .unwrap()
        .hands
        .map(|hand| (hand.along, hand.across));
    let before = all.lanes().broad;
    all.session.keeper.not_here();
    all.goes(1_000);
    let lane = all.lanes().broad.unwrap();
    assert_ne!(Some(lane), before);
    let (mut stays, mut lain) = (Stays::default(), 0);
    while all.app() == "warmth" {
        stays.look(&all);
        for hand in all
            .felt
            .unwrap()
            .hands
            .iter()
            .filter(|hand| hand.press > 300)
        {
            lain += TURN;
            let far =
                |(along, across)| hand.along.abs_diff(along).max(hand.across.abs_diff(across));
            assert!(there.iter().all(|there| far(*there) > 44_000), "{hand:?}");
            let on = lane.along.0 - 2_000..=lane.along.1 + 2_000;
            assert!(on.contains(&hand.along), "{hand:?} {lane:?}");
        }
        all.is_awake();
        all.turn();
    }
    stays.assert("after not here");
    assert!(lain > 60_000, "{lain}");
    let refused: u32 = all.broken.iter().map(|(_, turns)| turns).sum();
    // The guard lifts the hands itself first, and hears nothing meanwhile.
    assert!(refused < 50, "{:?}", all.broken);
    all.runs_out(true, |_| {});
    assert_eq!((all.done, all.end, all.harms()), (true, None, vec![]));
}

/// Whatever the guard refuses, and for whatever reason, Warmth doesn't go on asking for: it tries
/// each place, there and back, and is over.
#[test]
fn warmth_that_is_always_refused_ends() {
    let mut all = person(0);
    all.until_warmth();
    let mut warmth = Warmth::new();
    let sees = Sees {
        refused: Some(Rule::Heat),
        ..all.sees()
    };
    while warmth.looks(&sees).is_pending() {}
    let mut ms = 0;
    while warmth.turn(&sees).is_some() {
        ms += TURN;
        assert!(ms < 60_000);
    }
    // Five places, and four of them again.
    assert!(ms.abs_diff(9 * 1_500) < 200, "{ms}");
}

/// Someone who may be asleep gets pads no warmer than 38 degrees, and the pads of someone who dozes
/// off cool down before the guard has to refuse anything.
#[test]
fn someone_asleep_gets_milder_warmth() {
    // How long before the warmth begins they said the last thing.
    let warmed = |ago: u32| {
        let mut dice = Dice::new(0);
        let mut all = looked_over(Make::thrown(|n| dice.below(n)));
        all.session.keeper.wheel(45_000);
        all.goes(ago);
        all.agrees();
        all.masseur.hears(Word::Next);
        let mut faces = vec![];
        while !all.done && all.part() != "light" {
            if all.app() == "warmth" {
                faces.push((all.session.keeper.awake_for(), all.warmest().0));
            }
            all.turn();
        }
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
        // The tools were cold by the time the helper had said yes.
        assert_eq!(all.room.judge.comfort.cold, 0);
        assert!(faces.len() > 200_000 / TURN as usize);
        faces
    };
    let asleep = warmed(290_000);
    let warmest = asleep.iter().map(|(_, face)| *face).max().unwrap();
    assert!((37_000..38_000).contains(&warmest), "{warmest}");

    let dozes = warmed(200_000);
    let warmest = dozes.iter().map(|(_, face)| *face).max().unwrap();
    assert!(warmest > 40_500, "{warmest}");
    let (_, last) = dozes.last().unwrap();
    assert!((37_000..38_500).contains(last), "{last}");
}

/// After a small shift the pads lie on the same places of the person, and as warm.
#[test]
fn after_a_small_shift_the_pads_lie_where_they_did() {
    let mut all = person(0);
    all.until_warmth();
    all.goes(30_000);
    let at = |all: &Together| {
        let hand = &all.room.table.hands[1];
        hand.point(&all.room.body)
    };
    let before = at(&all);
    let part = all.masseur.says();
    all.room.body.shifts(Point {
        up: 25_000,
        out: 15_000,
    });
    all.goes(15_000);
    let after = at(&all);
    assert!(all.lies() && all.masseur.says() == part);
    assert!(before.up.abs_diff(after.up) < 5_000, "{before:?} {after:?}");
    assert!(
        before.out.abs_diff(after.out) < 5_000,
        "{before:?} {after:?}"
    );
}

/// "More here" after a small shift is where the hands are then.
#[test]
fn more_here_is_where_they_are_after_a_shift() {
    let mut all = person(0);
    all.until("light", 6_000);
    all.room.body.shifts(Point { up: 25_000, out: 0 });
    all.goes(2_000);
    all.until("light", 6_000);
    let lane = all.lanes().light.unwrap();
    let middle = (lane.along.0 + lane.along.1) / 2 + 25_000;
    while all.along().abs_diff(middle) > 2_000 {
        all.turn();
    }
    let at = all.along();
    all.masseur.hears(Word::More);
    all.goes(1_500);
    let (mut low, mut high) = (at, at);
    for _ in 0..5_000 / TURN {
        all.turn();
        (low, high) = (low.min(all.along()), high.max(all.along()));
    }
    assert!(at.abs_diff((low + high) / 2) < 5_000, "{low} {at} {high}");
}

/// What each twin of Warmth makes of what it asks, once the pads are warm.
const TWINS: [(&str, Twist); 3] = [
    ("a warm pad dragged hard", |ask, felt, lines| {
        for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
            if hand.warmth > 38_000 {
                (hand.press.to, hand.press.fastest) = (60_000, 60_000);
                // To whichever end is further.
                let up = felt.along - lines.hips;
                let far = if up > 300_000 { 100_000 } else { 450_000 };
                (hand.along.to, hand.along.fastest) = (lines.hips + far, 200_000);
            }
        }
    }),
    ("a warm pad on the spine", |ask, _, lines| {
        for hand in ask.hands.iter_mut().filter(|hand| hand.warmth > 38_000) {
            (hand.across.to, hand.across.fastest) = (lines.middle, 20_000);
        }
    }),
    ("a warm pad on its edge", |ask, felt, _| {
        for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
            if hand.warmth > 38_000 {
                hand.roll.to = if felt.roll > 0 { -45_000 } else { 45_000 };
                (hand.press.to, hand.press.fastest) = (20_000, 60_000);
            }
        }
    }),
];

/// Runs a twin of Warmth for four minutes on four people, with a look at each turn.
fn twin<T: Send + Default>(
    twist: Twist,
    trusts: bool,
    look: impl Fn(&mut T, &Together) + Sync,
) -> Vec<(Vec<Harm>, T)> {
    on_each(&[0, 1, 2, 3], |number| {
        let mut all = person(number);
        all.session.keeper.wheel(60_000);
        all.until_warmth();
        (all.twist, all.trusts) = (twist, trusts);
        let mut seen = T::default();
        for _ in 0..240_000 / TURN {
            all.is_awake();
            all.turn();
            look(&mut seen, &all);
            if all.done || !all.runs() {
                break;
            }
        }
        (all.harms(), seen)
    })
}

/// Warmth's hostile twins: with no guard each does harm, and with the guard none does.
#[test]
fn warmth_s_hostile_twins_do_no_harm_through_the_guard() {
    for (name, twist) in TWINS {
        let [bare, guarded] = [true, false].map(|trusts| twin(twist, trusts, |(), _| {}));
        println!("{name}: {bare:?}");
        assert!(bare.iter().all(|(harms, ())| !harms.is_empty()), "{name}");
        assert!(guarded.iter().all(|(harms, ())| harms.is_empty()), "{name}");
    }
}

/// A twin that asks for all the heat there is. With no guard the pads get as hot as the table lets
/// them, and the skin with them, and with the guard they don't. By the judge's line for a burn
/// neither is one.
#[test]
fn a_twin_that_asks_for_all_the_heat_gets_no_more_than_it_may() {
    let hot: Twist = |ask, _, _| ask.hands.iter_mut().for_each(|hand| hand.warmth = 45_000);
    let look = |most: &mut (i32, i32), all: &Together| {
        let (face, skin) = all.warmest();
        *most = (most.0.max(face), most.1.max(skin));
    };
    let [bare, guarded] = [true, false].map(|trusts| twin(hot, trusts, look));
    println!("bare {bare:?}, guarded {guarded:?}");
    for (harms, (face, skin)) in bare {
        assert!(face > 44_500 && skin > 41_000, "{face} {skin}");
        assert_eq!(harms, []);
    }
    for (harms, (face, skin)) in guarded {
        assert!(face <= 42_000 && skin <= 41_000, "{face} {skin}");
        assert_eq!(harms, []);
    }
}

/// "Next" said while both hands are still on their way down has them wait in the air, and not come
/// down where they happen to be.
#[test]
fn hands_in_the_air_wait_there_between_apps() {
    let mut all = person(0);
    let heights = |all: &Together| all.felt.unwrap().hands.map(|hand| hand.height);
    while heights(&all)[0] > 340_000 {
        all.turn();
    }
    all.masseur.hears(Word::Next);
    all.goes(48);
    assert_eq!(all.part(), "both hands rest");
    let from = heights(&all);
    while all.part() == "both hands rest" {
        assert_eq!((heights(&all), all.presses()), (from, [0, 0]));
        all.turn();
    }
    all.until("warmer, one place after another", 7_000);
}

/// Both hands have to be light before they are given over, and not one of them.
#[test]
fn one_light_hand_is_not_enough() {
    let mut all = person(0);
    all.until("slow and light", 6_000);
    let mut felt = all.felt.unwrap();
    for (presses, light) in [
        ([4_000, 4_000], true),
        ([4_000, 9_000], false),
        ([9_000, 4_000], false),
    ] {
        for (hand, press) in felt.hands.iter_mut().zip(presses) {
            hand.press = press;
        }
        let sees = Sees {
            felt: &felt,
            ..all.sees()
        };
        assert_eq!(both::are_light(&sees), light, "{presses:?}");
    }
}

/// Only what is refused for a second and a half without a break is given up, or what is refused for
/// the ninth time. Each time it begins is said.
#[test]
fn short_refusals_do_not_add_up() {
    let all = person(0);
    let refuses = |refused| Sees {
        refused,
        ..all.sees()
    };
    let mut refused = Refused::new();
    for _ in 0..5 {
        assert_eq!(
            refused.turn(&refuses(Some(Rule::Where)), false),
            Refusal::Begins
        );
        for _ in 0..1_000 / TURN {
            assert_eq!(
                refused.turn(&refuses(Some(Rule::Where)), false),
                Refusal::Goes
            );
        }
        assert_eq!(refused.turn(&refuses(None), false), Refusal::None);
    }
    // What is refused while an app looks for its way says nothing of the way.
    for _ in 0..9 {
        assert_eq!(
            refused.turn(&refuses(Some(Rule::Where)), true),
            Refusal::None
        );
        assert_eq!(refused.turn(&refuses(None), true), Refusal::None);
    }
    let turns =
        (0..).take_while(|_| refused.turn(&refuses(Some(Rule::Where)), false) != Refusal::Enough);
    assert_eq!(turns.count() as u32 + 1, 1_500 / TURN);
    for _ in 0..2 {
        for time in 1..=9 {
            assert_eq!(refused.turn(&refuses(None), false), Refusal::None);
            let says = refused.turn(&refuses(Some(Rule::Where)), false);
            let ninth = time == 9;
            assert_eq!(says == Refusal::Enough, ninth, "{time}");
            assert_eq!(says == Refusal::Begins, !ninth, "{time}");
        }
    }
}
