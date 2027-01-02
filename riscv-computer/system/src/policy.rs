//! The system's policy, and the check that its description keeps to it, in the terms seL4's
//! integrity proof is stated in (l4v at dae24f4c: `proof/access-control/Types.thy`, `Access.thy`
//! and `proof/dpolicy/Dpolicy.thy`). A policy names labels, says which of the description's objects
//! each label holds, and lists what one label may do to another: an authority graph (`auth_graph`,
//! `Types.thy`).
//!
//! [`check`] computes what the description's capabilities confer, as `cdl_state_objs_to_policy`
//! does for a capDL state: each capability gives its holder the authority `cdl_cap_auth_conferred`
//! says over each object `cdl_obj_refs` says it refers to. It maps that through the labels, and
//! requires what one label gets over another to be the policy: nothing more, which would be
//! authority the policy doesn't give, and nothing less, which would be an allowance nothing uses
//! (l4v's `pcs_refined` asks only for nothing more). What a label may do to its own objects is not
//! in a policy: it is what the description gives it. [`check`] also requires the policy to be well
//! formed, as `policy_wellformed` says (`Access.thy`), with no interrupts, for each label that holds
//! a thread, as the subject, the one label that may do anything to itself.
//!
//! It refuses what it has no case for, so that the case is written, from l4v, before a description
//! uses it: an object of a kind [`slots`] has no case for, a capability [`conferred`] doesn't take,
//! and a capability naming an object of another kind. Interrupts and ASIDs are among them: their
//! capabilities and objects are refused, and what a description says of either beside its objects.
//!
//! In two places it takes a frame's capability otherwise than l4v's definition, which is about the
//! capabilities seL4 holds and not about a description of them. l4v ignores whether a page may be
//! executed (`ArchAccess.thy`), so a capability to run a page and not to read it would confer
//! nothing; [`conferred`] refuses a frame's capability without Read. And a thread's IPC buffer is
//! given to seL4 with every right, whatever the description says, so it confers Read and Write.
//!
//! Domains are as `pcs_refined` and l4v's confidentiality theorem ask
//! (`cdl_tcb_domain_map_wellformed`, `Dpolicy.thy`; `pas_domains_distinct`,
//! `proof/infoflow/InfoFlow.thy`): a policy names the one domain each label that holds a thread
//! runs in, one label to a domain, and [`check`] requires each thread of the description to be in
//! its label's ([`domains`]). l4v lets a label run in several domains; a policy here names one.
//! Domain 0, [`INITIALIZER_DOMAIN`], is the initializer's: seL4 starts its thread there
//! (`create_initial_thread`, `boot.c`), and l4v puts the idle thread there too, in
//! `default_domain`, which is 0 (`domidle`, `Dpolicy.thy`; `Structures_A.thy`). So no label may
//! name it, and a thread the description sets no domain for is in it: seL4 gives a new thread the
//! domain it is made in (`createObject`, `objecttype.c`), and that is 0 until the initializer
//! starts the description's domain schedule (seL4's first schedule runs domain 0 alone: `boot.c`),
//! the last thing it does. Those rules are l4v's two, a label's domain and one label to a domain,
//! applied where seL4 puts threads; the rest are the check's own. A label that names a domain but
//! holds no thread is refused, as an allowance nothing uses is, where l4v lets a domain with no
//! thread be any label's. A domain past the kernel's [`NUM_DOMAINS`] is refused, which seL4 would
//! refuse at boot. And the description's domain schedule is to run every domain the policy names
//! and never the initializer's ([`schedule`]). seL4 runs only the current domain's threads
//! (`chooseThread`, `src/kernel/thread.c`), so a domain the schedule leaves out never runs its
//! threads; and with a schedule that ran domain 0 too, the initializer, with its capabilities, ran
//! again: on a debug kernel, it logged that it was done (2026-12-04). How long each domain runs
//! is checked for a label that says how long: `runs`, the kernel ticks its domain is to run in
//! each round of the schedule, at the least, and `waits`, the most it is to wait between two of
//! its turns ([`shares`]). For a label that says neither, it is not checked.
//!
//! rust-sel4's initializer is in the graph as a label of its own, [`INITIALIZER`], which holds no
//! object of the description. It makes the objects, but for the frames `add-spec` embeds in its own
//! image (`can_embed`, `types/src/transform.rs`), each original with every right (seL4's
//! `createObject`, `objecttype.c`); copies or mints each capability in a CNode from its original
//! (`init_cspaces`); and, last, starts the description's domain schedule, keeping its capabilities
//! (`initialize.rs`, rust-sel4 at f631577e). It then suspends itself, or, under a schedule that
//! doesn't run its domain, as step 0's doesn't, runs no more, since seL4 switches domains as the
//! schedule starts (`invokeDomainScheduleSetStart`, `domain.c`). An original of an endpoint confers
//! every authority over its label, and one of a notification Receive, and with either, no policy is
//! well formed for a partition: the subject may do anything to itself (`policy_wellformed`'s second
//! clause), Grant among it, so whatever else receives on its label, or grants to it while it
//! receives there, needs Control both ways with it (the third), and the subject may control only
//! itself (the first)
//! (`with_what_the_unchanged_initializer_keeps_step0_s_policy_is_not_well_formed`). So our change
//! to the initializer (riscv-computer/initializer) deletes those originals before the threads
//! start, and [`check`] refuses an endpoint or a notification that no CNode holds, which that would
//! delete. Over the system's objects, what it keeps confers only Control, Read and Write
//! (`cdl_cap_auth_conferred`): [`check`] asks [`conferred`] what each original it keeps confers,
//! and refuses more; the untyped capabilities it keeps from placing objects at fixed addresses
//! (`hold_slots.rs`) confer Control. The derivation tree's edges (`csbta_cdt`,
//! `csbta_cdt_transferable`), which a description doesn't have, all run from it, since every
//! capability the description places is made from its originals, and give DeleteDerived, and
//! Control unless the copy is transferable. Its ASID pool, from which it gives every address space
//! its ASID (`init_asids`), gives AAuth over those ASIDs (`csata_asidpool`). Over its own label it
//! has every authority, by the master reply capability seL4 gives its thread (`setupReplyMaster`,
//! seL4's `boot.c`; `MasterReplyCap`). [`check`] gives it [`INITIALIZER_KEEPS`] over every label of
//! the policy and every authority over its own, and judges each subject's well-formedness with
//! that. With those, a policy well formed without the initializer stays well formed, as read from
//! `policy_wellformed`: no label has authority over the initializer, since a policy may not name
//! it, and a domain capability, which would give it, gives an edge no policy can allow
//! ([`derive`]); so the clauses on Grant, Receive, Call and Reply meet the initializer only in its
//! edges to itself, which carry every authority, and DeleteDerived stays transitive, since it has
//! that over every label.
//!
//! Where an object is, a policy in l4v's terms doesn't say: a label holds objects by their names.
//! But memory at a device's address is the device, so [`placed`] holds each object the description
//! puts at a fixed address (`paddr`, which only frames and untyped objects have) to the platform
//! the kernel is built for, as seL4's build lists it ([`Platform`]). In RAM it may be anywhere.
//! Outside RAM, each of its addresses is to be in a page of a device its label names, by the
//! device's path in the kernel's device tree, and every device whose registers it is over is to be
//! one its label names. A device a label names is to be in the tree, in memory seL4 hands out as
//! device memory, which leaves out RAM and the devices the kernel keeps for itself, and to have an
//! object of its label at it; and no device is named twice. The initializer makes the root objects
//! (`root_objects`) at no fixed address in RAM, and each object an untyped object covers inside
//! that untyped object, wherever that is (`create_objects`, `initialize.rs`: read); so [`placed`]
//! refuses an untyped object outside RAM that covers any, which it has no case for. With that, no
//! label of the policy holds memory at a device's address that the policy doesn't name for it, and
//! a partition reaches that memory only as the policy allows it over that label. The initializer
//! makes each root object at a fixed address at the next free address of the untyped memory it
//! walks through, without comparing that with the description's (the crate's doc), so [`placed`]
//! refuses one that it would make elsewhere: one that isn't a root object, one after a root object
//! at no fixed address, below the end of the one before it, or at an address that isn't a multiple
//! of its size, which seL4 aligns it to (`alignUp`, `src/object/untyped.c`).
//!
//! Left out of `pcs_refined`: interrupts, and of ASIDs all but the initializer's AAuth
//! (`cdl_state_irqs_to_policy`, `csata_asid` and `csata_asid_lookup` in
//! `cdl_state_asids_to_policy`). Left out besides: two of what l4v's
//! confidentiality theorem assumes of the system (`valid_initial_state_noenabled`, `ADT_IF.thy`),
//! which it doesn't meet; whether it meets the rest is not checked. Every label but `SilcLabel`,
//! l4v's label for capabilities shared between labels, which is in no domain, is to be well formed
//! as the subject (`pas_wellformed_noninterference`, `proof/infoflow/PasUpdates.thy`): the
//! initializer's label, which its thread in domain 0 puts in a domain, is not, with Control over
//! every label (`the_initializer_s_label_is_not_well_formed_as_the_subject`). And no slot is to
//! hold a domain capability or IRQ control (`domain_sep_inv False`,
//! `proof/access-control/DomainSepInv.thy`): the initializer keeps both, as seL4 gives them to it
//! (`create_domain_cap`, `src/kernel/boot.c`; `init_irqs`, `src/arch/riscv/kernel/boot.c`),
//! deleting neither (`initialize.rs`; our change): read, not tested.
//!
//! A namespace is the check's own too, and nothing of l4v's. A policy may say, for a label whose
//! thread speaks 9P to a server through two pages, which server, by which pages, under what
//! letter, and which of the server's files are in its root ([`Namespace`]). What a server shows
//! on a channel is the server's to keep, and it is told what in a register the description sets
//! (`tentzhen-console`, `Views::from_word`); so [`namespaces`] holds each server's thread and
//! each client's to what the policy says: the channel the server marks with a client's letter is
//! by that client's pages, where the server finds them, and shows that client's files; and the
//! client is told that letter, and maps those pages where it looks for them, to write where it
//! writes. What more than that each may do to the pages is the authority graph's, above. That the
//! server's program keeps to the word it is told is not the check's.
//!
//! This code is `tested` against l4v's definitions, not proved to match them.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use sel4_capdl_initializer_types::{
    Cap, CapSlot, CapTableEntry, DomainSchedDuration, DomainSchedEntry, InputSpec, Object,
    ObjectId, Rights, Word, cap, object as obj,
};
use serde::Deserialize;
use tentzhen_console::Views;
use tentzhen_partition_abi as abi;

