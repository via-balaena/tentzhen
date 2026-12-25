//! The fab verifier's judge (`docs/fab-security.md`): each computer's TPM quote, checked
//! against the key it enrolled and the challenge the verifier sent, then compared with the snapshot
//! taken when the fab was left. There is no hardware and no OS here. The verifier's firmware on
//! Tock is to give it the hub's answers and show what it returns.
//!
//! The rules, step 1a of "Getting to v1.0":
//!
//! - A quote is refused unless the computer's enrolled key signed it (ECDSA P-256 over SHA-256),
//!   it is a TPM's quote (`TPM_GENERATED_VALUE`, `TPM_ST_ATTEST_QUOTE`), it carries the challenge
//!   just sent, it covers exactly the SHA-256 PCRs 0 to 10, and the PCR values the hub passed on
//!   hash to the digest inside it ([`check_quote`]).
//! - The boot event log the hub passes on is refused unless it is a TCG crypto-agile log that
//!   replays to the quoted PCRs 0 to 9; then each of those PCRs is the reference's if its entries
//!   are the reference's digests, in order, none missing and none more ([`check_log`], step 1b).
//! - A checked quote is judged against the snapshot by the findings table, in its order: a changed
//!   reset or restart count is red, a changed PCR, or a PCR from 0 to 9 that isn't the reference's,
//!   is red, a changed TPM firmware version is red, a clock gone backwards is amber, and anything
//!   else is green ([`judge`]).
//! - A computer that is off while no one is there is judged at its first boot since the snapshot
//!   by the power-on table, in its order: a reset count other than one more, a restart count
//!   other than its key's at boot, or a Clock advanced past the time its shutdown and that boot
//!   may take is red, a PCR from 0 to 9
//!   that isn't the reference's is red, a changed TPM firmware version is red, a clock gone
//!   backwards, or not safe, is amber, and anything else is green ([`judge_power_on`]).
//! - Every computer the verifier enrolled is judged, from its own list, whatever the hub sends: one
//!   with no answer is red, and so is one with more than one ([`check_in`]).
//!
//! Kani checks (`proofs`) that the boot event log's reader, which reads the log as the hub passes
//! it on, never panics within its harnesses' bounds, and the order of both findings tables, for
//! any snapshot and any quote (step 2).
//!
//! IMA (step 1c) is not here yet.

#![cfg_attr(not(test), no_std)]

use p256::ecdsa::{Signature, VerifyingKey, signature::hazmat::PrehashVerifier};
use sha2::{Digest as _, Sha256};
use tpm2_protocol::TpmUnmarshal;
use tpm2_protocol::data::{TpmAlgId, TpmsAttest, TpmtSignature, TpmuAttest, TpmuSignature};

/// PCRs 0 to 10: the firmware's, the boot loader's and the kernel's (0 to 9), and IMA's (10).
pub const PCRS: usize = 11;

/// PCRs 0 to 9, the ones the boot event log replays.
pub const BOOT_PCRS: usize = 10;

/// A SHA-256 digest.
pub type Digest = [u8; 32];

/// The PCR selection every quote must carry: the SHA-256 bank, PCRs 0 to 10, as three bytes.
const SELECTION: [u8; 3] = [0xFF, 0x07, 0x00];

/// Why a quote is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The signature isn't a SHA-256 ECDSA signature by the computer's enrolled key over the quote.
    Signature,
    /// The signed bytes aren't a TPM's quote.
    NotAQuote,
    /// The quote carries some other challenge than the one just sent.
    Challenge,
    /// The quote covers other PCRs, or another bank, than SHA-256 PCRs 0 to 10.
    Selection,
    /// The PCR values passed on don't hash to the digest the quote signs.
    PcrValues,
    /// The boot event log isn't a TCG crypto-agile log the verifier reads, or doesn't replay to the
    /// quoted PCRs 0 to 9.
    EventLog,
}

/// What a checked quote says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Quoted {
    pub reset_count: u32,
    pub restart_count: u32,
    /// Milliseconds the TPM has been powered, as it counts them.
    pub clock: u64,
    /// Whether Clock is safe: it is clear after a non-orderly shutdown, until Clock is next saved
    /// (TPM 2.0 Library Part 1, Revision 01.59, §36.3).
    pub safe: bool,
    pub firmware_version: u64,
    pub pcrs: [Digest; PCRS],
}

