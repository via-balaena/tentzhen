//! The system's description, written as the spec rust-sel4's capDL initializer builds the system
//! from (`docs/riscv-computer.md`, "Built on seL4"). rust-sel4's own builds get that spec from
//! seL4's `parse-capDL`, in Haskell, or from a Python library; here it is written in Rust with
//! rust-sel4's own types for it (`sel4-capdl-initializer-types`), as JSON for
//! `sel4-capdl-initializer-add-spec`, which embeds it in the initializer.
//!
//! Step 0's system ([`step0`]) is one partition: one address space, mapped from the partition's
//! ELF image ([`Image`]), and two threads in it, the fault handler and the probe
//! (`tentzhen-step0`). Each thread has a stack with an unmapped page on either side, an IPC buffer,
//! and a CNode with one capability, to the one endpoint: the probe's can send with grant-reply,
//! which is what seL4 needs to deliver the probe's faults there; the handler's can only receive.
//! The serial port's page is the one device mapped, not executable, and marked uncached. On RISC-V
//! the mark changes nothing: the initializer gives seL4 the same attributes, 0, for cached and
//! uncached (`crates/sel4-capdl-initializer/types/src/when_sel4.rs`), and seL4 writes no cache bit
//! into a page's entry (`makeUserPTE`, `src/arch/riscv/kernel/vspace.c`, seL4 at 3338f802). Whether
//! the page is cached is up to the chip, not seL4, and on the board it is `unknown`. Both threads
//! run in one scheduler domain, [`STEP0_DOMAIN`], not the initializer's, and the domain schedule
//! runs that domain alone. Each rule is a test below.
//!
//! The initializer creates the objects in the order listed (`create_objects`, in
//! `crates/sel4-capdl-initializer/src/initialize.rs`, rust-sel4 at f631577e): first those at a
//! fixed physical address, in address order, then the rest from the largest to the smallest, and
//! it stops with a failed assertion if an object's size isn't the one its place says. So the
//! description is sorted that way, with seL4's sizes for each object ([`Sizes`]).

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::num::NonZero;

use object::LittleEndian;
use object::elf;
use object::read::elf::{ElfFile64, FileHeader, ProgramHeader};
use sel4_capdl_initializer_types::{
    Cap, CapSlot, CapTableEntry, DomainSchedDuration, DomainSchedEntry, Fill, FillEntry,
    FillEntryContent, FillEntryContentFileOffset, InputSpec, NamedObject, Object, ObjectId, Rights,
    Spec, Word, cap, object as obj,
};
use tentzhen_partition_abi as abi;

pub mod policy;

/// What a frame is filled with: bytes of a file in `add-spec`'s fill directory.
pub type Data = Fill<FillEntryContentFileOffset>;

pub const PAGE_BITS: u8 = 12;
pub const PAGE: u64 = 1 << PAGE_BITS;

/// QEMU `virt`'s serial port: `serial@10000000`, `reg = <0x00 0x10000000 0x00 0x100>` in its device
/// tree (QEMU 11.1.3, 2026-12-02).
pub const UART_PADDR: u64 = 0x1000_0000;

/// Each thread's stack, in pages.
pub const STACK_PAGES: u64 = 4;

/// The handler's priority is above the probe's, so the handler runs first and is waiting before
/// the probe starts.
pub const FAULT_HANDLER_PRIORITY: u8 = 200;
pub const PROBE_PRIORITY: u8 = 100;
const _: () = assert!(FAULT_HANDLER_PRIORITY > PROBE_PRIORITY);

/// The scheduler domain step 0's threads run in, which step 0's policy names for its partition.
/// Not domain 0, the initializer's (`policy::INITIALIZER_DOMAIN`).
pub const STEP0_DOMAIN: u8 = 1;
const _: () = assert!(STEP0_DOMAIN != policy::INITIALIZER_DOMAIN);

/// How long, in kernel ticks, each turn of [`STEP0_DOMAIN`] lasts in step 0's domain schedule,
/// which runs only that domain, one turn after another. The policy check doesn't read it, and what
/// another length would change is `unknown`.
pub const STEP0_DOMAIN_TICKS: u64 = 1;

/// Each thread's CNode holds two slots; only slot [`abi::FAULT_ENDPOINT_SLOT`] is used.
const CNODE_BITS: u8 = 1;

