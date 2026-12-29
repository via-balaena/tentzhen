extern crate std;

use super::*;
use crate::line::{Ear, LINE, put};
use crate::{brain, machine};
use std::collections::{BTreeMap, VecDeque};
use std::string::String;
use std::vec::Vec;
use std::{format, vec};

/// Numbers that look random and are the same every run (xorshift64*).
pub(crate) struct Dice(pub(crate) u64);

impl Dice {
    pub(crate) fn roll(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub(crate) fn below(&mut self, n: u64) -> u64 {
        (self.roll() >> 16) % n
    }

    /// Once in `n`.
    fn once_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }

    fn u32(&mut self) -> u32 {
        // The ends come up as often as all the rest together, a byte of 0 or 255 too.
        match self.below(6) {
            0 => 0,
            1 => u32::MAX,
            2 => 0x8000_0000,
            _ => (self.roll() >> 32) as u32,
        }
    }
}

const HEAD: Head = Head {
    brain: 0x0102_0304,
    machine: 0x0506_0708,
    kind: 0x1234,
    serial: 123_456_789,
    count: 9,
};

/// Each message with its frame, written by hand from [`SHAPE`]. The four bytes of each check
/// value come from a CRC-32C written apart from this crate's, a table at a time, which gives RFC
/// 3720's five examples too.
fn by_hand() -> Vec<(Message, Vec<u8>)> {
    let head = [
        0x04, 0x03, 0x02, 0x01, 0x08, 0x07, 0x06, 0x05, 0x34, 0x12, 0x15, 0xcd, 0x5b, 0x07, 0x09,
        0, 0, 0,
    ];
    let framed = |code: u8, fields: &[u8], sum: [u8; 4]| {
        let mut frame = vec![code];
        frame.extend(head);
        frame.extend(fields);
        frame.extend(sum);
        frame
    };
    vec![
        (
            Message::Who { brain: 0x0102_0304 },
            vec![1, 0x04, 0x03, 0x02, 0x01, 0xf4, 0x5b, 0x41, 0x39],
        ),
        (
            Message::How { head: HEAD },
            framed(2, &[], [0x91, 0x0b, 0x2c, 0x17]),
        ),
        (
            Message::Hello {
                kind: 0x1234,
                serial: 123_456_789,
                brain: 0x0102_0304,
                machine: 0x0506_0708,
                longest: 1000,
                things: Things::of(&[
                    Thing {
                        does: Does::Move,
                        unit: Unit::Micrometre,
                        low: -1000,
                        high: 200_000,
                        fastest: 100_000,
                    },
                    Thing {
                        does: Does::Switch,
                        unit: Unit::Thousandth,
                        low: 0,
                        high: 1000,
                        fastest: 0,
                    },
                    Thing {
                        does: Does::Sense,
                        unit: Unit::MilliCelsius,
                        low: -4000,
                        high: 125_000,
                        fastest: 0,
                    },
                ])
                .unwrap(),
            },
            vec![
                3, // a Hello
                0xe8, 0xe2, 0x98, 0x14, // of this version
                0x34, 0x12, // kind
                0x15, 0xcd, 0x5b, 0x07, // serial
                0x04, 0x03, 0x02, 0x01, // brain
                0x08, 0x07, 0x06, 0x05, // machine
                0xe8, 0x03, // longest
                3,    // things
                1, 1, // moves, in micrometres
                0x18, 0xfc, 0xff, 0xff, // from -1000
                0x40, 0x0d, 0x03, 0x00, // to 200000
                0xa0, 0x86, 0x01, 0x00, // at 100000 each second
                2, 7, // is switched, in thousandths
                0, 0, 0, 0, 0xe8, 0x03, 0, 0, 0, 0, 0, 0, // 0 to 1000
                3, 5, // is sensed, in thousandths of a degree
                0x60, 0xf0, 0xff, 0xff, // from -4000
                0x48, 0xe8, 0x01, 0x00, // to 125000
                0, 0, 0, 0, //
                0x7b, 0x1c, 0xcf, 0x2c,
            ],
        ),
        (
            Message::Start {
                head: HEAD,
                hold: 500,
            },
            framed(4, &[0xf4, 0x01], [0x05, 0x98, 0x0a, 0x69]),
        ),
        (
            Message::Target {
                head: HEAD,
                hold: 250,
                aims: Aims::of(&[
                    Aim {
                        to: -1,
                        fastest: 15_000,
                    },
                    Aim {
                        to: 500,
                        fastest: 0,
                    },
                ])
                .unwrap(),
            },
            framed(
                5,
                &[
                    0xfa, 0x00, 2, 0xff, 0xff, 0xff, 0xff, 0x98, 0x3a, 0, 0, 0xf4, 0x01, 0, 0, 0,
                    0, 0, 0,
                ],
                [0x15, 0x2f, 0x45, 0xe6],
            ),
        ),
        (
            Message::Stop { head: HEAD },
            framed(6, &[], [0xef, 0xd5, 0x19, 0xf8]),
        ),
        (
            Message::Status {
                head: HEAD,
                said: Said {
                    answer: Answer::Held,
                    run: false,
                    still: true,
                    ended: Ended::Button,
                    fault: 0x0102,
                },
                readings: Readings::of(&[-100, 0, 45_000]).unwrap(),
            },
            framed(
                7,
                &[
                    5, 0, 1, 3, 0x02, 0x01, 3, 0x9c, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0xc8, 0xaf, 0, 0,
                ],
                [0x80, 0x7d, 0x37, 0xa1],
            ),
        ),
    ]
}

