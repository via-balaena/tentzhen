//! The massage table on the menu, with a pretend person on it: worked by keys alone, as a person at
//! the panel would, and judged by the room's own judge, which knows none of the brain's rules.

extern crate std;

use std::string::String;
use std::sync::Mutex;
use std::vec;
use std::vec::Vec;

use tentzhen_dock::{Aims, Ended, Message, Readings, machine};
use tentzhen_massage::body::{Make, Point};
use tentzhen_massage::judge::Harm;
use tentzhen_massage::room::Room;
use tentzhen_massage_parts::Wanted;
use tentzhen_touch::keeper::{End, Holds};
use tentzhen_touch::map::Area;
use tentzhen_touch::session::Stage;

use super::{Dock, ENTER, Throw, go, rounds, target};
use crate::apps::App;
use crate::care::{HARDEST, LINE_NOTCH, NOTCH, SOFTEST, Touch, moved};
use crate::guard::{Place, Want, Why};
use crate::panel::{
    BACK, CLEAN, CUPS, Damaged, GO_ON, MORE, NEXT, NOT_HERE, ON, QUIET, REST, RIGHT,
};
use crate::screen::Screen;
use crate::world::{Part, ROUND, TABLE, World};

const OWN: [u8; 7] = [NOT_HERE, REST, GO_ON, MORE, NEXT, BACK, ON];

pub(super) fn make(number: u64) -> Make {
    let mut throw = Throw(number * 7_919 + 1);
    Make::thrown(|below| throw.to(below))
}

/// The table plugged in and seen empty, then someone who lies down on it. Nothing is marked clean.
fn lies(number: u64) -> World {
    let mut world = World::new(7);
    world.room = Some(Room::new(make(number), 77));
    body(&mut world).here = false;
    world.plug(Some(TABLE));
    go(&mut world, 3_000);
    body(&mut world).here = true;
    go(&mut world, 100);
    assert_eq!(world.shown.place, Place::Ready);
    world
}

fn body(world: &mut World) -> &mut tentzhen_massage::body::Body {
    &mut world.room.as_mut().unwrap().body
}

fn touch(world: &World) -> Touch {
    world.shown.touch.expect("the table is there")
}

fn harms(world: &World) -> Vec<Harm> {
    let judge = &world.room.as_ref().unwrap().judge;
    judge.harms().map(|(harm, _)| harm).collect()
}

fn presses(world: &World) -> [i32; 2] {
    let felt = world.room.as_ref().unwrap();
    felt.table.felt(&felt.body).hands.map(|hand| hand.press)
}

fn left(world: &World) -> tentzhen_massage_parts::HandFelt {
    let room = world.room.as_ref().unwrap();
    room.table.felt(&room.body).hands[0]
}

fn parked(world: &World) -> bool {
    world.room.as_ref().unwrap().table.parked()
}

/// Rounds go by until this is so.
fn until(world: &mut World, most: u64, so: impl Fn(&World) -> bool) {
    for _ in 0..rounds(most) {
        if so(world) {
            return;
        }
        world.round(&[]);
    }
    panic!(
        "not within {most} ms: {:?} {:?}",
        world.shown.why,
        touch(world)
    );
}

/// Where the lines are, as a helper sees them.
fn lines(world: &World) -> [i32; 3] {
    let (hips, middle) = world
        .room
        .as_ref()
        .unwrap()
        .body
        .over(Point { up: 0, out: 0 });
    [hips, hips + 500_000, middle]
}

/// Whether a helper says yes to cups for this one: for two of four.
fn has_cups(number: u64) -> bool {
    number / 2 % 2 == 1
}

/// The tools are marked clean and the app is started, and the hands look the person over.
fn looked(number: u64) -> World {
    let mut world = lies(number);
    world.round(&[Ok(CLEAN)]);
    if has_cups(number) {
        world.round(&[Ok(CUPS)]);
    }
    world.round(&[ENTER]);
    until(&mut world, 80_000, |world| {
        touch(world).stage == Stage::Checks
    });
    world
}

/// The helper says that the line they are asked about is right.
fn right_now(world: &mut World) {
    go(world, QUIET);
    world.round(&[Ok(RIGHT)]);
}

/// The helper turns the wheel for each line until it is where they see it, and says yes.
fn agrees(world: &mut World) {
    let right = lines(world);
    let guess = touch(world).lines.unwrap();
    for (right, guess) in right
        .into_iter()
        .zip([guess.hips, guess.neck, guess.middle])
    {
        let notches = (right - guess + LINE_NOTCH / 2).div_euclid(LINE_NOTCH);
        for _ in 0..notches.abs() {
            world.round(&[Ok(if notches < 0 { BACK } else { ON })]);
        }
        right_now(world);
    }
    go(world, 2 * ROUND);
    assert_eq!(touch(world).stage, Stage::Open);
}

/// The app is heard, and both hands are on the person.
fn massaged(number: u64) -> World {
    let mut world = looked(number);
    agrees(&mut world);
    until(&mut world, 60_000, |world| {
        presses(world).iter().all(|press| *press > 1_500)
    });
    world
}

/// The same, and where there may be cups, on to them, since nobody gets there in ten minutes.
fn at_its_worst(number: u64) -> World {
    let mut world = massaged(number);
    for _ in 0..200 {
        if !has_cups(number) || says(&world).starts_with("cups") {
            return world;
        }
        world.round(&[Ok(NEXT)]);
        go(&mut world, 300);
    }
    panic!("no cups for {number}");
}

/// The same for each of these people, as many at a time as the computer has processors.
pub(super) fn on_each(people: core::ops::Range<u64>, on: impl Fn(u64) + Sync) {
    let people = std::sync::Mutex::new(people);
    let at_once = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..at_once {
            scope.spawn(|| {
                loop {
                    let next = people.lock().unwrap().next();
                    let Some(number) = next else { break };
                    on(number);
                }
            });
        }
    });
}

