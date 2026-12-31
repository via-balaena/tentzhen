//! The four wires between the board's second serial port and the line adapter, tried from U-Boot's
//! prompt (`docs/machine-dock.md`, "A Pico 2 W as the adapter"): no image is loaded and none is
//! started.
//!
//! A wire on the wrong pin could join two pins that both drive. So the board listens before it
//! drives any: the adapter holds the wire it sends on low, and that wire is to be on GPIO60 and on
//! no other of the three. The adapter's other two only listen, so that once this one is right none
//! of the board's can meet one of the adapter's that drives. Then the board's port is switched on,
//! and the pin it says "send" and "wait" by drives alone: the one it sends on is not to follow it,
//! or the two are joined and would drive one wire. Only then does that one drive too, and bytes go
//! both ways at 1,500,000 baud, those to the board held back by its wire first. A wire to anything
//! but these pins, a supply's among them, is not looked for. In the end every word
//! that was written is as it was. Or, for a brain whose guard is to have the port, it is left on
//! ([`Then::StaysOn`]), which it is only once all of that went right.
//!
//! What is written is in the chip's registers alone, and gone when the power is. Where they are is
//! Linux's `pinctrl-starfive-jh7110.c` and `pinctrl-starfive-jh7110-sys.c` (v6.18), and which
//! signal has which number its `jh7110-pinfunc.h`. Read 2026-12-31.

use std::path::Path;
use std::time::{Duration, Instant};

use tentzhen_line_adapter::{Status, Word};

use crate::adapter::Asking;
use crate::guard::{Conversation, PROMPT_WITHIN, run_and_log};
use crate::ports::{
    DATA, ECHO_WITHIN, FASTEST, LSR, LSR_DAMAGED, LSR_LOST, LSR_WAITS, MCR, QUEUES, QUEUES_ON, SCR,
    SECOND, joined, left_off, switched_off, switched_on, word, write,
};
use crate::{Env, Kernel, Result};

/// The board's three pins, in the order of what is told of them here: the one it hears on, the one
/// it says "send" and "wait" by, and the one it sends on. Each with its place on the header, and
/// the adapter's pin whose wire is to be on it.
pub const PINS: [(u32, &str, &str); 3] = [
    (60, "pin 37", "GP4"),
    (61, "pin 38", "GP6"),
    (63, "pin 35", "GP5"),
];

/// A byte for each of GPIO60 to 63, the lowest GPIO60's: when it drives, and what it carries then.
pub const DRIVES_AT: u64 = 0x1304_003c;
pub const CARRIES_AT: u64 = 0x1304_007c;
/// A byte for each of four signals the chip takes in, the highest the second port's.
pub const HEARS_AT: u64 = 0x1304_00b4;
/// What the pins from GPIO32 on read, a bit each.
pub const LEVELS_AT: u64 = 0x1304_011c;
/// How a pin is set, a word each: GPIO60's.
const PAD_AT: u64 = 0x1304_0210;

pub fn pad_at(gpio: u32) -> u64 {
    PAD_AT + 4 * u64::from(gpio - 60)
}

/// It is read, and pulled high.
pub const PAD_LISTENS: u32 = 0x09;
/// In a byte at [`DRIVES_AT`]: always, and never (`GPOEN_ENABLE`, `GPOEN_DISABLE`).
pub const ALWAYS: u32 = 0;
pub const NEVER: u32 = 1;
/// In a byte at [`CARRIES_AT`]: `GPOUT_SYS_UART1_RTS` and `GPOUT_SYS_UART1_TX`.
pub const CARRIES_RTS: u32 = 67;
pub const CARRIES_TX: u32 = 68;
/// In the byte at [`HEARS_AT`]: a pin's number and 2.
pub const HEARS_60: u32 = 62;
/// In the port's modem control: its RTS is low, which says "send".
pub const MCR_SEND: u32 = 0x02;

/// `word` with `byte` in the place of its byte `at`.
pub fn with_byte(word: u32, at: u32, byte: u32) -> u32 {
    word & !(0xff << (8 * at)) | byte << (8 * at)
}

/// How many bytes the board's port holds, and so how many are sent to it at once.
pub const PIECE: usize = 16;
/// How long the adapter may take to pass on what the board sent.
const PASSED_WITHIN: Duration = Duration::from_millis(500);