fn written(message: &Message) -> Vec<u8> {
    let mut out = [0xaa; FRAME];
    let len = message.write(&mut out);
    out[..len].to_vec()
}

/// A message's frame as it goes on the line.
fn on_the_line(message: &Message) -> Vec<u8> {
    let mut out = [0xaa; LINE];
    let len = put(&written(message), &mut out).unwrap();
    out[..len].to_vec()
}

/// The messages a line's bytes come to.
fn heard(bytes: &[u8]) -> Vec<Message> {
    let mut ear = Ear::new();
    bytes
        .iter()
        .filter_map(|&b| Message::read(ear.take(b)?).ok())
        .collect()
}

/// A message with these bytes before its check value, and theirs after them.
fn checked(body: &[u8]) -> Vec<u8> {
    let mut frame = body.to_vec();
    frame.extend(check(body).to_le_bytes());
    frame
}

#[test]
fn the_frames_written_by_hand_are_the_messages() {
    let by_hand = by_hand();
    let codes: Vec<u8> = by_hand.iter().map(|(_, frame)| frame[0]).collect();
    assert_eq!(codes, [1, 2, 3, 4, 5, 6, 7], "each message, once");
    for (message, frame) in by_hand {
        assert_eq!(written(&message), frame, "{message:?}");
        assert_eq!(Message::read(&frame), Ok(message));
    }
}

/// The CRC-32C examples of RFC 3720, B.4, each with its check value as the RFC prints it, which
/// is as it goes on the line.
#[test]
fn the_check_value_is_the_rfc_s() {
    let mut up = [0; 32];
    let mut down = [0; 32];
    for (i, (up, down)) in up.iter_mut().zip(&mut down).enumerate() {
        (*up, *down) = (i as u8, 31 - i as u8);
    }
    let mut read10 = [0; 48];
    for (at, byte) in [
        (0, 0x01),
        (1, 0xc0),
        (16, 0x14),
        (22, 0x04),
        (27, 0x14),
        (31, 0x18),
        (32, 0x28),
        (40, 0x02),
    ] {
        read10[at] = byte;
    }
    for (bytes, sum) in [
        (&[0; 32][..], [0xaa, 0x36, 0x91, 0x8a]),
        (&[0xff; 32], [0x43, 0xab, 0xa8, 0x62]),
        (&up, [0x4e, 0x79, 0xdd, 0x46]),
        (&down, [0x5c, 0xdb, 0x3f, 0x11]),
        (&read10, [0x56, 0x3a, 0x96, 0xd9]),
    ] {
        assert_eq!(check(bytes).to_le_bytes(), sum);
    }
}

/// Each word with its name in [`SHAPE`], in the order of the bytes that stand for them. The first
/// of `DOES` is 1, and of the rest 0.
const DOES: [(Does, &str); 3] = [
    (Does::Move, "move"),
    (Does::Switch, "switch"),
    (Does::Sense, "sense"),
];
const UNITS: [(Unit, &str); 9] = [
    (Unit::One, "one"),
    (Unit::Micrometre, "micrometre"),
    (Unit::Millidegree, "millidegree"),
    (Unit::Millivolt, "millivolt"),
    (Unit::Milliamp, "milliamp"),
    (Unit::MilliCelsius, "thousandth of a degree Celsius"),
    (Unit::Pascal, "pascal"),
    (Unit::Thousandth, "thousandth"),
    (Unit::Millinewton, "thousandth of a newton"),
];
const ANSWERS: [(Answer, &str); 7] = [
    (Answer::Obeyed, "obeyed"),
    (Answer::Machine, "machine"),
    (Answer::Talk, "talk"),
    (Answer::Count, "count"),
    (Answer::Run, "run"),
    (Answer::Held, "held"),
    (Answer::Limits, "limits"),
];
const ENDS: [(Ended, &str); 8] = [
    (Ended::None, "none"),
    (Ended::Stop, "stop"),
    (Ended::RanOut, "ran out"),
    (Ended::Button, "button"),
    (Ended::Wire, "wire"),
    (Ended::Fault, "fault"),
    (Ended::Asked, "asked"),
    (Ended::Clock, "clock"),
];

/// What a test puts in a message, under the names [`SHAPE`] gives them.
type Fields = BTreeMap<&'static str, Vec<i64>>;

