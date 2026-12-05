//! GNOME OS's boot chain beside Fedora's (`tests/qemu_boots.rs`): GNOME OS 51.1 installed from its
//! ISO on one virtual machine under QEMU, with QEMU's UEFI firmware and swtpm, booted five times,
//! with the live ISO booted again between the fourth boot and the fifth. Made by
//! `examples/gnome_os_boots.rs` and committed as `tests/gnome_os_boots.txt`. It is step 3's second
//! slice (`docs/fab-security.md`, "Getting to v1.0").
//!
//! Each boot keeps two logs: the firmware's (the TCG log, which systemd-boot and systemd-stub add
//! to through the firmware), and systemd's own, for what it measures once Linux runs. The PCRs are
//! as the guest's kernel read them from the TPM, not quoted. PCR 10 is IMA's, whose log isn't kept,
//! so no test replays it.
//!
//! These tests read the logs with a reader of their own, except where they call the verifier's
//! check by name.

use sha2::{Digest as _, Sha256};
use tentzhen_verifier::{BOOT_PCRS, Digest, PCRS, Reference, Refused, check_log};

const EV_NO_ACTION: u32 = 0x0000_0003;
const ALG_SHA256: u16 = 0x000B;
/// The PCRs the record holds: 0 to 15.
const HELD: usize = 16;
/// IMA's PCR, whose log isn't kept.
const IMA: usize = 10;

fn sha256(bytes: &[u8]) -> Digest {
    Sha256::digest(bytes).into()
}

fn extend(pcr: &Digest, digest: &Digest) -> Digest {
    sha256(&[&pcr[..], &digest[..]].concat())
}

fn hex(text: &str) -> Digest {
    assert_eq!(text.len(), 64, "{text}");
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap();
    }
    out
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

/// The record's sections, by their `=== name` line, each up to its `=== end`.
fn sections() -> Vec<(&'static str, &'static str)> {
    let text = include_str!("gnome_os_boots.txt");
    text.split("=== end\n")
        .filter_map(|chunk| {
            let start = chunk.rfind("=== ")?;
            chunk[start + "=== ".len()..].split_once('\n')
        })
        .collect()
}

fn section(name: &str) -> &'static str {
    sections()
        .into_iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no section {name}"))
        .1
}

/// The words of each line that starts with `first`, after it.
fn lines<'a>(body: &'a str, first: &str) -> Vec<Vec<&'a str>> {
    body.lines()
        .filter_map(|l| {
            let words: Vec<&str> = l.split(' ').collect();
            (words[0] == first).then(|| words[1..].to_vec())
        })
        .collect()
}

/// What a `--- name value` line says.
fn said<'a>(body: &'a str, name: &str) -> &'a str {
    let marker = format!("--- {name} ");
    body.lines()
        .find_map(|l| l.strip_prefix(&marker))
        .unwrap_or_else(|| panic!("no {name}"))
}

/// One section of the UKI on the ISO: its index, name, the SHA-256 of its name with a NUL, and the
/// SHA-256 of what systemd-stub measures of it.
struct Section {
    index: usize,
    name: String,
    tag: Digest,
    contents: Digest,
}

struct Uki {
    file: String,
    sha256: Digest,
    sections: Vec<Section>,
    /// Each signed PCR 11 policy: the section it is in, its key's fingerprint and its digest.
    pcrsigs: Vec<(usize, String, Digest)>,
    /// The fingerprint of the key in `.pcrpkey`, and its size in bits.
    pcrpkey: (String, usize),
}

fn uki() -> Uki {
    let body = section("uki");
    let file = &lines(body, "file")[0];
    Uki {
        file: file[0].to_string(),
        sha256: hex(file[2]),
        sections: lines(body, "section")
            .iter()
            .map(|w| Section {
                index: w[0].parse().unwrap(),
                name: w[1].to_string(),
                tag: hex(w[3]),
                contents: hex(w[4]),
            })
            .collect(),
        pcrsigs: lines(body, "pcrsig")
            .iter()
            .map(|w| {
                assert_eq!(w[1..3], ["pcrs", "11"], "a policy on PCR 11 alone");
                (w[0].parse().unwrap(), w[4].to_string(), hex(w[6]))
            })
            .collect(),
        pcrpkey: {
            let w = &lines(body, "pcrpkey")[0];
            (w[0].to_string(), w[2].parse().unwrap())
        },
    }
}

