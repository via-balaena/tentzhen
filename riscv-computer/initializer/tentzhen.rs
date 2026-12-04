//! Our change to rust-sel4's capDL initializer, at the commit the build tool pins: before it
//! starts the threads, it deletes its capabilities to the description's endpoints and
//! notifications. The build tool puts this file into rust-sel4's checkout as a module of its
//! `initialize.rs`, and adds the call (`change_initializer`, in riscv-computer/xtask).
//!
//! Unchanged, the initializer keeps, once it is done, the original of every object it made, each
//! with every right. An original of an endpoint confers every authority over its object's label,
//! and one of a notification Receive (l4v's `cap_rights_to_auth`); with either, no policy is well
//! formed for a partition that receives on its own label (system/src/policy.rs says why). Over the
//! system's objects, the capabilities it keeps then confer only Control, Read and Write
//! (`cdl_cap_auth_conferred`).
//!
//! With no interrupts and no MCS, which the description's check and the build tool's kernel
//! options hold to, the original of an endpoint or a notification is the initializer's only
//! capability to it: what the description places in a CNode is copied or minted from it
//! (`init_cspaces`). For interrupts and on MCS it mints copies of its own (`init_irqs`,
//! `init_tcbs`), which this doesn't delete. Deleting the original leaves the CNodes' copies, and
//! deletes the object only if there are none: the description's check refuses an endpoint or a
//! notification that no CNode holds.

use super::*;

impl Initializer<'_> {
    /// Deletes the initializer's original of each endpoint and notification of the description.
    pub(super) fn tentzhen_drop_ipc_caps(&self) -> Result<()> {
        let before = ipc_caps_held();
        for (obj_id, obj) in self.objects().enumerate() {
            if matches!(obj, ArchivedObject::Endpoint | ArchivedObject::Notification) {
                self.orig_absolute_cptr(obj_id.into()).delete()?;
            }
        }
        report(before, ipc_caps_held());
        Ok(())
    }
}

/// On a debug kernel, how many endpoint and notification capabilities the initializer's CNode
/// holds: each slot's capability by the type `seL4_DebugCapIdentify` gives it, seL4's tag for its
/// kind (`endpoint_cap` 4, `notification_cap` 6: `include/arch/riscv/arch/64/mode/object/
/// structures.bf`). On another kernel, nothing is counted.
#[sel4::sel4_cfg(DEBUG_BUILD)]
fn ipc_caps_held() -> Option<usize> {
    let slots = 1usize << sel4::sel4_cfg_usize!(ROOT_CNODE_SIZE_BITS);
    let ipc = |i: usize| {
        matches!(
            Slot::<cap_type::Unspecified>::from_index(i)
                .cap()
                .debug_identify(),
            4 | 6
        )
    };
    Some((0..slots).filter(|&i| ipc(i)).count())
}

#[sel4::sel4_cfg(not(DEBUG_BUILD))]
fn ipc_caps_held() -> Option<usize> {
    None
}

/// On a kernel that prints, the two counts.
#[sel4::sel4_cfg(PRINTING)]
fn report(before: Option<usize>, after: Option<usize>) {
    if let (Some(before), Some(after)) = (before, after) {
        sel4::debug_println!(
            "tentzhen: the initializer's endpoint and notification capabilities: {before} before our change, {after} after"
        );
    }
}

#[sel4::sel4_cfg(not(PRINTING))]
fn report(_: Option<usize>, _: Option<usize>) {}