fn any_message(dice: &mut Dice) -> (Message, Fields) {
    let mut fields = Fields::new();
    let mut one = |name: &'static str, value: i64| {
        fields.entry(name).or_default().push(value);
    };
    let which = dice.below(7) + 1;
    one("code", which as i64);
    let head = Head {
        brain: dice.u32(),
        machine: dice.u32(),
        kind: dice.u32() as u16,
        serial: dice.u32(),
        count: dice.u32(),
    };
    one("brain", head.brain.into());
    one("machine", head.machine.into());
    one("kind", head.kind.into());
    one("serial", head.serial.into());
    let hold = dice.u32() as u16;
    let listed = dice.below(65) as i64;
    let mut list = |name, count| (0..count).for_each(|_| one(name, listed));
    list("listed", 1);
    let signed = |dice: &mut Dice| dice.u32() as i32;
    let message = match which {
        1 => Message::Who { brain: head.brain },
        3 => {
            one("version", VERSION.into());
            one("longest", hold.into());
            let things: Vec<Thing> = (0..listed)
                .map(|_| {
                    let (does, unit) = (dice.below(3), dice.below(9));
                    let thing = Thing {
                        does: DOES[does as usize].0,
                        unit: UNITS[unit as usize].0,
                        low: signed(dice),
                        high: signed(dice),
                        fastest: dice.u32(),
                    };
                    one("does", does as i64 + 1);
                    one("unit", unit as i64);
                    one("low", thing.low.into());
                    one("high", thing.high.into());
                    one("fastest", thing.fastest.into());
                    thing
                })
                .collect();
            Message::Hello {
                kind: head.kind,
                serial: head.serial,
                brain: head.brain,
                machine: head.machine,
                longest: hold,
                things: Things::of(&things).unwrap(),
            }
        }
        _ => {
            one("count", head.count.into());
            match which {
                2 => Message::How { head },
                4 => {
                    one("hold", hold.into());
                    Message::Start { head, hold }
                }
                5 => {
                    one("hold", hold.into());
                    let aims: Vec<Aim> = (0..listed)
                        .map(|_| {
                            let aim = Aim {
                                to: signed(dice),
                                fastest: dice.u32(),
                            };
                            one("to", aim.to.into());
                            one("fastest", aim.fastest.into());
                            aim
                        })
                        .collect();
                    let aims = Aims::of(&aims).unwrap();
                    Message::Target { head, hold, aims }
                }
                6 => Message::Stop { head },
                _ => {
                    let (answer, ended) = (dice.below(7), dice.below(8));
                    let said = Said {
                        answer: ANSWERS[answer as usize].0,
                        run: dice.once_in(2),
                        still: dice.once_in(2),
                        ended: ENDS[ended as usize].0,
                        fault: dice.u32() as u16,
                    };
                    one("answer", answer as i64);
                    one("run", said.run.into());
                    one("still", said.still.into());
                    one("ended", ended as i64);
                    one("fault", said.fault.into());
                    let readings: Vec<i32> = (0..listed).map(|_| signed(dice)).collect();
                    readings.iter().for_each(|&r| one("reading", r.into()));
                    let readings = Readings::of(&readings).unwrap();
                    Message::Status {
                        head,
                        said,
                        readings,
                    }
                }
            }
        }
    };
    (message, fields)
}

/// A frame as [`SHAPE`]'s own text says it is laid out: a second writer, which knows no message.
fn by_the_shape(fields: &Fields) -> Vec<u8> {
    let line = |name: &str| -> &str {
        let found: Vec<&str> = SHAPE
            .lines()
            .filter_map(|l| l.strip_prefix(name)?.strip_prefix(": "))
            .collect();
        assert_eq!(found.len(), 1, "one line for {name}");
        found[0]
    };
    fn lay(
        list: &str,
        fields: &Fields,
        line: &dyn Fn(&str) -> &'static str,
        taken: &mut BTreeMap<String, usize>,
        out: &mut Vec<u8>,
    ) {
        if let Some((_, each)) = list.split_once("count 1, each: ") {
            let count = fields["listed"][0];
            out.push(count as u8);
            let each = if each == "4" { "reading 4" } else { each };
            (0..count).for_each(|_| lay(each, fields, line, taken, out));
            return;
        }
        for field in list.split(", ") {
            let Some((name, width)) = field.rsplit_once(' ') else {
                lay(line(field), fields, line, taken, out);
                continue;
            };
            let at = taken.entry(name.into()).or_default();
            let value = fields[name][*at];
            *at += 1;
            out.extend(&value.to_le_bytes()[..width.parse::<usize>().unwrap()]);
        }
    }
    let code = fields["code"][0];
    let head = SHAPE
        .lines()
        .filter_map(|l| l.split_once(": "))
        .find(|(name, _)| name.ends_with(&format!(" {code}")))
        .unwrap();
    let mut out = vec![code as u8];
    let mut taken = BTreeMap::new();
    lay(head.1, fields, &|name| line(name), &mut taken, &mut out);
    checked(&out)
}

/// The version is the shape's own check value, and the writer writes what the shape says: each
/// field in its place, at its width. And what is written is read back as the message, so by the
/// proof it is that message's one frame.
#[test]
fn every_message_is_laid_out_as_the_shape_says_and_read_back() {
    assert_eq!(check(SHAPE.as_bytes()), VERSION, "a new shape's version");
    let mut dice = Dice(1);
    let mut longest = 0;
    let mut seen = BTreeMap::new();
    for _ in 0..20_000 {
        let (message, fields) = any_message(&mut dice);
        let frame = written(&message);
        assert_eq!(by_the_shape(&fields), frame, "{message:?}");
        assert_eq!(Message::read(&frame), Ok(message));
        longest = longest.max(frame.len());
        *seen.entry(frame[0]).or_insert(0) += 1;
    }
    assert_eq!(
        longest, FRAME,
        "the longest, a Hello of as many things as there can be"
    );
    let most = format!("a list: {THINGS} at the most");
    assert_eq!(SHAPE.lines().filter(|l| **l == most).count(), 1);
    assert!(
        seen.len() == 7 && seen.values().all(|&n| n > 2000),
        "{seen:?}"
    );
    // Each word is the byte the shape gives it.
    fn words<T>(list: &str, words: &[(T, &str)], first: usize) {
        let named: Vec<String> = words
            .iter()
            .zip(first..)
            .map(|((_, name), byte)| format!("{name} {byte}"))
            .collect();
        let line = format!("{list}: {}", named.join(", "));
        assert_eq!(SHAPE.lines().filter(|l| **l == line).count(), 1, "{line}");
    }
    words("does", &DOES, 1);
    words("unit", &UNITS, 0);
    words("answer", &ANSWERS, 0);
    words("ended", &ENDS, 0);
    words("run, still", &[(false, "no"), (true, "yes")], 0);
}

