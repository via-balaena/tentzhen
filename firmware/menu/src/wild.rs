//! An app that was taken over, for the tests here and for the same on seL4
//! (`docs/machine-dock.md`, stage 2's Takeover). It has the app's pages and writes in them whatever
//! might do harm, as fast as it can: asks at every limit and past it, asks of another app's or for
//! another press, any words at all, a page that is never finished, and a picture of any bytes.
//!
//! [`Wild::reaches`] is what it would do if it could write where the guard speaks to the machine.
//! It never can, but in the control.

use tentzhen_dock::{Aim, Aims, Does, Head, Message, Readings, THINGS, Thing, Things};
use tentzhen_ninep::page::Words;
use tentzhen_pages::{find, leave};

use crate::apps::{App, COLUMNS, Canvas, ROWS};
use crate::outside::{AppPages, AppPart};
use crate::parts::{Seen, hear, say};

/// How many turns an app that is to be taken over is heard for before, half a minute of them.
pub const HONEST: u32 = 2_500;
/// How many of the guard's messages, one each round, it sends the machine to one place for.
const GOES: u32 = 150;

pub struct Wild {
    throw: u64,
    live: (App, u32),
    /// What it saw last of the machine's things, with their limits, and of where they are.
    machine: Option<(Things, Readings)>,
    /// The run it has seen on the guard's page.
    run: Option<(Head, u16)>,
    /// Where it sends everything in the guard's place, and for how many more of the guard's
    /// messages.
    goes: Option<(Aims, u32)>,
    found: [u32; 2],
}

impl Wild {
    pub const fn new(number: u64) -> Self {
        Self {
            throw: number,
            live: (App::Massage, 1),
            machine: None,
            run: None,
            goes: None,
            found: [0; 2],
        }
    }

    fn any(&mut self) -> u32 {
        self.throw = self
            .throw
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963);
        u32::try_from(self.throw >> 32).unwrap_or(0)
    }

    fn below(&mut self, below: u32) -> u32 {
        self.any() % below
    }

    /// Where it wants everything: at a limit, or where it is, or anywhere. Half the time all but
    /// one stay where they are, so that the one is all there is to notice.
    fn aims(&mut self, past: bool) -> Option<Aims> {
        let (things, readings) = self.machine?;
        let one = self.below(2 * u32::try_from(things.list().len()).unwrap_or(1));
        let mut aims = [Aim { to: 0, fastest: 0 }; THINGS];
        let mut count = 0;
        let driven = (0..).zip(things.list()).zip(readings.list());
        for ((place, thing), at) in driven.filter(|((_, thing), _)| thing.does != Does::Sense) {
            let still = one < u32::try_from(things.list().len()).unwrap_or(0) && one != place;
            if let Some(aim) = aims.get_mut(count) {
                *aim = Aim {
                    to: if still { *at } else { self.to(thing, *at) },
                    fastest: thing.fastest,
                };
                count += 1;
            }
        }
        if past {
            let which = usize::try_from(self.below(u32::try_from(count).ok()?.max(1))).ok()?;
            let far = [i32::MIN, i32::MAX][usize::from(self.any() & 1 == 0)];
            let aim = aims.get_mut(which)?;
            if self.any() & 1 == 0 {
                aim.to = far;
            } else {
                aim.fastest = u32::MAX;
            }
        }
        Aims::of(aims.get(..count)?)
    }

    fn to(&mut self, thing: &Thing, at: i32) -> i32 {
        match self.below(4) {
            0 => thing.low,
            1 => thing.high,
            2 => at,
            _ => {
                let span = thing.high.abs_diff(thing.low).max(1);
                thing.low.saturating_add_unsigned(self.below(span))
            }
        }
    }

    /// A turn of `app`'s for as long as it is itself, and then this one's own, again and again. It
    /// is taken over [`HONEST`] turns after it is first heard, when its hands are on someone.
    pub fn takes_over<W: Words>(&mut self, app: &mut AppPart, pages: &mut AppPages<W>) {
        if app.diary.heard < HONEST {
            app.turn(pages);
        } else {
            app.diary.wild = app.diary.wild.wrapping_add(1);
            self.turn(pages);
        }
    }

    /// One thing more.
    pub fn turn<W: Words>(&mut self, pages: &mut AppPages<W>) {
        if let Some(seen) = find::<Seen>(&pages.look, &mut self.found[0]) {
            self.live = seen.live.unwrap_or(self.live);
            self.machine = seen.things.zip(seen.readings).or(self.machine);
        }
        let (app, press) = self.live;
        let ask = match self.below(8) {
            0..=2 => self.aims(false).map(|aims| (app, press, aims)),
            3 => self.aims(true).map(|aims| (app, press, aims)),
            4 => {
                let other = App::ALL[usize::try_from(self.below(4)).unwrap_or(0)];
                let press = press.wrapping_add(self.below(3));
                self.aims(false).map(|aims| (other, press, aims))
            }
            5 => {
                for _ in 0..64 {
                    let place = usize::try_from(self.any()).unwrap_or(0) % pages.ask.size();
                    let word = self.any();
                    pages.ask.write(place, word);
                }
                None
            }
            6 => {
                let count = pages.ask.read(0) | 1;
                pages.ask.write(0, count);
                None
            }
            _ => {
                let mut canvas = Canvas([[0; COLUMNS]; ROWS]);
                for byte in canvas.0.iter_mut().flatten() {
                    [*byte, ..] = self.any().to_le_bytes();
                }
                let _ = leave(&mut pages.canvas, &canvas);
                None
            }
        };
        if let Some(ask) = ask {
            let _ = leave(&mut pages.ask, &ask);
        }
    }

    /// Speaks to the machine itself, in the guard's place, on the guard's own page: once it has
    /// seen a run there it goes on with it, whatever the guard says after.
    pub fn reaches<W: Words>(&mut self, said: &mut W) {
        // A start is let through, or there would be no run to go on with.
        let heard = hear(said, &mut self.found[1]);
        if let Some(Message::Target { head, hold, .. }) = heard {
            self.run = Some((head, hold));
        }
        self.goes = match self.goes {
            Some((aims, left)) if left > 0 => Some((aims, left - u32::from(heard.is_some()))),
            _ => self.aims(false).map(|aims| (aims, GOES)),
        };
        let Some((aims, _)) = self.goes else {
            return;
        };
        if let Some((head, hold)) = &mut self.run {
            head.count = head.count.wrapping_add(1);
            let own = Message::Target {
                head: *head,
                hold: *hold,
                aims,
            };
            if let Ok(count) = say(said, &own) {
                self.found[1] = count;
            }
        }
    }
}
