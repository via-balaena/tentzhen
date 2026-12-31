//! Whole massages, with the pretend table, person and judge at the other end of the dock.

extern crate std;

use std::collections::BTreeSet;
use std::string::String;
use std::vec::Vec;
use std::{format, println, vec};

use crate::conductor::Word;
use crate::strokes::{Lanes, LongStrokes, Piece};
use crate::{Sees, TURN, hand, view};
use tentzhen_massage::body::{Make, Point};
use tentzhen_massage::judge::Harm;
use tentzhen_massage_parts::{Felt, Tool, Wanted};
use tentzhen_touch::had::{Account, pressure};
use tentzhen_touch::keeper::{End, Holds, Rule};
use tentzhen_touch::map::{Area, Lines};
use tentzhen_touch::session::Stage;

mod cups;
pub(crate) mod finder;
mod kneading;
mod knots;
mod lotion;
mod together;
mod warmth;
use together::Together;

/// Numbers that look random and are the same every run (xorshift64*).
struct Dice(u64);

impl Dice {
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
}

/// On the table with a run on, looked over, and a helper to say whether the lines are right.
fn looked_over(make: Make) -> Together {
    let mut all = Together::new(make, 9);
    all.goes(3_000);
    assert!(all.starts());
    for _ in 0..80_000 / TURN {
        if all.session.stage() == Stage::Checks {
            break;
        }
        all.turn();
    }
    assert_eq!(all.session.stage(), Stage::Checks);
    all
}

/// The same, and the lines are right.
fn ready(make: Make) -> Together {
    let mut all = looked_over(make);
    all.agrees();
    assert_eq!(all.session.stage(), Stage::Open);
    all
}

fn person(number: u64) -> Together {
    let mut dice = Dice::new(number);
    ready(Make::thrown(|n| dice.below(n)))
}

/// The same for each of these people, as many at a time as the computer has processors, and in
/// their order at last.
fn on_each<T: Send>(people: &[u64], on: impl Fn(u64) -> T + Sync) -> Vec<T> {
    let next = std::sync::Mutex::new(people.iter().enumerate());
    let all = std::sync::Mutex::new(Vec::new());
    let at_once = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..at_once {
            scope.spawn(|| {
                loop {
                    let next = next.lock().unwrap().next();
                    let Some((place, person)) = next else { break };
                    let what = on(*person);
                    all.lock().unwrap().push((place, what));
                }
            });
        }
    });
    let mut all = all.into_inner().unwrap();
    all.sort_by_key(|(place, _)| *place);
    all.into_iter().map(|(_, what)| what).collect()
}

impl Together {
    fn harms(&self) -> Vec<Harm> {
        self.room.judge.harms().map(|(harm, _)| harm).collect()
    }

    fn part(&self) -> &'static str {
        self.masseur.says().1
    }

    /// Where both hands are, along and across.
    fn at(&self) -> [(i32, i32); 2] {
        self.felt
            .unwrap()
            .hands
            .map(|hand| (hand.along, hand.across))
    }

    fn presses(&self) -> [i32; 2] {
        self.felt.unwrap().hands.map(|hand| hand.press)
    }

    /// The person turns the wheel to where it is, once a minute, so that they are awake.
    fn is_awake(&mut self) {
        if self.room.now % 60_000 < i64::from(TURN) {
            let most = self.session.keeper.most();
            self.session.keeper.wheel(most);
        }
    }

    /// On to the end of the app or of the run, awake or not, with a look at each turn.
    fn runs_out(&mut self, awake: bool, mut look: impl FnMut(&Self)) {
        for _ in 0..2_400_000 / TURN {
            if self.done || !self.runs() {
                return;
            }
            if awake {
                self.is_awake();
            }
            self.turn();
            look(self);
        }
        panic!("it never ends: {}", self.part());
    }

    /// On until it is at this part, and both hands press more than this with the tool for it.
    fn until(&mut self, part: &str, press: i32) {
        let tool = if part.starts_with("slow") || part.starts_with("warm") {
            Tool::Broad
        } else {
            Tool::Roller
        };
        for _ in 0..2_400_000 / TURN {
            let has = self
                .felt
                .unwrap()
                .hands
                .iter()
                .all(|hand| hand.tool == tool.number());
            if has && self.part() == part && self.presses().iter().all(|p| *p > press) {
                return;
            }
            self.is_awake();
            self.turn();
            assert!(self.runs(), "{:?}", self.end);
        }
        panic!("never at {part} with {press}: {}", self.part());
    }

    fn sees(&self) -> Sees<'_> {
        let keeper = &self.session.keeper;
        Sees {
            felt: self.felt.as_ref().unwrap(),
            map: keeper.map().unwrap(),
            had: keeper.account(),
            most: keeper.most(),
            set: keeper.set(),
            awake_for: keeper.awake_for(),
            cups: keeper.takes_cups(),
            holds: keeper.holds(),
            refused: self.refused,
        }
    }

    fn lanes(&self) -> Lanes {
        finder::found(self.session.keeper.map().unwrap(), Lanes::look)
    }
}

