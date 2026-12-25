//! The pump guard's run on QEMU (`docs/pump-guard.md`, "The stages"): the build tool plays the
//! controller on the machine's one serial port, reads what the pump side sends there, and answers
//! it or stays silent.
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
use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use tentzhen_pump_guard::{FRAMES, Read, crc16};

use crate::{BOOT_TIMEOUT, Built, Env, Kernel, Result, System};

/// The watch's patience in `tentzhen-guard1`, which the runs below wait out.
pub const PATIENCE: Duration = Duration::from_millis(500);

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

/// A run of the guard on QEMU with the build tool as its controller.
pub struct Conversation {
    child: Child,
    stdin: ChildStdin,
    from_port: mpsc::Receiver<(Instant, Vec<u8>)>,
    pub line: Line,
    /// Reads that are whole and that [`Conversation::asked`] hasn't given yet, each with when its
    /// last byte was read from the port.
    waiting: VecDeque<(Instant, Read)>,
    /// How many of the threads' lines [`Conversation::said`] has given.
    heard: usize,
    kernel: Kernel,
    raw: Vec<u8>,
    log: PathBuf,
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
        let mut stdout = child.stdout.take().unwrap();
        let (to_run, from_port) = mpsc::channel();
        thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(n) = stdout.read(&mut bytes) {
                if n == 0 || to_run.send((Instant::now(), bytes[..n].to_vec())).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            from_port,
            line: Line::default(),
            waiting: VecDeque::new(),
            heard: 0,
            kernel,
            raw: Vec::new(),
            log: built.dir.join("guard.raw"),
        })
    }

    /// Takes what the port gives next, waiting until `until` at most; false if nothing came.
    fn more(&mut self, until: Instant) -> Result<bool> {
        let left = until.saturating_duration_since(Instant::now());
        match self.from_port.recv_timeout(left) {
            Ok((when, bytes)) => {
                self.raw.extend(&bytes);
                for read in self.line.take(&bytes)? {
                    self.waiting.push_back((when, read));
                }
                Ok(true)
            }
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(false),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err("QEMU's serial port closed".into()),
        }
    }

    /// The next read the pump side asked, and when its last byte came, waiting `within` at most.
    pub fn asked(&mut self, within: Duration) -> Result<(Instant, Read)> {
        let until = Instant::now() + within;
        loop {
            if let Some(next) = self.waiting.pop_front() {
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

    /// Sends `bytes` to the port, as the controller.
    pub fn answer(&mut self, bytes: &[u8]) -> Result<()> {
        self.stdin
            .write_all(bytes)
            .and_then(|()| self.stdin.flush())
            .map_err(|e| format!("to QEMU's serial port: {e}"))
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

    /// Stops QEMU, keeps what the port gave as `guard.raw` beside the image, and gives it pulled
    /// apart.
    pub fn end(mut self) -> Result<Line> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        fs::write(&self.log, &self.raw).map_err(|e| format!("{}: {e}", self.log.display()))?;
        Ok(std::mem::take(&mut self.line))
    }
}

/// A run that ends early, by a failed check or a panic, stops its QEMU too.
impl Drop for Conversation {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// How much sooner than [`PATIENCE`] a read asked again may be seen: each read's time is when the
/// build tool read it from QEMU, which may lag the first more than the second.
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
/// bad CRC, with an exception, and for another unit: each time the tank is asked again at once.
/// Then a round is answered again. That the pump side sent nothing but reads on its list is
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
    let (env, versions) = Env::new()?;
    let built = crate::build(&env, kernel, System::Guard1)?;
    fs::write(built.dir.join("versions.txt"), versions.join("\n") + "\n")
        .map_err(|e| e.to_string())?;

    let mut c = Conversation::start(&env, &built, kernel)?;
    let run = silences_and_refusals(&mut c);
    let line = c.end()?;
    run.map_err(|e| format!("{e} ({})", built.dir.join("guard.raw").display()))?;
    only_the_guard_s(&line, kernel)?;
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
