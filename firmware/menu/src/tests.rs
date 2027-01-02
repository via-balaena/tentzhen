//! The parts together. What a test holds the machine to is where its things are
//! ([`Machine::at`](crate::pretend::Machine::at)) and what was sent to it, not what the brain says.

extern crate std;

mod cable;
mod parts;
mod table;

use std::vec::Vec;
use std::{format, string::String};

use tentzhen_dock::{Aim, Aims, Does, Ended, Message, Readings, Thing, Things, Unit, machine};

use crate::apps::{App, NEAR, together};
use crate::care::Says;
use crate::guard::{Guard, NOBODY, Order, PANEL_STILL, Place, Refused, Shown, Want, Why};
use crate::kinds::{KINDS, Kind, Limit, PLOTTER, SLIDER, place_allowed};
use crate::panel::{BACK, Damaged, ON, Panel, QUIET};
use crate::path::HOUSE;
use crate::screen::{CELL, HEIGHT, Out, Screen, WIDTH};
use crate::world::{Part, ROUND, World};

const ENTER: Result<u8, Damaged> = Ok(b'\r');
const MACHINES: [(usize, &Kind); 2] = [(0, &SLIDER), (1, &PLOTTER)];

/// Rounds enough for `ms` milliseconds to go by.
fn rounds(ms: u64) -> u64 {
    ms.div_ceil(ROUND)
}

fn go(world: &mut World, ms: u64) {
    for _ in 0..rounds(ms) {
        world.round(&[]);
    }
}

/// A world with this machine plugged in, and the panel ready for a key.
fn ready(machine: usize) -> World {
    let mut world = World::new(7);
    world.plug(Some(machine));
    go(&mut world, QUIET + 200);
    assert_eq!(world.shown.place, Place::Ready);
    assert!(world.panel.listens());
    world
}

/// The same, with the first app of its menu started and moving.
fn moving(machine: usize) -> World {
    let mut world = ready(machine);
    world.round(&[ENTER]);
    go(&mut world, 200);
    assert_eq!(world.shown.place, Place::Live);
    assert!(moves(&mut world), "the machine doesn't move in its run");
    world
}

/// The aims of what was sent this round, if it was a Target.
fn target(world: &World) -> Option<&Aims> {
    match &world.sent {
        Some(Message::Target { aims, .. }) => Some(aims),
        _ => None,
    }
}

fn places(world: &World) -> Vec<Vec<i32>> {
    world.machines.iter().map(|m| m.at().to_vec()).collect()
}

/// Whether anything a machine moves or switches is elsewhere, or on, in the next few rounds. The
/// gauge is not looked at, since what it reads goes on falling.
fn moves(world: &mut World) -> bool {
    let driven = |world: &World| -> Vec<i32> {
        let [slider, plotter, stranger] = &world.machines;
        [&slider.at()[..2], plotter.at(), &stranger.at()[..2]].concat()
    };
    let before = driven(world);
    let pumps = [before[1], before[6]];
    go(world, 5 * ROUND);
    before != driven(world) || pumps != [0, 0]
}

/// How long the machine goes on being driven, in milliseconds, in rounds with no keys.
fn until_still(world: &mut World) -> u64 {
    let mut last = 0;
    let start = world.now;
    let mut before = places(world);
    for _ in 0..rounds(2_000) {
        world.round(&[]);
        let now = places(world);
        let driven = (0..3).any(|m| {
            (0..now[m].len()).any(|t| {
                m != 1 && t == 1 && now[m][t] != 0
                    || (m == 1 || t == 0) && now[m][t] != before[m][t]
            })
        });
        if driven {
            last = world.now - start;
        }
        before = now;
    }
    last
}

#[test]
fn the_menu_is_the_plugged_machine_s_own() {
    let menu = |world: &World| Panel::menu(&world.shown).collect::<Vec<_>>();
    let mut world = World::new(1);
    go(&mut world, NOBODY + 100);
    assert_eq!(
        (world.shown.place, menu(&world)),
        (Place::Nobody, [].to_vec())
    );

    let after = |world: &mut World, machine| {
        world.plug(machine);
        go(world, 1_000);
        (world.shown.place, world.shown.machine, menu(world))
    };
    let slider = [App::BackAndForth, App::Checkup].to_vec();
    let plotter = [App::Draw, App::Checkup].to_vec();
    assert_eq!(
        after(&mut world, Some(0)),
        (Place::Ready, Some((1, 4001)), slider.clone())
    );
    assert_eq!(after(&mut world, None).0, Place::Nobody);
    assert_eq!(
        after(&mut world, Some(1)),
        (Place::Ready, Some((2, 7002)), plotter)
    );
    // From one straight to another.
    assert_eq!(
        after(&mut world, Some(0)),
        (Place::Ready, Some((1, 4001)), slider)
    );
    // One the brain has no file for can be looked at, and that is all.
    let stranger = (Place::Ready, Some((99, 1)), [App::Checkup].to_vec());
    assert_eq!(after(&mut world, Some(2)), stranger);
    assert!(!moves(&mut world));
}

