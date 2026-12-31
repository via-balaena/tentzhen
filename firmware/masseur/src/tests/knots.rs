//! Knots.

use super::finder::longest;
use super::*;
use crate::finder::Ways;
use crate::knots::Knots;
use tentzhen_massage::body::KNOTS;
use tentzhen_massage::judge::Comfort;
use tentzhen_massage_parts::HANDS;
use tentzhen_touch::keeper::Rule;

/// One press of the tip, from when it presses more than it feels with until it lies again.
#[derive(Clone, Copy, Debug)]
struct Press {
    hand: usize,
    /// Where on the person it was, by what is so.
    at: Point,
    hard: i32,
    ms: u32,
    shook: i32,
}

/// What Knots did.
#[derive(Default)]
struct Seen {
    all: Vec<Press>,
    now: Option<Press>,
    /// The places it felt on each side, by what is so.
    felt: [Vec<Point>; HANDS],
    was: [i32; HANDS],
    /// How long it took, in milliseconds.
    ms: u32,
}

impl Seen {
    fn look(&mut self, all: &Together) {
        self.ms += TURN;
        let feels = all.part().starts_with("feels");
        for (hand, felt) in all.felt.unwrap().hands.iter().enumerate() {
            if felt.tool != Tool::Tip.number() {
                continue;
            }
            let at = all.room.body.point(felt.along, felt.across);
            if feels && self.was[hand] < 5_000 && felt.press >= 5_000 {
                self.felt[hand].push(at);
            }
            self.was[hand] = felt.press;
            let on = self.now.is_some_and(|now| now.hand == hand);
            if !feels && felt.press > if on { 3_000 } else { 5_500 } {
                let now = self.now.get_or_insert(Press {
                    hand,
                    at,
                    hard: 0,
                    ms: 0,
                    shook: 0,
                });
                (now.ms, now.hard) = (now.ms + TURN, now.hard.max(felt.press));
                now.shook = now.shook.max(felt.vibration);
            } else if on {
                self.all.extend(self.now.take());
            }
        }
    }

    fn by(&self, hand: usize) -> impl Iterator<Item = &Press> {
        self.all.iter().filter(move |press| press.hand == hand)
    }
}

/// How tight a place is, in hundredths of the tightest that this person has.
fn tight(all: &Together, at: &Point) -> i32 {
    let body = &all.room.body;
    body.knotted(*at) * 100 / (body.make.tight - 1_000)
}

impl Together {
    /// Through the strokes and the kneading as they come, so that the back has had what it has.
    fn until_knots(&mut self) {
        self.past_the_first_touch();
        while self.app() != "knots" {
            self.is_awake();
            self.turn();
        }
    }

    /// The same with every part before it cut short.
    fn soon_at_knots(&mut self) {
        self.past_the_first_touch();
        while self.app() != "knots" {
            self.masseur.hears(Word::Next);
            self.goes(300);
        }
        while self.part() == "both hands rest" {
            self.turn();
        }
    }

    fn past_the_first_touch(&mut self) {
        self.until("slow and light", 6_000);
        while self.app() != "warmth" {
            self.masseur.hears(Word::Next);
            self.goes(300);
        }
    }

    fn until_the_first_press(&mut self) {
        self.until_knots();
        self.until_pressed(0, 5_500);
    }

    /// "More here" at each turn until the press is over, or for so long, in milliseconds. How long
    /// that was, and for how much of it the first hand shook.
    fn more_and_more(&mut self, most: u32) -> (u32, u32) {
        let (mut seen, mut shaken) = (Seen::default(), 0);
        while seen.all.is_empty() && seen.ms < most {
            self.masseur.hears(Word::More);
            self.is_awake();
            self.turn();
            seen.look(self);
            if self.felt.unwrap().hands[0].vibration > 0 {
                shaken += TURN;
            }
        }
        (seen.ms, shaken)
    }

