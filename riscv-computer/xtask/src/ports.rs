//! What the board's two serial ports are, asked of the chip at U-Boot's prompt: the first, which
//! U-Boot itself is on, and UART1, which the brain's guard is to have (`docs/machine-dock.md`, "The
//! second serial port"). No image is loaded and none is started, and no wire is on the second.
//!
//! The second is switched on, joined to itself inside the chip and filled until a byte is lost,
//! which says how many it holds. Linux measures a port the same way (`size_fifo`,
//! `drivers/tty/serial/8250/8250_port.c`, v6.18). Then it is switched off again, whatever was found.
//! What is written is in the chip's registers alone, and gone when the power is.
//!
//! The registers past a 16550's eight are the DesignWare port's: their places and bits are those of
//! `jh71xx-pac` 0.11.1 (`src/uart0.rs` and below it), and Linux's `8250_dwlib.c` has the same for
//! those it reads. Read 2026-12-31.

use std::path::Path;
use std::time::{Duration, Instant};

use crate::guard::{CLOCK_ON, Conversation, PROMPT_WITHIN, run_and_log, words_printed};
use crate::{Env, Kernel, Result};

/// The first port, U-Boot's own, and the second (`tools/dts/star64.dts`, seL4 at 3338f802).
pub const FIRST: u64 = 0x1000_0000;
pub const SECOND: u64 = 0x1001_0000;

/// The second port's two clocks, a word for each: 147 and 148 (`JH7110_SYSCLK_UART1_APB` and
/// `_CORE`), as [`TIMER_CLOCKS_AT`](crate::guard::TIMER_CLOCKS_AT) has the timer's.
pub const CLOCKS_AT: u64 = 0x1302_0000 + 4 * 147;
/// The word that holds its two resets, and the one that says they are released: the third of each
/// kind, resets 64 to 95.
pub const RESETS_ASSERTED_AT: u64 = 0x1302_0000 + 0x2f8 + 4 * 2;
pub const RESETS_RELEASED_AT: u64 = 0x1302_0000 + 0x308 + 4 * 2;
/// Its two resets, 85 and 86 (`JH7110_SYSRST_UART1_APB` and `_CORE`).
pub const RESETS: u32 = 1 << (85 - 64) | 1 << (86 - 64);

/// What the words are that say which signal is on GPIO60 to 63 and which pin the second port hears,
/// and how GPIO60 and GPIO63 are set (`pinctrl-starfive-jh7110-sys.c`, Linux v6.18). Only read.
pub const PINS_AT: [(u64, &str); 5] = [
    (0x1304_003c, "GPIO60 to 63 drive when"),
    (0x1304_007c, "GPIO60 to 63 carry"),
    (0x1304_00b4, "the second port hears"),
    (0x1304_0210, "GPIO60 is set to"),
    (0x1304_021c, "GPIO63 is set to"),
];

// A port's registers, by how far from its first they are, four bytes to each.
/// The byte to send, written, and the next received, read; or the divisor's low half.
pub const DATA: u64 = 0x00;
/// The divisor's high half, while [`LCR_DIVISOR`] is set.
pub const DIVISOR_HIGH: u64 = 0x04;
/// Written, the queues' switch; read, what interrupts, with [`IIR_QUEUES`].
pub const QUEUES: u64 = 0x08;
pub const LCR: u64 = 0x0c;
pub const MCR: u64 = 0x10;
pub const LSR: u64 = 0x14;
/// The scratch register, which keeps a byte and does nothing with it.
pub const SCR: u64 = 0x1c;
/// How the port is, how many bytes wait to be sent, and how many that were received wait: three
/// words in a row, each 0 on a port made without them.
pub const LEVELS: u64 = 0x7c;
/// How the port was made, its version, and which part it is: three words in a row.
pub const MADE: u64 = 0xf4;

