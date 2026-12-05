use std::collections::BTreeSet;

use sel4_capdl_initializer_types::UntypedCover;

use super::*;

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
    policy::check(&spec().0, &step0_policy()).unwrap();
}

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
        slot: CapSlot(1),
        cap: Cap::Tcb(cap::Tcb {
            object: ObjectId(uart.try_into().unwrap()),
        }),
    });
    // A thread capability to the serial port's page names an object of another kind.
    refused(policy::check(&more, &policy), "another kind");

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
    refused(policy::check(&wrong_kind, &policy), "another kind");
    // An interrupt's object, of either kind, holding a capability.
    let mut irq = spec.clone();
    irq.objects.push(NamedObject {
        name: Some("cnode_irq".into()),
        object: Object::Irq(obj::Irq { slots: Vec::new() }),
    });
    refused(policy::check(&irq, &policy), "no case written for its kind");

    refused(
        policy::check(
            &spec,
            &edited("auth = [\"Read\", \"Write\"]", "auth = [\"Read\"]"),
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
        ),
        "used by nothing",
    );
    refused(
        policy::check(&spec, &edited("objects = [\"uart\"]", "objects = []")),
        "uart: in no label",
    );
    refused(
        policy::check(
            &spec,
            &edited("    \"vspace\",\n", "    \"vspace\",\n    \"uart\",\n"),
        ),
        "uart: in step0 and in serial",
    );
    refused(
        policy::check(
            &spec,
            &edited("    \"vspace\",\n", "    \"vspace\",\n    \"nothing_*\",\n"),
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
    // Step 0's policy with the serial port's page in the partition's label: one label.
    let one = policy::load(
        &policy::STEP0
            .split("# The serial port's page.")
            .next()
            .unwrap()
            .replace("    \"vspace\",\n", "    \"vspace\",\n    \"uart\",\n"),
    )
    .unwrap();
    policy::check(&spec, &one).unwrap();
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
            policy::check(&domain, &policy),
            "{\"not in the policy\": [(\"step0\", Control, \"initializer\"), (\"step0\", Control, \"serial\")]}",
        );
        refused(
            policy::check(&domain, &one),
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
        policy::check(&covering, &policy),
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
        policy::check(&nested, &policy),
        "(\"step0\", Control, \"serial\")",
    );
    let allowing = edited(
        "auth = [\"Read\", \"Write\"]",
        "auth = [\"Control\", \"Read\", \"Write\"]",
    );
    refused(policy::check(&covering, &allowing), "controls only itself");
    let not_covering = with_cap(
        &spec,
        untyped,
        "cnode_untyped",
        false,
        "cnode_probe",
        CapSlot(2),
        untyped_cap,
    );
    policy::check(&not_covering, &policy).unwrap();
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
        policy::check(&unheld, &policy),
        "fault_endpoint: no CNode holds it",
    );
    let mut notification = spec.clone();
    notification.objects.push(NamedObject {
        name: Some("cnode_notification".into()),
        object: Object::Notification,
    });
    refused(
        policy::check(&notification, &policy),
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
            policy::check(&probe_in(domain), &policy),
            Err(says.to_string())
        );
    }
    assert_eq!(
        policy::check(&probe_with(Some(2), false), &policy),
        Err("tcb_probe: in domain 2, not step0's, 1".to_string())
    );

    // A label that holds a thread and names no domain; one that names a domain and holds none.
    assert_eq!(
        policy::check(&spec, &edited("domain = 1\n", "")),
        Err("tcb_fault_handler: its label, step0, names no domain".to_string())
    );
    assert_eq!(
        policy::check(&spec, &edited(serial, &format!("{serial}\ndomain = 2"))),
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
    policy::check(&with(Some(vec![turn(1), turn(3)]), Some(0)), &policy).unwrap();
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
        assert_eq!(policy::check(&spec, &policy), Err(says.to_string()));
    }
    let mut shifted = spec.clone();
    shifted.domain_idx_shift = Some(Word(0));
    assert_eq!(
        policy::check(&shifted, &policy),
        Err("a shifted domain schedule: no case written for it".to_string())
    );
}