use crate::PAGE;
use crate::platform::Platform;

/// What one label can do to another (`datatype auth`, `Types.thy`). `AAuth` is RISC-V's one
/// architecture authority, `AAuth ASIDPoolMapsASID` (`RISCV64/ArchAccess.thy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub enum Auth {
    Control,
    Receive,
    SyncSend,
    Notify,
    Reset,
    Grant,
    Call,
    Reply,
    Write,
    Read,
    DeleteDerived,
    AAuth,
}

/// Every authority: l4v's `UNIV`, on RISC-V.
pub const EVERY_AUTH: [Auth; 12] = [
    Auth::Control,
    Auth::Receive,
    Auth::SyncSend,
    Auth::Notify,
    Auth::Reset,
    Auth::Grant,
    Auth::Call,
    Auth::Reply,
    Auth::Write,
    Auth::Read,
    Auth::DeleteDerived,
    Auth::AAuth,
];

/// Step 0's policy.
pub const STEP0: &str = include_str!("../step0-policy.toml");

/// Step 1's policy.
pub const STEP1: &str = include_str!("../step1-policy.toml");

/// Step 3's policy, on QEMU: three partitions, each to run and to wait as it says.
pub const STEP3: &str = include_str!("../step3-policy.toml");
/// Step 3's policy on the board: [`STEP3`]'s, but for the clock, which is the chip's timer, and
/// which the timekeeper may write too.
pub const STEP3_STAR64: &str = include_str!("../step3-star64-policy.toml");

/// Step 4's policy, on QEMU and on the board alike: the two have their serial port at one
/// place in their device trees, and step 4 holds no other device.
pub const STEP4: &str = include_str!("../step4-policy.toml");

/// The policy of step 4's control, whose description gives the two clients' channels each
/// other's files: step 4's, but for what its two namespaces show.
pub const STEP4_TURNED: &str = include_str!("../step4-turned-policy.toml");

/// The pump guard's stage 1 policy, on QEMU.
pub const GUARD1: &str = include_str!("../guard1-policy.toml");
/// The pump guard's stage 1 policy, on the board: [`GUARD1`]'s, but for the clock, which is the
/// chip's timer, and which the pump side may write too.
pub const GUARD1_STAR64: &str = include_str!("../guard1-star64-policy.toml");
/// The policy of the control for the pump guard's Takeover: [`GUARD1`]'s, and the outside program
/// allowed to read and write the controller's port. Nothing is to be built to it but that control.
pub const GUARD1_BREACHED: &str = include_str!("../guard1-breached-policy.toml");
/// The same for the board: [`GUARD1_STAR64`]'s, and that allowance.
pub const GUARD1_BREACHED_STAR64: &str = include_str!("../guard1-breached-star64-policy.toml");

/// The brain's that docks to machines, on QEMU (`docs/machine-dock.md`, stage 2). Its Takeover is
/// held to it too.
pub const BRAIN: &str = include_str!("../brain-policy.toml");
/// The brain's on the board: [`BRAIN`]'s, but for the clock, which is the chip's timer, and which
/// the guard may write too.
pub const BRAIN_STAR64: &str = include_str!("../brain-star64-policy.toml");
/// The brain's with its machine at the end of a serial line, on the board: [`BRAIN_STAR64`]'s, but
/// that there is no table, and that the guard has the line's port and the table's time.
pub const BRAIN_LINE_STAR64: &str = include_str!("../brain-line-star64-policy.toml");
/// The brain's whose guard feeds the chip's watchdog, on the board: [`BRAIN_STAR64`]'s, and after
/// it the watchdog's page, which the guard alone may read and write
/// (`brain-watched-star64-policy.toml`, which holds what is added and no more).
pub const BRAIN_WATCHED_STAR64: &str = concat!(
    include_str!("../brain-star64-policy.toml"),
    include_str!("../brain-watched-star64-policy.toml")
);
/// The brain's whose table part sets the chip's pulses, on the board: [`BRAIN_STAR64`]'s, and
/// after it the pulse block's page, which the table part alone may read and write
/// (`brain-pulsed-star64-policy.toml`, which holds what is added and no more).
pub const BRAIN_PULSED_STAR64: &str = concat!(
    include_str!("../brain-star64-policy.toml"),
    include_str!("../brain-pulsed-star64-policy.toml")
);
/// The brain's Takeover's control's: [`BRAIN`]'s, but that the app may write the guard's page for
/// the machine.
pub const BRAIN_REACHED: &str = include_str!("../brain-reached-policy.toml");

/// The label [`check`] gives rust-sel4's initializer, which a policy may not name.
pub const INITIALIZER: &str = "initializer";

/// What the initializer keeps over every label of the policy once it is done, with our change:
/// see the module's doc. Over its own label it has every authority ([`with_initializer`]).
pub const INITIALIZER_KEEPS: [Auth; 5] = [
    Auth::Control,
    Auth::Read,
    Auth::Write,
    Auth::DeleteDerived,
    Auth::AAuth,
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub label: Vec<Label>,
    #[serde(default)]
    pub allow: Vec<Allow>,
    #[serde(default)]
    pub namespace: Vec<Namespace>,
}

