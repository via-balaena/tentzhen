//! Step 3's run (`docs/riscv-computer.md`, "The steps"): what its timekeeper says it measured
//! ([`read`]), held to the schedule of the description its image was built from ([`holds`]), on
//! QEMU ([`check`]) and on the board ([`board`]).
//!
//! The timekeeper, partition a's thread (`tentzhen-step3`), measures its own turns by a clock
//! it reads over and over (`tentzhen-turns`): how long each turn ran, how long the wait after
//! it was, the longest it went between two readings inside the turn, and how far the counts of
//! partitions b and c rose by the next turn. A run passes when, turn by turn:
//!
//! - b's count rose and c's did, so each of the three domains ran in that round;
//! - the turn ran, and the wait after it lasted, as many of the kernel's ticks as the schedule
//!   says, each to within half a tick: nearer the schedule than any schedule a tick off;
//! - b's count rose over c's as their turns' lengths are to each other, nearer that than the
//!   same for a turn of either's a tick longer or shorter.
//!
//! What it doesn't show: b's and c's own waits, which no clock of theirs measures; what ran in
//! a wait beyond those two counts; and a turn's length to better than the gap between two of
//! the timekeeper's readings. On QEMU the time is the count of instructions run
//! ([`QEMU_TIME`]), so a run there shows the kernel's schedule, and nothing of how long a real
//! machine takes.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::Value;
use tentzhen_partition_abi::TURN_TAKERS;
use tentzhen_system::{InputSpec, STEP3_A_DOMAIN, STEP3_B_DOMAIN, STEP3_C_DOMAIN, policy};
use tentzhen_turns::{self as said, Turn};

use crate::guard::{self, Conversation};
use crate::{Env, Kernel, Machine, Result, System};

/// What QEMU is told for a run of step 3's: its time is the count of instructions run, a
/// nanosecond for each, and its Goldfish clock reads that time, not this computer's. Without
/// them, on the Mac, the timekeeper measured its turns of five ticks at 11.9 to 15.2 ms in
/// four runs, where the schedule's is 10 ms, and with the clock's option alone at 12.2 to 15.2
/// ms in two (2026-12-27; why is `unknown`: what differs was not isolated). With both it
/// measured them at 10 ms to within half a microsecond, and four runs printed the same lines.
pub const QEMU_TIME: [&str; 4] = ["-icount", "shift=0", "-rtc", "clock=vm"];

/// What the timekeeper said it measured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// How many ticks its clock counts in a second, as it says.
    pub hz: u64,
    /// How many of the clock's ticks the measuring took, from the line that says it begins to
    /// the line that says this.
    pub span: u64,
    /// Each turn, in order: as many as it said it was to measure.
    pub turns: Vec<Turn<TURN_TAKERS>>,
    /// How many gaps between two readings inside the turns were of each size it names, a size
    /// being a power of two of the clock's ticks.
    pub gaps: Vec<(usize, u64)>,
}

/// The numbers in `line`, if it is `form` with a number for each `{}`, written in decimal as
/// Rust writes one: no sign, no space, and no zero before it.
pub fn numbers(line: &str, form: &str) -> Option<Vec<u64>> {
    let mut parts = form.split("{}");
    let mut rest = line.strip_prefix(parts.next()?)?;
    let mut found = Vec::new();
    for part in parts {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let n: u64 = rest[..digits].parse().ok()?;
        if n.to_string() != rest[..digits] {
            return None;
        }
        found.push(n);
        rest = rest[digits..].strip_prefix(part)?;
    }
    rest.is_empty().then_some(found)
}