fn step1_spec() -> (InputSpec, Step1Layout) {
    step1(&image(), &Sizes::new(false)).unwrap()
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
    assert_eq!(fixed, [UART_PADDR, STEP1_A_PAGE_PADDR, STEP1_A_STACK_PADDR]);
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
            (layout.a.stack_bottom, STEP1_A_STACK_PADDR),
            (layout.a.ipc_buffer, STEP1_A_PAGE_PADDR)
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
    assert_eq!(ram_window.page, KERNEL_WINDOW + STEP1_A_PAGE_PADDR);
    assert_eq!(
        ram_image_window.page,
        KERNEL_IMAGE_WINDOW + (STEP1_A_PAGE_PADDR - KERNEL_IMAGE_GIB)
    );
    assert_eq!(stack_window.page, KERNEL_WINDOW + STEP1_A_STACK_PADDR);
    // The window onto memory maps the kernel's image's gigabyte through the image window's table,
    // and every other gigabyte in a leaf of its own (`KERNEL_WINDOW`'s doc).
    let gib = |paddr: u64| paddr >> 30;
    assert_eq!(gib(ram_window.page - KERNEL_WINDOW), gib(KERNEL_IMAGE_GIB));
    assert_ne!(
        gib(stack_window.page - KERNEL_WINDOW),
        gib(KERNEL_IMAGE_GIB)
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
    assert_eq!(ipc.paddr, Some(Word(STEP1_A_PAGE_PADDR)));
    assert_eq!(
        a[&layout.a.ipc_buffer].object,
        id_of(&spec, "a_ipc_buffer_main"),
        "where b's third and fourth threads read is a's IPC buffer"
    );
    let Object::Frame(stack) = named(&spec, "a_stack_main_0") else {
        panic!()
    };
    assert_eq!(stack.paddr, Some(Word(STEP1_A_STACK_PADDR)));
    assert_eq!(
        a[&layout.a.stack_bottom].object,
        id_of(&spec, "a_stack_main_0"),
        "where b's fifth thread reads is a's stack's lowest page"
    );
}

/// A thread's a3 holds one page: a thread whose stack's lowest page is at a fixed address, which it
/// is told, to mark, can't also be told a page to try to read.
#[test]
fn a_thread_with_a_fixed_stack_is_told_no_page_to_read() {
    let mut b = Builder {
        objects: Vec::new(),
    };
    let both = Thread {
        name: "main",
        role: abi::ROLE_A,
        priority: STEP1_PRIORITY,
        caps: Vec::new(),
        fault_endpoint: 0,
        probe: KERNEL_WINDOW + UART_PADDR,
        counter: 0,
        ipc_paddr: None,
        stack_paddr: Some(STEP1_A_STACK_PADDR),
    };
    assert_eq!(
        partition(&mut b, "x_", &image(), vec![both], None, STEP1_A_DOMAIN).err(),
        Some("x_main: a fixed stack and a page to read, both in a3".to_string())
    );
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
/// address the check doesn't see, since it never reads addresses (`devices-named`), so the test
/// holds step 1's description to three objects at a fixed address: the port's, whose label is
/// serial, and a's IPC buffer and its stack's lowest page, in RAM, whose label is a.
#[test]
fn step1_keeps_to_its_policy_which_keeps_the_partitions_apart() {
    let (spec, layout) = step1_spec();
    let policy = step1_policy();
    policy::check(&spec, &policy).unwrap();
    let fixed: Vec<(&str, u64)> = spec
        .objects
        .iter()
        .filter_map(|o| Some((o.name.as_deref()?, o.object.paddr()?.0)))
        .collect();
    assert_eq!(
        fixed,
        [
            ("uart", UART_PADDR),
            ("a_ipc_buffer_main", STEP1_A_PAGE_PADDR),
            ("a_stack_main_0", STEP1_A_STACK_PADDR)
        ]
    );
    assert_eq!(policy::reach(&policy, "a"), BTreeSet::from(["a", "serial"]));
    assert_eq!(policy::reach(&policy, "b"), BTreeSet::from(["b"]));

    let port = mappings_of(&spec, "a_vspace")[&layout.uart].clone();
    let shared = mapped_in(&spec, "b_", layout.uart, port);
    assert_eq!(
        policy::check(&shared, &policy),
        Err(
            r#"{"not in the policy": [("b", Write, "serial"), ("b", Read, "serial")]}"#.to_string()
        )
    );
    let lets_b = policy::load(&format!(
        "{}\n[[allow]]\nfrom = \"b\"\nto = \"serial\"\nauth = [\"Read\", \"Write\"]\n",
        policy::STEP1
    ))
    .unwrap();
    policy::check(&shared, &lets_b).unwrap();
    assert_eq!(
        policy::reach(&lets_b, "a"),
        BTreeSet::from(["a", "b", "serial"])
    );

    let b_ipc = mappings_of(&spec, "b_vspace")[&layout.b[0].ipc_buffer].clone();
    let reaching = mapped_in(&spec, "a_", layout.uart + PAGE, b_ipc);
    assert_eq!(
        policy::check(&reaching, &policy),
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
