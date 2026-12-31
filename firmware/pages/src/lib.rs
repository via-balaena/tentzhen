//! What one part of the brain leaves for another in a page they share (`docs/machine-dock.md`,
//! stage 2), with no standard library and no allocation.
//!
//! One part writes a page and another reads it, with a count that says when a whole new thing is
//! there, as in step 4's (`tentzhen_ninep::page`). There a frame of bytes goes in; here a thing
//! writes itself ([`Put`]), field after field, each in a word of its own or two, straight into the
//! page, and is read back the same way ([`Take`]). [`shared!`] makes both from one list of the
//! fields, so that the two can't differ.
//!
//! **What another part left is any words there may be.** Reading ends in the thing, or in `None`
//! when the words are no such thing: too few or too many, or a number that stands for nothing. Each
//! word is read once, so what the other writes meanwhile can't change one that was looked at.
//!
//! A word for each field and no copy, because what the guard lets the app read of a person is over
//! 10,000 of them. Written out byte by byte first and then copied to the page, as at first here,
//! one of its turns on QEMU was cut in five by the schedule (2026-12-30). Few of them change from
//! one turn to the next, so they lie in strips ([`Strips`]), and one that is as it was is neither
//! written nor read again.
//!
//! Both ends are one program here, built once, so no version is in it.

#![no_std]
#![forbid(unsafe_code)]

use tentzhen_dock::{Aim, Aims, Does, Ended, Readings, THINGS, Thing, Things, Unit};
pub use tentzhen_ninep::page::{Long, Words};

/// The page's first word is a count, as in a page of `tentzhen_ninep`: odd while a thing is being
/// written, and another even number after each.
const COUNT: usize = 0;
/// Its second is how many words the thing takes, which follow.
const LENGTH: usize = 1;
const FIRST: usize = 2;

/// Writes one word after another into a page. One past the end of the room it has is left out, and
/// then the page is not said to be whole.
pub struct Pen<'a, W> {
    page: &'a mut W,
    at: usize,
    end: usize,
}

impl<W: Words> Pen<'_, W> {
    pub fn word(&mut self, word: u32) {
        if self.at < self.end {
            self.page.write(self.at, word);
        }
        self.at = self.at.saturating_add(1);
    }
}

/// Reads one word after another from a page, each of them once.
pub struct Eye<'a, W> {
    page: &'a W,
    at: usize,
    end: usize,
}

impl<W: Words> Eye<'_, W> {
    pub fn word(&mut self) -> Option<u32> {
        if self.at >= self.end {
            return None;
        }
        let word = self.page.read(self.at);
        self.at += 1;
        Some(word)
    }
}

/// What is written to a page.
pub trait Put {
    fn put<W: Words>(&self, pen: &mut Pen<W>);
}

/// What is read from one.
pub trait Take: Sized {
    fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self>;
}

impl<T: Put> Put for &T {
    fn put<W: Words>(&self, pen: &mut Pen<W>) {
        T::put(self, pen);
    }
}

/// Writes `what` from the word `at` on, and gives how many words it took. What doesn't fit before
/// `end` is left out.
fn write<W: Words>(page: &mut W, at: usize, end: usize, what: &impl Put) -> Result<usize, Long> {
    let mut pen = Pen {
        end: end.min(page.size()),
        page,
        at,
    };
    what.put(&mut pen);
    if pen.at > pen.end {
        return Err(Long);
    }
    Ok(pen.at - at)
}

/// Leaves `what` in a page, and gives the page's new count. A thing that is too long leaves nothing
/// there that can be found, until the next.
pub fn leave(page: &mut impl Words, what: &impl Put) -> Result<u32, Long> {
    leave_with(page, what, usize::MAX, |_| Ok(()))
}

