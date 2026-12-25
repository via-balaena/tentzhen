//! The pump guard's pump side, stage 1 (`docs/pump-guard.md`): what it may put on the controller's
//! line, what it takes back, and the page it leaves the status on. There is no hardware and no OS
//! here. A partition on seL4 is to give it the port and the page, and nothing uses it yet.
//!
//! The rules:
//!
//! - **Only reads on a fixed list go out.** [`Line`] keeps the port to itself, and the one thing
//!   it sends is the frame of a [`Read`]: Modbus function 04 or 02, to unit [`UNIT`], for one
//!   value at address 0. No function takes bytes to send.
//! - **A reply is taken whole or refused.** [`reply`] wants the unit asked, the function asked,
//!   the length and count that read has, and the frame's CRC.
//! - **A reader of the page gets a whole status or none.** [`publish`] makes the page's count odd
//!   before it changes the status and even after, and [`seen`] refuses an odd count and a count
//!   that changed while it read. Each [`publish`] changes the count, so a status that has stopped
//!   shows as a count that has.
//!
//! The frames are Modbus over a serial line in RTU mode: the unit's address, the function, its
//! data, then a CRC, low byte first ("MODBUS over Serial Line Specification and Implementation
//! Guide V1.02", 2.5.1; "MODBUS Application Protocol Specification V1.1b3", 6.2, 6.4 and 7; both
//! from modbus.org, read 2026-12-25). RTU mode ends a frame by silence on the line, which takes a
//! clock, and no partition has one (`docs/pump-guard.md`, "Open"). So a reply here ends by its
//! length, the caller decides when to stop waiting ([`Line::give_up`]), and [`Line::ask`] drops
//! what is waiting before it sends. A frame carries nothing that ties a reply to its request, so
//! a reply that comes after its read was given up can be taken as the answer to the same read
//! asked again.
//!
//! - **A status says what one round heard.** [`Watch::turn`] does a little and never waits: it
//!   asks for the tank's level, then for the pump, and puts a [`Status::Heard`] on the page only
//!   when each was answered whole within its patience, counted on a [`Clock`]. A refusal, a noisy
//!   line, patience run out, or a clock that has gone back puts [`Status::Silent`] there, and the
//!   round begins again. The clock is the partition's to give: a timer of its own
//!   (`docs/pump-guard.md`, "Open"), whose driver is not written.
//!
//! Kani checks the first, third and fourth rules (the `proofs` module): one call on a [`Line`] in
//! any state, one reader against two writes cut or passed at any point, and one turn of a
//! [`Watch`] in any state. The tests hold all four on examples.

#![cfg_attr(not(test), no_std)]

/// The controller's address on the line.
pub const UNIT: u8 = 1;

/// What the pump side may ask the controller: the whole list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Read {
    /// The tank's level in millimetres: input register 0.
    TankLevel,
    /// Whether the pump is running: discrete input 0.
    PumpRunning,
}

impl Read {
    /// Every read, in the order of [`FRAMES`].
    pub const ALL: [Read; 2] = [Read::TankLevel, Read::PumpRunning];

    /// The Modbus function: 04, Read Input Registers, or 02, Read Discrete Inputs.
    const fn function(self) -> u8 {
        match self {
            Read::TankLevel => 0x04,
            Read::PumpRunning => 0x02,
        }
    }

    /// How long its reply is: the unit, the function, a count of the bytes that follow, those
    /// bytes, two for a register and one for up to eight inputs, and the CRC.
    const fn reply_len(self) -> usize {
        match self {
            Read::TankLevel => 7,
            Read::PumpRunning => 6,
        }
    }

    /// The frame that asks it: the unit, the function, address 0, a quantity of 1, and the CRC.
    pub const fn frame(self) -> [u8; 8] {
        let body = [UNIT, self.function(), 0, 0, 0, 1];
        let crc = crc16(&body).to_le_bytes();
        [
            body[0], body[1], body[2], body[3], body[4], body[5], crc[0], crc[1],
        ]
    }
}

/// Each read's frame, worked out when this is compiled, so that sending one runs no arithmetic.
pub const FRAMES: [[u8; 8]; 2] = [Read::TankLevel.frame(), Read::PumpRunning.frame()];

/// Modbus's CRC over `bytes`: the register starts at all ones; each byte is XORed into its low
/// half, and then eight times it is shifted right, and XORed with 0xA001 when the bit shifted out
/// was 1 (the serial line guide, 6.2.2).
pub const fn crc16(bytes: &[u8]) -> u16 {
    let mut crc = 0xFFFF_u16;
    let mut i = 0;
    while i < bytes.len() {
        crc ^= bytes[i] as u16;
        let mut shifts = 0;
        while shifts < 8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xA001
            } else {
                crc >> 1
            };
            shifts += 1;
        }
        i += 1;
    }
    crc
}

/// What the controller answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    TankLevel { millimetres: u16 },
    PumpRunning(bool),
}

/// Why a reply was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// It is not as long as this read's reply, or an exception, is.
    Length,
    /// Its last two bytes are not the CRC of the rest.
    Crc,
    /// It is from another unit.
    Unit,
    /// The controller refused the read, with this exception code.
    Exception(u8),
    /// It answers another function.
    Function,
    /// Its count of data bytes is not this read's.
    Count,
    /// Its input byte has a bit set that was not asked for.
    Value,
    /// The port said it lost a byte, or that one came in wrong, while the reply was coming.
    Damaged,
}

/// The answer in `bytes`, a whole frame, to `read`.
pub fn reply(read: Read, bytes: &[u8]) -> Result<Answer, Refused> {
    let Some((body, crc)) = bytes.split_last_chunk::<2>() else {
        return Err(Refused::Length);
    };
    if body.len() < 3 {
        return Err(Refused::Length);
    }
    if crc16(body).to_le_bytes() != *crc {
        return Err(Refused::Crc);
    }
    if body[0] != UNIT {
        return Err(Refused::Unit);
    }
    if body[1] == read.function() | 0x80 {
        return match body {
            [_, _, code] => Err(Refused::Exception(*code)),
            _ => Err(Refused::Length),
        };
    }
    if body[1] != read.function() {
        return Err(Refused::Function);
    }
    if bytes.len() != read.reply_len() {
        return Err(Refused::Length);
    }
    match (read, body) {
        (Read::TankLevel, [_, _, 2, high, low]) => Ok(Answer::TankLevel {
            millimetres: u16::from_be_bytes([*high, *low]),
        }),
        (Read::PumpRunning, [_, _, 1, 0]) => Ok(Answer::PumpRunning(false)),
        (Read::PumpRunning, [_, _, 1, 1]) => Ok(Answer::PumpRunning(true)),
        (Read::PumpRunning, [_, _, 1, _]) => Err(Refused::Value),
        _ => Err(Refused::Count),
    }
}