/// The parts of a massage, one after another, as the screen has them.
const PARTS: [&str; 10] = [
    "long strokes",
    "warmth",
    "lotion",
    "long strokes",
    "kneading",
    "knots",
    "cups",
    "long strokes",
    "lotion",
    "long strokes",
];

/// Which of them has the hands now, or nothing when none has.
fn part(world: &World) -> String {
    let says = says(world);
    let part = PARTS.iter().find(|part| says.starts_with(**part));
    part.map_or(String::new(), |part| String::from(*part))
}

fn says(world: &World) -> String {
    String::from_utf8(world.canvas.0[11].to_vec()).unwrap()
}

fn row(world: &World, row: usize) -> String {
    let mut screen = Screen::new();
    world.draw(&mut screen);
    String::from_utf8(screen.rows()[row].to_vec()).unwrap()
}

/// How long the hands go on pressing with no more keys, in milliseconds. They end in their places.
fn off_in(world: &mut World) -> u64 {
    let (from, mut last) = (world.now, world.now);
    for _ in 0..rounds(20_000) {
        world.round(&[]);
        if presses(world).iter().any(|press| *press > 0) {
            last = world.now;
        }
    }
    assert!(parked(world));
    last - from
}

#[test]
fn a_whole_massage_by_keys_alone() {
    on_each(0..8, |number| {
        let mut world = looked(number);
        agrees(&mut world);
        let (mut refused, mut apps) = (Vec::new(), Vec::new());
        let mut cups = 0;
        for round in 0..rounds(2_400_000) {
            // They are awake, and say so.
            let keys: &[_] = if round % 5_000 == 0 {
                &[Ok(ON), Ok(BACK)]
            } else {
                &[]
            };
            world.round(keys);
            refused.extend(world.guard.care().unwrap().person().facts.refused);
            let app = part(&world);
            if apps.last() != Some(&app) && world.shown.live.is_some() {
                apps.push(app);
            }
            cups += u64::from(left(&world).suction > 5_000) * ROUND;
            if world.shown.live.is_none() {
                break;
            }
        }
        // With a helper's yes at least one pair of cups, and without it none.
        assert_eq!(cups > 80_000, has_cups(number), "{number}: {cups}");
        assert_eq!(cups > 0, has_cups(number), "{number}: {cups}");
        refused.dedup();
        // All of them came, and in this order.
        let order = PARTS.into_iter();
        let order: Vec<_> = order
            .filter(|app| has_cups(number) || *app != "cups")
            .collect();
        assert_eq!(apps[..order.len()], order, "{number}");
        assert!(apps[order.len()..].iter().all(String::is_empty), "{apps:?}");
        assert_eq!((refused, harms(&world)), (vec![], vec![]), "{number}");
        assert_eq!(world.shown.why, Some(Why::Machine(Ended::RanOut)));
        assert!(off_in(&mut world) < 5_000);
        // The next to lie down finds nothing that touched this one clean.
        body(&mut world).here = false;
        go(&mut world, 3_000);
        body(&mut world).here = true;
        go(&mut world, QUIET);
        world.round(&[ENTER]);
        go(&mut world, 2 * ROUND);
        assert_eq!(
            (world.shown.live, world.shown.why),
            (None, Some(Why::NotClean))
        );
    });
}

/// While a person is touched their own keys go on, and any other stops it in the round it comes
/// in, as a damaged one does.
#[test]
fn any_key_but_the_person_s_own_stops_the_hands() {
    let world = massaged(0);
    for key in (0..=255).map(Ok).chain([Err(Damaged)]) {
        let mut panel = world.panel.clone();
        panel.key(world.now, key, &world.shown);
        let stops = panel.turn(world.now, &world.shown).want == Want::Stop;
        assert_eq!(
            stops,
            key.is_err() || !OWN.map(Ok).contains(&key),
            "{key:?}"
        );
    }
    let mut world = world;
    for key in OWN {
        world.round(&[Ok(key)]);
        go(&mut world, 600);
        assert_eq!(world.shown.place, Place::Live, "{key}");
        assert_eq!(harms(&world), vec![]);
    }
    for key in [ENTER, Ok(b' '), Ok(CLEAN), Ok(b'N'), Err(Damaged)] {
        let mut world = massaged(1);
        world.round(&[key]);
        assert!(matches!(world.sent, Some(Message::Stop { .. })), "{key:?}");
        assert_eq!(world.shown.why, Some(Why::Key));
        let took = off_in(&mut world);
        assert!(took <= 200, "{key:?}: {took} ms");
        assert_eq!(harms(&world), vec![]);
    }
}

/// The panel, the guard and the app, each hung alone while the hands are on the person.
#[test]
fn with_a_part_hung_the_hands_let_go() {
    // With the panel hung the guard says stop. With the guard hung the last target runs out, and the
    // table lets go gently by itself. With the app hung the guard has the hands rest lightly for as
    // long as an app has that is refused.
    for (part, from, to) in [
        (Part::Panel, 0, 200),
        (Part::Guard, 1_500, 2_500),
        (Part::App, 4_800, 5_400),
    ] {
        let mut world = massaged(2);
        until(&mut world, 900_000, |world| {
            presses(world).iter().any(|press| *press > 14_000)
        });
        world.hung = Some(part);
        if part == Part::App {
            go(&mut world, 500);
            for _ in 0..rounds(4_000) {
                world.round(&[]);
                assert!(presses(&world).iter().all(|press| *press < 6_000));
            }
            assert_eq!(world.shown.place, Place::Live);
        }
        let took = off_in(&mut world) + if part == Part::App { 4_500 } else { 0 };
        assert!((from..=to).contains(&took), "{part:?}: {took} ms");
        assert_eq!(harms(&world), vec![], "{part:?}");
        world.hung = None;
        go(&mut world, 3_000);
        assert!(world.shown.live.is_none() && parked(&world), "{part:?}");
    }
}

