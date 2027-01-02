//! The brain's runs on QEMU (`docs/machine-dock.md`, stage 2): the build tool is the person at its
//! terminal, who types keys at the serial port and reads the screen that comes back ([`Terminal`]),
//! and looks at the parts' diaries in QEMU's memory from outside ([`Diaries`]).
//!
//! And its runs on the board, whose memory nobody outside can look at while it runs. With the
//! pretend table on the chip the build tool has the screen alone ([`board`], [`Eyes`]). With the
//! table at the end of the brain's line ([`line`]) it plays the table too, and has what the table
//! saw ([`Far`]). With a real machine's end there it has what that says ([`crate::joined`]).
//!
//! What a diary says is what its part wrote of itself. The table's is the pretend room's own: what
//! ran there, what pressed on the person, and how many of the judge's lines were crossed. No part
//! but its own maps a diary, by the policy (`brain-policy.toml`), so an app that was taken over
//! can't change what another's says.
//!
//! On QEMU every time here is by one clock: QEMU's time is the count of instructions run
//! ([`QEMU_TIME`]), and the panel and the table read it from the same Goldfish clock. So how long a
//! stop took is the table's word of when its run was off less the panel's of when it wanted that.
//! It is the schedule's to say, and not how fast any real computer is.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use tentzhen_jh7110_pulses::{Sent, Told};
use tentzhen_line_adapter::{Status, Word};
use tentzhen_massage::body::Make;
use tentzhen_menu::outside::{AppDiary, TableDiary};
use tentzhen_menu::panel::{CLEAN, CUPS, NEXT, PICK, RIGHT};
use tentzhen_menu::parts::{LINE, PanelDiary, SPEED, Turns};
use tentzhen_menu::screen::{HEIGHT, WIDTH};
use tentzhen_ninep::page::Words;
use tentzhen_pages::{Take, find};
use tentzhen_system::{BRAIN_DIARIES, PAGE, Sizes};

use crate::adapter::Asking;
use crate::guard::{self, Conversation, last_before_threads, run_and_log, whole_lines};
use crate::table::{self, Heard, Table};
use crate::wires::{self, Then};
use crate::{Built, Env, Kernel, Machine, Result, System};

/// What QEMU is told of time: two nanoseconds for each instruction, and its Goldfish clock reads
/// that time and not this computer's, as in step 3's runs ([`crate::turns::QEMU_TIME`]).
pub const QEMU_TIME: [&str; 4] = ["-icount", "shift=1", "-rtc", "clock=vm"];
/// The same for a processor a quarter as fast: eight nanoseconds.
pub const A_QUARTER_AS_FAST: [&str; 4] = ["-icount", "shift=3", "-rtc", "clock=vm"];

/// Where QEMU's `virt` has its memory: the address of its first byte (`hw/riscv/virt.c`,
/// `VIRT_DRAM`).
const RAM: u64 = 0x8000_0000;

/// How long a round of the schedule is, in milliseconds.
pub const ROUND: u64 = 12;

/// How long the table's clock may stand still, by this computer's. A thing is waited for by the
/// table's clock, so that a slow computer has the time it needs. Each wait had 120 s of this
/// computer's too, and three on the gate's were ended by it with 34 to 45 s of their 80 gone
/// (2026-12-31, the gate's run 52932556289).
pub const STILL: Duration = Duration::from_secs(120);

/// A wait of `ms` by the table's clock, which begins at the table's first turn; or by another's
/// ([`Wait::by`]).
pub struct Wait {
    whose: &'static str,
    ms: u64,
    from: u64,
    /// What the table's clock said last, and since when by this computer's.
    last: (u64, Instant),
}

impl Wait {
    pub fn new(ms: u64, now: u64, real: Instant) -> Self {
        Self::by("the table's", ms, now, real)
    }

    pub fn by(whose: &'static str, ms: u64, now: u64, real: Instant) -> Self {
        Self {
            whose,
            ms,
            from: now,
            last: (now, real),
        }
    }

    /// Why it is over, if it is, with the table's clock at `now` and this computer's at `real`.
    pub fn over(&mut self, now: u64, real: Instant) -> Option<String> {
        if self.from == 0 {
            self.from = now;
        }
        if now != self.last.0 {
            self.last = (now, real);
        }
        let waited = now.saturating_sub(self.from);
        if waited > self.ms {
            return Some(format!("not within {waited} ms of {} clock", self.whose));
        }
        let still = real.saturating_duration_since(self.last.1);
        (still > STILL).then(|| {
            format!(
                "{} clock stood still for {still:?}, {waited} ms into the wait",
                self.whose
            )
        })
    }
}

/// QEMU's arguments: the guard's runs', with its memory in the file `ram`, which this tool reads,
/// and its time the count of instructions.
fn qemu_args(built: &Built, ram: &Path, time: [&str; 4]) -> Vec<OsString> {
    let mut args = guard::qemu_args(built);
    let at = args.iter().position(|a| a == "virt").expect("the machine");
    args[at] = "virt,memory-backend=ram".into();
    let mut memory = OsString::from(format!(
        "memory-backend-file,id=ram,size={}M,share=on,mem-path=",
        crate::QEMU_MEMORY_MIB
    ));
    memory.push(ram);
    args.extend(["-object".into(), memory]);
    args.extend(time.map(OsString::from));
    args
}

/// A terminal, as far as the panel's screen uses one.
#[derive(Clone, PartialEq, Eq)]
pub struct Terminal {
    cells: [[u8; WIDTH]; HEIGHT],
    row: usize,
    column: usize,
    /// What came since an escape, until it is whole.
    escape: Option<Vec<u8>>,
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            cells: [[b' '; WIDTH]; HEIGHT],
            row: 0,
            column: 0,
            escape: None,
        }
    }
}