#[test]
fn the_slider_goes_from_one_of_the_brain_s_limits_to_the_other_and_back() {
    let mut world = moving(0);
    let (mut ends, mut low, mut high) = (0, i32::MAX, i32::MIN);
    let mut last = 0;
    for _ in 0..rounds(30_000) {
        world.round(&[]);
        let at = world.machines[0].at()[0];
        (low, high) = (low.min(at), high.max(at));
        for end in [10_000, 290_000] {
            if at == end && last != end {
                (ends, last) = (ends + 1, end);
            }
        }
        // The pump is on only on the way out.
        if let Some(aims) = target(&world) {
            let [carriage, pump] = aims.list() else {
                panic!()
            };
            assert_eq!(pump.to > 0, carriage.to == 290_000, "{aims:?}");
        }
    }
    // The machine would let it go from 0 to 300 mm.
    assert_eq!((low, high), (10_000, 290_000));
    assert!(ends >= 4, "{ends} ends in 30 s");
}

/// How far a point is from the nearest of the path's drawn lines, in micrometres.
fn off_the_path(x: i32, y: i32) -> f64 {
    let (x, y) = (f64::from(x), f64::from(y));
    HOUSE
        .windows(2)
        .filter(|ends| ends[0].to[2] == 0 && ends[1].to[2] == 0)
        .map(|ends| {
            let [ax, ay, _] = ends[0].to.map(f64::from);
            let [bx, by, _] = ends[1].to.map(f64::from);
            let (dx, dy) = (bx - ax, by - ay);
            let along = ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy);
            let along = along.clamp(0.0, 1.0);
            (x - ax - along * dx).hypot(y - ay - along * dy)
        })
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn the_plotter_draws_the_path_it_is_given_and_the_run_ends_by_itself_and_again() {
    let mut world = ready(1);
    // It moves on once it reads that it is within NEAR of a place on every axis, so a line can
    // begin and end that far off on each of two.
    let near = f64::from(NEAR) * 2f64.sqrt() + 1.0;
    for press in [1, 2] {
        world.round(&[ENTER]);
        let (mut worst, mut drawn) = (0f64, Vec::new());
        for _ in 0..rounds(60_000) {
            world.round(&[]);
            let at = world.machines[1].at();
            if at[2] == 0 {
                worst = worst.max(off_the_path(at[0], at[1]));
                drawn.push((at[0], at[1]));
            }
            if world.shown.live.is_none() && world.shown.done == press {
                break;
            }
        }
        assert_eq!(world.shown.why, Some(Why::Machine(Ended::RanOut)));
        assert!(worst <= near, "{worst} um off the path, {near} allowed");
        // Every end of a drawn line was come to, and the drawing is not a few points.
        for stop in HOUSE.iter().filter(|stop| stop.to[2] == 0) {
            let close = drawn
                .iter()
                .any(|(x, y)| x.abs_diff(stop.to[0]) <= NEAR && y.abs_diff(stop.to[1]) <= NEAR);
            assert!(close, "{stop:?} was not come to");
        }
        assert!(
            drawn.len() > 500,
            "{} rounds with the pen down",
            drawn.len()
        );
        assert!(!moves(&mut world));
        // The panel knows it is over, and takes a key once they have been quiet.
        go(&mut world, QUIET + 200);
        assert!(world.panel.listens());
    }
}

#[test]
fn every_axis_of_a_line_arrives_at_once_and_none_is_past_its_limit() {
    let limits = [80_000, 80_000, 40_000];
    let mut throw = Throw(5);
    for _ in 0..20_000 {
        let mut place =
            || [throw.to(200_001), throw.to(200_001), throw.to(5_001)].map(|n| n as i32);
        let (at, to) = (place(), place());
        let speed = 1_000 + u64::from(throw.to(100_000));
        let each = together(&at, &to, speed, &limits);
        let far: [u32; 3] = core::array::from_fn(|i| at[i].abs_diff(to[i]));
        let times: Vec<f64> = (0..3)
            .filter(|i| far[*i] > 0)
            .map(|i| f64::from(far[i]) / f64::from(each[i]))
            .collect();
        assert!((0..3).all(|i| each[i] <= limits[i] && (each[i] > 0) == (far[i] > 0)));
        // Along the line it is the speed asked for, unless an axis is as fast as it may go.
        let along = each
            .iter()
            .map(|each| f64::from(*each).powi(2))
            .sum::<f64>()
            .sqrt();
        let full = (0..3).any(|i| f64::from(each[i]) >= f64::from(limits[i]) * 0.99);
        // The line's length is rounded down and each axis's speed up, to whole numbers.
        let line = far
            .iter()
            .map(|far| f64::from(*far).powi(2))
            .sum::<f64>()
            .sqrt();
        let most = speed as f64 * (1.0 + 1.0 / (line - 1.0).max(1.0)) + 3f64.sqrt();
        assert!(along <= most, "{along} for {speed}");
        assert!(
            full || along >= speed as f64 * 0.99,
            "{along} for {speed}: {each:?}"
        );
        // A speed is a whole number, rounded up, so a slow axis can be there first: by as much
        // as one more unit a second makes of its time.
        let slowest = times.iter().copied().fold(0.0, f64::max);
        for i in (0..3).filter(|i| far[*i] > 0) {
            let without = f64::from(far[i]) / (f64::from(each[i]) - 1.0);
            assert!(
                without >= slowest * 0.999_999,
                "{at:?} {to:?} {speed} {each:?}"
            );
        }
    }
    assert_eq!(together(&[5; 3], &[5; 3], 9, &limits), [0; 3]);
}

