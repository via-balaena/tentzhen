//! Where a frame starts and ends on a serial line, which carries bytes and nothing else: COBS
//! (Cheshire and Baker, "Consistent Overhead Byte Stuffing", 1999). A frame is written with no
//! 0 in it, so a 0 can mark both its ends.
//!
//! On the line a frame is a 0, a byte that says how far on the next 0 of the frame was, the
//! frame's bytes with each of its own 0s written as how far on the one after it is, and a 0. For a
//! last one, it is how far on the end is. So a frame of up to [`FRAME`] bytes takes three more.
//! The 0 before it is ours, and COBS needs only the one after: with it, whatever came in before a
//! frame, such as the end of another when the plug goes in, is let go and the frame is not.
//!
//! Nothing here says a frame is whole. A byte that is changed, lost or added is caught by the
//! frame's check value, when it is read ([`Message::read`](crate::Message::read)).

use crate::FRAME;

/// The most bytes a frame takes on the line.
pub const LINE: usize = FRAME + 3;

/// Writes `frame` as it goes on the line, and gives how many bytes that is. `None` when it is
/// empty or longer than [`FRAME`]; no message's is.
pub fn put(frame: &[u8], out: &mut [u8; LINE]) -> Option<usize> {
    if frame.is_empty() || frame.len() > FRAME {
        return None;
    }
    out[0] = 0;
    // Where the byte that says how far the next 0 is goes, and how far it is so far.
    let (mut says, mut far) = (1, 1);
    for (&byte, at) in frame.iter().zip(2..) {
        if byte == 0 {
            out[says] = far;
            (says, far) = (at, 1);
        } else {
            out[at] = byte;
            far += 1;
        }
    }
    out[says] = far;
    let end = frame.len() + 2;
    out[end] = 0;
    Some(end + 1)
}

/// What takes bytes off the line and finds the frames in them.
#[derive(Clone, Debug)]
pub struct Ear {
    /// What has come since the last 0: a frame as it is on the line, but for its two 0s.
    heard: [u8; FRAME + 1],
    len: usize,
    /// More has come than any frame is.
    over: bool,
    /// What is in `heard` was given as a frame, so the next byte is another's.
    given: bool,
}

impl Default for Ear {
    fn default() -> Self {
        Self::new()
    }
}

impl Ear {
    pub const fn new() -> Self {
        Self {
            heard: [0; FRAME + 1],
            len: 0,
            over: false,
            given: false,
        }
    }

    /// Lets go of whatever has come in.
    pub fn clear(&mut self) {
        (self.len, self.over, self.given) = (0, false, false);
    }

    /// Takes the next byte off the line, and gives the frame it ends, if it ends one. What is
    /// between two 0s and is no frame as the line carries one is let go.
    pub fn take(&mut self, byte: u8) -> Option<&[u8]> {
        if self.given {
            self.clear();
        }
        if byte != 0 {
            match self.heard.get_mut(self.len) {
                Some(place) => {
                    *place = byte;
                    self.len += 1;
                }
                None => self.over = true,
            }
            return None;
        }
        self.given = true;
        if self.over {
            return None;
        }
        unstuffed(self.heard.get_mut(..self.len)?)
    }
}

/// The frame in `stuffed`, which has no 0: each byte that says how far the next is becomes the 0
/// it stood for, but the first, which stood for none. `None` when they don't end where it does.
fn unstuffed(stuffed: &mut [u8]) -> Option<&[u8]> {
    let mut at = 0;
    while at < stuffed.len() {
        let far = core::mem::replace(&mut stuffed[at], 0);
        // A 0 can't come in, and would never end this.
        at += usize::from(far.max(1));
    }
    // The last says how far the end is.
    if at != stuffed.len() || stuffed.len() < 2 {
        return None;
    }
    stuffed.get(1..)
}

/// Checked with Kani: any bytes, to a bound.
#[cfg(kani)]
mod checks {
    use super::*;

    /// The longest frame in the check of going on the line and coming off it.
    const SHORT: usize = 6;