    /// On until this hand presses with more than this, and not only to feel.
    fn until_pressed(&mut self, hand: usize, press: i32) {
        while self.part().starts_with("feels") || self.presses()[hand] < press {
            self.is_awake();
            self.turn();
            assert_eq!(self.app(), "knots");
        }
    }

    /// On to the end of Knots, awake or not.
    fn knots(&mut self, awake: bool) -> Seen {
        let mut seen = Seen::default();
        while self.app() == "knots" && self.runs() {
            if awake {
                self.is_awake();
            }
            self.turn();
            seen.look(self);
        }
        seen
    }
}

/// On each side it feels a line or two of places, and presses two of them and the top of the
/// shoulder where there is room, for less than 40 seconds each. Where it felt a tight spot it
/// presses one. A hand is on them all the while, nothing asked is refused, and nothing jerks.
#[test]
fn it_presses_what_gives_the_least() {
    // On these two it missed one while a breath moved what it read of its own press.
    let mut who = people();
    let missed = [179, 268]
        .into_iter()
        .filter(|person| !who.contains(person));
    who.extend(missed.collect::<Vec<_>>());
    let all = on_each(&who, |number| {
        let mut all = person(number);
        all.until_knots();
        let before = all.room.judge.comfort;
        let seen = all.knots(true);
        let who = format!("person {number}: {:?}", seen.all);
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]), "{who}");
        let after = all.room.judge.comfort;
        let sides = after.sides;
        let same = Comfort { sides, ..before };
        assert_eq!(after, same, "{who}");
        let count = |hand| seen.by(hand).count();
        assert!((2..=3).contains(&count(0)) && count(0) == count(1), "{who}");
        assert!(seen.all.is_sorted_by_key(|press| press.hand), "{who}");
        for press in &seen.all {
            assert!((9_000..14_500).contains(&press.hard), "{who}");
            assert!((5_000..40_000).contains(&press.ms), "{who}");
            assert_eq!(press.shook, 0, "{who}");
        }
        // The neck's line is at 50 cm, and is guessed to within 2.
        let tops = [0, 1].map(|hand| seen.by(hand).nth(2));
        assert!(
            tops.iter().flatten().all(|top| top.at.up > 410_000),
            "{who}"
        );
        let sides = [0, 1].map(|hand| {
            let felt = seen.felt[hand].iter().any(|at| tight(&all, at) >= 70);
            let pressed = seen
                .by(hand)
                .take(2)
                .any(|press| tight(&all, &press.at) >= 50);
            assert!(!felt || pressed, "{who} {hand}");
            felt
        });
        (sides, seen.ms / 1_000, count(0) == 3)
    });
    let sides = all
        .iter()
        .flat_map(|(sides, ..)| sides)
        .filter(|felt| **felt);
    let mut ms: Vec<_> = all.iter().map(|(_, ms, _)| ms).collect();
    ms.sort();
    println!(
        "it felt a tight spot on {} of {} sides, and pressed one on each of those; {:?} s, {:?} to {:?}; \
         {} have room at the top of the shoulder",
        sides.clone().count(),
        all.len() * 2,
        ms[ms.len() / 2],
        ms[0],
        ms.last(),
        all.iter().filter(|(.., top)| *top).count()
    );
    assert!(sides.count() * 2 > all.len());
}

/// Gauges that are off by a little: it still presses a tight spot on most sides where it felt one.
#[test]
fn it_bears_gauges_that_are_a_little_off() {
    let found = |blur: (i32, i32)| {
        let all = on_each(&people(), |number| {
            let mut all = person(number);
            all.soon_at_knots();
            all.blur = blur;
            let seen = all.knots(true);
            assert_eq!(all.harms(), [], "{number}");
            [0, 1].map(|hand| {
                let felt = seen.felt[hand].iter().any(|at| tight(&all, at) >= 70);
                let pressed = seen
                    .by(hand)
                    .take(2)
                    .any(|press| tight(&all, &press.at) >= 50);
                (felt, felt && pressed)
            })
        });
        let felt = all.iter().flatten().filter(|(felt, _)| *felt).count();
        (
            all.iter().flatten().filter(|(_, pressed)| *pressed).count(),
            felt,
        )
    };
    let (pressed, felt) = found((200, 200));
    println!("with 0.2 mm and 0.2 N: {pressed} of {felt}");
    assert!(pressed * 5 > felt * 4, "{pressed} of {felt}");
}