/// Reads the timekeeper's report from `lines`, what the machine printed, each without its end,
/// on `kernel`. The report is to begin on the line after the machine's last before a thread
/// runs ([`guard::last_before_threads`]), and to be these lines and no other, as
/// `tentzhen-turns` writes them: that it is up; how many turns it is to measure, by a clock of
/// how many ticks a second; how many ticks the measuring took; a line for each turn, in order
/// from 0; a line for each size of gap it counted any of, sizes rising; and that it is done.
/// After that the machine is to have printed nothing. A timekeeper that says its clock stands
/// still is refused with that.
pub fn read(lines: &[String], kernel: Kernel) -> Result<Report> {
    let up = lines
        .iter()
        .position(|l| l == said::UP)
        .ok_or("the timekeeper never said it was up")?;
    let before = guard::last_before_threads(kernel).trim_end();
    if up == 0 || lines[up - 1] != before {
        return Err(format!(
            "the line before the timekeeper's first is {:?}, not {before:?}",
            up.checked_sub(1).map(|i| lines[i].as_str())
        ));
    }
    let mut rest = lines[up + 1..].iter().map(String::as_str);
    let mut next = |what: &str| rest.next().ok_or(format!("the report ends before {what}"));
    let other = |line: &str, what: &str| format!("where {what} is to be, {line:?}");

    let line = next("how many turns it is to measure")?;
    let form = "tentzhen-step3: measuring {} turns by a clock of {} Hz";
    let Some(&[count, hz]) = numbers(line, form).as_deref() else {
        return Err(other(line, "how many turns it is to measure"));
    };
    let line = next("how long the measuring took")?;
    if line == said::STOPPED {
        return Err("the timekeeper's clock stands still".into());
    }
    let Some(&[span]) = numbers(line, "tentzhen-step3: measured in {} ticks").as_deref() else {
        return Err(other(line, "how long the measuring took"));
    };

    let form = format!(
        "turn {{}}: ran {{}}, waited {{}}, longest {{}}, counted{}",
        " {}".repeat(TURN_TAKERS)
    );
    let mut turns = Vec::new();
    for index in 0..count {
        let what = format!("turn {index}");
        let line = next(&what)?;
        match numbers(line, &form).as_deref() {
            Some(&[i, ran, waited, longest, ref counted @ ..]) if i == index => turns.push(Turn {
                ran,
                waited,
                longest,
                counted: counted.try_into().map_err(|_| other(line, &what))?,
            }),
            _ => return Err(other(line, &what)),
        }
    }

    let mut gaps: Vec<(usize, u64)> = Vec::new();
    let done = loop {
        let line = next("that it is done")?;
        let Some(&[size, count]) = numbers(line, "gaps from 2^{}: {}").as_deref() else {
            break line;
        };
        let size = usize::try_from(size)
            .ok()
            .filter(|&size| size < said::SIZES && gaps.last().is_none_or(|last| last.0 < size));
        match size {
            Some(size) if count > 0 => gaps.push((size, count)),
            _ => return Err(other(line, "a size of gap past the last, with a count")),
        }
    };
    if done != said::DONE {
        return Err(other(done, "that it is done"));
    }
    if let Some(more) = rest.find(|l| !l.is_empty()) {
        return Err(format!("after the timekeeper said it was done, {more:?}"));
    }
    Ok(Report {
        hz,
        span,
        turns,
        gaps,
    })
}

/// What a run is held to: what the machine's program is built to measure, and the schedule its
/// description gives the kernel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    /// How many turns the timekeeper measures.
    pub turns: usize,
    /// How many ticks its clock counts in a second.
    pub hz: u64,
    /// The kernel's tick, in nanoseconds.
    pub tick_ns: u64,
    /// How many of the kernel's ticks the timekeeper's domain runs in a round, and how many it
    /// waits between two turns.
    pub keeper: policy::Share,
    /// How many of the kernel's ticks each other partition's domain runs in a round: b's, c's.
    pub takers: [u64; TURN_TAKERS],
}

impl Held {
    /// How many of the clock's ticks one of the kernel's ticks is: a whole number, or the run
    /// is refused.
    pub fn clock_ticks(&self) -> Result<u64> {
        let per_second = u128::from(self.hz) * u128::from(self.tick_ns);
        match (per_second % 1_000_000_000, per_second / 1_000_000_000) {
            (0, ticks @ 1..) => u64::try_from(ticks).map_err(|e| e.to_string()),
            _ => Err(format!(
                "a kernel tick of {} ns is no whole number of ticks of a {} Hz clock",
                self.tick_ns, self.hz
            )),
        }
    }
}

