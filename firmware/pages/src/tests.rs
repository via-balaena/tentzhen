extern crate std;

use core::cell::Cell;
use core::fmt::Debug;

use std::vec;
use std::vec::Vec;

use super::*;

/// The words `what` is written as.
fn written(what: &impl Put) -> Vec<u32> {
    let cells = vec![Cell::new(0); 4_096];
    leave(&mut &cells[..], what).unwrap();
    let length = usize::try_from(cells[LENGTH].get()).unwrap();
    cells[FIRST..][..length].iter().map(Cell::get).collect()
}

/// What a page with these words in it, and no more room, is found to have.
fn read<T: Take>(words: &[u32]) -> Option<T> {
    let length = u32::try_from(words.len()).unwrap();
    let page = [&[2, length], words].concat();
    let cells: Vec<_> = page.into_iter().map(Cell::new).collect();
    find(&&cells[..], &mut 0)
}

/// It is read back as it was, and no part of its words, nor one word more, is read as such a thing.
fn goes_through<T: Put + Take + PartialEq + Debug>(what: &T) {
    let words = written(what);
    assert_eq!(read::<T>(&words).as_ref(), Some(what));
    for end in 0..words.len() {
        assert_eq!(read::<T>(&words[..end]), None, "{what:?} to {end}");
    }
    let more = [&words[..], &[0]].concat();
    assert_eq!(read::<T>(&more), None, "{what:?} and one more");
}

const THING: Thing = Thing {
    does: Does::Move,
    unit: Unit::Millinewton,
    low: -5,
    high: i32::MAX,
    fastest: u32::MAX,
};

#[test]
fn what_is_left_is_found_as_it_was_and_no_other_length_is_it() {
    goes_through(&u32::MAX);
    goes_through(&(u64::MAX - 5));
    goes_through(&(i64::MIN, -6_i64));
    assert_eq!(written(&0x0000_0001_0000_0002_u64), [2, 1]);
    assert_eq!(written(&(-1, [u8::MAX; 2])), [u32::MAX, 255, 255]);
    goes_through(&[true, false, true]);
    goes_through(&Some((7_u16, -7_i32)));
    goes_through(&None::<u64>);
    goes_through(&(1_u8, Some(2_u32), [3_u64; 2]));
    for many in [0, 1, THINGS] {
        goes_through(&Things::of(&vec![THING; many]).unwrap());
        goes_through(&Aims::of(&vec![Aim { to: -1, fastest: 9 }; many]).unwrap());
        goes_through(&Readings::of(&vec![i32::MIN; many]).unwrap());
    }
}

/// Every number an enum has is another, and every number it has not is none of it.
#[test]
fn each_word_has_a_number_of_its_own() {
    fn words<T: Put + Take>() -> usize {
        let all: Vec<_> = (0..=300).filter_map(|n| read::<T>(&[n])).collect();
        for (n, word) in all.iter().enumerate() {
            assert_eq!(written(word), [u32::try_from(n).unwrap()]);
        }
        for low in 0..=u8::MAX {
            assert!(read::<T>(&[0x100 | u32::from(low)]).is_none());
            assert!(read::<T>(&[u32::from(low) << 24 | 0x80_0000]).is_none());
        }
        all.len()
    }
    assert_eq!(words::<u8>(), 256);
    assert_eq!(words::<bool>(), 2);
    assert_eq!(words::<Does>(), 3);
    assert_eq!(words::<Unit>(), 9);
    assert_eq!(words::<Ended>(), 8);
}

/// Whatever the words are, they are read or they aren't, and what is read is written as the words
/// it was read from: nothing has two ways to be said.
#[test]
fn any_words_are_read_or_not_and_what_is_read_has_one_writing() {
    let mut throw = 5_u32;
    let mut next = move || {
        throw = throw.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        throw >> 8
    };
    let mut were_read = [0; 4];
    for round in 0..200_000 {
        // Small numbers for the most part, or hardly any would be read.
        let mut words: Vec<u32> = (0..next() % 12).map(|_| next() % 3).collect();
        if round % 4 == 0 {
            words.iter_mut().for_each(|word| *word = next());
        }
        let as_it_was = |what: Option<Vec<u32>>, which: usize, count: &mut [u32; 4]| {
            if let Some(what) = what {
                assert_eq!(what, words);
                count[which] += 1;
            }
        };
        type Mixed = (Option<bool>, [Option<u8>; 3], Ended);
        as_it_was(
            read::<Things>(&words).map(|t| written(&t)),
            0,
            &mut were_read,
        );
        as_it_was(read::<Aims>(&words).map(|t| written(&t)), 1, &mut were_read);
        as_it_was(
            read::<Readings>(&words).map(|t| written(&t)),
            2,
            &mut were_read,
        );
        as_it_was(
            read::<Mixed>(&words).map(|t| written(&t)),
            3,
            &mut were_read,
        );
    }
    assert!(were_read.iter().all(|read| *read > 100), "{were_read:?}");
}

