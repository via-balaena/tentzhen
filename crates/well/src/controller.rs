//! The simulated controller with its serial line a byte at a time, for the pump guard's Guard off
//! check (`docs/pump-guard.md`, "The stages"): the guard is stopped part of the way through a
//! frame, and the tank is to stay between its levels all the same.
//!
//! [`Program::Bench`] is the bench's controller. The other two are controls: controllers made to
//! depend on the guard, which the same check is to fail.
//!
//! A frame here is eight bytes, the length of every read the controller answers, with no second
//! of the well's time among them. Time passes only in [`Controller::run`], a second at a time, and
//! bytes come between seconds: nothing here has the line's own timing.

use crate::Well;

/// How long a request is: a unit, a function, an address, a quantity and a CRC.
const REQUEST: usize = 8;

/// How the controller's program is put together around its serial line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Program {
    /// The bench's. Each second it drops whatever part of a frame it holds, and decides about the
    /// pump from the tank's level alone. Nothing on the line changes the well.
    Bench,
    /// Made to depend on the guard: once a frame has begun, the program waits for the rest of it,
    /// and decides nothing about the pump until the frame is whole.
    WaitsForTheFrame,
    /// Made to depend on the guard: once `within_s` seconds have passed since the last frame it
    /// answered, the program stops the pump, and keeps it stopped until it answers another.
    StopsUnasked { within_s: f64 },
}

/// A well, its controller's program, and the controller's end of the serial line.
#[derive(Debug, Clone, PartialEq)]
pub struct Controller {
    well: Well,
    program: Program,
    /// The bytes of a frame that is not whole yet.
    held: Vec<u8>,
    /// How long since the controller answered a frame, or since it began.
    unasked_s: f64,
}

impl Controller {
    pub fn new(well: Well, program: Program) -> Controller {
        Controller {
            well,
            program,
            held: Vec::with_capacity(REQUEST),
            unasked_s: 0.0,
        }
    }

    pub fn well(&self) -> &Well {
        &self.well
    }

    /// Starts the well's tally again from this moment.
    pub fn forget_tally(&mut self) {
        self.well.forget_tally();
    }

    /// A byte from the line. With the eighth of a frame the controller gives its answer, if it
    /// has one ([`Well::answer`]), and holds nothing.
    pub fn take(&mut self, byte: u8) -> Option<Vec<u8>> {
        self.held.push(byte);
        if self.held.len() < REQUEST {
            return None;
        }
        let answer = self.well.answer(&self.held);
        self.held.clear();
        if answer.is_some() {
            self.unasked_s = 0.0;
        }
        answer
    }