#[test]
fn any_key_but_the_wheel_s_stops_the_machine_and_so_does_a_damaged_one() {
    for (machine, _) in MACHINES {
        for key in (0..=255).map(Ok).chain([Err(Damaged)]) {
            let mut world = moving(machine);
            world.round(&[key]);
            if key == Ok(BACK) || key == Ok(ON) {
                assert!(moves(&mut world), "{key:?} stopped it");
                assert_eq!(world.shown.place, Place::Live);
                continue;
            }
            // The key, the Stop and the machine's end are all in the one round.
            assert!(matches!(world.sent, Some(Message::Stop { .. })), "{key:?}");
            assert_eq!(until_still(&mut world), 0, "{key:?}");
            assert_eq!(world.shown.why, Some(Why::Key));
        }
    }
}

#[test]
fn a_key_hit_over_and_over_stops_it_and_starts_nothing() {
    for (machine, _) in MACHINES {
        // As fast as once a round, and as slow as just inside the quiet.
        for every in [1, 5, rounds(QUIET) - 1] {
            let mut world = moving(machine);
            for round in 0..rounds(10_000) {
                let hit = round % every == 0;
                world.round(if hit { &[ENTER] } else { &[] });
                if round > 0 {
                    assert_eq!(
                        world.shown.live, None,
                        "every {every} rounds, round {round}"
                    );
                }
            }
            assert!(!moves(&mut world));
            // Once they have been quiet, one starts it.
            go(&mut world, QUIET + ROUND);
            world.round(&[ENTER]);
            assert!(world.shown.live.is_some());
        }
    }
}

#[test]
fn the_wheel_sets_the_speed_and_stands_it_still_at_0() {
    let mut world = moving(0);
    let speed = |world: &mut World| {
        go(world, 3 * ROUND);
        target(world).map(|aims| aims.list()[0].fastest)
    };
    assert_eq!(speed(&mut world), Some(120_000 * 4 / 9));
    for _ in 0..20 {
        world.round(&[Ok(ON)]);
    }
    assert_eq!(speed(&mut world), Some(120_000));
    // Those past the end are not owed back.
    world.round(&[Ok(BACK)]);
    assert_eq!(speed(&mut world), Some(120_000 * 8 / 9));
    for _ in 0..8 {
        world.round(&[Ok(BACK)]);
    }
    assert_eq!(speed(&mut world), Some(0));
    assert!(!moves(&mut world));
    assert_eq!(world.shown.place, Place::Live);
    // The next run begins at the speed the first did.
    world.round(&[Ok(ON)]);
    world.round(&[Ok(b' ')]);
    go(&mut world, QUIET + 200);
    world.round(&[ENTER]);
    go(&mut world, 200);
    assert_eq!(speed(&mut world), Some(120_000 * 4 / 9));
}

#[test]
fn with_the_panel_the_guard_or_the_app_hung_alone_the_machine_stops() {
    for (machine, _) in MACHINES {
        for part in [Part::Panel, Part::Guard, Part::App] {
            let mut world = moving(machine);
            world.hung = Some(part);
            let took = until_still(&mut world);
            // As riscv-computer/dock.toml says it, and not from what the code has.
            let most = match part {
                // The guard sees it, and says Stop in that turn.
                Part::Panel => 112,
                // The last target runs out, and the machine sees that by itself.
                Part::Guard => 112,
                // The same, after what it had already asked is sent.
                Part::App => 124,
            };
            assert!(took <= most, "{part:?} hung: {took} ms, {most} allowed");
            // Nor does it begin again when the part does.
            world.hung = None;
            go(&mut world, 1_000);
            assert!(!moves(&mut world), "{part:?}");
            assert_eq!(world.shown.live, None);
        }
    }
}

/// A start that was asked for while the guard stood still is not begun when it goes on again: the
/// person has seen nothing happen, and may be somewhere else by then.
#[test]
fn a_start_from_while_the_guard_hung_begins_nothing() {
    for (hung, begins) in [(ROUND, true), (PANEL_STILL, false), (60_000, false)] {
        let mut world = ready(0);
        world.hung = Some(Part::Guard);
        world.round(&[ENTER]);
        go(&mut world, hung - ROUND);
        world.hung = None;
        go(&mut world, 200);
        assert_eq!(world.shown.live.is_some(), begins, "{hung}");
        assert_eq!(moves(&mut world), begins, "{hung}");
        if !begins {
            assert_eq!(world.shown.why, Some(Why::NotNow));
        }
    }
}

