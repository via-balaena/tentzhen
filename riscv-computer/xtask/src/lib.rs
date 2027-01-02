//! Builds a step's system's image, step 0's or step 1's ([`System`]), and boots it on QEMU
//! (`docs/riscv-computer.md`, "The steps"), from sources fetched at pinned commits, on the Mac or on
//! Linux:
//!
//! 1. seL4 at [`SEL4_COMMIT`], with the options seL4's verified configuration for 64-bit RISC-V
//!    sets (`configs/include/RISCV64_verified_include.cmake`) and the fast path off, for QEMU's
//!    `virt` platform. It is built with GCC: Clang 23.1.7 stops on two functions only the fast
//!    path calls (`-Werror,-Wunused-function` on `fastpath_call` and `fastpath_reply_recv`,
//!    2026-12-02). The options the build checks are first held to the include itself
//!    ([`check_include`]), and then read back from the kernel's generated configuration and
//!    checked ([`Kernel::expected`]).
//! 2. rust-sel4 at [`RUST_SEL4_COMMIT`]: its kernel loader, its capDL initializer and their two
//!    host tools, built from source with its own Cargo.lock, and its targets
//!    (`support/targets/`). The initializer is built with our change
//!    ([`INITIALIZER_MODULE`], [`change_initializer`]), and so is the loader ([`LOADER_MODULE`],
//!    [`change_loader`]).
//! 3. The system's partition program, `tentzhen-step0` or `tentzhen-step1`, for rust-sel4's
//!    `riscv64imac-sel4` target, which has no F or D.
//! 4. The system's description (`tentzhen-system`), checked against its policy, as JSON, which
//!    `add-spec` embeds in the initializer; `add-payload` puts that with seL4 into the loader. That
//!    is the image.
//! 5. QEMU boots it ([`boot`]) on the CPU the spec names ([`QEMU_CPU`]), with the memory the kernel
//!    was built for, and what the system prints is checked ([`check_lines`]).
//!
//! For the board, it builds either system ([`build_board`]): the kernel with the same options, for
//! seL4's `star64` platform, whose model is the one with 4 GB of RAM ([`Machine::Star64`]), and the
//! image as the board's U-Boot is to start it ([`uimage`]). It loads nothing, and checks what a
//! recording of the board's serial port holds as it checks a QEMU run ([`check_recording`]).
//! It also builds the board's firmware, OpenSBI and U-Boot ([`firmware`]).
//!
//! Everything goes under `target/xtask/`. The tools it runs, and the versions it was run with,
//! are in README.md.

use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use tentzhen_system::platform::{Platform, Ranges};
use tentzhen_system::{Counter, Image, InputSpec, Places, Probe, Sizes, policy};

pub mod adapter;
pub mod brain;
pub mod exchange;
pub mod firmware;
pub mod guard;
pub mod joined;
pub mod pin;
pub mod ports;
pub mod pulsed;
pub mod pulses;
pub mod stands;
pub mod stop;
pub mod table;
pub mod trial;
pub mod turns;
pub mod uimage;
pub mod usage;
pub mod watched;
pub mod wires;

pub type Result<T> = std::result::Result<T, String>;

pub const SEL4_REPO: &str = "https://github.com/seL4/seL4";
pub const SEL4_COMMIT: &str = "3338f802e7ce004972720ffbd44396ba6347b6a2";
pub const RUST_SEL4_REPO: &str = "https://github.com/seL4/rust-sel4";
/// Also the `rev` of the workspace's rust-sel4 dependencies (a test holds them equal).
pub const RUST_SEL4_COMMIT: &str = "f631577eb7def6fe6fb57fcaf7b8fd61bf144fcc";

/// Our change to rust-sel4's capDL initializer, riscv-computer/initializer/tentzhen.rs: before it
/// starts the threads, it deletes its capabilities to the description's endpoints and
/// notifications. The build puts it in rust-sel4's checkout at [`INITIALIZER_MODULE_PATH`], a
/// module of [`INITIALIZER_SOURCE_PATH`], which [`change_initializer`] changes.
pub const INITIALIZER_MODULE: &str = include_str!("../../initializer/tentzhen.rs");
pub const INITIALIZER_SOURCE_PATH: &str = "crates/sel4-capdl-initializer/src/initialize.rs";
pub const INITIALIZER_MODULE_PATH: &str =
    "crates/sel4-capdl-initializer/src/initialize/tentzhen.rs";

/// rust-sel4's `initialize.rs` with our module declared, after the file's last `use`, and called
/// just before the initializer starts the threads. Refuses a file in which either place is not
/// found exactly once.
pub fn change_initializer(source: &str) -> Result<String> {
    let after = "use crate::memory::{CopyAddrs, get_user_image_frame_slot};\n";
    let before = "        self.start_threads()?;\n";
    for anchor in [after, before] {
        let found = source.matches(anchor).count();
        if found != 1 {
            return Err(format!(
                "{INITIALIZER_SOURCE_PATH}: {anchor:?} found {found} times, not once"
            ));
        }
    }
    Ok(source
        .replacen(after, &format!("{after}\nmod tentzhen;\n"), 1)
        .replacen(
            before,
            &format!("        self.tentzhen_drop_ipc_caps()?;\n{before}"),
            1,
        ))
}

/// Our change to rust-sel4's kernel loader, riscv-computer/loader/tentzhen.rs: on each core, just
/// before the loader enters seL4, it clears `scounteren`, so that a counter read in user mode
/// raises an illegal-instruction exception. The build puts it in rust-sel4's checkout at
/// [`LOADER_MODULE_PATH`], a module of [`LOADER_SOURCE_PATH`], which [`change_loader`] changes.
pub const LOADER_MODULE: &str = include_str!("../../loader/tentzhen.rs");
pub const LOADER_SOURCE_PATH: &str = "crates/sel4-kernel-loader/src/arch/riscv/mod.rs";
pub const LOADER_MODULE_PATH: &str = "crates/sel4-kernel-loader/src/arch/riscv/tentzhen.rs";

/// rust-sel4's loader's RISC-V code with our module declared, after its first `use`, and called
/// first in `prepare_to_enter_kernel`, which the loader runs on each core just before it enters
/// seL4. Refuses a file in which either place is not found exactly once.
pub fn change_loader(source: &str) -> Result<String> {
    let after = "use core::arch::naked_asm;\n";
    let at = "    fn prepare_to_enter_kernel(_core_id: usize) {\n";
    for anchor in [after, at] {
        let found = source.matches(anchor).count();
        if found != 1 {
            return Err(format!(
                "{LOADER_SOURCE_PATH}: {anchor:?} found {found} times, not once"
            ));
        }
    }
    Ok(source
        .replacen(after, &format!("{after}\nmod tentzhen;\n"), 1)
        .replacen(
            at,
            &format!("{at}        tentzhen::tentzhen_no_user_counters();\n"),
            1,
        ))
}

/// Which of rust-sel4's loader's platforms each kernel's is, which [`change_loader_platforms`]
/// changes.
pub const LOADER_PLATFORMS_PATH: &str = "crates/sel4-kernel-loader/src/plat/mod.rs";

/// rust-sel4's loader's list of platforms with the Star64 added to those its generic RISC-V code
/// is for, which reaches the console and the other harts through OpenSBI alone
/// (`src/plat/riscv_generic/mod.rs`, rust-sel4 at f631577e). As rust-sel4 has it, the list has no
/// Star64, and the loader doesn't compile for one. Refuses a file in which the place is not found
/// exactly once.
pub fn change_loader_platforms(source: &str) -> Result<String> {
    let at = "any(PLAT_SPIKE, PLAT_QEMU_RISCV_VIRT, PLAT_HIFIVE)";
    let found = source.matches(at).count();
    if found != 1 {
        return Err(format!(
            "{LOADER_PLATFORMS_PATH}: {at:?} found {found} times, not once"
        ));
    }
    Ok(source.replacen(
        at,
        "any(PLAT_SPIKE, PLAT_QEMU_RISCV_VIRT, PLAT_HIFIVE, PLAT_STAR64)",
        1,
    ))
}

/// Where rust-sel4's `add-payload` makes the entries of the loader's page tables, which
/// [`change_loader_tables`] changes.
pub const LOADER_TABLES_PATH: &str =
    "crates/sel4-kernel-loader/add-payload/src/page_tables/scheme.rs";

/// rust-sel4's `scheme.rs` with the accessed and dirty bits, 6 and 7, set in each RISC-V leaf of the
/// page tables the loader enters seL4 with. As rust-sel4 has it they are clear, and a CPU that
/// leaves them to software (Svade, `src/priv/supervisor.adoc`, riscv/riscv-isa-manual at bbc8ddc3)
/// faults at the first instruction it fetches through them: with `svade=true`, QEMU 11.1.3 printed
/// nothing after the loader's `Entering kernel`, as the board didn't (`lab/log/2026-12-25.jsonl`,
/// entry 35). seL4 sets both in its own (`src/arch/riscv/kernel/vspace.c`, at 3338f802). Refuses a
/// file in which the place is not found exactly once.
pub fn change_loader_tables(source: &str) -> Result<String> {
    let at = "        let raw = paddr >> 2;\n";
    let found = source.matches(at).count();
    if found != 1 {
        return Err(format!(
            "{LOADER_TABLES_PATH}: {at:?} found {found} times, not once"
        ));
    }
    Ok(source.replacen(at, "        let raw = paddr >> 2 | 1 << 6 | 1 << 7;\n", 1))
}