/// What the timekeeper on `machine` is built to measure: how many turns, by a clock of how many
/// ticks a second (`tentzhen-step3`).
pub fn measures(machine: Machine) -> (usize, u64) {
    match machine {
        Machine::Virt => (said::QEMU_TURNS, said::QEMU_HZ),
        Machine::Star64 => (said::BOARD_TURNS, tentzhen_jh7110_timer::HZ),
    }
}

/// What a run on `machine` is held to, from the build there is of it: the kernel's tick, from
/// the configuration seL4's build wrote in `kernel_dir` (`TIMER_TICK_MS`), and the schedule,
/// from `spec.json` in `dir`, the description the image was built from, read as the kernel
/// runs it ([`policy::round`], [`policy::shares`]). The schedule is to give the timekeeper's
/// domain one turn a round, and the other two the whole of its wait, as the report is written
/// for: another is refused.
pub fn held(kernel_dir: &Path, dir: &Path, machine: Machine) -> Result<Held> {
    let text =
        |path: &Path| fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    let config_file = kernel_dir.join("kernel/libsel4/include/kernel/gen_config.json");
    let config: Value = serde_json::from_str(&text(&config_file)?)
        .map_err(|e| format!("{}: {e}", config_file.display()))?;
    let tick_ms: u64 = config["TIMER_TICK_MS"]
        .as_str()
        .and_then(|ms| ms.parse().ok())
        .filter(|&ms| ms > 0)
        .ok_or(format!(
            "{}: TIMER_TICK_MS is {}",
            config_file.display(),
            config["TIMER_TICK_MS"]
        ))?;
    let spec_file = dir.join("spec.json");
    let spec: InputSpec = serde_json::from_str(&text(&spec_file)?)
        .map_err(|e| format!("{}: {e}", spec_file.display()))?;
    let round = policy::round(&spec)?.ok_or("the description has no domain schedule")?;
    let shares = policy::shares(&round)?;
    let share = |domain: u8| {
        shares
            .get(&domain)
            .copied()
            .ok_or(format!("the schedule never runs domain {domain}"))
    };
    let keeper = share(STEP3_A_DOMAIN)?;
    let takers = [share(STEP3_B_DOMAIN)?.runs, share(STEP3_C_DOMAIN)?.runs];
    let all: u64 = shares.values().map(|s| s.runs).sum();
    if keeper.waits != takers.iter().sum::<u64>() || all != keeper.runs + keeper.waits {
        return Err(format!(
            "the schedule gives the timekeeper's domain {keeper:?}, the others {takers:?} ticks \
             of {all} a round: not one turn of its own and then theirs"
        ));
    }
    let (turns, hz) = measures(machine);
    Ok(Held {
        turns,
        hz,
        tick_ns: tick_ms * 1_000_000,
        keeper,
        takers,
    })
}

/// What a run that kept to its schedule measured, in the clock's ticks.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub held: Held,
    /// The least and the most a turn ran.
    pub ran: (u64, u64),
    /// The least and the most the timekeeper waited between two turns.
    pub waited: (u64, u64),
    /// From the first turn's first reading to the first reading after the last turn's wait.
    pub total: u64,
    /// The longest between two readings inside a turn.
    pub longest: u64,
    /// The least and the most of b's count over c's, in a turn.
    pub ratio: (f64, f64),
    pub gaps: Vec<(usize, u64)>,
    /// How long the measuring took by the timekeeper's clock.
    pub span: u64,
    /// How long it took by this computer's clock, where that was asked ([`board_turns`]).
    pub by_this_computer: Option<Duration>,
}

/// Between which two values b's count over c's is to be, for turns of `b` and `c` ticks:
/// nearer `b` over `c` than the same for a turn of either's a tick longer or shorter, so
/// halfway to the nearest of those on each side.
pub fn ratio_bounds(b: u64, c: u64) -> (f64, f64) {
    let over = |b: u64, c: u64| b as f64 / c as f64;
    let at = over(b, c);
    let below = over(b - 1, c).max(over(b, c + 1));
    // For a `c` of one tick, the second is over nothing, and is no bound.
    let above = over(b + 1, c).min(over(b, c - 1));
    ((at + below) / 2.0, (at + above) / 2.0)
}

