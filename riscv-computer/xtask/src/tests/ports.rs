//! The two serial ports asked on a pretend board: U-Boot's prompt as the board's recordings have it,
//! and the second port with its clocks and resets as the chip's papers say (`crate::ports`). It is
//! what those say and not the chip.

use std::collections::VecDeque;
use std::io::{Read as _, Write as _};
use std::sync::{Arc, Mutex};

use super::log_in;
use crate::guard::{Conversation, PROMPT};
use crate::ports::{self, Found, Holds, MOST, Made, PINS_AT, SECOND, nth};
use crate::{Kernel, Result};

/// What goes wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wrong {
    Nothing,
    /// A write there changes nothing.
    Stays(u64),
    /// The same, but for the first.
    StaysThen(u64),
    /// The resets are let go, and never said to be.
    NeverReleased,
    /// This one of the bytes it hears has a bit changed.
    Changes(usize),
    /// It never says that it lost a byte.
    LosesInSilence,
    /// Each byte is said to have come damaged.
    Damages,
    /// This one of the lines typed comes to U-Boot with a character changed, and is given back so.
    Line(usize),
    /// The same with a character missing.
    ShortLine(usize),
    /// Each from this one on comes changed.
    LinesFrom(usize),
}

/// The chip, as far as it is asked.
#[derive(Clone, Debug)]
struct Chip {
    /// The second port's clocks, the word that holds its resets and the one that says what is
    /// released.
    switches: [u32; 4],
    pins: [u32; 5],
    first: Made,
    second: Made,
    /// How many bytes it holds that were received, and to send, and whether it says how many.
    most: [usize; 2],
    levels: bool,
    wrong: Wrong,

    divisor: u32,
    line: u32,
    looped: u32,
    queues: bool,
    received: VecDeque<u32>,
    to_send: usize,
    sending: bool,
    lost: bool,
    /// How many bytes it has heard, and how many went out of its pin.
    heard: usize,
    out: usize,

    /// What was carried out, and what was typed that was not.
    done: Vec<String>,
    dropped: Vec<String>,
    /// How many writes came to the place that [`Wrong::StaysThen`] has.
    there: usize,
}

const RESETS: u32 = ports::RESETS;

impl Chip {
    /// As the firmware built from source leaves it, by the lab log's entry 51 for the resets and the
    /// chip's manual for the clocks; and a port that holds as many as StarFive's datasheet has for
    /// the largest.
    fn new() -> Self {
        Self {
            switches: [0, 0, 0xffe5_efcc, 0x001a_1033],
            pins: [0x2901_2828, 0x5f00_5d5e, 0, 9, 1],
            first: made(16),
            second: made(256),
            most: [384, 256],
            levels: true,
            wrong: Wrong::Nothing,
            divisor: 0,
            line: 0,
            looped: 0,
            queues: false,
            received: VecDeque::new(),
            to_send: 0,
            sending: false,
            lost: false,
            heard: 0,
            out: 0,
            done: Vec::new(),
            dropped: Vec::new(),
            there: 0,
        }
    }

    fn on(&self) -> bool {
        let [apb, core, _, released] = self.switches;
        apb >> 31 == 1 && core >> 31 == 1 && released & RESETS == RESETS
    }

    /// A byte that was sent comes back in, or goes out if it isn't joined to itself.
    fn shifts(&mut self, byte: u32) {
        if self.looped & ports::MCR_LOOP == 0 {
            self.out += 1;
            return;
        }
        let changed = self.wrong == Wrong::Changes(self.heard);
        self.heard += 1;
        let most = if self.queues { self.most[0] } else { 1 };
        if self.received.len() < most {
            self.received.push_back(byte ^ u32::from(changed));
        } else {
            self.lost = true;
        }
    }