/// Eight bits, no parity, one stop bit.
pub const LCR_EIGHT: u32 = 0x03;
pub const LCR_DIVISOR: u32 = 0x80;
/// The port hears what it sends, inside the chip, and its pin stays still.
pub const MCR_LOOP: u32 = 0x10;
/// Both queues on, and emptied.
pub const QUEUES_ON: u32 = 0x07;
/// Both bits say that the queues are on.
pub const IIR_QUEUES: u32 = 0xc0;
pub const LSR_WAITS: u32 = 0x01;
pub const LSR_LOST: u32 = 0x02;
/// A byte was damaged: its parity, its stop bit, or a break.
pub const LSR_DAMAGED: u32 = 0x1c;
/// In the first word of [`LEVELS`]: there is room for one more to send, and none waits to be sent.
/// With its queues empty a port that has the words sets both.
pub const ROOM_TO_SEND: u32 = 0x02;
pub const NONE_TO_SEND: u32 = 0x04;
/// In the first word of [`MADE`]: it can hold a sender back by itself, over CTS and RTS.
pub const CPR_HOLDS_BACK: u32 = 1 << 4;

/// More than StarFive's datasheet gives any of the ports, 384 (1.67, "UART").
pub const MOST: usize = 400;
/// 1,500,000 baud, the most there is from 24 MHz.
pub const FASTEST: u32 = 1;
/// 23 baud, at which a byte takes 0.4 s: what is typed meanwhile waits.
pub const SLOWEST: u32 = 0xffff;

/// How long U-Boot may take to give a typed line back, and then to carry it out: it did both for
/// 510 lines in about 4 s.
pub const ECHO_WITHIN: Duration = Duration::from_secs(2);
/// How often a line is typed that comes back changed.
pub const TRIES: usize = 3;

/// What a port says of itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Made {
    /// How it was made, or 0 if it doesn't say; its version, four letters.
    pub how: u32,
    pub version: u32,
}

impl Made {
    /// How many bytes it says each of its queues holds, or nothing.
    pub fn queue(&self) -> Option<u32> {
        Some(16 * (self.how >> 16 & 0xff)).filter(|&bytes| bytes > 0)
    }
}

/// How many bytes a queue held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    Bytes(usize),
    /// None was lost of [`MOST`].
    AllSent,
}

/// What a run found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// What the firmware left the second port's clocks and resets at: the two clocks' words, the
    /// word that holds the resets and the word that says they are released.
    pub left: [u32; 4],
    /// The words at [`PINS_AT`].
    pub pins: [u32; 5],
    pub first: Made,
    /// Whether the firmware left the first port's queues on.
    pub first_queues: bool,
    pub second: Made,
    /// How many received bytes the second held, and how many it said it did.
    pub received: Holds,
    pub said_received: Option<u32>,
    /// How many bytes to send it held, by its own word, or nothing if it has none.
    pub to_send: Option<Holds>,
    /// How many lines came back changed and were typed again.
    pub typed_again: usize,
}

impl Found {
    pub fn lines(&self) -> Vec<String> {
        let [apb, core, asserted, released] = self.left;
        let made = |which: &str, made: &Made| {
            let queue = match made.queue() {
                Some(bytes) => format!("says each queue holds {bytes}"),
                None => "doesn't say what its queues hold".into(),
            };
            let back = match made.how & CPR_HOLDS_BACK {
                0 => "doesn't say it can hold a sender back",
                _ => "can hold a sender back by itself",
            };
            format!(
                "the {which} port was made as {:08x}, version {:08x}: it {queue}, and {back}",
                made.how, made.version
            )
        };
        let held = |holds: &Holds| match holds {
            Holds::Bytes(bytes) => format!("{bytes} bytes"),
            Holds::AllSent => format!("{MOST} bytes and lost none"),
        };
        let mut lines = vec![
            format!(
                "the firmware left the second port's clocks at {apb:08x} and {core:08x}, its \
                 resets' word at {asserted:08x} and what is released at {released:08x}"
            ),
            made("first", &self.first),
            format!(
                "the first port's queues are {}",
                if self.first_queues { "on" } else { "off" }
            ),
            made("second", &self.second),
            format!(
                "at 1,500,000 baud, joined to itself, the second held {} it received{}",
                held(&self.received),
                match self.said_received {
                    Some(said) => format!(", and said it had {said}"),
                    None => String::new(),
                }
            ),
            match &self.to_send {
                Some(holds) => format!("it held {} to send", held(holds)),
                None => "how many bytes it holds to send it can't say".into(),
            },
        ];
        lines.push(format!(
            "lines that came back changed, and were typed again: {}",
            self.typed_again
        ));
        for ((at, what), word) in PINS_AT.iter().zip(self.pins) {
            lines.push(format!("{what} {word:08x} (at {at:#x})"));
        }
        lines
    }
}

