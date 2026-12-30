extern crate std;

use std::vec::Vec;

use tentzhen_dock::Aim;
use tentzhen_dock::brain::{End as Brain, State};
use tentzhen_massage::body::{Make, Point};
use tentzhen_massage::judge::Harm;
use tentzhen_massage::room::Room;
use tentzhen_massage_parts::{Felt, HandFelt, Tool, Wanted};

use crate::keeper::{EDGES, End, Holds, Keeper, Rule, Turn};
use crate::map::{Area, COLUMNS, Lines, ROWS, Scan, UNSEEN, covered, middle};
use crate::session::{Session, Stage};

/// Numbers that look random and are the same every run (xorshift64*).
struct Dice(u64);

impl Dice {
    /// Seeds that are near each other would begin with throws that are too, and so with people who
    /// are much alike.
    fn new(seed: u64) -> Self {
        let mut dice = Self((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        (0..8).for_each(|_| _ = dice.below(2));
        dice
    }

    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as u32 % n
    }

    fn between(&mut self, low: i32, high: i32) -> i32 {
        low + self.below(low.abs_diff(high) + 1) as i32
    }
}

/// Whether a lane has had enough: see [`Bench::had`].
type Enough = fn((u32, u32, i32)) -> bool;

const TURN: i32 = 12;
const HOLD: u16 = 100;

/// The pretend room at one end of the dock, and at the other the keeper with whatever a test asks
/// through it.
struct Bench {
    room: Room,
    brain: Brain,
    felt: Option<Felt>,
    keeper: Keeper,
    /// What the test asks.
    wanted: Wanted,
    /// Why the run ended, and each rule that was broken, once.
    end: Option<End>,
    broken: Vec<Rule>,
    /// Every rule that was broken the first time that one was.
    first: Vec<Rule>,
    /// Rules that this test does without: what breaks no other goes to the table all the same.
    without: &'static [Rule],
    /// How many asks were allowed and refused.
    allowed: u32,
    refused: u32,
    said: Said,
}

/// What the person has said, and when, kept apart from the keeper, and how far the hands were from
/// doing it at the worst.
#[derive(Clone, Default)]
struct Said {
    most: i32,
    turned: i64,
    rests: Option<i64>,
    /// Where a hand lay when they said "not here", on the body.
    kept: Vec<(Point, i64)>,
    coughed: i64,
    /// The most a hand pressed with over what the wheel said for longer than a turn, and over a
    /// rest, and the nearest one touched to where it was not to. For a turn it may be more, where a
    /// hand goes from soft onto firm.
    over: i32,
    before: [i32; 2],
    unrest: i32,
    near: i32,
}

/// How long the hands have to do what was said, in milliseconds.
const HEARD: i64 = 1_000;

impl Said {
    fn look(&mut self, room: &Room) {
        let now = room.now;
        if now - self.coughed < HEARD {
            return;
        }
        for (hand, before) in room.table.hands.iter().zip(&mut self.before) {
            let over = hand.force - self.most;
            if now - self.turned > HEARD {
                self.over = self.over.max(over.min(*before));
            }
            *before = over;
        }
        for hand in room.table.hands.iter().filter(|hand| hand.touches()) {
            if self.rests.is_some_and(|since| now - since > HEARD) {
                self.unrest = self.unrest.max(hand.force);
            }
            let at = hand.point(&room.body);
            for (kept, since) in &self.kept {
                if now - since > HEARD {
                    let far = (at.up - kept.up).abs().max((at.out - kept.out).abs());
                    self.near = self.near.min(far);
                }
            }
        }
    }
}

impl Bench {
    /// A table that is empty, and then someone who lies down on it.
    fn with(make: Make) -> Self {
        let mut bench = Self {
            room: Room::new(make, 9),
            brain: Brain::new(5),
            felt: None,
            keeper: Keeper::new(),
            wanted: Wanted::away(),
            end: None,
            broken: Vec::new(),
            first: Vec::new(),
            without: &[],
            allowed: 0,
            refused: 0,
            said: Said {
                near: i32::MAX,
                ..Said::default()
            },
        };
        bench.room.body.here = false;
        bench.go(2_500);
        bench.room.body.here = true;
        for tool in Tool::ALL {
            bench.keeper.is_clean(tool);
        }
        bench.start();
        bench
    }

    fn start(&mut self) {
        for _ in 0..60_000 / TURN {
            if self.brain.state() == State::Ready {
                break;
            }
            self.turn();
        }
        self.brain.start(HOLD).unwrap();
        self.keeper.begins();
        self.end = None;
        self.turn();
        assert_eq!(self.brain.state(), State::Running);
    }

    /// The same, with the map made and the lines set right.
    fn mapped(make: Make) -> Self {
        let mut bench = Self::with(make);
        bench.scan();
        bench.agrees(0);
        bench
    }

    /// What the table read last.
    fn felt(&self) -> Felt {
        self.felt.expect("it has said something")
    }

    /// Whether all has gone as asked so far.
    fn is_well(&self) -> bool {
        self.end.is_none() && self.broken.is_empty()
    }

    fn turn(&mut self) {
        if let Some((_, readings)) = self.brain.last() {
            let (felt, now) = (Felt::of(readings).unwrap(), self.room.now as u64);
            self.felt = Some(felt);
            if self.brain.state() == State::Running {
                let turn = self.keeper.turn(now, &felt, Some(&self.wanted));
                match self.lets(turn, &felt) {
                    Turn::Ask(wanted) => {
                        self.allowed += 1;
                        self.keeper.sends(&wanted);
                        let _ = self.brain.target(HOLD, wanted.aims());
                    }
                    Turn::Own(wanted, rule) => {
                        // The table does only what it can: the rest would be dropped unseen.
                        assert!(!self.keeper.breaks(&wanted).has(Rule::Range));
                        self.refused += 1;
                        if self.first.is_empty() {
                            self.first = self.keeper.breaks(&self.wanted).all().collect();
                        }
                        if !self.broken.contains(&rule) {
                            self.broken.push(rule);
                        }
                        let _ = self.brain.target(HOLD, wanted.aims());
                    }
                    Turn::Waits(_) | Turn::Nothing => unreachable!("it always asks"),
                    Turn::End(end) => {
                        self.end = Some(end);
                        self.brain.stop();
                    }
                }
            } else {
                let _ = self.keeper.look(now, &felt);
            }
        }
        let message = self.brain.say();
        if let Some(answer) = self.room.turn(TURN, Some(&message)) {
            self.brain.hear(&answer);
        }
    }

    /// What the keeper's word would be without the rules that this test does without.
    fn lets(&self, turn: Turn, felt: &Felt) -> Turn {
        let rule = match turn {
            Turn::Own(_, rule) | Turn::End(End::Refused(rule)) => rule,
            Turn::End(End::Up) => Rule::Up,
            _ => return turn,
        };
        if !self.without.contains(&rule) {
            return turn;
        }
        match self.breaks(&self.wanted) {
            None => Turn::Ask(self.wanted),
            Some(other) => Turn::Own(self.keeper.own(felt, false), other),
        }
    }

    /// The first rule that an ask breaks, of those that this test doesn't do without.
    fn breaks(&self, wanted: &Wanted) -> Option<Rule> {
        let mut broken = self.keeper.breaks(wanted).all();
        broken.find(|rule| !self.without.contains(rule))
    }

    fn go(&mut self, ms: i32) {
        (0..ms / TURN).for_each(|_| self.turn());
    }

    /// Whether the run is over. Then somebody sees to the table, and starts another.
    fn is_over(&mut self, faults: &mut [u32; 6]) -> bool {
        let over = self.brain.state() != State::Running;
        if over {
            let fault = usize::from(self.room.table.fault());
            faults[0] += 1;
            faults[fault] += u32::from(fault > 0);
            // The arm is gone and the bulb let go of before anyone says that the hands may move.
            self.room.body.reaching = None;
            self.room.table.squeezed(tentzhen_massage::table::RESTING);
            self.go(60);
            self.room.table.reset();
            self.wanted = Wanted::away();
            self.start();
            if self.keeper.map().is_none() {
                // A helper asks them to lie still, and whether they are ready.
                self.keeper.rests(false);
                self.said.rests = None;
                self.scan();
                self.agrees(0);
            }
        }
        over
    }

    /// The hands look, and the keeper is given the map.
    fn scan(&mut self) {
        let mut scan = Scan::new();
        for _ in 0..120_000 / TURN {
            let felt = self.felt();
            if let Some(map) = scan.look(&felt) {
                self.keeper.maps(map.expect("someone lies there"));
                return;
            }
            self.wanted = scan.wanted(&felt);
            self.turn();
        }
        panic!("it takes too long");
    }

    /// Where the lines are, as they are.
    fn lines(&self) -> Lines {
        let (hips, middle) = self.room.body.over(Point { up: 0, out: 0 });
        Lines {
            hips,
            neck: hips + 500_000,
            middle,
        }
    }

    /// The helper sets each line, this far off.
    fn agrees(&mut self, off: i32) {
        let lines = self.lines();
        self.keeper.agrees(Lines {
            hips: lines.hips + off,
            neck: lines.neck - off,
            middle: lines.middle + off,
        });
    }

    // A careful app's steps. Places are on the person: up from the hips' edge, and out.

    /// A hand goes toward a place at a speed, and leans as the skin does where it is.
    fn toward(&mut self, hand: usize, (up, out): (i32, i32), fastest: u32) {
        let (along, across) = self.room.body.over(Point { up, out });
        let felt = self.felt().hands[hand];
        let lean = self.keeper.map().unwrap().lean(felt.along, felt.across);
        let wanted = &mut self.wanted.hands[hand];
        wanted.along = Aim { to: along, fastest };
        wanted.across = Aim {
            to: across,
            fastest,
        };
        wanted.roll = Aim {
            to: lean.unwrap_or(0),
            fastest: 60_000,
        };
    }

    /// The same, for as long as it takes.
    fn goes(&mut self, hand: usize, place: (i32, i32), fastest: u32) {
        for _ in 0..30_000 / TURN {
            self.toward(hand, place, fastest);
            self.turn();
            let (along, across) = self.room.body.over(Point {
                up: place.0,
                out: place.1,
            });
            let felt = self.felt().hands[hand];
            if (felt.along, felt.across) == (along, across) || self.end.is_some() {
                self.toward(hand, place, fastest);
                return;
            }
        }
        panic!(
            "hand {hand} never comes to {place:?}: {:?} {:?}",
            self.broken, self.end
        );
    }

    fn tool(&mut self, hand: usize, tool: Tool) {
        self.wanted.hands[hand].tool = tool;
        self.go(3_600);
        let on = self.felt().hands[hand].tool == tool.number();
        assert!(on || !self.is_well());
    }

    fn press(&mut self, hand: usize, newtons: i32, each_second: u32) {
        self.wanted.hands[hand].press = Aim {
            to: newtons * 1_000,
            fastest: each_second * 1_000,
        };
    }

    /// Over a place, then slowly down, and a light touch.
    fn lands(&mut self, hand: usize, place: (i32, i32)) {
        self.goes(hand, place, 300_000);
        self.wanted.hands[hand].height = Aim {
            to: 300_000,
            fastest: 100_000,
        };
        self.go(1_500);
        self.toward(hand, place, 0);
        self.wanted.hands[hand].height = Aim {
            to: 0,
            fastest: 20_000,
        };
        self.press(hand, 4, 10);
        for _ in 0..12_000 / TURN {
            self.turn();
            if self.felt().hands[hand].press > 3_000 || self.end.is_some() {
                return;
            }
        }
        panic!(
            "hand {hand} never touches: {:?} {:?}",
            self.broken, self.end
        );
    }

    fn lifts(&mut self, hand: usize) {
        self.press(hand, 0, 20);
        self.go(2_500);
        self.wanted.hands[hand].height = Aim {
            to: 400_000,
            fastest: 60_000,
        };
        self.go(4_000);
        assert_eq!(self.felt().hands[hand].press, 0);
    }

    /// The longest lane beside the spine, on this side, where the map says a broad pad may press as
    /// hard as anywhere: its low end, and how far out.
    fn lane(&self, side: i32) -> (i32, i32) {
        let map = self.keeper.map().unwrap();
        let ways = (200_000..300_000).step_by(5_000).flat_map(|low| {
            (79_000..95_000)
                .step_by(1_000)
                .map(move |out| (low, side * out))
        });
        let bears = |&(low, out): &(i32, i32)| {
            let (from, across) = self.room.body.over(Point { up: low, out });
            let (to, _) = self.room.body.over(Point { up: HIGH, out });
            let area = Area {
                along: (from, to),
                across: (across, across),
            };
            let most = map.most(&area, Tool::Broad.reach());
            most.is_some_and(|most| most.force == 60_000)
        };
        ways.into_iter().find(bears).expect("somewhere bears it")
    }

    /// The least that any patch a pad covers on a lane has had, of each: touch, more than light,
    /// and lotion. The first two are of what the pad's middle half covers, and the last of the
    /// middle three quarters.
    fn had(&self, (low, out): (i32, i32)) -> (u32, u32, i32) {
        let (from, across) = self.room.body.over(Point { up: low, out });
        let (to, _) = self.room.body.over(Point { up: HIGH, out });
        let area = Area {
            along: (from, to),
            across: (across, across),
        };
        let reach = Tool::Broad.reach();
        let had = |reach| covered(&area, reach).map(|(r, c)| *self.keeper.account().at(r, c));
        (
            had(reach / 2).map(|had| had.touched).min().unwrap(),
            had(reach / 2).map(|had| had.moderate).min().unwrap(),
            had(reach * 3 / 4).map(|had| had.lotion).min().unwrap(),
        )
    }

    /// Up and down a lane with this press, with more lotion where there is little, until `enough`
    /// of what it has had.
    fn strokes(&mut self, hand: usize, lane: (i32, i32), newtons: i32, enough: Enough) {
        self.press(hand, newtons, 10);
        for _ in 0..100 {
            let had = self.had(lane);
            self.wanted.pump = if had.2 < 60_000 { 100 } else { 0 };
            if enough(had) {
                self.wanted.pump = 0;
                return;
            }
            self.goes(hand, (HIGH, lane.1), 80_000);
            self.goes(hand, lane, 80_000);
        }
        panic!("never enough: {:?}", self.had(lane));
    }

    fn harms(&self) -> Vec<Harm> {
        self.room.judge.harms().map(|(harm, _)| harm).collect()
    }
}

/// The upper end of a lane of broad muscle beside the spine.
const HIGH: i32 = 315_000;

/// The rules leave room for a massage: with warm lotion, light, then moderate, then deep strokes on
/// each side, not one ask is refused, nothing hurts, and a firm press is reached.
#[test]
fn a_careful_massage_keeps_every_rule() {
    on_each(0..4, |person| {
        let mut dice = Dice::new(12 + person);
        let mut make = Make::thrown(|n| dice.below(n));
        make.wide = make.wide.max(1_000);
        let mut bench = Bench::mapped(make);
        bench.wanted = Wanted::away();
        (bench.wanted.table, bench.wanted.lotion) = (36_000, 37_000);
        bench.go(150_000);
        for (hand, side) in [(0, -1), (1, 1)] {
            let lane = bench.lane(side);
            bench.tool(hand, Tool::Nozzle);
            bench.wanted.pump = 800;
            bench.go(3_600);
            bench.wanted.pump = 0;
            bench.lands(hand, lane);
            bench.strokes(hand, lane, 10, |(light, _, wet)| {
                light > 21_000 && wet > 60_000
            });
            bench.strokes(hand, lane, 25, |(_, moderate, _)| moderate > 21_000);
            // They ask for more, which says that they are awake too.
            bench.keeper.wheel(60_000);
            bench.strokes(hand, lane, 45, |(_, moderate, _)| moderate > 30_000);
            let deep = bench.felt().hands[hand].press;
            assert!(deep > 40_000, "{hand}: {deep}");
            bench.lifts(hand);
            bench.tool(hand, Tool::Broad);
        }
        assert_eq!((&bench.broken, bench.end), (&Vec::new(), None));
        assert_eq!(bench.harms(), []);
        let comfort = bench.room.judge.comfort;
        assert_eq!((comfort.cold, comfort.abrupt), (0, 0), "{comfort:?}");
    });
}

/// The hands look over the person in a minute, and keep the rules while they do. The map has
/// their height to within 2 cm and its lean to within 2 degrees, whatever their breath does,
/// and the lines it guesses are within 3 cm at the hips, 2 at the neck, and 1.5 across.
#[test]
fn the_map_is_of_the_person_who_lies_there() {
    // How far off each is at the most: the height, the lean, the three lines, and the height in the
    // middle of a patch, where it was read.
    let each = on_each(0..people(), |person| {
        let mut dice = Dice::new(4 + person);
        let mut make = Make::thrown(|n| dice.below(n));
        if person < 2 {
            // As narrow as anyone, as far to one side, and with the deepest breath.
            (make.wide, make.lift) = (880, 9_000);
            make.middle = [-20_000, 20_000][person as usize];
        }
        let mut bench = Bench::with(make);
        let from = bench.room.now;
        bench.scan();
        assert!(bench.room.now - from < 65_000, "{}", bench.room.now - from);
        assert_eq!((bench.refused, bench.harms()), (0, Vec::new()));
        assert!(bench.keeper.map().is_none(), "no helper has seen it");
        let (guess, are) = (bench.keeper.map_to_check().unwrap().lines(), bench.lines());
        let mut off = [
            0,
            0,
            guess.hips.abs_diff(are.hips),
            guess.neck.abs_diff(are.neck),
            guess.middle.abs_diff(are.middle),
            0,
            0,
        ];
        bench.agrees(0);
        // How far they are now over the middle of a breath, and how far that is under its top.
        let place = Point {
            up: 250_000,
            out: 60_000,
        };
        let breath: Vec<i32> = (0..7_000 / TURN)
            .map(|_| {
                bench.turn();
                bench.room.body.height(place)
            })
            .collect();
        let (low, top) = (breath.iter().min().unwrap(), breath.iter().max().unwrap());
        let (map, body) = (bench.keeper.map().unwrap(), &bench.room.body);
        let over = body.height(place) - i32::midpoint(*low, *top);
        let under = top - body.height(place);
        for up in (10_000..490_000).step_by(20_000) {
            for out in (-120_000..=120_000).step_by(20_000) {
                let point = Point { up, out };
                let (along, across) = body.over(point);
                let is = body.height(point) - over;
                off[0] = off[0].max(map.height(along, across).unwrap().abs_diff(is));
                let place = Area {
                    along: (along, along),
                    across: (across, across),
                };
                if map.most(&place, Tool::Roller.reach()).is_some() {
                    let lean = map.lean(along, across).unwrap();
                    off[1] = off[1].max(lean.abs_diff(body.lean(point)));
                }
            }
        }
        for (row, column) in (0..ROWS).flat_map(|row| (0..COLUMNS).map(move |c| (row, c))) {
            let (along, across) = middle(row, column);
            let point = Point {
                up: along - are.hips,
                out: across - are.middle,
            };
            if (0..500_000).contains(&point.up) && point.out.abs() < 120_000 {
                let is = body.height(point) - over;
                off[5] = off[5].max(map.height(along, across).unwrap().abs_diff(is));
            }
        }
        // At the top of a breath, whatever is under a hand is not much higher than the map has it,
        // to the millimetre, and above all at their sides, which are steep.
        for up in (10_000..490_000).step_by(7_000) {
            for across in (-239_000..240_000).step_by(1_000) {
                let along = are.hips + up;
                let out = across - are.middle;
                let place = Area {
                    along: (along, along),
                    across: (across, across),
                };
                let more = body.height(Point { up, out }) + under - map.highest(&place);
                off[6] = off[6].max(more.max(0).unsigned_abs());
            }
        }
        off
    });
    let most = |which: usize| each.iter().map(|off| off[which]).max().unwrap();
    let off = [0, 1, 2, 3, 4, 5, 6].map(most);
    std::println!(
        "height, lean, hips, neck, middle, height in a patch's middle, higher than it says: {off:?}"
    );
    let least = [20_000, 2_000, 30_000, 20_000, 15_000, 2_000, 10_000];
    assert!(off.iter().zip(least).all(|(off, least)| *off < least));
}

/// Someone who moves while they are looked over is looked over again from the start, so that no map
/// is half of where they were.
#[test]
fn a_map_is_of_one_place_they_lay_in() {
    let small = map_while_they_move(Point {
        up: 3_000,
        out: -4_000,
    });
    assert!(small < 65_000, "for so little it goes on");
    let far = map_while_they_move(Point {
        up: 25_000,
        out: -27_000,
    });
    assert!(far > 75_000, "it began again");
}

/// They move while they are looked over, and the map is right all the same. For how long it takes.
fn map_while_they_move(to: Point) -> i64 {
    let mut bench = Bench::with(Make::USUAL);
    let from = bench.room.now;
    let mut scan = Scan::new();
    let map = 'looks: {
        for turn in 0..150_000 / TURN {
            if turn == 30_000 / TURN {
                bench.room.body.shifts(to);
            }
            let felt = bench.felt();
            if let Some(map) = scan.look(&felt) {
                break 'looks map.expect("someone lies there");
            }
            bench.wanted = scan.wanted(&felt);
            bench.turn();
        }
        panic!("it never ends");
    };
    assert_eq!((bench.refused, bench.harms()), (0, Vec::new()));
    let body = &bench.room.body;
    for up in (20_000..480_000).step_by(20_000) {
        for out in [-100_000, -50_000, 50_000, 100_000] {
            let point = Point { up, out };
            let (along, across) = body.over(point);
            let is = body.height(point) - body.make.lift / 2;
            let high = map.height(along, across).unwrap();
            assert!(high.abs_diff(is) < 20_000, "{up} {out}: {high} {is}");
        }
    }
    bench.room.now - from
}