/// What becomes of the port and the pins once the wires were found right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    /// They are as they were.
    PutBack,
    /// The port stays on, at 1,500,000 baud, and says "wait". This byte is left in it for the
    /// brain's guard, whose number in Hello begins with it.
    StaysOn(u8),
}

/// What a run found: that every value a byte has went each way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    pub to_board: usize,
    pub from_board: usize,
    /// What the adapter said of itself at the end.
    pub status: Status,
}

impl Found {
    pub fn lines(&self) -> Vec<String> {
        vec![
            "the wire from the adapter's GP4 is on pin 37, and on no other of the three".into(),
            format!(
                "{} bytes went to the board as they were sent, {PIECE} at once, and each {PIECE} \
                 waited until the board said \"send\"",
                self.to_board
            ),
            format!(
                "{} bytes came from the board as they were sent, each by itself",
                self.from_board
            ),
            format!("the adapter says: {}", self.status),
        ]
    }
}

/// The words of the chip's that are changed, as they were.
struct Before {
    drives: u32,
    carries: u32,
    hears: u32,
    pads: [u32; 3],
}

/// Tries the wires, with U-Boot at its prompt and the adapter's program running. The second port is
/// to be off and none of the three pins driven, or nothing is written. If anything goes wrong all
/// is put back, whatever was to come `then`.
pub fn ask(board: &mut Conversation, adapter: &mut Asking, then: Then) -> Result<Found> {
    adapter.is_there()?;
    adapter.status(Word::Board)?;
    board.typed("\x03", PROMPT_WITHIN)?;
    let left = left_off(board)?;
    let mut before = Before {
        drives: word(board, DRIVES_AT)?,
        carries: word(board, CARRIES_AT)?,
        hears: word(board, HEARS_AT)?,
        pads: [0; 3],
    };
    for (pad, (gpio, ..)) in before.pads.iter_mut().zip(PINS) {
        if before.drives >> (8 * (gpio - 60)) & 0x3f != NEVER {
            return Err(format!(
                "GPIO{gpio} is in use: {DRIVES_AT:#x} reads {:08x}, and nothing was written",
                before.drives
            ));
        }
        *pad = word(board, pad_at(gpio))?;
    }

    let mut on = false;
    let found = found_right(board, adapter).and_then(|()| {
        on = true;
        switched_on(board, left)?;
        let found = talked(board, adapter, &before)?;
        if let Then::StaysOn(byte) = then {
            write(board, SECOND + SCR, byte.into())?;
            let kept = word(board, SECOND + SCR)?;
            if kept != u32::from(byte) {
                return Err(format!(
                    "the byte {byte:#04x} was left in the port, and it has {kept:#04x}"
                ));
            }
        }
        Ok(found)
    });
    if found.is_ok() && then != Then::PutBack {
        return found;
    }
    // A board that hangs is asked for its prompt once, and not for each word.
    let there = match found {
        Ok(_) => Ok(()),
        Err(_) => board.typed("\x03", ECHO_WITHIN).map(|_| ()),
    };
    let (pins, port) = match there {
        // The pins first, so that none drives while the rest is put back.
        Ok(()) => (
            put_back(board, &before),
            if on {
                switched_off(board, left)
            } else {
                Ok(())
            },
        ),
        Err(_) => (
            Err("the board doesn't answer, and nothing was put back: switch it off".into()),
            Ok(()),
        ),
    };
    let low = adapter.status(Word::Board).map(|_| ());
    let all: Vec<String> = [
        found.as_ref().map(|_| ()).map_err(Clone::clone),
        pins,
        port,
        low,
    ]
    .into_iter()
    .filter_map(|went| went.err())
    .collect();
    match all.is_empty() {
        true => found,
        false => Err(all.join("; and ")),
    }
}

/// Which of the three pins read high.
fn levels(board: &mut Conversation) -> Result<[bool; 3]> {
    let levels = word(board, LEVELS_AT)?;
    Ok(PINS.map(|(gpio, ..)| levels >> (gpio - 32) & 1 == 1))
}

