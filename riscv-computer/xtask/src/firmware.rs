//! The board's firmware, built from source (`cargo xtask firmware`): OpenSBI at
//! [`OPENSBI_COMMIT`], with one change of ours to a script of its build
//! ([`change_tables_script`]), and U-Boot at [`U_BOOT_COMMIT`] for the VisionFive 2, as the two
//! files its boot ROM's serial loader and U-Boot's first stage take
//! (`doc/board/starfive/jh7110_common.rst` in U-Boot): the first stage,
//! `spl/u-boot-spl.bin.normal.out`, and the second, `u-boot.itb`, which holds OpenSBI, U-Boot and
//! the boards' device trees. It loads nothing.
//!
//! Why newer firmware: under the OpenSBI the board arrived with, a partition's read of `time`
//! returns, and under v1.8.1 it is stopped (`docs/riscv-computer.md`, "Step 2 has begun").
//!
//! One compiler and one linker make the firmware's own code: the RISC-V GCC the kernel is built
//! with, and GNU ld of [`BINUTILS`] for `riscv64-linux-gnu`, which this builds from its source
//! archive ([`linker`]). That linker, and the programs U-Boot's build makes and runs to put its
//! files together, are compiled by the C compiler of the computer that builds (on the Mac,
//! Apple's clang). The linker that comes with that GCC, `riscv64-elf-ld`, makes no
//! position-independent executable, which OpenSBI and U-Boot each are. LLVM's lld makes them,
//! and put a section after the end of U-Boot's first stage's image, where the first stage looks
//! for its device tree (`_image_binary_end`: `lib/fdtdec.c`, with `SPL_SEPARATE_BSS`). A first
//! stage linked so printed nothing on the board, and one linked by GNU ld from the same objects,
//! with the tree there, ran (`lab/records/2026-12-25-vf2-newer-firmware.toml`); that the tree's
//! place is why was not isolated. [`tree_at`] holds every build to the tree's place.
//!
//! The time U-Boot's build stamps is fixed ([`SOURCE_DATE_EPOCH`]), and the files the build
//! makes are held to the bytes recorded here ([`FIRST_STAGE_SHA256`], [`SECOND_STAGE_SHA256`]).
//! Before [`change_tables_script`] the Mac and the Quality Gate's Linux runner made the same
//! first stage and two second stages (run 51817535248, 2026-12-25). [`tree_lines`] showed the
//! part that differed, OpenSBI (run 51822759708), and says which if two builds differ again.
//! With the change the runner made the recorded bytes (run 51833630064).
//!
//! The two builds are given this process's environment whole, and their makefiles read more of
//! it than is set here (OpenSBI's `BUILD_INFO` and `REPRODUCIBLE`, U-Boot's `KCFLAGS`, among
//! others). What each does to the files was not tried: the recorded bytes are what refuses a
//! build they changed.

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use sha2::{Digest, Sha256};

use crate::{BUILDING, Env, Result, fetch, no_changes, run, tool_version};

/// OpenSBI's script that writes its tables: of the drivers it tries on a device tree, of the SBI
/// extensions it answers, and of the boards it has code for.
pub const OPENSBI_TABLES_PATH: &str = "scripts/carray.sh";

/// OpenSBI's `scripts/carray.sh` with each table written in the order its makefile lists the
/// entries. As OpenSBI has it, an awk loop, `for (v in VAR_LIST)`, writes them in the order awk
/// walks an array, which awk leaves to each awk. macOS's gives the second entry to the last and
/// then the first, for a list of 2 to 17, the longest here (seen on the Mac, awk 20200816; no
/// test holds it). The Mac's build and the Quality Gate's made two OpenSBIs of one length (runs
/// 51817535248 and 51822759708), and with this change the Mac builds the bytes the gate had
/// built, and the gate builds them still (run 51833630064): the test that builds holds both.
/// `split` gives the number of entries, and the two loops that write a table count to it. A
/// third loop like them, which prints to the error stream when `CARRAY_DEBUG` is set, is left.
/// Refuses a file in which either place is not found as often as that.
pub fn change_tables_script(source: &str) -> Result<String> {
    let places = [
        (
            "      split(VARLIST,VAR_LIST,\" \")\n",
            "      VAR_COUNT = split(VARLIST,VAR_LIST,\" \")\n",
            1,
        ),
        (
            "    for (v in VAR_LIST) {\n",
            "    for (v = 1; v <= VAR_COUNT; v++) {\n",
            2,
        ),
    ];
    let mut changed = source.to_string();
    for (at, to, times) in places {
        let found = source.matches(at).count();
        if found != times {
            return Err(format!(
                "{OPENSBI_TABLES_PATH}: {at:?} found {found} times, not {times}"
            ));
        }
        changed = changed.replace(at, to);
    }
    Ok(changed)
}