/// The controller's serial port, as the partition's driver gives it.
pub trait Port {
    /// Sends one byte, waiting until the port can take it.
    fn put(&mut self, byte: u8);
    /// The next byte received, if one is waiting, or the port's report that it lost a byte or
    /// that one came in wrong. A report is made once, and no byte comes with it.
    fn get(&mut self) -> Result<Option<u8>, Damaged>;
}

/// A port's report that a received byte was lost, or came in wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Damaged;

/// The longest frame taken: a register's reply.
pub const LONGEST: usize = 7;

/// How many waiting bytes [`Line::ask`] drops before it calls the line noisy. A number chosen
/// here, twice the longest frame and two more; how many bytes the board's port keeps is `unknown`
/// (`docs/pump-guard.md`, "Open").
pub const DROPPED_AT_MOST: usize = 16;

/// The line was still giving bytes after [`DROPPED_AT_MOST`] were dropped, so nothing was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Noisy;

/// What [`Line::poll`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Poll {
    /// Nothing is asked.
    Idle,
    /// The reply is not all here yet.
    Waiting,
    Answer(Answer),
    Refused(Refused),
}

/// The controller's line: the port, the read that is waiting for its reply, and the reply so far.
/// It owns the port, and its fields are private, so what goes out goes through [`Line::ask`].
pub struct Line<P> {
    port: P,
    asked: Option<Read>,
    got: [u8; LONGEST],
    len: usize,
}

impl<P: Port> Line<P> {
    pub const fn new(port: P) -> Self {
        Line {
            port,
            asked: None,
            got: [0; LONGEST],
            len: 0,
        }
    }

    /// Drops what is waiting on the line and what was asked before, and sends `read`'s frame. A
    /// report waiting on the port is dropped as a byte is. On a line that doesn't go quiet it
    /// sends nothing, and nothing is asked.
    pub fn ask(&mut self, read: Read) -> Result<(), Noisy> {
        self.give_up();
        let mut dropped = 0;
        while self.port.get() != Ok(None) {
            if dropped == DROPPED_AT_MOST {
                return Err(Noisy);
            }
            dropped += 1;
        }
        for byte in FRAMES[read as usize] {
            self.port.put(byte);
        }
        self.asked = Some(read);
        Ok(())
    }

    /// Takes the bytes that are waiting, as far as the end of the reply. A reply ends at an
    /// exception's length when its second byte is the function asked with its top bit set, and at
    /// the read's own length otherwise. It ends, refused, at a report from the port too, whatever
    /// has come. Once it has ended, whole or not, nothing is asked.
    pub fn poll(&mut self) -> Poll {
        let Some(read) = self.asked else {
            return Poll::Idle;
        };
        while self.len < self.ends_at(read) {
            match self.port.get() {
                Ok(Some(byte)) => {
                    self.got[self.len] = byte;
                    self.len += 1;
                }
                Ok(None) => return Poll::Waiting,
                Err(Damaged) => {
                    self.give_up();
                    return Poll::Refused(Refused::Damaged);
                }
            }
        }
        let result = reply(read, &self.got[..self.len]);
        self.give_up();
        match result {
            Ok(answer) => Poll::Answer(answer),
            Err(refused) => Poll::Refused(refused),
        }
    }

    /// Forgets the read that was asked, and what has come of its reply.
    pub fn give_up(&mut self) {
        self.asked = None;
        self.len = 0;
    }

    fn ends_at(&self, read: Read) -> usize {
        if self.len < 2 {
            2
        } else if self.got[1] == read.function() | 0x80 {
            5
        } else {
            read.reply_len()
        }
    }
}

/// The status page's memory, as words: the partition gives the page itself, written in the order
/// asked, and the tests a copy of it.
pub trait Words {
    fn read(&self, index: usize) -> u32;
    fn write(&mut self, index: usize, value: u32);
}

/// How many words of the page are used.
pub const WORDS: usize = 4;
const COUNT: usize = 0;
const HEARD: usize = 1;
const TANK: usize = 2;
const PUMP: usize = 3;

/// What the pump side last learned from the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Status {
    /// The controller has not answered: a page of zeros says this.
    Silent,
    Heard {
        tank_millimetres: u16,
        pump_running: bool,
    },
}

impl Status {
    const fn words(self) -> [u32; 3] {
        match self {
            Status::Silent => [0, 0, 0],
            Status::Heard {
                tank_millimetres,
                pump_running,
            } => [1, tank_millimetres as u32, pump_running as u32],
        }
    }

    /// The status three words say, if they are a status's words.
    const fn from_words(words: [u32; 3]) -> Option<Status> {
        match words {
            [0, 0, 0] => Some(Status::Silent),
            [1, tank, pump] if tank <= u16::MAX as u32 && pump <= 1 => Some(Status::Heard {
                tank_millimetres: tank as u16,
                pump_running: pump == 1,
            }),
            _ => None,
        }
    }
}

/// Writes `status` to the page: the count made odd, the status, then the count made even. The
/// count is never what it was before, until it has gone all the way round.
pub fn publish(words: &mut impl Words, status: Status) {
    let odd = words.read(COUNT) | 1;
    words.write(COUNT, odd);
    let [heard, tank, pump] = status.words();
    words.write(HEARD, heard);
    words.write(TANK, tank);
    words.write(PUMP, pump);
    words.write(COUNT, odd.wrapping_add(1));
}

/// A status read whole, and the page's count when it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    /// Two readings with the same count are of the same [`publish`].
    pub count: u32,
    pub status: Status,
}

/// Why the page gave no status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotWhole {
    /// A write is under way, or one stopped part way.
    HalfWritten,
    /// A write began while this read.
    Changed,
    /// The page's words are not a status's.
    Garbage,
}

/// Reads the page: its count, the status, and its count again.
pub fn seen(words: &impl Words) -> Result<Seen, NotWhole> {
    let count = words.read(COUNT);
    if count & 1 == 1 {
        return Err(NotWhole::HalfWritten);
    }
    let status = [words.read(HEARD), words.read(TANK), words.read(PUMP)];
    if words.read(COUNT) != count {
        return Err(NotWhole::Changed);
    }
    match Status::from_words(status) {
        Some(status) => Ok(Seen { count, status }),
        None => Err(NotWhole::Garbage),
    }
}

/// Time as the pump side has it: a count of ticks. The partition gives a timer no other partition
/// holds.
pub trait Clock {
    fn now(&mut self) -> u64;
}

/// What a [`Watch::turn`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// A read went out.
    Asked(Read),
    /// The reply is not all here, and there is patience left.
    Waiting,
    /// A round ended, and this went on the page.
    Published(Status),
}

/// The pump side's work, a turn at a time: the line, the clock, how many ticks it waits for a
/// reply, when it last asked, and the tank's level as this round heard it.
pub struct Watch<P, C> {
    line: Line<P>,
    clock: C,
    patience: u64,
    asked_at: u64,
    tank_millimetres: u16,
}