    /// Any frame of one to six bytes goes on the line with a 0 at each end and none between, and
    /// comes off as it went on.
    #[kani::proof]
    #[kani::unwind(11)]
    fn a_short_frame_comes_off_the_line_as_it_went_on() {
        let bytes: [u8; SHORT] = kani::any();
        let len = kani::any_where(|&len| 1 <= len && len <= SHORT);
        let mut line = [0; LINE];
        let end = put(&bytes[..len], &mut line).unwrap();
        assert!(end == len + 3);
        let mut ear = Ear::new();
        for at in 0..SHORT + 3 {
            if at < end {
                assert!((line[at] == 0) == (at == 0 || at == end - 1));
                match ear.take(line[at]) {
                    Some(frame) => {
                        assert!(at == end - 1 && frame == &bytes[..len]);
                        kani::cover!(len == SHORT);
                    }
                    None => assert!(at < end - 1),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use crate::tests::Dice;
    use std::vec;
    use std::vec::Vec;

    /// A frame goes on the line with a 0 at each end and none between, for three bytes more, and
    /// comes off as it went on.
    fn goes_and_comes(frame: &[u8]) {
        let mut line = [0xaa; LINE];
        let len = put(frame, &mut line).unwrap();
        assert_eq!(len, frame.len() + 3);
        assert_eq!((line[0], line[len - 1]), (0, 0));
        assert!(line[1..len - 1].iter().all(|&b| b != 0), "{frame:02x?}");
        let mut ear = Ear::new();
        for &byte in &line[..len - 1] {
            assert_eq!(ear.take(byte), None, "{frame:02x?}");
        }
        assert_eq!(ear.take(0), Some(frame));
        assert_eq!(ear.take(0), None, "and once");
    }

    #[test]
    fn a_frame_of_any_bytes_comes_off_the_line_as_it_went_on() {
        // Every string of one to six bytes that are each 0, 1, 2 or 255.
        for len in 1..=6 {
            for which in 0..4_usize.pow(len) {
                let byte = |at| [0, 1, 2, 255][which / 4_usize.pow(at) % 4];
                goes_and_comes(&(0..len).map(byte).collect::<Vec<u8>>());
            }
        }
        // Every length: no 0, nothing but 0s, one 0 at each place, and bytes thrown.
        let mut dice = Dice(2);
        for len in 1..=FRAME {
            goes_and_comes(&vec![0xff; len]);
            goes_and_comes(&vec![0; len]);
            for at in 0..len {
                let mut frame = vec![0xff; len];
                frame[at] = 0;
                goes_and_comes(&frame);
            }
            let frame: Vec<u8> = (0..len).map(|_| (dice.below(9) * 31) as u8).collect();
            goes_and_comes(&frame);
        }
    }

    #[test]
    fn only_a_frame_the_line_can_carry_is_put_on_it() {
        let mut line = [0xaa; LINE];
        assert_eq!(put(&[], &mut line), None);
        assert_eq!(put(&[1; FRAME], &mut line), Some(LINE));
        assert_eq!(put(&[1; FRAME + 1], &mut line), None);
    }

    /// Four frames as they go on the line, worked out by hand.
    #[test]
    fn the_bytes_on_the_line_are_cobs_with_a_0_before() {
        for (frame, line) in [
            (
                &[0x11, 0x22, 0, 0x33][..],
                &[0, 3, 0x11, 0x22, 2, 0x33, 0][..],
            ),
            (&[0], &[0, 1, 1, 0]),
            (&[0, 0], &[0, 1, 1, 1, 0]),
            (&[5], &[0, 2, 5, 0]),
        ] {
            let mut out = [0xaa; LINE];
            let len = put(frame, &mut out).unwrap();
            assert_eq!(&out[..len], line);
        }
    }

    #[test]
    fn what_no_frame_is_on_the_line_is_let_go() {
        let hears = |line: &[u8]| -> Vec<Vec<u8>> {
            let mut ear = Ear::new();
            let heard = line.iter().filter_map(|&b| Some(ear.take(b)?.to_vec()));
            heard.collect()
        };
        let nothing: Vec<Vec<u8>> = Vec::new();
        for line in [
            &[0, 0, 0, 0][..],     // nothing between the 0s
            &[0, 1, 0],            // a frame of no bytes
            &[0, 3, 5, 0],         // the next 0 is said to be past the end
            &[0, 1, 9, 1, 1, 0],   // the second's is
            &[0, 255, 1, 2, 3, 0], // the longest is
        ] {
            assert_eq!(hears(line), nothing, "{line:?}");
        }
        // More than any frame, and then a frame.
        for extra in [0, 1, 300] {
            let mut line = vec![1; FRAME + 2 + extra];
            line.extend([0, 2, 5, 0]);
            assert_eq!(hears(&line), [[5]], "{extra}");
        }
        // The longest there is, and one more.
        let mut whole = vec![0xff; FRAME + 1];
        whole.push(0);
        assert_eq!(hears(&whole), [[0xff; FRAME]]);
        whole.insert(0, 0xff);
        assert_eq!(hears(&whole), nothing);
        // Let go of by hand, halfway through.
        let mut ear = Ear::new();
        assert_eq!([0, 3, 5].map(|b| ear.take(b).is_some()), [false; 3]);
        ear.clear();
        assert_eq!([6, 0].map(|b| ear.take(b).is_some()), [false; 2]);
        assert_eq!([2, 6].map(|b| ear.take(b).is_some()), [false; 2]);
        assert_eq!(ear.take(0), Some(&[6][..]));
    }
}
