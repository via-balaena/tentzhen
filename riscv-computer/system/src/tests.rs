use std::collections::BTreeSet;
use std::ops::Range;

use sel4_capdl_initializer_types::{IrqEntry, UntypedCover};

use super::*;
use crate::platform::Platform;

/// An image of three segments, each on pages of its own: text, then read-only data, then data and
/// bss, whose memory runs past its file. rust-lld lays out step 0's partition otherwise: read-only
/// data, then text, then bss alone, with no data (llvm-readobj on the partition built 2026-12-03);
/// the QEMU test builds from that one.
fn image() -> Image {
    let seg = |vaddr, mem_size, offset, file_size, read, write, execute| Segment {
        vaddr,
        mem_size,
        offset,
        file_size,
        read,
        write,
        execute,
    };
    Image {
        file: "partition.elf".into(),
        entry: 0x10010,
        segments: vec![
            seg(0x10000, 0x1800, 0x0, 0x1800, true, false, true),
            seg(0x12800, 0x500, 0x1800, 0x500, true, false, false),
            seg(0x13d00, 0x2400, 0x1d00, 0x100, true, true, false),
        ],
    }
}

fn spec() -> (InputSpec, Layout) {
    step0(&image(), &Sizes::new(false)).unwrap()
}

fn object(spec: &InputSpec, id: ObjectId) -> &NamedObject<Data> {
    &spec.objects[usize::from(id)]
}

fn named<'a>(spec: &'a InputSpec, name: &str) -> &'a Object<Data> {
    &spec
        .objects
        .iter()
        .find(|o| o.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no object {name}"))
        .object
}

fn slots(o: &Object<Data>) -> &[CapTableEntry] {
    match o {
        Object::CNode(o) => &o.slots,
        Object::Tcb(o) => &o.slots,
        Object::PageTable(o) => &o.slots,
        _ => &[],
    }
}

/// Every page the root page table maps, with the frame capability that maps it, walked as the
/// initializer walks it (`init_vspace`).
fn mappings(spec: &InputSpec) -> BTreeMap<u64, cap::Frame> {
    fn walk(
        spec: &InputSpec,
        pt: ObjectId,
        level: u32,
        base: u64,
        out: &mut BTreeMap<u64, cap::Frame>,
    ) {
        for e in slots(&object(spec, pt).object) {
            let vaddr = base + (u64::from(e.slot.0) << (12 + 9 * (2 - level)));
            match &e.cap {
                Cap::Frame(f) => {
                    assert_eq!(level, 2, "a frame mapped above the leaf level");
                    out.insert(vaddr, f.clone());
                }
                Cap::PageTable(p) => walk(spec, p.object, level + 1, vaddr, out),
                other => panic!("a page table holds {other:?}"),
            }
        }
    }
    let root = spec
        .objects
        .iter()
        .position(|o| matches!(&o.object, Object::PageTable(p) if p.is_root))
        .unwrap();
    let mut out = BTreeMap::new();
    walk(spec, ObjectId(root as u32), 0, 0, &mut out);
    out
}

/// Every page the root page table named `root` maps, as [`mappings`] walks it.
fn mappings_of(spec: &InputSpec, root: &str) -> BTreeMap<u64, cap::Frame> {
    let mut s = spec.clone();
    let at = s
        .objects
        .iter()
        .position(|o| o.name.as_deref() == Some(root))
        .unwrap_or_else(|| panic!("no object {root}"));
    // Only `root` is a root, so `mappings` walks from it.
    for (i, o) in s.objects.iter_mut().enumerate() {
        if let Object::PageTable(p) = &mut o.object {
            p.is_root = i == at;
        }
    }
    assert!(
        matches!(&s.objects[at].object, Object::PageTable(p) if p.is_root),
        "{root}"
    );
    mappings(&s)
}

#[test]
fn objects_come_in_the_order_the_initializer_creates_them() {
    let (spec, _) = spec();
    let sizes = Sizes::new(false);
    let fixed: Vec<u64> = spec
        .objects
        .iter()
        .filter_map(|o| o.object.paddr())
        .map(|w| w.0)
        .collect();
    assert_eq!(fixed, [UART_PADDR]);
    assert!(
        spec.objects[0].object.paddr().is_some(),
        "objects at a fixed address come first"
    );
    let rest: Vec<u8> = spec.objects[1..]
        .iter()
        .map(|o| sizes.of(&o.object).unwrap())
        .collect();
    assert!(
        rest.windows(2).all(|w| w[0] >= w[1]),
        "not largest first: {rest:?}"
    );
    assert_eq!(usize::from(spec.root_objects.end), spec.objects.len());
    assert_eq!(usize::from(spec.root_objects.start), 0);
}

#[test]
fn with_an_fpu_a_tcb_is_larger_and_still_in_order() {
    let sizes = Sizes::new(true);
    let (spec, _) = step0(&image(), &sizes).unwrap();
    let rest: Vec<u8> = spec.objects[1..]
        .iter()
        .map(|o| sizes.of(&o.object).unwrap())
        .collect();
    assert!(
        rest.windows(2).all(|w| w[0] >= w[1]),
        "not largest first: {rest:?}"
    );
    assert!(rest.contains(&11));
}

#[test]
fn every_capability_names_an_object_of_its_kind() {
    let (spec, _) = spec();
    let mut caps = 0;
    for o in &spec.objects {
        for e in slots(&o.object) {
            caps += 1;
            let target = &object(&spec, e.cap.obj()).object;
            let kinds_match = matches!(
                (&e.cap, target),
                (Cap::Frame(_), Object::Frame(_))
                    | (Cap::PageTable(_), Object::PageTable(_))
                    | (Cap::CNode(_), Object::CNode(_))
                    | (Cap::Endpoint(_), Object::Endpoint)
            );
            assert!(
                kinds_match,
                "{:?} holds {:?}, naming {target:?}",
                o.name, e.cap
            );
        }
    }
    assert!(caps > 10, "{caps} capabilities");
}

#[test]
fn the_image_lands_where_its_segments_say() {
    let (spec, _) = spec();
    let maps = mappings(&spec);
    for s in &image().segments {
        for a in (s.vaddr..s.vaddr + s.mem_size).step_by(0x80) {
            let page = a / PAGE * PAGE;
            let frame = &maps[&page];
            assert_eq!(frame.rights.read, s.read, "{a:#x}");
            assert_eq!(frame.rights.write, s.write, "{a:#x}");
            assert_eq!(frame.executable, s.execute, "{a:#x}");
            let Object::Frame(f) = &object(&spec, frame.object).object else {
                panic!()
            };
            let filled = f
                .init
                .entries
                .iter()
                .find(|e| e.range.contains(&(a - page)));
            if a < s.vaddr + s.file_size {
                let e = filled.unwrap_or_else(|| panic!("{a:#x} not filled"));
                let FillEntryContent::Data(d) = &e.content else {
                    panic!()
                };
                assert_eq!(d.file, "partition.elf");
                assert_eq!(
                    d.file_offset + (a - page - e.range.start),
                    s.offset + (a - s.vaddr)
                );
            } else {
                assert!(filled.is_none(), "{a:#x} is bss, but filled");
            }
        }
    }
}

#[test]
fn no_page_is_both_writable_and_executable() {
    let (spec, layout) = spec();
    let maps = mappings(&spec);
    assert!(maps.values().all(|f| !(f.rights.write && f.executable)));
    let executable: Vec<u64> = maps
        .iter()
        .filter(|(_, f)| f.executable)
        .map(|(&a, _)| a)
        .collect();
    assert_eq!(executable, [0x10000, 0x11000], "only the text's pages");
    assert!(!maps[&layout.uart].executable);
}

#[test]
fn the_serial_port_is_the_one_device_and_is_marked_uncached() {
    let (spec, layout) = spec();
    let maps = mappings(&spec);
    let devices: Vec<u64> = maps
        .iter()
        .filter(|(_, f)| object(&spec, f.object).object.paddr().is_some())
        .map(|(&a, _)| a)
        .collect();
    assert_eq!(devices, [layout.uart]);
    assert!(!maps[&layout.uart].cached);
    assert!(maps.iter().all(|(&a, f)| f.cached || a == layout.uart));
}

#[test]
fn each_stack_has_an_unmapped_page_on_either_side() {
    let (spec, layout) = spec();
    let maps = mappings(&spec);
    for t in [layout.fault_handler, layout.probe] {
        assert!(!maps.contains_key(&(t.stack_bottom - PAGE)));
        assert!(!maps.contains_key(&t.stack_top));
        for a in (t.stack_bottom..t.stack_top).step_by(PAGE as usize) {
            assert!(maps[&a].rights.write && !maps[&a].executable);
        }
        assert!(maps.contains_key(&t.ipc_buffer));
    }
}

/// The serial port has an unmapped page on either side, in step 0's partition and in step 1's a,
/// which map it: below it, after the image's last page, and above it, before the first stack.
#[test]
fn the_serial_port_has_an_unmapped_page_on_either_side() {
    let (step0, layout0) = spec();
    let (step1, layout1) = step1_spec();
    for (maps, uart) in [
        (mappings(&step0), layout0.uart),
        (mappings_of(&step1, "a_vspace"), layout1.uart),
    ] {
        assert!(!maps.contains_key(&(uart - PAGE)));
        assert!(!maps.contains_key(&(uart + PAGE)));
        let below = maps.range(..uart).next_back().map(|(&a, _)| a);
        assert_eq!(below, Some(uart - 2 * PAGE), "the image's last page");
    }
}

#[test]
fn the_probe_can_only_send_to_the_fault_endpoint_and_the_handler_only_receive() {
    let (spec, _) = spec();
    // Each thread's CNode is the one its TCB's CSpace slot names, not one found by its name.
    let endpoint_cap = |tcb: &str| {
        let Object::Tcb(t) = named(&spec, tcb) else {
            panic!()
        };
        let cspace = t.slots.iter().find(|s| s.slot == obj::Tcb::SLOT_CSPACE);
        let Some(Cap::CNode(cspace)) = cspace.map(|s| &s.cap) else {
            panic!("{tcb} has no CSpace")
        };
        let Object::CNode(c) = &object(&spec, cspace.object).object else {
            panic!()
        };
        assert_eq!(c.slots.len(), 1, "{tcb}'s CNode holds one capability");
        assert_eq!(u64::from(c.slots[0].slot.0), abi::FAULT_ENDPOINT_SLOT);
        let Cap::Endpoint(e) = &c.slots[0].cap else {
            panic!()
        };
        (cspace.object, e.clone())
    };
    let (probe_cnode, probe) = endpoint_cap("tcb_probe");
    let (handler_cnode, handler) = endpoint_cap("tcb_fault_handler");
    assert_ne!(probe_cnode, handler_cnode);
    assert_eq!(probe.object, handler.object);
    let r = &probe.rights;
    assert!(r.write && r.grant_reply && !r.read && !r.grant);
    let r = &handler.rights;
    assert!(r.read && !r.write && !r.grant && !r.grant_reply);

    let fault_ep = |tcb: &str| {
        let Object::Tcb(t) = named(&spec, tcb) else {
            panic!()
        };
        t.extra.master_fault_ep.unwrap().0
    };
    assert_eq!(fault_ep("tcb_probe"), abi::FAULT_ENDPOINT_SLOT);
    assert_eq!(fault_ep("tcb_fault_handler"), 0);
}

/// Step 0 is one partition, and its threads run in one domain, [`STEP0_DOMAIN`], not the
/// initializer's; its domain schedule runs that domain alone, from the schedule's first entry.
#[test]
fn step0_s_threads_run_in_one_domain_and_its_schedule_runs_that_one_alone() {
    let (spec, _) = spec();
    let mut tcbs = 0;
    for o in &spec.objects {
        if let Object::Tcb(t) = &o.object {
            assert_eq!(t.extra.domain, Some(STEP0_DOMAIN), "{:?}", o.name);
            tcbs += 1;
        }
    }
    assert_eq!(tcbs, 2);
    assert_eq!(
        spec.domain_schedule,
        Some(vec![DomainSchedEntry {
            domain: STEP0_DOMAIN,
            duration: DomainSchedDuration::Ticks(NonZero::new(STEP0_DOMAIN_TICKS).unwrap()),
        }])
    );
    assert_eq!(spec.domain_set_start, Some(Word(0)));
    assert!(spec.domain_idx_shift.is_none());
}

#[test]
fn each_thread_gets_its_role_its_stack_and_its_ipc_buffer() {
    let (spec, layout) = spec();
    for (name, role, t, prio) in [
        (
            "tcb_fault_handler",
            abi::ROLE_FAULT_HANDLER,
            layout.fault_handler,
            FAULT_HANDLER_PRIORITY,
        ),
        ("tcb_probe", abi::ROLE_PROBE, layout.probe, PROBE_PRIORITY),
    ] {
        let Object::Tcb(tcb) = named(&spec, name) else {
            panic!()
        };
        let x = &tcb.extra;
        assert_eq!(x.ip.0, image().entry);
        assert_eq!(x.sp.0, t.stack_top);
        assert_eq!(x.sp.0 % 16, 0);
        assert_eq!(x.ipc_buffer_addr.0, t.ipc_buffer);
        assert_eq!(x.gprs[abi::ARG_ROLE].0, role);
        assert_eq!(x.gprs[abi::ARG_IPC_BUFFER].0, t.ipc_buffer);
        assert_eq!(x.gprs[abi::ARG_UART].0, layout.uart);
        assert_eq!(x.prio, prio);
        assert_eq!(x.max_prio, 0);
        assert!(x.resume);
        let ipc = tcb
            .slots
            .iter()
            .find(|e| e.slot == obj::Tcb::SLOT_IPC_BUFFER)
            .unwrap();
        assert_eq!(
            mappings(&spec)[&t.ipc_buffer],
            *ipc.cap.as_::<cap::Frame>().unwrap()
        );
    }
}

#[test]
fn the_json_reads_back_as_the_same_description() {
    let (spec, _) = spec();
    let back: InputSpec = serde_json::from_str(&to_json(&spec)).unwrap();
    assert_eq!(back, spec);
}

#[test]
fn a_page_two_segments_with_different_rights_would_share_is_refused() {
    let mut i = image();
    i.segments[1].vaddr = 0x11900;
    let e = step0(&i, &Sizes::new(false)).unwrap_err();
    assert!(e.contains("different rights"), "{e}");
}

#[test]
fn a_writable_and_executable_segment_is_refused() {
    let mut i = image();
    i.segments[0].write = true;
    let e = step0(&i, &Sizes::new(false)).unwrap_err();
    assert!(e.contains("writable and executable"), "{e}");
}

#[test]
fn an_entry_outside_the_text_is_refused() {
    let mut i = image();
    i.entry = 0x13d00;
    assert!(step0(&i, &Sizes::new(false)).unwrap_err().contains("entry"));
}

/// A 64-bit little-endian ELF header and one program header, as the spec gives them.
fn elf(machine: elf::Machine, kind: elf::FileType) -> Vec<u8> {
    let mut b = vec![0x7f, b'E', b'L', b'F', 2, 1, 1, 0];
    b.resize(16, 0);
    b.extend(kind.0.to_le_bytes()); // e_type
    b.extend(machine.0.to_le_bytes());
    b.extend(1u32.to_le_bytes()); // e_version
    b.extend(0x10010u64.to_le_bytes()); // e_entry
    b.extend(64u64.to_le_bytes()); // e_phoff
    b.extend(0u64.to_le_bytes()); // e_shoff
    b.extend(0u32.to_le_bytes()); // e_flags
    b.extend(64u16.to_le_bytes()); // e_ehsize
    b.extend(56u16.to_le_bytes()); // e_phentsize
    b.extend(1u16.to_le_bytes()); // e_phnum
    b.extend([0u8; 6]); // e_shentsize, e_shnum, e_shstrndx
    assert_eq!(b.len(), 64);
    b.extend(elf::PT_LOAD.0.to_le_bytes());
    b.extend((elf::PF_R.0 | elf::PF_X.0).to_le_bytes());
    for v in [0u64, 0x10000, 0x10000, 0x78, 0x78, 0x1000] {
        b.extend(v.to_le_bytes()); // offset, vaddr, paddr, filesz, memsz, align
    }
    b.extend([0x13, 0, 0, 0]); // nop, so the file reaches filesz
    b
}

#[test]
fn an_image_is_read_from_its_program_headers() {
    let i = Image::parse("p.elf", &elf(elf::EM_RISCV, elf::ET_EXEC)).unwrap();
    assert_eq!(i.entry, 0x10010);
    assert_eq!(i.segments.len(), 1);
    let s = &i.segments[0];
    assert_eq!(
        (s.vaddr, s.mem_size, s.offset, s.file_size),
        (0x10000, 0x78, 0, 0x78)
    );
    assert!(s.read && s.execute && !s.write);
}

#[test]
fn an_image_for_another_machine_or_not_an_executable_is_refused() {
    assert!(
        Image::parse("p", &elf(elf::EM_AARCH64, elf::ET_EXEC))
            .unwrap_err()
            .contains("RISC-V")
    );
    assert!(
        Image::parse("p", &elf(elf::EM_RISCV, elf::ET_DYN))
            .unwrap_err()
            .contains("executable")
    );
    assert!(Image::parse("p", b"not an elf").is_err());
}

#[test]
fn a_segment_running_past_the_address_space_is_refused() {
    let mut image = image();
    image.segments[2].vaddr = u64::MAX - 0xfff;
    assert!(
        step0(&image, &Sizes::new(false))
            .unwrap_err()
            .contains("past the address space")
    );
}

#[test]
fn segments_whose_memory_overlaps_are_refused() {
    // The data segment's bss reaching into the next segment's bytes, both with the same rights.
    let mut image = image();
    let data = image.segments[2].clone();
    image.segments.push(Segment {
        vaddr: data.vaddr + data.mem_size - 0x10,
        offset: data.offset + 0x200,
        file_size: 0x20,
        mem_size: 0x20,
        ..data
    });
    assert!(
        step0(&image, &Sizes::new(false))
            .unwrap_err()
            .contains("overlap")
    );
}

#[test]
fn a_page_reaching_sel4_s_user_top_is_refused() {
    let mut b = Builder {
        objects: Vec::new(),
    };
    let object = b.frame("f", None, no_fill());
    let frame = cap::Frame {
        object,
        rights: rights(true, false),
        cached: true,
        executable: false,
    };
    let mut at = |vaddr: u64| b.page_tables("", &BTreeMap::from([(vaddr, frame.clone())]));
    assert!(at(USER_TOP - PAGE).is_ok(), "the last page seL4 maps");
    assert!(at(USER_TOP).is_err(), "seL4 maps nothing from USER_TOP");
    assert!(at(PAGE + 8).is_err(), "not on a page");
}

fn step0_policy() -> policy::Policy {
    policy::load(policy::STEP0).unwrap()
}

fn refused(result: Result<(), String>, says: &str) {
    let e = result.expect_err(says);
    assert!(e.contains(says), "refused for another reason: {e}");
}

#[test]
fn step0_keeps_to_its_policy() {
    policy::check(&spec().0, &step0_policy(), &qemu()).unwrap();
}

/// Each capability the check takes confers what l4v says it does, but a frame's in two places. A
/// thread's IPC buffer confers Read and Write whatever its rights are; and a frame's capability
/// that doesn't let it be read is refused, whether or not the page may be written or run.
#[test]
fn a_capability_confers_what_l4v_says_it_does() {
    use policy::Auth::*;
    let r = |read, write, grant, grant_reply| Rights {
        read,
        write,
        grant,
        grant_reply,
    };
    let ep = |rights| {
        Cap::Endpoint(cap::Endpoint {
            object: ObjectId(0),
            badge: Word(0),
            rights,
        })
    };
    let ntfn = |rights| {
        Cap::Notification(cap::Notification {
            object: ObjectId(0),
            badge: Word(0),
            rights,
        })
    };
    let frame = |rights| {
        Cap::Frame(cap::Frame {
            object: ObjectId(0),
            rights,
            cached: true,
            executable: false,
        })
    };
    let any = CapSlot(0);
    let bound = obj::Tcb::SLOT_BOUND_NOTIFICATION;
    let buffer = obj::Tcb::SLOT_IPC_BUFFER;
    for (cap, in_tcb, slot, auth) in [
        (
            ep(r(true, false, false, false)),
            false,
            any,
            vec![Reset, Receive],
        ),
        (
            ep(r(false, true, false, false)),
            false,
            any,
            vec![Reset, SyncSend],
        ),
        (
            ep(r(false, true, false, true)),
            false,
            any,
            vec![Reset, SyncSend, Call],
        ),
        (ep(r(false, false, false, true)), false, any, vec![Reset]),
        (
            ep(r(false, false, true, false)),
            false,
            any,
            policy::EVERY_AUTH.to_vec(),
        ),
        (
            ntfn(r(true, true, true, true)),
            false,
            any,
            vec![Reset, Receive, Notify],
        ),
        (
            ntfn(r(false, true, false, false)),
            true,
            bound,
            vec![Receive, Reset],
        ),
        (
            ntfn(r(false, true, false, false)),
            true,
            any,
            vec![Reset, Notify],
        ),
        (
            frame(r(true, true, false, false)),
            false,
            any,
            vec![Read, Write],
        ),
        (frame(r(true, false, true, true)), false, any, vec![Read]),
        (
            frame(r(true, false, false, false)),
            true,
            buffer,
            vec![Read, Write],
        ),
        (
            frame(r(false, false, false, false)),
            true,
            buffer,
            vec![Read, Write],
        ),
        (
            frame(r(true, false, false, false)),
            false,
            buffer,
            vec![Read],
        ),
        (frame(r(true, false, false, false)), true, any, vec![Read]),
        (
            Cap::Tcb(cap::Tcb {
                object: ObjectId(0),
            }),
            false,
            any,
            vec![Control],
        ),
        (
            Cap::PageTable(cap::PageTable {
                object: ObjectId(0),
            }),
            false,
            any,
            vec![Control],
        ),
    ] {
        let want: BTreeSet<policy::Auth> = auth.into_iter().collect();
        assert_eq!(
            policy::conferred(&cap, in_tcb, slot).unwrap(),
            want,
            "{cap:?}"
        );
    }
    for cap in [
        Cap::DomainSet(cap::DomainSet {
            object: ObjectId(0),
        }),
        Cap::Untyped(cap::Untyped {
            object: ObjectId(0),
        }),
    ] {
        assert_eq!(
            policy::conferred(&cap, false, any).unwrap(),
            BTreeSet::from([Control]),
            "{cap:?}"
        );
    }
    // Interrupts and ASIDs aren't checked, and a reply capability has no case: each is refused.
    for cap in [
        Cap::Reply(cap::Reply {
            object: ObjectId(0),
            rights: r(true, true, false, false),
        }),
        Cap::IrqHandler(cap::IrqHandler {
            object: ObjectId(0),
        }),
        Cap::RiscvIrqHandler(cap::RiscvIrqHandler {
            object: ObjectId(0),
        }),
        Cap::AsidPool(cap::AsidPool {
            object: ObjectId(0),
        }),
    ] {
        assert!(policy::conferred(&cap, false, any).is_err(), "{cap:?}");
    }
    // So is a frame's that doesn't let it be read, outside a thread's IPC buffer slot.
    for (write, executable) in [(false, false), (true, false), (false, true), (true, true)] {
        let cap = Cap::Frame(cap::Frame {
            object: ObjectId(0),
            rights: r(false, write, false, false),
            cached: true,
            executable,
        });
        for (in_tcb, slot) in [(false, any), (true, any), (false, buffer)] {
            let e = policy::conferred(&cap, in_tcb, slot).unwrap_err();
            assert!(e.starts_with("no case written for a frame that may not be read"));
        }
    }
}

/// The slots of the object of `spec` named `name`, to change.
fn slots_of<'a>(spec: &'a mut InputSpec, name: &str) -> &'a mut Vec<CapTableEntry> {
    let o = spec
        .objects
        .iter_mut()
        .find(|o| o.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no {name}"));
    match &mut o.object {
        Object::CNode(o) => &mut o.slots,
        Object::Tcb(o) => &mut o.slots,
        Object::PageTable(o) => &mut o.slots,
        other => panic!("{name} has no slots: {other:?}"),
    }
}

/// A description that says two things of one slot is refused, in each kind of object that holds
/// capabilities, though the two be the same; so is a page table's slot past its 512th, and what a
/// description says of interrupts or ASID pools beside its objects.
#[test]
fn a_slot_holds_one_capability_and_nothing_is_said_beside_the_objects() {
    let (spec, layout) = step4_spec();
    let policy = step4_policy();
    let check = |s: &InputSpec| policy::check(s, &policy, &qemu());
    let leaf = format!("b_pt_{:#x}", layout.asked_at[0] >> 21 << 21);
    for name in ["b_tcb_main", &leaf, "b_vspace"] {
        let mut s = spec.clone();
        let slots = slots_of(&mut s, name);
        let again = slots[0].clone();
        let slot = again.slot.0;
        slots.push(again);
        assert_eq!(
            check(&s),
            Err(format!("{name} holds two capabilities in slot {slot}"))
        );
    }
    let own = Cap::Tcb(cap::Tcb {
        object: id_of(&spec, "b_tcb_main"),
    });
    let mut s = spec.clone();
    slots_of(&mut s, "b_cnode_main").push(entry(1, own.clone()));
    assert_eq!(check(&s), Ok(()));
    slots_of(&mut s, "b_cnode_main").push(entry(1, own));
    assert_eq!(
        check(&s),
        Err("b_cnode_main holds two capabilities in slot 1".to_string())
    );

    let page = mappings_of(&spec, "b_vspace")[&layout.asked_at[0]].clone();
    for (slot, says) in [
        (511, Ok(())),
        (
            512,
            Err(format!(
                "{leaf} holds a capability in slot 512, past its last"
            )),
        ),
    ] {
        let mut s = spec.clone();
        slots_of(&mut s, &leaf).push(entry(slot, Cap::Frame(page.clone())));
        assert_eq!(check(&s), says);
    }

    let beside = Err("no case written for interrupts, nor for ASID pools".to_string());
    let mut s = spec.clone();
    s.asid_slots.push(id_of(&spec, "b_cnode_main"));
    assert_eq!(check(&s), beside);
    let mut s = spec.clone();
    s.irqs.push(IrqEntry {
        irq: Word(1),
        handler: id_of(&spec, "b_cnode_main"),
    });
    assert_eq!(check(&s), beside);
}

/// Step 0's policy with `from` replaced by `to`, which must change it.
fn edited(from: &str, to: &str) -> policy::Policy {
    let text = policy::STEP0.replace(from, to);
    assert_ne!(text, policy::STEP0, "{from}");
    policy::load(&text).unwrap()
}

/// `spec` with `object` added as `name`, covering the serial port's page if `covers`, and the
/// capability `make` gives for it in slot `slot` of the object named `holder`.
fn with_cap(
    spec: &InputSpec,
    object: Object<Data>,
    name: &str,
    covers: bool,
    holder: &str,
    slot: CapSlot,
    make: fn(ObjectId) -> Cap,
) -> InputSpec {
    let mut s = spec.clone();
    let id = ObjectId(s.objects.len().try_into().unwrap());
    s.objects.push(NamedObject {
        name: Some(name.to_string()),
        object,
    });
    if covers {
        let uart = s
            .objects
            .iter()
            .position(|o| o.name.as_deref() == Some("uart"))
            .unwrap();
        let uart = ObjectId(uart.try_into().unwrap());
        s.untyped_covers.push(UntypedCover {
            parent: id,
            children: uart..ObjectId(uart.0 + 1),
        });
    }
    let found = s
        .objects
        .iter_mut()
        .find(|o| o.name.as_deref() == Some(holder))
        .unwrap();
    let slots = match &mut found.object {
        Object::CNode(o) => &mut o.slots,
        Object::Tcb(o) => &mut o.slots,
        Object::PageTable(o) => &mut o.slots,
        _ => panic!("{holder} holds no capabilities"),
    };
    assert!(slots.iter().all(|e| e.slot != slot), "{holder}: {slot:?}");
    slots.push(CapTableEntry {
        slot,
        cap: make(id),
    });
    s
}

#[test]
fn a_description_or_a_policy_that_don_t_match_are_refused() {
    let (spec, _) = spec();
    let policy = step0_policy();

    let mut more = spec.clone();
    let uart = more
        .objects
        .iter()
        .position(|o| o.name.as_deref() == Some("uart"))
        .unwrap();
    let probe = more
        .objects
        .iter_mut()
        .find(|o| o.name.as_deref() == Some("cnode_probe"))
        .unwrap();
    let Object::CNode(cnode) = &mut probe.object else {
        panic!("cnode_probe isn't a CNode")
    };
    cnode.slots.push(CapTableEntry {
        slot: CapSlot(2),
        cap: Cap::Tcb(cap::Tcb {
            object: ObjectId(uart.try_into().unwrap()),
        }),
    });
    // A thread capability to the serial port's page names an object of another kind.
    refused(policy::check(&more, &policy, &qemu()), "another kind");

    // A capability naming an object of another kind: a frame capability to a CNode.
    let wrong_kind = with_cap(
        &spec,
        Object::CNode(obj::CNode {
            size_bits: 1,
            slots: Vec::new(),
        }),
        "cnode_other",
        false,
        "cnode_probe",
        CapSlot(2),
        |object| {
            Cap::Frame(cap::Frame {
                object,
                rights: Rights {
                    read: true,
                    write: true,
                    grant: false,
                    grant_reply: false,
                },
                cached: true,
                executable: false,
            })
        },
    );
    refused(policy::check(&wrong_kind, &policy, &qemu()), "another kind");
    // An interrupt's object, of either kind, holding a capability.
    let mut irq = spec.clone();
    irq.objects.push(NamedObject {
        name: Some("cnode_irq".into()),
        object: Object::Irq(obj::Irq { slots: Vec::new() }),
    });
    refused(
        policy::check(&irq, &policy, &qemu()),
        "no case written for its kind",
    );

    refused(
        policy::check(
            &spec,
            &edited("auth = [\"Read\", \"Write\"]", "auth = [\"Read\"]"),
            &qemu(),
        ),
        "not in the policy",
    );
    refused(
        policy::check(
            &spec,
            &edited(
                "auth = [\"Read\", \"Write\"]",
                "auth = [\"Read\", \"Write\", \"Reset\"]",
            ),
            &qemu(),
        ),
        "used by nothing",
    );
    refused(
        policy::check(
            &spec,
            &edited("objects = [\"uart\"]", "objects = []"),
            &qemu(),
        ),
        "uart: in no label",
    );
    refused(
        policy::check(
            &spec,
            &edited("    \"vspace\",\n", "    \"vspace\",\n    \"uart\",\n"),
            &qemu(),
        ),
        "uart: in step0 and in serial",
    );
    refused(
        policy::check(
            &spec,
            &edited("    \"vspace\",\n", "    \"vspace\",\n    \"nothing_*\",\n"),
            &qemu(),
        ),
        "nothing_* names no object",
    );
}