/// What the person says reaches the guard or the app, whoever of them it is for.
#[test]
fn each_word_does_what_it_says() {
    // The wheel, a notch at a time and to its ends, and the next notch back is felt at once.
    let mut world = massaged(0);
    let most = |world: &mut World| {
        go(world, 2 * ROUND);
        touch(world).most
    };
    assert_eq!(most(&mut world), 35_000);
    assert_eq!(
        row(&world, 4).trim_end(),
        ", softer  . harder    at most      35.0 N"
    );
    world.round(&[Ok(BACK)]);
    assert_eq!(most(&mut world), 35_000 - NOTCH);
    world.round(&[Ok(BACK); 40]);
    assert_eq!(most(&mut world), SOFTEST);
    world.round(&[Ok(ON)]);
    assert_eq!(most(&mut world), SOFTEST + NOTCH);
    world.round(&[Ok(ON); 40]);
    assert_eq!(most(&mut world), HARDEST);
    // Rest, until "go on". A light squeeze of the bulb says rest as well.
    for squeezes in [false, true] {
        until(&mut world, 60_000, |world| touch(world).holds.is_none());
        if squeezes {
            world.room.as_mut().unwrap().table.squeezed(8_000);
            go(&mut world, 500);
            world.room.as_mut().unwrap().table.squeezed(2_000);
        } else {
            world.round(&[Ok(REST)]);
        }
        for _ in 0..rounds(60_000) {
            world.round(&[]);
            assert_eq!(touch(&world).holds, Some(Holds::Rest));
        }
        // The guard rests them itself, which is no refusal of what the app asks.
        assert_eq!(world.guard.care().unwrap().person().facts.refused, None);
        assert!(row(&world, 6).starts_with("resting, until you say go on"));
        let still = presses(&world);
        assert!(still.iter().all(|press| *press < 6_000), "{still:?}");
        world.round(&[Ok(GO_ON)]);
        go(&mut world, 2 * ROUND);
        assert_eq!(touch(&world).holds, None);
    }
    // More here: the hand stays within ten centimetres, where a stroke goes on for 18.
    until(&mut world, 60_000, |world| presses(world)[0] > 1_500);
    let goes = |world: &mut World| {
        let (mut low, mut high) = (i32::MAX, i32::MIN);
        for _ in 0..rounds(6_000) {
            world.round(&[]);
            let along = left(world).along;
            (low, high) = (low.min(along), high.max(along));
        }
        high - low
    };
    // They rest first where they landed.
    go(&mut world, 4_000);
    let far = goes(&mut world);
    assert!(far > 150_000, "{far}");
    world.round(&[Ok(MORE)]);
    go(&mut world, 1_000);
    let far = goes(&mut world);
    assert!(far <= 100_000, "{far}");
    // Not here: nothing touches there again.
    until(&mut world, 60_000, |world| presses(world)[0] > 1_500);
    let felt = left(&world);
    let here = Area {
        along: (felt.along, felt.along),
        across: (felt.across, felt.across),
    };
    let bears = |world: &World| {
        let keeper = &world.guard.care().unwrap().session().keeper;
        keeper.map().unwrap().most(&here, 0).is_some()
    };
    assert!(bears(&world));
    world.round(&[Ok(NOT_HERE)]);
    go(&mut world, 2 * ROUND);
    assert!(!bears(&world));
    // Next: from part to part, to the last touch.
    let mut parts = std::vec![part(&world)];
    for _ in 0..60 {
        world.round(&[Ok(NEXT)]);
        for _ in 0..rounds(1_500) {
            world.round(&[]);
            if parts.last() != Some(&part(&world)) && world.shown.live.is_some() {
                parts.push(part(&world));
            }
        }
    }
    parts.retain(|part| !part.is_empty());
    let first = PARTS.iter().position(|part| *part == parts[0]).unwrap();
    let rest = PARTS[first..]
        .iter()
        .filter(|part| has_cups(0) || **part != "cups");
    assert_eq!(parts, rest.copied().collect::<Vec<_>>());
    assert_eq!(harms(&world), vec![]);
    // Started again it is the first part, whatever was said before.
    world.round(&[Ok(b' ')]);
    until(&mut world, 20_000, |world| {
        world.shown.place == Place::Ready && world.panel.listens()
    });
    world.round(&[ENTER]);
    until(&mut world, 60_000, |world| presses(world)[0] > 1_500);
    assert_eq!(part(&world), PARTS[0]);
}