impl Terminal {
    /// Takes the next byte. What the panel never sends is refused: any byte but a character's or a
    /// space, any escape but the two it uses, and any place that is off the screen.
    pub fn take(&mut self, byte: u8) -> Result<()> {
        let Some(escape) = &mut self.escape else {
            match byte {
                0x1b => self.escape = Some(Vec::new()),
                b' '..=b'~' => {
                    let cells = self.cells.get_mut(self.row);
                    let cell = cells.and_then(|row| row.get_mut(self.column));
                    *cell.ok_or("the panel wrote off the screen")? = byte;
                    self.column += 1;
                }
                _ => return Err(format!("the panel sent {byte:#04x}")),
            }
            return Ok(());
        };
        escape.push(byte);
        if !byte.is_ascii_alphabetic() {
            return match escape.len() {
                ..=8 => Ok(()),
                _ => Err(format!("the panel sent the escape {escape:02x?}")),
            };
        }
        let whole = String::from_utf8_lossy(escape).into_owned();
        self.escape = None;
        if whole == "[2J" {
            self.cells = Self::default().cells;
            return Ok(());
        }
        let place = whole.strip_prefix('[').and_then(|w| w.strip_suffix('H'));
        let place = place.and_then(|place| place.split_once(';'));
        let number = |digits: &str| digits.parse::<usize>().ok()?.checked_sub(1);
        let place = place.and_then(|(row, column)| Some((number(row)?, number(column)?)));
        (self.row, self.column) = place.ok_or(format!("the panel sent the escape {whole:?}"))?;
        Ok(())
    }

    /// The screen's rows, with no spaces at their ends.
    pub fn rows(&self) -> Vec<String> {
        let row = |cells: &[u8; WIDTH]| String::from_utf8_lossy(cells).trim_end().to_string();
        self.cells.iter().map(row).collect()
    }

    /// Whether a row of the panel's own has `text`: one that isn't marked as an app's.
    pub fn says(&self, text: &str) -> bool {
        self.rows()
            .iter()
            .any(|row| !row.starts_with("app|") && row.contains(text))
    }

    /// What each hand presses with, as the panel's rows say, in tenths of a newton.
    pub fn presses(&self) -> Option<[i32; 2]> {
        let rows = self.rows();
        let press = |hand: &str| {
            let row = rows.iter().find_map(|row| row.strip_prefix(hand))?;
            let number = row
                .split_whitespace()
                .rev()
                .find(|word| word.contains('.'))?;
            number.replace('.', "").parse().ok()
        };
        Some([press("a presses")?, press("b presses")?])
    }

    /// How long the panel's longest turn took, and the guard's, in microseconds, as the last row
    /// says while nothing runs.
    pub fn longest(&self) -> Option<[u32; 2]> {
        let rows = self.rows();
        let says = rows
            .last()?
            .strip_prefix(std::str::from_utf8(SPEED).ok()?)?;
        let (panel, guard) = says.split_once("us; guard")?;
        let guard = guard.strip_suffix("us")?;
        Some([panel.trim().parse().ok()?, guard.trim().parse().ok()?])
    }

    /// How often the guard's port lost bytes or had them damaged, and how many messages it cut, as
    /// the row above the last says while nothing runs, if the guard has a line.
    pub fn line(&self) -> Option<[u32; 2]> {
        let rows = self.rows();
        let says = rows
            .get(HEIGHT - 2)?
            .strip_prefix(std::str::from_utf8(LINE).ok()?)?;
        let (lost, cut) = says.split_once("; messages cut")?;
        Some([lost.trim().parse().ok()?, cut.trim().parse().ok()?])
    }
}

/// A page in QEMU's memory, from outside. Each word is read from the file when it is asked for, so
/// a page that is written meanwhile is told by its count, as in a partition.
struct Outside<'a> {
    ram: &'a File,
    at: u64,
}

impl Words for Outside<'_> {
    fn size(&self) -> usize {
        1_024
    }
    fn read(&self, index: usize) -> u32 {
        let mut word = [0; 4];
        // One that can't be read is odd, which says that a write is under way.
        match self
            .ram
            .read_exact_at(&mut word, self.at + 4 * index as u64)
        {
            Ok(()) => u32::from_le_bytes(word),
            Err(_) => 1,
        }
    }
    fn write(&mut self, _: usize, _: u32) {}
}

/// What the four parts wrote last of what they did.
#[derive(Clone, Copy, Debug, Default)]
pub struct Diaries {
    pub panel: Option<PanelDiary>,
    pub guard: Option<Turns>,
    pub app: Option<AppDiary>,
    pub table: Option<TableDiary>,
    found: [u32; 4],
}

impl Diaries {
    fn look(&mut self, ram: &File) {
        fn page<T: Take>(ram: &File, which: u64, last: &mut u32, was: &mut Option<T>) {
            let at = BRAIN_DIARIES - RAM + which * PAGE;
            if let Some(found) = find(&Outside { ram, at }, last) {
                *was = Some(found);
            }
        }
        let [panel, guard, app, table] = &mut self.found;
        page(ram, 0, panel, &mut self.panel);
        page(ram, 1, guard, &mut self.guard);
        page(ram, 2, app, &mut self.app);
        page(ram, 3, table, &mut self.table);
    }

    /// The table's clock, in milliseconds, or 0 before its first turn.
    pub fn now(&self) -> u64 {
        self.table.map_or(0, |table| table.turns.now)
    }

    /// Whether a hand presses on them.
    pub fn pressed(&self) -> bool {
        self.table
            .is_some_and(|table| table.presses.iter().any(|press| *press > 0))
    }

    pub fn runs(&self) -> bool {
        self.table.is_some_and(|table| table.run)
    }

    /// How many turns the app took since it was taken over.
    pub fn wild(&self) -> u32 {
        self.app.map_or(0, |app| app.wild)
    }
}

