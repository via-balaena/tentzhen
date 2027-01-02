//! The JH7110's pulse block, the VisionFive 2's chip, for the one partition that is to set it:
//! seL4's device tree for the Star64 lists `pwm@120d0000` (`tools/dts/star64.dts`, seL4 at
//! 3338f802). It makes the pulses that a table with no controllers would step its motors with
//! (`docs/massage-table.md`, "A table with no controllers, step by step").
//!
//! The block's first output is a count that goes up with a clock, a pin that goes high when the
//! count reaches one number and low when it reaches another, where the count begins again. What
//! each register is and its bits come from the chip maker's driver, read and not copied
//! (`pwm-starfive-ptc.c` at 6d6aee0, read 2027-01-02): the count at 0x0, the count at which the
//! pin goes high at 0x4, the count at which it goes low at 0x8, and its control at 0xc, whose
//! first bit has it count and whose fourth lets its output out.
//!
//! [`Pulses::set`] begins a rate as the build tool wrote one from U-Boot's prompt when the
//! block's pulses were measured on the board (record `2027-01-02-vf2-pico2w-pulses`): the two
//! numbers, the count to nothing, and the control to run, with the block standing still until
//! all is written. A pulse then took one count more than the number written, at each of four
//! rates. It writes nothing when the rate asked for is the one that is set: written again while
//! it ran, the same rate gave times of up to twice a pulse's (the same record).
//!
//! **Every pulse is whole.** To end the pulses, or to change their rate, the count at which the
//! pin goes high is written to one the block never comes to ([`NEVER`]), with the block left
//! counting: the pulse that is out goes on to its end, and no other begins. The block is made
//! to stand still at a later call, once a whole pulse's time has gone by, and only then is
//! another rate begun. So the pin is low whenever the block stands still, and a change of rate
//! has a gap of a call and a pulse in it. [`Pulses::stopped`] brings the pin low first of all,
//! whatever the block did before: it has the block count once with its pin set to go low at
//! once and high never.
//!
//! **The pulses are counted** ([`Pulses::sent`]). The block counts no pulses itself. But its
//! count can be read, and says how far into a pulse it is; and the part's own clock, read
//! before and after, says how many of the block's counts can have gone by since the rate
//! began, to within a few. If one number alone among those leaves the count that was read, that
//! is how many went by, and so how many times the pin went high. It is looked at before the
//! write that ends the pulses and after it, and not written while the count is just short of
//! where the pin goes high, so that the two looks are on one side of that. A part that was held
//! up between its looks tells a least and a most. A look in which no number leaves the count
//! that was read, with time enough for one alone, says that the block's clock is not what the
//! part was told ([`Pulses::stopped`]'s `hz`): from then on the count is not known, and is told
//! as that.
//!
//! What the pin and the count do at the two numbers is from the open design that the maker's
//! driver names the block's registers after, the OpenCores PTC core (`rtl/verilog/ptc_top.v`
//! in the copy at `freecores/ptc` on GitHub, ab84924, read 2027-01-02, nothing taken from it):
//! at a count of the clock the pin goes low if the count is the second number, and high
//! otherwise if it is the first, and the count begins again after the second. Whether the
//! chip's block is that design inside is `unknown`.
//!
//! Nothing here touches the chip's clock controller, its reset controller or its pins, which the
//! partition is not given: a block whose clock is off, which is held in reset, or whose output
//! is on no pin, makes no pulse that leaves the chip.
//!
//! `unknown`, besides: that the block's clock and the part's are made from one crystal, so that
//! `hz` is theirs exactly. That a partition's writes do what U-Boot's did, and that the block's
//! count reads back whole while it runs, no test here sees.
//!
//! The device is reached through [`Block`], so the driver is tested on the host against a model
//! of it (the tests below), and runs on seL4 against the mapped device ([`Mmio`]). It ran on the
//! board twice, once on each kernel. On the one that prints, the count it told was a meter's
//! (record `2027-01-02-vf2-pico2w-counted`). On the one that does not, its four rates came at the
//! times that U-Boot's writes gave (record `2027-01-02-vf2-pico2w-rates`).
#![cfg_attr(not(test), no_std)]

/// Its count, written, and read.
pub const COUNT: usize = 0x0;
/// The count at which the pin goes high, written.
pub const HIGH_AT: usize = 0x4;
/// The count at which the pin goes low and the count begins again, written.
pub const LOW_AT: usize = 0x8;
/// Its control, written: [`RUNS`], or nothing.
pub const CONTROL: usize = 0xc;
/// In [`CONTROL`]: it counts, and its output is let out.
pub const RUNS: u32 = 1 << 0 | 1 << 3;
/// In [`HIGH_AT`]: a count the block never comes to, since its count begins again at
/// [`LOW_AT`]'s, which is less. Its pin goes high no more.
pub const NEVER: u32 = u32::MAX;

/// How many of the block's counts a look may be out by: the part's clock is read to one of its
/// own ticks, which is two of the block's counts and a little, four times for a look, and the
/// block may take a write or give a count a tick late.
pub const SLACK: u64 = 12;
/// How near under the count at which the pin goes high a look is too near, in counts: the
/// write that ends the pulses is put off then, until the pin has gone high.
pub const NEAR: u64 = 128;
/// How many times a look is taken again for being too near.
pub const TRIES: usize = 64;