impl<P: Port, C: Clock> Watch<P, C> {
    pub const fn new(port: P, clock: C, patience: u64) -> Self {
        Watch {
            line: Line::new(port),
            clock,
            patience,
            asked_at: 0,
            tank_millimetres: 0,
        }
    }

    /// One turn. It reads the clock once, takes what has come in, and then does one thing: asks
    /// the next read, waits, or ends the round by writing the page. The pump is asked only in the
    /// turn the tank's answer comes, so a `Heard` is one round's two answers.
    pub fn turn(&mut self, page: &mut impl Words) -> Turn {
        let now = self.clock.now();
        match self.line.poll() {
            Poll::Idle => self.ask(Read::TankLevel, now, page),
            Poll::Waiting => match now.checked_sub(self.asked_at) {
                Some(waited) if waited < self.patience => Turn::Waiting,
                // Patience has run out, or the clock has gone back and is not believed.
                _ => {
                    self.line.give_up();
                    Self::end(page, Status::Silent)
                }
            },
            Poll::Answer(Answer::TankLevel { millimetres }) => {
                self.tank_millimetres = millimetres;
                self.ask(Read::PumpRunning, now, page)
            }
            Poll::Answer(Answer::PumpRunning(pump_running)) => Self::end(
                page,
                Status::Heard {
                    tank_millimetres: self.tank_millimetres,
                    pump_running,
                },
            ),
            Poll::Refused(_) => Self::end(page, Status::Silent),
        }
    }

    fn ask(&mut self, read: Read, now: u64, page: &mut impl Words) -> Turn {
        match self.line.ask(read) {
            Ok(()) => {
                self.asked_at = now;
                Turn::Asked(read)
            }
            Err(Noisy) => Self::end(page, Status::Silent),
        }
    }

    fn end(page: &mut impl Words, status: Status) -> Turn {
        publish(page, status);
        Turn::Published(status)
    }
}

/// A copy of the page that takes only its first `left` writes: a writer stopped part way. The
/// tests and Kani's harnesses share it.
#[cfg(any(test, kani))]
struct Cut {
    words: [u32; WORDS],
    left: usize,
}

#[cfg(any(test, kani))]
impl Words for Cut {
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

/// How many writes one [`publish`] makes.
#[cfg(any(test, kani))]
const WRITES: usize = 5;

/// The page after each write of `first` and then `second`, from `start`: 0 is `start`, [`WRITES`]
/// is `first` whole, and twice that is `second` whole.
#[cfg(any(test, kani))]
fn pages(start: [u32; WORDS], first: Status, second: Status) -> [[u32; WORDS]; 2 * WRITES + 1] {
    let mut out = [start; 2 * WRITES + 1];
    let mut writes = 0;
    while writes <= 2 * WRITES {
        let mut cut = Cut {
            words: start,
            left: writes,
        };
        publish(&mut cut, first);
        if writes >= WRITES {
            publish(&mut cut, second);
        }
        out[writes] = cut.words;
        writes += 1;
    }
    out
}

/// The frames on the list, written out by hand from the specification's fields, with each CRC
/// worked out apart from [`crc16`] (a Python script of the guide's procedure, 2026-12-25). The
/// tests and Kani's harnesses hold what is sent to these.
#[cfg(any(test, kani))]
const LISTED: [[u8; 8]; 2] = [
    [0x01, 0x04, 0x00, 0x00, 0x00, 0x01, 0x31, 0xCA],
    [0x01, 0x02, 0x00, 0x00, 0x00, 0x01, 0xB9, 0xCA],
];

/// Kani's harnesses.
#[cfg(kani)]
mod proofs {
    use super::*;
    use core::cell::Cell;

    /// A port that gives any bytes, or none, or a report, and keeps what is sent to it and
    /// whether it made a report.
    struct AnyPort {
        sent: [u8; 8],
        count: usize,
        reported: bool,
    }

    impl Port for AnyPort {
        fn put(&mut self, byte: u8) {
            assert!(self.count < 8);
            self.sent[self.count] = byte;
            self.count += 1;
        }
        fn get(&mut self) -> Result<Option<u8>, Damaged> {
            if kani::any() {
                self.reported = true;
                Err(Damaged)
            } else {
                Ok(kani::any())
            }
        }
    }

    /// A line in any state, reachable or not, that keeps its one invariant: the reply so far fits.
    fn any_line() -> Line<AnyPort> {
        let line = Line {
            port: AnyPort {
                sent: [0; 8],
                count: 0,
                reported: false,
            },
            asked: if kani::any() { Some(kani::any()) } else { None },
            got: kani::any(),
            len: kani::any(),
        };
        kani::assume(line.len <= LONGEST);
        line
    }

    /// One call on a line in any state, with any bytes coming in, sends nothing or one frame on
    /// the list, whole, and leaves the reply so far fitting. So every sequence of calls sends only
    /// those frames. A poll in which the port made a report ends refused for that, with nothing
    /// asked and nothing kept, and no other poll ends so. The longest loop is `ask`'s, which
    /// drops up to 16 bytes and then finds one more.
    #[kani::proof]
    #[kani::unwind(19)]
    fn only_a_listed_read_goes_out() {
        let mut line = any_line();
        let call: u8 = kani::any();
        match call {
            0 => {
                let read: Read = kani::any();
                let asked = line.ask(read);
                kani::cover!(asked.is_ok());
                kani::cover!(asked.is_err());
                if asked.is_ok() {
                    assert!(line.port.count == 8);
                    assert!(line.port.sent == LISTED[read as usize]);
                } else {
                    assert!(line.port.count == 0);
                }
            }
            1 => {
                let poll = line.poll();
                kani::cover!(matches!(poll, Poll::Answer(Answer::TankLevel { .. })));
                kani::cover!(matches!(poll, Poll::Answer(Answer::PumpRunning(true))));
                kani::cover!(matches!(poll, Poll::Refused(Refused::Exception(_))));
                kani::cover!(matches!(poll, Poll::Waiting));
                kani::cover!(poll == Poll::Refused(Refused::Damaged));
                assert!(line.port.count == 0);
                assert!(line.port.reported == (poll == Poll::Refused(Refused::Damaged)));
                if line.port.reported {
                    assert!(line.asked.is_none() && line.len == 0);
                }
            }
            _ => {
                line.give_up();
                assert!(line.port.count == 0);
            }
        }
        assert!(line.len <= LONGEST);
    }

    /// A clock that says anything.
    struct AnyClock;

    impl Clock for AnyClock {
        fn now(&mut self) -> u64 {
            kani::any()
        }
    }