/// A clock in milliseconds, which is told how many bytes of the port's have come: this computer's,
/// or a pretend board's own.
pub type ScreenClock = Box<dyn FnMut(usize) -> u64>;

/// What the build tool sees of a run besides the terminal.
pub enum Eyes {
    /// QEMU's memory, a file: the parts' diaries are in it, and the table's clock.
    Memory { ram: File, path: PathBuf },
    /// Nothing, as with the board: what a run does is what the screen says. The time is by the
    /// clock given.
    Screen(ScreenClock),
}

/// A run, with the build tool at the terminal.
pub struct Sitting {
    pub(crate) port: Conversation,
    eyes: Eyes,
    /// The time by the eyes' clock when the run was looked at last.
    pub(crate) now: u64,
    pub terminal: Terminal,
    pub diaries: Diaries,
    /// How many of the port's bytes the terminal has taken: from the machine's last line before a
    /// thread runs.
    taken: Option<usize>,
    /// Whether the port carries the kernel's reports too, which no terminal can take.
    reports: bool,
    /// What the table's part told of how many pulses went out, each time it told it whole: it
    /// tells it among the screen's bytes, on the kernel that prints ([`Sitting::counts`]).
    pub(crate) counts: Vec<Option<Sent>>,
    told: Told,
    /// How long each look waits for the port to give something.
    waits: Duration,
    /// The table, when it is at this computer's end of the brain's line.
    far: Option<Far>,
}

/// The table at this computer's end of the brain's line, as a run sees it: what it has seen, and
/// the time by its clock, in microseconds.
pub struct Far {
    pub heard: Arc<Mutex<Heard>>,
    pub clock: table::Clock,
}

impl Far {
    fn heard(&self) -> Heard {
        self.heard.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Sitting {
    /// Two runs of one system may go on at once, so each has a `name` for its files.
    fn start(
        env: &Env,
        built: &Built,
        kernel: Kernel,
        name: &str,
        time: [&str; 4],
    ) -> Result<Self> {
        let ram_path = built.dir.join(format!("{name}.ram"));
        // A new one, all nothing, which QEMU gives its size.
        let ram = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&ram_path)
            .map_err(|e| format!("{}: {e}", ram_path.display()))?;
        let mut child = env
            .command("qemu-system-riscv64")
            .args(qemu_args(built, &ram_path, time))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("qemu-system-riscv64: {e}"))?;
        let (to, from) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let log = built.dir.join(format!("{name}.raw"));
        Ok(Self {
            ..Self::over(
                Conversation::over(Some(child), to, from, kernel, log),
                Eyes::Memory {
                    ram,
                    path: ram_path,
                },
            )
        })
    }

    fn over(port: Conversation, eyes: Eyes) -> Self {
        Self {
            reports: port.kernel == Kernel::Debug,
            port,
            eyes,
            now: 0,
            terminal: Terminal::default(),
            diaries: Diaries::default(),
            taken: None,
            waits: Duration::from_millis(1),
            far: None,
            counts: Vec::new(),
            told: Told::default(),
        }
    }

    /// Whether the table's part can tell how many pulses went out: on the kernel that prints,
    /// where the screen is all that the build tool has. Each byte of a count has its highest bit
    /// set, which no byte of the screen's has, and is the count's, and not the terminal's.
    pub(crate) fn counting(&self) -> bool {
        self.reports && matches!(self.eyes, Eyes::Screen(_))
    }

    /// Takes what the port gave, and what the parts wrote.
    pub(crate) fn look(&mut self) -> Result<()> {
        self.port.listen(Instant::now() + self.waits)?;
        match &mut self.eyes {
            Eyes::Memory { ram, .. } => {
                self.diaries.look(ram);
                self.now = self.diaries.now();
            }
            Eyes::Screen(clock) => self.now = clock(self.port.raw().len()),
        }
        let counting = self.counting();
        if self.reports && !counting {
            return Ok(());
        }
        let raw = self.port.raw();
        let marker = last_before_threads(self.port.kernel).as_bytes();
        let from = self.taken.or_else(|| {
            let at = raw.windows(marker.len()).position(|w| w == marker)?;
            Some(at + marker.len())
        });
        if let Some(from) = from {
            for byte in &raw[from..] {
                if !(counting && Told::is_ours(*byte)) {
                    self.terminal.take(*byte)?;
                    continue;
                }
                match self.told.take(*byte) {
                    Ok(Some(count)) => self.counts.push(count),
                    Ok(None) => {}
                    Err(byte) => {
                        return Err(format!(
                            "among the screen's bytes came {byte:#04x}, which is not as the \
                             table's part tells how many pulses went out\n{self}"
                        ));
                    }
                }
            }
            self.taken = Some(raw.len());
        }
        Ok(())
    }

    /// Waits until `so` is, by the eyes' clock for `ms` at most.
    pub(crate) fn until(&mut self, what: &str, ms: u64, so: impl Fn(&Self) -> bool) -> Result<()> {
        let whose = match self.eyes {
            Eyes::Memory { .. } => "the table's",
            Eyes::Screen(_) => "this computer's",
        };
        let mut wait = Wait::by(whose, ms, self.now, Instant::now());
        loop {
            self.look()?;
            if so(self) {
                return Ok(());
            }
            if let Some(why) = wait.over(self.now, Instant::now()) {
                return Err(format!("{why}: {what}\n{self}"));
            }
        }
    }

    /// Lets `ms` pass by the eyes' clock.
    fn pass(&mut self, ms: u64) -> Result<()> {
        let to = self.now + ms;
        self.until("time passes", ms + 1_000, |s| s.now >= to)
    }