/// Holds `report` to `held`: see the module's doc for what each turn is held to. Besides, the
/// report is to be of as many turns as the machine's program measures, by its clock; the
/// measuring is to have taken no less than the turns it measured, and no more than a round and
/// half a tick over them, which is how long the timekeeper may wait for its first whole turn;
/// and the largest size of gap it counted is to be the size of the longest gap of any turn.
pub fn holds(report: &Report, held: &Held) -> Result<Summary> {
    if (report.turns.len(), report.hz) != (held.turns, held.hz) {
        return Err(format!(
            "the timekeeper measured {} turns by a clock of {} Hz, and is built to measure {} \
             by one of {} Hz",
            report.turns.len(),
            report.hz,
            held.turns,
            held.hz
        ));
    }
    if report.turns.is_empty() {
        return Err("the timekeeper measured no turn".into());
    }
    let tick = held.clock_ticks()?;
    let ms = |ticks: u64| ticks as f64 * 1e3 / held.hz as f64;
    let near = |measured: u64, ticks: u64| 2 * measured.abs_diff(ticks * tick) < tick;
    let [b, c] = held.takers;
    let (low, high) = ratio_bounds(b, c);
    let mut ratio = (f64::INFINITY, 0.0_f64);
    for (i, turn) in report.turns.iter().enumerate() {
        for (name, counted) in ["b", "c"].iter().zip(turn.counted) {
            if counted == 0 {
                return Err(format!(
                    "turn {i}: {name}'s count did not rise, so its domain had no turn in that \
                     round"
                ));
            }
        }
        for (what, measured, ticks) in [
            ("ran", turn.ran, held.keeper.runs),
            ("waited", turn.waited, held.keeper.waits),
        ] {
            if !near(measured, ticks) {
                return Err(format!(
                    "turn {i}: the timekeeper {what} {:.6} ms, not within half a kernel tick of \
                     the {ticks} ticks of {} ms its schedule says",
                    ms(measured),
                    ms(tick)
                ));
            }
        }
        let over = turn.counted[0] as f64 / turn.counted[1] as f64;
        if !(low < over && over < high) {
            return Err(format!(
                "turn {i}: b's count rose {over:.4} times c's, not between {low} and {high}, \
                 as turns of {b} and {c} ticks would have it"
            ));
        }
        ratio = (ratio.0.min(over), ratio.1.max(over));
    }
    let spread = |of: fn(&Turn<TURN_TAKERS>) -> u64| {
        let all = report.turns.iter().map(of);
        (all.clone().min().unwrap(), all.max().unwrap())
    };
    let total: u64 = report.turns.iter().map(|t| t.ran + t.waited).sum();
    let round = (held.keeper.runs + held.keeper.waits) * tick;
    if report.span < total || 2 * (report.span - total) > 2 * round + tick {
        return Err(format!(
            "the measuring took {:.6} ms, and the turns it measured {:.6} ms: not that and up \
             to a round and half a kernel tick more",
            ms(report.span),
            ms(total)
        ));
    }
    let longest = spread(|t| t.longest).1;
    let largest = report.gaps.last().map(|&(size, _)| size);
    if largest != Some(said::size(longest)) {
        return Err(format!(
            "the largest size of gap counted is {largest:?}, and the longest gap of any turn, \
             {longest} ticks, is of size {}",
            said::size(longest)
        ));
    }
    Ok(Summary {
        held: *held,
        ran: spread(|t| t.ran),
        waited: spread(|t| t.waited),
        total,
        longest,
        ratio,
        gaps: report.gaps.clone(),
        span: report.span,
        by_this_computer: None,
    })
}

