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

/// The same, read where `place` is.
fn read_over<T: Take>(words: &[u32], mut place: T) -> Option<T> {
    let length = u32::try_from(words.len()).unwrap();
    let page = [&[2, length], words].concat();
    let cells: Vec<_> = page.into_iter().map(Cell::new).collect();
    let page = &&cells[..];
    let mut last = 0;
    let whole = find_over(page, &mut last, &mut place).unwrap();
    assert_eq!(find_over(page, &mut last, &mut place), None);
    whole.then_some(place)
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

/// Each of the two is read where the other was as it is read by itself, and as little of it as is
/// not enough by itself is not.
fn goes_over<T: Put + Take + PartialEq + Debug>(one: &T, two: &T) {
    let words = written(one);
    let (one_s, two_s) = (|| read::<T>(&words).unwrap(), written(two));
    assert_eq!(read_over(&two_s, one_s()).as_ref(), Some(two));
    assert_eq!(read_over(&words, read::<T>(&two_s).unwrap()), Some(one_s()));
    for end in 0..two_s.len() {
        assert_eq!(read_over(&two_s[..end], one_s()), None);
    }
    assert_eq!(read_over(&[&two_s[..], &[0]].concat(), one_s()), None);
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

#[test]
fn a_thing_is_read_where_another_was() {
    goes_over(&[1_u32, 2], &[3, 4]);
    goes_over(&Some([1_u8; 3]), &None);
    goes_over(&Some([1_u8; 3]), &Some([2; 3]));
    goes_over(
        &(Ended::Stop, Some(Does::Move), 7_u64),
        &(Ended::None, Some(Does::Sense), 9),
    );
    goes_over(&THING, &Thing { low: 6, ..THING });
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
            // Read where another was, it is said to be whole when it is.
            let cells = [4, 4, 9, 9, 9, 9].map(Cell::new);
            let busy_too = Busy {
                cells: &cells,
                after: Cell::new(after),
                with,
            };
            let (mut place, mut last_too) = ([0; 4], 2);
            let found = find_over(&busy_too, &mut last_too, &mut place);
            assert_eq!((found, last_too), (Some(whole.is_some()), last));
            assert!(whole.is_none_or(|whole| place == whole));
            let next = (with == 6).then_some([1; 4]);
            assert_eq!(find::<[u32; 4]>(&busy, &mut last), next);
        }
    }
}