/// The same with the thing before `end`, and with what `more` writes elsewhere in the page.
fn leave_with<W: Words>(
    page: &mut W,
    what: &impl Put,
    end: usize,
    more: impl FnOnce(&mut W) -> Result<(), Long>,
) -> Result<u32, Long> {
    if page.size() < FIRST {
        return Err(Long);
    }
    let odd = page.read(COUNT) | 1;
    page.write(COUNT, odd);
    let length = write(page, FIRST, end, what);
    more(page)?;
    page.write(LENGTH, u32::try_from(length?).map_err(|_| Long)?);
    let even = odd.wrapping_add(1);
    page.write(COUNT, even);
    Ok(even)
}

/// What was left in a page since the count was `last`. What is there and is no such thing is passed
/// over. One that is not all there yet, or that is written over meanwhile, is found when it is.
pub fn find<T: Take>(page: &impl Words, last: &mut u32) -> Option<T> {
    find_by(page, last, T::take)?
}

/// How a page has a thing that is long and changes little: a head, and `N` strips, each with a
/// place of its own and a count of how often it was written. The writer writes the strips that
/// changed, and the reader reads those whose count is another than when it read them last.
///
/// The counts are in the page alone. So a writer that begins anew goes on from them, and need only
/// say that every strip has changed.
#[derive(Clone, Copy, Debug)]
pub struct Strips<const N: usize> {
    /// The most words the head may take, and each strip.
    pub head: usize,
    pub room: usize,
}

/// What a reader has found in such a page: the page's count, and each strip's when it was read, or
/// 0 for one that is to be read whatever its count is.
#[derive(Clone, Copy, Debug)]
pub struct Found<const N: usize> {
    last: u32,
    strips: [u32; N],
}

impl<const N: usize> Found<N> {
    pub const NOTHING: Self = Self {
        last: 0,
        strips: [0; N],
    };
}

impl<const N: usize> Strips<N> {
    /// Where the strips' counts begin, and the strip `which`.
    const fn counts(&self) -> usize {
        FIRST + self.head
    }
    const fn at(&self, which: usize) -> usize {
        self.counts() + N + which * self.room
    }

    /// How many words it all takes.
    pub const fn size(&self) -> usize {
        self.at(N)
    }

    /// Leaves the head, and of the strips those that `changed`. One that is too long leaves nothing
    /// there that can be found, until it is left again and fits.
    pub fn leave<S: Put, W: Words>(
        &self,
        page: &mut W,
        head: &impl Put,
        changed: impl IntoIterator<Item = usize>,
        strip: impl Fn(usize) -> S,
    ) -> Result<u32, Long> {
        if page.size() < self.size() {
            return Err(Long);
        }
        leave_with(page, head, self.counts(), |page| {
            let mut all = Ok(());
            for which in changed.into_iter().filter(|which| *which < N) {
                let at = self.at(which);
                all = all.and(write(page, at, at + self.room, &strip(which)).map(|_| ()));
                // Last, so that a strip with this count is the whole of it. And never 0.
                let count = page.read(self.counts() + which).wrapping_add(1).max(1);
                page.write(self.counts() + which, count);
            }
            all
        })
    }

    /// The head that was left since the last that was `found`, once `strip` has had each strip that
    /// is new. With nothing new in the page there is `None`. There is `Some(None)` when what is
    /// there is no such thing or was written over meanwhile: then what `strip` had is of no use,
    /// and the next time it gets every one.
    pub fn find<H: Take, S: Take>(
        &self,
        page: &impl Words,
        found: &mut Found<N>,
        mut strip: impl FnMut(usize, S),
    ) -> Option<Option<H>> {
        if page.size() < self.size() {
            return None;
        }
        let Found { last, strips } = found;
        let mut begun = false;
        let head = find_by(page, last, |eye| {
            begun = true;
            let head = H::take(eye)?;
            for (which, was) in strips.iter_mut().enumerate() {
                let count = page.read(self.counts() + which);
                if count != *was {
                    let at = self.at(which);
                    let end = at + self.room;
                    strip(which, S::take(&mut Eye { page, at, end })?);
                    *was = count;
                }
            }
            Some(head)
        });
        let head = head.flatten();
        if begun && head.is_none() {
            *strips = [0; N];
        }
        begun.then_some(head)
    }
}