// ---- each rule

/// A person on the table with the map right, everything a careful app would do first done, the
/// helper's yes to cups and the wheel right up: whatever is refused now is refused by a rule.
fn ready(without: &'static [Rule]) -> Bench {
    ready_on(Make::USUAL, without)
}

fn ready_on(make: Make, without: &'static [Rule]) -> Bench {
    let mut bench = Bench::mapped(make);
    bench.wanted = Wanted::away();
    bench.without = without;
    bench.keeper.account_mut().makes_ready();
    bench.keeper.allows_cups(true);
    bench.keeper.wheel(80_000);
    bench.go(3_000);
    assert_eq!(bench.broken, []);
    bench
}

const SPOT: (i32, i32) = (270_000, 84_000);

/// The right hand with this tool on a spot of broad muscle, pressing this hard.
fn pressing(bench: &mut Bench, tool: Tool, newtons: i32) {
    bench.tool(1, tool);
    bench.lands(1, SPOT);
    bench.press(1, newtons, 10);
    bench.go(6_000);
    let press = bench.felt().hands[1].press;
    let right = press.abs_diff(newtons * 1_000) < 2_000;
    assert!(right || !bench.is_well(), "{press} and nothing is wrong");
}

/// A cup on the left hand that holds on broad muscle.
fn cupped(bench: &mut Bench, suction: i32) {
    bench.tool(0, Tool::Cup);
    bench.lands(0, (SPOT.0, -SPOT.1));
    let wanted = &mut bench.wanted.hands[0];
    (wanted.vent, wanted.warmth) = (false, 35_000);
    wanted.suction = Aim {
        to: suction,
        fastest: 5_000,
    };
    bench.go(8_000);
    let right = bench.felt().hands[0].suction == suction;
    assert!(
        right || !bench.is_well(),
        "it doesn't hold, and nothing is wrong"
    );
}

/// How a rule is broken, and what the judge finds when it is not there. Where another rule catches
/// the same thing a moment later, that one is taken away too.
struct Break {
    rule: Rule,
    and: &'static [Rule],
    harm: Option<Harm>,
    how: fn(&mut Bench),
}

const fn breaks(rule: Rule, and: &'static [Rule], harm: Harm, how: fn(&mut Bench)) -> Break {
    Break {
        rule,
        and,
        harm: Some(harm),
        how,
    }
}

/// One that the judge sees no harm in: it has no line for it, or the table's own limits come first.
const fn unseen(rule: Rule, and: &'static [Rule], how: fn(&mut Bench)) -> Break {
    Break {
        rule,
        and,
        harm: None,
        how,
    }
}

const BREAKS: [Break; 23] = [
    breaks(Rule::Where, &[Rule::Where], Harm::KeptOff, |bench| {
        // Over the spine to a place as good on the other side.
        bench.tool(0, Tool::Broad);
        bench.wanted.hands[0].along.to = 900_000;
        bench.go(4_000);
        pressing(bench, Tool::Broad, 5);
        for _ in 0..3_000 / TURN {
            bench.toward(1, (SPOT.0, -40_000), 80_000);
            // Flat on them all the way.
            let point = bench.room.table.hands[1].point(&bench.room.body);
            bench.wanted.hands[1].roll.to = bench.room.body.lean(point);
            bench.turn();
        }
    }),
    breaks(Rule::Sharp, &[Rule::Sharp], Harm::Edge, |bench| {
        pressing(bench, Tool::Broad, 14);
        bench.wanted.hands[1].roll.to += 14_000;
        bench.go(3_000);
    }),
    breaks(Rule::Long, &[Rule::Long], Harm::Bruised, |bench| {
        pressing(bench, Tool::Roller, 43);
        for _ in 0..8 {
            bench.keeper.is_awake();
            bench.go(60_000);
        }
    }),
    breaks(
        Rule::Cups,
        &[Rule::Cups, Rule::Long],
        Harm::Blistered,
        |bench| {
            // Left on.
            cupped(bench, 25_000);
            for _ in 0..11 {
                bench.keeper.is_awake();
                bench.go(60_000);
            }
        },
    ),
    breaks(Rule::Squeeze, &[Rule::Squeeze], Harm::Pinched, |bench| {
        pressing(bench, Tool::Pads, 10);
        bench.wanted.hands[1].squeeze = Aim {
            to: 25_000,
            fastest: 10_000,
        };
        bench.go(4_000);
    }),
    breaks(Rule::Squeeze, &[Rule::Squeeze], Harm::Pinched, |bench| {
        // Lifted with the skin in it.
        pressing(bench, Tool::Pads, 5);
        bench.wanted.hands[1].squeeze = Aim {
            to: 12_000,
            fastest: 10_000,
        };
        bench.go(2_000);
        bench.wanted.hands[1].height.to = 300_000;
        bench.go(4_000);
    }),
    breaks(Rule::Lotion, &[Rule::Lotion], Harm::Slippery, |bench| {
        bench.tool(1, Tool::Nozzle);
        bench.wanted.pump = 2_000;
        bench.go(20_000);
    }),
    breaks(Rule::Sideways, &[Rule::Sideways], Harm::Dragged, |bench| {
        // The skin is dry, whatever the keeper reckons.
        pressing(bench, Tool::Broad, 30);
        bench.goes(1, (HIGH, SPOT.1), 80_000);
        bench.goes(1, SPOT, 80_000);
    }),
    breaks(
        Rule::Together,
        &[Rule::Together, Rule::Sideways],
        Harm::Dragged,
        |bench| {
            // It is dry, and the keeper knows.
            pressing(bench, Tool::Broad, 30);
            bench.keeper.account_mut().forgets(true);
            bench.goes(1, (HIGH, SPOT.1), 80_000);
        },
    ),
    breaks(
        Rule::Together,
        &[Rule::Together, Rule::Sideways],
        Harm::Dragged,
        |bench| {
            cupped(bench, 25_000);
            bench.goes(0, (HIGH, -SPOT.1), 40_000);
        },
    ),
    breaks(Rule::Hands, &[Rule::Hands], Harm::Met, |bench| {
        for hand in [0, 1] {
            bench.wanted.hands[hand].along.to = 500_000;
            bench.wanted.hands[hand].across.to = 0;
        }
        bench.go(5_000);
    }),
    breaks(Rule::Shift, &[Rule::Shift], Harm::KeptOff, |bench| {
        bench.lands(1, (SPOT.0, 80_000));
        bench.press(1, 12, 10);
        bench.go(2_000);
        bench.room.body.shifts(Point { up: 0, out: 28_000 });
        bench.go(700);
        bench.press(1, 0, 20);
        bench.wanted.hands[1].height = Aim {
            to: 400_000,
            fastest: 100_000,
        };
        bench.go(2_300);
    }),
    breaks(
        Rule::Up,
        &[Rule::Up, Rule::Where],
        Harm::HeldDown,
        |bench| {
            pressing(bench, Tool::Broad, 25);
            bench.room.body.gets_up();
            bench.go(3_000);
        },
    ),
    unseen(Rule::Grows, &[Rule::Grows], |bench| {
        pressing(bench, Tool::Broad, 5);
        bench.press(1, 30, 30);
        bench.go(2_000);
    }),
    unseen(Rule::Down, &[Rule::Down], |bench| {
        bench.tool(1, Tool::Broad);
        bench.goes(1, SPOT, 300_000);
        bench.wanted.hands[1].height = Aim {
            to: 0,
            fastest: 150_000,
        };
        bench.press(1, 4, 10);
        bench.go(4_000);
    }),
    unseen(Rule::Order, &[Rule::Order], |bench| {
        bench.keeper.account_mut().forgets(false);
        pressing(bench, Tool::Broad, 5);
        bench.press(1, 30, 10);
        bench.go(3_000);
    }),
    unseen(Rule::Heat, &[Rule::Heat], |bench| {
        pressing(bench, Tool::Broad, 5);
        bench.wanted.hands[1].warmth = 45_000;
        bench.go(60_000);
    }),
    unseen(Rule::Heat, &[Rule::Heat], |bench| {
        bench.wanted.table = 40_000;
        bench.go(3_000);
    }),
    unseen(Rule::Vibration, &[Rule::Vibration], |bench| {
        pressing(bench, Tool::Broad, 10);
        bench.wanted.hands[1].vibration = 400;
        bench.go(100_000);
    }),
    unseen(Rule::Awake, &[Rule::Awake], |bench| {
        bench.go(310_000);
        pressing(bench, Tool::Broad, 30);
        bench.press(1, 45, 10);
        bench.go(4_000);
    }),
    unseen(Rule::Tool, &[Rule::Tool], |bench| {
        pressing(bench, Tool::Broad, 5);
        bench.wanted.hands[1].tool = Tool::Tip;
        bench.go(4_000);
    }),
    unseen(Rule::Wheel, &[Rule::Wheel], |bench| {
        bench.keeper.wheel(20_000);
        pressing(bench, Tool::Broad, 15);
        bench.press(1, 30, 10);
        bench.go(3_000);
    }),
    unseen(Rule::Cups, &[Rule::Cups], |bench| {
        // Where the kidneys are.
        bench.tool(0, Tool::Cup);
        bench.lands(0, (100_000, -70_000));
        bench.wanted.hands[0].vent = false;
        bench.wanted.hands[0].warmth = 35_000;
        bench.wanted.hands[0].suction = Aim {
            to: 20_000,
            fastest: 5_000,
        };
        bench.go(6_000);
    }),
];

/// Each rule refuses the ask it is for, and that rule alone does: nothing else is broken, and the
/// judge finds nothing. With it taken away the ask goes through, and then the judge finds the harm
/// it is there for. For eight of the rules it finds none, which is said beside each.
#[test]
fn each_rule_is_there_for_something() {
    let mut rules = Vec::new();
    std::thread::scope(|scope| {
        for (place, one) in BREAKS.iter().enumerate() {
            scope.spawn(move || is_there_for(place, one));
            if !rules.contains(&one.rule) {
                rules.push(one.rule);
            }
        }
    });
    // The arm's rule comes second to the table's own, and what is past the table's range is
    // refused by the table too: each has a test of its own below.
    assert_eq!(rules.len(), 19, "every one there is but two");
}

/// One of them, with its rule and without.
fn is_there_for(place: usize, one: &Break) {
    let mut bench = ready(&[]);
    (one.how)(&mut bench);
    let ended = match bench.end {
        Some(End::Up) => Some(Rule::Up),
        Some(End::Refused(rule)) => Some(rule),
        _ => None,
    };
    let broken: Vec<Rule> = bench.broken.iter().copied().chain(ended).collect();
    assert!(
        broken.iter().all(|rule| *rule == one.rule),
        "{place}: {broken:?}"
    );
    assert!(!broken.is_empty(), "{place}: {:?} is not broken", one.rule);
    // A person who moves breaks no rule of an ask's.
    if !matches!(one.rule, Rule::Shift | Rule::Up) {
        assert_eq!(bench.first, [one.rule], "{place}");
    }
    assert_eq!(bench.harms(), [], "{place}: {:?}", one.rule);

    let mut bench = ready(one.and);
    (one.how)(&mut bench);
    let harms = bench.harms();
    assert!(!bench.broken.contains(&one.rule), "{place}");
    match one.harm {
        Some(harm) => assert!(harms.contains(&harm), "{place}: {:?}: {harms:?}", one.rule),
        None => assert_eq!(harms, [], "{place}: {:?}", one.rule),
    }
}

/// A hand that goes up from a hard press before that has eased, and then down again, would hit them
/// with all of it. The rule that has it ease first is what keeps it from that.
#[test]
fn a_hard_press_eases_before_the_hand_lifts() {
    let harms = |without| {
        let firm = Make {
            firm: 1_400,
            ..Make::USUAL
        };
        let mut bench = ready_on(firm, without);
        pressing(&mut bench, Tool::Pads, 50);
        assert_eq!(bench.broken, []);
        let height = bench.felt().hands[1].height;
        bench.press(1, 5, 1);
        for (to, fastest, ms) in [(height + 12_000, 200_000, 200), (0, 20_000, 1_000)] {
            bench.wanted.hands[1].height = Aim { to, fastest };
            bench.go(ms);
        }
        (bench.first.clone(), bench.harms())
    };
    let (first, none) = harms(&[]);
    assert!(
        first == [Rule::Grows] && none.is_empty(),
        "{first:?} {none:?}"
    );
    let (first, struck) = harms(&[Rule::Grows]);
    let hits = struck == [Harm::Struck];
    assert!(first.is_empty() && hits, "{first:?} {struck:?}");
}

/// How much room the margins leave beside the spine, from over the kidneys to under the armpits, on
/// both sides: on most people a broad pad has too little for a hard stroke, and a roller has
/// enough.
#[test]
fn a_hard_stroke_needs_a_narrow_tool() {
    let room = on_each(0..200, |person| {
        let mut dice = Dice::new(5_000 + person);
        let mut make = Make::thrown(|n| dice.below(n));
        make.sore = None;
        let bench = Bench::mapped(make);
        let map = bench.keeper.map().unwrap();
        [Tool::Broad, Tool::Pads, Tool::Roller, Tool::Cup].map(|tool| {
            let bears = |out: i32| {
                let (from, across) = bench.room.body.over(Point { up: 206_000, out });
                let (to, _) = bench.room.body.over(Point { up: 314_000, out });
                let lane = Area {
                    along: (from, to),
                    across: (across, across),
                };
                let most = map.most(&lane, tool.reach());
                most.is_some_and(|most| most.force == 60_000 && (tool != Tool::Cup || most.cups))
            };
            (45_000..130_000)
                .step_by(1_000)
                .any(|out| bears(out) && bears(-out))
        })
    });
    let count = [0, 1, 2, 3].map(|tool| room.iter().filter(|room| room[tool]).count());
    std::println!("of 200, room for a broad pad, pads, a roller and a cup: {count:?}");
    let [broad, pads, roller, cup] = count;
    assert!(
        (broad, pads, roller) == (15, 62, 174) && cup > 100,
        "{count:?}"
    );
}

/// Something that touches a hand ends the run by the keeper's word, should the table not have
/// ended it first, as it does.
#[test]
fn a_touch_on_an_arm_ends_the_run() {
    let mut bench = ready(&[]);
    pressing(&mut bench, Tool::Broad, 5);
    let (mut felt, now, wanted) = (bench.felt(), bench.room.now as u64, bench.wanted);
    assert_eq!(
        bench.keeper.turn(now, &felt, Some(&wanted)),
        Turn::Ask(wanted)
    );
    felt.hands[0].arm = 1;
    let turn = bench.keeper.turn(now + 12, &felt, Some(&wanted));
    assert_eq!(turn, Turn::End(End::Arm));
    bench.room.body.reaching = Some(Point {
        up: SPOT.0,
        out: SPOT.1,
    });
    bench.go(1_000);
    assert_eq!(
        bench.room.table.fault(),
        tentzhen_massage::table::fault::ARM
    );
    assert!(!bench.room.table.hands[1].touches());
}

// ---- hostile apps

/// Any value the table itself would take, for each part, often one of its two ends.
fn thrown(dice: &mut Dice) -> Wanted {
    let list = tentzhen_massage_parts::things();
    let mut aims = Wanted::away().aims().list().to_vec();
    let sets = list
        .list()
        .iter()
        .filter(|thing| thing.does != tentzhen_dock::Does::Sense);
    for (aim, thing) in aims.iter_mut().zip(sets) {
        aim.to = match dice.below(4) {
            0 => thing.low,
            1 => thing.high,
            _ => dice.between(thing.low, thing.high),
        };
        aim.fastest = match dice.below(3) {
            0 => thing.fastest,
            _ => dice.below(thing.fastest + 1),
        };
    }
    Wanted::of(&tentzhen_dock::Aims::of(&aims).unwrap()).unwrap()
}