/// One client's namespace: the server it reaches, the two pages it reaches it by, the letter
/// the server knows it by, and the server's files in its root. See [`namespaces`].
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Namespace {
    /// The client's label.
    pub of: String,
    /// The server's label.
    pub at: String,
    /// The label of the client's page, where it writes what it asks.
    pub asks: String,
    /// The label of the server's page for the client, where it writes what it tells it.
    pub told: String,
    /// The letter the server marks the client's lines with, and the client is told is its name.
    pub mark: String,
    /// The server's files in the client's root, by name.
    pub shows: Vec<String>,
}

/// A label and the objects it holds, by name: a name ending in `*` is every object whose name
/// starts with what comes before it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Label {
    pub name: String,
    pub objects: Vec<String>,
    /// The scheduler domain its threads run in (`pasDomainAbs`, `Types.thy`): see [`domains`].
    pub domain: Option<u8>,
    /// How many kernel ticks its domain is to run in each round of the schedule, at the least:
    /// see [`schedule`]. The check's own; l4v's policy has no time.
    pub runs: Option<u64>,
    /// How many kernel ticks its domain is to wait between two of its turns, at the most.
    pub waits: Option<u64>,
    /// The devices its objects may be at, by their paths in the kernel's device tree: see
    /// [`placed`].
    #[serde(default)]
    pub devices: Vec<String>,
}

/// What `from` may do to `to`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allow {
    pub from: String,
    pub to: String,
    pub auth: Vec<Auth>,
}

/// An edge of an authority graph.
pub type Edge<T> = (T, Auth, T);

/// The domain seL4 starts its initial thread in (`create_initial_thread`, `src/kernel/boot.c`), the
/// initializer's, and the one each thread it makes starts in: see [`domains`].
pub const INITIALIZER_DOMAIN: u8 = 0;

/// The domains the kernel has, 0 to 15: the verified configuration's `KernelNumDomains`, which the
/// build tool's config check holds the kernel to (`the_check_s_domains_are_the_kernel_s`, in
/// xtask). seL4 refuses to put a thread in a domain past them (`decodeDomainSetSetInvocation`,
/// `src/object/domain.c`).
pub const NUM_DOMAINS: u8 = 16;

/// How many slots a page table has: nine bits of an address choose one, at each level (Sv39).
const TABLE_SLOTS: u32 = 512;

/// Reads a policy, and refuses one that names a label twice, in other than lowercase, or
/// [`INITIALIZER`], or gives two labels one domain, or a label [`INITIALIZER_DOMAIN`] or one past
/// [`NUM_DOMAINS`], or says how long a label with no domain runs or waits, or names a device
/// twice, in one label or in two, or allows between labels it doesn't name, from a label to
/// itself, or nothing; or has a namespace that is not of four labels of the policy, the client
/// and the server each with a domain, or a label's second, or whose mark is not one lowercase
/// letter or digit that no other namespace at its server has, or that is by a page another
/// namespace is by, or shows a file twice.
pub fn load(text: &str) -> Result<Policy, String> {
    let policy: Policy = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut names = BTreeSet::new();
    let mut domains = BTreeMap::new();
    let mut devices = BTreeMap::new();
    for label in &policy.label {
        if label.name == INITIALIZER {
            return Err(format!(
                "label {INITIALIZER:?}: the check's own, for rust-sel4's initializer"
            ));
        }
        let good = !label.name.is_empty()
            && label
                .name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !good || !names.insert(label.name.as_str()) {
            return Err(format!("label {:?}: not a new lowercase name", label.name));
        }
        if let Some(d) = label.domain {
            if d >= NUM_DOMAINS {
                return Err(format!(
                    "label {}: domain {d} is past the kernel's {NUM_DOMAINS}",
                    label.name
                ));
            }
            if d == INITIALIZER_DOMAIN {
                return Err(format!(
                    "label {}: domain {d} is the initializer's and the idle thread's",
                    label.name
                ));
            }
            if let Some(other) = domains.insert(d, label.name.as_str()) {
                return Err(format!(
                    "label {}: domain {d} is {other}'s: one label to a domain",
                    label.name
                ));
            }
        }
        if label.domain.is_none() && (label.runs.is_some() || label.waits.is_some()) {
            return Err(format!(
                "label {}: how long it runs or waits, and no domain to",
                label.name
            ));
        }
        for device in &label.devices {
            if let Some(other) = devices.insert(device.as_str(), label.name.as_str()) {
                return Err(format!(
                    "device {device}: named by {other} and by {}: once, by one label",
                    label.name
                ));
            }
        }
    }
    let mut pairs = BTreeSet::new();
    for allow in &policy.allow {
        let (from, to) = (allow.from.as_str(), allow.to.as_str());
        if !names.contains(from) || !names.contains(to) || from == to {
            return Err(format!(
                "allow {from} -> {to}: not two labels of this policy"
            ));
        }
        let auths: BTreeSet<Auth> = allow.auth.iter().copied().collect();
        if auths.is_empty() || auths.len() != allow.auth.len() || !pairs.insert((from, to)) {
            return Err(format!(
                "allow {from} -> {to}: once per pair, each auth once"
            ));
        }
    }
    let (mut clients, mut marks, mut paged) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for n in &policy.namespace {
        let (of, at) = (n.of.as_str(), n.at.as_str());
        let parts = [of, at, n.asks.as_str(), n.told.as_str()];
        let distinct: BTreeSet<&str> = parts.into_iter().collect();
        if distinct.len() != parts.len() || parts.iter().any(|l| !names.contains(l)) {
            return Err(format!("namespace of {of}: not four labels of this policy"));
        }
        if [of, at].iter().any(|l| !domains.values().any(|d| d == l)) {
            return Err(format!(
                "namespace of {of}: it and its server, {at}, are each to name a domain"
            ));
        }
        if !clients.insert(of) {
            return Err(format!("namespace of {of}: one to a label"));
        }
        let letter =
            matches!(n.mark.as_bytes(), [b] if b.is_ascii_lowercase() || b.is_ascii_digit());
        if !letter || !marks.insert((at, n.mark.as_str())) {
            return Err(format!(
                "namespace of {of}: its mark, {:?}, is to be one lowercase letter or digit, and no other's at {at}",
                n.mark
            ));
        }
        if !paged.insert(n.asks.as_str()) || !paged.insert(n.told.as_str()) {
            return Err(format!(
                "namespace of {of}: by a page another namespace is by"
            ));
        }
        let shown: BTreeSet<&str> = n.shows.iter().map(String::as_str).collect();
        if shown.len() != n.shows.len() {
            return Err(format!("namespace of {of}: a file shown twice"));
        }
    }
    Ok(policy)
}

/// `cap_rights_to_auth` (`Access.thy`).
fn rights_to_auth(r: &Rights, sync: bool) -> BTreeSet<Auth> {
    if r.grant {
        return EVERY_AUTH.into();
    }
    let mut auth = BTreeSet::from([Auth::Reset]);
    if r.read {
        auth.insert(Auth::Receive);
    }
    if r.write {
        auth.insert(if sync { Auth::SyncSend } else { Auth::Notify });
    }
    if r.grant_reply && r.write {
        auth.insert(Auth::Call);
    }
    auth
}