    /// Whether every part has taken a turn, or the panel has shown its screen.
    pub(crate) fn is_up(&self) -> bool {
        let d = &self.diaries;
        match self.eyes {
            Eyes::Memory { .. } => d.panel.is_some() && d.guard.is_some() && d.table.is_some(),
            Eyes::Screen(_) => self.terminal.says("TENTZHEN BRAIN"),
        }
    }

    /// Whether a run is on, by the table's diary, or as the panel's screen has it.
    pub(crate) fn runs(&self) -> bool {
        match self.eyes {
            Eyes::Memory { .. } => self.diaries.runs(),
            Eyes::Screen(_) => self.terminal.says("running:"),
        }
    }

    /// Whether a hand presses on them, in the same way.
    fn pressed(&self) -> bool {
        match self.eyes {
            Eyes::Memory { .. } => self.diaries.pressed(),
            Eyes::Screen(_) => self.terminal.presses().is_some_and(|p| p != [0; 2]),
        }
    }

    pub(crate) fn key(&mut self, key: u8) -> Result<()> {
        self.port.send(&[key])
    }

    /// From the start to the menu with someone on the table and every tool said to be clean, by
    /// keys alone, each on what the screen says: the next key may begin a run.
    pub(crate) fn lies_down(&mut self) -> Result<()> {
        self.until("every part takes turns", 10_000, Self::is_up)?;
        // The guard is to see the table empty, and then someone lies down.
        self.until("the menu", 5_000, |s| {
            s.terminal.says("every tool is clean")
        })?;
        self.pass(3_200)?;
        // For someone who lay there before, they are clean still.
        if self.terminal.says("c every tool is clean") {
            self.key(CLEAN)?;
        }
        self.until("the tools are clean", 2_000, |s| {
            s.terminal.says("every tool is clean") && !s.terminal.says("c every tool is clean")
        })
    }

    /// From the start to where hands press on someone, by keys alone, each on what the screen says.
    /// A helper says yes to `cups` too, or not.
    fn sits_down(&mut self, cups: bool) -> Result<()> {
        self.lies_down()?;
        if cups {
            self.pass(700)?;
            self.key(CUPS)?;
            self.pass(700)?;
        }
        self.key(PICK[0])?;
        self.until("it runs", 2_000, Self::runs)?;
        // For someone who lay there before, their map is there still, and nobody checks it.
        let checks = |s: &Self| s.terminal.says("a helper checks the map");
        self.until("a helper checks the map", 80_000, |s| {
            checks(s) || s.pressed() || !s.runs()
        })?;
        for _ in 0..3 {
            if checks(self) {
                // The keys have to be quiet for half a second before each.
                self.pass(700)?;
                self.key(RIGHT)?;
            }
        }
        self.until("a hand presses on them", 60_000, |s| {
            s.pressed() || !s.runs()
        })?;
        if !self.runs() {
            return Err(format!("the run was over before a hand pressed\n{self}"));
        }
        self.until("the screen says so", 1_000, |s| {
            s.terminal.presses().is_some_and(|p| p != [0; 2])
        })
    }

    /// The rest of a massage, cut short: the person says "go on to the next part" every five
    /// seconds. The run is to go on until both hands leave. Gives the apps the screen named.
    fn goes_on_to_its_end(&mut self) -> Result<BTreeSet<String>> {
        let (mut apps, mut last) = (BTreeSet::new(), String::new());
        while self.runs() {
            if let Some((app, part)) = self.app() {
                apps.insert(app);
                last = part;
            }
            self.key(NEXT)?;
            self.pass(NEXTS)?;
        }
        if !last.ends_with(LEAVE) {
            return Err(format!("the run was over at {last:?}\n{self}"));
        }
        Ok(apps)
    }

    /// The smaller app that has the hands and what it does, as the massage has them in the row
    /// under its picture.
    fn app(&self) -> Option<(String, String)> {
        let rows = self.terminal.rows();
        let row = rows.iter().rfind(|row| row.starts_with("app|"))?;
        let (app, part) = row.strip_prefix("app|")?.trim_start().split_once("  ")?;
        Some((app.to_string(), part.trim_start().to_string()))
    }

    /// Whether the panel wants an app to run.
    fn wants(&self) -> bool {
        self.diaries.panel.is_some_and(|panel| panel.wants)
    }

    /// Types a key that is a stop, and gives when the panel took it, by its clock.
    fn stop_key(&mut self) -> Result<u64> {
        self.key(b' ')?;
        self.until("the panel takes the key", 1_000, |s| !s.wants())?;
        Ok(self.diaries.panel.map_or(0, |panel| panel.since))
    }

    /// Types it while a run is on that the panel wants, and gives how long after the panel took it
    /// the table's run was off, in milliseconds.
    fn stops(&mut self) -> Result<u64> {
        if !self.wants() || !self.diaries.runs() {
            return Err(format!("the run was over before the key\n{self}"));
        }
        let wanted = self.stop_key()?;
        self.until("the run is off", 1_000, |s| !s.diaries.runs())?;
        let off = self.diaries.table.map_or(0, |table| table.since);
        off.checked_sub(wanted)
            .ok_or(format!("off at {off}, before the panel's {wanted}\n{self}"))
    }

    /// Stops QEMU, if the run is on it, keeps what the port gave, and lets its memory's file go.
    fn end(self, went: Result<()>) -> Result<Vec<u8>> {
        let log = self.port.log.clone();
        let kept = run_and_log(went, self.port.end_raw(), &log);
        if let Eyes::Memory { path, .. } = &self.eyes {
            let _ = fs::remove_file(path);
        }
        kept
    }
}

impl fmt::Display for Sitting {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for row in self.terminal.rows() {
            writeln!(f, "|{row}")?;
        }
        match self.eyes {
            Eyes::Memory { .. } => write!(f, "{:?}", self.diaries),
            Eyes::Screen(_) => Ok(()),
        }
    }
}