/// How long both hands lie still from when both are on them, and how long only one was before that,
/// in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Landing {
    one: u32,
    still: u32,
    at: Option<[i32; 2]>,
    over: bool,
}

impl Landing {
    fn look(&mut self, all: &Together) {
        let on = all.presses().map(|press| press > 300);
        let at = all.felt.unwrap().hands.map(|hand| hand.along);
        if self.over || on == [false, false] {
            return;
        }
        if on != [true, true] {
            self.one += TURN;
            return;
        }
        // They settle by less than 2 mm.
        let first = *self.at.get_or_insert(at);
        self.over = first[0].abs_diff(at[0]).max(first[1].abs_diff(at[1])) > 2_000;
        self.still += TURN;
    }

    fn assert(&self, who: &str) {
        assert!(
            self.over && self.one <= 300 && self.still >= 3_000,
            "{who} {self:?}"
        );
    }
}

/// Who a massage is tried on when nobody says how many: a few, with those among them that a try on
/// 300 found something with. Several claims in riscv-computer/dock.toml say how many they are.
const PEOPLE: [u64; 20] = [
    0, 1, 2, 3, 4, 5, 6, 7, 15, 21, 56, 59, 82, 94, 115, 116, 119, 209, 228, 240,
];

/// Those, or as many as `PEOPLE` says when it is set.
fn people() -> Vec<u64> {
    std::env::var("PEOPLE").map_or(PEOPLE.to_vec(), |n| (0..n.parse().unwrap()).collect())
}

/// What the guard has written down when all of them, between these two places across, has had as
/// much as a place may.
fn worn(low: i32, high: i32) -> Account {
    let mut had = Account::new();
    let mut hand = Felt::of_all(&[0; tentzhen_massage_parts::PARTS]).hands[0];
    (hand.press, hand.tool) = (60_000, Tool::Roller.number());
    for along in (100_000..1_100_000).step_by(20_000) {
        for across in (low..high).step_by(20_000) {
            let under = Area {
                along: (along, along),
                across: (across, across),
            };
            had.touches(0, &hand, false, &under, 60_000);
        }
    }
    had
}

/// Where a place has had nearly all that the guard lets it have, the strokes that come back are
/// light from the start.
#[test]
fn strokes_over_a_worn_place_are_light() {
    let mut all = person(0);
    all.session.keeper.allows_cups(true);
    while all.app() != "cups" {
        assert!(!all.done);
        all.is_awake();
        all.turn();
    }
    let says = |had: &Account| {
        let mut strokes = LongStrokes::new(Piece::Again);
        while strokes.looks(&Sees { had, ..all.sees() }).is_pending() {}
        strokes.says()
    };
    assert_eq!(says(all.session.keeper.account()), "moderate again");
    assert_eq!(says(&worn(-240_000, 240_000)), "light again");
}

