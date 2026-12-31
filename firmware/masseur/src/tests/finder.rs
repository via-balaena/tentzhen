//! Where the hands may go is found a few ways a turn, and is what judging every way at once, step
//! by step, gives.

extern crate std;

use std::cell::Cell;
use std::vec::Vec;
use std::{println, thread_local};

use core::task::Poll;

use super::{Dice, on_each, people, person};
use crate::cups::Cups;
use crate::finder::{Finder, Ways};
use crate::kneading::Kneading;
use crate::knots::Knots;
use crate::lotion::Lotion;
use crate::strokes::{Lane, Lanes, LongStrokes, Piece};
use crate::warmth::Warmth;
use crate::{Sees, TURN, both, hand};
use tentzhen_massage_parts::Tool;
use tentzhen_touch::keeper::Rule;
use tentzhen_touch::map::{Area, Map, PATCH};

thread_local! {
    /// How many patches were judged by this thread.
    static JUDGED: Cell<u32> = const { Cell::new(0) };
}

/// A place is judged: every patch that the tool covers there.
pub fn judges(place: &Area, reach: i32) {
    let long = |(from, to): (i32, i32)| ((to - from + 2 * reach) / PATCH + 1).unsigned_abs();
    JUDGED.set(JUDGED.get() + long(place.along) * long(place.across));
}

/// Looks until it has the answer, on a map that stays as it is.
pub fn found<T>(map: &Map, mut look: impl FnMut(&mut Finder, &Map) -> Poll<T>) -> T {
    let mut finder = Finder::new();
    loop {
        finder.turn(map);
        if let Poll::Ready(found) = look(&mut finder, map) {
            return found;
        }
    }
}

/// The longest of these ways.
pub fn longest(map: &Map, ways: Ways) -> Option<Lane> {
    found(map, |finder, map| finder.longest(map, 0, ways))
}

/// The search as it was before it was spread over turns: each step judged with the three before it.
mod at_once {
    use super::{Lane, Lanes, Map, Tool, Vec, both, hand};

    const STEP: i32 = 10_000;

    fn bears(map: &Map, tool: Tool, press: i32, lane: &Lane) -> bool {
        let far = STEP + hand::AT_ONCE;
        both::SIDES
            .iter()
            .all(|side| hand::bears(map, tool, press, &lane.area(map, *side), far))
    }

    pub fn each_at(map: &Map, tool: Tool, press: i32, out: i32) -> Vec<Lane> {
        let lines = map.lines();
        let mut from = lines.hips;
        let mut all = Vec::new();
        while from < lines.neck {
            let lane = |from, to| Lane {
                along: (from, to),
                out,
            };
            let mut to = from;
            while to < lines.neck && bears(map, tool, press, &lane((to - 3 * STEP).max(from), to)) {
                to += STEP;
            }
            if to > from {
                all.push(lane(from, to - STEP));
            }
            from = to.max(from + STEP);
        }
        all
    }

    fn longest_at(map: &Map, tool: Tool, press: i32, out: i32) -> Option<Lane> {
        let longer = |best: Lane, lane: Lane| {
            if lane.long() > best.long() {
                lane
            } else {
                best
            }
        };
        each_at(map, tool, press, out).into_iter().reduce(longer)
    }

    pub fn longest(map: &Map, tool: Tool, press: i32) -> Option<Lane> {
        (40_000..130_000)
            .step_by(1_000)
            .filter_map(|out| longest_at(map, tool, press, out))
            .rev()
            .max_by_key(Lane::long)
    }

    fn inside(own: Lane, other: &Lane) -> Option<Lane> {
        let along = (
            own.along.0.max(other.along.0 + 20_000),
            own.along.1.min(other.along.1 - 20_000),
        );
        let inside = Lane { along, ..own };
        (inside.long() >= 40_000).then_some(inside)
    }

    pub fn lanes(map: &Map) -> Lanes {
        let roller = Tool::Roller;
        let out = longest(map, roller, 40_000).map(|lane| lane.out);
        let at = |press| out.and_then(|out| longest_at(map, roller, press, out));
        let light = at(8_000).or_else(|| longest(map, roller, 8_000));
        let moderate = at(25_000)
            .zip(light)
            .and_then(|(own, light)| inside(own, &light));
        let firm = at(40_000)
            .zip(moderate)
            .and_then(|(own, less)| inside(own, &less));
        Lanes {
            broad: longest(map, Tool::Broad, 8_000),
            light,
            moderate,
            firm,
        }
    }
}

