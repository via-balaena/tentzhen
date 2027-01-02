//! The load, with pretend boards on one pretend wire. Each board is the stand-in for the ROM's
//! loader ([`crate::rom`]) with a memory of its own, so these say what the brain's end does with
//! a loader that is as the datasheet was read, and nothing of the ROM's own.
//!
//! **The wire.** Every board that is out of reset hears each byte the brain sends, and what the
//! boards say to it goes back as one answer. Where two say a byte in the same place, the wire
//! carries the bits that both have set: a line that rests high and that either can pull low. What
//! a real wire with two senders on it carries is not known, and is not to be found out with bare
//! wires. The wire takes 16 bytes at a time, which is what the board's second serial port holds
//! (`lab/records/2026-12-31-vf2-second-serial-port.toml`).

use std::collections::VecDeque;

use crate::rom::{BLOCK, ROOM, Rom, START, Then};
use crate::{
    ANSWER_WITHIN, BAUD, Ended, FIRST, KNOCKS, Loading, MOST, PIECE, QUIET_FOR, READY_WITHIN, Why,
    Wire,
};

/// How long a turn is, in microseconds, and how many bytes the wire takes in one.
const TURN: u32 = 100;
const HOLDS: usize = 16;

/// What a pretend board does that a sound one doesn't. Its answers are counted from none, and
/// what it says to tell that it is ready is not one of them.
#[derive(Clone, Copy)]
enum Fault {
    None,
    /// It hears nothing until this many bytes have gone by.
    DeafFor(usize),
    /// The last byte of this answer is another byte.
    Echo(usize),
    /// From this answer on it says nothing and does nothing.
    Dies(usize),
    /// Once this write is done, a bit of what it wrote is another.
    Flips(usize),
}

struct Board {
    /// The loader, while the board is out of reset and is not yet running a program.
    rom: Option<Rom>,
    memory: Vec<u8>,
    fault: Fault,
    /// The place of the brain's byte at which it is let out of reset, if it is not from the first.
    wakes: Option<usize>,
    gone_by: usize,
    answers: usize,
    writes: usize,
    dead: bool,
    /// What it did at each command to start, in order.
    then: Vec<Then>,
}

impl Board {
    fn new(room: usize, fault: Fault) -> Self {
        Self {
            rom: None,
            memory: vec![0xee; room],
            fault,
            wakes: None,
            gone_by: 0,
            answers: 0,
            writes: 0,
            dead: false,
            then: Vec::new(),
        }
    }

    /// Let out of reset: what it says.
    fn wake(&mut self) -> Vec<u8> {
        let (rom, ready) = Rom::begin(&mut self.memory);
        self.rom = Some(rom);
        ready.to_vec()
    }

    fn hear(&mut self, byte: u8) -> Vec<u8> {
        self.gone_by += 1;
        let deaf = matches!(self.fault, Fault::DeafFor(bytes) if self.gone_by <= bytes);
        let Some(rom) = self.rom.as_mut().filter(|_| !deaf && !self.dead) else {
            return Vec::new();
        };
        let (says, then) = rom.hear(byte, &mut self.memory);
        let mut says = says.bytes().to_vec();
        if says.is_empty() {
            return says;
        }
        let answer = self.answers;
        self.answers += 1;
        match self.fault {
            Fault::Dies(at) if at == answer => {
                self.dead = true;
                return Vec::new();
            }
            Fault::Echo(at) if at == answer => *says.last_mut().unwrap() ^= 0x01,
            _ => {}
        }
        if says == *b"w" {
            if matches!(self.fault, Fault::Flips(at) if at == self.writes) {
                self.memory[self.writes * PIECE + 5] ^= 0x10;
            }
            self.writes += 1;
        }
        match then {
            Then::Listen => {}
            Then::Start => self.rom = None,
            Then::Again => says.extend(self.wake()),
        }
        if then != Then::Listen {
            self.then.push(then);
        }
        says
    }

    /// Nothing was put into it, and it was not started.
    fn untouched(&self) -> bool {
        self.memory.iter().all(|&byte| byte == 0) && self.then.is_empty()
    }
}

struct Bench {
    boards: Vec<Board>,
    to_brain: VecDeque<u8>,
    /// A byte that nobody said, on the wire when this byte of the brain's is.
    stray: Option<(usize, u8)>,
    /// All that the brain sent, and all that it heard.
    sent: Vec<u8>,
    heard: Vec<u8>,
}

