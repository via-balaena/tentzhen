//! A trial of what a Raspberry Pi Pico 2 W's memory still holds once the chip has started again
//! with its power kept (docs/massage-table.md, "Nothing kept on the table"). The program that runs
//! it on the chip is `pico/memory-trial`, and what is here needs no chip, so that its tests run on
//! a computer.
//!
//! A Pico that was unplugged and plugged in again with its button held had nothing in its memory
//! (`lab/records/2027-01-01-pico2w-clean-start.toml`). That can't say which of two things emptied
//! it: the loss of power, or the boot ROM, which by the chip's datasheet erases the memory on its
//! way to its loader (RP2350 datasheet, build date 19/11/2026, 5.2.2, "Prepare for BOOTSEL", read
//! 2027-01-01). This is to tell them apart, with the power kept throughout:
//!
//! 1. Loaded, the program fills the memory past its first 68 kB, which are set aside for it, with
//!    a pattern ([`fill`]), and has the watchdog start the chip again, into the same program where
//!    it lies ([`Then::Again`]).
//! 2. Started so, it counts the words that still hold the pattern ([`kept`]), and has the watchdog
//!    start the chip again, into the boot ROM's loader, with the count as a word the loader tells
//!    a computer ([`Then::Loader`]).
//! 3. The computer reads that word and all of the memory from the loader.
//!
//! The count is what one such start by the watchdog leaves by itself, with the power kept. It is
//! not the chip's deepest reset: the program has the watchdog start again what the datasheet calls
//! the system, and not the chip (12.9.4). What the computer then reads is what the way to the
//! loader leaves.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

/// What is filled, from the address of its first byte to that of its last and one: all of the
/// chip's main memory but the 64 kB the program is loaded into and the 4 kB after them, which
/// are for what it keeps while it runs, its stack among that. The linker is given those 4 kB and
/// no more to place things in (`pico/memory-trial/build.rs`). How deep the stack goes while the
/// program runs is not checked.
pub const FILLED: (u32, u32) = (0x2001_1000, 0x2008_2000);

/// How many words that is.
pub const WORDS: u32 = (FILLED.1 - FILLED.0) / 4;

/// What the word at the address `at` is filled with. No byte of it is zero, so a byte that reads
/// as zero was emptied. And it goes by the address: no two words of [`FILLED`] get the same.
pub const fn pattern(at: u32) -> u32 {
    at.wrapping_mul(0x9e37_79b1) | 0x0101_0101
}

/// Fills `words`, the first of which is at the address `from`.
pub fn fill(words: &mut [u32], from: u32) {
    for (word, at) in words.iter_mut().zip((from..).step_by(4)) {
        *word = pattern(at);
    }
}

/// How many of `words`, the first of which is at the address `from`, are as [`fill`] left them.
pub fn kept(words: &[u32], from: u32) -> u32 {
    let as_filled = |(word, at): &(&u32, u32)| **word == pattern(*at);
    words
        .iter()
        .zip((from..).step_by(4))
        .filter(as_filled)
        .count() as u32
}

/// What says to the boot ROM that the words beside it are for it (RP2350 datasheet, 5.2.4).
const MAGIC: u32 = 0xb007_c0d3;
/// Where the program lies, and how much of the memory after that the boot ROM is to look through
/// for it: what the linker's script calls its flash.
const PROGRAM: (u32, u32) = (0x2000_0000, 0x1_0000);
/// What a start of this program finds in the watchdog's first register if the start before it
/// filled the memory. It is taken away only by the start that counts. If that start never comes
/// the word stays until the power is cut or the chip's RUN pin resets it (12.9.5), and a load
/// before that would count without filling and tell of none kept: so a load is to follow a power
/// cut.
pub const HAS_FILLED: u32 = 0xf111_ed00;
/// What the count is told with, so that it is no word a start of another kind leaves there. The
/// count has the 24 bits below it.
const MARK: u32 = 0xa500_0000;
const _: () = assert!(WORDS < 1 << 24 && FILLED.0.is_multiple_of(4));

/// What the chip is to do once the watchdog starts it again.
pub enum Then {
    /// Start this program again where it lies in memory, and have it know that it has filled.
    Again,
    /// Start the boot ROM's loader, and have it tell how many words were still as filled.
    Loader { kept: u32 },
}

impl Then {
    /// The words for the watchdog's registers 2 to 7, which the boot ROM reads at the next start,
    /// and after them the word for register 0, which is this program's own. The boot ROM's are
    /// two parameters, its magic number, that with the entry folded in, the kind of start, and
    /// the entry, which for a kind of the boot ROM's own is the magic number again (5.2.4 and
    /// 5.2.4.1). A start into memory takes where to look for the program. The loader takes a
    /// set of switches, none of them on here, and the number of a pin it uses only if a switch
    /// says so (5.4.8.24, "enabled by flag in p0": the datasheet's word for it, and no pin was
    /// watched): the count goes there, and the loader tells a computer both as the last start's
    /// parameters (5.4.8.17).
    pub const fn words(self) -> [u32; 7] {
        let (first, second, kind, ours) = match self {
            Then::Again => (PROGRAM.0, PROGRAM.1, 3, HAS_FILLED),
            Then::Loader { kept } => (0, MARK | kept, 2, 0),
        };
        let folded = MAGIC ^ MAGIC.wrapping_neg();
        [first, second, MAGIC, folded, kind, MAGIC, ours]
    }
}

#[cfg(test)]
mod tests;
