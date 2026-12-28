//! A frame in a page that two partitions share: one partition writes it, and the other, which
//! maps the page to read only, takes it. A client and a server have two such pages between
//! them, one each way (`docs/riscv-computer.md`, step 4).
//!
//! The page is words. The first is a count, the second the frame's length in bytes, and the
//! frame's bytes follow, four to a word, least byte first. The writer makes the count odd,
//! writes the length and the bytes, and makes the count even, as the pump guard's pump side
//! writes its status (`firmware/pump-guard`, `publish`). So an odd count says a write is under
//! way, or stopped part way, and a count that is not what it was when a reader began says a
//! write began while it read. The kernels here run one partition at a time, and may stop one
//! between any two of its words.
//!
//! What it holds: a reader that takes a frame takes one the writer finished, whole, wherever
//! the writer is stopped. That is of a writer that writes as [`send`] does. A writer that
//! doesn't can put any words in its page, so what is taken is to be read as any bytes are:
//! [`take`] copies it out of the page once, and the copy is what is read.

use core::cell::Cell;
use core::sync::atomic::{AtomicU32, Ordering};

/// The page's memory, as words: the partition gives the page itself, read and written in the
/// order asked, and the tests a copy of it.
pub trait Words {
    /// How many words the page has.
    fn size(&self) -> usize;
    fn read(&self, index: usize) -> u32;
    fn write(&mut self, index: usize, value: u32);
}

/// A page that is cells, for a test with both of a page's ends in one thread: the copies of the
/// slice are the page's two mappings.
impl Words for &[Cell<u32>] {
    fn size(&self) -> usize {
        self.len()
    }
    fn read(&self, index: usize) -> u32 {
        self.get(index).map_or(0, Cell::get)
    }
    fn write(&mut self, index: usize, value: u32) {
        if let Some(word) = self.get(index) {
            word.set(value);
        }
    }
}

/// A page that is atomic words, for a test with each of a page's ends in a thread of its own.
impl Words for &[AtomicU32] {
    fn size(&self) -> usize {
        self.len()
    }
    fn read(&self, index: usize) -> u32 {
        self.get(index)
            .map_or(0, |word| word.load(Ordering::SeqCst))
    }
    fn write(&mut self, index: usize, value: u32) {
        if let Some(word) = self.get(index) {
            word.store(value, Ordering::SeqCst);
        }
    }
}

const COUNT: usize = 0;
const LENGTH: usize = 1;
const FRAME: usize = 2;

/// The longest frame a page of `words` words carries.
pub const fn room(words: usize) -> usize {
    words.saturating_sub(FRAME).saturating_mul(4)
}

/// The frame is longer than the page carries, or the page has no room for a count and a length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Long;

/// Writes `frame` to the page: the count made odd, the length, the bytes, then the count made
/// even. Gives the new count, which is never what it was before, until it has gone all the way
/// round.
pub fn send(page: &mut impl Words, frame: &[u8]) -> Result<u32, Long> {
    let length = match u32::try_from(frame.len()) {
        Ok(length) if page.size() >= FRAME && frame.len() <= room(page.size()) => length,
        _ => return Err(Long),
    };
    let odd = page.read(COUNT) | 1;
    page.write(COUNT, odd);
    page.write(LENGTH, length);
    for (at, four) in (FRAME..).zip(frame.chunks(4)) {
        let mut word = [0; 4];
        if let Some(start) = word.get_mut(..four.len()) {
            start.copy_from_slice(four);
        }
        page.write(at, u32::from_le_bytes(word));
    }
    let even = odd.wrapping_add(1);
    page.write(COUNT, even);
    Ok(even)
}

/// Why the page gave no frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nothing {
    /// A write is under way, or one stopped part way.
    HalfWritten,
    /// The count is the one given: nothing was sent since.
    Old,
    /// A write began while this read.
    Changed,
    /// The length is more than the page carries, or more than there is room to take; or the
    /// page has no room for a count and a length.
    Long,
}

/// The page's count, if it is even and not `last`: a frame has been sent since, whole, and may
/// be one that [`take`] has no room for.
pub fn sent(page: &impl Words, last: u32) -> Option<u32> {
    let count = page.read(COUNT);
    (count & 1 == 0 && count != last).then_some(count)
}

