//! The simulated controller's Modbus face: what it answers on its serial line, in RTU mode. It
//! shares no code with the pump guard, whose frames it answers.
//!
//! It holds two things, both read-only: input register 0, the tank's level in millimetres, and
//! discrete input 0, whether the pump is running. A request for anything else gets the exception
//! the specification gives, and a frame that is not whole, or is for another unit, gets no answer
//! ("MODBUS Application Protocol Specification V1.1b3", 6.2, 6.4 and 7; "MODBUS over Serial Line
//! Specification and Implementation Guide V1.02", 2.5.1; modbus.org, read 2026-12-25).

use crate::Well;

/// The controller's address on the line.
const UNIT: u8 = 1;

const READ_DISCRETE_INPUTS: u8 = 0x02;
const READ_INPUT_REGISTERS: u8 = 0x04;

const ILLEGAL_FUNCTION: u8 = 0x01;
const ILLEGAL_DATA_ADDRESS: u8 = 0x02;
const ILLEGAL_DATA_VALUE: u8 = 0x03;

/// The CRC of the guide's 6.2.2, a bit at a time.
fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xFFFF, |crc, byte| {
        (0..8).fold(crc ^ u16::from(*byte), |crc, _| {
            if crc & 1 == 1 {
                (crc >> 1) ^ 0xA001
            } else {
                crc >> 1
            }
        })
    })
}

fn framed(body: &[u8]) -> Vec<u8> {
    [body, &crc16(body).to_le_bytes()].concat()
}

impl Well {
    /// The tank's level as the register gives it: whole millimetres, to the nearest, and no more
    /// than 16 bits hold, which is where `as` stops.
    pub fn level_register(&self) -> u16 {
        (self.level_m() * 1000.0).round() as u16
    }

