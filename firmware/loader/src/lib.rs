//! How the brain puts a program into a controller that keeps none (docs/massage-table.md,
//! "Nothing kept on the table"). The chip's boot ROM has a loader for this, which takes a program
//! over a serial line into the chip's memory and starts it (RP2350 datasheet, build date
//! 19/11/2026, 5.8, read 2027-01-02). What is here is the other end of that line: what the brain
//! sends, what it is to hear back, and when it gives up. It needs no chip, so that its tests run
//! on a computer, and it waits for nothing: a turn takes what has come and sends what it can.
//!
//! The order is the datasheet's (5.8.3), with nothing of it left out that checks:
//!
//! 1. The loader says it is ready ([`SPLASH`]).
//! 2. The brain knocks ([`KNOCK`]) and asks for nothing, to hear that the loader is awake.
//! 3. It writes the program, 32 bytes at a time, each answered before the next.
//! 4. It has the loader go back to the first byte and reads all of it again. The loader has no
//!    other check of what arrived.
//! 5. Only then it has the program started, and listens a while longer: a loader that finds no
//!    program in what it was given says that it is ready again.
//!
//! **Anything else ends it.** A byte that was not asked for, an answer that is another byte than
//! the command, an answer that is late, a byte read back that differs: each ends the load
//! ([`Why`]), and nothing is tried again but the knock. The datasheet has a way to find the
//! loader's place again after noise (5.8.4). It is not used: the one who asked is to hold the
//! controller in reset and begin anew.
//!
//! **One controller at a time.** The loader has no names. This end can't tell one loader from two
//! that were let go in the same moment, since both say the same (`tests.rs`,
//! `two_that_wake_together_are_not_told_from_one`). That only one is out of reset is for the one
//! who calls this to see to.
//!
//! [`rom`] is a stand-in for the loader, for the tests here and for a Pico 2 W
//! (`pico/loader-stand-in`). Nothing of this has met the ROM's own loader.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

pub mod rom;

/// The loader's speed, in baud: "fixed at 1 Mbaud" (5.8).
pub const BAUD: u32 = 1_000_000;
/// What the loader says once it is ready (5.8.2).
pub const SPLASH: [u8; 6] = *b"RP2350";
/// What it waits for before it takes a command (5.8.2).
pub const KNOCK: [u8; 4] = [0x56, 0xff, 0x8b, 0xe4];
/// Its commands, each of which it answers with the same byte once it has done it (5.8.2, table
/// 486): do nothing, write the 32 bytes that follow, read 32 bytes, go back to the first byte,
/// and start what was written.
pub const NOTHING: u8 = b'n';
pub const WRITE: u8 = b'w';
pub const READ: u8 = b'r';
pub const CLEAR: u8 = b'c';
pub const EXECUTE: u8 = b'x';
/// How many bytes one write or one read carries.
pub const PIECE: usize = 32;
/// The address the loader puts the first byte at, and how many bytes it takes at most: all of
/// the chip's main memory (5.8.5).
pub const FIRST: u32 = 0x2000_0000;
pub const MOST: usize = 532_480;

/// How long the loader has to say that it is ready, to answer a command, and to stay quiet once
/// the program is started, in microseconds. They are chosen, and none is measured: the datasheet
/// gives "several milliseconds" before the loader is ready, and no time for the rest.
pub const READY_WITHIN: u32 = 500_000;
pub const ANSWER_WITHIN: u32 = 20_000;
pub const QUIET_FOR: u32 = 250_000;
/// How many times the knock is sent before the loader is given up (5.8.3, step 6).
pub const KNOCKS: u32 = 3;

/// The serial line to one controller.
pub trait Wire {
    /// The next byte that came, if one has.
    fn take(&mut self) -> Option<u8>;
    /// Sends what it can of `bytes` without waiting, and says how many that was.
    fn give(&mut self, bytes: &[u8]) -> usize;
}

/// Why a load ended with no program started.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// The program is empty, or longer than the chip's memory.
    Size,
    /// No loader said that it was ready.
    NotReady,
    /// The loader never answered the knock.
    NoAnswer,
    /// This byte came when nothing had been asked.
    Unasked(u8),
    /// The loader answered `sent` with `came`.
    Echo { sent: u8, came: u8 },
    /// This command was not answered in time.
    Late(u8),
    /// The byte at this place in the program read back as another.
    Differs { at: usize },
    /// This byte came after the program was to start: the loader again, which found no program
    /// in what it was given, or anything else.
    NotQuiet(u8),
}

/// How a load ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ended {
    /// Every byte read back as it was written, the loader took the command to start it, and
    /// nothing was heard after.
    Loaded,
    Failed(Why),
}

#[derive(Clone, Copy)]
enum Step {
    Ready,
    Awake,
    Write(usize),
    Clear,
    /// Which piece, and how many of its bytes have come.
    Read(usize, usize),
    Execute,
    Quiet,
}

/// One load of one program into one controller.
pub struct Loading<'a> {
    program: &'a [u8],
    step: Step,
    /// What is being sent, how much of it there is, and how much of that is gone.
    out: [u8; 1 + PIECE],
    count: usize,
    gone: usize,
    /// When the wait at hand began.
    since: u32,
    knocks: u32,
    /// The last bytes heard while the loader is not yet ready.
    heard: [u8; SPLASH.len()],
    ended: Option<Ended>,
}