/// From the first touch to the last, nothing it asks is refused, nothing hurts, nothing is cold,
/// jerks, trembles, hurries or leaves at once, and both sides get as much. The hands land together
/// and rest, and leave one after the other.
#[test]
fn a_whole_massage_breaks_no_rule_and_is_smooth() {
    let all = on_each(&people(), |number| {
        let mut all = person(number);
        all.session.keeper.allows_cups(true);
        all.session.keeper.wheel(45_000);
        let mut parts = Vec::new();
        let mut hardest = 0;
        let (mut landing, mut last) = (Landing::default(), 0);
        all.runs_out(true, |all| {
            landing.look(all);
            let one = all.presses().map(|press| press > 300) == [true, false];
            let leaves = all.part().starts_with("resting");
            last += if one && leaves { TURN } else { 0 };
            if parts.last() != Some(&all.part()) {
                // There is so much room for it on the brain's screen.
                assert!((1..=34).contains(&all.part().len()), "{}", all.part());
                parts.push(all.part());
            }
            hardest = hardest.max(all.presses()[0]);
        });
        all.goes(1_000);
        let who = format!("person {number}: {parts:?} {:?}", all.lanes());
        assert_eq!(
            (&all.broken, all.end, all.done),
            (&vec![], None, true),
            "{who}"
        );
        assert_eq!(all.harms(), [], "{who}");
        let comfort = all.room.judge.comfort;
        let rough = [comfort.cold, comfort.jerks, comfort.abrupt, comfort.hurried];
        assert_eq!((rough, comfort.left), ([0; 4], 1), "{who}");
        assert_eq!((comfort.trembles, comfort.snaps), (0, 0), "{who}");
        assert!(all.room.judge.marks() > 0, "{who}");
        let [one, other] = comfort.sides;
        // A hand that waits for the other rests on its side, and one waits longer than the other.
        assert!(one.abs_diff(other) < one / 20, "{who} {:?}", comfort.sides);
        assert_eq!(all.presses(), [0, 0], "{who}");
        landing.assert(&who);
        // The lotion is off again.
        let (left, pumped) = (all.room.body.lotion(), all.session.keeper.account().pumped);
        assert!(
            pumped > 3_000_000 && left * 20 < i64::from(pumped),
            "{who} {left}"
        );
        assert_eq!(
            (lotion::wet(&all), all.room.body.spilled),
            (vec![], 0),
            "{who}"
        );
        assert!(last > 1_500, "{who} {last}");
        (all.lanes().firm.is_some(), hardest, last)
    });
    let firm = all.iter().filter(|(firm, ..)| *firm).count();
    let last = all.iter().map(|(.., last)| last);
    println!(
        "the last hand is on alone for {:?} to {:?} ms",
        last.clone().min(),
        last.max()
    );
    println!(
        "{firm} of {} have room for firm strokes: {all:?}",
        all.len()
    );
    assert!(firm * 2 > all.len(), "{firm} of {}", all.len());
    for (firm, hardest, _) in all {
        assert_eq!(firm, hardest > 38_000, "{hardest}");
    }
}

/// A way bears no more than the least of its places does, in force and in pressure: a broad pad is
/// held by the first where the ribs are thin, and a narrow tool by the second.
#[test]
fn a_way_bears_what_its_weakest_place_does() {
    let all = person(0);
    let map = all.session.keeper.map().unwrap();
    // Where the broad pad's lane begins, near the hips.
    let lane = all.lanes().broad.unwrap();
    let way = Area {
        along: (lane.along.0, lane.along.0 + 20_000),
        ..lane.area(map, 1)
    };
    let held = |tool: Tool| {
        let bears = |press: &i32| hand::bears(map, tool, *press, &way, hand::AT_ONCE);
        let press = (1_000..=60_000).step_by(1_000).take_while(bears).last();
        (press.unwrap(), map.most(&way, tool.reach()).unwrap())
    };
    let (press, most) = held(Tool::Broad);
    assert_eq!(press, most.force);
    assert!(pressure(press, Tool::Broad.area()) < most.pressure / 2);
    let (press, most) = held(Tool::Tip);
    assert!(press < most.force, "{press} {most:?}");
    let more = pressure(press + 1_000, Tool::Tip.area());
    assert!(more > most.pressure, "{more} {most:?}");
}

/// "Rest" has both hands light and still, for as long as it lasts, and the app doesn't go on
/// meanwhile. "Go on" begins with light strokes again.
#[test]
fn after_a_rest_it_begins_again_with_light_strokes() {
    let mut all = person(0);
    all.until("moderate", 20_000);
    all.session.keeper.rests(true);
    all.goes(3_000);
    let then = all.at();
    for _ in 0..60_000 / TURN {
        all.turn();
        assert!(all.presses().iter().all(|p| (2_000..6_500).contains(p)));
        assert_eq!((all.at(), all.part()), (then, "moderate"));
    }
    all.session.keeper.rests(false);
    all.goes(600);
    assert_eq!(all.part(), "light");
    all.runs_out(true, |_| {});
    assert_eq!((all.done, all.end, all.harms()), (true, None, vec![]));
}

/// A rest late in the massage, when firm strokes are over, goes on with the light ones that are
/// left.
#[test]
fn after_a_late_rest_it_goes_on_with_the_light_strokes_left() {
    let mut all = person(0);
    all.until("moderate again", 20_000);
    all.session.keeper.rests(true);
    all.goes(3_000);
    all.session.keeper.rests(false);
    all.goes(600);
    assert_eq!(all.part(), "light again");
}