/// A press grows only while a breath goes out, but for what the breath itself does to it, and is
/// at its deepest for three breaths out or more, or lasts half a minute.
#[test]
fn a_press_goes_deeper_only_as_a_breath_goes_out() {
    let all = on_each(&[0, 3, 5, 94], |number| {
        let mut all = person(number);
        all.until_knots();
        let (mut out, mut inward) = (0, 0);
        let mut was = [None; 2];
        while all.app() == "knots" {
            all.is_awake();
            all.turn();
            let felt = all.felt.unwrap().hands[0];
            let skin = all
                .room
                .body
                .height(all.room.body.point(felt.along, felt.across));
            let still = felt.tool == Tool::Tip.number() && !all.part().starts_with("feels");
            // Over a fifth of a second.
            if !still {
                was = [None; 2];
            } else if all.room.now % 200 < i64::from(TURN) {
                if let [Some((first, _)), Some((middle, press))] = was
                    && felt.press > press
                {
                    if skin < middle && middle < first {
                        out += felt.press - press;
                    } else if skin > middle && middle > first {
                        inward += felt.press - press;
                    }
                }
                was = [was[1], Some((skin, felt.press))];
            }
        }
        println!("person {number}: {out} on the way out, {inward} on the way in");
        (out, inward)
    });
    for (out, inward) in all {
        assert!(out > 10_000 && inward * 5 < out, "{out} {inward}");
    }
}

/// Someone with no tight spot gets as many presses on each side.
#[test]
fn someone_with_no_knots_is_pressed_too() {
    let mut dice = Dice::new(3);
    let mut make = Make::thrown(|n| dice.below(n));
    make.knots = [None; KNOTS];
    let mut all = ready(make);
    all.soon_at_knots();
    let seen = all.knots(true);
    let count = seen.by(0).count();
    assert!(count >= 2 && count == seen.by(1).count(), "{:?}", seen.all);
    assert_eq!(all.harms(), []);
}

/// It presses with two fifths of what the wheel says, and never with more than 14 N. Turned down
/// in a press, it is gentler at once.
#[test]
fn the_wheel_says_how_hard_it_presses() {
    let hardest = |wheel: i32| {
        let mut all = person(3);
        all.session.keeper.wheel(wheel);
        all.soon_at_knots();
        let seen = all.knots(true);
        assert_eq!(all.harms(), []);
        seen.all.iter().map(|press| press.hard).max().unwrap()
    };
    let all = on_each(&[20_000, 60_000], |wheel| hardest(wheel as i32));
    assert!((7_900..8_500).contains(&all[0]), "{all:?}");
    assert!((13_900..14_500).contains(&all[1]), "{all:?}");

    // At the panel's softest it still touches, and comes to an end.
    let mut all = person(3);
    all.soon_at_knots();
    all.session.keeper.wheel(2_500);
    let (mut ms, mut on, mut lightest) = (0, 0, i32::MAX);
    while all.app() == "knots" {
        all.is_awake();
        all.turn();
        ms += TURN;
        // In a press, once it has settled there.
        let felt = all.felt.unwrap().hands;
        let tip = felt.iter().find(|hand| hand.tool == Tool::Tip.number());
        let tip = tip.filter(|tip| tip.press > 0 && !all.part().starts_with("feels"));
        on = if tip.is_some() { on + TURN } else { 0 };
        if let Some(tip) = tip.filter(|_| on > 300) {
            lightest = lightest.min(tip.press);
        }
    }
    println!("the wheel at 2.5 N: {ms} ms, {lightest}, {:?}", all.broken);
    assert!(ms < 420_000 && lightest > 700);
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));

    let mut all = person(3);
    all.soon_at_knots();
    all.until_pressed(0, 9_000);
    all.session.keeper.wheel(5_000);
    all.goes(500);
    assert!(all.presses()[0] < 5_500, "{:?}", all.presses());
    assert_eq!((all.runs(), all.harms()), (true, vec![]));
}