/// The files a build changes in a checkout, given what a file holds at the commit: each one's
/// path, and what it is to hold.
type Changes = fn(&dyn Fn(&str) -> Result<String>) -> Result<Vec<(&'static str, String)>>;

/// seL4's: none.
fn no_changes(_: &dyn Fn(&str) -> Result<String>) -> Result<Vec<(&'static str, String)>> {
    Ok(Vec::new())
}

/// rust-sel4's: our changes to its initializer and its loader.
fn rust_sel4_changes(
    at_commit: &dyn Fn(&str) -> Result<String>,
) -> Result<Vec<(&'static str, String)>> {
    Ok(vec![
        (
            INITIALIZER_SOURCE_PATH,
            change_initializer(&at_commit(INITIALIZER_SOURCE_PATH)?)?,
        ),
        (INITIALIZER_MODULE_PATH, INITIALIZER_MODULE.to_string()),
        (
            LOADER_SOURCE_PATH,
            change_loader(&at_commit(LOADER_SOURCE_PATH)?)?,
        ),
        (LOADER_MODULE_PATH, LOADER_MODULE.to_string()),
        (
            LOADER_PLATFORMS_PATH,
            change_loader_platforms(&at_commit(LOADER_PLATFORMS_PATH)?)?,
        ),
        (
            LOADER_TABLES_PATH,
            change_loader_tables(&at_commit(LOADER_TABLES_PATH)?)?,
        ),
    ])
}

/// QEMU's bare `rv64i` with the U74's extensions turned on (`docs/riscv-computer.md`, "The
/// steps", which a test in crates/repo holds to this line). Without `s` and `u` QEMU 11.1.3 printed
/// nothing at all; without `mmu` it ignored seL4's page tables, and seL4's first instruction fetch
/// at one of its mapped addresses faulted; `pmp` gives OpenSBI its physical memory protection
/// (2026-12-02). With `svade` it faults on a page whose accessed bit is clear, or a write to one
/// whose dirty bit is; without, it sets them, which hid what [`change_loader_tables`] changes
/// (2026-12-25).
pub const QEMU_CPU: &str = "rv64i,m=true,a=true,f=true,d=true,c=true,s=true,u=true,zba=true,zbb=true,zicsr=true,zifencei=true,zicntr=true,zihpm=true,sv39=true,sv48=false,sv57=false,svade=true,mmu=true,pmp=true";

/// seL4's default for 64-bit QEMU (`src/plat/qemu-riscv-virt/config.cmake`), given to both the
/// kernel's build, which reads its memory map from the device tree QEMU dumps for it, and the run,
/// so the two agree.
pub const QEMU_MEMORY_MIB: u32 = 3072;

/// How long a boot may take before the run is failed.
pub const BOOT_TIMEOUT: Duration = Duration::from_secs(120);

/// Which system to build: its description, its policy, the partition program its description
/// maps, and what it is to print.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// Step 0's: one partition, whose floating-point probe is to be stopped.
    Step0,
    /// Step 1's: two partitions in two domains, one holding the serial port.
    Step1,
    /// Step 3's: three partitions in three domains, one of which measures its own turns in the
    /// schedule by a clock, and says them ([`turns`]).
    Step3,
    /// Step 4's: three partitions in three domains, a console that holds the serial port and
    /// two clients that speak 9P to it through pages they share with it ([`exchange`]).
    Step4,
    /// Step 4's control: the same program under a description that gives the two clients'
    /// channels each other's files, and a policy that names them so
    /// (`tentzhen_system::STEP4_TURNED_SHOWS`). What the clients say is to follow.
    Step4Turned,
    /// The pump guard's stage 1 (`docs/pump-guard.md`): the pump side, which holds the
    /// controller's serial port and a clock, and the outside program, which reads the status page.
    Guard1,
    /// The same with the outside program swapped for threads that each try one thing it is not
    /// allowed, under the same policy: stage 1's Takeover (`tentzhen_system::guard1_takeover`).
    Guard1Takeover,
    /// The Takeover's control: its threads, in an outside partition that holds the controller's
    /// port too, under a policy that allows it that. It is built to be seen failing the check.
    Guard1Breached,
    /// The brain that docks to machines (`docs/machine-dock.md`, stage 2): its panel, its guard and
    /// its app, and a pretend massage table, each in a partition of its own ([`brain`]).
    Brain,
    /// The same with the app swapped for one that is taken over, and for threads that each try one
    /// thing it is not allowed, under the same policy: stage 2's Takeover.
    BrainTaken,
    /// The Takeover's control: the app that is taken over, in a partition that can write the
    /// guard's page for the machine too, under a policy that allows it that.
    BrainReached,
    /// The brain with its machine at the end of a serial line (stage 3), for the board alone, which
    /// has a second port: the guard holds it, and there is no table.
    BrainOnALine,
    /// The same, with a panel and a guard that stand still on purpose when the trial of what fails
    /// on the brain's side has them do so (`docs/machine-dock.md`, "The trial of the brain's
    /// side"). It is for that trial alone.
    BrainOnALineStands,
    /// The brain with its table beside it, for the board alone, whose guard holds the chip's
    /// watchdog too: it feeds it each turn, and stops for good on purpose once a run has begun
    /// (`docs/massage-table.md`, "A table with no controllers, step by step"). It is for the
    /// trial of that alone ([`watched`]).
    BrainWatched,
    /// The brain with its table beside it, for the board alone, whose table part holds the chip's
    /// pulse block too: it has the block stand still at its first turn, and sets its rate while
    /// a run is on (`docs/massage-table.md`, "A table with no controllers, step by step"). It is
    /// for the trial of that alone ([`pulsed`]).
    BrainPulsed,
}