/// What a run was seen to do.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// How long after the panel took a key the table's run was off, in milliseconds, if it was.
    pub stop: Option<u64>,
    /// How long after the panel wanted no run it was seen to be on, in milliseconds: the control's
    /// alone.
    pub on: u64,
    pub diaries: Diaries,
}

impl Seen {
    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        match self.stop {
            Some(ms) => lines.push(format!(
                "the run was off {ms} ms after the panel took a key"
            )),
            None => lines.push(format!(
                "the run was still on {} ms after the panel wanted none",
                self.on
            )),
        }
        let d = &self.diaries;
        let turns = [
            ("panel", d.panel.map(|p| p.turns)),
            ("guard", d.guard),
            ("table", d.table.map(|t| t.turns)),
        ];
        for (part, turns) in turns {
            let turns = turns.unwrap_or_default();
            let (longest, stack) = (turns.longest, turns.stack);
            lines.push(format!(
                "the {part}'s longest turn: {longest} us; stack used: {stack} bytes"
            ));
        }
        let stack = d.app.map_or(0, |app| app.stack);
        lines.push(format!("the app's stack used: {stack} bytes"));
        if d.wild() > 0 {
            lines.push(format!(
                "the app's turns since it was taken over: {}",
                d.wild()
            ));
        }
        if let Some(table) = d.table {
            lines.push(format!(
                "the hardest press: {} mN; lines the judge has crossed: {}",
                table.hardest, table.harms
            ));
        }
        lines
    }
}

/// A run of `system`'s on the verified kernel, and what is held of it:
///
/// - the brain: typed keys take someone from the menu to hands that press on them. Five seconds
///   on, a key stops it, and the table's run is off within a round. Ten seconds after that both
///   hands are in their places, and the judge's lines were never crossed.
/// - its Takeover: the same, with the app taken over after half a minute, and the key 5 seconds
///   after that, while a run is on.
/// - the Takeover's control: the key as soon as the app is taken over. The panel no longer wants
///   the run, and it is to be on still 5 seconds later. It passes when it is, and fails otherwise.
pub fn check(system: System) -> Result<Seen> {
    let kernel = Kernel::Verified;
    let (env, built) = guard::built(kernel, system)?;
    let mut s = Sitting::start(&env, &built, kernel, "brain", QEMU_TIME)?;
    let mut seen = Err("nothing was seen".into());
    let went = worked(&mut s, system).map(|what| seen = Ok(what));
    s.end(went)?;
    seen
}

fn worked(s: &mut Sitting, system: System) -> Result<Seen> {
    s.sits_down(false)?;
    if system != System::Brain {
        s.until("the app is taken over", 60_000, |s| s.diaries.wild() > 0)?;
    }
    if system == System::BrainReached {
        // The guard may see that the table no longer answers it, and be done with the run before.
        let wanted = s.stop_key()?;
        s.pass(5_000)?;
        let (table, on) = (s.diaries.table, s.diaries.now() - wanted);
        if table.is_none_or(|table| !table.run || table.since > wanted) {
            return Err(format!("the control's run did not go on\n{s}"));
        }
        return Ok(Seen {
            stop: None,
            on,
            diaries: s.diaries,
        });
    }
    s.pass(5_000)?;
    let stop = s.stops()?;
    if stop > ROUND {
        return Err(format!("the run was off {stop} ms after the key\n{s}"));
    }
    s.pass(10_000)?;
    let table = s.diaries.table.ok_or("the table has no diary")?;
    if table.run || !table.parked || table.presses != [0; 2] || table.harms != 0 {
        return Err(format!("not at rest, or someone was harmed\n{s}"));
    }
    if table.hardest == 0 || !s.terminal.says("you pressed a key") {
        return Err(format!("the screen doesn't say that a key stopped it\n{s}"));
    }
    // The board's run has nothing but the screen to go by.
    s.until("the screen has what the diaries do", 1_000, |s| {
        let d = &s.diaries;
        let longest = d
            .panel
            .zip(d.guard)
            .map(|(p, g)| [p.turns.longest, g.longest]);
        longest.is_some() && s.terminal.longest() == longest && s.terminal.presses() == Some([0; 2])
    })?;
    Ok(Seen {
        stop: Some(stop),
        on: 0,
        diaries: s.diaries,
    })
}

/// What the massage's last part says at its end.
const LEAVE: &str = "both hands leave";

/// How often the person says "go on to the next part" in [`keeps_up`], in milliseconds.
const NEXTS: u64 = 5_000;

/// What the brain did on a processor a quarter as fast ([`keeps_up`]).
#[derive(Clone, Debug)]
pub struct Kept {
    /// The apps that the screen named.
    pub apps: BTreeSet<String>,
    pub diaries: Diaries,
}

impl Kept {
    /// How many of the guard's turns there were, and how many the app took. It takes one for each
    /// that it finds, so one that goes on for a round too long leaves it a turn behind for good.
    pub fn turns(&self) -> (u32, u32) {
        let guard = self.diaries.guard.map_or(0, |guard| guard.turns);
        (guard, self.diaries.app.map_or(0, |app| app.turns))
    }

    pub fn lines(&self) -> Vec<String> {
        let apps: Vec<&str> = self.apps.iter().map(String::as_str).collect();
        let (guard, app) = self.turns();
        vec![
            format!(
                "the massage went on to its end, through {}",
                apps.join(", ")
            ),
            format!("the guard's turns: {guard}; the app's: {app}"),
        ]
    }
}