/// OpenSBI's: our change to the script that writes its tables.
fn opensbi_changes(
    at_commit: &dyn Fn(&str) -> Result<String>,
) -> Result<Vec<(&'static str, String)>> {
    Ok(vec![(
        OPENSBI_TABLES_PATH,
        change_tables_script(&at_commit(OPENSBI_TABLES_PATH)?)?,
    )])
}

pub const OPENSBI_REPO: &str = "https://github.com/riscv-software-src/opensbi";
/// OpenSBI v1.8.1, the version QEMU 11.1.3 bundles, which steps 0 and 1 run under on QEMU.
pub const OPENSBI_COMMIT: &str = "74434f255873d74e56cc50aa762d1caf24c099f8";
/// The version OpenSBI's banner is to give. Its build asks git for it (`git describe`), and the
/// one commit fetched has no tag to answer with, so the build is told: the tag that names
/// [`OPENSBI_COMMIT`] (`git ls-remote`, 2026-12-25). Untold, the banner says v1.8.
pub const OPENSBI_VERSION: &str = "v1.8.1";
pub const U_BOOT_REPO: &str = "https://github.com/u-boot/u-boot";
/// U-Boot v2026.10. Its banner says `2026.10-g5508406582f6`: the one commit fetched has no tag,
/// so its build names the commit too.
pub const U_BOOT_COMMIT: &str = "5508406582f6f7120dce0c4b3059819a41788db2";
/// U-Boot's configuration for the board.
pub const U_BOOT_CONFIG: &str = "starfive_visionfive2_defconfig";
/// The options changed in it, each to a value, or to off:
///
/// - `SPL_OPENSBI_SCRATCH_OPTIONS`: U-Boot gives OpenSBI 0x1 here, which is OpenSBI's
///   `SBI_SCRATCH_NO_BOOT_PRINTS`. With 0x0 OpenSBI prints its banner, which names its version
///   and the hart it starts on.
/// - `TOOLS_MKEFICAPSULE`: a program for the build's own computer, which no file made here
///   needs, and which needs GnuTLS there.
pub const U_BOOT_OPTIONS: [(&str, Option<&str>); 2] = [
    ("SPL_OPENSBI_SCRATCH_OPTIONS", Some("0x0")),
    ("TOOLS_MKEFICAPSULE", None),
];

/// The linker's source: the archive the Quality Gate builds `riscv64-elf-ld` from.
pub const BINUTILS: &str = "binutils-2.47";
/// Where the archive is, tried in this order; whichever answers, its hash is checked.
pub const BINUTILS_URLS: [&str; 2] = [
    "https://ftp.gnu.org/gnu/binutils/binutils-2.47.tar.xz",
    "https://ftpmirror.gnu.org/gnu/binutils/binutils-2.47.tar.xz",
];
pub const BINUTILS_SHA256: &str =
    "154ab23b60070e8f27013c22977f1129425d67d1e8acd6e13010e617811e4cff";

/// The time U-Boot's build stamps into what it makes: its commit's, 2026-10-05T21:35:33Z.
/// OpenSBI's build is given it too, and reads it only when told `BUILD_INFO=y` (its `Makefile`),
/// which this does not tell it.
pub const SOURCE_DATE_EPOCH: u64 = 1_791_236_133;