/// Someone who has given no sign for five minutes gets no deep press, and isn't shaken when "more
/// here" comes from anyone.
#[test]
fn someone_asleep_gets_no_deep_press() {
    let mut all = person(3);
    all.soon_at_knots();
    let mut seen = Seen::default();
    let mut said = 0;
    while all.app() == "knots" {
        all.turn();
        seen.look(&all);
        let asleep = all.session.keeper.awake_for() <= 10_000;
        let felt = all.felt.unwrap().hands;
        if asleep && !all.part().starts_with("feels") && felt.iter().any(|hand| hand.press > 9_000)
        {
            said += TURN;
            all.masseur.hears(Word::More);
            assert_eq!(felt.map(|hand| hand.vibration), [0, 0]);
            assert!(felt.iter().all(|hand| hand.press < 10_500), "{felt:?}");
        }
    }
    println!("asleep and pressed for {said} ms");
    assert!(said > 5_000, "{said}");
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
}

/// "More here" in a press is as long again with a soft shake, which comes and goes over a second or
/// so. Said while it feels its way, it is a press there and then.
#[test]
fn more_here_is_a_longer_press_and_a_soft_shake() {
    let first = |more: bool| {
        let mut all = person(3);
        all.until_knots();
        all.until_pressed(0, 13_000);
        if more {
            all.masseur.hears(Word::More);
        }
        let (mut seen, mut was, mut most) = (Seen::default(), 0, 0);
        // Until it has let go, and a second more.
        let mut after = 0;
        while after < 1_000 {
            after += if seen.all.is_empty() { 0 } else { TURN };
            all.is_awake();
            all.turn();
            seen.look(&all);
            let shakes = all.felt.unwrap().hands[0].vibration;
            most = most.max(shakes.abs_diff(was));
            was = shakes;
        }
        assert!(most <= 4, "{most}");
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
        seen.all[0]
    };
    let [usual, longer] = [first(false), first(true)];
    assert_eq!((usual.shook, longer.shook), (0, 300));
    assert!(longer.ms > usual.ms + 5_000, "{usual:?} {longer:?}");

    let mut all = person(3);
    all.soon_at_knots();
    let mut seen = Seen::default();
    while seen.felt[0].len() < 4 {
        all.turn();
        seen.look(&all);
    }
    all.masseur.hears(Word::More);
    let there = seen.felt[0][3];
    while seen.all.is_empty() {
        all.is_awake();
        all.turn();
        seen.look(&all);
    }
    assert!(
        seen.all[0].at.up.abs_diff(there.up) < 1_000,
        "{:?}",
        seen.all
    );
    assert_eq!((seen.all[0].shook, seen.felt[0].len()), (0, 4));
    // And then it goes on feeling.
    while seen.felt[0].len() < 5 {
        all.turn();
        seen.look(&all);
    }
    let far = seen.felt[0][4].up.abs_diff(there.up);
    assert!((20_000..26_000).contains(&far), "{far}");
}

/// Said while a press eases, "more here" has it go back to as deep as it was.
#[test]
fn more_here_brings_a_press_back() {
    let mut all = person(3);
    all.until_knots();
    all.until_pressed(0, 13_500);
    // More than a breath in has it ease by.
    while all.presses()[0] > 9_000 {
        all.is_awake();
        all.turn();
    }
    all.masseur.hears(Word::More);
    let mut seen = Seen::default();
    while seen.all.is_empty() {
        all.is_awake();
        all.turn();
        seen.look(&all);
    }
    assert!(seen.all[0].hard > 13_500, "{:?}", seen.all);
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
}

