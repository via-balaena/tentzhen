//! The physical memory of the platform a kernel is built for, as seL4's build for it lists it: its
//! RAM, the memory seL4 hands out as device memory, and its devices, for the policy check's rule
//! on where an object may be ([`crate::policy::placed`]).
//!
//! seL4's build writes both files this reads, under the kernel's `support/`: `kernel.dtb`, the
//! device tree it was built from, QEMU's for `virt` with seL4's overlay (`dumpdtb`,
//! `src/plat/qemu-riscv-virt/config.cmake`), and `platform_gen.json`, written from that tree: its
//! RAM, and as device memory the rest of the address space, but for the regions of the devices the
//! kernel keeps for itself, which the tree's `seL4,kernel-devices` names (`run` and
//! `get_kernel_devices` in `tools/hardware/outputs/json.py`, `tools/hardware/fdt.py`; read).
//!
//! `fdt` 0.1.5, the crate rust-sel4's kernel loader reads device trees with, walks the tree's nodes
//! and lists their properties; [`Platform::read`] reads the cells of `#address-cells`,
//! `#size-cells`, `reg` and `ranges` itself, and refuses what it has no case for. `fdt` panics on
//! some trees it can't parse, which stops the build tool as a refusal does.

use std::collections::BTreeMap;
use std::ops::Range;

use fdt::Fdt;
use fdt::node::FdtNode;
use serde::Deserialize;

/// Ranges of physical addresses.
pub type Ranges = Vec<Range<u64>>;

/// A platform's physical memory, as seL4's build lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Platform {
    /// Its RAM (`memory`). seL4 hands it out as untyped memory that isn't device memory, but for
    /// what it reserves at boot: its own image, the device tree's and the initializer's
    /// (`arch_init_freemem`, `src/arch/riscv/kernel/boot.c`: read). The check doesn't read those,
    /// and what the initializer does with an object fixed in them is `unknown`.
    pub memory: Vec<Range<u64>>,
    /// What seL4 hands out as device memory (`devices`). seL4's boot makes device untyped memory
    /// of every gap below `CONFIG_PADDR_USER_DEVICE_TOP`, 512 GiB here, between the regions it
    /// reserves, its RAM and its own devices among them (`create_untypeds` and `insert_region`,
    /// `src/kernel/boot.c`; `map_kernel_devices`, `src/arch/riscv/machine/hardware.c`): read, not
    /// tested, to be this list.
    pub devices: Vec<Range<u64>>,
    /// Each node of the device tree whose registers are at physical addresses, by its path, with
    /// its registers.
    pub nodes: BTreeMap<String, Vec<Range<u64>>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Regions {
    devices: Vec<Region>,
    memory: Vec<Region>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Region {
    start: u64,
    end: u64,
}

/// `regions` as ranges; refuses an empty one.
fn ranges(regions: Vec<Region>, what: &str) -> Result<Vec<Range<u64>>, String> {
    regions
        .into_iter()
        .map(|r| match r.start < r.end {
            true => Ok(r.start..r.end),
            false => Err(format!("{what}: {:#x}..{:#x} is empty", r.start, r.end)),
        })
        .collect()
}

/// The RAM and the device memory seL4's build's `platform_gen.json` lists, in that order
/// ([`Platform::memory`], [`Platform::devices`]).
pub fn regions(platform_gen: &str) -> Result<(Ranges, Ranges), String> {
    let regions: Regions =
        serde_json::from_str(platform_gen).map_err(|e| format!("platform_gen.json: {e}"))?;
    Ok((
        ranges(regions.memory, "memory")?,
        ranges(regions.devices, "devices")?,
    ))
}

/// One cell count, `#address-cells` or `#size-cells`: one big-endian `u32`.
fn cells(node: FdtNode, name: &str, default: usize) -> Result<usize, String> {
    match node.property(name) {
        None => Ok(default),
        Some(p) => match <[u8; 4]>::try_from(p.value) {
            Ok(b) => Ok(u32::from_be_bytes(b) as usize),
            Err(_) => Err(format!("{}: {name} is not one cell", node.name)),
        },
    }
}

/// A number `cells` cells long, the first one most significant.
fn number(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |n, &b| n << 8 | u64::from(b))
}