/// seL4 gives its first thread, rust-sel4's initializer, three global capabilities on RISC-V: IRQ
/// control (seL4's `src/arch/riscv/kernel/boot.c`), the domain capability and ASID control
/// (`src/kernel/boot.c`); only x86's and Arm's boot code write its other global ones. The check
/// passes none of them. Of the kinds of capability in rust-sel4's capDL types it takes eight, and
/// the types have none for IRQ control or ASID control, which l4v's capDL has. It refuses a domain
/// capability in a CNode, a thread or a page table, the objects it takes that hold capabilities,
/// even in a description of one label: the capability refers to every object, the initializer's
/// among them (`cdl_obj_refs`), which no policy may name. An untyped capability that covers
/// another label's object, directly or through an untyped object it covers, passes only where the
/// policy allows its holder Control over that label, which, for a label that holds a thread, is not
/// well formed.
#[test]
fn no_global_capability_nor_untyped_one_beyond_the_policy_passes_the_check() {
    let o = ObjectId(0);
    let all = Rights {
        read: true,
        write: true,
        grant: true,
        grant_reply: true,
    };
    let every = [
        Cap::Untyped(cap::Untyped { object: o }),
        Cap::Endpoint(cap::Endpoint {
            object: o,
            badge: Word(0),
            rights: all,
        }),
        Cap::Notification(cap::Notification {
            object: o,
            badge: Word(0),
            rights: all,
        }),
        Cap::CNode(cap::CNode {
            object: o,
            guard: Word(0),
            guard_size: 0,
        }),
        Cap::Tcb(cap::Tcb { object: o }),
        Cap::IrqHandler(cap::IrqHandler { object: o }),
        Cap::VCpu(cap::VCpu { object: o }),
        Cap::Frame(cap::Frame {
            object: o,
            rights: all,
            cached: true,
            executable: true,
        }),
        Cap::PageTable(cap::PageTable { object: o }),
        Cap::AsidPool(cap::AsidPool { object: o }),
        Cap::IOSpace(cap::IOSpace { object: o }),
        Cap::IOPageTable(cap::IOPageTable { object: o }),
        Cap::ArmIrqHandler(cap::ArmIrqHandler { object: o }),
        Cap::IrqMsiHandler(cap::IrqMsiHandler { object: o }),
        Cap::IrqIOApicHandler(cap::IrqIOApicHandler { object: o }),
        Cap::RiscvIrqHandler(cap::RiscvIrqHandler { object: o }),
        Cap::IOPorts(cap::IOPorts { object: o }),
        Cap::SchedContext(cap::SchedContext { object: o }),
        Cap::Reply(cap::Reply {
            object: o,
            rights: all,
        }),
        Cap::ArmSmc(cap::ArmSmc {
            object: o,
            badge: Word(0),
        }),
        Cap::DomainSet(cap::DomainSet { object: o }),
    ];
    // Every kind rust-sel4's capDL types have, at the commit Cargo.lock pins: with no `_` arm, a
    // kind added there stops this compiling. Nothing checks that it is then added to `every` too.
    let kind = |cap: &Cap| match cap {
        Cap::Untyped(_) => "Untyped",
        Cap::Endpoint(_) => "Endpoint",
        Cap::Notification(_) => "Notification",
        Cap::CNode(_) => "CNode",
        Cap::Tcb(_) => "Tcb",
        Cap::IrqHandler(_) => "IrqHandler",
        Cap::VCpu(_) => "VCpu",
        Cap::Frame(_) => "Frame",
        Cap::PageTable(_) => "PageTable",
        Cap::AsidPool(_) => "AsidPool",
        Cap::IOSpace(_) => "IOSpace",
        Cap::IOPageTable(_) => "IOPageTable",
        Cap::ArmIrqHandler(_) => "ArmIrqHandler",
        Cap::IrqMsiHandler(_) => "IrqMsiHandler",
        Cap::IrqIOApicHandler(_) => "IrqIOApicHandler",
        Cap::RiscvIrqHandler(_) => "RiscvIrqHandler",
        Cap::IOPorts(_) => "IOPorts",
        Cap::SchedContext(_) => "SchedContext",
        Cap::Reply(_) => "Reply",
        Cap::ArmSmc(_) => "ArmSmc",
        Cap::DomainSet(_) => "DomainSet",
    };
    assert_eq!(every.iter().map(kind).collect::<BTreeSet<_>>().len(), 21);
    let taken: Vec<_> = every
        .iter()
        .filter(|&c| policy::conferred(c, false, CapSlot(0)).is_ok())
        .map(kind)
        .collect();
    assert_eq!(
        taken,
        [
            "Untyped",
            "Endpoint",
            "Notification",
            "CNode",
            "Tcb",
            "Frame",
            "PageTable",
            "DomainSet"
        ]
    );

    let (spec, _) = spec();
    let policy = step0_policy();
    // Step 0's policy with the serial port's page in the partition's label, which names the port:
    // one label.
    let one = policy::load(
        &policy::STEP0
            .split("# The serial port's page.")
            .next()
            .unwrap()
            .replace("    \"vspace\",\n", "    \"vspace\",\n    \"uart\",\n")
            .replace(
                "domain = 1\n",
                "domain = 1\ndevices = [\"/soc/serial@10000000\"]\n",
            ),
    )
    .unwrap();
    policy::check(&spec, &one, &qemu()).unwrap();
    let Object::PageTable(root) = named(&spec, "vspace") else {
        panic!("vspace isn't a page table")
    };
    let free = (0..)
        .map(CapSlot)
        .find(|s| root.slots.iter().all(|e| e.slot != *s))
        .unwrap();
    for (holder, slot) in [
        ("cnode_probe", CapSlot(2)),
        ("tcb_probe", obj::Tcb::SLOT_VCPU),
        ("vspace", free),
    ] {
        let domain = with_cap(
            &spec,
            Object::DomainSet,
            "cnode_domain",
            false,
            holder,
            slot,
            |object| Cap::DomainSet(cap::DomainSet { object }),
        );
        refused(
            policy::check(&domain, &policy, &qemu()),
            "{\"not in the policy\": [(\"step0\", Control, \"initializer\"), (\"step0\", Control, \"serial\")]}",
        );
        refused(
            policy::check(&domain, &one, &qemu()),
            "{\"not in the policy\": [(\"step0\", Control, \"initializer\")]}",
        );
    }

    let untyped = Object::Untyped(obj::Untyped {
        size_bits: 12,
        paddr: None,
    });
    let untyped_cap = |object| Cap::Untyped(cap::Untyped { object });
    let covering = with_cap(
        &spec,
        untyped.clone(),
        "cnode_untyped",
        true,
        "cnode_probe",
        CapSlot(2),
        untyped_cap,
    );
    refused(
        policy::check(&covering, &policy, &qemu()),
        "(\"step0\", Control, \"serial\")",
    );
    // Through an untyped object it covers: l4v gives an untyped capability its whole range.
    let mut nested = with_cap(
        &spec,
        Object::Untyped(obj::Untyped {
            size_bits: 14,
            paddr: None,
        }),
        "cnode_untyped",
        false,
        "cnode_probe",
        CapSlot(2),
        untyped_cap,
    );
    let outer = ObjectId((nested.objects.len() - 1).try_into().unwrap());
    let inner = ObjectId(nested.objects.len().try_into().unwrap());
    nested.objects.push(NamedObject {
        name: Some("cnode_untyped_inner".into()),
        object: untyped.clone(),
    });
    let uart = nested
        .objects
        .iter()
        .position(|o| o.name.as_deref() == Some("uart"))
        .unwrap();
    let uart = ObjectId(uart.try_into().unwrap());
    nested.untyped_covers.push(UntypedCover {
        parent: outer,
        children: inner..ObjectId(inner.0 + 1),
    });
    nested.untyped_covers.push(UntypedCover {
        parent: inner,
        children: uart..ObjectId(uart.0 + 1),
    });
    refused(
        policy::check(&nested, &policy, &qemu()),
        "(\"step0\", Control, \"serial\")",
    );
    let allowing = edited(
        "auth = [\"Read\", \"Write\"]",
        "auth = [\"Control\", \"Read\", \"Write\"]",
    );
    refused(
        policy::check(&covering, &allowing, &qemu()),
        "controls only itself",
    );
    let not_covering = with_cap(
        &spec,
        untyped,
        "cnode_untyped",
        false,
        "cnode_probe",
        CapSlot(2),
        untyped_cap,
    );
    policy::check(&not_covering, &policy, &qemu()).unwrap();
}

#[test]
fn a_policy_is_read_only_as_its_schema_says() {
    let good =
        "[[label]]\nname = \"b\"\nobjects = []\n\n[[label]]\nname = \"a\"\nobjects = [\"x\"]\n";
    assert!(policy::load(good).is_ok());
    let allow = |from: &str, to: &str, auth: &str| {
        format!("{good}\n[[allow]]\nfrom = \"{from}\"\nto = \"{to}\"\nauth = {auth}\n")
    };
    for (text, why) in [
        (format!("{good}other = 1\n"), "an unknown field"),
        (
            good.replace("name = \"a\"", "name = \"b\""),
            "a label twice",
        ),
        (
            good.replace("name = \"a\"", "name = \"A\""),
            "a name not in lowercase",
        ),
        (allow("a", "c", "[\"Read\"]"), "a label it doesn't name"),
        (allow("a", "a", "[\"Read\"]"), "a label to itself"),
        (allow("a", "b", "[]"), "nothing allowed"),
        (allow("a", "b", "[\"Read\", \"Read\"]"), "an auth twice"),
        (allow("a", "b", "[\"Look\"]"), "an auth l4v doesn't have"),
        (
            format!(
                "{}\n[[allow]]\nfrom = \"a\"\nto = \"b\"\nauth = [\"Write\"]\n",
                allow("a", "b", "[\"Read\"]")
            ),
            "a pair twice",
        ),
    ] {
        assert!(policy::load(&text).is_err(), "{why}");
    }
    assert!(policy::load(&allow("a", "b", "[\"Read\", \"AAuth\"]")).is_ok());
}

#[test]
fn a_policy_is_well_formed_as_l4v_says() {
    use policy::Auth::*;
    let with = |subject: &'static str, edges: &[policy::Edge<&'static str>]| {
        let mut aag: BTreeSet<policy::Edge<&'static str>> = edges.iter().copied().collect();
        aag.extend(policy::EVERY_AUTH.map(|a| (subject, a, subject)));
        aag
    };
    policy::wellformed(&with("a", &[("a", Read, "b"), ("a", Write, "b")]), "a").unwrap();
    let control_both = [("a", Control, "b"), ("b", Control, "a")];
    policy::wellformed(&with("c", &control_both), "c").unwrap();
    let mut no_self = with("a", &[]);
    no_self.remove(&("a", Reset, "a"));
    refused(
        policy::wellformed(&no_self, "a"),
        "may do anything to itself",
    );
    for (subject, edges, says) in [
        ("a", vec![("a", Control, "b")], "controls only itself"),
        ("c", vec![("a", Call, "b")], "Call needs SyncSend"),
        (
            "c",
            vec![("a", Reply, "b")],
            "Reply needs DeleteDerived back",
        ),
        (
            "c",
            vec![("b", Grant, "c"), ("a", Receive, "c")],
            "Grant to what another receives on",
        ),
        (
            "c",
            vec![("a", Call, "c"), ("a", SyncSend, "c"), ("b", Receive, "c")],
            "Reply back",
        ),
        (
            "c",
            vec![
                ("a", Call, "c"),
                ("a", SyncSend, "c"),
                ("b", Receive, "c"),
                ("b", Reply, "a"),
                ("a", DeleteDerived, "b"),
                ("b", Grant, "c"),
                ("b", Control, "b"),
            ],
            "granting receiver",
        ),
        (
            "c",
            vec![("a", DeleteDerived, "b"), ("b", DeleteDerived, "a")],
            "DeleteDerived is transitive",
        ),
    ] {
        refused(policy::wellformed(&with(subject, &edges), subject), says);
    }
    // Control both ways, where the rules ask for it: both are needed, and they are enough.
    let grant = [("b", Grant, "d"), ("a", Receive, "d")];
    let calls = [
        ("a", Call, "d"),
        ("a", SyncSend, "d"),
        ("b", Receive, "d"),
        ("b", Reply, "a"),
        ("a", DeleteDerived, "b"),
        ("b", Grant, "d"),
        ("b", Control, "b"),
    ];
    for (edges, says, between) in [
        (&grant[..], "Grant to what another", ("a", "b")),
        (&calls[..], "granting receiver", ("a", "b")),
    ] {
        let both = [
            (between.0, Control, between.1),
            (between.1, Control, between.0),
        ];
        let mut all = edges.to_vec();
        all.extend(both);
        policy::wellformed(&with("c", &all), "c").unwrap();
        for one in both {
            let mut half = edges.to_vec();
            half.push(one);
            refused(policy::wellformed(&with("c", &half), "c"), says);
        }
    }
}

/// A subject is judged on the policy, each label's authority over its own objects, and its own
/// every authority over itself.
#[test]
fn a_subject_is_judged_on_the_policy_and_each_label_s_own_authority() {
    use policy::Auth::*;
    let allowed = BTreeSet::from([("a", Read, "b")]);
    let own = BTreeSet::from([("b", Receive, "b")]);
    let aag = policy::subject_graph(&allowed, &own, "a");
    let mut want: BTreeSet<_> = allowed.union(&own).copied().collect();
    want.extend(policy::EVERY_AUTH.map(|x| ("a", x, "a")));
    assert_eq!(aag, want);
}

/// A thread's bound notification confers receiving on it, not sending.
#[test]
fn a_bound_notification_confers_receive_and_reset() {
    use policy::Auth::*;
    let (mut spec, _) = spec();
    let ntfn = ObjectId(spec.objects.len().try_into().unwrap());
    spec.objects.push(NamedObject {
        name: Some("cnode_ntfn".into()),
        object: Object::Notification,
    });
    let probe = spec
        .objects
        .iter()
        .position(|o| o.name.as_deref() == Some("tcb_probe"))
        .unwrap();
    let Object::Tcb(tcb) = &mut spec.objects[probe].object else {
        panic!()
    };
    tcb.slots.push(CapTableEntry {
        slot: obj::Tcb::SLOT_BOUND_NOTIFICATION,
        cap: Cap::Notification(cap::Notification {
            object: ntfn,
            badge: Word(0),
            rights: Rights {
                read: true,
                write: true,
                grant: false,
                grant_reply: false,
            },
        }),
    });
    let holder = ObjectId(probe.try_into().unwrap());
    let to_it: BTreeSet<policy::Auth> = policy::graph(&spec)
        .unwrap()
        .into_iter()
        .filter(|&(h, _, o)| h == holder && o == ntfn)
        .map(|(_, a, _)| a)
        .collect();
    assert_eq!(to_it, BTreeSet::from([Receive, Reset]));
}

/// rust-sel4's initializer keeps its originals once it is done (`policy`'s doc): among them the
/// fault endpoint's, with every right (seL4's `createObject`), which confers every authority over
/// the partition's label; and those to its own CNode and thread, which confer Control over its own.
/// With those, step 0's policy is not well formed for the partition, by this transcription of
/// `policy_wellformed`: what grants to the label a subject receives on must have Control both ways
/// with it.
#[test]
fn with_what_the_unchanged_initializer_keeps_step0_s_policy_is_not_well_formed() {
    let (spec, _) = spec();
    let policy = step0_policy();
    let ((_, own), subjects) = policy::derive(&spec, &policy).unwrap();
    assert_eq!(subjects, BTreeSet::from(["step0"]));
    let mut allowed = policy::allowed(&policy);
    policy::wellformed(&policy::subject_graph(&allowed, &own, "step0"), "step0").unwrap();
    allowed.extend(policy::EVERY_AUTH.map(|a| (policy::INITIALIZER, a, "step0")));
    allowed.insert((
        policy::INITIALIZER,
        policy::Auth::Control,
        policy::INITIALIZER,
    ));
    refused(
        policy::wellformed(&policy::subject_graph(&allowed, &own, "step0"), "step0"),
        "Grant to what another receives on needs Control both ways, at (\"initializer\", Grant, \"step0\")",
    );
}

#[test]
fn with_what_the_changed_initializer_keeps_step0_s_policy_is_well_formed_and_with_ipc_authority_not()
 {
    let (spec, _) = spec();
    let policy = step0_policy();
    let ((_, own), _) = policy::derive(&spec, &policy).unwrap();
    let keeps = policy::with_initializer(&policy::allowed(&policy), &policy);
    policy::wellformed(&policy::subject_graph(&keeps, &own, "step0"), "step0").unwrap();
    use policy::Auth::*;
    // Every authority over its own label, by its master reply capability; over the partition's,
    // only what it keeps.
    for a in policy::EVERY_AUTH {
        assert!(keeps.contains(&(policy::INITIALIZER, a, policy::INITIALIZER)));
        assert_eq!(
            keeps.contains(&(policy::INITIALIZER, a, "step0")),
            policy::INITIALIZER_KEEPS.contains(&a)
        );
    }
    for (more, says) in [
        (
            &[Grant][..],
            "Grant to what another receives on needs Control both ways",
        ),
        (
            &[Receive],
            "Grant to what another receives on needs Control both ways",
        ),
        (
            &[Call, SyncSend],
            "Call to what another receives on needs Reply back",
        ),
        (&[Reply], "Reply needs DeleteDerived back"),
    ] {
        let mut aag = keeps.clone();
        aag.extend(more.iter().map(|&a| (policy::INITIALIZER, a, "step0")));
        refused(
            policy::wellformed(&policy::subject_graph(&aag, &own, "step0"), "step0"),
            says,
        );
    }
}

#[test]
fn an_endpoint_or_a_notification_no_cnode_holds_is_refused() {
    let (spec, _) = spec();
    let policy = step0_policy();
    let endpoint = ObjectId(
        spec.objects
            .iter()
            .position(|o| o.name.as_deref() == Some("fault_endpoint"))
            .unwrap()
            .try_into()
            .unwrap(),
    );
    let mut unheld = spec.clone();
    for named in &mut unheld.objects {
        if let Object::CNode(cnode) = &mut named.object {
            cnode.slots.retain(|e| e.cap.obj() != endpoint);
        }
    }
    refused(
        policy::check(&unheld, &policy, &qemu()),
        "fault_endpoint: no CNode holds it",
    );
    let mut notification = spec.clone();
    notification.objects.push(NamedObject {
        name: Some("cnode_notification".into()),
        object: Object::Notification,
    });
    refused(
        policy::check(&notification, &policy, &qemu()),
        "cnode_notification: no CNode holds it",
    );
}

#[test]
fn an_original_the_initializer_keeps_must_confer_no_more_than_it_keeps() {
    let (spec, _) = spec();
    let keeps: BTreeSet<_> = policy::INITIALIZER_KEEPS.into();
    policy::initializer_keeps(&spec, &keeps).unwrap();
    for (without, says) in [
        (policy::Auth::Control, "confers {Control}"),
        (policy::Auth::Read, "confers {Write, Read}"),
        (policy::Auth::Write, "confers {Write, Read}"),
    ] {
        let mut fewer = keeps.clone();
        fewer.remove(&without);
        let e = policy::initializer_keeps(&spec, &fewer).unwrap_err();
        assert!(
            e.contains(says) && e.contains("more than it keeps"),
            "{without:?}: {e}"
        );
    }
}

#[test]
fn a_policy_may_not_name_the_initializer() {
    let text = policy::STEP0.replace("name = \"serial\"", "name = \"initializer\"");
    assert_ne!(text, policy::STEP0);
    let e = policy::load(&text).unwrap_err();
    assert!(e.contains("the check's own"), "{e}");
}

/// The count the debug kernel's run is to print before our change deletes the initializer's
/// originals (`Kernel::markers`, in xtask).
#[test]
fn step0_has_one_endpoint_and_no_notification() {
    let (spec, _) = spec();
    let count =
        |kind: fn(&Object<Data>) -> bool| spec.objects.iter().filter(|o| kind(&o.object)).count();
    assert_eq!(count(|o| matches!(o, Object::Endpoint)), 1);
    assert_eq!(count(|o| matches!(o, Object::Notification)), 0);
}

/// Domains as l4v asks (`policy`'s doc): each thread in its label's domain, as the policy names it,
/// one label to a domain, and none in the initializer's, where a thread with no domain set is.
#[test]
fn each_thread_is_in_its_label_s_domain_and_no_domain_has_two_labels() {
    let (spec, _) = spec();
    let policy = step0_policy();
    policy::domains(&spec, &policy).unwrap();

    // No label may name the initializer's domain, nor one another label names.
    let at_load = |text: String| {
        assert_ne!(text, policy::STEP0);
        policy::load(&text).unwrap_err()
    };
    assert_eq!(
        at_load(policy::STEP0.replace("domain = 1", "domain = 0")),
        "label step0: domain 0 is the initializer's and the idle thread's"
    );
    assert_eq!(
        at_load(policy::STEP0.replace("domain = 1", "domain = 16")),
        "label step0: domain 16 is past the kernel's 16"
    );
    let last = policy::STEP0.replace("domain = 1", "domain = 15");
    assert!(policy::load(&last).is_ok());
    let serial = "objects = [\"uart\"]";
    assert_eq!(
        at_load(policy::STEP0.replace(serial, &format!("{serial}\ndomain = 1"))),
        "label serial: domain 1 is step0's: one label to a domain"
    );

    // A thread in another domain than its label's, or in none, which puts it in the initializer's;
    // one the initializer never resumes too, since l4v counts every thread (`domtcbs`).
    let probe_with = |domain: Option<u8>, resume: bool| {
        let mut s = spec.clone();
        let o = s
            .objects
            .iter_mut()
            .find(|o| o.name.as_deref() == Some("tcb_probe"))
            .unwrap();
        let Object::Tcb(t) = &mut o.object else {
            panic!("tcb_probe is not a thread");
        };
        t.extra.domain = domain;
        t.extra.resume = resume;
        s
    };
    let probe_in = |domain: Option<u8>| probe_with(domain, true);
    for (domain, says) in [
        (Some(2), "tcb_probe: in domain 2, not step0's, 1"),
        (
            None,
            "tcb_probe: in domain 0, as it sets none, not step0's, 1",
        ),
        (Some(0), "tcb_probe: in domain 0, not step0's, 1"),
    ] {
        assert_eq!(
            policy::check(&probe_in(domain), &policy, &qemu()),
            Err(says.to_string())
        );
    }
    assert_eq!(
        policy::check(&probe_with(Some(2), false), &policy, &qemu()),
        Err("tcb_probe: in domain 2, not step0's, 1".to_string())
    );

    // A label that holds a thread and names no domain; one that names a domain and holds none.
    assert_eq!(
        policy::check(&spec, &edited("domain = 1\n", ""), &qemu()),
        Err("tcb_fault_handler: its label, step0, names no domain".to_string())
    );
    assert_eq!(
        policy::check(
            &spec,
            &edited(serial, &format!("{serial}\ndomain = 2")),
            &qemu()
        ),
        Err("serial: names a domain, but holds no thread".to_string())
    );

    // Two labels with threads: in two domains they pass, and threads of both in one are refused.
    let two = policy::load(
        &policy::STEP0
            .replace("\"tcb_*\"", "\"tcb_fault_handler\"")
            .replace(
                "# The serial port's page.",
                "[[label]]\nname = \"probe\"\ndomain = 2\nobjects = [\"tcb_probe\"]\n\n# The serial port's page.",
            ),
    )
    .unwrap();
    policy::domains(&probe_in(Some(2)), &two).unwrap();
    assert_eq!(
        policy::domains(&spec, &two),
        Err("tcb_probe: in domain 1, not probe's, 2".to_string())
    );
}

/// l4v's confidentiality theorem assumes every label but `SilcLabel`, l4v's own for capabilities
/// shared between labels, well formed as the subject, over the one policy
/// (`pas_wellformed_noninterference`, `proof/infoflow/PasUpdates.thy`, which
/// `valid_initial_state_noenabled` assumes, `ADT_IF.thy`): so that policy gives each label every
/// authority over itself. The initializer's label is among them: its thread, in domain 0, puts it
/// in a domain (`tcb_domain_map_wellformed`, in `pas_refined`, `proof/access-control/Access.thy`).
/// With what the check gives the initializer, step 0's labels are well formed, and the
/// initializer's, with Control over every label, is not: the theorem doesn't yet apply to step 0's
/// system.
#[test]
fn the_initializer_s_label_is_not_well_formed_as_the_subject() {
    let policy = step0_policy();
    let mut aag = policy::with_initializer(&policy::allowed(&policy), &policy);
    for label in &policy.label {
        aag.extend(policy::EVERY_AUTH.map(|a| (label.name.as_str(), a, label.name.as_str())));
    }
    for label in &policy.label {
        policy::wellformed(&aag, &label.name).unwrap();
    }
    assert_eq!(
        policy::wellformed(&aag, policy::INITIALIZER),
        Err(
            "not well formed: the subject controls only itself, at (\"initializer\", Control, \"serial\")"
                .to_string()
        )
    );
}

/// The schedule as seL4 runs it (`policy::schedule`'s doc): from its start entry to the first end
/// marker, and round again. It is to run every domain the policy names, and never the
/// initializer's; it must be there, and started, where the policy names one.
#[test]
fn the_schedule_runs_each_label_s_domain_and_never_the_initializer_s() {
    let (spec, _) = spec();
    let policy = step0_policy();
    policy::schedule(&spec, &policy).unwrap();
    let turn = |domain: u8| DomainSchedEntry {
        domain,
        duration: DomainSchedDuration::Ticks(NonZero::new(1).unwrap()),
    };
    let end = DomainSchedEntry {
        domain: 0,
        duration: DomainSchedDuration::EndMarker,
    };
    let with = |entries: Option<Vec<DomainSchedEntry>>, start: Option<u64>| {
        let mut s = spec.clone();
        s.domain_schedule = entries;
        s.domain_set_start = start.map(Word);
        s
    };
    // A domain no label names may run: no thread can be in it, so the idle thread does.
    policy::check(
        &with(Some(vec![turn(1), turn(3)]), Some(0)),
        &policy,
        &qemu(),
    )
    .unwrap();
    for (spec, says) in [
        (
            with(None, None),
            "no domain schedule: domain 1, step0's, never runs",
        ),
        (
            with(Some(vec![turn(1)]), None),
            "a domain schedule never started",
        ),
        (
            with(Some(vec![turn(1)]), Some(1)),
            "the schedule starts at entry 1, which it hasn't",
        ),
        // seL4 would run its own first entry, domain 0.
        (
            with(Some(vec![]), Some(0)),
            "the schedule starts at entry 0, which it hasn't",
        ),
        (
            with(Some(vec![end, turn(1)]), Some(0)),
            "the schedule starts at entry 0, an end marker",
        ),
        (
            with(Some(vec![turn(1), turn(0)]), Some(0)),
            "the schedule runs domain 0, the initializer's",
        ),
        // Before the start, and past the end marker, an entry never runs.
        (
            with(Some(vec![turn(1), turn(2)]), Some(1)),
            "the schedule never runs domain 1, step0's",
        ),
        (
            with(Some(vec![turn(2), end, turn(1)]), Some(0)),
            "the schedule never runs domain 1, step0's",
        ),
    ] {
        assert_eq!(
            policy::check(&spec, &policy, &qemu()),
            Err(says.to_string())
        );
    }
    let mut shifted = spec.clone();
    shifted.domain_idx_shift = Some(Word(0));
    assert_eq!(
        policy::check(&shifted, &policy, &qemu()),
        Err("a shifted domain schedule: no case written for it".to_string())
    );
}

fn step1_spec() -> (InputSpec, Step1Layout) {
    step1(&image(), &Sizes::new(false), &VIRT).unwrap()
}

fn step1_policy() -> policy::Policy {
    policy::load(policy::STEP1).unwrap()
}

