//! Boots Fedora's Cloud image seven times under QEMU, with UEFI firmware and a software TPM, and
//! writes each boot's PCRs and boot event log to `firmware/verifier/tests/qemu_boots.txt`:
//!
//! ```text
//! cargo run -p tentzhen-verifier --example qemu_boots -- <Fedora-Cloud-Base-Generic qcow2> \
//!     <an empty scratch directory> [<QEMU's share directory>]
//! ```
//!
//! Step 3's narrow slice (`docs/fab-security.md`, "Getting to v1.0"): whether a boot's entries for PCRs 0
//! to 9 are the same from one boot to the next, and whether Fedora's GRUB measures into PCRs 8 and
//! 9. It needs `qemu-system-x86_64`, `qemu-img` and `swtpm` on the PATH, and QEMU's own UEFI
//! firmware, `edk2-x86_64-code.fd` and `edk2-i386-vars.fd`, in its share directory
//! (`/opt/homebrew/share/qemu` unless given). The image is used through a copy-on-write overlay in
//! the scratch directory, so it is never written.
//!
//! The computer is one virtual machine kept between boots, as a real one is: the same disk, the
//! same UEFI variables, and swtpm on the same state, started for each boot and stopped with it. It
//! has no network. cloud-init, from a seed QEMU serves as a FAT drive labelled CIDATA, installs a
//! script that runs at the end of every boot: it writes PCRs 0 to 10 of the SHA-1 and SHA-256
//! banks, and the boot event log, as the kernel holds them, to the second serial port, and powers
//! off. Boot 5's seed also holds `set-boot-success`, so that boot's script then runs
//! `grub2-set-bootflag boot_success`, as Fedora does after a login. Boots 6 and 7 follow it.
//!
//! Every run differs (each boot has a new boot id), so the committed file is kept, not regenerated
//! by the Quality Gate.

use sha2::{Digest as _, Sha256};
use std::fmt::Write as _;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

const BOOTS: u32 = 7;
/// The boot whose script sets GRUB's boot_success flag before it powers off.
const SETS_THE_FLAG: u32 = 5;
/// A boot took 34 to 51 s, emulating x86_64 on an arm64 Mac; this is far past that.
const BOOT_DEADLINE: Duration = Duration::from_secs(30 * 60);

const META_DATA: &str = "instance-id: tentzhen-boots\nlocal-hostname: tentzhen-boots\n";

const USER_DATA: &str = r#"#cloud-config
write_files:
  - path: /var/lib/cloud/scripts/per-boot/tentzhen-dump.sh
    permissions: '0755'
    content: |
      #!/bin/sh
      # Writes this boot's TPM PCRs and boot event log to the second serial port. If the seed holds
      # a file named set-boot-success, then sets GRUB's boot_success flag, as Fedora does after a
      # login, before powering off.
      mkdir -p /run/seed && mount -o ro /dev/disk/by-label/CIDATA /run/seed 2>/dev/null
      {
        echo "=== boot"
        echo "--- boot_id $(cat /proc/sys/kernel/random/boot_id)"
        echo "--- cmdline $(cat /proc/cmdline)"
        echo "--- grubenv $(grub2-editenv - list 2>&1 | tr '\n' ' ')"
        for bank in sha1 sha256; do
          for i in 0 1 2 3 4 5 6 7 8 9 10; do
            echo "pcr $bank $i $(cat /sys/class/tpm/tpm0/pcr-$bank/$i 2>/dev/null)"
          done
        done
        echo "--- ima_entries $(wc -l < /sys/kernel/security/ima/ascii_runtime_measurements 2>/dev/null)"
        echo "--- log"
        base64 -w 76 /sys/kernel/security/tpm0/binary_bios_measurements
        if [ -f /run/seed/set-boot-success ]; then
          echo "--- set-boot-success $(grub2-set-bootflag boot_success 2>&1; echo rc=$?)"
          echo "--- grubenv after $(grub2-editenv - list 2>&1 | tr '\n' ' ')"
        fi
        echo "=== end"
      } > /dev/ttyS1 2>&1
      sync
      systemctl poweroff
"#;