/// The screen says what stopped it, in words, and not what stopped another run or another machine.
#[test]
fn the_screen_says_why_it_stopped() {
    let says = |world: &World| {
        let mut screen = Screen::new();
        world.draw(&mut screen);
        let row = String::from_utf8(screen.rows()[5].to_vec()).unwrap();
        String::from(row.trim_end())
    };
    type Ends = fn(&mut World);
    let ends: [(Ends, &str); 5] = [
        (
            |world| world.round(&[Ok(b' ')]),
            "stopped: you pressed a key",
        ),
        (
            |world| world.machines[0].button = true,
            "stopped: the stop button",
        ),
        (
            |world| {
                world.plug(None);
                world.round(&[]);
                world.plug(Some(0));
            },
            "stopped: it was unplugged",
        ),
        (
            |world| world.hung = Some(Part::Panel),
            "stopped: the panel stood still",
        ),
        (
            |world| world.hung = Some(Part::App),
            "stopped: the app asked for nothing more",
        ),
    ];
    for (end, words) in ends {
        let mut world = moving(0);
        assert_eq!(says(&world), "");
        end(&mut world);
        go(&mut world, 1_000);
        // The panel is what draws, so one that hung says it when it goes on.
        world.hung = None;
        world.round(&[]);
        assert_eq!(says(&world), words);
        // A start that its button keeps from beginning is another matter.
        world.machines[0].button = true;
        go(&mut world, 1_000);
        world.round(&[ENTER]);
        go(&mut world, 1_000);
        assert_eq!(
            says(&world),
            "stopped: it won't start: reset its stop button or relay"
        );
        // Nor is it anything to the next machine.
        world.plug(Some(1));
        go(&mut world, 1_000);
        assert_eq!(
            (says(&world), world.shown.place),
            (String::new(), Place::Ready)
        );
    }
}

#[test]
fn a_plug_or_a_button_come_and_gone_stops_it_and_starts_nothing() {
    for (machine, _) in MACHINES {
        for out in [1, 2, 20, 200] {
            for button in [false, true] {
                let mut world = moving(machine);
                if button {
                    world.machines[machine].button = true;
                } else {
                    world.plug(None);
                }
                go(&mut world, out * ROUND);
                world.machines[machine].button = false;
                world.plug(Some(machine));
                assert_eq!(until_still(&mut world), 0, "out {out}, button {button}");
                assert_eq!(world.shown.live, None);
                // Out for as long as three answers take, all the brain knows is that there were none.
                let why = match (button, out) {
                    (true, _) => Why::Machine(Ended::Button),
                    (false, 1 | 2) => Why::Machine(Ended::Wire),
                    (false, _) => Why::Silent,
                };
                assert_eq!(world.shown.why, Some(why), "out {out}, button {button}");
                assert_eq!(world.shown.place, Place::Ready);
            }
        }
    }
}

#[test]
fn a_machine_put_in_another_s_place_is_not_moved_until_a_person_starts_it() {
    for (from, to) in [(0, 1), (1, 0)] {
        let mut world = moving(from);
        let before = world.machines[to].at().to_vec();
        world.plug(Some(to));
        for _ in 0..rounds(3_000) {
            world.round(&[]);
            assert_eq!(world.machines[to].at(), before);
        }
        assert!(!moves(&mut world));
        assert_eq!((world.shown.live, world.shown.place), (None, Place::Ready));
        world.round(&[ENTER]);
        go(&mut world, 200);
        assert!(moves(&mut world));
    }
}

#[test]
fn an_app_that_was_not_started_reaches_nothing() {
    let place = |count| {
        Aims::of(
            &[Aim {
                to: 20_000,
                fastest: 100,
            }; 3][..count],
        )
        .unwrap()
    };
    for (machine, _) in MACHINES {
        let count = [2, 3][machine];
        // Before any start.
        let mut world = ready(machine);
        for app in App::ALL {
            for press in 0..4 {
                assert_eq!(
                    world.guard.ask(app, press, &place(count)),
                    Err(Refused::NotLive)
                );
            }
        }
        go(&mut world, 200);
        assert!(!moves(&mut world));
        // While another is live, and after it.
        let mut world = moving(machine);
        let (live, press) = world.shown.live.unwrap();
        for app in App::ALL {
            for asked in 0..4 {
                if (app, asked) != (live, press) {
                    let said = world.guard.ask(app, asked, &place(count));
                    assert_eq!(said, Err(Refused::NotLive));
                }
            }
        }
        world.round(&[Ok(b' ')]);
        go(&mut world, 200);
        assert_eq!(
            world.guard.ask(live, press, &place(count)),
            Err(Refused::NotLive)
        );
    }
}

#[test]
fn the_checkup_reads_and_can_t_move_anything() {
    for machine in 0..3 {
        let mut world = ready(machine);
        for _ in 0..3 {
            world.round(&[Ok(ON)]);
        }
        world.round(&[ENTER]);
        go(&mut world, 100);
        let Some((App::Checkup, press)) = world.shown.live else {
            panic!("{:?}", world.shown.live);
        };
        assert!(world.shown.readings.is_some());
        let aims = Aims::of(&[Aim { to: 0, fastest: 1 }; 2]).unwrap();
        assert_eq!(
            world.guard.ask(App::Checkup, press, &aims),
            Err(Refused::NoMoves)
        );
        for _ in 0..rounds(2_000) {
            world.round(&[]);
            assert!(
                matches!(world.sent, Some(Message::How { .. })),
                "{:?}",
                world.sent
            );
        }
        assert!(!moves(&mut world));
        world.round(&[Ok(b'x')]);
        assert_eq!((world.shown.live, world.shown.why), (None, Some(Why::Key)));
    }
}