/// Takes the frame in the page, if its count is even and not `last`: reads the count, the
/// length, the bytes into `out`, and the count again. Gives the count, to give as `last` the
/// next time, and the frame, which is the start of `out`.
pub fn take<'a>(
    page: &impl Words,
    last: u32,
    out: &'a mut [u8],
) -> Result<(u32, &'a [u8]), Nothing> {
    if page.size() < FRAME {
        return Err(Nothing::Long);
    }
    let count = page.read(COUNT);
    if count & 1 == 1 {
        return Err(Nothing::HalfWritten);
    }
    if count == last {
        return Err(Nothing::Old);
    }
    let length = usize::try_from(page.read(LENGTH)).map_err(|_| Nothing::Long)?;
    if length > room(page.size()) {
        return Err(Nothing::Long);
    }
    let frame = out.get_mut(..length).ok_or(Nothing::Long)?;
    for (at, four) in (FRAME..).zip(frame.chunks_mut(4)) {
        let word = page.read(at).to_le_bytes();
        if let Some(start) = word.get(..four.len()) {
            four.copy_from_slice(start);
        }
    }
    if page.read(COUNT) != count {
        return Err(Nothing::Changed);
    }
    Ok((count, frame))
}

/// A copy of a page of `N` words that takes only its first `left` writes: a writer stopped part
/// way. The tests and Kani's harnesses share it.
#[cfg(any(test, kani))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cut<const N: usize> {
    words: [u32; N],
    left: usize,
}

#[cfg(any(test, kani))]
impl<const N: usize> Words for Cut<N> {
    fn size(&self) -> usize {
        N
    }
    fn read(&self, index: usize) -> u32 {
        self.words[index]
    }
    fn write(&mut self, index: usize, value: u32) {
        if self.left > 0 {
            self.left -= 1;
            self.words[index] = value;
        }
    }
}

/// How many words [`send`] writes for a frame of `length` bytes.
#[cfg(any(test, kani))]
const fn writes(length: usize) -> usize {
    3 + length.div_ceil(4)
}

/// The page after the first `stopped` writes of `first` sent and then `second`, from `start`.
#[cfg(any(test, kani))]
fn stopped_after<const N: usize>(
    start: [u32; N],
    first: &[u8],
    second: &[u8],
    stopped: usize,
) -> [u32; N] {
    let mut cut = Cut {
        words: start,
        left: stopped,
    };
    let _ = send(&mut cut, first);
    let _ = send(&mut cut, second);
    cut.words
}

/// Kani's harnesses, over a page of four words, which carries a frame of eight bytes: each says
/// its bound, and shows nothing of a longer page.
#[cfg(kani)]
mod checks {
    use super::*;
    use core::cell::Cell;

    /// The words of the harnesses' page.
    const N: usize = 4;
    /// The most words two sends write to it.
    const MOST: usize = 2 * writes(room(N));

    /// The first bytes of `bytes`, any number of them.
    fn any_start(bytes: &[u8; 8]) -> &[u8] {
        let len: usize = kani::any();
        kani::assume(len <= 8);
        &bytes[..len]
    }

    /// What a reader takes, as values: the count, the bytes, and how many of them.
    type Taken = Result<(u32, [u8; 8], usize), Nothing>;

    fn taken(page: &impl Words, last: u32) -> Taken {
        let mut out = [0; 8];
        let (count, len) = match take(page, last, &mut out) {
            Ok((count, frame)) => (count, frame.len()),
            Err(nothing) => return Err(nothing),
        };
        Ok((count, out, len))
    }

    /// What a page with no write under way gives a reader whose last count is `last`.
    fn whole(page: [u32; N], last: u32) -> Taken {
        taken(
            &Cut {
                words: page,
                left: 0,
            },
            last,
        )
    }

    /// The page after each write of `first` sent and then `second`, from `start`: 0 is `start`,
    /// and [`MOST`] is both sent, however short they are.
    fn pages(start: [u32; N], first: &[u8], second: &[u8]) -> [[u32; N]; MOST + 1] {
        let mut out = [start; MOST + 1];
        let mut stopped = 0;
        while stopped <= MOST {
            out[stopped] = stopped_after(start, first, second, stopped);
            stopped += 1;
        }
        out
    }

    /// A reader for whom the writer moves on, by any number of its writes, before each word the
    /// reader takes.
    struct Racing {
        pages: [[u32; N]; MOST + 1],
        at: Cell<usize>,
    }

    impl Words for Racing {
        fn size(&self) -> usize {
            N
        }
        fn read(&self, index: usize) -> u32 {
            let now: usize = kani::any();
            kani::assume(self.at.get() <= now && now <= MOST);
            self.at.set(now);
            self.pages[now][index]
        }
        fn write(&mut self, _: usize, _: u32) {
            unreachable!()
        }
    }