    /// Nothing when the bus never answers, which is what a port that isn't on does here. What the
    /// chip does then is unknown.
    fn read(&mut self, at: u64) -> Option<u32> {
        if let Some(pin) = PINS_AT.iter().position(|(pin, _)| *pin == at) {
            return Some(self.pins[pin]);
        }
        Some(match at {
            0x1302_024c => self.switches[0],
            0x1302_0250 => self.switches[1],
            0x1302_0300 => self.switches[2],
            0x1302_0310 => self.switches[3],
            // U-Boot is on it, and has its queues on.
            0x1000_0008 => 0xc1,
            0x1000_00f4 => self.first.how,
            0x1000_00f8 => self.first.version,
            _ if !(SECOND..SECOND + 0x100).contains(&at) => panic!("read {at:#x}"),
            _ if !self.on() => return None,
            0x1001_0000 if self.line & 0x80 != 0 => self.divisor & 0xff,
            0x1001_0000 => self.received.pop_front().unwrap_or(0),
            0x1001_0004 if self.line & 0x80 != 0 => self.divisor >> 8,
            0x1001_000c => self.line,
            0x1001_0010 => self.looped,
            0x1001_0014 => {
                let waits = !self.received.is_empty();
                let lost = std::mem::take(&mut self.lost) && self.wrong != Wrong::LosesInSilence;
                let damaged = waits && self.wrong == Wrong::Damages;
                let idle = self.to_send == 0 && !self.sending;
                u32::from(waits)
                    | u32::from(lost) << 1
                    | u32::from(damaged) << 3
                    | u32::from(self.to_send == 0) << 5
                    | u32::from(idle) << 6
            }
            0x1001_007c if self.levels => {
                u32::from(self.sending || !self.received.is_empty())
                    | u32::from(self.to_send < self.most[1]) << 1
                    | u32::from(self.to_send == 0) << 2
                    | u32::from(!self.received.is_empty()) << 3
                    | u32::from(self.received.len() == self.most[0]) << 4
            }
            0x1001_0080 if self.levels => self.to_send as u32,
            0x1001_0084 if self.levels => self.received.len() as u32,
            0x1001_007c | 0x1001_0080 | 0x1001_0084 => 0,
            0x1001_00f4 => self.second.how,
            0x1001_00f8 => self.second.version,
            _ => panic!("read {at:#x}"),
        })
    }

    fn write(&mut self, at: u64, value: u32) -> Option<()> {
        match self.wrong {
            Wrong::Stays(there) if there == at => return Some(()),
            Wrong::StaysThen(there) if there == at => {
                self.there += 1;
                if self.there > 1 {
                    return Some(());
                }
            }
            _ => {}
        }
        match at {
            0x1302_024c => self.switches[0] = value,
            0x1302_0250 => self.switches[1] = value,
            0x1302_0300 => {
                self.switches[2] = value;
                let released = if self.wrong == Wrong::NeverReleased {
                    0
                } else {
                    !value & RESETS
                };
                self.switches[3] = self.switches[3] & !RESETS | released;
                if released != RESETS {
                    let new = Self::new();
                    (self.divisor, self.line, self.looped) = (new.divisor, new.line, new.looped);
                    (self.queues, self.lost, self.sending) = (false, false, false);
                    self.received.clear();
                    self.to_send = 0;
                }
            }
            _ if !(SECOND..SECOND + 0x100).contains(&at) => panic!("wrote {at:#x}"),
            _ if !self.on() => return None,
            0x1001_0000 if self.line & 0x80 != 0 => {
                self.divisor = self.divisor & 0xff00 | value & 0xff;
            }
            // A byte takes less than U-Boot does to say so, at any speed that isn't very slow.
            0x1001_0000 if self.divisor < 100 => self.shifts(value & 0xff),
            0x1001_0000 if !self.sending => self.sending = true,
            0x1001_0000 => self.to_send = self.most[1].min(self.to_send + 1),
            0x1001_0004 if self.line & 0x80 != 0 => {
                self.divisor = self.divisor & 0xff | value << 8;
            }
            0x1001_0008 => {
                self.queues = value & 1 == 1;
                if value & 2 != 0 {
                    self.received.clear();
                }
                if value & 4 != 0 {
                    self.to_send = 0;
                }
            }
            // It takes no line setting while it is busy.
            0x1001_000c if self.sending || !self.received.is_empty() => {}
            0x1001_000c => self.line = value,
            0x1001_0010 => self.looped = value,
            _ => panic!("wrote {at:#x}"),
        }
        Some(())
    }
}