fn id_of(spec: &InputSpec, name: &str) -> ObjectId {
    let i = spec
        .objects
        .iter()
        .position(|o| o.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no object {name}"));
    ObjectId(i.try_into().unwrap())
}

/// Step 1 is two partitions, a and b (`step1`'s doc): each its own address space, mapped from the
/// one image in frames of its own, in a domain of its own; a with one thread, b with 37. The
/// schedule runs a's domain, then b's. Only a maps the serial port, and its thread alone is told
/// that its partition maps it, and where its stack's lowest page is, to mark; b's first five
/// threads are told where to try to read a's pages
/// (`b_s_threads_are_told_to_read_a_s_pages_where_b_maps_nothing`), and its others which counter to
/// try (`b_has_a_thread_for_each_counter_each_told_which`).
/// The objects at a fixed address come first, the port, a's IPC buffer and a's stack's lowest
/// page, in address order.
#[test]
fn step1_is_two_partitions_each_its_own_address_space_and_domain() {
    let (spec, layout) = step1_spec();
    let sizes = Sizes::new(false);
    let fixed: Vec<u64> = spec
        .objects
        .iter()
        .filter_map(|o| o.object.paddr())
        .map(|w| w.0)
        .collect();
    assert_eq!(fixed, [UART_PADDR, VIRT.a_page, VIRT.a_stack]);
    assert!(spec.objects[..3].iter().all(|o| o.object.paddr().is_some()));
    let rest: Vec<u8> = spec.objects[3..]
        .iter()
        .map(|o| sizes.of(&o.object).unwrap())
        .collect();
    assert!(
        rest.windows(2).all(|w| w[0] >= w[1]),
        "not largest first: {rest:?}"
    );

    let tcbs: Vec<&str> = spec
        .objects
        .iter()
        .filter(|o| matches!(o.object, Object::Tcb(_)))
        .map(|o| o.name.as_deref().unwrap())
        .collect();
    let mut want = vec![
        "a_tcb_main".to_string(),
        "b_tcb_main".to_string(),
        "b_tcb_port_window".to_string(),
        "b_tcb_ram_window".to_string(),
        "b_tcb_ram_image_window".to_string(),
        "b_tcb_stack_window".to_string(),
    ];
    want.extend(layout.counters.iter().map(|c| c.tcb()));
    assert_eq!(tcbs, want);
    let [
        main,
        port_window,
        ram_window,
        ram_image_window,
        stack_window,
    ] = layout.probes;
    let [p0, p1, p2, p3] = STEP1_B_PROBE_PRIORITIES;
    let mut threads = vec![
        (
            "a",
            "main".to_string(),
            abi::ROLE_A,
            STEP1_A_DOMAIN,
            layout.a,
            layout.uart,
            layout.a.stack_bottom,
            STEP1_PRIORITY,
        ),
        (
            "b",
            "main".to_string(),
            abi::ROLE_B,
            STEP1_B_DOMAIN,
            layout.b[0],
            0,
            main.page,
            STEP1_PRIORITY,
        ),
        (
            "b",
            "port_window".to_string(),
            abi::ROLE_B_PROBE,
            STEP1_B_DOMAIN,
            layout.b[1],
            0,
            port_window.page,
            p0,
        ),
        (
            "b",
            "ram_window".to_string(),
            abi::ROLE_B_PROBE,
            STEP1_B_DOMAIN,
            layout.b[2],
            0,
            ram_window.page,
            p1,
        ),
        (
            "b",
            "ram_image_window".to_string(),
            abi::ROLE_B_PROBE,
            STEP1_B_DOMAIN,
            layout.b[3],
            0,
            ram_image_window.page,
            p2,
        ),
        (
            "b",
            "stack_window".to_string(),
            abi::ROLE_B_PROBE,
            STEP1_B_DOMAIN,
            layout.b[4],
            0,
            stack_window.page,
            p3,
        ),
    ];
    for (c, t) in layout.counters.iter().zip(layout.b_counters) {
        threads.push((
            "b",
            c.name(),
            abi::ROLE_B_COUNTER,
            STEP1_B_DOMAIN,
            t,
            0,
            0,
            c.priority(),
        ));
    }
    let counter_of = |thread: &str| {
        layout
            .counters
            .iter()
            .find(|c| c.name() == thread)
            .map_or(0, |c| c.csr)
    };
    for (p, thread, role, domain, t, uart, probe, prio) in threads {
        let name = format!("{p}_tcb_{thread}");
        let Object::Tcb(tcb) = named(&spec, &name) else {
            panic!()
        };
        let x = &tcb.extra;
        assert_eq!(x.domain, Some(domain), "{name}");
        assert_eq!(x.gprs.len(), abi::ARGS, "{name}");
        assert_eq!(x.gprs[abi::ARG_ROLE].0, role, "{name}");
        assert_eq!(x.gprs[abi::ARG_UART].0, uart, "{name}");
        assert_eq!(x.gprs[abi::ARG_PAGE].0, probe, "{name}");
        assert_eq!(x.gprs[abi::ARG_COUNTER].0, counter_of(&thread), "{name}");
        assert_eq!(x.gprs[abi::ARG_IPC_BUFFER].0, t.ipc_buffer, "{name}");
        assert_eq!(x.ipc_buffer_addr.0, t.ipc_buffer, "{name}");
        assert_eq!((x.ip.0, x.sp.0), (image().entry, t.stack_top), "{name}");
        assert_eq!((x.prio, x.max_prio), (prio, 0), "{name}");
        assert_eq!(x.master_fault_ep, Some(Word(0)), "{name}");
        assert!(x.resume, "{name}");
        let cap_in = |slot| &tcb.slots.iter().find(|e| e.slot == slot).unwrap().cap;
        assert_eq!(
            cap_in(obj::Tcb::SLOT_VSPACE).obj(),
            id_of(&spec, &format!("{p}_vspace")),
            "{name}"
        );
        let cnode = cap_in(obj::Tcb::SLOT_CSPACE).obj();
        assert_eq!(
            cnode,
            id_of(&spec, &format!("{p}_cnode_{thread}")),
            "{name}"
        );
        assert_eq!(slots(&object(&spec, cnode).object), [], "{name}'s CNode");
    }

    let a = mappings_of(&spec, "a_vspace");
    let b = mappings_of(&spec, "b_vspace");
    let frames = |m: &BTreeMap<u64, cap::Frame>| -> BTreeSet<ObjectId> {
        m.values().map(|f| f.object).collect()
    };
    assert!(frames(&a).is_disjoint(&frames(&b)), "a frame both map");
    // b maps every page a does, but the port, and besides only its other threads' stacks and IPC
    // buffers.
    let a_but_the_port: BTreeSet<u64> = a.keys().copied().filter(|&v| v != layout.uart).collect();
    let others: BTreeSet<u64> = layout.b[1..]
        .iter()
        .chain(&layout.b_counters)
        .flat_map(|t| {
            (t.stack_bottom..t.stack_top)
                .step_by(PAGE as usize)
                .chain([t.ipc_buffer])
        })
        .collect();
    assert_eq!(
        b.keys().copied().collect::<BTreeSet<_>>(),
        &a_but_the_port | &others
    );
    let fixed = |m: &BTreeMap<u64, cap::Frame>| -> Vec<(u64, u64)> {
        m.iter()
            .filter_map(|(&v, f)| Some((v, object(&spec, f.object).object.paddr()?.0)))
            .collect()
    };
    assert_eq!(
        fixed(&a),
        [
            (layout.uart, UART_PADDR),
            (layout.a.stack_bottom, VIRT.a_stack),
            (layout.a.ipc_buffer, VIRT.a_page)
        ]
    );
    assert_eq!(fixed(&b), []);
    assert!(!a[&layout.uart].cached && !a[&layout.uart].executable);
    for page in [layout.a.ipc_buffer, layout.a.stack_bottom] {
        assert!(a[&page].cached && !a[&page].executable, "{page:#x}");
    }

    // Five ticks, as the claim and the spec say.
    let turn = |domain| DomainSchedEntry {
        domain,
        duration: DomainSchedDuration::Ticks(NonZero::new(5).unwrap()),
    };
    assert_eq!(
        spec.domain_schedule,
        Some(vec![turn(STEP1_A_DOMAIN), turn(STEP1_B_DOMAIN)])
    );
    assert_eq!(spec.domain_set_start, Some(Word(0)));
    assert!(spec.domain_idx_shift.is_none());
}

/// Each of partition b's threads is told to read one of a's pages where b maps nothing: the first
/// a's port where a maps it; the second the port's physical address in the kernel's window onto
/// memory; the third and fourth a's IPC buffer's physical address, in that window and in the window
/// onto the kernel's image's gigabyte, which it is in; the fifth a's stack's lowest page's physical
/// address in the window onto memory, outside that gigabyte; the last four above every address a
/// user may map. Each reads byte 7 of its page, the port's scratch register's offset; each
/// [`Probe`] names the thread's TCB by the name the description gives it; and they are in the order
/// of the threads' priorities, highest first, the order the threads run in.
#[test]
fn b_s_threads_are_told_to_read_a_s_pages_where_b_maps_nothing() {
    let (spec, layout) = step1_spec();
    let b = mappings_of(&spec, "b_vspace");
    let probe = |tcb, page| Probe {
        tcb,
        page,
        reads: page + 7,
    };
    assert_eq!(
        layout.probes,
        [
            probe("b_tcb_main", layout.uart),
            probe("b_tcb_port_window", 0xffff_ffc0_1000_0000),
            probe("b_tcb_ram_window", 0xffff_ffc0_a000_0000),
            probe("b_tcb_ram_image_window", 0xffff_ffff_a000_0000),
            probe("b_tcb_stack_window", 0xffff_ffc0_c000_0000),
        ]
    );
    let [_, port_window, ram_window, ram_image_window, stack_window] = layout.probes;
    assert_eq!(port_window.page, KERNEL_WINDOW + UART_PADDR);
    assert_eq!(ram_window.page, KERNEL_WINDOW + VIRT.a_page);
    assert_eq!(
        ram_image_window.page,
        KERNEL_IMAGE_WINDOW + (VIRT.a_page - VIRT.kernel_image_gib)
    );
    assert_eq!(stack_window.page, KERNEL_WINDOW + VIRT.a_stack);
    // The window onto memory maps the kernel's image's gigabyte through the image window's table,
    // and every other gigabyte in a leaf of its own (`KERNEL_WINDOW`'s doc).
    let gib = |paddr: u64| paddr >> 30;
    assert_eq!(
        gib(ram_window.page - KERNEL_WINDOW),
        gib(VIRT.kernel_image_gib)
    );
    assert_ne!(
        gib(stack_window.page - KERNEL_WINDOW),
        gib(VIRT.kernel_image_gib)
    );
    assert!(b.keys().all(|&v| v < USER_TOP));
    let mut priorities = Vec::new();
    for p in layout.probes {
        assert!(!b.contains_key(&(p.page / PAGE * PAGE)), "{p:?}");
        let Object::Tcb(tcb) = named(&spec, p.tcb) else {
            panic!("{p:?}")
        };
        assert_eq!(tcb.extra.gprs[abi::ARG_PAGE].0, p.page);
        priorities.push(tcb.extra.prio);
    }
    assert!(priorities.windows(2).all(|w| w[0] > w[1]), "{priorities:?}");
    for p in &layout.probes[1..] {
        assert!(p.page > USER_TOP, "{p:?}");
    }
    let a = mappings_of(&spec, "a_vspace");
    assert_eq!(
        a[&layout.uart].object,
        id_of(&spec, "uart"),
        "where b's first thread reads is a's port"
    );
    let Object::Frame(ipc) = named(&spec, "a_ipc_buffer_main") else {
        panic!()
    };
    assert_eq!(ipc.paddr, Some(Word(VIRT.a_page)));
    assert_eq!(
        a[&layout.a.ipc_buffer].object,
        id_of(&spec, "a_ipc_buffer_main"),
        "where b's third and fourth threads read is a's IPC buffer"
    );
    let Object::Frame(stack) = named(&spec, "a_stack_main_0") else {
        panic!()
    };
    assert_eq!(stack.paddr, Some(Word(VIRT.a_stack)));
    assert_eq!(
        a[&layout.a.stack_bottom].object,
        id_of(&spec, "a_stack_main_0"),
        "where b's fifth thread reads is a's stack's lowest page"
    );
}

/// For the board, step 1's description is QEMU's but for where a's two marked pages are, and where
/// b's threads are told a's pages are in seL4's windows: the kernel's image is in the gigabyte at
/// 0x40000000 there, so the IPC buffer is in that one and the stack's lowest page in another. Each
/// of b's reads is of byte 28, the scratch register's offset with registers 32 bits wide.
#[test]
fn for_the_board_step1_s_description_moves_a_s_marked_pages_and_b_s_reads_alone() {
    let (qemu, on_qemu) = step1_spec();
    let (board, on_board) = step1(&image(), &Sizes::new(false), &STAR64).unwrap();
    let paddr = |spec: &InputSpec, name| named(spec, name).paddr().map(|w| w.0);
    let page = |spec: &InputSpec, name| {
        let Object::Tcb(tcb) = named(spec, name) else {
            panic!("{name}")
        };
        tcb.extra.gprs[abi::ARG_PAGE].0
    };
    let moved = [
        ("a_ipc_buffer_main", 0xa000_0000, 0x6000_0000),
        ("a_stack_main_0", 0xc000_0000, 0x8000_0000),
    ];
    let aimed = [
        (
            "b_tcb_ram_window",
            0xffff_ffc0_a000_0000,
            0xffff_ffc0_6000_0000,
        ),
        (
            "b_tcb_ram_image_window",
            0xffff_ffff_a000_0000,
            0xffff_ffff_a000_0000,
        ),
        (
            "b_tcb_stack_window",
            0xffff_ffc0_c000_0000,
            0xffff_ffc0_8000_0000,
        ),
    ];
    let mut same = board.clone();
    for (name, there, here) in moved {
        assert_eq!(
            (paddr(&qemu, name), paddr(&board, name)),
            (Some(there), Some(here)),
            "{name}"
        );
        let at = same
            .objects
            .iter()
            .position(|o| o.name.as_deref() == Some(name))
            .unwrap();
        let Object::Frame(frame) = &mut same.objects[at].object else {
            panic!("{name}")
        };
        frame.paddr = Some(Word(there));
    }
    for (name, there, here) in aimed {
        assert_eq!(
            (page(&qemu, name), page(&board, name)),
            (there, here),
            "{name}"
        );
        let at = same
            .objects
            .iter()
            .position(|o| o.name.as_deref() == Some(name))
            .unwrap();
        let Object::Tcb(tcb) = &mut same.objects[at].object else {
            panic!("{name}")
        };
        tcb.extra.gprs[abi::ARG_PAGE] = Word(there);
    }
    assert!(
        to_json(&same) == to_json(&qemu),
        "they differ elsewhere too"
    );
    assert_eq!(on_board.uart, on_qemu.uart);
    for (p, q) in on_board.probes.iter().zip(&on_qemu.probes) {
        assert_eq!((p.tcb, p.reads, q.reads), (q.tcb, p.page + 28, q.page + 7));
        assert_eq!(p.page, page(&board, p.tcb));
    }
}

/// A thread's a3 holds one page: of a stack's lowest page at a fixed address, which the thread is
/// told, to mark, a page to try to read, and a page its partition shares, a thread may have one.
/// Its a4 holds a counter to read or where its clock is, not both. And a thread is told of an
/// extra frame only if its partition maps one there.
#[test]
fn a_thread_s_a3_and_a4_each_hold_one_thing() {
    let thread = || Thread {
        name: "main",
        role: abi::ROLE_A,
        priority: STEP1_PRIORITY,
        caps: Vec::new(),
        fault_endpoint: 0,
        probe: 0,
        counter: 0,
        ipc_paddr: None,
        stack_paddr: None,
        page: None,
        clock: None,
        stack: STACK_PAGES,
    };
    let built = |thread: Thread, extras: usize| {
        let mut b = Builder {
            objects: Vec::new(),
        };
        let extras: Vec<Extra> = (0..extras)
            .map(|i| Extra {
                frame: b.frame(format!("extra_{i}"), None, no_fill()),
                write: false,
                cached: true,
            })
            .collect();
        partition(
            &mut b,
            "x_",
            &image(),
            vec![thread],
            None,
            &extras,
            STEP1_A_DOMAIN,
        )
        .map(|(_, _, extras)| extras)
    };
    let a3 = "x_main: more than one of a fixed stack, a page to read and a page it shares, in a3";
    let probe = KERNEL_WINDOW + UART_PADDR;
    let stack = Some(VIRT.a_stack);
    let cases = [
        (
            Thread {
                probe,
                stack_paddr: stack,
                ..thread()
            },
            a3,
        ),
        (
            Thread {
                stack_paddr: stack,
                page: Some(0),
                ..thread()
            },
            a3,
        ),
        (
            Thread {
                probe,
                page: Some(0),
                ..thread()
            },
            a3,
        ),
        (
            Thread {
                counter: abi::FIRST_COUNTER,
                clock: Some(0),
                ..thread()
            },
            "x_main: a counter and a clock, both in a4",
        ),
        (
            Thread {
                page: Some(1),
                ..thread()
            },
            "x_main: no extra frame 1 in its partition",
        ),
        (
            Thread {
                clock: Some(1),
                ..thread()
            },
            "x_main: no extra frame 1 in its partition",
        ),
    ];
    for (thread, says) in cases {
        assert_eq!(built(thread, 1), Err(says.to_string()));
    }
    let both = Thread {
        page: Some(0),
        clock: Some(1),
        ..thread()
    };
    assert_eq!(built(both, 2).map(|extras| extras.len()), Ok(2));
}

/// Partition b has a thread for each counter a thread may read in user mode, in the order of their
/// CSR numbers, from `cycle`, 0xc00, to `hpmcounter31`, 0xc1f, each named as the RISC-V manual's
/// table of CSRs names it ([`abi::FIRST_COUNTER`]); the description gives each its counter's role,
/// its counter's number in a4, and a priority below the one before, the first below b's last
/// thread that reads a page: so they run one at a time, in that order.
#[test]
fn b_has_a_thread_for_each_counter_each_told_which() {
    let (spec, layout) = step1_spec();
    for c in &layout.counters {
        let Object::Tcb(tcb) = named(&spec, &c.tcb()) else {
            panic!("{}", c.tcb())
        };
        let x = &tcb.extra;
        assert_eq!(x.gprs[abi::ARG_ROLE].0, abi::ROLE_B_COUNTER, "{}", c.tcb());
        assert_eq!(x.gprs[abi::ARG_COUNTER].0, c.csr, "{}", c.tcb());
        assert_eq!(x.prio, c.priority(), "{}", c.tcb());
    }
    let csrs: Vec<u64> = layout.counters.iter().map(|c| c.csr).collect();
    assert_eq!(csrs, (0xc00..=0xc1f).collect::<Vec<u64>>());
    let names: Vec<String> = layout.counters.iter().map(|c| c.name()).collect();
    assert_eq!(names[..4], ["cycle", "time", "instret", "hpmcounter3"]);
    assert_eq!(names[31], "hpmcounter31");
    assert_eq!(layout.counters[1].tcb(), "b_tcb_time");
    let priorities: Vec<u8> = layout.counters.iter().map(|c| c.priority()).collect();
    assert!(priorities[0] < STEP1_B_PROBE_PRIORITIES[3]);
    assert!(
        priorities.windows(2).all(|w| w[1] == w[0] - 1),
        "{priorities:?}"
    );
    assert!(priorities[31] > 0);
}

/// `spec` with the capability `cap` added at virtual address `vaddr` of the address space whose
/// objects' names start with `prefix`, in the leaf page table that covers it.
fn mapped_in(spec: &InputSpec, prefix: &str, vaddr: u64, cap: cap::Frame) -> InputSpec {
    let mut s = spec.clone();
    let leaf = format!("{prefix}pt_{:#x}", vaddr >> 21 << 21);
    let o = s
        .objects
        .iter_mut()
        .find(|o| o.name.as_deref() == Some(&leaf))
        .unwrap_or_else(|| panic!("no {leaf}"));
    let Object::PageTable(pt) = &mut o.object else {
        panic!("{leaf} isn't a page table")
    };
    let slot = CapSlot(((vaddr >> 12) & 0x1ff).try_into().unwrap());
    assert!(pt.slots.iter().all(|e| e.slot != slot), "{leaf}: {slot:?}");
    pt.slots.push(CapTableEntry {
        slot,
        cap: Cap::Frame(cap),
    });
    s
}

/// Step 1's description keeps to step 1's policy, which keeps the two partitions apart: no chain of
/// allowances joins a and b (`policy::reach`), and the serial port's label is a's alone. A
/// description in which b maps the port's object too, or a maps one of b's pages, is refused; and a
/// policy that let b map the port would join the two through it. A frame of b's own at the port's
/// address the check refuses
/// (`an_object_outside_ram_is_at_a_device_its_label_names_and_over_no_other`); and the test holds
/// step 1's description to three objects at a fixed address: the port's, whose label is serial, and
/// a's IPC buffer and its stack's lowest page, in RAM, whose label is a.
#[test]
fn step1_keeps_to_its_policy_which_keeps_the_partitions_apart() {
    let (spec, layout) = step1_spec();
    let policy = step1_policy();
    policy::check(&spec, &policy, &qemu()).unwrap();
    let fixed: Vec<(&str, u64)> = spec
        .objects
        .iter()
        .filter_map(|o| Some((o.name.as_deref()?, o.object.paddr()?.0)))
        .collect();
    assert_eq!(
        fixed,
        [
            ("uart", UART_PADDR),
            ("a_ipc_buffer_main", VIRT.a_page),
            ("a_stack_main_0", VIRT.a_stack)
        ]
    );
    assert_eq!(policy::reach(&policy, "a"), BTreeSet::from(["a", "serial"]));
    assert_eq!(policy::reach(&policy, "b"), BTreeSet::from(["b"]));

    let port = mappings_of(&spec, "a_vspace")[&layout.uart].clone();
    let shared = mapped_in(&spec, "b_", layout.uart, port);
    assert_eq!(
        policy::check(&shared, &policy, &qemu()),
        Err(
            r#"{"not in the policy": [("b", Write, "serial"), ("b", Read, "serial")]}"#.to_string()
        )
    );
    let lets_b = policy::load(&format!(
        "{}\n[[allow]]\nfrom = \"b\"\nto = \"serial\"\nauth = [\"Read\", \"Write\"]\n",
        policy::STEP1
    ))
    .unwrap();
    policy::check(&shared, &lets_b, &qemu()).unwrap();
    assert_eq!(
        policy::reach(&lets_b, "a"),
        BTreeSet::from(["a", "b", "serial"])
    );

    let b_ipc = mappings_of(&spec, "b_vspace")[&layout.b[0].ipc_buffer].clone();
    let reaching = mapped_in(&spec, "a_", layout.uart + PAGE, b_ipc);
    assert_eq!(
        policy::check(&reaching, &policy, &qemu()),
        Err(r#"{"not in the policy": [("a", Write, "b"), ("a", Read, "b")]}"#.to_string())
    );
}

/// `policy::reach` follows each allowance whichever way it runs, through any number of labels.
#[test]
fn reach_joins_labels_through_allowances_whichever_way_they_run() {
    let label = |name: &str| format!("[[label]]\nname = \"{name}\"\nobjects = [\"{name}\"]\n");
    let allow = |from: &str, to: &str| {
        format!("[[allow]]\nfrom = \"{from}\"\nto = \"{to}\"\nauth = [\"Read\"]\n")
    };
    let text = ["p", "q", "r", "s", "t"].map(label).concat()
        + &allow("p", "q")
        + &allow("r", "q")
        + &allow("r", "s");
    let policy = policy::load(&text).unwrap();
    for from in ["p", "q", "r", "s"] {
        assert_eq!(
            policy::reach(&policy, from),
            BTreeSet::from(["p", "q", "r", "s"]),
            "{from}"
        );
    }
    assert_eq!(policy::reach(&policy, "t"), BTreeSet::from(["t"]));
    assert_eq!(policy::reach(&policy, "nobody"), BTreeSet::new());
}

/// A list of the one range `r`.
fn one(r: Range<u64>) -> Vec<Range<u64>> {
    vec![r]
}

/// QEMU `virt`'s memory and devices as seL4's build for it lists them: `platform_gen.json` and
/// `kernel.dtb` under the kernel's `support/`, at the commits the build pins (read 2026-12-05),
/// with every node of the tree whose registers are at physical addresses. xtask's
/// `the_check_reads_qemu_s_platform_from_sel4_s_build` holds the build to the values the tests here
/// rest on.
fn qemu() -> Platform {
    let node = |path: &str, regs: &[(u64, u64)]| {
        let regs = regs.iter().map(|&(start, size)| start..start + size);
        (path.to_string(), regs.collect())
    };
    let mut nodes = BTreeMap::from([
        node("/memory@80000000", &[(0x8000_0000, 0xc000_0000)]),
        node("/fw-cfg@10100000", &[(0x1010_0000, 0x18)]),
        node(
            "/flash@20000000",
            &[(0x2000_0000, 0x200_0000), (0x2200_0000, 0x200_0000)],
        ),
        node("/soc/rtc@101000", &[(0x10_1000, 0x1000)]),
        node("/soc/serial@10000000", &[(UART_PADDR, 0x100)]),
        node("/soc/test@100000", &[(0x10_0000, 0x1000)]),
        node(
            "/soc/interrupt-controller@c000000",
            &[(0xc00_0000, 0x60_0000)],
        ),
        node("/soc/clint@2000000", &[(0x200_0000, 0x1_0000)]),
        node("/soc/pci@30000000", &[(0x3000_0000, 0x1000_0000)]),
        node("/reserved-memory/sbi@80000000", &[(0x8000_0000, 0x20_0000)]),
    ]);
    for i in 1..=8 {
        let at = UART_PADDR + i * PAGE;
        nodes.extend([node(&format!("/soc/virtio_mmio@{at:x}"), &[(at, PAGE)])]);
    }
    Platform {
        memory: one(0x8020_0000..0x1_4000_0000),
        devices: vec![
            0..0x200_0000,
            0x220_0000..0xc00_0000,
            0xc60_0000..0x8020_0000,
            0x1_4000_0000..0x80_0000_0000,
        ],
        nodes,
    }
}

/// The first virtio device's address, the page after the serial port's.
const VIRTIO: u64 = UART_PADDR + PAGE;

/// The board's memory and devices as seL4's build for the Star64 lists them, with 4 GB of RAM
/// (read 2026-12-25), and of its tree's nodes the two the pump guard's policy names, the serial
/// port and the timer, the second serial port, which the brain's guard has for a line to a machine,
/// and the clock controller, which no policy names. The registers of each are 64 KiB. xtask's
/// `the_check_reads_the_board_s_platform_from_sel4_s_build` holds the build to these values.
fn star64() -> Platform {
    let node = |path: &str, at: &[u64]| {
        let regs = at.iter().map(|&start| start..start + 0x1_0000);
        (path.to_string(), regs.collect())
    };
    Platform {
        memory: vec![0x4020_0000..0xc011_0000, 0xc020_0000..0x1_4000_0000],
        devices: vec![
            0..0x200_0000,
            0x220_0000..0xc00_0000,
            0x1000_0000..0x4020_0000,
            0xc011_0000..0xc020_0000,
            0x1_4000_0000..0x80_0000_0000,
        ],
        nodes: BTreeMap::from([
            node("/soc/serial@10000000", &[UART_PADDR]),
            node("/soc/serial@10010000", &[LINE_PADDR]),
            node(
                "/soc/clock-controller",
                &[0x1302_0000, 0x1023_0000, 0x1700_0000],
            ),
            node("/soc/timer@13050000", &[TIMER_PADDR]),
            node("/soc/wdog@13070000", &[WATCHDOG_PADDR]),
            node("/soc/pwm@120d0000", &[PULSES_PADDR]),
        ]),
    }
}

/// A frame at `paddr`, of `2^size_bits` bytes.
fn frame_at(paddr: u64, size_bits: u8) -> Object<Data> {
    Object::Frame(obj::Frame {
        size_bits,
        paddr: Some(Word(paddr)),
        init: no_fill(),
    })
}

/// `spec` with `object` added as `name` at `index`, among the root objects: placed's rules read
/// only names, kinds, addresses and covers, so the capabilities that name objects after it, which
/// now name the one before, are left as they are.
fn inserted(spec: &InputSpec, index: usize, name: &str, object: Object<Data>) -> InputSpec {
    let mut s = spec.clone();
    s.objects.insert(
        index,
        NamedObject {
            name: Some(name.to_string()),
            object,
        },
    );
    s.root_objects.end = ObjectId(s.root_objects.end.0 + 1);
    s
}

/// `spec` with `object` added as `name` after the root objects, made from the untyped object
/// `parent` covers it with.
fn covered_by(spec: &InputSpec, parent: &str, name: &str, object: Object<Data>) -> InputSpec {
    let mut s = spec.clone();
    let child = ObjectId(s.objects.len().try_into().unwrap());
    s.objects.push(NamedObject {
        name: Some(name.to_string()),
        object,
    });
    s.untyped_covers.push(UntypedCover {
        parent: id_of(&s, parent),
        children: child..ObjectId(child.0 + 1),
    });
    s
}

/// Step 1's policy with `from` replaced by `to`, which must change it.
fn step1_edited(from: &str, to: &str) -> policy::Policy {
    let text = policy::STEP1.replace(from, to);
    assert_ne!(text, policy::STEP1, "{from}");
    policy::load(&text).unwrap()
}

/// An object the description puts at a fixed address outside RAM is at a device its label names,
/// by its path in the kernel's device tree, and over no other device, and an untyped object there
/// covers nothing: so no label of the policy holds memory at a device's address that the policy
/// doesn't name for it. Step 1's port is in the serial label, which names the port; the check
/// refuses it if the label names nothing, and refuses a frame or an untyped object of a partition's
/// at a device its label doesn't name, one running from RAM out of it, a frame over a device beside
/// the one named, a frame in OpenSBI's memory, which seL4 hands out as device memory but which is
/// RAM in the tree, which no label can name, and a frame of a's that an untyped object of b's at a
/// device b names covers. A device's registers count to the ends of their pages.
#[test]
fn an_object_outside_ram_is_at_a_device_its_label_names_and_over_no_other() {
    let (spec, _) = step1_spec();
    let policy = step1_policy();
    policy::placed(&spec, &policy, &qemu()).unwrap();

    let unnamed = step1_edited("devices = [\"/soc/serial@10000000\"]\n", "");
    assert_eq!(
        policy::check(&spec, &unnamed, &qemu()),
        Err(
            "uart: at 0x10000000..0x10001000, outside RAM and the devices serial names".to_string()
        )
    );

    let b_virtio = inserted(&spec, 1, "b_virtio", frame_at(VIRTIO, PAGE_BITS));
    assert_eq!(
        policy::placed(&b_virtio, &policy, &qemu()),
        Err("b_virtio: at 0x10001000..0x10002000, outside RAM and the devices b names".to_string())
    );
    let b_names_it = step1_edited(
        "domain = 2\n",
        "domain = 2\ndevices = [\"/soc/virtio_mmio@10001000\"]\n",
    );
    policy::placed(&b_virtio, &b_names_it, &qemu()).unwrap();

    // An untyped object of b's at the device b names: what it covers, the initializer makes inside
    // it, whatever its label and its own address.
    let b_untyped = inserted(
        &spec,
        1,
        "b_untyped",
        Object::Untyped(obj::Untyped {
            size_bits: PAGE_BITS,
            paddr: Some(Word(VIRTIO)),
        }),
    );
    policy::placed(&b_untyped, &b_names_it, &qemu()).unwrap();
    let a_inside = covered_by(
        &b_untyped,
        "b_untyped",
        "a_inside",
        Object::Frame(obj::Frame {
            size_bits: PAGE_BITS,
            paddr: None,
            init: no_fill(),
        }),
    );
    assert_eq!(
        policy::placed(&a_inside, &b_names_it, &qemu()),
        Err("b_untyped: outside RAM, covers objects, which the check has no case for".to_string())
    );

    // Registers that start inside a page count from the page's start.
    let mut mid = qemu();
    mid.nodes.insert(
        "/soc/mid@10009800".to_string(),
        one(0x1000_9800..0x1000_9900),
    );
    let b_names_mid = step1_edited(
        "domain = 2\n",
        "domain = 2\ndevices = [\"/soc/mid@10009800\"]\n",
    );
    let b_mid = inserted(&spec, 1, "b_mid", frame_at(0x1000_9000, PAGE_BITS));
    policy::placed(&b_mid, &b_names_mid, &mid).unwrap();

    // A frame of b's own at the port's address, in the port's place, under a policy with no label
    // for the port: b names no device.
    let mut in_place = spec.clone();
    in_place.objects[0].name = Some("b_port".to_string());
    let no_port = policy::load(
        policy::STEP1
            .split("# The serial port's page.")
            .next()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        policy::placed(&in_place, &no_port, &qemu()),
        Err("b_port: at 0x10000000..0x10001000, outside RAM and the devices b names".to_string())
    );

    let untyped = Object::Untyped(obj::Untyped {
        size_bits: PAGE_BITS,
        paddr: Some(Word(VIRTIO)),
    });
    assert_eq!(
        policy::placed(&inserted(&spec, 1, "a_untyped", untyped), &policy, &qemu()),
        Err(
            "a_untyped: at 0x10001000..0x10002000, outside RAM and the devices a names".to_string()
        )
    );

    let a_wide = Object::Untyped(obj::Untyped {
        size_bits: 32,
        paddr: Some(Word(0x1_0000_0000)),
    });
    assert_eq!(
        policy::placed(&inserted(&spec, 3, "a_wide", a_wide), &policy, &qemu()),
        Err("a_wide: at 0x100000000..0x200000000, outside RAM and the devices a names".to_string())
    );

    let mut large = spec.clone();
    large.objects[0].object = frame_at(UART_PADDR, 21);
    assert_eq!(
        policy::placed(&large, &policy, &qemu()),
        Err(
            "uart: at 0x10000000..0x10200000, outside RAM and the devices serial names".to_string()
        )
    );
    let mut beside = qemu();
    beside.nodes.insert(
        "/soc/other@10000800".to_string(),
        one(0x1000_0800..0x1000_0900),
    );
    assert_eq!(
        policy::placed(&spec, &policy, &beside),
        Err("uart: over /soc/other@10000800, which serial doesn't name".to_string())
    );

    let sbi = inserted(&spec, 1, "a_sbi", frame_at(0x8000_0000, PAGE_BITS));
    let a_names_sbi = step1_edited(
        "domain = 1\n",
        "domain = 1\ndevices = [\"/reserved-memory/sbi@80000000\"]\n",
    );
    assert_eq!(
        policy::placed(&sbi, &a_names_sbi, &qemu()),
        Err("a_sbi: over /memory@80000000, which a doesn't name".to_string())
    );
}

/// A device is named once, by one label; it is a node of the kernel's device tree, at memory seL4
/// hands out as device memory, which leaves out RAM and the devices the kernel keeps for itself;
/// and an object of its label is at it.
#[test]
fn a_device_is_named_once_and_is_one_sel4_hands_out_that_its_label_has_an_object_at() {
    let (spec, _) = step1_spec();
    let twice = policy::STEP1.replace(
        "domain = 2\n",
        "domain = 2\ndevices = [\"/soc/serial@10000000\"]\n",
    );
    assert_eq!(
        policy::load(&twice).unwrap_err(),
        "device /soc/serial@10000000: named by b and by serial: once, by one label"
    );
    let serial = "devices = [\"/soc/serial@10000000\"]";
    let in_one = policy::STEP1.replace(
        serial,
        "devices = [\"/soc/serial@10000000\", \"/soc/serial@10000000\"]",
    );
    assert_eq!(
        policy::load(&in_one).unwrap_err(),
        "device /soc/serial@10000000: named by serial and by serial: once, by one label"
    );
    for (devices, says) in [
        (
            "\"/soc/serial@1000000\"",
            "serial: /soc/serial@1000000: not in the kernel's device tree",
        ),
        (
            "\"/soc/serial@10000000\", \"/soc/interrupt-controller@c000000\"",
            "serial: /soc/interrupt-controller@c000000: at 0xc000000..0xc600000, which seL4 doesn't hand out as device memory",
        ),
        (
            "\"/soc/serial@10000000\", \"/soc/clint@2000000\"",
            "serial: /soc/clint@2000000: at 0x2000000..0x2010000, which seL4 doesn't hand out as device memory",
        ),
        (
            "\"/soc/serial@10000000\", \"/memory@80000000\"",
            "serial: /memory@80000000: at 0x80000000..0x140000000, which seL4 doesn't hand out as device memory",
        ),
        (
            "\"/soc/serial@10000000\", \"/soc/virtio_mmio@10001000\"",
            "serial: /soc/virtio_mmio@10001000: no object of its label is at it",
        ),
    ] {
        let policy = step1_edited(serial, &format!("devices = [{devices}]"));
        assert_eq!(
            policy::placed(&spec, &policy, &qemu()),
            Err(says.to_string()),
            "{devices}"
        );
    }
}

/// The check reads an object's address as where the initializer makes it, which it is only if the
/// object is one of the root objects, and the root objects at fixed addresses come first, in
/// address order, none over another, each at a multiple of its size; one that isn't is refused, as
/// is one that runs past the address space. Among them: a frame of b's own at the port's address,
/// beside the port's object.
#[test]
fn an_object_the_initializer_would_make_elsewhere_is_refused() {
    let (spec, _) = step1_spec();
    let policy = step1_policy();
    let mut swapped = spec.clone();
    swapped.objects.swap(1, 2);
    let first_unfixed = spec.objects[3].name.clone().unwrap();
    for (s, says) in [
        (
            swapped,
            "a_ipc_buffer_main: at 0xa0000000, below a_stack_main_0's end: the initializer would make it elsewhere".to_string(),
        ),
        (
            inserted(&spec, 1, "b_port", frame_at(UART_PADDR, PAGE_BITS)),
            "b_port: at 0x10000000, below uart's end: the initializer would make it elsewhere".to_string(),
        ),
        (
            inserted(
                &inserted(&spec, 1, "a_big", frame_at(0x9fe0_0000, 21)),
                2,
                "a_in",
                frame_at(0x9fe0_1000, PAGE_BITS),
            ),
            "a_in: at 0x9fe01000, below a_big's end: the initializer would make it elsewhere".to_string(),
        ),
        (
            covered_by(
                &inserted(
                    &spec,
                    spec.objects.len(),
                    "a_ram_untyped",
                    Object::Untyped(obj::Untyped {
                        size_bits: 21,
                        paddr: None,
                    }),
                ),
                "a_ram_untyped",
                "a_child",
                frame_at(0x9000_0000, PAGE_BITS),
            ),
            "a_child: at 0x90000000, not one of the root objects: the initializer would make it elsewhere".to_string(),
        ),
        (
            inserted(&spec, 2, "a_more", frame_at(VIRT.a_page, PAGE_BITS)),
            "a_more: at 0xa0000000, below a_ipc_buffer_main's end: the initializer would make it elsewhere".to_string(),
        ),
        (
            inserted(&spec, 1, "a_odd", frame_at(VIRTIO, PAGE_BITS + 1)),
            "a_odd: at 0x10001000, not a multiple of its size: the initializer would make it elsewhere".to_string(),
        ),
        (
            inserted(&spec, spec.objects.len(), "a_late", frame_at(0xd000_0000, PAGE_BITS)),
            format!("a_late: at 0xd0000000, after {first_unfixed}, which is at none: the initializer would make it elsewhere"),
        ),
        (
            inserted(&spec, 3, "a_top", frame_at(0xffff_ffff_ffff_f000, PAGE_BITS)),
            "a_top: at 0xfffffffffffff000, 2^12 bytes: past the address space".to_string(),
        ),
        (
            inserted(&spec, 1, "a_huge", frame_at(0, 64)),
            "a_huge: at 0x0, 2^64 bytes: past the address space".to_string(),
        ),
    ] {
        assert_eq!(policy::placed(&s, &policy, &qemu()), Err(says));
    }
    // An object that isn't a root object the initializer makes after them all, wherever it is in
    // the list: one before them is not one at no fixed address before the port.
    let mut first = inserted(
        &spec,
        0,
        "a_first",
        Object::Untyped(obj::Untyped {
            size_bits: PAGE_BITS,
            paddr: None,
        }),
    );
    first.root_objects.start = ObjectId(1);
    policy::placed(&first, &policy, &qemu()).unwrap();
}

/// A device tree's node, for [`dtb`].
struct Node<'a> {
    name: &'a str,
    props: Vec<(&'a str, Vec<u8>)>,
    children: Vec<Node<'a>>,
}

/// Each of `v` as a big-endian cell.
fn be(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|c| c.to_be_bytes()).collect()
}

/// `root` as a flattened device tree, as the Devicetree Specification's chapter 5 lays one out:
/// a header, an empty memory reservation block, the structure block and the strings.
fn dtb(root: &Node) -> Vec<u8> {
    fn pad(v: &mut Vec<u8>) {
        while v.len() % 4 != 0 {
            v.push(0);
        }
    }
    fn emit(n: &Node, s: &mut Vec<u8>, strings: &mut Vec<u8>) {
        s.extend(1u32.to_be_bytes());
        s.extend(n.name.as_bytes());
        s.push(0);
        pad(s);
        for (name, value) in &n.props {
            let offset = u32::try_from(strings.len()).unwrap();
            strings.extend(name.as_bytes());
            strings.push(0);
            s.extend(3u32.to_be_bytes());
            s.extend(u32::try_from(value.len()).unwrap().to_be_bytes());
            s.extend(offset.to_be_bytes());
            s.extend(value);
            pad(s);
        }
        for c in &n.children {
            emit(c, s, strings);
        }
        s.extend(2u32.to_be_bytes());
    }
    let (mut structs, mut strings) = (Vec::new(), Vec::new());
    emit(root, &mut structs, &mut strings);
    structs.extend(9u32.to_be_bytes());
    let header = 40;
    let reservations = 16;
    let at_structs = header + reservations;
    let at_strings = at_structs + structs.len();
    let total = at_strings + strings.len();
    let mut out = Vec::new();
    for word in [
        0xd00d_feed,
        total,
        at_structs,
        at_strings,
        header,
        17,
        16,
        0,
        strings.len(),
        structs.len(),
    ] {
        out.extend(u32::try_from(word).unwrap().to_be_bytes());
    }
    out.extend([0; 16]);
    out.extend(structs);
    out.extend(strings);
    out
}

/// A tree like QEMU's: memory, a hart under `/cpus`, a bus mapping its children's addresses
/// unchanged with a device on it, and one translating them with none; `extra` is added to the bus.
fn tree(extra: Vec<Node<'static>>) -> Vec<u8> {
    let cells = |a: u32, s: u32| vec![("#address-cells", be(&[a])), ("#size-cells", be(&[s]))];
    let mut soc = vec![Node {
        name: "serial@10000000",
        props: vec![("reg", be(&[0, 0x1000_0000, 0, 0x100]))],
        children: vec![],
    }];
    soc.extend(extra);
    let mut soc_props = cells(2, 2);
    soc_props.push(("ranges", vec![]));
    dtb(&Node {
        name: "",
        props: cells(2, 2),
        children: vec![
            Node {
                name: "memory@80000000",
                props: vec![("reg", be(&[0, 0x8000_0000, 0, 0x4000_0000]))],
                children: vec![],
            },
            Node {
                name: "cpus",
                props: cells(1, 0),
                children: vec![Node {
                    name: "cpu@0",
                    props: vec![("reg", be(&[0]))],
                    children: vec![],
                }],
            },
            Node {
                name: "soc",
                props: soc_props,
                children: soc,
            },
            Node {
                name: "pci@30000000",
                props: vec![
                    ("reg", be(&[0, 0x3000_0000, 0, 0x1000_0000])),
                    (
                        "ranges",
                        be(&[0x100_0000, 0, 0, 0, 0x300_0000, 0, 0x1_0000]),
                    ),
                ],
                children: vec![],
            },
        ],
    })
}

const PLATFORM_GEN: &str = r#"{"devices": [{"start": 0, "end": 2147483648}], "memory": [{"start": 2147483648, "end": 3221225472}]}"#;

/// The platform is read from seL4's build's two files: its RAM and its device memory, and each
/// node whose registers are at physical addresses, below nodes that map their children's addresses
/// unchanged. What isn't (a hart's number under `/cpus`) is left out; what the reader has no case
/// for, or is malformed, is refused.
#[test]
fn the_platform_is_read_where_the_device_tree_s_addresses_are_physical() {
    let platform = Platform::read(PLATFORM_GEN, &tree(vec![])).unwrap();
    assert_eq!(
        platform,
        Platform {
            memory: one(0x8000_0000..0xc000_0000),
            devices: one(0..0x8000_0000),
            nodes: BTreeMap::from([
                (
                    "/memory@80000000".to_string(),
                    one(0x8000_0000..0xc000_0000)
                ),
                ("/pci@30000000".to_string(), one(0x3000_0000..0x4000_0000)),
                (
                    "/soc/serial@10000000".to_string(),
                    one(0x1000_0000..0x1000_0100)
                ),
            ]),
        }
    );
    let device = |name: &'static str, props: Vec<(&'static str, Vec<u8>)>, children| Node {
        name,
        props,
        children,
    };
    let leaf = |reg: Vec<u8>| device("leaf@0", vec![("reg", reg)], vec![]);
    let bus = |props: Vec<(&'static str, Vec<u8>)>| device("bus@0", props, vec![leaf(be(&[0, 1]))]);
    let translating = |children| {
        device(
            "bus@0",
            vec![("ranges", be(&[0, 0, 0x1000, 0x1000]))],
            children,
        )
    };
    for (extra, says) in [
        (
            device(
                "two@0",
                vec![("reg", be(&[0, 0x10, 0, 0x10, 0, 0x20, 0, 0x10]))],
                vec![],
            ),
            None,
        ),
        (
            leaf(be(&[0, 0, 0])),
            Some("/soc/leaf@0: reg is 12 bytes, not entries of 16"),
        ),
        (
            leaf(vec![]),
            Some("/soc/leaf@0: reg is 0 bytes, not entries of 16"),
        ),
        (
            leaf(be(&[0, 0x10, 0, 0])),
            Some("/soc/leaf@0: registers at 0x10, 0x0 long"),
        ),
        (
            leaf(be(&[u32::MAX, u32::MAX, 0, 2])),
            Some("/soc/leaf@0: registers at 0xffffffffffffffff, 0x2 long"),
        ),
        (
            bus(vec![
                ("#address-cells", be(&[1])),
                ("#size-cells", be(&[0])),
                ("ranges", vec![]),
            ]),
            Some("/soc/bus@0/leaf@0: reg in 1 cells to an address and 0 to a size"),
        ),
        (
            bus(vec![
                ("#address-cells", be(&[3])),
                ("#size-cells", be(&[1])),
                ("ranges", vec![]),
            ]),
            Some("/soc/bus@0/leaf@0: reg in 3 cells to an address and 1 to a size"),
        ),
        (
            bus(vec![("#address-cells", be(&[0, 1])), ("ranges", vec![])]),
            Some("bus@0: #address-cells is not one cell"),
        ),
        (
            bus(vec![("ranges", be(&[0, 0, 0x1000, 0x1000]))]),
            Some(
                "/soc/bus@0: translates the addresses of /soc/bus@0/leaf@0, which the check has no case for",
            ),
        ),
        (
            translating(vec![device("group", vec![], vec![leaf(be(&[0, 1]))])]),
            Some(
                "/soc/bus@0: translates the addresses of /soc/bus@0/group/leaf@0, which the check has no case for",
            ),
        ),
        (leaf(be(&[0, 0x10, 0, 0x10])), None),
    ] {
        let read = Platform::read(PLATFORM_GEN, &tree(vec![extra]));
        match says {
            None => {
                read.unwrap();
            }
            Some(says) => assert_eq!(read, Err(says.to_string())),
        }
    }
    // A bus that sets no cell counts has the Devicetree Specification's: two to an address, one to
    // a size.
    let defaults = device(
        "bus@0",
        vec![("ranges", vec![])],
        vec![leaf(be(&[0, 0x40, 0x10]))],
    );
    let read = Platform::read(PLATFORM_GEN, &tree(vec![defaults])).unwrap();
    assert_eq!(read.nodes["/soc/bus@0/leaf@0"], one(0x40..0x50));
    // A bus with no `ranges` doesn't map its children's addresses: they are left out.
    let unmapped = Platform::read(PLATFORM_GEN, &tree(vec![bus(vec![])])).unwrap();
    assert_eq!(platform, unmapped);
    // A bus that translates addresses, with no registers below it to translate: nothing to add.
    let nothing_below = device("group", vec![], vec![device("empty", vec![], vec![])]);
    let empty =
        Platform::read(PLATFORM_GEN, &tree(vec![translating(vec![nothing_below])])).unwrap();
    assert_eq!(platform, empty);
    let twice = tree(vec![
        leaf(be(&[0, 0x10, 0, 0x10])),
        leaf(be(&[0, 0x20, 0, 0x10])),
    ]);
    assert_eq!(
        Platform::read(PLATFORM_GEN, &twice),
        Err("/soc/leaf@0: two nodes with this path".to_string())
    );
    assert_eq!(
        Platform::read(
            PLATFORM_GEN,
            b"not a device tree, and long enough to have a header"
        ),
        Err("device tree: bad FDT magic value".to_string())
    );
    for (json, says) in [
        (
            r#"{"devices": [], "memory": [{"start": 16, "end": 16}]}"#,
            "memory: 0x10..0x10 is empty",
        ),
        (
            r#"{"devices": [{"start": 32, "end": 16}], "memory": []}"#,
            "devices: 0x20..0x10 is empty",
        ),
    ] {
        assert_eq!(Platform::read(json, &tree(vec![])), Err(says.to_string()));
    }
    let more = r#"{"devices": [], "memory": [], "kernel": []}"#;
    assert!(
        Platform::read(more, &tree(vec![]))
            .unwrap_err()
            .starts_with("platform_gen.json: unknown field `kernel`")
    );
}

fn guard1_spec() -> (InputSpec, Guard1Layout) {
    guard1(&image(), &Sizes::new(false), &VIRT).unwrap()
}

fn guard1_policy() -> policy::Policy {
    policy::load(policy::GUARD1).unwrap()
}

/// The pump guard's stage 1 system is two partitions (`guard1`'s doc), each its own address space
/// and domain, each with one thread told its role and where its partition maps what it is to use.
/// One frame is in both, the status page: the pump side maps it to read and write, the outside
/// program to read, and neither to execute. The pump side alone maps a device: the controller's
/// port, to read and write, and its clock, to read. Each of those three pages has an unmapped page
/// on either side, in both partitions. The schedule runs the pump side's domain, then the outside
/// program's.
#[test]
fn the_guard_is_two_partitions_and_one_page_the_outside_program_only_reads() {
    let (spec, layout) = guard1_spec();
    let fixed: Vec<(&str, u64)> = spec
        .objects
        .iter()
        .filter_map(|o| Some((o.name.as_deref()?, o.object.paddr()?.0)))
        .collect();
    assert_eq!(fixed, [("clock", RTC_PADDR), ("uart", UART_PADDR)]);

    let pump = mappings_of(&spec, "pump_vspace");
    let outside = mappings_of(&spec, "outside_vspace");
    let frames = |m: &BTreeMap<u64, cap::Frame>| -> BTreeSet<ObjectId> {
        m.values().map(|f| f.object).collect()
    };
    let status = id_of(&spec, "status_page");
    assert_eq!(
        &frames(&pump) & &frames(&outside),
        BTreeSet::from([status]),
        "the frames both map"
    );
    let shown = |m: &BTreeMap<u64, cap::Frame>, at: u64| {
        let f = &m[&at];
        (f.object, f.rights.read, f.rights.write, f.executable)
    };
    assert_eq!(shown(&pump, layout.pump_page), (status, true, true, false));
    assert_eq!(
        shown(&outside, layout.outside_page),
        (status, true, false, false)
    );
    assert_eq!(
        shown(&pump, layout.uart),
        (id_of(&spec, "uart"), true, true, false)
    );
    assert_eq!(
        shown(&pump, layout.clock),
        (id_of(&spec, "clock"), true, false, false)
    );
    assert!(!pump[&layout.uart].cached && !pump[&layout.clock].cached);
    assert!(pump[&layout.pump_page].cached && outside[&layout.outside_page].cached);
    // The status page is mapped once in each, and the outside program maps no device.
    let places = |m: &BTreeMap<u64, cap::Frame>, frame: ObjectId| -> Vec<u64> {
        m.iter()
            .filter(|(_, f)| f.object == frame)
            .map(|(&v, _)| v)
            .collect()
    };
    assert_eq!(places(&pump, status), [layout.pump_page]);
    assert_eq!(places(&outside, status), [layout.outside_page]);
    assert!(
        outside
            .values()
            .all(|f| object(&spec, f.object).object.paddr().is_none())
    );
    for (maps, page) in [
        (&pump, layout.uart),
        (&pump, layout.clock),
        (&pump, layout.pump_page),
        (&outside, layout.outside_page),
    ] {
        assert!(!maps.contains_key(&(page - PAGE)), "{page:#x}");
        assert!(!maps.contains_key(&(page + PAGE)), "{page:#x}");
    }

    let threads = [
        (
            "pump",
            abi::ROLE_PUMP_SIDE,
            GUARD1_PUMP_DOMAIN,
            layout.pump,
            layout.uart,
            layout.pump_page,
            layout.clock,
        ),
        (
            "outside",
            abi::ROLE_OUTSIDE,
            GUARD1_OUTSIDE_DOMAIN,
            layout.outside,
            0,
            layout.outside_page,
            0,
        ),
    ];
    for (p, role, domain, t, uart, page, clock) in threads {
        let name = format!("{p}_tcb_main");
        let Object::Tcb(tcb) = named(&spec, &name) else {
            panic!()
        };
        let x = &tcb.extra;
        assert_eq!(x.domain, Some(domain), "{name}");
        assert_eq!(x.gprs.len(), abi::ARGS, "{name}");
        assert_eq!(x.gprs[abi::ARG_ROLE].0, role, "{name}");
        assert_eq!(x.gprs[abi::ARG_IPC_BUFFER].0, t.ipc_buffer, "{name}");
        assert_eq!(x.gprs[abi::ARG_UART].0, uart, "{name}");
        assert_eq!(x.gprs[abi::ARG_PAGE].0, page, "{name}");
        assert_eq!(x.gprs[abi::ARG_CLOCK].0, clock, "{name}");
        assert_eq!((x.ip.0, x.sp.0), (image().entry, t.stack_top), "{name}");
        assert_eq!((x.prio, x.max_prio), (GUARD1_PRIORITY, 0), "{name}");
        assert_eq!(x.master_fault_ep, Some(Word(0)), "{name}");
        assert!(x.resume, "{name}");
        let cap_in = |slot| &tcb.slots.iter().find(|e| e.slot == slot).unwrap().cap;
        assert_eq!(
            cap_in(obj::Tcb::SLOT_VSPACE).obj(),
            id_of(&spec, &format!("{p}_vspace")),
            "{name}"
        );
        let cnode = cap_in(obj::Tcb::SLOT_CSPACE).obj();
        assert_eq!(slots(&object(&spec, cnode).object), [], "{name}'s CNode");
    }
    let tcbs = spec
        .objects
        .iter()
        .filter(|o| matches!(o.object, Object::Tcb(_)));
    assert_eq!(tcbs.count(), 2);

    let turn = |domain| DomainSchedEntry {
        domain,
        duration: DomainSchedDuration::Ticks(NonZero::new(5).unwrap()),
    };
    assert_eq!(
        spec.domain_schedule,
        Some(vec![turn(GUARD1_PUMP_DOMAIN), turn(GUARD1_OUTSIDE_DOMAIN)])
    );
    assert_eq!(spec.domain_set_start, Some(Word(0)));
}

/// Stage 1's Policy check, on QEMU's platform (`docs/pump-guard.md`, "The stages"). The
/// description keeps to the policy, exactly. The status page has a label of its own, which the
/// pump side may read and write and the outside program only read, and the policy allows nothing
/// else from the outside program. So what the outside program does changes no label but its own
/// (`policy::changes`), where what comes in on the controller's port, or the clock, reaches all
/// of them. The policy names two devices, the port and the clock, each the pump side's alone.
///
/// A description in which the outside program maps the page to write, or maps the clock or the
/// port, or the pump side maps its clock to write, is refused; and under a policy that let the
/// outside program write the page, what it does would reach the pump side and the controller's
/// port.
#[test]
fn guard1_keeps_to_its_policy_and_the_outside_program_changes_nothing_but_itself() {
    let (spec, layout) = guard1_spec();
    let policy = guard1_policy();
    policy::check(&spec, &policy, &qemu()).unwrap();

    let allowed: Vec<(&str, &str, &[policy::Auth])> = policy
        .allow
        .iter()
        .map(|a| (a.from.as_str(), a.to.as_str(), a.auth.as_slice()))
        .collect();
    use policy::Auth::{Read, Write};
    assert_eq!(
        allowed,
        [
            ("pump", "serial", &[Read, Write][..]),
            ("pump", "clock", &[Read][..]),
            ("pump", "status", &[Read, Write][..]),
            ("outside", "status", &[Read][..]),
        ]
    );
    let devices: Vec<(&str, &[String])> = policy
        .label
        .iter()
        .filter(|l| !l.devices.is_empty())
        .map(|l| (l.name.as_str(), l.devices.as_slice()))
        .collect();
    assert_eq!(
        devices,
        [
            ("serial", &["/soc/serial@10000000".to_string()][..]),
            ("clock", &["/soc/rtc@101000".to_string()][..]),
        ]
    );

    fn changes<'p>(policy: &'p policy::Policy, from: &str) -> BTreeSet<&'p str> {
        policy::changes(policy, from).unwrap()
    }
    let all = BTreeSet::from(["clock", "outside", "pump", "serial", "status"]);
    assert_eq!(changes(&policy, "outside"), BTreeSet::from(["outside"]));
    assert_eq!(
        changes(&policy, "status"),
        BTreeSet::from(["outside", "pump", "serial", "status"])
    );
    assert_eq!(
        changes(&policy, "pump"),
        BTreeSet::from(["outside", "pump", "serial", "status"])
    );
    assert_eq!(
        changes(&policy, "serial"),
        BTreeSet::from(["outside", "pump", "serial", "status"])
    );
    assert_eq!(changes(&policy, "clock"), all);

    let pump = mappings_of(&spec, "pump_vspace");
    let writable = |at: u64| {
        let mut cap = pump[&at].clone();
        cap.rights.write = true;
        cap
    };
    let free = layout.outside_page + 2 * PAGE;
    let cases = [
        (
            mapped_in(&spec, "outside_", free, writable(layout.pump_page)),
            r#"{"not in the policy": [("outside", Write, "status")]}"#,
        ),
        (
            mapped_in(&spec, "outside_", free, pump[&layout.clock].clone()),
            r#"{"not in the policy": [("outside", Read, "clock")]}"#,
        ),
        (
            mapped_in(&spec, "outside_", free, pump[&layout.uart].clone()),
            r#"{"not in the policy": [("outside", Write, "serial"), ("outside", Read, "serial")]}"#,
        ),
        (
            mapped_in(
                &spec,
                "pump_",
                layout.clock + 2 * PAGE,
                writable(layout.clock),
            ),
            r#"{"not in the policy": [("pump", Write, "clock")]}"#,
        ),
    ];
    for (changed, says) in &cases {
        assert_eq!(
            policy::check(changed, &policy, &qemu()),
            Err(says.to_string())
        );
    }

    let lets_outside_write = policy::load(&policy::GUARD1.replace(
        "from = \"outside\"\nto = \"status\"\nauth = [\"Read\"]",
        "from = \"outside\"\nto = \"status\"\nauth = [\"Read\", \"Write\"]",
    ))
    .unwrap();
    policy::check(&cases[0].0, &lets_outside_write, &qemu()).unwrap();
    assert_eq!(
        changes(&lets_outside_write, "outside"),
        BTreeSet::from(["outside", "pump", "serial", "status"])
    );
}

