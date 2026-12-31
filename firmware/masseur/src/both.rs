//! Both hands together, one on each side of the spine: how they come to where they are to be, and
//! how they rest while one smaller app gives them to the next.

use tentzhen_massage_parts::{HANDS, HandWanted, Tool};

use crate::hand::{self, Goal, REST};
use crate::{Sees, TURN};

/// Which way out from the spine each hand is.
pub const SIDES: [i32; HANDS] = [-1, 1];
/// The guard keeps the hands 12 cm from each other, and this is just more, in micrometres.
pub const NEAR: u32 = 121_000;
/// How long what is asked may be refused before an app goes on to something else, in milliseconds.
const REFUSED: u32 = 1_500;
/// How often it may begin to be refused before the same.
const TIMES: u32 = 8;

/// Whether both are at their goals and on them.
pub fn are_there(sees: &Sees, goals: &[Goal; HANDS]) -> bool {
    [0, 1].iter().all(|&hand| {
        let far = sees.along(hand).abs_diff(goals[hand].along);
        hand::is_on(sees, hand, &goals[hand]) && far < 1_000
    })
}

/// One turn of the way to their goals. Off the body they come down together, and to another tool or
/// over what may not be touched they go one at a time, so that a hand is always on them.
pub fn come(sees: &Sees, goals: &[Goal; HANDS]) -> [HandWanted; HANDS] {
    let touch = [0, 1].map(|hand| hand::touches(sees, hand));
    // How far each has to go outward. After they have shifted one goes toward the other, and it
    // waits until that one is out of its way.
    let out = [0, 1].map(|hand| {
        let across = goals[hand].across + sees.map.moved().1;
        SIDES[hand] * (across - sees.felt.hands[hand].across)
    });
    let waits = |hand: usize| {
        let other = 1 - hand;
        let across = goals[hand].across + sees.map.moved().1;
        let near = across.abs_diff(sees.felt.hands[other].across) < NEAR;
        !touch[hand] && out[hand] < -1_000 && out[other] > 1_000 && near
    };
    if let Some(hand) = [0, 1].into_iter().find(|hand| waits(*hand)) {
        let mut both = [0, 1].map(|hand| hand::goes(sees, hand, &goals[hand]));
        both[hand] = hand::waits(sees, hand);
        // The other goes out of the way on them, with the tool it has, if it can.
        let other = 1 - hand;
        let tool = Tool::of(sees.felt.hands[other].tool).unwrap_or(goals[other].tool);
        let has = Goal {
            tool,
            press: REST,
            ..goals[other]
        };
        if hand::slides(sees, other, &has) {
            both[other] = hand::glides(sees, other, &has);
        }
        return both;
    }
    if touch == [false, false] {
        // Down together, once both are over their places, and slowly from the same height.
        let slow = hand::near(sees, &goals[0]).max(hand::near(sees, &goals[1]));
        let over = [0, 1].map(|hand| hand::is_over(sees, hand, &goals[hand]));
        let both = over == [true, true];
        return [0, 1].map(|hand| {
            if over[hand] && !both {
                hand::waits(sees, hand)
            } else {
                hand::goes(
                    sees,
                    hand,
                    &Goal {
                        slow,
                        ..goals[hand]
                    },
                )
            }
        });
    }
    // One rests on them while the other has to lift.
    let first = hand::slides(sees, 0, &goals[0]);
    let waits = first && !touch[1];
    [0, 1].map(|hand| {
        if hand == 0 && !waits || hand == 1 && first {
            hand::goes(sees, hand, &goals[hand])
        } else {
            hand::rests(sees, hand)
        }
    })
}

/// Where they are, at rest if they touch and still if they don't.
pub fn rest(sees: &Sees) -> [HandWanted; HANDS] {
    [0, 1].map(|hand| {
        if hand::touches(sees, hand) {
            hand::rests(sees, hand)
        } else {
            hand::waits(sees, hand)
        }
    })
}

/// Whether neither presses with more than a hand at rest does.
pub fn are_light(sees: &Sees) -> bool {
    let light = |hand: usize| sees.felt.hands[hand].press <= REST + 500;
    light(0) && light(1)
}

/// What an app does about an ask that was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    None,
    /// It has just begun: the person may have said "not here", and the way is another.
    Begins,
    Goes,
    /// It has gone on for too long, or come too often: something else, then.
    Enough,
}

/// How long what was asked has been refused, in milliseconds, and how often that has begun.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Refused {
    ms: u32,
    times: u32,
}

impl Refused {
    pub const fn new() -> Self {
        Self { ms: 0, times: 0 }
    }

    /// While the app `looks` for its way the hands only rest, and what is refused then says nothing
    /// of the way that it will ask for.
    pub fn turn(&mut self, sees: &Sees, looks: bool) -> Refusal {
        if looks {
            return Refusal::None;
        }
        if sees.refused.is_none() {
            self.ms = 0;
            return Refusal::None;
        }
        self.ms += TURN;
        if self.ms == TURN {
            self.times += 1;
        }
        if self.ms >= REFUSED || self.times > TIMES {
            *self = Self::new();
            return Refusal::Enough;
        }
        if self.ms == TURN {
            Refusal::Begins
        } else {
            Refusal::Goes
        }
    }
}