/// What a capability confers, as `cdl_cap_auth_conferred` says (`Dpolicy.thy`), held in slot
/// `slot` of a thread's control block when `in_tcb`. A capability it has no case for here is
/// refused, so that the case is written, from l4v, before a description uses it.
pub fn conferred(cap: &Cap, in_tcb: bool, slot: CapSlot) -> Result<BTreeSet<Auth>, String> {
    Ok(match cap {
        // A thread's bound notification is `BoundNotificationCap` in capDL.
        Cap::Notification(_) if in_tcb && slot == obj::Tcb::SLOT_BOUND_NOTIFICATION => {
            BTreeSet::from([Auth::Receive, Auth::Reset])
        }
        Cap::Endpoint(c) => rights_to_auth(&c.rights, true),
        Cap::Notification(c) => rights_to_auth(
            &Rights {
                grant: false,
                grant_reply: false,
                ..c.rights
            },
            false,
        ),
        // The initializer gives a thread its IPC buffer by the frame's original, which has every
        // right, whatever the description's capability says (`init_tcbs`, `initialize.rs`), and
        // seL4 reads and writes that frame for the thread (`lookupIPCBuffer`, `vspace.c`).
        Cap::Frame(_) if in_tcb && slot == obj::Tcb::SLOT_IPC_BUFFER => {
            BTreeSet::from([Auth::Read, Auth::Write])
        }
        // `vspace_cap_rights_to_auth` (`ArchAccess.thy`, RISC-V), which ignores whether the page
        // may be executed. Without Read it would give a page nothing, or Write alone; but seL4
        // maps such a page so that it may be executed and not read, if the capability says it may
        // be (`maskVMRights`, `makeUserPTE`, `vspace.c`). With Read, running what is in a page
        // takes no more from it than reading it does.
        Cap::Frame(c) if !c.rights.read => {
            return Err(format!(
                "no case written for a frame that may not be read: {cap:?}"
            ));
        }
        Cap::Frame(c) => {
            let mut auth = BTreeSet::from([Auth::Read]);
            if c.rights.write {
                auth.insert(Auth::Write);
            }
            auth
        }
        Cap::Untyped(_) | Cap::CNode(_) | Cap::Tcb(_) | Cap::PageTable(_) | Cap::DomainSet(_) => {
            BTreeSet::from([Auth::Control])
        }
        other => return Err(format!("no case written for {other:?}")),
    })
}

/// Whether `cap` names an object of its own kind.
fn names_its_kind<D>(cap: &Cap, object: &Object<D>) -> bool {
    matches!(
        (cap, object),
        (Cap::Untyped(_), Object::Untyped(_))
            | (Cap::Endpoint(_), Object::Endpoint)
            | (Cap::Notification(_), Object::Notification)
            | (Cap::CNode(_), Object::CNode(_))
            | (Cap::Tcb(_), Object::Tcb(_))
            | (Cap::Frame(_), Object::Frame(_))
            | (Cap::PageTable(_), Object::PageTable(_))
            | (Cap::DomainSet(_), Object::DomainSet)
    )
}

/// What `cap` refers to, as `cdl_obj_refs` says (`Dpolicy.thy`): the domain capability, every
/// object (the initializer's too, which [`derive`] adds); an untyped one, itself, the objects it
/// covers, and those they cover in turn; any other, its object. l4v gives an untyped capability its
/// whole range of memory (`transform_cap`, `proof/drefine/StateTranslation_D.thy`); this check
/// takes the range to hold what the description's covers list, not what its address would.
fn refs(spec: &InputSpec, cap: &Cap) -> Vec<ObjectId> {
    match cap {
        Cap::DomainSet(_) => (0..spec.objects.len())
            .map(|i| ObjectId(i.try_into().unwrap()))
            .collect(),
        Cap::Untyped(_) => {
            let mut found = vec![cap.obj()];
            let mut next = 0;
            while let Some(&parent) = found.get(next) {
                for c in spec.untyped_covers.iter().filter(|c| c.parent == parent) {
                    for child in (c.children.start.0..c.children.end.0).map(ObjectId) {
                        if !found.contains(&child) {
                            found.push(child);
                        }
                    }
                }
                next += 1;
            }
            found
        }
        _ => vec![cap.obj()],
    }
}

/// The capabilities `object` holds in its slots, for each kind of object [`graph`] takes; `None`
/// for a kind it has no case for (an interrupt's, or an ASID pool, among them).
fn slots<D>(object: &Object<D>) -> Option<&[CapTableEntry]> {
    Some(match object {
        Object::CNode(o) => &o.slots[..],
        Object::Tcb(o) => &o.slots[..],
        Object::PageTable(o) => &o.slots[..],
        Object::Untyped(_)
        | Object::Endpoint
        | Object::Notification
        | Object::Frame(_)
        | Object::DomainSet => &[],
        _ => return None,
    })
}

/// What the description's capabilities confer, object to object: `(holder, auth, object)` for
/// each capability an object holds in a slot (`csbta_caps`, `Dpolicy.thy`). Refuses an object of a
/// kind [`slots`] has no case for and a capability that names an object of another kind. Refuses
/// two capabilities in one slot, of which seL4 would hold one, and a page table's slot past its
/// last, whose address is in the next table's part of the address space (`init_vspace`,
/// `initialize.rs`). And refuses what a description says of interrupts and ASID pools beside its
/// objects, which this has no case for.
pub fn graph(spec: &InputSpec) -> Result<BTreeSet<Edge<ObjectId>>, String> {
    if !spec.irqs.is_empty() || !spec.asid_slots.is_empty() {
        return Err("no case written for interrupts, nor for ASID pools".to_string());
    }
    let mut edges = BTreeSet::new();
    for (i, named) in spec.objects.iter().enumerate() {
        let holder = ObjectId(i.try_into().unwrap());
        let name = named.name.as_deref().unwrap_or("an object with no name");
        let slots = slots(&named.object)
            .ok_or(format!("{name}: no case written for its kind of object"))?;
        let in_tcb = matches!(named.object, Object::Tcb(_));
        let in_table = matches!(named.object, Object::PageTable(_));
        let mut filled = BTreeSet::new();
        for entry in slots {
            let slot = entry.slot.0;
            if !filled.insert(slot) {
                return Err(format!("{name} holds two capabilities in slot {slot}"));
            }
            if in_table && slot >= TABLE_SLOTS {
                return Err(format!(
                    "{name} holds a capability in slot {slot}, past its last"
                ));
            }
            let auth = conferred(&entry.cap, in_tcb, entry.slot)?;
            let target = spec
                .objects
                .get(usize::from(entry.cap.obj()))
                .ok_or(format!("{name} holds a capability to no object"))?;
            if !names_its_kind(&entry.cap, &target.object) {
                return Err(format!(
                    "{name} holds {:?}, naming an object of another kind",
                    entry.cap
                ));
            }
            for &a in &auth {
                for object in refs(spec, &entry.cap) {
                    edges.insert((holder, a, object));
                }
            }
        }
    }
    Ok(edges)
}

/// Each object's label, by the policy's names; refuses an object in no label or in two, and a
/// name that matches no object.
fn labels<'p>(spec: &InputSpec, policy: &'p Policy) -> Result<Vec<&'p str>, String> {
    let matches = |pattern: &str, name: &str| match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == pattern,
    };
    let mut used = BTreeSet::new();
    let mut of = Vec::new();
    for named in &spec.objects {
        let name = named.name.as_deref().ok_or("an object with no name")?;
        let mut found = policy.label.iter().flat_map(|label| {
            label
                .objects
                .iter()
                .filter(|p| matches(p, name))
                .map(move |p| (label.name.as_str(), p.as_str()))
        });
        let (label, pattern) = found.next().ok_or(format!("{name}: in no label"))?;
        if let Some((other, _)) = found.next() {
            return Err(format!("{name}: in {label} and in {other}"));
        }
        used.insert(pattern);
        of.push(label);
    }
    for label in &policy.label {
        if let Some(p) = label.objects.iter().find(|p| !used.contains(p.as_str())) {
            return Err(format!("{}: {p} names no object", label.name));
        }
    }
    Ok(of)
}

/// Where `object` is, if the description puts it at a fixed address: from that address, as many
/// bytes as its size (`paddr`, `size_bits`). Only frames and untyped objects have one.
fn at<D>(object: &Object<D>) -> Result<Option<Range<u64>>, String> {
    let (paddr, size_bits) = match object {
        Object::Frame(o) => (o.paddr, o.size_bits),
        Object::Untyped(o) => (o.paddr, o.size_bits),
        _ => return Ok(None),
    };
    let Some(Word(start)) = paddr else {
        return Ok(None);
    };
    1u64.checked_shl(size_bits.into())
        .and_then(|size| start.checked_add(size))
        .map(|end| Some(start..end))
        .ok_or(format!(
            "at {start:#x}, 2^{size_bits} bytes: past the address space"
        ))
}