/// What the build is to make, as it did on the Mac on 2026-12-25. The second stage is also what
/// the Quality Gate's Linux runner made before [`change_tables_script`] (run 51817535248) and
/// with it (run 51833630064). It is not the second stage that ran on the board that day,
/// b8a2a501, which the Mac made before that change
/// (`lab/records/2026-12-25-vf2-build-tool-firmware.toml`). These two ran on it once since
/// (`lab/records/2026-12-26-vf2-recorded-firmware.toml`).
pub const FIRST_STAGE_SHA256: &str =
    "a33d6e12d7d3578b71512f5d3c8d3d5ffd9a857100cb02715e1015738e49112f";
pub const SECOND_STAGE_SHA256: &str =
    "564c78df8a0b1104e3f3f38c225b18e295cd3a9d37edcb1d511a6053d005e1bf";

/// Given to GCC as `-wrapper`: runs the linker in `TENTZHEN_PIE_LD` where GCC's driver would run
/// its own (`board-firmware/ld-wrapper.sh`).
pub const LD_WRAPPER: &str = include_str!("../../board-firmware/ld-wrapper.sh");

/// The two files, and the OpenSBI the second holds.
pub struct Firmware {
    pub first_stage: PathBuf,
    pub second_stage: PathBuf,
    pub opensbi: PathBuf,
}

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether the first line `make --version` prints is GNU make's, at version 4 or later.
pub fn is_gnu_make_4(first_line: &str) -> bool {
    first_line
        .strip_prefix("GNU Make ")
        .and_then(|version| version.split('.').next()?.parse::<u32>().ok())
        .is_some_and(|major| major >= 4)
}

/// GNU make 4 or later, `gmake` before `make`: what the two builds were made with, 4.4.1 on the
/// Mac. macOS's own `make` is 3.81, which was not tried on them.
fn make() -> Result<String> {
    ["gmake", "make"]
        .into_iter()
        .find(|m| tool_version(m, "--version").is_ok_and(|v| is_gnu_make_4(&v)))
        .map(String::from)
        .ok_or_else(|| {
            "the firmware's builds are run with GNU make 4 or later, as gmake or make: none found"
                .to_string()
        })
}

/// The address of `name` in what `nm` prints of a program.
pub fn symbol(nm: &str, name: &str) -> Result<u64> {
    nm.lines()
        .find_map(|line| {
            let mut words = line.split_whitespace();
            let (address, _kind, symbol) = (words.next()?, words.next()?, words.next()?);
            (symbol == name)
                .then(|| u64::from_str_radix(address, 16).ok())
                .flatten()
        })
        .ok_or(format!("no symbol {name}"))
}

/// A flattened device tree's first four bytes.
const TREE_MAGIC: [u8; 4] = [0xd0, 0x0d, 0xfe, 0xed];

/// A flattened device tree's header, in bytes.
const TREE_HEADER: usize = 40;

/// Whether a device tree starts at `offset` of `image` and ends within it. U-Boot's first stage
/// looks for its tree at its `_image_binary_end`, and its build appends the tree to whatever the
/// linker laid out: a linker that puts a section after that symbol leaves the tree further on,
/// where the first stage does not look.
pub fn tree_at(image: &[u8], offset: u64) -> Result<()> {
    let at = usize::try_from(offset).map_err(|_| format!("offset {offset:#x} is too large"))?;
    let header = at
        .checked_add(8)
        .and_then(|end| image.get(at..end))
        .ok_or(format!(
            "no device tree at {offset:#x}: the image is {:#x} bytes",
            image.len()
        ))?;
    if header[..4] != TREE_MAGIC {
        let found = image
            .windows(4)
            .position(|w| w == TREE_MAGIC)
            .map_or("none in the image".to_string(), |p| {
                format!("one starts at {p:#x}")
            });
        return Err(format!("no device tree at {offset:#x}: {found}"));
    }
    let size = u32::from_be_bytes(header[4..8].try_into().unwrap()) as usize;
    if size < TREE_HEADER {
        return Err(format!(
            "the device tree at {offset:#x} says it is {size:#x} bytes, less than its header"
        ));
    }
    if at.checked_add(size).is_none_or(|end| end > image.len()) {
        return Err(format!(
            "the device tree at {offset:#x} says it is {size:#x} bytes, past the image's {:#x}",
            image.len()
        ));
    }
    Ok(())
}