impl Words for Chip {
    fn typed(&mut self, line: &str) {
        self.done.push(line.to_string());
    }

    fn read(&mut self, at: u64) -> Option<u32> {
        Chip::read(self, at)
    }

    fn write(&mut self, at: u64, value: u32) -> Option<()> {
        Chip::write(self, at, value)
    }
}

/// A board's words, as U-Boot's two commands reach them. Neither gives anything if the board hangs.
pub(super) trait Words {
    /// This line is about to be carried out.
    fn typed(&mut self, line: &str);
    fn read(&mut self, at: u64) -> Option<u32>;
    fn write(&mut self, at: u64, value: u32) -> Option<()>;
}

/// What U-Boot says to `line`, or nothing if the board hangs.
pub(super) fn does(board: &mut impl Words, line: &str) -> Option<String> {
    board.typed(line);
    let words: Vec<&str> = line.split(' ').collect();
    let number = |n: &str| u64::from_str_radix(n.trim_start_matches("0x"), 16).unwrap();
    match words[..] {
        ["mw.l", at, value] => {
            board.write(number(at), number(value) as u32)?;
            Some(String::new())
        }
        ["md.l", at, count] => {
            let (at, mut said) = (number(at), String::new());
            let all: Option<Vec<u32>> =
                (0..number(count)).map(|n| board.read(at + 4 * n)).collect();
            for (row, words) in all?.chunks(4).enumerate() {
                let hex: Vec<String> = words.iter().map(|word| format!("{word:08x}")).collect();
                let text: String = words
                    .iter()
                    .flat_map(|word| word.to_le_bytes())
                    .map(|b| {
                        if (b' '..=b'~').contains(&b) {
                            b as char
                        } else {
                            '.'
                        }
                    })
                    .collect();
                let at = at + 16 * row as u64;
                said += &format!("{at:08x}: {:<35}  {text}\r\n", hex.join(" "));
            }
            Some(said)
        }
        _ => Some(format!("Unknown command '{line}' - try 'help'\r\n")),
    }
}

/// How a port that says it holds `bytes` in each queue says it was made.
fn made(bytes: u32) -> Made {
    Made {
        how: (bytes / 16) << 16 | 0x0000_0432,
        version: 0x3430_312a,
    }
}

/// A conversation with a board that has `chip`, at U-Boot's prompt.
fn board(chip: Chip, test: &str) -> (Conversation, Arc<Mutex<Chip>>) {
    let (mut from_tool, to_board) = std::io::pipe().unwrap();
    let (from_board, mut to_tool) = std::io::pipe().unwrap();
    let wrong = chip.wrong;
    let chip = Arc::new(Mutex::new(chip));
    let its = chip.clone();
    std::thread::spawn(move || {
        let (mut line, mut lines, mut short) = (String::new(), 0, false);
        let mut byte = [0];
        while let Ok(1) = from_tool.read(&mut byte) {
            let said = match byte[0] {
                0x03 => {
                    short = false;
                    if !line.is_empty() {
                        its.lock().unwrap().dropped.push(std::mem::take(&mut line));
                    }
                    lines += 1;
                    format!("<INTERRUPT>\r\n{PROMPT}")
                }
                b'\r' => {
                    lines += 1;
                    assert!(!line.is_empty(), "U-Boot reads again what it read last");
                    match does(&mut *its.lock().unwrap(), &std::mem::take(&mut line)) {
                        Some(said) => format!("\r\n{said}{PROMPT}"),
                        None => return,
                    }
                }
                typed => {
                    // The ninth character of a line is a digit of its address.
                    let here = line.len() == 8 && !short;
                    let typed = match wrong {
                        Wrong::Line(n) if n == lines && here => '7',
                        Wrong::LinesFrom(n) if n <= lines && here => '7',
                        Wrong::ShortLine(n) if n == lines && here => {
                            short = true;
                            continue;
                        }
                        _ => typed as char,
                    };
                    line.push(typed);
                    typed.to_string()
                }
            };
            if to_tool.write_all(said.as_bytes()).is_err() {
                return;
            }
        }
    });
    let log = log_in(test).with_file_name("board-ports.raw");
    let c = Conversation::over(None, to_board, from_board, Kernel::Verified, log);
    (c, chip)
}