/// Checks one quote. `attest` is the TPMS_ATTEST the TPM signed, `signature` its TPMT_SIGNATURE,
/// and `pcrs` the values of PCRs 0 to 10 the hub passed on with them.
///
/// # Errors
///
/// Returns why the quote is refused, by the first rule it breaks in the module's order.
pub fn check_quote(
    key: &VerifyingKey,
    challenge: &[u8; 32],
    attest: &[u8],
    signature: &[u8],
    pcrs: &[Digest; PCRS],
) -> Result<Quoted, Refused> {
    let signature = ecdsa_sha256(signature).ok_or(Refused::Signature)?;
    key.verify_prehash(&Sha256::digest(attest), &signature)
        .map_err(|_| Refused::Signature)?;

    // tpm2-protocol checks the magic, and picks the body's variant by the type, so a body that is
    // a quote's is a TPM_ST_ATTEST_QUOTE.
    let (attest, rest) = TpmsAttest::unmarshal(attest).map_err(|_| Refused::NotAQuote)?;
    let TpmuAttest::Quote(quote) = &attest.attested else {
        return Err(Refused::NotAQuote);
    };
    if !rest.is_empty() {
        return Err(Refused::NotAQuote);
    }
    if &attest.extra_data[..] != challenge {
        return Err(Refused::Challenge);
    }
    let selection = &quote.pcr_select[..];
    if selection.len() != 1
        || selection[0].hash != TpmAlgId::Sha256
        || selection[0].pcr_select[..] != SELECTION
    {
        return Err(Refused::Selection);
    }
    let mut hash = Sha256::new();
    for value in pcrs {
        hash.update(value);
    }
    if hash.finalize()[..] != quote.pcr_digest[..] {
        return Err(Refused::PcrValues);
    }

    let clock = attest.clock_info;
    Ok(Quoted {
        reset_count: clock.reset_count.into(),
        restart_count: clock.restart_count.into(),
        clock: clock.clock.into(),
        safe: clock.safe.into(),
        firmware_version: attest.firmware_version.into(),
        pcrs: *pcrs,
    })
}

/// Reads a TPMT_SIGNATURE as an ECDSA signature with SHA-256, the only kind an enrolled key makes.
fn ecdsa_sha256(bytes: &[u8]) -> Option<Signature> {
    // As for the quote's body, the signature's variant is picked by its algorithm.
    let (signature, rest) = TpmtSignature::unmarshal(bytes).ok()?;
    let TpmuSignature::Ecdsa(ecc) = signature.signature else {
        return None;
    };
    if ecc.hash != TpmAlgId::Sha256 || !rest.is_empty() {
        return None;
    }
    Signature::from_scalars(scalar(&ecc.signature_r)?, scalar(&ecc.signature_s)?).ok()
}

/// A big-endian scalar of at most 32 bytes, padded on the left to 32.
fn scalar(bytes: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    out.get_mut(32usize.checked_sub(bytes.len())?..)?
        .copy_from_slice(bytes);
    Some(out)
}

/// What a computer's boot should extend into each of PCRs 0 to 9: the SHA-256 digests, in order.
pub type Reference<'a> = [&'a [Digest]; BOOT_PCRS];

/// The event log's types and layout: the PC Client Platform Firmware Profile 1.05 r23, §10.
const EV_NO_ACTION: u32 = 0x0000_0003;
const SPEC_ID: &[u8; 16] = b"Spec ID Event03\0";
const ALG_SHA256: u16 = 0x000B;

/// Checks a boot event log, as the hub passed it on, against the quoted PCRs, and returns whether
/// PCRs 0 to 9 are all the reference's.
///
/// Of each entry, the answer rests on its PCR, whether its type is `EV_NO_ACTION` (never extended,
/// §10.4.5), and its SHA-256 digest; the rest need only be readable, and what an entry says it
/// measured is held by no PCR. Entries for PCRs 10 and up aren't this check's. PCR 0 is replayed
/// from zeros: the Startup Locality event, which a reader needs to start PCR 0 right (§10.4.5.3),
/// isn't read, so the log of a TPM started from locality 3 is refused.
///
/// With the reference an exact list for each PCR, the answer is whether the reference, replayed
/// from zeros, gives the quoted PCRs: the log's entries add only the refusal.
///
/// # Errors
///
/// `Refused::EventLog`, if the log can't be read or doesn't replay to `pcrs`.
pub fn check_log(
    log: &[u8],
    pcrs: &[Digest; PCRS],
    reference: &Reference,
) -> Result<bool, Refused> {
    match replay(log, reference) {
        Some((replayed, ours)) if replayed[..] == pcrs[..BOOT_PCRS] => Ok(ours),
        _ => Err(Refused::EventLog),
    }
}