impl System {
    pub fn name(self) -> &'static str {
        match self {
            System::Step0 => "step0",
            System::Step1 => "step1",
            System::Step3 => "step3",
            System::Step4 => "step4",
            System::Step4Turned => "step4-turned",
            System::Guard1 => "guard1",
            System::Guard1Takeover => "guard1-takeover",
            System::Guard1Breached => "guard1-breached",
            System::Brain => "brain",
            System::BrainTaken => "brain-taken",
            System::BrainReached => "brain-reached",
            System::BrainOnALine => "brain-line",
            System::BrainOnALineStands => "brain-line-stands",
            System::BrainWatched => "brain-watched",
            System::BrainPulsed => "brain-pulsed",
        }
    }

    fn partition(self) -> &'static str {
        match self {
            System::Step0 => "tentzhen-step0",
            System::Step1 => "tentzhen-step1",
            System::Step3 => "tentzhen-step3",
            System::Step4 | System::Step4Turned => "tentzhen-step4",
            System::Guard1 | System::Guard1Takeover | System::Guard1Breached => "tentzhen-guard1",
            System::Brain
            | System::BrainTaken
            | System::BrainReached
            | System::BrainOnALine
            | System::BrainOnALineStands
            | System::BrainWatched
            | System::BrainPulsed => "tentzhen-brain",
        }
    }

    /// Its policy on `machine`: step 3's, the pump guard's and the brain's differ on the board in
    /// their clock.
    fn policy(self, machine: Machine) -> &'static str {
        match (self, machine) {
            (System::Step0, _) => policy::STEP0,
            (System::Step1, _) => policy::STEP1,
            (System::Step3, Machine::Virt) => policy::STEP3,
            (System::Step3, Machine::Star64) => policy::STEP3_STAR64,
            (System::Step4, _) => policy::STEP4,
            (System::Step4Turned, _) => policy::STEP4_TURNED,
            (System::Guard1 | System::Guard1Takeover, Machine::Virt) => policy::GUARD1,
            (System::Guard1 | System::Guard1Takeover, Machine::Star64) => policy::GUARD1_STAR64,
            (System::Guard1Breached, Machine::Virt) => policy::GUARD1_BREACHED,
            (System::Guard1Breached, Machine::Star64) => policy::GUARD1_BREACHED_STAR64,
            (System::Brain, Machine::Star64) => policy::BRAIN_STAR64,
            // The other two are built for QEMU alone ([`System::for_the_board`]).
            (System::Brain | System::BrainTaken, _) => policy::BRAIN,
            (System::BrainReached, _) => policy::BRAIN_REACHED,
            // And this for the board alone ([`System::for_qemu`]).
            (System::BrainOnALine | System::BrainOnALineStands, _) => policy::BRAIN_LINE_STAR64,
            (System::BrainWatched, _) => policy::BRAIN_WATCHED_STAR64,
            (System::BrainPulsed, _) => policy::BRAIN_PULSED_STAR64,
        }
    }

    /// The description, for the partition image `image`, and the reads it has step 1's partition
    /// b's threads try, of pages and of counters, which step 0's has none of.
    fn describe(
        self,
        image: &Image,
        sizes: &Sizes,
        machine: Machine,
    ) -> Result<(InputSpec, Vec<Probe>, Vec<Counter>)> {
        match self {
            System::Step0 => {
                tentzhen_system::step0(image, sizes).map(|(spec, _)| (spec, vec![], vec![]))
            }
            System::Step1 => tentzhen_system::step1(image, sizes, machine.places())
                .map(|(spec, layout)| (spec, layout.probes.to_vec(), layout.counters.to_vec())),
            System::Step3 => tentzhen_system::step3(image, sizes, machine.places())
                .map(|(spec, _)| (spec, vec![], vec![])),
            System::Step4 => {
                tentzhen_system::step4(image, sizes).map(|(spec, _)| (spec, vec![], vec![]))
            }
            System::Step4Turned => {
                let shows = &tentzhen_system::STEP4_TURNED_SHOWS;
                tentzhen_system::step4_showing(image, sizes, shows)
                    .map(|(spec, _)| (spec, vec![], vec![]))
            }
            System::Guard1 => tentzhen_system::guard1(image, sizes, machine.places())
                .map(|(spec, _)| (spec, vec![], vec![])),
            System::Guard1Takeover | System::Guard1Breached => tentzhen_system::guard1_takeover(
                image,
                sizes,
                machine.places(),
                self == System::Guard1Breached,
            )
            .map(|(spec, _)| (spec, vec![], vec![])),
            System::Brain | System::BrainTaken | System::BrainReached => {
                let app = match self {
                    System::Brain => tentzhen_system::BrainApp::Honest,
                    System::BrainTaken => tentzhen_system::BrainApp::Taken,
                    _ => tentzhen_system::BrainApp::Reaches,
                };
                tentzhen_system::brain(image, sizes, machine.places(), app)
                    .map(|(spec, _)| (spec, vec![], vec![]))
            }
            System::BrainOnALine => {
                tentzhen_system::brain_on_a_line(image, sizes, machine.places())
                    .map(|(spec, _)| (spec, vec![], vec![]))
            }
            System::BrainOnALineStands => {
                tentzhen_system::brain_on_a_line_stands(image, sizes, machine.places())
                    .map(|(spec, _)| (spec, vec![], vec![]))
            }
            System::BrainWatched => tentzhen_system::brain_watched(image, sizes, machine.places())
                .map(|(spec, _)| (spec, vec![], vec![])),
            System::BrainPulsed => tentzhen_system::brain_pulsed(image, sizes, machine.places())
                .map(|(spec, _)| (spec, vec![], vec![])),
        }
    }

    /// Where what its build for `machine`'s `kernel` makes goes, its description, image and QEMU log
    /// among them: step 0's in the kernel's folder, step 1's in a folder of its own there. The
    /// kernel, rust-sel4's programs and the partition's Cargo build are the kernel folder's, for
    /// both.
    fn dir(self, env: &Env, kernel: Kernel, machine: Machine) -> PathBuf {
        match self {
            System::Step0 => env.kernel_dir(kernel, machine),
            _ => env.kernel_dir(kernel, machine).join(self.name()),
        }
    }

    /// Whether it is run on `kernel`: step 1's, step 3's and the pump guard's aren't on the
    /// control, which only step 0's probe needs, and the Takeover's own control is run on the
    /// verified kernel alone, where a thread has no console to print through. Step 4's control
    /// is run there alone too: it is step 4's program, which is run on both.
    pub fn runs_on(self, kernel: Kernel) -> bool {
        match self {
            System::Step0 => true,
            System::Guard1Breached | System::Step4Turned | System::BrainReached => {
                kernel == Kernel::Verified
            }
            System::Step1
            | System::Step3
            | System::Step4
            | System::Guard1
            | System::Guard1Takeover
            | System::Brain
            | System::BrainTaken
            | System::BrainOnALine
            | System::BrainOnALineStands
            | System::BrainWatched
            | System::BrainPulsed => kernel != Kernel::WithFpu,
        }
    }

    /// Whether it is built for the board. Step 4's control is run on QEMU alone, and so are the
    /// brain's Takeover and its control.
    pub fn for_the_board(self) -> bool {
        !matches!(
            self,
            System::Step4Turned | System::BrainTaken | System::BrainReached
        )
    }

    /// Whether it is built for QEMU: the brain with a line isn't, since QEMU's machine has one
    /// serial port, nor the one whose guard feeds the chip's watchdog or the one whose table part
    /// sets the chip's pulses, neither of which QEMU's machine has.
    pub fn for_qemu(self) -> bool {
        !matches!(
            self,
            System::BrainOnALine
                | System::BrainOnALineStands
                | System::BrainWatched
                | System::BrainPulsed
        )
    }

    /// Whether it is one of the brain's, whose runs are [`brain`]'s.
    pub fn is_the_brain_s(self) -> bool {
        matches!(
            self,
            System::Brain
                | System::BrainTaken
                | System::BrainReached
                | System::BrainOnALine
                | System::BrainOnALineStands
                | System::BrainWatched
                | System::BrainPulsed
        )
    }

    /// Whether it is one of the pump guard's, whose runs are [`guard`]'s.
    pub fn is_the_guard_s(self) -> bool {
        match self {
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
            | System::BrainPulsed => false,
            System::Guard1 | System::Guard1Takeover | System::Guard1Breached => true,
        }
    }

    /// The lines the system is to print on `kernel`, in order, each whole but for its [`HEX`]s,
    /// and what must appear on no other line ([`check_lines`]); `probes` and `counters` are the
    /// reads the description has step 1's partition b's threads try ([`System::describe`]). `None`
    /// for a kernel it isn't run on; for the pump guard, whose run is a conversation with its
    /// controller and not lines to read ([`guard`]); for step 3, whose lines are what its
    /// timekeeper measured, and are held to its schedule ([`turns`]); and for step 4, whose
    /// clients' lines come in the order their turns fall ([`exchange`]).
    pub fn markers(
        self,
        kernel: Kernel,
        probes: &[Probe],
        counters: &[Counter],
    ) -> Option<(Vec<String>, Vec<String>)> {
        if !self.runs_on(kernel) {
            return None;
        }
        let owned = |v: Vec<&str>| v.into_iter().map(String::from).collect::<Vec<_>>();
        match self {
            System::Step0 => {
                let (expected, forbidden) = kernel.markers();
                Some((owned(expected), owned(forbidden)))
            }
            System::Step1 => {
                let a = "tentzhen-step1: partition a up";
                let b = "tentzhen-step1: partition b up";
                // What any of b's threads that read a page prints if its read returns: through what it reached, as
                // if it were the port, and on the debug kernel through the console too.
                let reached = "tentzhen-step1: partition b reached";
                // What a counter thread of b's prints if its read returns, on the debug kernel.
                let mut forbidden = vec!["unknown role", "panic", reached, COUNTED];
                match kernel {
                    // Partition b's program prints its line that it is up only through the
                    // kernel's console, which the verified kernel doesn't have, so built for it,
                    // it has no such line to print: a program that printed it here anyway would
                    // fail. Of b's reads, this kernel shows only that none printed through the
                    // port; not that b ran.
                    Kernel::Verified => {
                        forbidden.push(b);
                        Some((owned(vec![a]), owned(forbidden)))
                    }
                    // Step 1's description has no endpoint and no notification. The schedule runs
                    // a's domain first. As in step 0, the initializer starts the schedule last and
                    // the schedule doesn't run its domain, so it is not to log that it is done.
                    // No thread has a fault handler, and the debug kernel prints a fault that none
                    // handles: each of b's reads of a page, in the order of its threads'
                    // priorities, the first's at the address where a maps the port; then each of
                    // its counter threads', each refused, as our change to the loader leaves
                    // `scounteren` ([`LOADER_MODULE`]); and no other fault.
                    Kernel::Debug => {
                        forbidden.push("CapDL initializer done");
                        forbidden.push("fault");
                        let mut expected = owned(vec![
                            "tentzhen: the initializer's endpoint and notification capabilities: 0 before our change, 0 after",
                            "DEBUG [sel4_capdl_initializer::initialize] Starting domain schedule",
                            a,
                            b,
                        ]);
                        for p in probes {
                            expected.extend(stopped(p));
                        }
                        for c in counters {
                            expected.extend(refused(c));
                        }
                        Some((expected, owned(forbidden)))
                    }
                    Kernel::WithFpu => None,
                }
            }
            System::Step3
            | System::Step4
            | System::Step4Turned
            | System::Guard1
            | System::Guard1Takeover
            | System::Guard1Breached
            | System::Brain
            | System::BrainTaken
            | System::BrainReached
            | System::BrainOnALine
            | System::BrainOnALineStands
            | System::BrainWatched
            | System::BrainPulsed => None,
        }
    }

    /// What each of its clients' channels shows, for step 4's and its control: what its
    /// description is made with, and its clients' lines are held to ([`exchange`]).
    pub fn shows(self) -> Option<&'static exchange::Shows> {
        match self {
            System::Step4 => Some(&tentzhen_system::STEP4_SHOWS),
            System::Step4Turned => Some(&tentzhen_system::STEP4_TURNED_SHOWS),
            _ => None,
        }
    }
}

impl System {
    /// Checks a run of the system on `kernel` that printed `lines`: that it printed what
    /// [`System::markers`] expects, in order, and nothing it forbids ([`check_lines`]); then, on
    /// step 1's debug run, where each counter thread stopped
    /// ([`System::counters_stopped_where_they_say`]). `probes` and `counters` are the reads the
    /// description has b's threads try; `image`, read from `elf`, is the partition's program.
    #[allow(clippy::too_many_arguments)]
    pub fn check_run(
        self,
        kernel: Kernel,
        probes: &[Probe],
        counters: &[Counter],
        lines: &[String],
        image: &Image,
        elf: &[u8],
    ) -> Result<()> {
        let (expected, forbidden) = self.markers(kernel, probes, counters).ok_or(format!(
            "{} isn't run on the {} kernel",
            self.name(),
            kernel.name()
        ))?;
        check_lines(lines, &expected, &forbidden)?;
        self.counters_stopped_where_they_say(kernel, counters, lines, image, elf)
    }

    /// On step 1's debug run, from the run's `lines` and the partition's `image`, read from `elf`:
    /// that each of `counters`' threads stopped at its read of that counter, where the kernel
    /// reports it stopped ([`stopped_at`]): the reports of refused reads look alike ([`refused`]),
    /// and this is what ties each to its counter. On any other run, nothing.
    pub fn counters_stopped_where_they_say(
        self,
        kernel: Kernel,
        counters: &[Counter],
        lines: &[String],
        image: &Image,
        elf: &[u8],
    ) -> Result<()> {
        if self != System::Step1 || kernel != Kernel::Debug {
            return Ok(());
        }
        for c in counters {
            let tcb = c.tcb();
            let at = stopped_at(lines, &tcb)?;
            let word = instruction_at(image, elf, at)?;
            if !reads_csr(word, c.csr) {
                return Err(format!(
                    "{tcb} stopped at {at:#x}, at {word:#x}, not at its read"
                ));
            }
        }
        Ok(())
    }
}

/// Where the debug kernel says the thread whose TCB is named `tcb` stopped, in `lines`: the address
/// in the first report in its name ([`unhandled`]).
pub fn stopped_at(lines: &[String], tcb: &str) -> Result<u64> {
    let name = format!(" \"{tcb}\" at address 0x");
    let hex = lines
        .iter()
        .filter(|l| l.starts_with("in thread "))
        .find_map(|l| l.split_once(&name).map(|(_, hex)| hex))
        .ok_or(format!("no report in {tcb}'s name"))?;
    u64::from_str_radix(hex, 16).map_err(|e| format!("{tcb} at 0x{hex}: {e}"))
}

/// The instruction an executable segment of `image`, read from `elf`, loads at `vaddr`: 16 bits
/// if its lowest two aren't both set, a compressed one, and otherwise 32 ("All the 32-bit
/// instructions in the base ISA have their lowest two bits set to `11`", `src/unpriv/intro.adoc`,
/// riscv/riscv-isa-manual at bbc8ddc3).
pub fn instruction_at(image: &Image, elf: &[u8], vaddr: u64) -> Result<u32> {
    let bytes = |len: u64| -> Option<&[u8]> {
        let s = image
            .segments
            .iter()
            .find(|s| s.execute && s.vaddr <= vaddr && vaddr + len <= s.vaddr + s.file_size)?;
        let at = usize::try_from(s.offset + (vaddr - s.vaddr)).ok()?;
        elf.get(at..at + len as usize)
    };
    let none = || format!("{vaddr:#x} isn't in an executable segment");
    let low = bytes(2).ok_or_else(none)?;
    let low = u16::from_le_bytes([low[0], low[1]]);
    if low & 0b11 != 0b11 {
        return Ok(low.into());
    }
    let word = bytes(4).ok_or_else(none)?;
    Ok(u32::from_le_bytes(word.try_into().unwrap()))
}