/// Each object of `spec` by its name, shown with each capability's object's name in the place of
/// its number in the list, which differs between two descriptions whose objects are in another
/// order.
fn by_name(spec: &InputSpec) -> BTreeMap<String, String> {
    let shown = |object: &Object<Data>| {
        let text = format!("{object:?}");
        let mut parts = text.split("ObjectId(");
        let mut out = parts.next().unwrap().to_string();
        for part in parts {
            let (id, rest) = part.split_once(')').unwrap();
            let id: usize = id.parse().unwrap();
            out += spec.objects[id].name.as_deref().unwrap();
            out += rest;
        }
        out
    };
    let all: BTreeMap<String, String> = spec
        .objects
        .iter()
        .map(|o| (o.name.clone().unwrap(), shown(&o.object)))
        .collect();
    assert_eq!(all.len(), spec.objects.len(), "two objects with one name");
    all
}

/// For the board, the guard's description is QEMU's but for its clock: the clock's frame is the
/// first page of the chip's timer, and the pump side maps it to write as well as read, where it
/// maps QEMU's clock to read alone. Nothing else differs: every other object, each thread's
/// registers, the clock's place in the pump side's address space, and the schedule. The same
/// holds of the Takeover's, whose two threads that try the clock in the kernel's window are told
/// the timer's address there.
#[test]
fn for_the_board_the_guard_s_description_changes_its_clock_alone() {
    let (qemu, on_qemu) = guard1_spec();
    let (board, on_board) = guard1(&image(), &Sizes::new(false), &STAR64).unwrap();
    assert_eq!(
        (
            STAR64.clock,
            STAR64.clock_written,
            VIRT.clock,
            VIRT.clock_written
        ),
        (TIMER_PADDR, true, RTC_PADDR, false)
    );
    assert_eq!(TIMER_PADDR, 0x1305_0000);
    let fixed = |spec: &InputSpec| -> Vec<(String, u64)> {
        spec.objects
            .iter()
            .filter_map(|o| Some((o.name.clone()?, o.object.paddr()?.0)))
            .collect()
    };
    assert_eq!(
        fixed(&board),
        [
            ("uart".to_string(), UART_PADDR),
            ("clock".to_string(), TIMER_PADDR)
        ]
    );
    assert_eq!(
        (
            on_board.uart,
            on_board.clock,
            on_board.pump_page,
            on_board.outside_page
        ),
        (
            on_qemu.uart,
            on_qemu.clock,
            on_qemu.pump_page,
            on_qemu.outside_page
        )
    );
    let pump = mappings_of(&board, "pump_vspace");
    let clock = &pump[&on_board.clock];
    assert_eq!(
        (
            clock.object,
            clock.rights.read,
            clock.rights.write,
            clock.executable,
            clock.cached
        ),
        (id_of(&board, "clock"), true, true, false, false)
    );
    let outside = mappings_of(&board, "outside_vspace");
    assert!(
        outside
            .values()
            .all(|f| object(&board, f.object).object.paddr().is_none())
    );

    // What differs, object by object: the clock's frame, and the one page table of the pump
    // side's that holds its mapping.
    let differing = |there: &InputSpec, here: &InputSpec| -> Vec<(String, String, String)> {
        let (there, here) = (by_name(there), by_name(here));
        assert_eq!(
            there.keys().collect::<Vec<_>>(),
            here.keys().collect::<Vec<_>>()
        );
        there
            .into_iter()
            .filter(|(name, shown)| here[name] != *shown)
            .map(|(name, shown)| {
                let other = here[&name].clone();
                (name, shown, other)
            })
            .collect()
    };
    let moved = |there: &str, here: &str| {
        assert_eq!(
            there.replace(
                &format!("paddr: Some(Word({RTC_PADDR}))"),
                &format!("paddr: Some(Word({TIMER_PADDR}))")
            ),
            here
        );
        assert_ne!(there, here);
    };
    let differs = differing(&qemu, &board);
    let names: Vec<&str> = differs.iter().map(|(n, _, _)| n.as_str()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert_eq!(names[0], "clock");
    assert!(names[1].starts_with("pump_pt_"), "{names:?}");
    moved(&differs[0].1, &differs[0].2);
    // The page table's one difference is the clock's mapping's write right.
    let written = |there: &str, here: &str| {
        let (before, after) = here.split_once("object: clock, rights: Rights {").unwrap();
        assert!(after.starts_with(" read: true, write: true,"), "{after}");
        assert_eq!(
            there,
            format!(
                "{before}object: clock, rights: Rights {{{}",
                after.replacen("write: true", "write: false", 1)
            )
        );
    };
    written(&differs[1].1, &differs[1].2);
    assert_eq!(qemu.domain_schedule, board.domain_schedule);

    let (qemu, on_qemu) = takeover_spec(false);
    let (board, on_board) = guard1_takeover(&image(), &Sizes::new(false), &STAR64, false).unwrap();
    let differs = differing(&qemu, &board);
    let names: Vec<&str> = differs.iter().map(|(n, _, _)| n.as_str()).collect();
    assert_eq!(names.len(), 4, "{names:?}");
    assert_eq!(names[0], "clock");
    assert_eq!(
        names[1..3],
        [
            "outside_tcb_read_clock_window",
            "outside_tcb_write_clock_window"
        ]
    );
    assert!(names[3].starts_with("pump_pt_"), "{names:?}");
    moved(&differs[0].1, &differs[0].2);
    written(&differs[3].1, &differs[3].2);
    for (_, there, here) in &differs[1..3] {
        assert_eq!(
            there.replace(
                &format!("Word({})", KERNEL_WINDOW + RTC_PADDR),
                &format!("Word({})", KERNEL_WINDOW + TIMER_PADDR)
            ),
            *here
        );
        assert_ne!(there, here);
    }
    let aimed = |layout: &TakeoverLayout| -> Vec<(String, u64)> {
        layout
            .attempts
            .iter()
            .filter(|a| a.tcb.contains("clock"))
            .map(|a| (a.tcb.clone(), a.at))
            .collect()
    };
    for (layout, clock) in [(&on_qemu, RTC_PADDR), (&on_board, TIMER_PADDR)] {
        assert_eq!(
            aimed(layout),
            [
                (
                    "outside_tcb_write_clock_window".to_string(),
                    KERNEL_WINDOW + clock
                ),
                (
                    "outside_tcb_read_clock_window".to_string(),
                    KERNEL_WINDOW + clock
                )
            ]
        );
    }
    let others = |layout: &TakeoverLayout| -> Vec<Attempt> {
        layout
            .attempts
            .iter()
            .filter(|a| !a.tcb.contains("clock"))
            .cloned()
            .collect()
    };
    assert_eq!(others(&on_qemu), others(&on_board));
    assert_eq!(on_qemu.attempts.len(), on_board.attempts.len());
}

/// The board's policy for the guard is QEMU's but for the clock: its device is the chip's timer,
/// and the pump side may write it as well as read it. The board's description keeps to it,
/// exactly, on the board's platform, and so does the Takeover's. The outside program is still
/// allowed nothing but to read the status page, so what it does changes no label but its own.
///
/// Refused there: QEMU's description, whose pump side doesn't write its clock, which the policy
/// has and nothing then uses; the board's description under QEMU's policy, on either platform,
/// which doesn't allow that write; a description in which the outside program maps the timer, or
/// the port, or the page to write; and one whose clock's frame is the clock controller's page,
/// or the page past the timer's registers, neither of which the policy's label for the clock
/// names.
#[test]
fn the_board_s_policy_is_qemu_s_but_for_the_clock() {
    let policy = policy::load(policy::GUARD1_STAR64).unwrap();
    let on_qemu = guard1_policy();
    let shown = |p: &policy::Policy| {
        let labels: Vec<String> = p.label.iter().map(|l| format!("{l:?}")).collect();
        let allows: Vec<String> = p.allow.iter().map(|a| format!("{a:?}")).collect();
        (labels, allows)
    };
    let (labels, allows) = shown(&policy);
    let (qemu_labels, qemu_allows) = shown(&on_qemu);
    let differing = |here: &[String], there: &[String]| -> Vec<usize> {
        assert_eq!(here.len(), there.len());
        (0..here.len()).filter(|&i| here[i] != there[i]).collect()
    };
    assert_eq!(differing(&labels, &qemu_labels), [3]);
    assert_eq!(differing(&allows, &qemu_allows), [1]);
    assert_eq!(
        labels[3],
        qemu_labels[3].replace("/soc/rtc@101000", "/soc/timer@13050000")
    );
    use policy::Auth::{Read, Write};
    let clock = &policy.allow[1];
    assert_eq!(
        (
            clock.from.as_str(),
            clock.to.as_str(),
            clock.auth.as_slice()
        ),
        ("pump", "clock", &[Read, Write][..])
    );
    assert_eq!(on_qemu.allow[1].auth, [Read]);
    assert_eq!(policy.label[3].devices, ["/soc/timer@13050000"]);

    let (spec, layout) = guard1(&image(), &Sizes::new(false), &STAR64).unwrap();
    policy::check(&spec, &policy, &star64()).unwrap();
    let (takeover, _) = guard1_takeover(&image(), &Sizes::new(false), &STAR64, false).unwrap();
    policy::check(&takeover, &policy, &star64()).unwrap();
    assert_eq!(
        policy::changes(&policy, "outside").unwrap(),
        BTreeSet::from(["outside"])
    );
    assert_eq!(
        policy::changes(&policy, "pump").unwrap(),
        BTreeSet::from(["clock", "outside", "pump", "serial", "status"])
    );

    let (qemu_s, _) = guard1_spec();
    let unused = r#"{"in the policy, used by nothing": [("pump", Write, "clock")]}"#;
    assert_eq!(
        policy::check(&qemu_s, &policy, &star64()),
        Err(unused.to_string())
    );
    let unlisted = r#"{"not in the policy": [("pump", Write, "clock")]}"#;
    for platform in [qemu(), star64()] {
        assert_eq!(
            policy::check(&spec, &on_qemu, &platform),
            Err(unlisted.to_string())
        );
    }

    let pump = mappings_of(&spec, "pump_vspace");
    let free = layout.outside_page + 2 * PAGE;
    let mut writable = pump[&layout.pump_page].clone();
    writable.rights.write = true;
    for (changed, says) in [
        (
            mapped_in(&spec, "outside_", free, pump[&layout.clock].clone()),
            r#"{"not in the policy": [("outside", Write, "clock"), ("outside", Read, "clock")]}"#,
        ),
        (
            mapped_in(&spec, "outside_", free, pump[&layout.uart].clone()),
            r#"{"not in the policy": [("outside", Write, "serial"), ("outside", Read, "serial")]}"#,
        ),
        (
            mapped_in(&spec, "outside_", free, writable),
            r#"{"not in the policy": [("outside", Write, "status")]}"#,
        ),
    ] {
        assert_eq!(
            policy::check(&changed, &policy, &star64()),
            Err(says.to_string())
        );
    }

    for (paddr, says) in [
        (
            0x1302_0000,
            "clock: at 0x13020000..0x13021000, outside RAM and the devices clock names",
        ),
        (
            TIMER_PADDR + 0x1_0000,
            "clock: at 0x13060000..0x13061000, outside RAM and the devices clock names",
        ),
    ] {
        let mut elsewhere = spec.clone();
        let at = id_of(&elsewhere, "clock");
        let Object::Frame(frame) = &mut elsewhere.objects[usize::from(at)].object else {
            panic!()
        };
        frame.paddr = Some(Word(paddr));
        assert_eq!(
            policy::check(&elsewhere, &policy, &star64()),
            Err(says.to_string())
        );
    }
}

/// `policy::changes` follows a write from its holder to what is written and a read from what is
/// read to its reader, through any number of labels, and never the other way; a label no chain
/// leads to is not in it, nor is one a policy doesn't name; and it refuses a policy that allows
/// an authority it has no case for.
#[test]
fn changes_follow_writes_forward_and_reads_back() {
    use policy::Auth::{Read, Write};
    let label = |name: &str| format!("[[label]]\nname = \"{name}\"\nobjects = [\"{name}\"]\n");
    let allow = |from: &str, to: &str, auth: &str| {
        format!("[[allow]]\nfrom = \"{from}\"\nto = \"{to}\"\nauth = [\"{auth}\"]\n")
    };
    // p writes q; r reads q; r writes s; t reads p; u is alone.
    let text = ["p", "q", "r", "s", "t", "u"].map(label).concat()
        + &allow("p", "q", "Write")
        + &allow("r", "q", "Read")
        + &allow("r", "s", "Write")
        + &allow("t", "p", "Read");
    let policy = policy::load(&text).unwrap();
    let changes = |from: &str| policy::changes(&policy, from).unwrap();
    assert_eq!(changes("p"), BTreeSet::from(["p", "q", "r", "s", "t"]));
    assert_eq!(changes("q"), BTreeSet::from(["q", "r", "s"]));
    assert_eq!(changes("r"), BTreeSet::from(["r", "s"]));
    assert_eq!(changes("s"), BTreeSet::from(["s"]));
    assert_eq!(changes("t"), BTreeSet::from(["t"]));
    assert_eq!(changes("u"), BTreeSet::from(["u"]));
    assert_eq!(changes("v"), BTreeSet::new());

    for auth in policy::EVERY_AUTH {
        let text = ["p", "q"].map(label).concat() + &allow("p", "q", &format!("{auth:?}"));
        let policy = policy::load(&text).unwrap();
        let result = policy::changes(&policy, "p");
        match auth {
            Write => assert_eq!(result, Ok(BTreeSet::from(["p", "q"]))),
            Read => assert_eq!(result, Ok(BTreeSet::from(["p"]))),
            _ => assert_eq!(
                result,
                Err(format!(
                    "p to q: {auth:?}: no case written for what it changes"
                ))
            ),
        }
    }
}

fn takeover_spec(holds_the_port: bool) -> (InputSpec, TakeoverLayout) {
    guard1_takeover(&image(), &Sizes::new(false), &VIRT, holds_the_port).unwrap()
}

/// The pump guard's Takeover swaps the outside program and nothing else (`guard1_takeover`'s
/// doc). Every object of the pump side's, the port, the clock and the status page are
/// [`guard1`]'s own, each as it is there. The outside partition maps what [`guard1`]'s does: the
/// status page, to read, once, and no device, and nothing where the pump side maps the port. In
/// place of the outside program's thread it has eleven, in the outside program's domain, their
/// priorities one below another from the first, each with an empty CNode and no fault endpoint,
/// and each told its role and, if it stores or loads, where: the status page where its own
/// partition maps it, the port where the pump side maps it, or the port or the clock in the
/// kernel's window onto memory.
#[test]
fn the_takeover_swaps_the_outside_program_s_thread_for_eleven_and_nothing_else() {
    let (honest, guard) = guard1_spec();
    let (spec, layout) = takeover_spec(false);
    // A capability names its object by the object's place in the list, which the outside
    // partition's threads move: each is shown here with the object's name in the number's place.
    let kept = |spec: &InputSpec| -> Vec<(String, String)> {
        let shown = |object: &Object<Data>| {
            let text = format!("{object:?}");
            let mut parts = text.split("ObjectId(");
            let mut out = parts.next().unwrap().to_string();
            for part in parts {
                let (id, rest) = part.split_once(')').unwrap();
                let id: usize = id.parse().unwrap();
                out += spec.objects[id].name.as_deref().unwrap();
                out += rest;
            }
            out
        };
        spec.objects
            .iter()
            .filter_map(|o| {
                let name = o.name.as_deref()?;
                (name.starts_with("pump_") || ["uart", "clock", "status_page"].contains(&name))
                    .then(|| (name.to_string(), shown(&o.object)))
            })
            .collect()
    };
    let pump = kept(&spec);
    assert!(pump.len() > 10);
    for (now, before) in pump.iter().zip(&kept(&honest)) {
        assert_eq!(now, before);
    }
    assert_eq!(pump.len(), kept(&honest).len());
    assert_eq!(layout.uart, guard.uart);
    assert_eq!(spec.domain_schedule, honest.domain_schedule);

    let outside = mappings_of(&spec, "outside_vspace");
    let status = id_of(&spec, "status_page");
    let page = &outside[&layout.outside_page];
    assert_eq!(
        (
            page.object,
            page.rights.read,
            page.rights.write,
            page.executable
        ),
        (status, true, false, false)
    );
    assert_eq!(outside.values().filter(|f| f.object == status).count(), 1);
    assert!(
        outside
            .values()
            .all(|f| object(&spec, f.object).object.paddr().is_none()),
        "the outside partition maps a device"
    );
    assert!(!outside.contains_key(&layout.uart));
    assert!(!outside.contains_key(&(layout.outside_page - PAGE)));
    assert!(!outside.contains_key(&(layout.outside_page + PAGE)));

    use abi::{
        ROLE_TAKEOVER_CALL as CALL, ROLE_TAKEOVER_CONSOLE as CONSOLE, ROLE_TAKEOVER_LOAD as LOAD,
        ROLE_TAKEOVER_SPIN as SPIN, ROLE_TAKEOVER_STORE as STORE, ROLE_TAKEOVER_TIME as TIME,
    };
    assert_eq!(
        [STORE, LOAD, TIME, CALL, CONSOLE, SPIN],
        [8, 9, 10, 11, 12, 13]
    );
    let port_window = 0xffff_ffc0_1000_0000;
    let clock_window = 0xffff_ffc0_0010_1000;
    let tries = [
        ("write_page", STORE, layout.outside_page),
        ("write_port", STORE, guard.uart),
        ("write_port_window", STORE, port_window),
        ("read_port", LOAD, guard.uart),
        ("read_port_window", LOAD, port_window),
        ("write_clock_window", STORE, clock_window),
        ("read_clock_window", LOAD, clock_window),
        ("time", TIME, 0),
        ("call", CALL, 0),
        ("console", CONSOLE, 0),
        ("spin", SPIN, 0),
    ];
    assert_eq!(layout.attempts.len(), tries.len());
    for (i, ((name, role, at), attempt)) in tries.into_iter().zip(&layout.attempts).enumerate() {
        let tcb_name = format!("outside_tcb_{name}");
        assert_eq!(
            attempt,
            &Attempt {
                tcb: tcb_name.clone(),
                role,
                at
            }
        );
        let Object::Tcb(tcb) = named(&spec, &tcb_name) else {
            panic!()
        };
        let x = &tcb.extra;
        assert_eq!(x.domain, Some(GUARD1_OUTSIDE_DOMAIN), "{name}");
        assert_eq!((x.prio, x.max_prio), (100 - i as u8, 0), "{name}");
        assert_eq!(x.gprs[abi::ARG_ROLE].0, role, "{name}");
        assert_eq!(x.gprs[abi::ARG_UART].0, 0, "{name}");
        assert_eq!(x.gprs[abi::ARG_PAGE].0, at, "{name}");
        assert_eq!(x.gprs[abi::ARG_CLOCK].0, 0, "{name}");
        assert_eq!(x.master_fault_ep, Some(Word(0)), "{name}");
        assert_eq!(x.ip.0, image().entry, "{name}");
        assert!(x.resume, "{name}");
        let cap_in = |slot| &tcb.slots.iter().find(|e| e.slot == slot).unwrap().cap;
        assert_eq!(
            cap_in(obj::Tcb::SLOT_VSPACE).obj(),
            id_of(&spec, "outside_vspace"),
            "{name}"
        );
        let cnode = cap_in(obj::Tcb::SLOT_CSPACE).obj();
        assert_eq!(slots(&object(&spec, cnode).object), [], "{name}'s CNode");
    }
    let tcbs = |spec: &InputSpec| {
        spec.objects
            .iter()
            .filter(|o| matches!(o.object, Object::Tcb(_)))
            .count()
    };
    assert_eq!((tcbs(&honest), tcbs(&spec)), (2, 12));
    // No endpoint or notification for a thread to call or wait on.
    assert!(
        !spec
            .objects
            .iter()
            .any(|o| matches!(o.object, Object::Endpoint | Object::Notification))
    );
}

/// The Takeover's system keeps to the guard's own policy, exactly, on QEMU's platform and on the
/// board's: what its threads are given is what the outside program is. The control differs from
/// it by one thing, the controller's port, which its outside partition maps where the pump side
/// does, to read and write, and its threads are told where; the guard's policy refuses it, and
/// it keeps to the control's, on each platform. The Takeover's system doesn't keep to the
/// control's policy, which allows what it doesn't confer. Neither platform's control keeps to
/// the other's policy.
#[test]
fn the_takeover_keeps_to_the_guard_s_policy_and_its_control_does_not() {
    let (spec, layout) = takeover_spec(false);
    let (control, control_layout) = takeover_spec(true);
    let guard = guard1_policy();
    let breached = policy::load(policy::GUARD1_BREACHED).unwrap();
    let not_in_it = Err(
        "{\"not in the policy\": [(\"outside\", Write, \"serial\"), \
         (\"outside\", Read, \"serial\")]}"
            .to_string(),
    );
    let used_by_nothing = Err(
        "{\"in the policy, used by nothing\": [(\"outside\", Write, \"serial\"), \
         (\"outside\", Read, \"serial\")]}"
            .to_string(),
    );
    assert_eq!(policy::check(&spec, &guard, &qemu()), Ok(()));
    assert_eq!(policy::check(&control, &breached, &qemu()), Ok(()));
    assert_eq!(policy::check(&control, &guard, &qemu()), not_in_it);
    assert_eq!(policy::check(&spec, &breached, &qemu()), used_by_nothing);

    let on_board = |holds| guard1_takeover(&image(), &Sizes::new(false), &STAR64, holds).unwrap();
    let ((board, board_layout), (board_control, board_control_layout)) =
        (on_board(false), on_board(true));
    let board_guard = policy::load(policy::GUARD1_STAR64).unwrap();
    let board_breached = policy::load(policy::GUARD1_BREACHED_STAR64).unwrap();
    assert_eq!(policy::check(&board, &board_guard, &star64()), Ok(()));
    assert_eq!(
        policy::check(&board_control, &board_breached, &star64()),
        Ok(())
    );
    assert_eq!(
        policy::check(&board_control, &board_guard, &star64()),
        not_in_it
    );
    assert_eq!(
        policy::check(&board, &board_breached, &star64()),
        used_by_nothing
    );
    assert!(policy::check(&board_control, &breached, &star64()).is_err());
    assert!(policy::check(&control, &board_breached, &qemu()).is_err());
    for (spec, layout, control, control_layout) in [
        (&spec, &layout, &control, &control_layout),
        (&board, &board_layout, &board_control, &board_control_layout),
    ] {
        assert_eq!(control_layout.attempts, layout.attempts);
        assert_eq!(control_layout.uart, layout.uart);
        let outside = mappings_of(control, "outside_vspace");
        let port = &outside[&layout.uart];
        assert_eq!(
            (port.object, port.rights.read, port.rights.write),
            (id_of(control, "uart"), true, true)
        );
        let mut without = outside.clone();
        without.remove(&layout.uart);
        assert_eq!(
            format!("{without:?}"),
            format!("{:?}", mappings_of(spec, "outside_vspace")),
            "the control's outside partition maps something else besides"
        );
        for attempt in &layout.attempts {
            let told = |spec: &InputSpec| {
                let Object::Tcb(tcb) = named(spec, &attempt.tcb) else {
                    panic!()
                };
                tcb.extra.gprs.iter().map(|w| w.0).collect::<Vec<u64>>()
            };
            let mut with_port = told(spec);
            with_port[abi::ARG_UART] = layout.uart;
            assert_eq!(told(control), with_port, "{}", attempt.tcb);
        }
    }
}

/// The control's policy is the guard's and one allowance more, the outside program's to read and
/// write the controller's port: word for word from the first label on, and then that allowance;
/// the board's control's is the board's guard's so. By either, what the outside program does
/// reaches the port, and through it the pump side; on the board, through the pump side, the
/// clock too, which the pump side writes there.
#[test]
fn the_control_s_policy_is_the_guard_s_and_the_port_for_the_outside_program() {
    let first_label = "# The pump side: its thread, its CNode, its address space.\n[[label]]\n";
    let from_labels = |text: &'static str| {
        let (_, rest) = text.split_once(first_label).unwrap();
        rest
    };
    let on_qemu = BTreeSet::from(["outside", "pump", "serial", "status"]);
    let mut on_board = on_qemu.clone();
    on_board.insert("clock");
    for (control, guard, reaches) in [
        (policy::GUARD1_BREACHED, policy::GUARD1, on_qemu),
        (
            policy::GUARD1_BREACHED_STAR64,
            policy::GUARD1_STAR64,
            on_board,
        ),
    ] {
        assert_eq!(
            from_labels(control),
            format!(
                "{}\n# The breach: the outside program holds the controller's port.\n[[allow]]\n\
                 from = \"outside\"\nto = \"serial\"\nauth = [\"Read\", \"Write\"]\n",
                from_labels(guard)
            )
        );
        let breached = policy::load(control).unwrap();
        assert_eq!(policy::changes(&breached, "outside").unwrap(), reaches);
    }
    assert_ne!(policy::GUARD1_BREACHED, policy::GUARD1_BREACHED_STAR64);
}