impl Platform {
    /// Reads seL4's build's `platform_gen.json` and `kernel.dtb`. A node's registers are at
    /// physical addresses if each node above it, up to the root, maps its children's addresses to
    /// its own unchanged: it has an empty `ranges`, or is the root (Devicetree Specification v0.4,
    /// 2.3.8, read 2026-12-05). A node with no `ranges` doesn't map them, as `/cpus` doesn't, whose
    /// children's `reg` is a hart's number, so what is below it is left out. A node whose `ranges`
    /// translates addresses is refused if any node below it has a `reg`: the check has no case for
    /// addresses it would have to translate. With no `reg` below it there are none, as with the
    /// Star64's two (`/soc/e24@0` and `/soc/xrp@0`, each with one empty child). Refused too are a
    /// node of physical addresses with a `reg` of other than one or two cells to an address and to
    /// a size, or not a whole number of entries, or none, or an entry that is empty or runs past
    /// the top of the address space; and two nodes with one path.
    pub fn read(platform_gen: &str, dtb: &[u8]) -> Result<Platform, String> {
        let (memory, devices) = regions(platform_gen)?;
        let fdt = Fdt::new(dtb).map_err(|e| format!("device tree: {e}"))?;
        let root = fdt.find_node("/").ok_or("device tree: no root")?;
        let mut nodes = BTreeMap::new();
        walk(root, "", &mut nodes)?;
        Ok(Platform {
            memory,
            devices,
            nodes,
        })
    }
}

/// Adds to `nodes` the registers of `node`'s children, whose addresses are physical, and walks
/// each child that maps its own children's addresses unchanged.
fn walk(
    node: FdtNode,
    path: &str,
    nodes: &mut BTreeMap<String, Vec<Range<u64>>>,
) -> Result<(), String> {
    // The Devicetree Specification's defaults (2.3.5).
    let address_cells = cells(node, "#address-cells", 2)?;
    let size_cells = cells(node, "#size-cells", 1)?;
    for child in node.children() {
        let at = format!("{path}/{}", child.name);
        if let Some(reg) = child.property("reg") {
            if !(1..=2).contains(&address_cells) || !(1..=2).contains(&size_cells) {
                return Err(format!(
                    "{at}: reg in {address_cells} cells to an address and {size_cells} to a size"
                ));
            }
            let entry = 4 * (address_cells + size_cells);
            if reg.value.is_empty() || reg.value.len() % entry != 0 {
                return Err(format!(
                    "{at}: reg is {} bytes, not entries of {entry}",
                    reg.value.len()
                ));
            }
            let mut regs = Vec::new();
            for e in reg.value.chunks(entry) {
                let (start, size) = e.split_at(4 * address_cells);
                let (start, size) = (number(start), number(size));
                match start.checked_add(size) {
                    Some(end) if size > 0 => regs.push(start..end),
                    _ => return Err(format!("{at}: registers at {start:#x}, {size:#x} long")),
                }
            }
            if nodes.insert(at.clone(), regs).is_some() {
                return Err(format!("{at}: two nodes with this path"));
            }
        }
        match child.property("ranges") {
            None => {}
            Some(r) if r.value.is_empty() => walk(child, &at, nodes)?,
            Some(_) => {
                if let Some(below) = with_registers(child, &at) {
                    return Err(format!(
                        "{at}: translates the addresses of {below}, which the check has no case for"
                    ));
                }
            }
        }
    }
    Ok(())
}

/// The path of a node below `node` that has a `reg`, if one does.
fn with_registers(node: FdtNode, path: &str) -> Option<String> {
    node.children().find_map(|child| {
        let at = format!("{path}/{}", child.name);
        match child.property("reg") {
            Some(_) => Some(at),
            None => with_registers(child, &at),
        }
    })
}