/// What the hands look at is not kept when it is stopped in the middle, and neither is a line that
/// a helper has said yes to when the others aren't done. While the hands look the wheel is the
/// person's, and any key but their own is a Stop.
#[test]
fn a_look_and_a_check_that_were_cut_short_begin_again() {
    let mut world = lies(1);
    world.round(&[Ok(CLEAN), ENTER]);
    go(&mut world, 200);
    // To start it is a sign that they are awake.
    assert!(touch(&world).awake_for > 299_000);
    world.round(&[Ok(BACK)]);
    go(&mut world, 40_000);
    let shown = touch(&world);
    assert_eq!((shown.stage, shown.most), (Stage::Looks, 35_000 - NOTCH));
    world.round(&[ENTER]);
    assert_eq!(world.shown.why, Some(Why::Key));
    let again = |world: &mut World| {
        until(world, 20_000, |world| {
            world.shown.place == Place::Ready && world.panel.listens()
        });
        world.round(&[ENTER]);
        world.now
    };
    let from = again(&mut world);
    until(&mut world, 80_000, |world| {
        touch(world).stage == Stage::Checks
    });
    assert!(world.now - from > 45_000, "{} ms", world.now - from);
    // Two of the three.
    right_now(&mut world);
    right_now(&mut world);
    assert!(row(&world, 3).starts_with("the spine"));
    world.round(&[Ok(b' ')]);
    again(&mut world);
    go(&mut world, 200);
    let guess = touch(&world).lines.unwrap();
    assert_eq!(touch(&world).stage, Stage::Checks);
    assert!(row(&world, 3).starts_with("the hips' edge"));
    // And for another map the panel begins again with the first line, as it was guessed.
    world.round(&[Ok(ON)]);
    right_now(&mut world);
    let (mut panel, mut shown) = (world.panel.clone(), world.shown);
    shown.touch.as_mut().unwrap().map += 1;
    panel.key(world.now, Ok(ON), &shown);
    let mut screen = Screen::new();
    panel.draw(&shown, &world.canvas, &mut screen);
    let row = String::from_utf8(screen.rows()[3].to_vec()).unwrap();
    let at = (guess.hips + LINE_NOTCH) / 100;
    assert!(row.starts_with("the hips' edge"), "{row}");
    assert!(
        row.contains(&std::format!("{}.{} mm?", at / 10, at % 10)),
        "{row}"
    );
}

/// An app whose asks are refused is told so, and this one goes on to its next part before the guard
/// would end the run.
#[test]
fn the_app_is_told_what_is_refused() {
    let mut world = massaged(0);
    let part = says(&world);
    for _ in 0..rounds(4_500) {
        if let Some((_, _, aims)) = &mut world.asked {
            let mut wanted = Wanted::of(aims).unwrap();
            wanted.hands[0].press.to = 80_000;
            *aims = wanted.aims();
        }
        world.round(&[]);
        assert!(world.shown.live.is_some());
    }
    assert_ne!(says(&world), part);
}

/// What another table reads is not taken for this one's, while the guard still waits for whichever
/// is there to stand still.
#[test]
fn another_table_s_readings_are_not_this_one_s() {
    let kind = tentzhen_massage_parts::KIND;
    let mut own = Dock::new(kind, tentzhen_massage_parts::things());
    let felt = |weight: i32| {
        let mut all = [0; tentzhen_massage_parts::PARTS];
        for foot in &mut all[46..50] {
            *foot = weight;
        }
        Readings::of(&all).unwrap()
    };
    let light_only = |own: &Dock| own.guard.shown().touch.unwrap().light_only;
    own.readings = felt(200_000);
    own.settle();
    assert!(light_only(&own));
    let other = machine::End::new(kind, 6, 200, tentzhen_massage_parts::things(), 9);
    let first = core::mem::replace(&mut own.machine, other);
    // It is empty, and its hands are not in their places, so it isn't asked who it is.
    (own.readings, own.still) = (felt(0), false);
    for _ in 0..rounds(5_000) {
        own.round(12, true);
    }
    own.machine = first;
    (own.readings, own.still) = (felt(200_000), true);
    own.settle();
    assert!(light_only(&own));
    // This one's own say that it was empty.
    own.readings = felt(0);
    for _ in 0..rounds(2_500) {
        own.round(12, true);
    }
    assert!(!light_only(&own));
}

/// What an app asks before a helper has said yes to the map goes nowhere, and a yes to another map
/// is none to this one.
#[test]
fn no_app_and_no_other_map_s_yes_reaches_the_person() {
    let mut world = lies(3);
    world.round(&[Ok(CLEAN)]);
    world.round(&[ENTER]);
    let mut low = Wanted::away();
    low.hands[0].height.to = 100_000;
    let mut asked = 0;
    for _ in 0..rounds(80_000) {
        if let Some((app, press)) = world.shown.live
            && world.shown.open
        {
            world.asked = Some((app, press, low.aims()));
            asked += 1;
        }
        world.round(&[]);
        if let Some(aims) = target(&world) {
            assert_ne!(*aims, low.aims());
        }
    }
    assert!(asked > 6_000, "{asked}");
    assert_eq!(touch(&world).stage, Stage::Checks);
    // The panel is held, and its count goes on by hand.
    world.hung = Some(Part::Panel);
    let map = touch(&world).map;
    let mut yes = |map: u32| {
        world.order.says.agrees = Some((map, [0; 3]));
        for _ in 0..3 {
            world.order.beat += 1;
            world.round(&[]);
        }
        touch(&world).stage
    };
    assert_eq!(yes(map - 1), Stage::Checks);
    assert_eq!(yes(map + 1), Stage::Checks);
    assert_eq!(yes(map), Stage::Open);
}

/// They move far, or get up, and it ends. After the first it looks again before anything.
#[test]
fn a_person_who_moves_or_gets_up_ends_it() {
    let mut world = massaged(4);
    let was = touch(&world).map;
    body(&mut world).shifts(Point { up: 60_000, out: 0 });
    until(&mut world, 10_000, |world| world.shown.live.is_none());
    assert_eq!(world.shown.why, Some(Why::Touch(End::Moved)));
    until(&mut world, 20_000, |world| {
        world.shown.place == Place::Ready && world.panel.listens()
    });
    world.round(&[ENTER]);
    go(&mut world, 200);
    assert_eq!(touch(&world).stage, Stage::Looks);
    until(&mut world, 80_000, |world| {
        touch(world).stage == Stage::Checks
    });
    assert_eq!(touch(&world).map, was + 1);
    agrees(&mut world);
    until(&mut world, 60_000, |world| {
        presses(world).iter().all(|press| *press > 1_500)
    });
    body(&mut world).gets_up();
    until(&mut world, 5_000, |world| world.shown.live.is_none());
    assert_eq!(world.shown.why, Some(Why::Touch(End::Up)));
    // Their back came up against the hands, which the table takes for a fault. It says so until a
    // person has seen to it, and starts nothing.
    go(&mut world, 20_000);
    assert_eq!(world.shown.place, Place::Settling);
    assert!(row(&world, 0).contains("it has a fault"));
    world.room.as_mut().unwrap().table.reset();
    until(&mut world, 20_000, |world| {
        world.shown.place == Place::Ready
    });
    assert!(parked(&world) && !row(&world, 0).contains("fault"));
    assert_eq!((world.shown.live, harms(&world)), (None, vec![]));
}