/// Whether `word` is `csrr` of the CSR numbered `csr`: `csrrs` (`010`, opcode `1110011`) with
/// `rs1` `x0`, which sets no bit, into any register (`src/unpriv/rv-32-64g.adoc`, the table's
/// Zicsr rows, riscv/riscv-isa-manual at bbc8ddc3).
pub fn reads_csr(word: u32, csr: u64) -> bool {
    word & 0x7f == 0b111_0011
        && (word >> 12) & 0b111 == 0b010
        && (word >> 15) & 0b1_1111 == 0
        && u64::from(word >> 20) == csr
}

/// What seL4's debug kernel prints when `probe`'s read faults and its thread has no fault handler
/// (`handleDoubleFault`, `print_fault`, `src/kernel/faulthandler.c`, seL4 at 3338f802): the second
/// fault, from looking up the handler's capability at the null pointer, the first, a fault on data
/// at the address read, with the status seL4 gives every load that faults (`RISCVLoadAccessFault`,
/// 5: `handleVMFault`, `src/arch/riscv/kernel/vspace.c`), and the thread, by its TCB's name. Its
/// `%p` printed `0x` and the hex digits without leading zeros, and 0 as `0`, on QEMU (2026-12-05).
/// The thread's kernel address and where it stopped are any number. It goes on to print the
/// thread's stack, which isn't read.
pub fn stopped(probe: &Probe) -> Vec<String> {
    unhandled(
        &format!(
            "vm fault on data at address {:#x} with status 0x5",
            probe.reads
        ),
        probe.tcb,
    )
}

/// What seL4's debug kernel prints when a fault `fault`, as `print_fault` prints it, stops the
/// thread whose TCB is named `tcb`, which has no fault handler ([`stopped`]).
fn unhandled(fault: &str, tcb: &str) -> Vec<String> {
    vec![
        "Caught cap fault in send phase at address 0".to_string(),
        "while trying to handle:".to_string(),
        fault.to_string(),
        format!("in thread {HEX} \"{tcb}\" at address {HEX}"),
    ]
}

/// The start of the line a counter thread of step 1's partition b prints when its read returns,
/// which none is to do.
pub const COUNTED: &str = "tentzhen-step1: partition b read counter";

/// What the debug kernel prints when `counter`'s thread's read is refused: an illegal-instruction
/// exception, 2, which seL4 takes as a fault of the thread's, with code 0 (`c_handle_exception`,
/// `src/arch/riscv/c_traps.c`, and `print_fault`, seL4 at 3338f802), and stops the thread. That
/// it stopped at its read of that counter, [`System::counters_stopped_where_they_say`] checks.
pub fn refused(counter: &Counter) -> Vec<String> {
    unhandled("user exception 0x2 code 0", &counter.tcb())
}

/// In an expected line, it stands for a number as seL4's `%p` printed one but 0 ([`stopped`]):
/// `0x` and hex digits ([`line_is`]).
pub const HEX: &str = "{hex}";

/// The machine a kernel is built for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Machine {
    /// QEMU's `virt`, with [`QEMU_CPU`] and [`QEMU_MEMORY_MIB`].
    Virt,
    /// Pine64's Star64, which has the VisionFive 2's chip, as seL4's platform describes it by
    /// default, with 4 GB of RAM: step 2's first build for the board (`docs/riscv-computer.md`,
    /// "The board").
    Star64,
}

impl Machine {
    /// seL4's name for its platform.
    pub fn platform(self) -> &'static str {
        match self {
            Machine::Virt => "qemu-riscv-virt",
            Machine::Star64 => "star64",
        }
    }

    /// Where step 1's description, and the pump guard's, have what they put at a fixed address
    /// on it.
    pub fn places(self) -> &'static Places {
        match self {
            Machine::Virt => &tentzhen_system::VIRT,
            Machine::Star64 => &tentzhen_system::STAR64,
        }
    }
}

/// Which kernel to build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    /// The verified configuration's options, the fast path off.
    Verified,
    /// The same with the FPU (F and D) on: the control for the floating-point probe, which is to
    /// run on it. Not a configuration anything else uses.
    WithFpu,
    /// The verified configuration's options, the fast path off, but not a verification build: with
    /// debugging and printing, for what only such a kernel shows: the capabilities our change to
    /// the initializer leaves it ([`INITIALIZER_MODULE`]), the initializer's own lines, its debug
    /// lines among them ([`Kernel::initializer_verbosity`]), a fault no handler takes, and step 1's
    /// partition b's line, which it prints through the kernel's console. Not a configuration
    /// anything else uses.
    Debug,
}

impl Kernel {
    pub fn name(self) -> &'static str {
        match self {
            Kernel::Verified => "verified",
            Kernel::WithFpu => "with-fpu",
            Kernel::Debug => "debug",
        }
    }

    fn debug(self) -> bool {
        self == Kernel::Debug
    }

    fn fpu(self) -> bool {
        self == Kernel::WithFpu
    }

    /// What the initializer logs, as `add-spec`'s `--initializer-verbosity` counts it: 3, its
    /// default, is up to info lines, and 4 up to debug lines, among them that it starts the domain
    /// schedule and that it is done (`initialize.rs`). Only the debug kernel prints them.
    pub fn initializer_verbosity(self) -> u8 {
        if self.debug() { 4 } else { 3 }
    }

    fn cmake_options(self, machine: Machine) -> Vec<String> {
        let mut o = vec![
            format!("-DKernelPlatform={}", machine.platform()),
            "-DKernelFastpath=OFF".to_string(),
        ];
        if machine == Machine::Virt {
            o.push(format!("-DQEMU_CPU={QEMU_CPU}"));
            o.push(format!("-DQEMU_MEMORY={QEMU_MEMORY_MIB}"));
        }
        if self.fpu() {
            o.push("-DKernelRiscvExtF=ON".to_string());
            o.push("-DKernelRiscvExtD=ON".to_string());
        }
        if self.debug() {
            o.push("-DKernelVerificationBuild=OFF".to_string());
            o.push("-DKernelDebugBuild=ON".to_string());
            o.push("-DKernelPrinting=ON".to_string());
        }
        o
    }

    /// What the kernel's `gen_config.json` must say: every option the verified include sets, in
    /// its order, with the fast path off (the include turns it on), F and D on only for the
    /// control, and verification off and printing on only for the debug kernel; then `machine`'s
    /// platform, no MCS, and a debug build only for the debug kernel, and the three options that
    /// follow printing.
    pub fn expected(self, machine: Machine) -> Vec<(&'static str, Value)> {
        let (fpu, debug) = (self.fpu(), self.debug());
        vec![
            ("SEL4_ARCH", "riscv64".into()),
            ("PT_LEVELS", "3".into()),
            ("VERIFICATION_BUILD", (!debug).into()),
            ("BINARY_VERIFICATION_BUILD", (!debug).into()),
            ("KERNEL_OPTIMISATION_CLONE_FUNCTIONS", false.into()),
            ("MAX_NUM_NODES", "1".into()),
            ("KERNEL_OPT_LEVEL", "-O2".into()),
            ("RETYPE_FAN_OUT_LIMIT", "256".into()),
            ("KERNEL_BENCHMARK", "none".into()),
            ("DANGEROUS_CODE_INJECTION", false.into()),
            ("FASTPATH", false.into()),
            ("PRINTING", debug.into()),
            ("NUM_DOMAINS", "16".into()),
            ("ROOT_CNODE_SIZE_BITS", "19".into()),
            ("MAX_NUM_BOOTINFO_UNTYPED_CAPS", "50".into()),
            ("CLZ_NO_BUILTIN", true.into()),
            ("CTZ_NO_BUILTIN", true.into()),
            ("RISCV_EXT_F", fpu.into()),
            ("RISCV_EXT_D", fpu.into()),
            ("HAVE_FPU", fpu.into()),
            ("PLAT", machine.platform().into()),
            ("KERNEL_MCS", false.into()),
            ("DEBUG_BUILD", debug.into()),
            // Three that follow printing (seL4's `config.cmake`), so on only for the debug kernel.
            ("COLOUR_PRINTING", debug.into()),
            ("IRQ_REPORTING", debug.into()),
            (
                "USER_STACK_TRACE_LENGTH",
                if debug { "16" } else { "0" }.into(),
            ),
        ]
    }

    /// The lines step 0's partition is to print, in order, and what must appear on no line.
    fn markers(self) -> (Vec<&'static str>, Vec<&'static str>) {
        let mut expected = vec![
            "tentzhen-step0: fault handler waiting",
            "tentzhen-step0: fp probe start",
        ];
        let mut forbidden = vec!["unexpected", "panic", "unknown role"];
        match self {
            Kernel::Debug => {
                // Step 0's description has one endpoint and no notification
                // (`step0_has_one_endpoint_and_no_notification`, in tentzhen-system).
                expected.splice(
                    0..0,
                    [
                        "tentzhen: the initializer's endpoint and notification capabilities: 1 before our change, 0 after",
                        // It starts the schedule last, and the schedule doesn't run its
                        // domain (tentzhen-system's
                        // `step0_s_threads_run_in_one_domain_and_its_schedule_runs_that_one_alone`):
                        // it runs no more, so it is not to log that it is done.
                        "DEBUG [sel4_capdl_initializer::initialize] Starting domain schedule",
                    ],
                );
                expected.push(
                    "tentzhen-step0: fp probe stopped: illegal instruction (cause 2) at the probe's address",
                );
                forbidden.push("NOT stopped");
                forbidden.push("CapDL initializer done");
            }
            Kernel::Verified => {
                expected.push(
                    "tentzhen-step0: fp probe stopped: illegal instruction (cause 2) at the probe's address",
                );
                forbidden.push("NOT stopped");
            }
            Kernel::WithFpu => {
                expected.push("tentzhen-step0: fp probe NOT stopped");
                forbidden.push("stopped: illegal");
            }
        }
        (expected, forbidden)
    }
}