/// The log's SHA-256 digests extended into PCRs 0 to 9 from zeros, and whether each PCR's entries
/// are the reference's; `None` if the log can't be read.
fn replay(log: &[u8], reference: &Reference) -> Option<([Digest; BOOT_PCRS], bool)> {
    let mut pcrs = [[0u8; 32]; BOOT_PCRS];
    let mut ours = Ours::new(*reference);
    read(log, |pcr, digest| {
        let mut hash = Sha256::new();
        hash.update(pcrs[pcr]);
        hash.update(digest);
        pcrs[pcr].copy_from_slice(&hash.finalize());
        ours.see(pcr, digest);
    })?;
    Some((pcrs, ours.end()))
}

/// Reads the log, giving `extend` each PCR from 0 to 9 that an entry extends and the entry's
/// SHA-256 digest, in the log's order; `None` if the log can't be read. Kani checks its two parts,
/// within the bounds their harnesses state (`proofs`, below).
fn read(log: &[u8], extend: impl FnMut(usize, &Digest)) -> Option<()> {
    let mut log = Bytes(log);
    let sizes = spec_id(&mut log)?;
    entries(log, sizes, extend)
}

/// Reads the log's first entry, which is in the SHA-1 log's form (§10.2.1) and whose event is the
/// Spec ID event, and returns the event's list of (algorithm, digest size) pairs (§10.4.5.1). The
/// entry's PCR, type and digest aren't read.
fn spec_id<'a>(log: &mut Bytes<'a>) -> Option<&'a [u8]> {
    log.take(4 + 4 + 20)?;
    let mut spec = Bytes(log.sized()?);
    if spec.take(16)? != SPEC_ID {
        return None;
    }
    spec.take(4 + 4)?; // platformClass, the spec's version and errata, uintnSize
    let algorithms = spec.u32()?;
    spec.take(usize::try_from(algorithms).ok()?.checked_mul(4)?)
}

/// Reads the entries after the Spec ID event to the log's end, for [`read`], with `sizes` that
/// event's list.
fn entries(mut log: Bytes, sizes: &[u8], mut extend: impl FnMut(usize, &Digest)) -> Option<()> {
    while !log.0.is_empty() {
        // A TCG_PCR_EVENT2 (§10.2.2).
        let pcr = log.u32()?;
        let kind = log.u32()?;
        let mut sha256 = None;
        for _ in 0..log.u32()? {
            let algorithm = log.u16()?;
            let digest = log.take(digest_size(sizes, algorithm)?)?;
            if algorithm == ALG_SHA256 {
                if sha256.is_some() {
                    return None;
                }
                sha256 = Some(Digest::try_from(digest).ok()?);
            }
        }
        let digest = sha256?;
        log.sized()?;
        if kind == EV_NO_ACTION || pcr >= BOOT_PCRS as u32 {
            continue;
        }
        extend(pcr as usize, &digest);
    }
    Some(())
}

/// Whether each of PCRs 0 to 9 is the reference's: its digests, given in the log's order, are the
/// reference's, in order, none missing and none more.
struct Ours<'a> {
    reference: Reference<'a>,
    seen: [usize; BOOT_PCRS],
    so_far: bool,
}

impl<'a> Ours<'a> {
    fn new(reference: Reference<'a>) -> Self {
        Self {
            reference,
            seen: [0; BOOT_PCRS],
            so_far: true,
        }
    }

    /// One more digest extended into `pcr`, from 0 to 9.
    fn see(&mut self, pcr: usize, digest: &Digest) {
        self.so_far &= self.reference[pcr].get(self.seen[pcr]) == Some(digest);
        self.seen[pcr] += 1;
    }

    fn end(&self) -> bool {
        self.so_far
            && (self.seen.iter())
                .zip(self.reference)
                .all(|(n, r)| *n == r.len())
    }
}