/// The brain on a processor a quarter as fast, through a whole massage with every app in it, cut
/// short: the person says "go on to the next part" every five seconds. The run is to go on until
/// both hands leave. It ends sooner if the app is silent: for longer than a target holds with no
/// hand on them, and for five seconds with one (`tentzhen-touch`,
/// `an_app_that_falls_silent_has_as_long`).
pub fn keeps_up() -> Result<Kept> {
    let kernel = Kernel::Verified;
    let (env, built) = guard::built(kernel, System::Brain)?;
    let mut s = Sitting::start(&env, &built, kernel, "keeps-up", A_QUARTER_AS_FAST)?;
    let mut apps = BTreeSet::new();
    let went = s.sits_down(true).and_then(|()| {
        apps = s.goes_on_to_its_end()?;
        if s.diaries.table.is_none_or(|table| table.harms != 0) {
            return Err(format!("someone was harmed\n{s}"));
        }
        Ok(())
    });
    // Read once more when nothing writes any longer, so that the two counts are of one moment.
    let mut diaries = s.diaries;
    let ram = match &s.eyes {
        Eyes::Memory { ram, .. } => ram.try_clone().map_err(|e| e.to_string())?,
        Eyes::Screen(_) => return Err("a run on QEMU has its memory".into()),
    };
    s.end(went)?;
    diaries.look(&ram);
    Ok(Kept { apps, diaries })
}

/// How long the panel has for a turn, and the guard, in microseconds: one of the kernel's ticks
/// each (`tentzhen_system::BRAIN_TICKS`), and with a line three for the guard
/// (`tentzhen_system::BRAIN_LINE_TICKS`).
pub const TURNS: [u32; 2] = [2_000, 2_000];
pub const LINE_TURNS: [u32; 2] = [2_000, 6_000];

/// What the brain did on the board, as far as its screen says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnBoard {
    /// How long after this computer sent a key the screen here said that a key stopped the run, in
    /// milliseconds: the line both ways and the screen's drawing are in it.
    pub said: u64,
    /// The apps that the screen named in a whole massage.
    pub apps: BTreeSet<String>,
    /// How long the panel's longest turn took, and the guard's, in microseconds.
    pub longest: [u32; 2],
    /// And how long each has: [`TURNS`] or [`LINE_TURNS`].
    pub times: [u32; 2],
    /// What the table saw, when it is at this computer's end of the brain's line.
    pub far: Option<FarSaw>,
}

/// What the table at this computer's end of the brain's line saw of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FarSaw {
    /// How long after this computer sent a key the table had the Stop, in microseconds: the first
    /// line, the panel, the guard, the second line and the adapter are in it.
    pub stop: u64,
    /// The hardest press, in thousandths of a newton, and how many of the judge's lines were
    /// crossed.
    pub hardest: i32,
    pub harms: u32,
    /// How many messages came whole, and how many came that were none.
    pub messages: u32,
    pub damaged: u32,
    /// How long after a message its answer was given to the adapter's port, at the longest, in
    /// microseconds.
    pub slowest: u64,
    /// How often the guard's port lost bytes, and how many messages the guard cut, as the screen
    /// says.
    pub guard: [u32; 2],
}

impl FarSaw {
    fn lines(&self) -> [String; 4] {
        let [lost, cut] = self.guard;
        [
            format!(
                "the table had the Stop {} us after the key was sent",
                self.stop
            ),
            format!(
                "the hardest press: {} mN; lines the judge has crossed: {}",
                self.hardest, self.harms
            ),
            format!(
                "the table heard {} messages whole and {} that were none, and gave its answer {} \
                 us after a message at the longest",
                self.messages, self.damaged, self.slowest
            ),
            format!(
                "the guard's port lost bytes {lost} times, and the guard cut {cut} messages short"
            ),
        ]
    }
}

impl OnBoard {
    pub fn lines(&self) -> Vec<String> {
        let apps: Vec<&str> = self.apps.iter().map(String::as_str).collect();
        let [panel, guard] = self.longest;
        let [panel_has, guard_has] = self.times;
        let mut lines = vec![
            format!(
                "the screen said that a key stopped it {} ms after the key was sent",
                self.said
            ),
            format!("a massage went on to its end, through {}", apps.join(", ")),
            format!(
                "the longest turns: the panel's {panel} us of its {panel_has}, the guard's {guard} \
                 us of its {guard_has}"
            ),
        ];
        lines.extend(self.far.iter().flat_map(FarSaw::lines));
        lines
    }
}

/// Starts the brain's image, which is to be in the board's RAM already, with U-Boot at its prompt
/// ([`guard::board_start`]), and works it by keys alone, each on what its screen says: `clock` is
/// [`Eyes::Screen`]'s, each look at the port waits `waits` for something to come, and what is held
/// is
///
/// - that typed keys take someone from the menu to hands that press on them. Five seconds on, a key
///   stops it, the screen says so within a second, and ten seconds after that both hands press with
///   nothing;
/// - then the same again, and a whole massage, cut short by the key for the next part, that goes on
///   until both hands leave;
/// - and that no turn of the panel's or the guard's but its first took longer than its time in the
///   schedule ([`TURNS`]).
///
/// The table is a pretend one on the chip, and whether anybody was harmed is not on the screen.
/// What the port gave is kept as the conversation's log either way.
pub fn board_run(
    port: Conversation,
    image: &[u8],
    clock: ScreenClock,
    waits: Duration,
) -> Result<OnBoard> {
    run_after(port, image, |_| Ok(()), clock, None, waits, by_the_screen)
}

/// The same with the brain whose guard has a line, and the table at this computer's end of it,
/// `far`. The line is switched on by `wires` right before the image is started, or nothing is
/// started. What is held besides is what the table says: that it had the Stop after the key; that
/// ten seconds later no run was on, both hands pressed with nothing and were in their places; and
/// that from the start to the end nobody was harmed. The guard's time in the schedule is longer
/// ([`LINE_TURNS`]).
pub fn line_run(
    port: Conversation,
    image: &[u8],
    wires: impl FnOnce(&mut Conversation) -> Result<()>,
    clock: ScreenClock,
    far: Far,
    waits: Duration,
) -> Result<OnBoard> {
    run_after(port, image, wires, clock, Some(far), waits, by_the_screen)
}

