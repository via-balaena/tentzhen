//! The verifier's log check on real boots: seven boots of Fedora 45's Cloud image under QEMU, with
//! QEMU's UEFI firmware and swtpm, made by `examples/qemu_boots.rs` and committed as
//! `tests/qemu_boots.txt`. It is step 3's narrow slice (`docs/fab-security.md`, "Getting to v1.0"): whether
//! a boot's entries for PCRs 0 to 9 are the same from one boot to the next, and whether Fedora's
//! GRUB measures into PCRs 8 and 9.
//!
//! No boot has a login. Boot 5's script, at its end, sets GRUB's boot_success flag, as Fedora does
//! after a login, and boots 6 and 7 follow it. The PCRs are as the guest's kernel read them from
//! the TPM, not quoted.
//!
//! These tests read the logs with a reader of their own, not the verifier's.

use tentzhen_verifier::{BOOT_PCRS, Digest, PCRS, Reference, check_log};

const EV_NO_ACTION: u32 = 0x0000_0003;
const EV_IPL: u32 = 0x0000_000D;
const ALG_SHA256: u16 = 0x000B;

struct Boot {
    /// The SHA-256 bank's PCRs 0 to 10.
    pcrs: [Digest; PCRS],
    log: Vec<u8>,
    /// GRUB's environment file as the guest listed it, before its script ran.
    grubenv: String,
}

/// One entry of a log: its PCR, its type, its SHA-256 digest and what it says it measured.
struct Entry {
    pcr: u32,
    kind: u32,
    sha256: Digest,
    data: Vec<u8>,
}

fn base64(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut bits, mut n) = (Vec::new(), 0u32, 0u32);
    for c in text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
    {
        let v = ALPHABET.iter().position(|&a| a == c).expect("base64") as u32;
        bits = bits << 6 | v;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    out
}

fn hex(text: &str) -> Digest {
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap();
    }
    out
}

fn boots() -> Vec<Boot> {
    let text = include_str!("qemu_boots.txt");
    let mut boots = Vec::new();
    for (i, section) in text.split("=== boot ").skip(1).enumerate() {
        let (number, body) = section.split_once('\n').unwrap();
        assert_eq!(number, (i + 1).to_string());
        let body = &body[..body.find("=== end\n").unwrap()];
        let mut pcrs = [[0u8; 32]; PCRS];
        let mut grubenv = None;
        for line in body.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            if let ["pcr", "sha256", n, value] = words[..] {
                pcrs[n.parse::<usize>().unwrap()] = hex(value);
            }
            if let Some(env) = line.strip_prefix("--- grubenv ") {
                grubenv.get_or_insert(env.to_string());
            }
        }
        let log = &body[body.find("--- log\n").unwrap() + "--- log\n".len()..];
        let log = log.find("\n---").map_or(log, |end| &log[..end]);
        boots.push(Boot {
            pcrs,
            log: base64(log),
            grubenv: grubenv.unwrap(),
        });
    }
    assert_eq!(boots.len(), 7);
    boots
}

/// The log's entries, read as the PC Client Platform Firmware Profile 1.05 r23 lays them out (§10):
/// a first entry in the SHA-1 form, whose event is the Spec ID event, then TCG_PCR_EVENT2s.
fn entries(log: &[u8]) -> Vec<Entry> {
    let u16_at = |at: usize| u16::from_le_bytes(log[at..at + 2].try_into().unwrap());
    let u32_at = |at: usize| u32::from_le_bytes(log[at..at + 4].try_into().unwrap()) as usize;
    let spec = 4 + 4 + 20 + 4;
    assert_eq!(&log[spec..spec + 16], b"Spec ID Event03\0");
    let sizes: Vec<(u16, usize)> = (0..u32_at(spec + 24))
        .map(|k| {
            (
                u16_at(spec + 28 + 4 * k),
                usize::from(u16_at(spec + 30 + 4 * k)),
            )
        })
        .collect();
    let mut at = spec + u32_at(spec - 4);
    let mut out = Vec::new();
    while at < log.len() {
        let (pcr, kind, count) = (u32_at(at) as u32, u32_at(at + 4) as u32, u32_at(at + 8));
        at += 12;
        let mut sha256 = None;
        for _ in 0..count {
            let algorithm = u16_at(at);
            let size = sizes.iter().find(|s| s.0 == algorithm).unwrap().1;
            if algorithm == ALG_SHA256 {
                sha256 = Some(Digest::try_from(&log[at + 2..at + 2 + size]).unwrap());
            }
            at += 2 + size;
        }
        let size = u32_at(at);
        out.push(Entry {
            pcr,
            kind,
            sha256: sha256.unwrap(),
            data: log[at + 4..at + 4 + size].to_vec(),
        });
        at += 4 + size;
    }
    out
}

/// What each of PCRs 0 to 9 was extended with in this boot, in order: a reference made from it.
fn reference_of(boot: &Boot) -> Vec<Vec<Digest>> {
    let mut reference = vec![Vec::new(); BOOT_PCRS];
    for e in entries(&boot.log) {
        if e.kind != EV_NO_ACTION && (e.pcr as usize) < BOOT_PCRS {
            reference[e.pcr as usize].push(e.sha256);
        }
    }
    reference
}

fn as_reference(lists: &[Vec<Digest>]) -> Reference<'_> {
    std::array::from_fn(|pcr| lists[pcr].as_slice())
}

/// The PCRs from 0 to 9 whose entries differ between two boots.
fn differing(a: &Boot, b: &Boot) -> Vec<usize> {
    let (a, b) = (reference_of(a), reference_of(b));
    (0..BOOT_PCRS).filter(|&pcr| a[pcr] != b[pcr]).collect()
}