impl Bench {
    /// Boards with these faults, all let out of reset in the same moment.
    fn of(faults: &[Fault]) -> Self {
        let boards = faults.iter().map(|&fault| Board::new(4096, fault));
        let mut bench = Self {
            boards: boards.collect(),
            to_brain: VecDeque::new(),
            stray: None,
            sent: Vec::new(),
            heard: Vec::new(),
        };
        let mut wire = Vec::new();
        for board in &mut bench.boards {
            both(&mut wire, &board.wake());
        }
        bench.to_brain.extend(wire);
        bench
    }

    /// One more sound board, let out of reset when this byte of the brain's is on the wire.
    fn and_one_that_wakes_at(mut self, place: usize) -> Self {
        let mut board = Board::new(4096, Fault::None);
        board.wakes = Some(place);
        self.boards.push(board);
        self
    }

    fn put(&mut self, byte: u8) {
        let place = self.sent.len();
        let mut wire = Vec::new();
        for board in &mut self.boards {
            let says = match board.wakes == Some(place) {
                true => board.wake(),
                false => board.hear(byte),
            };
            both(&mut wire, &says);
        }
        if let Some((_, stray)) = self.stray.filter(|&(at, _)| at == place) {
            both(&mut wire, &[stray]);
        }
        self.sent.push(byte);
        self.to_brain.extend(wire);
    }
}

/// What the wire carries where two say a byte in the same place.
fn both(wire: &mut Vec<u8>, says: &[u8]) {
    for (place, &byte) in says.iter().enumerate() {
        match wire.get_mut(place) {
            Some(there) => *there &= byte,
            None => wire.push(byte),
        }
    }
}

impl Wire for Bench {
    fn take(&mut self) -> Option<u8> {
        let byte = self.to_brain.pop_front()?;
        self.heard.push(byte);
        Some(byte)
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        let count = bytes.len().min(HOLDS);
        for &byte in &bytes[..count] {
            self.put(byte);
        }
        count
    }
}

/// Loads `program` down the bench's wire, and says how it ended and how long that took, in
/// microseconds. The clock starts just short of where its count begins again.
fn timed(program: &[u8], bench: &mut Bench) -> (Ended, u32) {
    let begun = u32::MAX - 1000;
    let mut now = begun;
    let mut loading = Loading::new(program, now).unwrap();
    for _ in 0..1_000_000 {
        if let Some(ended) = loading.turn(now, bench) {
            // Once it has ended it says so again, and sends nothing more.
            let sent = bench.sent.len();
            for later in [0, TURN, READY_WITHIN] {
                assert_eq!(loading.turn(now.wrapping_add(later), bench), Some(ended));
            }
            assert_eq!(bench.sent.len(), sent);
            return (ended, now.wrapping_sub(begun));
        }
        now = now.wrapping_add(TURN);
    }
    panic!("the load never ended");
}

fn load(program: &[u8], bench: &mut Bench) -> Ended {
    timed(program, bench).0
}

/// A program of so many bytes: the smallest block a program for these cores can have, as the
/// datasheet gives it (5.9.5.2, table 504), and after it bytes of which none is zero.
fn program(bytes: usize) -> Vec<u8> {
    let block = [
        0xffff_ded3_u32,
        0x1101_0142,
        0x0000_01ff,
        0x0000_0000,
        0xab12_3579,
    ];
    let block = block.iter().flat_map(|word| word.to_le_bytes());
    let rest = (20..bytes).map(|at| (at % 251) as u8 | 1);
    block.chain(rest).collect()
}

/// How many answers a sound loader gives in a load of so many pieces: to the knock, to each
/// write, to the going back, to each read and to the start.
fn answers(pieces: usize) -> usize {
    3 + 2 * pieces
}

#[test]
fn one_controller_is_loaded_and_then_started() {
    // Long enough that the whole load takes many times the wait for one answer.
    let program = program(4000);
    let mut bench = Bench::of(&[Fault::None]);
    let (ended, took) = timed(&program, &mut bench);
    assert_eq!(ended, Ended::Loaded);
    assert!(took > 2 * ANSWER_WITHIN + QUIET_FOR, "{took}");
    let board = &bench.boards[0];
    assert_eq!(board.memory[..4000], program[..]);
    assert!(board.memory[4000..].iter().all(|&byte| byte == 0));
    assert_eq!(board.then, [Then::Start]);
    // The start is the last thing said to it, after every byte was read back.
    assert_eq!(bench.sent.iter().filter(|&&byte| byte == b'x').count(), 1);
    assert_eq!(bench.sent.last(), Some(&b'x'));
}