impl Summary {
    /// The summary in lines, times in milliseconds.
    pub fn lines(&self) -> Vec<String> {
        let held = &self.held;
        let ms = |ticks: u64| ticks as f64 * 1e3 / held.hz as f64;
        let tick_ms = held.tick_ns as f64 / 1e6;
        let [b, c] = held.takers;
        let (runs, waits) = (held.keeper.runs, held.keeper.waits);
        let mut lines = vec![
            format!(
                "{} turns of a's, and in each round b's count rose and c's; a kernel tick is \
                 {tick_ms} ms",
                held.turns
            ),
            format!(
                "a ran {:.6} to {:.6} ms a turn; its schedule says {runs} ticks, {} ms",
                ms(self.ran.0),
                ms(self.ran.1),
                runs as f64 * tick_ms
            ),
            format!(
                "a waited {:.6} to {:.6} ms between two turns; its schedule says {waits} ticks, \
                 {} ms",
                ms(self.waited.0),
                ms(self.waited.1),
                waits as f64 * tick_ms
            ),
            format!(
                "a round took {:.6} ms on average; the schedule's is {} ms",
                ms(self.total) / held.turns as f64,
                (runs + waits) as f64 * tick_ms
            ),
            format!(
                "the longest between two of a's readings inside a turn: {:.6} ms",
                ms(self.longest)
            ),
            format!(
                "b's count rose {:.4} to {:.4} times c's; their turns are {b} ticks and {c}",
                self.ratio.0, self.ratio.1
            ),
        ];
        for &(size, count) in &self.gaps {
            lines.push(format!(
                "gaps inside a's turns from {:.6} ms: {count}",
                ms(1 << size)
            ));
        }
        if let Some(by_this_computer) = self.by_this_computer {
            lines.push(format!(
                "the measuring took {:.3} s by a's clock, and {:.3} s by this computer's",
                ms(self.span) / 1e3,
                by_this_computer.as_secs_f64()
            ));
        }
        lines
    }
}

/// Builds step 3's image for `kernel`, boots it on QEMU with its time the count of
/// instructions ([`QEMU_TIME`]), reads what it prints until the timekeeper says it is done and
/// a second after, and holds it to its schedule ([`read`], [`held`], [`holds`]). The log is
/// kept as `qemu.log` beside the image.
pub fn check(kernel: Kernel) -> Result<Summary> {
    let system = System::Step3;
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
    let (lines, took) = crate::qemu_lines(&env, &built, &QEMU_TIME, said::DONE)?;
    let held = held(
        &env.kernel_dir(kernel, Machine::Virt),
        &built.dir,
        Machine::Virt,
    )?;
    read(&lines, kernel)
        .and_then(|report| holds(&report, &held))
        .map_err(|e| {
            format!(
                "{e} (after {:.1} s; {})",
                took.as_secs_f64(),
                built.dir.join("qemu.log").display()
            )
        })
}

/// Holds the run of step 3's on the board's `kernel` that `recording` holds, a recording of
/// its serial port ([`crate::since_started`]), to its schedule, by the build there is of it.
/// That the board ran that build is for whoever loaded it to say.
pub fn recorded(env: &Env, kernel: Kernel, recording: &[u8]) -> Result<Summary> {
    let machine = Machine::Star64;
    let dir = System::Step3.dir(env, kernel, machine);
    let held = held(&env.kernel_dir(kernel, machine), &dir, machine)?;
    recording_holds(recording, kernel, &held)
}

/// Holds what `recording`, a recording of the board's serial port, has of a run of step 3's on
/// `kernel` to `held`, by the report after its U-Boot last started an image
/// ([`crate::since_started`]): a run before that start is not read, and a recording in which
/// no image is started is refused.
pub fn recording_holds(recording: &[u8], kernel: Kernel, held: &Held) -> Result<Summary> {
    holds(&read(&crate::since_started(recording)?, kernel)?, held)
}

/// How long the board's timekeeper is given to say it is done, from when its image is
/// started: its 3,000 turns are a minute by its schedule, and its lines, some 220,000 bytes,
/// take twenty seconds at the port's 115,200 baud.
pub const BOARD_WITHIN: Duration = Duration::from_secs(180);

/// How far the time the measuring took by this computer's clock may be from the time by the
/// timekeeper's: a hundredth of it, and [`guard::SLACK`], since the two lines' times are when
/// the build tool read them from the port. A clock that counted at half its rate, or twice,
/// would be far outside it.
pub fn agree(by_the_clock: Duration, by_this_computer: Duration) -> bool {
    by_the_clock.abs_diff(by_this_computer) <= by_the_clock / 100 + guard::SLACK
}