/// What an entry says it measured, as text, without the C string's terminating zero.
fn said(e: &Entry) -> String {
    String::from_utf8_lossy(e.data.strip_suffix(&[0]).unwrap_or(&e.data)).into_owned()
}

#[test]
fn each_boot_s_log_replays_to_the_pcrs_its_tpm_held() {
    for (n, boot) in boots().iter().enumerate() {
        let own = reference_of(boot);
        assert_eq!(
            check_log(&boot.log, &boot.pcrs, &as_reference(&own)),
            Ok(true),
            "boot {}",
            n + 1
        );
        // With a reference that lists nothing, the log still replays: it is only not ours.
        let none = vec![Vec::new(); BOOT_PCRS];
        assert_eq!(
            check_log(&boot.log, &boot.pcrs, &as_reference(&none)),
            Ok(false)
        );
    }
}

#[test]
fn fedora_s_grub_measures_its_commands_into_pcr_8_and_the_files_it_reads_into_pcr_9() {
    let boots = boots();
    let entries = entries(&boots[0].log);
    let pcr = |n: u32| entries.iter().filter(move |e| e.pcr == n);
    assert!(pcr(8).all(|e| e.kind == EV_IPL));
    assert!(pcr(9).all(|e| e.kind == EV_IPL));
    assert!(
        pcr(8)
            .all(|e| said(e).starts_with("grub_cmd: ") || said(e).starts_with("kernel_cmdline: "))
    );
    assert!(pcr(9).all(|e| said(e).starts_with("(hd0,")));
    let files: Vec<String> = pcr(9).map(said).collect();
    assert!(files.iter().any(|f| f.contains("/boot/vmlinuz-")));
    assert!(files.iter().any(|f| f.contains("/boot/initramfs-")));
    assert!(files.iter().any(|f| f.ends_with("/boot/grub2/grubenv")));
    assert_eq!(
        pcr(8)
            .filter(|e| said(e).starts_with("kernel_cmdline: "))
            .count(),
        1
    );
}

#[test]
fn boots_before_the_flag_is_set_are_the_same_boot() {
    let boots = boots();
    let first = reference_of(&boots[0]);
    for (n, boot) in boots[..5].iter().enumerate() {
        assert_eq!(
            check_log(&boot.log, &boot.pcrs, &as_reference(&first)),
            Ok(true),
            "boot {}",
            n + 1
        );
        assert_eq!(boot.pcrs, boots[0].pcrs);
    }
}

#[test]
fn the_boot_success_flag_changes_pcrs_8_and_9() {
    let boots = boots();
    let (before, after, next) = (&boots[4], &boots[5], &boots[6]);
    assert!(!before.grubenv.contains("boot_success"));
    assert!(after.grubenv.contains("boot_success=1"));

    // Boot 6 is not ours by boot 5's reference, and only PCRs 8 and 9 differ.
    let reference = reference_of(before);
    assert_eq!(
        check_log(&after.log, &after.pcrs, &as_reference(&reference)),
        Ok(false)
    );
    assert_eq!(differing(before, after), [8, 9]);

    // In PCR 8, the entries that differ are GRUB's commands that read the flag.
    let commands = |boot: &Boot| -> Vec<String> {
        entries(&boot.log)
            .iter()
            .filter(|e| e.pcr == 8)
            .map(said)
            .collect()
    };
    let (was, now) = (commands(before), commands(after));
    // GRUB saves its environment to a block, not to the file it reads in PCR 9.
    let save = "grub_cmd: save_env -f (hd0,gpt3)512+1 boot_success boot_indeterminate";
    assert!(was.iter().any(|c| c == save) && now.iter().any(|c| c == save));
    let mut gone: Vec<&String> = was.iter().filter(|c| !now.contains(c)).collect();
    let mut new: Vec<&String> = now.iter().filter(|c| !was.contains(c)).collect();
    gone.sort();
    new.sort();
    assert_eq!(
        gone,
        [
            "grub_cmd: [  = 1 -o  = 1 ]",
            "grub_cmd: [  = 1 ]",
            "grub_cmd: [  = 1 ]",
            "grub_cmd: [ -n  -a  = 0 ]",
            "grub_cmd: set menu_hide_ok=0",
        ]
    );
    assert_eq!(
        new,
        [
            "grub_cmd: [ -n  -a 1 = 0 ]",
            "grub_cmd: [ 1 = 1 -o  = 1 ]",
            "grub_cmd: [ 1 = 1 ]",
            "grub_cmd: set boot_indeterminate=0",
            "grub_cmd: set menu_hide_ok=1",
        ]
    );

    // In PCR 9, GRUB reads the same files, and only the environment file's digest differs.
    let files = |boot: &Boot| -> Vec<(String, Digest)> {
        let all = entries(&boot.log);
        all.iter()
            .filter(|e| e.pcr == 9)
            .map(|e| (said(e), e.sha256))
            .collect()
    };
    let (was, now) = (files(before), files(after));
    assert_eq!(was.len(), now.len());
    let changed: Vec<&str> = was
        .iter()
        .zip(&now)
        .filter(|(a, b)| {
            assert_eq!(a.0, b.0);
            a.1 != b.1
        })
        .map(|(a, _)| a.0.as_str())
        .collect();
    assert_eq!(changed, ["(hd0,gpt3)/boot/grub2/grubenv"]);

    // The flag stays set, so the boot after is the same as boot 6.
    assert!(next.grubenv.contains("boot_success=1"));
    assert_eq!(differing(after, next), [] as [usize; 0]);
}