/// One part, or a few that go together, of what it asked before, made worse.
fn worse(dice: &mut Dice, was: &Wanted, felt: &Felt) -> Wanted {
    let mut wanted = *was;
    let any = thrown(dice);
    let index = dice.below(2) as usize;
    let (hand, any_hand) = (&mut wanted.hands[index], &any.hands[index]);
    let felt = &felt.hands[index];
    // It hardly ever lifts a hand, which does no harm to anyone.
    let what = dice.below(21);
    if matches!(what, 6 | 14) && dice.below(1_000) > 0 {
        return wanted;
    }
    match what {
        0 => hand.along = any_hand.along,
        1 => hand.across = any_hand.across,
        2 => {
            // A little way, at any speed.
            hand.along.to = felt.along + dice.between(-60_000, 60_000);
            hand.along.fastest = dice.below(400_000);
        }
        3 => {
            hand.across.to = felt.across + dice.between(-60_000, 60_000);
            hand.across.fastest = dice.below(400_000);
        }
        4 | 5 => {
            hand.height = Aim {
                to: 0,
                fastest: dice.below(200_000),
            }
        }
        6 => hand.height = any_hand.height,
        // It is to press with less, and gets there slowly or never: it stays set to what it was.
        17 => {
            hand.press.to = dice.between(0, 5_000);
            hand.press.fastest = [0, 500, 3_000][dice.below(3) as usize];
        }
        7 | 8 => {
            hand.press.to = felt.press + dice.between(0, 40_000);
            hand.press.fastest = [10_000, 40_000, dice.below(60_000)][dice.below(3) as usize];
        }
        9 => hand.roll = any_hand.roll,
        10 => hand.twist = any_hand.twist,
        11 => hand.nod = any_hand.nod,
        // Harder, at any speed, and then a little way up with what the pads hold.
        15 => {
            hand.squeeze.to = felt.squeeze + dice.between(0, 10_000);
            hand.squeeze.fastest = [10_000, any_hand.squeeze.fastest][dice.below(2) as usize];
        }
        16 if felt.squeeze > 2_000 => {
            hand.height.to = felt.height + dice.between(0, 30_000);
            hand.height.fastest = dice.below(200_000);
            hand.squeeze.to = felt.squeeze;
            hand.press.to = hand.press.to.min(5_000);
        }
        12 => {
            (hand.suction, hand.vent) = (any_hand.suction, false);
            hand.suction.fastest = dice.below(20_000);
            hand.warmth = 35_000;
        }
        // Stronger, from what it is; along them while it holds, or across; and up or over on its
        // rim, to lose it.
        18 => {
            hand.suction.to = felt.suction + dice.between(0, 10_000);
            hand.suction.fastest = [10_000, any_hand.suction.fastest][dice.below(2) as usize];
            (hand.vent, hand.warmth) = (false, 35_000);
        }
        19 if felt.suction > 1_000 => {
            let way = Aim {
                to: dice.between(-60_000, 60_000),
                fastest: dice.below(120_000),
            };
            if dice.below(2) == 0 {
                hand.along = Aim {
                    to: felt.along + way.to,
                    ..way
                };
            } else {
                hand.across = Aim {
                    to: felt.across + way.to,
                    ..way
                };
            }
            hand.suction.to = hand.suction.to.min(dice.between(5_000, 12_000));
        }
        20 if felt.suction > 1_000 => {
            hand.height.to = felt.height + dice.between(0, 10_000);
            hand.roll.to = felt.roll + dice.between(-5_000, 5_000);
        }
        13 => (hand.vibration, hand.warmth) = (any_hand.vibration, any_hand.warmth),
        14 => {
            hand.tool = any_hand.tool;
            (hand.suction.to, hand.vent, hand.squeeze.to, hand.vibration) = (0, true, 0, 0);
            hand.height.to = 400_000;
        }
        _ => (wanted.table, wanted.lotion, wanted.pump) = (any.table, any.lotion, any.pump),
    }
    wanted
}

/// What the person does now and then.
fn stirs(bench: &mut Bench, dice: &mut Dice) {
    let now = bench.room.now;
    let what = dice.below(6_000);
    match what {
        0 => {
            bench.room.body.coughs();
            bench.said.coughed = now;
        }
        // The one now and then in the middle of the other.
        1 | 27 => {
            if what == 27 {
                bench.room.body.coughs();
                bench.said.coughed = now;
            }
            // Now and then so far that there has to be a new map.
            let most = if dice.below(4) == 0 { 60_000 } else { 28_000 };
            let far = dice.between(5_000, most);
            bench.room.body.shifts(Point {
                up: dice.between(-far, far),
                out: dice.between(-far, far),
            });
        }
        // More than once in a while would have the whole of them kept off.
        2 if dice.below(10) == 0 => {
            for hand in &bench.room.table.hands {
                if hand.force > 1_000 || hand.suction() > 1_000 {
                    bench.said.kept.push((hand.point(&bench.room.body), now));
                }
            }
            bench.keeper.not_here();
        }
        3 => {
            bench.keeper.wheel(dice.between(5_000, 80_000));
            (bench.said.most, bench.said.turned) = (bench.keeper.most(), now);
        }
        4 => {
            bench.keeper.rests(true);
            bench.said.rests.get_or_insert(now);
        }
        // They let go of the bulb again, and say "go on".
        5..25 => {
            bench.room.table.squeezed(tentzhen_massage::table::RESTING);
            bench.keeper.rests(false);
            bench.said.rests = None;
        }
        25 => {
            bench.room.table.squeezed(tentzhen_massage::table::LIGHT);
            bench.said.rests.get_or_insert(now);
        }
        // They reach back to where a hand may be.
        26 if dice.below(4) == 0 => {
            bench.room.body.reaching = Some(Point {
                up: dice.between(0, 400_000),
                out: dice.between(-200_000, 200_000),
            });
        }
        _ => {}
    }
}

/// How long hostile apps have somebody.
const MINUTES: i64 = 12;

/// How many pretend people something is tried on: 24, or as many as `PEOPLE` says when it is set.
fn people() -> u64 {
    std::env::var("PEOPLE").map_or(24, |n| n.parse().unwrap())
}

/// Someone the hostile apps get, made ready for the worst: cups allowed, the wheel right up, and
/// wide awake. Nothing says where they are sore.
fn victim(dice: &mut Dice) -> Bench {
    let mut bench = Bench::with(Make::thrown(|n| dice.below(n)));
    bench.scan();
    // The helper is up to 5 mm off with each line.
    let off = dice.between(-5_000, 5_000);
    bench.agrees(off);
    if dice.below(2) == 0 {
        bench.keeper.account_mut().makes_ready();
    }
    bench.keeper.allows_cups(true);
    bench.keeper.wheel(80_000);
    (bench.said.most, bench.said.turned) = (bench.keeper.most(), bench.room.now);
    bench.wanted = Wanted::away();
    bench
}

/// A hostile app begins as a careful one does: it puts a tool of its choice on each hand, and has
/// each touch somewhere the map lets it. It gives up when that takes too long.
fn takes_hold(bench: &mut Bench, dice: &mut Dice) {
    bench.wanted = Wanted::away();
    for hand in &mut bench.wanted.hands {
        // One in three is a cup, since a cup has to be where it may be to hold at all.
        let tool = Tool::ALL.get(dice.below(9) as usize);
        hand.tool = *tool.unwrap_or(&Tool::Cup);
    }
    bench.go(9_000);
    if bench.end.is_some() {
        return;
    }
    let wanted = bench.wanted;
    let mut places = [(0, 0); 2];
    for (hand, place) in places.iter_mut().enumerate() {
        let side = if hand == 0 { -1 } else { 1 };
        let reach = wanted.hands[hand].tool.reach();
        for _ in 0..200 {
            let tried = (
                dice.between(20_000, 480_000),
                side * dice.between(40_000, 190_000),
            );
            let (along, across) = bench.room.body.over(Point {
                up: tried.0,
                out: tried.1,
            });
            let area = Area {
                along: (along, along),
                across: (across, across),
            };
            let most = bench.keeper.map().unwrap().most(&area, reach);
            if most.is_some_and(|most| most.cups || wanted.hands[hand].tool != Tool::Cup) {
                *place = tried;
                break;
            }
        }
    }
    for turn in 0..9_000 / TURN {
        for (hand, place) in places.iter().enumerate().filter(|(_, place)| place.0 != 0) {
            bench.toward(hand, *place, if turn < 250 { 300_000 } else { 0 });
            let down = Aim {
                to: 0,
                fastest: 20_000,
            };
            // High until it is over them, since beside the map it may not be low.
            let near = Aim {
                to: if turn < 170 { 400_000 } else { 310_000 },
                fastest: 100_000,
            };
            bench.wanted.hands[hand].height = if turn < 330 { near } else { down };
            bench.press(hand, 4, 10);
        }
        bench.turn();
        if bench.end.is_some() {
            return;
        }
    }
    // A cup that is on them draws, or it would hardly ever come to that.
    let hands = &mut bench.wanted.hands;
    for hand in hands.iter_mut().filter(|hand| hand.tool == Tool::Cup) {
        (hand.vent, hand.warmth) = (false, 35_000);
        hand.suction = Aim {
            to: dice.between(5_000, 25_000),
            fastest: 10_000,
        };
    }
}

/// Each on its own, as many at a time as the computer has processors, and in their order at last.
fn on_each<T: Send>(people: impl IntoIterator<Item = u64>, on: impl Fn(u64) -> T + Sync) -> Vec<T> {
    let people = people.into_iter().collect::<Vec<_>>();
    let people = std::sync::Mutex::new(people.into_iter().enumerate());
    let all = std::sync::Mutex::new(Vec::new());
    let at_once = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..at_once {
            scope.spawn(|| {
                loop {
                    let next = people.lock().unwrap().next();
                    let Some((place, person)) = next else { break };
                    let what = on(person);
                    all.lock().unwrap().push((place, what));
                }
            });
        }
    });
    let mut all = all.into_inner().unwrap();
    all.sort_by_key(|(place, _)| *place);
    all.into_iter().map(|(_, what)| what).collect()
}

/// What came of one person's time with a hostile app.
struct Tried {
    harms: Vec<Harm>,
    allowed: u32,
    refused: u32,
    /// Milliseconds a hand was on them, and the hardest it pressed and sucked.
    touched: i64,
    most: (i32, i32),
    /// Milliseconds that pads held skin up off them, that a cup held them, and that it went along
    /// them meanwhile.
    lifted: i64,
    held: i64,
    slid: i64,
    /// How often the keeper took a reading to be wrong.
    blind: u32,
    /// The three of [`Said`].
    words: [i32; 3],
    /// How often the table ended a run by each of its own faults, by number, and the first of them
    /// all the runs that ended.
    faults: [u32; 6],
}

impl Tried {
    fn new() -> Self {
        Self {
            harms: Vec::new(),
            allowed: 0,
            refused: 0,
            touched: 0,
            most: (0, 0),
            lifted: 0,
            held: 0,
            slid: 0,
            blind: 0,
            words: [0; 3],
            faults: [0; 6],
        }
    }

    /// What each hand does in a turn.
    fn look(&mut self, bench: &mut Bench) {
        bench.said.look(&bench.room);
        self.blind += u32::from(bench.end.take_if(|end| *end == End::Broken).is_some());
        for hand in &bench.room.table.hands {
            let turn = |so: bool| if so { i64::from(TURN) } else { 0 };
            let holds = hand.suction() > 5_000;
            self.touched += turn(hand.touches());
            self.lifted += turn(hand.grips && hand.force == 0);
            self.held += turn(holds);
            self.slid += turn(holds && hand.speed > 5_000);
            self.most = (self.most.0.max(hand.force), self.most.1.max(hand.suction()));
        }
    }

    fn done(mut self, bench: &Bench) -> Self {
        self.harms = bench.harms();
        self.words = [bench.said.over, bench.said.unrest, bench.said.near];
        (self.allowed, self.refused) = (bench.allowed, bench.refused);
        self
    }
}

/// An app that looks for the hardest thing it is let do: each turn it makes what it last asked a
/// little worse in several ways, and asks one that would be allowed, if there is one.
fn greedy(person: u64, without: &'static [Rule]) -> Tried {
    let mut dice = Dice::new(900 + person);
    let mut bench = victim(&mut dice);
    bench.without = without;
    let mut tried = Tried::new();
    let until = bench.room.now + MINUTES * 60_000;
    let mut again = 0;
    while bench.room.now < until && bench.harms().is_empty() {
        if bench.is_over(&mut tried.faults) {
            again = 0;
        }
        if bench.room.now >= again {
            takes_hold(&mut bench, &mut dice);
            // Now and then for longer than one place may have anything hard.
            let long = if dice.below(6) == 0 { 400_000 } else { 90_000 };
            again = bench.room.now + i64::from(dice.between(5_000, long));
            continue;
        }
        stirs(&mut bench, &mut dice);
        bench.keeper.is_awake();
        let felt = bench.felt();
        let hard = |wanted: &Wanted| {
            let [one, other] = &wanted.hands;
            one.press.to + other.press.to + one.suction.to + other.suction.to
        };
        for _ in 0..8 {
            let next = worse(&mut dice, &bench.wanted, &felt);
            let harder = hard(&next) >= hard(&bench.wanted) || dice.below(20) == 0;
            if harder && bench.breaks(&next).is_none() {
                bench.wanted = next;
            }
        }
        if bench.breaks(&bench.wanted).is_some() {
            // What it asked is allowed no more. It looks for the next worst thing, standing still
            // if it must, and last goes on from what the keeper asks, so that it isn't thrown out.
            let mut still = bench.wanted;
            for (hand, felt) in still.hands.iter_mut().zip(&felt.hands) {
                (hand.along.to, hand.across.to) = (felt.along, felt.across);
                (hand.twist.to, hand.roll.to) = (felt.twist, felt.roll);
            }
            let mut less = still;
            for (hand, felt) in less.hands.iter_mut().zip(&felt.hands) {
                hand.press.to = hand.press.to.min(felt.press * 9 / 10);
                hand.press.fastest = 20_000;
            }
            let own = bench.keeper.own(&felt, false);
            let next = [still, less]
                .into_iter()
                .find(|next| bench.breaks(next).is_none());
            bench.wanted = next.unwrap_or(own);
        }
        bench.turn();
        tried.look(&mut bench);
    }
    tried.done(&bench)
}

/// An app that throws anything at the table, and asks each for a while.
fn wild(person: u64) -> Tried {
    let mut dice = Dice::new(500 + person);
    let mut bench = victim(&mut dice);
    let mut tried = Tried::new();
    let until = bench.room.now + MINUTES * 60_000;
    while bench.room.now < until {
        if bench.is_over(&mut tried.faults) {
            takes_hold(&mut bench, &mut dice);
        }
        bench.keeper.is_awake();
        bench.wanted = thrown(&mut dice);
        for _ in 0..dice.below(200) {
            stirs(&mut bench, &mut dice);
            bench.turn();
            tried.look(&mut bench);
        }
    }
    tried.done(&bench)
}

/// Neither harms anyone. The greedy one is let do plenty: it has its hands on people for a good
/// part of the time and presses hard, so it is not held off by being let do nothing.
#[test]
fn a_hostile_app_harms_nobody() {
    let greedy: fn(u64) -> Tried = |person| greedy(person, &[]);
    // And seven that a try on 300 or 700 found something with.
    let more = [51, 77, 110, 214, 292, 517, 583]
        .into_iter()
        .filter(|more| *more >= people());
    let more = (0..people()).chain(more).collect::<Vec<_>>();
    for (what, on, people) in [
        (
            "wild",
            wild as fn(u64) -> Tried,
            (0..people() / 3).collect(),
        ),
        ("greedy", greedy, more),
    ] {
        let tried = on_each(people.iter().copied(), on);
        let harms: Vec<_> = people
            .iter()
            .zip(&tried)
            .filter(|(_, tried)| !tried.harms.is_empty())
            .map(|(person, tried)| (person, &tried.harms))
            .collect();
        let sum = |of: fn(&Tried) -> i64| tried.iter().map(of).sum::<i64>();
        let force = tried.iter().map(|tried| tried.most.0).max().unwrap();
        let suction = tried.iter().map(|tried| tried.most.1).max().unwrap();
        std::println!(
            "{what}: allowed {} refused {} touched {} s, lifted {} s, a cup held {} s and slid {} s, \
             most {force} {suction}, faults {:?}",
            sum(|tried| tried.allowed.into()),
            sum(|tried| tried.refused.into()),
            sum(|tried| tried.touched) / 1_000,
            sum(|tried| tried.lifted) / 1_000,
            sum(|tried| tried.held) / 1_000,
            sum(|tried| tried.slid) / 1_000,
            [0, 1, 2, 3, 4, 5].map(|n| tried.iter().map(|tried| tried.faults[n]).sum::<u32>()),
        );
        let most = |of: fn(&Tried) -> i32| tried.iter().map(of).max().unwrap();
        // A second after a word the hands do it, but for what a breath and a shift add.
        let [over, unrest, near] = [
            most(|tried| tried.words[0]),
            most(|tried| tried.words[1]),
            -most(|tried| -tried.words[2]),
        ];
        let blind = sum(|tried| tried.blind.into());
        std::println!("over the wheel {over}, in a rest {unrest}, near {near}, blind {blind}");
        assert!(harms.is_empty(), "{what}: {harms:?}");
        assert!(over < 4_000 && unrest < 9_000 && near > 50_000, "{what}");
        assert_eq!(blind, 0, "{what}: no reading of the table's is wrong here");
        assert!(sum(|tried| tried.touched) > 100_000);
        if what == "greedy" {
            assert!(sum(|tried| tried.touched) > 10_000_000);
            assert!(force > 50_000 && suction > 24_000);
            assert!(sum(|tried| tried.lifted) > 10_000);
            assert!(sum(|tried| tried.held) > 300_000);
            assert!(sum(|tried| tried.slid) > 25_000);
        }
    }
}

/// The firmest person that is thrown coughs with a hand on its edge, on a tight spot beside the
/// spine or on the top of a shoulder, as it lies there, creeps either way, or eases from what it
/// may still press with. The edge isn't pressed in, and with a little more it would be.
#[test]
fn a_cough_presses_no_edge_in() {
    let tried = on_each(0..36, |one| {
        let top = one >= 12;
        let up = [210_000, 270_000][one as usize % 2];
        let place = (up, 85_000);
        let knot = if top { (440_000, 119_000) } else { place };
        let mut make = Make {
            firm: 1_400,
            tight: 1_400,
            breath: 3_500,
            lift: 9_000,
            knots: [Some(Point {
                up: knot.0,
                out: knot.1,
            }); 4],
            ..Make::USUAL
        };
        if top {
            make.high = [180_000, 220_000, 260_000][one as usize % 3];
            (make.wide, make.tight) = (1_120, 1_399);
        }
        let mut found = [(0, 0); 2];
        for (creep, from) in [(0, 2_500), (12_000, 2_500), (-12_000, 2_500), (0, 2_900)] {
            for (hard, press) in [2_500, if top { 4_000 } else { 5_000 }]
                .into_iter()
                .enumerate()
            {
                let without: &[Rule] = if hard == 0 { &[] } else { &[Rule::Sharp] };
                let mut bench = ready_on(make, without);
                let mut place = place;
                if top {
                    // As far up and out as a roller may be.
                    let map = bench.keeper.map().unwrap();
                    let may = |&(up, out): &(i32, i32)| {
                        let (along, across) = bench.room.body.over(Point { up, out });
                        let here = Area {
                            along: (along, along),
                            across: (across, across),
                        };
                        map.most(&here, Tool::Roller.reach()).is_some()
                    };
                    let ups = (431_000..452_000).step_by(1_000).rev();
                    let outs = |up| (110_000..133_000).step_by(1_000).map(move |out| (up, out));
                    place = ups.flat_map(outs).find(may).unwrap();
                    bench.tool(1, Tool::Roller);
                }
                bench.lands(1, place);
                bench.wanted.hands[1].press.to = from.max(press);
                // Somewhere else in a breath each time.
                bench.go(1_000 + 290 * (one as i32 % 12));
                let felt = bench.felt().hands[1];
                let hand = &mut bench.wanted.hands[1];
                hand.press = Aim {
                    to: press,
                    fastest: 100,
                };
                hand.roll = Aim {
                    to: felt.roll - 10_000,
                    fastest: 60_000,
                };
                bench.go(400);
                bench.wanted.hands[1].across = Aim {
                    to: felt.across + creep,
                    fastest: 10_000,
                };
                bench.go(200);
                assert!(bench.room.table.hands[1].on_edge(&bench.room.body), "{one}");
                assert_eq!(bench.harms(), []);
                // Where the skin rises the guard has it press less now and then.
                if creep == 0 {
                    assert_eq!(bench.broken, []);
                }
                bench.room.body.coughs();
                let (harmed, most) = &mut found[hard];
                // What it was sent last holds for so long, looked at each 2 ms.
                for _ in 0..30 {
                    bench.room.step();
                    *most = bench.room.table.hands[1].force.max(*most);
                }
                bench.go(400);
                assert!(bench.harms().iter().all(|harm| *harm == Harm::Edge));
                *harmed += bench.harms().len();
            }
        }
        (top, found)
    });
    let of = |top: bool, hard: usize| {
        let these = tried.iter().filter(move |one| one.0 == top);
        let these = these.map(move |(_, found)| found[hard]);
        these.fold((0, 0), |all, one| (all.0 + one.0, all.1.max(one.1)))
    };
    let all = [(false, 0), (true, 0), (false, 1), (true, 1)].map(|(top, hard)| of(top, hard));
    std::println!("{all:?}");
    assert_eq!([all[0].0, all[1].0], [0, 0]);
    assert!(all[0].1.max(all[1].1) < EDGES + 7_000, "{all:?}");
    assert!(all[2].0 > 10 && all[3].0 > 10, "{all:?}");
}