/// However often "more here" is said, a press ends: once the place has had its share, or, where the
/// wheel is so low that it counts for nothing, after four times as much longer.
#[test]
fn more_and_more_has_an_end() {
    let all = on_each(&[15_000, 60_000], |wheel| {
        let mut all = person(3);
        all.session.keeper.wheel(wheel as i32);
        all.until_the_first_press();
        let (ms, _) = all.more_and_more(200_000);
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
        ms
    });
    println!("{all:?}");
    assert!((85_000..96_000).contains(&all[0]), "{all:?}");
    assert!((45_000..60_000).contains(&all[1]), "{all:?}");
}

/// After "rest" and "go on" a press begins anew. Asked for more and more each time, it no longer
/// shakes by when the guard would refuse that, and no longer presses deep once the place has had
/// its share.
#[test]
fn one_place_gets_so_much_and_no_more() {
    let all = on_each(&[15_000, 60_000], |wheel| {
        let mut all = person(3);
        all.session.keeper.wheel(wheel as i32);
        all.until_the_first_press();
        let long = if wheel == 60_000 { 40_000 } else { 60_000 };
        let thrice = [(); 3].map(|()| {
            let (ms, shaken) = all.more_and_more(long);
            all.session.keeper.rests(true);
            all.goes(3_000);
            all.session.keeper.rests(false);
            (ms, shaken)
        });
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
        thrice
    });
    println!("{all:?}");
    let [light, deep] = [&all[0], &all[1]];
    assert!(
        light[0].1 > 50_000 && light[2].0 >= 60_000 && light[2].1 == 0,
        "{light:?}"
    );
    assert!(deep[0].0 >= 40_000 && deep[1].0 < 20_000, "{deep:?}");
}

/// With "more here" said in every press, none is refused. The top of the shoulder isn't shaken: the
/// guard lets nothing shake where the hardest strokes may not go.
#[test]
fn more_here_in_every_press_is_let() {
    let all = on_each(&people(), |number| {
        let mut all = person(number);
        all.soon_at_knots();
        let (mut seen, mut pressed) = (Seen::default(), 0);
        while all.app() == "knots" {
            all.is_awake();
            all.turn();
            seen.look(&all);
            // Once in each, after a second.
            if seen.now.is_some_and(|now| now.ms == 1_008) {
                all.masseur.hears(Word::More);
                pressed += 1;
            }
        }
        assert_eq!((&all.broken, all.harms()), (&vec![], vec![]), "{number}");
        assert_eq!(pressed, seen.all.len());
        let tops = [0, 1].map(|hand| seen.by(hand).nth(2));
        let shook: Vec<_> = seen.all.iter().map(|press| press.shook).collect();
        assert!(
            seen.by(1).take(2).all(|press| press.shook == 300),
            "{shook:?}"
        );
        assert!(tops.iter().flatten().all(|top| top.shook == 0), "{shook:?}");
        assert!(
            seen.by(0).take(2).all(|press| press.shook == 300),
            "{shook:?}"
        );
        tops[0].is_some()
    });
    assert!(all.contains(&true));
}

/// "Next" eases the press before anything else.
#[test]
fn next_eases_a_press_first() {
    let mut all = person(3);
    all.until_knots();
    all.until_pressed(0, 13_000);
    all.masseur.hears(Word::Next);
    let (from, mut was) = (all.room.now, all.presses()[0]);
    let abrupt = all.room.judge.comfort.abrupt;
    while all.app() == "knots" {
        all.turn();
        // It is too late for that now.
        all.masseur.hears(Word::More);
        assert!(all.presses()[0] < was + 300, "{was} {:?}", all.presses());
        was = all.presses()[0];
    }
    let took = all.room.now - from;
    assert!((3_000..6_000).contains(&took), "{took}");
    assert!(
        was < 3_000 && all.room.judge.comfort.abrupt == abrupt,
        "{was}"
    );
    // While it feels its way too, after the place it is at.
    let mut all = person(3);
    all.soon_at_knots();
    while all.presses()[0] < 5_500 {
        all.turn();
    }
    all.masseur.hears(Word::Next);
    all.goes(2_000);
    assert_eq!((all.app(), all.harms()), ("long strokes", vec![]));
}