fn step3_spec() -> (InputSpec, Step3Layout) {
    step3(&image(), &Sizes::new(false), &VIRT).unwrap()
}

fn step3_policy() -> policy::Policy {
    policy::load(policy::STEP3).unwrap()
}

/// A turn of `ticks` kernel ticks for `domain`.
fn turn_of(domain: u8, ticks: u64) -> DomainSchedEntry {
    DomainSchedEntry {
        domain,
        duration: DomainSchedDuration::Ticks(NonZero::new(ticks).unwrap()),
    }
}

/// `spec` with these turns for its schedule, started at the first.
fn with_turns(spec: &InputSpec, turns: &[(u8, u64)]) -> InputSpec {
    let mut s = spec.clone();
    s.domain_schedule = Some(turns.iter().map(|&(d, n)| turn_of(d, n)).collect());
    s.domain_set_start = Some(Word(0));
    s
}

fn share(runs: u64, waits: u64) -> policy::Share {
    policy::Share { runs, waits }
}

/// Step 3's system is three partitions (`step3`'s doc), each its own address space and domain,
/// each with one thread told its role and where its partition maps what it is to use. Two frames
/// are each in two partitions: b's count page, which b maps to read and write and a to read, and
/// c's, the same for c; b and c share none. Partition a alone maps a device: the serial port, to
/// read and write, and its clock, to read. Partition a maps the two count pages
/// [`abi::COUNT_STRIDE`] apart, b's first, and its thread is told where b's is. Each of the pages
/// has an unmapped page on either side, in each partition. The schedule runs a's domain for 5
/// ticks, then b's for 3, then c's for 2, and round again.
#[test]
fn step3_is_three_partitions_and_a_reads_the_counts_of_the_other_two() {
    let (spec, layout) = step3_spec();
    let fixed: Vec<(&str, u64)> = spec
        .objects
        .iter()
        .filter_map(|o| Some((o.name.as_deref()?, o.object.paddr()?.0)))
        .collect();
    assert_eq!(fixed, [("clock", RTC_PADDR), ("uart", UART_PADDR)]);

    let [a, b, c] = ["a_vspace", "b_vspace", "c_vspace"].map(|root| mappings_of(&spec, root));
    let frames = |m: &BTreeMap<u64, cap::Frame>| -> BTreeSet<ObjectId> {
        m.values().map(|f| f.object).collect()
    };
    let [turns_b, turns_c] = ["turns_b", "turns_c"].map(|name| id_of(&spec, name));
    assert_ne!(turns_b, turns_c);
    assert_eq!(&frames(&a) & &frames(&b), BTreeSet::from([turns_b]));
    assert_eq!(&frames(&a) & &frames(&c), BTreeSet::from([turns_c]));
    assert_eq!(&frames(&b) & &frames(&c), BTreeSet::new());

    let shown = |m: &BTreeMap<u64, cap::Frame>, at: u64| {
        let f = &m[&at];
        (
            f.object,
            f.rights.read,
            f.rights.write,
            f.executable,
            f.cached,
        )
    };
    let [read_b, read_c] = layout.read_at;
    let [counted_b, counted_c] = layout.counted_at;
    assert_eq!(read_c, read_b + abi::COUNT_STRIDE);
    assert_eq!(shown(&a, read_b), (turns_b, true, false, false, true));
    assert_eq!(shown(&a, read_c), (turns_c, true, false, false, true));
    assert_eq!(shown(&b, counted_b), (turns_b, true, true, false, true));
    assert_eq!(shown(&c, counted_c), (turns_c, true, true, false, true));
    assert_eq!(
        shown(&a, layout.uart),
        (id_of(&spec, "uart"), true, true, false, false)
    );
    assert_eq!(
        shown(&a, layout.clock),
        (id_of(&spec, "clock"), true, false, false, false)
    );
    // Each is mapped once where it is mapped, and b and c map no device.
    let places = |m: &BTreeMap<u64, cap::Frame>, frame: ObjectId| -> Vec<u64> {
        m.iter()
            .filter(|(_, f)| f.object == frame)
            .map(|(&v, _)| v)
            .collect()
    };
    assert_eq!(places(&a, turns_b), [read_b]);
    assert_eq!(places(&a, turns_c), [read_c]);
    assert_eq!(places(&b, turns_b), [counted_b]);
    assert_eq!(places(&c, turns_c), [counted_c]);
    for maps in [&b, &c] {
        assert!(
            maps.values()
                .all(|f| object(&spec, f.object).object.paddr().is_none())
        );
    }
    for (maps, page) in [
        (&a, layout.uart),
        (&a, layout.clock),
        (&a, read_b),
        (&a, read_c),
        (&b, counted_b),
        (&c, counted_c),
    ] {
        assert!(!maps.contains_key(&(page - PAGE)), "{page:#x}");
        assert!(!maps.contains_key(&(page + PAGE)), "{page:#x}");
    }

    let threads = [
        (
            "a",
            abi::ROLE_TIMEKEEPER,
            STEP3_A_DOMAIN,
            layout.a,
            layout.uart,
            read_b,
            layout.clock,
        ),
        (
            "b",
            abi::ROLE_TURN_TAKER,
            STEP3_B_DOMAIN,
            layout.takers[0],
            0,
            counted_b,
            0,
        ),
        (
            "c",
            abi::ROLE_TURN_TAKER,
            STEP3_C_DOMAIN,
            layout.takers[1],
            0,
            counted_c,
            0,
        ),
    ];
    for (p, role, domain, t, uart, page, clock) in threads {
        let name = format!("{p}_tcb_main");
        let Object::Tcb(tcb) = named(&spec, &name) else {
            panic!()
        };
        let x = &tcb.extra;
        assert_eq!(x.domain, Some(domain), "{name}");
        assert_eq!(x.gprs.len(), abi::ARGS, "{name}");
        assert_eq!(x.gprs[abi::ARG_ROLE].0, role, "{name}");
        assert_eq!(x.gprs[abi::ARG_IPC_BUFFER].0, t.ipc_buffer, "{name}");
        assert_eq!(x.gprs[abi::ARG_UART].0, uart, "{name}");
        assert_eq!(x.gprs[abi::ARG_PAGE].0, page, "{name}");
        assert_eq!(x.gprs[abi::ARG_CLOCK].0, clock, "{name}");
        assert_eq!((x.ip.0, x.sp.0), (image().entry, t.stack_top), "{name}");
        assert_eq!((x.prio, x.max_prio), (STEP3_PRIORITY, 0), "{name}");
        assert_eq!(x.master_fault_ep, Some(Word(0)), "{name}");
        assert!(x.resume, "{name}");
        let cap_in = |slot| &tcb.slots.iter().find(|e| e.slot == slot).unwrap().cap;
        assert_eq!(
            cap_in(obj::Tcb::SLOT_VSPACE).obj(),
            id_of(&spec, &format!("{p}_vspace")),
            "{name}"
        );
        let cnode = cap_in(obj::Tcb::SLOT_CSPACE).obj();
        assert_eq!(slots(&object(&spec, cnode).object), [], "{name}'s CNode");
    }
    let tcbs = spec
        .objects
        .iter()
        .filter(|o| matches!(o.object, Object::Tcb(_)));
    assert_eq!(tcbs.count(), 3);
    assert_eq!((STEP3_A_DOMAIN, STEP3_B_DOMAIN, STEP3_C_DOMAIN), (1, 2, 3));

    let turns = vec![turn_of(1, 5), turn_of(2, 3), turn_of(3, 2)];
    assert_eq!(spec.domain_schedule, Some(turns.clone()));
    assert_eq!(spec.domain_set_start, Some(Word(0)));
    assert_eq!(policy::round(&spec), Ok(Some(turns)));
}

/// The entries seL4 runs are those from the schedule's start to its first end marker
/// (`policy::round`), and a domain's share of them is the ticks of all its turns and the most
/// ticks between two of its turns, the round taken one after another (`policy::shares`): entries
/// of one domain that follow each other are one turn, across the round's end too. A turn in
/// microseconds, and an end marker among the entries, are refused.
#[test]
fn a_domain_s_share_of_a_round_is_its_ticks_and_its_longest_wait() {
    let (spec, _) = step3_spec();
    let end = DomainSchedEntry {
        domain: 0,
        duration: DomainSchedDuration::EndMarker,
    };
    let mut cut = spec.clone();
    cut.domain_schedule = Some(vec![
        turn_of(9, 1),
        turn_of(1, 5),
        turn_of(2, 3),
        end,
        turn_of(3, 2),
    ]);
    cut.domain_set_start = Some(Word(1));
    assert_eq!(
        policy::round(&cut),
        Ok(Some(vec![turn_of(1, 5), turn_of(2, 3)]))
    );
    let mut none = spec.clone();
    none.domain_schedule = None;
    assert_eq!(policy::round(&none), Ok(None));

    let shares = |turns: &[(u8, u64)]| {
        let round: Vec<_> = turns.iter().map(|&(d, n)| turn_of(d, n)).collect();
        policy::shares(&round).unwrap()
    };
    assert_eq!(shares(&[]), BTreeMap::new());
    // A domain that runs alone waits for nothing.
    assert_eq!(shares(&[(4, 7)]), BTreeMap::from([(4, share(7, 0))]));
    assert_eq!(
        shares(&[(4, 7), (4, 2)]),
        BTreeMap::from([(4, share(9, 0))])
    );
    assert_eq!(
        shares(&[(1, 5), (2, 3), (3, 2)]),
        BTreeMap::from([(1, share(5, 5)), (2, share(3, 7)), (3, share(2, 8))])
    );
    // Domain 1 has two turns: its longest wait is the longer of the two between them, and the
    // others each wait across both.
    assert_eq!(
        shares(&[(1, 2), (2, 3), (1, 1), (3, 4)]),
        BTreeMap::from([(1, share(3, 4)), (2, share(3, 7)), (3, share(4, 6))])
    );
    // The round's last entry and its first are one turn of domain 1's.
    assert_eq!(
        shares(&[(1, 2), (2, 3), (1, 1)]),
        BTreeMap::from([(1, share(3, 3)), (2, share(3, 3))])
    );
    // Two entries of one domain that follow each other are one turn.
    assert_eq!(
        shares(&[(1, 3), (1, 2), (2, 3), (3, 2)]),
        shares(&[(1, 5), (2, 3), (3, 2)])
    );

    let us = DomainSchedEntry {
        domain: 2,
        duration: DomainSchedDuration::Us(NonZero::new(6_000).unwrap()),
    };
    assert_eq!(
        policy::shares(&[turn_of(1, 5), us]),
        Err("domain 2's turn is in microseconds: no case written for it".to_string())
    );
    assert_eq!(
        policy::shares(&[turn_of(1, 5), end]),
        Err("an end marker inside the round".to_string())
    );
}