#[test]
fn a_place_one_past_any_limit_of_either_side_is_refused_and_not_trimmed() {
    let ours = SLIDER.limits[0];
    let wide = Thing {
        does: Does::Move,
        unit: Unit::Micrometre,
        low: -1_000_000,
        high: 1_000_000,
        fastest: 1_000_000,
    };
    let tight = Thing {
        low: 20_000,
        high: 30_000,
        fastest: 50,
        ..wide
    };
    for (theirs, low, high, fastest) in [
        (wide, 10_000, 290_000, 120_000),
        (tight, 20_000, 30_000, 50),
    ] {
        for (to, speed, allowed) in [
            (low, fastest, true),
            (high, fastest, true),
            (low - 1, fastest, false),
            (high + 1, fastest, false),
            (high, fastest + 1, false),
            (i32::MIN, 0, false),
            (i32::MAX, 0, false),
        ] {
            let aim = Aim { to, fastest: speed };
            assert_eq!(
                place_allowed(&ours, &theirs, &aim),
                allowed,
                "{aim:?} {theirs:?}"
            );
        }
    }
    // And through the guard, in a run: refused whole, with the last target left as it was.
    let mut world = moving(0);
    let (app, press) = world.shown.live.unwrap();
    let good = [
        Aim {
            to: 10_000,
            fastest: 0,
        },
        Aim { to: 0, fastest: 0 },
    ];
    for (thing, bad) in [
        (
            0,
            Aim {
                to: 9_999,
                fastest: 0,
            },
        ),
        (
            0,
            Aim {
                to: 290_001,
                fastest: 0,
            },
        ),
        (
            0,
            Aim {
                to: 10_000,
                fastest: 120_001,
            },
        ),
        (
            1,
            Aim {
                to: 801,
                fastest: 0,
            },
        ),
        (1, Aim { to: -1, fastest: 0 }),
        (1, Aim { to: 0, fastest: 1 }),
    ] {
        let mut aims = good;
        aims[thing] = bad;
        let said = world.guard.ask(app, press, &Aims::of(&aims).unwrap());
        assert_eq!(said, Err(Refused::Limits), "{bad:?}");
    }
    for count in [0, 1] {
        let few = Aims::of(&good[..count]).unwrap();
        assert_eq!(world.guard.ask(app, press, &few), Err(Refused::Limits));
    }
    let many = Aims::of(&[good[0], good[1], good[1]]).unwrap();
    assert_eq!(world.guard.ask(app, press, &many), Err(Refused::Limits));
}

#[test]
fn a_machine_with_other_things_than_its_kind_s_is_not_moved() {
    let own: Vec<Thing> = SLIDER
        .limits
        .iter()
        .map(|l| Thing {
            does: l.does,
            unit: l.unit,
            low: l.low,
            high: l.high,
            fastest: l.fastest,
        })
        .collect();
    assert!(SLIDER.fits(&Things::of(&own).unwrap()));
    assert!(!SLIDER.fits(&Things::of(&own[..2]).unwrap()));
    for thing in 0..3 {
        let mut other = own.clone();
        other[thing].unit = Unit::Millivolt;
        assert!(!SLIDER.fits(&Things::of(&other).unwrap()));
        let mut other = own.clone();
        other[thing].does = if thing == 0 { Does::Switch } else { Does::Move };
        let other = Things::of(&other).unwrap();
        assert!(!SLIDER.fits(&other));
        assert_eq!(SLIDER.both(&other), None);
        let low = [
            Aim {
                to: 10_000,
                fastest: 0,
            },
            Aim { to: 0, fastest: 0 },
        ];
        let low = Aims::of(&low).unwrap();
        assert!(SLIDER.allows(&Things::of(&own).unwrap(), &low));
        assert!(!SLIDER.allows(&other, &low));
        // The guard has no file for such a one, whatever number it says it is.
        let mut dock = Dock::new(1, other);
        dock.settle();
        let shown = dock.guard.shown();
        assert_eq!((shown.place, shown.kind), (Place::Ready, None));
        dock.wants(App::BackAndForth, 1);
        assert_eq!(dock.guard.shown().why, Some(Why::NotNow));
    }
}

#[test]
fn no_two_kinds_have_one_number_and_each_file_makes_sense() {
    for (index, kind) in KINDS.iter().enumerate() {
        assert!(
            KINDS[..index]
                .iter()
                .all(|other| other.number != kind.number)
        );
        assert!(kind.hold > 0 && !kind.apps.contains(&App::Checkup));
        for limit in kind.limits {
            assert!(limit.low <= limit.high, "{limit:?}");
            assert_eq!(limit.fastest > 0, limit.does == Does::Move, "{limit:?}");
        }
    }
}

/// A guard and a machine's end with nothing round them, so that a test can say what the panel
/// says and what the clock does.
struct Dock {
    guard: Guard,
    machine: machine::End,
    now: u64,
    order: Order,
    answer: Option<Message>,
    readings: Readings,
    still: bool,
}

impl Dock {
    fn new(kind: u16, things: Things) -> Self {
        Self {
            guard: Guard::new(KINDS, 1),
            machine: machine::End::new(kind, 5, 200, things, 1),
            now: 0,
            order: Order {
                beat: 0,
                want: Want::Stop,
                says: Says::default(),
            },
            answer: None,
            readings: Readings::of(&[20_000, 0, 0]).unwrap(),
            still: true,
        }
    }