/// Checks a kernel's generated configuration against [`Kernel::expected`].
pub fn check_config(config: &Value, kernel: Kernel, machine: Machine) -> Result<()> {
    let wrong: Vec<String> = kernel
        .expected(machine)
        .into_iter()
        .filter(|(key, value)| config.get(key) != Some(value))
        .map(|(key, value)| format!("{key} is {:?}, not {value}", config.get(key)))
        .collect();
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the {} kernel's configuration: {}",
            kernel.name(),
            wrong.join("; ")
        ))
    }
}

/// Where seL4's verified configuration for 64-bit RISC-V is, in seL4's tree.
pub const VERIFIED_INCLUDE: &str = "configs/include/RISCV64_verified_include.cmake";

/// Each option the verified include sets, by its CMake name, with the key it has in the kernel's
/// generated configuration ([`Kernel::expected`]).
pub const INCLUDE_KEYS: [(&str, &str); 19] = [
    ("KernelSel4Arch", "SEL4_ARCH"),
    ("KernelPTLevels", "PT_LEVELS"),
    ("KernelVerificationBuild", "VERIFICATION_BUILD"),
    ("KernelBinaryVerificationBuild", "BINARY_VERIFICATION_BUILD"),
    (
        "KernelOptimisationCloneFunctions",
        "KERNEL_OPTIMISATION_CLONE_FUNCTIONS",
    ),
    ("KernelMaxNumNodes", "MAX_NUM_NODES"),
    ("KernelOptimisation", "KERNEL_OPT_LEVEL"),
    ("KernelRetypeFanOutLimit", "RETYPE_FAN_OUT_LIMIT"),
    ("KernelBenchmarks", "KERNEL_BENCHMARK"),
    ("KernelDangerousCodeInjection", "DANGEROUS_CODE_INJECTION"),
    ("KernelFastpath", "FASTPATH"),
    ("KernelPrinting", "PRINTING"),
    ("KernelNumDomains", "NUM_DOMAINS"),
    ("KernelRootCNodeSizeBits", "ROOT_CNODE_SIZE_BITS"),
    (
        "KernelMaxNumBootinfoUntypedCaps",
        "MAX_NUM_BOOTINFO_UNTYPED_CAPS",
    ),
    ("KernelClzNoBuiltin", "CLZ_NO_BUILTIN"),
    ("KernelCtzNoBuiltin", "CTZ_NO_BUILTIN"),
    ("KernelRiscvExtF", "RISCV_EXT_F"),
    ("KernelRiscvExtD", "RISCV_EXT_D"),
];

/// The include's lines that set no option, as seL4 at [`SEL4_COMMIT`] has them.
const INCLUDE_OTHER_LINES: [&str; 2] = [
    "include(${CMAKE_CURRENT_LIST_DIR}/../../tools/helpers.cmake)",
    "cmake_script_build_kernel(../..)",
];

/// Checks seL4's verified include against [`INCLUDE_KEYS`] and [`Kernel::expected`], so the
/// options the build checks are the ones seL4's verified configuration sets. The include may hold
/// only comments, blank lines, [`INCLUDE_OTHER_LINES`], and lines of the one form
/// `set(<name> <value> CACHE <STRING or BOOL> "")`; any other line is refused, so no other way of
/// setting an option, or of hiding one, gets past it. Each option it sets is one the table has,
/// once; the table has none it doesn't set; and [`Kernel::expected`] gives each the include's value,
/// but for the fast path, which is turned off, F and D, which the control turns on, and
/// verification, binary verification and printing, which the debug kernel turns the other way.
/// Run on the include in seL4's tree before the kernel is configured.
pub fn check_include(text: &str, kernel: Kernel) -> Result<()> {
    // The include sets no platform, so any machine's options do.
    let expected = kernel.expected(Machine::Virt);
    let departs = |key: &str| {
        key == "FASTPATH"
            || (kernel.fpu() && key.starts_with("RISCV_EXT_"))
            || (kernel.debug()
                && [
                    "VERIFICATION_BUILD",
                    "BINARY_VERIFICATION_BUILD",
                    "PRINTING",
                ]
                .contains(&key))
    };
    let mut seen = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let comment = line.starts_with('#') && !line.starts_with("#[");
        if line.is_empty() || comment || INCLUDE_OTHER_LINES.contains(&line) {
            continue;
        }
        let set = line
            .strip_prefix("set(")
            .and_then(|rest| rest.strip_suffix(" \"\")"))
            .map(|rest| rest.split(' ').collect::<Vec<_>>());
        let Some([name, value, "CACHE", "STRING" | "BOOL"]) = set.as_deref() else {
            return Err(format!("{VERIFIED_INCLUDE}: can't read {line:?}"));
        };
        let Some(&(_, key)) = INCLUDE_KEYS.iter().find(|(n, _)| n == name) else {
            return Err(format!(
                "{VERIFIED_INCLUDE} sets {name}, which the check doesn't know"
            ));
        };
        if seen.contains(name) {
            return Err(format!("{VERIFIED_INCLUDE} sets {name} twice"));
        }
        let value = match *value {
            "ON" => Value::Bool(true),
            "OFF" => Value::Bool(false),
            v => Value::String(v.trim_matches('"').to_string()),
        };
        let ours = expected.iter().find(|(k, _)| *k == key).map(|(_, v)| v);
        if (ours == Some(&value)) == departs(key) {
            return Err(format!(
                "{VERIFIED_INCLUDE} sets {name} to {value}, and the check expects {key} {ours:?}"
            ));
        }
        seen.push(*name);
    }
    match INCLUDE_KEYS.iter().find(|(n, _)| !seen.contains(n)) {
        Some((name, _)) => Err(format!("{VERIFIED_INCLUDE} no longer sets {name}")),
        None => Ok(()),
    }
}

/// Where seL4's own verified configuration for the Star64 is, in seL4's tree.
pub const STAR64_CONFIG: &str = "configs/RISCV64_star64_verified.cmake";

/// Checks that seL4's own configuration for the Star64 is the verified include and the platform,
/// and nothing else but comments and blank lines, so the board's kernel, built from that include
/// with [`Machine::Star64`]'s options, is seL4's Star64 build but for what those options change: the
/// fast path (`the_board_s_kernel_is_sel4_s_star64_build_but_for_the_fast_path`).
pub fn check_star64_config(text: &str) -> Result<()> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && (!l.starts_with('#') || l.starts_with("#[")))
        .collect();
    let want = [
        "include(${CMAKE_CURRENT_LIST_DIR}/include/RISCV64_verified_include.cmake)",
        "set(KernelPlatform \"star64\" CACHE STRING \"\")",
    ];
    if lines == want {
        Ok(())
    } else {
        Err(format!("{STAR64_CONFIG} holds {lines:?}, not {want:?}"))
    }
}

/// The RAM the board's kernel may name: the first 4 GB of the board's, from where its chip has it.
/// The VisionFive 2 here says it has 8 (`lab/records/2026-12-25-vf2-arrival-firmware.toml`), which
/// nothing has tested, and seL4 hands out the RAM its build names, not what the board reports
/// (`docs/riscv-computer.md`, "The board").
pub const BOARD_RAM: Range<u64> = 0x4000_0000..0x1_4000_0000;

/// Checks the RAM a kernel's build for the board names ([`regions`]) against
/// [`BOARD_RAM`]: some, and none of it outside.
pub fn check_board_ram(memory: &[Range<u64>]) -> Result<()> {
    if memory.is_empty() {
        return Err("the board's kernel names no RAM".into());
    }
    match memory
        .iter()
        .find(|r| r.start < BOARD_RAM.start || r.end > BOARD_RAM.end)
    {
        None => Ok(()),
        Some(r) => Err(format!(
            "the board's kernel names RAM at {:#x}..{:#x}, outside {:#x}..{:#x}",
            r.start, r.end, BOARD_RAM.start, BOARD_RAM.end
        )),
    }
}

/// Where things are, and the environment the tools run in.
pub struct Env {
    /// The workspace: riscv-computer/.
    pub root: PathBuf,
    /// target/xtask/.
    pub out: PathBuf,
    gcc_prefix: String,
    path: OsString,
}

fn tool_version(program: &str, arg: &str) -> Result<String> {
    let out = Command::new(program)
        .arg(arg)
        .output()
        .map_err(|e| format!("{program}: {e} (is it installed and on the PATH?)"))?;
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    Ok(text.lines().next().unwrap_or("").trim().to_string())
}

impl Env {
    /// Finds the tools and returns their versions, one line each.
    pub fn new() -> Result<(Self, Vec<String>)> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf();
        let out = root.join("target").join("xtask");
        let gcc_prefix = match env::var("CROSS_COMPILER_PREFIX") {
            Ok(p) => p,
            Err(_) => ["riscv64-elf-", "riscv64-unknown-elf-"]
                .into_iter()
                .find(|p| tool_version(&format!("{p}gcc"), "--version").is_ok())
                .ok_or("no RISC-V GCC: riscv64-elf-gcc or riscv64-unknown-elf-gcc, or set CROSS_COMPILER_PREFIX")?
                .to_string(),
        };
        let mut versions = Vec::new();
        for (program, arg) in [
            ("git", "--version"),
            ("cmake", "--version"),
            ("ninja", "--version"),
            ("dtc", "--version"),
            ("uv", "--version"),
            (&format!("{gcc_prefix}gcc") as &str, "--version"),
            (&format!("{gcc_prefix}ld") as &str, "--version"),
            ("qemu-system-riscv64", "--version"),
            ("rustc", "--version"),
        ] {
            versions.push(format!("{program}: {}", tool_version(program, arg)?));
        }
        let venv = out.join("sel4-python");
        let mut path = OsString::from(venv.join("bin"));
        path.push(":");
        path.push(env::var_os("PATH").unwrap_or_default());
        Ok((
            Self {
                root,
                out,
                gcc_prefix,
                path,
            },
            versions,
        ))
    }

    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut c = Command::new(program);
        c.env("PATH", &self.path).current_dir(&self.root);
        c
    }

    /// QEMU's kernels' folders are in `target/xtask/`, and the board's in `target/xtask/star64/`.
    fn kernel_dir(&self, kernel: Kernel, machine: Machine) -> PathBuf {
        match machine {
            Machine::Virt => self.out.join(kernel.name()),
            Machine::Star64 => self.out.join(machine.platform()).join(kernel.name()),
        }
    }
}