    /// The controller's answer to the frame `request`, if it gives one. Answering changes
    /// nothing in the well.
    pub fn answer(&self, request: &[u8]) -> Option<Vec<u8>> {
        let (body, crc) = request.split_last_chunk::<2>()?;
        if crc16(body).to_le_bytes() != *crc {
            return None;
        }
        let (&unit, pdu) = body.split_first()?;
        if unit != UNIT {
            return None;
        }
        let (&function, data) = pdu.split_first()?;
        let exception = |code| Some(framed(&[UNIT, function | 0x80, code]));
        let most = match function {
            READ_DISCRETE_INPUTS => 2000,
            READ_INPUT_REGISTERS => 125,
            _ => return exception(ILLEGAL_FUNCTION),
        };
        // A read is an address and a quantity, two bytes each; one of another length is no frame.
        let &[address_high, address_low, quantity_high, quantity_low] = data else {
            return None;
        };
        let quantity = u16::from_be_bytes([quantity_high, quantity_low]);
        if quantity == 0 || quantity > most {
            return exception(ILLEGAL_DATA_VALUE);
        }
        if [address_high, address_low] != [0, 0] || quantity != 1 {
            return exception(ILLEGAL_DATA_ADDRESS);
        }
        let [high, low] = self.level_register().to_be_bytes();
        Some(match function {
            READ_INPUT_REGISTERS => framed(&[UNIT, function, 2, high, low]),
            _ => framed(&[UNIT, function, 1, u8::from(self.pump_running())]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Levels, Site};
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;
    use tentzhen_pump_guard::{
        Answer, Clock, Damaged, Line, Poll, Port, Read, Status, Turn, WORDS, Watch, Words, seen,
    };

    fn well(level_m: f64) -> Well {
        let levels = Levels {
            on_below_m: 3.0,
            off_above_m: 5.0,
        };
        Well::new(Site::bench(), levels, level_m)
    }

    /// The guide's worked example, as in the pump guard's own test of its own CRC.
    #[test]
    fn the_crc_is_the_guide_s_for_its_own_example() {
        assert_eq!(crc16(&[0x02, 0x07]), 0x1241);
    }

    /// The two reads, as bytes written out by hand with CRCs worked out apart from this crate (a
    /// Python script of the guide's procedure, 2026-12-25): the tank at 1234 mm, and the pump
    /// stopped and then running.
    #[test]
    fn the_two_reads_are_answered() {
        let tank = [0x01, 0x04, 0x00, 0x00, 0x00, 0x01, 0x31, 0xCA];
        let pump = [0x01, 0x02, 0x00, 0x00, 0x00, 0x01, 0xB9, 0xCA];
        let mut well = well(1.234);
        assert_eq!(
            well.answer(&tank).unwrap(),
            [0x01, 0x04, 0x02, 0x04, 0xD2, 0x3B, 0xAD]
        );
        assert_eq!(
            well.answer(&pump).unwrap(),
            [0x01, 0x02, 0x01, 0x00, 0xA1, 0x88]
        );
        well.step(1.0);
        assert!(well.pump_running());
        assert_eq!(
            well.answer(&pump).unwrap(),
            [0x01, 0x02, 0x01, 0x01, 0x60, 0x48]
        );
    }

    /// The register is whole millimetres, to the nearest, and stops at what 16 bits hold.
    #[test]
    fn the_level_is_given_in_whole_millimetres() {
        for (level_m, register) in [
            (0.0, 0),
            (0.0004, 0),
            (0.0006, 1),
            (5.9996, 6000),
            (65.535, 65535),
            (70.0, 65535),
        ] {
            assert_eq!(well(level_m).level_register(), register, "{level_m}");
        }
    }

    /// What it has no answer for, and what it refuses, each with the exception the specification
    /// gives: a function it doesn't have, among them every write; a quantity outside the
    /// function's range; and an address or a quantity past the one thing it holds.
    #[test]
    fn anything_else_is_refused_or_gets_no_answer() {
        let well = well(4.0);
        let silent: [&[u8]; 6] = [
            &[],
            &[0x01],
            &[0x01, 0x04, 0x00, 0x00, 0x00, 0x01, 0x31, 0xCB],
            &framed(&[0x02, 0x04, 0x00, 0x00, 0x00, 0x01]),
            &framed(&[0x01, 0x04, 0x00, 0x00, 0x00]),
            &framed(&[0x01, 0x04, 0x00, 0x00, 0x00, 0x01, 0x00]),
        ];
        for request in silent {
            assert_eq!(well.answer(request), None, "{request:02x?}");
        }
        let refused: [(&[u8], u8); 13] = [
            (&[0x01, 0x03, 0x00, 0x00, 0x00, 0x01], 0x01),
            (&[0x01, 0x05, 0x00, 0x00, 0xFF, 0x00], 0x01),
            (&[0x01, 0x06, 0x00, 0x00, 0x00, 0x01], 0x01),
            (&[0x01, 0x0F, 0x00, 0x00, 0x00, 0x01, 0x01, 0x01], 0x01),
            (
                &[0x01, 0x10, 0x00, 0x00, 0x00, 0x01, 0x02, 0x00, 0x01],
                0x01,
            ),
            (&[0x01, 0x08, 0x00, 0x04, 0x00, 0x00], 0x01),
            (&[0x01, 0x04, 0x00, 0x00, 0x00, 0x00], 0x03),
            (&[0x01, 0x04, 0x00, 0x00, 0x00, 0x7E], 0x03),
            (&[0x01, 0x02, 0x00, 0x00, 0x07, 0xD1], 0x03),
            (&[0x01, 0x04, 0x00, 0x01, 0x00, 0x01], 0x02),
            (&[0x01, 0x04, 0x01, 0x00, 0x00, 0x01], 0x02),
            (&[0x01, 0x04, 0x00, 0x00, 0x00, 0x02], 0x02),
            (&[0x01, 0x02, 0x00, 0x00, 0x07, 0xD0], 0x02),
        ];
        for (body, code) in refused {
            let answer = framed(&[0x01, body[1] | 0x80, code]);
            assert_eq!(well.answer(&framed(body)), Some(answer), "{body:02x?}");
        }
        // Every function code but the two reads, so every write there is or could be.
        for function in (0..=255).filter(|f| ![0x02, 0x04].contains(f)) {
            let answer = framed(&[0x01, function | 0x80, 0x01]);
            let request = framed(&[0x01, function, 0x00, 0x00, 0x00, 0x01]);
            assert_eq!(well.answer(&request), Some(answer), "{function:#04x}");
        }
        // One exception as bytes written out by hand, its CRC worked out apart from this crate.
        assert_eq!(
            well.answer(&framed(&[0x01, 0x04, 0x00, 0x01, 0x00, 0x01]))
                .unwrap(),
            [0x01, 0x84, 0x02, 0xC2, 0xC1]
        );
    }

    /// The pump guard's line with the well on the other end of it: what the guard sends is
    /// answered at once.
    struct Wire<'a> {
        well: &'a Well,
        sent: Vec<u8>,
        coming: VecDeque<u8>,
    }

    impl Port for Wire<'_> {
        fn put(&mut self, byte: u8) {
            self.sent.push(byte);
            if let Some(answer) = self.well.answer(&self.sent) {
                self.coming.extend(answer);
                self.sent.clear();
            }
        }
        fn get(&mut self) -> Result<Option<u8>, Damaged> {
            Ok(self.coming.pop_front())
        }
    }

    /// The pump guard's own code reads the well: each of its reads, sent through its `Line`, is
    /// answered, and it takes the answer as the well's level and its pump, as the well runs
    /// through a start.
    #[test]
    fn the_pump_guard_reads_the_well() {
        let mut well = well(3.00005);
        for _ in 0..4 {
            let mut line = Line::new(Wire {
                well: &well,
                sent: Vec::new(),
                coming: Default::default(),
            });
            line.ask(Read::TankLevel).unwrap();
            let millimetres = well.level_register();
            assert_eq!(line.poll(), Poll::Answer(Answer::TankLevel { millimetres }));
            line.ask(Read::PumpRunning).unwrap();
            let running = well.pump_running();
            assert_eq!(line.poll(), Poll::Answer(Answer::PumpRunning(running)));
            well.step(1.0);
        }
        assert!(well.pump_running());
        assert_eq!(well.level_register(), 3000);
    }

    /// A well the test, the wire and the clock all hold, and whether its controller answers.
    struct Bench {
        well: RefCell<Well>,
        answers: Cell<bool>,
    }

    /// The controller's end of the line, answering at once while it answers at all.
    struct Shared {
        bench: Rc<Bench>,
        sent: Vec<u8>,
        coming: VecDeque<u8>,
    }

    impl Port for Shared {
        fn put(&mut self, byte: u8) {
            self.sent.push(byte);
            if let Some(answer) = self.bench.well.borrow().answer(&self.sent) {
                self.sent.clear();
                if self.bench.answers.get() {
                    self.coming.extend(answer);
                }
            }
        }
        fn get(&mut self) -> Result<Option<u8>, Damaged> {
            Ok(self.coming.pop_front())
        }
    }

    /// The well's own seconds, as ticks.
    struct Seconds(Rc<Bench>);

    impl Clock for Seconds {
        fn now(&mut self) -> u64 {
            self.0.well.borrow().time_s() as u64
        }
    }

    struct Page([u32; WORDS]);

    impl Words for Page {
        fn read(&self, index: usize) -> u32 {
            self.0[index]
        }
        fn write(&mut self, index: usize, value: u32) {
            self.0[index] = value;
        }
    }

    /// The pump guard's watch on the well, four turns a second through a pump start, with no gap
    /// kept between frames, the clock here counting whole seconds: each second's round puts the
    /// well's level and its pump on the page. Then the controller stops
    /// answering, and the page says silent once the watch's five seconds of patience are up, and
    /// not before.
    #[test]
    fn the_pump_guard_watches_the_well() {
        let bench = Rc::new(Bench {
            well: RefCell::new(well(3.00005)),
            answers: Cell::new(true),
        });
        let wire = Shared {
            bench: bench.clone(),
            sent: Vec::new(),
            coming: VecDeque::new(),
        };
        let mut watch = Watch::new(wire, Seconds(bench.clone()), 5, 0);
        let mut page = Page([0; WORDS]);
        let mut started = false;
        for round in 1..=6 {
            let heard = Status::Heard {
                tank_millimetres: bench.well.borrow().level_register(),
                pump_running: bench.well.borrow().pump_running(),
            };
            started |= bench.well.borrow().pump_running();
            assert_eq!(watch.turn(&mut page), Turn::Asked(Read::TankLevel));
            assert_eq!(watch.turn(&mut page), Turn::Resting);
            assert_eq!(watch.turn(&mut page), Turn::Asked(Read::PumpRunning));
            assert_eq!(watch.turn(&mut page), Turn::Published(heard));
            let seen = seen(&page).unwrap();
            assert_eq!((seen.count, seen.status), (2 * round, heard));
            bench.well.borrow_mut().step(1.0);
        }
        assert!(started);

        bench.answers.set(false);
        assert_eq!(watch.turn(&mut page), Turn::Asked(Read::TankLevel));
        for _ in 0..4 {
            bench.well.borrow_mut().step(1.0);
            assert_eq!(watch.turn(&mut page), Turn::Waiting);
            assert!(matches!(seen(&page).unwrap().status, Status::Heard { .. }));
        }
        bench.well.borrow_mut().step(1.0);
        assert_eq!(watch.turn(&mut page), Turn::Published(Status::Silent));
        assert_eq!(seen(&page).unwrap().status, Status::Silent);
    }
}