/// Keeps a place off that the dice say, from 2 to 8 cm long and wide.
fn mark(map: &mut Map, dice: &mut Dice) {
    let lines = map.lines();
    let mut within = |from: i32, to: i32| from + dice.below((to - from) as u32) as i32;
    let (along, across) = (
        within(lines.hips, lines.neck),
        within(lines.middle - 160_000, lines.middle + 160_000),
    );
    let (long, wide) = (within(10_000, 40_000), within(10_000, 40_000));
    let place = Area {
        along: (along - long, along + long),
        across: (across - wide, across + wide),
    };
    map.keep_off(&place);
}

/// Every lane for every tool and press that the apps look for, at every way out, is the one that
/// the search gave before it was made to judge each step once, and so are the four for the strokes:
/// for each person as they are, and with three places after one another that nothing may touch.
#[test]
fn a_step_judged_once_says_what_it_said_three_times() {
    let looked = [
        (Tool::Broad, 4_000),
        (Tool::Broad, 8_000),
        (Tool::Roller, 8_000),
        (Tool::Roller, 25_000),
        (Tool::Roller, 40_000),
        (Tool::Nozzle, 6_000),
        (Tool::Pads, 10_000),
        (Tool::Tip, 4_000),
        (Tool::Tip, 10_000),
        (Tool::Tip, 14_000),
        (Tool::Cup, 4_000),
        (Tool::Towel, 8_000),
    ];
    let lanes: Vec<usize> = on_each(&people(), |number| {
        let mut map = person(number).session.keeper.map().unwrap().clone();
        let mut dice = Dice::new(number + 1_000);
        let mut lanes = 0;
        for marks in 0..4 {
            if marks > 0 {
                mark(&mut map, &mut dice);
            }
            let map = &map;
            for (tool, press) in looked {
                for out in (40_000..160_000).step_by(1_000) {
                    let now: Vec<_> = Lane::each_at(map, tool, press, out).collect();
                    let was = at_once::each_at(map, tool, press, out);
                    assert_eq!(now, was, "{number} {marks} {tool:?} {press} {out}");
                    lanes += now.len();
                }
            }
            let now = found(map, Lanes::look);
            assert_eq!(now, at_once::lanes(map), "{number} {marks}");
        }
        lanes
    });
    println!("{lanes:?}");
    assert!(lanes.iter().all(|lanes| *lanes > 500), "{lanes:?}");
}

/// A place that is kept off while the look is under way, at each turn of it, counts as if it had
/// been there from the start.
#[test]
fn a_look_that_the_map_changes_under_begins_anew() {
    let changed: Vec<u32> = on_each(&[0, 5, 21, 94], |number| {
        let map = person(number).session.keeper.map().unwrap().clone();
        let before = found(&map, Lanes::look);
        let mut changed = 0;
        for at in 0.. {
            let (mut map, mut dice) = (map.clone(), Dice::new(at));
            let mut finder = Finder::new();
            for _ in 0..at {
                if Lanes::look(&mut finder, &map).is_ready() {
                    // It is done before that.
                    return changed;
                }
            }
            mark(&mut map, &mut dice);
            let lanes = loop {
                if let Poll::Ready(lanes) = Lanes::look(&mut finder, &map) {
                    break lanes;
                }
            };
            assert_eq!(lanes, at_once::lanes(&map), "{number} {at}");
            changed += u32::from(lanes != before);
        }
        changed
    });
    println!("{changed:?}");
    assert!(changed.iter().all(|changed| *changed > 5), "{changed:?}");
}