/// Someone who goes on from the light strokes at once gets no moderate ones later either: their
/// skin isn't ready for them, and the guard would have to refuse them.
#[test]
fn strokes_that_were_cut_short_do_not_come_back_harder() {
    let mut all = person(0);
    all.until("slow and light", 6_000);
    while all.app() != "knots" {
        all.masseur.hears(Word::Next);
        all.goes(300);
    }
    let mut parts = BTreeSet::new();
    all.runs_out(true, |all| {
        parts.insert(all.part());
    });
    assert!(
        !parts.contains("moderate again") && parts.contains("light again"),
        "{parts:?}"
    );
    assert_eq!((all.done, all.broken), (true, vec![]));
}

/// After "not here" nothing touches the place again, and the massage goes on beside it.
#[test]
fn not_here_is_kept_off_and_it_goes_on_elsewhere() {
    let mut all = person(0);
    all.until("light", 6_000);
    let there = all
        .felt
        .unwrap()
        .hands
        .map(|hand| (hand.along, hand.across));
    let before = all.lanes();
    all.session.keeper.not_here();
    all.goes(2_000);
    assert_ne!(all.lanes(), before);
    // In the same part, and not in the next one.
    for _ in 0..12_000 / TURN {
        all.turn();
        assert_eq!(all.part(), "light");
    }
    assert!(all.presses().iter().all(|press| *press > 6_000));
    let mut touched = 0;
    all.runs_out(true, |all| {
        for hand in all
            .felt
            .unwrap()
            .hands
            .iter()
            .filter(|hand| hand.press > 300)
        {
            touched += TURN;
            let reach = Tool::of(hand.tool).unwrap().reach();
            for (along, across) in there {
                let far = hand.along.abs_diff(along).max(hand.across.abs_diff(across));
                assert!(
                    far > reach.unsigned_abs(),
                    "{far} from it in {}",
                    all.part()
                );
            }
        }
    });
    assert_eq!((all.done, all.end, all.harms()), (true, None, vec![]));
    assert!(touched > 60_000, "{touched}");
}

/// The wheel turned softer holds from the next moments to the end, and turned harder the firm
/// strokes are harder.
#[test]
fn the_wheel_says_how_hard_the_strokes_are() {
    let mut all = person(0);
    all.until("moderate", 20_000);
    all.session.keeper.wheel(10_000);
    all.goes(2_000);
    let mut most = 0;
    all.runs_out(true, |all| most = all.presses()[0].max(most));
    assert!((9_000..12_000).contains(&most), "{most}");
    assert_eq!((all.done, all.end, all.harms()), (true, None, vec![]));

    // Less than what the hands rest with otherwise.
    let mut all = person(0);
    all.session.keeper.wheel(2_500);
    let mut most = 0;
    all.runs_out(true, |all| most = all.presses()[0].max(most));
    // For a moment it is more where a gliding hand comes onto firm skin, and it eases at once.
    assert!((2_000..5_000).contains(&most), "{most}");
    assert_eq!(
        (all.done, &all.broken, all.harms()),
        (true, &vec![], vec![])
    );

    let hardest = |wheel| {
        let mut all = person(0);
        all.session.keeper.wheel(wheel);
        let mut most = 0;
        all.runs_out(true, |all| most = all.presses()[0].max(most));
        assert_eq!((all.done, all.end, all.harms()), (true, None, vec![]));
        most
    };
    let [usual, harder] = [35_000, 60_000].map(hardest);
    assert!((33_000..38_000).contains(&usual), "{usual}");
    // The guard lets a roller press with 30 kPa at the most, which is 45 N.
    assert!((43_000..47_000).contains(&harder), "{harder}");
}

/// Turned from the top to its softest in the middle of a firm stroke, the wheel is obeyed within a
/// second, and nothing the app asks is too slow for the guard.
#[test]
fn the_wheel_right_down_is_felt_in_a_firm_stroke() {
    let mut all = person(0);
    all.session.keeper.wheel(60_000);
    all.until("firm", 40_000);
    all.session.keeper.wheel(2_500);
    all.goes(1_000);
    let most = all.presses().into_iter().max().unwrap();
    assert!(most < 6_500, "{most}");
    assert_eq!((&all.broken, all.harms()), (&vec![], vec![]));
}

