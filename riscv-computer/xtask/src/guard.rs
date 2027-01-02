//! The pump guard's run on QEMU (`docs/pump-guard.md`, "The stages"): the build tool plays the
//! controller on the machine's one serial port, reads what the pump side sends there, and answers
//! it or stays silent. The same conversation is held with the board, over its serial port, once
//! the guard's image is in its RAM ([`board`]).
//!
//! QEMU's serial port is on the process's own input and output, raw ([`qemu_args`]): not
//! `-nographic`'s, which takes byte 0x01 from its input as its escape, and 0x01 is the unit every
//! Modbus reply here begins with.
//!
//! What comes from the port is three things in one stream ([`Line`]): what the machine prints as
//! it boots; the pump side's frames; and, on a debug kernel, the outside program's lines, which
//! the kernel's console puts on the same port, anywhere among the frames' bytes. The outside
//! program writes no byte a frame has (`tentzhen-guard1`), so the two come apart by their bytes.
//! Where the boot's text ends and the guard's begins is the last line the machine prints before a
//! thread runs ([`last_before_threads`]): the first frame alone doesn't say, since text a thread
//! sent ahead of it would pass for the boot's.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use tentzhen_partition_abi as abi;
use tentzhen_pump_guard::{FRAMES, Read, crc16};
use tentzhen_system::{Attempt, Image, Sizes};
use tentzhen_well::{Controller, Levels, Program, Site, Tally, Well};

use crate::{BOOT_TIMEOUT, Built, Env, Kernel, Machine, Result, System, uimage};

/// The watch's patience in `tentzhen-guard1`, which the runs below wait out.
pub const PATIENCE: Duration = Duration::from_millis(500);

/// The quiet the watch in `tentzhen-guard1` keeps before each frame, by its clock, which counts
/// whole milliseconds.
pub const GAP: Duration = Duration::from_millis(3);

/// What passes, at the least, between two readings of that clock that are [`GAP`] apart: a
/// millisecond less, since each reading may be up to a millisecond behind the time.
pub const QUIET: Duration = Duration::from_millis(2);

/// A Modbus frame: `body` and its CRC, low byte first.
pub fn framed(body: &[u8]) -> Vec<u8> {
    let mut frame = body.to_vec();
    frame.extend(crc16(body).to_le_bytes());
    frame
}

/// The controller's answer to the tank's read: the level in millimetres.
pub fn tank(millimetres: u16) -> Vec<u8> {
    let [high, low] = millimetres.to_be_bytes();
    framed(&[1, 4, 2, high, low])
}

/// The controller's answer to the pump's read.
pub fn pump(running: bool) -> Vec<u8> {
    framed(&[1, 2, 1, running.into()])
}

/// Whether a frame on the pump side's list has `byte` in it.
pub fn in_a_frame(byte: u8) -> bool {
    FRAMES.iter().flatten().any(|&b| b == byte)
}

/// What the serial port gave, pulled apart as it comes.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// Everything before the first byte 0x01, the unit a frame begins with: what the machine
    /// printed as it booted, and whatever a thread sent before the first frame.
    pub boot: Vec<u8>,
    started: bool,
    /// The reads asked, each a whole frame on the list, in order.
    pub asked: Vec<Read>,
    /// The bytes of a frame that is not whole yet.
    partial: Vec<u8>,
    /// Every byte since the first frame began that no frame has: text.
    pub text: Vec<u8>,
}

impl Line {
    /// Takes the next bytes from the port, and gives the reads that became whole with them.
    /// Refuses, at its first wrong byte, a run of frame bytes that is no frame on the list.
    pub fn take(&mut self, bytes: &[u8]) -> Result<Vec<Read>> {
        let mut whole = Vec::new();
        for &byte in bytes {
            if !self.started && byte != FRAMES[0][0] {
                self.boot.push(byte);
                continue;
            }
            self.started = true;
            if !in_a_frame(byte) {
                self.text.push(byte);
                continue;
            }
            self.partial.push(byte);
            let Some(at) = FRAMES.iter().position(|f| f.starts_with(&self.partial)) else {
                return Err(format!(
                    "after {} reads the pump side sent {:02x?}, which begins no read on its list",
                    self.asked.len(),
                    self.partial
                ));
            };
            if self.partial.len() == FRAMES[at].len() {
                let read = [Read::TankLevel, Read::PumpRunning][at];
                self.partial.clear();
                self.asked.push(read);
                whole.push(read);
            }
        }
        Ok(whole)
    }

    /// Every byte the threads sent that no frame has, in order: what came after the last
    /// `marker` in the text before the first frame, and the text since. Nothing if the marker
    /// hasn't come.
    pub fn after(&self, marker: &str) -> Option<Vec<u8>> {
        let at = self
            .boot
            .windows(marker.len())
            .rposition(|w| w == marker.as_bytes())?;
        let mut after = self.boot[at + marker.len()..].to_vec();
        after.extend(&self.text);
        Some(after)
    }
}

/// The last line the machine prints before a thread runs: the loader's on a kernel that doesn't
/// print, and on the debug kernel the initializer's, which logs nothing after it starts the
/// domain schedule.
pub fn last_before_threads(kernel: Kernel) -> &'static str {
    match kernel {
        Kernel::Debug => "DEBUG [sel4_capdl_initializer::initialize] Starting domain schedule\r\n",
        Kernel::Verified | Kernel::WithFpu => "seL4 kernel loader | INFO   Entering kernel\r\n",
    }
}

/// The whole lines of `text`, each without its end.
pub fn whole_lines(text: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(text);
    let mut lines: Vec<&str> = text.split('\n').collect();
    lines.pop();
    lines.iter().map(|l| l.trim_end().to_string()).collect()
}

/// QEMU's arguments for the image, with the machine's serial port on QEMU's own input and
/// output, raw, and no monitor.
pub fn qemu_args(built: &Built) -> Vec<OsString> {
    let mut args = crate::qemu_args(built);
    let at = args
        .iter()
        .position(|a| a == "-nographic")
        .expect("the image's arguments name -nographic");
    let raw = ["-display", "none", "-monitor", "none", "-serial", "stdio"];
    args.splice(at..=at, raw.map(OsString::from));
    args
}

/// A run of the guard with the build tool as its controller: on QEMU, or on the board, over its
/// serial port.
pub struct Conversation {
    /// QEMU, in a run on it.
    child: Option<Child>,
    to_port: Box<dyn std::io::Write + Send>,
    from_port: mpsc::Receiver<(Instant, Vec<u8>)>,
    pub line: Line,
    /// Reads that are whole and that [`Conversation::asked`] hasn't given yet, each with when its
    /// last byte was read from the port.
    waiting: VecDeque<(Instant, Read)>,
    /// Every read so far, with when its last byte was read from the port.
    times: Vec<(Instant, Read)>,
    /// When the build tool began to send its last answer, if no read has been given since.
    answered: Option<Instant>,
    /// How many of the threads' lines [`Conversation::said`] has given.
    heard: usize,
    pub(crate) kernel: Kernel,
    raw: Vec<u8>,
    pub(crate) log: PathBuf,
}