/// The block as the part that holds it has it: its registers, by offset in bytes, of which the
/// count alone is read, and that part's own clock.
pub trait Block {
    /// The block's count, read.
    fn count(&mut self) -> u32;
    fn write(&mut self, offset: usize, value: u32);
    /// The part's clock, in nanoseconds. It does not go back.
    fn now(&mut self) -> u64;
}

/// The block's registers, mapped into the partition's address space.
pub struct Mmio {
    base: *mut u32,
}

impl Mmio {
    /// # Safety
    ///
    /// `base` is mapped, uncached, to the registers of a JH7110's pulse block, to be read and
    /// written, for as long as this lives, and is a multiple of 4.
    pub unsafe fn new(base: *mut u8) -> Self {
        Self { base: base.cast() }
    }

    /// The block's count.
    pub fn count(&mut self) -> u32 {
        // SAFETY: `new`'s caller mapped the registers, and the count is the first of them.
        unsafe { core::ptr::read_volatile(self.base.byte_add(COUNT)) }
    }

    pub fn write(&mut self, offset: usize, value: u32) {
        assert!(
            [COUNT, HIGH_AT, LOW_AT, CONTROL].contains(&offset),
            "no register written at {offset:#x}"
        );
        // SAFETY: `new`'s caller mapped the registers, and the offset is one of the four.
        unsafe { core::ptr::write_volatile(self.base.byte_add(offset), value) }
    }
}

/// How many pulses went out: no fewer than the one, and no more than the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sent {
    pub least: u64,
    pub most: u64,
}

/// How many of a clock's counts go by in so many nanoseconds, at `hz` counts a second: whole
/// ones.
pub fn counts_in(hz: u64, nanoseconds: u64) -> u64 {
    let counts = u128::from(nanoseconds) * u128::from(hz) / 1_000_000_000;
    u64::try_from(counts).unwrap_or(u64::MAX)
}

/// How many times the pin has gone high when so many counts have gone by since a rate of
/// `counts` began with the pin low: once in each `counts` and one more, a count after the first
/// half of them.
pub fn rises(counts: u32, gone: u64) -> u64 {
    let counts = u64::from(counts);
    (gone + counts - counts / 2) / (counts + 1)
}

/// A look at the block's count while it runs, with the part's clock read before and after.
struct Look {
    /// What the count read.
    count: u64,
    /// How many counts can have gone by since the rate began, by the clock: no fewer than the
    /// one, and no more than the other.
    least: u64,
    most: u64,
    /// How many did, if one number alone between those leaves that count.
    gone: Option<u64>,
    /// Whether there was time for one such number alone, and none does: the block's clock is
    /// not what the part was told.
    astray: bool,
    /// The clock after it.
    after: u64,
}

impl Look {
    fn at(block: &mut impl Block, hz: u64, counts: u32, began: (u64, u64)) -> Self {
        let before = block.now();
        let count = u64::from(block.count());
        let after = block.now();
        let least = counts_in(hz, before.saturating_sub(began.1)).saturating_sub(SLACK);
        let most = counts_in(hz, after.saturating_sub(began.0)).saturating_add(SLACK);
        let pulse = u64::from(counts) + 1;
        // The first number from the least on that leaves this count.
        let first = least + (count % pulse + pulse - least % pulse) % pulse;
        let alone = most - least < pulse;
        let gone = (alone && count < pulse && first <= most).then_some(first);
        Self {
            count,
            least,
            most,
            gone,
            astray: alone && gone.is_none(),
            after,
        }
    }
}

/// What the block's first output does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    /// It stands still, with its pin low.
    Still,
    /// It makes pulses of so many counts, since a write that came between these two times.
    Runs { counts: u32, began: (u64, u64) },
    /// It counts on at that rate with its pin to go high no more, since before this time.
    Ends { counts: u32, since: u64 },
}

/// The block's first output: what it was last set to, and how many pulses it has made since
/// [`Pulses::stopped`].
pub struct Pulses {
    hz: u64,
    does: Does,
    sent: Option<Sent>,
}

impl Pulses {
    /// The block, made to stand still with its pin low, whatever it did before. `hz` is how
    /// many counts its clock makes in a second of the part's own clock.
    pub fn stopped(block: &mut impl Block, hz: u64) -> Self {
        block.write(CONTROL, 0);
        // One count with the pin to go low at it, and high never.
        block.write(HIGH_AT, NEVER);
        block.write(LOW_AT, 0);
        block.write(COUNT, 0);
        block.write(CONTROL, RUNS);
        block.write(CONTROL, 0);
        Self {
            hz,
            does: Does::Still,
            sent: Some(Sent::default()),
        }
    }

    /// The rate it makes pulses at, if it does.
    pub fn counts(&self) -> Option<u32> {
        match self.does {
            Does::Runs { counts, .. } => Some(counts),
            Does::Still | Does::Ends { .. } => None,
        }
    }

    /// Whether it stands still.
    pub fn still(&self) -> bool {
        self.does == Does::Still
    }

    /// How many pulses it has made up to the last that it was made to end, or none if that is
    /// not known: its count was once not where the part's clock had it.
    pub fn sent(&self) -> Option<Sent> {
        self.sent
    }