/// Written out by hand from the datasheet (5.8.2 and 5.8.3), for a program of 40 bytes: two
/// pieces, the second filled up with zeros.
#[test]
fn the_bytes_on_the_wire_are_the_datasheets() {
    let program = program(40);
    let mut bench = Bench::of(&[Fault::None]);
    assert_eq!(load(&program, &mut bench), Ended::Loaded);

    assert_eq!(BAUD, 1_000_000, "fixed at 1 Mbaud (5.8)");
    let mut sent = vec![0x56, 0xff, 0x8b, 0xe4, b'n', b'w'];
    sent.extend(&program[..32]);
    sent.push(b'w');
    sent.extend(&program[32..]);
    sent.extend([0; 24]);
    sent.extend(b"crrx");
    assert_eq!(bench.sent, sent);

    let mut heard = b"RP2350nwwc".to_vec();
    heard.extend(&program[..32]);
    heard.push(b'r');
    heard.extend(&program[32..]);
    heard.extend([0; 24]);
    heard.extend(b"rx");
    assert_eq!(bench.heard, heard);
}

#[test]
fn with_no_controller_there_nothing_is_sent() {
    let mut bench = Bench::of(&[]);
    assert_eq!(load(&program(40), &mut bench), Ended::Failed(Why::NotReady));
    assert!(bench.sent.is_empty());
}

#[test]
fn a_loader_that_never_answers_is_knocked_at_three_times() {
    let mut bench = Bench::of(&[Fault::DeafFor(usize::MAX)]);
    assert_eq!(load(&program(40), &mut bench), Ended::Failed(Why::NoAnswer));
    let knock = [0x56, 0xff, 0x8b, 0xe4, b'n'];
    assert_eq!(bench.sent, knock.repeat(3));
    assert_eq!(KNOCKS, 3);
}

#[test]
fn a_loader_that_missed_the_first_knock_is_loaded_at_the_second() {
    let program = program(40);
    let mut bench = Bench::of(&[Fault::DeafFor(5)]);
    assert_eq!(load(&program, &mut bench), Ended::Loaded);
    let knock = [0x56, 0xff, 0x8b, 0xe4, b'n'];
    assert_eq!(bench.sent[..10], knock.repeat(2));
    assert_eq!(bench.boards[0].memory[..40], program[..]);
}

#[test]
fn an_answer_that_is_another_byte_ends_it_wherever_it_comes() {
    let program = program(100);
    let commands = b"nwwwwcrrrrx";
    assert_eq!(commands.len(), answers(4));
    for (answer, &sent) in commands.iter().enumerate() {
        let mut bench = Bench::of(&[Fault::Echo(answer)]);
        let came = sent ^ 0x01;
        let ended = load(&program, &mut bench);
        assert_eq!(ended, Ended::Failed(Why::Echo { sent, came }), "{answer}");
        if sent != b'x' {
            assert!(bench.boards[0].then.is_empty(), "{answer}");
        }
    }
}

#[test]
fn a_byte_that_changed_in_the_memory_is_found_when_it_is_read_back() {
    let program = program(100);
    for write in 0..4 {
        let mut bench = Bench::of(&[Fault::Flips(write)]);
        let at = write * PIECE + 5;
        let ended = load(&program, &mut bench);
        assert_eq!(ended, Ended::Failed(Why::Differs { at }), "{write}");
        assert!(bench.boards[0].then.is_empty(), "it is not started");
        assert!(!bench.sent[5 + 4 * 33..].contains(&b'x'));
    }
}

#[test]
fn a_loader_that_falls_silent_ends_it_at_what_it_was_asked() {
    let program = program(100);
    let commands = b"nwwwwcrrrrx";
    for (answer, &command) in commands.iter().enumerate() {
        let mut bench = Bench::of(&[Fault::Dies(answer)]);
        let why = match answer {
            0 => Why::NoAnswer,
            _ => Why::Late(command),
        };
        assert_eq!(load(&program, &mut bench), Ended::Failed(why), "{answer}");
        assert!(bench.boards[0].then.is_empty(), "{answer}");
    }
}