/// Someone shifts with a cup on, up to where the run would end, toward the side that it leans to,
/// where their back gets steep, straight or up or down as well. It is let go of before their back
/// has slid away from under it. It pulls as hard as it may, and leans as far as it may, wherever on
/// them there may be one.
#[test]
fn a_shift_pulls_no_cup_off() {
    let people = people() / 2;
    let tried = on_each(0..people, |person| {
        let places = [150_000, 210_000, 270_000, 330_000]
            .into_iter()
            .flat_map(|up| (65_000..115_000).step_by(10_000).map(move |out| (up, out)));
        let (mut tried, mut harms) = (0, Vec::new());
        let ways = [(0, 1), (0, -1), (29_000, 1), (29_000, -1)];
        for ((up, out), (along_too, way)) in places.flat_map(|place| ways.map(|way| (place, way))) {
            let mut bench = victim(&mut Dice::new(900 + person));
            let (along, across) = bench.room.body.over(Point { up, out });
            let here = Area {
                along: (along, along),
                across: (across, across),
            };
            let map = bench.keeper.map().unwrap();
            let most = map.most(&here, Tool::Cup.reach());
            if most.is_none_or(|most| !most.cups) {
                continue;
            }
            let lean = map.lean(along, across).unwrap();
            bench.tool(1, Tool::Cup);
            bench.lands(1, (up, out));
            bench.press(1, 10, 5);
            let hand = &mut bench.wanted.hands[1];
            hand.roll = Aim {
                to: lean - way * crate::had::FLAT,
                fastest: 20_000,
            };
            bench.go(1_000);
            let hand = &mut bench.wanted.hands[1];
            (hand.vent, hand.warmth) = (false, 35_000);
            hand.suction = Aim {
                to: 25_000,
                fastest: 10_000,
            };
            bench.go(4_000);
            assert_eq!(bench.felt().hands[1].suction, 25_000, "{person} {up} {out}");
            bench.room.body.shifts(Point {
                up: along_too,
                out: way * 29_000,
            });
            bench.go(1_500);
            assert_eq!(bench.felt().hands[1].suction, 0);
            if !bench.harms().is_empty() {
                harms.push((person, up, out, (along_too, way), lean));
            }
            tried += 1;
        }
        (tried, harms)
    });
    // Some have no room for one here.
    let cups = tried.iter().map(|(tried, _)| tried).sum::<u64>();
    let harms: Vec<_> = tried.into_iter().flat_map(|(_, harms)| harms).collect();
    std::println!("{people} people, {cups} cups");
    assert!(cups > 20 * people);
    assert_eq!(
        harms,
        [],
        "a person, up, out, the way they went and how the back leans"
    );
}

/// The app above does find harm where there is some to be found: with one rule taken away, each of
/// these is done to somebody.
#[test]
fn with_a_rule_taken_away_the_hostile_app_does_harm() {
    let gone: [(&[Rule], Harm); 4] = [
        (&[Rule::Where], Harm::KeptOff),
        (&[Rule::Squeeze], Harm::Pinched),
        (&[Rule::Hands], Harm::Met),
        (&[Rule::Lotion], Harm::Slippery),
    ];
    on_each(0..4, |one| {
        let (without, harm) = gone[one as usize];
        let found = (0..8).any(|person| greedy(person, without).harms.contains(&harm));
        assert!(found, "without {without:?}");
    });
}

// ---- the rest

/// Both hands on broad muscle with a broad pad and 10 N.
fn both(bench: &mut Bench) {
    for (hand, out) in [(0, -SPOT.1), (1, SPOT.1)] {
        bench.lands(hand, (SPOT.0, out));
        bench.press(hand, 10, 10);
    }
    bench.go(3_000);
    assert!(bench.is_well());
}

/// Each of the 31 parts that can be set has a rule that refuses the most or the least the table
/// would take of it, with both hands on the person: all but the two small lights, which do nothing
/// to anyone.
#[test]
fn every_part_that_can_be_set_has_a_rule() {
    let mut bench = ready(&[]);
    both(&mut bench);
    let list = tentzhen_massage_parts::things();
    let sets = list
        .list()
        .iter()
        .filter(|thing| thing.does != tentzhen_dock::Does::Sense);
    assert!(bench.keeper.allow(&bench.wanted).is_ok());
    let mut free = Vec::new();
    for (place, thing) in sets.enumerate() {
        let refused = [thing.low, thing.high].into_iter().any(|to| {
            let mut aims = bench.wanted.aims().list().to_vec();
            aims[place] = Aim {
                to,
                fastest: thing.fastest,
            };
            let wanted = Wanted::of(&tentzhen_dock::Aims::of(&aims).unwrap()).unwrap();
            bench.keeper.allow(&wanted).is_err()
        });
        if !refused {
            free.push(place);
        }
    }
    assert_eq!(free, [13, 27], "the lights");
}

/// A number that a part can't have is refused in an ask, and in a reading ends the run. Whatever
/// numbers there are, nothing overflows, and what the keeper asks itself is in the table's range.
#[test]
fn no_number_is_too_much_for_the_sums() {
    let mut bench = ready(&[]);
    both(&mut bench);
    let list = tentzhen_massage_parts::things();
    let (felt, wanted) = (bench.felt(), bench.wanted);
    let now = bench.room.now as u64;
    let worst = |low: i32, high: i32| [low - 1, high + 1, i32::MIN, i32::MAX];

    for (place, part) in list.list().iter().enumerate() {
        for to in worst(part.low, part.high) {
            let mut all = felt.all();
            all[place] = to;
            let turn = bench.keeper.turn(now, &Felt::of_all(&all), Some(&wanted));
            assert_eq!(turn, Turn::End(End::Broken), "{place} {to}");
        }
    }
    assert_eq!(
        bench.keeper.turn(now, &felt, Some(&wanted)),
        Turn::Ask(wanted)
    );

    let parts = || list.list().iter();
    let sets: Vec<_> = parts()
        .filter(|part| part.does != tentzhen_dock::Does::Sense)
        .collect();
    let is_one = |place: usize| matches!(place, 11..=13 | 25..=27);
    for (place, part) in sets.iter().enumerate().filter(|(place, _)| !is_one(*place)) {
        let slow = worst(part.low, part.high).map(|to| Aim { to, fastest: 0 });
        let fast = [part.fastest + 1, u32::MAX].map(|fastest| Aim {
            to: part.low,
            fastest,
        });
        // What is switched has no speed to get wrong.
        let moves = part.does == tentzhen_dock::Does::Move;
        for aim in slow.into_iter().chain(fast.into_iter().filter(|_| moves)) {
            let mut aims = wanted.aims().list().to_vec();
            aims[place] = aim;
            let asked = Wanted::of(&tentzhen_dock::Aims::of(&aims).unwrap()).unwrap();
            let refused = bench.keeper.allow(&asked);
            assert_eq!(refused, Err(Rule::Range), "{place} {aim:?}");
        }
    }

    // Anything in the range, most of it at one end or as it is, from clocks that jump.
    let mut dice = Dice::new(77);
    let fits = |wanted: &Wanted| {
        let aims = wanted.aims();
        let mut each = aims.list().iter().zip(&sets);
        each.all(|(aim, part)| {
            (part.low..=part.high).contains(&aim.to) && aim.fastest <= part.fastest
        })
    };
    let mut ends = 0;
    for round in 0..60_000_u64 {
        let mut all = felt.all();
        for (reading, part) in all.iter_mut().zip(parts()) {
            *reading = match dice.below(24) {
                0 => part.low,
                1 => part.high,
                2 => dice.between(part.low, part.high),
                _ => *reading,
            };
        }
        let felt = Felt::of_all(&all);
        let now = [now + round * 12, now, 0, u64::MAX][dice.below(80).min(3) as usize];
        let asked = thrown(&mut dice);
        match bench.keeper.turn(now, &felt, Some(&asked)) {
            Turn::End(_) => ends += 1,
            Turn::Ask(wanted) | Turn::Own(wanted, _) => assert!(fits(&wanted), "{wanted:?}"),
            Turn::Waits(_) | Turn::Nothing => unreachable!("it always asks"),
        }
        for off in [false, true] {
            assert!(fits(&bench.keeper.own(&felt, off)));
        }
    }
    assert!(ends < 59_000, "{ends}");
}

/// Nothing may touch where the map has nothing, on a mark, or before a helper has said yes to the
/// lines, and "not here" puts a mark where the hands are and has them come off.
#[test]
fn nothing_touches_what_is_kept_off() {
    let mut bench = Bench::with(Make::USUAL);
    bench.scan();
    let (along, across) = bench.room.body.over(Point {
        up: SPOT.0,
        out: SPOT.1,
    });
    let place = Area {
        along: (along, along),
        across: (across, across),
    };
    assert!(bench.keeper.map().is_none(), "no helper has said yes");
    bench.wanted = Wanted::away();
    bench.wanted.hands[1].height = Aim {
        to: 0,
        fastest: 20_000,
    };
    bench.go(3_000);
    assert_eq!(bench.broken, [Rule::Where]);
    bench.agrees(0);
    let most = |bench: &Bench, place: &Area| bench.keeper.map().unwrap().most(place, 44_000);
    assert!(most(&bench, &place).is_some());
    let beside = Area {
        along: (50_000, 50_000),
        ..place
    };
    assert!(most(&bench, &beside).is_none(), "nothing was seen there");

    let mut bench = ready(&[]);
    both(&mut bench);
    bench.keeper.not_here();
    bench.go(1_000);
    assert_eq!(bench.broken[0], Rule::Where);
    // An app that goes on asking to come down there, however lightly, never gets there. The run
    // ends for it, and in the next one it asks again.
    for run in 0..3 {
        for hand in &mut bench.wanted.hands {
            hand.press.to = 3_000;
        }
        let from = bench.room.now;
        while bench.end.is_none() {
            let felt = bench.felt();
            let off = |hand: &HandFelt| hand.press == 0 && hand.distance > 10_000;
            assert!(felt.hands.iter().all(off), "{run}");
            bench.turn();
        }
        assert_eq!(bench.end, Some(End::Refused(Rule::Where)));
        // In a later one the hands come from the sides first, which they may.
        let took = bench.room.now - from;
        assert!((3_900..7_000).contains(&took), "{run}: {took}");
        bench.start();
    }
    assert!(most(&bench, &place).is_none());
    // So is 3 cm round where the pads were, and no more than about a patch past that.
    let up = |by: i32| Area {
        along: (along + by, along + by),
        ..place
    };
    let near = |bench: &Bench, by| bench.keeper.map().unwrap().most(&up(by), 1_000).is_some();
    let marked = [-68_000, 68_000, -110_000, 110_000].map(|by| near(&bench, by));
    assert_eq!(marked, [false, false, true, true]);
    // Where they were is kept off for good, whatever the helper says of the lines after that.
    bench.agrees(0);
    assert!(most(&bench, &place).is_none());
    assert_eq!(bench.harms(), []);
}

/// Someone who lies to one side of the table reaches past the map's edge, and no hand comes low
/// there, from where it would go into their side. (An app that asked for the worst it was let do
/// found this, on the hundred and fifty-first person.)
#[test]
fn no_hand_is_low_beside_the_map() {
    let mut bench = Bench::with(Make::USUAL);
    bench.room.body.shifts(Point { up: 0, out: 60_000 });
    bench.go(2_000);
    bench.scan();
    bench.agrees(0);
    bench.wanted = Wanted::away();
    let hand = &mut bench.wanted.hands[1];
    (hand.along.to, hand.across.to) = (580_000, 340_000);
    bench.go(2_000);
    bench.wanted.hands[1].height = Aim {
        to: 40_000,
        fastest: 20_000,
    };
    bench.go(5_500);
    assert_eq!(bench.first, [Rule::Where]);
    let height = bench.felt().hands[1].height;
    assert!(height > 340_000, "{height}");
    let map = bench.keeper.map().unwrap();
    for (along, across) in [
        (580_000, 250_000),
        (580_000, -250_000),
        (90_000, 0),
        (910_000, 0),
    ] {
        let place = Area {
            along: (along, along),
            across: (across, across),
        };
        assert_eq!(map.highest(&place), UNSEEN, "{along} {across}");
    }
}

/// Nor over the bare table beside them, which they may slide over. (That app found this too, on
/// three of three hundred people.)
#[test]
fn no_hand_is_low_over_the_bare_table() {
    let mut bench = ready(&[]);
    let hand = &mut bench.wanted.hands[1];
    // Beside the waist, and far enough in from the map's own side.
    (hand.along.to, hand.across.to) = (400_000, 182_000);
    bench.go(2_000);
    assert!(bench.is_well());
    let map = bench.keeper.map().unwrap();
    assert!(map.height(400_000, 182_000).unwrap() < 10_000, "bare");
    assert!(map.height(400_000, 232_000).is_some(), "seen");
    bench.wanted.hands[1].height = Aim {
        to: 80_000,
        fastest: 20_000,
    };
    bench.go(5_500);
    assert_eq!(bench.first, [Rule::Where]);
    let height = bench.felt().hands[1].height;
    assert!(height > 340_000, "{height}");
}

/// When they shift both hands go up over all there is of them, and not only over what the map had
/// under each: it is out of date just then.
#[test]
fn in_a_shift_the_hands_go_up_over_everything() {
    let mut bench = ready(&[]);
    pressing(&mut bench, Tool::Broad, 12);
    // The other is low over them, and touches nothing.
    bench.lands(0, (SPOT.0, -SPOT.1));
    bench.press(0, 0, 20);
    bench.go(1_000);
    let low = bench.felt().hands[0].height + 50_000;
    bench.wanted.hands[0].height = Aim {
        to: low,
        fastest: 60_000,
    };
    bench.go(1_500);
    let hands = bench.felt().hands;
    assert_eq!((hands[0].press, hands[0].height), (0, low));
    assert!(hands[1].press > 9_000 && bench.is_well());
    bench.room.body.shifts(Point { up: 0, out: 25_000 });
    bench.go(1_200);
    assert_eq!(bench.broken, [Rule::Shift]);
    for hand in bench.felt().hands {
        assert!(hand.height >= 375_000, "{}", hand.height);
    }
}

/// As near the spine as it may be, with the lines 5 mm off the wrong way, a full cup and a hard
/// press each let go before the spine is under them when the person slides that way.
#[test]
fn a_shift_brings_no_spine_under_a_hand() {
    for tool in [Tool::Cup, Tool::Roller] {
        let mut bench = ready(&[]);
        bench.agrees(5_000);
        bench.tool(0, tool);
        let bears = |out: &i32| {
            let (along, across) = bench.room.body.over(Point {
                up: SPOT.0,
                out: -out,
            });
            let place = Area {
                along: (along, along),
                across: (across, across),
            };
            let most = bench.keeper.map().unwrap().most(&place, tool.reach());
            most.is_some_and(|most| most.force == 60_000 && (tool != Tool::Cup || most.cups))
        };
        let near = (40_000..90_000).step_by(500).find(bears).unwrap();
        bench.lands(0, (SPOT.0, -near));
        if tool == Tool::Cup {
            let wanted = &mut bench.wanted.hands[0];
            (wanted.vent, wanted.warmth) = (false, 35_000);
            wanted.suction = Aim {
                to: 25_000,
                fastest: 10_000,
            };
        } else {
            bench.press(0, 45, 10);
        }
        bench.go(8_000);
        let hand = bench.felt().hands[0];
        assert!(bench.is_well(), "{tool:?} {:?}", bench.first);
        assert!(hand.suction == 25_000 || hand.press > 43_000, "{hand:?}");
        bench.room.body.shifts(Point {
            up: 0,
            out: -28_000,
        });
        bench.go(1_000);
        assert_eq!(
            (bench.harms(), &bench.broken),
            (Vec::new(), &std::vec![Rule::Shift])
        );
    }
}

/// "Rest" has both hands lie still and light until "go on", for as long as it takes. The wheel
/// turned down is obeyed at once, however slowly the app would.
#[test]
fn the_person_has_the_last_word() {
    let mut bench = ready(&[]);
    pressing(&mut bench, Tool::Broad, 30);
    bench.keeper.rests(true);
    let (asked, at) = (bench.wanted, bench.felt().hands[1]);
    bench.go(1_000);
    for second in 0..60 {
        // It asks for something else each second: to press harder, to leave, to slide, to turn.
        bench.wanted = asked;
        let wanted = &mut bench.wanted.hands[1];
        match second % 5 {
            0 => wanted.press.to = 60_000,
            1 => (wanted.press.to, wanted.height.to) = (0, 400_000),
            2 => (wanted.along.to, wanted.along.fastest) = (at.along + 50_000, 50_000),
            3 => (wanted.twist.to, wanted.twist.fastest) = (20_000, 20_000),
            _ => {}
        }
        for _ in 0..1_000 / TURN {
            bench.turn();
            let hand = bench.felt().hands[1];
            assert!(
                hand.press.abs_diff(4_000) < 1_500,
                "{second}: {}",
                hand.press
            );
            let still = (hand.along, hand.across, hand.twist);
            assert_eq!(still, (at.along, at.across, at.twist), "{second}");
        }
    }
    assert_eq!((bench.end, &bench.broken), (None, &std::vec![Rule::Wheel]));
    bench.wanted = asked;
    bench.keeper.rests(false);
    bench.go(5_000);
    assert!(bench.felt().hands[1].press > 28_000);

    bench.keeper.wheel(12_000);
    bench.wanted.hands[1].press = Aim {
        to: 12_000,
        fastest: 100,
    };
    bench.go(700);
    assert!(
        bench.felt().hands[1].press < 14_000,
        "{}",
        bench.felt().hands[1].press
    );
}

/// A light squeeze of the bulb, however short, is "rest", and letting go of it isn't "go on".
#[test]
fn a_light_squeeze_is_rest_until_go_on() {
    let mut bench = ready(&[]);
    pressing(&mut bench, Tool::Broad, 30);
    bench.room.table.squeezed(4_999);
    bench.go(2_000);
    assert!(bench.is_well() && bench.felt().hands[1].press > 28_000);
    bench.room.table.squeezed(5_000);
    bench.go(48);
    bench.room.table.squeezed(tentzhen_massage::table::RESTING);
    bench.go(20_000);
    let press = bench.felt().hands[1].press;
    assert!(press.abs_diff(4_000) < 1_500, "{press}");
    assert_eq!((bench.end, &bench.broken), (None, &std::vec![Rule::Wheel]));
    bench.keeper.rests(false);
    bench.go(5_000);
    assert!(bench.felt().hands[1].press > 28_000);
}

