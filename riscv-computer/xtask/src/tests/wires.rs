//! The wire check tried on a pretend board joined to a pretend adapter (`crate::wires`): the board
//! does what the chip's papers say its second port and its pins do, the adapter runs its own loop
//! (`tentzhen_line_adapter::Adapter`), and between them is a wire for each pin, high or low, bit by
//! bit. The two have one clock, their own, which goes on only as the test has it. It is what the
//! papers say and not the chips.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::io::{ErrorKind, Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use tentzhen_line_adapter::{Adapter, Chip, Fault, Line, Usb};

use super::adapter::Socket;
use super::joined::Trying;
use super::log_in;
use super::ports::{Words, does};
use crate::adapter::Asking;
use crate::guard::{Conversation, PROMPT};
use crate::ports::{CLOCKS_AT, RESETS, RESETS_ASSERTED_AT, RESETS_RELEASED_AT, SCR, SECOND};
use crate::wires::{
    self, CARRIES_AT, CARRIES_RTS, CARRIES_TX, DRIVES_AT, Found, HEARS_AT, LEVELS_AT, PINS, Then,
    pad_at, with_byte,
};
use crate::{Kernel, Result};

/// Which of the board's pins, in the order of [`PINS`], each of the adapter's is joined to: GP4,
/// GP5 and GP6.
pub(super) type Wired = [[bool; 3]; 3];
pub(super) const RIGHT: Wired = one_each([Some(60), Some(63), Some(61)]);

/// A wire at the most on each of the adapter's pins, to this one of the board's.
const fn one_each(wires: [Option<u32>; 3]) -> Wired {
    let (mut wired, mut pin) = ([[false; 3]; 3], 0);
    while pin < 3 {
        let mut place = 0;
        while place < 3 {
            wired[pin][place] = matches!(wires[pin], Some(gpio) if gpio == PINS[place].0);
            place += 1;
        }
        pin += 1;
    }
    wired
}