    /// Has it make pulses of `counts` of its clock, high for the second half of each, or stand
    /// still: with none, or with no counts. It is to be called again and again, as a part's
    /// turns come. Nothing is written if that is what it does. Pulses that are to end or to
    /// change are ended whole at this call, the block is made to stand still at a later one,
    /// when a pulse's time has gone by, and another rate is begun then.
    pub fn set(&mut self, block: &mut impl Block, counts: Option<u32>) {
        let counts = counts.filter(|counts| *counts > 0);
        match self.does {
            Does::Still => {}
            Does::Runs { counts: runs, .. } if counts == Some(runs) => return,
            Does::Runs { counts, began } => return self.ends(block, counts, began),
            Does::Ends { counts, since } => {
                let gone = counts_in(self.hz, block.now().saturating_sub(since));
                if gone <= u64::from(counts) + 1 + SLACK {
                    return;
                }
                block.write(CONTROL, 0);
                self.does = Does::Still;
            }
        }
        if let Some(counts) = counts {
            block.write(HIGH_AT, counts / 2);
            block.write(LOW_AT, counts);
            block.write(COUNT, 0);
            let before = block.now();
            block.write(CONTROL, RUNS);
            self.does = Does::Runs {
                counts,
                began: (before, block.now()),
            };
        }
    }

    /// Ends the pulses whole, and counts those that went out at this rate.
    fn ends(&mut self, block: &mut impl Block, counts: u32, began: (u64, u64)) {
        let high = u64::from(counts / 2);
        let mut before = Look::at(block, self.hz, counts, began);
        for _ in 0..TRIES {
            // Too near the count at which the pin goes high to say on which side of it the
            // write will fall.
            if before.count > high || high - before.count >= NEAR {
                break;
            }
            before = Look::at(block, self.hz, counts, began);
        }
        block.write(HIGH_AT, NEVER);
        let after = Look::at(block, self.hz, counts, began);
        let least = rises(counts, before.gone.unwrap_or(before.least));
        let most = rises(counts, after.gone.unwrap_or(after.most)).max(least);
        self.sent = match (before.astray || after.astray, self.sent) {
            (false, Some(sent)) => Some(Sent {
                least: sent.least + least,
                most: sent.most + most,
            }),
            _ => None,
        };
        self.does = Does::Ends {
            counts,
            since: after.after,
        };
    }
}

/// The first byte of a count that is told ([`Telling`]), its last, and the one between its two
/// numbers. The digits of a number are sixteens, the first the greatest, each with [`DIGIT`].
pub const BEGINS: u8 = 0x90;
pub const ENDS: u8 = 0x91;
pub const AND: u8 = 0x92;
pub const DIGIT: u8 = 0x80;

/// A count as it is told down a line that carries another's text: a byte at a time, each with
/// its top bit set, which no byte of that text has. It begins with [`BEGINS`] and ends with
/// [`ENDS`]. Between them are the least, [`AND`], and how many more the most is. A count that
/// is not known has nothing between them.
pub struct Telling {
    /// What was told last, or is being told.
    told: Option<Option<Sent>>,
    bytes: [u8; 35],
    from: usize,
    to: usize,
}

impl Default for Telling {
    fn default() -> Self {
        Self {
            told: None,
            bytes: [0; 35],
            from: 0,
            to: 0,
        }
    }
}

impl Telling {
    /// The next byte to send, if there is one: of the count that is being told, or, once that
    /// is told whole, the first of `sent`, if there is one and it is not what was told last.
    pub fn next(&mut self, sent: Option<Option<Sent>>) -> Option<u8> {
        if self.from == self.to {
            let sent = sent.filter(|sent| self.told != Some(*sent))?;
            (self.told, self.from, self.to) = (Some(sent), 0, 0);
            self.put(BEGINS);
            if let Some(sent) = sent {
                self.number(sent.least);
                self.put(AND);
                self.number(sent.most.saturating_sub(sent.least));
            }
            self.put(ENDS);
        }
        self.from += 1;
        Some(self.bytes[self.from - 1])
    }

    fn put(&mut self, byte: u8) {
        self.bytes[self.to] = byte;
        self.to += 1;
    }

    fn number(&mut self, number: u64) {
        let digits = (64 - number.leading_zeros()).div_ceil(4).max(1);
        for digit in (0..digits).rev() {
            self.put(DIGIT | (number >> (4 * digit) & 0xf) as u8);
        }
    }
}

/// Takes one byte of a line that carries counts among another's text. A byte of that text is
/// `Ok(None)`, and is the text's. A byte of a count is `Ok(None)` too, and is not, but for the
/// last of a count, which gives it. A count that is not told as [`Telling`] tells one is an
/// error.
#[derive(Default)]
pub struct Told {
    /// The numbers so far of a count that has begun, and the digits of the one that is read.
    begun: Option<(Option<u64>, u64, u32)>,
}

impl Told {
    /// Whether a byte is a count's, and not the text's.
    pub fn is_ours(byte: u8) -> bool {
        byte & 0x80 != 0
    }