/// One of systemd's own measurements: its PCR, digest, type and what it names.
struct Measured {
    pcr: usize,
    sha256: Digest,
    kind: String,
    what: String,
}

/// One entry of the firmware's log.
struct Entry {
    pcr: u32,
    kind: u32,
    sha256: Digest,
    data: Vec<u8>,
}

struct Boot {
    body: &'static str,
    /// The SHA-256 bank's PCRs 0 to 15, as the guest's kernel read them.
    pcrs: [Digest; HELD],
    log: Vec<u8>,
    systemd: Vec<Measured>,
}

fn boot(name: &str) -> Boot {
    let body = section(name);
    let mut pcrs = [[0u8; 32]; HELD];
    let held = lines(body, "pcr");
    assert_eq!(held.len(), HELD);
    for (i, w) in held.iter().enumerate() {
        assert_eq!(w[..2], ["sha256", &i.to_string()]);
        pcrs[i] = hex(&w[2].to_ascii_lowercase());
    }
    let systemd = lines(body, "user")
        .iter()
        .map(|w| Measured {
            pcr: w[0].parse().unwrap(),
            sha256: hex(w[1]),
            kind: w[2].to_string(),
            what: w[3..].join(" "),
        })
        .collect();
    let log = &body[body.find("--- log\n").unwrap() + "--- log\n".len()..];
    Boot {
        body,
        pcrs,
        log: base64(log),
        systemd,
    }
}

/// The installed system's boots, 1 to 5.
fn installed() -> Vec<Boot> {
    (1..=5).map(|n| boot(&format!("boot {n}"))).collect()
}

/// The firmware log's entries, read as the PC Client Platform Firmware Profile 1.05 r23 lays them
/// out (§10): a first entry in the SHA-1 form, whose event is the Spec ID event, then
/// TCG_PCR_EVENT2s.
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

/// PCRs 0 to 15 replayed from zeros: the firmware log's entries, then, if `with_systemd`, systemd's.
fn replay(boot: &Boot, with_systemd: bool) -> [Digest; HELD] {
    let mut pcrs = [[0u8; 32]; HELD];
    for e in entries(&boot.log) {
        if e.kind != EV_NO_ACTION && (e.pcr as usize) < HELD {
            pcrs[e.pcr as usize] = extend(&pcrs[e.pcr as usize], &e.sha256);
        }
    }
    if with_systemd {
        for m in &boot.systemd {
            pcrs[m.pcr] = extend(&pcrs[m.pcr], &m.sha256);
        }
    }
    pcrs
}

/// What each of PCRs 0 to 9 was extended with in this boot, in order, from both logs.
fn reference_of(boot: &Boot) -> Vec<Vec<Digest>> {
    let mut reference = vec![Vec::new(); BOOT_PCRS];
    for e in entries(&boot.log) {
        if e.kind != EV_NO_ACTION && (e.pcr as usize) < BOOT_PCRS {
            reference[e.pcr as usize].push(e.sha256);
        }
    }
    for m in &boot.systemd {
        if m.pcr < BOOT_PCRS {
            reference[m.pcr].push(m.sha256);
        }
    }
    reference
}

fn as_reference(lists: &[Vec<Digest>]) -> Reference<'_> {
    std::array::from_fn(|pcr| lists[pcr].as_slice())
}

fn quoted(boot: &Boot) -> [Digest; PCRS] {
    std::array::from_fn(|pcr| boot.pcrs[pcr])
}

/// The firmware's log with systemd's measurements after it, each as a TCG_PCR_EVENT2 of type
/// EV_EVENT_TAG with its SHA-256 digest alone: a log the verifier's reader takes.
fn both_logs(boot: &Boot) -> Vec<u8> {
    const EV_EVENT_TAG: u32 = 0x0000_0006;
    let mut log = boot.log.clone();
    for m in &boot.systemd {
        log.extend((m.pcr as u32).to_le_bytes());
        log.extend(EV_EVENT_TAG.to_le_bytes());
        log.extend(1u32.to_le_bytes());
        log.extend(ALG_SHA256.to_le_bytes());
        log.extend(m.sha256);
        log.extend(0u32.to_le_bytes());
    }
    log
}