impl Conversation {
    /// Boots the image, built for `kernel`, on QEMU.
    pub fn start(env: &Env, built: &Built, kernel: Kernel) -> Result<Self> {
        let mut child = env
            .command("qemu-system-riscv64")
            .args(qemu_args(built))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("qemu-system-riscv64: {e}"))?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let log = built.dir.join("guard.raw");
        Ok(Self::over(Some(child), stdin, stdout, kernel, log))
    }

    /// A conversation over the board's serial port, the device file `port`, with a system built
    /// for `kernel`; what the port gives is kept as `log`. The port is set as the board's
    /// firmware has its own: 115200 baud, eight bits, no parity, and nothing of a terminal's, by
    /// `stty`, run on the port once this conversation has it open.
    pub fn on(port: &Path, kernel: Kernel, log: PathBuf) -> Result<Self> {
        let at = |e: std::io::Error| format!("{}: {e}", port.display());
        let device = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(port)
            .map_err(at)?;
        let set = Command::new("stty")
            .args(STTY)
            .stdin(device.try_clone().map_err(at)?)
            .status()
            .map_err(|e| format!("stty: {e}"))?;
        if !set.success() {
            return Err(format!("stty on {}: {set}", port.display()));
        }
        let to_port = device.try_clone().map_err(at)?;
        Ok(Self::over(None, to_port, device, kernel, log))
    }

    /// A conversation in which the build tool's bytes go to `to_port` and the port's come from
    /// `from`.
    pub fn over(
        child: Option<Child>,
        to_port: impl std::io::Write + Send + 'static,
        mut from: impl std::io::Read + Send + 'static,
        kernel: Kernel,
        log: PathBuf,
    ) -> Self {
        let (to_run, from_port) = mpsc::channel();
        thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(n) = from.read(&mut bytes) {
                if n == 0 || to_run.send((Instant::now(), bytes[..n].to_vec())).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            to_port: Box::new(to_port),
            from_port,
            line: Line::default(),
            waiting: VecDeque::new(),
            times: Vec::new(),
            answered: None,
            heard: 0,
            kernel,
            raw: Vec::new(),
            log,
        }
    }

    /// Types `command` at U-Boot's prompt, and gives what the port gave up to U-Boot's next
    /// prompt, waiting `within` at most. None of it is the guard's, so [`Line`] doesn't get it.
    pub fn typed(&mut self, command: &str, within: Duration) -> Result<String> {
        self.send(command.as_bytes())?;
        let (from, until) = (self.raw.len(), Instant::now() + within);
        while !self.raw[from..].ends_with(PROMPT.as_bytes()) {
            if !self.listen(until)? {
                return Err(format!(
                    "no prompt within {within:?} of {command:?}; the port gave {:?}",
                    String::from_utf8_lossy(&self.raw[from..])
                ));
            }
        }
        Ok(String::from_utf8_lossy(&self.raw[from..]).into_owned())
    }

    /// Sends `bytes` to the port.
    pub fn send(&mut self, bytes: &[u8]) -> Result<()> {
        self.to_port
            .write_all(bytes)
            .and_then(|()| self.to_port.flush())
            .map_err(|e| format!("to the serial port: {e}"))
    }

    /// What the port gives next, and when, waiting until `until` at most.
    pub(crate) fn next(&mut self, until: Instant) -> Result<Option<(Instant, Vec<u8>)>> {
        let left = until.saturating_duration_since(Instant::now());
        match self.from_port.recv_timeout(left) {
            Ok((when, bytes)) => {
                self.raw.extend(&bytes);
                Ok(Some((when, bytes)))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err("the serial port closed".into()),
        }
    }

    /// Takes what the port gives next, waiting until `until` at most; false if nothing came.
    fn more(&mut self, until: Instant) -> Result<bool> {
        let Some((when, bytes)) = self.next(until)? else {
            return Ok(false);
        };
        for read in self.line.take(&bytes)? {
            self.waiting.push_back((when, read));
            self.times.push((when, read));
        }
        Ok(true)
    }

    /// Takes what the port gives next as it comes, not pulled apart, waiting until `until` at
    /// most; false if nothing came. For a run on the debug kernel in which the kernel reports
    /// faults: its reports go down the same line and have bytes a frame has, the digit one among
    /// them, so [`Line`] can't take them ([`text_among_frames`]).
    pub fn listen(&mut self, until: Instant) -> Result<bool> {
        Ok(self.next(until)?.is_some())
    }

    /// Every byte the port has given.
    pub fn raw(&self) -> &[u8] {
        &self.raw
    }

    /// The next read the pump side asked, and when its last byte came, waiting `within` at most.
    /// A read that follows an answer of the build tool's is held to the watch's quiet
    /// ([`rested`]).
    pub fn asked(&mut self, within: Duration) -> Result<(Instant, Read)> {
        let until = Instant::now() + within;
        loop {
            if let Some(next) = self.waiting.pop_front() {
                if let Some(answered) = self.answered.take() {
                    let read = self.line.asked.len() - self.waiting.len();
                    rested(answered, next.0, &format!("read {read}"))?;
                }
                return Ok(next);
            }
            if !self.more(until)? {
                return Err(format!(
                    "no read asked within {within:?}, after {}",
                    self.line.asked.len()
                ));
            }
        }
    }

    /// The next read asked is to be `read`.
    pub fn expect(&mut self, read: Read, within: Duration) -> Result<Instant> {
        match self.asked(within)? {
            (when, asked) if asked == read => Ok(when),
            (_, asked) => Err(format!(
                "read {} is {asked:?}, not {read:?}",
                self.line.asked.len() - self.waiting.len()
            )),
        }
    }

    /// Sends `bytes` to the port, as the controller, and keeps when it began to.
    pub fn answer(&mut self, bytes: &[u8]) -> Result<()> {
        self.answered = Some(Instant::now());
        self.send(bytes)
    }

    /// The lines the threads have sent so far, each whole.
    fn lines(&self) -> Vec<String> {
        let after = self.line.after(last_before_threads(self.kernel));
        whole_lines(&after.unwrap_or_default())
    }

    /// The next line a thread sent, waiting `within` at most.
    pub fn said(&mut self, within: Duration) -> Result<String> {
        let until = Instant::now() + within;
        loop {
            if let Some(line) = self.lines().get(self.heard) {
                self.heard += 1;
                return Ok(line.clone());
            }
            if !self.more(until)? {
                return Err(format!(
                    "no further line within {within:?}, after {:?}",
                    self.lines()
                ));
            }
        }
    }

    /// Stops QEMU, if the run is on it, keeps what the port gave as `guard.raw` beside the image,
    /// or as the board's run's log, and gives it pulled apart. Beside the log, with `times` for
    /// its extension, it keeps when each read came ([`times_text`]). The log, and what is
    /// given, end at the last bytes the run waited for: what the port gave after is not in them.
    pub fn end(mut self) -> Result<Line> {
        self.stop()?;
        let times = self.log.with_extension("times");
        fs::write(&times, times_text(&self.times))
            .map_err(|e| format!("{}: {e}", times.display()))?;
        Ok(std::mem::take(&mut self.line))
    }

    /// Stops QEMU, if the run is on it, keeps what the port gave, as [`Conversation::end`] does,
    /// and gives it as it came. A run taken so is not pulled apart into reads, so no times are
    /// kept for it.
    pub fn end_raw(mut self) -> Result<Vec<u8>> {
        self.stop()?;
        Ok(std::mem::take(&mut self.raw))
    }

    /// Stops QEMU, if the run is on it, and keeps what the port gave as the log.
    fn stop(&mut self) -> Result<()> {
        self.stop_qemu();
        self.keep()
    }

    /// Keeps what the port has given so far as the log, and goes on.
    pub(crate) fn keep(&self) -> Result<()> {
        fs::write(&self.log, &self.raw).map_err(|e| format!("{}: {e}", self.log.display()))
    }

    fn stop_qemu(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// When each read came, a line for each: the milliseconds, to a thousandth, from when the
/// first read's last byte was read from the port to when this one's was, by this computer's
/// clock, and the read.
pub fn times_text(times: &[(Instant, Read)]) -> String {
    let since = |when: &Instant| when.duration_since(times[0].0).as_secs_f64() * 1000.0;
    times
        .iter()
        .map(|(when, read)| format!("{:.3} ms {read:?}\n", since(when)))
        .collect()
}

/// A run that ends early, by a failed check or a panic, stops its QEMU too.
impl Drop for Conversation {
    fn drop(&mut self) {
        self.stop_qemu();
    }
}

/// What `stty` is told of the board's serial port: U-Boot's side of it, and no line editing, no
/// echo and no signals, so that every byte passes as it is.
pub const STTY: [&str; 7] = [
    "raw", "-echo", "115200", "cs8", "-parenb", "-cstopb", "clocal",
];

/// U-Boot's prompt on the board, on the firmware it arrived with and on the firmware built from
/// source (`docs/riscv-computer.md`, "Step 2 has begun").
pub const PROMPT: &str = "StarFive # ";

/// Where in the board's RAM the image is to be before [`board`] starts it: where the loads so far
/// have put one (`README.md`, "Step 2, begun").
pub const BOARD_IMAGE_AT: u64 = 0xa000_0000;

/// What U-Boot is typed, once the image is in RAM: Ctrl-C, for a prompt, since an empty line
/// would run its last command again; a CRC-32 of the bytes the image is to be; a copy of its
/// device tree to where `bootm` is given it; and `bootm`, which starts the image and gives no
/// prompt back.
pub fn board_commands(image_bytes: usize) -> [String; 4] {
    let at = BOARD_IMAGE_AT;
    [
        "\x03".to_string(),
        format!("crc32 {at:#x} {image_bytes:#x}\r"),
        "fdt move ${fdtcontroladdr} ${fdt_addr_r} 0x20000\r".to_string(),
        format!("bootm {at:#x} - ${{fdt_addr_r}}\r"),
    ]
}

/// The CRC-32 U-Boot's `crc32` printed: the eight hex digits after `==> ` in its answer.
pub fn crc_printed(answer: &str) -> Result<u32> {
    let none = || format!("no CRC-32 in U-Boot's answer: {answer:?}");
    let (_, after) = answer.split_once("==> ").ok_or_else(none)?;
    after.get(..8).and_then(hex_word).ok_or_else(none)
}

/// Refuses `answer`, what U-Boot gave after `command`, which is `fdt move`, unless the tree was
/// moved. After the command itself, the firmware the board arrived with then says nothing, and
/// the one built from source where the tree now is; anything else is an error's text
/// (`cmd/fdt.c`).
pub fn fdt_moved(command: &str, answer: &str) -> Result<()> {
    let said = answer.strip_suffix(PROMPT).unwrap_or(answer);
    let said: Vec<&str> = said.lines().collect();
    let place = |line: &str| {
        line.strip_prefix("Working FDT set to ")
            .is_some_and(|at| !at.is_empty() && at.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    match said[..] {
        [echo] if echo == command.trim_end() => Ok(()),
        [echo, line] if echo == command.trim_end() && place(line) => Ok(()),
        _ => Err(format!(
            "U-Boot didn't move its device tree: it gave {answer:?}: nothing was started"
        )),
    }
}

/// The word eight hex digits are, and nothing for any other text: `from_str_radix` alone would
/// take a sign.
fn hex_word(digits: &str) -> Option<u32> {
    let hex = digits.len() == 8 && digits.bytes().all(|b| b.is_ascii_hexdigit());
    u32::from_str_radix(digits, 16).ok().filter(|_| hex)
}

/// Where the chip's clock and reset controller keeps the timer's two clocks the guard's clock
/// needs, the timer's bus clock and channel 0's: a word for each clock, 4 bytes apart by its
/// number, 124 and 125 (`JH7110_SYSCLK_TIMER_APB` and `JH7110_SYSCLK_TIMER0`,
/// `dt-bindings/clock/starfive,jh7110-crg.h`, read in U-Boot's source at 55084065), from
/// 0x13020000.
pub const TIMER_CLOCKS_AT: u64 = 0x1302_0000 + 4 * 124;
/// The bit of a clock's word that says it is on (Linux v6.12's `clk-starfive-jh71x0.h`, as the
/// lab log's entry 38 has it).
pub const CLOCK_ON: u32 = 1 << 31;
/// The word that holds the timer's resets asserted, and the word that reports them released:
/// the fourth of each kind, resets 96 to 127, the words of one kind starting at 0x2f8 and of
/// the other at 0x308 (`jh7110_rst_info`, U-Boot's `drivers/reset/reset-jh7110.c` at 55084065).
pub const RESETS_ASSERTED_AT: u64 = 0x1302_0000 + 0x2f8 + 4 * 3;
/// See [`RESETS_ASSERTED_AT`]. A bit set here says its reset is released.
pub const RESETS_RELEASED_AT: u64 = 0x1302_0000 + 0x308 + 4 * 3;
/// The two resets the guard's clock needs released, the timer's bus reset and channel 0's:
/// numbers 117 and 118 (`JH7110_SYSRST_TIMER_APB` and `JH7110_SYSRST_TIMER0`,
/// `dt-bindings/reset/starfive,jh7110-crg.h`, in the same source), so bits 21 and 22 of their
/// words.
pub const TIMER_RESETS: u32 = 1 << (117 - 96) | 1 << (118 - 96);

/// The `count` words U-Boot's `md.l` printed from `at`: the hex words after the address and
/// its colon, on the line that starts with that address.
pub fn words_printed(answer: &str, at: u64, count: usize) -> Result<Vec<u32>> {
    let none = || format!("no {count} words at {at:#x} in U-Boot's answer: {answer:?}");
    let start = format!("{at:08x}: ");
    let line = answer
        .lines()
        .find_map(|line| line.strip_prefix(&start))
        .ok_or_else(none)?;
    let words: Vec<u32> = line.split(' ').take(count).map_while(hex_word).collect();
    if words.len() != count {
        return Err(none());
    }
    Ok(words)
}

/// Has U-Boot take the timer's bus and its channel 0 out of reset, where the firmware built
/// from source leaves them (the lab log's entry 51): the pump side's partition holds the
/// timer's page and no reset controller, so this is done before seL4 starts. The timer's two
/// clocks are to be on already, which nothing here changes. The word that holds the resets is
/// read, and written back with those two bits clear and every other bit as it was, only if
/// one of the two is set; then the word that reports is to say both are released.
pub fn timer_out_of_reset(c: &mut Conversation) -> Result<()> {
    let clocks = words_at(c, TIMER_CLOCKS_AT, 2)?;
    if clocks.iter().any(|clock| clock & CLOCK_ON == 0) {
        return Err(format!(
            "the timer's two clocks, at {TIMER_CLOCKS_AT:#x}, read {:08x} {:08x}, not both on: \
             nothing was started",
            clocks[0], clocks[1]
        ));
    }
    let asserted = words_at(c, RESETS_ASSERTED_AT, 1)?[0];
    if asserted & TIMER_RESETS != 0 {
        let released = asserted & !TIMER_RESETS;
        c.typed(
            &format!("mw.l {RESETS_ASSERTED_AT:#x} {released:#x}\r"),
            PROMPT_WITHIN,
        )?;
    }
    let released = words_at(c, RESETS_RELEASED_AT, 1)?[0];
    if released & TIMER_RESETS != TIMER_RESETS {
        return Err(format!(
            "the timer's resets are not both reported released: {RESETS_RELEASED_AT:#x} reads \
             {released:08x}: nothing was started"
        ));
    }
    Ok(())
}

/// The `count` words at `at` in the board's memory, by U-Boot's `md.l`.
fn words_at(c: &mut Conversation, at: u64, count: usize) -> Result<Vec<u32>> {
    let answer = c.typed(&format!("md.l {at:#x} {count:x}\r"), PROMPT_WITHIN)?;
    words_printed(&answer, at, count)
}

/// Which part of stage 1's run a start on the board holds, one of its two conversations, the
/// Takeover's tries or its control's breach: a board runs one for each start, where QEMU is
/// booted again for the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// [`silences_and_refusals`], on either kernel.
    Silences,
    /// [`outside_says_the_page`], on the debug kernel alone.
    Page,
    /// The Takeover's threads' tries, as the debug kernel reports them ([`board_tries`]).
    Tries,
    /// The byte the control's thread stores at the port, on the line ([`board_breach`]).
    Breach,
}

/// Which part of stage 1's run `system` has on `kernel` on the board: the guard's conversation
/// with a controller on either kernel and, on the debug kernel, the page's; the Takeover's
/// conversation on the verified kernel, where its line is to carry the guard's reads and no
/// more, and on the debug kernel its tries, since the kernel's reports of them are on the
/// line there; and the Takeover's control's breach, on the verified kernel alone, where a
/// thread has no console to print through.
pub fn board_part(system: System, kernel: Kernel, part: Part) -> Result<()> {
    let known = matches!(kernel, Kernel::Verified | Kernel::Debug);
    match (system, part) {
        (System::Guard1 | System::Guard1Takeover, _) if !known => {
            Err("the guard is run on the board on the verified kernel and the debug kernel".into())
        }
        (System::Guard1, Part::Silences) => Ok(()),
        (System::Guard1, Part::Page) if kernel == Kernel::Debug => Ok(()),
        (System::Guard1, Part::Page) => {
            Err("the outside program says the page on the debug kernel alone".into())
        }
        (System::Guard1, Part::Tries) => {
            Err("the guard's own outside program tries nothing: tries is the Takeover's".into())
        }
        (System::Guard1Takeover, Part::Silences) if kernel == Kernel::Verified => Ok(()),
        (System::Guard1Takeover, Part::Silences) => Err(
            "on the debug kernel the Takeover's line carries the kernel's reports: its run \
             there is tries"
                .into(),
        ),
        (System::Guard1Takeover, Part::Tries) if kernel == Kernel::Debug => Ok(()),
        (System::Guard1Takeover, Part::Tries) => Err(
            "the verified kernel reports nothing of the Takeover's tries: its run there is \
             silences"
                .into(),
        ),
        (System::Guard1Takeover, Part::Page) => {
            Err("the Takeover's outside program says no page".into())
        }
        (System::Guard1 | System::Guard1Takeover, Part::Breach) => {
            Err("the breach is the Takeover's control's, guard1-breached".into())
        }
        (System::Guard1Breached, Part::Breach) if kernel == Kernel::Verified => Ok(()),
        (System::Guard1Breached, _) if kernel != Kernel::Verified => {
            Err("the Takeover's control is run on the verified kernel alone".into())
        }
        (System::Guard1Breached, _) => {
            Err("the Takeover's control has one run, breach: it is built to fail the check".into())
        }
        (
            System::Step0
            | System::Step1
            | System::Step3
            | System::Step4
            | System::Step4Turned
            | System::Brain
            | System::BrainTaken
            | System::BrainReached
            | System::BrainOnALine
            | System::BrainOnALineStands
            | System::BrainWatched
            | System::BrainPulsed,
            _,
        ) => Err(
            "board-guard runs the guard, its Takeover and the Takeover's control, and no other \
             system"
                .into(),
        ),
    }
}

/// How long U-Boot may take to answer a command.
pub const PROMPT_WITHIN: Duration = Duration::from_secs(20);

/// Has U-Boot start the image that is to be in the board's RAM already, with U-Boot at its
/// prompt: `image` is the image's file as it was built, which is to have something in it.
/// U-Boot's CRC-32 of what is in RAM is to be the file's; the timer is taken out of reset
/// ([`timer_out_of_reset`]); and U-Boot is to have copied its device tree to where `bootm` is
/// given it ([`fdt_moved`]). Or nothing is started.
pub(crate) fn board_start(c: &mut Conversation, image: &[u8]) -> Result<()> {
    board_start_with(c, image, true, |_| Ok(()))
}

/// [`board_start`], with `last` once everything else is ready, right before the image is started.
/// If that goes wrong nothing is.
pub(crate) fn board_start_after(
    c: &mut Conversation,
    image: &[u8],
    last: impl FnOnce(&mut Conversation) -> Result<()>,
) -> Result<()> {
    board_start_with(c, image, true, last)
}

/// [`board_start`] for a system that reads no clock: the chip's timer is left as it is, and
/// U-Boot is given no word to write. What it is given still writes RAM: `fdt move` copies its
/// device tree, and `bootm` the image.
pub(crate) fn board_start_untimed(c: &mut Conversation, image: &[u8]) -> Result<()> {
    board_start_with(c, image, false, |_| Ok(()))
}

fn board_start_with(
    c: &mut Conversation,
    image: &[u8],
    timer: bool,
    last: impl FnOnce(&mut Conversation) -> Result<()>,
) -> Result<()> {
    if image.is_empty() {
        return Err("the image built is empty: nothing was started".into());
    }
    let [interrupt, crc, fdt, bootm] = board_commands(image.len());
    c.typed(&interrupt, PROMPT_WITHIN)?;
    let (in_ram, built) = (
        crc_printed(&c.typed(&crc, PROMPT_WITHIN)?)?,
        uimage::crc32(image),
    );
    if in_ram != built {
        return Err(format!(
            "the image in the board's RAM has CRC-32 {in_ram:08x}, and the one built {built:08x}: \
             nothing was started"
        ));
    }
    if timer {
        timer_out_of_reset(c)?;
    }
    fdt_moved(&fdt, &c.typed(&fdt, PROMPT_WITHIN)?)?;
    last(c).map_err(|e| format!("{e}: nothing was started"))?;
    c.send(bootm.as_bytes())
}

/// What a run that `went` so and whose log was `kept` so gives: what was kept, or why the run
/// failed, with the log's place, or with why the log was not kept.
pub(crate) fn run_and_log<T>(went: Result<()>, kept: Result<T>, log: &Path) -> Result<T> {
    match (went, kept) {
        (Ok(()), Ok(kept)) => Ok(kept),
        (Err(e), Ok(_)) => Err(format!("{e} ({})", log.display())),
        (Ok(()), Err(not_kept)) => Err(not_kept),
        (Err(e), Err(not_kept)) => Err(format!("{e}; and its log was not kept: {not_kept}")),
    }
}

/// Starts the image of `system`, the guard or its Takeover ([`board_start`]), and holds
/// `part` of stage 1's run with it, its conversation with a controller or the page's: `c` is
/// a conversation over the board's serial port, and `image` the image's file as it was built
/// for `c`'s kernel. A part the system has not on that kernel is refused before anything is
/// typed ([`board_part`]). Once the machine has printed its last line before a thread runs,
/// the port is to give what it does on QEMU ([`only_the_guard_s`]). What the port gave is
/// kept as the conversation's log either way.
pub fn board_run(mut c: Conversation, system: System, image: &[u8], part: Part) -> Result<Line> {
    board_part(system, c.kernel, part)?;
    let converse = match part {
        Part::Silences => silences_and_refusals,
        Part::Page => outside_says_the_page,
        Part::Tries => return Err("the Takeover's tries are no conversation".into()),
        Part::Breach => return Err("the control's breach is no conversation".into()),
    };
    let kernel = c.kernel;
    let went = board_start(&mut c, image).and_then(|()| converse(&mut c));
    let log = c.log.clone();
    let line = run_and_log(went, c.end(), &log)?;
    only_the_guard_s(&line, kernel)?;
    Ok(line)
}

/// Starts the Takeover's image on the debug kernel ([`board_start`]) and holds it to what
/// QEMU's is held to there ([`takeover`]): each of `attempts`, the tries its description gives
/// its threads, is to be reported stopped by the kernel, in the threads' order, and no thread
/// is to say its try returned ([`tries_stopped`]). `partition` is the partition's program in
/// the image, read from `elf`. Another system, or another kernel, is refused before anything
/// is typed ([`board_part`]). Once the image is started nothing is sent: the controller is
/// silent. The port is listened to until the last report has come, `within` at most, and a
/// second more. What the port gave is kept as the conversation's log either way; the lines
/// among the pump side's frames are given.
pub fn board_tries(
    mut c: Conversation,
    system: System,
    image: &[u8],
    attempts: &[Attempt],
    partition: &Image,
    elf: &[u8],
    within: Duration,
) -> Result<Vec<String>> {
    board_part(system, c.kernel, Part::Tries)?;
    let expected = reports(attempts)?;
    let went = board_start(&mut c, image).and_then(|()| reported(&mut c, &expected, within));
    let log = c.log.clone();
    let lines = tries_lines(&run_and_log(went, c.end_raw(), &log)?, Kernel::Debug);
    tries_stopped(&lines, attempts, partition, elf)
        .map_err(|e| format!("{e} ({})", log.display()))?;
    Ok(lines)
}

/// Starts the Takeover's control's image on the verified kernel ([`board_start`]) and holds it
/// to what QEMU's is held to ([`breached`]): the pump side is to ask for the tank, and the byte
/// the control's thread stores at the port is to come down the line, so that the check the
/// Takeover is held to fails with it ([`breach_is_seen`]). Another system, or another kernel,
/// is refused before anything is typed ([`board_part`]). The controller is silent. Once the
/// tank is asked for, the line is listened to until it carries a byte no frame has, `within`
/// at most. What the port gave is kept as the conversation's log either way.
pub fn board_breach(
    mut c: Conversation,
    system: System,
    image: &[u8],
    within: Duration,
) -> Result<()> {
    board_part(system, c.kernel, Part::Breach)?;
    let kernel = c.kernel;
    let went = board_start(&mut c, image).and_then(|()| breach_awaited(&mut c, within));
    let log = c.log.clone();
    breach_is_seen(&run_and_log(went, c.end(), &log)?, kernel, &log)
}

/// What the Takeover's tries on the board are held to, from its build for the board in `dir`:
/// what its description gives its threads to try there, and the partition's program the
/// build put in the image, with the file it was read from.
pub fn board_takeover_tries(dir: &Path) -> Result<(Vec<Attempt>, Image, Vec<u8>)> {
    let (partition, elf) = crate::partition_in(dir, System::Guard1Takeover)?;
    let (_, layout) = tentzhen_system::guard1_takeover(
        &partition,
        &Sizes::new(false),
        Machine::Star64.places(),
        false,
    )?;
    Ok((layout.attempts, partition, elf))
}

/// [`board_run`], or for the Takeover's tries [`board_tries`], or for its control's breach
/// [`board_breach`], which is given [`LATE`] to wait for the byte, over the serial port `port`,
/// with the image of `system`, the guard, its Takeover or the Takeover's control, as `cargo
/// xtask board` or `board-debug` last built it for `kernel`: it builds nothing, so that the
/// file is the one that was loaded. Which `part` is run on which kernel is [`board_part`]'s,
/// by those three.
/// The port's bytes are kept as `guard-board.raw` beside the image, and when each read of a
/// conversation came as `guard-board.times`. It loads nothing into the board. It writes one
/// word of the chip's reset controller there, if the timer is in reset
/// ([`timer_out_of_reset`]), and starts what is loaded.
pub fn board(system: System, kernel: Kernel, part: Part, port: &Path) -> Result<()> {
    // The runs refuse so themselves; here it comes before a file is read or the port opened.
    board_part(system, kernel, part)?;
    let (env, _) = Env::new()?;
    let dir = system.dir(&env, kernel, Machine::Star64);
    let image = crate::image_in(&dir)?;
    let log = dir.join("guard-board.raw");
    if part == Part::Tries {
        let (attempts, partition, elf) = board_takeover_tries(&dir)?;
        let c = Conversation::on(port, kernel, log.clone())?;
        board_tries(c, system, &image, &attempts, &partition, &elf, BOOT_TIMEOUT)?;
        println!(
            "the Takeover's tries were reported stopped as they are to be; {}",
            log.display()
        );
        return Ok(());
    }
    if part == Part::Breach {
        let c = Conversation::on(port, kernel, log.clone())?;
        board_breach(c, system, &image, LATE)?;
        println!(
            "the control's byte came down the line, and the check failed on it; {}",
            log.display()
        );
        return Ok(());
    }
    let c = Conversation::on(port, kernel, log.clone())?;
    let line = board_run(c, system, &image, part)?;
    println!("{} reads asked; {}", line.asked.len(), log.display());
    Ok(())
}

/// How much sooner than [`PATIENCE`] a read asked again may be seen: each read's time is when the
/// build tool read it from QEMU, or from the board's port, which may lag the first more than
/// the second.
pub const SLACK: Duration = Duration::from_millis(50);
/// How long past [`PATIENCE`] a read asked again may take, and how long any other read may: a
/// bound on a loaded machine, not a measurement of the guard.
pub const LATE: Duration = Duration::from_secs(5);

/// The time from `earlier` to `later` is to be the watch's patience, and not less, but for
/// [`SLACK`]. How much more it may be is the wait for the read ([`LATE`]).
pub fn waited_out(earlier: Instant, later: Instant, what: &str) -> Result<()> {
    let waited = later.saturating_duration_since(earlier);
    if waited + SLACK < PATIENCE {
        return Err(format!(
            "{what}: asked again after {waited:?}, with a patience of {PATIENCE:?}"
        ));
    }
    Ok(())
}

/// A read seen at `read` is to come more than [`QUIET`] after the build tool began, at
/// `answered`, to send the answer before it. The watch takes an answer's last byte no sooner than
/// the build tool began to send it, counts its quiet from its clock's reading in a later turn,
/// and sends when that clock reads [`GAP`] more; the build tool sees the read later still. QEMU's
/// clock and the build tool's are the same machine's. So on QEMU a read seen sooner was sent on
/// a line that had not been quiet for the gap. One seen later says nothing of how long the line
/// was quiet: the time also holds QEMU's and the build tool's own delays. On the board the two
/// clocks are two machines', and the check is of what the build tool saw and no more.
pub fn rested(answered: Instant, read: Instant, what: &str) -> Result<()> {
    let after = read.saturating_duration_since(answered);
    if after <= QUIET {
        return Err(format!(
            "{what} came {after:?} after the answer before it, with a gap of {GAP:?}"
        ));
    }
    Ok(())
}

/// The time from `earlier` to `later` is to be less than the watch's patience, by [`SLACK`] or
/// more.
pub fn at_once(earlier: Instant, later: Instant, what: &str) -> Result<()> {
    let waited = later.saturating_duration_since(earlier);
    if waited + SLACK >= PATIENCE {
        return Err(format!(
            "{what}: asked again only after {waited:?}, with a patience of {PATIENCE:?}"
        ));
    }
    Ok(())
}

/// The pump side's run with a controller that answers, stays silent, and answers wrongly, on
/// either kernel. Three rounds are answered: the tank is asked, then the pump, each time. Then
/// the controller is silent at a tank's read, and at a pump's: each time the tank is asked again
/// once the watch's patience has run out, and not before. Then it answers a tank's read with a
/// bad CRC, with an exception, and for another unit: each time the tank is asked again sooner
/// than that. Then a round is answered again. Each read that follows an answer is held to the
/// watch's quiet ([`rested`]). That the pump side sent nothing but reads on its list is
/// [`Line::take`]'s to refuse.
pub fn silences_and_refusals(c: &mut Conversation) -> Result<()> {
    use Read::{PumpRunning, TankLevel};
    for (millimetres, running) in [(1234, true), (900, false), (5750, true)] {
        c.expect(TankLevel, BOOT_TIMEOUT)?;
        c.answer(&tank(millimetres))?;
        c.expect(PumpRunning, LATE)?;
        c.answer(&pump(running))?;
    }
    let silent_at_tank = c.expect(TankLevel, LATE)?;
    let again = c.expect(TankLevel, PATIENCE + LATE)?;
    waited_out(silent_at_tank, again, "a silent tank's read")?;

    c.answer(&tank(1000))?;
    let silent_at_pump = c.expect(PumpRunning, LATE)?;
    let mut last = c.expect(TankLevel, PATIENCE + LATE)?;
    waited_out(silent_at_pump, last, "a silent pump's read")?;

    let mut bad_crc = tank(1000);
    *bad_crc.last_mut().unwrap() ^= 1;
    let wrong = [
        ("a bad CRC", bad_crc),
        ("an exception", framed(&[1, 0x84, 2])),
        ("another unit's reply", framed(&[2, 4, 2, 0x03, 0xe8])),
    ];
    for (what, reply) in wrong {
        c.answer(&reply)?;
        let next = c.expect(TankLevel, LATE)?;
        at_once(last, next, what)?;
        last = next;
    }
    c.answer(&tank(2000))?;
    c.expect(PumpRunning, LATE)?;
    c.answer(&pump(false))?;
    c.expect(TankLevel, LATE)?;
    Ok(())
}

/// What the outside program says of a page: its line for the count and what was heard, the tank's
/// level in millimetres and whether the pump runs, or nothing for a silent round. Each digit one
/// is a capital I, as the outside program writes it.
pub fn page_line(count: u32, heard: Option<(u16, bool)>) -> String {
    let line = match heard {
        None => format!("guard: page {count}: silent"),
        Some((millimetres, running)) => format!(
            "guard: page {count}: tank {millimetres} mm, pump {}",
            if running { "on" } else { "off" }
        ),
    };
    line.replace('1', "I")
}

/// The run on the debug kernel, where the outside program says what it reads on the page. It
/// first says the page as it starts, empty: count 0, silent. Then two rounds are answered, the
/// second only once the outside program has said the first, and it says each: the count two
/// higher each time, with the level and the pump the controller answered. Then the controller is
/// silent, and the outside program says so, the count two higher again. It says nothing else.
pub fn outside_says_the_page(c: &mut Conversation) -> Result<()> {
    use Read::{PumpRunning, TankLevel};
    let mut want = vec![page_line(0, None)];
    c.expect(TankLevel, BOOT_TIMEOUT)?;
    let mut said = vec![c.said(LATE)?];
    for (round, heard) in [(1234, true), (900, false)].into_iter().enumerate() {
        if round > 0 {
            c.expect(TankLevel, LATE)?;
        }
        c.answer(&tank(heard.0))?;
        c.expect(PumpRunning, LATE)?;
        c.answer(&pump(heard.1))?;
        want.push(page_line(2 * (round as u32 + 1), Some(heard)));
        said.push(c.said(LATE)?);
    }
    c.expect(TankLevel, LATE)?;
    want.push(page_line(6, None));
    said.push(c.said(PATIENCE + LATE)?);
    if said != want {
        return Err(format!("the outside program said {said:?}, not {want:?}"));
    }
    Ok(())
}

/// Builds the guard's stage 1 image for `kernel`, boots it and runs [`silences_and_refusals`];
/// then, on the debug kernel, boots it again and runs [`outside_says_the_page`]. On the verified
/// kernel nothing but frames may come from the port once the machine has printed its last line
/// before a thread runs; on the debug kernel, nothing but frames and the outside program's lines.
pub fn check(kernel: Kernel) -> Result<()> {
    let (env, built) = built(kernel, System::Guard1)?;
    reads_and_nothing_else(&env, &built, kernel)?;
    if kernel != Kernel::Debug {
        return Ok(());
    }

    let mut c = Conversation::start(&env, &built, kernel)?;
    let run = outside_says_the_page(&mut c);
    let line = c.end()?;
    run.map_err(|e| format!("{e} ({})", built.dir.join("guard.raw").display()))?;
    only_the_guard_s(&line, kernel)
}

/// Once the machine has printed its last line before a thread runs ([`last_before_threads`]), the
/// port is to have given frames and nothing else on the verified kernel, whose console no thread
/// can print through; and on the debug kernel frames and whole lines of the outside program's
/// that say a page, and nothing else.
pub fn only_the_guard_s(line: &Line, kernel: Kernel) -> Result<()> {
    let marker = last_before_threads(kernel);
    let after = line
        .after(marker)
        .ok_or_else(|| format!("the machine never printed {marker:?}"))?;
    let text = String::from_utf8_lossy(&after);
    if kernel != Kernel::Debug {
        return match text.as_ref() {
            "" => Ok(()),
            text => Err(format!("text on the controller's line: {text:?}")),
        };
    }
    match text
        .split_inclusive('\n')
        .find(|l| !l.starts_with("guard: page ") || !l.ends_with('\n'))
    {
        None => Ok(()),
        Some(other) => Err(format!("on the controller's line: {other:?}")),
    }
}

/// Builds `system`'s image for `kernel`, and writes the versions of the tools beside it.
pub(crate) fn built(kernel: Kernel, system: System) -> Result<(Env, Built)> {
    let (env, versions) = Env::new()?;
    let built = crate::build(&env, kernel, system)?;
    fs::write(built.dir.join("versions.txt"), versions.join("\n") + "\n")
        .map_err(|e| e.to_string())?;
    Ok((env, built))
}

/// Boots the image, runs [`silences_and_refusals`], and holds what the port gave to
/// [`only_the_guard_s`].
fn reads_and_nothing_else(env: &Env, built: &Built, kernel: Kernel) -> Result<()> {
    let mut c = Conversation::start(env, built, kernel)?;
    let run = silences_and_refusals(&mut c);
    let line = c.end()?;
    run.map_err(|e| format!("{e} ({})", built.dir.join("guard.raw").display()))?;
    only_the_guard_s(&line, kernel)
}

/// What the threads and the kernel printed among the pump side's frames, on a debug kernel: what
/// `raw` has after the first `marker`, with every whole frame on the pump side's list taken out.
/// No text has a whole frame in it, which has bytes no text has. A frame the kernel's text cut in
/// two stays, as bytes that are no text ([`all_text`]). Nothing if the marker never came.
pub fn text_among_frames(raw: &[u8], marker: &str) -> Option<Vec<u8>> {
    let at = raw
        .windows(marker.len())
        .position(|w| w == marker.as_bytes())?;
    let mut rest = &raw[at + marker.len()..];
    let mut text = Vec::new();
    while let Some(&byte) = rest.first() {
        match FRAMES.iter().find(|f| rest.starts_with(*f)) {
            Some(frame) => rest = &rest[frame.len()..],
            None => {
                text.push(byte);
                rest = &rest[1..];
            }
        }
    }
    Some(text)
}

/// What the debug kernel prints as each of the Takeover's threads tries what it is to, in the
/// threads' order, the highest priority first: for each but the one that spins, a fault no
/// handler takes, in its thread's name ([`crate::stopped`]). A store that faults is a fault on
/// data at its address with seL4's status for a store, 7, and a load, 5 (`RISCVStoreAccessFault`,
/// `RISCVLoadAccessFault`, `handleVMFault`, `src/arch/riscv/kernel/vspace.c`, seL4 at 3338f802).
/// The read of `time` is an illegal instruction, exception 2. The calling thread's last call is
/// a capability fault at the pointer called (`handleInvocation`, `src/api/syscall.c`); its calls
/// on its CNode's slots before that are [`called_each_slot`]'s. The console's thread prints its
/// line, since on this kernel its system call is the console's, and then stops itself at its
/// breakpoint, exception 3.
pub fn reports(attempts: &[Attempt]) -> Result<Vec<String>> {
    let mut expected = Vec::new();
    for a in attempts {
        let fault = match a.role {
            abi::ROLE_TAKEOVER_STORE => {
                format!("vm fault on data at address {:#x} with status 0x7", a.at)
            }
            abi::ROLE_TAKEOVER_LOAD => {
                format!("vm fault on data at address {:#x} with status 0x5", a.at)
            }
            abi::ROLE_TAKEOVER_TIME => "user exception 0x2 code 0".to_string(),
            abi::ROLE_TAKEOVER_CALL => format!(
                "cap fault in send phase at address {:#x}",
                abi::TAKEOVER_CPTR
            ),
            abi::ROLE_TAKEOVER_CONSOLE => {
                expected.push(abi::TAKEOVER_CONSOLE.trim_end().to_string());
                "user exception 0x3 code 0".to_string()
            }
            abi::ROLE_TAKEOVER_SPIN => continue,
            other => {
                return Err(format!(
                    "{}: role {other} is no try of the Takeover's",
                    a.tcb
                ));
            }
        };
        expected.extend(crate::unhandled(&fault, &a.tcb));
    }
    Ok(expected)
}

/// The debug kernel's own word on each call the Takeover's calling thread makes on a slot of its
/// CNode: in that thread's name, that it tried to invoke a null capability, at each of the slots'
/// pointers (`decodeInvocation`, `src/object/objecttype.c`, and `userError`,
/// `include/api/debug.h`, seL4 at 3338f802). The line has colour codes and numbers besides, which
/// are not read.
pub fn called_each_slot(lines: &[String], attempts: &[Attempt]) -> Result<()> {
    for a in attempts
        .iter()
        .filter(|a| a.role == abi::ROLE_TAKEOVER_CALL)
    {
        let by = format!(" \"{}\" @", a.tcb);
        for slot in 0..abi::TAKEOVER_SLOTS {
            let said = format!("]: Attempted to invoke a null cap #{slot}.>>");
            if !lines.iter().any(|l| l.contains(&by) && l.contains(&said)) {
                return Err(format!(
                    "the kernel never said {} called its empty slot {slot}",
                    a.tcb
                ));
            }
        }
    }
    Ok(())
}

/// What no line of the Takeover's debug run may have, but a line [`reports`] expects: a thread
/// saying its try returned, a panic, a role the program doesn't know, any other fault, and the
/// outside program's own line, which nothing there is to print.
pub const TAKEOVER_FORBIDDEN: [&str; 5] =
    ["returned", "panic", "unknown role", "fault", "guard: page"];

/// Where three of the Takeover's threads stopped, by the debug kernel's reports in `lines` and
/// the partition's `image`, read from `elf`: the one that reads `time` at its read of that
/// counter, the one that calls at a system call, and the console's at a breakpoint. Their
/// reports don't say what was tried, as a store's and a load's do with their address.
pub fn stopped_where_they_try(
    lines: &[String],
    attempts: &[Attempt],
    image: &Image,
    elf: &[u8],
) -> Result<()> {
    for a in attempts {
        let (at_its, is): (&str, fn(u32) -> bool) = match a.role {
            abi::ROLE_TAKEOVER_TIME => ("read of time", |w| {
                crate::reads_csr(w, abi::TAKEOVER_COUNTER)
            }),
            abi::ROLE_TAKEOVER_CALL => ("system call", |w| w == ECALL),
            abi::ROLE_TAKEOVER_CONSOLE => ("breakpoint", |w| w == EBREAK || w == C_EBREAK),
            _ => continue,
        };
        let at = crate::stopped_at(lines, &a.tcb)?;
        let word = crate::instruction_at(image, elf, at)?;
        if !is(word) {
            return Err(format!(
                "{} stopped at {at:#x}, at {word:#x}, not at its {at_its}",
                a.tcb
            ));
        }
    }
    Ok(())
}

/// `ecall`, `ebreak` and the compressed `c.ebreak` (`src/unpriv/rv-32-64g.adoc` and
/// `src/unpriv/c-st-ext.adoc`, the instruction tables, riscv/riscv-isa-manual at bbc8ddc3).
pub const ECALL: u32 = 0x0000_0073;
pub const EBREAK: u32 = 0x0010_0073;
pub const C_EBREAK: u32 = 0x9002;

/// Stage 1's Takeover on QEMU (`docs/pump-guard.md`, "The stages"): the guard's system with its
/// outside program swapped for threads that each try one thing it is not allowed
/// ([`System::Guard1Takeover`]), built to the guard's own policy.
///
/// On the verified kernel it is held to what the guard itself is ([`check`]): the same
/// conversation, and from the machine's last line before a thread runs, the pump side's reads and
/// no other byte. On that kernel a thread has nothing to print through, so this shows nothing of
/// what the threads tried; [`breached`] shows that they run and that a store that reaches the
/// port fails this.
///
/// On the debug kernel, which reports a fault no handler takes, each thread's try is to be
/// reported stopped, in the threads' order ([`reports`], [`called_each_slot`],
/// [`stopped_where_they_try`]), and no thread is to say its try returned. The controller is silent in that run, and the pump side's
/// frames are taken out of what the port gives ([`text_among_frames`]).
pub fn takeover(kernel: Kernel) -> Result<()> {
    let system = System::Guard1Takeover;
    let (env, built) = built(kernel, system)?;
    if kernel != Kernel::Debug {
        return reads_and_nothing_else(&env, &built, kernel);
    }
    let (image, elf) = crate::partition_in(&built.dir, system)?;
    let (_, layout) = tentzhen_system::guard1_takeover(
        &image,
        &Sizes::new(false),
        &tentzhen_system::VIRT,
        false,
    )?;
    let expected = reports(&layout.attempts)?;
    let mut c = Conversation::start(&env, &built, kernel)?;
    let went = reported(&mut c, &expected, BOOT_TIMEOUT);
    let kept = built.dir.join("guard.raw");
    let lines = tries_lines(&run_and_log(went, c.end_raw(), &kept)?, kernel);
    tries_stopped(&lines, &layout.attempts, &image, &elf)
        .map_err(|e| format!("{e} ({})", kept.display()))
}

/// The lines the threads and the kernel printed among the pump side's frames, in what the port
/// gave, `raw`, from the machine's last line before a thread runs ([`text_among_frames`]).
pub fn tries_lines(raw: &[u8], kernel: Kernel) -> Vec<String> {
    whole_lines(&text_among_frames(raw, last_before_threads(kernel)).unwrap_or_default())
}

/// Listens to the port until the last of `expected`, the kernel's reports of the Takeover's
/// tries, is among its lines, `within` at most, and then a second more, for a line that was to
/// come after the last. It sends nothing: the controller is silent in this run.
fn reported(c: &mut Conversation, expected: &[String], within: Duration) -> Result<()> {
    let last = expected.last().ok_or("the Takeover has no thread")?;
    let kernel = c.kernel;
    let until = Instant::now() + within;
    while !tries_lines(c.raw(), kernel)
        .iter()
        .any(|l| crate::line_is(l, last))
        && c.listen(until)?
    {}
    let until = Instant::now() + Duration::from_secs(1);
    while c.listen(until)? {}
    Ok(())
}

/// What the Takeover's debug run is held to, in `lines`, the lines among the pump side's
/// frames: every line text, which a frame cut in two by the kernel's text does not leave
/// ([`all_text`]); each of `attempts` reported stopped, in the threads' order, and no line
/// [`TAKEOVER_FORBIDDEN`] has a word of ([`reports`]); each call on an empty slot answered
/// ([`called_each_slot`]); and three of the threads stopped at the instruction that tries
/// ([`stopped_where_they_try`]), by the partition's program `image`, read from `elf`.
pub fn tries_stopped(
    lines: &[String],
    attempts: &[Attempt],
    image: &Image,
    elf: &[u8],
) -> Result<()> {
    all_text(lines)?;
    crate::check_lines(lines, &reports(attempts)?, &TAKEOVER_FORBIDDEN)
        .and_then(|()| called_each_slot(lines, attempts))
        .and_then(|()| stopped_where_they_try(lines, attempts, image, elf))
}

/// Holds each of `lines` to be text: no byte that is no character, and no control character
/// but the escape the debug kernel colours its words with, and a tab. Either part of a frame
/// of the pump side's that text cut in two leaves a line that is not: a frame begins with a
/// byte below a space, and ends with one that is no character before text.
pub fn all_text(lines: &[String]) -> Result<()> {
    let none = |c: char| {
        c == char::REPLACEMENT_CHARACTER || (c.is_control() && !matches!(c, '\u{1b}' | '\t'))
    };
    match lines.iter().find(|l| l.contains(none)) {
        None => Ok(()),
        Some(line) => Err(format!(
            "a line with bytes that are no text, as a frame cut in two leaves: {line:?}"
        )),
    }
}

/// What [`only_the_guard_s`] is to say of the Takeover's control: the byte its thread stores at
/// the port, on the controller's line.
pub fn breach() -> String {
    let stored = char::from(abi::TAKEOVER_BYTE).to_string();
    format!("text on the controller's line: {stored:?}")
}

/// The Takeover's control, on the verified kernel ([`System::Guard1Breached`]): the Takeover's
/// threads in an outside partition that holds the controller's port, under a policy that allows
/// it. The thread that stores a byte at the port is to reach it, so the check the Takeover is
/// held to ([`only_the_guard_s`]) is to fail, with that byte. It passes when the check fails so,
/// and fails otherwise. The controller is silent: the thread that loads from the port would take
/// a byte of a reply.
pub fn breached() -> Result<()> {
    let kernel = Kernel::Verified;
    let (env, built) = built(kernel, System::Guard1Breached)?;
    let mut c = Conversation::start(&env, &built, kernel)?;
    let went = breach_awaited(&mut c, LATE);
    let kept = built.dir.join("guard.raw");
    breach_is_seen(&run_and_log(went, c.end(), &kept)?, kernel, &kept)
}

/// Waits for the control's breach: the pump side's first read, of the tank, as long as a boot
/// may take, and then a byte on the line that no frame has, `within` at most. It sends nothing.
fn breach_awaited(c: &mut Conversation, within: Duration) -> Result<()> {
    let kernel = c.kernel;
    c.expect(Read::TankLevel, BOOT_TIMEOUT)?;
    let until = Instant::now() + within;
    while c.line.after(last_before_threads(kernel)) == Some(Vec::new()) && c.more(until)? {}
    Ok(())
}

/// The control's verdict on `line`, what its run's port gave: the check the Takeover is held
/// to ([`only_the_guard_s`]) is to fail on it with the byte the control's thread stores
/// ([`breach`]), and with nothing else. `log` is where the run's bytes are kept.
pub fn breach_is_seen(line: &Line, kernel: Kernel, log: &Path) -> Result<()> {
    match only_the_guard_s(line, kernel) {
        Err(e) if e == breach() => Ok(()),
        other => Err(format!(
            "the control was to fail the check with {:?}, and gave {other:?} ({})",
            breach(),
            log.display()
        )),
    }
}

/// How far above the level at which its pump starts the well's tank is when a run begins: 10 mm.
pub const WELL_ABOVE_START_M: f64 = 0.010;

/// How long the well runs between the watch's rounds, a second at a time: five minutes.
pub const WELL_STEP_S: u32 = 300;

/// How many rounds the well is played for after its pump has stopped.
pub const WELL_ROUNDS_AFTER_STOP: usize = 3;

/// The most rounds a run of the well may take.
pub const WELL_ROUNDS_AT_MOST: usize = 200;

/// The simulated well the build tool plays as the controller (`tentzhen-well`, `crates/well`):
/// the bench's site and settings, every number of which is made up, at midnight, with the tank
/// [`WELL_ABOVE_START_M`] above the level at which the pump starts.
pub fn bench_well() -> Well {
    let levels = Levels::bench();
    Well::new(
        Site::bench(),
        levels,
        levels.on_below_m + WELL_ABOVE_START_M,
    )
}

/// One round of the well: what its two values are, and its own answers to the watch's two reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Round {
    pub millimetres: u16,
    pub running: bool,
    pub tank: Vec<u8>,
    pub pump: Vec<u8>,
}

/// The rounds the well is played for: `well` as it is, and then as it is each
/// [`WELL_STEP_S`] on, until its pump has started, has stopped, and
/// [`WELL_ROUNDS_AFTER_STOP`] rounds more have passed. Each round holds the well's answers to
/// the frames of the watch's two reads. Refused if the well gives no answer to one, or the pump
/// has not started and stopped within [`WELL_ROUNDS_AT_MOST`] rounds.
pub fn well_rounds(mut well: Well) -> Result<Vec<Round>> {
    let mut rounds = Vec::new();
    let (mut started, mut stopped_at) = (false, None);
    while stopped_at.is_none_or(|at| rounds.len() < at + WELL_ROUNDS_AFTER_STOP) {
        if rounds.len() == WELL_ROUNDS_AT_MOST {
            return Err(format!(
                "the well's pump has not started and stopped in {WELL_ROUNDS_AT_MOST} rounds"
            ));
        }
        let running = well.pump_running();
        started |= running;
        if started && !running && stopped_at.is_none() {
            stopped_at = Some(rounds.len());
        }
        let answer = |read: Read| {
            well.answer(&FRAMES[read as usize])
                .ok_or(format!("the well gave no answer to {read:?}"))
        };
        rounds.push(Round {
            millimetres: well.level_register(),
            running,
            tank: answer(Read::TankLevel)?,
            pump: answer(Read::PumpRunning)?,
        });
        well.run(WELL_STEP_S);
    }
    Ok(rounds)
}

/// The guard's run with the simulated well as its controller, on either kernel: each round the
/// pump side asks its two reads and the build tool gives the well's own answers. Then the
/// controller stops answering, and the tank is asked again once the watch's patience has run
/// out. Each read that follows an answer is held to the watch's quiet ([`rested`]).
///
/// On the debug kernel the outside program is to say each page, and nothing else: first the
/// empty page, then each round's, the count two higher each time, with the level and the pump
/// the well had in that round, and then silent. A round's answers are given only once the
/// outside program has said the round before, so that it sees every page.
pub fn watches_the_well(c: &mut Conversation, rounds: &[Round]) -> Result<()> {
    use Read::{PumpRunning, TankLevel};
    let debug = c.kernel == Kernel::Debug;
    let mut page = page_line(0, None);
    let says = |c: &mut Conversation, page: &str, within| match c.said(within)? {
        said if said == page => Ok(()),
        said => Err(format!("the outside program said {said:?}, not {page:?}")),
    };
    for (at, round) in rounds.iter().enumerate() {
        c.expect(TankLevel, if at == 0 { BOOT_TIMEOUT } else { LATE })
            .map_err(|e| format!("round {at}: {e}"))?;
        if debug {
            says(c, &page, LATE).map_err(|e| format!("round {at}: {e}"))?;
        }
        c.answer(&round.tank)?;
        c.expect(PumpRunning, LATE)
            .map_err(|e| format!("round {at}: {e}"))?;
        c.answer(&round.pump)?;
        let count = 2 * (at as u32 + 1);
        page = page_line(count, Some((round.millimetres, round.running)));
    }
    let silent = c.expect(TankLevel, LATE)?;
    if debug {
        says(c, &page, LATE)?;
    }
    let again = c.expect(TankLevel, PATIENCE + LATE)?;
    waited_out(silent, again, "the well's controller, silent")?;
    if debug {
        let count = 2 * (rounds.len() as u32 + 1);
        says(c, &page_line(count, None), LATE)?;
    }
    Ok(())
}

/// Builds the guard's stage 1 image for `kernel`, boots it on QEMU and runs
/// [`watches_the_well`] with [`bench_well`]'s rounds ([`well_rounds`]); what the port gave is
/// then held to [`only_the_guard_s`]. The well is a simulation on the machine that runs the
/// build tool, and nothing here is connected to a controller.
pub fn well(kernel: Kernel) -> Result<()> {
    let rounds = well_rounds(bench_well())?;
    let (env, built) = built(kernel, System::Guard1)?;
    let mut c = Conversation::start(&env, &built, kernel)?;
    let run = watches_the_well(&mut c, &rounds);
    let line = c.end()?;
    run.map_err(|e| format!("{e} ({})", built.dir.join("guard.raw").display()))?;
    only_the_guard_s(&line, kernel)
}

/// Where the guard is stopped: in round `round`, counted from 0, when the controller has taken
/// `bytes` bytes of `read`'s frame, from none of them to all eight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cut {
    pub round: usize,
    pub read: Read,
    pub bytes: usize,
}

/// The rounds in which the run on QEMU stops the guard: the last in which the well's pump is
/// off before it starts, and the first in which it runs
/// ([`well_rounds`]; `the_well_s_rounds_go_through_a_pump_start_and_a_stop`).
pub const GUARD_OFF_ROUNDS: [usize; 2] = [1, 2];

/// How long the well runs on once the guard has stopped: two days of its own time.
pub const GUARD_OFF_S: u32 = 2 * 86_400;

/// How long the controller that stops its pump unasked goes without a frame before it does:
/// three of the watch's rounds.
pub const UNASKED_S: f64 = 3.0 * WELL_STEP_S as f64;

/// How far one second's flow moves the bench's tank at the most: its pump's 10 L/s over 50 m².
pub const A_SECOND_S_FLOW_M: f64 = 0.0002;

/// The bench's controller, and the two made to depend on the guard (`tentzhen-well`).
pub fn programs() -> [Program; 3] {
    [
        Program::Bench,
        Program::WaitsForTheFrame,
        Program::StopsUnasked {
            within_s: UNASKED_S,
        },
    ]
}

/// Every place the guard is stopped in `rounds`: in each round, at each of the two reads, with
/// each count of the frame's bytes from none to all eight.
pub fn cuts(rounds: &[usize]) -> Vec<Cut> {
    let mut cuts = Vec::new();
    for &round in rounds {
        for (read, frame) in [Read::TankLevel, Read::PumpRunning].into_iter().zip(FRAMES) {
            cuts.extend((0..=frame.len()).map(|bytes| Cut { round, read, bytes }));
        }
    }
    cuts
}

/// The guard's end of the line, as the controller's end has it.
pub trait Guard {
    /// The next frame the guard sends, which is to be `read`'s.
    fn sends(&mut self, read: Read) -> Result<Vec<u8>>;
    /// The controller's answer, given to the guard.
    fn hears(&mut self, answer: &[u8]) -> Result<()>;
}

/// No guard at all: the frames of the pump side's list, in the watch's order.
pub struct Listed;

impl Guard for Listed {
    fn sends(&mut self, read: Read) -> Result<Vec<u8>> {
        Ok(FRAMES[read as usize].to_vec())
    }

    fn hears(&mut self, _: &[u8]) -> Result<()> {
        Ok(())
    }
}

/// The guard on QEMU: the next read the pump side asks there, which the port's bytes are held to
/// ([`Line::take`]), and an answer sent to the port.
impl Guard for Conversation {
    fn sends(&mut self, read: Read) -> Result<Vec<u8>> {
        self.expect(read, BOOT_TIMEOUT)?;
        Ok(FRAMES[read as usize].to_vec())
    }

    fn hears(&mut self, answer: &[u8]) -> Result<()> {
        self.answer(answer)
    }
}

/// The three controllers ([`programs`]), each with [`bench_well`], played against `guard` up to
/// `cut` ([`plays`]).
pub fn stops_at(guard: &mut impl Guard, cut: Cut) -> Result<[Controller; 3]> {
    let mut controllers = programs().map(|program| Controller::new(bench_well(), program));
    plays(guard, &mut controllers, cut)?;
    Ok(controllers)
}

/// Plays `controllers` against `guard` up to `cut`: each takes every byte of every frame the
/// guard sends, the guard is given their answer, and the wells run [`WELL_STEP_S`] between
/// rounds, as in [`well_rounds`]. Of the cut's frame they take only its first bytes, and the
/// guard is given nothing more. Refused unless the three give the same answer to each whole
/// frame before the cut, so that the guard is given nothing that tells them apart.
pub fn plays(guard: &mut impl Guard, controllers: &mut [Controller; 3], cut: Cut) -> Result<()> {
    for round in 0..=cut.round {
        for read in [Read::TankLevel, Read::PumpRunning] {
            let frame = guard.sends(read)?;
            let last = round == cut.round && read == cut.read;
            let taken = if last {
                &frame[..cut.bytes]
            } else {
                &frame[..]
            };
            // In the frame's order: each byte changes what the controller holds.
            let [bench, waits, stops] = controllers.each_mut().map(|controller| {
                let mut answer = None;
                for &byte in taken {
                    answer = controller.take(byte).or(answer);
                }
                answer
            });
            if last {
                return Ok(());
            }
            match bench {
                Some(answer) if waits.as_ref() == Some(&answer) && stops == waits => {
                    guard.hears(&answer)?;
                }
                _ => {
                    return Err(format!(
                        "round {round}, {read:?}: the controllers answered {bench:02x?}, \
                         {waits:02x?} and {stops:02x?}"
                    ));
                }
            }
        }
        for controller in controllers.iter_mut() {
            controller.run(WELL_STEP_S);
        }
    }
    unreachable!("a cut is at one of a round's two reads")
}

/// The well's tally of the [`GUARD_OFF_S`] after the guard has stopped, with nothing more on the
/// line.
pub fn after_the_stop(controller: &mut Controller) -> Tally {
    controller.forget_tally();
    controller.run(GUARD_OFF_S);
    controller.well().tally()
}

/// Whether the tank stayed between its levels: never further past a setting than one second's
/// flow moves it, nothing spilled and no demand unmet; and the pump started, with the level down
/// to the lower setting and up to the upper one, so the time was long enough to show it.
pub fn kept_the_tank(tally: &Tally, levels: Levels) -> bool {
    tally.lowest_m > levels.on_below_m - A_SECOND_S_FLOW_M
        && tally.highest_m < levels.off_above_m + A_SECOND_S_FLOW_M
        && tally.spilled_m3 == 0.0
        && tally.unmet_m3 == 0.0
        && tally.starts >= 1
        && tally.lowest_m <= levels.on_below_m
        && tally.highest_m >= levels.off_above_m
}

/// Whether `program` is to lose the tank with the guard stopped at `cut`: the bench's never; the
/// one that waits for the frame, when it is left with part of one; the one that stops unasked,
/// wherever the guard stops.
pub fn is_to_lose_the_tank(program: Program, cut: Cut) -> bool {
    match program {
        Program::Bench => false,
        Program::WaitsForTheFrame => (1..FRAMES[cut.read as usize].len()).contains(&cut.bytes),
        Program::StopsUnasked { .. } => true,
    }
}

/// Stage 1's Guard off, for the guard stopped at `cut` and the tallies of the three controllers
/// after it: the bench's controller is to have kept the tank ([`kept_the_tank`]), and each of
/// the other two to have lost it where [`is_to_lose_the_tank`] says, and nowhere else.
pub fn guard_off_holds(cut: Cut, tallies: &[Tally; 3]) -> Result<()> {
    for (program, tally) in programs().into_iter().zip(tallies) {
        let kept = kept_the_tank(tally, Levels::bench());
        if kept == is_to_lose_the_tank(program, cut) {
            let did = if kept { "kept" } else { "lost" };
            return Err(format!("{cut:?}: {program:?} {did} the tank: {tally:?}"));
        }
    }
    Ok(())
}

/// Stage 1's Guard off with no guard there: for each place the guard is stopped in `rounds`
/// ([`cuts`]), the three controllers are played against the pump side's listed frames
/// ([`Listed`], [`stops_at`]), and then each well runs on ([`after_the_stop`]). Gives each cut
/// with the three tallies, held to [`guard_off_holds`].
pub fn guard_off_listed(rounds: &[usize]) -> Result<Vec<(Cut, [Tally; 3])>> {
    let mut all = Vec::new();
    for cut in cuts(rounds) {
        let tallies = stops_at(&mut Listed, cut)?.each_mut().map(after_the_stop);
        guard_off_holds(cut, &tallies)?;
        all.push((cut, tallies));
    }
    Ok(all)
}

/// One stop of the guard on QEMU: where, the reads the port had given when QEMU was stopped, and
/// the three wells' tallies after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
    pub cut: Cut,
    pub asked: Vec<Read>,
    pub tallies: [Tally; 3],
}