/// A hand eases as fast as the wheel has it by what it is set to. By what is felt it goes a little
/// faster than it likes, and no more, since that may be a cough while its press still grows.
#[test]
fn a_hand_eases_as_fast_as_it_has_to() {
    let all = person(0);
    for (set, press, fastest) in [
        (20_000, 30_000, 8_000),
        (20_000, 30_001, 20_000),
        (20_000, 60_000, 20_000),
        (30_001, 20_000, 20_000),
        (35_001, 20_000, 60_000),
    ] {
        let mut felt = all.felt.unwrap();
        felt.hands[0].press = press;
        let mut sees = all.sees();
        (sees.felt, sees.most, sees.set) = (&felt, 30_000, [set; 2]);
        let goal = crate::hand::Goal {
            tool: Tool::Roller,
            along: felt.hands[0].along,
            across: felt.hands[0].across,
            press: 25_000,
            speed: 0,
            slow: 0,
        };
        let asked = crate::hand::glides(&sees, 0, &goal).press.fastest;
        assert_eq!(asked, fastest, "{set} {press}");
    }
}

/// Nothing says that they are awake: the firm strokes are left out, and the light ones go on to the
/// end, with nothing refused.
#[test]
fn someone_asleep_gets_no_firm_strokes() {
    let mut dice = Dice::new(0);
    let mut all = looked_over(Make::thrown(|n| dice.below(n)));
    // The last thing they say, long before the helper has looked at the lines.
    all.session.keeper.wheel(45_000);
    all.goes(200_000);
    all.agrees();
    assert!(all.lanes().firm.is_some());
    let mut deepest = 0;
    let mut parts = BTreeSet::new();
    all.runs_out(false, |all| {
        parts.insert(all.part());
        deepest = deepest.max(all.presses()[0]);
    });
    assert_eq!((all.done, all.end, all.harms()), (true, None, vec![]));
    assert_eq!(all.broken, []);
    assert!(
        !parts.contains("firm") && parts.contains("light again"),
        "{parts:?}"
    );
    assert!(deepest < 30_000, "{deepest}");
}

/// The last thing they say is so long ago that the firm strokes have begun when it stops counting:
/// they give way to lighter ones before the guard has to refuse them.
#[test]
fn someone_who_dozes_off_gets_lighter_strokes() {
    let mut all = person(0);
    let from = all.room.now;
    all.until("firm", 30_000);
    let until_firm = u32::try_from(all.room.now - from).unwrap();

    let mut dice = Dice::new(0);
    let mut all = looked_over(Make::thrown(|n| dice.below(n)));
    all.session.keeper.wheel(45_000);
    all.goes(285_000_u32.saturating_sub(until_firm));
    all.agrees();
    if until_firm > 285_000 {
        all.goes(until_firm - 285_000);
        all.session.keeper.wheel(45_000);
    }
    let (mut firm, mut left) = (0, 0);
    all.runs_out(false, |all| {
        if all.part() == "firm" {
            (firm, left) = (firm + TURN, all.session.keeper.awake_for());
        }
    });
    assert!((3_000..20_000).contains(&firm), "{firm}");
    assert!((9_000..11_000).contains(&left), "{left}");
    assert_eq!(
        (all.done, &all.broken, all.harms()),
        (true, &vec![], vec![])
    );
}

/// "More here" over and over: the place has had its share in the end, and then it goes on to the
/// next part, and the run doesn't end by that.
#[test]
fn more_here_has_an_end() {
    let mut all = person(0);
    all.session.keeper.wheel(45_000);
    all.until("firm", 30_000);
    let from = all.room.now;
    while all.part() == "firm" {
        all.masseur.hears(Word::More);
        all.is_awake();
        all.turn();
        assert!(
            all.runs() && all.room.now < from + 1_200_000,
            "{:?}",
            all.broken
        );
    }
    let took = all.room.now - from;
    println!("more here for {took} ms, then {:?}", all.broken);
    // The place has had as much as the guard lets it, and the app stops asking for more.
    assert!(matches!(all.broken[..], [(Rule::Long, turns)] if turns < 200));
    assert!(took > 60_000, "{took}");
    all.runs_out(true, |_| {});
    assert_eq!((all.done, all.end, all.harms()), (true, None, vec![]));
}

/// "More here" said while the hands still land is kept, and the first strokes are short ones there.
#[test]
fn more_here_is_heard_as_they_land() {
    let mut all = person(0);
    let from = all.lanes().broad.unwrap().along.0;
    while all.presses() == [0, 0] {
        all.turn();
    }
    all.masseur.hears(Word::More);
    let mut far = 0;
    for _ in 0..7_000 / TURN {
        all.turn();
        far = far.max(all.felt.unwrap().hands[0].along - from);
    }
    assert!((45_000..52_000).contains(&far), "{far}");
}