impl<'a> Loading<'a> {
    /// Begins at `now`, in microseconds, which is to be when the controller's reset is let go,
    /// with nothing left on the wire from before.
    pub fn new(program: &'a [u8], now: u32) -> Result<Self, Why> {
        if program.is_empty() || program.len() > MOST {
            return Err(Why::Size);
        }
        Ok(Self {
            program,
            step: Step::Ready,
            out: [0; 1 + PIECE],
            count: 0,
            gone: 0,
            since: now,
            knocks: 0,
            heard: [0; SPLASH.len()],
            ended: None,
        })
    }

    /// One turn, at `now`: sends what the wire takes, hears what has come, and says how the
    /// load ended once it has. After that it does nothing more.
    pub fn turn(&mut self, now: u32, wire: &mut impl Wire) -> Option<Ended> {
        if self.ended.is_some() {
            return self.ended;
        }
        if self.gone < self.count {
            self.gone += wire.give(&self.out[self.gone..self.count]);
        }
        while self.ended.is_none() {
            let Some(byte) = wire.take() else { break };
            if let Err(why) = self.hear(byte, now) {
                self.ended = Some(Ended::Failed(why));
            }
        }
        if self.ended.is_none() && now.wrapping_sub(self.since) >= self.within() {
            self.ended = self.late(now).err();
        }
        self.ended
    }

    fn pieces(&self) -> usize {
        self.program.len().div_ceil(PIECE)
    }

    /// The byte at this place in the program. Past its end it is zero, up to a whole piece.
    fn byte(&self, at: usize) -> u8 {
        self.program.get(at).copied().unwrap_or(0)
    }

    fn within(&self) -> u32 {
        match self.step {
            Step::Ready => READY_WITHIN,
            Step::Quiet => QUIET_FOR,
            _ => ANSWER_WITHIN,
        }
    }

    fn send(&mut self, step: Step, bytes: &[u8], now: u32) {
        self.out[..bytes.len()].copy_from_slice(bytes);
        (self.count, self.gone) = (bytes.len(), 0);
        (self.step, self.since) = (step, now);
    }

    fn knock(&mut self, now: u32) -> Result<(), Why> {
        if self.knocks == KNOCKS {
            return Err(Why::NoAnswer);
        }
        self.knocks += 1;
        let [a, b, c, d] = KNOCK;
        self.send(Step::Awake, &[a, b, c, d, NOTHING], now);
        Ok(())
    }

    fn write(&mut self, piece: usize, now: u32) {
        let mut bytes = [WRITE; 1 + PIECE];
        for (place, byte) in bytes[1..].iter_mut().enumerate() {
            *byte = self.byte(piece * PIECE + place);
        }
        self.send(Step::Write(piece), &bytes, now);
    }

    fn hear(&mut self, came: u8, now: u32) -> Result<(), Why> {
        if self.gone < self.count {
            return Err(Why::Unasked(came));
        }
        let echo = |sent: u8| match came == sent {
            true => Ok(()),
            false => Err(Why::Echo { sent, came }),
        };
        let last = self.pieces() - 1;
        match self.step {
            Step::Ready => {
                self.heard.rotate_left(1);
                self.heard[SPLASH.len() - 1] = came;
                if self.heard == SPLASH {
                    self.knock(now)?;
                }
            }
            Step::Awake => {
                echo(NOTHING)?;
                self.write(0, now);
            }
            Step::Write(piece) => {
                echo(WRITE)?;
                match piece < last {
                    true => self.write(piece + 1, now),
                    false => self.send(Step::Clear, &[CLEAR], now),
                }
            }
            Step::Clear => {
                echo(CLEAR)?;
                self.send(Step::Read(0, 0), &[READ], now);
            }
            Step::Read(piece, come) if come < PIECE => {
                let at = piece * PIECE + come;
                if came != self.byte(at) {
                    return Err(Why::Differs { at });
                }
                self.step = Step::Read(piece, come + 1);
            }
            Step::Read(piece, _) => {
                echo(READ)?;
                match piece < last {
                    true => self.send(Step::Read(piece + 1, 0), &[READ], now),
                    false => self.send(Step::Execute, &[EXECUTE], now),
                }
            }
            Step::Execute => {
                echo(EXECUTE)?;
                self.send(Step::Quiet, &[], now);
            }
            Step::Quiet => return Err(Why::NotQuiet(came)),
        }
        Ok(())
    }

    /// The wait at hand is over with nothing heard that ends it.
    fn late(&mut self, now: u32) -> Result<(), Ended> {
        let command = match self.step {
            Step::Ready => return Err(Ended::Failed(Why::NotReady)),
            Step::Awake => return self.knock(now).map_err(Ended::Failed),
            Step::Quiet => return Err(Ended::Loaded),
            Step::Write(_) => WRITE,
            Step::Clear => CLEAR,
            Step::Read(..) => READ,
            Step::Execute => EXECUTE,
        };
        Err(Ended::Failed(Why::Late(command)))
    }
}

#[cfg(test)]
mod tests;