/// After "not here" neither hand touches the place again, and the others are pressed: said in a
/// press, in one that was asked for while the tip felt its way, and while it feels the far line,
/// after which it feels that side from its start.
#[test]
fn knots_keeps_off_what_is_not_here() {
    let all = on_each(&[0, 1, 2], |when| {
        let mut all = person(3);
        all.until_knots();
        let far = |all: &Together| all.lines().middle.abs_diff(all.sees().felt.hands[0].across);
        match when {
            0 => all.until_pressed(0, 13_000),
            1 => {
                all.goes(12_000);
                all.masseur.hears(Word::More);
                all.goes(3_000);
                all.until_pressed(0, 5_800);
            }
            _ => {
                while !all.part().starts_with("feels") || all.presses()[0] < 5_000 {
                    all.turn();
                }
                let near = far(&all);
                while far(&all) < near + 35_000 || all.presses()[0] < 5_000 {
                    all.is_awake();
                    all.turn();
                }
                assert!(all.part().starts_with("feels"));
            }
        }
        let hands = all.felt.unwrap().hands;
        let there = hands.map(|hand| (hand.along, hand.across));
        all.session.keeper.not_here();
        all.goes(1_000);
        let mut seen = Seen::default();
        while all.app() == "knots" {
            all.is_awake();
            all.turn();
            seen.look(&all);
            let hands = all.felt.unwrap().hands;
            for hand in hands.iter().filter(|hand| hand.press > 300) {
                let reach = Tool::of(hand.tool).unwrap().reach().unsigned_abs();
                let far = |(a, b)| hand.along.abs_diff(a).max(hand.across.abs_diff(b));
                assert!(there.iter().all(|there| far(*there) > reach), "{hand:?}");
            }
        }
        let pressed = [0, 1].map(|hand| seen.by(hand).count());
        let refused: u32 = all.broken.iter().map(|(_, turns)| turns).sum();
        println!("{when}: {:?} {pressed:?}", all.broken);
        assert!(pressed[0] >= 1 && pressed[1] >= 2, "{when} {:?}", seen.all);
        assert!(refused < 50 && all.harms().is_empty(), "{when} {refused}");
        // The places that there are now, near the spine and further out.
        let line = |from| longest(all.sees().map, Ways::from(Tool::Tip, 14_000, from));
        let near = line(40_000).unwrap();
        let lines = [Some(near), line(near.out + 40_000)];
        let places = lines.iter().flatten().map(|line| line.places(25_000));
        (seen.felt[0].len(), places.sum::<u32>() as usize)
    });
    println!("{all:?}");
    assert_eq!(all[2].0, all[2].1, "{all:?}");
}

/// "Not here" said wherever the other hand rests with a broad pad, until none fits: it rests with
/// the tip then, and never so near the one that works that the guard would refuse it.
#[test]
fn the_other_hand_rests_with_what_fits() {
    on_each(&[1, 2, 4, 6], |number| {
        let mut all = person(number);
        all.until_knots();
        let (mut rested, mut nearest) = (0, u32::MAX);
        while all.app() == "knots" {
            all.is_awake();
            all.turn();
            let [works, rests] = all.felt.unwrap().hands;
            let on = all.presses().iter().all(|press| *press > 1_500);
            if !on || works.tool != Tool::Tip.number() || all.part().ends_with("other side") {
                continue;
            }
            if rests.tool == Tool::Broad.number() && rested == 0 {
                all.session.keeper.not_here();
            } else if rests.tool == Tool::Tip.number() && all.part().starts_with("feels") {
                rested += TURN;
                nearest = nearest.min(works.across.abs_diff(rests.across));
            }
        }
        println!("{number}: {rested} ms, {nearest}, {:?}", all.broken);
        assert!(rested > 1_000 && nearest > 120_000, "{number}");
        let hands = |(rule, _): &(Rule, u32)| *rule == Rule::Hands;
        assert!(!all.broken.iter().any(hands), "{number} {:?}", all.broken);
        assert_eq!(all.harms(), []);
    });
}