/// Whether every address of `r` is in one of `within`'s ranges.
fn covered(r: &Range<u64>, within: &[Range<u64>]) -> bool {
    let mut from = r.start;
    while from < r.end {
        match within.iter().find(|w| w.contains(&from)) {
            Some(w) => from = w.end,
            None => return false,
        }
    }
    true
}

/// `r` widened to whole pages.
fn pages(r: &Range<u64>) -> Range<u64> {
    r.start - r.start % PAGE..r.end.next_multiple_of(PAGE)
}

/// Where each object of the description that it puts at a fixed address may be: see the module's
/// doc.
pub fn placed(spec: &InputSpec, policy: &Policy, platform: &Platform) -> Result<(), String> {
    let of = labels(spec, policy)?;
    // The pages of the devices each label names.
    let mut named: BTreeMap<&str, Vec<Range<u64>>> = BTreeMap::new();
    for label in &policy.label {
        for device in &label.devices {
            let regs = platform.nodes.get(device).ok_or(format!(
                "{}: {device}: not in the kernel's device tree",
                label.name
            ))?;
            for r in regs.iter().map(pages) {
                if !platform
                    .devices
                    .iter()
                    .any(|d| d.start <= r.start && r.end <= d.end)
                {
                    return Err(format!(
                        "{}: {device}: at {:#x}..{:#x}, which seL4 doesn't hand out as device memory",
                        label.name, r.start, r.end
                    ));
                }
                named.entry(label.name.as_str()).or_default().push(r);
            }
        }
    }
    // Where the description puts an object is where the initializer makes it only if it is one of
    // the root objects, and the root objects at fixed addresses come first, in the order of their
    // addresses, none over another, each at a multiple of its size: it makes each at the next free
    // address of the untyped memory it walks through, and each object an untyped object covers
    // inside that untyped object, wherever that is (`create_objects`, `initialize.rs`); seL4
    // aligns an object to its size (`alignUp`, `src/object/untyped.c`).
    let mut placed: Vec<(ObjectId, &str, &str, Range<u64>)> = Vec::new();
    let mut unfixed: Option<&str> = None;
    for (i, (o, &label)) in spec.objects.iter().zip(&of).enumerate() {
        let id = ObjectId(i.try_into().unwrap());
        let root = spec.root_objects.contains(&id);
        let name = o.name.as_deref().unwrap_or_default();
        let Some(r) = at(&o.object).map_err(|e| format!("{name}: {e}"))? else {
            if root {
                unfixed.get_or_insert(name);
            }
            continue;
        };
        let elsewhere = match placed.last() {
            _ if !root => Some("not one of the root objects".to_string()),
            _ if r.start % (r.end - r.start) != 0 => Some("not a multiple of its size".to_string()),
            Some((_, before, _, b)) if r.start < b.end => Some(format!("below {before}'s end")),
            _ => unfixed.map(|u| format!("after {u}, which is at none")),
        };
        if let Some(why) = elsewhere {
            return Err(format!(
                "{name}: at {:#x}, {why}: the initializer would make it elsewhere",
                r.start
            ));
        }
        placed.push((id, name, label, r));
    }
    let mut used = BTreeSet::new();
    for (id, name, label, r) in placed {
        if platform
            .memory
            .iter()
            .any(|m| m.start <= r.start && r.end <= m.end)
        {
            continue;
        }
        let (start, end) = (r.start, r.end);
        if spec.untyped_covers.iter().any(|c| c.parent == id) {
            return Err(format!(
                "{name}: outside RAM, covers objects, which the check has no case for"
            ));
        }
        if !covered(&r, named.get(label).map_or(&[], Vec::as_slice)) {
            return Err(format!(
                "{name}: at {start:#x}..{end:#x}, outside RAM and the devices {label} names"
            ));
        }
        let mine = &policy
            .label
            .iter()
            .find(|l| l.name == label)
            .unwrap()
            .devices;
        for (path, regs) in &platform.nodes {
            if regs.iter().any(|g| g.start < end && start < g.end) {
                if !mine.contains(path) {
                    return Err(format!("{name}: over {path}, which {label} doesn't name"));
                }
                used.insert(path.as_str());
            }
        }
    }
    for label in &policy.label {
        if let Some(d) = label.devices.iter().find(|d| !used.contains(d.as_str())) {
            return Err(format!(
                "{}: {d}: no object of its label is at it",
                label.name
            ));
        }
    }
    Ok(())
}

/// `policy_wellformed` (`Access.thy`) for `subject`, with no interrupts, over `aag`.
pub fn wellformed(aag: &BTreeSet<Edge<&str>>, subject: &str) -> Result<(), String> {
    let has = |s: &str, a: Auth, t: &str| aag.contains(&(s, a, t));
    let fail = |what: &str, e: &Edge<&str>| -> Result<(), String> {
        Err(format!("not well formed: {what}, at {e:?}"))
    };
    if let Some(a) = EVERY_AUTH.into_iter().find(|&a| !has(subject, a, subject)) {
        return fail(
            "the subject may do anything to itself",
            &(subject, a, subject),
        );
    }
    for e @ &(s, a, t) in aag {
        if s == subject && a == Auth::Control && t != subject {
            return fail("the subject controls only itself", e);
        }
        if a == Auth::Call && !has(s, Auth::SyncSend, t) {
            return fail("Call needs SyncSend", e);
        }
        if a == Auth::Reply && !has(t, Auth::DeleteDerived, s) {
            return fail("Reply needs DeleteDerived back", e);
        }
        for &(r, b, ep) in aag {
            if ep != t || b != Auth::Receive {
                continue;
            }
            let mutual = has(s, Auth::Control, r) && has(r, Auth::Control, s);
            if a == Auth::Grant && !mutual {
                return fail(
                    "Grant to what another receives on needs Control both ways",
                    e,
                );
            }
            if a == Auth::Call && !has(r, Auth::Reply, s) {
                return fail("Call to what another receives on needs Reply back", e);
            }
            if a == Auth::Call && has(r, Auth::Grant, ep) && !mutual {
                return fail(
                    "Call to what a granting receiver receives on needs Control",
                    e,
                );
            }
        }
        if a == Auth::DeleteDerived {
            for &(m, b, u) in aag {
                if m == t && b == Auth::DeleteDerived && !has(s, Auth::DeleteDerived, u) {
                    return fail("DeleteDerived is transitive", e);
                }
            }
        }
    }
    Ok(())
}

/// The graph `subject`'s well-formedness is judged on: what the policy allows, what each label
/// may do to its own objects as the description gives it, and every authority for the subject over
/// itself.
pub fn subject_graph<'a>(
    allowed: &BTreeSet<Edge<&'a str>>,
    own: &BTreeSet<Edge<&'a str>>,
    subject: &'a str,
) -> BTreeSet<Edge<&'a str>> {
    let mut aag: BTreeSet<Edge<&str>> = allowed.union(own).copied().collect();
    aag.extend(EVERY_AUTH.map(|a| (subject, a, subject)));
    aag
}

/// The description's authority, label to label: what one label gets over another, and what each
/// gets over its own objects.
pub type Derived<'p> = (BTreeSet<Edge<&'p str>>, BTreeSet<Edge<&'p str>>);

/// What `spec`'s capabilities confer, through `policy`'s labels, split into what one label gets
/// over another and what a label gets over itself; and the labels that hold a thread.
pub fn derive<'p>(
    spec: &InputSpec,
    policy: &'p Policy,
) -> Result<(Derived<'p>, BTreeSet<&'p str>), String> {
    let of = labels(spec, policy)?;
    let (mut across, mut own) = (BTreeSet::new(), BTreeSet::new());
    for (holder, auth, object) in graph(spec)? {
        let (from, to) = (of[usize::from(holder)], of[usize::from(object)]);
        if from == to {
            own.insert((from, auth, to));
        } else {
            across.insert((from, auth, to));
        }
    }
    // A domain capability refers to every object (`cdl_obj_refs`), the initializer's among them,
    // which no policy may name: so a description that places one, in any object `slots` reads, is
    // refused. `graph` has refused an object `slots` has no case for.
    for (i, named) in spec.objects.iter().enumerate() {
        if slots(&named.object)
            .unwrap_or_default()
            .iter()
            .any(|e| matches!(e.cap, Cap::DomainSet(_)))
        {
            across.insert((of[i], Auth::Control, INITIALIZER));
        }
    }
    let subjects = spec
        .objects
        .iter()
        .zip(&of)
        .filter(|(named, _)| matches!(named.object, Object::Tcb(_)))
        .map(|(_, &label)| label)
        .collect();
    Ok(((across, own), subjects))
}