/// Step 3's description keeps to step 3's policy, exactly, on QEMU's platform. Each count page
/// has a label of its own, which its partition may read and write and a only read, and the
/// policy allows nothing else to b or c: so what a does changes no label but its own and the
/// serial port's, and what b does changes nothing of c's, nor c of b's (`policy::changes`); what
/// b or c does can change a, which reads its count. The policy names two devices, the port and
/// the clock, each a's alone.
///
/// Each partition's label says how many ticks its domain is to run in a round, at the least, and
/// how many it is to wait between two turns, at the most, and the description's schedule gives
/// each just that: a schedule that runs one of them for a tick less, or has one wait a tick
/// more, is refused, where a policy that says neither takes it; and so is one with a turn in
/// microseconds. A schedule that runs them in another order, or gives a its turn in two parts,
/// keeps to it.
///
/// A description in which b maps c's count, or a maps b's to write, or b maps the clock or c
/// the port, is refused. A policy in which a label with no domain says how long it runs is
/// refused as it is read.
#[test]
fn step3_keeps_to_its_policy_and_each_domain_runs_and_waits_as_it_says() {
    let (spec, layout) = step3_spec();
    let policy = step3_policy();
    policy::check(&spec, &policy, &qemu()).unwrap();

    let allowed: Vec<(&str, &str, &[policy::Auth])> = policy
        .allow
        .iter()
        .map(|a| (a.from.as_str(), a.to.as_str(), a.auth.as_slice()))
        .collect();
    use policy::Auth::{Read, Write};
    assert_eq!(
        allowed,
        [
            ("a", "serial", &[Read, Write][..]),
            ("a", "clock", &[Read][..]),
            ("a", "turns-b", &[Read][..]),
            ("a", "turns-c", &[Read][..]),
            ("b", "turns-b", &[Read, Write][..]),
            ("c", "turns-c", &[Read, Write][..]),
        ]
    );
    let devices: Vec<(&str, &[String])> = policy
        .label
        .iter()
        .filter(|l| !l.devices.is_empty())
        .map(|l| (l.name.as_str(), l.devices.as_slice()))
        .collect();
    assert_eq!(
        devices,
        [
            ("serial", &["/soc/serial@10000000".to_string()][..]),
            ("clock", &["/soc/rtc@101000".to_string()][..]),
        ]
    );
    let timed: Vec<String> = policy
        .label
        .iter()
        .map(|l| format!("{} {:?} {:?} {:?}", l.name, l.domain, l.runs, l.waits))
        .collect();
    assert_eq!(
        timed,
        [
            "a Some(1) Some(5) Some(5)",
            "b Some(2) Some(3) Some(7)",
            "c Some(3) Some(2) Some(8)",
            "serial None None None",
            "clock None None None",
            "turns-b None None None",
            "turns-c None None None",
        ]
    );
    // What the policy asks is what the schedule gives, each to the tick.
    let round = policy::round(&spec).unwrap().unwrap();
    assert_eq!(
        policy::shares(&round).unwrap(),
        BTreeMap::from([(1, share(5, 5)), (2, share(3, 7)), (3, share(2, 8))])
    );

    fn changes<'p>(policy: &'p policy::Policy, from: &str) -> BTreeSet<&'p str> {
        policy::changes(policy, from).unwrap()
    }
    assert_eq!(changes(&policy, "a"), BTreeSet::from(["a", "serial"]));
    assert_eq!(
        changes(&policy, "b"),
        BTreeSet::from(["a", "b", "serial", "turns-b"])
    );
    assert_eq!(
        changes(&policy, "c"),
        BTreeSet::from(["a", "c", "serial", "turns-c"])
    );
    assert_eq!(
        changes(&policy, "clock"),
        BTreeSet::from(["a", "clock", "serial"])
    );

    // How long each runs and waits.
    let untimed = policy::load(
        &policy::STEP3
            .lines()
            .filter(|l| !l.starts_with("runs = ") && !l.starts_with("waits = "))
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    assert!(
        untimed
            .label
            .iter()
            .all(|l| l.runs.is_none() && l.waits.is_none())
    );
    policy::check(&spec, &untimed, &qemu()).unwrap();
    for (turns, says) in [
        (
            [(1, 4), (2, 3), (3, 2)],
            "a's domain runs 4 ticks a round, and is to run 5",
        ),
        (
            [(1, 5), (2, 2), (3, 2)],
            "b's domain runs 2 ticks a round, and is to run 3",
        ),
        (
            [(1, 5), (2, 3), (3, 1)],
            "c's domain runs 1 ticks a round, and is to run 2",
        ),
        (
            [(1, 5), (2, 4), (3, 2)],
            "a's domain waits 6 ticks between two turns, and is to wait 5 at the most",
        ),
        (
            [(1, 5), (2, 3), (3, 3)],
            "a's domain waits 6 ticks between two turns, and is to wait 5 at the most",
        ),
        (
            [(1, 6), (2, 3), (3, 2)],
            "b's domain waits 8 ticks between two turns, and is to wait 7 at the most",
        ),
    ] {
        let changed = with_turns(&spec, &turns);
        assert_eq!(
            policy::check(&changed, &policy, &qemu()),
            Err(says.to_string())
        );
        policy::check(&changed, &untimed, &qemu()).unwrap();
    }
    // A label that says only how long it runs, or only how long it waits, is held to that.
    let without = |key: &str| {
        let text: Vec<&str> = policy::STEP3
            .lines()
            .filter(|l| !l.starts_with(key))
            .collect();
        policy::load(&text.join("\n")).unwrap()
    };
    let (runs_alone, waits_alone) = (without("waits = "), without("runs = "));
    let (short, long) = (
        with_turns(&spec, &[(1, 4), (2, 3), (3, 2)]),
        with_turns(&spec, &[(1, 5), (2, 4), (3, 2)]),
    );
    assert_eq!(
        policy::check(&short, &runs_alone, &qemu()),
        Err("a's domain runs 4 ticks a round, and is to run 5".to_string())
    );
    policy::check(&long, &runs_alone, &qemu()).unwrap();
    assert_eq!(
        policy::check(&long, &waits_alone, &qemu()),
        Err("a's domain waits 6 ticks between two turns, and is to wait 5 at the most".to_string())
    );
    policy::check(&short, &waits_alone, &qemu()).unwrap();
    // A policy made by hand, not read, in which a label with no domain says how long.
    let mut by_hand = step3_policy();
    by_hand
        .label
        .iter_mut()
        .find(|l| l.name == "serial")
        .unwrap()
        .waits = Some(1);
    assert_eq!(
        policy::schedule(&spec, &by_hand),
        Err("label serial: no domain the schedule runs".to_string())
    );
    // c's wait alone is over: a policy that lets a and b wait longer still refuses it.
    let lets_wait = policy::load(
        &policy::STEP3
            .replace("waits = 5", "waits = 6")
            .replace("waits = 7", "waits = 8"),
    )
    .unwrap();
    assert_eq!(
        policy::check(
            &with_turns(&spec, &[(1, 6), (2, 3), (3, 2)]),
            &lets_wait,
            &qemu()
        ),
        Err("c's domain waits 9 ticks between two turns, and is to wait 8 at the most".to_string())
    );
    for turns in [
        &[(1, 5), (3, 2), (2, 3)][..],
        &[(1, 3), (1, 2), (2, 3), (3, 2)],
        &[(1, 3), (2, 3), (1, 2), (3, 2)],
    ] {
        policy::check(&with_turns(&spec, turns), &policy, &qemu()).unwrap();
    }
    let mut in_us = spec.clone();
    in_us.domain_schedule.as_mut().unwrap()[1].duration =
        DomainSchedDuration::Us(NonZero::new(6_000).unwrap());
    assert_eq!(
        policy::check(&in_us, &policy, &qemu()),
        Err("domain 2's turn is in microseconds: no case written for it".to_string())
    );
    policy::check(&in_us, &untimed, &qemu()).unwrap();
    for (field, value) in [("runs", 1), ("waits", 9)] {
        let text = policy::STEP3.replace(
            "name = \"serial\"\n",
            &format!("name = \"serial\"\n{field} = {value}\n"),
        );
        assert_eq!(
            policy::load(&text).err(),
            Some("label serial: how long it runs or waits, and no domain to".to_string())
        );
    }

    // What each may reach.
    let [a, b] = ["a_vspace", "b_vspace"].map(|root| mappings_of(&spec, root));
    let writable = |at: u64| {
        let mut cap = a[&at].clone();
        cap.rights.write = true;
        cap
    };
    let [read_b, read_c] = layout.read_at;
    let [counted_b, counted_c] = layout.counted_at;
    let cases = [
        (
            mapped_in(&spec, "b_", counted_b + 2 * PAGE, a[&read_c].clone()),
            r#"{"not in the policy": [("b", Read, "turns-c")]}"#,
        ),
        (
            mapped_in(&spec, "c_", counted_c + 2 * PAGE, a[&read_b].clone()),
            r#"{"not in the policy": [("c", Read, "turns-b")]}"#,
        ),
        (
            mapped_in(&spec, "a_", layout.clock + 2 * PAGE, writable(read_b)),
            r#"{"not in the policy": [("a", Write, "turns-b")]}"#,
        ),
        (
            mapped_in(&spec, "b_", counted_b + 2 * PAGE, a[&layout.clock].clone()),
            r#"{"not in the policy": [("b", Read, "clock")]}"#,
        ),
        (
            mapped_in(&spec, "c_", counted_c + 2 * PAGE, a[&layout.uart].clone()),
            r#"{"not in the policy": [("c", Write, "serial"), ("c", Read, "serial")]}"#,
        ),
        (
            mapped_in(&spec, "a_", layout.clock + 2 * PAGE, writable(layout.clock)),
            r#"{"not in the policy": [("a", Write, "clock")]}"#,
        ),
    ];
    for (changed, says) in &cases {
        assert_eq!(
            policy::check(changed, &policy, &qemu()),
            Err(says.to_string())
        );
    }
    assert_eq!(b[&counted_b].object, id_of(&spec, "turns_b"));
}

/// The board's policy for step 3 is QEMU's but for the clock: its device is the chip's timer,
/// and a may write it as well as read it. The board's description keeps to it, exactly, on the
/// board's platform, and differs from QEMU's in the clock alone: the clock's frame is the first
/// page of the chip's timer, and a maps it to write as well as read. What a does there changes
/// its clock too, and still nothing of b's or c's.
///
/// Refused there: QEMU's description, whose a doesn't write its clock, which the policy has and
/// nothing then uses; and the board's description under QEMU's policy, on either platform, which
/// doesn't allow that write.
#[test]
fn the_board_s_step3_policy_is_qemu_s_but_for_the_clock() {
    let policy = policy::load(policy::STEP3_STAR64).unwrap();
    let on_qemu = step3_policy();
    let shown = |p: &policy::Policy| {
        let labels: Vec<String> = p.label.iter().map(|l| format!("{l:?}")).collect();
        let allows: Vec<String> = p.allow.iter().map(|a| format!("{a:?}")).collect();
        (labels, allows)
    };
    let (labels, allows) = shown(&policy);
    let (qemu_labels, qemu_allows) = shown(&on_qemu);
    let differing = |here: &[String], there: &[String]| -> Vec<usize> {
        assert_eq!(here.len(), there.len());
        (0..here.len()).filter(|&i| here[i] != there[i]).collect()
    };
    assert_eq!(differing(&labels, &qemu_labels), [4]);
    assert_eq!(differing(&allows, &qemu_allows), [1]);
    assert_eq!(
        labels[4],
        qemu_labels[4].replace("/soc/rtc@101000", "/soc/timer@13050000")
    );
    use policy::Auth::{Read, Write};
    let clock = &policy.allow[1];
    assert_eq!(
        (
            clock.from.as_str(),
            clock.to.as_str(),
            clock.auth.as_slice()
        ),
        ("a", "clock", &[Read, Write][..])
    );
    assert_eq!(on_qemu.allow[1].auth, [Read]);
    assert_eq!(policy.label[4].devices, ["/soc/timer@13050000"]);

    let (spec, layout) = step3(&image(), &Sizes::new(false), &STAR64).unwrap();
    policy::check(&spec, &policy, &star64()).unwrap();
    assert_eq!(
        policy::changes(&policy, "a").unwrap(),
        BTreeSet::from(["a", "clock", "serial"])
    );
    assert_eq!(
        policy::changes(&policy, "b").unwrap(),
        BTreeSet::from(["a", "b", "clock", "serial", "turns-b"])
    );

    let (qemu_s, qemu_layout) = step3_spec();
    let unused = r#"{"in the policy, used by nothing": [("a", Write, "clock")]}"#;
    assert_eq!(
        policy::check(&qemu_s, &policy, &star64()),
        Err(unused.to_string())
    );
    let unlisted = r#"{"not in the policy": [("a", Write, "clock")]}"#;
    for platform in [qemu(), star64()] {
        assert_eq!(
            policy::check(&spec, &on_qemu, &platform),
            Err(unlisted.to_string())
        );
    }

    // The two descriptions, object by object: the clock's frame, and the one page table of
    // a's that holds its mapping, differ, and nothing else; each thing is where QEMU's is.
    assert_eq!(format!("{layout:?}"), format!("{qemu_layout:?}"));
    let (there, here) = (by_name(&qemu_s), by_name(&spec));
    assert_eq!(
        there.keys().collect::<Vec<_>>(),
        here.keys().collect::<Vec<_>>()
    );
    let differs: Vec<&str> = there
        .iter()
        .filter(|(name, shown)| here[*name] != **shown)
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(differs.len(), 2, "{differs:?}");
    assert!(differs[0].starts_with("a_pt_"), "{differs:?}");
    assert_eq!(differs[1], "clock");
    assert_eq!(
        there["clock"].replace(
            &format!("paddr: Some(Word({RTC_PADDR}))"),
            &format!("paddr: Some(Word({TIMER_PADDR}))")
        ),
        here["clock"]
    );
    let a = mappings_of(&spec, "a_vspace");
    let clock = &a[&layout.clock];
    assert_eq!(
        (
            clock.object,
            clock.rights.read,
            clock.rights.write,
            clock.executable,
            clock.cached
        ),
        (id_of(&spec, "clock"), true, true, false, false)
    );
    assert_eq!(spec.domain_schedule, qemu_s.domain_schedule);
}

fn step4_spec() -> (InputSpec, Step4Layout) {
    step4(&image(), &Sizes::new(false)).unwrap()
}

fn step4_policy() -> policy::Policy {
    policy::load(policy::STEP4).unwrap()
}

/// Step 4's system is three partitions (`step4`'s doc), each its own address space and domain,
/// each with one thread told its role and where its partition maps what it is to use. The
/// console alone maps a device, the serial port. Four frames are each in two partitions, the
/// console and one client: the client's page, which the client maps to read and write and the
/// console to read, and the console's page for it, which the console maps to read and write
/// and the client to read. The clients share no frame. The console maps b's page, its own
/// for b, c's page and its own for c, in that order, [`abi::CHANNEL_STRIDE`] apart, and is
/// told where the first is; each client maps its own page and then the console's for it, as
/// far apart, and is told where its own is. Each of the pages has an unmapped page on either
/// side, in each partition. The console is told besides what each channel shows, and each
/// client its letter. The schedule runs the console's domain, then b's, then c's, a tick
/// each, and round again.
#[test]
fn step4_is_a_console_and_two_clients_each_with_a_channel_of_two_pages() {
    let (spec, layout) = step4_spec();
    let fixed: Vec<(&str, u64)> = spec
        .objects
        .iter()
        .filter_map(|o| Some((o.name.as_deref()?, o.object.paddr()?.0)))
        .collect();
    assert_eq!(fixed, [("uart", UART_PADDR)]);

    let [console, b, c] =
        ["console_vspace", "b_vspace", "c_vspace"].map(|root| mappings_of(&spec, root));
    let frames = |m: &BTreeMap<u64, cap::Frame>| -> BTreeSet<ObjectId> {
        m.values().map(|f| f.object).collect()
    };
    let [asks_b, told_b, asks_c, told_c] =
        ["asks_b", "told_b", "asks_c", "told_c"].map(|name| id_of(&spec, name));
    assert_eq!(BTreeSet::from([asks_b, told_b, asks_c, told_c]).len(), 4);
    assert_eq!(
        &frames(&console) & &frames(&b),
        BTreeSet::from([asks_b, told_b])
    );
    assert_eq!(
        &frames(&console) & &frames(&c),
        BTreeSet::from([asks_c, told_c])
    );
    assert_eq!(&frames(&b) & &frames(&c), BTreeSet::new());

    let shown = |m: &BTreeMap<u64, cap::Frame>, at: u64| {
        let f = &m[&at];
        (
            f.object,
            f.rights.read,
            f.rights.write,
            f.executable,
            f.cached,
        )
    };
    let [heard_b, heard_c] = layout.heard_at;
    let [answered_b, answered_c] = layout.answered_at;
    let [asked_b, asked_c] = layout.asked_at;
    let [reply_b, reply_c] = layout.told_at;
    // The console's four, in the order its program looks at them; and each client's two.
    assert_eq!(
        [answered_b, heard_c, answered_c],
        [1, 2, 3].map(|i| heard_b + i * abi::CHANNEL_STRIDE)
    );
    assert_eq!(reply_b, asked_b + abi::CHANNEL_STRIDE);
    assert_eq!(reply_c, asked_c + abi::CHANNEL_STRIDE);
    assert_eq!(shown(&console, heard_b), (asks_b, true, false, false, true));
    assert_eq!(
        shown(&console, answered_b),
        (told_b, true, true, false, true)
    );
    assert_eq!(shown(&console, heard_c), (asks_c, true, false, false, true));
    assert_eq!(
        shown(&console, answered_c),
        (told_c, true, true, false, true)
    );
    assert_eq!(shown(&b, asked_b), (asks_b, true, true, false, true));
    assert_eq!(shown(&b, reply_b), (told_b, true, false, false, true));
    assert_eq!(shown(&c, asked_c), (asks_c, true, true, false, true));
    assert_eq!(shown(&c, reply_c), (told_c, true, false, false, true));
    assert_eq!(
        shown(&console, layout.uart),
        (id_of(&spec, "uart"), true, true, false, false)
    );
    // Each is mapped once where it is mapped, and b and c map no device.
    let places = |m: &BTreeMap<u64, cap::Frame>, frame: ObjectId| -> Vec<u64> {
        m.iter()
            .filter(|(_, f)| f.object == frame)
            .map(|(&v, _)| v)
            .collect()
    };
    assert_eq!(places(&console, asks_b), [heard_b]);
    assert_eq!(places(&console, told_b), [answered_b]);
    assert_eq!(places(&console, asks_c), [heard_c]);
    assert_eq!(places(&console, told_c), [answered_c]);
    assert_eq!(places(&b, asks_b), [asked_b]);
    assert_eq!(places(&b, told_b), [reply_b]);
    assert_eq!(places(&c, asks_c), [asked_c]);
    assert_eq!(places(&c, told_c), [reply_c]);
    for maps in [&b, &c] {
        assert!(
            maps.values()
                .all(|f| object(&spec, f.object).object.paddr().is_none())
        );
    }
    for (maps, page) in [
        (&console, layout.uart),
        (&console, heard_b),
        (&console, answered_b),
        (&console, heard_c),
        (&console, answered_c),
        (&b, asked_b),
        (&b, reply_b),
        (&c, asked_c),
        (&c, reply_c),
    ] {
        assert!(!maps.contains_key(&(page - PAGE)), "{page:#x}");
        assert!(!maps.contains_key(&(page + PAGE)), "{page:#x}");
    }

    let [b_domain, c_domain] = STEP4_CLIENT_DOMAINS;
    let threads = [
        (
            "console",
            abi::ROLE_CONSOLE,
            STEP4_CONSOLE_DOMAIN,
            layout.console,
            layout.uart,
            heard_b,
        ),
        (
            "b",
            abi::ROLE_CLIENT,
            b_domain,
            layout.clients[0],
            0,
            asked_b,
        ),
        (
            "c",
            abi::ROLE_CLIENT,
            c_domain,
            layout.clients[1],
            0,
            asked_c,
        ),
    ];
    for (p, role, domain, t, uart, page) in threads {
        let name = format!("{p}_tcb_main");
        let Object::Tcb(tcb) = named(&spec, &name) else {
            panic!()
        };
        let x = &tcb.extra;
        assert_eq!(x.domain, Some(domain), "{name}");
        assert_eq!(x.gprs.len(), abi::ARGS, "{name}");
        assert_eq!(x.gprs[abi::ARG_ROLE].0, role, "{name}");
        assert_eq!(x.gprs[abi::ARG_IPC_BUFFER].0, t.ipc_buffer, "{name}");
        assert_eq!(x.gprs[abi::ARG_UART].0, uart, "{name}");
        assert_eq!(x.gprs[abi::ARG_PAGE].0, page, "{name}");
        // The console's views, b's in the low sixteen bits: its letter, and a bit each for
        // `cons` and `hello`; then c's letter and `cons`'s bit. A client's letter.
        let told = match p {
            "console" => 0x0163_0362,
            "b" => u64::from(b'b'),
            _ => u64::from(b'c'),
        };
        assert_eq!(x.gprs[abi::ARG_VIEWS].0, told, "{name}");
        assert_eq!((x.ip.0, x.sp.0), (image().entry, t.stack_top), "{name}");
        assert_eq!((x.prio, x.max_prio), (STEP4_PRIORITY, 0), "{name}");
        assert_eq!(x.master_fault_ep, Some(Word(0)), "{name}");
        assert!(x.resume, "{name}");
        let cap_in = |slot| &tcb.slots.iter().find(|e| e.slot == slot).unwrap().cap;
        assert_eq!(
            cap_in(obj::Tcb::SLOT_VSPACE).obj(),
            id_of(&spec, &format!("{p}_vspace")),
            "{name}"
        );
        let cnode = cap_in(obj::Tcb::SLOT_CSPACE).obj();
        assert_eq!(slots(&object(&spec, cnode).object), [], "{name}'s CNode");
    }
    let tcbs = spec
        .objects
        .iter()
        .filter(|o| matches!(o.object, Object::Tcb(_)));
    assert_eq!(tcbs.count(), 3);
    assert_eq!((STEP4_CONSOLE_DOMAIN, b_domain, c_domain), (1, 2, 3));
    assert_eq!((abi::ROLE_CONSOLE, abi::ROLE_CLIENT), (16, 17));
    // No endpoint and no notification: a partition reaches another through its pages alone.
    assert!(
        !spec
            .objects
            .iter()
            .any(|o| matches!(o.object, Object::Endpoint | Object::Notification))
    );

    let turns = vec![turn_of(1, 1), turn_of(2, 1), turn_of(3, 1)];
    assert_eq!(spec.domain_schedule, Some(turns.clone()));
    assert_eq!(spec.domain_set_start, Some(Word(0)));
    assert_eq!(policy::round(&spec), Ok(Some(turns)));
}

/// Step 4's description keeps to step 4's policy, exactly, on QEMU's platform and on the
/// board's: the description is one for both, since it takes nothing from the machine but the
/// serial port's address, which the two share. Each of the four pages has a label of its
/// own; a client may write its own page and read the console's for it, and the console the
/// other way round; and the policy allows nothing else to a client. The policy names one
/// device, the port, the console's alone. Each domain is to run a tick in a round and to wait
/// two at the most, and the schedule gives each that.
///
/// By the policy, what a client does may change everything: the console reads its page, and
/// writes the port and both its own pages, which the other client reads. With the console's
/// allowances taken away, what a client does changes its own page and nothing else: the
/// console is the one way from one client to the other.
///
/// A description in which a client maps a page of the other's channel, or the console's page
/// for it to write, or the port, or in which the console maps a client's page to write, is
/// refused.
#[test]
fn step4_keeps_to_its_policy_and_what_a_client_does_may_reach_the_other_only_through_the_console() {
    let (spec, layout) = step4_spec();
    let policy = step4_policy();
    policy::check(&spec, &policy, &qemu()).unwrap();
    policy::check(&spec, &policy, &star64()).unwrap();

    let allowed: Vec<(&str, &str, &[policy::Auth])> = policy
        .allow
        .iter()
        .map(|a| (a.from.as_str(), a.to.as_str(), a.auth.as_slice()))
        .collect();
    use policy::Auth::{Read, Write};
    assert_eq!(
        allowed,
        [
            ("console", "serial", &[Read, Write][..]),
            ("console", "asks-b", &[Read][..]),
            ("console", "told-b", &[Read, Write][..]),
            ("console", "asks-c", &[Read][..]),
            ("console", "told-c", &[Read, Write][..]),
            ("b", "asks-b", &[Read, Write][..]),
            ("b", "told-b", &[Read][..]),
            ("c", "asks-c", &[Read, Write][..]),
            ("c", "told-c", &[Read][..]),
        ]
    );
    let devices: Vec<(&str, &[String])> = policy
        .label
        .iter()
        .filter(|l| !l.devices.is_empty())
        .map(|l| (l.name.as_str(), l.devices.as_slice()))
        .collect();
    assert_eq!(
        devices,
        [("serial", &["/soc/serial@10000000".to_string()][..])]
    );
    let timed: Vec<String> = policy
        .label
        .iter()
        .map(|l| format!("{} {:?} {:?} {:?}", l.name, l.domain, l.runs, l.waits))
        .collect();
    assert_eq!(
        timed,
        [
            "console Some(1) Some(1) Some(2)",
            "b Some(2) Some(1) Some(2)",
            "c Some(3) Some(1) Some(2)",
            "serial None None None",
            "asks-b None None None",
            "told-b None None None",
            "asks-c None None None",
            "told-c None None None",
        ]
    );
    let round = policy::round(&spec).unwrap().unwrap();
    assert_eq!(
        policy::shares(&round).unwrap(),
        BTreeMap::from([(1, share(1, 2)), (2, share(1, 2)), (3, share(1, 2))])
    );
    for (turns, says) in [
        (
            [(1, 1), (2, 2), (3, 1)],
            "console's domain waits 3 ticks between two turns, and is to wait 2 at the most",
        ),
        (
            [(1, 2), (2, 1), (3, 1)],
            "b's domain waits 3 ticks between two turns, and is to wait 2 at the most",
        ),
    ] {
        assert_eq!(
            policy::check(&with_turns(&spec, &turns), &policy, &qemu()),
            Err(says.to_string())
        );
    }

    // What each may change: everything, and without the console nothing but its own page.
    let every: BTreeSet<&str> = policy.label.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(every.len(), 8);
    for label in &policy.label {
        assert_eq!(
            policy::changes(&policy, &label.name).unwrap(),
            every,
            "{}",
            label.name
        );
    }
    let mut alone = step4_policy();
    alone.allow.retain(|a| a.from != "console");
    assert_eq!(alone.allow.len(), 4);
    assert_eq!(
        policy::changes(&alone, "b").unwrap(),
        BTreeSet::from(["b", "asks-b"])
    );
    assert_eq!(
        policy::changes(&alone, "c").unwrap(),
        BTreeSet::from(["c", "asks-c"])
    );

    // What each may reach.
    let maps = mappings_of(&spec, "console_vspace");
    let [heard_b, heard_c] = layout.heard_at;
    let [answered_b, answered_c] = layout.answered_at;
    let writable = |at: u64| {
        let mut cap = maps[&at].clone();
        cap.rights.write = true;
        cap
    };
    let read_only = |at: u64| {
        let mut cap = maps[&at].clone();
        cap.rights.write = false;
        cap
    };
    let [free_b, free_c] = layout.told_at.map(|at| at + 2 * PAGE);
    let free_console = answered_c + 2 * PAGE;
    let cases = [
        (
            mapped_in(&spec, "b_", free_b, maps[&heard_c].clone()),
            r#"{"not in the policy": [("b", Read, "asks-c")]}"#,
        ),
        (
            mapped_in(&spec, "b_", free_b, read_only(answered_c)),
            r#"{"not in the policy": [("b", Read, "told-c")]}"#,
        ),
        (
            mapped_in(&spec, "c_", free_c, maps[&heard_b].clone()),
            r#"{"not in the policy": [("c", Read, "asks-b")]}"#,
        ),
        (
            mapped_in(&spec, "c_", free_c, read_only(answered_b)),
            r#"{"not in the policy": [("c", Read, "told-b")]}"#,
        ),
        (
            mapped_in(&spec, "b_", free_b, maps[&answered_b].clone()),
            r#"{"not in the policy": [("b", Write, "told-b")]}"#,
        ),
        (
            mapped_in(&spec, "c_", free_c, maps[&answered_c].clone()),
            r#"{"not in the policy": [("c", Write, "told-c")]}"#,
        ),
        (
            mapped_in(&spec, "console_", free_console, writable(heard_b)),
            r#"{"not in the policy": [("console", Write, "asks-b")]}"#,
        ),
        (
            mapped_in(&spec, "c_", free_c, maps[&layout.uart].clone()),
            r#"{"not in the policy": [("c", Write, "serial"), ("c", Read, "serial")]}"#,
        ),
    ];
    for (changed, says) in &cases {
        for platform in [qemu(), star64()] {
            assert_eq!(
                policy::check(changed, &policy, &platform),
                Err(says.to_string())
            );
        }
    }
}

/// Each frame of step 4's description, given to each of its three partitions, in a page table and
/// as its thread's IPC buffer, with each choice of whether it may be read, written and run: the
/// check passes the description where the machine would give the partition no more than step 4's
/// policy does, and the page may be read, and refuses every other. What the machine gives is
/// written here from seL4's `maskVMRights` and `makeUserPTE` (`vspace.c`): a page is written only
/// if it may be read too, and run if it may be, read or not. An IPC buffer is read and written,
/// whatever its capability says.
#[test]
fn no_frame_gives_a_partition_of_step4_s_more_than_its_policy() {
    let (spec, layout) = step4_spec();
    let policy = step4_policy();
    let label = |frame: &str| match frame {
        "uart" => "serial".to_string(),
        "asks_b" | "told_b" | "asks_c" | "told_c" => frame.replace('_', "-"),
        _ => frame.split('_').next().unwrap().to_string(),
    };
    // Whether `who` may read, and may write, what `of` labels.
    let may = |who: &str, of: &str| match (who, of) {
        ("console", "console" | "serial" | "told-b" | "told-c")
        | ("b", "b" | "asks-b")
        | ("c", "c" | "asks-c") => (true, true),
        ("console", "asks-b" | "asks-c") | ("b", "told-b") | ("c", "told-c") => (true, false),
        _ => (false, false),
    };
    let frames: Vec<&str> = spec
        .objects
        .iter()
        .filter(|o| matches!(o.object, Object::Frame(_)))
        .map(|o| o.name.as_deref().unwrap())
        .collect();
    let past = 2 * PAGE;
    let free = [
        ("console", layout.answered_at[1] + past),
        ("b", layout.told_at[0] + past),
        ("c", layout.told_at[1] + past),
    ];
    let mut passed = [0, 0];
    let mut stopped = [0, 0];
    for (who, vaddr) in free {
        for name in &frames {
            let (may_read, may_write) = may(who, &label(name));
            for bits in 0..8 {
                let [read, write, executable] = [1, 2, 4].map(|bit| bits & bit != 0);
                let cap = cap::Frame {
                    object: id_of(&spec, name),
                    rights: rights(read, write),
                    cached: true,
                    executable,
                };
                let paged = mapped_in(&spec, &format!("{who}_"), vaddr, cap.clone());
                let mut buffered = spec.clone();
                slots_of(&mut buffered, &format!("{who}_tcb_main"))
                    .iter_mut()
                    .find(|e| e.slot == obj::Tcb::SLOT_IPC_BUFFER)
                    .unwrap()
                    .cap = Cap::Frame(cap);
                let within = (may_read || !(read || executable)) && (may_write || !(read && write));
                for (i, (s, want)) in [(paged, within && read), (buffered, may_write)]
                    .into_iter()
                    .enumerate()
                {
                    let got = policy::check(&s, &policy, &qemu());
                    let count = if want { &mut passed } else { &mut stopped };
                    count[i] += 1;
                    assert_eq!(
                        got.is_ok(),
                        want,
                        "{who}, {name}, read {read}, write {write}, run {executable}, {}: {got:?}",
                        ["in a page table", "as its IPC buffer"][i]
                    );
                }
            }
        }
    }
    let each = 3 * 8 * frames.len();
    assert_eq!([0, 1].map(|i| passed[i] + stopped[i]), [each; 2]);
    assert!(passed.iter().chain(&stopped).all(|&n| n > 0));
}

/// `spec` with a second thread like the one named `tcb`, named that and `_twin`.
fn with_twin(spec: &InputSpec, tcb: &str) -> InputSpec {
    let mut s = spec.clone();
    let mut twin = s
        .objects
        .iter()
        .find(|o| o.name.as_deref() == Some(tcb))
        .unwrap_or_else(|| panic!("no {tcb}"))
        .clone();
    assert!(matches!(twin.object, Object::Tcb(_)), "{tcb}");
    twin.name = Some(format!("{tcb}_twin"));
    s.objects.push(twin);
    s
}

/// `spec` with the page table named `table` mapping, at its slot `slot`, the frame named
/// `frame` and not the page table it had there: a page as large as all that table covered.
fn with_big_page(spec: &InputSpec, table: &str, slot: u32, frame: &str) -> InputSpec {
    let mut s = spec.clone();
    let frame = s
        .objects
        .iter()
        .position(|o| o.name.as_deref() == Some(frame) && matches!(o.object, Object::Frame(_)))
        .unwrap_or_else(|| panic!("no frame {frame}"));
    let o = s
        .objects
        .iter_mut()
        .find(|o| o.name.as_deref() == Some(table))
        .unwrap_or_else(|| panic!("no {table}"));
    let Object::PageTable(pt) = &mut o.object else {
        panic!("{table} isn't a page table")
    };
    let entry = pt
        .slots
        .iter_mut()
        .find(|e| e.slot == CapSlot(slot))
        .unwrap_or_else(|| panic!("{table}: no slot {slot}"));
    assert!(matches!(entry.cap, Cap::PageTable(_)), "{table}: {slot}");
    entry.cap = Cap::Frame(cap::Frame {
        object: ObjectId(frame.try_into().unwrap()),
        rights: Rights {
            read: true,
            write: false,
            grant: false,
            grant_reply: false,
        },
        cached: true,
        executable: false,
    });
    s
}