/// Types `command` at U-Boot's prompt, and its Enter only once U-Boot has given back each
/// character as it was typed: so none that a bad line changed is carried out. A line that came back
/// otherwise is dropped with a Ctrl-C and typed again, [`TRIES`] times in all.
///
/// An Enter alone would have U-Boot read again what it read last, and a port's registers are
/// changed by being read. So no command is empty.
pub fn typed_whole(c: &mut Conversation, command: &str) -> Result<String> {
    if command.is_empty() || !command.bytes().all(|b| (b' '..=b'~').contains(&b)) {
        return Err(format!("{command:?} is no command to type"));
    }
    let mut back = String::new();
    for _ in 0..TRIES {
        back = given_back(c, command)?;
        if back == command {
            return c.typed("\r", ECHO_WITHIN);
        }
        c.typed("\x03", ECHO_WITHIN)?;
    }
    Err(format!(
        "U-Boot gave back {back:?} for {command:?}, the last of {TRIES} times, and it was not \
         carried out"
    ))
}

/// Types `command` without its Enter, and gives what came back: all of it, or as far as it was
/// the same and one more, or what came in [`ECHO_WITHIN`].
fn given_back(c: &mut Conversation, command: &str) -> Result<String> {
    let (from, until) = (c.raw().len(), Instant::now() + ECHO_WITHIN);
    c.send(command.as_bytes())?;
    while {
        let back = &c.raw()[from..];
        back.len() < command.len() && command.as_bytes().starts_with(back)
    } {
        if !c.listen(until)? {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&c.raw()[from..]).into_owned())
}

pub(crate) fn read(c: &mut Conversation, at: u64, count: usize) -> Result<Vec<u32>> {
    let answer = typed_whole(c, &format!("md.l {at:#x} {count:x}"))?;
    words_printed(&answer, at, count)
}

pub(crate) fn word(c: &mut Conversation, at: u64) -> Result<u32> {
    Ok(read(c, at, 1)?[0])
}

pub(crate) fn write(c: &mut Conversation, at: u64, value: u32) -> Result<()> {
    let answer = typed_whole(c, &format!("mw.l {at:#x} {value:#x}"))?;
    let said = answer.strip_suffix(crate::guard::PROMPT).unwrap_or(&answer);
    if !said.trim().is_empty() {
        return Err(format!("U-Boot answered a write at {at:#x} with {said:?}"));
    }
    Ok(())
}

fn made(c: &mut Conversation, port: u64) -> Result<Made> {
    let words = read(c, port + MADE, 2)?;
    Ok(Made {
        how: words[0],
        version: words[1],
    })
}

/// [`switches`], with the second port held in reset, as nothing else may be using it: if it isn't,
/// nothing is to be written.
pub(crate) fn left_off(c: &mut Conversation) -> Result<[u32; 4]> {
    let left = switches(c)?;
    let [_, _, asserted, released] = left;
    if asserted & RESETS != RESETS || released & RESETS != 0 {
        return Err(format!(
            "the firmware left the second port out of reset: {RESETS_ASSERTED_AT:#x} reads \
             {asserted:08x} and {RESETS_RELEASED_AT:#x} {released:08x}: nothing was written"
        ));
    }
    Ok(left)
}