/// What is joined to what: for each of the board's pins, and then each of the adapter's, the first
/// it is joined to, straight or by way of others.
fn nets(wired: Wired) -> [usize; 6] {
    let mut nets = [0, 1, 2, 3, 4, 5];
    for (pin, places) in wired.iter().enumerate() {
        for place in (0..3).filter(|place| places[*place]) {
            let (one, other) = (nets[place], nets[3 + pin]);
            for net in &mut nets {
                if *net == one.max(other) {
                    *net = one.min(other);
                }
            }
        }
    }
    nets
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wrong {
    Nothing,
    Radio,
    /// The adapter says nothing.
    Silent,
    /// The firmware left this word so.
    Left(u64, u32),
    /// Something holds this pin low, or high.
    HeldLow(u32),
    HeldHigh(u32),
    /// The adapter doesn't let its wire go again.
    StaysLow,
    /// The adapter sends, whatever CTS says.
    NeverWaits,
    /// The adapter's line goes at half the speed.
    HalfSpeed,
    /// This one of the bytes on the way to the board, or from it, has a bit changed.
    ToBoard(usize),
    FromBoard(usize),
    /// This one comes to the board as it was sent, and its end is damaged.
    Damages(usize),
    /// This one from the board is lost.
    Loses(usize),
    /// The adapter sends this one twice.
    Twice(usize),
    /// A while after this one, the board hears another byte that nobody sent.
    Another(usize),
    /// The adapter hears a byte that nobody sent, and that is damaged, after this one.
    Noise(usize),
    /// While the adapter's chip starts, the wire it drives otherwise is low, and not pulled high.
    LowWhileGone,
    /// Writes to this word change nothing, but for this many first.
    Stays(u64, usize),
    /// The board hangs at this line of those typed.
    Hangs(usize),
}

/// What sends on a wire, a bit in each `each` ticks.
#[derive(Default)]
struct Sends {
    waits: VecDeque<u8>,
    /// The bits of the byte that is on its way, and how many ticks of it are over.
    on_its_way: Option<(u32, u32)>,
}

impl Sends {
    /// The wire's level for the next tick. It begins a byte only if it `may`.
    fn tick(&mut self, each: u32, may: bool) -> bool {
        if self.on_its_way.is_none() && may {
            let byte = self.waits.pop_front();
            self.on_its_way = byte.map(|byte| (u32::from(byte) << 1 | 1 << 9, 0));
        }
        let Some((bits, over)) = self.on_its_way else {
            return true;
        };
        self.on_its_way = (over + 1 < 10 * each).then_some((bits, over + 1));
        bits >> (over / each) & 1 == 1
    }
}

/// What hears a wire, a bit in each `each` ticks.
#[derive(Default)]
struct Hears {
    /// The bits heard of the byte that comes, and how many ticks of it are over.
    comes: Option<(u32, u32)>,
    /// It was low where a byte ends, and nothing is a byte until it is high again.
    low: bool,
}

impl Hears {
    /// A byte that ends with this tick, and whether it is whole.
    fn tick(&mut self, each: u32, high: bool) -> Option<(u8, bool)> {
        self.low &= !high;
        if self.low || self.comes.is_none() && high {
            return None;
        }
        let (mut bits, over) = self.comes.unwrap_or_default();
        if over % each == each / 2 {
            bits |= u32::from(high) << (over / each);
        }
        if over + 1 < 10 * each {
            self.comes = Some((bits, over + 1));
            return None;
        }
        self.comes = None;
        let whole = bits >> 9 & 1 == 1;
        self.low = !whole && !high;
        Some(((bits >> 1) as u8, whole))
    }
}

/// What the board's words say of its port and its pins, each pin at its place in [`PINS`].
#[derive(Default)]
struct Set {
    ready: bool,
    /// What it carries, if the board drives it.
    carries: [Option<u32>; 3],
    /// Whether something pulls it high, by the nets ([`nets`]).
    pulled: [bool; 6],
    hears: u32,
}

/// Both ends, and the wires.
pub(super) struct Both {
    pub(super) wrong: Wrong,
    nets: [usize; 6],
    /// What the port hears while no pin is chosen for it.
    unchosen: bool,
    /// How many ticks there are from one time the adapter looks for the computer's bytes to the
    /// next.
    pub(super) slow: u64,
    /// The time, in ticks: 1,500,000 a second. And how many of them were skipped
    /// ([`World::until`]).
    pub(super) ticks: u64,
    skipped: u64,
    /// What the words say of the port and the pins, as of the last write.
    set: Set,

    /// The board's words, but for its port's.
    words: BTreeMap<u64, u32>,
    divisor: u32,
    line: u32,
    modem: u32,
    scratch: u32,
    sends: Sends,
    hears: Hears,
    /// What the port has heard, with what is wrong with each, and whether it lost one.
    heard: VecDeque<(u8, u32)>,
    lost: bool,
    /// When [`Wrong::Another`]'s is heard.
    another: Option<u64>,
    /// How many bytes came to it, how many lines were carried out, and how many writes came to the
    /// place that [`Wrong::Stays`] has.
    came: usize,
    lines: usize,
    there: usize,
    pub(super) wrote: Vec<u64>,

    adapter_sends: Sends,
    adapter_hears: Hears,
    adapter_heard: VecDeque<(u8, bool)>,
    adapter_came: usize,
    adapter_sent: usize,
    /// What CTS said at the last tick, and the levels of the board's pins then.
    adapter_waits: bool,
    levels: [bool; 3],
    low: bool,
    /// Its chip starts, and drives none of its pins.
    gone: bool,

    /// Two ends drove one wire; a pin drove what isn't the port's, or while the port wasn't ready.
    fought: bool,
    unready: bool,
}

/// How many bytes each end's queues hold.
const BOARD_HOLDS: usize = 16;
const ADAPTER_HOLDS: usize = 32;
/// A byte's break, and a stop bit that was low, in the port's status.
const BREAK: u32 = 0x18;

/// As the firmware leaves them (`lab/records/2026-12-31-vf2-second-serial-port.toml`), but for how
/// GPIO61 is set, which was not read. GPIO62 drives, and is nobody's here.
fn left() -> BTreeMap<u64, u32> {
    [
        (CLOCKS_AT, 0),
        (CLOCKS_AT + 4, 0),
        (RESETS_ASSERTED_AT, 0xffe5_efcc),
        (RESETS_RELEASED_AT, 0x001a_1033),
        (DRIVES_AT, 0x0100_0101),
        (CARRIES_AT, 0x5f13_5d5e),
        (HEARS_AT, 0),
        (pad_at(60), 9),
        (pad_at(61), 1),
        (pad_at(63), 1),
    ]
    .into()
}

impl Both {
    pub(super) fn new(wired: Wired, wrong: Wrong) -> Self {
        let mut words = left();
        if let Wrong::Left(at, word) = wrong {
            words.insert(at, word);
        }
        let mut both = Self {
            wrong,
            nets: nets(wired),
            unchosen: false,
            slow: u64::from(A_TURN),
            ticks: 0,
            skipped: 0,
            set: Set::default(),
            words,
            divisor: 0,
            line: 0,
            modem: 0,
            scratch: 0,
            sends: Sends::default(),
            hears: Hears::default(),
            heard: VecDeque::new(),
            lost: false,
            another: None,
            came: 0,
            lines: 0,
            there: 0,
            wrote: Vec::new(),
            adapter_sends: Sends::default(),
            adapter_hears: Hears::default(),
            adapter_heard: VecDeque::new(),
            adapter_came: 0,
            adapter_sent: 0,
            adapter_waits: true,
            levels: [true; 3],
            low: false,
            gone: false,
            fought: false,
            unready: false,
        };
        both.sets();
        both
    }

    /// The wires are these from now on.
    pub(super) fn wire(&mut self, wired: Wired) {
        self.nets = nets(wired);
        self.sets();
    }

    /// Reads the words again, after one was written.
    fn sets(&mut self) {
        let byte = |word: u32, gpio: u32| word >> (8 * (gpio - 60)) & 0xff;
        // GP5 and GP6 are pulled high at the adapter.
        let mut pulled = [false; 6];
        for (place, (gpio, ..)) in PINS.iter().enumerate() {
            pulled[self.nets[place]] |= self.words[&pad_at(*gpio)] & 8 != 0;
        }
        pulled[self.nets[4]] = true;
        pulled[self.nets[5]] = true;
        self.set = Set {
            ready: self.ready(),
            carries: PINS.map(|(gpio, ..)| {
                let drives = byte(self.words[&DRIVES_AT], gpio) == 0;
                drives.then(|| byte(self.words[&CARRIES_AT], gpio))
            }),
            pulled,
            hears: self.words[&HEARS_AT] >> 24,
        };
    }

    /// Nothing changes until one of the ends does something: no byte is on its way, and none waits
    /// that may go or be read by the adapter.
    fn is_quiet(&self) -> bool {
        self.sends.waits.is_empty()
            && self.sends.on_its_way.is_none()
            && self.adapter_sends.on_its_way.is_none()
            && (self.adapter_sends.waits.is_empty() || self.adapter_waits)
            && self.hears.comes.is_none()
            && self.adapter_hears.comes.is_none()
            && self.adapter_heard.is_empty()
    }

    fn on(&self) -> bool {
        self.words[&CLOCKS_AT] >> 31 == 1
            && self.words[&(CLOCKS_AT + 4)] >> 31 == 1
            && self.words[&RESETS_RELEASED_AT] & RESETS == RESETS
    }

    /// The port is on, has its speed and isn't joined to itself.
    fn ready(&self) -> bool {
        self.on() && self.divisor > 0 && self.line & 0x80 == 0 && self.modem & 0x10 == 0
    }

    /// The level of each of the board's pins and of the adapter's, with what drives it: the board,
    /// by what its pin carries, the adapter's GP4, or nothing, and then what pulls it. Two that
    /// drive one wire fight, whatever they say.
    fn levels(&mut self, tx: bool, gp4: bool) -> [bool; 6] {
        let mut driven = [None; 6];
        driven[self.nets[3]] = match self.gone {
            false => Some(gp4),
            true => (self.wrong == Wrong::LowWhileGone).then_some(false),
        };
        for (place, carries) in self.set.carries.into_iter().enumerate() {
            let Some(carries) = carries else { continue };
            self.unready |= !self.set.ready;
            let says = match carries {
                CARRIES_TX => tx,
                CARRIES_RTS => self.modem & 2 == 0,
                _ => {
                    self.unready = true;
                    true
                }
            };
            let wire = &mut driven[self.nets[place]];
            self.fought |= wire.is_some();
            *wire = Some(says && wire.unwrap_or(true));
        }
        match self.wrong {
            Wrong::HeldLow(gpio) => driven[self.nets[place_of(gpio)]] = Some(false),
            Wrong::HeldHigh(gpio) => driven[self.nets[place_of(gpio)]] = Some(true),
            _ => {}
        }
        self.nets
            .map(|net| driven[net].unwrap_or(self.set.pulled[net]))
    }

    /// A bit's time goes by.
    fn tick(&mut self) {
        self.ticks += 1;
        let tx = match self.set.ready {
            true => self.sends.tick(self.divisor, true),
            false => true,
        };
        let low = self.low && self.adapter_sends.on_its_way.is_none();
        let waits = self.adapter_waits;
        let speed = if self.wrong == Wrong::HalfSpeed { 2 } else { 1 };
        let gp4 = self.adapter_sends.tick(speed, !waits && !low) && !low;
        let levels = self.levels(tx, gp4);
        self.adapter_waits = levels[5] && self.wrong != Wrong::NeverWaits;

        if let Some((byte, whole)) = self.adapter_hears.tick(speed, levels[4]) {
            let place = self.adapter_came;
            self.adapter_came += 1;
            let byte = byte ^ u8::from(self.wrong == Wrong::FromBoard(place));
            if self.adapter_heard.len() < ADAPTER_HOLDS && self.wrong != Wrong::Loses(place) {
                self.adapter_heard.push_back((byte, whole));
            }
            if self.wrong == Wrong::Noise(place) {
                self.adapter_heard.push_back((0, false));
            }
        }
        if self.another.is_some_and(|at| at == self.ticks) {
            self.heard.push_back((0xaa, 0));
        }
        if self.set.ready {
            let heard = match self.set.hears {
                0 => self.unchosen,
                pin => levels[place_of(pin - 2)],
            };
            if let Some((byte, whole)) = self.hears.tick(self.divisor, heard) {
                let changed = self.wrong == Wrong::ToBoard(self.came);
                let whole = whole && self.wrong != Wrong::Damages(self.came);
                if self.wrong == Wrong::Another(self.came) {
                    // Some of the others have been read by then, so that there is room for it.
                    self.another = Some(self.ticks + 5 * u64::from(A_LINE));
                }
                self.came += 1;
                match self.heard.len() < BOARD_HOLDS {
                    true => (self.heard)
                        .push_back((byte ^ u8::from(changed), if whole { 0 } else { BREAK })),
                    false => self.lost = true,
                }
            }
        }
        self.levels = [levels[0], levels[1], levels[2]];
    }
}

/// The place of the board's pin in [`PINS`].
fn place_of(gpio: u32) -> usize {
    (PINS.iter().position(|(pin, ..)| *pin == gpio)).expect("it is one of the three")
}

impl Words for Both {
    fn typed(&mut self, _: &str) {
        self.lines += 1;
    }

    fn read(&mut self, at: u64) -> Option<u32> {
        if matches!(self.wrong, Wrong::Hangs(line) if line <= self.lines) {
            return None;
        }
        if at == LEVELS_AT {
            // Only of the pins that are read. The rest of the word is other pins'.
            let levels = self.levels;
            return Some(
                PINS.iter()
                    .zip(levels)
                    .fold(0x0123, |word, ((gpio, ..), high)| {
                        let reads = self.words[&pad_at(*gpio)] & 1 == 1;
                        word | u32::from(high && reads) << (gpio - 32)
                    }),
            );
        }
        if !(SECOND..SECOND + 0x100).contains(&at) {
            return Some(
                *self
                    .words
                    .get(&at)
                    .unwrap_or_else(|| panic!("read {at:#x}")),
            );
        }
        if !self.on() {
            return None;
        }
        Some(match at - SECOND {
            0x00 if self.line & 0x80 != 0 => self.divisor & 0xff,
            0x04 if self.line & 0x80 != 0 => self.divisor >> 8,
            0x00 => self.heard.pop_front().map_or(0, |(byte, _)| byte.into()),
            0x0c => self.line,
            0x10 => self.modem,
            SCR => self.scratch,
            0x14 => {
                let first = self.heard.front().map_or(0, |(_, damaged)| 1 | damaged);
                let none_waits = self.sends.waits.is_empty();
                let idle = none_waits && self.sends.on_its_way.is_none();
                first
                    | u32::from(std::mem::take(&mut self.lost)) << 1
                    | u32::from(none_waits) << 5
                    | u32::from(idle) << 6
            }
            _ => panic!("read {at:#x}"),
        })
    }

    fn write(&mut self, at: u64, value: u32) -> Option<()> {
        let done = self.writes(at, value);
        self.sets();
        done
    }
}

impl Both {
    fn writes(&mut self, at: u64, value: u32) -> Option<()> {
        if matches!(self.wrong, Wrong::Hangs(line) if line <= self.lines) {
            return None;
        }
        self.wrote.push(at);
        if let Wrong::Stays(there, but) = self.wrong
            && there == at
        {
            self.there += 1;
            if self.there > but {
                return Some(());
            }
        }
        if !(SECOND..SECOND + 0x100).contains(&at) {
            assert_ne!(at, RESETS_RELEASED_AT, "it is only read");
            *self
                .words
                .get_mut(&at)
                .unwrap_or_else(|| panic!("wrote {at:#x}")) = value;
            if at == RESETS_ASSERTED_AT {
                let released = self.words.get_mut(&RESETS_RELEASED_AT).unwrap();
                *released = *released & !RESETS | !value & RESETS;
                if value & RESETS != 0 {
                    (self.divisor, self.line, self.modem, self.scratch) = (0, 0, 0, 0);
                    self.heard.clear();
                    (self.sends, self.hears) = Default::default();
                }
            }
            return Some(());
        }
        if !self.on() {
            return None;
        }
        match at - SECOND {
            0x00 if self.line & 0x80 != 0 => self.divisor = self.divisor & 0xff00 | value,
            0x04 if self.line & 0x80 != 0 => self.divisor = self.divisor & 0xff | value << 8,
            0x00 => {
                assert!(self.sends.waits.len() < BOARD_HOLDS, "a byte with no room");
                self.sends.waits.push_back(value as u8);
            }
            // The guard's driver leaves the queues on and what is in them.
            0x08 if value == 1 => {}
            0x08 => {
                assert_eq!(value, 7, "its queues are on, and emptied");
                self.heard.clear();
                self.sends.waits.clear();
            }
            0x0c => self.line = value,
            0x10 => self.modem = value,
            SCR => self.scratch = value,
            _ => panic!("wrote {at:#x}"),
        }
        Some(())
    }
}

/// The adapter's side of [`Both`]: its line and its pins are one chip's, so both borrow it.
#[derive(Clone)]
pub(super) struct Its(Rc<RefCell<Both>>);

impl Its {
    /// The chip is off, or on again with nothing of what was before.
    pub(super) fn goes(&self, gone: bool) {
        let mut both = self.0.borrow_mut();
        both.gone = gone;
        both.low = false;
        both.adapter_heard.clear();
        (both.adapter_sends, both.adapter_hears) = Default::default();
    }
}

/// Both ends, with the adapter's program on its own, and its two ports to the computer.
pub(super) struct World {
    its: Its,
    port: Box<dyn Usb>,
    words: Socket,
    adapter: Adapter,
    /// In place of the adapter, the Pico that runs the trial of the machine's end.
    pub(super) pico: Option<Trying>,
    /// The time in microseconds, for another thread to read.
    pub(super) time: Arc<AtomicU64>,
}

impl World {
    pub(super) fn new(both: Both, port: impl Usb + 'static, words: UnixStream) -> Self {
        Self {
            its: Its(Rc::new(RefCell::new(both))),
            port: Box::new(port),
            words: Socket::new(words),
            adapter: Adapter::default(),
            pico: None,
            time: Arc::default(),
        }
    }

    pub(super) fn both(&self) -> std::cell::RefMut<'_, Both> {
        self.its.0.borrow_mut()
    }

    /// A turn of the adapter's goes by, [`A_TURN`] ticks.
    pub(super) fn turn(&mut self) {
        let (ticks, slow) = {
            let mut both = self.both();
            for _ in 0..A_TURN {
                both.tick();
            }
            if both.wrong == Wrong::Silent {
                return;
            }
            (both.ticks, both.slow)
        };
        self.time.store(ticks * 2 / 3, Ordering::Relaxed);
        if self.pico.is_some() {
            return self.pico_goes(u64::from(A_TURN));
        }
        let (mut wire, mut chip) = (self.its.clone(), self.its.clone());
        let mut port = Slow(&mut *self.port, ticks, slow);
        let mut words = Slow(&mut self.words, ticks, slow);
        (self.adapter).turn(&mut wire, &mut port, &mut words, &mut chip);
    }

    /// So many ticks go by for the Pico, if it is there.
    fn pico_goes(&mut self, ticks: u64) {
        let Some(pico) = &mut self.pico else {
            return;
        };
        let (now, slow) = {
            let both = self.its.0.borrow();
            (both.ticks, both.slow)
        };
        let mut port = Slow(&mut *self.port, now, slow);
        let mut words = Slow(&mut self.words, now, slow);
        if let Some(again) = pico.goes(ticks, &self.its, &mut port, &mut words) {
            // Its ports are gone, and are others when they are there again.
            self.words = Socket::new(again);
        }
    }

    /// Goes on until then, in ticks. Once nothing is on its way, nor `waits` at the adapter's port,
    /// the rest of the time is over at once. The adapter's own clock stands for it. With the trial
    /// in its place, only so much of it as nothing is done in there.
    pub(super) fn until(&mut self, then: u64, waits: impl Fn() -> bool) {
        while self.both().ticks < then {
            self.turn();
            let its = self.its.clone();
            let mut both = its.0.borrow_mut();
            if both.is_quiet() && !waits() {
                let skips = self.pico.as_ref().map_or(u64::MAX, Trying::skips);
                let left = then.saturating_sub(both.ticks).min(skips);
                both.ticks += left;
                both.skipped += left;
                drop(both);
                self.pico_goes(left);
            }
        }
    }
}