/// Refuses a thread of `spec` that is not in its label's domain, as `policy` names it, and a label
/// that names a domain but holds no thread. A thread with no domain set is in the domain it is made
/// in, [`INITIALIZER_DOMAIN`], which no label may name.
pub fn domains(spec: &InputSpec, policy: &Policy) -> Result<(), String> {
    let of = labels(spec, policy)?;
    let mut used = BTreeSet::new();
    for (named, &label) in spec.objects.iter().zip(&of) {
        let Object::Tcb(tcb) = &named.object else {
            continue;
        };
        let name = named.name.as_deref().unwrap_or("an object with no name");
        let (domain, how) = match tcb.extra.domain {
            Some(d) => (d, ""),
            None => (INITIALIZER_DOMAIN, ", as it sets none"),
        };
        let wanted = policy
            .label
            .iter()
            .find(|l| l.name == label)
            .and_then(|l| l.domain);
        match wanted {
            None => return Err(format!("{name}: its label, {label}, names no domain")),
            Some(d) if d != domain => {
                return Err(format!(
                    "{name}: in domain {domain}{how}, not {label}'s, {d}"
                ));
            }
            Some(_) => used.insert(label),
        };
    }
    if let Some(l) = policy
        .label
        .iter()
        .find(|l| l.domain.is_some() && !used.contains(l.name.as_str()))
    {
        return Err(format!("{}: names a domain, but holds no thread", l.name));
    }
    Ok(())
}

/// The entries of `spec`'s domain schedule that seL4 runs, in order, each a domain and how long
/// its turn is: from the entry the schedule is started at to the first end marker, and then
/// from that entry again (`nextDomain`, `src/kernel/thread.c`); an entry before the start or
/// past that end marker never runs. Nothing for a description with no schedule. One the
/// initializer never starts is refused, under which only the initializer's domain runs (seL4's
/// first schedule: `init_core_state`, `src/kernel/boot.c`); and one started at no entry of the
/// description, or at an end marker; and a shifted one, which no case here is written for. seL4
/// itself refuses a start past its own schedule's entries or at an end marker
/// (`decodeDomainScheduleSetStart`, `src/object/domain.c`), but not one at its own first entry,
/// which runs domain 0, where the description has none.
pub fn round(spec: &InputSpec) -> Result<Option<Vec<DomainSchedEntry>>, String> {
    let Some(entries) = &spec.domain_schedule else {
        return Ok(None);
    };
    if spec.domain_idx_shift.is_some() {
        return Err("a shifted domain schedule: no case written for it".to_string());
    }
    let Some(start) = spec.domain_set_start else {
        return Err("a domain schedule never started".to_string());
    };
    let first = usize::try_from(start.0)
        .ok()
        .filter(|&i| i < entries.len())
        .ok_or(format!(
            "the schedule starts at entry {}, which it hasn't",
            start.0
        ))?;
    let runs: Vec<DomainSchedEntry> = entries[first..]
        .iter()
        .take_while(|e| e.duration != DomainSchedDuration::EndMarker)
        .copied()
        .collect();
    if runs.is_empty() {
        return Err(format!(
            "the schedule starts at entry {first}, an end marker"
        ));
    }
    Ok(Some(runs))
}

/// What a domain gets of a round of the schedule, in kernel ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Share {
    /// How many ticks it runs in a round, over all its turns.
    pub runs: u64,
    /// The most ticks between two of its turns, one round after another: nothing for a domain
    /// that runs alone.
    pub waits: u64,
}

/// What each domain `round` runs gets of it ([`Share`]), the round read as seL4 runs it, one
/// after another: entries of one domain that follow each other are one turn, the round's last
/// and its first among them. A turn whose length is in microseconds is refused: the initializer
/// makes ticks of it by the kernel's own tick (`us_to_ticks`, `initialize.rs`), which no case
/// here is written for.
pub fn shares(round: &[DomainSchedEntry]) -> Result<BTreeMap<u8, Share>, String> {
    let mut ticks = Vec::new();
    for entry in round {
        match entry.duration {
            DomainSchedDuration::Ticks(n) => ticks.push((entry.domain, n.get())),
            DomainSchedDuration::Us(_) => {
                return Err(format!(
                    "domain {}'s turn is in microseconds: no case written for it",
                    entry.domain
                ));
            }
            DomainSchedDuration::EndMarker => {
                return Err("an end marker inside the round".to_string());
            }
        }
    }
    let mut shares = BTreeMap::new();
    for &(domain, _) in &ticks {
        if shares.contains_key(&domain) {
            continue;
        }
        let runs = ticks.iter().filter(|t| t.0 == domain).map(|t| t.1).sum();
        // From the end of one of its turns, round and round, to the start of its next.
        let after = ticks.iter().rposition(|t| t.0 == domain).unwrap() + 1;
        let (mut waits, mut waiting) = (0, 0);
        for &(other, n) in ticks[after..].iter().chain(&ticks[..after]) {
            waiting = if other == domain { 0 } else { waiting + n };
            waits = waits.max(waiting);
        }
        shares.insert(domain, Share { runs, waits });
    }
    Ok(shares)
}

/// Refuses a description whose domain schedule ([`round`]) runs the initializer's domain, or
/// never runs a domain the policy names; and, where the policy names one, a description with no
/// schedule. Where a label says how long its domain is to run or wait, it refuses a schedule
/// that runs it fewer ticks a round, or has it wait more between two turns ([`shares`]).
pub fn schedule(spec: &InputSpec, policy: &Policy) -> Result<(), String> {
    let named: BTreeMap<u8, &str> = policy
        .label
        .iter()
        .filter_map(|l| l.domain.map(|d| (d, l.name.as_str())))
        .collect();
    let Some(round) = round(spec)? else {
        return match named.first_key_value() {
            None => Ok(()),
            Some((d, label)) => Err(format!(
                "no domain schedule: domain {d}, {label}'s, never runs"
            )),
        };
    };
    if round.iter().any(|e| e.domain == INITIALIZER_DOMAIN) {
        return Err(format!(
            "the schedule runs domain {INITIALIZER_DOMAIN}, the initializer's"
        ));
    }
    if let Some((d, label)) = named
        .iter()
        .find(|(d, _)| !round.iter().any(|e| e.domain == **d))
    {
        return Err(format!("the schedule never runs domain {d}, {label}'s"));
    }
    let timed = |l: &&Label| l.runs.is_some() || l.waits.is_some();
    if policy.label.iter().any(|l| timed(&l)) {
        let shares = shares(&round)?;
        for label in policy.label.iter().filter(timed) {
            // A label that says how long has a domain ([`load`]), and the schedule runs it.
            let Some(share) = label.domain.and_then(|d| shares.get(&d)) else {
                return Err(format!("label {}: no domain the schedule runs", label.name));
            };
            if let Some(runs) = label.runs.filter(|&runs| share.runs < runs) {
                return Err(format!(
                    "{}'s domain runs {} ticks a round, and is to run {runs}",
                    label.name, share.runs
                ));
            }
            if let Some(waits) = label.waits.filter(|&waits| share.waits > waits) {
                return Err(format!(
                    "{}'s domain waits {} ticks between two turns, and is to wait {waits} at the most",
                    label.name, share.waits
                ));
            }
        }
    }
    Ok(())
}