/// A byte that comes while a command is still going out was asked for by nothing, whatever it
/// is: the second's word, or the very byte that the command is to be answered with.
#[test]
fn a_byte_that_comes_while_a_command_is_going_out_ends_it() {
    let program = program(64);
    // The first write is 33 bytes from the sixth, and the wire takes 16 at a time.
    let in_the_write = 5 + 10;
    let mut bench = Bench::of(&[Fault::None]).and_one_that_wakes_at(in_the_write);
    let ended = load(&program, &mut bench);
    assert_eq!(ended, Ended::Failed(Why::Unasked(b'R')));
    assert_eq!(
        bench.sent.len(),
        5 + 16,
        "the rest of the write is not sent"
    );

    let mut bench = Bench::of(&[Fault::None]);
    bench.stray = Some((in_the_write, b'w'));
    let ended = load(&program, &mut bench);
    assert_eq!(ended, Ended::Failed(Why::Unasked(b'w')));
    assert_eq!(bench.sent.len(), 5 + 16);
    assert!(bench.boards[0].then.is_empty());
}

/// What this end can't do. Two loaders let go in the same moment say the same bytes at the same
/// places, and on this wire that is what one says.
#[test]
fn two_that_wake_together_are_not_told_from_one() {
    let program = program(100);
    let mut bench = Bench::of(&[Fault::None, Fault::None]);
    assert_eq!(load(&program, &mut bench), Ended::Loaded);
    for board in &bench.boards {
        assert_eq!(board.memory[..100], program[..]);
        assert_eq!(board.then, [Then::Start]);
    }
}

/// A second loader that is let go later says that it is ready in the middle of the first one's
/// load. Where that falls on bytes of the first's, the wire carries neither. In this program no
/// piece begins with bytes that the second's word leaves as they are.
#[test]
fn one_that_wakes_in_the_middle_of_a_load_ends_it() {
    let program = program(64);
    let mut alone = Bench::of(&[Fault::None]);
    assert_eq!(load(&program, &mut alone), Ended::Loaded);
    let places = alone.sent.len();
    assert_eq!(places, 5 + 2 * 33 + 1 + 2 + 1);
    for place in 0..places {
        let mut bench = Bench::of(&[Fault::None]).and_one_that_wakes_at(place);
        let ended = load(&program, &mut bench);
        assert!(matches!(ended, Ended::Failed(_)), "{place}: {ended:?}");
        assert!(bench.boards[1].untouched(), "{place}");
    }
}

/// Where a piece that is read back begins with zeros, the wire carries zeros whatever the
/// second says over them, and then the load ends well. The second is then still a loader that
/// was given nothing: it has heard no knock.
#[test]
fn one_that_wakes_unheard_is_left_with_nothing_in_it() {
    let mut program = program(70);
    program[32..64].fill(0);
    let mut alone = Bench::of(&[Fault::None]);
    assert_eq!(load(&program, &mut alone), Ended::Loaded);
    let (mut heard, mut unheard) = (0, 0);
    for place in 0..alone.sent.len() {
        let mut bench = Bench::of(&[Fault::None]).and_one_that_wakes_at(place);
        match load(&program, &mut bench) {
            Ended::Loaded => unheard += 1,
            Ended::Failed(_) => heard += 1,
        }
        assert!(bench.boards[1].untouched(), "{place}");
        assert!(bench.boards[1].rom.is_some(), "{place}");
    }
    // Only at the read of the second piece, which is all zeros.
    assert_eq!((heard, unheard), (alone.sent.len() - 1, 1));
}

/// What has no block in it the stand-in doesn't start: it is the loader again, as the ROM of a
/// board with no flash ends up (5.8.3). This end hears that and says so.
#[test]
fn a_loader_that_is_ready_again_after_the_start_ends_it() {
    let mut bench = Bench::of(&[Fault::None]);
    let ended = load(&[0xff; 64], &mut bench);
    assert_eq!(ended, Ended::Failed(Why::NotQuiet(b'R')));
    assert_eq!(bench.boards[0].then, [Then::Again]);
    assert!(bench.boards[0].memory.iter().all(|&byte| byte == 0));
}