/// The sizes of seL4's objects in log2 bytes, for 64-bit RISC-V without MCS, from libsel4's
/// `sel4_arch_include/riscv64/sel4/sel4_arch/constants.h` and `arch_include/riscv/sel4/arch/
/// constants.h` (seL4 at 3338f802): a TCB is 10 bits, 11 with the FPU (`CONFIG_HAVE_FPU`); an
/// endpoint 4; a CNode slot 5; a page and a page table 12. That they are right is `tested` by
/// the boot: the initializer asserts each object's size as it creates it.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    pub tcb: u8,
}

const ENDPOINT_BITS: u8 = 4;
const SLOT_BITS: u8 = 5;
const PAGE_TABLE_BITS: u8 = 12;

impl Sizes {
    pub fn new(fpu: bool) -> Self {
        Self {
            tcb: if fpu { 11 } else { 10 },
        }
    }

    fn of(&self, object: &Object<Data>) -> Result<u8, String> {
        Ok(match object {
            Object::Frame(frame) => frame.size_bits,
            Object::PageTable(_) => PAGE_TABLE_BITS,
            Object::Tcb(_) => self.tcb,
            Object::CNode(cnode) => cnode.size_bits + SLOT_BITS,
            Object::Endpoint => ENDPOINT_BITS,
            other => return Err(format!("no size for {other:?}")),
        })
    }
}

/// A partition's ELF image, as far as the description needs it.
#[derive(Clone, Debug)]
pub struct Image {
    /// Its name in `add-spec`'s fill directory.
    pub file: String,
    pub entry: u64,
    pub segments: Vec<Segment>,
}

/// One loadable segment.
#[derive(Clone, Debug)]
pub struct Segment {
    pub vaddr: u64,
    pub mem_size: u64,
    pub offset: u64,
    pub file_size: u64,
    pub read: bool,
    pub write: bool,
    pub execute: bool,
}

impl Image {
    /// Reads a 64-bit little-endian RISC-V executable's loadable segments.
    pub fn parse(file: &str, bytes: &[u8]) -> Result<Self, String> {
        let elf = ElfFile64::<LittleEndian>::parse(bytes).map_err(|e| format!("{file}: {e}"))?;
        let endian = elf.endian();
        let header = elf.elf_header();
        if header.e_machine(endian) != elf::EM_RISCV {
            return Err(format!("{file}: not a RISC-V ELF"));
        }
        if header.e_type(endian) != elf::ET_EXEC {
            return Err(format!("{file}: not an executable"));
        }
        let mut segments = Vec::new();
        for ph in elf.elf_program_headers() {
            if ph.p_type(endian) != elf::PT_LOAD {
                continue;
            }
            let flags = ph.p_flags(endian);
            segments.push(Segment {
                vaddr: ph.p_vaddr(endian),
                mem_size: ph.p_memsz(endian),
                offset: ph.p_offset(endian),
                file_size: ph.p_filesz(endian),
                read: flags.0 & elf::PF_R.0 != 0,
                write: flags.0 & elf::PF_W.0 != 0,
                execute: flags.0 & elf::PF_X.0 != 0,
            });
        }
        Ok(Self {
            file: file.to_string(),
            entry: header.e_entry(endian),
            segments,
        })
    }
}

/// Where step 0's description puts each thread's pieces, for its tests.
#[derive(Clone, Copy, Debug)]
pub struct ThreadLayout {
    pub stack_bottom: u64,
    pub stack_top: u64,
    pub ipc_buffer: u64,
}

/// Where step 0's description maps things.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub fault_handler: ThreadLayout,
    pub probe: ThreadLayout,
    pub uart: u64,
}

/// The first virtual address seL4 maps nothing at for a user, on 64-bit RISC-V with Sv39
/// (`seL4_UserTop`, `libsel4/sel4_arch_include/riscv64/sel4/sel4_arch/constants.h`, at 3338f802).
const USER_TOP: u64 = 0x3f_ffff_f000;

/// One page of the image: its rights and what fills it.
#[derive(Default)]
struct ImagePage {
    rights: Option<(bool, bool, bool)>,
    fill: Vec<FillEntry<FillEntryContentFileOffset>>,
}