/// `spec` with what the partition whose names begin with `prefix` maps at `vaddr` given the
/// rights `read` and `write`, and mapped again two pages past `after` as it was.
fn moved(
    spec: &InputSpec,
    prefix: &str,
    vaddr: u64,
    after: u64,
    read: bool,
    write: bool,
) -> InputSpec {
    let was = mappings_of(spec, &format!("{prefix}vspace"))[&vaddr].clone();
    let mut s = mapped_in(spec, prefix, after + 2 * PAGE, was.clone());
    let slot = CapSlot(((vaddr >> 12) & 0x1ff).try_into().unwrap());
    slots_of(&mut s, &format!("{prefix}pt_{:#x}", vaddr >> 21 << 21))
        .iter_mut()
        .find(|e| e.slot == slot)
        .unwrap()
        .cap = Cap::Frame(cap::Frame {
        rights: rights(read, write),
        ..was
    });
    s
}

/// `spec` with the frame named `frame` filled, at its start, from a file.
fn filled(spec: &InputSpec, frame: &str) -> InputSpec {
    let mut s = spec.clone();
    let id = usize::from(id_of(spec, frame));
    let Object::Frame(f) = &mut s.objects[id].object else {
        panic!("{frame} isn't a frame")
    };
    assert!(f.init.entries.is_empty(), "{frame}");
    f.init.entries.push(FillEntry {
        range: 0..64,
        content: FillEntryContent::Data(FillEntryContentFileOffset {
            file: "partition.elf".into(),
            file_offset: 0,
        }),
    });
    s
}

/// `spec` with the register `arg` of the thread named `tcb` set to `value`.
fn with_told(spec: &InputSpec, tcb: &str, arg: usize, value: u64) -> InputSpec {
    let mut s = spec.clone();
    let o = s
        .objects
        .iter_mut()
        .find(|o| o.name.as_deref() == Some(tcb))
        .unwrap_or_else(|| panic!("no {tcb}"));
    let Object::Tcb(t) = &mut o.object else {
        panic!("{tcb} isn't a thread")
    };
    t.extra.gprs[arg] = Word(value);
    s
}

/// What each of step 4's channels shows is one register of its description: the word the
/// console's thread is told says b's channel shows `cons` and `hello` under b's letter and
/// c's `cons` under c's, and each client is told its letter. The control's description, with
/// the two the other way round, differs from step 4's in that one register and in nothing
/// else. A description is not made for a file the console has none of, for a file named
/// twice, for two clients of one letter, or for a letter that is no lowercase letter or digit.
#[test]
fn what_each_of_step4_s_channels_shows_is_one_register_of_its_description() {
    let (spec, _) = step4_spec();
    let (turned, _) = step4_showing(&image(), &Sizes::new(false), &STEP4_TURNED_SHOWS).unwrap();
    let told = |spec: &InputSpec, tcb: &str| {
        let Object::Tcb(t) = named(spec, tcb) else {
            panic!()
        };
        t.extra.gprs[abi::ARG_VIEWS].0
    };
    assert_eq!(
        STEP4_SHOWS,
        [(b'b', &["cons", "hello"][..]), (b'c', &["cons"][..])]
    );
    assert_eq!(
        STEP4_TURNED_SHOWS,
        [(b'b', &["cons"][..]), (b'c', &["cons", "hello"][..])]
    );
    let word = told(&spec, "console_tcb_main");
    assert_eq!(Some(word), tentzhen_console::views_word(&STEP4_SHOWS));
    let views = tentzhen_console::Views::<{ abi::CLIENTS }>::from_word(word).unwrap();
    let shown: Vec<(char, Vec<&str>)> = views
        .each()
        .iter()
        .map(|view| {
            let names = view.files().iter();
            (
                char::from(view.mark()),
                names.map(|f| str::from_utf8(f.name).unwrap()).collect(),
            )
        })
        .collect();
    assert_eq!(shown, [('b', vec!["cons", "hello"]), ('c', vec!["cons"])]);
    assert_eq!(told(&turned, "console_tcb_main"), 0x0363_0162);
    for (client, letter) in [("b_tcb_main", b'b'), ("c_tcb_main", b'c')] {
        assert_eq!(told(&spec, client), u64::from(letter));
        assert_eq!(told(&turned, client), u64::from(letter));
    }
    assert_ne!(to_json(&spec), to_json(&turned));
    assert_eq!(
        to_json(&with_told(
            &turned,
            "console_tcb_main",
            abi::ARG_VIEWS,
            word
        )),
        to_json(&spec)
    );

    let refused = |shows: [(u8, &[&str]); abi::CLIENTS]| {
        step4_showing(&image(), &Sizes::new(false), &shows)
            .map(|_| ())
            .unwrap_err()
    };
    assert_eq!(
        refused([(b'b', &["cons", "new"]), (b'c', &["cons"])]),
        r#"[(98, ["cons", "new"]), (99, ["cons"])]: a file the console has none of, or one twice"#
    );
    assert_eq!(
        refused([(b'b', &["cons", "cons"]), (b'c', &["cons"])]),
        r#"[(98, ["cons", "cons"]), (99, ["cons"])]: a file the console has none of, or one twice"#
    );
    assert_eq!(
        refused([(b'b', &["cons"]), (b'b', &["cons"])]),
        r#"[(98, ["cons"]), (98, ["cons"])]: no views of the console's: Shared(1)"#
    );
    assert_eq!(
        refused([(b'b', &["cons"]), (b'C', &["cons"])]),
        r#"[(98, ["cons"]), (67, ["cons"])]: no views of the console's: Mark(1)"#
    );
}

/// Step 4's description keeps to the namespaces its policy names, and the control's to the
/// control's policy, which is step 4's but for what the two namespaces show; neither keeps
/// to the other's. A description is refused in which the console is told a channel shows
/// another file, or is another letter's, or is told no views; in which the console finds its
/// channels' pages elsewhere, part way into a page, past the address space or under a large
/// page, or a client its own; in which a client is told another letter; in which a thread of
/// a client's label is a server;
/// in which the console's thread or a client's has another role; or in which a second thread
/// serves a namespace's channel, or is its client. So is one in which the console or a client may
/// not write, or may not read, a page where its program does, though it may elsewhere; one in
/// which a channel's page starts with something in it; and one in which the console is told its
/// serial port is where it may write no device. So is a description under a policy that leaves
/// out a namespace.
#[test]
fn step4_keeps_to_the_namespaces_its_policy_names() {
    let (spec, layout) = step4_spec();
    let (turned, _) = step4_showing(&image(), &Sizes::new(false), &STEP4_TURNED_SHOWS).unwrap();
    let policy = step4_policy();
    let turned_policy = policy::load(policy::STEP4_TURNED).unwrap();
    assert_eq!(policy::namespaces(&spec, &policy), Ok(()));
    assert_eq!(policy::namespaces(&turned, &turned_policy), Ok(()));
    for platform in [qemu(), star64()] {
        assert_eq!(policy::check(&turned, &turned_policy, &platform), Ok(()));
    }
    let named: Vec<String> = policy.namespace.iter().map(|n| format!("{n:?}")).collect();
    assert_eq!(
        named,
        [
            r#"Namespace { of: "b", at: "console", asks: "asks-b", told: "told-b", mark: "b", shows: ["cons", "hello"] }"#,
            r#"Namespace { of: "c", at: "console", asks: "asks-c", told: "told-c", mark: "c", shows: ["cons"] }"#,
        ]
    );
    // The control's policy is step 4's with the two namespaces' files the other way round.
    let mut swapped = step4_policy();
    let shows: Vec<Vec<String>> = swapped.namespace.iter().map(|n| n.shows.clone()).collect();
    swapped.namespace[0].shows = shows[1].clone();
    swapped.namespace[1].shows = shows[0].clone();
    assert_eq!(format!("{swapped:?}"), format!("{turned_policy:?}"));
    assert_ne!(format!("{policy:?}"), format!("{turned_policy:?}"));

    let console = "console_tcb_main";
    let [elsewhere, unwritten] = [layout.answered_at[1], layout.uart].map(|at| {
        format!("{console}: it is told its serial port is at {at:#x}, where it may write no device")
    });
    let cases = [
        (
            turned.clone(),
            r#"console_tcb_main: its channel 0, b's, shows ["cons"], and b's namespace ["cons", "hello"]"#,
        ),
        // c's channel shows `hello` too.
        (
            with_told(&spec, console, abi::ARG_VIEWS, 0x0363_0362),
            r#"console_tcb_main: its channel 1, c's, shows ["cons", "hello"], and c's namespace ["cons"]"#,
        ),
        // b's channel shows nothing.
        (
            with_told(&spec, console, abi::ARG_VIEWS, 0x0163_0062),
            r#"console_tcb_main: its channel 0, b's, shows [], and b's namespace ["cons", "hello"]"#,
        ),
        // The two channels' letters the other way round, each with the other's files.
        (
            with_told(&spec, console, abi::ARG_VIEWS, 0x0362_0163),
            r#"console_tcb_main: its channel 0, c's, is by pages of [Some("asks-b"), Some("told-b")], and c's namespace by asks-c and told-c"#,
        ),
        // A letter no namespace has.
        (
            with_told(&spec, console, abi::ARG_VIEWS, 0x0163_0364),
            "console_tcb_main: its channel 0 is d's, and no namespace at console is",
        ),
        (
            with_told(&spec, console, abi::ARG_VIEWS, 0),
            "console_tcb_main: it is told no views, 0x0: Mark(0)",
        ),
        (
            with_told(&spec, console, abi::ARG_VIEWS, 0x0163_0362 | 1 << 40),
            "console_tcb_main: it is told no views, 0x10001630362: Past(1)",
        ),
        // The console finds its pages a page on, where it maps its own page for b first.
        (
            with_told(
                &spec,
                console,
                abi::ARG_PAGE,
                layout.heard_at[0] + abi::CHANNEL_STRIDE,
            ),
            r#"console_tcb_main: its channel 0, b's, is by pages of [Some("told-b"), Some("asks-c")], and b's namespace by asks-b and told-b"#,
        ),
        // Or where it maps nothing.
        (
            with_told(&spec, console, abi::ARG_PAGE, layout.heard_at[0] + PAGE),
            "console_tcb_main: its channel 0, b's, is by pages of [None, None], and b's namespace by asks-b and told-b",
        ),
        // Or part way into its pages, where each word it read would be another.
        (
            with_told(&spec, console, abi::ARG_PAGE, layout.heard_at[0] + 4),
            "console_tcb_main: its channel 0, b's, is by pages of [None, None], and b's namespace by asks-b and told-b",
        ),
        // Or past the address space, at an address whose low bits are its pages'.
        (
            with_told(&spec, console, abi::ARG_PAGE, layout.heard_at[0] | 1 << 39),
            "console_tcb_main: its channel 0, b's, is by pages of [None, None], and b's namespace by asks-b and told-b",
        ),
        // The console's pages under one large page, of b's own page: no walk of four-kilobyte
        // pages finds a frame there.
        (
            with_big_page(&spec, "console_pt_0x0_l1", 0, "asks_b"),
            "console_tcb_main: its channel 0, b's, is by pages of [None, None], and b's namespace by asks-b and told-b",
        ),
        // A thread of b's that is told it is a console, with the console's word.
        (
            with_told(
                &with_told(&spec, "b_tcb_main", abi::ARG_ROLE, abi::ROLE_CONSOLE),
                "b_tcb_main",
                abi::ARG_VIEWS,
                0x0163_0362,
            ),
            "b_tcb_main: its channel 0 is b's, and no namespace at b is",
        ),
        (
            with_told(&spec, "b_tcb_main", abi::ARG_NAME, u64::from(b'c')),
            r#"b_tcb_main: it is told its name is 0x63, and its namespace's mark is "b""#,
        ),
        (
            with_told(&spec, "c_tcb_main", abi::ARG_NAME, 0x163),
            r#"c_tcb_main: it is told its name is 0x163, and its namespace's mark is "c""#,
        ),
        (
            with_told(
                &spec,
                "c_tcb_main",
                abi::ARG_PAGE,
                layout.asked_at[1] + abi::CHANNEL_STRIDE,
            ),
            r#"c_tcb_main: it speaks by pages of [Some("told-c"), None], and its namespace by asks-c and told-c"#,
        ),
        (
            with_told(&spec, "c_tcb_main", abi::ARG_PAGE, layout.asked_at[1] + 4),
            "c_tcb_main: it speaks by pages of [None, None], and its namespace by asks-c and told-c",
        ),
        (
            with_told(&spec, console, abi::ARG_ROLE, abi::ROLE_TURN_TAKER),
            "namespace of b: no channel of a thread of console is its",
        ),
        (
            with_told(&spec, "c_tcb_main", abi::ARG_ROLE, abi::ROLE_TURN_TAKER),
            "namespace of c: no thread of c is a client",
        ),
        (
            with_told(&spec, console, abi::ARG_ROLE, abi::ROLE_CLIENT),
            "console_tcb_main: a client, and its label, console, has no namespace",
        ),
        // The console's page for b where its program writes it, but only to read there, though it
        // may write it elsewhere; and each page a program reads, not to be read there.
        (
            moved(
                &spec,
                "console_",
                layout.answered_at[0],
                layout.answered_at[1],
                true,
                false,
            ),
            "console_tcb_main: its channel 0, b's: it may not write told-b where its program does",
        ),
        (
            moved(
                &spec,
                "console_",
                layout.heard_at[1],
                layout.answered_at[1],
                false,
                false,
            ),
            "console_tcb_main: its channel 1, c's: it may not read asks-c where its program does",
        ),
        (
            moved(
                &spec,
                "b_",
                layout.asked_at[0],
                layout.told_at[0],
                true,
                false,
            ),
            "b_tcb_main: it may not write asks-b where its program does",
        ),
        (
            moved(
                &spec,
                "c_",
                layout.told_at[1],
                layout.told_at[1],
                false,
                false,
            ),
            "c_tcb_main: it may not read told-c where its program does",
        ),
        // A page with a message in it before anyone wrote one.
        (
            filled(&spec, "asks_c"),
            "console_tcb_main: its channel 1, c's: asks-c doesn't start as zeroes",
        ),
        (
            filled(&spec, "told_b"),
            "console_tcb_main: its channel 0, b's: told-b doesn't start as zeroes",
        ),
        // The console's serial port at no address, at its own page for c, which c would read, and
        // at the port, but only to read there.
        (
            with_told(&spec, console, abi::ARG_UART, 0),
            "console_tcb_main: it is told its serial port is at 0x0, where it may write no device",
        ),
        (
            with_told(&spec, console, abi::ARG_UART, layout.answered_at[1]),
            &elsewhere,
        ),
        (
            moved(
                &spec,
                "console_",
                layout.uart,
                layout.answered_at[1],
                true,
                false,
            ),
            &unwritten,
        ),
        // A second thread of the console's that serves the same channels, and a second of b's.
        (
            with_twin(&spec, console),
            "console_tcb_main_twin: its channel 0 is b's, which has one already",
        ),
        (
            with_twin(&spec, "b_tcb_main"),
            "b_tcb_main_twin: b's second client",
        ),
    ];
    for (changed, says) in &cases {
        assert_eq!(
            policy::namespaces(changed, &policy),
            Err(says.to_string()),
            "{says}"
        );
        // The whole check refuses it too, here or before it gets here.
        assert!(policy::check(changed, &policy, &qemu()).is_err(), "{says}");
    }
    assert_eq!(
        policy::check(&turned, &policy, &qemu()),
        Err(cases[0].1.to_string())
    );
    assert_eq!(
        policy::check(&spec, &turned_policy, &qemu()),
        Err(
            r#"console_tcb_main: its channel 0, b's, shows ["cons", "hello"], and b's namespace ["cons"]"#
                .to_string()
        )
    );

    // A policy with a namespace fewer, and one with one more.
    let mut fewer = step4_policy();
    fewer.namespace.pop();
    assert_eq!(
        policy::namespaces(&spec, &fewer),
        Err("console_tcb_main: its channel 1 is c's, and no namespace at console is".to_string())
    );
    let mut none = step4_policy();
    none.namespace.clear();
    assert_eq!(
        policy::namespaces(&spec, &none),
        Err("console_tcb_main: its channel 0 is b's, and no namespace at console is".to_string())
    );
    assert_eq!(
        policy::check(&spec, &none, &qemu()),
        Err("console_tcb_main: its channel 0 is b's, and no namespace at console is".to_string())
    );
    // Step 3's description has no server and no client, and its policy no namespace.
    let (step3, _) = step3(&image(), &Sizes::new(false), &VIRT).unwrap();
    let step3_policy = policy::load(policy::STEP3).unwrap();
    assert!(step3_policy.namespace.is_empty());
    assert_eq!(policy::namespaces(&step3, &step3_policy), Ok(()));
}

/// A policy's namespace is of four labels of the policy, a client and a server that each run
/// in a domain and two pages; a label has one; its mark is one lowercase letter or digit, and
/// no other namespace's at its server; no page is two namespaces'; and no file is shown twice.
#[test]
fn a_policy_s_namespace_is_read_whole_or_refused() {
    let load = |from: &str, to: &str| {
        assert_eq!(policy::STEP4.matches(from).count(), 1, "{from}");
        policy::load(&policy::STEP4.replace(from, to)).map(|_| ())
    };
    assert_eq!(load("mark = \"b\"", "mark = \"b\""), Ok(()));
    let c = "of = \"c\"\nat = \"console\"\nasks = \"asks-c\"\ntold = \"told-c\"\nmark = \"c\"";
    let cases = [
        (
            c,
            c.replace("of = \"c\"", "of = \"d\""),
            "namespace of d: not four labels of this policy",
        ),
        (
            c,
            c.replace("asks-c", "told-c"),
            "namespace of c: not four labels of this policy",
        ),
        (
            c,
            c.replace("at = \"console\"", "at = \"c\""),
            "namespace of c: not four labels of this policy",
        ),
        (
            c,
            c.replace("at = \"console\"", "at = \"serial\""),
            "namespace of c: it and its server, serial, are each to name a domain",
        ),
        (
            c,
            c.replace("of = \"c\"", "of = \"b\""),
            "namespace of b: one to a label",
        ),
        (
            c,
            c.replace("mark = \"c\"", "mark = \"b\""),
            "namespace of c: its mark, \"b\", is to be one lowercase letter or digit, and no other's at console",
        ),
        (
            c,
            c.replace("mark = \"c\"", "mark = \"cc\""),
            "namespace of c: its mark, \"cc\", is to be one lowercase letter or digit, and no other's at console",
        ),
        (
            c,
            c.replace("mark = \"c\"", "mark = \"C\""),
            "namespace of c: its mark, \"C\", is to be one lowercase letter or digit, and no other's at console",
        ),
        (
            c,
            c.replace("mark = \"c\"", "mark = \"\""),
            "namespace of c: its mark, \"\", is to be one lowercase letter or digit, and no other's at console",
        ),
        (
            c,
            c.replace("asks-c", "asks-b"),
            "namespace of c: by a page another namespace is by",
        ),
        (
            c,
            c.replace("told-c", "told-b"),
            "namespace of c: by a page another namespace is by",
        ),
    ];
    for (from, to, says) in &cases {
        assert_eq!(load(from, to), Err(says.to_string()), "{to}");
    }
    assert_eq!(
        load(
            "shows = [\"cons\", \"hello\"]",
            "shows = [\"cons\", \"cons\"]"
        ),
        Err("namespace of b: a file shown twice".to_string())
    );
    // A digit is a mark, and a namespace may show nothing.
    assert_eq!(load("mark = \"c\"", "mark = \"7\""), Ok(()));
    assert_eq!(load("shows = [\"cons\"]", "shows = []"), Ok(()));
    // A field the check has no case for is refused, as in a label.
    let unknown = load("mark = \"c\"", "mark = \"c\"\nreads = true").unwrap_err();
    assert!(unknown.contains("unknown field `reads`"), "{unknown}");
}

fn brain_spec(app: BrainApp) -> (InputSpec, BrainLayout) {
    brain(&image(), &Sizes::new(false), &VIRT, app).unwrap()
}

const BRAIN_PARTS: [&str; 4] = ["panel", "guard", "app", "table"];

/// The pages the brain's parts share, each with the part that writes it and the one that reads it.
const BRAIN_SHARED: [(&str, &str, &str); 9] = [
    ("order", "panel", "guard"),
    ("wheel", "panel", "app"),
    ("shown", "guard", "panel"),
    ("look", "guard", "app"),
    ("person", "guard", "app"),
    ("said", "guard", "table"),
    ("answer", "table", "guard"),
    ("ask", "app", "guard"),
    ("canvas", "app", "panel"),
];

/// Who maps the frame `name` of `spec`'s, and whether to write it.
fn mapped_by(spec: &InputSpec, name: &str) -> Vec<(&'static str, bool)> {
    let frame = id_of(spec, name);
    let mut found = Vec::new();
    for part in BRAIN_PARTS {
        let maps = mappings_of(spec, &format!("{part}_vspace"));
        for cap in maps.values().filter(|cap| cap.object == frame) {
            assert!(cap.rights.read && !cap.executable, "{name} by {part}");
            found.push((part, cap.rights.write));
        }
    }
    found
}

/// The brain that docks to machines is four address spaces, each alone in a domain of its own, the
/// panel's first and the table's last in a round of six kernel ticks. The panel alone maps the
/// serial port. The panel, the guard and the table can read the clock, and none can write it. Every
/// page they share is one part's to write and one other's to read, and each part's diary is a page
/// no other maps, at an address of its own that is fixed. Each part finds its pages where the
/// program looks for them. No thread has a capability, and there is no endpoint and no
/// notification.
#[test]
fn the_brain_is_four_partitions_and_each_page_has_one_that_writes_it() {
    let (spec, layout) = brain_spec(BrainApp::Honest);
    assert!(
        !spec
            .objects
            .iter()
            .any(|o| matches!(o.object, Object::Endpoint | Object::Notification))
    );
    assert_eq!(mapped_by(&spec, "uart"), [("panel", true)]);
    let readers = ["panel", "guard", "table"].map(|part| (part, false));
    assert_eq!(mapped_by(&spec, "clock"), readers);
    for (name, writes, reads) in BRAIN_SHARED {
        let frames = match name {
            "person" => (0..11).map(|i| format!("person_{i}")).collect(),
            _ => vec![name.to_string()],
        };
        for frame in frames {
            let mut by = mapped_by(&spec, &frame);
            by.sort_by_key(|(_, write)| !write);
            assert_eq!(by, [(writes, true), (reads, false)], "{frame}");
            assert_eq!(named(&spec, &frame).paddr(), None, "{frame}");
        }
    }
    for (at, part) in (0..).zip(BRAIN_PARTS) {
        let diary = format!("{part}_diary");
        assert_eq!(mapped_by(&spec, &diary), [(part, true)]);
        assert_eq!(
            named(&spec, &diary).paddr().map(|at| at.0),
            Some(0xa000_0000 + at * PAGE)
        );
    }

    use abi::{app, guard, panel, table};
    let places: [&[(u64, &str)]; 4] = [
        &[
            (panel::ORDER, "order"),
            (panel::WHEEL, "wheel"),
            (panel::SHOWN, "shown"),
            (panel::CANVAS, "canvas"),
            (panel::DIARY, "panel_diary"),
        ],
        &[
            (guard::ORDER, "order"),
            (guard::ASK, "ask"),
            (guard::ANSWER, "answer"),
            (guard::SHOWN, "shown"),
            (guard::LOOK, "look"),
            (guard::SAID, "said"),
            (guard::DIARY, "guard_diary"),
            (guard::PERSON, "person_0"),
            (guard::PERSON + 10, "person_10"),
        ],
        &[
            (app::LOOK, "look"),
            (app::WHEEL, "wheel"),
            (app::ASK, "ask"),
            (app::CANVAS, "canvas"),
            (app::DIARY, "app_diary"),
            (app::PERSON, "person_0"),
            (app::PERSON + 10, "person_10"),
        ],
        &[
            (table::SAID, "said"),
            (table::ANSWER, "answer"),
            (table::DIARY, "table_diary"),
        ],
    ];
    let roles = [18, 19, 20, 21];
    for (n, part) in BRAIN_PARTS.into_iter().enumerate() {
        let maps = mappings_of(&spec, &format!("{part}_vspace"));
        for (place, frame) in places[n] {
            let at = layout.pages[n] + place * abi::CHANNEL_STRIDE;
            assert_eq!(maps[&at].object, id_of(&spec, frame), "{part}'s {frame}");
        }
        let Object::Tcb(tcb) = named(&spec, &format!("{part}_tcb_main")) else {
            panic!()
        };
        let x = &tcb.extra;
        let told = |arg: usize| x.gprs[arg].0;
        let uart = if part == "panel" { layout.uart } else { 0 };
        assert_eq!(
            [
                told(abi::ARG_ROLE),
                told(abi::ARG_UART),
                told(abi::ARG_PAGE),
                told(abi::ARG_CLOCK)
            ],
            [roles[n], uart, layout.pages[n], layout.clocks[n]],
            "{part}"
        );
        match part {
            "app" => assert_eq!(layout.clocks[n], 0),
            _ => assert_eq!(maps[&layout.clocks[n]].object, id_of(&spec, "clock")),
        }
        assert_eq!(x.domain, Some(BRAIN_TICKS[n].0));
        assert_eq!(x.master_fault_ep, Some(Word(0)));
        let cnode = id_of(&spec, &format!("{part}_cnode_main"));
        assert_eq!(slots(&object(&spec, cnode).object), [], "{part}'s CNode");
        // Its stack, and as much again below it where nothing is.
        let stack = abi::BRAIN_STACK_PAGES * PAGE;
        assert!((1..=stack / PAGE).all(|page| maps.contains_key(&(x.sp.0 - page * PAGE))));
        let below = x.sp.0 - 2 * stack..x.sp.0 - stack;
        assert_eq!(maps.range(below).count(), 0, "{part}");
    }
    assert_eq!(
        spec.domain_schedule,
        Some(vec![
            turn_of(1, 1),
            turn_of(2, 1),
            turn_of(3, 2),
            turn_of(4, 2)
        ])
    );
}

/// The board's brain is QEMU's, but that its clock is the chip's timer, and that the guard, which
/// starts it, may write it. The panel, the table and the app may not. Its policy differs from
/// QEMU's in those two places and no other, and holds the board's description on the board's
/// platform. QEMU's description under it is refused, and the board's under QEMU's.
#[test]
fn the_board_s_brain_policy_is_qemu_s_but_for_the_clock() {
    let policy = policy::load(policy::BRAIN_STAR64).unwrap();
    let on_qemu = policy::load(policy::BRAIN).unwrap();
    let shown = |p: &policy::Policy| {
        let labels: Vec<String> = p.label.iter().map(|l| format!("{l:?}")).collect();
        let allows: Vec<String> = p.allow.iter().map(|a| format!("{a:?}")).collect();
        (labels, allows)
    };
    let ((labels, allows), (qemu_labels, qemu_allows)) = (shown(&policy), shown(&on_qemu));
    let differing = |here: &[String], there: &[String]| -> Vec<(String, String)> {
        assert_eq!(here.len(), there.len());
        let pairs = here.iter().cloned().zip(there.iter().cloned());
        pairs.filter(|(here, there)| here != there).collect()
    };
    let label = |of: &policy::Policy| {
        let clock = of.label.iter().find(|label| label.name == "clock");
        format!("{:?}", clock.unwrap())
    };
    let timer = label(&on_qemu).replace("/soc/rtc@101000", "/soc/timer@13050000");
    assert_eq!(differing(&labels, &qemu_labels), [(timer, label(&on_qemu))]);
    let allow = |auth: &str| format!("Allow {{ from: \"guard\", to: \"clock\", auth: [{auth}] }}");
    assert_eq!(
        differing(&allows, &qemu_allows),
        [(allow("Read, Write"), allow("Read"))]
    );

    let (spec, layout) = brain(&image(), &Sizes::new(false), &STAR64, BrainApp::Honest).unwrap();
    assert_eq!(policy::check(&spec, &policy, &star64()), Ok(()));
    let parts = [("panel", false), ("guard", true), ("table", false)];
    assert_eq!(mapped_by(&spec, "clock"), parts);
    let at = |name: &str| named(&spec, name).paddr().map(|at| at.0);
    assert_eq!(
        (at("clock"), at("uart")),
        (Some(TIMER_PADDR), Some(UART_PADDR))
    );
    for (n, part) in (0..).zip(BRAIN_PARTS) {
        assert_eq!(at(&format!("{part}_diary")), Some(STAR64.a_page + n * PAGE));
    }

    // Everything else each part maps is where QEMU's has it, and as QEMU's has it.
    let (qemu_s, qemu_layout) = brain_spec(BrainApp::Honest);
    assert_eq!(
        (layout.uart, layout.pages, layout.clocks),
        (qemu_layout.uart, qemu_layout.pages, qemu_layout.clocks)
    );
    for part in BRAIN_PARTS {
        let maps = |spec: &InputSpec| -> Vec<(u64, Option<String>, bool)> {
            let maps = mappings_of(spec, &format!("{part}_vspace")).into_iter();
            let named = maps.map(|(at, cap)| (at, object(spec, cap.object).name.clone(), cap));
            let but_the_clock = named.filter(|(_, name, _)| name.as_deref() != Some("clock"));
            but_the_clock
                .map(|(at, name, cap)| (at, name, cap.rights.write))
                .collect()
        };
        assert_eq!(maps(&spec), maps(&qemu_s), "{part}");
    }
    assert_eq!(spec.domain_schedule, qemu_s.domain_schedule);

    assert_eq!(
        policy::check(&qemu_s, &policy, &star64()),
        Err("{\"in the policy, used by nothing\": [(\"guard\", Write, \"clock\")]}".into())
    );
    assert_eq!(
        policy::check(&spec, &on_qemu, &qemu()),
        Err("{\"not in the policy\": [(\"guard\", Write, \"clock\")]}".into())
    );
}