/// Each way a frame is no message is refused by its name, with a right check value but for the
/// one whose check value is wrong.
#[test]
fn a_frame_that_is_no_message_is_refused() {
    let by_hand = by_hand();
    let body = |code: u8| -> Vec<u8> {
        let (_, frame) = by_hand.iter().find(|(_, f)| f[0] == code).unwrap();
        frame[..frame.len() - 4].to_vec()
    };
    let read = |body: &[u8]| Message::read(&checked(body));
    for short in [&[][..], &[1], &[1, 2, 3]] {
        assert_eq!(Message::read(short), Err(Refused::Short));
    }
    assert_eq!(read(&[]), Err(Refused::Short), "nothing, rightly checked");
    for code in 0..=255 {
        let known = (1..=7).contains(&code);
        let refused = if known { Refused::Short } else { Refused::Kind };
        assert_eq!(read(&[code]), Err(refused), "{code}");
    }
    for code in 1..=7 {
        let body = body(code);
        for len in 1..body.len() {
            assert_eq!(read(&body[..len]), Err(Refused::Short), "{code} at {len}");
        }
        let mut long = body.clone();
        long.push(0);
        assert_eq!(read(&long), Err(Refused::Long), "{code}");
        let mut frame = checked(&body);
        *frame.last_mut().unwrap() ^= 0x80;
        assert_eq!(Message::read(&frame), Err(Refused::Damaged), "{code}");
    }
    // Each byte of a Hello's version.
    for at in 1..5 {
        let mut hello = body(3);
        hello[at] ^= 1;
        assert_eq!(read(&hello), Err(Refused::Version), "{at}");
    }
    // Each list's count: past sixty-four, whatever follows it.
    for (code, at) in [(3, 21), (5, 21), (7, 25)] {
        for count in 65..=255 {
            let mut many = body(code);
            many[at] = count;
            many.resize(6000, 0);
            assert_eq!(read(&many), Err(Refused::Many), "{code} with {count}");
        }
    }
    // Each byte that stands for a word: those that do, and no other.
    for (code, at, words) in [
        (3, 22, 1..=3), // does
        (3, 23, 0..=8), // unit
        (7, 19, 0..=6), // answer
        (7, 20, 0..=1), // run
        (7, 21, 0..=1), // still
        (7, 22, 0..=7), // ended
    ] {
        for word in 0..=255 {
            let mut said = body(code);
            said[at] = word;
            let read = read(&said);
            if words.contains(&word) {
                assert_eq!(written(&read.unwrap()), checked(&said));
            } else {
                assert_eq!(read, Err(Refused::Word), "{code} at {at} with {word}");
            }
        }
    }
}

#[test]
fn a_list_has_sixty_four_at_the_most() {
    let thing = Thing {
        does: Does::Move,
        unit: Unit::One,
        low: 1,
        high: 2,
        fastest: 3,
    };
    let aim = Aim { to: 4, fastest: 5 };
    for n in 0..=64 {
        assert_eq!(Things::of(&vec![thing; n]).unwrap().list(), vec![thing; n]);
        assert_eq!(Aims::of(&vec![aim; n]).unwrap().list(), vec![aim; n]);
        assert_eq!(Readings::of(&vec![6; n]).unwrap().list(), vec![6; n]);
    }
    for n in [65, 256, 320] {
        assert_eq!(Things::of(&vec![thing; n]), None);
        assert_eq!(Aims::of(&vec![aim; n]), None);
        assert_eq!(Readings::of(&vec![6; n]), None);
    }
}

/// On the line, with every message written by hand: each byte changed to each other, each byte
/// lost, and each byte added at each place, the 0s that mark the frame's ends among them. No
/// damage makes another message, and the next frame is always heard. The message itself is still
/// heard only where what was lost or added is outside it: a 0 of its own two, or something before
/// or after them.
#[test]
fn a_damaged_frame_is_never_another_message_and_the_next_is_heard() {
    let next = Message::Who { brain: 77 };
    let after = on_the_line(&next);
    let mut tried = 0;
    let mut hears = |bytes: &[u8], whole: Option<Message>| {
        let mut line = bytes.to_vec();
        line.extend(&after);
        let expected: Vec<Message> = whole.into_iter().chain([next]).collect();
        assert_eq!(heard(&line), expected, "{line:02x?}");
        tried += 1;
    };
    for (message, frame) in by_hand() {
        let line = on_the_line(&message);
        assert_eq!(line.len(), frame.len() + 3);
        let last = line.len() - 1;
        hears(&line, Some(message));
        for at in 0..=last {
            for other in (0..=255).filter(|&b| b != line[at]) {
                let mut changed = line.clone();
                changed[at] = other;
                hears(&changed, None);
            }
            let mut lost = line.clone();
            lost.remove(at);
            hears(&lost, (at == 0 || at == last).then_some(message));
        }
        for at in 0..=line.len() {
            for byte in 0..=255 {
                let mut added = line.clone();
                added.insert(at, byte);
                let outside = at == 0 || at == line.len();
                let beside = byte == 0 && (at == 1 || at == last);
                hears(&added, (outside || beside).then_some(message));
            }
        }
    }
    assert_eq!(tried, 7 + 253 * 256 + 260 * 256);
}