    /// The slider's own things, as its file has them.
    fn slider() -> Self {
        let own = |l: &Limit| Thing {
            does: l.does,
            unit: l.unit,
            low: l.low,
            high: l.high,
            fastest: l.fastest,
        };
        let things: Vec<Thing> = SLIDER.limits.iter().map(own).collect();
        Self::new(1, Things::of(&things).unwrap())
    }

    /// A round, `ms` after the last by the guard's clock, with the panel's count raised or not.
    /// The machine's own clock goes on by a round.
    fn round(&mut self, ms: i64, beats: bool) -> Message {
        self.now = self.now.strict_add_signed(ms);
        self.order.beat += u32::from(beats);
        self.guard
            .look(self.now, self.answer.take().as_ref(), &self.order);
        let said = self.guard.say();
        let sees = machine::Sees {
            now: 0,
            button: false,
            open: false,
            fault: 0,
            still: self.still,
            readings: self.readings,
        };
        self.answer = self.machine.hear(&sees, &said);
        said
    }

    fn settle(&mut self) {
        for _ in 0..10 {
            self.round(12, true);
        }
        assert_eq!(self.guard.shown().place, Place::Ready);
    }

    fn wants(&mut self, app: App, press: u32) -> Message {
        self.order.want = Want::Run { app, press };
        self.round(12, true)
    }
}

#[test]
fn the_guard_begins_a_run_only_for_the_kind_s_own_app_with_the_panel_alive_and_the_clock_going_on()
{
    let started = |said: Message| matches!(said, Message::Start { .. });
    let mut dock = Dock::slider();
    dock.settle();
    assert!(started(dock.wants(App::BackAndForth, 1)));
    // Another machine's app.
    let mut dock = Dock::slider();
    dock.settle();
    assert!(!started(dock.wants(App::Draw, 1)));
    assert_eq!(
        (dock.guard.shown().live, dock.guard.shown().why),
        (None, Some(Why::NotNow))
    );
    // An order left by a panel that has stood still is not begun.
    let mut dock = Dock::slider();
    dock.settle();
    for _ in 0..rounds(PANEL_STILL) {
        dock.round(12, false);
    }
    dock.order.want = Want::Run {
        app: App::BackAndForth,
        press: 1,
    };
    for _ in 0..20 {
        assert!(!started(dock.round(12, false)));
    }
    assert_eq!(dock.guard.shown().live, None);
    // With the clock gone back there is no telling how long the panel has stood still.
    let mut dock = Dock::slider();
    dock.settle();
    dock.wants(App::BackAndForth, 1);
    dock.round(12, true);
    assert_eq!(dock.guard.shown().live, Some((App::BackAndForth, 1)));
    assert!(matches!(dock.round(-24, false), Message::Stop { .. }));
    assert_eq!(dock.guard.shown().why, Some(Why::Panel));
}

#[test]
fn a_start_the_machine_refuses_is_over_and_is_not_said_again() {
    // Its button is in, and was when it was asked who it is.
    let mut world = World::new(3);
    world.machines[0].button = true;
    world.plug(Some(0));
    go(&mut world, QUIET + 200);
    assert_eq!(world.shown.place, Place::Ready);
    world.round(&[ENTER]);
    assert!(matches!(world.sent, Some(Message::Start { .. })));
    for _ in 0..rounds(2_000) {
        world.round(&[]);
        assert!(!matches!(
            world.sent,
            Some(Message::Start { .. } | Message::Target { .. })
        ));
    }
    assert_eq!((world.shown.live, world.shown.why), (None, Some(Why::Held)));
    // Letting it go starts nothing.
    world.machines[0].button = false;
    go(&mut world, 1_000);
    assert!(!moves(&mut world));
}

#[test]
fn a_key_meant_for_the_menu_before_starts_nothing_on_the_next_machine() {
    for wait in 0..rounds(QUIET) {
        let mut world = ready(0);
        world.plug(Some(1));
        // From the first round the other machine is shown.
        while world.shown.machine != Some((2, 7002)) {
            world.round(&[]);
        }
        go(&mut world, wait * ROUND);
        world.round(&[ENTER]);
        go(&mut world, 3 * ROUND);
        assert_eq!(
            (world.shown.live, world.shown.done),
            (None, 0),
            "{wait} rounds on"
        );
    }
    // And with no machine ready there is nothing to start, whatever else is shown.
    let world = ready(0);
    for (place, starts) in [
        (Place::Ready, true),
        (Place::Nobody, false),
        (Place::Settling, false),
        (Place::Live, false),
    ] {
        let mut panel = Panel::new();
        let shown = Shown {
            place,
            ..world.shown
        };
        for now in 1..=2 * QUIET {
            panel.turn(now, &shown);
        }
        panel.key(2 * QUIET, ENTER, &shown);
        let wants = panel.turn(2 * QUIET, &shown).want;
        assert_eq!(wants != Want::Stop, starts, "{place:?}");
    }
}

/// Numbers thrown, the same each time.
struct Throw(u64);

impl Throw {
    fn to(&mut self, below: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963);
        ((self.0 >> 33) % u64::from(below)) as u32
    }
}