/// The wire that the adapter drives is where it is to be. The board only listens.
fn found_right(board: &mut Conversation, adapter: &mut Asking) -> Result<()> {
    for (gpio, ..) in PINS {
        write(board, pad_at(gpio), PAD_LISTENS)?;
    }
    let high = |board: &mut _, when: &str| match levels(board)? {
        [true, true, true] => Ok(()),
        levels => {
            let low = names(levels.map(|high| !high));
            Err(format!(
                "{low} reads low {when}, and nothing is to hold it so"
            ))
        }
    };
    high(board, "before anything is said")?;
    adapter.status(Word::Low)?;
    let low = levels(board)?.map(|high| !high);
    adapter.status(Word::Board)?;
    match low {
        [true, false, false] => high(board, "once the adapter lets its wire go"),
        [false, false, false] => Err(
            "the adapter holds the wire on its GP4 low, and none of the \
             board's three pins is: that wire is off, or on another pin"
                .into(),
        ),
        _ => Err(format!(
            "the wire from the adapter's GP4 is to be on pin 37 alone, and the board finds it on {}",
            names(low)
        )),
    }
}

fn names(which: [bool; 3]) -> String {
    let named: Vec<&str> = (PINS.iter().zip(which))
        .filter_map(|((_, pin, _), is)| is.then_some(*pin))
        .collect();
    named.join(" and ")
}

/// Bytes go both ways, over the port and the pins, which are set for it here.
fn talked(board: &mut Conversation, adapter: &mut Asking, before: &Before) -> Result<Found> {
    // What it hears comes first: until a pin is chosen, what the port hears is unknown.
    set(board, HEARS_AT, with_byte(before.hears, 3, HEARS_60))?;
    // Joined to itself, so that nothing goes out while it is set. Once it isn't, it says "wait",
    // and what it sends on is high, before either pin drives.
    joined(board, FASTEST)?;
    write(board, SECOND + MCR, 0)?;
    let carries = with_byte(before.carries, 1, CARRIES_RTS);
    set(board, CARRIES_AT, with_byte(carries, 3, CARRIES_TX))?;
    // Pin 38 alone, and once "send", for what the adapter's chip may still hold from before, and
    // that is dropped. What pin 37 reads meanwhile is the adapter's.
    let drives = with_byte(before.drives, 1, ALWAYS);
    set(board, DRIVES_AT, drives)?;
    for (says, level) in [(MCR_SEND, "low"), (0, "high")] {
        write(board, SECOND + MCR, says)?;
        let [_, pin_38, pin_35] = levels(board)?;
        if pin_38 != (says == 0) {
            return Err(format!("pin 38 is to be {level} and is not: it is held"));
        }
        if !pin_35 {
            return Err("pin 35 goes low with pin 38: the two are joined".into());
        }
    }
    set(board, DRIVES_AT, with_byte(drives, 3, ALWAYS))?;
    write(board, SECOND + QUEUES, QUEUES_ON)?;
    // If those were more than it holds, it says that it lost one until it is asked.
    word(board, SECOND + LSR)?;
    adapter.drained()?;
    adapter.status(Word::Board)?;
    if heard(board)?.is_some() {
        return Err("the board heard a byte before one was sent".into());
    }

    let all: Vec<u8> = (0..=255).collect();
    for (before, piece) in all.chunks(PIECE).enumerate() {
        adapter.line.send(piece)?;
        in_the_chip(adapter, before * PIECE + piece.len())?;
        if heard(board)?.is_some() {
            return Err("the board said \"wait\", and the adapter sent all the same".into());
        }
        write(board, SECOND + MCR, MCR_SEND)?;
        for (at, sent) in piece.iter().enumerate() {
            match heard(board)? {
                Some(byte) if byte == *sent => {}
                Some(byte) => {
                    return Err(format!(
                        "the board heard {byte:#04x} where {sent:#04x} was sent"
                    ));
                }
                None if before == 0 && at == 0 => return Err(nothing_heard(adapter)?),
                None => {
                    return Err(format!(
                        "the board heard {at} of {PIECE} bytes, from {:#04x} on",
                        piece[0]
                    ));
                }
            }
        }
        write(board, SECOND + MCR, 0)?;
        if heard(board)?.is_some() {
            return Err("the board heard more than was sent".into());
        }
    }
    // They would come back as the board's own, which are the same.
    if adapter.status(Word::Say)?.counts.came > 0 {
        return Err("the adapter hears what it sends: its GP4 and GP5 are joined".into());
    }

    for byte in &all {
        write(board, SECOND + DATA, (*byte).into())?;
    }
    let mut came = Vec::new();
    while came.len() < all.len() {
        match adapter.line.next(Instant::now() + PASSED_WITHIN)? {
            Some((_, bytes)) => came.extend(bytes),
            None => break,
        }
    }
    adapter.drained()?;
    if came.is_empty() {
        return Err(
            "nothing the board sent came: pin 35 and the adapter's GP5 are not joined".into(),
        );
    }
    if came != all {
        let same = came.iter().zip(&all).take_while(|(a, b)| a == b).count();
        return Err(format!(
            "of {} bytes the board sent {} came, and the first {same} were right",
            all.len(),
            came.len()
        ));
    }
    let status = adapter.status(Word::Say)?;
    let counts = status.counts;
    if [counts.came, counts.sent] != [all.len() as u32; 2] || counts.lost + counts.damaged > 0 {
        return Err(format!(
            "every byte was right, and the adapter says: {status}"
        ));
    }
    Ok(Found {
        to_board: all.len(),
        from_board: came.len(),
        status,
    })
}