/// The same of the longest frames, a Hello, a Target and a Status of as many things as there can be,
/// which the line breaks up: each byte changed to four others and lost, and four added at each place.
#[test]
fn the_longest_frames_damaged_are_never_another_message() {
    let mut dice = Dice(7);
    let most = |code| loop {
        let (message, fields) = any_message(&mut Dice(dice.roll()));
        if fields["code"][0] == code && fields["listed"][0] == THINGS as i64 {
            return message;
        }
    };
    let next = Message::Who { brain: 77 };
    let after = on_the_line(&next);
    for message in [3, 5, 7].map(most) {
        let line = on_the_line(&message);
        assert!(line.len() > 258, "broken up");
        let hears = |mut line: Vec<u8>, whole: Option<Message>| {
            line.extend(&after);
            let expected: Vec<Message> = whole.into_iter().chain([next]).collect();
            assert_eq!(heard(&line), expected);
        };
        let last = line.len() - 1;
        for at in 0..=last {
            let ends = at == 0 || at == last;
            for other in [0, 1, 0xff, line[at] ^ 0x10] {
                if other != line[at] {
                    let mut changed = line.clone();
                    changed[at] = other;
                    hears(changed, None);
                }
                let mut added = line.clone();
                added.insert(at, other);
                let outside = at == 0 || other == 0 && (at == 1 || at == last);
                hears(added, outside.then_some(message));
            }
            let mut lost = line.clone();
            lost.remove(at);
            hears(lost, ends.then_some(message));
        }
        hears(line, Some(message));
    }
}

// ---- both ends, and a line between them

/// A thing that moves, one that is switched, and one that is read.
fn things() -> Things {
    let thing = |does, high, fastest| Thing {
        does,
        unit: Unit::One,
        low: 0,
        high,
        fastest,
    };
    Things::of(&[
        thing(Does::Move, i32::MAX, 5),
        thing(Does::Switch, 1, 0),
        thing(Does::Sense, 9, 0),
    ])
    .unwrap()
}

fn aims(to: i32) -> Aims {
    Aims::of(&[Aim { to, fastest: 5 }, Aim { to: 1, fastest: 0 }]).unwrap()
}

fn sees(now: u64) -> machine::Sees {
    machine::Sees {
        now,
        button: false,
        open: false,
        fault: 0,
        still: true,
        readings: Readings::of(&[0, 0, 0]).unwrap(),
    }
}

/// In these tests, in milliseconds: how long the brain's turn is, how long a target holds, how
/// long a byte may take down the line at the most, and how long the machine takes to stop once
/// nothing drives it.
const TURN: u64 = 25;
const HOLD: u64 = 90;
const LATE: u64 = 12;
const COAST: u64 = 25;

/// One way down the line, which does to its bytes all that a line can and more: it loses them,
/// changes them, adds some, is dead for a while, keeps them back, and says again any frame it was
/// ever given, whole.
struct Wire {
    due: VecDeque<(u64, u8)>,
    said: Vec<Vec<u8>>,
    dead_until: u64,
    /// One byte in this many is damaged, an old frame is said again about once in as many
    /// milliseconds, and the line goes dead twenty times less often. 0 is a line that does none
    /// of it.
    bad: u64,
    done: BTreeMap<&'static str, u32>,
}

impl Wire {
    fn new(bad: u64) -> Self {
        Self {
            due: VecDeque::new(),
            said: Vec::new(),
            dead_until: 0,
            bad,
            done: BTreeMap::new(),
        }
    }

    fn did(&mut self, what: &'static str) {
        *self.done.entry(what).or_default() += 1;
    }

    fn carry(&mut self, now: u64, bytes: &[u8], dice: &mut Dice) {
        // Bytes keep their order, so none comes before one that was sent sooner.
        let soonest = self.due.back().map_or(now, |&(due, _)| due.max(now));
        let due = soonest.max(now + dice.below(LATE));
        for &byte in bytes {
            if self.bad == 0 {
                self.due.push_back((due, byte));
                continue;
            }
            match dice.below(self.bad * 3) {
                0 => self.did("lost"),
                1 => {
                    self.did("changed");
                    self.due.push_back((due, dice.roll() as u8));
                }
                2 => {
                    self.did("added");
                    self.due.extend([(due, byte), (due, dice.roll() as u8)]);
                }
                _ => self.due.push_back((due, byte)),
            }
        }
    }

    fn say(&mut self, now: u64, message: &Message, dice: &mut Dice) {
        let bytes = on_the_line(message);
        self.carry(now, &bytes, dice);
        self.said.push(bytes);
    }