fn asks(chip: Chip, test: &str) -> (Result<Found>, Chip) {
    let (c, chip) = board(chip, test);
    let found = ports::asked(c);
    let chip = chip.lock().unwrap().clone();
    (found, chip)
}

/// Its clocks are off and its resets held, as they were.
fn is_off_as_it_was(chip: &Chip) -> bool {
    chip.switches == Chip::new().switches
}

/// Ports of several sizes, that say how they were made or don't, and how many bytes wait or don't:
/// each is found as it is, and switched off as it was. Nothing goes out of its pin.
#[test]
fn a_board_s_ports_are_found_as_they_are_and_the_second_is_left_as_it_was() {
    let mut runs = Vec::new();
    for (most, says, levels) in [
        ([384, 256], 256, true),
        ([256, 256], 256, true),
        ([16, 16], 16, true),
        ([32, 16], 0, true),
        ([128, 128], 128, false),
        ([1, 1], 0, false),
        ([MOST - 1, MOST - 1], 256, true),
        ([MOST, MOST], 256, true),
        ([2048, 2048], 2048, true),
    ] {
        runs.push(std::thread::spawn(move || {
            let mut chip = Chip::new();
            (chip.most, chip.levels, chip.second) = (most, levels, made(says));
            let (found, after) = asks(chip.clone(), &format!("ports_found_{}_{says}", most[0]));
            let holds = |bytes| match bytes {
                MOST.. => Holds::AllSent,
                _ => Holds::Bytes(bytes),
            };
            let said = most[0].min(MOST) as u32;
            // One byte is on its way out, so a queue for all but one of them never fills.
            let to_send = match most[1] {
                bytes if bytes < MOST => Holds::Bytes(bytes),
                _ => Holds::AllSent,
            };
            let expected = Found {
                left: chip.switches,
                pins: chip.pins,
                first: chip.first,
                first_queues: true,
                second: chip.second,
                received: holds(most[0]),
                said_received: levels.then_some(said),
                to_send: levels.then_some(to_send),
                typed_again: 0,
            };
            assert_eq!(found, Ok(expected), "{most:?}");
            assert_eq!(chip.second.queue(), Some(says).filter(|&says| says > 0));
            assert!(is_off_as_it_was(&after));
            assert_eq!((after.out, after.dropped.len()), (0, 0));
        }));
    }
    for run in runs {
        run.join().unwrap();
    }
}