/// The second port's clocks, resets and what is released.
fn switches(c: &mut Conversation) -> Result<[u32; 4]> {
    let clocks = read(c, CLOCKS_AT, 2)?;
    let asserted = word(c, RESETS_ASSERTED_AT)?;
    Ok([clocks[0], clocks[1], asserted, word(c, RESETS_RELEASED_AT)?])
}

/// Asks both ports, with U-Boot at its prompt. The second is to be held in reset ([`left_off`]).
/// Once it is switched on it is switched off again, back to the words that were read, whatever came
/// between.
pub fn ask(c: &mut Conversation) -> Result<Found> {
    c.typed("\x03", PROMPT_WITHIN)?;
    let from = c.raw().len();
    let left = left_off(c)?;
    let mut pins = [0; 5];
    for ((at, _), pin) in PINS_AT.iter().zip(&mut pins) {
        *pin = word(c, *at)?;
    }
    // Of the first port, which this conversation goes over, only what no reading changes, and what
    // interrupts, which U-Boot doesn't use.
    let first = made(c, FIRST)?;
    let first_queues = word(c, FIRST + QUEUES)? & IIR_QUEUES == IIR_QUEUES;

    let asked = switched_on(c, left).and_then(|()| measured(c));
    let put_back = switched_off(c, left);
    let (second, received, said_received, to_send) = match (asked, put_back) {
        (Ok(asked), Ok(())) => asked,
        (Err(e), Ok(())) | (Ok(_), Err(e)) => return Err(e),
        (Err(e), Err(not_back)) => return Err(format!("{e}; and {not_back}")),
    };
    let typed_again = String::from_utf8_lossy(&c.raw()[from..])
        .matches("<INTERRUPT>")
        .count();
    Ok(Found {
        left,
        pins,
        first,
        first_queues,
        second,
        received,
        said_received,
        to_send,
        typed_again,
    })
}

/// Puts the second port's switches back as they were.
pub(crate) fn switched_off(c: &mut Conversation, left: [u32; 4]) -> Result<()> {
    let [apb, core, asserted, _] = left;
    // Its resets first, so that it is never without a clock and out of reset.
    write(c, RESETS_ASSERTED_AT, asserted)
        .and_then(|()| write(c, CLOCKS_AT + 4, core))
        .and_then(|()| write(c, CLOCKS_AT, apb))
        .and_then(|()| match switches(c)? {
            now if now == left => Ok(()),
            now => Err(format!("they read {now:08x?}, and read {left:08x?} before")),
        })
        .map_err(|e| format!("the second port was not switched off as it was: {e}"))
}

/// Turns the second port's clocks on and lets its resets go. Its registers are not to be touched
/// before both are so.
pub(crate) fn switched_on(c: &mut Conversation, [apb, core, asserted, _]: [u32; 4]) -> Result<()> {
    write(c, CLOCKS_AT, apb | CLOCK_ON)?;
    write(c, CLOCKS_AT + 4, core | CLOCK_ON)?;
    write(c, RESETS_ASSERTED_AT, asserted & !RESETS)?;
    let [apb, core, _, released] = switches(c)?;
    if apb & core & CLOCK_ON == 0 || released & RESETS != RESETS {
        return Err(format!(
            "the second port did not come on: its clocks read {apb:08x} and {core:08x}, and what \
             is released {released:08x}"
        ));
    }
    Ok(())
}