    /// From a page holding anything, a frame of eight bytes is sent and then one of five, and
    /// a reader takes once while the writer goes on at any pace. What the reader gets is
    /// nothing, or what one of the three whole pages gives: the one it began with, the first
    /// frame's, or the second's. The longest loop is the making of the eleven pages. With the
    /// two frames of any length up to eight, Kani took 564 s and 13 GB over this (once, an
    /// arm64 Mac, 2026-12-27), so their lengths are these two.
    #[kani::proof]
    #[kani::unwind(13)]
    fn a_reader_takes_a_whole_frame_or_none() {
        let (first, second): ([u8; 8], [u8; 5]) = (kani::any(), kani::any());
        let (start, last): ([u32; N], u32) = (kani::any(), kani::any());
        let pages = pages(start, &first, &second);
        let racing = Racing {
            pages,
            at: Cell::new(0),
        };
        let got = taken(&racing, last);
        let after_first = whole(pages[writes(first.len())], last);
        let after_both = whole(pages[MOST], last);
        kani::cover!(got == Err(Nothing::Changed));
        kani::cover!(got == Err(Nothing::HalfWritten));
        kani::cover!(got.is_ok() && got == after_first);
        kani::cover!(got.is_ok() && got == after_both);
        kani::cover!(got.is_ok() && got == whole(start, last));
        if got.is_ok() {
            assert!(got == whole(start, last) || got == after_first || got == after_both);
        }
    }

    /// From a page holding anything, a frame of eight bytes or fewer that is sent is taken as
    /// it was sent, with a count the page did not have, by a reader whose last count is the
    /// page's before; and a writer stopped after its first write and before its last leaves a
    /// page that gives nothing but that a write is under way. The longest loop is the comparing
    /// of eight bytes.
    #[kani::proof]
    #[kani::unwind(10)]
    fn a_frame_sent_is_taken_as_it_was_sent_and_one_cut_short_is_not_taken() {
        let a: [u8; 8] = kani::any();
        let frame = any_start(&a);
        let start: [u32; N] = kani::any();
        let stopped: usize = kani::any();
        let done = writes(frame.len());
        kani::assume(stopped <= done);
        // The second send, of no bytes, writes nothing: the first uses up `stopped`.
        let page = Cut {
            words: stopped_after(start, frame, &[], stopped),
            left: 0,
        };
        let mut out = [0; 8];
        let got = take(&page, start[COUNT], &mut out);
        kani::cover!(stopped == done && frame.len() == 8);
        kani::cover!(stopped == 1);
        if stopped == done {
            assert!(matches!(got, Ok((count, taken)) if taken == frame && count != start[COUNT]));
        } else if stopped != 0 {
            assert!(got == Err(Nothing::HalfWritten));
        }
    }