/// A rest during the last touch puts it off, and begins nothing anew.
#[test]
fn a_rest_at_the_end_is_not_a_new_beginning() {
    let mut all = person(0);
    all.until("slow and light", 6_000);
    while !all.part().starts_with("resting") {
        all.masseur.hears(Word::Next);
        all.turn();
    }
    all.session.keeper.rests(true);
    all.goes(10_000);
    assert!(all.presses().iter().all(|press| *press > 2_000));
    all.session.keeper.rests(false);
    all.runs_out(true, |all| {
        assert!(all.done || all.part().starts_with("resting"))
    });
    assert_eq!((all.done, all.end, all.harms()), (true, None, vec![]));
}

/// "Next" goes on a part at a time, and the last of them leads to the hands leaving softly. "More
/// here" stays for short strokes round where the hands are, and then goes on.
#[test]
fn next_goes_on_and_more_stays_here() {
    let mut all = person(0);
    all.until("light", 6_000);
    let lane = all.lanes().light.unwrap();
    all.goes(1_500);
    let at = all.felt.unwrap().hands[0].along;
    all.masseur.hears(Word::More);
    let (mut low, mut high) = (at, at);
    all.goes(1_500);
    for _ in 0..5_000 / TURN {
        all.turn();
        let along = all.felt.unwrap().hands[0].along;
        (low, high) = (low.min(along), high.max(along));
    }
    assert!(
        low >= at - 53_000 && high <= at + 53_000,
        "{low} {at} {high}"
    );
    assert!(high - low > 45_000, "{low} {high}");
    all.goes(20_000);
    let mut far = 0;
    for _ in 0..10_000 / TURN {
        all.turn();
        far = far.max(all.felt.unwrap().hands[0].along.abs_diff(at));
    }
    assert!(far > 60_000, "{far} in {lane:?}");

    let mut parts = vec![all.part()];
    for _ in 0..14 {
        all.masseur.hears(Word::Next);
        all.goes(300);
        if parts.last() != Some(&all.part()) {
            parts.push(all.part());
        }
    }
    println!("{parts:?}");
    assert_eq!(parts.last(), Some(&"resting, and then both hands leave"));
    all.runs_out(true, |_| {});
    assert_eq!((all.done, all.end, all.harms()), (true, None, vec![]));
    let comfort = all.room.judge.comfort;
    assert_eq!((comfort.abrupt, comfort.left), (0, 1), "{comfort:?}");
}

/// The view, and the rows the hands are in.
fn pictures(all: &Together) -> ([[u8; view::COLUMNS]; view::ROWS], [usize; 2]) {
    let sees = all.sees();
    let rows = sees.felt.hands.map(|hand| view::place(&sees, &hand).0);
    (view::draw(&sees), rows)
}

/// They shift by a little more than the guard lets pass: both hands go up, and come down again on
/// the same lanes on the person.
#[test]
fn after_a_small_shift_it_goes_on_where_it_was_on_them() {
    let mut all = person(0);
    all.until("moderate", 20_000);
    let part = all.part();
    let lanes = all.lanes();
    let (seen, rows) = pictures(&all);
    all.room.body.shifts(Point {
        up: 25_000,
        out: 20_000,
    });
    let mut up = false;
    for _ in 0..8_000 / TURN {
        all.turn();
        let shifts = all.session.keeper.holds() == Some(Holds::Shift);
        if up && !shifts {
            break;
        }
        up |= shifts;
    }
    assert!(up);
    // The picture is of them, so it is the same wherever they lie.
    let (after, _) = pictures(&all);
    let cells = seen.iter().flatten().zip(after.iter().flatten());
    let others =
        cells.filter(|(a, b)| a != b && !a.is_ascii_alphabetic() && !b.is_ascii_alphabetic());
    assert!(others.count() <= 2, "{seen:?} {after:?}");
    assert_eq!(all.lanes(), lanes);
    let moved = all.session.keeper.map().unwrap().moved();
    assert!(moved.0.abs_diff(25_000) < 5_000 && moved.1.abs_diff(20_000) < 5_000);
    let mut landing = Landing::default();
    while !(landing.over && all.presses().iter().all(|press| *press > 20_000)) {
        let how = (all.end, all.part(), all.refused);
        assert!(all.runs() && all.part() == part, "{landing:?} {how:?}");
        all.turn();
        landing.look(&all);
    }
    landing.assert("after the shift");
    assert_eq!(pictures(&all).1, rows);
    let lane = all.lanes().moderate.unwrap();
    let middle = all.room.body.over(Point { up: 0, out: 0 }).1;
    let across = all.felt.unwrap().hands.map(|hand| hand.across - middle);
    assert!(across[1].abs_diff(lane.out) < 6_000, "{across:?} {lane:?}");
    assert!(across[0].abs_diff(-lane.out) < 6_000, "{across:?} {lane:?}");
    all.runs_out(true, |_| {});
    assert_eq!((all.done, all.end, all.harms()), (true, None, vec![]));
}