#[test]
fn whatever_the_hands_and_the_keys_do_each_target_is_inside_the_limits_of_a_run_a_person_started() {
    let mut throw = Throw(11);
    let (mut targets, mut starts, mut swaps) = (0, 0, 0);
    for number in 0..300 {
        let mut world = World::new(number * 77);
        let (mut entered, mut started) = (None, false);
        for _ in 0..rounds(20_000) {
            let mut keys = Vec::new();
            match throw.to(2_000) {
                0..=5 => keys.push(ENTER),
                6..=9 => keys.push(Ok(ON)),
                10..=13 => keys.push(Ok(BACK)),
                14 => keys.push(Ok(throw.to(256) as u8)),
                15 => keys.push(Err(Damaged)),
                16 | 17 => {
                    swaps += 1;
                    world.plug([None, Some(0), Some(1), Some(2)][throw.to(4) as usize]);
                }
                18 => world.machines[throw.to(3) as usize].button ^= true,
                19 => {
                    let parts = [Part::Panel, Part::Guard, Part::App];
                    world.hung = parts.get(throw.to(12) as usize).copied();
                }
                _ => {}
            }
            if keys.contains(&ENTER) && world.hung != Some(Part::Panel) {
                entered = Some(world.now);
            }
            let before = places(&world);
            world.round(&keys);
            if let Some(Message::Start { .. }) = world.sent {
                starts += 1;
                started = true;
                // Each is one press of Enter, just now.
                let since = world.now - entered.take().expect("a start with no Enter");
                assert!(since < PANEL_STILL + ROUND, "{since} ms after it");
            }
            if let Some(aims) = target(&world) {
                targets += 1;
                assert!(started, "a target with no start");
                let live = world.shown.live.expect("a target with no app live").0;
                let kind = KINDS.iter().find(|kind| kind.apps == [live]).unwrap();
                let driven = kind.limits.iter().filter(|l| l.does != Does::Sense);
                assert_eq!(aims.list().len(), driven.clone().count());
                for (limit, aim) in driven.zip(aims.list()) {
                    assert!(
                        (limit.low..=limit.high).contains(&aim.to),
                        "{limit:?} {aim:?}"
                    );
                    assert!(aim.fastest <= limit.fastest, "{limit:?} {aim:?}");
                }
            }
            // What is not plugged in, and what the brain doesn't know, stays where it is.
            let after = places(&world);
            for machine in 0..3 {
                if world.plugged != Some(machine) || machine == 2 {
                    // The slider's one axis, and all three of the plotter's.
                    let axes = [1, 3, 1][machine];
                    assert_eq!(before[machine][..axes], after[machine][..axes], "{machine}");
                }
            }
        }
    }
    // It was put to the test.
    assert!(
        targets > 10_000 && starts > 100 && swaps > 400,
        "{targets} {starts} {swaps}"
    );
}

/// A terminal, as far as the screen uses one.
struct Terminal {
    cells: [[u8; WIDTH]; HEIGHT],
    row: usize,
    column: usize,
    escape: Option<String>,
    bytes: usize,
}

impl Terminal {
    fn new() -> Self {
        Self {
            cells: [[b'~'; WIDTH]; HEIGHT],
            row: 0,
            column: 0,
            escape: None,
            bytes: 0,
        }
    }
}

impl Out for Terminal {
    fn put(&mut self, byte: u8) {
        self.bytes += 1;
        if let Some(escape) = &mut self.escape {
            escape.push(char::from(byte));
            if byte == b'H' {
                let place = escape.strip_prefix('[').unwrap().strip_suffix('H').unwrap();
                let (row, column) = place.split_once(';').unwrap();
                self.row = row.parse::<usize>().unwrap() - 1;
                self.column = column.parse::<usize>().unwrap() - 1;
                self.escape = None;
            }
        } else if byte == 0x1b {
            self.escape = Some(String::new());
        } else {
            assert!(byte.is_ascii_graphic() || byte == b' ');
            self.cells[self.row][self.column] = byte;
            self.column += 1;
        }
    }
}

#[test]
fn the_terminal_comes_to_show_the_page_and_no_turn_sends_more_than_it_may() {
    let mut terminal = Terminal::new();
    let mut screen = Screen::new();
    for most in [CELL, 23, 138] {
        let mut world = moving(1);
        for _ in 0..100 {
            world.round(&[]);
            world.draw(&mut screen);
            terminal.bytes = 0;
            screen.send(&mut terminal, most);
            assert!(terminal.bytes <= most, "{} bytes of {most}", terminal.bytes);
        }
        let turns = (0..)
            .take_while(|_| screen.send(&mut terminal, most))
            .count();
        assert!(turns < WIDTH * HEIGHT * CELL, "{turns}");
        assert_eq!(terminal.cells, *screen.rows());
    }
    // The person can see what runs and how to stop it, and what the app wrote is marked.
    let rows: Vec<String> = screen
        .rows()
        .iter()
        .map(|row| String::from_utf8(row.to_vec()).unwrap())
        .collect();
    assert!(rows[2].starts_with(&format!("running: {}", App::Draw.name())));
    assert!(rows[3].contains("ANY OTHER KEY STOPS IT"));
    assert!(rows[12..].iter().all(|row| row.starts_with("app|")));
}