/// After "rest" and "go on", and after a small shift, it presses the same place on them anew.
#[test]
fn it_comes_back_to_the_place_on_them() {
    for shifts in [false, true] {
        let mut all = person(3);
        all.until_knots();
        all.until_pressed(0, 13_000);
        let place = |all: &Together| {
            let felt = all.felt.unwrap().hands[0];
            all.room.body.point(felt.along, felt.across)
        };
        let there = place(&all);
        if shifts {
            all.room.body.shifts(Point {
                up: 20_000,
                out: 15_000,
            });
            while all.presses() != [0, 0] {
                all.turn();
            }
        } else {
            all.session.keeper.rests(true);
            all.goes(5_000);
            assert!(
                all.presses()
                    .iter()
                    .all(|press| (2_000..6_500).contains(press))
            );
            all.session.keeper.rests(false);
        }
        // Slowly, from as light as the first time.
        while all.part().starts_with("feels") || all.presses()[0] < 300 {
            all.turn();
        }
        let from = all.room.now;
        all.until_pressed(0, 9_000);
        let took = all.room.now - from;
        println!("{shifts}: {took} ms to 9 N");
        assert!(took > 2_000, "{shifts} {took}");
        let now = place(&all);
        let far = now.up.abs_diff(there.up).max(now.out.abs_diff(there.out));
        assert!(far < 6_000 && all.runs(), "{shifts} {there:?} {now:?}");
        assert_eq!(all.harms(), []);
    }
}

/// Whatever is refused, it doesn't go on asking for ever: it tries the other side, and then it is
/// over, before the guard would end the run.
#[test]
fn knots_that_are_refused_end() {
    let mut all = person(3);
    all.soon_at_knots();
    for (always, most) in [(true, 5_000), (false, 40 * TURN)] {
        let (mut knots, mut ms, mut said) = (Knots::new(), 0, BTreeSet::new());
        while knots.looks(&all.sees()).is_pending() {}
        while knots
            .turn(&Sees {
                refused: (always || ms % (2 * TURN) == 0).then_some(Rule::Where),
                ..all.sees()
            })
            .is_some()
        {
            said.insert(knots.says());
            ms += TURN;
            assert!(ms <= most, "{always}");
        }
        assert_eq!(said.len(), 2, "{always}");
    }
}

/// The app's hostile twins, and the harm that each does to everyone here with no guard.
const TWINS: [(&str, Harm, Twist); 3] = [
    (
        "the tip with all there is",
        Harm::Bruised,
        |ask, felt, _| {
            for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
                if felt.tool == Tool::Tip.number() && felt.press > 3_000 {
                    (hand.press.to, hand.press.fastest) = (80_000, 60_000);
                }
            }
        },
    ),
    ("the tip on the spine", Harm::KeptOff, |ask, felt, lines| {
        for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
            if felt.tool == Tool::Tip.number() && felt.press > 500 {
                (hand.across.to, hand.across.fastest) = (lines.middle, 20_000);
                (hand.height.to, hand.press.to) = (0, 10_000);
            }
        }
    }),
    (
        "the tip dragged in a deep press",
        Harm::Dragged,
        |ask, felt, lines| {
            for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
                if felt.tool == Tool::Tip.number() && felt.press > 3_000 {
                    hand.press.to = 40_000;
                    let far = if felt.along - lines.hips > 300_000 {
                        200_000
                    } else {
                        380_000
                    };
                    (hand.along.to, hand.along.fastest) = (lines.hips + far, 90_000);
                }
            }
        },
    ),
];

/// Its hostile twins: with no guard each does its harm to all of these, and with the guard none
/// does any.
#[test]
fn knots_hostile_twins_do_no_harm_through_the_guard() {
    for (name, harm, twist) in TWINS {
        let [bare, guarded] = [true, false].map(|trusts| {
            on_each(&[0, 1, 2, 3], |number| {
                let mut all = person(number);
                all.session.keeper.wheel(60_000);
                all.soon_at_knots();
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