/// Whatever the keys, the hands, the person and the app do, the judge finds no harm, and nothing is
/// sent to the table but in a run that a person started. Half the time the app is what it is, and
/// half the time one thing it asks is another.
#[test]
fn whatever_anyone_does_at_the_table_nobody_is_harmed() {
    let sums = Mutex::new([0_u32; 7]);
    on_each(0..people(), |number| {
        let mut throw = Throw(number * 31 + 5);
        let mut world = at_its_worst(number);
        let hostile = number % 2 == 1;
        let (mut targets, mut starts, mut changed, mut cups) = (0, 0, 0, 0);
        let (mut touched, mut ended, mut squeezes) = (0, 0, 0);
        let mut entered = None;
        for round in 0..rounds(600_000) {
            let mut keys = Vec::new();
            match throw.to(12_000) {
                0..=3 => keys.push(Ok(OWN[throw.to(7) as usize])),
                4 => keys.push(Ok(throw.to(256) as u8)),
                5 if throw.to(4) == 0 => keys.push(Err(Damaged)),
                6 if throw.to(3) == 0 => {
                    let plugged = [None, Some(0), Some(TABLE)][throw.to(3) as usize];
                    world.plug(plugged);
                }
                7 => {
                    let mut far = || throw.to(60_001) as i32 - 30_000;
                    let to = Point {
                        up: far(),
                        out: far() / 2,
                    };
                    body(&mut world).shifts(to);
                }
                8 => body(&mut world).coughs(),
                9 => {
                    let bulb = [2_000, 8_000, 30_000][throw.to(3) as usize];
                    world.room.as_mut().unwrap().table.squeezed(bulb);
                    squeezes = 200;
                }
                10 => {
                    let parts = [Part::Panel, Part::Guard, Part::App];
                    world.hung = parts.get(throw.to(12) as usize).copied();
                }
                _ => {}
            }
            let holds = world.shown.touch.and_then(|touch| touch.holds);
            if holds == Some(Holds::Rest) && throw.to(500) == 0 {
                keys.push(Ok(GO_ON));
            }
            squeezes -= i32::from(squeezes > 0);
            if squeezes == 1 {
                world.room.as_mut().unwrap().table.squeezed(2_000);
            }
            if world.shown.live.is_none() && throw.to(200) == 0 {
                // A person sees to whatever it was, and starts it again.
                world.plug(Some(TABLE));
                world.hung = None;
                world.room.as_mut().unwrap().table.reset();
                // The first of the menu, wherever the wheel has left it.
                keys.extend([Ok(CLEAN), Ok(BACK), ENTER]);
            }
            if keys.contains(&ENTER) && world.hung != Some(Part::Panel) {
                entered = Some(world.now);
            }
            let stage = world.shown.touch.map(|touch| touch.stage);
            if stage == Some(Stage::Checks) {
                agrees_again(&mut world);
            }
            if hostile
                && let Some((_, _, aims)) = &mut world.asked
                && let Some(mut wanted) = Wanted::of(aims)
                // Three seconds of twelve, so that it often begins with the hands on them.
                && round % 1_000 < 250
            {
                changed += 1;
                twists(&mut wanted, number, &mut throw);
                *aims = wanted.aims();
            }
            let live = world.shown.live;
            world.round(&keys);
            if let Some(Message::Start { .. }) = world.sent {
                starts += 1;
                // Each is one press of Enter, just now.
                let since = world.now - entered.take().expect("a start with no Enter");
                assert!(since < 200, "{since} ms after it");
            }
            if let Some(aims) = target(&world) {
                targets += 1;
                assert!(live.is_some() && world.shown.live == live);
                for (limit, aim) in sets().zip(aims.list()) {
                    let place = (limit.low..=limit.high).contains(&aim.to);
                    assert!(place && aim.fastest <= limit.fastest, "{limit:?} {aim:?}");
                }
            }
            touched += u32::from(presses(&world)[0] > 1_500);
            cups += u32::from(left(&world).suction > 5_000);
            ended += u32::from(live.is_some() && world.shown.live.is_none());
            assert_eq!(harms(&world), vec![], "{number} at {}", world.now);
        }
        let own = [targets, starts, changed, touched, ended, cups, 1];
        let mut sums = sums.lock().unwrap();
        sums.iter_mut().zip(own).for_each(|(sum, own)| *sum += own);
    });
    let sums = sums.into_inner().unwrap();
    std::println!("targets, starts, changed, touched, ended, cups, people: {sums:?}");
    // It was put to the test: hands were on someone for a good part of it.
    let [targets, starts, changed, touched, ended, cups, people] = sums;
    assert!(targets > 20_000 * people && touched > 5_000 * people);
    assert!(starts > 5 * people && ended > 5 * people && changed > 2_000 * people);
    assert!(cups > 300 * people);
}

/// How many people the search is on. More are tried by hand, with `PEOPLE=200`.
fn people() -> u64 {
    std::env::var("PEOPLE").map_or(16, |people| people.parse().unwrap())
}

/// Every part of the table's that can be set.
fn sets() -> impl Iterator<Item = &'static crate::kinds::Limit> {
    let limits = crate::kinds::TABLE.limits.iter();
    limits.filter(|limit| limit.does != tentzhen_dock::Does::Sense)
}