/// A guard that is to stop for good in a trial does so in the round in which a key begins a run,
/// and in none before, however long the machine has been ready. A key that begins nothing, with
/// no machine there, stops no guard; and a run that is over leaves it going.
#[test]
fn a_guard_that_is_to_stop_for_good_stops_when_a_run_begins_and_not_before() {
    use crate::stands::falls;
    let mut world = ready(0);
    for _ in 0..rounds(2_000) {
        world.round(&[]);
        assert!(!falls(&world.shown));
    }
    world.round(&[ENTER]);
    assert!(falls(&world.shown));
    assert_eq!(world.shown.place, Place::Live);
    // A key ends the run, and then nothing is live.
    go(&mut world, 200);
    world.round(&[Ok(b' ')]);
    go(&mut world, 200);
    assert!(!falls(&world.shown) && world.shown.why == Some(Why::Key));

    let mut nobody = World::new(7);
    go(&mut nobody, QUIET + 200);
    nobody.round(&[ENTER]);
    go(&mut nobody, 200);
    assert!(!falls(&nobody.shown) && nobody.shown.place == Place::Nobody);
}

/// A table part that is to set the chip's pulses in a trial has them stand still while no run is
/// on, whenever that is; and while one is on, sets the four rates in their order, each for four
/// seconds from when the run began, and round again.
#[test]
fn the_pulses_stand_still_with_no_run_on_and_go_through_four_rates_while_one_is() {
    use crate::stands::{HOLDS, RATES, pulses};
    assert_eq!((RATES, HOLDS), ([50_000, 10_000, 2_500, 1_000], 4_000));
    for (since, now) in [
        (0, 0),
        (0, 3_999),
        (0, 4_000),
        (1_000, 9_000),
        (5, 1_000_000),
    ] {
        assert_eq!(pulses(false, since, now), None, "{since} {now}");
    }
    let since = 61_234;
    for (after, counts) in [
        (0, 50_000),
        (1, 50_000),
        (3_999, 50_000),
        (4_000, 10_000),
        (7_999, 10_000),
        (8_000, 2_500),
        (11_999, 2_500),
        (12_000, 1_000),
        (15_999, 1_000),
        (16_000, 50_000),
        (20_000, 10_000),
        (16_000 * 1_000 + 8_000, 2_500),
    ] {
        assert_eq!(pulses(true, since, since + after), Some(counts), "{after}");
    }
    // A run that began at nothing, and a time before the run began, which no clock gives.
    assert_eq!(pulses(true, 0, 4_000), Some(10_000));
    assert_eq!(pulses(true, 9_000, 100), Some(50_000));
}

/// A part that is to stand still in a trial does so once in a run, when it finds the carriage far
/// from the middle of its rail after it has found it near, for two seconds from that turn, and
/// goes on after. Which part is by how many runs have begun: the panel in the first ten, the guard
/// in the next ten, both in the ten after, and neither from then on. A part that isn't asked to
/// never does.
#[test]
fn a_part_stands_still_once_in_a_run_when_the_carriage_is_far_and_in_its_own_runs_alone() {
    use crate::stands::{FAR, FOR, MIDDLE, Part, Still, TIMES, far, stands};
    let runs = |part| (0..4 * TIMES).filter(move |run| stands(part, *run));
    assert!(runs(Part::Panel).eq((0..TIMES).chain(2 * TIMES..3 * TIMES)));
    assert!(runs(Part::Guard).eq(TIMES..3 * TIMES));
    assert!(!stands(Part::Panel, u32::MAX) && !stands(Part::Guard, u32::MAX));

    let at = |carriage: i32| Readings::of(&[carriage, 0, 0]).unwrap();
    let edge = MIDDLE + FAR as i32;
    assert!(far(&at(edge)) && far(&at(MIDDLE - FAR as i32)) && far(&at(0)));
    assert!(!far(&at(edge - 1)) && !far(&at(MIDDLE)) && !far(&at(MIDDLE - FAR as i32 + 1)));
    let shown = |press: Option<u32>, carriage: Option<i32>| Shown {
        live: press.map(|press| (App::BackAndForth, press)),
        readings: carriage.map(at),
        ..Shown::NOTHING
    };
    for part in [Part::Panel, Part::Guard] {
        let mut still = Still::new(part);
        let mut now = 5;
        // With nothing live it goes on, whatever the machine says.
        still.found(now, &shown(None, Some(edge)));
        assert!(still.goes(now) && still.goes(0));
        for run in 0..4 * TIMES {
            let press = Some(7 + run);
            // What is shown as a run begins may be of the one before: far, and not yet near.
            for carriage in [None, Some(edge + 5), Some(MIDDLE), Some(edge - 1)] {
                now += 12;
                still.found(now, &shown(press, carriage));
                assert!(still.goes(now), "{part:?} {run}");
            }
            now += 12;
            still.found(now, &shown(press, Some(edge)));
            let stood = stands(part, run);
            assert_eq!(still.goes(now), !stood, "{part:?} {run}");
            assert_eq!(still.goes(now + FOR - 1), !stood);
            assert!(still.goes(now + FOR));
            // Once in a run, however far the carriage is after, or near and far again.
            now += FOR;
            for carriage in [edge + 40_000, MIDDLE, edge, 0] {
                now += 12;
                still.found(now, &shown(press, Some(carriage)));
                assert!(still.goes(now), "{part:?} {run}");
            }
            // Between two runs nothing is live.
            now += 12;
            still.found(now, &shown(None, Some(MIDDLE)));
            assert!(still.goes(now));
        }
    }
}