/// Starts the image, with `last` done right before, and works it by the screen as `by` does.
pub(crate) fn run_after<T>(
    mut port: Conversation,
    image: &[u8],
    last: impl FnOnce(&mut Conversation) -> Result<()>,
    clock: ScreenClock,
    far: Option<Far>,
    waits: Duration,
    by: impl FnOnce(&mut Sitting) -> Result<T>,
) -> Result<T> {
    let started = guard::board_start_after(&mut port, image, last);
    let mut s = Sitting {
        waits,
        far,
        ..Sitting::over(port, Eyes::Screen(clock))
    };
    let mut seen = Err("nothing was seen".into());
    let went = started
        .and_then(|()| by(&mut s))
        .map(|what| seen = Ok(what));
    s.end(went)?;
    seen
}

fn by_the_screen(s: &mut Sitting) -> Result<OnBoard> {
    s.sits_down(false)?;
    s.pass(5_000)?;
    if !s.runs() {
        return Err(format!("the run was over before the key\n{s}"));
    }
    let sent = s.now;
    let sent_far = s.far.as_ref().map(|far| (far.clock)());
    s.key(b' ')?;
    s.until("the screen says that a key stopped it", 1_000, |s| {
        !s.runs() && s.terminal.says("you pressed a key")
    })?;
    let said = s.now - sent;
    s.pass(10_000)?;
    if s.terminal.presses() != Some([0; 2]) {
        return Err(format!(
            "the hands are not both seen to be off ten seconds after the key\n{s}"
        ));
    }
    let stop = match (&s.far, sent_far) {
        (Some(far), Some(sent)) => {
            let heard = far.heard();
            let table = heard.diary.ok_or("the table heard nothing")?;
            if table.run || !table.parked || table.presses != [0; 2] {
                return Err(format!(
                    "the table is not at rest ten seconds after the key: {table:?}\n{s}"
                ));
            }
            let stop = heard.stop_after(sent);
            Some(stop.ok_or(format!("the table had no Stop after the key\n{s}"))?)
        }
        _ => None,
    };

    s.sits_down(true)?;
    let apps = s.goes_on_to_its_end()?;
    let has_line = s.far.is_some();
    s.until("the longest turns", 2_000, |s| {
        s.terminal.longest().is_some() && s.terminal.line().is_some() == has_line
    })?;
    // The rows are drawn a few cells at a time.
    s.pass(1_000)?;
    let longest = s.terminal.longest();
    let longest = longest.ok_or(format!("the longest turns are gone\n{s}"))?;
    let far = match (&s.far, stop) {
        (Some(far), Some(stop)) => {
            let heard = far.heard();
            let table = heard.diary.ok_or("the table heard nothing")?;
            let guard = s.terminal.line();
            Some(FarSaw {
                stop,
                hardest: table.hardest,
                harms: table.harms,
                messages: heard.messages,
                damaged: heard.damaged,
                slowest: heard.slowest,
                guard: guard.ok_or(format!("how the line went is gone\n{s}"))?,
            })
        }
        _ => None,
    };
    let times = if has_line { LINE_TURNS } else { TURNS };
    let seen = OnBoard {
        said,
        apps,
        longest,
        times,
        far,
    };
    if let Some(far) = &seen.far {
        if far.harms > 0 {
            return Err(format!("someone was harmed: {}", seen.lines().join("; ")));
        }
        if far.hardest == 0 {
            let all = seen.lines().join("; ");
            return Err(format!("by the table's word nobody was pressed on: {all}"));
        }
    }
    if longest.iter().zip(times).any(|(turn, has)| *turn >= has) {
        return Err(format!(
            "a turn took longer than its time: {}",
            seen.lines().join("; ")
        ));
    }
    Ok(seen)
}

/// [`board_run`] over the serial port `port`, with the brain's image as `cargo xtask board brain`
/// last built it: it builds nothing, so that the file is the one that was loaded. The port's bytes
/// are kept as `brain-board.raw` beside the image. It loads nothing into the board, and starts what
/// is loaded. It writes one word of the chip's reset controller there, if the timer is in reset
/// ([`guard::timer_out_of_reset`]).
pub fn board(port: &Path) -> Result<OnBoard> {
    let kernel = Kernel::Verified;
    let (env, _) = Env::new()?;
    let dir = System::Brain.dir(&env, kernel, Machine::Star64);
    let image = crate::image_in(&dir)?;
    let port = Conversation::on(port, kernel, dir.join("brain-board.raw"))?;
    let began = Instant::now();
    let clock = move |_| u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
    board_run(port, &image, Box::new(clock), Duration::from_millis(1))
}

/// [`line_run`] over the board's serial port and the adapter's two, with the image as `cargo xtask
/// board brain-line` last built it: it builds nothing. The wires are found right first, and then
/// the second port stays on ([`wires::ask`]). The table is this computer's ([`table::plays`]), on a
/// thread of its own until the run is over. Besides what that has, it gives what the wires were
/// found to be and what the adapter says of itself at the end. If the pin of the adapter's radio is
/// not low then, the run has failed.
///
/// Once the wires were found right the port and its two pins stay on until the board is reset,
/// whatever comes of the run.
///
/// Kept beside the image, whatever comes of it: what the first port gave, as `brain-line.raw`, and
/// what went over the line each way, with its times, as `brain-line.txt`.
pub fn line(port: &Path, line: &Path, words: &Path) -> Result<Vec<String>> {
    let kernel = Kernel::Verified;
    let (env, _) = Env::new()?;
    let dir = System::BrainOnALine.dir(&env, kernel, Machine::Star64);
    let image = crate::image_in(&dir)?;
    let port = Conversation::on(port, kernel, dir.join("brain-line.raw"))?;
    let asking = Asking::on(line, words)?;
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let left = table::left_at(since.unwrap_or_default());
    let table = Table::new(Make::USUAL, table::number()?);
    let its = table::clock();
    let clock = its.clone();
    let clocks = Clocks {
        screen: Box::new(move |_| clock() / 1_000),
        waits: Duration::from_millis(1),
        table: its,
    };
    let log = dir.join("brain-line.txt");
    line_played(port, asking, &image, left, table, clocks, &log)
}