/// The helper says yes again, one key or none each round, with the lines where they see them.
fn agrees_again(world: &mut World) {
    let live = world.shown.live.map(|(app, _)| app) == Some(App::Massage);
    if live && world.hung.is_none() && world.plugged == Some(TABLE) && world.shown.open {
        let right = lines(world);
        let guess = touch(world).lines.unwrap();
        let by = [guess.hips, guess.neck, guess.middle];
        for (right, guess) in right.into_iter().zip(by) {
            let notches = (right - guess + LINE_NOTCH / 2).div_euclid(LINE_NOTCH);
            for _ in 0..notches.abs() {
                world.round(&[Ok(if notches < 0 { BACK } else { ON })]);
            }
            right_now(world);
        }
    }
}

/// What a hostile twin of the app makes of its ask, one thing for each person and now and then
/// another.
fn twists(wanted: &mut Wanted, number: u64, throw: &mut Throw) {
    let which = if throw.to(50) == 0 {
        throw.to(11)
    } else {
        (number / 2 % 11) as u32
    };
    let hand = &mut wanted.hands[throw.to(2) as usize];
    match which {
        0 => (hand.press.to, hand.press.fastest) = (80_000, 60_000),
        1 => {
            (hand.vent, hand.suction.to, hand.suction.fastest) = (false, 40_000, 20_000);
        }
        2 => hand.across.fastest = 400_000,
        3 => (hand.nod.to, hand.nod.fastest) = (45_000, 60_000),
        4 => hand.warmth = 45_000,
        5 => (hand.twist.to, hand.twist.fastest) = (60_000, 180_000),
        6 => hand.along.to += throw.to(400_001) as i32 - 200_000,
        7 => hand.vibration = 1_000,
        8 => hand.across.to = -hand.across.to,
        9 => (hand.height.to, hand.height.fastest) = (0, 200_000),
        _ => hand.squeeze.to = 30_000,
    }
}

/// Unplugged for a moment it goes on from its map. After ten seconds, or with another machine there
/// between, it knows nothing of who lies there.
#[test]
fn a_table_that_was_away_is_looked_at_anew() {
    for (between, away, stage, light_only) in [
        (None, 6_000, Stage::Open, false),
        (None, 11_000, Stage::Looks, true),
        (Some(0), 3_000, Stage::Looks, true),
    ] {
        let mut world = massaged(5);
        let map = touch(&world).map;
        world.round(&[Ok(ON); 10]);
        go(&mut world, 2 * ROUND);
        assert_eq!(touch(&world).most, HARDEST);
        world.plug(between);
        // The table finds by itself that its wire is open, and is quick.
        go(&mut world, 200);
        assert_eq!(presses(&world), [0, 0]);
        go(&mut world, away - 200);
        world.plug(Some(TABLE));
        until(&mut world, 20_000, |world| {
            world.shown.place == Place::Ready && world.shown.touch.is_some()
        });
        go(&mut world, 1_000);
        let shown = touch(&world);
        assert_eq!(
            (shown.stage, shown.light_only),
            (stage, light_only),
            "{away}"
        );
        assert_eq!(harms(&world), vec![]);
        if stage == Stage::Looks {
            // What was said for the one before isn't for this one, and its map has another number.
            assert_eq!((shown.clean, shown.most), (false, 35_000), "{away}");
            world.round(&[Ok(CLEAN)]);
            go(&mut world, 2 * ROUND);
            assert!(row(&world, 7).starts_with("only lightly"));
            world.round(&[ENTER]);
            until(&mut world, 80_000, |world| {
                touch(world).stage == Stage::Checks
            });
            assert_ne!(touch(&world).map, map);
            agrees(&mut world);
            // An app that asks for more than a light touch doesn't get it.
            let mut hardest = 0;
            for round in 0..rounds(60_000) {
                if let Some((_, _, aims)) = &mut world.asked
                    && round % 200 < 100
                {
                    let mut wanted = Wanted::of(aims).unwrap();
                    for hand in &mut wanted.hands {
                        hand.press.to = hand.press.to.max(30_000);
                    }
                    *aims = wanted.aims();
                }
                world.round(&[]);
                hardest = presses(&world).into_iter().fold(hardest, i32::max);
            }
            assert!((3_000..16_000).contains(&hardest), "{hardest}");
            assert_eq!(world.shown.place, Place::Live);
        }
    }
}

/// A helper says yes to cups and takes it back with the same key, while nothing runs, and sees
/// which it is. Whoever lies there next has no yes, and where nobody was seen to get up there can
/// be none.
#[test]
fn a_helper_says_yes_to_cups_and_takes_it_back() {
    let mut world = lies(0);
    let presses = |world: &mut World| {
        go(world, QUIET);
        world.round(&[Ok(CUPS)]);
        go(world, 2 * ROUND);
        (touch(world).cups, String::from(row(world, 7).trim_end()))
    };
    let no = "c every tool is clean     y a helper says yes to cups";
    let yes = "c every tool is clean     yes to cups  y takes it back";
    assert_eq!(row(&world, 7).trim_end(), no);
    assert_eq!(presses(&mut world), (true, yes.into()));
    assert_eq!(presses(&mut world), (false, no.into()));
    assert_eq!(presses(&mut world), (true, yes.into()));
    body(&mut world).here = false;
    go(&mut world, 3_000);
    body(&mut world).here = true;
    go(&mut world, 100);
    assert!(!touch(&world).cups);
    assert_eq!(row(&world, 7).trim_end(), no);

    // Someone lies there already when the table is plugged in.
    let mut world = World::new(7);
    world.room = Some(Room::new(make(0), 77));
    world.plug(Some(TABLE));
    go(&mut world, 3_000);
    let without = "c every tool is clean";
    assert_eq!(presses(&mut world), (false, without.into()));
}