/// The PolicyPCR digest of a policy on SHA-256 PCR 11 alone at `value`, from an empty policy: the
/// TPM 2.0 Library, Part 3, TPM2_PolicyPCR.
fn policy_pcr_11(value: &Digest) -> Digest {
    const TPM_CC_POLICY_PCR: u32 = 0x0000_017F;
    let selection = [
        &1u32.to_be_bytes()[..],
        &ALG_SHA256.to_be_bytes(),
        &[3, 0x00, 0x08, 0x00],
    ]
    .concat();
    sha256(
        &[
            &[0u8; 32][..],
            &TPM_CC_POLICY_PCR.to_be_bytes(),
            &selection,
            &sha256(value),
        ]
        .concat(),
    )
}

/// Each boot's measurements systemd made, as its log has them: SHA-256 of the word it names.
#[test]
fn each_of_systemd_s_measurements_is_the_sha_256_of_what_it_names() {
    for name in ["boot 1", "boot 2", "boot 3", "boot 4", "live", "boot 5"] {
        let boot = boot(name);
        assert!(!boot.systemd.is_empty(), "{name}");
        for m in &boot.systemd {
            assert_eq!(
                m.sha256,
                sha256(m.what.as_bytes()),
                "{name}: {} {}",
                m.kind,
                m.what
            );
        }
    }
}

#[test]
fn each_gnome_os_boot_s_two_logs_replay_to_the_pcrs_its_tpm_held() {
    for name in ["boot 1", "boot 2", "boot 3", "boot 4", "live", "boot 5"] {
        let boot = boot(name);
        let replayed = replay(&boot, true);
        for pcr in (0..HELD).filter(|&p| p != IMA) {
            assert_eq!(replayed[pcr], boot.pcrs[pcr], "{name}: PCR {pcr}");
        }
    }
}

/// systemd-pcrosseparator.service measures `os-separator` into PCRs 0 to 7 and 9 (and 12 to 14),
/// and systemd-pcrnvdone.service a separator into PCR 9, once Linux runs (systemd v262.2,
/// `man/systemd-pcrphase.service.xml`). So the firmware's log alone no longer replays to what the
/// TPM holds, and the verifier, which reads that log alone, refuses it; with systemd's
/// measurements after the firmware's, its check passes.
#[test]
fn the_verifier_refuses_gnome_os_s_firmware_log_alone_and_takes_it_with_systemd_s() {
    for (n, boot) in installed().iter().enumerate() {
        let n = n + 1;
        let early: Vec<(usize, &str)> = (boot.systemd.iter())
            .filter(|m| m.pcr < BOOT_PCRS)
            .map(|m| (m.pcr, m.what.as_str()))
            .collect();
        let mut separators: Vec<(usize, &str)> = [0, 1, 2, 3, 4, 5, 6, 7, 9]
            .iter()
            .map(|&pcr| (pcr, "os-separator"))
            .collect();
        separators.push((9, "nvpcr-separator"));
        assert_eq!(early, separators, "boot {n}");

        // The firmware's log alone replays only PCR 8, which nothing extends.
        let alone = replay(boot, false);
        let same: Vec<usize> = (0..BOOT_PCRS)
            .filter(|&pcr| alone[pcr] == boot.pcrs[pcr])
            .collect();
        assert_eq!(same, [8], "boot {n}");
        assert_eq!(boot.pcrs[8], [0; 32]);

        let own = reference_of(boot);
        assert_eq!(
            check_log(&boot.log, &quoted(boot), &as_reference(&own)),
            Err(Refused::EventLog),
            "boot {n}"
        );
        assert_eq!(
            check_log(&both_logs(boot), &quoted(boot), &as_reference(&own)),
            Ok(true),
            "boot {n}"
        );
    }
}