    /// The bytes that come out now.
    fn out(&mut self, now: u64, dice: &mut Dice) -> Vec<u8> {
        if self.bad != 0 {
            if dice.once_in(self.bad * 20) {
                self.did("dead for a while");
                self.dead_until = now + dice.below(200);
            }
            if dice.once_in(self.bad) && !self.said.is_empty() {
                self.did("said again");
                // One of the last few, or any there ever was.
                let few = if dice.once_in(2) { 4 } else { u64::MAX };
                let back = dice.below(few.min(self.said.len() as u64)) as usize;
                let again = self.said[self.said.len() - 1 - back].clone();
                self.carry(now, &again, dice);
            }
        }
        let mut out = Vec::new();
        while self.due.front().is_some_and(|&(due, _)| due <= now) {
            let (_, byte) = self.due.pop_front().unwrap();
            if now >= self.dead_until {
                out.push(byte);
            }
        }
        out
    }
}

/// Who judges the machine: what a person did, what was done to the machine and what came whole to
/// its ear, each when it was, written down as it happened and never read back from either end.
#[derive(Default)]
struct Judge {
    /// When each start was pressed, by a number of the test's own.
    pressed: Vec<u64>,
    /// When a person last pressed stop, or the brain last restarted.
    stopped: Option<u64>,
    /// When the machine was last disturbed: the button, the wire or a fault come or gone, the
    /// machine restarted, or a Stop or a Who come whole to its ear.
    disturbed: Option<u64>,
    /// Each target sent, by where it says to be, which is said once: the start it was sent under,
    /// and when it first came whole to the machine's ear.
    sent: BTreeMap<i32, (usize, Option<u64>)>,
    /// The start whose run last drove the machine, whether it drives now, and by which target.
    driving: Option<(usize, bool, i32)>,
    runs: u32,
    driven: u32,
}

impl Judge {
    /// Holds what the machine's end gives to drive the motors to at `now` to all that happened.
    fn looks(&mut self, now: u64, drive: Option<&Aims>) {
        let Some(drive) = drive else {
            if let Some((_, on, _)) = &mut self.driving {
                *on = false;
            }
            return;
        };
        let to = drive.list()[0].to;
        assert_eq!(drive, &aims(to), "a target the brain sent, whole");
        let (start, came) = self.sent[&to];
        let came = came.expect("one that came to the machine");
        assert!(now < came + HOLD, "{now}: driven past its target's time");
        let pressed = self.pressed[start];
        if let Some(disturbed) = self.disturbed {
            assert!(disturbed < pressed, "{now}: no start since {disturbed}");
        }
        if let Some(stopped) = self.stopped.filter(|&s| s >= pressed) {
            // One target may still have been on its way, and come before the last one's time is up
            // (`what_was_sent_before_a_stop_drives_for_two_holds_at_the_most`).
            let last = stopped + 2 * HOLD;
            assert!(now < last, "{now}: driven after a stop at {stopped}");
        }
        match self.driving {
            Some((last, on, _)) if last == start => assert!(on, "{now}: one start, two runs"),
            Some((last, ..)) => assert!(last < start, "{now}: an older start's run"),
            None => {}
        }
        if let Some((last, _, before)) = self.driving {
            assert!(before <= to, "{now}: an older target");
            self.runs += u32::from(last != start);
        } else {
            self.runs += 1;
        }
        self.driving = Some((start, true, to));
        self.driven += 1;
    }
}

/// What came of a talk: how many runs there were and milliseconds driven, what the lines did, what
/// the machine answered, what ended its runs, and what was done to it.
#[derive(Default, Debug)]
struct Tally {
    runs: u32,
    driven: u32,
    pressed: usize,
    counts: BTreeMap<String, u32>,
}

