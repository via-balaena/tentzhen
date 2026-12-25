//! The board's firmware, built from source (`cargo xtask firmware`): OpenSBI at
//! [`OPENSBI_COMMIT`] and U-Boot at [`U_BOOT_COMMIT`] for the VisionFive 2, as the two files its
//! boot ROM's serial loader and U-Boot's first stage take (`doc/board/starfive/jh7110_common.rst`
//! in U-Boot): the first stage, `spl/u-boot-spl.bin.normal.out`, and the second, `u-boot.itb`,
//! which holds OpenSBI, U-Boot and the boards' device trees. It loads nothing.
//!
//! Why newer firmware: under the OpenSBI the board arrived with, a partition's read of `time`
//! returns, and under v1.8.1 it is stopped (`docs/riscv-computer.md`, "Step 2 has begun").
//!
//! One compiler and one linker make all of it: the RISC-V GCC the kernel is built with, and GNU
//! ld of [`BINUTILS`] for `riscv64-linux-gnu`, which this builds from its source archive
//! ([`linker`]). The linker that comes with that GCC, `riscv64-elf-ld`, makes no
//! position-independent executable, which OpenSBI and U-Boot each are; LLVM's lld makes them,
//! and put a section after `_end` in U-Boot's first stage, where it looks for its device tree,
//! so that a first stage linked by it printed nothing on the board
//! (`lab/records/2026-12-25-vf2-newer-firmware.toml`). [`tree_at`] holds every build to that.
//!
//! The build's time is fixed ([`SOURCE_DATE_EPOCH`]), and the files it makes are held to the
//! bytes recorded here ([`FIRST_STAGE_SHA256`], [`SECOND_STAGE_SHA256`]).

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use sha2::{Digest, Sha256};

use crate::{BUILDING, Env, Result, fetch, no_changes, run, tool_version};

pub const OPENSBI_REPO: &str = "https://github.com/riscv-software-src/opensbi";
/// OpenSBI v1.8.1, the version QEMU 11.1.3 bundles, which steps 0 and 1 run under on QEMU.
pub const OPENSBI_COMMIT: &str = "74434f255873d74e56cc50aa762d1caf24c099f8";
/// The version OpenSBI's banner is to give. Its build asks git for it (`git describe`), and the
/// one commit fetched has no tag to answer with, so the build is told: the tag that names
/// [`OPENSBI_COMMIT`] (`git ls-remote`, 2026-12-25). Untold, the banner says v1.8.
pub const OPENSBI_VERSION: &str = "v1.8.1";
pub const U_BOOT_REPO: &str = "https://github.com/u-boot/u-boot";
/// U-Boot v2026.10.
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

/// The time both builds stamp into what they make: U-Boot's commit's, 2026-10-05T21:35:33Z.
pub const SOURCE_DATE_EPOCH: u64 = 1_791_236_133;

/// What the build is to make, as it did on the Mac on 2026-12-25.
pub const FIRST_STAGE_SHA256: &str =
    "a33d6e12d7d3578b71512f5d3c8d3d5ffd9a857100cb02715e1015738e49112f";
pub const SECOND_STAGE_SHA256: &str =
    "b8a2a501c67c4d0757bdcc42fd607d66096e616d36a18a9b03e7ddbd5b345bf7";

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

/// The major version in the first line `make --version` prints, if it is GNU make's.
pub fn make_major(first_line: &str) -> Option<u32> {
    first_line
        .strip_prefix("GNU Make ")?
        .split('.')
        .next()?
        .parse()
        .ok()
}

/// GNU make 4 or later, which U-Boot's build needs: macOS's own `make` is 3.81.
fn make() -> Result<String> {
    ["gmake", "make"]
        .into_iter()
        .find(|m| {
            tool_version(m, "--version")
                .ok()
                .and_then(|v| make_major(&v))
                .is_some_and(|major| major >= 4)
        })
        .map(String::from)
        .ok_or_else(|| {
            "U-Boot's build needs GNU make 4 or later, as gmake or make (on macOS: brew install make)"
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

/// Whether a device tree starts at `offset` of `image` and ends within it. U-Boot's first stage
/// looks for its tree at its `_end`, and its build appends the tree to whatever the linker laid
/// out: a linker that puts a section after `_end` leaves the tree further on, and the first stage
/// then starts with no tree.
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
/// before it is unpacked. One already built under `target/xtask/tools/` is used as it is.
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
/// host programs (`-fcommon` for a variable its headers define in each, and
/// `-undefined dynamic_lookup` for its Python module).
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

/// Builds the firmware and holds it to this module's checks, the recorded bytes last.
pub fn build(env: &Env) -> Result<Firmware> {
    let (firmware, first, second) = build_unrecorded(env)?;
    recorded(&first, &second)?;
    Ok(firmware)
}

/// Builds the firmware, holds the first stage's device tree to its place and the second stage to
/// holding the OpenSBI built, and gives the two files' hashes.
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
    fetch(env, OPENSBI_REPO, OPENSBI_COMMIT, &opensbi_src, no_changes)?;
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
    let nm = String::from_utf8_lossy(&nm.stdout);
    let end = symbol(&nm, "_end")?
        .checked_sub(symbol(&nm, "_start")?)
        .ok_or("the first stage's _end is before its _start")?;
    tree_at(&read(&spl.join("u-boot-spl.bin"))?, end)
        .map_err(|e| format!("U-Boot's first stage, at its _end: {e}"))?;
    let second_stage = read(&firmware.second_stage)?;
    if !holds(&second_stage, &read(&firmware.opensbi)?) {
        return Err(format!(
            "{} does not hold the OpenSBI built here whole",
            firmware.second_stage.display()
        ));
    }
    let first = sha256(&read(&firmware.first_stage)?);
    Ok((firmware, first, sha256(&second_stage)))
}