#[test]
fn a_program_of_no_size_or_of_too_much_is_not_begun() {
    assert_eq!(Loading::new(&[], 0).err(), Some(Why::Size));
    assert_eq!(Loading::new(&vec![1; MOST + 1], 0).err(), Some(Why::Size));
    assert!(Loading::new(&vec![1; MOST], 0).is_ok());
    assert_eq!(MOST, 520 * 1024);
}

/// The stand-in on a Pico has less room than the ROM's loader, and says nothing of it. Reading
/// back does.
#[test]
fn what_is_past_the_stand_ins_room_reads_back_as_nothing() {
    let mut bench = Bench::of(&[]);
    bench.boards.push(Board::new(64, Fault::None));
    let ready = bench.boards[0].wake();
    bench.to_brain.extend(ready);
    let ended = load(&program(100), &mut bench);
    assert_eq!(ended, Ended::Failed(Why::Differs { at: 64 }));
    assert!(bench.boards[0].then.is_empty());
    // On a Pico its room ends where it lies itself, below the end of the chip's memory.
    assert_eq!(FIRST + ROOM as u32, 0x2007_0000);
    const { assert!(ROOM < MOST) };
}

/// Each wait ends when it says, and not before: with nobody there, with a loader that never
/// answers the knock, with one that falls silent at the first write, and after the start.
#[test]
fn each_wait_is_as_long_as_it_says() {
    let program = program(40);
    let (_, took) = timed(&program, &mut Bench::of(&[]));
    assert_eq!(took, READY_WITHIN);
    let (_, took) = timed(&program, &mut Bench::of(&[Fault::DeafFor(usize::MAX)]));
    assert_eq!(took, KNOCKS * ANSWER_WITHIN);
    // The turns the wire takes to carry what went before are in these two.
    let (ended, took) = timed(&program, &mut Bench::of(&[Fault::Dies(1)]));
    assert_eq!(ended, Ended::Failed(Why::Late(b'w')));
    assert!(
        (ANSWER_WITHIN..ANSWER_WITHIN + 10 * TURN).contains(&took),
        "{took}"
    );
    let (ended, took) = timed(&program, &mut Bench::of(&[Fault::None]));
    assert_eq!(ended, Ended::Loaded);
    assert!((QUIET_FOR..QUIET_FOR + 20 * TURN).contains(&took), "{took}");
    assert_eq!(
        (READY_WITHIN, ANSWER_WITHIN, QUIET_FOR),
        (500_000, 20_000, 250_000)
    );
}

/// A byte or two from a pin that is just coming up are not the loader's word, and neither is a
/// word that is never finished.
#[test]
fn what_comes_before_the_loader_is_ready_is_passed_over() {
    let program = program(40);
    let mut bench = Bench::of(&[Fault::None]);
    for &byte in b"\x00\xffRPRP23".iter().rev() {
        bench.to_brain.push_front(byte);
    }
    assert_eq!(load(&program, &mut bench), Ended::Loaded);
    assert_eq!(bench.boards[0].then, [Then::Start]);

    let mut bench = Bench::of(&[]);
    bench.to_brain.extend(b"RP235");
    assert_eq!(load(&program, &mut bench), Ended::Failed(Why::NotReady));
    assert!(bench.sent.is_empty());
}

/// Says these bytes to a loader, and gives all it said and what it did at each.
fn say(rom: &mut Rom, memory: &mut [u8], bytes: &[u8]) -> (Vec<u8>, Vec<Then>) {
    let (mut said, mut did) = (Vec::new(), Vec::new());
    for &byte in bytes {
        let (says, then) = rom.hear(byte, memory);
        said.extend(says.bytes());
        did.push(then);
    }
    (said, did)
}

#[test]
fn the_loader_takes_no_command_before_the_knock() {
    let mut memory = [0xee; 64];
    let (mut rom, ready) = Rom::begin(&mut memory);
    assert_eq!(&ready, b"RP2350");
    assert_eq!(memory, [0; 64]);
    let (said, did) = say(&mut rom, &mut memory, b"nwcrx\x56\xff\x8b");
    assert!(said.is_empty());
    assert!(did.iter().all(|&then| then == Then::Listen));
    // "Any sequence of bytes ending with this four-byte sequence is detected" (5.8.2).
    let (said, _) = say(&mut rom, &mut memory, b"\x56\xff\x8b\xe4n");
    assert_eq!(said, b"n");
    assert_eq!(memory, [0; 64]);
}