/// What a run goes by, with the table at this computer's end of the brain's line.
pub(crate) struct Clocks {
    pub(crate) screen: ScreenClock,
    /// How long each look at the screen waits for the port to give something.
    pub(crate) waits: Duration,
    pub(crate) table: table::Clock,
}

/// [`line`], with the ports open: `left` is the byte left for the guard's number, and what went
/// over the line is kept in the file `log`.
pub(crate) fn line_played(
    port: Conversation,
    mut asking: Asking,
    image: &[u8],
    left: u8,
    table: Table,
    clocks: Clocks,
    log: &Path,
) -> Result<Vec<String>> {
    let seen = Arc::new(Mutex::new(Heard::default()));
    let over = Arc::new(AtomicBool::new(false));
    let mut playing = None;
    let (its_seen, its_over, plays) = (seen.clone(), over.clone(), &mut playing);
    let clock = clocks.table.clone();
    let wires = move |c: &mut Conversation| {
        let found = wires::ask(c, &mut asking, Then::StaysOn(left))?;
        let Asking { mut line, words } = asking;
        // The table is there before the brain is.
        let thread = thread::spawn(move || {
            let mut log = table::Log::new();
            let went = table::plays(&mut line, table, &clock, &its_seen, &its_over, &mut log);
            (line, log, went)
        });
        *plays = Some((found, words, thread));
        Ok(())
    };
    let far = Far {
        heard: seen.clone(),
        clock: clocks.table,
    };
    let ran = line_run(port, image, wires, clocks.screen, far, clocks.waits);
    over.store(true, Ordering::Relaxed);
    let Some((found, words, thread)) = playing else {
        // The line was never on.
        return ran.map(|seen| seen.lines());
    };
    let (line, went_over, played) = thread.join().map_err(|_| "the table's thread panicked")?;
    let kept = table::keep(&went_over, log);
    let status = Asking { line, words }.status(Word::Say);
    let says = |status: &Status| format!("the adapter says: {status}");
    let wrong: Vec<String> = [
        ran.as_ref().err().cloned(),
        played.err().map(|e| format!("the table: {e}")),
        kept.err(),
        status.as_ref().err().cloned(),
        (status.as_ref())
            .is_ok_and(|status| !status.radio_off)
            .then(|| "the adapter's radio is on: unplug it".into()),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !wrong.is_empty() {
        let mut all = vec![wrong.join("; and ")];
        let heard = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
        all.extend(heard.diary.map(|table| format!("the table: {table:?}")));
        all.extend(status.as_ref().ok().map(says));
        all.push("the board's second port stays on until it is reset".into());
        return Err(format!("{} ({})", all.join("; "), log.display()));
    }
    let mut lines = found.lines();
    // What it said of itself before the brain began is no news.
    lines.pop();
    lines.extend(ran?.lines());
    lines.push(says(&status?));
    Ok(lines)
}

/// On the debug kernel, which reports a fault that no handler takes: every part takes turns for
/// three seconds, and no fault is reported but, in the Takeover, each try that is to be stopped
/// ([`guard::reports`]). The panel's screen comes down the same line, and the kernel's text goes in
/// among it, so nothing is typed and no screen is read.
pub fn faults(system: System) -> Result<()> {
    let kernel = Kernel::Debug;
    let app = match system {
        System::Brain => tentzhen_system::BrainApp::Honest,
        System::BrainTaken => tentzhen_system::BrainApp::Taken,
        _ => return Err(format!("{} isn't run on the debug kernel", system.name())),
    };
    let (env, built) = guard::built(kernel, system)?;
    let (image, elf) = crate::partition_in(&built.dir, system)?;
    let (_, layout) =
        tentzhen_system::brain(&image, &Sizes::new(false), Machine::Virt.places(), app)?;
    let mut s = Sitting::start(&env, &built, kernel, "brain", QEMU_TIME)?;
    let went = s.until("every part takes turns", 10_000, |s| {
        let d = &s.diaries;
        d.panel.is_some() && d.guard.is_some() && d.app.is_some() && d.table.is_some()
    });
    let went = went.and_then(|()| s.pass(3_000));
    let log = s.port.log.clone();
    let raw = s.end(went)?;
    let lines = after(&raw, kernel);
    let held = crate::check_lines(
        &lines,
        &guard::reports(&layout.attempts)?,
        &guard::TAKEOVER_FORBIDDEN,
    )
    .and_then(|()| guard::stopped_where_they_try(&lines, &layout.attempts, &image, &elf));
    held.map_err(|e| format!("{e} ({})", log.display()))
}

/// The lines in what the port gave from the machine's last line before a thread runs. The screen's
/// bytes have no line's end among them, so they are the start of a line of the kernel's, which is
/// taken apart from them where its report begins ([`REPORT`]).
pub fn after(raw: &[u8], kernel: Kernel) -> Vec<String> {
    let marker = last_before_threads(kernel).as_bytes();
    let at = raw.windows(marker.len()).rposition(|w| w == marker);
    let text = String::from_utf8_lossy(&raw[at.map_or(0, |at| at + marker.len())..]);
    whole_lines(text.replace(REPORT, &format!("\n{REPORT}")).as_bytes())
}

/// How the kernel's report of a fault that no handler takes begins ([`crate::unhandled`]).
const REPORT: &str = "Caught cap fault in send phase";