fn run(program: &str, args: &[&str]) -> String {
    let out = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{program}: {e}"));
    assert!(out.status.success(), "{program} {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn sha256_of(path: &Path) -> String {
    let mut file = fs::File::open(path).unwrap();
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// One boot: swtpm started on the computer's state, QEMU run until the guest powers off, and the
/// section its script wrote to the second serial port.
fn boot(dir: &Path, share: &Path, n: u32) -> String {
    // A Unix socket's path is limited to 104 bytes on macOS, so both programs name it relative to
    // the computer's directory.
    let socket = dir.join("tpm/sock");
    let _ = fs::remove_file(&socket);
    let mut swtpm = Command::new("swtpm")
        .current_dir(dir)
        .args(["socket", "--tpm2", "--tpmstate", "dir=tpm", "--terminate"])
        .args(["--ctrl", "type=unixio,path=tpm/sock"])
        .spawn()
        .expect("swtpm");
    let start = Instant::now();
    while !socket.exists() {
        assert!(start.elapsed() < Duration::from_secs(10), "swtpm's socket");
        sleep(Duration::from_millis(100));
    }
    let code = share.join("edk2-x86_64-code.fd");
    let dump = format!("dump-{n}.txt");
    let mut qemu = Command::new("qemu-system-x86_64")
        .current_dir(dir)
        .args([
            "-machine",
            "q35",
            "-accel",
            "tcg,thread=multi",
            "-cpu",
            "max",
        ])
        .args(["-smp", "4", "-m", "2048"])
        .arg("-drive")
        .arg(format!(
            "if=pflash,format=raw,unit=0,readonly=on,file={}",
            code.display()
        ))
        .args(["-drive", "if=pflash,format=raw,unit=1,file=vars.fd"])
        .args(["-drive", "if=virtio,format=qcow2,file=disk.qcow2"])
        .args([
            "-drive",
            "if=virtio,format=raw,readonly=on,file.driver=vvfat,file.dir=seed,file.label=CIDATA",
        ])
        .args(["-chardev", "socket,id=chrtpm,path=tpm/sock"])
        .args([
            "-tpmdev",
            "emulator,id=tpm0,chardev=chrtpm",
            "-device",
            "tpm-tis,tpmdev=tpm0",
        ])
        .args(["-nic", "none", "-display", "none", "-monitor", "none"])
        .arg("-serial")
        .arg(format!("file:console-{n}.log"))
        .arg("-serial")
        .arg(format!("file:{dump}"))
        .stdin(Stdio::null())
        .spawn()
        .expect("qemu-system-x86_64");
    let status = loop {
        if let Some(status) = qemu.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > BOOT_DEADLINE {
            let _ = qemu.kill();
            let _ = swtpm.kill();
            panic!("boot {n} did not power off within {BOOT_DEADLINE:?}");
        }
        sleep(Duration::from_secs(1));
    };
    assert!(status.success(), "boot {n}: qemu {status}");
    swtpm.wait().unwrap();
    println!("boot {n}: {} s", start.elapsed().as_secs());

    // The firmware writes to every serial port too, so the section is cut out from its markers.
    let text = fs::read_to_string(dir.join(dump))
        .unwrap()
        .replace('\r', "");
    let from = text.find("=== boot\n").expect("the script's section");
    let to = text[from..]
        .find("=== end\n")
        .expect("the end of the section")
        + from;
    format!(
        "=== boot {n}\n{}=== end\n",
        &text[from + "=== boot\n".len()..to]
    )
}

fn main() {
    let mut args = std::env::args().skip(1);
    let image = PathBuf::from(args.next().expect("Fedora's Cloud Base qcow2 image"));
    let dir = PathBuf::from(args.next().expect("a scratch directory"));
    let share = PathBuf::from(args.next().unwrap_or("/opt/homebrew/share/qemu".into()));
    assert!(
        fs::read_dir(&dir).unwrap().next().is_none(),
        "the scratch directory must be empty"
    );
    let image = fs::canonicalize(image).unwrap();

    fs::create_dir_all(dir.join("seed")).unwrap();
    fs::create_dir_all(dir.join("tpm")).unwrap();
    fs::write(dir.join("seed/meta-data"), META_DATA).unwrap();
    fs::write(dir.join("seed/user-data"), USER_DATA).unwrap();
    fs::copy(share.join("edk2-i386-vars.fd"), dir.join("vars.fd")).unwrap();
    let backing = image.display().to_string();
    let disk = dir.join("disk.qcow2").display().to_string();
    run(
        "qemu-img",
        &[
            "create", "-q", "-f", "qcow2", "-b", &backing, "-F", "qcow2", &disk,
        ],
    );

    let mut out = String::new();
    writeln!(
        out,
        "# Made by firmware/verifier/examples/qemu_boots.rs, which says how."
    )
    .unwrap();
    let name = image.file_name().unwrap().to_string_lossy();
    writeln!(out, "# image {name} sha256 {}", sha256_of(&image)).unwrap();
    let qemu = run("qemu-system-x86_64", &["--version"]);
    writeln!(out, "# {}", qemu.lines().next().unwrap()).unwrap();
    let swtpm = run("swtpm", &["--version"]);
    writeln!(out, "# {}", swtpm.lines().next().unwrap()).unwrap();
    let firmware = sha256_of(&share.join("edk2-x86_64-code.fd"));
    writeln!(out, "# edk2-x86_64-code.fd sha256 {firmware}").unwrap();
    for n in 1..=BOOTS {
        let flag = dir.join("seed/set-boot-success");
        if n == SETS_THE_FLAG {
            fs::write(&flag, "").unwrap();
        } else if flag.exists() {
            fs::remove_file(&flag).unwrap();
        }
        out.push_str(&boot(&dir, &share, n));
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/qemu_boots.txt");
    fs::write(&path, out).unwrap();
    println!("wrote {}", path.display());
}
