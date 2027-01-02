//! A stand-in for the serial loader in the chip's boot ROM: what that loader does on the wire, as
//! the chip's datasheet has it (RP2350 datasheet, 5.8.2, table 486). The pretend boards of this
//! crate's tests are made of it, and so is the stand-in on a Pico 2 W (`pico/loader-stand-in`),
//! whose own loader can't be reached: it is on pins that go only to the board's flash
//! (docs/massage-table.md, "Nothing kept on the table").
//!
//! It is not the ROM's code, of which nothing was read, and it has met no ROM. Where the
//! datasheet was misread, this is wrong in the same way as the end that talks to it. It differs
//! from what the datasheet says in three things, each on purpose:
//!
//! - **It has less room.** On a Pico it lies in the chip's memory itself, above what it takes
//!   in ([`ROOM`]). What is written past its room is dropped and reads back as zero, so the
//!   other end finds out when it reads back.
//! - **It looks before it starts.** The ROM starts the chip again and looks for a program then.
//!   If it finds none on a board with a flash, it starts what is in the flash, which on a Pico 2 W
//!   is whatever was there. So the stand-in starts the chip again only if what it took in has a
//!   block of the kind the ROM looks for, begun and ended ([`BLOCK`]). Otherwise it does what the
//!   datasheet says the ROM ends up doing on a board with no flash: it is the loader again
//!   (5.8.3). That check is not the ROM's, which reads the block itself.
//! - **It has the ROM look through its room alone.** The ROM's loader has it look through all of
//!   the chip's main memory, and it looks through all of what it is given (5.1.5.1). The stand-in
//!   lies in that memory with a block of its own, so it gives the ROM only what is below itself.

use crate::{CLEAR, EXECUTE, FIRST, KNOCK, PIECE, READ, SPLASH, WRITE};

/// How much the stand-in on a Pico takes in, from the first byte of the chip's memory: up to
/// where it lies itself (`pico/loader-stand-in/build.rs`).
pub const ROOM: usize = 0x7_0000;

/// The words a block begins and ends with, which is how the ROM knows a program (5.9.5.2).
pub const BLOCK: (u32, u32) = (0xffff_ded3, 0xab12_3579);

/// What says to the boot ROM that the words beside it are for it (5.2.4).
const MAGIC: u32 = 0xb007_c0d3;

/// The words for the watchdog's registers 2 to 7, which the boot ROM reads at the next start: it
/// is to look for a program from the first byte of the chip's memory, through the stand-in's
/// room (5.2.4 and 5.2.4.1 for the words; 5.2.5 for where it looks). The ROM's own loader has it
/// look further, through all of the main memory (5.8.2, "a RAM boot search window spanning all
/// of main SRAM").
pub const START: [u32; 6] = [
    FIRST,
    ROOM as u32,
    MAGIC,
    MAGIC ^ MAGIC.wrapping_neg(),
    3,
    MAGIC,
];

/// What the loader says to one byte: at most the 32 bytes of a read and its echo.
pub struct Says {
    bytes: [u8; PIECE + 1],
    count: usize,
}

impl Says {
    const fn nothing() -> Self {
        Self {
            bytes: [0; PIECE + 1],
            count: 0,
        }
    }

    fn and(mut self, byte: u8) -> Self {
        self.bytes[self.count] = byte;
        self.count += 1;
        self
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.count]
    }
}

/// What the chip is to do once the loader has said its answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Then {
    /// Go on listening.
    Listen,
    /// Start again, into what was taken in ([`START`]).
    Start,
    /// Be the loader again, from its beginning ([`Rom::begin`]).
    Again,
}

/// The loader, between two bytes.
pub struct Rom {
    /// Whether the knock has come, and the last four bytes while it has not.
    open: bool,
    last: [u8; KNOCK.len()],
    /// Where the next write or read is, counted from the first byte of the memory.
    at: usize,
    /// How many bytes of a write have come, while one is under way.
    taken: Option<usize>,
    /// Where the highest write ended.
    top: usize,
}

impl Rom {
    /// The loader as it starts: the memory emptied, which the ROM does before its loader runs
    /// (5.8.2), and what it says to tell that it is ready.
    pub fn begin(memory: &mut [u8]) -> (Self, [u8; SPLASH.len()]) {
        memory.fill(0);
        let rom = Self {
            open: false,
            last: [0; KNOCK.len()],
            at: 0,
            taken: None,
            top: 0,
        };
        (rom, SPLASH)
    }

    /// Takes one byte, and gives what it says to it and what the chip is to do then.
    pub fn hear(&mut self, byte: u8, memory: &mut [u8]) -> (Says, Then) {
        let quiet = (Says::nothing(), Then::Listen);
        if !self.open {
            self.last.rotate_left(1);
            self.last[KNOCK.len() - 1] = byte;
            self.open = self.last == KNOCK;
            return quiet;
        }
        if let Some(taken) = self.taken {
            if let Some(place) = memory.get_mut(self.at + taken) {
                *place = byte;
            }
            if taken + 1 < PIECE {
                self.taken = Some(taken + 1);
                return quiet;
            }
            self.taken = None;
            self.at += PIECE;
            self.top = self.top.max(self.at).min(memory.len());
            return (Says::nothing().and(WRITE), Then::Listen);
        }
        match byte {
            WRITE => {
                self.taken = Some(0);
                quiet
            }
            READ => {
                let read = (self.at..self.at + PIECE).map(|at| memory.get(at).copied());
                let says = read.fold(Says::nothing(), |says, byte| says.and(byte.unwrap_or(0)));
                self.at += PIECE;
                (says.and(READ), Then::Listen)
            }
            CLEAR => {
                self.at = 0;
                (Says::nothing().and(CLEAR), Then::Listen)
            }
            EXECUTE => {
                let then = match has_a_block(&memory[..self.top]) {
                    true => Then::Start,
                    false => Then::Again,
                };
                (Says::nothing().and(EXECUTE), then)
            }
            other => (Says::nothing().and(other), Then::Listen),
        }
    }
}

/// Whether one of these words, each four bytes on from the first, begins a block, and one after
/// it ends one.
fn has_a_block(written: &[u8]) -> bool {
    let words = written.as_chunks::<4>().0.iter().copied();
    let mut words = words.map(u32::from_le_bytes);
    words.any(|word| word == BLOCK.0) && words.any(|word| word == BLOCK.1)
}