/// What is typed, in order, up to the first bytes sent, and from the last of them on.
#[test]
fn the_second_port_is_touched_only_between_its_switching_on_and_off() {
    let (found, chip) = asks(Chip::new(), "ports_typed");
    let done: Vec<&str> = chip.done.iter().map(String::as_str).collect();
    let before = [
        "md.l 0x1302024c 2",
        "md.l 0x13020300 1",
        "md.l 0x13020310 1",
        "md.l 0x1304003c 1",
        "md.l 0x1304007c 1",
        "md.l 0x130400b4 1",
        "md.l 0x13040210 1",
        "md.l 0x1304021c 1",
        "md.l 0x100000f4 2",
        "md.l 0x10000008 1",
        "mw.l 0x1302024c 0x80000000",
        "mw.l 0x13020250 0x80000000",
        "mw.l 0x13020300 0xff85efcc",
        "md.l 0x1302024c 2",
        "md.l 0x13020300 1",
        "md.l 0x13020310 1",
        "md.l 0x100100f4 2",
        "mw.l 0x10010010 0x10",
        "mw.l 0x1001000c 0x83",
        "md.l 0x1001000c 1",
        "mw.l 0x10010000 0x1",
        "mw.l 0x10010004 0x0",
        "md.l 0x10010000 2",
        "mw.l 0x1001000c 0x3",
        "mw.l 0x10010008 0x7",
        "md.l 0x1001000c 2",
        "md.l 0x1001007c 1",
        "mw.l 0x10010000 0x0",
        "mw.l 0x10010000 0x1",
    ];
    assert_eq!(done[..before.len()], before);
    let after = [
        "mw.l 0x13020300 0xffe5efcc",
        "mw.l 0x13020250 0x0",
        "mw.l 0x1302024c 0x0",
        "md.l 0x1302024c 2",
        "md.l 0x13020300 1",
        "md.l 0x13020310 1",
    ];
    assert_eq!(done[done.len() - after.len()..], after);
    // Between those the clocks and resets are left alone, and so is all else but the second port.
    let between = &done[before.len()..done.len() - after.len()];
    assert!(between.iter().all(|line| line[5..].starts_with("0x1001")));

    let lines = found.unwrap().lines();
    assert_eq!(
        lines[..6],
        [
            "the firmware left the second port's clocks at 00000000 and 00000000, its resets' word \
             at ffe5efcc and what is released at 001a1033",
            "the first port was made as 00010432, version 3430312a: it says each queue holds 16, \
             and can hold a sender back by itself",
            "the first port's queues are on",
            "the second port was made as 00100432, version 3430312a: it says each queue holds 256, \
             and can hold a sender back by itself",
            "at 1,500,000 baud, joined to itself, the second held 384 bytes it received, and said \
             it had 384",
            "it held 256 bytes to send",
        ]
    );
    assert_eq!(lines.len(), 12);
    let again = "lines that came back changed, and were typed again: 0";
    assert_eq!(lines[6], again);
    assert_eq!(lines[7], "GPIO60 to 63 drive when 29012828 (at 0x1304003c)");
}

/// If the firmware left the second port out of reset something may be using it: nothing is written.
#[test]
fn a_second_port_that_is_out_of_reset_is_not_touched() {
    for (asserted, released) in [
        (0xff85_efcc, 0x007a_1033),
        (0xffc5_efcc, 0x001a_1033),
        (0xffa5_efcc, 0x001a_1033),
        (0xffe5_efcc, 0x003a_1033),
        (0xffe5_efcc, 0x005a_1033),
    ] {
        let mut chip = Chip::new();
        (chip.switches[2], chip.switches[3]) = (asserted, released);
        let (found, after) = asks(chip.clone(), "ports_out_of_reset");
        let why = found.unwrap_err();
        assert!(why.contains("nothing was written"), "{why}");
        assert_eq!(after.switches, chip.switches);
        assert!(after.done.iter().all(|line| line.starts_with("md.l")));
    }
}

/// Whatever goes wrong is said, and the second port is switched off as it was wherever the board
/// still does what it is told.
#[test]
fn whatever_goes_wrong_is_said_and_the_second_port_is_switched_off() {
    let ended = [
        (Wrong::Stays(0x1302_024c), "did not come on", true),
        (Wrong::Stays(0x1302_0250), "did not come on", true),
        (Wrong::Stays(0x1302_0300), "did not come on", true),
        (Wrong::NeverReleased, "did not come on", true),
        (Wrong::StaysThen(0x1302_024c), "not switched off", false),
        (Wrong::StaysThen(0x1302_0250), "not switched off", false),
        (Wrong::StaysThen(0x1302_0300), "not switched off", false),
        (Wrong::Stays(SECOND + 0x10), "not joined to itself", true),
        (
            Wrong::Stays(SECOND + 0x0c),
            "did not open its divisor",
            true,
        ),
        (
            Wrong::StaysThen(SECOND + 0x0c),
            "did not take its speed",
            true,
        ),
        (Wrong::Stays(SECOND), "did not take its speed", true),
        (Wrong::Stays(SECOND + 0x04), "did not take its speed", true),
        (Wrong::Changes(0), "after 0 bytes", true),
        (Wrong::Changes(300), "after 300 bytes", true),
        (Wrong::LosesInSilence, "had lost none", true),
        (Wrong::Damages, "its status 0x", true),
    ];
    for (n, (wrong, says, off)) in ended.into_iter().enumerate() {
        let mut chip = Chip::new();
        chip.wrong = wrong;
        let (found, after) = asks(chip, &format!("ports_wrong_{n}"));
        let why = found.unwrap_err();
        assert!(why.contains(says), "{wrong:?}: {why}");
        assert_eq!(is_off_as_it_was(&after), off, "{wrong:?}");
        assert_eq!(after.out, 0, "{wrong:?}");
    }
}