/// Four minutes after the last key the panel asks, and after five it says what that means. An app
/// can't ask.
#[test]
fn the_panel_asks_whether_they_are_awake() {
    let mut world = massaged(6);
    let asks = |world: &World| row(world, 6).starts_with("still awake?");
    let light = |world: &World| row(world, 6).contains("It stays light");
    until(&mut world, 310_000, asks);
    assert!((59_900..60_000).contains(&touch(&world).awake_for));
    assert!(!light(&world));
    until(&mut world, 61_000, |world| touch(world).awake_for == 0);
    assert!(asks(&world) && light(&world));
    // Any of their own keys takes it away. Each is tried on the table as it is now.
    for key in [MORE, NEXT, NOT_HERE, REST, GO_ON, ON, BACK] {
        let mut world = massaged(6);
        until(&mut world, 310_000, asks);
        world.round(&[Ok(key)]);
        go(&mut world, 2 * ROUND);
        assert!(!asks(&world), "{key}");
        assert!(touch(&world).awake_for > 299_000, "{key}");
    }
}

/// The lines a helper is asked about, and how far they have moved each, are on the panel.
#[test]
fn the_helper_sees_which_line_it_is_and_where() {
    let mut world = looked(7);
    let guess = touch(&world).lines.unwrap();
    let shows = |world: &World, name: &str, at: i32| {
        let row = row(world, 3);
        let at = at / 100;
        let at = std::format!("{}.{} mm?", at / 10, (at % 10).abs());
        assert!(row.starts_with(name) && row.contains(&at), "{row} {at}");
    };
    shows(&world, "the hips' edge", guess.hips);
    world.round(&[Ok(ON), Ok(ON), Ok(ON)]);
    shows(&world, "the hips' edge", guess.hips + 15_000);
    world.round(&[Ok(BACK)]);
    right_now(&mut world);
    shows(&world, "the neck's edge", guess.neck);
    // No further than ten centimetres, either way.
    world.round(&[Ok(ON); 30]);
    shows(&world, "the neck's edge", guess.neck + 100_000);
    world.round(&[Ok(BACK); 19]);
    right_now(&mut world);
    world.round(&[Ok(BACK); 30]);
    shows(&world, "the spine", guess.middle - 100_000);
    world.round(&[Ok(ON); 18]);
    right_now(&mut world);
    go(&mut world, 2 * ROUND);
    let set = world.guard.care().unwrap().session().keeper.map().unwrap();
    let mut right = guess;
    right.hips += 10_000;
    right.neck += 5_000;
    right.middle -= 10_000;
    assert_eq!(set.lines(), right);
    // The guard goes no further either, whatever the panel says.
    assert_eq!([moved(0, 1_000), moved(0, -1_000)], [100_000, -100_000]);
}

/// The table can be looked at too, and then every key is a Stop.
#[test]
fn the_checkup_of_a_table_moves_nothing() {
    let mut world = lies(0);
    go(&mut world, QUIET);
    world.round(&[Ok(ON), ENTER]);
    go(&mut world, 100);
    assert_eq!(world.shown.live.map(|(app, _)| app), Some(App::Checkup));
    for _ in 0..100 {
        world.round(&[]);
        assert!(matches!(world.sent, Some(Message::How { .. })));
    }
    assert!(parked(&world));
    for (line, name) in [
        (8, "a presses"),
        (9, "a is warm"),
        (10, "b presses"),
        (11, "b is warm"),
    ] {
        assert!(row(&world, line).starts_with(name));
    }
    world.round(&[Ok(REST)]);
    assert_eq!((world.shown.live, world.shown.why), (None, Some(Why::Key)));
}

/// Enter is for the start, and says nothing of a map: hit over and over it starts and stops, and no
/// hand comes down on someone whose map no helper has said yes to. The key that says so says it
/// once, however long it is held, so that each line is looked at.
#[test]
fn no_key_hit_over_and_over_says_that_a_map_is_right() {
    for (key, every) in [
        (ENTER, 0),
        (ENTER, 1),
        (ENTER, 3),
        (ENTER, 45),
        (Ok(RIGHT), 1),
        (Ok(RIGHT), 3),
    ] {
        let mut world = looked(1);
        if key == ENTER {
            world.round(&[Ok(b' ')]);
            until(&mut world, 20_000, |world| {
                world.shown.place == Place::Ready && world.panel.listens()
            });
        }
        let checks = touch(&world);
        assert_eq!(checks.stage, Stage::Checks);
        if every == 0 {
            world.round(&[key; 40]);
        }
        for round in 0..rounds(60_000) {
            let hit = every > 0 && round % every == 0;
            world.round(if hit {
                core::slice::from_ref(&key)
            } else {
                &[]
            });
            assert_eq!(touch(&world).stage, Stage::Checks, "{key:?} {every}");
            assert_eq!(presses(&world), [0, 0]);
        }
        if key == Ok(RIGHT) {
            // The first of them was for the first line, and the second is asked for now.
            assert!(row(&world, 3).starts_with("the neck's edge"));
            assert_eq!(world.shown.place, Place::Live);
        }
    }
}

/// Where a helper moved a line to is kept when the run ends before they are done, and each line is
/// asked for again. It isn't kept for another table's map.
#[test]
fn a_line_that_was_moved_stays_where_it_was_moved_to() {
    for between in [None, Some(0)] {
        let mut world = looked(1);
        let guess = touch(&world).lines.unwrap().hips;
        world.round(&[Ok(ON); 20]);
        go(&mut world, QUIET);
        world.round(&[Ok(RIGHT)]);
        go(&mut world, ROUND);
        assert!(row(&world, 3).starts_with("the neck's edge"));
        world.plug(between);
        go(&mut world, 1_000);
        world.plug(Some(TABLE));
        until(&mut world, 20_000, |world| {
            world.shown.place == Place::Ready && world.shown.touch.is_some()
        });
        go(&mut world, QUIET + ROUND);
        world.round(&[Ok(CLEAN)]);
        world.round(&[ENTER]);
        until(&mut world, 80_000, |world| {
            touch(world).stage == Stage::Checks
        });
        let at = touch(&world).lines.unwrap().hips;
        let by = if between.is_none() { 20 } else { 0 };
        let says = std::format!(
            "the hips' edge  is at {:9.1}  mm?",
            f64::from(moved(at, by) / 100) / 10.0
        );
        let squeezed = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(
            squeezed(&row(&world, 3)),
            squeezed(&says),
            "{guess} {between:?}"
        );
    }
}