/// Whether U-Boot's configuration, as its build wrote it, has `name` at `value`, or off.
pub fn option_is(config: &str, name: &str, value: Option<&str>) -> bool {
    let set = config.lines().find_map(|line| {
        line.strip_prefix("CONFIG_")?
            .strip_prefix(name)?
            .strip_prefix('=')
    });
    set == value
}

/// Whether `whole` holds `part`, every byte of it in one piece.
pub fn holds(whole: &[u8], part: &[u8]) -> bool {
    !part.is_empty() && whole.windows(part.len()).any(|w| w == part)
}

/// One line for each property of a flattened device tree, which the second stage is: its node,
/// its name, and its value, or for a value of more than 32 bytes its length and hash. Held
/// beside another build's lines, they say which part of the second stage that build made
/// otherwise: U-Boot, OpenSBI, one of the boards' device trees, or what is written about them.
/// Refuses what stops short, and a tree whose nodes do not nest under one root.
pub fn tree_lines(tree: &[u8]) -> Result<Vec<String>> {
    let bytes = |at: usize, len: usize| {
        at.checked_add(len)
            .and_then(|end| tree.get(at..end))
            .ok_or(format!(
                "the device tree, {:#x} bytes, has no {len:#x} bytes at {at:#x}",
                tree.len()
            ))
    };
    let word = |at: usize| bytes(at, 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()) as usize);
    // A text ended by a zero, and how many bytes it is: a byte that is no UTF-8 is listed as
    // U+FFFD, which is three.
    let text = |at: usize| {
        let rest = tree.get(at..).unwrap_or_default();
        let end = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or(format!("the device tree has no text that ends at {at:#x}"))?;
        Ok::<_, String>((String::from_utf8_lossy(&rest[..end]).into_owned(), end))
    };
    if bytes(0, 4)? != TREE_MAGIC {
        return Err("the file does not start as a device tree".to_string());
    }
    let (mut at, strings) = (word(8)?, word(12)?);
    let mut path: Vec<String> = Vec::new();
    let mut rooted = false;
    let mut lines = Vec::new();
    loop {
        let token_at = at;
        let token = word(at)?;
        at += 4;
        match token {
            // A node begins: its name, ended by a zero and padded to four bytes.
            1 => {
                if path.is_empty() && rooted {
                    return Err(format!(
                        "the device tree begins a second root at {token_at:#x}"
                    ));
                }
                rooted = true;
                let (name, len) = text(at)?;
                at = (at + len + 4) & !3;
                path.push(name);
            }
            // A node ends.
            2 => {
                path.pop().ok_or(format!(
                    "the device tree ends a node at {token_at:#x} with none open"
                ))?;
            }
            // A property: its length, where its name is among the strings, and its value.
            3 => {
                if path.is_empty() {
                    return Err(format!(
                        "the device tree has a property at {token_at:#x} in no node"
                    ));
                }
                let len = word(at)?;
                let (name, _) = text(strings + word(at + 4)?)?;
                let value = bytes(at + 8, len)?;
                at = (at + 8 + len + 3) & !3;
                let node = match path.join("/") {
                    root if root.is_empty() => "/".to_string(),
                    node => node,
                };
                lines.push(if len > 32 {
                    format!("{node} {name}: {len} bytes, sha256 {}", sha256(value))
                } else {
                    let hex: String = value.iter().map(|b| format!("{b:02x}")).collect();
                    format!("{node} {name}: {hex}")
                });
            }
            4 => {}
            9 if path.is_empty() => return Ok(lines),
            9 => {
                return Err(format!(
                    "the device tree ends at {token_at:#x} with a node open"
                ));
            }
            other => {
                return Err(format!(
                    "the device tree has {other:#x} at {token_at:#x}, which starts nothing"
                ));
            }
        }
    }
}

/// Whether the two files' hashes are the recorded ones.
pub fn recorded(first_stage: &str, second_stage: &str) -> Result<()> {
    if first_stage == FIRST_STAGE_SHA256 && second_stage == SECOND_STAGE_SHA256 {
        Ok(())
    } else {
        Err(format!(
            "the build made other bytes than the recorded ones:\n  first stage  {first_stage}, \
             recorded {FIRST_STAGE_SHA256}\n  second stage {second_stage}, recorded \
             {SECOND_STAGE_SHA256}"
        ))
    }
}

fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Runs a build whose every line goes to `log`, and gives the log's last lines if it fails.
fn run_logged(command: &mut Command, log: &Path) -> Result<()> {
    eprintln!("xtask: {command:?} > {}", log.display());
    let file = fs::File::create(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let errors = file
        .try_clone()
        .map_err(|e| format!("{}: {e}", log.display()))?;
    let status = command
        .stdout(file)
        .stderr(errors)
        .status()
        .map_err(|e| format!("{command:?}: {e}"))?;
    if status.success() {
        return Ok(());
    }
    let text = fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let tail = lines[lines.len().saturating_sub(30)..].join("\n");
    Err(format!(
        "{command:?}: {status}; the end of {}:\n{tail}",
        log.display()
    ))
}

fn jobs() -> String {
    let n = thread::available_parallelism().map_or(1, |n| n.get());
    format!("-j{n}")
}

/// GNU ld for `riscv64-linux-gnu`, built from [`BINUTILS`]'s archive, whose hash is checked
/// before it is unpacked, with the computer's own `make`, whatever it is. One already built
/// under `target/xtask/tools/` is used as it is.
fn linker(env: &Env) -> Result<PathBuf> {
    let dir = env
        .out
        .join("tools")
        .join(format!("{BINUTILS}-riscv64-linux-gnu"));
    let ld = dir.join("bin").join("riscv64-linux-gnu-ld");
    if ld.is_file() {
        return Ok(ld);
    }
    let src = env.out.join("src");
    fs::create_dir_all(&src).map_err(|e| format!("{}: {e}", src.display()))?;
    let archive = src.join(format!("{BINUTILS}.tar.xz"));
    let is_the_archive = |path: &Path| fs::read(path).is_ok_and(|b| sha256(&b) == BINUTILS_SHA256);
    for url in BINUTILS_URLS {
        if is_the_archive(&archive) {
            break;
        }
        let fetched = run(env
            .command("curl")
            .args(["-sSfL", "--connect-timeout", "30", "-o"])
            .arg(&archive)
            .arg(url));
        if let Err(e) = fetched {
            eprintln!("xtask: {e}");
        }
    }
    if !is_the_archive(&archive) {
        return Err(format!(
            "{}: its sha256 is not {BINUTILS_SHA256}",
            archive.display()
        ));
    }
    run(env
        .command("tar")
        .arg("xJf")
        .arg(&archive)
        .arg("-C")
        .arg(&src))?;
    let build = dir.join("build");
    fs::create_dir_all(&build).map_err(|e| format!("{}: {e}", build.display()))?;
    run(env
        .command(src.join(BINUTILS).join("configure"))
        .current_dir(&build)
        .arg("--target=riscv64-linux-gnu")
        .arg(format!("--prefix={}", dir.display()))
        .args([
            "--disable-nls",
            "--disable-gdb",
            "--disable-gprof",
            "--disable-gprofng",
            "--disable-gold",
            "--disable-binutils",
            "--disable-gas",
            "--disable-sim",
            "--disable-werror",
            "--quiet",
        ]))?;
    run_logged(
        env.command("make")
            .current_dir(&build)
            .args(["-s", "all-ld"])
            .arg(jobs()),
        &dir.join("build.log"),
    )?;
    run_logged(
        env.command("make")
            .current_dir(&build)
            .args(["-s", "install-ld"]),
        &dir.join("install.log"),
    )?;
    if ld.is_file() {
        Ok(ld)
    } else {
        Err(format!("{}: not there after building it", ld.display()))
    }
}

/// What U-Boot's build needs of the machine it runs on, beyond the tools on the PATH: its own
/// Python packages first on the PATH, and on macOS GNU's `touch` and `date`, which its build
/// calls once the time is fixed, OpenSSL 3's headers for its image tool, and two flags for its
/// host programs: `-fcommon`, without which Apple's linker refused two symbols it found in
/// both `tools/gpimage.o` and `tools/gpimage-common.o`, and `-undefined dynamic_lookup`, with
/// which its Python module linked (both on the Mac, 2026-12-25; what fails without the second
/// was not kept). The PATH is OpenSBI's build's too, so on macOS both builds find every tool
/// of Homebrew's coreutils before the system's own.
struct Host {
    path: OsString,
    cflags: Option<String>,
    ldflags: Option<String>,
}

fn host(env: &Env) -> Result<Host> {
    let mut path = OsString::from(env.out.join("firmware-python").join("bin"));
    let (mut cflags, mut ldflags) = (None, None);
    if cfg!(target_os = "macos") {
        let prefix = |formula: &str| -> Result<PathBuf> {
            let out = Command::new("brew")
                .args(["--prefix", formula])
                .output()
                .map_err(|e| format!("brew: {e}"))?;
            let dir = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
            if out.status.success() && dir.is_dir() {
                Ok(dir)
            } else {
                Err(format!(
                    "U-Boot's build on macOS needs Homebrew's {formula}"
                ))
            }
        };
        let openssl = prefix("openssl@3")?;
        path.push(":");
        path.push(prefix("coreutils")?.join("libexec").join("gnubin"));
        cflags = Some(format!("-fcommon -I{}", openssl.join("include").display()));
        ldflags = Some(format!(
            "-L{} -undefined dynamic_lookup",
            openssl.join("lib").display()
        ));
    }
    path.push(":");
    path.push(&env.path);
    Ok(Host {
        path,
        cflags,
        ldflags,
    })
}

/// Builds the firmware and holds it to this module's checks, the recorded bytes last. A build of
/// other bytes is refused with the second stage's parts, each with its hash.
pub fn build(env: &Env) -> Result<Firmware> {
    let (firmware, first, second) = build_unrecorded(env)?;
    recorded(&first, &second).map_err(|other| {
        let parts = read(&firmware.second_stage)
            .and_then(|file| tree_lines(&file))
            .map_or_else(|e| e, |lines| lines.join("\n  "));
        format!("{other}\nthe second stage built, part by part:\n  {parts}")
    })?;
    Ok(firmware)
}

/// Builds the firmware, holds the first stage's device tree to its place, the first stage to
/// holding the image that tree was checked in and the second stage to holding the OpenSBI
/// built, and gives the two files' hashes.
pub fn build_unrecorded(env: &Env) -> Result<(Firmware, String, String)> {
    let _one_at_a_time = BUILDING.lock().unwrap_or_else(|e| e.into_inner());
    let out = env.out.join("firmware");
    if out.to_string_lossy().contains(char::is_whitespace) {
        return Err(format!(
            "{}: the firmware's builds take no path with a space in it",
            out.display()
        ));
    }
    let make = make()?;
    run(env
        .command("uv")
        .args(["sync", "--locked", "--quiet", "--project", "board-firmware"])
        .env("UV_PROJECT_ENVIRONMENT", env.out.join("firmware-python")))?;
    let ld = linker(env)?;
    let opensbi_src = env.out.join("src").join("opensbi");
    let u_boot_src = env.out.join("src").join("u-boot");
    fetch(
        env,
        OPENSBI_REPO,
        OPENSBI_COMMIT,
        &opensbi_src,
        opensbi_changes,
    )?;
    fetch(env, U_BOOT_REPO, U_BOOT_COMMIT, &u_boot_src, no_changes)?;
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let wrapper = out.join("ld-wrapper.sh");
    fs::write(&wrapper, LD_WRAPPER)
        .and_then(|()| fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)))
        .map_err(|e| format!("{}: {e}", wrapper.display()))?;
    let host = host(env)?;
    let gcc = &env.gcc_prefix;
    let made = |source: &Path, into: &Path| {
        let mut c = Command::new(&make);
        c.arg("-s")
            .arg("-C")
            .arg(source)
            .arg(format!("O={}", into.display()))
            .arg(format!("CROSS_COMPILE={gcc}"))
            .arg(format!("LD={}", ld.display()))
            .env("PATH", &host.path)
            .env("SOURCE_DATE_EPOCH", SOURCE_DATE_EPOCH.to_string())
            .env("TENTZHEN_PIE_LD", &ld)
            .current_dir(&env.root);
        c
    };

    let opensbi_out = out.join("opensbi");
    run_logged(
        made(&opensbi_src, &opensbi_out)
            .arg("PLATFORM=generic")
            .arg(format!("OPENSBI_VERSION_GIT={OPENSBI_VERSION}"))
            .arg(format!("CC={gcc}gcc -wrapper {}", wrapper.display()))
            .arg(jobs()),
        &out.join("opensbi.log"),
    )?;
    let opensbi = opensbi_out
        .join("platform")
        .join("generic")
        .join("firmware")
        .join("fw_dynamic.bin");

    let u_boot_out = out.join("u-boot");
    let u_boot = |c: &mut Command| {
        if let Some(flags) = &host.cflags {
            c.arg(format!("HOSTCFLAGS={flags}"));
        }
        if let Some(flags) = &host.ldflags {
            c.arg(format!("HOSTLDFLAGS={flags}"));
        }
    };
    run_logged(
        made(&u_boot_src, &u_boot_out).arg(U_BOOT_CONFIG),
        &out.join("u-boot-config.log"),
    )?;
    let mut config = Command::new(u_boot_src.join("scripts").join("config"));
    config.arg("--file").arg(u_boot_out.join(".config"));
    for (name, value) in U_BOOT_OPTIONS {
        match value {
            Some(value) => config.args(["--set-val", name, value]),
            None => config.args(["--disable", name]),
        };
    }
    run(&mut config)?;
    run_logged(
        made(&u_boot_src, &u_boot_out).arg("olddefconfig"),
        &out.join("u-boot-config-2.log"),
    )?;
    let written = fs::read_to_string(u_boot_out.join(".config"))
        .map_err(|e| format!("U-Boot's .config: {e}"))?;
    for (name, value) in U_BOOT_OPTIONS {
        if !option_is(&written, name, value) {
            return Err(format!(
                "U-Boot's configuration did not keep {name} at {value:?}"
            ));
        }
    }
    let mut all = made(&u_boot_src, &u_boot_out);
    u_boot(&mut all);
    run_logged(
        all.arg(format!("OPENSBI={}", opensbi.display()))
            .arg(jobs()),
        &out.join("u-boot.log"),
    )?;

    let firmware = Firmware {
        first_stage: u_boot_out.join("spl").join("u-boot-spl.bin.normal.out"),
        second_stage: u_boot_out.join("u-boot.itb"),
        opensbi,
    };
    let spl = u_boot_out.join("spl");
    let nm = Command::new(format!("{gcc}nm"))
        .arg(spl.join("u-boot-spl"))
        .output()
        .map_err(|e| format!("{gcc}nm: {e}"))?;
    if !nm.status.success() {
        return Err(format!(
            "{gcc}nm: {}: {}",
            nm.status,
            String::from_utf8_lossy(&nm.stderr).trim()
        ));
    }
    let nm = String::from_utf8_lossy(&nm.stdout);
    let end = symbol(&nm, "_image_binary_end")?
        .checked_sub(symbol(&nm, "_start")?)
        .ok_or("the first stage's _image_binary_end is before its _start")?;
    // The image checked is U-Boot's, before its tool for this chip puts a header on it: the
    // first stage is to hold that image whole.
    let image = read(&spl.join("u-boot-spl.bin"))?;
    tree_at(&image, end)
        .map_err(|e| format!("U-Boot's first stage, at its _image_binary_end: {e}"))?;
    let first_stage = read(&firmware.first_stage)?;
    if !holds(&first_stage, &image) {
        return Err(format!(
            "{} does not hold the image whose device tree was checked",
            firmware.first_stage.display()
        ));
    }
    let second_stage = read(&firmware.second_stage)?;
    if !holds(&second_stage, &read(&firmware.opensbi)?) {
        return Err(format!(
            "{} does not hold the OpenSBI built here whole",
            firmware.second_stage.display()
        ));
    }
    Ok((firmware, sha256(&first_stage), sha256(&second_stage)))
}