#[test]
fn what_is_no_command_is_echoed_and_changes_nothing() {
    let mut memory = [0; 64];
    let (mut rom, _) = Rom::begin(&mut memory);
    say(&mut rom, &mut memory, b"\x56\xff\x8b\xe4");
    let (said, did) = say(&mut rom, &mut memory, b"z\x00\x56\xffn");
    assert_eq!(said, b"z\x00\x56\xffn");
    assert!(did.iter().all(|&then| then == Then::Listen));
    assert_eq!(memory, [0; 64]);
}

#[test]
fn a_write_goes_on_from_the_last_and_clear_goes_back_to_the_first_byte() {
    let mut memory = [0; 96];
    let (mut rom, _) = Rom::begin(&mut memory);
    say(&mut rom, &mut memory, b"\x56\xff\x8b\xe4");
    let (first, second) = ([0x11; 32], [0x22; 32]);
    let mut bytes = vec![b'w'];
    bytes.extend(first);
    bytes.push(b'w');
    // A write's bytes are not commands, whatever they are.
    let mut as_commands = second;
    as_commands[..5].copy_from_slice(b"xcrwn");
    bytes.extend(as_commands);
    let (said, did) = say(&mut rom, &mut memory, &bytes);
    assert_eq!(said, b"ww");
    assert!(did.iter().all(|&then| then == Then::Listen));
    assert_eq!(memory[..32], first);
    assert_eq!(memory[32..64], as_commands);
    assert_eq!(memory[64..], [0; 32]);

    // A read goes on from there, and after a clear from the first byte.
    let (said, _) = say(&mut rom, &mut memory, b"rcrr");
    let mut read = vec![0; 32];
    read.extend(b"rc");
    read.extend(first);
    read.push(b'r');
    read.extend(as_commands);
    read.push(b'r');
    assert_eq!(said, read);
}

#[test]
fn only_what_has_a_block_begun_and_ended_is_started() {
    let (begins, ends) = (0xffff_ded3_u32.to_le_bytes(), 0xab12_3579_u32.to_le_bytes());
    assert_eq!(BLOCK, (0xffff_ded3, 0xab12_3579));
    let piece = |at: usize, word: [u8; 4], and: Option<(usize, [u8; 4])>| {
        let mut piece = [0x55; 32];
        piece[at..at + 4].copy_from_slice(&word);
        if let Some((at, word)) = and {
            piece[at..at + 4].copy_from_slice(&word);
        }
        piece
    };
    let tries = [
        (piece(4, begins, Some((12, ends))), Then::Start),
        (piece(4, begins, None), Then::Again),
        (piece(12, ends, None), Then::Again),
        // The end before the beginning.
        (piece(12, begins, Some((4, ends))), Then::Again),
        // Not on a word's place.
        (piece(5, begins, Some((13, ends))), Then::Again),
    ];
    for (piece, then) in tries {
        let mut memory = [0; 64];
        let (mut rom, _) = Rom::begin(&mut memory);
        let mut bytes = b"\x56\xff\x8b\xe4w".to_vec();
        bytes.extend(piece);
        bytes.push(b'x');
        let (said, did) = say(&mut rom, &mut memory, &bytes);
        assert_eq!(said, b"wx");
        assert_eq!(did.last(), Some(&then), "{piece:x?}");
    }
    // A block that was never written is none: only what this load wrote is looked at.
    let mut memory = [0; 64];
    let (mut rom, _) = Rom::begin(&mut memory);
    memory[..32].copy_from_slice(&piece(4, begins, Some((12, ends))));
    let (_, did) = say(&mut rom, &mut memory, b"\x56\xff\x8b\xe4x");
    assert_eq!(did.last(), Some(&Then::Again));
}

/// By hand, from the datasheet: where to look and how far, its number, that number with the kind
/// of start folded in, the kind, which is 3 for a program in the memory, and the number again
/// (5.2.4, 5.2.4.1 and 5.4.8.24). How far is up to where the stand-in on a Pico lies, and no
/// further: its own block is not to be found.
#[test]
fn the_words_for_the_start_are_the_datasheets() {
    let words = [
        0x2000_0000,
        0x0007_0000,
        0xb007_c0d3,
        0xffff_fffe,
        3,
        0xb007_c0d3,
    ];
    assert_eq!(START, words);
}