/// The two ends, a person, an app and the machine under them, for `length` milliseconds, with the
/// judge looking at every one of them.
fn talk(seed: u64, length: u64, bad: u64, trouble: bool, tally: &mut Tally) {
    let dice = &mut Dice(seed);
    let mut judge = Judge::default();
    let (mut down, mut up) = (Wire::new(bad), Wire::new(bad));
    let (mut brain, mut brain_ear) = (brain::End::new(dice.roll() as u32), Ear::new());
    let power_up = |dice: &mut Dice| machine::End::new(1, 2, 1000, things(), dice.roll() as u32);
    let (mut machine, mut ear) = (power_up(dice), Ear::new());
    let (mut to, mut driven_at) = (0, None);
    // What is there now of the button, the wire and a fault, and until when.
    let mut there = [0_u64; 3];
    for now in 1..=length {
        // The person, whose keys the brain hears at once. In trouble they are often at it.
        if dice.once_in(150) && brain.start(HOLD as u16).is_ok() {
            judge.pressed.push(now);
        }
        if dice.once_in(1500) {
            brain.stop();
            judge.stopped = Some(now);
            tally.count("person's stop");
        }
        if trouble && dice.once_in(4000) {
            brain = brain::End::new(dice.roll() as u32);
            judge.stopped = Some(now);
            tally.count("brain restarted");
        }
        // The brain's turn, and the app's, which asks for a new place every time.
        if now % TURN == 0 {
            if !dice.once_in(8) && brain.target(HOLD as u16, aims(to + 1)).is_ok() {
                to += 1;
            }
            let message = brain.say();
            if let Message::Target { aims, .. } = &message {
                let start = judge.pressed.len() - 1;
                judge.sent.insert(aims.list()[0].to, (start, None));
            }
            down.say(now, &message, dice);
        }
        // What is done to the machine: for a moment between two of its looks, or for longer.
        let mut seen = there.map(|until| now < until);
        for (which, until) in there.iter_mut().enumerate() {
            let (gone, comes) = (*until == now, trouble && dice.once_in(2500));
            if comes {
                *until = now + [0, 1, dice.below(300)][dice.below(3) as usize];
                seen[which] = true;
                tally.count(["button", "wire", "fault"][which]);
            }
            if gone || comes || seen[which] {
                judge.disturbed = Some(now);
            }
        }
        if trouble && dice.once_in(5000) {
            (machine, ear) = (power_up(dice), Ear::new());
            judge.disturbed = Some(now);
            tally.count("machine restarted");
        }
        let sees = machine::Sees {
            button: seen[0],
            open: seen[1],
            fault: if seen[2] { 7 } else { 0 },
            still: driven_at.is_none_or(|at| now > at + COAST),
            ..sees(now)
        };
        for byte in down.out(now, dice) {
            let Some(message) = ear.take(byte).and_then(|f| Message::read(f).ok()) else {
                continue;
            };
            match &message {
                Message::Target { aims, .. } => {
                    let (_, came) = judge.sent.get_mut(&aims.list()[0].to).expect("sent");
                    came.get_or_insert(now);
                }
                Message::Stop { .. } | Message::Who { .. } => judge.disturbed = Some(now),
                _ => {}
            }
            let answer = machine.hear(&sees, &message).expect("an answer to each");
            if let Message::Status { said, .. } = &answer {
                tally.count(&format!("{:?}", said.answer));
                tally.count(&format!("ended by {:?}", said.ended));
            }
            up.say(now, &answer, dice);
        }
        let drive = machine.look(&sees);
        if drive.is_some() {
            driven_at = Some(now);
        }
        judge.looks(now, drive);
        for byte in up.out(now, dice) {
            if let Some(message) = brain_ear.take(byte).and_then(|f| Message::read(f).ok()) {
                brain.hear(&message);
            }
        }
    }
    tally.runs += judge.runs;
    tally.driven += judge.driven;
    tally.pressed += judge.pressed.len();
    for (what, n) in down.done.iter().chain(&up.done) {
        *tally.counts.entry((*what).into()).or_default() += n;
    }
}

impl Tally {
    fn count(&mut self, what: &str) {
        *self.counts.entry(what.into()).or_default() += 1;
    }

    fn of(&self, what: &str) -> u32 {
        self.counts.get(what).copied().unwrap_or(0)
    }
}

/// On a line that damages nothing, with nothing done to the machine, a start begins a run and the
/// app's targets drive it: what the judge allows does happen. A start that begins none is one that
/// a person's stop came right after.
#[test]
fn on_a_good_line_a_start_begins_a_run() {
    let mut tally = Tally::default();
    for seed in 1..=20 {
        talk(seed, 20_000, 0, false, &mut tally);
    }
    let (runs, pressed) = (tally.runs as usize, tally.pressed);
    let stops = tally.of("person's stop") as usize;
    assert!(runs <= pressed && pressed <= runs + stops, "{tally:#?}");
    assert!(runs >= 200 && tally.driven >= 100_000, "{tally:#?}");
}

/// The two ends over a line that loses, changes and adds bytes, goes dead, holds them back and says
/// old frames again, while a person starts and stops, and the button, the wire, a fault and both
/// ends' restarts come at any time. The machine is driven only as the judge allows. And all of it
/// happens: each thing is counted, and there are runs.
#[test]
fn on_a_bad_line_the_machine_never_moves_outside_a_run() {
    let mut tally = Tally::default();
    for seed in 1..=60 {
        let bad = [30, 100, 300, 1000][seed as usize % 4];
        talk(seed, 40_000, bad, seed % 3 != 0, &mut tally);
    }
    assert!(tally.runs >= 1000 && tally.driven >= 100_000, "{tally:#?}");
    for (what, least) in [
        ("lost", 1000),
        ("changed", 1000),
        ("added", 1000),
        ("dead for a while", 1000),
        ("said again", 1000),
        ("person's stop", 500),
        ("button", 200),
        ("wire", 200),
        ("fault", 200),
        ("machine restarted", 200),
        ("brain restarted", 200),
        ("Obeyed", 1000),
        ("Talk", 1000),
        ("Count", 1000),
        ("Held", 1),
        ("ended by Stop", 1000),
        ("ended by RanOut", 100),
        ("ended by Button", 100),
        ("ended by Wire", 100),
        ("ended by Fault", 100),
        ("ended by Asked", 100),
    ] {
        assert!(tally.of(what) >= least, "{what}: {tally:#?}");
    }
}

/// A brain and a machine with a run on, by a line that does nothing to the bytes and takes no
/// time. The machine's number and serial number are given.
fn in_a_run(number: u32, serial: u32) -> (brain::End, machine::End) {
    let mut brain = brain::End::new(70);
    let mut machine = machine::End::new(1, serial, 1000, things(), number);
    for turn in 0..5 {
        if brain.state() == brain::State::Ready {
            brain.start(HOLD as u16).unwrap();
        }
        turns(&mut brain, &mut machine, turn);
    }
    assert_eq!(brain.state(), brain::State::Running);
    (brain, machine)
}

/// One turn of the brain's, and the machine's answer. Gives what the machine then drives.
fn turns(brain: &mut brain::End, machine: &mut machine::End, now: u64) -> Option<Aims> {
    let message = brain.say();
    let answer = machine.hear(&sees(now), &message).unwrap();
    brain.hear(&answer);
    machine.look(&sees(now)).copied()
}