/// Boots 1 to 4 are one boot: all sixteen PCRs, and every measurement into PCRs 0 to 9 in both
/// logs, the same. On each, the same three of systemd's TPM services failed.
#[test]
fn gnome_os_s_first_four_installed_boots_are_the_same_boot() {
    let boots = installed();
    let first = reference_of(&boots[0]);
    for (n, boot) in boots[..4].iter().enumerate() {
        assert_eq!(
            check_log(&both_logs(boot), &quoted(boot), &as_reference(&first)),
            Ok(true),
            "boot {}",
            n + 1
        );
        assert_eq!(boot.pcrs, boots[0].pcrs, "boot {}", n + 1);
        let failed: Vec<&str> = said(boot.body, "failed").split_whitespace().collect();
        assert_eq!(
            failed,
            [
                "systemd-pcrlogin@60578.service",
                "systemd-pcrproduct.service",
                "systemd-tpm2-setup-early.service"
            ],
            "boot {}",
            n + 1
        );
    }
}

/// The variable an `EV_EFI_VARIABLE_DRIVER_CONFIG` entry measured: its name and its value. The
/// entry's data is a UEFI_VARIABLE_DATA, a GUID, the name's length in UTF-16 units and the value's
/// in bytes, then the name and the value (edk2's `MdePkg/Include/IndustryStandard/UefiTcgPlatform.h`,
/// at ad45ea45).
fn variable(data: &[u8]) -> (String, &[u8]) {
    let u64_at = |at: usize| u64::from_le_bytes(data[at..at + 8].try_into().unwrap()) as usize;
    let (name_chars, value_size) = (u64_at(16), u64_at(24));
    let name: Vec<u16> = (data[32..32 + 2 * name_chars].chunks(2))
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let value = &data[32 + 2 * name_chars..][..value_size];
    (String::from_utf16(&name).unwrap(), value)
}