/// What `policy` allows, as edges.
pub fn allowed(policy: &Policy) -> BTreeSet<Edge<&str>> {
    policy
        .allow
        .iter()
        .flat_map(|a| {
            a.auth
                .iter()
                .map(|&auth| (a.from.as_str(), auth, a.to.as_str()))
        })
        .collect()
}

/// The labels `from` reaches through what `policy` allows, `from` among them. Each allowance joins
/// its two labels whichever way it runs and whatever authority it gives, which can only add paths:
/// so a label `from` doesn't reach is joined to it by no chain of allowances. [`check`] holds what
/// the description confers from one label to another to the allowances, so no chain of the
/// capabilities it reads joins them either, but through the initializer, which no policy names and
/// which keeps Control over every label. Nor does memory at a device's address that two of its
/// labels both hold, which [`placed`] refuses (see the module's doc).
pub fn reach<'p>(policy: &'p Policy, from: &str) -> BTreeSet<&'p str> {
    let mut found: BTreeSet<&str> = policy
        .label
        .iter()
        .map(|l| l.name.as_str())
        .filter(|&name| name == from)
        .collect();
    loop {
        let more: Vec<&str> = policy
            .allow
            .iter()
            .filter_map(|a| {
                let (f, t) = (a.from.as_str(), a.to.as_str());
                match (found.contains(f), found.contains(t)) {
                    (true, false) => Some(t),
                    (false, true) => Some(f),
                    _ => None,
                }
            })
            .collect();
        if more.is_empty() {
            return found;
        }
        found.extend(more);
    }
}

/// The labels that what `from` does can change, `from` among them, by what `policy` allows: a
/// label it may write, and then every label that may read one it changes, and whatever those may
/// write, and so on. An allowance to write runs from its holder to what is written, and one to
/// read from what is read to its reader. This is a rule of the check's own, not l4v's flow
/// policy, and it has a case for those two authorities alone: a policy that allows any other is
/// refused, so that its case is written before a policy uses it. Like [`reach`] it leaves out the
/// initializer, and what a label may do to its own objects. It is about what the capabilities
/// allow: how long a partition takes is not in it.
pub fn changes<'p>(policy: &'p Policy, from: &str) -> Result<BTreeSet<&'p str>, String> {
    let mut flows: Vec<(&str, &str)> = Vec::new();
    for a in &policy.allow {
        for auth in &a.auth {
            match auth {
                Auth::Write => flows.push((a.from.as_str(), a.to.as_str())),
                Auth::Read => flows.push((a.to.as_str(), a.from.as_str())),
                other => {
                    return Err(format!(
                        "{} to {}: {other:?}: no case written for what it changes",
                        a.from, a.to
                    ));
                }
            }
        }
    }
    let mut found: BTreeSet<&str> = policy
        .label
        .iter()
        .map(|l| l.name.as_str())
        .filter(|&name| name == from)
        .collect();
    loop {
        let more: Vec<&str> = flows
            .iter()
            .filter(|(changer, changed)| found.contains(changer) && !found.contains(changed))
            .map(|&(_, changed)| changed)
            .collect();
        if more.is_empty() {
            return Ok(found);
        }
        found.extend(more);
    }
}

/// The initializer's original of `object`, which seL4 made with every right; `None` for an
/// endpoint or a notification, whose original our change deletes. Refuses a kind it has no case
/// for.
fn original<D>(object: &Object<D>, id: ObjectId) -> Result<Option<Cap>, String> {
    let every = Rights {
        read: true,
        write: true,
        grant: true,
        grant_reply: true,
    };
    Ok(Some(match object {
        Object::Endpoint | Object::Notification => return Ok(None),
        Object::Untyped(_) => Cap::Untyped(cap::Untyped { object: id }),
        Object::CNode(_) => Cap::CNode(cap::CNode {
            object: id,
            guard: Word(0),
            guard_size: 0,
        }),
        Object::Tcb(_) => Cap::Tcb(cap::Tcb { object: id }),
        Object::Frame(_) => Cap::Frame(cap::Frame {
            object: id,
            rights: every,
            cached: true,
            executable: true,
        }),
        Object::PageTable(_) => Cap::PageTable(cap::PageTable { object: id }),
        Object::DomainSet => Cap::DomainSet(cap::DomainSet { object: id }),
        _ => return Err("no case written for its kind of object".to_string()),
    }))
}

/// Refuses an endpoint or a notification that no CNode of `spec` holds, and an original the
/// initializer keeps that confers more than `keeps`.
pub fn initializer_keeps(spec: &InputSpec, keeps: &BTreeSet<Auth>) -> Result<(), String> {
    for (i, named) in spec.objects.iter().enumerate() {
        let id = ObjectId(i.try_into().unwrap());
        let name = named.name.as_deref().unwrap_or("an object with no name");
        match original(&named.object, id).map_err(|e| format!("{name}: {e}"))? {
            None => {
                let held = spec.objects.iter().any(|o| match &o.object {
                    Object::CNode(c) => c.slots.iter().any(|e| e.cap.obj() == id),
                    _ => false,
                });
                if !held {
                    return Err(format!(
                        "{name}: no CNode holds it, so deleting the initializer's original would delete it"
                    ));
                }
            }
            Some(cap) => {
                let auth = conferred(&cap, false, CapSlot(0))?;
                if !auth.is_subset(keeps) {
                    return Err(format!(
                        "{name}: the initializer's original confers {auth:?}, more than it keeps"
                    ));
                }
            }
        }
    }
    Ok(())
}

/// `allowed`, with what the initializer keeps over each of `policy`'s labels, and every authority
/// over its own, which the master reply capability seL4 gives its thread confers (`boot.c`,
/// `setupReplyMaster`; `MasterReplyCap` in `cdl_cap_auth_conferred`).
pub fn with_initializer<'p>(
    allowed: &BTreeSet<Edge<&'p str>>,
    policy: &'p Policy,
) -> BTreeSet<Edge<&'p str>> {
    let mut aag = allowed.clone();
    for to in policy.label.iter().map(|l| l.name.as_str()) {
        aag.extend(INITIALIZER_KEEPS.map(|a| (INITIALIZER, a, to)));
    }
    aag.extend(EVERY_AUTH.map(|a| (INITIALIZER, a, INITIALIZER)));
    aag
}

/// What the description sets a thread's register `arg` to (`tentzhen-partition-abi`): 0 for
/// one it doesn't set.
fn told(tcb: &obj::Tcb, arg: usize) -> u64 {
    tcb.extra.gprs.get(arg).map_or(0, |word| word.0)
}

/// The capability by which `tcb`'s address space maps a frame at `vaddr`, walked as the
/// initializer maps it (`init_vspace`): three levels of page table, nine bits of the address
/// each, and a frame at the last. Nothing for an address that is no page's, or that the walk
/// finds no frame at. It takes a slot to hold one capability, as [`graph`] requires.
fn mapped<'s>(spec: &'s InputSpec, tcb: &obj::Tcb, vaddr: u64) -> Option<&'s cap::Frame> {
    let mut table = tcb.slots.iter().find_map(|e| match &e.cap {
        Cap::PageTable(p) if e.slot == obj::Tcb::SLOT_VSPACE => Some(p.object),
        _ => None,
    })?;
    if !vaddr.is_multiple_of(PAGE) || vaddr >> 39 != 0 {
        return None;
    }
    for level in 0..3 {
        let index = (vaddr >> (12 + 9 * (2 - level))) & 0x1ff;
        let Object::PageTable(pt) = &spec.objects.get(usize::try_from(table.0).ok()?)?.object
        else {
            return None;
        };
        let entry = pt.slots.iter().find(|e| u64::from(e.slot.0) == index)?;
        match (&entry.cap, level) {
            (Cap::Frame(f), 2) => return Some(f),
            (Cap::PageTable(p), 0 | 1) => table = p.object,
            _ => return None,
        }
    }
    None
}