impl Line for Its {
    fn take(&mut self, into: &mut [u8]) -> (usize, Option<Fault>) {
        let mut b = self.0.borrow_mut();
        for (at, place) in into.iter_mut().enumerate() {
            match b.adapter_heard.pop_front() {
                Some((byte, true)) => *place = byte,
                Some((_, false)) => return (at, Some(Fault::Damaged)),
                None => return (at, None),
            }
        }
        (into.len(), None)
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        let mut b = self.0.borrow_mut();
        let count = bytes.len().min(ADAPTER_HOLDS - b.adapter_sends.waits.len());
        for byte in &bytes[..count] {
            b.adapter_sends.waits.push_back(*byte);
            if b.wrong == Wrong::Twice(b.adapter_sent) {
                b.adapter_sends.waits.push_back(*byte);
            }
            b.adapter_sent += 1;
        }
        count
    }

    fn low(&mut self, low: bool) {
        let mut b = self.0.borrow_mut();
        b.low = low || b.low && b.wrong == Wrong::StaysLow;
    }
}

impl Chip for Its {
    fn now(&self) -> u32 {
        // 1,500,000 ticks a second.
        let both = self.0.borrow();
        ((both.ticks - both.skipped) * 2 / 3) as u32
    }

    fn radio_off(&mut self) -> bool {
        self.0.borrow().wrong != Wrong::Radio
    }