/// The image's pages, each with its segment's rights. A page two segments with different rights
/// would share is refused, as is a page both writable and executable.
fn image_pages(image: &Image) -> Result<BTreeMap<u64, ImagePage>, String> {
    let mut pages: BTreeMap<u64, ImagePage> = BTreeMap::new();
    let mut spans = Vec::new();
    for s in image.segments.iter().filter(|s| s.mem_size > 0) {
        if s.file_size > s.mem_size {
            return Err(format!("segment at {:#x}: more file than memory", s.vaddr));
        }
        let Some(end) = s.vaddr.checked_add(s.mem_size) else {
            return Err(format!(
                "segment at {:#x}: runs past the address space",
                s.vaddr
            ));
        };
        spans.push((s.vaddr, end));
        if s.write && s.execute {
            return Err(format!(
                "segment at {:#x}: writable and executable",
                s.vaddr
            ));
        }
        let rights = (s.read, s.write, s.execute);
        let mut page = s.vaddr / PAGE * PAGE;
        while page < end {
            let p = pages.entry(page).or_default();
            match p.rights {
                Some(r) if r != rights => {
                    return Err(format!(
                        "page {page:#x}: segments with different rights share it"
                    ));
                }
                _ => p.rights = Some(rights),
            }
            let lo = page.max(s.vaddr);
            let hi = (page + PAGE).min(s.vaddr + s.file_size);
            if lo < hi {
                p.fill.push(FillEntry {
                    range: (lo - page)..(hi - page),
                    content: FillEntryContent::Data(FillEntryContentFileOffset {
                        file: image.file.clone(),
                        file_offset: s.offset + (lo - s.vaddr),
                    }),
                });
            }
            page += PAGE;
        }
    }
    // Segments' memory overlaps nowhere, so neither do their fills.
    spans.sort();
    if let Some(w) = spans.windows(2).find(|w| w[0].1 > w[1].0) {
        return Err(format!(
            "segments at {:#x} and {:#x} overlap",
            w[0].0, w[1].0
        ));
    }
    for p in pages.values_mut() {
        p.fill.sort_by_key(|f| f.range.start);
    }
    Ok(pages)
}

struct Builder {
    objects: Vec<NamedObject<Data>>,
}

impl Builder {
    fn add(&mut self, name: impl Into<String>, object: Object<Data>) -> ObjectId {
        let id = ObjectId(self.objects.len().try_into().unwrap());
        self.objects.push(NamedObject {
            name: Some(name.into()),
            object,
        });
        id
    }

    fn frame(&mut self, name: impl Into<String>, paddr: Option<u64>, fill: Data) -> ObjectId {
        self.add(
            name,
            Object::Frame(obj::Frame {
                size_bits: PAGE_BITS,
                paddr: paddr.map(Word),
                init: fill,
            }),
        )
    }

    /// Sv39's three levels of page tables for `maps`, each a 4 KiB frame at a virtual address.
    fn page_tables(&mut self, maps: &BTreeMap<u64, cap::Frame>) -> Result<ObjectId, String> {
        let mut tree: BTreeMap<u64, BTreeMap<u64, BTreeMap<u64, cap::Frame>>> = BTreeMap::new();
        for (&vaddr, frame) in maps {
            // seL4 refuses a page that reaches its USER_TOP (`vtop >= USER_TOP`, in
            // `src/arch/riscv/kernel/vspace.c`).
            if vaddr % PAGE != 0 || vaddr > USER_TOP - PAGE {
                return Err(format!("can't map a page at {vaddr:#x}"));
            }
            let index = |level: u32| (vaddr >> (12 + 9 * (2 - level))) & 0x1ff;
            tree.entry(index(0))
                .or_default()
                .entry(index(1))
                .or_default()
                .insert(index(2), frame.clone());
        }
        let mut root_slots = Vec::new();
        for (i0, middle) in tree {
            let mut middle_slots = Vec::new();
            for (i1, leaves) in middle {
                let leaf_slots = leaves
                    .into_iter()
                    .map(|(i2, frame)| entry(i2, Cap::Frame(frame)))
                    .collect();
                let base = (i0 << 30) | (i1 << 21);
                let leaf = self.add(format!("pt_{base:#x}"), page_table(2, leaf_slots));
                middle_slots.push(entry(i1, Cap::PageTable(cap::PageTable { object: leaf })));
            }
            let middle = self.add(
                format!("pt_{:#x}_l1", i0 << 30),
                page_table(1, middle_slots),
            );
            root_slots.push(entry(i0, Cap::PageTable(cap::PageTable { object: middle })));
        }
        Ok(self.add("vspace", page_table(0, root_slots)))
    }