fn run(command: &mut Command) -> Result<()> {
    eprintln!("xtask: {command:?}");
    let status = command.status().map_err(|e| format!("{command:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command:?}: {status}"))
    }
}

/// Fetches one commit of a repository into `dir`, makes the build's `changes` to it, and checks
/// that it is the commit, changed by those alone. The files the build changes are written each
/// time; a checkout changed in any other file is refused ([`is_clean_checkout`]).
fn fetch(env: &Env, repo: &str, commit: &str, dir: &Path, changes: Changes) -> Result<()> {
    let git = || env.command("git");
    let at = dir.join(".git").is_dir() && head(&git, dir).as_deref() == Some(commit);
    if !at {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        run(git().arg("-C").arg(dir).arg("init").arg("--quiet"))?;
        run(git()
            .arg("-C")
            .arg(dir)
            .args(["fetch", "--quiet", "--depth", "1", repo, commit]))?;
        run(git()
            .arg("-C")
            .arg(dir)
            .args(["checkout", "--quiet", "--detach", "FETCH_HEAD"]))
        .map_err(|e| {
            format!(
                "{e}\n{}: could not check out {commit}, as when an earlier build changed a file \
                 the commit changes too; delete the folder to fetch it again",
                dir.display()
            )
        })?;
    }
    let at_commit = |path: &str| {
        git_output(&git, dir, &["show", &format!("{commit}:{path}")])
            .ok_or(format!("{}: no {path} at {commit}", dir.display()))
    };
    let changes = changes(&at_commit)?;
    // As fetched, or changed only in the files the build changes (by an earlier build, with an
    // earlier change of ours): make the changes.
    let status = git_output(&git, dir, &STATUS).unwrap_or_default();
    let ours = |line: &str| changes.iter().any(|&(path, _)| line.get(3..) == Some(path));
    if status.lines().all(ours) {
        for (path, content) in &changes {
            let file = dir.join(path);
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            fs::write(&file, content).map_err(|e| format!("{}: {e}", file.display()))?;
        }
    }
    if is_clean_checkout(&git, dir, commit, &changes)? {
        Ok(())
    } else {
        Err(format!(
            "{}: not at {commit} after fetching it",
            dir.display()
        ))
    }
}

/// What git prints, as it prints it, if it succeeds.
fn git_output(git: &dyn Fn() -> Command, dir: &Path, args: &[&str]) -> Option<String> {
    git()
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// The commit `dir` is checked out at.
fn head(git: &dyn Fn() -> Command, dir: &Path) -> Option<String> {
    git_output(git, dir, &["rev-parse", "HEAD"]).map(|out| out.trim().to_string())
}

/// Every file changed or added, whatever the user's git settings say (`status.showUntrackedFiles`,
/// a global `core.excludesFile`); not those the checkout's own `.gitignore` or its
/// `.git/info/exclude` lists, nor a change to a file marked `skip-worktree` or `assume-unchanged`.
/// So it finds edits made by hand, not edits hidden from git on purpose.
const STATUS: [&str; 5] = [
    "-c",
    "core.excludesFile=",
    "status",
    "--porcelain",
    "--untracked-files=all",
];

/// Whether `dir` is a checkout of `commit` with nothing changed but `changes`, each file holding
/// exactly what it is to hold. Not a checkout, or another commit: false, and [`fetch`] fetches.
/// That commit changed otherwise (a file changed or added that `changes` doesn't name, one it
/// names holding anything else, or missing): an error, so a build never runs on sources edited
/// by hand, and a fetch never overwrites the edits, but to the files `changes` names.
fn is_clean_checkout(
    git: &dyn Fn() -> Command,
    dir: &Path,
    commit: &str,
    changes: &[(&str, String)],
) -> Result<bool> {
    if head(git, dir).as_deref() != Some(commit) {
        return Ok(false);
    }
    let status =
        git_output(git, dir, &STATUS).ok_or(format!("{}: git status failed", dir.display()))?;
    let listed: BTreeSet<&str> = status.lines().map(|l| l.get(3..).unwrap_or(l)).collect();
    let named: BTreeSet<&str> = changes.iter().map(|&(path, _)| path).collect();
    let as_changed = changes.iter().all(|(path, content)| {
        fs::read(dir.join(path)).ok().as_deref() == Some(content.as_bytes())
    });
    if listed == named && as_changed {
        Ok(true)
    } else {
        Err(format!(
            "{}: {commit}, changed other than by the build ({:?}); restore it, or delete the folder to fetch it again:\n{status}",
            dir.display(),
            named,
        ))
    }
}

fn sel4_src(env: &Env) -> PathBuf {
    env.out.join("src").join("seL4")
}

fn rust_sel4_src(env: &Env) -> PathBuf {
    env.out.join("src").join("rust-sel4")
}

/// seL4's build tools' Python packages, from sel4-python/'s lock.
fn python(env: &Env) -> Result<()> {
    run(env
        .command("uv")
        .args(["sync", "--locked", "--quiet", "--project", "sel4-python"])
        .env("UV_PROJECT_ENVIRONMENT", env.out.join("sel4-python")))
}

fn read_text(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Builds seL4 from the settings file `settings`, a path in its tree, and `options`, in `dir`, and
/// installs it there; returns where (its `SEL4_PREFIX`), and the configuration it generated.
fn install_sel4(
    env: &Env,
    settings: &str,
    options: &[String],
    dir: &Path,
) -> Result<(PathBuf, Value)> {
    let src = sel4_src(env);
    let build = dir.join("kernel-build");
    let install = dir.join("kernel");
    run(env
        .command("cmake")
        .args(["-G", "Ninja", "-S"])
        .arg(&src)
        .arg("-B")
        .arg(&build)
        .arg("-C")
        .arg(src.join(settings))
        .arg(format!(
            "-DCMAKE_TOOLCHAIN_FILE={}",
            src.join("gcc.cmake").display()
        ))
        .arg(format!("-DCROSS_COMPILER_PREFIX={}", env.gcc_prefix))
        .arg(format!("-DCMAKE_INSTALL_PREFIX={}", install.display()))
        .args(options))?;
    run(env.command("ninja").arg("-C").arg(&build).arg("install"))?;
    let config_file = install.join("libsel4/include/kernel/gen_config.json");
    let config = serde_json::from_str(&read_text(&config_file)?)
        .map_err(|e| format!("{}: {e}", config_file.display()))?;
    Ok((install, config))
}

/// Builds `machine`'s `kernel` with the options checked, and installs it; returns where.
fn build_kernel(env: &Env, kernel: Kernel, machine: Machine) -> Result<PathBuf> {
    let src = sel4_src(env);
    check_include(&read_text(&src.join(VERIFIED_INCLUDE))?, kernel)?;
    let dir = env.kernel_dir(kernel, machine);
    let options = kernel.cmake_options(machine);
    let (install, config) = install_sel4(env, VERIFIED_INCLUDE, &options, &dir)?;
    check_config(&config, kernel, machine)?;
    // Where step 1's description aims partition b's reads.
    check_kernel_windows(
        &read_text(&src.join(KERNEL_LAYOUT_HEADER))?,
        &read_text(&dir.join("kernel-build").join(KERNEL_DEVICES_HEADER))?,
        machine.places(),
    )?;
    if machine == Machine::Star64 {
        check_star64_config(&read_text(&src.join(STAR64_CONFIG))?)?;
        check_board_ram(&regions(&dir)?.0)?;
    }
    Ok(install)
}

/// The RAM and the device memory the kernel built in `dir` names, as seL4's build lists them.
fn regions(dir: &Path) -> Result<(Ranges, Ranges)> {
    tentzhen_system::platform::regions(&read_text(&dir.join("kernel/support/platform_gen.json"))?)
}

/// The header, in seL4's sources, that sets where its windows onto memory are on 64-bit RISC-V.
const KERNEL_LAYOUT_HEADER: &str = "include/arch/riscv/arch/64/mode/hardware.h";

/// The header a kernel's build generates with the physical address its image is at.
const KERNEL_DEVICES_HEADER: &str = "gen_headers/plat/machine/devices_gen.h";

/// Checks the kernel windows step 1's description aims partition b's reads at against where the
/// kernel puts them: [`tentzhen_system::KERNEL_WINDOW`] at `PPTR_BASE`, mapping physical
/// `PADDR_BASE`, 0; [`tentzhen_system::KERNEL_IMAGE_WINDOW`] at `PPTR_TOP`; and
/// [`Places::kernel_image_gib`] of `places`, the gigabyte that window maps, at the kernel image's
/// physical address, `PHYS_BASE_RAW`, rounded down to a gigabyte, as `map_kernel_window` rounds it
/// (`src/arch/riscv/kernel/vspace.c`). `hardware_h` is [`KERNEL_LAYOUT_HEADER`], and
/// `devices_gen_h` the build's [`KERNEL_DEVICES_HEADER`].
pub fn check_kernel_windows(hardware_h: &str, devices_gen_h: &str, places: &Places) -> Result<()> {
    let define = |text: &str, file: &str, name: &str| -> Result<u64> {
        let found: Vec<u64> = text
            .lines()
            .filter_map(|line| {
                let rest = line.trim().strip_prefix("#define ")?.strip_prefix(name)?;
                let value = rest.strip_prefix(char::is_whitespace)?.trim();
                let value = value
                    .strip_prefix("UL_CONST(")
                    .and_then(|v| v.strip_suffix(')'))
                    .unwrap_or(value);
                u64::from_str_radix(value.strip_prefix("0x")?, 16).ok()
            })
            .collect();
        match found[..] {
            [value] => Ok(value),
            _ => Err(format!(
                "{file} defines {name} as a number {} times, not once",
                found.len()
            )),
        }
    };
    let gib = define(devices_gen_h, "devices_gen.h", "PHYS_BASE_RAW")? & !((1 << 30) - 1);
    let wrong: Vec<String> = [
        (
            "KERNEL_WINDOW",
            tentzhen_system::KERNEL_WINDOW,
            "PPTR_BASE",
            define(hardware_h, "hardware.h", "PPTR_BASE")?,
        ),
        (
            "the physical address KERNEL_WINDOW maps",
            0,
            "PADDR_BASE",
            define(hardware_h, "hardware.h", "PADDR_BASE")?,
        ),
        (
            "KERNEL_IMAGE_WINDOW",
            tentzhen_system::KERNEL_IMAGE_WINDOW,
            "PPTR_TOP",
            define(hardware_h, "hardware.h", "PPTR_TOP")?,
        ),
        (
            "the gigabyte of the kernel's image",
            places.kernel_image_gib,
            "PHYS_BASE_RAW rounded down to a gigabyte",
            gib,
        ),
    ]
    .into_iter()
    .filter(|(_, ours, _, kernels)| ours != kernels)
    .map(|(name, ours, what, kernels)| format!("{name} is {ours:#x}, and {what} {kernels:#x}"))
    .collect();
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the kernel's windows aren't where the description aims b's reads: {}",
            wrong.join("; ")
        ))
    }
}