    fn own(&mut self, own: bool) {
        assert!(!own, "its wires are the board's");
    }

    fn wait(&mut self, _: bool) {
        panic!("its wires are the board's");
    }
}

/// One of the adapter's ports over USB, at this tick, on which what the computer sends comes only
/// now and then: once in so many ticks.
struct Slow<'a>(&'a mut dyn Usb, u64, u64);

impl Usb for Slow<'_> {
    fn open(&self) -> bool {
        self.0.open()
    }

    fn take(&mut self, into: &mut [u8]) -> usize {
        match self.1 % self.2 < u64::from(A_TURN) {
            true => self.0.take(into),
            false => 0,
        }
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        self.0.give(bytes)
    }
}

/// What is left once a run is over.
struct After {
    words: BTreeMap<u64, u32>,
    wrote: Vec<u64>,
    low: bool,
    fought: bool,
    unready: bool,
    /// The port's speed, its line's setting, what it says to the other end and the byte left in it,
    /// and how many bytes it has that nobody read.
    port: [u32; 4],
    unread: usize,
}

impl After {
    /// Nothing was driven that is not to be, and every word is as it was `before`.
    fn is_as_before(&self, before: &BTreeMap<u64, u32>) -> bool {
        !self.fought && !self.unready && !self.low && self.words == *before
    }
}