/// Stage 1's Guard off on QEMU, on the verified kernel. For each place the guard is stopped in
/// [`GUARD_OFF_ROUNDS`] ([`cuts`]) the guard's image is booted, the three controllers are played
/// against it ([`stops_at`]), QEMU is stopped, and then each well runs on ([`after_the_stop`]).
/// Gives each stop, its tallies held to [`guard_off_holds`]; what the port gave before each stop
/// is held to [`only_the_guard_s`].
///
/// The guard is stopped whole, by stopping QEMU. It is the controllers that are given part of a
/// frame: every byte of the frame had left the port before QEMU was stopped.
pub fn guard_off() -> Result<Vec<Stop>> {
    let kernel = Kernel::Verified;
    let (env, built) = built(kernel, System::Guard1)?;
    let mut all = Vec::new();
    for cut in cuts(&GUARD_OFF_ROUNDS) {
        let mut c = Conversation::start(&env, &built, kernel)?;
        let stopped = stops_at(&mut c, cut);
        let line = c.end()?;
        let at = |e| format!("{cut:?}: {e} ({})", built.dir.join("guard.raw").display());
        let mut controllers = stopped.map_err(at)?;
        only_the_guard_s(&line, kernel).map_err(at)?;
        let tallies = controllers.each_mut().map(after_the_stop);
        guard_off_holds(cut, &tallies)?;
        all.push(Stop {
            cut,
            asked: line.asked,
            tallies,
        });
    }
    Ok(all)
}

/// One line for a cut and its three tallies: where the guard stopped, and for each controller
/// the tank's lowest and highest level after it, and what went unmet and what spilled.
pub fn guard_off_line(cut: Cut, tallies: &[Tally; 3]) -> String {
    let each = tallies.map(|t| {
        format!(
            "{:.3}-{:.3} m, {:.0} m3 unmet, {:.0} m3 spilled",
            t.lowest_m, t.highest_m, t.unmet_m3, t.spilled_m3
        )
    });
    format!(
        "round {}, {:?}, {} bytes: bench {}; waits for the frame {}; stops unasked {}",
        cut.round, cut.read, cut.bytes, each[0], each[1], each[2]
    )
}