    /// One turn of a watch in any state, reachable or not, with any clock, any bytes coming in and
    /// anything on the page. It sends nothing or one frame on the list. If it says it asked, that
    /// frame went out and the page is as it was; the pump is asked only on the tank's answer, and
    /// the watch then holds the level in that answer. If it says it waited, nothing went out, the
    /// page is as it was, and the read it waits for is still asked. If it says it published, the
    /// page reads whole as that status with a new count, and a `Heard` came of the pump's read,
    /// with what that reply says of the pump and the tank's level the watch held, in a turn in
    /// which the port made no report.
    #[kani::proof]
    #[kani::unwind(19)]
    fn a_turn_asks_waits_or_ends_the_round() {
        let mut watch = Watch {
            line: any_line(),
            clock: AnyClock,
            patience: kani::any(),
            asked_at: kani::any(),
            tank_millimetres: kani::any(),
        };
        let before: [u32; WORDS] = kani::any();
        let mut page = Cut {
            words: before,
            left: WRITES,
        };
        let asked = watch.line.asked;
        let tank = watch.tank_millimetres;

        let turn = watch.turn(&mut page);
        kani::cover!(turn == Turn::Asked(Read::TankLevel));
        kani::cover!(turn == Turn::Asked(Read::PumpRunning));
        kani::cover!(turn == Turn::Waiting);
        kani::cover!(turn == Turn::Published(Status::Silent));
        kani::cover!(matches!(turn, Turn::Published(Status::Heard { .. })));
        match turn {
            Turn::Asked(read) => {
                assert!(watch.line.port.count == 8);
                assert!(watch.line.port.sent == LISTED[read as usize]);
                assert!(page.words == before);
                if read == Read::PumpRunning {
                    // The reply's bytes are still where the line took them.
                    let [.., high, low, _, _] = watch.line.got;
                    assert!(asked == Some(Read::TankLevel));
                    assert!(watch.tank_millimetres == u16::from_be_bytes([high, low]));
                }
            }
            Turn::Waiting => {
                assert!(watch.line.port.count == 0);
                assert!(page.words == before);
                assert!(asked.is_some() && watch.line.asked == asked);
            }
            Turn::Published(status) => {
                assert!(watch.line.port.count == 0);
                let now = seen(&page);
                assert!(matches!(now, Ok(Seen { status: s, .. }) if s == status));
                assert!(page.words[COUNT] != before[COUNT]);
                if let Status::Heard {
                    tank_millimetres,
                    pump_running,
                } = status
                {
                    // The pump's reply is still where the line took it: its fourth byte.
                    assert!(asked == Some(Read::PumpRunning));
                    assert!(!watch.line.port.reported);
                    assert!(tank_millimetres == tank);
                    assert!(watch.line.got[3] == pump_running as u8);
                }
            }
        }
        assert!(watch.line.len <= LONGEST);
    }

    /// A reader for whom the writer moves on, by any number of its writes, before each word the
    /// reader takes.
    struct Racing {
        pages: [[u32; WORDS]; 2 * WRITES + 1],
        at: Cell<usize>,
    }

    impl Words for Racing {
        fn read(&self, index: usize) -> u32 {
            let now: usize = kani::any();
            kani::assume(self.at.get() <= now && now <= 2 * WRITES);
            self.at.set(now);
            self.pages[now][index]
        }
        fn write(&mut self, _: usize, _: u32) {
            unreachable!()
        }
    }

    /// The reading of a page with no write under way.
    fn whole(page: [u32; WORDS]) -> Option<Seen> {
        if page[0] & 1 == 1 {
            return None;
        }
        Status::from_words([page[1], page[2], page[3]]).map(|status| Seen {
            count: page[0],
            status,
        })
    }

    /// From a page holding anything, two statuses are written, and a reader reads once while the
    /// writer goes on at any pace. What the reader gets is none, or one of the three whole pages:
    /// the one it began with, the first status, or the second.
    #[kani::proof]
    fn a_reader_gets_a_whole_status_or_none() {
        let (first, second): (Status, Status) = (kani::any(), kani::any());
        let pages = pages(kani::any(), first, second);
        let racing = Racing {
            pages,
            at: Cell::new(0),
        };
        let got = seen(&racing);
        kani::cover!(got == Err(NotWhole::Changed));
        kani::cover!(got == Err(NotWhole::HalfWritten));
        kani::cover!(got.is_ok() && got.ok() == whole(pages[WRITES]));
        kani::cover!(got.is_ok() && got.ok() == whole(pages[2 * WRITES]));
        if let Ok(got) = got {
            assert!(
                Some(got) == whole(pages[0])
                    || Some(got) == whole(pages[WRITES])
                    || Some(got) == whole(pages[2 * WRITES])
            );
        }
    }

