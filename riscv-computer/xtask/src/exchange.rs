//! Step 4's run (`docs/riscv-computer.md`, "The steps"): what the console's serial port says
//! ([`read`]), held to the lines each client is to say ([`holds`]), on QEMU ([`check`]) and on
//! the board ([`board`]).
//!
//! The console (`tentzhen-step4`, `tentzhen-console`) holds the port, and its two clients, b
//! and c, reach it only by 9P, through pages they share with it. Each client runs one script:
//! it says what the console answered it, by writing lines to the console's file `cons`, and the
//! console puts each line out marked with the letter of the client whose channel it came by. A
//! run passes when:
//!
//! - the console says it is up, on the line after the machine's last before a thread runs;
//! - every line after that is a client's: its mark, a bar, a space, and what it said;
//! - each client's lines, in the order they came, are the ones it is to say ([`wanted`]): its
//!   name, the letter its description told it, which is to be the letter the console marks
//!   its lines with; and then what its channel shows, as the description has it
//!   (`tentzhen-system`, `STEP4_SHOWS`). In step 4's, b, whose channel shows `cons` and
//!   `hello`, names both in its root and reads `hello`; c, whose channel shows `cons` alone,
//!   names that one, and its walk to `hello` is answered that there is no such file; and each
//!   is refused `cons` to read, and a new file. In the control's ([`System::Step4Turned`]) the
//!   program is the same and the description gives each channel the other's files: there c
//!   reads `hello`, and b's walk is refused.
//!
//! The two clients' lines come in the order their turns fall, which a run is not held to.
//!
//! A line's mark is the console's, for the channel a request came by, and the name in it is
//! the client's, as its own thread was told it. Which partition maps which channel's pages,
//! and which letter each thread is told, are the description's, and its policy's check holds
//! the two to each other (`policy::namespaces`). So a run in which each mark's first line
//! names that mark shows the console took each client's pages for that client's channel. It
//! doesn't show what a client that keeps to no script could do.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use tentzhen_console::{NAME, UP, Views};
use tentzhen_system::{STEP4_SHOWS, STEP4_TURNED_SHOWS};

use crate::guard::{self, Conversation};
use crate::{Env, Kernel, Machine, Result, System};

/// How many clients the console has.
pub const CLIENTS: usize = STEP4_SHOWS.len();

/// What each client's channel shows, in the order of the console's channels: the client's
/// letter, and the names of the console's files in its root (`tentzhen-system`, `STEP4_SHOWS`).
pub type Shows = [(u8, &'static [&'static str]); CLIENTS];

// The control's clients have step 4's letters, so a line's mark is read alike for both.
const _: () = assert!(
    STEP4_SHOWS[0].0 == STEP4_TURNED_SHOWS[0].0 && STEP4_SHOWS[1].0 == STEP4_TURNED_SHOWS[1].0
);

/// The client whose mark begins `line`, by its place among the console's channels, and the
/// line after the mark. A line read from the port has lost the spaces at its end, so a
/// client's empty line is its mark and the bar.
pub fn marked(line: &str) -> Option<(usize, &str)> {
    STEP4_SHOWS.iter().enumerate().find_map(|(client, shown)| {
        let rest = line.strip_prefix(char::from(shown.0))?.strip_prefix('|')?;
        match rest {
            "" => Some((client, "")),
            said => Some((client, said.strip_prefix(' ')?)),
        }
    })
}

/// The mark of client `client`, as a letter.
fn mark(client: usize) -> char {
    STEP4_SHOWS
        .get(client)
        .map_or('?', |shown| char::from(shown.0))
}

/// What each client is to say under a description made with `shows`, in the order of the
/// channels: its name, which is its channel's letter there, and then what the script says of
/// a view of those files (`tentzhen-console`, `says`). A client whose channel doesn't show
/// `cons` is to say nothing.
pub fn wanted(shows: &Shows) -> Result<[Vec<String>; CLIENTS]> {
    let word = tentzhen_console::views_word(shows).ok_or(format!("{shows:?}: no views"))?;
    let views = Views::<CLIENTS>::from_word(word).map_err(|e| format!("{shows:?}: {e:?}"))?;
    Ok(views.each().map(|view| {
        let Some(rest) = tentzhen_console::says(view.files()) else {
            return Vec::new();
        };
        let name = format!("{NAME}{}", char::from(view.mark()));
        std::iter::once(name)
            .chain(rest.iter().map(|line| line.to_string()))
            .collect()
    }))
}

/// What the clients said through the console: each line's client and the line without its
/// mark, in the order they came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said(pub Vec<(usize, String)>);