/// How long a line typed at U-Boot's prompt takes at the least, in ticks: 0.4 ms. Its characters
/// alone take 2 ms at 115,200 baud.
pub(super) const A_LINE: u32 = 600;
/// And a turn of the adapter's.
pub(super) const A_TURN: u32 = 15;

/// The wire check on both ends, wired so, as `with` has them besides.
fn tried(
    test: &str,
    wired: Wired,
    wrong: Wrong,
    with: impl FnOnce(&mut Both) + Send + 'static,
) -> (Result<Found>, After) {
    tried_then(test, wired, wrong, Then::PutBack, with)
}

fn tried_then(
    test: &str,
    wired: Wired,
    wrong: Wrong,
    then: Then,
    with: impl FnOnce(&mut Both) + Send + 'static,
) -> (Result<Found>, After) {
    let [(board, its_board), (line, its_line), (words, its_words)] =
        [(); 3].map(|()| UnixStream::pair().unwrap());
    let done = Arc::new(AtomicBool::new(false));
    let over = done.clone();
    let ends = std::thread::spawn(move || {
        let mut both = Both::new(wired, wrong);
        with(&mut both);
        let mut world = World::new(both, Socket::new(its_line), its_words);
        let mut board = its_board;
        board.set_nonblocking(true).unwrap();
        let (mut typed, mut hangs) = (String::new(), false);
        while !over.load(Ordering::Relaxed) {
            world.turn();
            let mut keys = [0; 64];
            let count = match board.read(&mut keys) {
                Ok(count) => count,
                Err(e) if e.kind() == ErrorKind::WouldBlock => 0,
                Err(e) => panic!("{e}"),
            };
            if count == 0 {
                std::thread::sleep(Duration::from_micros(20));
            }
            for key in &keys[..count] {
                let said = match key {
                    _ if hangs => continue,
                    0x03 => {
                        typed.clear();
                        format!("<INTERRUPT>\r\n{PROMPT}")
                    }
                    b'\r' => {
                        for _ in 0..A_LINE / A_TURN {
                            world.turn();
                        }
                        let line = std::mem::take(&mut typed);
                        let said = does(&mut *world.both(), &line);
                        hangs = said.is_none();
                        said.map_or(String::new(), |said| format!("\r\n{said}{PROMPT}"))
                    }
                    key => {
                        typed.push(char::from(*key));
                        char::from(*key).to_string()
                    }
                };
                // The build tool's end is gone at a run's end.
                let _ = board.write_all(said.as_bytes());
            }
        }
        let both = world.both();
        After {
            words: both.words.clone(),
            wrote: both.wrote.clone(),
            low: both.low,
            fought: both.fought,
            unready: both.unready,
            port: [both.divisor, both.line, both.modem, both.scratch],
            unread: both.heard.len(),
        }
    });
    let on = |stream: UnixStream, log: &str| {
        let to = stream.try_clone().unwrap();
        let log = log_in(test).with_file_name(log);
        Conversation::over(None, to, stream, Kernel::Verified, log)
    };
    let mut asking = Asking {
        line: on(line, "line.raw"),
        words: on(words, "words.raw"),
    };
    let found = wires::asked(on(board, "board-wires.raw"), &mut asking, then);
    // What was asked last of the adapter was answered, so it is done.
    done.store(true, Ordering::Relaxed);
    (found, ends.join().unwrap())
}