/// Listens to the port until the timekeeper has said it is done, or that its clock stands
/// still, `within` at most, and a second more; gives how long it was, by this computer's
/// clock, from when the line that says the measuring begins had come to when the line that
/// says how long it took had, if both came.
fn listened(c: &mut Conversation, within: Duration) -> Result<Option<Duration>> {
    let came = |raw: &[u8], start: &str| {
        let text = String::from_utf8_lossy(raw);
        text.split_inclusive('\n')
            .any(|l| l.starts_with(start) && l.ends_with('\n'))
    };
    let until = Instant::now() + within;
    let (mut began, mut ended) = (None, None);
    loop {
        let now = Instant::now();
        if began.is_none() && came(c.raw(), "tentzhen-step3: measuring ") {
            began = Some(now);
        }
        if ended.is_none() && came(c.raw(), "tentzhen-step3: measured in ") {
            ended = Some(now);
        }
        if came(c.raw(), said::DONE) || came(c.raw(), said::STOPPED) {
            break;
        }
        if !c.listen(until)? {
            return Err(format!(
                "the timekeeper did not say it was done within {within:?}"
            ));
        }
    }
    let more = Instant::now() + Duration::from_secs(1);
    while c.listen(more)? {}
    Ok(began.zip(ended).map(|(began, ended)| ended - began))
}

/// Starts step 3's image on the board ([`guard::board_start`]), sends nothing more, listens
/// until its timekeeper has said it is done, `within` at most, and holds what it said to
/// `held` ([`recording_holds`]): `c` is a conversation over the board's serial port, and
/// `image` the image's file as it was built for `c`'s kernel. The time the measuring took by
/// the timekeeper's clock is to agree with the time between its two lines by this computer's
/// ([`agree`]). What the port gave is kept as the conversation's log either way.
pub fn board_turns(
    mut c: Conversation,
    image: &[u8],
    held: &Held,
    within: Duration,
) -> Result<Summary> {
    let kernel = c.kernel;
    let mut by_this_computer = None;
    let went = guard::board_start(&mut c, image).and_then(|()| {
        by_this_computer = listened(&mut c, within)?;
        Ok(())
    });
    let log = c.log.clone();
    let raw = guard::run_and_log(went, c.end_raw(), &log)?;
    let in_log = |e: String| format!("{e} ({})", log.display());
    let mut summary = recording_holds(&raw, kernel, held).map_err(in_log)?;
    let by_this_computer = by_this_computer.ok_or_else(|| in_log("no time was taken".into()))?;
    let by_the_clock = Duration::from_secs_f64(summary.span as f64 / held.hz as f64);
    if !agree(by_the_clock, by_this_computer) {
        return Err(in_log(format!(
            "the measuring took {by_the_clock:?} by the timekeeper's clock, and \
             {by_this_computer:?} by this computer's"
        )));
    }
    summary.by_this_computer = Some(by_this_computer);
    Ok(summary)
}

/// [`board_turns`] over the serial port `port`, with step 3's image as `cargo xtask board` or
/// `board-debug` last built it for `kernel`, given [`BOARD_WITHIN`]: it builds nothing, so
/// that the file is the one that was loaded. The port's bytes are kept as `turns-board.raw`
/// beside the image. It loads nothing into the board. It writes one word of the chip's reset
/// controller there, if the timer is in reset ([`guard::timer_out_of_reset`]), and starts what
/// is loaded.
pub fn board(kernel: Kernel, port: &Path) -> Result<Summary> {
    let (system, machine) = (System::Step3, Machine::Star64);
    if !matches!(kernel, Kernel::Verified | Kernel::Debug) {
        return Err(
            "step 3 is run on the board on the verified kernel and the debug kernel".into(),
        );
    }
    let (env, _) = Env::new()?;
    let dir = system.dir(&env, kernel, machine);
    let file = dir.join("image.uimage");
    let image = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let held = held(&env.kernel_dir(kernel, machine), &dir, machine)?;
    let c = Conversation::on(port, kernel, dir.join("turns-board.raw"))?;
    board_turns(c, &image, &held, BOARD_WITHIN)
}