/// Holds the description's 9P servers and their clients to `policy`'s namespaces
/// ([`Namespace`]). A thread is a server if its role is the console's
/// ([`abi::ROLE_CONSOLE`]), and a client if it is a client's ([`abi::ROLE_CLIENT`]).
///
/// A server's thread is told its channels' views in one word ([`abi::ARG_VIEWS`];
/// `tentzhen-console`, `Views::from_word`) and where its first channel's pages are
/// ([`abi::ARG_PAGE`]): each channel's are where the program finds them
/// ([`abi::channel_pages`]), the client's page and then its own for that client. Each channel is to
/// be one namespace's at the server's label: the one with the channel's mark. The frames the
/// server maps at the channel's two pages are to be of that namespace's two labels, and the
/// files the channel shows are to be the namespace's. And where it is told its serial port is
/// ([`abi::ARG_UART`]), it is to map a frame of a label that names a device, to write: what
/// every client writes goes there.
///
/// A client's thread is to be of a label that has a namespace: it is to be told the
/// namespace's mark for its name ([`abi::ARG_NAME`]), and to map frames of the namespace's
/// two labels at the two pages of its one channel.
///
/// Each is to map the page it writes so that it may, there where its program looks: a client
/// its own, and a server its own for that client. And each page is to start as zeroes, as seL4
/// makes a frame, with nothing filled in, which the other side would take for a message.
///
/// And each namespace is to be one channel's, and one client's. A description with no server
/// and no client keeps to a policy with no namespace.
pub fn namespaces(spec: &InputSpec, policy: &Policy) -> Result<(), String> {
    let of = labels(spec, policy)?;
    let label = |id: ObjectId| of.get(usize::try_from(id.0).ok()?).copied();
    // A channel's two pages, as the thread maps them.
    let pages = |tcb: &obj::Tcb, channel: u64| {
        abi::channel_pages(told(tcb, abi::ARG_PAGE), channel).map(|at| mapped(spec, tcb, at))
    };
    let labelled = |pages: [Option<&cap::Frame>; 2]| pages.map(|f| f.and_then(|f| label(f.object)));
    let by = |n: &Namespace, pages: [Option<&str>; 2]| pages == [Some(&*n.asks), Some(&*n.told)];
    // Whether the thread may use a channel's two pages as its program does, `writes` being the
    // one it writes, and each starts as zeroes.
    let usable = |pages: [Option<&cap::Frame>; 2], writes: usize| {
        for (i, f) in pages.into_iter().flatten().enumerate() {
            let page = label(f.object).unwrap_or_default();
            if !f.rights.read || (i == writes && !f.rights.write) {
                let does = if i == writes { "write" } else { "read" };
                return Err(format!("it may not {does} {page} where its program does"));
            }
            match spec.objects.get(usize::from(f.object)).map(|o| &o.object) {
                Some(Object::Frame(o)) if o.init.entries.is_empty() => {}
                _ => return Err(format!("{page} doesn't start as zeroes")),
            }
        }
        Ok(())
    };
    let (mut served, mut spoke) = (BTreeSet::new(), BTreeSet::new());
    for (named, &at) in spec.objects.iter().zip(&of) {
        let Object::Tcb(tcb) = &named.object else {
            continue;
        };
        let name = named.name.as_deref().unwrap_or("a thread with no name");
        match told(tcb, abi::ARG_ROLE) {
            abi::ROLE_CONSOLE => {
                let word = told(tcb, abi::ARG_VIEWS);
                let views = Views::<{ abi::CLIENTS }>::from_word(word)
                    .map_err(|e| format!("{name}: it is told no views, {word:#x}: {e:?}"))?;
                for (channel, view) in (0..).zip(views.each()) {
                    let mark = char::from(view.mark()).to_string();
                    let n = policy
                        .namespace
                        .iter()
                        .find(|n| n.at == at && n.mark == mark)
                        .ok_or(format!(
                            "{name}: its channel {channel} is {mark}'s, and no namespace at {at} is"
                        ))?;
                    let maps = pages(tcb, channel);
                    let found = labelled(maps);
                    if !by(n, found) {
                        return Err(format!(
                            "{name}: its channel {channel}, {mark}'s, is by pages of {found:?}, and {}'s namespace by {} and {}",
                            n.of, n.asks, n.told
                        ));
                    }
                    usable(maps, 1)
                        .map_err(|e| format!("{name}: its channel {channel}, {mark}'s: {e}"))?;
                    let shown: BTreeSet<&[u8]> = view.files().iter().map(|f| f.name).collect();
                    let wanted: BTreeSet<&[u8]> = n.shows.iter().map(String::as_bytes).collect();
                    if shown != wanted {
                        let [shown, wanted] = [shown, wanted].map(|names| {
                            let names = names.into_iter().map(String::from_utf8_lossy);
                            names.collect::<Vec<_>>()
                        });
                        return Err(format!(
                            "{name}: its channel {channel}, {mark}'s, shows {shown:?}, and {}'s namespace {wanted:?}",
                            n.of
                        ));
                    }
                    if !served.insert(n.of.as_str()) {
                        return Err(format!(
                            "{name}: its channel {channel} is {}'s, which has one already",
                            n.of
                        ));
                    }
                }
                let port = told(tcb, abi::ARG_UART);
                let device = mapped(spec, tcb, port).filter(|f| {
                    let of = label(f.object);
                    let mut labels = policy.label.iter();
                    f.rights.write && labels.any(|l| Some(&*l.name) == of && !l.devices.is_empty())
                });
                if device.is_none() {
                    return Err(format!(
                        "{name}: it is told its serial port is at {port:#x}, where it may write no device"
                    ));
                }
            }
            abi::ROLE_CLIENT => {
                let n = policy.namespace.iter().find(|n| n.of == at).ok_or(format!(
                    "{name}: a client, and its label, {at}, has no namespace"
                ))?;
                let its = told(tcb, abi::ARG_NAME);
                if u8::try_from(its).ok().as_slice() != n.mark.as_bytes() {
                    return Err(format!(
                        "{name}: it is told its name is {its:#x}, and its namespace's mark is {:?}",
                        n.mark
                    ));
                }
                let maps = pages(tcb, 0);
                let found = labelled(maps);
                if !by(n, found) {
                    return Err(format!(
                        "{name}: it speaks by pages of {found:?}, and its namespace by {} and {}",
                        n.asks, n.told
                    ));
                }
                usable(maps, 0).map_err(|e| format!("{name}: {e}"))?;
                if !spoke.insert(at) {
                    return Err(format!("{name}: {at}'s second client"));
                }
            }
            _ => {}
        }
    }
    for n in &policy.namespace {
        if !served.contains(n.of.as_str()) {
            return Err(format!(
                "namespace of {}: no channel of a thread of {} is its",
                n.of, n.at
            ));
        }
        if !spoke.contains(n.of.as_str()) {
            return Err(format!(
                "namespace of {}: no thread of {} is a client",
                n.of, n.of
            ));
        }
    }
    Ok(())
}

/// Whether `spec` keeps to `policy`, on `platform`: see the module's doc.
pub fn check(spec: &InputSpec, policy: &Policy, platform: &Platform) -> Result<(), String> {
    initializer_keeps(spec, &INITIALIZER_KEEPS.into())?;
    let ((across, own), subjects) = derive(spec, policy)?;
    let allowed = allowed(policy);
    let mut wrong: BTreeMap<&str, Vec<Edge<&str>>> = BTreeMap::new();
    for &e in across.difference(&allowed) {
        wrong.entry("not in the policy").or_default().push(e);
    }
    for &e in allowed.difference(&across) {
        wrong
            .entry("in the policy, used by nothing")
            .or_default()
            .push(e);
    }
    if !wrong.is_empty() {
        return Err(format!("{wrong:?}"));
    }
    domains(spec, policy)?;
    schedule(spec, policy)?;
    placed(spec, policy, platform)?;
    namespaces(spec, policy)?;
    let aag = with_initializer(&allowed, policy);
    for subject in subjects {
        wellformed(&subject_graph(&aag, &own, subject), subject)?;
    }
    Ok(())
}