/// The digest size the Spec ID event gives `algorithm`, from its list of (algorithm, size) pairs.
fn digest_size(sizes: &[u8], algorithm: u16) -> Option<usize> {
    sizes
        .as_chunks::<4>()
        .0
        .iter()
        .find(|s| s[..2] == algorithm.to_le_bytes())
        .map(|s| usize::from(u16::from_le_bytes([s[2], s[3]])))
}

/// The hub's bytes, read little-endian (§10.1, rule 11), refusing to read past their end.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    /// A 32-bit size, then that many bytes.
    fn sized(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()?;
        self.take(usize::try_from(n).ok()?)
    }
}

/// A finding that shows red.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Red {
    /// The reset or restart count changed: the computer restarted.
    Restarted,
    /// A PCR changed since the snapshot, or one from 0 to 9 isn't the reference's.
    BootChainChanged,
    /// The TPM's firmware version changed.
    TpmFirmwareChanged,
    /// A computer that is to be off while no one is there ran: it booted more than once since
    /// the snapshot, or not at all, or its reset count went back (as a TPM2_Clear sets it), or it
    /// resumed, or its TPM was powered longer than one shutdown and one boot take.
    RanWhileAway,
    /// No valid answer: none, more than one, or a refused quote.
    Missing(Option<Refused>),
}

/// What the verifier shows for one computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Green,
    /// The clock went backwards: look into it.
    Amber,
    Red(Red),
}

/// Judges a checked quote against the snapshot taken when the fab was left, and `ours`, whether
/// [`check_log`] found PCRs 0 to 9 the reference's, by the findings table in its order.
#[must_use]
pub fn judge(snapshot: &Quoted, now: &Quoted, ours: bool) -> Verdict {
    if now.reset_count != snapshot.reset_count || now.restart_count != snapshot.restart_count {
        Verdict::Red(Red::Restarted)
    } else if now.pcrs != snapshot.pcrs || !ours {
        Verdict::Red(Red::BootChainChanged)
    } else if now.firmware_version != snapshot.firmware_version {
        Verdict::Red(Red::TpmFirmwareChanged)
    } else if now.clock < snapshot.clock {
        Verdict::Amber
    } else {
        Verdict::Green
    }
}

/// What the verifier holds for a computer that is off while no one is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Off {
    /// The longest its TPM may be powered from the snapshot to the next boot's quote: the
    /// shutdown after the snapshot, and that boot up to its quote.
    pub powered_ms: u64,
    /// The restart count its attestation key signs in a boot with no resume since it started:
    /// zero for a key in the Endorsement hierarchy, and the key's own offset for one in the
    /// storage hierarchy (Part 1, §36.7), read at enrollment from such a boot.
    pub restart_at_boot: u32,
}

/// Judges the first boot of a computer that was off while no one was there against the snapshot
/// taken before it was shut down, and `ours`, whether [`check_log`] found PCRs 0 to 9 the
/// reference's, by the power-on findings table in its order. Clock advances while the TPM is
/// powered, so a boot while no one was there adds its time to it (`tests/swtpm_power.txt`). A
/// TPM2_Clear sets the reset count and Clock back to zero (Part 1, §36.4 and §36.6), so a Clear
/// is caught by the attestation key instead: one in the storage hierarchy is made anew by a
/// Clear, and the enrolled key no longer checks the quote (`tests/swtpm_clear.txt`).
///
/// The counts a storage-hierarchy key signs carry its offset, so "one more" wraps at the top.
/// PCRs aren't compared with the snapshot's: a new boot extends PCR 10 anew.
#[must_use]
pub fn judge_power_on(snapshot: &Quoted, now: &Quoted, ours: bool, off: &Off) -> Verdict {
    let one_boot = now.reset_count == snapshot.reset_count.wrapping_add(1)
        && now.restart_count == off.restart_at_boot
        && now.clock.saturating_sub(snapshot.clock) <= off.powered_ms;
    if !one_boot {
        Verdict::Red(Red::RanWhileAway)
    } else if !ours {
        Verdict::Red(Red::BootChainChanged)
    } else if now.firmware_version != snapshot.firmware_version {
        Verdict::Red(Red::TpmFirmwareChanged)
    } else if now.clock < snapshot.clock || !now.safe {
        Verdict::Amber
    } else {
        Verdict::Green
    }
}