    /// A writer stopped after any number of its writes leaves a page that reads as the status it
    /// finished, with a count the page did not have before, or as half-written.
    #[kani::proof]
    fn a_write_cut_anywhere_reads_as_half_written() {
        let (first, second): (Status, Status) = (kani::any(), kani::any());
        let pages = pages(kani::any(), first, second);
        let stopped: usize = kani::any();
        kani::assume(stopped <= 2 * WRITES);
        let got = seen(&Cut {
            words: pages[stopped],
            left: 0,
        });
        if stopped == WRITES {
            assert!(
                matches!(got, Ok(Seen { count, status }) if status == first && count != pages[0][0])
            );
        } else if stopped == 2 * WRITES {
            assert!(matches!(got, Ok(Seen { count, status })
                if status == second && count != pages[WRITES][0] && count != pages[0][0]));
        } else if stopped != 0 {
            assert!(got == Err(NotWhole::HalfWritten));
        }
        kani::cover!(stopped == WRITES && got.is_ok());
        kani::cover!(stopped == 1 && got.is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// The guide's worked example: the frame 02 07 has the CRC 0x1241, sent as 41 12 (6.2.2,
    /// "Example of CRC calculation (frame 02 07)").
    #[test]
    fn the_crc_is_the_guide_s_for_its_own_example() {
        assert_eq!(crc16(&[0x02, 0x07]), 0x1241);
        assert_eq!(crc16(&[0x02, 0x07]).to_le_bytes(), [0x41, 0x12]);
        assert_eq!(crc16(&[]), 0xFFFF);
    }

    /// Each frame is the one written out by hand, and by its fields it is a read: to this unit,
    /// with a function the specification lists as reading (01 to 04), for one value at address 0.
    #[test]
    fn every_frame_is_a_read_on_the_list() {
        assert_eq!(FRAMES, LISTED);
        assert_eq!(Read::ALL.len(), FRAMES.len());
        for (i, read) in Read::ALL.into_iter().enumerate() {
            let frame = read.frame();
            assert_eq!(read as usize, i);
            assert_eq!(frame, LISTED[i]);
            assert_eq!(frame[0], UNIT);
            assert!((0x01..=0x04).contains(&frame[1]), "{read:?}");
            assert_eq!(u16::from_be_bytes([frame[2], frame[3]]), 0, "{read:?}");
            assert_eq!(u16::from_be_bytes([frame[4], frame[5]]), 1, "{read:?}");
            assert_eq!(crc16(&frame[..6]).to_le_bytes(), frame[6..], "{read:?}");
        }
        assert_ne!(LISTED[0], LISTED[1]);
    }

    /// A frame of `body` with its CRC.
    fn framed(body: &[u8]) -> Vec<u8> {
        [body, &crc16(body).to_le_bytes()].concat()
    }

    /// The replies taken, each written out with a CRC worked out apart from `crc16`, as `LISTED`'s
    /// were: the tank at 1234 mm, the pump running, and the pump stopped.
    #[test]
    fn a_whole_reply_is_taken() {
        let tank = [0x01, 0x04, 0x02, 0x04, 0xD2, 0x3B, 0xAD];
        let running = [0x01, 0x02, 0x01, 0x01, 0x60, 0x48];
        let stopped = [0x01, 0x02, 0x01, 0x00, 0xA1, 0x88];
        assert_eq!(
            reply(Read::TankLevel, &tank),
            Ok(Answer::TankLevel { millimetres: 1234 })
        );
        assert_eq!(
            reply(Read::PumpRunning, &running),
            Ok(Answer::PumpRunning(true))
        );
        assert_eq!(
            reply(Read::PumpRunning, &stopped),
            Ok(Answer::PumpRunning(false))
        );
        assert_eq!(framed(&tank[..5]), tank);
        assert_eq!(
            reply(Read::TankLevel, &framed(&[1, 4, 2, 0xFF, 0xFF])),
            Ok(Answer::TankLevel { millimetres: 65535 })
        );
    }

    /// Each thing `reply` wants, missing from a reply that has the rest, with its CRC made right
    /// again where the CRC is not what is missing.
    #[test]
    fn a_reply_is_refused_for_each_thing_wrong_with_it() {
        use Read::{PumpRunning, TankLevel};
        let cases: [(Read, Vec<u8>, Refused); 18] = [
            (TankLevel, vec![], Refused::Length),
            (TankLevel, vec![0x31], Refused::Length),
            (TankLevel, framed(&[1, 4]), Refused::Length),
            // Too short to be any frame, so its unit is not looked at.
            (TankLevel, framed(&[2, 4]), Refused::Length),
            (
                TankLevel,
                vec![1, 4, 2, 0x04, 0xD2, 0x3B, 0xAC],
                Refused::Crc,
            ),
            (
                TankLevel,
                vec![1, 4, 2, 0x04, 0xD3, 0x3B, 0xAD],
                Refused::Crc,
            ),
            (
                TankLevel,
                vec![1, 4, 2, 0x04, 0xD2, 0xAD, 0x3B],
                Refused::Crc,
            ),
            (TankLevel, framed(&[2, 4, 2, 0x04, 0xD2]), Refused::Unit),
            (TankLevel, framed(&[1, 0x84, 2]), Refused::Exception(2)),
            (PumpRunning, framed(&[1, 0x82, 3]), Refused::Exception(3)),
            (TankLevel, framed(&[1, 0x84, 2, 0]), Refused::Length),
            (TankLevel, framed(&[1, 0x82, 2]), Refused::Function),
            (TankLevel, framed(&[1, 2, 1, 1]), Refused::Function),
            (
                PumpRunning,
                framed(&[1, 4, 2, 0x04, 0xD2]),
                Refused::Function,
            ),
            (
                TankLevel,
                framed(&[1, 4, 2, 0x04, 0xD2, 0]),
                Refused::Length,
            ),
            (TankLevel, framed(&[1, 4, 4, 0x04, 0xD2]), Refused::Count),
            (PumpRunning, framed(&[1, 2, 2, 1]), Refused::Count),
            (PumpRunning, framed(&[1, 2, 1, 3]), Refused::Value),
        ];
        for (read, bytes, refused) in cases {
            assert_eq!(reply(read, &bytes), Err(refused), "{read:?} {bytes:02x?}");
        }
        assert_eq!(
            reply(PumpRunning, &framed(&[1, 2, 1, 0x80])),
            Err(Refused::Value)
        );
    }

    /// A port with the bytes still to come in, and what was sent. It makes one report, after
    /// `report_after` more bytes have been taken, if that is set.
    #[derive(Default)]
    struct Tape {
        coming: VecDeque<u8>,
        sent: Vec<u8>,
        report_after: Option<usize>,
    }

    impl Port for Tape {
        fn put(&mut self, byte: u8) {
            self.sent.push(byte);
        }
        fn get(&mut self) -> Result<Option<u8>, Damaged> {
            if self.report_after == Some(0) {
                self.report_after = None;
                return Err(Damaged);
            }
            let byte = self.coming.pop_front();
            if let (Some(_), Some(left)) = (byte, &mut self.report_after) {
                *left -= 1;
            }
            Ok(byte)
        }
    }

    /// A round on the line: each read is asked, its frame goes out, and its reply is taken once it
    /// is all there, however it arrives, a byte at a time or at once.
    #[test]
    fn a_read_is_asked_and_its_reply_taken_as_it_comes() {
        let mut line = Line::new(Tape::default());
        assert_eq!(line.poll(), Poll::Idle);
        assert!(line.port.sent.is_empty());

        assert_eq!(line.ask(Read::TankLevel), Ok(()));
        assert_eq!(line.port.sent, LISTED[0]);
        assert_eq!(line.poll(), Poll::Waiting);
        for byte in [0x01, 0x04, 0x02, 0x04, 0xD2, 0x3B] {
            line.port.coming.push_back(byte);
            assert_eq!(line.poll(), Poll::Waiting);
        }
        line.port.coming.push_back(0xAD);
        assert_eq!(
            line.poll(),
            Poll::Answer(Answer::TankLevel { millimetres: 1234 })
        );
        assert_eq!(line.poll(), Poll::Idle);

        assert_eq!(line.ask(Read::PumpRunning), Ok(()));
        assert_eq!(line.port.sent[8..], LISTED[1]);
        line.port
            .coming
            .extend([0x01, 0x02, 0x01, 0x01, 0x60, 0x48]);
        assert_eq!(line.poll(), Poll::Answer(Answer::PumpRunning(true)));
        assert_eq!(line.port.sent.len(), 16);
    }

    /// An exception ends at its own length, and anything else at the read's: a register's reply
    /// to a read of the pump is cut at the pump's six bytes, where its CRC is not. What comes after
    /// either is left on the line, and `ask` drops it before it sends.
    #[test]
    fn a_reply_ends_at_its_length_and_what_is_left_is_dropped() {
        let mut line = Line::new(Tape::default());
        line.ask(Read::TankLevel).unwrap();
        line.port.coming.extend(framed(&[1, 0x84, 2]));
        line.port.coming.extend([0xEE, 0xEE]);
        assert_eq!(line.poll(), Poll::Refused(Refused::Exception(2)));
        assert_eq!(line.port.coming.len(), 2);

        line.ask(Read::PumpRunning).unwrap();
        assert_eq!(line.port.coming.len(), 0);
        line.port.coming.extend(framed(&[1, 4, 2, 0x04, 0xD2]));
        assert_eq!(line.poll(), Poll::Refused(Refused::Crc));
        assert_eq!(line.port.coming.len(), 1);
        assert_eq!(line.poll(), Poll::Idle);
        assert_eq!(line.port.coming.len(), 1);
    }

    /// A read given up takes nothing more, and a reply to it that comes late is dropped by the
    /// next `ask` when it is already waiting.
    #[test]
    fn a_read_given_up_is_forgotten() {
        let mut line = Line::new(Tape::default());
        line.ask(Read::TankLevel).unwrap();
        line.port.coming.extend([0x01, 0x04, 0x02]);
        assert_eq!(line.poll(), Poll::Waiting);
        line.give_up();
        assert_eq!(line.poll(), Poll::Idle);
        line.port.coming.extend([0x04, 0xD2, 0x3B, 0xAD]);
        assert_eq!(line.poll(), Poll::Idle);
        assert_eq!(line.port.coming.len(), 4);

        line.ask(Read::PumpRunning).unwrap();
        assert_eq!(line.port.coming.len(), 0);
        line.port
            .coming
            .extend([0x01, 0x02, 0x01, 0x00, 0xA1, 0x88]);
        assert_eq!(line.poll(), Poll::Answer(Answer::PumpRunning(false)));
    }

    /// A whole, good reply is waiting, and the port makes its report before the reply's first
    /// byte, or after any of its first six: the reply is refused for that, nothing is asked any
    /// more, and the bytes not yet taken are left for the next `ask` to drop. A report that comes
    /// only after the reply's last byte is not looked for, and the next `ask` drops it.
    #[test]
    fn a_reply_the_port_reports_on_is_refused_wherever_the_report_falls() {
        let reply = framed(&[1, 4, 2, 0x04, 0xD2]);
        for taken in 0..reply.len() {
            let mut line = Line::new(Tape::default());
            line.ask(Read::TankLevel).unwrap();
            line.port.coming.extend(&reply);
            line.port.report_after = Some(taken);
            assert_eq!(line.poll(), Poll::Refused(Refused::Damaged), "{taken}");
            assert_eq!(line.port.coming.len(), reply.len() - taken);
            assert_eq!(line.poll(), Poll::Idle);
            assert_eq!(line.port.coming.len(), reply.len() - taken);

            assert_eq!(line.ask(Read::PumpRunning), Ok(()));
            assert!(line.port.coming.is_empty());
            line.port.coming.extend(framed(&[1, 2, 1, 1]));
            assert_eq!(line.poll(), Poll::Answer(Answer::PumpRunning(true)));
        }

        let mut line = Line::new(Tape::default());
        line.ask(Read::TankLevel).unwrap();
        line.port.coming.extend(&reply);
        line.port.report_after = Some(reply.len());
        assert_eq!(
            line.poll(),
            Poll::Answer(Answer::TankLevel { millimetres: 1234 })
        );
        assert_eq!(line.port.report_after, Some(0));
        assert_eq!(line.ask(Read::PumpRunning), Ok(()));
        assert_eq!(line.port.report_after, None);
        assert_eq!(line.poll(), Poll::Waiting);
    }

    /// A report among what `ask` drops counts as one byte dropped: with fifteen bytes it is the
    /// sixteenth and the read goes out, and with sixteen it is one too many.
    #[test]
    fn a_report_is_dropped_as_a_byte_is() {
        for after in [0, 7, DROPPED_AT_MOST - 1] {
            let mut line = Line::new(Tape::default());
            line.port.coming.extend([0xEE; DROPPED_AT_MOST - 1]);
            line.port.report_after = Some(after);
            assert_eq!(line.ask(Read::TankLevel), Ok(()), "{after}");
            assert_eq!(line.port.sent, LISTED[0]);
            assert_eq!(line.port.report_after, None);
            assert!(line.port.coming.is_empty());
        }
        for after in [0, 7, DROPPED_AT_MOST] {
            let mut line = Line::new(Tape::default());
            line.port.coming.extend([0xEE; DROPPED_AT_MOST]);
            line.port.report_after = Some(after);
            assert_eq!(line.ask(Read::TankLevel), Err(Noisy), "{after}");
            assert!(line.port.sent.is_empty());
        }
    }

    /// `ask` drops as many as `DROPPED_AT_MOST` waiting bytes and sends; with one more waiting it
    /// sends nothing, and asks nothing.
    #[test]
    fn a_line_that_stays_noisy_is_not_asked() {
        let mut line = Line::new(Tape::default());
        line.port.coming.extend([0xEE; DROPPED_AT_MOST]);
        assert_eq!(line.ask(Read::TankLevel), Ok(()));
        assert_eq!(line.port.sent, LISTED[0]);

        let mut line = Line::new(Tape::default());
        line.ask(Read::PumpRunning).unwrap();
        line.port.coming.extend([0xEE; DROPPED_AT_MOST + 1]);
        assert_eq!(line.ask(Read::TankLevel), Err(Noisy));
        assert_eq!(line.port.sent, LISTED[1]);
        assert_eq!(line.poll(), Poll::Idle);
    }

    const HIGH: Status = Status::Heard {
        tank_millimetres: 2500,
        pump_running: false,
    };
    const LOW: Status = Status::Heard {
        tank_millimetres: 900,
        pump_running: true,
    };

    fn page(words: [u32; WORDS]) -> Cut {
        Cut { words, left: 0 }
    }

    /// A page of zeros reads as silent; each status written reads back, with a count that goes up
    /// by two; and the same status written again still changes the count.
    #[test]
    fn a_status_written_reads_back_with_a_new_count() {
        let mut page = Cut {
            words: [0; WORDS],
            left: usize::MAX,
        };
        let silent = Seen {
            count: 0,
            status: Status::Silent,
        };
        assert_eq!(seen(&page), Ok(silent));
        let mut count = 0;
        for status in [HIGH, LOW, LOW, Status::Silent, HIGH] {
            publish(&mut page, status);
            count += 2;
            assert_eq!(seen(&page), Ok(Seen { count, status }));
        }
        assert_eq!(page.words, [10, 1, 2500, 0]);

        page.words[0] = u32::MAX - 1;
        publish(&mut page, LOW);
        let wrapped = Seen {
            count: 0,
            status: LOW,
        };
        assert_eq!(seen(&page), Ok(wrapped));
    }

    /// A write cut after each of its writes: before the first and after the last the page reads
    /// whole, and anywhere between it reads as half-written, from a page of zeros and from one
    /// that held a status. A write over a half-written page finishes it.
    #[test]
    fn a_write_cut_at_each_point_reads_as_half_written() {
        for start in [[0; WORDS], [6, 1, 2500, 0]] {
            let before = seen(&page(start)).unwrap();
            let pages = pages(start, LOW, HIGH);
            for (writes, words) in pages.into_iter().enumerate() {
                let got = seen(&page(words));
                let whole = |count, status| Ok(Seen { count, status });
                match writes {
                    0 => assert_eq!(got, Ok(before)),
                    5 => assert_eq!(got, whole(before.count + 2, LOW)),
                    10 => assert_eq!(got, whole(before.count + 4, HIGH)),
                    _ => assert_eq!(got, Err(NotWhole::HalfWritten), "after {writes} writes"),
                }
            }
            assert_ne!(pages[4], pages[5]);
            assert_ne!(pages[1], pages[0]);

            let mut half = Cut {
                words: pages[3],
                left: usize::MAX,
            };
            publish(&mut half, HIGH);
            assert_eq!(seen(&half), whole_of(before.count + 2, HIGH));
        }
    }

    fn whole_of(count: u32, status: Status) -> Result<Seen, NotWhole> {
        Ok(Seen { count, status })
    }

    /// A reader for whom the page is at `at[n]` writes when it takes its nth word.
    struct Paced {
        pages: [[u32; WORDS]; 2 * WRITES + 1],
        at: [usize; 5],
        reads: std::cell::Cell<usize>,
    }

    impl Words for Paced {
        fn read(&self, index: usize) -> u32 {
            let n = self.reads.get();
            self.reads.set(n + 1);
            self.pages[self.at[n]][index]
        }
        fn write(&mut self, _: usize, _: u32) {
            unreachable!()
        }
    }

    /// Every pace a writer can keep against one reader, through two writes: the reader takes five
    /// words, and before each the writer has made no fewer writes than before the last. The reader
    /// gets a status only when no write came between its first word and its last, and then it is
    /// the whole status of that moment; each of the three whole pages is read at some pace, and
    /// each way of getting none is met.
    #[test]
    fn a_reader_gets_a_whole_status_or_none_at_every_pace() {
        let pages = pages([6, 1, 2500, 0], LOW, Status::Silent);
        let whole = [
            (0, whole_of(6, HIGH)),
            (5, whole_of(8, LOW)),
            (10, whole_of(10, Status::Silent)),
        ];
        let (mut paces, mut met) = (0, std::collections::BTreeSet::new());
        let mut at = [0; 5];
        loop {
            let got = seen(&Paced {
                pages,
                at,
                reads: Default::default(),
            });
            let still = whole.iter().find(|(writes, _)| at == [*writes; 5]);
            match still {
                Some((_, status)) => assert_eq!(got, *status, "{at:?}"),
                None => assert!(got.is_err(), "{at:?} {got:?}"),
            }
            met.insert(format!("{got:?}"));
            paces += 1;
            // The next pace, in order: the last place that can go up does, and those after it
            // start from there.
            let Some(i) = at.iter().rposition(|&writes| writes < 2 * WRITES) else {
                break;
            };
            let next = at[i] + 1;
            at[i..].fill(next);
        }
        // Five places, each from 0 to 10 and none below the one before: 15 choose 5.
        assert_eq!(paces, 3003);
        assert_eq!(met.len(), 5, "{met:?}");
    }

    /// Words that are no status's are refused: each word out of its range, and a silent page with
    /// a level or a pump left in it.
    #[test]
    fn words_that_are_no_status_are_refused() {
        for words in [
            [0, 2, 0, 0],
            [0, 1, 65536, 0],
            [0, 1, 0, 2],
            [0, 0, 1, 0],
            [0, 0, 0, 1],
        ] {
            assert_eq!(seen(&page(words)), Err(NotWhole::Garbage), "{words:?}");
        }
        assert_eq!(
            seen(&page([0, 1, 65535, 1])).unwrap().status,
            Status::Heard {
                tank_millimetres: 65535,
                pump_running: true
            }
        );
        for status in [HIGH, LOW, Status::Silent] {
            assert_eq!(Status::from_words(status.words()), Some(status));
        }
    }

    /// A clock the test sets by hand.
    struct Hand(u64);

    impl Clock for Hand {
        fn now(&mut self) -> u64 {
            self.0
        }
    }

    /// A watch at tick 100 with a patience of ten ticks, and an empty page that takes every
    /// write.
    fn watch() -> (Watch<Tape, Hand>, Cut) {
        let page = Cut {
            words: [0; WORDS],
            left: usize::MAX,
        };
        (Watch::new(Tape::default(), Hand(100), 10), page)
    }

    fn feed(watch: &mut Watch<Tape, Hand>, body: &[u8]) {
        watch.line.port.coming.extend(framed(body));
    }

    fn says(page: &Cut) -> (u32, Status) {
        let seen = seen(page).unwrap();
        (seen.count, seen.status)
    }

    /// Two rounds: the tank is asked, then the pump in the turn the tank's answer comes, and the
    /// page gets the two answers once the pump's has come. Until then the page is as it was.
    #[test]
    fn a_round_puts_what_it_heard_on_the_page() {
        let (mut watch, mut page) = watch();
        assert_eq!(watch.turn(&mut page), Turn::Asked(Read::TankLevel));
        assert_eq!(watch.line.port.sent, LISTED[0]);
        assert_eq!(watch.turn(&mut page), Turn::Waiting);
        feed(&mut watch, &[1, 4, 2, 0x04, 0xD2]);
        assert_eq!(watch.turn(&mut page), Turn::Asked(Read::PumpRunning));
        assert_eq!(watch.line.port.sent[8..], LISTED[1]);
        assert_eq!(watch.turn(&mut page), Turn::Waiting);
        assert_eq!(says(&page), (0, Status::Silent));
        feed(&mut watch, &[1, 2, 1, 1]);
        let heard = Status::Heard {
            tank_millimetres: 1234,
            pump_running: true,
        };
        assert_eq!(watch.turn(&mut page), Turn::Published(heard));
        assert_eq!(says(&page), (2, heard));

        assert_eq!(watch.turn(&mut page), Turn::Asked(Read::TankLevel));
        feed(&mut watch, &[1, 4, 2, 0x03, 0x84]);
        assert_eq!(watch.turn(&mut page), Turn::Asked(Read::PumpRunning));
        feed(&mut watch, &[1, 2, 1, 0]);
        let heard = Status::Heard {
            tank_millimetres: 900,
            pump_running: false,
        };
        assert_eq!(watch.turn(&mut page), Turn::Published(heard));
        assert_eq!(says(&page), (4, heard));
        assert_eq!(watch.line.port.sent.len(), 4 * 8);
    }

    /// The watch waits ten ticks for each read, counted from when that read was asked: at the
    /// ninth it still waits, and at the tenth the round ends silent. A reply that comes after is
    /// dropped when the next round asks.
    #[test]
    fn patience_runs_out_at_its_last_tick_and_not_before() {
        let (mut watch, mut page) = watch();
        assert_eq!(watch.turn(&mut page), Turn::Asked(Read::TankLevel));
        watch.clock.0 = 109;
        assert_eq!(watch.turn(&mut page), Turn::Waiting);
        watch.clock.0 = 110;
        assert_eq!(watch.turn(&mut page), Turn::Published(Status::Silent));
        assert_eq!(says(&page), (2, Status::Silent));

        feed(&mut watch, &[1, 4, 2, 0x04, 0xD2]);
        watch.clock.0 = 200;
        assert_eq!(watch.turn(&mut page), Turn::Asked(Read::TankLevel));
        assert_eq!(watch.turn(&mut page), Turn::Waiting);

        // The pump's read has ten ticks of its own, from the tick the tank's answer came.
        feed(&mut watch, &[1, 4, 2, 0x04, 0xD2]);
        watch.clock.0 = 209;
        assert_eq!(watch.turn(&mut page), Turn::Asked(Read::PumpRunning));
        watch.clock.0 = 218;
        assert_eq!(watch.turn(&mut page), Turn::Waiting);
        watch.clock.0 = 219;
        assert_eq!(watch.turn(&mut page), Turn::Published(Status::Silent));
        assert_eq!(says(&page), (4, Status::Silent));
    }

    /// A clock that reads earlier than when the read was asked is not believed, and the round
    /// ends silent. One that stands still is waited on.
    #[test]
    fn a_clock_that_goes_back_ends_the_round() {
        let (mut watch, mut page) = watch();
        assert_eq!(watch.turn(&mut page), Turn::Asked(Read::TankLevel));
        assert_eq!(watch.turn(&mut page), Turn::Waiting);
        watch.clock.0 = 99;
        assert_eq!(watch.turn(&mut page), Turn::Published(Status::Silent));
        assert_eq!(watch.turn(&mut page), Turn::Asked(Read::TankLevel));
        assert_eq!(watch.line.port.sent.len(), 2 * 8);
    }

    /// Each way a round fails puts silent on the page, over a level heard before, and the next
    /// turn asks for the tank again: a reply with a wrong CRC, an exception, a pump's reply that
    /// is neither on nor off, and a line that stays noisy, on which nothing is sent.
    #[test]
    fn a_round_that_fails_says_silent() {
        let good_tank = framed(&[1, 4, 2, 0x04, 0xD2]);
        let mut bad_crc = good_tank.clone();
        bad_crc[6] ^= 1;
        let fails: [(&[u8], &[u8]); 4] = [
            (&bad_crc, &[]),
            (&framed(&[1, 0x84, 2]), &[]),
            (&good_tank, &framed(&[1, 2, 1, 2])),
            (&good_tank, &framed(&[1, 0x82, 2])),
        ];
        for (tank, pump) in fails {
            let (mut watch, mut page) = watch();
            publish(&mut page, HIGH);
            assert_eq!(watch.turn(&mut page), Turn::Asked(Read::TankLevel));
            watch.line.port.coming.extend(tank);
            let mut turn = watch.turn(&mut page);
            if turn == Turn::Asked(Read::PumpRunning) {
                watch.line.port.coming.extend(pump);
                turn = watch.turn(&mut page);
            }
            assert_eq!(turn, Turn::Published(Status::Silent), "{tank:02x?}");
            assert_eq!(says(&page), (4, Status::Silent));
            assert_eq!(watch.turn(&mut page), Turn::Asked(Read::TankLevel));
        }

        let (mut watch, mut page) = watch();
        publish(&mut page, HIGH);
        watch.line.port.coming.extend([0xEE; DROPPED_AT_MOST + 1]);
        assert_eq!(watch.turn(&mut page), Turn::Published(Status::Silent));
        assert_eq!(says(&page), (4, Status::Silent));
        assert!(watch.line.port.sent.is_empty());
    }

    /// Good replies, and the port reports on one of them: the round says silent, whichever reply
    /// it was and wherever in it, and the next round begins.
    #[test]
    fn a_round_the_port_reports_on_says_silent() {
        for at_the_pump in [false, true] {
            for taken in 0..6 {
                let (mut watch, mut page) = watch();
                publish(&mut page, HIGH);
                assert_eq!(watch.turn(&mut page), Turn::Asked(Read::TankLevel));
                feed(&mut watch, &[1, 4, 2, 0x04, 0xD2]);
                if at_the_pump {
                    assert_eq!(watch.turn(&mut page), Turn::Asked(Read::PumpRunning));
                    feed(&mut watch, &[1, 2, 1, 1]);
                }
                watch.line.port.report_after = Some(taken);
                assert_eq!(
                    watch.turn(&mut page),
                    Turn::Published(Status::Silent),
                    "{at_the_pump} {taken}"
                );
                assert_eq!(says(&page), (4, Status::Silent));
                assert_eq!(watch.turn(&mut page), Turn::Asked(Read::TankLevel));
            }
        }
    }

    /// A tank's level from a round that failed at the pump is not what the next round says.
    #[test]
    fn a_level_from_a_failed_round_is_not_carried() {
        let (mut watch, mut page) = watch();
        watch.turn(&mut page);
        feed(&mut watch, &[1, 4, 2, 0x04, 0xD2]);
        watch.turn(&mut page);
        feed(&mut watch, &[1, 0x82, 2]);
        assert_eq!(watch.turn(&mut page), Turn::Published(Status::Silent));

        watch.turn(&mut page);
        feed(&mut watch, &[1, 4, 2, 0x03, 0x84]);
        watch.turn(&mut page);
        feed(&mut watch, &[1, 2, 1, 1]);
        assert_eq!(watch.turn(&mut page), Turn::Published(LOW));
    }

    /// Kani runs only a function marked `#[kani::proof]`, so a harness that lost its mark would
    /// stop running and nothing would fail. Every function in `proofs` that takes nothing and
    /// gives nothing back has it.
    #[test]
    fn every_harness_in_proofs_is_marked() {
        let (_, proofs) = include_str!("lib.rs").split_once("\nmod proofs {").unwrap();
        let (proofs, _) = proofs.split_once("\n}\n").unwrap();
        let lines: Vec<&str> = proofs.lines().map(str::trim).collect();
        let mut harnesses = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            if let Some(name) = line
                .strip_prefix("fn ")
                .and_then(|l| l.strip_suffix("() {"))
            {
                let marks = &lines[i.saturating_sub(2)..i];
                assert!(marks.contains(&"#[kani::proof]"), "{line}");
                harnesses.push(name);
            }
        }
        assert_eq!(
            harnesses,
            [
                "only_a_listed_read_goes_out",
                "a_turn_asks_waits_or_ends_the_round",
                "a_reader_gets_a_whole_status_or_none",
                "a_write_cut_anywhere_reads_as_half_written"
            ]
        );
    }
}
