//! The system's policy, and the check that its description keeps to it, in the terms seL4's
//! integrity proof is stated in (l4v at dae24f4c: `proof/access-control/Types.thy`, `Access.thy`
//! and `proof/dpolicy/Dpolicy.thy`). A policy names labels, says which of the description's objects
//! each label holds, and lists what one label may do to another: an authority graph (`auth_graph`,
//! `Types.thy`). [`check`] computes what the description's capabilities confer, as
//! `cdl_state_objs_to_policy` does for a capDL state, maps it through the labels, and requires it to
//! be the policy: nothing more, which would be authority the policy doesn't give, and nothing less,
//! which would be an allowance nothing uses (l4v's `pcs_refined` asks only for nothing more). Of
//! what `cdl_state_objs_to_policy` computes, the derivation tree's edges (`csbta_cdt`,
//! `csbta_cdt_transferable`) are left out: a description has no derivation tree. A policy lists what a label may do to another; what a
//! label may do to itself is what the description gives it. [`check`] also requires the policy to
//! be well formed, as `policy_wellformed` says (`Access.thy`), with no interrupts, for each label
//! that holds a thread, as the subject: the one label that may do anything to itself.
//!
//! rust-sel4's initializer makes the description's objects from untyped memory it holds, but for
//! the frames `add-spec` embeds in the initializer's own image (the partition's filled pages:
//! `can_embed`, `types/src/transform.rs`), and when it has built the system it suspends itself,
//! keeping its capabilities (`initialize.rs`, rust-sel4 at f631577e). An untyped capability confers
//! `Control` over all it was retyped into (`cdl_cap_auth_conferred`). Each label here holds objects
//! made from untyped memory: step 0's threads, and the serial port's frame, which has a physical
//! address and so is never embedded. So the label [`INITIALIZER`] holds `Control` over every other
//! label.
//! It holds no object of the description, and it isn't held to `policy_wellformed`: it never runs
//! again. It copies or mints each capability in a CNode from its original in its own CNode, and
//! maps each frame through a copy it keeps there (`init_cspaces`, `init_vspace`, `copy`), so the
//! derivation tree's edges for those capabilities run from its label. Where seL4 puts the parents
//! of the capabilities in a thread's own slots was not read.
//!
//! Not checked here, of seL4's `pcs_refined`: interrupts, ASIDs and domains
//! (`cdl_state_irqs_to_policy`, `cdl_state_asids_to_policy`, `cdl_tcb_domain_map_wellformed`). This
//! code is `tested` against l4v's definitions, not proved to match them.

use std::collections::{BTreeMap, BTreeSet};

use sel4_capdl_initializer_types::{
    Cap, CapSlot, InputSpec, Object, ObjectId, Rights, object as obj,
};
use serde::Deserialize;

/// What one label can do to another (`datatype auth`, `Types.thy`), but for `AAuth`, which l4v
/// gives only to an ASID pool over the ASIDs it maps (`csata_asidpool`, `Dpolicy.thy`).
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
}

pub const EVERY_AUTH: [Auth; 11] = [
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
];

/// The label of rust-sel4's initializer, which every policy has, holding no object.
pub const INITIALIZER: &str = "initializer";

/// Step 0's policy.
pub const STEP0: &str = include_str!("../step0-policy.toml");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub label: Vec<Label>,
    #[serde(default)]
    pub allow: Vec<Allow>,
}

/// A label and the objects it holds, by name: a name ending in `*` is every object whose name
/// starts with what comes before it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Label {
    pub name: String,
    pub objects: Vec<String>,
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

/// Reads a policy, and refuses one that names a label twice, lacks the initializer's or gives it
/// objects, or allows between labels it doesn't name, from a label to itself, or nothing.
pub fn load(text: &str) -> Result<Policy, String> {
    let policy: Policy = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut names = BTreeSet::new();
    for label in &policy.label {
        let good = !label.name.is_empty()
            && label
                .name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !good || !names.insert(label.name.as_str()) {
            return Err(format!("label {:?}: not a new lowercase name", label.name));
        }
        if label.name == INITIALIZER && !label.objects.is_empty() {
            return Err(format!("the {INITIALIZER} label holds no object"));
        }
    }
    if !names.contains(INITIALIZER) {
        return Err(format!("no {INITIALIZER} label"));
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
        // `vspace_cap_rights_to_auth` (`ArchAccess.thy`, RISC-V).
        Cap::Frame(c) => {
            let mut auth = BTreeSet::new();
            if c.rights.write {
                auth.insert(Auth::Write);
            }
            if c.rights.read {
                auth.insert(Auth::Read);
            }
            auth
        }
        Cap::Untyped(_)
        | Cap::CNode(_)
        | Cap::Tcb(_)
        | Cap::PageTable(_)
        | Cap::AsidPool(_)
        | Cap::IrqHandler(_)
        | Cap::RiscvIrqHandler(_)
        | Cap::DomainSet(_) => BTreeSet::from([Auth::Control]),
        other => return Err(format!("no case written for {other:?}")),
    })
}

/// What the description's capabilities confer, object to object: `(holder, auth, object)` for
/// each capability an object holds in a slot (`csbta_caps`, `Dpolicy.thy`).
pub fn graph(spec: &InputSpec) -> Result<BTreeSet<Edge<ObjectId>>, String> {
    let mut edges = BTreeSet::new();
    for (i, named) in spec.objects.iter().enumerate() {
        let holder = ObjectId(i.try_into().unwrap());
        let in_tcb = matches!(named.object, Object::Tcb(_));
        for entry in named.object.slots().unwrap_or_default() {
            for auth in conferred(&entry.cap, in_tcb, entry.slot)? {
                edges.insert((holder, auth, entry.cap.obj()));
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

/// Whether `spec` keeps to `policy`: see the module's doc.
pub fn check(spec: &InputSpec, policy: &Policy) -> Result<(), String> {
    let of = labels(spec, policy)?;
    let (mut derived, mut own) = (BTreeSet::new(), BTreeSet::new());
    for (holder, auth, object) in graph(spec)? {
        let (from, to) = (of[usize::from(holder)], of[usize::from(object)]);
        if from == to {
            own.insert((from, auth, to));
        } else {
            derived.insert((from, auth, to));
        }
    }
    for &label in of.iter().collect::<BTreeSet<_>>() {
        derived.insert((INITIALIZER, Auth::Control, label));
    }
    let allowed: BTreeSet<Edge<&str>> = policy
        .allow
        .iter()
        .flat_map(|a| {
            a.auth
                .iter()
                .map(|&auth| (a.from.as_str(), auth, a.to.as_str()))
        })
        .collect();
    let mut wrong: BTreeMap<&str, Vec<Edge<&str>>> = BTreeMap::new();
    for &e in derived.difference(&allowed) {
        wrong.entry("not in the policy").or_default().push(e);
    }
    for &e in allowed.difference(&derived) {
        wrong
            .entry("in the policy, used by nothing")
            .or_default()
            .push(e);
    }
    if !wrong.is_empty() {
        return Err(format!("{wrong:?}"));
    }
    let subjects: BTreeSet<&str> = spec
        .objects
        .iter()
        .zip(&of)
        .filter(|(named, _)| matches!(named.object, Object::Tcb(_)))
        .map(|(_, &label)| label)
        .collect();
    for subject in subjects {
        let mut aag: BTreeSet<Edge<&str>> = allowed.union(&own).copied().collect();
        aag.extend(EVERY_AUTH.map(|a| (subject, a, subject)));
        wellformed(&aag, subject)?;
    }
    Ok(())
}