    /// Sorts the objects into the initializer's order and renumbers every capability to match.
    fn finish(self, sizes: &Sizes) -> Result<InputSpec, String> {
        let mut keyed = Vec::new();
        for (old, named) in self.objects.into_iter().enumerate() {
            let paddr = named.object.paddr().map(|w| w.0);
            let size = sizes.of(&named.object)?;
            keyed.push(((paddr.is_none(), paddr, Reverse(size)), old, named));
        }
        keyed.sort_by_key(|(key, old, _)| (*key, *old));
        let mut renumber = vec![ObjectId(0); keyed.len()];
        for (new, (_, old, _)) in keyed.iter().enumerate() {
            renumber[*old] = ObjectId(new.try_into().unwrap());
        }
        let mut objects: Vec<NamedObject<Data>> = keyed.into_iter().map(|(_, _, n)| n).collect();
        for named in &mut objects {
            let slots = match &mut named.object {
                Object::CNode(o) => &mut o.slots,
                Object::Tcb(o) => &mut o.slots,
                Object::PageTable(o) => &mut o.slots,
                _ => continue,
            };
            for e in slots {
                let old: usize = e.cap.obj().into();
                e.cap.set_obj(renumber[old]);
            }
        }
        let n = objects.len();
        Ok(Spec {
            objects,
            irqs: Vec::new(),
            domain_schedule: None,
            domain_set_start: None,
            domain_idx_shift: None,
            asid_slots: Vec::new(),
            root_objects: ObjectId(0)..ObjectId(n.try_into().unwrap()),
            untyped_covers: Vec::new(),
            cached_orig_cap_slots: None,
            log_level: None,
        })
    }
}

fn entry(slot: u64, cap: Cap) -> CapTableEntry {
    CapTableEntry {
        slot: CapSlot(slot.try_into().unwrap()),
        cap,
    }
}

fn page_table(level: u8, slots: Vec<CapTableEntry>) -> Object<Data> {
    Object::PageTable(obj::PageTable {
        x86_ept: false,
        is_root: level == 0,
        level: Some(level),
        slots,
    })
}

fn rights(read: bool, write: bool) -> Rights {
    Rights {
        read,
        write,
        grant: false,
        grant_reply: false,
    }
}

fn no_fill() -> Data {
    Fill {
        entries: Vec::new(),
    }
}