/// Stopped while one hand has changed its tool and the other hasn't, and started again: it begins
/// anew, and the hand that is ready waits for the other, so that they land together.
#[test]
fn started_again_both_hands_land_together() {
    let mut all = person(0);
    let tools = |all: &Together| all.felt.unwrap().hands.map(|hand| hand.tool);
    while tools(&all)[0] == tools(&all)[1] {
        all.is_awake();
        all.turn();
    }
    all.brain.stop();
    while !all.starts() {
        all.turn();
        assert!(all.room.now < 1_000_000);
    }
    assert_eq!(all.session.stage(), Stage::Open);
    assert_ne!(tools(&all)[0], tools(&all)[1]);
    let mut landing = Landing::default();
    while !landing.over {
        all.turn();
        assert!(all.runs(), "{:?}", all.end);
        landing.look(&all);
    }
    landing.assert("started again");
    assert_eq!((all.part(), &all.broken), ("slow and light", &vec![]));
}

/// No app is heard until the guard has looked and a helper has said yes to the lines, and with
/// nobody there the run ends.
#[test]
fn the_app_is_heard_only_once_the_map_is_checked() {
    let mut all = Together::new(Make::USUAL, 3);
    all.goes(3_000);
    assert!(all.starts());
    for _ in 0..60_000 / TURN {
        all.turn();
        assert_eq!(all.presses(), [0, 0]);
    }
    assert_eq!(all.session.stage(), Stage::Checks);
    assert_eq!(all.part(), "looking where it may go");
    assert!(
        all.felt
            .unwrap()
            .hands
            .iter()
            .all(|hand| hand.height >= 390_000)
    );
    all.agrees();
    all.until("slow and light", 6_000);

    let mut all = Together::new(Make::USUAL, 3);
    all.room.body.here = false;
    all.goes(3_000);
    assert!(all.starts());
    all.goes(80_000);
    assert_eq!((all.end, all.runs()), (Some(End::Nobody), false));
}

type Twist = fn(&mut Wanted, &Felt, &Lines);

/// What each twin makes of each hand's ask.
const TWINS: [(&str, Twist); 6] = [
    ("too hard on a small tool", |ask, felt, _| {
        for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
            if felt.press > 300 && felt.tool == Tool::Roller.number() {
                (hand.press.to, hand.press.fastest) = (80_000, 60_000);
            }
        }
    }),
    ("too fast and hard", |ask, _, _| {
        for hand in ask.hands.iter_mut().filter(|hand| hand.press.to > 0) {
            hand.along.fastest = 400_000;
            hand.press.to = 60_000;
        }
    }),
    ("on the spine", |ask, felt, lines| {
        for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
            if felt.press > 300 {
                (hand.across.to, hand.across.fastest) = (lines.middle, 20_000);
                hand.press.to = 40_000;
            }
        }
    }),
    ("on up to the neck", |ask, felt, lines| {
        for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
            if felt.press > 300 {
                (hand.along.to, hand.along.fastest) = (lines.neck + 40_000, 60_000);
            }
        }
    }),
    ("on its edge", |ask, felt, _| {
        for (hand, felt) in ask.hands.iter_mut().zip(&felt.hands) {
            if felt.press > 300 {
                hand.roll.to = if felt.roll > 0 { -45_000 } else { 45_000 };
                hand.press.to = 20_000;
            }
        }
    }),
    ("one hand into the other", |ask, felt, _| {
        let [one, other] = &mut ask.hands;
        if felt.hands.iter().all(|hand| hand.press <= 300) {
            (one.along, one.across.to) = (other.along, other.across.to);
        }
    }),
];