/// When the map is another one, with the same lines and nothing more kept off, and what an app asks
/// is refused, it looks anew, and doesn't take what it found on the map before for the answer.
#[test]
fn what_was_found_on_another_map_is_no_answer() {
    macro_rules! looks_anew {
        ($app:expr, $all:expr, $other:expr) => {{
            let mut app = $app;
            while app.looks(&$all.sees()).is_pending() {}
            let begins = app.turn(&$all.sees()).is_some();
            assert!(begins, "{}", stringify!($app));
            let sees = Sees {
                map: $other,
                refused: Some(Rule::Where),
                ..$all.sees()
            };
            let _ = app.turn(&sees);
            app.looks(&sees).is_pending()
        }};
    }
    let mut all = person(0);
    all.session.keeper.allows_cups(true);
    all.session.keeper.is_awake();
    let lines = all.sees().map.lines();
    let mut anew = [0; 6];
    for number in [1, 3, 5, 21, 94] {
        let mut other = person(number).session.keeper.map().unwrap().clone();
        other.set_lines(lines);
        let looks = [
            looks_anew!(LongStrokes::new(Piece::Strokes), all, &other),
            looks_anew!(Warmth::new(), all, &other),
            looks_anew!(Lotion::new(), all, &other),
            looks_anew!(Kneading::new(), all, &other),
            looks_anew!(Knots::new(), all, &other),
            looks_anew!(Cups::new(), all, &other),
        ];
        for (anew, looks) in anew.iter_mut().zip(looks) {
            *anew += u32::from(looks);
        }
    }
    println!("{anew:?}");
    assert!(anew.iter().all(|anew| *anew > 0), "{anew:?}");
}

/// While the tip feels its way, the place where the other hand rests may be gone alone, with both
/// of the tip's lines still there. Then the hand is given another, and isn't asked to go there
/// again.
#[test]
fn another_place_is_found_for_the_hand_that_rests() {
    let all = person(0);
    let map = all.sees().map;
    let near = longest(map, Ways::from(Tool::Tip, 14_000, 40_000)).unwrap();
    let far = longest(map, Ways::from(Tool::Tip, 14_000, near.out + 40_000));
    // 125 mm from the tip, with a broad pad, in the middle of its way.
    let rests = longest(map, Ways::from(Tool::Broad, 4_000, 125_000 - near.out)).unwrap();
    let along = i32::midpoint(rests.along.0, rests.along.1);
    let there = |lane: &Lane| Lane {
        along: (along, along),
        ..*lane
    };
    let mut dice = Dice::new(0);
    let gone = |_| {
        let mut other = map.clone();
        mark(&mut other, &mut dice);
        let lines = [Some(near), far];
        let mut lines = lines.iter().flatten();
        let left = lines.all(|line| line.bears(&other, Tool::Tip, 14_000));
        (left && !there(&rests).bears(&other, Tool::Broad, 4_000)).then_some(other)
    };
    let others: Vec<_> = (0..2_000).filter_map(gone).collect();
    println!("{}", others.len());
    assert!(others.len() > 5);
    for other in &others {
        let mut knots = Knots::new();
        while knots.looks(&all.sees()).is_pending() {}
        let sees = Sees {
            map: other,
            refused: Some(Rule::Where),
            ..all.sees()
        };
        assert!(knots.turn(&sees).is_some());
        assert!(knots.looks(&sees).is_pending());
    }
}

/// The most patches that the app judges in one turn.
const MOST: u32 = 13_000;

/// No turn of a whole massage has more to judge than that, with cups and without, for people who
/// say "not here" in each app as it goes and for people who don't. The search for the strokes'
/// lanes, when it was all in one turn, had ten times as much for each of them.
#[test]
fn no_turn_of_the_app_s_is_long() {
    let all = on_each(&people(), |number| {
        let mut all = person(number);
        all.session.keeper.allows_cups(number % 2 == 0);
        let before = JUDGED.get();
        at_once::lanes(all.sees().map);
        let at_once = JUDGED.get() - before;
        let mut turns = Vec::new();
        let mut longest = (0, "", "");
        let (mut place, mut since) = (0, 0);
        while !all.done && all.runs() {
            all.is_awake();
            let app = all.masseur.says();
            since = if all.masseur.place() == place {
                since + TURN
            } else {
                0
            };
            place = all.masseur.place();
            if number % 4 < 2 && since == 1_667 * TURN {
                all.session.keeper.not_here();
            }
            let before = JUDGED.get();
            all.turn();
            let judged = JUDGED.get() - before;
            turns.push(judged);
            if judged > longest.0 {
                longest = (judged, app.0, app.1);
            }
        }
        turns.sort_unstable();
        (longest, turns[turns.len() / 2], at_once)
    });
    for (longest, middle, at_once) in &all {
        println!("{longest:?}, half of them no more than {middle}, all at once {at_once}");
        assert!(longest.0 <= MOST && *at_once > 10 * MOST);
    }
}