    /// A frame longer than the page carries is not sent, and the page is as it was; and a page
    /// holding anything gives a reader with room for sixteen bytes, twice what the page
    /// carries, a frame of eight or fewer, or nothing, without a panic. The longest loop is
    /// the comparing of the page's sixteen bytes.
    #[kani::proof]
    #[kani::unwind(18)]
    fn a_long_frame_is_not_sent_and_any_page_is_taken_or_not() {
        let start: [u32; N] = kani::any();
        let mut page = Cut {
            words: start,
            left: usize::MAX,
        };
        assert!(send(&mut page, &[0; 9]) == Err(Long));
        assert!(page.words == start);
        let mut out = [0; 16];
        let got = take(&page, kani::any(), &mut out);
        kani::cover!(matches!(got, Ok((_, frame)) if frame.len() == 8));
        if let Ok((_, frame)) = got {
            assert!(frame.len() <= 8);
        }
        kani::cover!(got == Err(Nothing::Long));
        kani::cover!(got == Err(Nothing::Old));
        assert!(!matches!(got, Err(Nothing::Changed)));
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use std::vec::Vec;

    fn page<const N: usize>(words: [u32; N]) -> Cut<N> {
        Cut {
            words,
            left: usize::MAX,
        }
    }

    /// A frame that is sent is taken as it was sent, whatever its length up to the page's room,
    /// and each send gives a count the page did not have.
    #[test]
    fn a_frame_sent_is_taken_as_it_was_sent() {
        let bytes: Vec<u8> = (1..=24).collect();
        let mut shared = page([0; 8]);
        assert_eq!(room(shared.size()), 24);
        let mut last = 0;
        for length in 0..=24 {
            let sent = send(&mut shared, &bytes[..length]).unwrap();
            assert_eq!(sent, last + 2, "{length}");
            let mut out = [0xaa; 32];
            let (count, frame) = take(&shared, last, &mut out).unwrap();
            assert_eq!((count, frame), (sent, &bytes[..length]), "{length}");
            // Nothing is taken twice.
            assert_eq!(
                take(&shared, count, &mut out),
                Err(Nothing::Old),
                "{length}"
            );
            last = count;
        }
        // On pages of each size, whatever is in them and whatever their count is, up to the
        // last, where it goes round: a page filled, and one with a byte less.
        fn filled<const N: usize>() {
            assert_eq!(room(N), 4 * (N - 2));
            for start in [0, 7, 0x7fff_fffe, u32::MAX - 1, u32::MAX] {
                for less in [0, 1] {
                    let bytes: Vec<u8> = (0..room(N)).map(|at| (at % 251) as u8 + 1).collect();
                    let bytes = &bytes[..room(N).saturating_sub(less)];
                    let mut words = [0xdead_beef; N];
                    words[COUNT] = start;
                    let mut shared = page(words);
                    let sent = send(&mut shared, bytes).unwrap();
                    assert_eq!(sent, (start | 1).wrapping_add(1), "{N} {start}");
                    assert_ne!(sent, start);
                    let mut out = [0xaa; 4096];
                    let taken = take(&shared, start, &mut out);
                    assert_eq!(taken, Ok((sent, bytes)), "{N} {start} {less}");
                }
            }
        }
        filled::<2>();
        filled::<3>();
        filled::<5>();
        filled::<64>();
        filled::<1024>();
        // The words are the count, the length, and the bytes four to a word, least byte first.
        let mut shared = page([0; 4]);
        send(&mut shared, &[1, 2, 3, 4, 5]).unwrap();
        assert_eq!(shared.words, [2, 5, 0x0403_0201, 0x0000_0005]);
    }

    /// A frame longer than the page carries is not sent, and the page is as it was.
    #[test]
    fn a_frame_longer_than_the_page_carries_is_not_sent() {
        let mut shared = page([6, 3, 0x0033_2211, 7]);
        let before = shared;
        assert_eq!(send(&mut shared, &[0; 9]), Err(Long));
        assert_eq!(shared, before);
        assert_eq!(send(&mut shared, &[0; 8]), Ok(8));
        // A page of two words carries nothing but a frame of no bytes, and one of fewer has
        // no room for a count and a length: nothing is read or written past its end.
        assert_eq!((room(0), room(1), room(2), room(3)), (0, 0, 0, 4));
        assert_eq!(send(&mut page([0; 2]), &[1]), Err(Long));
        assert_eq!(send(&mut page([0; 2]), &[]), Ok(2));
        assert_eq!(take(&page([2, 0]), 0, &mut [0; 8]), Ok((2, &[][..])));
        assert_eq!(send(&mut page([0; 1]), &[]), Err(Long));
        assert_eq!(send(&mut page([0; 0]), &[]), Err(Long));
        assert_eq!(take(&page([2; 1]), 0, &mut [0; 8]), Err(Nothing::Long));
        assert_eq!(take(&page([2; 0]), 0, &mut [0; 8]), Err(Nothing::Long));
    }

    /// A writer stopped after any of its writes but the last leaves a page that gives nothing
    /// but that a write is under way; after the last, the frame.
    #[test]
    fn a_write_cut_at_each_point_is_not_taken() {
        let (old, new): (&[u8], &[u8]) = (&[9, 8, 7], &[1, 2, 3, 4, 5, 6]);
        let mut start = page([0; 6]);
        let last = send(&mut start, old).unwrap();
        let done = writes(new.len());
        assert_eq!(done, 5);
        for stopped in 0..=done {
            let cut = page(stopped_after(start.words, new, &[], stopped));
            let mut out = [0; 16];
            let got = take(&cut, 0, &mut out);
            if stopped == 0 {
                assert_eq!(got, Ok((last, old)));
            } else if stopped < done {
                assert_eq!(got, Err(Nothing::HalfWritten), "{stopped}");
            } else {
                assert_eq!(got, Ok((last + 2, new)));
            }
        }
    }

    /// How many words a take reads at the most from the page the test below has: the count, the
    /// length, two of bytes, and the count again.
    const READS: usize = 5;

    /// A reader for whom the writer has made `at[n]` of its writes before the reader's word
    /// `n`: the page then is `pages[at[n]]`.
    struct Racing<'a> {
        pages: &'a [[u32; 6]],
        at: [usize; READS],
        reads: Cell<usize>,
    }