    pub fn take(&mut self, byte: u8) -> Result<Option<Option<Sent>>, u8> {
        if !Self::is_ours(byte) {
            return Ok(None);
        }
        match (byte, self.begun) {
            (BEGINS, None) => self.begun = Some((None, 0, 0)),
            (ENDS, Some((None, _, 0))) => {
                self.begun = None;
                return Ok(Some(None));
            }
            (ENDS, Some((Some(least), more, 1..))) => {
                self.begun = None;
                let most = least.checked_add(more).ok_or(byte)?;
                return Ok(Some(Some(Sent { least, most })));
            }
            (AND, Some((None, least, 1..))) => self.begun = Some((Some(least), 0, 0)),
            (DIGIT..=0x8f, Some((first, number, digits @ 0..16))) => {
                let number = number << 4 | u64::from(byte & 0xf);
                self.begun = Some((first, number, digits + 1));
            }
            _ => return Err(byte),
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The block's clock in the model, in counts a second, and the part's, whose clock is read
    /// to one tick of its own (`brain/src/main.rs`, `Clock::now`).
    const HZ: u64 = 50_000_000;
    const PARTS: u64 = 24_000_000;

    /// A model of the block's first output, written from what the module's comment says of it,
    /// and of the part that holds it. At each count of the clock, while the block runs: the pin
    /// goes low if the count is the second number, and high otherwise if it is the first; and
    /// the count goes up by one, or begins again if it was the second number. So a pulse takes
    /// one count more than the number written, as it did on the board. Each time the pin goes
    /// high or low is kept, by how many counts had gone by. Each thing the part does, a read, a
    /// write or a look at its clock, takes [`Model::each`] counts, and the part may be held up
    /// besides.
    struct Model {
        hz: u64,
        count: u32,
        high_at: u32,
        low_at: u32,
        control: u32,
        pin: bool,
        gone: u64,
        rose: Vec<u64>,
        fell: Vec<u64>,
        written: Vec<(usize, u32)>,
        /// How many things the part has done, and how many counts each takes.
        acts: usize,
        each: u64,
        /// How many counts the part is held up before the write that ends the pulses, and
        /// before each read of the count.
        late: u64,
        slow: u64,
        /// How many counts the part is held up before the write that has the block run, and
        /// before its next look at its clock after that write.
        begins: u64,
        begun: u64,
        /// Whether the part's next look at its clock is the first after that write.
        ran: bool,
        /// What the block's count reads more than it is.
        more: u32,
    }

    impl Model {
        fn new() -> Self {
            Self {
                hz: HZ,
                count: 0,
                high_at: 0,
                low_at: 0,
                control: 0,
                pin: false,
                gone: 0,
                rose: Vec::new(),
                fell: Vec::new(),
                written: Vec::new(),
                acts: 0,
                each: 5,
                late: 0,
                slow: 0,
                begins: 0,
                begun: 0,
                ran: false,
                more: 0,
            }
        }

        /// One that makes pulses of 2,500 counts, and has for so many counts.
        fn running(gone: u64) -> Self {
            let mut model = Self {
                high_at: 1_250,
                low_at: 2_500,
                control: RUNS,
                ..Self::new()
            };
            model.pass(gone);
            model
        }

        fn one(&mut self) {
            if self.control & 1 != 0 {
                let (low, high) = (self.count == self.low_at, self.count == self.high_at);
                if low {
                    if self.pin {
                        self.fell.push(self.gone);
                    }
                    self.pin = false;
                } else if high {
                    if !self.pin {
                        self.rose.push(self.gone);
                    }
                    self.pin = true;
                }
                self.count = if low { 0 } else { self.count.wrapping_add(1) };
            }
            self.gone += 1;
        }

        /// So many counts of the block's clock go by. Whole pulses are not gone through count
        /// by count.
        fn pass(&mut self, mut counts: u64) {
            let pulse = u64::from(self.low_at) + 1;
            while counts > 0 {
                let whole = self.control & 1 != 0
                    && self.count == 0
                    && !self.pin
                    && self.high_at < self.low_at;
                if whole && counts >= pulse {
                    self.rose.push(self.gone + u64::from(self.high_at));
                    self.fell.push(self.gone + u64::from(self.low_at));
                    self.gone += pulse;
                    counts -= pulse;
                } else if self.control & 1 == 0 {
                    self.gone += counts;
                    counts = 0;
                } else {
                    self.one();
                    counts -= 1;
                }
            }
        }

        fn act(&mut self, held: u64) {
            self.pass(self.each + held);
            self.acts += 1;
        }

        /// How far apart the pin's rises were, in counts, and how long it was high each time.
        fn apart(&self) -> Vec<u64> {
            self.rose.windows(2).map(|pair| pair[1] - pair[0]).collect()
        }

        fn high(&self) -> Vec<u64> {
            assert_eq!(self.rose.len(), self.fell.len());
            (self.rose.iter().zip(&self.fell))
                .map(|(rose, fell)| fell - rose)
                .collect()
        }

        fn rises(&self) -> u64 {
            self.rose.len() as u64
        }
    }

    impl Block for Model {
        fn count(&mut self) -> u32 {
            self.act(self.slow);
            self.count + self.more
        }

        fn write(&mut self, offset: usize, value: u32) {
            let ends = (offset, value) == (HIGH_AT, NEVER) && self.control & 1 != 0;
            let runs = (offset, value) == (CONTROL, RUNS);
            self.act(match (ends, runs) {
                (true, _) => self.late,
                (_, true) => self.begins,
                _ => 0,
            });
            self.ran = runs;
            self.written.push((offset, value));
            match offset {
                COUNT => self.count = value,
                HIGH_AT => self.high_at = value,
                LOW_AT => self.low_at = value,
                CONTROL => self.control = value,
                _ => panic!("register {offset:#x} is not written"),
            }
        }

        fn now(&mut self) -> u64 {
            let held = if self.ran { self.begun } else { 0 };
            self.ran = false;
            self.act(held);
            let ticks = u128::from(self.gone) * u128::from(PARTS) / u128::from(self.hz);
            (ticks * 1_000 / 24) as u64
        }
    }

    /// A model that stands still, and the driver that made it so.
    fn still() -> (Model, Pulses) {
        let mut model = Model::new();
        let pulses = Pulses::stopped(&mut model, HZ);
        model.written.clear();
        (model, pulses)
    }

    /// Pulses of `counts` for `gone` counts of the clock, then ended, and the block made to
    /// stand still.
    fn run(model: &mut Model, pulses: &mut Pulses, counts: u32, gone: u64) {
        pulses.set(model, Some(counts));
        model.pass(gone);
        pulses.set(model, None);
        model.pass(u64::from(counts) + 200);
        pulses.set(model, None);
        assert!(pulses.still() && !model.pin);
    }

    fn exactly(number: u64) -> Option<Sent> {
        Some(Sent {
            least: number,
            most: number,
        })
    }

    #[test]
    fn the_words_are_where_the_driver_has_them() {
        assert_eq!([COUNT, HIGH_AT, LOW_AT, CONTROL], [0x0, 0x4, 0x8, 0xc]);
        assert_eq!((RUNS, NEVER), (0b1001, 0xffff_ffff));
    }

    /// A block that ran is made to stand still with its pin low, wherever in a pulse it was,
    /// and makes no pulse from then on.
    #[test]
    fn the_block_is_made_to_stand_still_with_its_pin_low_first() {
        for gone in [0, 1_000, 2_000, 2_501, 6_000] {
            let mut model = Model::running(gone);
            let (rose, was_high) = (model.rises(), model.pin);
            assert_eq!(was_high, gone % 2_501 > 1_250, "{gone}");
            let pulses = Pulses::stopped(&mut model, HZ);
            assert_eq!(
                model.written,
                [
                    (CONTROL, 0),
                    (HIGH_AT, NEVER),
                    (LOW_AT, 0),
                    (COUNT, 0),
                    (CONTROL, RUNS),
                    (CONTROL, 0)
                ]
            );
            model.pass(100_000);
            assert!(!model.pin && model.rises() == rose, "{gone}");
            assert!(pulses.still() && pulses.counts().is_none());
            assert_eq!(pulses.sent(), exactly(0));
        }
    }

    /// A rate is begun with the block standing still until all is written, and then each pulse
    /// takes one count more than the number, and is high for the second half of it.
    #[test]
    fn a_rate_is_begun_with_the_block_standing_still() {
        let (mut model, mut pulses) = still();
        pulses.set(&mut model, Some(2_500));
        assert_eq!(
            model.written,
            [
                (HIGH_AT, 1_250),
                (LOW_AT, 2_500),
                (COUNT, 0),
                (CONTROL, RUNS)
            ]
        );
        assert_eq!(pulses.counts(), Some(2_500));
        model.pass(25_010);
        assert_eq!(model.apart(), [2_501; 9]);
        assert_eq!(model.high(), [1_250; 10]);
    }

    /// The rate that is set, asked for again, has nothing done: no write, no read, no look at
    /// the clock. Nor has a block that stands still and is to.
    #[test]
    fn the_same_asked_again_does_nothing() {
        let (mut model, mut pulses) = still();
        pulses.set(&mut model, None);
        pulses.set(&mut model, Some(0));
        assert_eq!(model.acts, 6);
        pulses.set(&mut model, Some(2_500));
        let acts = model.acts;
        for _ in 0..3 {
            model.pass(10_000);
            pulses.set(&mut model, Some(2_500));
        }
        assert_eq!(model.acts, acts);
        assert_eq!(model.apart(), [2_501; 11]);
    }

    /// Pulses end whole, wherever in a pulse they are made to end: one write, of the count at
    /// which the pin goes high, and the block counts on. It is made to stand still at a later
    /// call, and not before a pulse's time has gone by.
    #[test]
    fn pulses_end_whole_and_the_block_stands_still_a_pulse_later() {
        for gone in (0..4_004).step_by(13) {
            let (mut model, mut pulses) = still();
            pulses.set(&mut model, Some(1_000));
            model.written.clear();
            model.pass(gone);
            pulses.set(&mut model, None);
            assert_eq!(model.written, [(HIGH_AT, NEVER)], "{gone}");
            assert!(!pulses.still() && pulses.counts().is_none());
            // Too soon, twice over.
            pulses.set(&mut model, None);
            model.pass(900);
            pulses.set(&mut model, None);
            assert_eq!(model.written.len(), 1, "{gone}");
            model.pass(200);
            pulses.set(&mut model, None);
            assert_eq!(model.written[1..], [(CONTROL, 0)], "{gone}");
            assert!(pulses.still());
            let rose = model.rises();
            model.pass(10_000);
            assert!(!model.pin && model.rises() == rose, "{gone}");
            assert!(model.high().iter().all(|high| *high == 500), "{gone}");
            assert_eq!(pulses.sent(), exactly(rose), "{gone}");
        }
    }

    /// The count is of the pin's own rises: at each of four rates, with the pulses made to end
    /// at every count of a pulse, or at many of them, early and late in a run.
    #[test]
    fn the_count_is_the_pin_s_own_wherever_in_a_pulse_the_pulses_end() {
        for (counts, step, long) in [
            (1_000, 1, 200_000_000),
            (2_500, 3, 50_000_000),
            (10_000, 11, 50_000_000),
            (50_000, 37, 50_000_000),
        ] {
            for base in [0, 3 * (u64::from(counts) + 1), long] {
                let by = if base == long { step * 97 } else { step };
                for into in (0..=u64::from(counts) + 1).step_by(by) {
                    let (mut model, mut pulses) = still();
                    run(&mut model, &mut pulses, counts, base + into);
                    let told = pulses.sent();
                    assert_eq!(told, exactly(model.rises()), "{counts} {base} {into}");
                }
            }
        }
    }

    /// So it is for a part whose reads, writes and looks at its clock take no time at all, or
    /// one count each: its clock is read to a tick, which is two of the block's counts, and the
    /// count is told all the same, wherever in a tick of that clock the rate is begun.
    #[test]
    fn the_count_is_the_pin_s_own_for_a_part_that_takes_no_time() {
        for each in [0, 1] {
            for lead in 0..25 {
                for into in (0..=1_001).step_by(7) {
                    let (mut model, mut pulses) = still();
                    model.each = each;
                    model.pass(lead);
                    run(&mut model, &mut pulses, 1_000, 5_005 + into);
                    let told = pulses.sent();
                    assert_eq!(told, exactly(model.rises()), "{each} {lead} {into}");
                }
            }
            for (counts, step) in [(1_000, 1), (50_000, 41)] {
                for base in [0, 7 * (u64::from(counts) + 1), 150_000_000] {
                    for into in (0..=u64::from(counts) + 1).step_by(step) {
                        let (mut model, mut pulses) = still();
                        model.each = each;
                        run(&mut model, &mut pulses, counts, base + into);
                        let told = pulses.sent();
                        assert_eq!(
                            told,
                            exactly(model.rises()),
                            "{each} {counts} {base} {into}"
                        );
                    }
                }
            }
        }
    }

    /// A part that is held up as it begins a rate, before the write that has the block run or
    /// after it, does not know to the count when the block began. It tells a least and a most
    /// with the pin's own count between them, no further apart than the pulses that can have
    /// gone out while it was held up.
    #[test]
    fn a_part_that_is_held_up_as_it_begins_a_rate_tells_a_least_and_a_most() {
        for (begins, begun) in [
            (50_000, 0),
            (0, 50_000),
            (30_000, 80_000),
            (600, 0),
            (0, 600),
        ] {
            for counts in [1_000, 50_000] {
                for into in (0..=u64::from(counts)).step_by(counts as usize / 13) {
                    let (mut model, mut pulses) = still();
                    (model.begins, model.begun) = (begins, begun);
                    run(&mut model, &mut pulses, counts, 10_000_000 + into);
                    let (told, rose) = (pulses.sent().unwrap(), model.rises());
                    assert!(
                        told.least <= rose && rose <= told.most,
                        "{told:?} {rose} {begins} {begun} {counts} {into}"
                    );
                    let meanwhile = (begins + begun) / (u64::from(counts) + 1) + 2;
                    assert!(
                        told.most - told.least <= meanwhile,
                        "{told:?} {begins} {begun} {counts} {into}"
                    );
                }
            }
        }
    }

    /// A count that the block cannot have come to, past the number at which it begins again,
    /// is no count of this block's: the pulses are told as not known.
    #[test]
    fn a_count_that_the_block_cannot_have_come_to_is_told_as_not_known() {
        for more in [1_001, 2_002, 0x8000_0000] {
            let (mut model, mut pulses) = still();
            model.more = more;
            run(&mut model, &mut pulses, 1_000, 5_000_000);
            assert!(model.rises() > 4_000);
            assert_eq!(pulses.sent(), None, "{more}");
        }
    }

    /// A change of rate ends the first rate's pulses whole, and begins the second at a later
    /// call: there is a gap, every pulse is whole, and the count is of both.
    #[test]
    fn a_change_of_rate_has_a_gap_and_the_count_is_of_both() {
        let (mut model, mut pulses) = still();
        pulses.set(&mut model, Some(2_500));
        model.pass(1_000_000);
        model.written.clear();
        pulses.set(&mut model, Some(1_000));
        assert_eq!(model.written, [(HIGH_AT, NEVER)]);
        model.pass(3_000);
        pulses.set(&mut model, Some(1_000));
        assert_eq!(
            model.written[1..],
            [
                (CONTROL, 0),
                (HIGH_AT, 500),
                (LOW_AT, 1_000),
                (COUNT, 0),
                (CONTROL, RUNS)
            ]
        );
        model.pass(500_000);
        pulses.set(&mut model, None);
        model.pass(1_200);
        pulses.set(&mut model, None);
        // The four hundredth rise is 1,250 + 399 × 2,501 = 999,149 counts in.
        let first = 400;
        let apart = model.apart();
        assert!(apart[..first - 1].iter().all(|apart| *apart == 2_501));
        assert!(apart[first - 1] > 3_000, "{}", apart[first - 1]);
        assert!(apart[first..].iter().all(|apart| *apart == 1_001));
        let high = model.high();
        assert!(high[..first].iter().all(|high| *high == 1_250));
        assert!(high[first..].iter().all(|high| *high == 500));
        assert_eq!(pulses.sent(), exactly(model.rises()));
        assert_eq!(model.rises(), 400 + 500);
    }

    /// A part that is held up between its looks, while a pulse or several go out, tells a
    /// least and a most with the pin's own count between them. So does one that is held up
    /// between the clock and the count in each look.
    #[test]
    fn a_part_that_is_held_up_as_it_ends_the_pulses_tells_a_least_and_a_most() {
        for (late, slow) in [(5_000, 0), (700, 0), (0, 1_500), (40_000, 30_000)] {
            for into in (0..1_001).step_by(91) {
                let (mut model, mut pulses) = still();
                (model.late, model.slow) = (late, slow);
                run(&mut model, &mut pulses, 1_000, 100_000 + into);
                let (told, rose) = (pulses.sent().unwrap(), model.rises());
                assert!(told.least <= rose && rose <= told.most, "{told:?} {rose}");
                // No further apart than the pulses that can have gone out meanwhile.
                let meanwhile = (late + 80 * slow) / 1_001 + 2;
                assert!(
                    told.most - told.least <= meanwhile,
                    "{told:?} {late} {slow}"
                );
                if late >= 5_000 || slow > 0 {
                    assert!(told.least < told.most, "{told:?} {late} {slow} {into}");
                }
            }
        }
    }

    /// A block whose clock is not what the part was told leaves a count that no number of
    /// counts by the part's clock gives, and the pulses are then told as not known, from there
    /// on. Unless its clock is out by whole pulses, to within the slack, at the moment the
    /// pulses end: then the count is told, and is wrong by those pulses.
    #[test]
    fn a_clock_that_is_not_what_the_part_was_told_is_found_unless_it_is_out_by_whole_pulses() {
        // Out by 20 in a million: 2,469 counts in this run, which is 467 more than two pulses.
        for into in (0..1_001).step_by(77) {
            let (mut model, mut pulses) = still();
            model.hz = HZ + 1_000;
            run(&mut model, &mut pulses, 1_000, 123_456_789 + into);
            assert_eq!(pulses.sent(), None, "{into}");
            run(&mut model, &mut pulses, 50_000, 1_000_000);
            assert_eq!(pulses.sent(), None, "{into}");
        }
        // And in this run by 4,000 counts, which is four pulses less four counts.
        let (mut model, mut pulses) = still();
        model.hz = HZ + 1_000;
        run(&mut model, &mut pulses, 1_000, 200_000_000);
        assert_eq!(pulses.sent(), exactly(model.rises() - 4));
    }

    /// The pin goes high a count after the first half of each pulse: what [`rises`] gives is
    /// what the model's pin did, count by count.
    #[test]
    fn the_pin_goes_high_a_count_after_the_first_half_of_each_pulse() {
        for counts in (1..40).chain([1_000]) {
            let mut model = Model::new();
            model.write(HIGH_AT, counts / 2);
            model.write(LOW_AT, counts);
            model.write(CONTROL, RUNS);
            for gone in 0..4 * (u64::from(counts) + 1) {
                assert_eq!(rises(counts, gone), model.rises(), "{counts} {gone}");
                model.one();
            }
        }
        assert_eq!(counts_in(49_500_000, 1_000_000_000), 49_500_000);
        assert_eq!(counts_in(49_500_000, 41), 2);
        assert_eq!(counts_in(u64::MAX, u64::MAX), u64::MAX);
    }

    /// What is sent of some counts, one after another, each when it is not the last that was
    /// told.
    fn sends(counts: &[Option<Sent>]) -> Vec<u8> {
        let (mut telling, mut bytes) = (Telling::default(), Vec::new());
        for count in counts {
            let before = bytes.len();
            while let Some(byte) = telling.next(Some(*count)) {
                bytes.push(byte);
                // The longest is two numbers of sixteen digits and three bytes besides.
                assert!(bytes.len() - before <= 35, "{count:?} is told without end");
            }
        }
        bytes
    }

    /// A count is told a byte at a time, each with its top bit set, and is read back among
    /// another's text as it was. One that is told is not told again until it is another. One
    /// that has begun is told to its end, whatever comes meanwhile.
    #[test]
    fn a_count_is_told_a_byte_at_a_time_and_read_back_among_text() {
        let sent = |least, most| Some(Sent { least, most });
        assert_eq!(sends(&[sent(0, 0)]), [0x90, 0x80, 0x92, 0x80, 0x91]);
        assert_eq!(
            sends(&[sent(0x1a2b, 0x1a2d)]),
            [0x90, 0x81, 0x8a, 0x82, 0x8b, 0x92, 0x82, 0x91]
        );
        assert_eq!(sends(&[None]), [0x90, 0x91]);
        let all = [
            sent(0, 0),
            sent(152_431, 152_431),
            sent(152_431, 152_440),
            None,
            sent(u64::MAX - 5, u64::MAX),
            sent(u64::MAX, u64::MAX),
            sent(0, u64::MAX),
        ];
        let bytes = sends(&all);
        assert!(bytes.iter().all(|byte| Told::is_ours(*byte)));
        assert_eq!(sends(&[all[1], all[1], all[1]]), sends(&all[1..2]));
        // Among text, a byte of which comes between each two.
        let (mut told, mut read, mut text) = (Told::default(), Vec::new(), Vec::new());
        for (at, byte) in bytes.iter().enumerate() {
            for byte in [*byte, b"\x1b[2J TENTZHEN ~\r\n"[at % 17]] {
                if !Told::is_ours(byte) {
                    text.push(byte);
                }
                read.extend(told.take(byte).unwrap());
            }
        }
        assert_eq!(read, all);
        assert_eq!(text.len(), bytes.len());

        // One that has begun goes to its end, and the next is what is to be told then.
        let mut telling = Telling::default();
        assert_eq!(telling.next(None), None);
        assert_eq!(telling.next(Some(all[1])), Some(0x90));
        let mut rest = Vec::new();
        while let Some(byte) = telling.next(None) {
            rest.push(byte);
        }
        assert_eq!(rest, sends(&all[1..2])[1..]);
        assert_eq!(telling.next(Some(all[1])), None);
        assert_eq!(telling.next(Some(all[0])), Some(0x90));
    }

    /// Bytes that are not a count as it is told are an error, at the byte that shows it.
    #[test]
    fn a_count_that_is_told_otherwise_is_refused() {
        let refused = |bytes: &[u8]| {
            let mut told = Told::default();
            (bytes.iter()).position(|byte| told.take(*byte).is_err())
        };
        let whole = [0x90, 0x81, 0x92, 0x80, 0x91];
        assert_eq!(refused(&whole), None);
        for (bytes, at) in [
            // A digit, an end and a middle with no beginning.
            (&[0x81][..], 0),
            (&[0x91], 0),
            (&[0x92], 0),
            // A beginning in a count.
            (&[0x90, 0x81, 0x90], 2),
            // No least, no more, and two middles.
            (&[0x90, 0x92], 1),
            (&[0x90, 0x81, 0x92, 0x91], 3),
            (&[0x90, 0x81, 0x91], 2),
            (&[0x90, 0x81, 0x92, 0x80, 0x92], 4),
            // Bytes that are no part of one.
            (&[0x90, 0x93], 1),
            (&[0xff], 0),
            // Seventeen digits.
            (&[[0x90].as_slice(), &[0x81; 17]].concat(), 17),
            // A most past the greatest number.
            (
                &[[0x90].as_slice(), &[0x8f; 16], &[0x92, 0x81, 0x91]].concat(),
                19,
            ),
        ] {
            assert_eq!(refused(bytes), Some(at), "{bytes:x?}");
        }
    }

    /// Eight words, each holding where it is, so that a write of a wrong word shows.
    fn words() -> [u32; 8] {
        core::array::from_fn(|i| 0xa000_0000 | (4 * i as u32))
    }

    /// The mapped registers are words at the driver's four offsets, and the count is read where
    /// it is written.
    #[test]
    fn the_mapped_registers_are_words_at_their_offsets() {
        let mut page = words();
        // SAFETY: eight words, for as long as the test runs.
        let mut mmio = unsafe { Mmio::new(page.as_mut_ptr().cast()) };
        assert_eq!(mmio.count(), 0xa000_0000);
        for (n, offset) in [COUNT, HIGH_AT, LOW_AT, CONTROL].into_iter().enumerate() {
            mmio.write(offset, 0x5500 + n as u32);
        }
        assert_eq!(mmio.count(), 0x5500);
        let mut want = words();
        for (n, word) in want.iter_mut().take(4).enumerate() {
            *word = 0x5500 + n as u32;
        }
        assert_eq!(page, want);
    }

    /// The mapped registers take the driver's four writes and refuse every other: the block's
    /// second output, which begins at 0x10, among them.
    #[test]
    fn the_mapped_registers_refuse_every_other_write() {
        for offset in 0..0x20 {
            // Eight words, so a write the assertion let through would be in bounds.
            let written = std::panic::catch_unwind(|| {
                let mut page = words();
                // SAFETY: eight words, for as long as the closure runs.
                let mut mmio = unsafe { Mmio::new(page.as_mut_ptr().cast()) };
                mmio.write(offset, 0);
            });
            let listed = [0x0, 0x4, 0x8, 0xc].contains(&offset);
            assert_eq!(written.is_ok(), listed, "a write at {offset:#x}");
            if let Err(refused) = written {
                let message = *refused.downcast::<String>().unwrap();
                assert_eq!(message, format!("no register written at {offset:#x}"));
            }
        }
    }
}