/// Step 0's system, for the partition image `image`, and where it maps things.
pub fn step0(image: &Image, sizes: &Sizes) -> Result<(InputSpec, Layout), String> {
    let pages = image_pages(image)?;
    let image_end = pages.keys().next_back().map_or(0, |p| p + PAGE);
    let in_image = |a: u64| pages.contains_key(&(a / PAGE * PAGE));
    if !in_image(image.entry) || !pages[&(image.entry / PAGE * PAGE)].rights.unwrap().2 {
        return Err(format!(
            "entry {:#x} isn't in an executable page",
            image.entry
        ));
    }

    let mut b = Builder {
        objects: Vec::new(),
    };
    let mut maps: BTreeMap<u64, cap::Frame> = BTreeMap::new();
    for (&vaddr, page) in &pages {
        let (read, write, execute) = page.rights.unwrap();
        let frame = b.frame(
            format!("image_{vaddr:#x}"),
            None,
            Fill {
                entries: page.fill.clone(),
            },
        );
        maps.insert(
            vaddr,
            cap::Frame {
                object: frame,
                rights: rights(read, write),
                cached: true,
                executable: execute,
            },
        );
    }

    // After the image, an unmapped page; then for each thread its stack, an unmapped page, its IPC
    // buffer and an unmapped page; then the serial port.
    let mut cursor = image_end + PAGE;
    let mut thread = |b: &mut Builder, name: &str| {
        let stack_bottom = cursor;
        for i in 0..STACK_PAGES {
            let frame = b.frame(format!("stack_{name}_{i}"), None, no_fill());
            maps.insert(
                stack_bottom + i * PAGE,
                cap::Frame {
                    object: frame,
                    rights: rights(true, true),
                    cached: true,
                    executable: false,
                },
            );
        }
        let stack_top = stack_bottom + STACK_PAGES * PAGE;
        let ipc_buffer = stack_top + PAGE;
        let ipc_frame = b.frame(format!("ipc_buffer_{name}"), None, no_fill());
        let ipc_cap = cap::Frame {
            object: ipc_frame,
            rights: rights(true, true),
            cached: true,
            executable: false,
        };
        maps.insert(ipc_buffer, ipc_cap.clone());
        cursor = ipc_buffer + 2 * PAGE;
        (
            ThreadLayout {
                stack_bottom,
                stack_top,
                ipc_buffer,
            },
            ipc_cap,
        )
    };
    let (handler_layout, handler_ipc) = thread(&mut b, "fault_handler");
    let (probe_layout, probe_ipc) = thread(&mut b, "probe");
    let uart = cursor;
    let uart_frame = b.frame("uart", Some(UART_PADDR), no_fill());
    maps.insert(
        uart,
        cap::Frame {
            object: uart_frame,
            rights: rights(true, true),
            // A mark only, on RISC-V: see the module's doc.
            cached: false,
            executable: false,
        },
    );
    let vspace = b.page_tables(&maps)?;

    let endpoint = b.add("fault_endpoint", Object::Endpoint);
    let cnode = |b: &mut Builder, name: &str, rights: Rights| {
        b.add(
            format!("cnode_{name}"),
            Object::CNode(obj::CNode {
                size_bits: CNODE_BITS,
                slots: vec![entry(
                    abi::FAULT_ENDPOINT_SLOT,
                    Cap::Endpoint(cap::Endpoint {
                        object: endpoint,
                        badge: Word(0),
                        rights,
                    }),
                )],
            }),
        )
    };
    let handler_cnode = cnode(
        &mut b,
        "fault_handler",
        Rights {
            read: true,
            write: false,
            grant: false,
            grant_reply: false,
        },
    );
    let probe_cnode = cnode(
        &mut b,
        "probe",
        Rights {
            read: false,
            write: true,
            grant: false,
            grant_reply: true,
        },
    );

    let tcb = |b: &mut Builder,
               name: &str,
               role: u64,
               layout: &ThreadLayout,
               cnode: ObjectId,
               ipc: cap::Frame,
               prio: u8,
               fault_endpoint: u64| {
        let mut gprs = vec![Word(0); abi::ARGS];
        gprs[abi::ARG_ROLE] = Word(role);
        gprs[abi::ARG_IPC_BUFFER] = Word(layout.ipc_buffer);
        gprs[abi::ARG_UART] = Word(uart);
        b.add(
            format!("tcb_{name}"),
            Object::Tcb(obj::Tcb {
                slots: vec![
                    CapTableEntry {
                        slot: obj::Tcb::SLOT_CSPACE,
                        cap: Cap::CNode(cap::CNode {
                            object: cnode,
                            guard: Word(0),
                            guard_size: 64 - CNODE_BITS,
                        }),
                    },
                    CapTableEntry {
                        slot: obj::Tcb::SLOT_VSPACE,
                        cap: Cap::PageTable(cap::PageTable { object: vspace }),
                    },
                    CapTableEntry {
                        slot: obj::Tcb::SLOT_IPC_BUFFER,
                        cap: Cap::Frame(ipc),
                    },
                ],
                extra: Box::new(obj::TcbExtraInfo {
                    ipc_buffer_addr: Word(layout.ipc_buffer),
                    affinity: Word(0),
                    prio,
                    max_prio: 0,
                    // The kernel has no FPU to turn off for a thread.
                    fpu_disabled: false,
                    resume: true,
                    domain: Some(STEP0_DOMAIN),
                    ip: Word(image.entry),
                    sp: Word(layout.stack_top),
                    gprs,
                    master_fault_ep: Some(Word(fault_endpoint)),
                }),
            }),
        )
    };
    // The handler has no fault endpoint (a null capability pointer): a fault of its own stops it.
    tcb(
        &mut b,
        "fault_handler",
        abi::ROLE_FAULT_HANDLER,
        &handler_layout,
        handler_cnode,
        handler_ipc,
        FAULT_HANDLER_PRIORITY,
        0,
    );
    tcb(
        &mut b,
        "probe",
        abi::ROLE_PROBE,
        &probe_layout,
        probe_cnode,
        probe_ipc,
        PROBE_PRIORITY,
        abi::FAULT_ENDPOINT_SLOT,
    );

    let layout = Layout {
        fault_handler: handler_layout,
        probe: probe_layout,
        uart,
    };
    let mut spec = b.finish(sizes)?;
    // The schedule runs step 0's domain alone, from its first entry. The initializer writes it, and
    // starts it last (`init_domain_schedule`, `start_domain_schedule`); seL4 then switches to it at
    // once, and never back to the initializer's domain, which the schedule doesn't run.
    spec.domain_schedule = Some(vec![DomainSchedEntry {
        domain: STEP0_DOMAIN,
        duration: DomainSchedDuration::Ticks(NonZero::new(STEP0_DOMAIN_TICKS).unwrap()),
    }]);
    spec.domain_set_start = Some(Word(0));
    Ok((spec, layout))
}

/// The spec as `add-spec --spec-json` reads it.
pub fn to_json(spec: &InputSpec) -> String {
    serde_json::to_string_pretty(spec).unwrap()
}

#[cfg(test)]
mod tests;