/// Two things about the computer these boots ran on: its firmware has no `SecureBoot` variable,
/// so no Secure Boot (it measured the variable empty, as edk2's Tcg2Dxe does for one it can't read:
/// `SecurityPkg/Tcg/Tcg2Dxe/Tcg2Dxe.c`, `ReadAndMeasureVariable`, at ad45ea45); and the SMBIOS
/// strings that carry the harness's script are measured into PCR 1.
#[test]
fn every_gnome_os_boot_had_no_secure_boot_and_its_smbios_strings_measured() {
    const EV_EFI_VARIABLE_DRIVER_CONFIG: u32 = 0x8000_0001;
    for name in ["boot 1", "boot 2", "boot 3", "boot 4", "live", "boot 5"] {
        let all = entries(&boot(name).log);
        let secure_boot: Vec<Vec<u8>> = (all.iter())
            .filter(|e| e.pcr == 7 && e.kind == EV_EFI_VARIABLE_DRIVER_CONFIG)
            .map(|e| variable(&e.data))
            .filter(|(variable, _)| variable == "SecureBoot")
            .map(|(_, value)| value.to_vec())
            .collect();
        assert_eq!(secure_boot, [Vec::<u8>::new()], "{name}");
        // An EV_EVENT_TAG entry naming them in UTF-16.
        let tag: Vec<u8> = ("smbios:type11\0".encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        let smbios = (all.iter())
            .filter(|e| e.pcr == 1 && e.kind == 0x0000_0006)
            .filter(|e| e.data.ends_with(&tag))
            .count();
        assert_eq!(smbios, 1, "{name}");
    }
}

/// The sections the boots measured into PCR 11, by their index in the UKI, in the log's order: the
/// base profile's, then the first profile's `.profile`.
const MAIN: [usize; 9] = [10, 6, 7, 11, 12, 8, 3, 9, 13];
/// The same for the UKI's second profile, "Safe mode", which no boot here took: its own `.cmdline`
/// and `.profile` in place of the base's and the first profile's.
const SAFE_MODE: [usize; 9] = [10, 6, 16, 11, 12, 8, 3, 9, 15];
/// The phases systemd measures into PCR 11, in order.
const PHASES: [&str; 4] = ["enter-initrd", "leave-initrd", "sysinit", "ready"];

/// What systemd-stub measures of the UKI's sections in `order`: each section's name with a NUL,
/// then its contents.
fn stub_digests(uki: &Uki, order: &[usize]) -> Vec<Digest> {
    order
        .iter()
        .flat_map(|&i| {
            let s = uki.sections.iter().find(|s| s.index == i).unwrap();
            [s.tag, s.contents]
        })
        .collect()
}

/// PCR 11 from the UKI alone: the sections in `order`, then the first `phases` of systemd's phases.
fn pcr_11(uki: &Uki, order: &[usize], phases: usize) -> Digest {
    let mut pcr = [0u8; 32];
    for digest in stub_digests(uki, order) {
        pcr = extend(&pcr, &digest);
    }
    for phase in &PHASES[..phases] {
        pcr = extend(&pcr, &sha256(phase.as_bytes()));
    }
    pcr
}

/// PCR 11 is what systemd-stub measured of the UKI through the firmware, then the four phases
/// systemd measured, so it is computed from the UKI file alone; and the install copied the ISO's
/// UKI to the disk, byte for byte.
#[test]
fn pcr_11_is_the_uki_s_sections_then_four_phases() {
    let uki = uki();
    assert_eq!(uki.file, "/EFI/Linux/gnomeos_51.1.efi");
    for s in &uki.sections {
        assert_eq!(s.tag, sha256(format!("{}\0", s.name).as_bytes()));
    }
    let names = |order: &[usize]| -> Vec<String> {
        (order.iter())
            .map(|&i| {
                uki.sections
                    .iter()
                    .find(|s| s.index == i)
                    .unwrap()
                    .name
                    .clone()
            })
            .collect()
    };
    let measured = [
        ".linux", ".osrel", ".cmdline", ".initrd", ".ucode", ".uname", ".sbat", ".pcrpkey",
        ".profile",
    ];
    assert_eq!(names(&MAIN), measured);
    assert_eq!(names(&SAFE_MODE), measured);
    let profiles = lines(section("uki"), "profile");
    assert_eq!(
        profiles,
        [vec!["13", "ID=main"], vec!["15", "TITLE=Safe", "mode"]]
    );

    for name in ["boot 1", "boot 2", "boot 3", "boot 4", "live", "boot 5"] {
        let boot = boot(name);
        let stub: Vec<Digest> = (entries(&boot.log).iter())
            .filter(|e| e.pcr == 11 && e.kind != EV_NO_ACTION)
            .map(|e| e.sha256)
            .collect();
        assert_eq!(stub, stub_digests(&uki, &MAIN), "{name}");
        let phases: Vec<&str> = (boot.systemd.iter())
            .filter(|m| m.pcr == 11)
            .map(|m| m.what.as_str())
            .collect();
        assert_eq!(phases, PHASES, "{name}");
        assert_eq!(pcr_11(&uki, &MAIN, PHASES.len()), boot.pcrs[11], "{name}");
    }
    for boot in installed() {
        let copy = (lines(boot.body, "esp").into_iter())
            .find(|w| *w.last().unwrap() == format!(".{}", uki.file))
            .expect("the UKI on the disk's ESP");
        assert_eq!(hex(copy[0]), uki.sha256);
    }
}

/// The UKI's signed policies on PCR 11: for each profile, one by the key in `.pcrpkey` for PCR 11
/// once the initrd is entered, and one by a second key once it is left. None is for PCR 11 after
/// sysinit or ready, so no signature fits a running system's PCR 11. The disk's TPM2 token trusts
/// the key in `.pcrpkey`.
#[test]
fn gnome_os_s_signed_pcr_11_policies_end_when_the_initrd_is_left() {
    let uki = uki();
    assert_eq!(uki.pcrpkey.1, 2048);
    let signed: Vec<_> = (uki.pcrsigs.iter())
        .map(|(section, key, policy)| {
            let mut fits = Vec::new();
            for (profile, order) in [("main", &MAIN), ("safe mode", &SAFE_MODE)] {
                for phases in 0..=PHASES.len() {
                    if policy_pcr_11(&pcr_11(&uki, order, phases)) == *policy {
                        let phase = if phases == 0 {
                            "none"
                        } else {
                            PHASES[phases - 1]
                        };
                        fits.push((profile, phase));
                    }
                }
            }
            (*section, *key == uki.pcrpkey.0, fits)
        })
        .collect();
    assert_eq!(
        signed,
        [
            (14, true, vec![("main", "enter-initrd")]),
            (14, false, vec![("main", "leave-initrd")]),
            (17, true, vec![("safe mode", "enter-initrd")]),
            (17, false, vec![("safe mode", "leave-initrd")]),
        ]
    );
    for boot in installed() {
        let tokens = lines(boot.body, "token");
        let key = vec![
            "0",
            "tpm2_pubkey-fingerprint",
            uki.pcrpkey.0.as_str(),
            "rsa",
            "2048",
        ];
        assert!(tokens.contains(&key), "{tokens:?}");
    }
}

/// pcrlock's policy, made at install, keeps PCRs 2 and 3 alone: it drops PCRs 0, 1, 4, 5, 7, 11 and
/// 14, each because its log "contains unrecognized measurements". The disk's TPM2 token is bound to
/// that policy and to PCR 11 through a signed policy, and to no PCR's value of its own; it unlocked
/// the disk on every installed boot.
#[test]
fn gnome_os_s_disk_key_is_bound_to_pcrs_2_and_3_and_a_signed_pcr_11() {
    let install = section("install");
    let unrecognized: Vec<&str> = (install.lines())
        .filter_map(|l| l.strip_prefix("pcrlock PCR "))
        .filter(|l| {
            l.ends_with(" event log contains unrecognized measurements. Removing from set of PCRs.")
        })
        .map(|l| l.split(' ').next().unwrap())
        .collect();
    assert_eq!(unrecognized, ["0", "1", "4", "5", "7", "11", "14"]);
    assert!(
        install.contains(
            "\npcrlock PCRs in protection mask: 2 (external-code), 3 (external-config)\n"
        )
    );
    for (n, boot) in installed().iter().enumerate() {
        let policy = lines(boot.body, "policy");
        let pcrs: Vec<&str> = policy.iter().map(|w| w[0]).collect();
        assert_eq!(pcrs, ["2", "3"], "boot {}", n + 1);
        for w in &policy {
            let pcr: usize = w[0].parse().unwrap();
            assert!(w[1..].iter().any(|v| hex(v) == boot.pcrs[pcr]));
        }
        let tokens = lines(boot.body, "token");
        for bound in [
            ["0", "type", "\"systemd-tpm2\""],
            ["0", "tpm2-pcrs", "[]"],
            ["0", "tpm2_pcrlock", "true"],
            ["0", "tpm2_pubkey_pcrs", "[11]"],
            ["1", "type", "\"systemd-recovery\""],
        ] {
            assert!(
                tokens.contains(&bound.to_vec()),
                "boot {}: {bound:?}",
                n + 1
            );
        }
        assert!(
            boot.body.contains(
                "\nunlock Automatically discovered security TPM2 token unlocks volume.\n"
            )
        );
    }
}

/// The live ISO, booted on the same computer, holds PCR 11 as the installed system does once it
/// runs, and PCRs 2 and 3 as pcrlock's policy allows; yet it can't unlock the installed disk
/// through the TPM, with pcrlock's policy given or not: no signature fits its PCR 11. Booting it
/// changed nothing the installed system measures: boot 5 is the same boot as boot 1.
#[test]
fn the_live_iso_reaches_the_installed_system_s_pcr_11_and_still_cannot_unlock_its_disk() {
    let (live, first) = (boot("live"), boot("boot 1"));
    let same: Vec<usize> = (0..HELD)
        .filter(|&p| live.pcrs[p] == first.pcrs[p])
        .collect();
    assert_eq!(same, [0, 2, 3, 6, 7, 8, 11, 13, 14]);
    for w in lines(first.body, "policy") {
        let pcr: usize = w[0].parse().unwrap();
        assert!(w[1..].iter().any(|v| hex(v) == live.pcrs[pcr]));
    }
    assert!(
        live.body
            .contains("\nattach Couldn't find pcrlock policy for volume.\n")
    );
    assert_eq!(said(live.body, "mapped"), "no");
    assert_eq!(said(live.body, "decrypt"), "rc=0");
    assert!(live.body.contains(
        "\nattach_with_policy No signature for current PCR policy in TPM2 signature JSON, token \
         does not apply to current boot state: Device not a stream\n"
    ));
    assert_eq!(said(live.body, "mapped_with_policy"), "no");

    let fifth = boot("boot 5");
    assert_eq!(fifth.pcrs, first.pcrs);
    assert_eq!(
        check_log(
            &both_logs(&fifth),
            &quoted(&fifth),
            &as_reference(&reference_of(&first))
        ),
        Ok(true)
    );
}

/// The checksum list GNOME OS's updates are checked against is signed with DSA over SHA-1 (RFC 4880,
/// §9.1 and §9.4: algorithms 17 and 2), and gpgv finds the signature good by the image's own
/// keyring, whose one key is DSA with a 1024-bit p and a 160-bit q. The image has no keyring of its
/// own in `/etc`. The UKI on the ISO isn't in the list.
#[test]
fn gnome_os_s_update_list_is_signed_with_dsa_1024_over_sha_1() {
    const ISSUER: &str = "c1d5464df69e8d89e002cd90e3b31edc4c45d97a";
    let record = include_str!("gnome_os_boots.txt");
    let signature = lines(record, "update-signature");
    assert_eq!(
        signature[0][..8],
        [
            "version",
            "4",
            "algorithm",
            "17",
            "hash",
            "2",
            "issuer",
            ISSUER
        ]
    );
    let gpgv = section("gpgv");
    let status = lines(gpgv, "status");
    // gnupg's doc/DETAILS: the fingerprint, the date, the time, the expiry, the signature's version,
    // a reserved field, the public-key algorithm, the hash algorithm, the class.
    let valid = status
        .iter()
        .find(|w| w[0] == "VALIDSIG")
        .expect("VALIDSIG");
    assert_eq!(valid[1], ISSUER.to_ascii_uppercase());
    assert_eq!(valid[5..10], ["4", "0", "17", "2", "00"]);
    assert!(status.iter().any(|w| w[0] == "GOODSIG"));
    assert!(
        !status
            .iter()
            .any(|w| ["BADSIG", "ERRSIG", "EXPKEYSIG", "REVKEYSIG"].contains(&w[0]))
    );
    assert_eq!(lines(gpgv, "exit"), [vec!["0"]]);
    for boot in installed() {
        let key = lines(boot.body, "update-key");
        assert_eq!(
            key,
            [vec![
                "algorithm",
                "17",
                "p",
                "1024",
                "q",
                "160",
                "created",
                "1692324911"
            ]]
        );
        assert_eq!(said(boot.body, "etc_keyrings"), "0");
    }
    assert_eq!(lines(record, "uki-listed"), [vec!["0"]]);
}

/// A kernel command line added through the firmware (here an SMBIOS
/// `io.systemd.stub.kernel-cmdline-extra` string) opens a root shell in the initrd. systemd-stub
/// measures the added command line into PCR 12 and hands it to the kernel (`man/systemd-stub.xml`);
/// PCR 12 is outside the disk's policy — pcrlock keeps only PCRs 2 and 3, see
/// `gnome_os_s_disk_key_is_bound_to_pcrs_2_and_3_and_a_signed_pcr_11` — so the key is released all
/// the same. By then the TPM has released it: PCR 11 still holds its value from entering the initrd,
/// the one the signed policy covers (see `gnome_os_s_signed_pcr_11_policies_end_when_the_initrd_is_left`),
/// before the phase that ends it, and the decrypted root is mounted at `/sysroot`, with `/sysroot/etc`
/// readable. The machine has no Secure Boot; whether Secure Boot would block the SMBIOS command line
/// is not established here.
#[test]
fn a_firmware_cmdline_opens_a_root_shell_in_the_initrd_holding_the_decrypted_disk() {
    let attack = section("attack");
    assert!(
        said(attack, "cmdline").contains("rd.systemd.debug_shell=ttyS2"),
        "the injected command line took effect: {}",
        said(attack, "cmdline")
    );
    assert_eq!(said(attack, "initrd_target"), "active");
    assert!(
        said(attack, "mapper")
            .split_whitespace()
            .any(|m| m == "root"),
        "the root device-mapper target is open: {}",
        said(attack, "mapper")
    );
    assert_eq!(
        said(attack, "sysroot")
            .split_whitespace()
            .collect::<Vec<_>>(),
        ["/dev/mapper/root", "btrfs"],
        "the decrypted root is mounted"
    );
    assert_eq!(said(attack, "etc"), "present");
    // PCR 11 is the value from entering the initrd, the one the signed policy releases the key for.
    assert_eq!(hex(said(attack, "pcr11")), pcr_11(&uki(), &MAIN, 1));
}