impl Said {
    /// The lines of client `client`, in order.
    pub fn of(&self, client: usize) -> Vec<&str> {
        self.0
            .iter()
            .filter(|(from, _)| *from == client)
            .map(|(_, line)| line.as_str())
            .collect()
    }

    /// The lines as the port gave them, each with its mark, for the build tool to print.
    pub fn lines(&self) -> Vec<String> {
        self.0
            .iter()
            .map(|(client, line)| format!("{}| {line}", mark(*client)))
            .collect()
    }
}

/// Reads what the clients said from `lines`, what the machine printed on `kernel`. The console
/// is to say it is up on the line after the machine's last before a thread runs
/// ([`guard::last_before_threads`]), and every line after that is to be a client's
/// ([`marked`]). No line before it is to be a client's, or begin as the console's do, or tell
/// of a panic; what else the machine printed there is not held.
pub fn read(lines: &[String], kernel: Kernel) -> Result<Said> {
    let up = lines
        .iter()
        .position(|l| l == UP)
        .ok_or("the console never said it was up")?;
    let before = guard::last_before_threads(kernel).trim_end();
    if up == 0 || lines[up - 1] != before {
        return Err(format!(
            "the line before the console's first is {:?}, not {before:?}",
            up.checked_sub(1).map(|i| lines[i].as_str())
        ));
    }
    let early =
        |l: &&String| marked(l).is_some() || l.starts_with("console:") || l.contains("panic");
    if let Some(line) = lines[..up].iter().find(early) {
        return Err(format!("before the console said it was up: {line:?}"));
    }
    let mut said = Vec::new();
    for line in &lines[up + 1..] {
        let (client, line) = marked(line).ok_or(format!("a line that is no client's: {line:?}"))?;
        said.push((client, line.to_string()));
    }
    Ok(Said(said))
}

/// Holds what the clients said to what each of step 4's is to say ([`holds_to`]).
pub fn holds(said: &Said) -> Result<()> {
    holds_to(said, &STEP4_SHOWS)
}

/// Holds what the clients said to what each is to say under a description made with `shows`
/// ([`wanted`]): each client's lines, in the order they came, are to be its lines there, all
/// of them and no other.
pub fn holds_to(said: &Said, shows: &Shows) -> Result<()> {
    for (client, want) in wanted(shows)?.iter().enumerate() {
        let got = said.of(client);
        let name = mark(client);
        for (index, pair) in got.iter().zip(want.iter()).enumerate() {
            if pair.0 != pair.1 {
                return Err(format!(
                    "{name}'s line {index} is {:?}, and is to be {:?}",
                    pair.0, pair.1
                ));
            }
        }
        if got.len() != want.len() {
            return Err(format!(
                "{name} said {} lines, and is to say {}",
                got.len(),
                want.len()
            ));
        }
    }
    Ok(())
}

/// Whether every client has said it is done, in `said` so far: each one's script ends with
/// that line.
fn all_done<'a>(said: impl Iterator<Item = &'a str>) -> bool {
    let mut done = [false; CLIENTS];
    for line in said {
        if let Some((client, "done")) = marked(line) {
            done[client] = true;
        }
    }
    done.iter().all(|&done| done)
}

/// [`check_of`] step 4's own system.
pub fn check(kernel: Kernel) -> Result<Said> {
    check_of(kernel, System::Step4)
}

/// Builds the image of `system`, step 4's or its control, for `kernel`, boots it on QEMU,
/// reads what it prints until both clients have said they are done and a second after, and
/// holds it to what each is to say under that system's description ([`read`], [`holds_to`]).
/// The log is kept as `qemu.log` beside the image.
pub fn check_of(kernel: Kernel, system: System) -> Result<Said> {
    let shows = system
        .shows()
        .ok_or(format!("{} has no console and clients", system.name()))?;
    if !system.runs_on(kernel) {
        return Err(format!(
            "{} isn't run on the {} kernel",
            system.name(),
            kernel.name()
        ));
    }
    let (env, versions) = Env::new()?;
    let built = crate::build(&env, kernel, system)?;
    fs::write(built.dir.join("versions.txt"), versions.join("\n") + "\n")
        .map_err(|e| e.to_string())?;
    let mut done = [false; CLIENTS];
    let (lines, took) = crate::qemu_lines_until(&env, &built, &[], |line| {
        if let Some((client, "done")) = marked(line) {
            done[client] = true;
        }
        done.iter().all(|&done| done)
    })?;
    read(&lines, kernel)
        .and_then(|said| holds_to(&said, shows).map(|()| said))
        .map_err(|e| {
            format!(
                "{e} (after {:.1} s; {})",
                took.as_secs_f64(),
                built.dir.join("qemu.log").display()
            )
        })
}