/// Writes a word that sets the pins, and finds it there.
fn set(board: &mut Conversation, at: u64, value: u32) -> Result<()> {
    write(board, at, value)?;
    match word(board, at)? {
        now if now == value => Ok(()),
        now => Err(format!("{at:#x} was to be {value:08x} and reads {now:08x}")),
    }
}

/// Waits until the adapter has given its chip `sent` bytes: only "wait" keeps them there then.
fn in_the_chip(adapter: &mut Asking, sent: usize) -> Result<()> {
    let until = Instant::now() + PASSED_WITHIN;
    loop {
        let has = adapter.status(Word::Say)?.counts.sent as usize;
        match has {
            _ if has == sent => return Ok(()),
            _ if has > sent || Instant::now() > until => {
                return Err(format!("the adapter was sent {sent} bytes and says {has}"));
            }
            _ => {}
        }
    }
}

/// The next byte the board's port has, if one waits.
fn heard(board: &mut Conversation) -> Result<Option<u8>> {
    let status = word(board, SECOND + LSR)?;
    if status & (LSR_LOST | LSR_DAMAGED) != 0 {
        return Err(format!(
            "a byte came to the board damaged, or was lost: its line's status is {status:#x}"
        ));
    }
    match status & LSR_WAITS {
        0 => Ok(None),
        _ => Ok(Some(word(board, SECOND + DATA)? as u8)),
    }
}

/// The board said "send" for the first time, and nothing came.
fn nothing_heard(adapter: &mut Asking) -> Result<String> {
    let said = "the board said \"send\", and nothing came";
    // A wire that goes low and stays so is no byte, and is counted as a damaged one.
    Ok(match adapter.status(Word::Say)?.counts.damaged {
        0 => format!("{said}: pin 38 and the adapter's GP6 are not joined"),
        _ => format!("{said}: the wire on pin 38 is on the adapter's GP5, and is to be on GP6"),
    })
}

/// Every word that was changed is as it was.
fn put_back(board: &mut Conversation, before: &Before) -> Result<()> {
    let mut words = vec![
        (DRIVES_AT, before.drives),
        (CARRIES_AT, before.carries),
        (HEARS_AT, before.hears),
    ];
    words.extend(
        PINS.map(|(gpio, ..)| pad_at(gpio))
            .into_iter()
            .zip(before.pads),
    );
    let mut wrong = Vec::new();
    for (at, was) in words {
        let now = write(board, at, was).and_then(|()| word(board, at));
        match now {
            Ok(now) if now == was => {}
            Ok(now) => wrong.push(format!("{at:#x} reads {now:08x} and was {was:08x}")),
            Err(e) => wrong.push(e),
        }
    }
    match wrong.is_empty() {
        true => Ok(()),
        false => Err(format!(
            "the pins are not as they were: {}",
            wrong.join(", ")
        )),
    }
}

/// [`ask`] over the board's serial port and the adapter's two, by their device files. What the
/// board's gave is kept as `board-wires.raw` in the build's folder.
pub fn board(board: &Path, line: &Path, words: &Path) -> Result<Vec<String>> {
    let (env, _) = Env::new()?;
    let log = env.out.join("board-wires.raw");
    let c = Conversation::on(board, Kernel::Verified, log)?;
    asked(c, &mut Asking::on(line, words)?, Then::PutBack).map(|found| found.lines())
}

/// [`ask`], with what the board's port gave kept as the conversation's log, whatever came of it.
pub fn asked(mut c: Conversation, adapter: &mut Asking, then: Then) -> Result<Found> {
    let log = c.log.clone();
    let mut found = None;
    let went = ask(&mut c, adapter, then).map(|all| found = Some(all));
    run_and_log(went, c.end_raw(), &log)?;
    found.ok_or_else(|| "nothing was found".into())
}