/// The flags that build core for a target with no standard library.
const BUILD_STD: [&str; 4] = [
    "-Zbuild-std=core,alloc,compiler_builtins",
    "-Zbuild-std-features=compiler-builtins-mem",
    "-Zunstable-options",
    "--locked",
];

/// rust-sel4's host tools, which don't depend on the kernel.
fn host_tools(env: &Env) -> Result<PathBuf> {
    let root = env.out.join("rust-sel4-host");
    for krate in [
        "crates/sel4-kernel-loader/add-payload",
        "crates/sel4-capdl-initializer/add-spec",
    ] {
        run(env
            .command("cargo")
            .args(["install", "--locked", "--quiet", "--path"])
            .arg(rust_sel4_src(env).join(krate))
            .arg("--root")
            .arg(&root)
            .arg("--target-dir")
            .arg(env.out.join("rust-sel4-host-build")))?;
    }
    Ok(root.join("bin"))
}

/// One of rust-sel4's programs that runs on seL4, built in the kernel's folder `dir` against `sel4`
/// (its `SEL4_PREFIX`).
fn on_sel4(env: &Env, dir: &Path, sel4: &Path, krate: &str, target: &str) -> Result<PathBuf> {
    let root = dir.join("rust-sel4");
    let name = krate.rsplit('/').next().unwrap();
    run(env
        .command("cargo")
        .arg("install")
        .args(BUILD_STD)
        .args(["--quiet", "--force", "--target", target, "--path"])
        .arg(rust_sel4_src(env).join(krate))
        .arg("--root")
        .arg(&root)
        .arg("--target-dir")
        .arg(dir.join("rust-sel4-build"))
        .env("SEL4_PREFIX", sel4)
        .env(
            "RUST_TARGET_PATH",
            rust_sel4_src(env).join("support/targets"),
        )
        .env("RUSTFLAGS", "-Zunstable-options")
        .env("CC", format!("{}gcc", env.gcc_prefix)))?;
    ["", ".elf"]
        .iter()
        .map(|suffix| root.join("bin").join(format!("{name}{suffix}")))
        .find(|p| p.is_file())
        .ok_or_else(|| format!("{name}: not installed under {}", root.display()))
}

fn partition(env: &Env, dir: &Path, sel4: &Path, name: &str) -> Result<PathBuf> {
    let target_dir = dir.join("partition-build");
    run(env
        .command("cargo")
        .arg("build")
        .args(BUILD_STD)
        .args([
            "--quiet",
            "--release",
            "--target",
            "riscv64imac-sel4",
            "-p",
            name,
        ])
        .arg("--target-dir")
        .arg(&target_dir)
        .env("SEL4_PREFIX", sel4)
        .env(
            "RUST_TARGET_PATH",
            rust_sel4_src(env).join("support/targets"),
        )
        .env("RUSTFLAGS", "-Zunstable-options"))?;
    Ok(target_dir.join(format!("riscv64imac-sel4/release/{name}.elf")))
}

/// What a build leaves for a boot.
pub struct Built {
    pub image: PathBuf,
    /// Where the image is to be put, if it is the bytes memory is to hold ([`uimage::Flat`]) and not
    /// an ELF, which says so itself.
    pub at: Option<u64>,
    pub stub: PathBuf,
    pub dir: PathBuf,
    /// The reads its description has step 1's partition b's threads try ([`System::describe`]).
    pub probes: Vec<Probe>,
    /// The counters its description has step 1's partition b's threads try to read.
    pub counters: Vec<Counter>,
}

/// The platform the kernel built in `dir` is for, as seL4's build lists it under the kernel's
/// `support/` ([`Platform::read`]).
pub fn platform(dir: &Path) -> Result<Platform> {
    let support = dir.join("kernel/support");
    let read = |file: &str| {
        let path = support.join(file);
        fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let platform_gen = String::from_utf8(read("platform_gen.json")?)
        .map_err(|e| format!("platform_gen.json: {e}"))?;
    Platform::read(&platform_gen, &read("kernel.dtb")?)
}

/// Several builds at once would share the fetched sources and the host tools.
static BUILDING: Mutex<()> = Mutex::new(());

/// Builds `system`'s image for QEMU's `kernel`.
pub fn build(env: &Env, kernel: Kernel, system: System) -> Result<Built> {
    if !system.for_qemu() {
        return Err(format!("{} is built for the board alone", system.name()));
    }
    let _one_at_a_time = BUILDING.lock().unwrap_or_else(|e| e.into_inner());
    let (image, probes, counters) = assemble(env, kernel, Machine::Virt, system)?;
    let dir = system.dir(env, kernel, Machine::Virt);
    let entry = elf_entry(&fs::read(&image).map_err(|e| e.to_string())?)?;
    let stub = dir.join("stub.bin");
    fs::write(&stub, jump_stub(entry)).map_err(|e| e.to_string())?;
    Ok(Built {
        image,
        at: None,
        stub,
        dir,
        probes,
        counters,
    })
}

/// Builds `system`'s image for the board's `kernel`, seL4 for its Star64 platform, naming no RAM
/// past the first 4 GB; returns the folder it is in, where `image.elf` is the loader's and
/// `image.uimage` the same for U-Boot ([`uimage`]). A system that isn't run on `kernel` is
/// refused before anything is built ([`System::runs_on`]), and so is step 4's control, which
/// is run on QEMU alone. It loads nothing.
pub fn build_board(env: &Env, kernel: Kernel, system: System) -> Result<PathBuf> {
    if !system.for_the_board() {
        return Err(format!("{} is built for QEMU alone", system.name()));
    }
    if !system.runs_on(kernel) {
        return Err(format!(
            "{} isn't run on the {} kernel",
            system.name(),
            kernel.name()
        ));
    }
    let _one_at_a_time = BUILDING.lock().unwrap_or_else(|e| e.into_inner());
    let machine = Machine::Star64;
    let (path, _, _) = assemble(env, kernel, machine, system)?;
    let elf = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let flat = uimage::flatten(&Image::parse("image.elf", &elf)?, &elf)?;
    uimage::check_place(&flat, &regions(&env.kernel_dir(kernel, machine))?.0)?;
    let dir = system.dir(env, kernel, machine);
    let name = format!("{} on seL4", system.partition());
    let file = dir.join("image.uimage");
    fs::write(&file, uimage::uimage(&flat, &name)?)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(dir)
}

/// Builds `system`'s image for `machine`'s `kernel`, an ELF; returns where it is, and the reads its
/// description has step 1's partition b's threads try ([`Built`]).
fn assemble(
    env: &Env,
    kernel: Kernel,
    machine: Machine,
    system: System,
) -> Result<(PathBuf, Vec<Probe>, Vec<Counter>)> {
    let kernel_dir = env.kernel_dir(kernel, machine);
    fetch(env, SEL4_REPO, SEL4_COMMIT, &sel4_src(env), no_changes)?;
    fetch(
        env,
        RUST_SEL4_REPO,
        RUST_SEL4_COMMIT,
        &rust_sel4_src(env),
        rust_sel4_changes,
    )?;
    python(env)?;
    let sel4 = build_kernel(env, kernel, machine)?;
    let host = host_tools(env)?;
    let loader = on_sel4(
        env,
        &kernel_dir,
        &sel4,
        "crates/sel4-kernel-loader",
        "riscv64imac-unknown-none-elf",
    )?;
    let initializer = on_sel4(
        env,
        &kernel_dir,
        &sel4,
        "crates/sel4-capdl-initializer",
        "riscv64imac-sel4-minimal",
    )?;
    let elf_path = partition(env, &kernel_dir, &sel4, system.partition())?;

    let dir = system.dir(env, kernel, machine);
    let fill = dir.join("fill");
    fs::create_dir_all(&fill).map_err(|e| e.to_string())?;
    let file = format!("{}.elf", system.partition());
    let elf = fs::read(&elf_path).map_err(|e| format!("{}: {e}", elf_path.display()))?;
    fs::write(fill.join(&file), &elf).map_err(|e| e.to_string())?;
    let image = Image::parse(&file, &elf)?;
    let (spec, probes, counters) =
        system.describe(&image, &Sizes::new(kernel == Kernel::WithFpu), machine)?;
    // The description the initializer gets keeps to its system's policy, on the platform the
    // kernel is built for, or nothing is built.
    let policy = policy::load(system.policy(machine))?;
    policy::check(&spec, &policy, &platform(&kernel_dir)?).map_err(|e| format!("policy: {e}"))?;
    let spec_path = dir.join("spec.json");
    fs::write(&spec_path, tentzhen_system::to_json(&spec)).map_err(|e| e.to_string())?;

    let app = dir.join("app.elf");
    run(env
        .command(host.join("sel4-capdl-initializer-add-spec"))
        .arg("-e")
        .arg(&initializer)
        .arg("-f")
        .arg(&spec_path)
        .arg("-d")
        .arg(&fill)
        .arg("-o")
        .arg(&app)
        .args(["-n", "2"])
        .arg("--initializer-verbosity")
        .arg(kernel.initializer_verbosity().to_string()))?;
    let image_path = dir.join("image.elf");
    run(env
        .command(host.join("sel4-kernel-loader-add-payload"))
        .arg("--sel4-prefix")
        .arg(&sel4)
        .arg("--loader")
        .arg(&loader)
        .arg("--app")
        .arg(&app)
        .arg("-o")
        .arg(&image_path))?;
    Ok((image_path, probes, counters))
}

/// A 64-bit little-endian RISC-V ELF's entry point.
pub fn elf_entry(elf: &[u8]) -> Result<u64> {
    let ok = elf.len() >= 64
        && elf[..4] == *b"\x7fELF"
        && elf[4] == 2
        && elf[5] == 1
        && u16::from_le_bytes([elf[18], elf[19]]) == 243;
    if !ok {
        return Err("not a 64-bit little-endian RISC-V ELF".into());
    }
    Ok(u64::from_le_bytes(elf[24..32].try_into().unwrap()))
}

/// 24 bytes that jump to `entry`: `auipc t0, 0; ld t0, 16(t0); jr t0; nop`, then `entry`.
///
/// QEMU's `-kernel` hands OpenSBI the lowest address an ELF loads at, not its entry point
/// (`hw/riscv/boot.c`, "Use low address not ELF entry point", read at QEMU v9.0.0 and v11.1.3), and
/// the start of rust-sel4's loader image is its ELF header and read-only data, not code: OpenSBI
/// jumped there (2026-12-02). So QEMU loads the image with `-device loader` and gets this as its
/// kernel. On the board, U-Boot is to start the image itself (step 2).
pub fn jump_stub(entry: u64) -> [u8; 24] {
    let mut stub = [0u8; 24];
    for (i, word) in [0x0000_0297u32, 0x0102_b283, 0x0002_8067, 0x0000_0013]
        .iter()
        .enumerate()
    {
        stub[4 * i..4 * i + 4].copy_from_slice(&word.to_le_bytes());
    }
    stub[16..].copy_from_slice(&entry.to_le_bytes());
    stub
}

/// QEMU's arguments for a boot.
pub fn qemu_args(built: &Built) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "-machine",
        "virt",
        "-cpu",
        QEMU_CPU,
        "-smp",
        "1",
        "-m",
        &QEMU_MEMORY_MIB.to_string(),
        "-nographic",
        "-nic",
        "none",
        "-kernel",
    ]
    .iter()
    .map(OsString::from)
    .collect();
    args.push(built.stub.clone().into());
    args.push("-device".into());
    let mut loader = OsString::from("loader,file=");
    loader.push(&built.image);
    if let Some(at) = built.at {
        loader.push(format!(",addr={at:#x},force-raw=on"));
    }
    args.push(loader);
    args
}