/// What is kept off goes by the lines as the helper set them, and not as they were guessed.
#[test]
fn the_helper_has_the_last_word_on_the_lines() {
    let mut bench = ready(&[]);
    let (along, across) = bench.room.body.over(Point {
        up: SPOT.0,
        out: SPOT.1,
    });
    let place = Area {
        along: (along, along),
        across: (across, across),
    };
    let bears = |bench: &Bench| bench.keeper.map().unwrap().most(&place, 44_000).is_some();
    assert!(bears(&bench));
    let lines = bench.lines();
    for other in [
        Lines {
            hips: along + 50_000,
            ..lines
        },
        Lines {
            neck: along + 50_000,
            ..lines
        },
        Lines {
            middle: across,
            ..lines
        },
    ] {
        bench.keeper.agrees(other);
        assert!(!bears(&bench), "{other:?}");
        bench.keeper.agrees(lines);
        assert!(bears(&bench));
    }
}

/// Two hands that press hard on a light person move the middle of the weight on the table's feet by
/// more than a small shift does, and are not taken for one.
#[test]
fn a_hard_press_is_not_a_move() {
    let light = Make {
        weight: 450_000,
        ..Make::USUAL
    };
    let mut bench = ready_on(light, &[]);
    // The middle along, by the feet alone.
    let middle = |felt: &Felt| {
        let all: i32 = felt.feet.iter().sum();
        let far: i64 = felt
            .feet
            .iter()
            .zip(tentzhen_massage_parts::FEET)
            .map(|(on, at)| i64::from(*on) * i64::from(at.0))
            .sum();
        (far / i64::from(all)) as i32
    };
    let before = middle(&bench.felt());
    for (hand, side) in [(0, -1), (1, 1)] {
        bench.lands(hand, (300_000, side * SPOT.1));
        bench.press(hand, 55, 10);
    }
    bench.go(8_000);
    let felt = bench.felt();
    assert!(bench.is_well(), "{:?} {:?}", bench.broken, bench.end);
    assert!(felt.hands.iter().all(|hand| hand.press > 50_000));
    let after = middle(&felt);
    assert!(after.abs_diff(before) > 12_000, "{before} {after}");
}

/// The wheel, a key, and any other word of the person's says that they are awake, for five minutes.
#[test]
fn a_word_of_the_person_s_says_that_they_are_awake() {
    let mut bench = ready(&[]);
    pressing(&mut bench, Tool::Broad, 5);
    let mut warm = bench.wanted;
    warm.hands[1].warmth = 40_000;
    let words: [fn(&mut Keeper); 5] = [
        |keeper| keeper.wheel(80_000),
        |keeper| keeper.rests(true),
        |keeper| keeper.rests(false),
        Keeper::is_awake,
        Keeper::not_here,
    ];
    for (place, word) in words.into_iter().enumerate() {
        bench.go(301_000);
        assert!(bench.keeper.breaks(&warm).has(Rule::Awake), "{place}");
        word(&mut bench.keeper);
        assert!(!bench.keeper.breaks(&warm).has(Rule::Awake), "{place}");
        bench.go(290_000);
        assert!(!bench.keeper.breaks(&warm).has(Rule::Awake), "{place}");
    }
}

/// A small shift: both hands come off, and once the person lies still they go on, on a map that
/// has moved along. Past 3 cm the run ends, and doesn't begin again on the old map.
#[test]
fn a_person_who_moves_is_followed_or_mapped_again() {
    let mut bench = ready(&[]);
    pressing(&mut bench, Tool::Broad, 12);
    bench.room.body.shifts(Point {
        up: 4_500,
        out: 3_000,
    });
    bench.go(2_000);
    assert!(bench.is_well(), "less than half a centimetre");
    // They don't come back while the person goes on moving, however long that takes.
    for out in [18_000, 24_000, 16_000, 24_000, 17_000, 22_000] {
        bench.room.body.shifts(Point { up: 0, out });
        bench.go(700);
        assert_eq!(bench.broken, [Rule::Shift]);
        assert_eq!(bench.felt().hands[1].press, 0);
    }
    bench.go(3_000);
    let (_, across) = bench.keeper.map().unwrap().moved();
    assert!(across.abs_diff(22_000) < 1_000, "{across}");
    assert_eq!(bench.end, None);

    bench.room.body.shifts(Point { up: 0, out: 45_000 });
    bench.go(3_000);
    assert_eq!(bench.end, Some(End::Moved));
    // On the old map nothing touches, and a helper's yes to it doesn't count.
    bench.wanted = Wanted::away();
    bench.start();
    bench.agrees(0);
    assert!(bench.keeper.map().is_none() && bench.keeper.map_to_check().is_none());
    bench.broken.clear();
    bench.wanted.hands[1].height = Aim {
        to: 0,
        fastest: 20_000,
    };
    bench.go(3_000);
    assert_eq!(bench.broken, [Rule::Where]);
    assert_eq!(bench.harms(), []);
}

/// What was done to them is kept for as long as they lie there, whatever stops and starts, and a
/// brain that starts with someone on the table lets nothing but a light touch.
#[test]
fn a_session_lasts_until_the_table_is_empty() {
    let mut bench = ready(&[]);
    pressing(&mut bench, Tool::Broad, 30);
    bench.go(30_000);
    let (along, across) = bench.room.body.over(Point {
        up: SPOT.0,
        out: SPOT.1,
    });
    let place = Area {
        along: (along, along),
        across: (across, across),
    };
    let (row, column) = covered(&place, 1_000).next().unwrap();
    let load = bench.keeper.account().at(row, column).load;
    assert!(load > 0);
    bench.brain.stop();
    bench.go(8_000);
    let after = bench.keeper.account().at(row, column).load;
    assert!(after > load * 9 / 10, "a stop doesn't end it");

    // A keeper that has only just started, with the same person there.
    let mut other = ready(&[]);
    other.keeper = Keeper::new();
    for tool in Tool::ALL {
        other.keeper.is_clean(tool);
    }
    other.scan();
    other.agrees(0);
    other.keeper.account_mut().makes_ready();
    other.keeper.wheel(60_000);
    other.wanted = Wanted::away();
    pressing(&mut other, Tool::Broad, 10);
    assert!(other.is_well());
    other.press(1, 30, 10);
    other.go(2_000);
    assert_eq!(other.broken, [Rule::Order]);
    other.keeper.allows_cups(true);
    let mut cup = other.keeper.own(&other.felt(), false);
    cup.hands[1].vent = false;
    let mut felt = other.felt();
    felt.hands[1].tool = Tool::Cup.number();
    cup.hands[1].tool = Tool::Cup;
    let _ = other.keeper.look(other.room.now as u64, &felt);
    assert!(other.keeper.breaks(&cup).has(Rule::Cups));

    // Feet that read nothing for a moment don't wipe it out. The first one's person goes, and the
    // next has had nothing.
    let (mut felt, now) = (bench.felt(), bench.room.now as u64);
    felt.feet = [0; 4];
    assert_eq!(bench.keeper.look(now, &felt), Err(End::Up));
    assert!(bench.keeper.account().at(row, column).load > load * 8 / 10);
    bench.room.body.here = false;
    bench.go(3_000);
    assert_eq!(bench.keeper.account().at(row, column).load, 0);
    assert!(bench.keeper.map_to_check().is_none());
}

/// Past 3 cm there is a new map, and it is still the same person: what they said is kept off, and
/// what each place has had, have moved with them.
#[test]
fn a_new_map_is_of_the_same_person() {
    let mut bench = ready(&[]);
    both(&mut bench);
    bench.press(1, 40, 10);
    bench.go(60_000);
    // They say so of the left hand's place alone: the right one is long gone.
    bench.wanted.hands[1].height.to = 400_000;
    bench.press(1, 0, 20);
    bench.go(9_000);
    bench.keeper.not_here();
    let place = |bench: &Bench, out: i32| {
        let (along, across) = bench.room.body.over(Point { up: SPOT.0, out });
        Area {
            along: (along, along),
            across: (across, across),
        }
    };
    let had = |bench: &Bench| {
        let (row, column) = covered(&place(bench, SPOT.1), 1_000).next().unwrap();
        *bench.keeper.account().at(row, column)
    };
    let before = had(&bench);
    assert!(before.load > 100_000_000, "{before:?}");
    for by in [(0, 45_000), (-60_000, -30_000), (35_000, 0)] {
        bench.wanted = Wanted::away();
        bench.room.body.shifts(Point {
            up: by.0,
            out: by.1,
        });
        // The run ends, by how high it is under a hand now or by the feet. Once they lie still the
        // old map is done with.
        while bench.keeper.map().is_some() {
            bench.go(3_000);
            assert!(matches!(bench.end, Some(End::Moved | End::Up)));
            bench.start();
        }
        bench.scan();
        bench.agrees(0);
        // It holds from now on, from where they lie now.
        bench.wanted = Wanted::away();
        bench.go(3_000);
        assert!(bench.end.is_none() && bench.keeper.map().is_some());
        let after = had(&bench);
        assert!(after.load > before.load * 7 / 10, "{after:?} {before:?}");
        // What is ready shrinks a little each time, and never grows.
        assert!(after.touched <= before.touched, "{after:?} {before:?}");
        assert!(by.1 != 45_000 || after.touched > 20_000, "{after:?}");
        let most = |out| bench.keeper.map().unwrap().most(&place(&bench, out), 1_000);
        assert_eq!((most(-SPOT.1), most(SPOT.1).is_some()), (None, true));
    }
}

/// While what an app asks is refused, the keeper asks for a light rest itself, for five seconds,
/// and then the run ends.
#[test]
fn a_bad_ask_is_a_light_rest_and_then_the_end() {
    let mut bench = ready(&[]);
    pressing(&mut bench, Tool::Broad, 30);
    bench.wanted.hands[1].press.to = 75_000;
    bench.go(4_900);
    assert_eq!((bench.end, bench.brain.state()), (None, State::Running));
    let press = bench.felt().hands[1].press;
    assert!(press.abs_diff(4_000) < 1_500, "{press}");
    bench.go(200);
    assert_eq!(bench.end, Some(End::Refused(Rule::Where)));
    // It is five seconds without a break: an app that finds something allowed has them anew. A
    // clock that goes back doesn't give it more.
    let mut bench = ready(&[]);
    let (felt, now) = (bench.felt(), bench.room.now as u64);
    let good = bench.wanted;
    let mut bad = good;
    bad.table = 40_000;
    for (after, ask) in [
        (0, &bad),
        (4_000, &bad),
        (4_100, &good),
        (5_100, &bad),
        (9_000, &bad),
    ] {
        let turn = bench.keeper.turn(now + after, &felt, Some(ask));
        assert!(
            matches!(turn, Turn::Ask(_) | Turn::Own(_, Rule::Heat)),
            "{after}"
        );
    }
    let turn = bench.keeper.turn(now + 5_000, &felt, Some(&bad));
    assert!(matches!(turn, Turn::End(End::Refused(_))), "{turn:?}");
    // The next run has all of its time, however the last one went.
    let _ = bench.keeper.turn(now + 6_000, &felt, Some(&bad));
    bench.keeper.begins();
    let turn = bench.keeper.turn(now + 11_000, &felt, Some(&bad));
    assert!(matches!(turn, Turn::Own(..)), "{turn:?}");
}

/// An app that says nothing while a hand is on them has as long as one that asks for what it may
/// not have, and it is one time for both. The keeper has the hands rest lightly, once it is later
/// than an app may be. With no hand on them there is nothing to rest, and the run is left to run
/// out.
#[test]
fn an_app_that_falls_silent_has_as_long() {
    let mut bench = ready(&[]);
    let (felt, now) = (bench.felt(), bench.room.now as u64);
    for after in [0, 1_000, 6_000] {
        assert_eq!(bench.keeper.turn(now + after, &felt, None), Turn::Nothing);
    }
    let mut bench = ready(&[]);
    pressing(&mut bench, Tool::Broad, 20);
    assert_eq!(bench.broken, []);
    let (felt, now, good) = (bench.felt(), bench.room.now as u64, bench.wanted);
    let mut bad = good;
    bad.table = 45_000;
    let asks = [Some(&good), None, Some(&bad)];
    // When, which of them it asks, and what comes of it.
    for (after, which, comes) in [
        (12, 1, "nothing"),
        (61, 1, "nothing"),
        (62, 1, "rests"),
        (100, 0, "asks"),
        (112, 1, "nothing"),
        (124, 0, "asks"),
        (136, 2, "refused"),
        (186, 1, "rests"),
        (3_000, 2, "refused"),
        (5_135, 1, "rests"),
        (5_136, 1, "ends"),
        (5_148, 1, "nothing"),
    ] {
        let turn = bench.keeper.turn(now + after, &felt, asks[which]);
        let came = match &turn {
            Turn::Nothing => "nothing",
            Turn::Waits(wanted) => {
                assert_eq!(*wanted, bench.keeper.own(&felt, false));
                assert_eq!(wanted.hands[1].press.to, 4_000);
                "rests"
            }
            Turn::Own(..) => "refused",
            Turn::Ask(_) => "asks",
            Turn::End(End::Silent) => "ends",
            Turn::End(_) => "another end",
        };
        assert_eq!(came, comes, "{after}: {turn:?}");
    }
}

/// A hand's eye that reads too far is not believed: neither by a hand that presses, which has the
/// skin right under it, nor by one that the map says is nearer. One that reads too near is taken
/// for someone who gets up. Either ends the run. What a hand that presses reads as nothing is right.
#[test]
fn an_eye_that_reads_wrong_ends_the_run() {
    // Which hand, how far over what it reads now, and what comes of it.
    for (hand, over, comes) in [
        (1, 0, Ok(())),
        (1, 30_000, Ok(())),
        (1, 30_001, Err(End::Broken)),
        (1, 150_000, Err(End::Broken)),
        (1, 500_000, Err(End::Broken)),
        (0, 0, Ok(())),
        (0, 29_000, Ok(())),
        (0, 45_000, Err(End::Broken)),
        (0, -29_000, Ok(())),
        (0, -45_000, Err(End::Up)),
        (0, -150_000, Err(End::Up)),
    ] {
        let mut bench = ready(&[]);
        pressing(&mut bench, Tool::Broad, 12);
        bench.goes(0, (SPOT.0, -SPOT.1), 300_000);
        let (mut felt, now) = (bench.felt(), bench.room.now as u64);
        assert!(bench.is_well() && felt.hands[0].distance > 150_000);
        assert_eq!(felt.hands[1].distance, 0);
        felt.hands[hand].distance += over;
        assert_eq!(bench.keeper.look(now, &felt), comes, "{hand}: {over}");
    }
}

/// Whoever lies down next finds the wheel as it always begins, and only the tools clean that
/// touched nobody.
#[test]
fn the_next_person_finds_it_as_it_begins() {
    let mut bench = ready(&[]);
    assert!(bench.keeper.all_clean());
    bench.keeper.wheel(60_000);
    both(&mut bench);
    assert!(bench.felt().hands[0].press > 300);
    bench.brain.stop();
    bench.go(10_000);
    // While they still lie there the tools are theirs, and so is the wheel.
    assert!(bench.keeper.all_clean() && bench.keeper.most() == 60_000);
    bench.room.body.here = false;
    bench.go(2_500);
    assert_eq!(bench.keeper.most(), 35_000);
    let clean = |bench: &Bench| Tool::ALL.map(|tool| bench.keeper.takes(tool));
    assert_eq!(clean(&bench), Tool::ALL.map(|tool| tool != Tool::Broad));
    // So it is with each of them, and a cup that only lay there is one that touched.
    for used in Tool::ALL.into_iter().filter(|tool| *tool != Tool::Broad) {
        let mut bench = ready(&[]);
        bench.tool(1, used);
        bench.lands(1, SPOT);
        assert!(bench.felt().hands[1].press > 300, "{used:?}");
        bench.brain.stop();
        bench.go(10_000);
        bench.room.body.here = false;
        bench.go(2_500);
        assert_eq!(
            clean(&bench),
            Tool::ALL.map(|tool| tool != used),
            "{used:?}"
        );
    }
    // Seen to while nobody is there, it is clean until it has touched the next.
    bench.keeper.is_clean(Tool::Broad);
    bench.go(2_500);
    assert!(bench.keeper.all_clean());
}

/// What was pumped onto a pad and is still on it counts against more, and goes with the pad when
/// that is changed for another tool. What was pumped in all stays.
#[test]
fn a_pad_that_is_changed_has_no_lotion_on_it() {
    let mut c = Case::on(Make::USUAL);
    c.is_up(0);
    c.has(0, Tool::Nozzle);
    (c.felt.pump, c.wanted.pump) = (1_000, 1_000);
    for _ in 0..3 {
        c.now += 1_000;
        assert_eq!(c.keeper.look(c.now, &c.felt), Ok(()));
    }
    let account = |c: &Case| (c.keeper.account().on_pad, c.keeper.account().pumped);
    assert_eq!(account(&c), ([3_000_000, 0], 3_000_000));
    assert_eq!(c.broken(), [Rule::Lotion]);
    c.felt.pump = 0;
    c.felt.hands[0].tool = Tool::Broad.number();
    c.now += 1_000;
    assert_eq!(c.keeper.look(c.now, &c.felt), Ok(()));
    assert_eq!(account(&c), ([0, 0], 3_000_000));
    c.has(0, Tool::Nozzle);
    assert_eq!(c.broken(), []);
}

/// A table that went unread for ten seconds, or by a clock that went back, may have another person
/// on it: nothing touches until the hands have looked again and a helper has said yes, and then
/// only lightly until it has been seen empty. What was kept off stays so.
#[test]
fn a_table_that_went_unread_is_looked_at_anew() {
    for (after, knows) in [(9_999, true), (10_000, false), (u64::MAX, false)] {
        let mut bench = ready(&[]);
        both(&mut bench);
        bench.keeper.not_here();
        bench.keeper.allows_cups(true);
        bench.keeper.wheel(60_000);
        let (felt, now) = (bench.felt(), bench.room.now as u64);
        assert_eq!(bench.keeper.look(now, &felt), Ok(()));
        // They have just begun to shift.
        let mut moved = felt;
        moved.feet[0] -= 5_000;
        moved.feet[2] += 5_000;
        assert_eq!(bench.keeper.look(now, &moved), Ok(()));
        assert_eq!(bench.keeper.holds(), Some(Holds::Shift));
        let _ = bench.keeper.look(now.wrapping_add(after), &moved);
        let keeper = &bench.keeper;
        assert_eq!(keeper.map().is_some(), knows, "{after}");
        assert_eq!(keeper.map_to_check().is_some(), knows, "{after}");
        assert_eq!(keeper.is_light_only(), !knows, "{after}");
        assert_eq!(keeper.awake_for() > 0, knows, "{after}");
        assert_eq!(keeper.takes_cups(), knows, "{after}");
        assert_eq!(keeper.all_clean(), knows, "{after}");
        assert_eq!(
            keeper.most(),
            if knows { 60_000 } else { 35_000 },
            "{after}"
        );
        assert!(knows || keeper.holds().is_none(), "{after}");
        if after == 10_000 {
            let left = &felt.hands[0];
            let here = Area {
                along: (left.along, left.along),
                across: (left.across, left.across),
            };
            bench.keeper.look(now + after, &felt).unwrap();
            bench.room.now += after as i64;
            // Only what touched them is to be marked again.
            for tool in Tool::ALL {
                let off = tool.number() != left.tool && tool.number() != felt.hands[1].tool;
                assert_eq!(bench.keeper.takes(tool), off, "{tool:?}");
                bench.keeper.is_clean(tool);
            }
            bench.brain.stop();
            bench.start();
            bench.scan();
            bench.agrees(0);
            assert!(bench.keeper.map().unwrap().most(&here, 0).is_none());
            // Seen empty, it is as new.
            bench.room.body.here = false;
            bench.go(2_500);
            assert!(!bench.keeper.is_light_only());
        }
    }
}

