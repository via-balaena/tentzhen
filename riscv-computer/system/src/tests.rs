use super::*;

/// An image laid out as rust-lld lays out the partition: text, then read-only data, then data and
/// bss, each starting on a page of its own.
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

#[test]
fn the_probe_can_only_send_to_the_fault_endpoint_and_the_handler_only_receive() {
    let (spec, _) = spec();
    let endpoint_cap = |cnode: &str| {
        let Object::CNode(c) = named(&spec, cnode) else {
            panic!()
        };
        assert_eq!(c.slots.len(), 1, "{cnode} holds one capability");
        assert_eq!(u64::from(c.slots[0].slot.0), abi::FAULT_ENDPOINT_SLOT);
        let Cap::Endpoint(e) = &c.slots[0].cap else {
            panic!()
        };
        e.clone()
    };
    let probe = endpoint_cap("cnode_probe");
    let handler = endpoint_cap("cnode_fault_handler");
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
    let mut at = |vaddr: u64| b.page_tables(&BTreeMap::from([(vaddr, frame.clone())]));
    assert!(at(USER_TOP - PAGE).is_ok(), "the last page seL4 maps");
    assert!(at(USER_TOP).is_err(), "seL4 maps nothing from USER_TOP");
    assert!(at(PAGE + 8).is_err(), "not on a page");
}