/// Whether `line` is `want` whole, where each [`HEX`] in `want` stands for `0x` and one or more
/// hex digits. The digits run as far as they go, so a [`HEX`] is to be followed by what isn't one,
/// or end `want`.
pub fn line_is(line: &str, want: &str) -> bool {
    let mut parts = want.split(HEX);
    let Some(mut rest) = line.strip_prefix(parts.next().unwrap_or_default()) else {
        return false;
    };
    for part in parts {
        let Some(digits) = rest.strip_prefix("0x") else {
            return false;
        };
        let n = digits.bytes().take_while(u8::is_ascii_hexdigit).count();
        let Some(after) = digits[n..].strip_prefix(part).filter(|_| n > 0) else {
            return false;
        };
        rest = after;
    }
    rest.is_empty()
}

/// Checks that `expected` came, in order, each a whole line ([`line_is`]), and that no other line
/// has anything in `forbidden`: a line taken as an expected one may, which lets a run expect a
/// fault and forbid every other.
pub fn check_lines(
    lines: &[String],
    expected: &[impl AsRef<str>],
    forbidden: &[impl AsRef<str>],
) -> Result<()> {
    let mut want = expected.iter().map(AsRef::as_ref).peekable();
    let mut others = Vec::new();
    for line in lines {
        if want.peek().is_some_and(|w| line_is(line, w)) {
            want.next();
        } else {
            others.push(line);
        }
    }
    if let Some(bad) = others
        .iter()
        .find(|l| forbidden.iter().any(|f| l.contains(f.as_ref())))
    {
        return Err(format!("printed {bad:?}"));
    }
    match want.next() {
        None => Ok(()),
        Some(missing) => Err(format!("never printed {missing:?}, in order")),
    }
}

/// Boots the image on QEMU, reads its serial output until the last expected line and a second
/// after, or the timeout, and checks it. A forbidden line printed later than that second is not
/// seen. The log is kept as `qemu.log` beside the image.
pub fn boot(env: &Env, built: &Built, kernel: Kernel, system: System) -> Result<Vec<String>> {
    // Only for when to stop reading: [`System::check_run`] checks the run.
    let (expected, _) = system
        .markers(kernel, &built.probes, &built.counters)
        .ok_or(format!(
            "{} isn't run on the {} kernel",
            system.name(),
            kernel.name()
        ))?;
    let (lines, took) = qemu_lines(env, built, &[], expected.last().unwrap())?;
    let (image, elf) = partition_in(&built.dir, system)?;
    system
        .check_run(kernel, &built.probes, &built.counters, &lines, &image, &elf)
        .map_err(|e| {
            format!(
                "{e} (after {:.1} s; {})",
                took.as_secs_f64(),
                built.dir.join("qemu.log").display()
            )
        })?;
    Ok(lines)
}

/// Boots the image on QEMU, with `more` after its arguments ([`qemu_args`]), and reads its
/// serial output, each line without its end, until a line that is `last` ([`line_is`]) and a
/// second after, or the timeout. The log is kept as `qemu.log` beside the image. Gives the
/// lines, and how long it read them.
pub(crate) fn qemu_lines(
    env: &Env,
    built: &Built,
    more: &[&str],
    last: &str,
) -> Result<(Vec<String>, Duration)> {
    qemu_lines_until(env, built, more, |line| line_is(line, last))
}

/// [`qemu_lines`], reading until a line of which `last` says that it is the last, and a second
/// after, or the timeout.
pub(crate) fn qemu_lines_until(
    env: &Env,
    built: &Built,
    more: &[&str],
    mut last: impl FnMut(&str) -> bool,
) -> Result<(Vec<String>, Duration)> {
    let mut child = env
        .command("qemu-system-riscv64")
        .args(qemu_args(built))
        .args(more)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("qemu-system-riscv64: {e}"))?;
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).split(b'\n') {
            let Ok(line) = line else { break };
            let line = String::from_utf8_lossy(&line).trim_end().to_string();
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let start = Instant::now();
    let mut deadline = start + BOOT_TIMEOUT;
    let mut lines = Vec::new();
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(line) => {
                if last(&line) && deadline > Instant::now() + Duration::from_secs(1) {
                    deadline = Instant::now() + Duration::from_secs(1);
                }
                lines.push(line);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let log = built.dir.join("qemu.log");
    fs::write(&log, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    Ok((lines, start.elapsed()))
}

/// The partition's program `system`'s build in `dir` put in its image, and the file it was read from.
fn partition_in(dir: &Path, system: System) -> Result<(Image, Vec<u8>)> {
    let file = format!("{}.elf", system.partition());
    let path = dir.join("fill").join(&file);
    let elf = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((Image::parse(&file, &elf)?, elf))
}

/// The image a build for the board left in `dir`, which is to be a whole one ([`uimage::whole`]).
pub fn image_in(dir: &Path) -> Result<Vec<u8>> {
    let file = dir.join("image.uimage");
    let image = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    uimage::whole(&image).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(image)
}

/// What the board printed from the last time its U-Boot started an image, in `recording`, a
/// recording of its serial port: its lines after U-Boot's `Starting kernel ...`. What the board
/// printed before is its firmware's, some of whose lines hold words [`System::markers`] forbids
/// ("default" holds "fault").
pub fn since_started(recording: &[u8]) -> Result<Vec<String>> {
    let text = String::from_utf8_lossy(recording);
    let lines: Vec<String> = text.split('\n').map(|l| l.trim_end().to_string()).collect();
    let started = lines
        .iter()
        .rposition(|l| l == "Starting kernel ...")
        .ok_or("no image is started in the recording")?;
    Ok(lines[started + 1..].to_vec())
}

/// Holds the run of `system` on the board's `kernel` that `recording` holds ([`since_started`]) to
/// what a QEMU run is held to ([`System::check_run`]; step 3's, [`turns::recorded`]; step 4's,
/// [`exchange::recording_holds`], which reads no build), by the build
/// there is of it. That the board ran that build is for whoever loaded it to say.
pub fn check_recording(env: &Env, kernel: Kernel, system: System, recording: &[u8]) -> Result<()> {
    if system == System::Step3 {
        return turns::recorded(env, kernel, recording).map(|_| ());
    }
    if system == System::Step4 {
        return exchange::recording_holds(recording, kernel).map(|_| ());
    }
    let (image, elf) = partition_in(&system.dir(env, kernel, Machine::Star64), system)?;
    let sizes = Sizes::new(kernel == Kernel::WithFpu);
    let (_, probes, counters) = system.describe(&image, &sizes, Machine::Star64)?;
    let lines = since_started(recording)?;
    system.check_run(kernel, &probes, &counters, &lines, &image, &elf)
}

/// Builds `system`'s image for `kernel`, boots it and checks what it prints.
pub fn build_and_boot(kernel: Kernel, system: System) -> Result<Vec<String>> {
    if system.is_the_guard_s() {
        return Err(format!(
            "{}'s run is a conversation with its controller: guard::check",
            system.name()
        ));
    }
    if system.is_the_brain_s() {
        return Err(format!(
            "{}'s run is worked by keys: brain::check",
            system.name()
        ));
    }
    if system == System::Step3 {
        return Err("step3's run is held to its schedule: turns::check".into());
    }
    if system.shows().is_some() {
        return Err(format!(
            "{}'s run is held to what its clients are to say: exchange::check",
            system.name()
        ));
    }
    if !system.runs_on(kernel) {
        return Err(format!(
            "{} isn't run on the {} kernel",
            system.name(),
            kernel.name()
        ));
    }
    let (env, versions) = Env::new()?;
    for v in &versions {
        eprintln!("xtask: {v}");
    }
    let built = build(&env, kernel, system)?;
    fs::write(built.dir.join("versions.txt"), versions.join("\n") + "\n")
        .map_err(|e| e.to_string())?;
    boot(&env, &built, kernel, system)
}

#[cfg(test)]
mod tests;