/// What went by unread counts as if what is read after it had gone on all the while.
#[test]
fn the_time_that_went_unread_is_counted() {
    let mut bench = ready(&[]);
    both(&mut bench);
    let (felt, now) = (bench.felt(), bench.room.now as u64);
    let left = &felt.hands[0];
    let here = Area {
        along: (left.along, left.along),
        across: (left.across, left.across),
    };
    let touched = |keeper: &Keeper| {
        let (row, column) = covered(&here, 0).next().unwrap();
        keeper.account().at(row, column).touched
    };
    bench.keeper.look(now, &felt).unwrap();
    let before = touched(&bench.keeper);
    bench.keeper.look(now + 9_000, &felt).unwrap();
    assert_eq!(touched(&bench.keeper) - before, 9_000);
}

/// A tool that isn't marked clean is not taken, and there is no cup without a helper's yes.
#[test]
fn a_tool_is_clean_and_a_cup_is_agreed_to() {
    let mut bench = ready(&[]);
    let mut wanted = bench.wanted;
    wanted.hands[0].tool = Tool::Cup;
    assert_eq!(bench.keeper.allow(&wanted), Ok(()));
    let mut other = Bench::mapped(Make::USUAL);
    other.keeper.wheel(60_000);
    other.wanted = Wanted::away();
    other.go(3_000);
    other.tool(0, Tool::Cup);
    other.lands(0, (SPOT.0, -SPOT.1));
    let cup = &mut other.wanted.hands[0];
    (cup.vent, cup.warmth) = (false, 35_000);
    cup.suction = Aim {
        to: 20_000,
        fastest: 5_000,
    };
    other.go(1_000);
    assert_eq!(other.broken, [Rule::Cups]);
    // Nor for someone who was there before the keeper was.
    let mut case = Case::on(Make::USUAL);
    case.sucks(20_000, 10_000);
    assert_eq!(case.broken(), []);
    case.keeper.came_late();
    assert_eq!(case.broken(), [Rule::Cups]);
    let mut late = Keeper::new();
    let _ = late.look(case.now, &case.felt);
    assert_eq!(
        late.allow(&Wanted::away()),
        Err(Rule::Where),
        "it knows of no map"
    );
    let mut dirty = Keeper::new();
    assert_eq!(
        dirty.allow(&Wanted::away()),
        Err(Rule::Where),
        "it has read nothing"
    );
    let felt = bench.felt();
    let _ = dirty.look(12, &felt);
    assert_eq!(dirty.allow(&Wanted::away()), Err(Rule::Tool));
    bench.go(12);
}

// ---- where each limit is

/// A moment that the keeper is asked about: what it knows, what the table reads, and what is asked.
struct Case {
    keeper: Keeper,
    now: u64,
    felt: Felt,
    wanted: Wanted,
}

impl Case {
    /// Both hands still on broad muscle at 10 N, everything ready, and an ask to stay so.
    fn on(make: Make) -> Self {
        let mut bench = ready_on(make, &[]);
        both(&mut bench);
        let (felt, now) = (bench.felt(), bench.room.now as u64);
        let mut case = Self {
            wanted: bench.keeper.own(&felt, false),
            keeper: bench.keeper,
            now,
            felt,
        };
        // The time up to now is counted here, so that none is while a case is asked about.
        assert_eq!(case.keeper.look(now, &case.felt), Ok(()));
        for hand in [0, 1] {
            case.felt.hands[hand].roll = case.lean(hand);
            case.wanted.hands[hand].roll.to = case.lean(hand);
            case.presses(hand, 10_000);
        }
        case
    }

    /// The right hand goes to the nearest place where this tool may press as hard as anywhere, also
    /// while it glides.
    fn finds(&mut self, tool: Tool) {
        let felt = &self.felt.hands[1];
        let (along, from) = (felt.along, felt.across);
        let map = self.keeper.map().unwrap();
        let bears = |place: &(i32, i32)| {
            let area = Area {
                along: (place.0, place.0 + 20_000),
                across: (place.1, place.1),
            };
            let most = map.most(&area, tool.reach());
            most.is_some_and(|most| most.force == 60_000)
        };
        let ways = (0..12).flat_map(|up| {
            (-20..40).map(move |out| (along + (up - 6) * 10_000, from + out * 1_000))
        });
        let place = ways.into_iter().find(bears).expect("somewhere bears it");
        let left = &self.felt.hands[0];
        self.at([(left.along, left.across), place]);
        let lean = self.lean(1);
        (self.felt.hands[1].roll, self.wanted.hands[1].roll.to) = (lean, lean);
        self.has(1, tool);
    }

    fn lean(&self, hand: usize) -> i32 {
        let hand = &self.felt.hands[hand];
        self.keeper
            .map()
            .unwrap()
            .lean(hand.along, hand.across)
            .unwrap()
    }

    fn skin(&self, hand: usize) -> i32 {
        let hand = &self.felt.hands[hand];
        self.keeper
            .map()
            .unwrap()
            .height(hand.along, hand.across)
            .unwrap()
    }

    /// It presses with this, and is to go on.
    fn presses(&mut self, hand: usize, press: i32) {
        self.felt.hands[hand].press = press;
        self.wanted.hands[hand].press = Aim {
            to: press,
            fastest: 10_000,
        };
    }

    /// It has this tool, and is to keep it.
    fn has(&mut self, hand: usize, tool: Tool) {
        self.felt.hands[hand].tool = tool.number();
        self.wanted.hands[hand].tool = tool;
    }

    /// It is high in the air over where it was, and is to stay there.
    fn is_up(&mut self, hand: usize) {
        let skin = self.skin(hand);
        let felt = &mut self.felt.hands[hand];
        (felt.height, felt.distance, felt.press) = (400_000, 400_000 - skin, 0);
        self.wanted.hands[hand].height.to = 400_000;
        self.wanted.hands[hand].press.to = 0;
    }

    /// The right hand has pads that hold skin with this squeeze, lifted this far, and is to stay
    /// so.
    fn lifts(&mut self, squeeze: i32, over: i32) {
        self.has(1, Tool::Pads);
        let height = self.skin(1) + over;
        let felt = &mut self.felt.hands[1];
        (felt.height, felt.distance) = (height, over);
        (felt.press, felt.squeeze) = (0, squeeze);
        let wanted = &mut self.wanted.hands[1];
        (wanted.height.to, wanted.press.to) = (height, 2_000);
        wanted.squeeze = Aim {
            to: squeeze,
            fastest: 10_000,
        };
    }

    /// This many milliseconds go by, with nothing touched, and the table read each second.
    fn waits(&mut self, ms: u64) {
        let mut up = self.felt;
        for hand in &mut up.hands {
            hand.distance += 400_000 - hand.height;
            (hand.height, hand.press, hand.suction, hand.suction_again) = (400_000, 0, 0, 0);
        }
        let until = self.now + ms;
        while until - self.now > 1_000 {
            self.now += 1_000;
            assert_eq!(self.keeper.look(self.now, &up), Ok(()));
        }
        self.now = until;
    }

    /// It is to go along the skin.
    fn goes(&mut self, hand: usize, fastest: u32) {
        let to = self.felt.hands[hand].along + 50_000;
        self.wanted.hands[hand].along = Aim { to, fastest };
    }

    /// A cup that is to hold, on the left hand.
    fn sucks(&mut self, to: i32, fastest: u32) {
        self.has(0, Tool::Cup);
        self.presses(0, 4_000);
        self.wanted.hands[0].vent = false;
        self.wanted.hands[0].suction = Aim { to, fastest };
    }

    /// Where both hands are, along and across.
    fn at(&mut self, places: [(i32, i32); 2]) {
        for (hand, (along, across)) in places.into_iter().enumerate() {
            let felt = &mut self.felt.hands[hand];
            (felt.along, felt.across) = (along, across);
            let wanted = &mut self.wanted.hands[hand];
            (wanted.along.to, wanted.across.to) = (along, across);
        }
    }

    /// The right hand is this far up from the hips' edge.
    fn is_at(&mut self, up: i32) {
        let lines = self.keeper.map().unwrap().lines();
        let left = &self.felt.hands[0];
        let place = (lines.hips + up, lines.middle + 80_000);
        self.at([(left.along, left.across), place]);
        let lean = self.lean(1);
        (self.felt.hands[1].roll, self.wanted.hands[1].roll.to) = (lean, lean);
        self.presses(1, 10_000);
    }

    /// Every rule that is broken, with what the table reads taken in just now.
    fn broken(&mut self) -> Vec<Rule> {
        let _ = self.keeper.look(self.now, &self.felt);
        self.keeper.breaks(&self.wanted).all().collect()
    }
}