/// A list says how many it has. More than there may be is no list, whatever follows.
#[test]
fn a_list_of_more_than_there_may_be_is_none() {
    for many in [THINGS + 1, 255, 1_000] {
        let mut words = vec![0; 1 + many];
        words[0] = u32::try_from(many).unwrap();
        assert_eq!(read::<Readings>(&words), None);
    }
}

#[test]
fn a_page_gives_a_thing_once_and_one_that_doesn_t_fit_isn_t_found() {
    let cells = vec![Cell::new(0); 8];
    let (mut page, mut last) = (&cells[..], 0);
    assert_eq!(find::<u32>(&page, &mut last), None);
    leave(&mut page, &7_u32).unwrap();
    assert_eq!(find::<u32>(&page, &mut last), Some(7));
    assert_eq!(find::<u32>(&page, &mut last), None);

    // Eight words hold six besides the count and the length.
    assert_eq!(leave(&mut page, &[8_u64; 4]), Err(Long));
    assert_eq!(leave(&mut page, &[8_u32; 7]), Err(Long));
    assert_eq!(find::<[u32; 6]>(&page, &mut last), None);
    leave(&mut page, &[9_u64; 3]).unwrap();
    assert_eq!(find(&page, &mut last), Some([9_u64; 3]));

    // What is there and is no such thing is passed over, and not looked at again.
    leave(&mut page, &2_u8).unwrap();
    assert_eq!(find::<bool>(&page, &mut last), None);
    assert_eq!(find::<u8>(&page, &mut last), None);

    // One that says it is longer than its page is.
    cells[LENGTH].set(7);
    assert_eq!(find::<[u32; 7]>(&page, &mut 0), None);
    cells[LENGTH].set(u32::MAX);
    assert_eq!(find::<[u32; 7]>(&page, &mut 0), None);
    for short in [0, 1] {
        assert_eq!(leave(&mut &cells[..short], &0_u8), Err(Long));
        assert_eq!(find::<u8>(&&cells[..short], &mut 0), None);
    }
}

/// A page that another part writes on while it is read: after its `after`th word is read, it is as
/// if a new thing were begun there, or a whole one were there.
struct Busy<'a> {
    cells: &'a [Cell<u32>],
    after: Cell<usize>,
    with: u32,
}

impl Words for Busy<'_> {
    fn size(&self) -> usize {
        self.cells.len()
    }
    fn read(&self, index: usize) -> u32 {
        let word = self.cells[index].get();
        match self.after.get() {
            0 => {}
            1 => {
                self.after.set(0);
                self.cells[COUNT].set(self.with);
                self.cells[FIRST..].iter().for_each(|cell| cell.set(1));
            }
            left => self.after.set(left - 1),
        }
        word
    }
    fn write(&mut self, _: usize, _: u32) {}
}

#[test]
fn a_thing_that_is_written_over_while_it_is_read_is_not_found_until_it_is_whole() {
    for with in [5, 6] {
        // Its count, its length, its four words, and its count again.
        for after in 1..=7 {
            let cells = [4, 4, 9, 9, 9, 9].map(Cell::new);
            let busy = Busy {
                cells: &cells,
                after: Cell::new(after),
                with,
            };
            let mut last = 2;
            let found = find::<[u32; 4]>(&busy, &mut last);
            let whole = (after == 7).then_some([9; 4]);
            assert_eq!((found, last), (whole, if after == 7 { 4 } else { 2 }));
            let next = (with == 6).then_some([1; 4]);
            assert_eq!(find::<[u32; 4]>(&busy, &mut last), next);
        }
    }
}

/// Three strips of up to four words, and a head of up to two.
const THREE: Strips<3> = Strips { head: 2, room: 4 };

/// Both ends of a page of strips: what the writer has, and what the reader has read.
struct Ends {
    cells: Vec<Cell<u32>>,
    head: u32,
    has: [[u32; 4]; 3],
    read: [[u32; 4]; 3],
    found: Found<3>,
}

impl Ends {
    fn new() -> Self {
        Self {
            cells: vec![Cell::new(0); THREE.size()],
            head: 0,
            has: [[0; 4]; 3],
            read: [[u32::MAX; 4]; 3],
            found: Found::NOTHING,
        }
    }

    fn leaves(&mut self, changed: &[usize]) {
        self.head += 1;
        let mut page = &self.cells[..];
        let changed = changed.iter().copied();
        THREE
            .leave(&mut page, &self.head, changed, |which| self.has[which])
            .unwrap();
    }

    fn finds(&mut self, page: &impl Words) -> Option<Option<u32>> {
        let strip = |which: usize, strip| self.read[which] = strip;
        THREE.find(page, &mut self.found, strip)
    }

    /// The reader finds the head there is, and has every strip as the writer has it.
    fn holds(&mut self) {
        let cells = self.cells.clone();
        assert_eq!(self.finds(&&cells[..]), Some(Some(self.head)));
        assert_eq!(self.read, self.has);
        assert_eq!(self.finds(&&cells[..]), None);
    }
}

/// A page that counts the words that are read of it and written to it.
struct Counted<'a>(&'a [Cell<u32>], Cell<usize>);