/// Holds what `recording`, a recording of the board's serial port, has of a run of step 4's on
/// `kernel` to what each client is to say, by what came after its U-Boot last started an image
/// ([`crate::since_started`]): a run before that start is not read, and a recording in which
/// no image is started is refused. What follows the recording's last line end is held as a
/// line if there is any of it. From the console's first line on, each line is to be as the
/// console puts it to the last byte ([`ended`]). It reads no build: what a client is to say is
/// the same for every build. That the board ran the image built is for whoever loaded it to
/// say; and what the port gave after the recording's end, no recording says.
pub fn recording_holds(recording: &[u8], kernel: Kernel) -> Result<Said> {
    let mut lines = crate::since_started(recording)?;
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let said = read(&lines, kernel)?;
    holds(&said)?;
    ended(recording)?;
    Ok(said)
}

/// Refuses a recording in which, from the last line that says the console is up, a line has
/// anything between its text and its end, which is a carriage return and a line feed, or
/// anything follows the last line's end. [`read`] is given lines that have lost what they ended
/// with.
fn ended(recording: &[u8]) -> Result<()> {
    let text = String::from_utf8_lossy(recording);
    let lines: Vec<&str> = text.split('\n').collect();
    let up = lines.iter().rposition(|l| l.trim_end() == UP).unwrap_or(0);
    let (last, whole) = lines[up..].split_last().ok_or("an empty recording")?;
    for line in whole {
        if line.strip_suffix('\r') != Some(line.trim_end()) {
            return Err(format!(
                "a line that doesn't end as the console's do: {line:?}"
            ));
        }
    }
    if !last.is_empty() {
        return Err(format!("after the last line's end: {last:?}"));
    }
    Ok(())
}

/// How long the board's clients are given to say they are done, from when the image is
/// started. On QEMU the two took under a second from the console's first line (2026-12-27).
pub const BOARD_WITHIN: Duration = Duration::from_secs(60);

/// Listens to the port, once the image is started, until both clients have said they are done,
/// `within` at most, and a second more. What the port gave before is not read: an earlier run's
/// clients may have said they were done there.
fn listened(c: &mut Conversation, within: Duration) -> Result<()> {
    let until = Instant::now() + within;
    let from = c.raw().len();
    loop {
        let text = String::from_utf8_lossy(&c.raw()[from..]).into_owned();
        let whole = text
            .split_inclusive('\n')
            .filter(|l| l.ends_with('\n'))
            .map(str::trim_end);
        if all_done(whole) {
            break;
        }
        if !c.listen(until)? {
            return Err(format!(
                "the clients did not both say they were done within {within:?}"
            ));
        }
    }
    let more = Instant::now() + Duration::from_secs(1);
    while c.listen(more)? {}
    Ok(())
}

/// Starts step 4's image on the board ([`guard::board_start_untimed`]), sends nothing more,
/// listens until both clients have said they are done, `within` at most, and holds what the
/// port gave to what each is to say ([`recording_holds`]): `c` is a conversation over the
/// board's serial port, and `image` the image's file as it was built for `c`'s kernel. What
/// the port gave is kept as the conversation's log either way.
pub fn board_exchange(mut c: Conversation, image: &[u8], within: Duration) -> Result<Said> {
    let kernel = c.kernel;
    let went = guard::board_start_untimed(&mut c, image).and_then(|()| listened(&mut c, within));
    let log = c.log.clone();
    let raw = guard::run_and_log(went, c.end_raw(), &log)?;
    recording_holds(&raw, kernel).map_err(|e| format!("{e} ({})", log.display()))
}

/// [`board_exchange`] over the serial port `port`, with step 4's image as `cargo xtask board`
/// or `board-debug` last built it for `kernel`, given [`BOARD_WITHIN`]: it builds nothing, so
/// that the file is the one that was loaded. The port's bytes are kept as `exchange-board.raw`
/// beside the image. It loads nothing into the board, and gives U-Boot no word to write: it has
/// it check what is in RAM, copy its device tree within RAM, and start the image.
pub fn board(kernel: Kernel, port: &Path) -> Result<Said> {
    let (system, machine) = (System::Step4, Machine::Star64);
    if !matches!(kernel, Kernel::Verified | Kernel::Debug) {
        return Err(
            "step 4 is run on the board on the verified kernel and the debug kernel".into(),
        );
    }
    let (env, _) = Env::new()?;
    let dir = system.dir(&env, kernel, machine);
    let image = crate::image_in(&dir)?;
    let c = Conversation::on(port, kernel, dir.join("exchange-board.raw"))?;
    board_exchange(c, &image, BOARD_WITHIN)
}