fn before(wrong: Wrong) -> BTreeMap<u64, u32> {
    Both::new(RIGHT, wrong).words
}

/// Tries each, four at a time.
fn at_once<T: Sync>(all: &[T], one: impl Fn(usize, &T) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((at, each)) = {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    all.get(at).map(|each| (at, each))
                } {
                    one(at, each);
                }
            });
        }
    });
}

/// Every way to join the adapter's three pins to the board's three, each to any of them, to
/// several or to none: 512. One is right, and is found to be, and each of the others is found out.
/// In none do two ends ever drive one wire, two of the board's own among them, and each leaves the
/// board as it was. Of the 34 with a wire at the most on each pin, what is said of it is so.
#[test]
fn of_every_way_to_wire_it_one_is_right_and_none_has_two_ends_drive_a_wire() {
    let every: Vec<Wired> = (0..512)
        .map(|way| [0, 1, 2].map(|pin| [0, 1, 2].map(|place| way >> (3 * pin + place) & 1 == 1)))
        .collect();
    at_once(&every, |at, wired| {
        let test = format!("wires_any_{at}");
        let (found, after) = tried(&test, *wired, Wrong::Nothing, |_| ());
        assert!(after.is_as_before(&before(Wrong::Nothing)), "{wired:?}");
        assert_eq!(found.is_ok(), *wired == RIGHT, "{wired:?}: {found:?}");
        // Pins 38 and 35 joined, and pin 37 where it is to be and by itself.
        let nets = nets(*wired);
        if nets[1] == nets[2] && nets[0] == nets[3] && nets[0] != nets[1] {
            let said = found.unwrap_err();
            let says = "pin 35 goes low with pin 38: the two are joined";
            assert!(said.contains(says), "{wired:?}: {said}");
        } else if *wired
            == [
                [true, false, false],
                [true, false, false],
                [false, true, false],
            ]
        {
            let said = found.unwrap_err();
            assert!(said.contains("its GP4 and GP5 are joined"), "{said}");
        }
    });

    let pins = [None, Some(60), Some(61), Some(63)];
    let mut all: Vec<[Option<u32>; 3]> = Vec::new();
    for gp4 in pins {
        for gp5 in pins {
            for gp6 in pins {
                let on: Vec<u32> = [gp4, gp5, gp6].into_iter().flatten().collect();
                if (1..on.len()).all(|n| !on[..n].contains(&on[n])) {
                    all.push([gp4, gp5, gp6]);
                }
            }
        }
    }
    assert_eq!(all.len(), 34);
    at_once(&all, |at, wired| {
        let test = format!("wires_{at}");
        let (found, _) = tried(&test, one_each(*wired), Wrong::Nothing, |_| ());
        let says = match wired {
            [Some(60), Some(63), Some(61)] => {
                let found = found.unwrap();
                assert_eq!((found.to_board, found.from_board), (256, 256));
                let counts = found.status.counts;
                assert_eq!((counts.came, counts.sent), (256, 256));
                assert_eq!((counts.lost, counts.damaged), (0, 0));
                return;
            }
            [None, ..] => "none of the board's three pins is: that wire is off, or on another pin",
            [Some(61), ..] => "to be on pin 37 alone, and the board finds it on pin 38",
            [Some(63), ..] => "to be on pin 37 alone, and the board finds it on pin 35",
            [_, Some(61), _] => "the wire on pin 38 is on the adapter's GP5, and is to be on GP6",
            [_, _, Some(61)] => "pin 35 and the adapter's GP5 are not joined",
            _ => "pin 38 and the adapter's GP6 are not joined",
        };
        let said = found.expect_err("it was found right");
        assert!(said.contains(says), "{wired:?}: {said}");
    });
}