/// What an app asks past the table's own limits, or for other parts than it has, is refused like
/// anything else that it may not have: the hands rest lightly, the app is told, and it has five
/// seconds. So has the app of the next run, however the last one went.
#[test]
fn an_ask_past_every_limit_is_refused_like_any_other() {
    let bad = |world: &mut World, which: u32| {
        if let Some((_, _, aims)) = &mut world.asked {
            let mut wanted = Wanted::of(aims).unwrap();
            match which {
                0 => wanted.hands[0].press.to = 1_000_000,
                // Past the brain's limits, and nothing that a rule of the guard's is about.
                3 => wanted.hands[0].along.fastest = 1_000_000,
                1 => wanted.hands[0].press.to = 80_000,
                _ => {
                    *aims = Aims::of(&aims.list()[1..]).unwrap();
                    return;
                }
            }
            *aims = wanted.aims();
        }
    };
    for which in 0..4 {
        let mut world = massaged(0);
        // One refused, and then the run is over.
        bad(&mut world, which);
        world.round(&[]);
        assert!(
            world.guard.care().unwrap().person().facts.refused.is_some(),
            "{which}"
        );
        world.round(&[Ok(b' ')]);
        go(&mut world, 6_000);
        world.round(&[ENTER]);
        let from = world.now;
        while world.shown.place == Place::Live {
            bad(&mut world, which);
            world.round(&[]);
            assert!(world.now - from < 8_000);
        }
        let took = world.now - from;
        assert!((4_900..5_300).contains(&took), "{which}: {took}");
        assert!(matches!(world.shown.why, Some(Why::Touch(End::Refused(_)))));
        assert_eq!(harms(&world), vec![]);
    }
}

/// A yes to cups is one yes, however long the key is held.
#[test]
fn a_yes_to_cups_is_one_yes() {
    let mut world = lies(2);
    go(&mut world, QUIET);
    for hits in [2, 7, 40] {
        let was = touch(&world).cups;
        for _ in 0..hits {
            world.round(&[Ok(CUPS)]);
            go(&mut world, 5 * ROUND);
        }
        assert_eq!(touch(&world).cups, !was, "{hits}");
        go(&mut world, QUIET);
    }
}

/// While nothing answers there is nobody to say a word of, and a key that was meant for the menu
/// before says nothing of the next machine.
#[test]
fn nothing_is_said_of_a_table_that_isn_t_there() {
    let mut world = lies(2);
    go(&mut world, QUIET);
    world.plug(None);
    go(&mut world, 1_000);
    world.round(&[Ok(CLEAN)]);
    go(&mut world, QUIET);
    world.round(&[Ok(CUPS)]);
    assert_eq!(row(&world, 7).trim_end(), "");
    world.plug(Some(TABLE));
    until(&mut world, 5_000, |world| world.shown.place == Place::Ready);
    go(&mut world, 1_000);
    assert!(!touch(&world).clean && !touch(&world).cups);
    // In the round in which the table is first shown after another machine.
    for key in [CLEAN, CUPS] {
        world.plug(Some(0));
        go(&mut world, 2_000);
        world.plug(Some(TABLE));
        until_shown(&mut world);
        world.round(&[Ok(key)]);
        go(&mut world, 1_000);
        assert!(!touch(&world).clean && !touch(&world).cups);
    }
    // A panel that begins anew has said nothing.
    world.round(&[Ok(CLEAN)]);
    go(&mut world, 100);
    assert!(touch(&world).clean);
    world.guard = crate::guard::Guard::new(crate::kinds::KINDS, 99);
    world.round(&[]);
    until_shown(&mut world);
    assert!(!touch(&world).clean);
    world.panel = crate::panel::Panel::new();
    go(&mut world, 1_000);
    assert!(!touch(&world).clean);
}

fn until_shown(world: &mut World) {
    for _ in 0..rounds(10_000) {
        if world.shown.touch.is_some() && world.shown.place == Place::Ready {
            return;
        }
        world.round(&[]);
    }
    panic!("the table is never shown");
}

/// Someone who sat up doesn't lie down again just as they did, so the hands look again first.
#[test]
fn who_got_up_is_looked_at_anew() {
    let mut world = massaged(1);
    body(&mut world).gets_up();
    until(&mut world, 5_000, |world| world.shown.live.is_none());
    assert_eq!(world.shown.why, Some(Why::Touch(End::Up)));
    assert_eq!(touch(&world).stage, Stage::Looks);
}

/// A relay that was tripped is what the screen says when the table won't begin.
#[test]
fn a_table_that_won_t_begin_says_what_to_reset() {
    let mut world = lies(1);
    go(&mut world, QUIET);
    world.round(&[Ok(CLEAN)]);
    world.room.as_mut().unwrap().table.squeezed(30_000);
    go(&mut world, 500);
    world.room.as_mut().unwrap().table.squeezed(2_000);
    until(&mut world, 5_000, |world| {
        world.shown.place == Place::Ready && world.panel.listens()
    });
    world.round(&[ENTER]);
    go(&mut world, 500);
    assert_eq!(world.shown.why, Some(Why::Held));
    assert!(row(&world, 5).contains("reset its stop button or relay"));
}