/// Whether a computer stays on while no one is there, or is off and is judged at its first boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Judged by [`judge`]: any restart since the snapshot is red.
    OnWhileAway,
    /// Judged by [`judge_power_on`], with what it holds for the computer.
    OffWhileAway(Off),
}

/// A computer the verifier enrolled, with what it held when the fab was left.
pub struct Enrolled<'a> {
    /// The number the verifier gave it at enrollment.
    pub id: u16,
    pub key: VerifyingKey,
    pub snapshot: Quoted,
    pub reference: Reference<'a>,
    /// The challenge sent to it for this check.
    pub challenge: [u8; 32],
    pub mode: Mode,
}

/// One answer the hub passed on, for the computer it names.
pub struct Answer<'a> {
    pub id: u16,
    pub attest: &'a [u8],
    pub signature: &'a [u8],
    pub pcrs: [Digest; PCRS],
    /// Its boot event log.
    pub log: &'a [u8],
}

/// Judges every enrolled computer, from the verifier's own list, writing each verdict into
/// `verdicts` in the list's order. An answer naming a computer that isn't enrolled changes nothing.
///
/// # Panics
///
/// If `verdicts` is not as long as `enrolled`.
pub fn check_in(enrolled: &[Enrolled], answers: &[Answer], verdicts: &mut [Verdict]) {
    assert_eq!(enrolled.len(), verdicts.len());
    for (computer, verdict) in enrolled.iter().zip(verdicts.iter_mut()) {
        let mut mine = answers.iter().filter(|a| a.id == computer.id);
        *verdict = match (mine.next(), mine.next()) {
            (Some(a), None) => match check_quote(
                &computer.key,
                &computer.challenge,
                a.attest,
                a.signature,
                &a.pcrs,
            )
            .and_then(|now| {
                check_log(a.log, &now.pcrs, &computer.reference).map(|ours| (now, ours))
            }) {
                Ok((now, ours)) => match computer.mode {
                    Mode::OnWhileAway => judge(&computer.snapshot, &now, ours),
                    Mode::OffWhileAway(off) => judge_power_on(&computer.snapshot, &now, ours, &off),
                },
                Err(why) => Verdict::Red(Red::Missing(Some(why))),
            },
            _ => Verdict::Red(Red::Missing(None)),
        };
    }
}