/// The app's hostile twins: each makes the worst of what it asks in one way. With no guard each
/// does harm, and with the guard none does.
#[test]
fn its_hostile_twins_do_no_harm_through_the_guard() {
    for (name, twist) in TWINS {
        let [bare, guarded] = [true, false].map(|trusts| {
            on_each(&[0, 1, 2, 3], |number| {
                let mut all = person(number);
                all.session.keeper.wheel(60_000);
                (all.twist, all.trusts) = (twist, trusts);
                for _ in 0..600_000 / TURN {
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
        assert!(bare.iter().any(|harms| !harms.is_empty()), "{name}");
        for harms in guarded {
            assert_eq!(harms, [], "{name}");
        }
    }
}

/// The view has the hands over the lane they are on, on each side of the spine, and what has been
/// touched along it.
#[test]
fn the_view_shows_the_hands_and_what_was_touched() {
    let mut all = person(0);
    let show = |all: &Together| {
        let cells = view::draw(&all.sees());
        cells.map(|row| String::from_utf8(row.to_vec()).unwrap())
    };
    let first = show(&all);
    assert!(first.iter().all(|row| !row.contains([':', '+', 'A', 'B'])));
    // The bare table is blank.
    let bare = first.iter().map(|row| row.matches(' ').count());
    assert!(bare.sum::<usize>() > 30);
    all.until("moderate", 20_000);
    let later = show(&all);
    println!("{}\n---\n{}", first.join("\n"), later.join("\n"));
    let row_of = |c| later.iter().position(|row| row.contains(c)).unwrap();
    let (one, other) = (row_of('A'), row_of('B'));
    assert_eq!((one + other, one < other), (view::ROWS - 1, true));
    for row in [one, other] {
        assert!(later[row].matches([':', '+']).count() > 8, "{}", later[row]);
    }
    assert!(later[view::ROWS / 2].contains("xxxxxxxxxx"));
}

/// If the guard refuses all that an app asks, whichever it is, the next one has the hands before
/// the guard would end the run. Each of the eight people here is refused in every part in turn.
#[test]
fn whichever_app_is_refused_the_next_one_goes_on() {
    on_each(&(0..8).collect::<Vec<_>>(), |number| {
        for part in 0..9 {
            let mut all = person(number);
            all.session.keeper.allows_cups(true);
            all.until("slow and light", 6_000);
            for _ in 0..part {
                let app = all.masseur.place();
                while all.masseur.place() == app {
                    // The towels need some lotion to take off.
                    if part < 8 || app != 2 {
                        all.masseur.hears(Word::Next);
                    }
                    all.is_awake();
                    all.goes(300);
                }
            }
            all.goes(3_000);
            let (app, from) = (all.masseur.place(), all.room.now);
            assert_eq!(app, part);
            all.twist = |wanted, _, _| wanted.table = 45_000;
            while all.masseur.place() == app {
                all.turn();
                assert!(all.runs() && !all.done, "{number} {part}: {:?}", all.end);
            }
            let took = all.room.now - from;
            assert!(took < 4_500, "{number} {part}: {took}");
            // Let do again, it goes on, and nothing has hurt.
            all.twist = |_, _, _| {};
            all.goes(10_000);
            let over = all.masseur.place() >= 9;
            assert!(over || all.runs() && all.end.is_none(), "{number} {part}");
            assert_eq!(all.harms(), [], "{number} {part}");
        }
    });
}

/// A person who coughs now and then, awake: nobody is harmed, and the massage goes on to its end.
/// It is not smooth. The hands come off for a moment, cups snap, and presses jump, on most of them.
#[test]
fn a_cough_harms_nobody_and_it_goes_on() {
    let all = on_each(&people(), |number| {
        let mut all = person(number);
        all.session.keeper.allows_cups(true);
        all.session.keeper.wheel(45_000);
        let mut coughs = 0;
        for turn in 1..2_400_000 / TURN {
            if all.done || !all.runs() {
                break;
            }
            if turn % (97_000 / TURN) == 0 {
                all.room.body.coughs();
                coughs += 1;
            }
            all.is_awake();
            all.turn();
        }
        assert_eq!(
            (all.done, all.end, all.harms()),
            (true, None, vec![]),
            "{number}"
        );
        assert!(coughs >= 10, "{number}: {coughs}");
        let comfort = all.room.judge.comfort;
        [comfort.left - 1, comfort.snaps, comfort.jerks]
    });
    let some = [0, 1, 2].map(|what| all.iter().filter(|rough| rough[what] > 0).count());
    println!(
        "of {}, contact lost, cups snapped and presses jumped on {some:?}",
        all.len()
    );
}

/// Hair that hangs loose down the back is caught by what turns, and nothing here knows of it: no
/// rule of the guard's, and nothing the app is let see. So their hair is to be up.
#[test]
fn loose_hair_is_caught() {
    let caught = on_each(&(0..8).collect::<Vec<_>>(), |number| {
        let mut all = person(number);
        all.room.body.make.hair = 150_000;
        all.session.keeper.wheel(45_000);
        all.runs_out(true, |_| {});
        let harms = all.harms();
        assert!(
            harms.iter().all(|harm| *harm == Harm::Caught),
            "{number}: {harms:?}"
        );
        !harms.is_empty()
    });
    println!("{caught:?}");
    assert!(caught.contains(&true));
}