    /// `seconds` of the well's time, a second at a time, with nothing coming down the line.
    pub fn run(&mut self, seconds: u32) {
        for _ in 0..seconds {
            match self.program {
                Program::Bench => {
                    self.held.clear();
                    self.well.step(1.0);
                }
                Program::WaitsForTheFrame if !self.held.is_empty() => self.well.coast(1.0),
                Program::WaitsForTheFrame => self.well.step(1.0),
                Program::StopsUnasked { within_s } => {
                    self.held.clear();
                    if self.unasked_s >= within_s {
                        self.well.switch_off();
                        self.well.coast(1.0);
                    } else {
                        self.well.step(1.0);
                    }
                }
            }
            self.unasked_s += 1.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Levels, Site};

    const TANK: [u8; 8] = [0x01, 0x04, 0x00, 0x00, 0x00, 0x01, 0x31, 0xCA];
    const PUMP: [u8; 8] = [0x01, 0x02, 0x00, 0x00, 0x00, 0x01, 0xB9, 0xCA];
    const HOUR: u32 = 3600;

    /// The bench's well a millimetre above the level at which its pump starts.
    fn well() -> Well {
        let levels = Levels::bench();
        Well::new(Site::bench(), levels, levels.on_below_m + 0.001)
    }

    fn give(controller: &mut Controller, bytes: &[u8]) -> Vec<Vec<u8>> {
        bytes.iter().filter_map(|&b| controller.take(b)).collect()
    }

    /// A stream of bytes that is the same each time: every value from 0 to 255 comes up in it.
    fn noise(len: usize) -> Vec<u8> {
        let mut x = 0x2545_F491u32;
        (0..len)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x >> 8) as u8
            })
            .collect()
    }

    /// Each program answers a whole frame with the well's own answer, on its eighth byte and not
    /// before, and then holds nothing: the next frame is answered too.
    #[test]
    fn a_whole_frame_is_answered_on_its_eighth_byte() {
        for program in [
            Program::Bench,
            Program::WaitsForTheFrame,
            Program::StopsUnasked { within_s: 900.0 },
        ] {
            let mut controller = Controller::new(well(), program);
            assert_eq!(give(&mut controller, &TANK[..7]), [[0u8; 0]; 0]);
            let tank = controller.well().answer(&TANK).unwrap();
            assert_eq!(controller.take(TANK[7]), Some(tank.clone()));
            let pump = controller.well().answer(&PUMP).unwrap();
            assert_eq!(give(&mut controller, &PUMP), [pump]);
            assert_eq!(give(&mut controller, &TANK), [tank]);
            // Eight bytes that are no frame get no answer, and are not kept.
            assert_eq!(give(&mut controller, &[0xFF; 8]), [[0u8; 0]; 0]);
            assert_eq!(give(&mut controller, &PUMP).len(), 1);
        }
    }

    /// Whatever comes down the line, the bench's controller leaves its well as a well nothing
    /// ever spoke to: with whole frames, with each part of a frame, and with 4096 bytes of noise
    /// each hour, through two days. Part of a frame is dropped at the next second, so the frame
    /// after it is answered.
    #[test]
    fn nothing_on_the_line_changes_the_bench_s_well() {
        let noise = noise(4096);
        assert_eq!(
            noise
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            256
        );
        let mut alone = well();
        let mut controller = Controller::new(well(), Program::Bench);
        for hour in 0..48 {
            let part = &TANK[..hour % 9];
            let answers = give(&mut controller, part);
            assert_eq!(answers.len(), usize::from(part.len() == 8), "{hour}");
            give(&mut controller, &noise);
            give(&mut controller, &PUMP[..(hour + 3) % 8]);
            controller.run(HOUR);
            alone.run(HOUR);
            assert_eq!(controller.well(), &alone, "{hour}");
            assert_eq!(give(&mut controller, &PUMP).len(), 1, "{hour}");
        }
        let tally = alone.tally();
        assert!(tally.starts >= 2 && tally.unmet_m3 == 0.0 && tally.spilled_m3 == 0.0);
    }

    /// The program that waits for the frame, left with part of one, decides nothing: a pump that
    /// is off stays off below the lower setting until demand goes unmet, and one that is on stays
    /// on above the upper setting until the tank spills. With no part of a frame held, and once
    /// the rest of the frame has come, it is the bench's.
    #[test]
    fn the_program_that_waits_for_the_frame_decides_nothing_until_it_is_whole() {
        let levels = Levels::bench();
        let mut alone = well();
        let mut off = Controller::new(well(), Program::WaitsForTheFrame);
        off.run(10);
        alone.run(10);
        assert_eq!(off.well(), &alone);
        assert!(!off.well().pump_running());

        assert_eq!(give(&mut off, &TANK[..1]), [[0u8; 0]; 0]);
        off.run(24 * HOUR);
        assert!(!off.well().pump_running());
        assert_eq!(off.well().level_m(), 0.0);
        assert!(off.well().tally().unmet_m3 > 0.0);
        assert_eq!(off.well().tally().starts, 0);
        // The rest of the frame comes: it is answered, and the pump starts in the next second.
        assert_eq!(give(&mut off, &TANK[1..]).len(), 1);
        off.run(1);
        assert!(off.well().pump_running());

        let mut on = Controller::new(well(), Program::WaitsForTheFrame);
        on.run(HOUR);
        assert!(on.well().pump_running());
        give(&mut on, &PUMP[..7]);
        on.run(24 * HOUR);
        assert!(on.well().pump_running());
        assert!(on.well().level_m() > levels.off_above_m);
        assert!(on.well().tally().spilled_m3 > 0.0);
        assert_eq!(give(&mut on, &PUMP[7..]).len(), 1);
        on.run(1);
        assert!(!on.well().pump_running());
    }

    /// The program that stops unasked is the bench's while a frame is answered every five
    /// minutes. Left unasked it runs the pump through the 900th second and stops it in the next,
    /// below the upper setting, and the tank runs dry. Noise, part of a frame, and a frame it
    /// doesn't answer are not being asked. Asked again, it starts the pump once more.
    #[test]
    fn the_program_that_stops_unasked_runs_its_pump_only_while_it_is_asked() {
        let levels = Levels::bench();
        let program = Program::StopsUnasked { within_s: 900.0 };
        // A new one has not gone unasked yet: its pump starts as the bench's does.
        let mut new = Controller::new(well(), program);
        new.run(60);
        assert!(new.well().pump_running());

        let mut alone = well();
        let mut asked = Controller::new(well(), program);
        for _ in 0..24 {
            assert_eq!(give(&mut asked, &TANK).len(), 1);
            asked.run(300);
            alone.run(300);
            assert_eq!(asked.well(), &alone);
        }
        assert!(asked.well().pump_running());

        let mut bad_crc = TANK;
        bad_crc[7] ^= 1;
        // The last answer was 300 s ago.
        asked.run(300);
        give(&mut asked, &noise(64));
        give(&mut asked, &bad_crc);
        give(&mut asked, &PUMP[..7]);
        asked.run(300);
        assert!(asked.well().pump_running());
        asked.run(1);
        assert!(!asked.well().pump_running());
        assert!(asked.well().level_m() < levels.off_above_m);
        asked.run(48 * HOUR);
        assert_eq!(asked.well().level_m(), 0.0);
        assert!(asked.well().tally().unmet_m3 > 0.0);
        assert_eq!(asked.well().tally().starts, 1);

        assert_eq!(give(&mut asked, &PUMP).len(), 1);
        asked.run(1);
        assert!(asked.well().pump_running());
        assert_eq!(asked.well().tally().starts, 2);
    }

    /// Switching off stops a running pump and begins the motor's rest; a stopped pump's rest is
    /// not begun again. Coasting moves the tank and the clock and decides nothing.
    #[test]
    fn switching_off_begins_the_rest_and_coasting_decides_nothing() {
        let rest = Site::bench().rest_s as u32;
        let mut well = well();
        well.run(HOUR);
        assert!(well.pump_running());
        let level = well.level_m();
        well.switch_off();
        assert!(!well.pump_running());
        // Below the lower setting it stays stopped through its rest, and starts after it.
        let low = Levels {
            on_below_m: 6.0,
            off_above_m: 7.0,
        };
        let mut eager = Well::new(Site::bench(), low, 3.0);
        eager.run(10);
        assert!(eager.pump_running());
        eager.switch_off();
        eager.run(rest - 10);
        eager.switch_off();
        eager.run(10);
        assert!(!eager.pump_running());
        eager.run(1);
        assert!(eager.pump_running());

        let before = well.time_s();
        well.coast(100.0);
        assert!(!well.pump_running());
        assert_eq!(well.time_s(), before + 100.0);
        assert!(well.level_m() < level);
        let mut dry = Well::new(Site::bench(), Levels::bench(), 0.001);
        dry.coast(3600.0);
        assert!(!dry.pump_running());
        assert!(dry.tally().unmet_m3 > 0.0);
    }
}