    impl Words for Racing<'_> {
        fn size(&self) -> usize {
            6
        }
        fn read(&self, index: usize) -> u32 {
            let read = self.reads.get();
            self.reads.set(read + 1);
            self.pages[self.at[read]][index]
        }
        fn write(&mut self, _: usize, _: u32) {
            unreachable!()
        }
    }

    /// While a reader takes, the writer goes on at every pace: before each word the reader
    /// reads, the writer has made any number more of its writes, through two frames, in each
    /// of the 2002 ways there are. The reader gets nothing, or a frame the writer finished:
    /// the one before, the first, or the second.
    #[test]
    fn a_reader_takes_a_whole_frame_or_none_at_every_pace() {
        let (old, first, second): (&[u8], &[u8], &[u8]) =
            (&[9, 8, 7], &[1, 2, 3, 4, 5, 6], &[0xa, 0xb]);
        let mut start = page([0; 6]);
        let last = send(&mut start, old).unwrap();
        let most = writes(first.len()) + writes(second.len());
        let pages: Vec<[u32; 6]> = (0..=most)
            .map(|stopped| stopped_after(start.words, first, second, stopped))
            .collect();
        let (mut whole, mut changed, mut half, mut paces) = ([0; 3], 0, 0, 0);
        let mut at = [0; READS];
        loop {
            let racing = Racing {
                pages: &pages,
                at,
                reads: Cell::new(0),
            };
            let mut out = [0; 16];
            match take(&racing, 0, &mut out) {
                Ok((count, frame)) if count == last && frame == old => whole[0] += 1,
                Ok((count, frame)) if count == last + 2 && frame == first => whole[1] += 1,
                Ok((count, frame)) if count == last + 4 && frame == second => whole[2] += 1,
                Ok(other) => panic!("{at:?}: {other:?}"),
                Err(Nothing::HalfWritten) => half += 1,
                Err(Nothing::Changed) => changed += 1,
                Err(other) => panic!("{at:?}: {other:?}"),
            }
            paces += 1;
            // The next pace: the last word the writer can be further on at, it is, and at
            // the words after that one it is where it is there.
            let Some(moved) = (0..READS).rev().find(|&word| at[word] < most) else {
                break;
            };
            at[moved] += 1;
            for word in moved..READS {
                at[word] = at[moved];
            }
        }
        // Every way of being at one of ten places at each of five words, never further back.
        assert_eq!((most, paces), (9, 2002));
        // Each of the three was taken at some pace, and at some pace nothing was: a write
        // was under way when the reader began, or one began while it read.
        assert!(whole.iter().all(|&n| n > 0), "{whole:?}");
        assert!(half > 0 && changed > 0, "{half} {changed}");
    }

    /// A page whose words no [`send`] wrote gives a frame of any bytes, or nothing: a length
    /// past the page's room, or past the reader's, is refused, and so is an odd count.
    #[test]
    fn a_page_that_is_no_send_s_is_taken_or_refused() {
        let mut out = [0; 8];
        assert_eq!(take(&page([2, 9, 0, 0]), 0, &mut out), Err(Nothing::Long));
        assert_eq!(
            take(&page([2, u32::MAX, 0, 0]), 0, &mut out),
            Err(Nothing::Long)
        );
        assert_eq!(
            take(&page([2, 8, 0x0403_0201, 0x0807_0605]), 0, &mut out[..7]),
            Err(Nothing::Long)
        );
        assert_eq!(
            take(&page([2, 8, 0x0403_0201, 0x0807_0605]), 0, &mut out),
            Ok((2, &[1, 2, 3, 4, 5, 6, 7, 8][..]))
        );
        assert_eq!(
            take(&page([3, 8, 0, 0]), 0, &mut out),
            Err(Nothing::HalfWritten)
        );
        // An odd count is a write under way, whatever count the reader had last.
        assert_eq!(
            take(&page([3, 8, 0, 0]), 3, &mut out),
            Err(Nothing::HalfWritten)
        );
        // A length past the page's room is refused though the reader has room for it, and
        // the page's whole room is taken.
        let mut wide = [0; 16];
        assert_eq!(take(&page([2, 9, 0, 0]), 0, &mut wide), Err(Nothing::Long));
        assert_eq!(
            take(&page([2, 8, 0x0403_0201, 0x0807_0605]), 0, &mut wide),
            Ok((2, &[1, 2, 3, 4, 5, 6, 7, 8][..]))
        );
        assert_eq!(take(&page([0; 4]), 0, &mut out), Err(Nothing::Old));
        assert_eq!(take(&page([4, 0, 0, 0]), 4, &mut out), Err(Nothing::Old));
        assert_eq!(take(&page([4, 0, 0, 0]), 2, &mut out), Ok((4, &[][..])));
        // The bytes past the length, in the frame's last word, are not taken.
        assert_eq!(
            take(&page([2, 1, 0xffff_ff07, 0]), 0, &mut out),
            Ok((2, &[7][..]))
        );
    }
}