impl Words for Counted<'_> {
    fn size(&self) -> usize {
        self.0.len()
    }
    fn read(&self, index: usize) -> u32 {
        self.1.set(self.1.get() + 1);
        self.0[index].get()
    }
    fn write(&mut self, index: usize, value: u32) {
        self.1.set(self.1.get() + 1);
        self.0[index].set(value);
    }
}

#[test]
fn only_the_strips_that_changed_are_written_and_read() {
    let mut ends = Ends::new();
    ends.has = [[1; 4], [2; 4], [3; 4]];
    ends.leaves(&[0, 1, 2]);
    ends.holds();
    ends.has = [[4; 4], [5; 4], [6; 4]];
    // The writer says that one did, and the others are not looked at.
    let cells = ends.cells.clone();
    let mut page = Counted(&cells, Cell::new(0));
    THREE
        .leave(&mut page, &9_u32, [1, 3], |_| [5_u32; 4])
        .unwrap();
    // The page's count is read once and written twice, and the head and its length are written.
    // The strip's four words are, and its count is read and written.
    assert_eq!(page.1.take(), 5 + 6);
    assert_eq!(ends.finds(&page), Some(Some(9)));
    assert_eq!(ends.read, [[1; 4], [5; 4], [3; 4]]);
    // The page's count twice, the head and its length, a count for each strip, and four words.
    assert_eq!(page.1.take(), 4 + 3 + 4);
}

/// Whatever changes from one time to the next, however many times the reader misses, and wherever
/// the writer begins again while it reads, what it has once a whole thing was found is what the
/// writer has.
#[test]
fn a_reader_that_misses_some_or_is_cut_off_has_all_of_it_the_next_time() {
    let mut throw = 7_u32;
    let mut next = move |below: usize| {
        throw = throw.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        usize::try_from(throw >> 8).unwrap() % below
    };
    let (mut cut, mut missed) = (0, 0);
    let mut ends = Ends::new();
    // The first time every strip is new, as when a writer begins.
    ends.leaves(&[0, 1, 2]);
    for round in 0..100_000 {
        let changed: Vec<usize> = (0..3).filter(|_| next(3) == 0).collect();
        for which in &changed {
            ends.has[*which][next(4)] = u32::try_from(round).unwrap();
        }
        ends.leaves(&changed);
        match next(3) {
            0 => ends.holds(),
            1 => missed += 1,
            _ => {
                // All of its words are others after some of them were read, and so is its count.
                let cells = ends.cells.clone();
                let with = cells[COUNT].get() + 1 + u32::from(next(2) == 0);
                let busy = Busy {
                    cells: &cells,
                    after: Cell::new(1 + next(18)),
                    with,
                };
                let found = ends.finds(&busy);
                if busy.after.get() == 0 && found == Some(None) {
                    cut += 1;
                }
            }
        }
    }
    ends.leaves(&[]);
    ends.holds();
    assert!(cut > 10_000 && missed > 10_000, "{cut} {missed}");
}

#[test]
fn a_strip_that_doesn_t_fit_isn_t_found_until_it_does() {
    let mut ends = Ends::new();
    ends.leaves(&[0, 1, 2]);
    ends.holds();
    let cells = ends.cells.clone();
    let mut page = &cells[..];
    let long = |which: usize| [Some(7_u32), Some(7), (which == 0).then_some(7)];
    let find =
        |found: &mut Found<3>| THREE.find::<u32, [Option<u32>; 3]>(&&cells[..], found, |_, _| {});
    let mut found = Found::NOTHING;
    assert_eq!(THREE.leave(&mut page, &1_u32, [0, 1], long), Err(Long));
    assert_eq!(find(&mut found), None);
    // Nor did it run on into the next, whose words are those it was given.
    let next = THREE.at(1);
    assert_eq!(cells[next].get(), 1);
    // The next that is whole doesn't hide that it is not: that strip is no such thing.
    THREE.leave(&mut page, &1_u32, [], long).unwrap();
    assert_eq!(find(&mut found), Some(None));
    THREE
        .leave(&mut page, &2_u32, [0, 1, 2], |_| [None::<u32>; 3])
        .unwrap();
    assert_eq!(find(&mut found), Some(Some(2)));

    // A head that is too long, and a page that is too short.
    let none = |_: usize| 0_u32;
    assert_eq!(THREE.leave(&mut page, &[1_u32; 3], [], none), Err(Long));
    assert_eq!(find(&mut found), None);
    let mut short = &cells[1..];
    assert_eq!(THREE.leave(&mut short, &1_u32, [], none), Err(Long));
    assert!(
        THREE
            .find::<u32, u32>(&short, &mut found, |_, _| {})
            .is_none()
    );
}

/// A strip's count goes round to 1 and never to 0, which is a reader's for one it has not read.
#[test]
fn a_strip_s_count_is_never_nothing() {
    let mut ends = Ends::new();
    ends.leaves(&[0, 1, 2]);
    ends.cells[THREE.counts()].set(u32::MAX);
    ends.holds();
    ends.has[0] = [5; 4];
    ends.leaves(&[0]);
    assert_eq!(ends.cells[THREE.counts()].get(), 1);
    ends.holds();
}