/// A line that U-Boot gives back otherwise than it was typed is not carried out, whichever it is. It
/// is typed again, and the run finds what it does with no such line.
#[test]
fn a_line_that_came_to_the_board_changed_is_typed_again_and_not_carried_out() {
    let (found, whole) = asks(Chip::new(), "ports_lines");
    let count = whole.done.len();
    // The Ctrl-C the run begins with is line 0.
    let lines = (1..40).chain([200, 430, 431, 432, 900, count - 5]);
    let lines: Vec<usize> = lines.chain(count - 4..=count).collect();
    std::thread::scope(|all| {
        for (n, lines) in lines.chunks(lines.len().div_ceil(6)).enumerate() {
            let (found, whole) = (&found, &whole);
            all.spawn(move || {
                for line in lines {
                    for wrong in [Wrong::Line(*line), Wrong::ShortLine(*line)] {
                        let mut chip = Chip::new();
                        chip.wrong = wrong;
                        let (again, after) = asks(chip, &format!("ports_line_changed_{n}"));
                        let mut expected = found.clone().unwrap();
                        expected.typed_again = 1;
                        assert_eq!(again, Ok(expected), "{wrong:?}");
                        assert_eq!(after.done, whole.done, "{wrong:?}");
                        assert_eq!(after.dropped.len(), 1, "{wrong:?}");
                        assert_ne!(after.dropped[0], whole.done[line - 1]);
                        assert!(is_off_as_it_was(&after), "{wrong:?}");
                    }
                }
            });
        }
    });
}

/// On a line that goes bad and stays so, the run ends. What was not carried out is said, and so is
/// it that the second port was left on, if it was.
#[test]
fn a_line_that_stays_bad_ends_the_run() {
    for (from, on) in [
        (1, false),
        (10, false),
        (11, false),
        (14, true),
        (300, true),
    ] {
        let mut chip = Chip::new();
        chip.wrong = Wrong::LinesFrom(from);
        let (found, after) = asks(chip, "ports_line_bad");
        let why = found.unwrap_err();
        assert!(why.contains("it was not carried out"), "{why}");
        assert_eq!(after.done.len(), from - 1);
        assert_eq!(after.on(), on);
        assert_eq!(is_off_as_it_was(&after), !on);
        assert_eq!(why.contains("not switched off"), from > 10, "{why}");
    }
}

/// A command that is empty would have U-Boot read again what it read last, and one with an Enter in
/// it would be carried out before it was looked at.
#[test]
fn only_a_whole_line_is_typed() {
    let (mut c, chip) = board(Chip::new(), "ports_only_lines");
    for command in ["", "\r", "md.l 0x1302024c 2\r", "md.l\n", "\x03"] {
        let why = ports::typed_whole(&mut c, command).unwrap_err();
        assert!(why.ends_with("is no command to type"), "{why}");
    }
    assert!(chip.lock().unwrap().done.is_empty());
    // And no byte is the same as the one 256 before it.
    assert!((256..MOST).all(|n| nth(n) != nth(n - 256)));
}