/// How long the machine is driven after a person's stop, when none of the brain's Stops ever
/// comes and the line holds back what was sent before as long as it likes, in any order, and says
/// it again: for less than two holds. The last target it took holds for one, and the one that was
/// on its way, if it comes before that is over, for another. Thrown, the longest comes near that.
#[test]
fn what_was_sent_before_a_stop_drives_for_two_holds_at_the_most() {
    let dice = &mut Dice(3);
    let (mut longest, mut driven) = (0, 0);
    for _ in 0..4000 {
        let (mut brain, mut machine) = in_a_run(dice.roll() as u32, 2);
        let mut on_its_way: Vec<(u64, Message)> = Vec::new();
        let stop = 5 + dice.below(4 * TURN);
        let mut to = 0;
        for now in 5..stop + 4 * HOLD {
            if now == stop {
                brain.stop();
            }
            if now % 5 == 0 && now < stop {
                to += 1;
                // The app asks at each turn, and is told when it can't.
                let _ = brain.target(HOLD as u16, aims(to));
                let message = brain.say();
                for _ in 0..=dice.below(3) {
                    let held_back = [0, dice.below(2 * HOLD)][dice.below(2) as usize];
                    on_its_way.push((now + held_back, message));
                }
            }
            let (come, rest): (Vec<_>, Vec<_>) =
                on_its_way.into_iter().partition(|(due, _)| *due <= now);
            on_its_way = rest;
            for (_, message) in come {
                let answer = machine.hear(&sees(now), &message).unwrap();
                if now < stop {
                    brain.hear(&answer);
                }
            }
            if machine.look(&sees(now)).is_some() && now >= stop {
                driven += 1;
                longest = longest.max(now - stop);
            }
        }
    }
    assert!(driven > 100_000, "{driven}");
    assert!((2 * HOLD - 10..2 * HOLD).contains(&longest), "{longest}");
}

/// The plug comes out of one machine and goes into another between one message and the next. The
/// other is as near the same as can be: of the same kind with another serial number, or the other
/// way round, with the same two numbers and the same count, and in a run of its own. It refuses
/// the next target, the brain stops it, and nothing it was sent for the first has moved it.
#[test]
fn another_machine_in_its_place_refuses_what_was_for_the_first() {
    for (kind, serial) in [(1, 3), (2, 2)] {
        let (mut brain, mut first) = in_a_run(50, 2);
        brain.target(HOLD as u16, aims(7)).unwrap();
        assert_eq!(turns(&mut brain, &mut first, 5), Some(aims(7)));

        let mut its_own = brain::End::new(70);
        let mut other = machine::End::new(kind, serial, 1000, things(), 50);
        for turn in 0..5 {
            if its_own.state() == brain::State::Ready {
                its_own.start(HOLD as u16).unwrap();
            }
            turns(&mut its_own, &mut other, turn);
        }
        its_own.target(HOLD as u16, aims(8)).unwrap();
        assert_eq!(turns(&mut its_own, &mut other, 5), Some(aims(8)));

        brain.target(HOLD as u16, aims(9)).unwrap();
        let target = brain.say();
        assert!(matches!(target, Message::Target { .. }));
        let answer = other.hear(&sees(6), &target).unwrap();
        let Message::Status { said, .. } = &answer else {
            panic!("{answer:?}");
        };
        assert_eq!(said.answer, Answer::Machine);
        assert_eq!(other.look(&sees(6)), Some(&aims(8)), "its own, as before");
        // It is the first's in all but whose it is: that one obeys it.
        assert!(first.hear(&sees(6), &target).is_some());
        assert_eq!(first.look(&sees(6)), Some(&aims(9)));

        brain.hear(&answer);
        assert!(matches!(brain.state(), brain::State::Stopping { .. }));
        assert_eq!(turns(&mut brain, &mut other, 7), None);
        assert_eq!(brain.state(), brain::State::Asking);
    }
}

/// The button is pressed and let go, the wire opens or a fault comes for less than one message, in
/// a run with an app that goes on asking. The machine stops, and moves no more until a person
/// starts it, however long the brain and the app go on.
#[test]
fn a_button_or_a_plug_let_go_starts_nothing() {
    for which in 0..3 {
        let (mut brain, mut machine) = in_a_run(50, 2);
        brain.target(HOLD as u16, aims(7)).unwrap();
        assert_eq!(turns(&mut brain, &mut machine, 5), Some(aims(7)));
        let seen = machine::Sees {
            button: which == 0,
            open: which == 1,
            fault: if which == 2 { 1 } else { 0 },
            ..sees(6)
        };
        assert_eq!(machine.look(&seen), None);
        let mut asked = 0;
        for turn in 7..1000 {
            asked += u32::from(brain.target(HOLD as u16, aims(8)).is_ok());
            assert_eq!(turns(&mut brain, &mut machine, turn), None, "{turn}");
        }
        assert!(asked > 0, "the app asked before the brain had heard");
        assert_eq!(brain.state(), brain::State::Ready);
        brain.start(HOLD as u16).unwrap();
        turns(&mut brain, &mut machine, 1000);
        brain.target(HOLD as u16, aims(9)).unwrap();
        assert_eq!(turns(&mut brain, &mut machine, 1001), Some(aims(9)));
    }
}