/// What the port hears while no pin is chosen is unknown: with either, and with bytes left in the
/// adapter's chip that were for a board before, the wires are found right.
#[test]
fn what_was_there_before_is_not_taken_for_a_byte() {
    at_once(
        &[(false, 0), (true, 0), (false, 3), (true, 32)],
        |at, &(unchosen, old)| {
            let with = move |both: &mut Both| {
                both.unchosen = unchosen;
                // Not as the check sets it.
                both.words.insert(pad_at(60), 3);
                both.adapter_sends.waits = vec![0x55; old].into();
            };
            let (found, after) = tried(&format!("wires_before_{at}"), RIGHT, Wrong::Nothing, with);
            assert_eq!(
                found.map(|found| found.to_board),
                Ok(256),
                "{unchosen} {old}"
            );
            let mut before = before(Wrong::Nothing);
            before.insert(pad_at(60), 3);
            assert!(after.is_as_before(&before));
        },
    );
}

/// An adapter that has the bytes late, by the time of a few lines, is waited for: they are held
/// back in its chip and not on their way there.
#[test]
fn an_adapter_that_is_slow_is_waited_for() {
    let with = |both: &mut Both| both.slow = 6 * u64::from(A_LINE);
    let (found, after) = tried("wires_slow", RIGHT, Wrong::Nothing, with);
    let found = found.unwrap();
    assert!(after.is_as_before(&before(Wrong::Nothing)));
    let said = found.lines().join("\n");
    for says in [
        "256 bytes went to the board",
        "256 bytes came from the board",
    ] {
        assert!(said.contains(says), "{said}");
    }
}

/// If something may be using the port or a pin, or the adapter isn't as it is to be, no word is
/// written.
#[test]
fn nothing_is_written_if_the_port_or_a_pin_is_in_use() {
    let all = [
        (Wrong::Silent, "gave \"\" to '?'"),
        (Wrong::Radio, "radio is on: nothing was tried"),
        (Wrong::Left(RESETS_ASSERTED_AT, 0xff85_efcc), "out of reset"),
        (Wrong::Left(RESETS_RELEASED_AT, 0x007a_1033), "out of reset"),
        (Wrong::Left(DRIVES_AT, 0x0100_0100), "GPIO60 is in use"),
        (Wrong::Left(DRIVES_AT, 0x0100_0001), "GPIO61 is in use"),
        (Wrong::Left(DRIVES_AT, 0x0700_0101), "GPIO63 is in use"),
    ];
    at_once(&all, |at, (wrong, says)| {
        let (found, after) = tried(&format!("wires_in_use_{at}"), RIGHT, *wrong, |_| ());
        let said = found.expect_err("it was found right");
        assert!(said.contains(says), "{wrong:?}: {said}");
        assert!(after.wrote.is_empty(), "{wrong:?}: {:x?}", after.wrote);
    });
}

/// Each thing that can go wrong with the right wires is said, and the board is as it was after it.
#[test]
fn whatever_goes_wrong_is_said_and_every_word_is_put_back() {
    let all = [
        (
            Wrong::HeldLow(60),
            "pin 37 reads low before anything is said",
        ),
        (
            Wrong::HeldLow(61),
            "pin 38 reads low before anything is said",
        ),
        (
            Wrong::HeldLow(63),
            "pin 35 reads low before anything is said",
        ),
        (
            Wrong::HeldHigh(61),
            "pin 38 is to be low and is not: it is held",
        ),
        (
            // As it is joined to itself, then "wait" and "send", and no more.
            Wrong::Stays(SECOND + 0x10, 3),
            "pin 38 is to be high and is not: it is held",
        ),
        (
            Wrong::NeverWaits,
            "said \"wait\", and the adapter sent all the same",
        ),
        (Wrong::HalfSpeed, "damaged"),
        (Wrong::ToBoard(100), "heard 0x65 where 0x64 was sent"),
        (
            Wrong::FromBoard(200),
            "256 bytes the board sent 256 came, and the first 200 were right",
        ),
        (
            Wrong::Loses(7),
            "256 bytes the board sent 255 came, and the first 7 were right",
        ),
        (
            Wrong::Loses(255),
            "256 bytes the board sent 255 came, and the first 255 were right",
        ),
        (Wrong::Another(255), "the board heard more than was sent"),
        (
            Wrong::Noise(9),
            "every byte was right, and the adapter says",
        ),
        (Wrong::Damages(100), "its line's status is 0x79"),
        (Wrong::Twice(20), "was lost"),
        (Wrong::Twice(31), "was lost"),
        (Wrong::Stays(CLOCKS_AT, 0), "did not come on"),
        (Wrong::Stays(RESETS_ASSERTED_AT, 0), "did not come on"),
        (
            Wrong::Stays(HEARS_AT, 0),
            "0x130400b4 was to be 3e000000 and reads 00000000",
        ),
        (
            Wrong::Stays(CARRIES_AT, 0),
            "0x1304007c was to be 4413435e and reads 5f135d5e",
        ),
        (
            Wrong::Stays(DRIVES_AT, 0),
            "0x1304003c was to be 01000001 and reads 01000101",
        ),
        (Wrong::Stays(SECOND + 0x0c, 0), "did not open its divisor"),
        (Wrong::Stays(SECOND + 0x10, 0), "was not joined to itself"),
    ];
    at_once(&all, |at, (wrong, says)| {
        let (found, after) = tried(&format!("wires_wrong_{at}"), RIGHT, *wrong, |_| ());
        let said = found.expect_err("it was found right");
        assert!(said.contains(says), "{wrong:?}: {said}");
        assert!(!said.contains("; and "), "{wrong:?}: {said}");
        assert!(after.is_as_before(&before(*wrong)), "{wrong:?}");
    });
}