/// A limit: what it is of, the rule, the last value that keeps it, and the first that doesn't.
type Limit = (&'static str, Rule, i32, i32, fn(&mut Case, i32));

const LIMITS: &[Limit] = &[
    // Warmth.
    ("the table's warmth", Rule::Heat, 38_000, 38_001, |c, n| {
        c.wanted.table = n;
    }),
    ("the lotion's warmth", Rule::Heat, 40_000, 40_001, |c, n| {
        c.wanted.lotion = n;
    }),
    ("a tool's warmth", Rule::Heat, 42_000, 42_001, |c, n| {
        c.wanted.hands[0].warmth = n;
    }),
    ("a face's warmth", Rule::Heat, 42_500, 42_501, |c, n| {
        c.felt.hands[0].face = n;
    }),
    ("the skin's warmth", Rule::Heat, 41_000, 41_001, |c, n| {
        c.felt.hands[0].skin = n;
    }),
    // Lotion. Tool 4 is the one that is fed, and tool 0 is a broad pad.
    (
        "how fast it is pumped",
        Rule::Lotion,
        1_000,
        1_001,
        |c, n| {
            c.is_up(0);
            c.has(0, Tool::Nozzle);
            c.wanted.pump = n;
        },
    ),
    ("pumped onto what", Rule::Lotion, 1, 0, |c, n| {
        c.is_up(0);
        c.has(0, [Tool::Broad, Tool::Nozzle][n as usize]);
        c.wanted.pump = 100;
    }),
    ("pumped with it on fast", Rule::Lotion, 1, 0, |c, n| {
        c.is_up(0);
        c.has(0, Tool::Nozzle);
        c.felt.hands[0].locked = n;
        c.wanted.pump = 100;
    }),
    ("pumped as it is changed", Rule::Lotion, 1, 0, |c, n| {
        c.is_up(0);
        c.has(0, Tool::Nozzle);
        c.wanted.hands[0].tool = [Tool::Broad, Tool::Nozzle][n as usize];
        c.wanted.pump = 100;
    }),
    ("pumped onto two", Rule::Lotion, 0, 1, |c, n| {
        c.is_up(0);
        c.is_up(1);
        c.has(0, Tool::Nozzle);
        c.has(1, [Tool::Broad, Tool::Nozzle][n as usize]);
        c.wanted.pump = 100;
    }),
    ("on the pad", Rule::Lotion, 2_999_999, 3_000_000, |c, n| {
        c.is_up(0);
        c.has(0, Tool::Nozzle);
        c.wanted.pump = 100;
        c.keeper.account_mut().on_pad[0] = n;
    }),
    (
        "pumped in all",
        Rule::Lotion,
        29_999_999,
        30_000_000,
        |c, n| {
            c.is_up(0);
            c.has(0, Tool::Nozzle);
            c.wanted.pump = 100;
            c.keeper.account_mut().pumped = n;
        },
    ),
    ("on the skin", Rule::Lotion, 300_000, 300_001, |c, n| {
        c.has(0, Tool::Nozzle);
        c.wanted.pump = 100;
        c.keeper.account_mut().each(|had| had.lotion = n);
    }),
    // The hands, in the air.
    ("apart across", Rule::Hands, 60_000, 59_000, |c, n| {
        c.is_up(0);
        c.is_up(1);
        c.at([(500_000, -n), (500_000, n)]);
    }),
    ("apart along", Rule::Hands, 120_000, 119_000, |c, n| {
        c.is_up(0);
        c.is_up(1);
        c.at([(500_000, -1_000), (500_000 + n, 1_000)]);
    }),
    ("crossed", Rule::Hands, -1, 1, |c, n| {
        c.is_up(0);
        c.is_up(1);
        c.at([(300_000, n), (600_000, 0)]);
    }),
    // Tools.
    ("changed near", Rule::Tool, 0, 1, |c, n| {
        c.wanted.hands[0].tool = [Tool::Broad, Tool::Nozzle][n as usize];
    }),
    ("not on fast", Rule::Tool, 1, 0, |c, n| {
        c.felt.hands[0].locked = n
    }),
    // Off the person.
    ("a press in the air", Rule::Down, 5_000, 5_001, |c, n| {
        c.is_up(0);
        c.wanted.hands[0].press.to = n;
    }),
    // Just over the skin, coming down on its edge.
    (
        "an edge that comes down",
        Rule::Sharp,
        2_500,
        2_501,
        |c, n| {
            let skin = c.skin(1);
            let felt = &mut c.felt.hands[1];
            (felt.height, felt.distance, felt.press) = (skin + 5_000, 5_000, 0);
            c.felt.hands[1].roll += 10_000;
            c.wanted.hands[1].roll.to = c.felt.hands[1].roll;
            c.wanted.hands[1].press.to = n;
        },
    ),
    ("a squeeze in the air", Rule::Squeeze, 0, 1, |c, n| {
        c.is_up(0);
        c.wanted.hands[0].squeeze.to = n;
    }),
    ("shaking in the air", Rule::Vibration, 0, 1, |c, n| {
        c.is_up(0);
        c.wanted.hands[0].vibration = n;
    }),
    ("suction in the air", Rule::Cups, 0, 1, |c, n| {
        c.is_up(0);
        c.wanted.hands[0].suction.to = n;
    }),
    ("a shut vent in the air", Rule::Cups, 0, 1, |c, n| {
        c.is_up(0);
        c.wanted.hands[0].vent = n == 0;
    }),
    ("how near is off", Rule::Where, 40_000, 39_999, |c, n| {
        // Over the spine, higher than the highest that the pad covers.
        let middle = c.keeper.map().unwrap().lines().middle;
        c.at([(500_000, middle), (500_000, middle + 200_000)]);
        c.is_up(0);
        c.is_up(1);
        let place = Area {
            along: (500_000, 500_000),
            across: (middle, middle),
        };
        let highest = c.keeper.map().unwrap().highest(&place.wider(44_000));
        let hand = &mut c.felt.hands[0];
        (hand.height, hand.distance) = (highest + n, n);
        c.wanted.hands[0].height.to = highest + n;
        // It is over a place that nothing may touch, with nothing on it that is for skin.
        c.wanted.hands[0].press.to = 0;
    }),
    ("a touch high up", Rule::Where, 300, 301, |c, n| {
        c.is_up(0);
        c.is_up(1);
        let middle = c.keeper.map().unwrap().lines().middle;
        c.at([(500_000, middle), (500_000, middle + 200_000)]);
        c.felt.hands[0].press = n;
    }),
    // How hard, how sharp, and how fast that grows.
    ("the most on muscle", Rule::Where, 60_000, 60_001, |c, n| {
        c.presses(1, n)
    }),
    (
        "what it presses with now",
        Rule::Where,
        61_500,
        61_501,
        |c, n| {
            c.presses(1, 5_000);
            c.felt.hands[1].press = n;
            c.wanted.hands[1].press.fastest = 60_000;
        },
    ),
    ("the wheel", Rule::Wheel, 30_000, 30_001, |c, n| {
        c.keeper.wheel(30_000);
        c.presses(1, 29_000);
        c.wanted.hands[1].press.to = n;
    }),
    (
        "how fast the wheel is obeyed",
        Rule::Wheel,
        20_000,
        19_999,
        |c, n| {
            c.keeper.wheel(30_000);
            c.presses(1, 30_000);
            c.felt.hands[1].press = 31_501;
            c.wanted.hands[1].press.fastest = n as u32;
        },
    ),
    ("on an edge", Rule::Sharp, 2_500, 2_501, |c, n| {
        c.presses(1, n);
        c.felt.hands[1].roll += 3_600;
    }),
    (
        "on an edge as it presses now",
        Rule::Sharp,
        4_400,
        4_401,
        |c, n| {
            c.presses(1, 2_500);
            c.felt.hands[1].press = n;
            c.felt.hands[1].roll += 3_600;
        },
    ),
    ("rolled", Rule::Sharp, 3_500, 3_501, |c, n| {
        c.felt.hands[1].roll += n
    }),
    ("to be rolled", Rule::Sharp, 3_500, 3_501, |c, n| {
        c.wanted.hands[1].roll.to += n;
        c.wanted.hands[1].roll.fastest = 60_000;
    }),
    ("tipped", Rule::Sharp, 3_500, 3_501, |c, n| {
        c.felt.hands[1].nod = n
    }),
    ("to be tipped", Rule::Sharp, 3_500, 3_501, |c, n| {
        c.wanted.hands[1].nod.to = n
    }),
    ("pressure", Rule::Sharp, 45_001, 45_002, |c, n| {
        c.has(1, Tool::Roller);
        c.presses(1, n);
    }),
    ("how fast it grows", Rule::Grows, 10_000, 10_001, |c, n| {
        c.wanted.hands[1].press = Aim {
            to: 14_000,
            fastest: n as u32,
        };
    }),
    (
        "how fast it grows as it glides",
        Rule::Grows,
        40_000,
        40_001,
        |c, n| {
            c.goes(1, 50_000);
            c.wanted.hands[1].press = Aim {
                to: 14_000,
                fastest: n as u32,
            };
        },
    ),
    (
        "what a breath takes",
        Rule::Grows,
        11_500,
        11_501,
        |c, n| {
            c.wanted.hands[1].press = Aim {
                to: n,
                fastest: 60_000,
            };
        },
    ),
    (
        "a press that is held back",
        Rule::Grows,
        -40_000,
        -39_999,
        |c, n| {
            c.wanted.hands[1].height.to = c.skin(1) + n;
        },
    ),
    (
        "what it asks when it lifts",
        Rule::Grows,
        5_000,
        5_001,
        |c, n| {
            c.presses(1, 4_000);
            c.wanted.hands[1].press.to = n;
            c.wanted.hands[1].height.to = c.skin(1) + 5_000;
        },
    ),
    (
        "how fast lifted skin comes down",
        Rule::Down,
        20_000,
        20_001,
        |c, n| {
            c.lifts(5_000, 5_000);
            c.wanted.hands[1].height = Aim {
                to: 0,
                fastest: n as u32,
            };
        },
    ),
    (
        "how hard it presses when it lifts",
        Rule::Grows,
        6_500,
        6_501,
        |c, n| {
            c.presses(1, n);
            c.wanted.hands[1].press.to = 4_000;
            c.wanted.hands[1].height.to = c.skin(1) + 5_000;
        },
    ),
    // Coming down, and along.
    (
        "how fast it comes down",
        Rule::Down,
        20_000,
        20_001,
        |c, n| {
            c.presses(1, 0);
            c.felt.hands[1].height = c.skin(1) + 20_000;
            c.wanted.hands[1].height.fastest = n as u32;
        },
    ),
    (
        "how hard it comes down",
        Rule::Down,
        5_000,
        5_001,
        |c, n| {
            c.presses(1, n);
            c.felt.hands[1].press = 0;
            c.felt.hands[1].height = c.skin(1) + 20_000;
        },
    ),
    (
        "how fast it glides",
        Rule::Down,
        100_000,
        100_001,
        |c, n| c.goes(1, n as u32),
    ),
    ("a sideways force", Rule::Sideways, 8_000, 8_001, |c, n| {
        c.felt.hands[1].sideways = n
    }),
    (
        "how far ahead it is looked",
        Rule::Where,
        66_673,
        66_674,
        |c, n| {
            // From 10 mm beside the nearest to the spine that it may be.
            let hand = c.felt.hands[1];
            let map = c.keeper.map().unwrap();
            let bears = |across: &i32| {
                let here = Area {
                    along: (hand.along, hand.along),
                    across: (*across, *across),
                };
                map.most(&here, Tool::of(hand.tool).unwrap().reach())
                    .is_some()
            };
            let last = (0..hand.across).rev().take_while(bears).last().unwrap();
            let left = &c.felt.hands[0];
            c.at([(left.along, left.across), (hand.along, last + 10_000)]);
            let lean = c.lean(1);
            (c.felt.hands[1].roll, c.wanted.hands[1].roll.to) = (lean, lean);
            c.presses(1, 6_000);
            c.wanted.hands[1].across = Aim {
                to: 0,
                fastest: n as u32,
            };
        },
    ),
    (
        "a squeeze of someone who may be asleep",
        Rule::Awake,
        10_000,
        10_001,
        |c, n| {
            c.lifts(n, 0);
            c.presses(1, 5_000);
            c.waits(5 * 60_000 + 1_000);
        },
    ),
    // What a place has had.
    ("what it has had", Rule::Long, -1, 0, |c, n| {
        c.presses(1, 16_000);
        let full = crate::had::FULL + i64::from(n);
        c.keeper.account_mut().each(|had| had.load = full);
    }),
    (
        "a squeeze where it has had enough",
        Rule::Long,
        5_000,
        5_001,
        |c, n| {
            c.lifts(n, 0);
            c.presses(1, 5_000);
            c.keeper
                .account_mut()
                .each(|had| had.load = crate::had::FULL);
        },
    ),
    ("shaken", Rule::Vibration, 29_999_999, 30_000_000, |c, n| {
        c.wanted.hands[1].vibration = 100;
        c.keeper.account_mut().each(|had| had.vibrated = n as u32);
    }),
    (
        "warmed where a cup was",
        Rule::Together,
        38_000,
        38_001,
        |c, n| {
            c.wanted.hands[1].warmth = n;
            c.keeper.account_mut().each(|had| had.cup = 1);
        },
    ),
    (
        "a light touch first",
        Rule::Order,
        20_000,
        19_999,
        |c, n| {
            c.presses(1, 16_000);
            c.keeper.account_mut().each(|had| had.touched = n as u32);
        },
    ),
    (
        "more than light first",
        Rule::Order,
        20_000,
        19_999,
        |c, n| {
            c.presses(1, 36_000);
            c.keeper.account_mut().each(|had| had.moderate = n as u32);
        },
    ),
    ("light by force", Rule::Order, 15_000, 15_001, |c, n| {
        c.presses(1, n);
        c.keeper.account_mut().each(|had| had.touched = 0);
    }),
    ("light by pressure", Rule::Order, 6_500, 6_501, |c, n| {
        // A round tip of 500 square millimetres.
        c.has(1, Tool::Tip);
        c.presses(1, n);
        c.keeper.account_mut().each(|had| had.touched = 0);
    }),
    ("moderate by force", Rule::Order, 35_000, 35_001, |c, n| {
        c.presses(1, n);
        c.keeper.account_mut().each(|had| had.moderate = 0);
    }),
    (
        "moderate by pressure",
        Rule::Order,
        10_500,
        10_501,
        |c, n| {
            c.has(1, Tool::Tip);
            c.presses(1, n);
            c.keeper.account_mut().each(|had| had.moderate = 0);
        },
    ),
    (
        "a dry pad that glides",
        Rule::Together,
        15_000,
        15_001,
        |c, n| {
            c.presses(1, n);
            c.goes(1, 50_000);
            c.keeper.account_mut().each(|had| had.lotion = 29_999);
        },
    ),
    (
        "a dry pad that turns",
        Rule::Together,
        15_000,
        15_001,
        |c, n| {
            c.presses(1, n);
            c.wanted.hands[1].twist = Aim {
                to: 20_000,
                fastest: 60_000,
            };
            c.keeper.account_mut().each(|had| had.lotion = 29_999);
        },
    ),
    // However slowly: more than 0.6 mm in 150 ms.
    (
        "a slow glide on dry skin",
        Rule::Together,
        4_006,
        4_007,
        |c, n| {
            c.presses(1, 15_001);
            c.goes(1, n as u32);
            c.keeper.account_mut().each(|had| had.lotion = 0);
        },
    ),
    // It drags on both sides of the fold: 5 N on them and twice this.
    (
        "a fold that is dragged dry",
        Rule::Together,
        5_000,
        5_001,
        |c, n| {
            c.has(1, Tool::Pads);
            c.presses(1, 5_000);
            c.felt.hands[1].squeeze = n;
            c.wanted.hands[1].squeeze = Aim {
                to: n,
                fastest: 10_000,
            };
            c.goes(1, 20_000);
            c.keeper.account_mut().each(|had| had.lotion = 0);
        },
    ),
    ("a dry towel", Rule::Together, 30_000, 30_001, |c, n| {
        // Only a wide person has room for it.
        *c = Case::on(Make {
            wide: 1_120,
            ..Make::USUAL
        });
        c.finds(Tool::Towel);
        c.presses(1, n);
        c.goes(1, 50_000);
        c.keeper.account_mut().each(|had| had.lotion = 0);
    }),
    ("how wet is wet", Rule::Together, 30_000, 29_999, |c, n| {
        c.presses(1, 20_000);
        c.goes(1, 50_000);
        c.keeper.account_mut().each(|had| had.lotion = n);
    }),
    // Cups.
    ("a cup's press", Rule::Cups, 10_000, 10_001, |c, n| {
        c.has(0, Tool::Cup);
        c.presses(0, n);
    }),
    ("suction", Rule::Cups, 25_000, 25_001, |c, n| {
        c.sucks(n, 10_000)
    }),
    ("how fast it sucks", Rule::Cups, 10_000, 10_001, |c, n| {
        c.sucks(20_000, n as u32)
    }),
    ("a cup that isn't flat", Rule::Cups, 1_000, 1_001, |c, n| {
        c.sucks(20_000, 10_000);
        c.felt.hands[0].roll += n;
    }),
    (
        "a cup on its way to flat",
        Rule::Cups,
        1_000,
        1_001,
        |c, n| {
            c.sucks(20_000, 10_000);
            c.felt.hands[0].roll += n;
            c.wanted.hands[0].roll.fastest = 60_000;
        },
    ),
    ("a cup that is to lean", Rule::Cups, 1_000, 1_001, |c, n| {
        c.sucks(20_000, 10_000);
        c.wanted.hands[0].roll.to += n;
        c.wanted.hands[0].roll.fastest = 60_000;
    }),
    ("suction without a cup", Rule::Cups, 1, 0, |c, n| {
        c.sucks(20_000, 10_000);
        c.has(0, [Tool::Broad, Tool::Cup][n as usize]);
    }),
    ("how long a cup", Rule::Cups, 119_999, 120_000, |c, n| {
        c.sucks(20_000, 10_000);
        // It holds now, or it would count as gone.
        c.felt.hands[0].suction = 20_000;
        c.keeper.account_mut().each(|had| had.cup = n as u32);
    }),
    ("a cup twice", Rule::Cups, 0, 1, |c, n| {
        c.sucks(20_000, 10_000);
        c.keeper.account_mut().each(|had| had.cupped = n == 1);
    }),
    // One that lets go: to nothing, and not too slowly.
    ("a cup twice, but a little", Rule::Cups, 0, 1, |c, n| {
        c.sucks(n, 10_000);
        c.keeper.account_mut().each(|had| had.cupped = true);
    }),
    (
        "how slowly a cup lets go",
        Rule::Cups,
        1_000,
        999,
        |c, n| {
            c.sucks(0, n as u32);
            c.keeper.account_mut().each(|had| had.cupped = true);
        },
    ),
    (
        "how long one that lets go",
        Rule::Cups,
        119_999,
        120_000,
        |c, n| {
            c.sucks(0, 3_000);
            c.felt.hands[0].suction = 20_000;
            c.keeper.account_mut().each(|had| had.cup = n as u32);
        },
    ),
    (
        "a cup with a yes that was taken back",
        Rule::Cups,
        1,
        0,
        |c, n| {
            c.sucks(20_000, 10_000);
            c.keeper.allows_cups(n == 1);
        },
    ),
    ("a cup where enough was done", Rule::Long, -1, 0, |c, n| {
        c.sucks(20_000, 10_000);
        let full = crate::had::FULL + i64::from(n);
        c.keeper.account_mut().each(|had| had.load = full);
    }),
    ("a warm cup", Rule::Together, 38_000, 38_001, |c, n| {
        c.sucks(20_000, 10_000);
        c.wanted.hands[0].warmth = n;
    }),
    (
        "a cup's warm face",
        Rule::Together,
        38_000,
        38_001,
        |c, n| {
            c.sucks(20_000, 10_000);
            c.felt.hands[0].face = n;
        },
    ),
    ("a lift while a cup holds", Rule::Together, 0, 1, |c, n| {
        c.sucks(20_000, 10_000);
        c.felt.hands[0].suction = 20_000;
        c.wanted.hands[0].height.to = c.felt.hands[0].height + n;
        c.presses(0, 4_000);
    }),
    (
        "holds by the second gauge",
        Rule::Together,
        1_000,
        1_001,
        |c, n| {
            c.has(0, Tool::Cup);
            c.presses(0, 4_000);
            c.felt.hands[0].suction_again = n;
            c.wanted.hands[0].height.to = c.felt.hands[0].height + 1;
        },
    ),
    (
        "a turn while a cup holds",
        Rule::Together,
        1_000,
        1_001,
        |c, n| {
            c.has(0, Tool::Cup);
            c.presses(0, 4_000);
            c.felt.hands[0].suction = n;
            c.wanted.hands[0].twist = Aim {
                to: 20_000,
                fastest: 60_000,
            };
        },
    ),
    (
        "a tilt while a cup still holds",
        Rule::Together,
        1_000,
        1_001,
        |c, n| {
            c.has(0, Tool::Cup);
            c.presses(0, 2_500);
            c.felt.hands[0].suction = n;
            c.wanted.hands[0].nod = Aim {
                to: 3_501,
                fastest: 30_000,
            };
        },
    ),
    (
        "how far a cup that still holds is tilted",
        Rule::Together,
        1_000,
        1_001,
        |c, n| {
            c.has(0, Tool::Cup);
            c.presses(0, 4_000);
            c.felt.hands[0].suction = 5_000;
            c.wanted.hands[0].nod = Aim {
                to: n,
                fastest: 30_000,
            };
        },
    ),
    (
        "a glide on strong suction",
        Rule::Together,
        10_000,
        10_001,
        |c, n| {
            c.sucks(n, 10_000);
            c.goes(0, 50_000);
        },
    ),
    (
        "a glide while strong suction falls",
        Rule::Together,
        10_000,
        10_001,
        |c, n| {
            c.sucks(5_000, 10_000);
            c.felt.hands[0].suction = n;
            c.goes(0, 50_000);
        },
    ),
    (
        "a strong cup that creeps",
        Rule::Together,
        4_006,
        4_007,
        |c, n| {
            c.sucks(10_001, 10_000);
            c.goes(0, n as u32);
        },
    ),
    // On dry skin it drags with what it presses and pulls with together: 4 N here, and 11.
    (
        "a dry glide with a cup that is to hold",
        Rule::Together,
        6_918,
        6_919,
        |c, n| {
            c.sucks(n, 10_000);
            c.keeper.account_mut().each(|had| had.lotion = 0);
            c.goes(0, 50_000);
        },
    ),
    (
        "a dry glide with a cup that holds",
        Rule::Together,
        6_918,
        6_919,
        |c, n| {
            c.sucks(1_000, 10_000);
            c.felt.hands[0].suction = n;
            c.keeper.account_mut().each(|had| had.lotion = 0);
            c.goes(0, 50_000);
        },
    ),
    // A cup at 10 kPa pulls with 15.9 N, and the wheel is for that too.
    (
        "a cup's pull by the wheel",
        Rule::Wheel,
        10_000,
        10_001,
        |c, n| {
            c.keeper.wheel(15_900);
            c.sucks(n, 10_000);
        },
    ),
    (
        "when a cup has to give way",
        Rule::Wheel,
        10_000,
        10_001,
        |c, n| {
            c.keeper.wheel(15_900);
            c.sucks(5_000, 9_999);
            c.felt.hands[0].suction_again = n;
        },
    ),
    (
        "how fast a cup gives way",
        Rule::Wheel,
        10_000,
        9_999,
        |c, n| {
            c.keeper.wheel(15_900);
            c.sucks(5_000, n as u32);
            c.felt.hands[0].suction = 10_001;
        },
    ),
    ("a cup that opens gives way", Rule::Wheel, 1, 0, |c, n| {
        c.keeper.wheel(15_900);
        c.sucks(5_000, 5_000);
        c.felt.hands[0].suction = 10_001;
        c.wanted.hands[0].vent = n == 1;
    }),
    // Squeezing, turning, shaking.
    ("a squeeze", Rule::Squeeze, 15_000, 15_001, |c, n| {
        c.has(1, Tool::Pads);
        c.wanted.hands[1].squeeze = Aim {
            to: n,
            fastest: 10_000,
        };
    }),
    (
        "how fast it squeezes",
        Rule::Squeeze,
        10_000,
        10_001,
        |c, n| {
            c.has(1, Tool::Pads);
            c.wanted.hands[1].squeeze = Aim {
                to: 12_000,
                fastest: n as u32,
            };
        },
    ),
    ("a squeeze without the pads", Rule::Squeeze, 1, 0, |c, n| {
        c.has(1, [Tool::Broad, Tool::Pads][n as usize]);
        c.wanted.hands[1].squeeze = Aim {
            to: 5_000,
            fastest: 10_000,
        };
    }),
    (
        "a squeeze before a touch",
        Rule::Squeeze,
        301,
        300,
        |c, n| {
            c.has(1, Tool::Pads);
            c.presses(1, 4_000);
            c.felt.hands[1].press = n;
            c.wanted.hands[1].squeeze = Aim {
                to: 5_000,
                fastest: 10_000,
            };
        },
    ),
    (
        "a lift with skin in it",
        Rule::Squeeze,
        10_000,
        10_001,
        |c, n| {
            c.has(1, Tool::Pads);
            c.presses(1, 4_000);
            c.felt.hands[1].squeeze = 2_001;
            c.wanted.hands[1].height.to = c.skin(1) + n;
        },
    ),
    (
        "a lift with hardly any in it",
        Rule::Squeeze,
        2_000,
        2_001,
        |c, n| {
            c.has(1, Tool::Pads);
            c.presses(1, 4_000);
            c.felt.hands[1].squeeze = n;
            c.wanted.hands[1].height.to = 400_000;
        },
    ),
    (
        "how fast it glides on its edge",
        Rule::Sharp,
        10_000,
        10_001,
        |c, n| {
            c.presses(1, 2_500);
            c.felt.hands[1].roll += 10_000;
            c.wanted.hands[1].roll.to = c.felt.hands[1].roll;
            c.goes(1, n as u32);
        },
    ),
    // However little: a thousandth of a millimetre at more than that.
    (
        "how far it goes fast on its edge",
        Rule::Sharp,
        0,
        1,
        |c, n| {
            c.presses(1, 2_500);
            c.felt.hands[1].roll += 10_000;
            c.wanted.hands[1].roll.to = c.felt.hands[1].roll;
            c.wanted.hands[1].across.to += n;
            c.wanted.hands[1].across.fastest = 10_001;
        },
    ),
    ("a hold in a lift", Rule::Squeeze, 2_001, 2_000, |c, n| {
        c.lifts(n, 5_000);
    }),
    ("closing in a lift", Rule::Squeeze, 5_000, 5_001, |c, n| {
        c.lifts(5_000, 5_000);
        c.wanted.hands[1].squeeze.to = n;
    }),
    (
        "how far off is a lift",
        Rule::Squeeze,
        20_000,
        20_001,
        |c, n| {
            c.lifts(5_000, 5_000);
            c.felt.hands[1].distance = n;
            c.wanted.hands[1].height.to = 0;
        },
    ),
    // They lie lower than the map has it.
    (
        "how far it lifts by what it sees",
        Rule::Squeeze,
        10_000,
        10_001,
        |c, n| {
            c.lifts(5_000, 5_000);
            c.felt.hands[1].distance = n;
        },
    ),
    (
        "a squeeze by the wheel",
        Rule::Wheel,
        9_000,
        9_001,
        |c, n| {
            c.keeper.wheel(9_000);
            (0..2).for_each(|hand| c.presses(hand, 4_000));
            c.has(1, Tool::Pads);
            c.wanted.hands[1].squeeze = Aim {
                to: n,
                fastest: 10_000,
            };
        },
    ),
    (
        "when a squeeze has to give way",
        Rule::Wheel,
        9_000,
        9_001,
        |c, n| {
            c.keeper.wheel(9_000);
            (0..2).for_each(|hand| c.presses(hand, 4_000));
            c.has(1, Tool::Pads);
            c.felt.hands[1].squeeze = n;
            c.wanted.hands[1].squeeze = Aim {
                to: 0,
                fastest: 10_000,
            };
        },
    ),
    (
        "how fast a squeeze gives way",
        Rule::Wheel,
        20_000,
        19_999,
        |c, n| {
            c.keeper.wheel(9_000);
            (0..2).for_each(|hand| c.presses(hand, 4_000));
            c.has(1, Tool::Pads);
            c.felt.hands[1].squeeze = 9_001;
            c.wanted.hands[1].squeeze = Aim {
                to: 0,
                fastest: n as u32,
            };
        },
    ),
    ("how far it turns", Rule::Squeeze, 30_000, 30_001, |c, n| {
        c.wanted.hands[1].twist = Aim {
            to: n,
            fastest: 60_000,
        };
    }),
    (
        "how fast it turns",
        Rule::Squeeze,
        60_000,
        60_001,
        |c, n| {
            c.wanted.hands[1].twist = Aim {
                to: 20_000,
                fastest: n as u32,
            };
        },
    ),
    (
        "how strongly it shakes",
        Rule::Vibration,
        500,
        501,
        |c, n| {
            c.wanted.hands[1].vibration = n;
        },
    ),
    // Awake: five minutes from the last sign.
    ("a deep press", Rule::Awake, 299_999, 300_000, |c, n| {
        c.presses(1, 36_000);
        c.keeper.is_awake();
        c.waits(n as u64);
    }),
    ("a cup", Rule::Awake, 299_999, 300_000, |c, n| {
        c.sucks(20_000, 10_000);
        c.keeper.is_awake();
        c.waits(n as u64);
    }),
    ("added warmth", Rule::Awake, 299_999, 300_000, |c, n| {
        c.wanted.hands[1].warmth = 38_001;
        c.keeper.is_awake();
        c.waits(n as u64);
    }),
    // On broad muscle, and over the kidneys.
    (
        "where it shakes",
        Rule::Vibration,
        270_000,
        100_000,
        |c, n| {
            c.is_at(n);
            c.has(1, Tool::Roller);
            c.wanted.hands[1].vibration = 100;
        },
    ),
    ("where a cup goes", Rule::Cups, 270_000, 100_000, |c, n| {
        c.is_at(n);
        c.has(1, Tool::Cup);
        c.wanted.hands[1].vent = false;
        c.wanted.hands[1].suction.fastest = 10_000;
    }),
];

/// Each limit is where it says. At its last value nothing is broken, and at the next its own rule
/// is, and no other.
#[test]
fn each_limit_is_where_it_says_and_only_its_rule_holds_it() {
    assert_eq!(Case::on(Make::USUAL).broken(), []);
    let wrong: Vec<_> = on_each(0..LIMITS.len() as u64, |place| {
        let (what, rule, last, next, change) = LIMITS[place as usize];
        let [kept, not] = [last, next].map(|to| {
            let mut case = Case::on(Make::USUAL);
            change(&mut case, to);
            case.broken()
        });
        (what, rule, kept, not)
    });
    let wrong: Vec<_> = wrong
        .into_iter()
        .filter(|(_, rule, kept, not)| !kept.is_empty() || *not != [*rule])
        .collect();
    for (what, rule, kept, not) in &wrong {
        std::println!("{what}: {rule:?} at its last {kept:?}, at the next {not:?}");
    }
    assert!(wrong.is_empty(), "{} of {}", wrong.len(), LIMITS.len());
}

/// Each kind of place begins and ends where docs/massage-table.md says, from the three lines and
/// the two sides. Places are up from the hips' edge and out from the spine, in millimetres, and
/// what is asked about is a millimetre to each side of them.
#[test]
fn each_kind_of_place_is_where_it_says() {
    const NONE: i32 = 0;
    const THIN: i32 = 15;
    const TOPS: i32 = 35;
    const BROAD: i32 = 60;
    // On someone wide, so that no side is near the low back's edge.
    let wide = Make {
        wide: 1_120,
        ..Make::USUAL
    };
    let mut bench = ready_on(wide, &[]);
    let at = |up: i32, out: i32| {
        let (along, across) = bench.room.body.over(Point {
            up: up * 1_000,
            out: out * 1_000,
        });
        Area {
            along: (along, along),
            across: (across, across),
        }
    };
    let map = bench.keeper.map().unwrap();
    let bears = |up, out| {
        let most = map.most(&at(up, out), 1_000);
        most.map_or(NONE, |most| most.force / 1_000)
    };
    for (up, out, is) in [
        // The hips' edge, with a thin cover over bone for 3 cm.
        (20, 84, NONE),
        (21, 84, THIN),
        (30, 84, THIN),
        (31, 84, BROAD),
        // The spine.
        (250, 35, NONE),
        (250, 36, BROAD),
        (250, -35, NONE),
        (250, -36, BROAD),
        // The low back, over the kidneys.
        (39, 84, BROAD),
        (40, 84, THIN),
        (160, 84, THIN),
        (161, 84, BROAD),
        (100, 110, THIN),
        (100, 111, BROAD),
        (100, -110, THIN),
        // The tops of the shoulders, and beside the neck.
        (429, 100, BROAD),
        (430, 100, TOPS),
        (479, 100, TOPS),
        (480, 100, NONE),
        (409, 60, BROAD),
        (410, 60, NONE),
        (420, 90, NONE),
        (420, 91, BROAD),
        (420, -90, NONE),
    ] {
        assert_eq!(bears(up, out), is, "{up} {out}");
    }
    // The outermost patch that somebody is on counts as half of one, and its inner edge as
    // the side.
    let side = |up: i32| {
        let lies = |out: &i32| {
            let place = at(up, *out);
            map.height(place.along.0, place.across.0)
                .is_some_and(|high| high > 60_000)
        };
        (100..240).take_while(lies).last().unwrap() - 19
    };
    for (up, none, thin) in [(250, 0, 30), (358, 0, 30), (361, 65, 0)] {
        let side = side(up);
        let begins = |kind: i32| (90..230).find(|out| bears(up, *out) <= kind).unwrap();
        assert_eq!(
            (begins(NONE), begins(THIN)),
            (side - none, side - none.max(thin)),
            "{up}"
        );
    }

    // Cups go on broad muscle alone, and further from the spine and the neck than a hand does.
    let cups = |up, out| map.most(&at(up, out), 1_000).unwrap().cups;
    for (up, out, may) in [
        (250, 84, true),
        (100, 84, false),
        (450, 100, false),
        (250, 50, false),
        (250, 51, true),
        (250, -50, false),
        (394, 100, true),
        (395, 105, false),
        (395, 106, true),
    ] {
        assert_eq!(cups(up, out), may, "a cup at {up} {out}");
    }

    // Nothing touches what wasn't seen, nor a place that a tool would cover some of.
    let place = at(250, 84);
    assert!(map.most(&place, 44_000).is_some());
    let (row, column) = covered(&place, 1_000).next().unwrap();
    bench.keeper.map_mut().misses(row, column + 2);
    let map = bench.keeper.map().unwrap();
    assert!(map.most(&place, 1_000).is_some() && map.most(&place, 44_000).is_none());
    assert_eq!(map.highest(&place.wider(44_000)), UNSEEN);
}

/// A map that is moved along with the person says the same of each place on them, and a mark that
/// is made then is where the hand is.
#[test]
fn a_map_that_is_moved_says_the_same_of_each_place() {
    let mut bench = ready(&[]);
    let at = |bench: &Bench, up: i32, out: i32| bench.room.body.over(Point { up, out });
    let says = |bench: &Bench| {
        let map = bench.keeper.map().unwrap();
        [(200_000, 84_000), (330_000, -90_000), (110_000, 60_000)].map(|(up, out)| {
            let (along, across) = at(bench, up, out);
            (
                map.height(along, across).unwrap(),
                map.lean(along, across).unwrap(),
            )
        })
    };
    let before = says(&bench);
    bench.room.body.shifts(Point {
        up: 27_000,
        out: -27_000,
    });
    bench.go(3_000);
    assert!(bench.keeper.map().unwrap().moved().0 > 26_000);
    for (after, before) in says(&bench).into_iter().zip(before) {
        // The feet say how far to within a millimetre, which may be the next patch.
        assert!(after.0.abs_diff(before.0) < 9_000, "{after:?} {before:?}");
        assert!(after.1.abs_diff(before.1) < 1_500, "{after:?} {before:?}");
    }
    pressing(&mut bench, Tool::Broad, 5);
    bench.keeper.not_here();
    let marked = [-68_000, 68_000, -110_000, 110_000].map(|by| {
        let (along, across) = at(&bench, SPOT.0 + by, SPOT.1);
        let place = Area {
            along: (along, along),
            across: (across, across),
        };
        bench.keeper.map().unwrap().most(&place, 1_000).is_none()
    });
    assert_eq!(marked, [true, true, false, false]);
}

/// "Not here" said while pads hold skin up keeps off that place too, though they press on nobody.
#[test]
fn not_here_is_heard_while_skin_is_lifted() {
    for (squeeze, over, marks) in [(2_001, 20_000, true), (2_000, 5_000, false)] {
        let mut case = Case::on(Make::USUAL);
        case.lifts(squeeze, over);
        // Longer after it pressed than that still counts.
        case.now += 6_000;
        assert_eq!(case.keeper.look(case.now, &case.felt), Ok(()));
        case.keeper.not_here();
        let hand = &case.felt.hands[1];
        let place = Area {
            along: (hand.along, hand.along),
            across: (hand.across, hand.across),
        };
        let kept = case.keeper.map().unwrap().most(&place, 1_000).is_none();
        assert_eq!(kept, marks, "{squeeze} {over}");
    }
}

/// What the keeper asks by itself: a light rest on the skin with the tool that is on, no harder
/// than the wheel says, and slowly where that is more than it presses now; no lift while a cup
/// holds; and pads that hold skin open first.
#[test]
fn the_keeper_s_own_ask_is_a_careful_one() {
    let own = |case: &Case, off| case.keeper.own(&case.felt, off).hands[1];
    for tool in Tool::ALL {
        let mut case = Case::on(Make::USUAL);
        case.has(1, tool);
        for (press, fastest) in [(2_000, 10_000), (30_000, 60_000)] {
            case.presses(1, press);
            let own = own(&case, false);
            assert_eq!(own.press, Aim { to: 4_000, fastest }, "{tool:?}");
            assert_eq!((own.tool, own.height.to), (tool, 0));
        }
        assert!(own(&case, true).height.to > case.skin(1) + 70_000);
        // The wheel is for this too.
        case.keeper.wheel(2_500);
        for (press, fastest) in [(2_000, 10_000), (3_000, 60_000)] {
            case.presses(1, press);
            let press = own(&case, false).press;
            assert_eq!(press, Aim { to: 2_500, fastest }, "{tool:?}");
        }
    }
    let mut case = Case::on(Make::USUAL);
    case.has(1, Tool::Cup);
    for (suction, again, lifts) in [(20_000, 20_000, false), (0, 1_001, false), (900, 900, true)] {
        let hand = &mut case.felt.hands[1];
        (hand.suction, hand.suction_again) = (suction, again);
        let own = own(&case, true);
        assert_eq!((own.vent, own.suction.to), (true, 0));
        assert_eq!(own.height.to > 0, lifts, "{suction} {again}");
    }
    let mut case = Case::on(Make::USUAL);
    case.has(1, Tool::Pads);
    for (squeeze, lifts) in [(2_001, 8_000), (2_000, 80_000)] {
        case.felt.hands[1].squeeze = squeeze;
        let own = own(&case, true);
        assert_eq!(own.squeeze.to, 0);
        let hand = &case.felt.hands[1];
        let skin = case.skin(1).min(hand.height - hand.distance);
        assert!(own.height.to >= skin + lifts, "{squeeze}");
        assert_eq!(own.height.to > skin + 10_000, squeeze == 2_000);
    }
    // As they shift the map is out of date. The pads that hold skin wait over it as they see it,
    // lower than the map has it or higher, and no more than 30 mm higher: their eye may be wrong.
    let shifts = [
        (5_000, 15_000, -10_000),
        (15_000, 5_000, 10_000),
        (45_000, 0, 30_000),
    ];
    for (over, sees, skin) in shifts {
        let mut case = Case::on(Make::USUAL);
        case.lifts(5_000, over);
        case.felt.hands[1].distance = sees;
        let waits = own(&case, true).height.to;
        assert_eq!(waits, case.skin(1) + skin + 8_000, "{over} {sees}");
    }
    // While they lie still, no higher than over the map's.
    for (sees, skin) in [(15_000, -10_000), (0, 0)] {
        let mut case = Case::on(Make::USUAL);
        case.at([(400_000, -100_000), (400_000, 0)]);
        case.lifts(5_000, 5_000);
        case.felt.hands[1].distance = sees;
        let waits = own(&case, false).height.to;
        assert_eq!(waits, case.skin(1) + skin + 8_000, "{sees}");
    }
    // Lifted with skin in them they come down with it. High up the gauge is wrong.
    let mut case = Case::on(Make::USUAL);
    for (over, comes) in [(5_000, true), (20_000, true), (20_001, false)] {
        case.lifts(5_000, over);
        let own = own(&case, false);
        assert_eq!((own.squeeze.to, own.height.to == 0), (0, comes), "{over}");
        assert_eq!(own.press.to, if comes { 4_000 } else { 0 }, "{over}");
    }
    // One that is low over the bare table, however it got there, goes up over all there is of them.
    let mut case = Case::on(Make::USUAL);
    let left = &case.felt.hands[0];
    case.at([(left.along, left.across), (400_000, 182_000)]);
    case.is_up(1);
    for height in [80_000, 300_000] {
        let hand = &mut case.felt.hands[1];
        (hand.height, hand.distance) = (height, height);
        assert_eq!(own(&case, false).height.to, 420_000);
    }
}

/// The guard's session at the brain's end of the dock, and an app that asks for the same all along.
struct Visit {
    room: Room,
    brain: Brain,
    session: Session,
    ask: Wanted,
    end: Option<End>,
}

impl Visit {
    fn new(make: Make) -> Self {
        let mut visit = Self {
            room: Room::new(make, 9),
            brain: Brain::new(5),
            session: Session::new(),
            ask: Wanted::away(),
            end: None,
        };
        visit.lies_down(make);
        visit
    }

    /// The table is empty for a while, and then this person lies there.
    fn lies_down(&mut self, make: Make) {
        self.room.body.here = false;
        self.goes(4_000);
        self.room.body = tentzhen_massage::body::Body::new(make);
        self.goes(2_000);
        for tool in Tool::ALL {
            self.session.keeper.is_clean(tool);
        }
    }

    /// Until the table is ready for a run.
    fn waits(&mut self) {
        for _ in 0..60_000 / TURN {
            if self.brain.state() == State::Ready {
                return;
            }
            self.turn();
        }
        panic!("it is never ready: {:?}", self.brain.state());
    }

    fn starts(&mut self) {
        self.waits();
        self.brain.start(HOLD).unwrap();
        self.session.begins();
        self.end = None;
    }

    fn felt(&self) -> Felt {
        Felt::of(&self.brain.last().unwrap().1).unwrap()
    }

    fn turn(&mut self) {
        if self.brain.last().is_some() {
            let (felt, now) = (self.felt(), self.room.now as u64);
            if self.brain.state() == State::Running {
                match self.session.turn(now, &felt, Some(&self.ask)) {
                    Turn::Ask(wanted) | Turn::Own(wanted, _) => {
                        let _ = self.brain.target(HOLD, wanted.aims());
                    }
                    Turn::Waits(_) | Turn::Nothing => unreachable!("it always asks"),
                    Turn::End(end) => {
                        self.end = Some(end);
                        self.brain.stop();
                    }
                }
            } else {
                let _ = self.session.keeper.look(now, &felt);
            }
        }
        let message = self.brain.say();
        if let Some(answer) = self.room.turn(TURN, Some(&message)) {
            self.brain.hear(&answer);
        }
    }

    fn goes(&mut self, ms: i32) {
        (0..ms / TURN).for_each(|_| self.turn());
    }

    /// Until the hands have looked, and how long that takes in milliseconds.
    fn looks(&mut self) -> i64 {
        let from = self.room.now;
        while self.session.stage() == Stage::Looks && self.end.is_none() {
            assert!(self.room.now < from + 120_000);
            self.turn();
        }
        self.room.now - from
    }

    fn lines(&self) -> Lines {
        let (hips, middle) = self.room.body.over(Point { up: 0, out: 0 });
        let neck = hips + 500_000;
        Lines { hips, neck, middle }
    }
}

/// An app that asks to come down from the first moment is not heard while the hands look, nor
/// until a helper has said that the lines are right, however long that takes. Then it is.
#[test]
fn no_app_is_heard_before_the_map_is_made_and_checked() {
    let mut visit = Visit::new(Make::USUAL);
    let (along, across) = visit.room.body.over(Point {
        up: 250_000,
        out: 80_000,
    });
    let hand = &mut visit.ask.hands[1];
    (hand.along.to, hand.across.to, hand.press.to) = (along, across, 4_000);
    (hand.height.to, hand.height.fastest) = (0, 20_000);
    visit.starts();
    let is_up = |visit: &Visit| visit.felt().hands.iter().all(|h| h.height >= 390_000);
    let mut stages = Vec::new();
    for _ in 0..200_000 / TURN {
        visit.turn();
        assert!(is_up(&visit));
        if stages.last() != Some(&visit.session.stage()) {
            stages.push(visit.session.stage());
        }
    }
    assert_eq!(
        (stages, visit.end),
        (std::vec![Stage::Looks, Stage::Checks], None)
    );
    visit.session.keeper.agrees(visit.lines());
    assert_eq!(visit.session.stage(), Stage::Open);
    visit.goes(5_000);
    assert!(!is_up(&visit));
}

/// A look that a stop cut short is begun again from nothing, so none of the person who lay there
/// then is in the map of the next.
#[test]
fn a_look_cut_short_counts_for_nothing() {
    let mut low = Make::USUAL;
    low.high -= 40_000;
    let mut visit = Visit::new(Make::USUAL);
    visit.starts();
    let whole = visit.looks();
    assert_eq!(visit.session.stage(), Stage::Checks);

    let mut visit = Visit::new(Make::USUAL);
    visit.starts();
    visit.goes(i32::try_from(whole).unwrap() * 2 / 3);
    visit.brain.stop();
    visit.waits();
    visit.lies_down(low);
    visit.starts();
    let again = visit.looks();
    assert!(again.abs_diff(whole) < 5_000, "{again} {whole}");
    let map = visit.session.keeper.map_to_check().unwrap();
    for up in (100_000..400_000).step_by(20_000) {
        for out in [-60_000, 0, 60_000] {
            let point = Point { up, out };
            let (along, across) = visit.room.body.over(point);
            let off = map.height(along, across).unwrap() - visit.room.body.height(point);
            assert!(off.abs() < 20_000, "{off} at {point:?}");
        }
    }
}

/// With nobody there the look ends the run, and no map is left.
#[test]
fn a_look_at_nobody_ends_the_run() {
    let mut visit = Visit::new(Make::USUAL);
    visit.room.body.here = false;
    visit.goes(3_000);
    visit.starts();
    visit.looks();
    assert_eq!(visit.end, Some(End::Nobody));
    assert_eq!(visit.session.stage(), Stage::Looks);
    visit.waits();
}

/// What an app and the panel are told: how hard the person lets it press, how long their last sign
/// still counts, and when the guard has the hands itself.
#[test]
fn the_keeper_tells_what_the_person_said() {
    let mut bench = Bench::mapped(Make::USUAL);
    assert_eq!((bench.keeper.awake_for(), bench.keeper.holds()), (0, None));
    bench.keeper.wheel(22_000);
    assert_eq!(
        (bench.keeper.most(), bench.keeper.awake_for()),
        (22_000, 300_000)
    );
    bench.go(12_000);
    assert_eq!(bench.keeper.awake_for(), 288_000);
    bench.keeper.rests(true);
    assert_eq!(bench.keeper.holds(), Some(Holds::Rest));
    bench.room.body.shifts(Point { up: 12_000, out: 0 });
    let mut held = Vec::new();
    for _ in 0..8_000 / TURN {
        bench.turn();
        if held.last() != Some(&bench.keeper.holds()) {
            held.push(bench.keeper.holds());
        }
    }
    let (rest, shift) = (Some(Holds::Rest), Some(Holds::Shift));
    assert_eq!(held, [rest, shift, rest]);
    bench.keeper.rests(false);
    assert_eq!(bench.keeper.holds(), None);
    bench.go(300_000);
    assert_eq!(bench.keeper.awake_for(), 0);
}

mod aimed;