/// Kani's harnesses: the boot event log's reader, in its two parts, on any bytes up to a bound, and
/// the findings table, for any snapshot and any quote. Each `kani::cover!` is a case its harness
/// must reach, and the Quality Gate's step fails on one not reached.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// The most bytes of a log's first entry, with the Spec ID event, in
    /// `any_spec_id_event_is_read_or_refused_without_a_panic`.
    const FIRST: usize = 128;

    #[kani::proof]
    #[kani::unwind(17)]
    fn any_spec_id_event_is_read_or_refused_without_a_panic() {
        let bytes: [u8; FIRST] = kani::any();
        let len: usize = kani::any_where(|n| *n <= FIRST);
        let mut log = Bytes(&bytes[..len]);
        // Read, it is at the offsets the qemu tests' own reader uses on real logs
        // (`tests/qemu_boots.rs`): after the first entry's PCR, type and SHA-1 digest, its size,
        // the signature, 8 bytes, the number of algorithms and their list; the log goes on after
        // it.
        if let Some(sizes) = spec_id(&mut log) {
            let u32_at = |at: usize| {
                u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
                    as usize
            };
            assert!(bytes[32..48] == *SPEC_ID);
            assert!(sizes.as_ptr() == bytes[60..].as_ptr() && sizes.len() == 4 * u32_at(56));
            let rest = 32 + u32_at(28);
            assert!(log.0.as_ptr() == bytes[rest..].as_ptr() && log.0.len() == len - rest);
            kani::cover!(sizes.len() == 8);
        }
    }

    /// The most bytes after the Spec ID event in
    /// `any_entries_after_a_spec_id_event_are_read_or_refused_without_a_panic`: two whole entries
    /// of the smallest kind, one SHA-256 digest and an empty event.
    const AFTER: usize = 2 * (12 + 2 + 32 + 4);

    #[kani::proof]
    #[kani::unwind(6)]
    fn any_entries_after_a_spec_id_event_are_read_or_refused_without_a_panic() {
        // The Spec ID event lists two banks, of any algorithms, each of 20 to 64 bytes.
        let banks: [(u16, u16); 2] = kani::any();
        let mut sizes = [0u8; 8];
        for (k, (algorithm, size)) in banks.iter().enumerate() {
            kani::assume((20..=64).contains(size));
            sizes[4 * k..4 * k + 2].copy_from_slice(&algorithm.to_le_bytes());
            sizes[4 * k + 2..4 * k + 4].copy_from_slice(&size.to_le_bytes());
        }
        let bytes: [u8; AFTER] = kani::any();
        let len: usize = kani::any_where(|n| *n <= AFTER);
        let mut extended = 0;
        let read = entries(Bytes(&bytes[..len]), &sizes, |pcr, _| {
            assert!(pcr < BOOT_PCRS);
            extended += 1;
        });
        kani::cover!(read.is_some() && extended == 2);
    }

    /// The findings table (`docs/fab-security.md`, "Each check, leaving and coming back"): the
    /// verdict is the first of `judge`'s rows that holds, in the table's order. The IMA row isn't
    /// built, and "no valid answer" is `check_in`'s.
    #[kani::proof]
    fn each_verdict_is_the_first_row_of_the_findings_table_that_holds() {
        let (snapshot, now): (Quoted, Quoted) = (kani::any(), kani::any());
        let ours: bool = kani::any();
        let rows = [
            (
                now.reset_count != snapshot.reset_count
                    || now.restart_count != snapshot.restart_count,
                Verdict::Red(Red::Restarted),
            ),
            (
                now.pcrs != snapshot.pcrs || !ours,
                Verdict::Red(Red::BootChainChanged),
            ),
            (
                now.firmware_version != snapshot.firmware_version,
                Verdict::Red(Red::TpmFirmwareChanged),
            ),
            (now.clock < snapshot.clock, Verdict::Amber),
            (true, Verdict::Green),
        ];
        let first = rows.iter().find(|(holds, _)| *holds).unwrap().1;
        assert!(judge(&snapshot, &now, ours) == first);
        kani::cover!(first == Verdict::Green);
    }

    /// The power-on findings table (`docs/fab-security.md`, "Off while no one is there"): the
    /// verdict is the first of `judge_power_on`'s rows that holds, in the table's order.
    #[kani::proof]
    fn each_power_on_verdict_is_the_first_row_of_its_table_that_holds() {
        let (snapshot, now): (Quoted, Quoted) = (kani::any(), kani::any());
        let (ours, off): (bool, Off) = (kani::any(), kani::any());
        let one_more = if snapshot.reset_count == u32::MAX {
            now.reset_count == 0
        } else {
            now.reset_count == snapshot.reset_count + 1
        };
        let powered = now.clock > snapshot.clock && now.clock - snapshot.clock > off.powered_ms;
        let rows = [
            (
                !one_more || now.restart_count != off.restart_at_boot || powered,
                Verdict::Red(Red::RanWhileAway),
            ),
            (!ours, Verdict::Red(Red::BootChainChanged)),
            (
                now.firmware_version != snapshot.firmware_version,
                Verdict::Red(Red::TpmFirmwareChanged),
            ),
            (now.clock < snapshot.clock || !now.safe, Verdict::Amber),
            (true, Verdict::Green),
        ];
        let first = rows.iter().find(|(holds, _)| *holds).unwrap().1;
        assert!(judge_power_on(&snapshot, &now, ours, &off) == first);
        kani::cover!(first == Verdict::Green);
    }
}

#[cfg(test)]
mod tests {
    /// Kani runs only a function marked `#[kani::proof]`, so a harness that lost its mark would
    /// stop running and nothing would fail. Every function in `proofs` has it.
    #[test]
    fn every_function_in_proofs_is_a_kani_harness() {
        let (_, proofs) = include_str!("lib.rs").split_once("\nmod proofs {").unwrap();
        let (proofs, _) = proofs.split_once("\n}\n").unwrap();
        let lines: Vec<&str> = proofs.lines().map(str::trim).collect();
        let mut harnesses = 0;
        for (i, line) in lines.iter().enumerate() {
            if line.starts_with("fn ") {
                let marks = lines[..i].iter().rev().take_while(|l| l.starts_with("#["));
                assert!(marks.into_iter().any(|l| *l == "#[kani::proof]"), "{line}");
                harnesses += 1;
            }
        }
        assert_eq!(harnesses, 4);
    }
}