/// What `by` makes of what was left since: `None` if there is nothing new, or not all of it yet.
fn find_by<T, W: Words>(
    page: &W,
    last: &mut u32,
    by: impl FnOnce(&mut Eye<W>) -> Option<T>,
) -> Option<Option<T>> {
    if page.size() < FIRST {
        return None;
    }
    let count = page.read(COUNT);
    if count & 1 == 1 || count == *last {
        return None;
    }
    let length = usize::try_from(page.read(LENGTH)).unwrap_or(usize::MAX);
    let end = FIRST.saturating_add(length);
    let what = if end <= page.size() {
        let mut eye = Eye {
            page,
            at: FIRST,
            end,
        };
        by(&mut eye).filter(|_| eye.at == eye.end)
    } else {
        None
    };
    if page.read(COUNT) != count {
        return None;
    }
    *last = count;
    Some(what)
}

macro_rules! numbers {
    ($($number:ty),*) => {$(
        impl Put for $number {
            fn put<W: Words>(&self, pen: &mut Pen<W>) {
                pen.word(u32::from(*self));
            }
        }
        impl Take for $number {
            fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
                Self::try_from(eye.word()?).ok()
            }
        }
    )*};
}
numbers!(u8, u16, u32);

impl Put for i32 {
    fn put<W: Words>(&self, pen: &mut Pen<W>) {
        pen.word(self.cast_unsigned());
    }
}

impl Take for i32 {
    fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
        eye.word().map(u32::cast_signed)
    }
}

impl Put for u64 {
    /// Its low half first.
    fn put<W: Words>(&self, pen: &mut Pen<W>) {
        let [a, b, c, d, high @ ..] = self.to_le_bytes();
        pen.word(u32::from_le_bytes([a, b, c, d]));
        pen.word(u32::from_le_bytes(high));
    }
}

impl Take for u64 {
    fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
        let (low, high) = (eye.word()?, eye.word()?);
        Some(u64::from(high) << 32 | u64::from(low))
    }
}

impl Put for i64 {
    fn put<W: Words>(&self, pen: &mut Pen<W>) {
        self.cast_unsigned().put(pen);
    }
}

impl Take for i64 {
    fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
        u64::take(eye).map(u64::cast_signed)
    }
}

impl Put for bool {
    fn put<W: Words>(&self, pen: &mut Pen<W>) {
        u8::from(*self).put(pen);
    }
}

impl Take for bool {
    fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
        match u8::take(eye)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

impl<T: Put> Put for Option<T> {
    fn put<W: Words>(&self, pen: &mut Pen<W>) {
        self.is_some().put(pen);
        if let Some(what) = self {
            what.put(pen);
        }
    }
}

impl<T: Take> Take for Option<T> {
    fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
        Some(if bool::take(eye)? {
            Some(T::take(eye)?)
        } else {
            None
        })
    }
}

impl<T: Put, const N: usize> Put for [T; N] {
    fn put<W: Words>(&self, pen: &mut Pen<W>) {
        self.iter().for_each(|each| each.put(pen));
    }
}

impl<T: Take + Copy + Default, const N: usize> Take for [T; N] {
    fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
        let mut all = [T::default(); N];
        for each in &mut all {
            *each = T::take(eye)?;
        }
        Some(all)
    }
}

macro_rules! together {
    ($($each:ident $place:tt),*) => {
        impl<$($each: Put),*> Put for ($($each,)*) {
            fn put<W: Words>(&self, pen: &mut Pen<W>) {
                $(self.$place.put(pen);)*
            }
        }
        impl<$($each: Take),*> Take for ($($each,)*) {
            fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
                Some(($($each::take(eye)?,)*))
            }
        }
    };
}
together!(A 0, B 1);
together!(A 0, B 1, C 2);