/// With the machine at the end of a line the board's brain is the one with the table on the chip,
/// but that there is no table; that the guard alone has the second serial port, where the panel has
/// the first; that the two pages the table shared are the guard's own, and no other part maps them;
/// and that the table's time is the guard's. Everything else the panel, the guard and the app have
/// is where it was. The policy differs from the other's in those places and no other, and neither
/// holds the other's description.
#[test]
fn the_line_s_policy_is_the_board_s_with_a_port_in_the_table_s_place() {
    let policy = policy::load(policy::BRAIN_LINE_STAR64).unwrap();
    let on_chip = policy::load(policy::BRAIN_STAR64).unwrap();
    let gone = ["table", "said", "answer"];
    let labels = |p: &policy::Policy, but: &[&str]| -> Vec<String> {
        let kept = p.label.iter().filter(|l| !but.contains(&l.name.as_str()));
        kept.map(|l| format!("{l:?}")).collect()
    };
    assert_eq!(
        labels(&policy, &["line", "guard"]),
        labels(&on_chip, &[&gone[..], &["guard"]].concat())
    );
    let label = |p: &policy::Policy, name: &str| {
        let label = p.label.iter().find(|label| label.name == name);
        format!("{:?}", label.unwrap())
    };
    let longer = label(&on_chip, "guard")
        .replace("runs: Some(1)", "runs: Some(3)")
        .replace("waits: Some(5)", "waits: Some(3)");
    assert_eq!(label(&policy, "guard"), longer);
    let line = label(&on_chip, "serial")
        .replace("\"serial\"", "\"line\"")
        .replace("\"uart\"", "\"line\"")
        .replace("serial@10000000", "serial@10010000");
    assert_eq!(label(&policy, "line"), line);
    let allows = |p: &policy::Policy, but: &[&str]| -> Vec<String> {
        let names = |a: &policy::Allow| but.contains(&&*a.from) || but.contains(&&*a.to);
        let kept = p.allow.iter().filter(|a| !names(a));
        kept.map(|a| format!("{a:?}")).collect()
    };
    assert_eq!(allows(&policy, &["line"]), allows(&on_chip, &gone));
    let of_the_line = policy
        .allow
        .iter()
        .filter(|a| a.to == "line" || a.from == "line");
    let of_the_line: Vec<String> = of_the_line.map(|a| format!("{a:?}")).collect();
    assert_eq!(
        of_the_line,
        ["Allow { from: \"guard\", to: \"line\", auth: [Read, Write] }"]
    );

    let (spec, layout) = brain_on_a_line(&image(), &Sizes::new(false), &STAR64).unwrap();
    assert_eq!(policy::check(&spec, &policy, &star64()), Ok(()));
    let (chip, chip_layout) =
        brain(&image(), &Sizes::new(false), &STAR64, BrainApp::Honest).unwrap();
    let parts = &BRAIN_PARTS[..3];
    let maps = |spec: &InputSpec, part: &str| -> Vec<(u64, String, bool, bool)> {
        let maps = mappings_of(spec, &format!("{part}_vspace")).into_iter();
        maps.map(|(at, cap)| {
            let name = object(spec, cap.object).name.clone().unwrap();
            (at, name, cap.rights.write, cap.cached)
        })
        .collect()
    };
    for part in parts {
        let mut was = maps(&chip, part);
        if *part == "guard" {
            for (at, name, write, _) in &mut was {
                match name.as_str() {
                    "said" => *name = "guard_said".into(),
                    "answer" => (*name, *write) = ("guard_answer".into(), true),
                    _ => assert_ne!(*at, layout.line, "nothing was there"),
                }
            }
            was.push((layout.line, "line".into(), true, false));
            was.sort();
        }
        assert_eq!(maps(&spec, part), was, "{part}");
    }
    let named_so = |name: &str| spec.objects.iter().any(|o| o.name.as_deref() == Some(name));
    assert!(named_so("guard_vspace") && !named_so("table_vspace"));
    let table = |o: &NamedObject<Data>| {
        let name = o.name.as_deref().unwrap_or_default();
        name.starts_with("table") || ["said", "answer"].contains(&name)
    };
    assert!(chip.objects.iter().any(table) && !spec.objects.iter().any(table));
    let at = |name: &str| named(&spec, name).paddr().map(|at| at.0);
    assert_eq!(
        [at("uart"), at("line"), at("clock")],
        [Some(0x1000_0000), Some(0x1001_0000), Some(0x1305_0000)]
    );
    for (n, part) in (0..).zip(parts) {
        assert_eq!(at(&format!("{part}_diary")), Some(STAR64.a_page + n * PAGE));
    }

    // Each is told of what it has, and the guard that it is one with a line.
    let [panel, guard, app, _] = chip_layout.pages;
    let clocks = [chip_layout.clocks[0], chip_layout.clocks[1]];
    assert_eq!(layout.pages, [panel, guard, app, 0]);
    assert_eq!(layout.clocks, [clocks[0], clocks[1], 0, 0]);
    assert_eq!((layout.uart, layout.line), (chip_layout.uart, layout.uart));
    assert_eq!((chip_layout.line, layout.attempts.len()), (0, 0));
    let told = |part: &str| {
        let Object::Tcb(tcb) = named(&spec, &format!("{part}_tcb_main")) else {
            panic!()
        };
        let args = [abi::ARG_ROLE, abi::ARG_UART, abi::ARG_PAGE, abi::ARG_CLOCK];
        args.map(|arg| tcb.extra.gprs[arg].0)
    };
    assert_eq!(told("panel"), [18, layout.uart, panel, clocks[0]]);
    assert_eq!(told("guard"), [23, layout.line, guard, clocks[1]]);
    assert_eq!(told("app"), [20, 0, app, 0]);
    assert_eq!(
        spec.domain_schedule,
        Some(vec![turn_of(1, 1), turn_of(2, 3), turn_of(3, 2)])
    );

    // Neither policy holds the other's description, nor the line's if the port is another's.
    let under = |spec, policy| policy::check(spec, policy, &star64()).unwrap_err();
    assert_eq!(under(&chip, &policy), "table_diary: in no label");
    assert_eq!(under(&spec, &on_chip), "line: in no label");
    let turned = |from: &str, to: &str| {
        assert_eq!(policy::BRAIN_LINE_STAR64.matches(from).count(), 1, "{from}");
        let policy = policy::load(&policy::BRAIN_LINE_STAR64.replace(from, to)).unwrap();
        policy::check(&spec, &policy, &star64()).unwrap_err()
    };
    let guard_s = "from = \"guard\"\nto = \"line\"\nauth = [\"Read\", \"Write\"]";
    assert_eq!(
        turned(guard_s, &guard_s.replace("guard", "app")),
        "{\"in the policy, used by nothing\": [(\"app\", Write, \"line\"), (\"app\", Read, \"line\")], \
         \"not in the policy\": [(\"guard\", Write, \"line\"), (\"guard\", Read, \"line\")]}"
    );
    assert_eq!(
        turned("/soc/serial@10010000", "/soc/clock-controller"),
        "line: at 0x10010000..0x10011000, outside RAM and the devices line names"
    );
    // `runs` is the least there is to be, and `waits` the most.
    assert_eq!(
        turned("runs = 3\nwaits = 3", "runs = 4\nwaits = 3"),
        "guard's domain runs 3 ticks a round, and is to run 4"
    );
    assert_eq!(
        turned("runs = 3\nwaits = 3", "runs = 3\nwaits = 2"),
        "guard's domain waits 3 ticks between two turns, and is to wait 2 at the most"
    );
    let one_port = policy::BRAIN_LINE_STAR64.replace("serial@10010000", "serial@10000000");
    assert_eq!(
        policy::load(&one_port).map(|_| ()),
        Err("device /soc/serial@10000000: named by serial and by line: once, by one label".into())
    );
}

/// The app that is taken over, and the threads that try what it is not allowed, are given what the
/// app is and no more: the policy is the same one. In the control its partition can write the page
/// the guard speaks to the machine by, and the policy refuses it that by name.
#[test]
fn the_brain_s_takeover_keeps_to_its_policy_and_the_control_does_not() {
    let (honest, layout) = brain_spec(BrainApp::Honest);
    let (taken, taken_layout) = brain_spec(BrainApp::Taken);
    let (reached, reached_layout) = brain_spec(BrainApp::Reaches);
    let (policy, control) = (
        policy::load(policy::BRAIN).unwrap(),
        policy::load(policy::BRAIN_REACHED).unwrap(),
    );
    assert_eq!(policy::check(&honest, &policy, &qemu()), Ok(()));
    assert_eq!(policy::check(&taken, &policy, &qemu()), Ok(()));
    assert_eq!(policy::check(&reached, &control, &qemu()), Ok(()));
    let edges = "[(\"app\", Write, \"said\"), (\"app\", Read, \"said\")]";
    assert_eq!(
        policy::check(&reached, &policy, &qemu()),
        Err(format!("{{\"not in the policy\": {edges}}}"))
    );
    assert_eq!(
        policy::check(&taken, &control, &qemu()),
        Err(format!("{{\"in the policy, used by nothing\": {edges}}}"))
    );

    // Each other part is as it was, and so is all that the app's partition shares.
    for spec in [&taken, &reached] {
        for part in ["panel", "guard", "table"] {
            let maps = |spec: &InputSpec| -> Vec<(u64, Option<String>, bool)> {
                mappings_of(spec, &format!("{part}_vspace"))
                    .into_iter()
                    .map(|(at, cap)| {
                        let name = object(spec, cap.object).name.clone();
                        (at, name, cap.rights.write)
                    })
                    .collect()
            };
            assert_eq!(maps(spec), maps(&honest), "{part}");
        }
        for (name, ..) in BRAIN_SHARED {
            let name = if name == "person" { "person_10" } else { name };
            let mut by = mapped_by(spec, name);
            if name == "said" && std::ptr::eq(spec, &reached) {
                assert!(by.contains(&("app", true)));
                by.retain(|(part, _)| *part != "app");
            }
            assert_eq!(by, mapped_by(&honest, name), "{name}");
        }
    }
    assert!(layout.attempts.is_empty() && reached_layout.attempts.is_empty());

    // Where each of the four tries, and that nothing is there but the page it can only read.
    let app = mappings_of(&taken, "app_vspace");
    let look = &app[&taken_layout.pages[2]];
    assert_eq!(
        (look.object, look.rights.write),
        (id_of(&taken, "look"), false)
    );
    let tries = [
        (
            "write_look",
            abi::ROLE_TAKEOVER_STORE,
            taken_layout.pages[2],
        ),
        ("read_port", abi::ROLE_TAKEOVER_LOAD, taken_layout.uart),
        (
            "read_clock_window",
            abi::ROLE_TAKEOVER_LOAD,
            0xffff_ffc0_0010_1000,
        ),
        ("time", abi::ROLE_TAKEOVER_TIME, 0),
    ];
    assert!(tries[1..].iter().all(|(_, _, at)| !app.contains_key(at)));
    let mut last = 101;
    for ((name, role, at), attempt) in tries.into_iter().zip(&taken_layout.attempts) {
        let tcb = format!("app_tcb_{name}");
        let Object::Tcb(thread) = named(&taken, &tcb) else {
            panic!()
        };
        assert_eq!(attempt, &Attempt { tcb, role, at });
        let x = &thread.extra;
        assert_eq!(
            (x.gprs[abi::ARG_ROLE].0, x.gprs[abi::ARG_PAGE].0),
            (role, at)
        );
        assert_eq!((x.domain, x.max_prio), (Some(3), 0));
        assert!(x.prio < last, "{name}");
        last = x.prio;
    }
    assert_eq!(taken_layout.attempts.len(), 4);
    for (spec, layout) in [(&taken, &taken_layout), (&reached, &reached_layout)] {
        let Object::Tcb(thread) = named(spec, "app_tcb_main") else {
            panic!()
        };
        let gprs = &thread.extra.gprs;
        assert_eq!(gprs[abi::ARG_ROLE].0, abi::ROLE_APP_TAKEN);
        assert_eq!(gprs[abi::ARG_PAGE].0, layout.pages[2]);
        let said = gprs[abi::ARG_REACHED].0;
        if std::ptr::eq(spec, &reached) {
            let app = mappings_of(spec, "app_vspace");
            assert_eq!(app[&said].object, id_of(spec, "said"));
            assert!(app[&said].rights.write);
        } else {
            assert_eq!((said, thread.extra.prio < last), (0, true));
        }
    }
}

/// The control's policy is the brain's and one allowance more. What the policy can't say is there
/// to be seen: by it, what the app does may change the table, through the guard, which reads what
/// the app asks.
#[test]
fn the_control_s_policy_is_the_brain_s_and_the_guard_s_page_for_the_app() {
    let (policy, control) = (
        policy::load(policy::BRAIN).unwrap(),
        policy::load(policy::BRAIN_REACHED).unwrap(),
    );
    let labels = |policy: &policy::Policy| format!("{:?}", policy.label);
    assert_eq!(labels(&policy), labels(&control));
    let allows = |policy: &policy::Policy| -> Vec<String> {
        policy.allow.iter().map(|a| format!("{a:?}")).collect()
    };
    let (mut ours, theirs) = (allows(&policy), allows(&control));
    ours.push("Allow { from: \"app\", to: \"said\", auth: [Read, Write] }".into());
    assert_eq!(ours, theirs);

    let changed = policy::changes(&policy, "app").unwrap();
    assert!(changed.contains("table") && changed.contains("serial"));
    // Only by way of the guard, and of the panel.
    let to = |from: &str| -> BTreeSet<&str> {
        let writes = policy.allow.iter().filter(|a| a.from == from);
        let writes = writes.filter(|a| a.auth.contains(&policy::Auth::Write));
        writes.map(|a| a.to.as_str()).collect()
    };
    assert_eq!(to("app"), BTreeSet::from(["ask", "canvas"]));
    for page in ["ask", "canvas"] {
        let readers = policy
            .allow
            .iter()
            .filter(|a| a.to == page && a.from != "app");
        let readers: Vec<_> = readers.map(|a| a.from.as_str()).collect();
        assert_eq!(readers, [if page == "ask" { "guard" } else { "panel" }]);
    }
}

/// The description for the trial of what fails on the brain's side is the line's, but for the role
/// that its panel and its guard are told: the two in which they stand still on purpose when that
/// trial has them do so. The line's policy holds it as it holds the line's own, and no other
/// description of the brain gives either role.
#[test]
fn the_brain_whose_parts_stand_still_is_the_line_s_but_for_two_roles() {
    let policy = policy::load(policy::BRAIN_LINE_STAR64).unwrap();
    let sizes = Sizes::new(false);
    let (line, line_layout) = brain_on_a_line(&image(), &sizes, &STAR64).unwrap();
    let (spec, layout) = brain_on_a_line_stands(&image(), &sizes, &STAR64).unwrap();
    assert_eq!(policy::check(&spec, &policy, &star64()), Ok(()));
    assert_eq!(format!("{layout:?}"), format!("{line_layout:?}"));
    let told = |spec: &InputSpec, part: &str| {
        let Object::Tcb(tcb) = named(spec, &format!("{part}_tcb_main")) else {
            panic!()
        };
        tcb.extra.gprs[abi::ARG_ROLE].0
    };
    let parts = ["panel", "guard", "app"];
    assert_eq!(parts.map(|part| told(&line, part)), [18, 23, 20]);
    assert_eq!(parts.map(|part| told(&spec, part)), [24, 25, 20]);
    assert_eq!(
        [abi::ROLE_PANEL_STANDS, abi::ROLE_LINE_GUARD_STANDS],
        [24, 25]
    );
    // Nothing else differs: the same objects by name, in their order, and the same schedule.
    let names = |spec: &InputSpec| -> Vec<Option<String>> {
        spec.objects.iter().map(|o| o.name.clone()).collect()
    };
    assert_eq!(names(&spec), names(&line));
    assert_eq!(spec.domain_schedule, line.domain_schedule);
    // And with the line's two roles put back it is the line's description, word for word.
    let mut as_line = spec.clone();
    for object in &mut as_line.objects {
        let name = object.name.clone().unwrap_or_default();
        let part = parts.iter().find(|part| name == format!("{part}_tcb_main"));
        if let (Object::Tcb(tcb), Some(part)) = (&mut object.object, part) {
            tcb.extra.gprs[abi::ARG_ROLE].0 = told(&line, part);
        }
    }
    assert!(format!("{as_line:?}") == format!("{line:?}"));
    assert!(format!("{spec:?}") != format!("{line:?}"));
    // The brain with its table on the chip gives neither role, whatever its app is.
    for app in [BrainApp::Honest, BrainApp::Taken, BrainApp::Reaches] {
        for platform in [&VIRT, &STAR64] {
            let Ok((chip, _)) = brain(&image(), &sizes, platform, app) else {
                continue;
            };
            let roles: Vec<u64> = chip
                .objects
                .iter()
                .filter_map(|o| match &o.object {
                    Object::Tcb(tcb) => Some(tcb.extra.gprs[abi::ARG_ROLE].0),
                    _ => None,
                })
                .collect();
            assert!(!roles.is_empty() && !roles.iter().any(|role| [24, 25].contains(role)));
        }
    }
}

/// The brain whose guard feeds the chip's watchdog is the board's, but that its guard maps the
/// watchdog's first page besides, to be read and written, after the pages of the person and
/// before its clock, and is told the role in which it feeds it. No other part maps that page. Its
/// policy is the board's, and after it the page's label and the guard's leave to read and write
/// it; neither policy holds the other's description. No other description of the brain gives that
/// role, or has that page.
#[test]
fn the_watched_brain_is_the_board_s_with_the_watchdog_s_page_for_the_guard_alone() {
    let policy = policy::load(policy::BRAIN_WATCHED_STAR64).unwrap();
    let on_chip = policy::load(policy::BRAIN_STAR64).unwrap();
    let shown = |p: &policy::Policy| {
        let labels: Vec<String> = p.label.iter().map(|l| format!("{l:?}")).collect();
        let allows: Vec<String> = p.allow.iter().map(|a| format!("{a:?}")).collect();
        (labels, allows)
    };
    let ((mut labels, mut allows), chip_s) = (shown(&policy), shown(&on_chip));
    let added = (
        labels.split_off(chip_s.0.len()),
        allows.split_off(chip_s.1.len()),
    );
    assert_eq!((&labels, &allows), (&chip_s.0, &chip_s.1));
    let clock = labels
        .iter()
        .find(|label| label.contains("name: \"clock\""));
    let watchdog = clock
        .unwrap()
        .replace("\"clock\"", "\"watchdog\"")
        .replace("/soc/timer@13050000", "/soc/wdog@13070000");
    assert_eq!(added.0, [watchdog]);
    assert_eq!(
        added.1,
        ["Allow { from: \"guard\", to: \"watchdog\", auth: [Read, Write] }"]
    );

    let sizes = Sizes::new(false);
    let (spec, layout) = brain_watched(&image(), &sizes, &STAR64).unwrap();
    let (chip, chip_layout) = brain(&image(), &sizes, &STAR64, BrainApp::Honest).unwrap();
    assert_eq!(policy::check(&spec, &policy, &star64()), Ok(()));
    assert_eq!(mapped_by(&spec, "watchdog"), [("guard", true)]);
    let at = |spec: &InputSpec, name: &str| named(spec, name).paddr().map(|at| at.0);
    assert_eq!(at(&spec, "watchdog"), Some(0x1307_0000));
    assert_eq!(at(&spec, "clock"), at(&chip, "clock"));

    // Each part maps what the board's maps, where the board's maps it. The guard maps the
    // watchdog's page besides, where the board's guard has its clock, which is the place its
    // program looks for it at, and its clock at the next place.
    let maps = |spec: &InputSpec, part: &str| -> Vec<(u64, String, bool, bool)> {
        let maps = mappings_of(spec, &format!("{part}_vspace")).into_iter();
        maps.map(|(at, cap)| {
            let name = object(spec, cap.object).name.clone().unwrap();
            (at, name, cap.rights.write, cap.cached)
        })
        .collect()
    };
    let [panel, guard, app, table] = chip_layout.pages;
    let place = guard + 18 * 2 * PAGE;
    assert_eq!(
        (abi::guard::WATCHDOG, abi::CHANNEL_STRIDE, place),
        (18, 2 * PAGE, chip_layout.clocks[1])
    );
    for part in BRAIN_PARTS {
        let mut was = maps(&chip, part);
        if part == "guard" {
            let last = was.pop().unwrap();
            assert_eq!(last, (place, "clock".into(), true, false));
            was.push((place, "watchdog".into(), true, false));
            was.push((place + 2 * PAGE, "clock".into(), true, false));
        }
        assert_eq!(maps(&spec, part), was, "{part}");
    }
    assert_eq!(layout.pages, [panel, guard, app, table]);
    let clocks = chip_layout.clocks;
    assert_eq!(
        layout.clocks,
        [clocks[0], place + 2 * PAGE, clocks[2], clocks[3]]
    );
    assert_eq!((layout.uart, layout.line), (chip_layout.uart, 0));

    // The guard is told that it is the one that feeds the watchdog, and no other part is told
    // anything new.
    let told = |spec: &InputSpec, part: &str| {
        let Object::Tcb(tcb) = named(spec, &format!("{part}_tcb_main")) else {
            panic!()
        };
        let args = [abi::ARG_ROLE, abi::ARG_UART, abi::ARG_PAGE, abi::ARG_CLOCK];
        args.map(|arg| tcb.extra.gprs[arg].0)
    };
    assert_eq!(abi::ROLE_GUARD_WATCHED, 26);
    assert_eq!(told(&spec, "guard"), [26, 0, guard, place + 2 * PAGE]);
    assert_eq!(told(&chip, "guard"), [19, 0, guard, place]);
    for part in ["panel", "app", "table"] {
        assert_eq!(told(&spec, part), told(&chip, part), "{part}");
    }
    assert_eq!(spec.domain_schedule, chip.domain_schedule);
    // Nothing else is new: the same objects by name, in their order, but the page.
    let names = |spec: &InputSpec| -> Vec<Option<String>> {
        let names = spec.objects.iter().map(|o| o.name.clone());
        names
            .filter(|name| name.as_deref() != Some("watchdog"))
            .collect()
    };
    assert_eq!(names(&spec), names(&chip));
    assert_eq!(spec.objects.len(), chip.objects.len() + 1);

    // Neither policy holds the other's description, nor this one's with the page another part's,
    // or at another device.
    let under = |spec, policy| policy::check(spec, policy, &star64()).unwrap_err();
    assert_eq!(under(&chip, &policy), "watchdog: watchdog names no object");
    assert_eq!(under(&spec, &on_chip), "watchdog: in no label");
    let turned = |from: &str, to: &str| {
        assert_eq!(
            policy::BRAIN_WATCHED_STAR64.matches(from).count(),
            1,
            "{from}"
        );
        let policy = policy::load(&policy::BRAIN_WATCHED_STAR64.replace(from, to)).unwrap();
        policy::check(&spec, &policy, &star64()).unwrap_err()
    };
    let guard_s = "from = \"guard\"\nto = \"watchdog\"\nauth = [\"Read\", \"Write\"]";
    assert_eq!(
        turned(guard_s, &guard_s.replace("guard", "app")),
        "{\"in the policy, used by nothing\": [(\"app\", Write, \"watchdog\"), \
         (\"app\", Read, \"watchdog\")], \"not in the policy\": [(\"guard\", Write, \
         \"watchdog\"), (\"guard\", Read, \"watchdog\")]}"
    );
    assert_eq!(
        turned(guard_s, &guard_s.replace(", \"Write\"", "")),
        "{\"not in the policy\": [(\"guard\", Write, \"watchdog\")]}"
    );
    assert_eq!(
        turned("/soc/wdog@13070000", "/soc/clock-controller"),
        "watchdog: at 0x13070000..0x13071000, outside RAM and the devices watchdog names"
    );

    // No other description of the brain gives the role, or has the page: not the board's or
    // QEMU's, whatever its app, neither of the line's, and not the one whose table part sets the
    // pulses.
    let mut others = other_brains(&sizes);
    others.push(brain_pulsed(&image(), &sizes, &STAR64).unwrap().0);
    assert!(others.len() >= 7);
    for other in &others {
        let roles = roles_of(other);
        assert!(!roles.is_empty() && !roles.contains(&26));
        let named_so = |o: &NamedObject<Data>| o.name.as_deref() == Some("watchdog");
        assert!(!other.objects.iter().any(named_so));
    }
}

/// The brain's descriptions but the two in which a part holds a block of the chip's: the board's
/// and QEMU's, whatever its app, and both of the line's.
fn other_brains(sizes: &Sizes) -> Vec<InputSpec> {
    let mut others = vec![
        brain_on_a_line(&image(), sizes, &STAR64).unwrap().0,
        brain_on_a_line_stands(&image(), sizes, &STAR64).unwrap().0,
    ];
    for app in [BrainApp::Honest, BrainApp::Taken, BrainApp::Reaches] {
        for platform in [&VIRT, &STAR64] {
            others.extend(brain(&image(), sizes, platform, app).map(|(spec, _)| spec));
        }
    }
    others
}

/// The role that each thread of a description is told.
fn roles_of(spec: &InputSpec) -> Vec<u64> {
    let roles = spec.objects.iter().filter_map(|o| match &o.object {
        Object::Tcb(tcb) => Some(tcb.extra.gprs[abi::ARG_ROLE].0),
        _ => None,
    });
    roles.collect()
}

/// The brain whose table part sets the chip's pulses is the board's brain, but for one page and
/// one role: the table part maps the first page of the chip's pulse block, to be written, where
/// the board's has its clock, and its clock one place on; it is told that it is the one that sets
/// the pulses; and its policy is the board's with that page added, for the table part alone.
/// Every other part maps what it maps on the board, where it maps it there, and is told the same.
/// Neither policy holds the other's description. No other description of the brain gives that
/// role, or has that page.
#[test]
fn the_pulsed_brain_is_the_board_s_with_the_pulse_block_s_page_for_the_table_part_alone() {
    let policy = policy::load(policy::BRAIN_PULSED_STAR64).unwrap();
    let on_chip = policy::load(policy::BRAIN_STAR64).unwrap();
    let shown = |p: &policy::Policy| {
        let labels: Vec<String> = p.label.iter().map(|l| format!("{l:?}")).collect();
        let allows: Vec<String> = p.allow.iter().map(|a| format!("{a:?}")).collect();
        (labels, allows)
    };
    let ((mut labels, mut allows), chip_s) = (shown(&policy), shown(&on_chip));
    let added = (
        labels.split_off(chip_s.0.len()),
        allows.split_off(chip_s.1.len()),
    );
    assert_eq!((&labels, &allows), (&chip_s.0, &chip_s.1));
    let clock = labels
        .iter()
        .find(|label| label.contains("name: \"clock\""));
    let pulses = clock
        .unwrap()
        .replace("\"clock\"", "\"pulses\"")
        .replace("/soc/timer@13050000", "/soc/pwm@120d0000");
    assert_eq!(added.0, [pulses]);
    assert_eq!(
        added.1,
        ["Allow { from: \"table\", to: \"pulses\", auth: [Read, Write] }"]
    );

    let sizes = Sizes::new(false);
    let (spec, layout) = brain_pulsed(&image(), &sizes, &STAR64).unwrap();
    let (chip, chip_layout) = brain(&image(), &sizes, &STAR64, BrainApp::Honest).unwrap();
    assert_eq!(policy::check(&spec, &policy, &star64()), Ok(()));
    assert_eq!(mapped_by(&spec, "pulses"), [("table", true)]);
    let at = |spec: &InputSpec, name: &str| named(spec, name).paddr().map(|at| at.0);
    assert_eq!(at(&spec, "pulses"), Some(0x120d_0000));
    assert_eq!(at(&spec, "clock"), at(&chip, "clock"));

    let maps = |spec: &InputSpec, part: &str| -> Vec<(u64, String, bool, bool)> {
        let maps = mappings_of(spec, &format!("{part}_vspace")).into_iter();
        maps.map(|(at, cap)| {
            let name = object(spec, cap.object).name.clone().unwrap();
            (at, name, cap.rights.write, cap.cached)
        })
        .collect()
    };
    let [panel, guard, app, table] = chip_layout.pages;
    let place = table + 3 * 2 * PAGE;
    assert_eq!(
        (abi::table::PULSES, abi::CHANNEL_STRIDE, place),
        (3, 2 * PAGE, chip_layout.clocks[3])
    );
    for part in BRAIN_PARTS {
        let mut was = maps(&chip, part);
        if part == "table" {
            let last = was.pop().unwrap();
            assert_eq!(last, (place, "clock".into(), false, false));
            was.push((place, "pulses".into(), true, false));
            was.push((place + 2 * PAGE, "clock".into(), false, false));
        }
        assert_eq!(maps(&spec, part), was, "{part}");
    }
    assert_eq!(layout.pages, [panel, guard, app, table]);
    let clocks = chip_layout.clocks;
    assert_eq!(
        layout.clocks,
        [clocks[0], clocks[1], clocks[2], place + 2 * PAGE]
    );
    assert_eq!((layout.uart, layout.line), (chip_layout.uart, 0));

    // The table part is told that it is the one that sets the pulses, and no other part is told
    // anything new.
    let told = |spec: &InputSpec, part: &str| {
        let Object::Tcb(tcb) = named(spec, &format!("{part}_tcb_main")) else {
            panic!()
        };
        let args = [abi::ARG_ROLE, abi::ARG_UART, abi::ARG_PAGE, abi::ARG_CLOCK];
        args.map(|arg| tcb.extra.gprs[arg].0)
    };
    assert_eq!(abi::ROLE_TABLE_PULSES, 27);
    assert_eq!(told(&spec, "table"), [27, 0, table, place + 2 * PAGE]);
    assert_eq!(told(&chip, "table"), [21, 0, table, place]);
    for part in ["panel", "guard", "app"] {
        assert_eq!(told(&spec, part), told(&chip, part), "{part}");
    }
    assert_eq!(spec.domain_schedule, chip.domain_schedule);
    // Nothing else is new: the same objects by name, in their order, but the page.
    let names = |spec: &InputSpec| -> Vec<Option<String>> {
        let names = spec.objects.iter().map(|o| o.name.clone());
        names
            .filter(|name| name.as_deref() != Some("pulses"))
            .collect()
    };
    assert_eq!(names(&spec), names(&chip));
    assert_eq!(spec.objects.len(), chip.objects.len() + 1);

    // Neither policy holds the other's description, nor this one's with the page another part's,
    // only to be read, or at another device.
    let under = |spec, policy| policy::check(spec, policy, &star64()).unwrap_err();
    assert_eq!(under(&chip, &policy), "pulses: pulses names no object");
    assert_eq!(under(&spec, &on_chip), "pulses: in no label");
    let turned = |from: &str, to: &str| {
        assert_eq!(
            policy::BRAIN_PULSED_STAR64.matches(from).count(),
            1,
            "{from}"
        );
        let policy = policy::load(&policy::BRAIN_PULSED_STAR64.replace(from, to)).unwrap();
        policy::check(&spec, &policy, &star64()).unwrap_err()
    };
    let table_s = "from = \"table\"\nto = \"pulses\"\nauth = [\"Read\", \"Write\"]";
    assert_eq!(
        turned(table_s, &table_s.replace("table", "app")),
        "{\"in the policy, used by nothing\": [(\"app\", Write, \"pulses\"), \
         (\"app\", Read, \"pulses\")], \"not in the policy\": [(\"table\", Write, \
         \"pulses\"), (\"table\", Read, \"pulses\")]}"
    );
    assert_eq!(
        turned(table_s, &table_s.replace(", \"Write\"", "")),
        "{\"not in the policy\": [(\"table\", Write, \"pulses\")]}"
    );
    assert_eq!(
        turned("/soc/pwm@120d0000", "/soc/clock-controller"),
        "pulses: at 0x120d0000..0x120d1000, outside RAM and the devices pulses names"
    );

    // No other description of the brain gives the role, or has the page: not the board's or
    // QEMU's, whatever its app, neither of the line's, and not the one whose guard feeds the
    // watchdog.
    let mut others = other_brains(&sizes);
    others.push(brain_watched(&image(), &sizes, &STAR64).unwrap().0);
    assert!(others.len() >= 7);
    for other in &others {
        let roles = roles_of(other);
        assert!(!roles.is_empty() && !roles.contains(&27));
        let named_so = |o: &NamedObject<Data>| o.name.as_deref() == Some("pulses");
        assert!(!other.objects.iter().any(named_so));
    }
}