/// Joins the second port to itself and sets its speed, with its queues on and empty.
pub(crate) fn joined(c: &mut Conversation, divisor: u32) -> Result<()> {
    // Joined first, so that nothing goes out.
    write(c, SECOND + MCR, MCR_LOOP)?;
    write(c, SECOND + LCR, LCR_DIVISOR | LCR_EIGHT)?;
    // Without it the divisor would go to other registers. A port that is busy doesn't take it.
    let line = word(c, SECOND + LCR)?;
    if line != LCR_DIVISOR | LCR_EIGHT {
        return Err(format!(
            "the second port did not open its divisor: its line reads {line:#x}"
        ));
    }
    write(c, SECOND + DATA, divisor & 0xff)?;
    write(c, SECOND + DIVISOR_HIGH, divisor >> 8)?;
    let took = read(c, SECOND + DATA, 2)?;
    write(c, SECOND + LCR, LCR_EIGHT)?;
    write(c, SECOND + QUEUES, QUEUES_ON)?;
    let set = read(c, SECOND + LCR, 2)?;
    if took != [divisor & 0xff, divisor >> 8] || set != [LCR_EIGHT, MCR_LOOP] {
        return Err(format!(
            "the second port did not take its speed or was not joined to itself: its divisor \
             reads {took:x?}, and its line and its loop {set:x?}"
        ));
    }
    Ok(())
}

/// The byte sent after `before` others: no two that are 256 apart are the same, so a byte that is
/// out of its place shows.
pub fn nth(before: usize) -> u32 {
    (before % 251) as u32
}

type Measured = (Made, Holds, Option<u32>, Option<Holds>);

fn measured(c: &mut Conversation) -> Result<Measured> {
    let second = made(c, SECOND)?;
    joined(c, FASTEST)?;
    let empty = ROOM_TO_SEND | NONE_TO_SEND;
    let levels = word(c, SECOND + LEVELS)? & empty == empty;
    for before in 0..MOST {
        write(c, SECOND + DATA, nth(before))?;
    }
    let said_received = match levels {
        true => Some(read(c, SECOND + LEVELS, 3)?[2]),
        false => None,
    };
    let mut status = word(c, SECOND + LSR)?;
    // Reading the status clears it.
    let lost = status & LSR_LOST != 0;
    let mut held = 0;
    while status & LSR_WAITS != 0 {
        let byte = word(c, SECOND + DATA)?;
        if status & LSR_DAMAGED != 0 || byte != nth(held) || held == MOST {
            return Err(format!(
                "the second port gave {byte:#x} after {held} bytes, with its status {status:#x}, \
                 and was sent {:#x}",
                nth(held)
            ));
        }
        held += 1;
        status = word(c, SECOND + LSR)?;
    }
    let received = match (lost, held) {
        (false, MOST) => Holds::AllSent,
        (true, 1..MOST) => Holds::Bytes(held),
        _ => {
            return Err(format!(
                "the second port gave back {held} of {MOST} bytes, and said that it had lost {}",
                if lost { "some" } else { "none" }
            ));
        }
    };

    let mut to_send = None;
    if levels {
        joined(c, SLOWEST)?;
        for before in 0..MOST {
            write(c, SECOND + DATA, nth(before))?;
            let now = read(c, SECOND + LEVELS, 2)?;
            if now[0] & ROOM_TO_SEND == 0 {
                to_send = Some(Holds::Bytes(now[1] as usize));
                break;
            }
        }
        to_send = to_send.or(Some(Holds::AllSent));
    }
    Ok((second, received, said_received, to_send))
}

/// [`ask`] over the board's serial port, the device file `port`. What the port gave is kept as
/// `board-ports.raw` in the build's folder.
pub fn board(port: &Path) -> Result<Vec<String>> {
    let (env, _) = Env::new()?;
    let log = env.out.join("board-ports.raw");
    let c = Conversation::on(port, Kernel::Verified, log)?;
    let found = asked(c)?;
    Ok(found.lines())
}

/// [`ask`], with what the port gave kept as the conversation's log, whatever came of it.
pub fn asked(mut c: Conversation) -> Result<Found> {
    let log = c.log.clone();
    let mut found = None;
    let went = ask(&mut c).map(|all| found = Some(all));
    run_and_log(went, c.end_raw(), &log)?;
    found.ok_or_else(|| "nothing was found".into())
}