/// Makes a type [`Put`] and [`Take`]: a struct by the list of its fields, and an enum by a number
/// for each of its variants, with what it holds. One left out doesn't build.
#[macro_export]
macro_rules! shared {
    (struct $name:ident { $($field:ident),* $(,)? }) => {
        impl $crate::Put for $name {
            fn put<W: $crate::Words>(&self, pen: &mut $crate::Pen<W>) {
                $($crate::Put::put(&self.$field, pen);)*
            }
        }
        impl $crate::Take for $name {
            fn take<W: $crate::Words>(eye: &mut $crate::Eye<W>) -> Option<Self> {
                Some(Self { $($field: $crate::Take::take(eye)?),* })
            }
        }
    };
    (enum $name:ident {
        $($number:literal $variant:ident
            $({ $($field:ident),* })? $(( $($held:ident),* ))?),* $(,)?
    }) => {
        impl $crate::Put for $name {
            fn put<W: $crate::Words>(&self, pen: &mut $crate::Pen<W>) {
                match self {
                    $(Self::$variant $({ $($field),* })? $(( $($held),* ))? => {
                        $crate::Put::put(&$number, pen);
                        $($($crate::Put::put($field, pen);)*)?
                        $($($crate::Put::put($held, pen);)*)?
                    })*
                }
            }
        }
        impl $crate::Take for $name {
            fn take<W: $crate::Words>(eye: &mut $crate::Eye<W>) -> Option<Self> {
                match <u8 as $crate::Take>::take(eye)? {
                    $($number => {
                        $($(let $field = $crate::Take::take(eye)?;)*)?
                        $($(let $held = $crate::Take::take(eye)?;)*)?
                        Some(Self::$variant $({ $($field),* })? $(( $($held),* ))?)
                    })*
                    _ => None,
                }
            }
        }
    };
}

shared!(enum Does { 0u8 Move, 1u8 Switch, 2u8 Sense });
shared!(enum Unit {
    0u8 One, 1u8 Micrometre, 2u8 Millidegree, 3u8 Millivolt, 4u8 Milliamp, 5u8 MilliCelsius,
    6u8 Pascal, 7u8 Thousandth, 8u8 Millinewton,
});
shared!(enum Ended {
    0u8 None, 1u8 Stop, 2u8 RanOut, 3u8 Button, 4u8 Wire, 5u8 Fault, 6u8 Asked, 7u8 Clock,
});
shared!(struct Thing { does, unit, low, high, fastest });
shared!(struct Aim { to, fastest });

/// A list of up to [`THINGS`], its length first.
fn put_all<T: Put, W: Words>(all: &[T], pen: &mut Pen<W>) {
    u8::try_from(all.len()).unwrap_or(u8::MAX).put(pen);
    all.iter().for_each(|each| each.put(pen));
}

fn take_all<T: Take + Copy, L, W: Words>(
    eye: &mut Eye<W>,
    empty: T,
    of: impl Fn(&[T]) -> Option<L>,
) -> Option<L> {
    let mut all = [empty; THINGS];
    let all = all.get_mut(..usize::from(u8::take(eye)?))?;
    for each in all.iter_mut() {
        *each = T::take(eye)?;
    }
    of(all)
}

impl Put for Things {
    fn put<W: Words>(&self, pen: &mut Pen<W>) {
        put_all(self.list(), pen);
    }
}

impl Take for Things {
    fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
        let empty = Thing {
            does: Does::Sense,
            unit: Unit::One,
            low: 0,
            high: 0,
            fastest: 0,
        };
        take_all(eye, empty, Self::of)
    }
}

impl Put for Aims {
    fn put<W: Words>(&self, pen: &mut Pen<W>) {
        put_all(self.list(), pen);
    }
}

impl Take for Aims {
    fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
        take_all(eye, Aim { to: 0, fastest: 0 }, Self::of)
    }
}

impl Put for Readings {
    fn put<W: Words>(&self, pen: &mut Pen<W>) {
        put_all(self.list(), pen);
    }
}

impl Take for Readings {
    fn take<W: Words>(eye: &mut Eye<W>) -> Option<Self> {
        take_all(eye, 0, Self::of)
    }
}

#[cfg(test)]
mod tests;