/// For a brain the port is left on once all went right: at its speed, saying "wait", with nothing
/// in it but the byte that was left for the guard. The three pins are the port's, and no other word
/// is changed.
#[test]
fn for_a_brain_the_port_stays_on_and_says_wait() {
    at_once(&[0x01, 0x80, 0xff], |at, byte| {
        let test = format!("wires_left_on_{at}");
        let then = Then::StaysOn(*byte);
        let (found, after) = tried_then(&test, RIGHT, Wrong::Nothing, then, |_| ());
        assert_eq!(found.map(|found| found.to_board), Ok(256));
        assert!(!after.fought && !after.unready && !after.low);
        assert_eq!(after.port, [1, 3, 0, u32::from(*byte)]);
        assert_eq!(after.unread, 0);
        let mut words = before(Wrong::Nothing);
        for (at, word) in [
            (CLOCKS_AT, 0x8000_0000),
            (CLOCKS_AT + 4, 0x8000_0000),
            (RESETS_ASSERTED_AT, 0xff85_efcc),
            (RESETS_RELEASED_AT, 0x007a_1033),
            (DRIVES_AT, 0x0000_0001),
            (CARRIES_AT, 0x4413_435e),
            (HEARS_AT, 0x3e00_0000),
            (pad_at(61), 9),
            (pad_at(63), 9),
        ] {
            assert_ne!(words.insert(at, word), Some(word), "{at:#x}");
        }
        assert_eq!(after.words, words);
    });
}

/// And if anything was wrong, it is not left on.
#[test]
fn a_port_that_was_to_stay_on_is_put_back_if_anything_is_wrong() {
    let all = [
        (RIGHT, Wrong::NeverWaits, "the adapter sent all the same"),
        (RIGHT, Wrong::FromBoard(200), "the first 200 were right"),
        (
            RIGHT,
            Wrong::Stays(SECOND + SCR, 0),
            "the byte 0xa5 was left in the port, and it has 0x00",
        ),
        (
            one_each([Some(63), Some(60), Some(61)]),
            Wrong::Nothing,
            "to be on pin 37 alone, and the board finds it on pin 35",
        ),
    ];
    at_once(&all, |at, (wired, wrong, says)| {
        let test = format!("wires_not_left_on_{at}");
        let (found, after) = tried_then(&test, *wired, *wrong, Then::StaysOn(0xa5), |_| ());
        let said = found.expect_err("it was found right");
        assert!(said.contains(says), "{wrong:?}: {said}");
        assert!(after.is_as_before(&before(*wrong)), "{wrong:?}");
    });
}

/// What can't be put back is said, each word of it, and the rest is put back all the same.
#[test]
fn what_is_not_as_it_was_is_said() {
    let stay = [
        (HEARS_AT, "0x130400b4 reads 3e000000 and was 00000000"),
        (CARRIES_AT, "0x1304007c reads 4413435e and was 5f135d5e"),
        (DRIVES_AT, "0x1304003c reads 01000001 and was 01000101"),
        (pad_at(61), "0x13040214 reads 00000009 and was 00000001"),
        (CLOCKS_AT, "the second port was not switched off as it was"),
        (
            RESETS_ASSERTED_AT,
            "the second port was not switched off as it was",
        ),
    ];
    at_once(&stay, |at, (word, says)| {
        let wrong = Wrong::Stays(*word, 1);
        let (found, after) = tried(&format!("wires_stay_{at}"), RIGHT, wrong, |_| ());
        let said = found.expect_err("it was found right");
        assert!(said.contains(says), "{word:#x}: {said}");
        let mut before = before(wrong);
        for (at, was) in &mut before {
            // What says that the resets are let go is changed with them.
            let with_it = (*word, *at) == (RESETS_ASSERTED_AT, RESETS_RELEASED_AT);
            if at == word || with_it {
                assert_ne!(after.words[at], *was);
                *was = after.words[at];
            }
        }
        assert_eq!(after.words, before, "{word:#x}");
    });
    let (found, after) = tried("wires_stay_low", RIGHT, Wrong::StaysLow, |_| ());
    let said = found.unwrap_err();
    assert!(
        said.contains("pin 37 reads low once the adapter lets its wire go"),
        "{said}"
    );
    assert_eq!(after.words, before(Wrong::StaysLow));
}

/// A board that hangs is said to have, and, once a word was written, that none was put back.
#[test]
fn a_board_that_hangs_is_said_to() {
    // The fourteenth is typed while the adapter holds its wire low.
    at_once(&[3, 14, 40, 700], |at, line| {
        let test = format!("wires_hangs_{at}");
        let (found, after) = tried(&test, RIGHT, Wrong::Hangs(*line), |_| ());
        let said = found.expect_err("it was found right");
        assert!(said.contains("no prompt within"), "{line}: {said}");
        let not_back = said.contains("the board doesn't answer, and nothing was put back");
        assert_eq!(not_back, !after.wrote.is_empty(), "{line}: {said}");
        assert_eq!(not_back, *line > 9, "nine lines only read");
        assert!(!after.fought && !after.low, "{line}");
    });
}

/// A byte of a word takes the place of that one alone.
#[test]
fn a_byte_is_put_in_its_place() {
    assert_eq!(with_byte(0x1122_3344, 0, 0xab), 0x1122_33ab);
    assert_eq!(with_byte(0x1122_3344, 3, 0), 0x0022_3344);
}
