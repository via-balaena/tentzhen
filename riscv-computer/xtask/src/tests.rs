use super::*;

mod adapter;
mod joined;
mod line;
mod pin;
mod ports;
mod pulsed;
mod pulses;
mod stands;
mod stop;
mod trial;
mod usage;
mod watched;
mod wires;

/// Step 0's test (`docs/riscv-computer.md`, "The steps"): seL4 with the verified configuration's
/// options and the fast path off boots on QEMU, rust-sel4's capDL initializer starts the partition,
/// the partition prints through its own serial driver, and its floating-point instruction faults.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn step0_boots_and_the_fp_probe_is_stopped() {
    let lines = build_and_boot(Kernel::Verified, System::Step0).unwrap();
    assert!(
        lines.iter().any(|l| l.starts_with("OpenSBI")),
        "QEMU's firmware printed nothing"
    );
}

/// The probe's control: on a kernel with the FPU the same instruction runs, so the probe can tell
/// the two apart.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn the_fp_probe_runs_on_a_kernel_with_an_fpu() {
    build_and_boot(Kernel::WithFpu, System::Step0).unwrap();
}

/// On a debug kernel, the initializer counts the endpoint and notification capabilities in its
/// CNode before our change deletes them and after: the first count shows the sweep sees an
/// endpoint. Step 0 has no notification, so that a notification's tag is counted is read
/// (`structures.bf`), not seen. Last, it logs that it starts the domain schedule, which doesn't run
/// its domain, and then the partition runs; it never logs that it is done, up to a second after
/// the partition's last line ([`boot`]).
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn the_initializer_drops_its_ipc_capabilities_and_runs_no_more_once_it_starts_the_schedule() {
    build_and_boot(Kernel::Debug, System::Step0).unwrap();
}

/// Step 1's test on the verified kernel: its system boots, and partition a, which holds the serial
/// port, says it is up through it. Partition b's program says it is up only through the kernel's
/// console, which this kernel doesn't have, so built for it, b's program has no such line to print;
/// the line is forbidden all the same, so a program that printed it here would fail. Each of b's
/// first five threads tries to read one of a's pages, and one whose read reached the port would say
/// so through it: that line is forbidden too, as are its counter threads' lines, which they print
/// only through the kernel's console. Nothing here shows that b runs, or that its reads were
/// stopped rather than never made, which only the debug kernel shows
/// ([`both_of_step1_s_partitions_run_and_b_s_reads_of_a_s_pages_are_stopped`]), nor anything of a
/// read that reached anything but the port, which prints nothing on this kernel.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn step1_boots_on_the_verified_kernel_and_partition_a_says_it_is_up() {
    build_and_boot(Kernel::Verified, System::Step1).unwrap();
}

/// Step 1's test on the debug kernel: the initializer starts the domain schedule and logs nothing
/// after, partition a says it is up through the serial port, and then partition b, in the next
/// domain, through the kernel's console. Then each of b's first five threads tries to read one of
/// a's pages: the port where a maps it and where the kernel's window onto memory maps it, a's IPC
/// buffer where that window and the window onto the kernel's image's gigabyte map it, and a's
/// stack's lowest page where the window onto memory maps it, in a leaf of its own
/// ([`System::markers`]); and the kernel reports each stopped by a fault on data at the address it
/// read, in its TCB's name ([`stopped`]). Then each of b's counter threads tries to read its
/// counter, and the kernel reports each refused, an illegal instruction ([`refused`]), `time`'s
/// too, as our change to the loader leaves `scounteren` ([`LOADER_MODULE`]). Each line is read
/// whole ([`check_lines`]), no other line may report a fault, and no thread may say a read
/// returned. After the run, each counter thread is to have stopped at its own read, as the
/// partition's image shows at the address the kernel reports
/// ([`System::counters_stopped_where_they_say`]). The debug kernel's console takes no
/// capability, so there b reaches the port through the console: the reads, not the console, are
/// what this test shows b kept from.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn both_of_step1_s_partitions_run_and_b_s_reads_of_a_s_pages_are_stopped() {
    build_and_boot(Kernel::Debug, System::Step1).unwrap();
}

/// Each kernel's whole generated configuration against the verified kernel's: they differ only in
/// options [`Kernel::expected`] lists, and there only where it expects them to, so the options it
/// doesn't list are the same for all three.
#[test]
#[ignore = "builds seL4 (tools in README.md): cargo test -p xtask -- --ignored"]
fn each_kernel_s_whole_configuration_differs_from_the_verified_one_only_where_the_check_expects() {
    let (env, _) = Env::new().unwrap();
    let config = |kernel| -> serde_json::Map<String, Value> {
        let built = build(&env, kernel, System::Step0).unwrap();
        let file = built
            .dir
            .join("kernel/libsel4/include/kernel/gen_config.json");
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
    };
    let verified = config(Kernel::Verified);
    for kernel in [Kernel::WithFpu, Kernel::Debug] {
        let other = config(kernel);
        let differ: BTreeSet<String> = verified
            .keys()
            .chain(other.keys())
            .filter(|k| verified.get(*k) != other.get(*k))
            .cloned()
            .collect();
        let expected: BTreeSet<String> = Kernel::Verified
            .expected(Machine::Virt)
            .into_iter()
            .zip(kernel.expected(Machine::Virt))
            .filter(|(a, b)| a != b)
            .map(|(a, _)| a.0.to_string())
            .collect();
        assert_eq!(differ, expected, "{}", kernel.name());
    }
}

/// The board's kernel against seL4's own build for the Star64, from its own configuration file:
/// their whole generated configurations differ in the fast path alone, and the RAM and
/// device memory they list are the same. That RAM is the first 4 GB of the board's, past the 2 MiB seL4 leaves
/// the firmware, but for 960 KiB the Star64's device tree reserves. With seL4's overlay for the
/// 8 GB Star64, the RAM check refuses the RAM seL4's build lists. And the policy check's reader
/// refuses the board's device tree, which step 1's system on the board waits on.
#[test]
#[ignore = "builds seL4 (tools in README.md): cargo test -p xtask -- --ignored"]
fn the_board_s_kernel_is_sel4_s_star64_build_but_for_the_fast_path() {
    let (env, _) = Env::new().unwrap();
    let ours = build_board(&env, Kernel::Verified, System::Step0).unwrap();
    let config = ours.join("kernel/libsel4/include/kernel/gen_config.json");
    let config: Value = serde_json::from_str(&read_text(&config).unwrap()).unwrap();
    let theirs = env.out.join("star64/sel4-s-own");
    let (_, own) = install_sel4(&env, STAR64_CONFIG, &[], &theirs).unwrap();
    let (config, own) = (config.as_object().unwrap(), own.as_object().unwrap());
    let differ: BTreeSet<&str> = config
        .keys()
        .chain(own.keys())
        .filter(|k| config.get(*k) != own.get(*k))
        .map(String::as_str)
        .collect();
    assert_eq!(differ, BTreeSet::from(["FASTPATH"]));
    assert_eq!(own["FASTPATH"], Value::Bool(true));

    let listed = regions(&ours).unwrap();
    assert_eq!(listed, regions(&theirs).unwrap());
    assert_eq!(
        listed.0,
        [0x4020_0000..0xc011_0000, 0xc020_0000..0x1_4000_0000]
    );

    let overlay = sel4_src(&env).join("src/plat/star64/overlay-star64-8gb.dts");
    let big = env.out.join("star64/8gb");
    let mut options = Kernel::Verified.cmake_options(Machine::Star64);
    options.push(format!("-DKernelCustomDTSOverlay={}", overlay.display()));
    install_sel4(&env, VERIFIED_INCLUDE, &options, &big).unwrap();
    let (memory, _) = regions(&big).unwrap();
    assert_eq!(memory.last().unwrap().end, 0x2_4000_0000);
    let e = check_board_ram(&memory).unwrap_err();
    assert!(e.contains("0x240000000"), "{e}");
}

/// Each step's system is built for the board: its description keeps to its policy on the Star64's
/// platform, whose serial port is where the description puts it, with no other device in its page;
/// and the image for U-Boot holds the loader's ELF, each segment's bytes at the address it is
/// linked at, where U-Boot can put it ([`uimage::check_place`]). A recording of the board's port is
/// held to what the system prints on QEMU ([`check_recording`]): one that ends at the loader's last
/// line is refused, as the board's first was. Nothing here runs on the board.
#[test]
#[ignore = "builds seL4 (tools in README.md): cargo test -p xtask -- --ignored"]
fn each_system_is_built_for_the_board_as_an_image_u_boot_can_place() {
    let (env, _) = Env::new().unwrap();
    let went_quiet = "Starting kernel ...\r\n\r\nseL4 kernel loader | INFO   Entering kernel\r\n";
    let step0 = "tentzhen-step0: fault handler waiting\r\ntentzhen-step0: fp probe start\r\n\
                 tentzhen-step0: fp probe stopped: illegal instruction (cause 2) at the probe's address\r\n";
    for (system, prints) in [
        (System::Step0, step0),
        (System::Step1, "tentzhen-step1: partition a up\r\n"),
    ] {
        let dir = build_board(&env, Kernel::Verified, system).unwrap();
        is_an_image_u_boot_can_place(&dir, &env.kernel_dir(Kernel::Verified, Machine::Star64));
        let check =
            |recording: &str| check_recording(&env, Kernel::Verified, system, recording.as_bytes());
        assert_eq!(check(&format!("{went_quiet}{prints}")), Ok(()));
        let e = check(went_quiet).unwrap_err();
        assert!(e.contains("never printed"), "{e}");
    }
}

/// The pump guard's stage 1 is built for the board, on both kernels, and its Takeover on both: each
/// description keeps to the guard's policy for the board, on the Star64's platform, whose timer
/// is where the description puts the pump side's clock; and each image is one U-Boot can place.
/// The Takeover's control is built for the board on the verified kernel, under its own policy
/// for the board, and refused on the debug kernel before anything is built. Nothing here runs
/// on the board.
#[test]
#[ignore = "builds seL4 (tools in README.md): cargo test -p xtask -- --ignored"]
fn the_guard_is_built_for_the_board_under_the_board_s_policy() {
    let (env, _) = Env::new().unwrap();
    for (kernel, system) in [
        (Kernel::Verified, System::Guard1),
        (Kernel::Debug, System::Guard1),
        (Kernel::Verified, System::Guard1Takeover),
        (Kernel::Debug, System::Guard1Takeover),
        (Kernel::Verified, System::Guard1Breached),
    ] {
        let dir = build_board(&env, kernel, system).unwrap();
        is_an_image_u_boot_can_place(&dir, &env.kernel_dir(kernel, Machine::Star64));
        let spec = fs::read_to_string(dir.join("spec.json")).unwrap();
        let spec: Value = serde_json::from_str(&spec).unwrap();
        let fixed: Vec<(&str, u64)> = spec["objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|o| {
                let at = o["object"]["Frame"]["paddr"].as_u64()?;
                Some((o["name"].as_str().unwrap(), at))
            })
            .collect();
        assert_eq!(
            fixed,
            [
                ("uart", tentzhen_system::UART_PADDR),
                ("clock", tentzhen_system::TIMER_PADDR)
            ],
            "{system:?} on {}",
            kernel.name()
        );
    }
    let not_built = System::Guard1Breached.dir(&env, Kernel::Debug, Machine::Star64);
    assert_eq!(
        build_board(&env, Kernel::Debug, System::Guard1Breached).unwrap_err(),
        "guard1-breached isn't run on the debug kernel"
    );
    assert!(!not_built.exists(), "{}", not_built.display());
}

/// The platform the policy check holds the board's descriptions to is read from seL4's build for
/// the Star64, the same for both kernels: its RAM, in the board's first 4 GB, in two parts; the
/// memory seL4 hands out as device memory, which leaves out the timer and the interrupt controller
/// it keeps; and, among the tree's nodes, the serial port, the chip's timer and its clock
/// controller, and the second serial port, each of their registers 64 KiB: what tentzhen-system's
/// tests of the guard's policy for the board rest on (their `star64`).
#[test]
#[ignore = "builds seL4 (tools in README.md): cargo test -p xtask -- --ignored"]
fn the_check_reads_the_board_s_platform_from_sel4_s_build() {
    let (env, _) = Env::new().unwrap();
    for kernel in [Kernel::Verified, Kernel::Debug] {
        build_board(&env, kernel, System::Step0).unwrap();
        let p = platform(&env.kernel_dir(kernel, Machine::Star64)).unwrap();
        assert_eq!(
            p.memory,
            [0x4020_0000..0xc011_0000, 0xc020_0000..0x1_4000_0000]
        );
        assert_eq!(
            p.devices,
            [
                0..0x200_0000,
                0x220_0000..0xc00_0000,
                0x1000_0000..0x4020_0000,
                0xc011_0000..0xc020_0000,
                0x1_4000_0000..0x80_0000_0000
            ]
        );
        for (path, at) in [
            ("/soc/serial@10000000", &[tentzhen_system::UART_PADDR][..]),
            ("/soc/serial@10010000", &[tentzhen_system::LINE_PADDR]),
            (
                "/soc/clock-controller",
                &[0x1302_0000, 0x1023_0000, 0x1700_0000],
            ),
            ("/soc/timer@13050000", &[tentzhen_system::TIMER_PADDR]),
        ] {
            let regs: Vec<Range<u64>> = at.iter().map(|&a| a..a + 0x1_0000).collect();
            assert_eq!(p.nodes[path], regs, "{path}");
        }
        // No other node's registers are in the timer's first page, the one the pump side maps, nor
        // in the second port's, which the brain's guard maps when it has a line.
        for (at, path) in [
            (tentzhen_system::TIMER_PADDR, "/soc/timer@13050000"),
            (tentzhen_system::LINE_PADDR, "/soc/serial@10010000"),
        ] {
            let in_page: Vec<&String> = p
                .nodes
                .iter()
                .filter(|(_, regs)| {
                    regs.iter()
                        .any(|r| r.start < at + tentzhen_system::PAGE && at < r.end)
                })
                .map(|(path, _)| path)
                .collect();
            assert_eq!(in_page, [path], "{}", kernel.name());
        }
    }
}

/// Holds the image in `dir`, for the board's kernel in `kernel_dir`, to what
/// `each_system_is_built_for_the_board_as_an_image_u_boot_can_place` says of it.
fn is_an_image_u_boot_can_place(dir: &Path, kernel_dir: &Path) {
    let p = platform(kernel_dir).unwrap();
    let port = tentzhen_system::UART_PADDR;
    assert_eq!(p.nodes["/soc/serial@10000000"], one(port..port + 0x1_0000));
    let in_page: Vec<&String> = p
        .nodes
        .iter()
        .filter(|(_, regs)| {
            regs.iter()
                .any(|r| r.start < port + tentzhen_system::PAGE && port < r.end)
        })
        .map(|(path, _)| path)
        .collect();
    assert_eq!(in_page, ["/soc/serial@10000000"]);

    let elf = fs::read(dir.join("image.elf")).unwrap();
    let image = Image::parse("image.elf", &elf).unwrap();
    let file = fs::read(dir.join("image.uimage")).unwrap();
    let (header, held) = file.split_at(uimage::HEADER);
    let word = |i: usize| u32::from_be_bytes(header[4 * i..4 * i + 4].try_into().unwrap());
    assert_eq!(word(3) as usize, held.len());
    assert_eq!(u64::from(word(5)), image.entry);
    let load = u64::from(word(4));
    for s in &image.segments {
        let at = (s.vaddr - load) as usize;
        let from = s.offset as usize;
        assert_eq!(
            held[at..at + s.file_size as usize],
            elf[from..from + s.file_size as usize],
            "{:#x}",
            s.vaddr
        );
    }
    // The loader is linked past the kernel's end, in the RAM the kernel's build names.
    let kernel = fs::read(kernel_dir.join("kernel/bin/kernel.elf")).unwrap();
    let kernel = Image::parse("kernel.elf", &kernel).unwrap();
    let end = kernel
        .segments
        .iter()
        .map(|s| s.vaddr + s.mem_size)
        .max()
        .unwrap();
    assert!(load > end - 0xffff_ffff_4000_0000, "{load:#x}, {end:#x}");
    assert_eq!(p.memory[0].start, 0x4020_0000);
}

/// Step 0's system boots on QEMU from the bytes an image for U-Boot holds, as it does from the
/// loader's ELF: put in memory at the load address with nothing else said about them, and entered
/// at the entry point. So flattening the ELF loses nothing step 0 needs. The image is the one
/// built for QEMU, whose addresses the board doesn't have, and no U-Boot starts it here.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn step0_boots_on_qemu_from_the_bytes_an_image_for_u_boot_holds() {
    let (env, _) = Env::new().unwrap();
    let mut built = build(&env, Kernel::Verified, System::Step0).unwrap();
    let elf = fs::read(&built.image).unwrap();
    let flat = uimage::flatten(&Image::parse("image.elf", &elf).unwrap(), &elf).unwrap();
    let file = uimage::uimage(&flat, "step 0").unwrap();
    built.image = built.dir.join("image.bin");
    built.at = Some(flat.load);
    fs::write(&built.image, &file[uimage::HEADER..]).unwrap();
    boot(&env, &built, Kernel::Verified, System::Step0).unwrap();
}

/// A recording is read from where U-Boot last started an image: not what the board's firmware
/// printed before, whose "default" holds a word a debug run may not print, nor an earlier image's
/// lines; and one in which no image is started is refused.
#[test]
fn a_recording_is_read_from_when_u_boot_last_started_an_image() {
    let firmware = "*** Warning - bad CRC, using default environment\r\n";
    let start = "Starting kernel ...\r\n\r\n";
    let recording = format!("{firmware}{start}first\r\n{firmware}{start}second\r\nlast");
    assert_eq!(
        since_started(recording.as_bytes()),
        Ok(vec!["".to_string(), "second".into(), "last".into()])
    );
    let e = since_started(firmware.as_bytes()).unwrap_err();
    assert!(e.contains("no image is started"), "{e}");
}

/// A list of the one range `r`.
fn one(r: std::ops::Range<u64>) -> Vec<std::ops::Range<u64>> {
    vec![r]
}

/// The platform the policy check holds each description to is read from seL4's build for QEMU's
/// `virt`, the same for each kernel: its RAM, from past OpenSBI's 2 MiB to the end of QEMU's 3 GiB;
/// the memory seL4 hands out as device memory, which leaves out the timer and the interrupt
/// controller it keeps; and the tree's 18 nodes at physical addresses, the serial port's and the
/// first virtio device's a page apart, and OpenSBI's 2 MiB in the tree's memory: what
/// tentzhen-system's tests of the check rest on (their `qemu`).
#[test]
#[ignore = "builds seL4 (tools in README.md): cargo test -p xtask -- --ignored"]
fn the_check_reads_qemu_s_platform_from_sel4_s_build() {
    let (env, _) = Env::new().unwrap();
    for kernel in [Kernel::Verified, Kernel::WithFpu, Kernel::Debug] {
        build(&env, kernel, System::Step0).unwrap();
        let p = platform(&env.kernel_dir(kernel, Machine::Virt)).unwrap();
        assert_eq!(p.memory, one(0x8020_0000..0x1_4000_0000));
        assert_eq!(
            p.devices,
            [
                0..0x200_0000,
                0x220_0000..0xc00_0000,
                0xc60_0000..0x8020_0000,
                0x1_4000_0000..0x80_0000_0000
            ]
        );
        let mut paths: Vec<&str> = p.nodes.keys().map(String::as_str).collect();
        let virtio: Vec<String> = (1..=8)
            .map(|i| {
                format!(
                    "/soc/virtio_mmio@{:x}",
                    tentzhen_system::UART_PADDR + i * 0x1000
                )
            })
            .collect();
        let mut expected = vec![
            "/flash@20000000",
            "/fw-cfg@10100000",
            "/memory@80000000",
            "/reserved-memory/sbi@80000000",
            "/soc/clint@2000000",
            "/soc/interrupt-controller@c000000",
            "/soc/pci@30000000",
            "/soc/rtc@101000",
            "/soc/serial@10000000",
            "/soc/test@100000",
        ];
        expected.extend(virtio.iter().map(String::as_str));
        paths.sort_unstable();
        expected.sort_unstable();
        assert_eq!(paths, expected, "{}", kernel.name());
        for (path, regs) in [
            (
                "/soc/serial@10000000",
                one(tentzhen_system::UART_PADDR..tentzhen_system::UART_PADDR + 0x100),
            ),
            (
                "/soc/virtio_mmio@10001000",
                one(tentzhen_system::UART_PADDR + 0x1000..tentzhen_system::UART_PADDR + 0x2000),
            ),
            (
                "/soc/interrupt-controller@c000000",
                one(0xc00_0000..0xc60_0000),
            ),
            ("/soc/clint@2000000", one(0x200_0000..0x201_0000)),
            ("/memory@80000000", one(0x8000_0000..0x1_4000_0000)),
            (
                "/reserved-memory/sbi@80000000",
                one(0x8000_0000..0x8020_0000),
            ),
        ] {
            assert_eq!(p.nodes[path], regs, "{path}");
        }
    }
}

fn lines(s: &[&str]) -> Vec<String> {
    s.iter().map(|l| l.to_string()).collect()
}

const NONE: [&str; 0] = [];

#[test]
fn the_expected_lines_must_all_come_in_order() {
    let ok = lines(&["OpenSBI", "a", "noise", "b", "c"]);
    assert!(check_lines(&ok, &["a", "b", "c"], &["bad"]).is_ok());
    let swapped = lines(&["b", "a", "c"]);
    assert!(
        check_lines(&swapped, &["a", "b", "c"], &NONE)
            .unwrap_err()
            .contains("\"b\"")
    );
    let short = lines(&["a", "b"]);
    assert!(
        check_lines(&short, &["a", "b", "c"], &NONE)
            .unwrap_err()
            .contains("\"c\"")
    );
    let partial = lines(&["a", "b", "c and more"]);
    assert!(
        check_lines(&partial, &["a", "b", "c"], &NONE).is_err(),
        "a line must match whole"
    );
}

/// In an expected line, `{hex}` is `0x` and one or more hex digits, and nothing else: no other
/// text, no digits without `0x`, and not 0 as seL4's `%p` printed it, without `0x`.
#[test]
fn a_hex_in_an_expected_line_stands_for_a_number_and_nothing_else() {
    let want = "in thread {hex} \"b_tcb_main\" at address {hex}";
    assert!(line_is(
        "in thread 0xffffffc080244600 \"b_tcb_main\" at address 0x11576",
        want
    ));
    assert!(line_is("in thread 0x1 \"b_tcb_main\" at address 0xA", want));
    for line in [
        "in thread 0x \"b_tcb_main\" at address 0x1",
        "in thread ffffffc0bfe0a000 \"b_tcb_main\" at address 0x1",
        "in thread 0 \"b_tcb_main\" at address 0x1",
        "in thread 0x1g \"b_tcb_main\" at address 0x1",
        "in thread 0x1 \"a_tcb_main\" at address 0x1",
        "in thread 0x1 \"b_tcb_main\" at address 0x1 and more",
        "in thread 0x1 \"b_tcb_main\" at address ",
        "in thread 0x1 \"b_tcb_main\"",
    ] {
        assert!(!line_is(line, want), "{line}");
    }
    assert!(line_is("no number", "no number"));
    assert!(!line_is("no number", "no {hex}"));
}

/// A forbidden word fails a line only where the line is not taken as an expected one, so a run can
/// expect a fault and forbid every other: the same line again, or another fault, fails it.
#[test]
fn a_forbidden_word_fails_every_line_but_an_expected_one() {
    let expected = ["up", "vm fault at {hex}"];
    let forbidden = ["fault"];
    assert!(check_lines(&lines(&["up", "vm fault at 0x7"]), &expected, &forbidden).is_ok());
    for printed in [
        ["up", "vm fault at 0x7", "vm fault at 0x7"],
        ["vm fault at 0x7", "up", "vm fault at 0x8"],
        ["up", "vm fault at 0x7", "another fault"],
    ] {
        assert!(
            check_lines(&lines(&printed), &expected, &forbidden).is_err(),
            "{printed:?}"
        );
    }
}

/// Step 1's debug run, here with two of b's reads, passes with them reported stopped, in order,
/// each at its address and in its thread's name, and fails without either, with them the other way
/// round, with the first in the other thread's name, at another address, with a status other than a
/// load's (7, a store's), or without any one of its report's four lines, with a fault in a's thread
/// besides, or with a line saying a read returned.
#[test]
fn step1_s_debug_run_expects_b_s_reads_stopped_in_order_and_no_other_fault() {
    let probes = [
        Probe {
            tcb: "b_tcb_main",
            page: 0x17000,
            reads: 0x17007,
        },
        Probe {
            tcb: "b_tcb_port_window",
            page: 0xffff_ffc0_1000_0000,
            reads: 0xffff_ffc0_1000_0007,
        },
    ];
    let (expected, forbidden) = System::Step1.markers(Kernel::Debug, &probes, &[]).unwrap();
    let report = |tcb: &str, address: &str, status: &str| {
        vec![
            "Caught cap fault in send phase at address 0".to_string(),
            "while trying to handle:".to_string(),
            format!("vm fault on data at address {address} with status {status}"),
            format!("in thread 0xffffffc080244600 \"{tcb}\" at address 0x11576"),
            "With stack:".to_string(),
            "0x1af80: 0x0".to_string(),
        ]
    };
    let main = report("b_tcb_main", "0x17007", "0x5");
    let window = report("b_tcb_port_window", "0xffffffc010000007", "0x5");
    let head = lines(&expected[..4].iter().map(String::as_str).collect::<Vec<_>>());
    let run = |parts: &[&Vec<String>]| -> Vec<String> {
        let mut out = head.clone();
        for p in parts {
            out.extend(p.iter().cloned());
        }
        out
    };
    assert!(check_lines(&run(&[&main, &window]), &expected, &forbidden).is_ok());
    let a_too = report("a_tcb_main", "0x17007", "0x5");
    let misnamed = report("b_tcb_port_window", "0x17007", "0x5");
    let stored = report("b_tcb_main", "0x17007", "0x7");
    let elsewhere = report("b_tcb_main", "0x18007", "0x5");
    let mut reached = run(&[&main, &window]);
    reached.push(
        "tentzhen-step1: partition b reached a page of a's at 0x17000: its byte 7 holds 0xa5"
            .into(),
    );
    let short: Vec<Vec<String>> = (0..4)
        .map(|i| {
            let mut r = main.clone();
            r.remove(i);
            r
        })
        .collect();
    for (why, printed) in [
        ("no second read", run(&[&main])),
        ("no first read", run(&[&window])),
        ("the other way round", run(&[&window, &main])),
        (
            "the first in the other thread's name",
            run(&[&misnamed, &window]),
        ),
        ("a store's status", run(&[&stored, &window])),
        ("the first at another address", run(&[&elsewhere, &window])),
        ("the first's first line missing", run(&[&short[0], &window])),
        (
            "the first's second line missing",
            run(&[&short[1], &window]),
        ),
        ("the first's third line missing", run(&[&short[2], &window])),
        (
            "the first's fourth line missing",
            run(&[&short[3], &window]),
        ),
        ("a fault in a's thread", run(&[&main, &a_too, &window])),
        ("a read returned", reached),
    ] {
        assert!(
            check_lines(&printed, &expected, &forbidden).is_err(),
            "{why}"
        );
    }
}

#[test]
fn a_forbidden_line_fails_a_run_that_printed_everything_else() {
    let (expected, forbidden) = Kernel::Verified.markers();
    let mut printed = lines(&expected);
    assert!(check_lines(&printed, &expected, &forbidden).is_ok());
    printed.push("tentzhen-step0: fp probe NOT stopped".into());
    assert!(check_lines(&printed, &expected, &forbidden).is_err());
    let (expected, forbidden) = Kernel::WithFpu.markers();
    let mut printed = lines(&expected);
    assert!(check_lines(&printed, &expected, &forbidden).is_ok());
    printed.push(
        "tentzhen-step0: fp probe stopped: illegal instruction (cause 2) at the probe's address"
            .into(),
    );
    assert!(check_lines(&printed, &expected, &forbidden).is_err());
}

#[test]
fn the_stub_loads_its_last_eight_bytes_and_jumps_there() {
    let entry = 0x8026_220c;
    let stub = jump_stub(entry);
    let w = |i: usize| u32::from_le_bytes(stub[4 * i..4 * i + 4].try_into().unwrap());
    let (opcode, rd, funct3, rs1) = (
        |w: u32| w & 0x7f,
        |w: u32| (w >> 7) & 31,
        |w: u32| (w >> 12) & 7,
        |w: u32| (w >> 15) & 31,
    );
    // auipc t0, 0: t0 is the stub's own address.
    assert_eq!((opcode(w(0)), rd(w(0)), w(0) >> 12), (0x17, 5, 0));
    // ld t0, 16(t0)
    assert_eq!(
        (opcode(w(1)), funct3(w(1)), rd(w(1)), rs1(w(1))),
        (0x03, 3, 5, 5)
    );
    assert_eq!((w(1) as i32) >> 20, 16);
    // jalr x0, 0(t0)
    assert_eq!(
        (
            opcode(w(2)),
            funct3(w(2)),
            rd(w(2)),
            rs1(w(2)),
            (w(2) as i32) >> 20
        ),
        (0x67, 0, 0, 5, 0)
    );
    // addi x0, x0, 0
    assert_eq!(w(3), 0x13);
    assert_eq!(u64::from_le_bytes(stub[16..].try_into().unwrap()), entry);
}

#[test]
fn the_entry_is_read_from_a_risc_v_elf_and_others_are_refused() {
    let mut elf = vec![0u8; 64];
    elf[..6].copy_from_slice(b"\x7fELF\x02\x01");
    elf[18..20].copy_from_slice(&243u16.to_le_bytes());
    elf[24..32].copy_from_slice(&0x8026_220cu64.to_le_bytes());
    assert_eq!(elf_entry(&elf).unwrap(), 0x8026_220c);
    let mut arm = elf.clone();
    arm[18..20].copy_from_slice(&183u16.to_le_bytes());
    assert!(elf_entry(&arm).is_err());
    let mut elf32 = elf.clone();
    elf32[4] = 1;
    assert!(elf_entry(&elf32).is_err());
    assert!(elf_entry(&elf[..40]).is_err());
}

#[test]
fn the_config_check_refuses_each_option_set_otherwise() {
    for kernel in [Kernel::Verified, Kernel::WithFpu, Kernel::Debug] {
        let good: serde_json::Map<String, Value> = kernel
            .expected(Machine::Virt)
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        assert!(check_config(&Value::Object(good.clone()), kernel, Machine::Virt).is_ok());
        for (key, value) in kernel.expected(Machine::Virt) {
            let mut bad = good.clone();
            let other = match value {
                Value::Bool(b) => Value::Bool(!b),
                _ => Value::String("other".into()),
            };
            bad.insert(key.to_string(), other);
            let e = check_config(&Value::Object(bad.clone()), kernel, Machine::Virt).unwrap_err();
            assert!(e.contains(key), "{e}");
            bad.remove(key);
            assert!(
                check_config(&Value::Object(bad), kernel, Machine::Virt).is_err(),
                "{key} missing"
            );
        }
    }
}

/// The kernel-window check reads `PADDR_BASE`, `PPTR_BASE` and `PPTR_TOP` as seL4's layout header
/// writes them, and `PHYS_BASE_RAW` as the generated header does (seL4 at 3338f802, and its QEMU
/// build, 2026-12-05): it takes the image anywhere in the gigabyte [`Places::kernel_image_gib`] names, and
/// refuses each of them set otherwise, one defined twice or not at all, and a longer name that
/// starts with one, read in its place.
#[test]
fn the_kernel_window_check_refuses_each_window_the_kernel_puts_elsewhere() {
    let hardware = "#define PADDR_BASE UL_CONST(0x0)\n\
                    \n\
                    /* The base address in virtual memory to use for the 1:1 physical memory\n\
                    \x20* mapping */\n\
                    #define PPTR_BASE UL_CONST(0xFFFFFFC000000000)\n\
                    \n\
                    /* Top of the physical memory window */\n\
                    #define PPTR_TOP UL_CONST(0xFFFFFFFF80000000)\n\
                    #define KERNEL_ELF_PADDR_BASE physBase()\n";
    let devices = "#define PHYS_BASE_RAW 0x80200000\n    return PHYS_BASE_RAW;\n";
    assert_eq!(
        check_kernel_windows(hardware, devices, Machine::Virt.places()),
        Ok(())
    );
    assert_eq!(
        check_kernel_windows(
            hardware,
            &devices.replace("0x80200000", "0xbfe00000"),
            Machine::Virt.places()
        ),
        Ok(())
    );
    // The board's kernel's image is in another gigabyte, and each machine's places are refused for
    // the other's.
    let board = devices.replace("0x80200000", "0x40200000");
    assert_eq!(
        check_kernel_windows(hardware, &board, Machine::Star64.places()),
        Ok(())
    );
    for (devices, places) in [
        (devices, Machine::Star64.places()),
        (board.as_str(), Machine::Virt.places()),
    ] {
        let e = check_kernel_windows(hardware, devices, places).unwrap_err();
        assert!(e.contains("the gigabyte of the kernel's image is"), "{e}");
    }
    let wrong = |what: &str| {
        format!("the kernel's windows aren't where the description aims b's reads: {what}")
    };
    let offset = "#define PPTR_BASE_OFFSET (PPTR_BASE - PADDR_BASE)";
    for (why, hardware, devices, refusal) in [
        (
            "the window onto memory elsewhere",
            hardware.replace("0xFFFFFFC000000000", "0xFFFFFFE000000000"),
            devices.to_string(),
            wrong("KERNEL_WINDOW is 0xffffffc000000000, and PPTR_BASE 0xffffffe000000000"),
        ),
        (
            "that window mapping from elsewhere",
            hardware.replace("UL_CONST(0x0)", "UL_CONST(0x80000000)"),
            devices.to_string(),
            wrong("the physical address KERNEL_WINDOW maps is 0x0, and PADDR_BASE 0x80000000"),
        ),
        (
            "the image's window elsewhere",
            hardware.replace("0xFFFFFFFF80000000", "0xFFFFFFFFC0000000"),
            devices.to_string(),
            wrong("KERNEL_IMAGE_WINDOW is 0xffffffff80000000, and PPTR_TOP 0xffffffffc0000000"),
        ),
        (
            "the image in another gigabyte",
            hardware.to_string(),
            devices.replace("0x80200000", "0xc0200000"),
            wrong(
                "the gigabyte of the kernel's image is 0x80000000, and PHYS_BASE_RAW rounded down to a gigabyte \
                 0xc0000000",
            ),
        ),
        (
            "PPTR_BASE only in a longer name",
            hardware.replace("#define PPTR_BASE UL_CONST(0xFFFFFFC000000000)", offset),
            devices.to_string(),
            "hardware.h defines PPTR_BASE as a number 0 times, not once".to_string(),
        ),
        (
            "PPTR_TOP twice",
            format!("{hardware}#define PPTR_TOP UL_CONST(0xFFFFFFFF80000000)\n"),
            devices.to_string(),
            "hardware.h defines PPTR_TOP as a number 2 times, not once".to_string(),
        ),
        (
            "no PHYS_BASE_RAW",
            hardware.to_string(),
            "    return PHYS_BASE_RAW;\n".to_string(),
            "devices_gen.h defines PHYS_BASE_RAW as a number 0 times, not once".to_string(),
        ),
    ] {
        assert_eq!(
            check_kernel_windows(&hardware, &devices, Machine::Virt.places()),
            Err(refusal),
            "{why}"
        );
    }
}

/// An include of the shape seL4's has at the pinned commit, written from the table: its header and
/// its two other lines, then its options, the fast path on, F and D off.
fn include() -> String {
    let mut text = String::from(
        "#\n# SPDX-License-Identifier: GPL-2.0-only\n#\n\n\
         include(${CMAKE_CURRENT_LIST_DIR}/../../tools/helpers.cmake)\n\
         cmake_script_build_kernel(../..)\n\n",
    );
    for (name, key) in INCLUDE_KEYS {
        let value = match Kernel::Verified
            .expected(Machine::Virt)
            .into_iter()
            .find(|(k, _)| *k == key)
        {
            _ if key == "FASTPATH" => "ON".to_string(),
            Some((_, Value::Bool(b))) => if b { "ON" } else { "OFF" }.to_string(),
            Some((_, Value::String(s))) => format!("\"{s}\""),
            other => panic!("{key}: {other:?}"),
        };
        text += &format!("set({name} {value} CACHE STRING \"\")\n");
    }
    text
}

#[test]
fn the_options_checked_are_the_ones_the_verified_include_sets() {
    let good = include();
    for kernel in [Kernel::Verified, Kernel::WithFpu, Kernel::Debug] {
        assert_eq!(check_include(&good, kernel), Ok(()));
    }
    let line = |name: &str| {
        good.lines()
            .find(|l| l.starts_with(&format!("set({name} ")))
            .unwrap()
            .to_string()
    };
    for (bad, says) in [
        // An option the include stops setting, or starts setting.
        (
            good.replace(&line("KernelPrinting"), ""),
            "no longer sets KernelPrinting",
        ),
        (
            good.clone() + "set(KernelNewOption ON CACHE BOOL \"\")\n",
            "doesn't know",
        ),
        // A value the include changes, on a key that keeps to it and on one that departs from it.
        (
            good.replace("set(KernelNumDomains \"16\"", "set(KernelNumDomains \"1\""),
            "KernelNumDomains",
        ),
        (
            good.replace("set(KernelFastpath ON", "set(KernelFastpath OFF"),
            "KernelFastpath",
        ),
        (
            good.replace(
                "set(KernelPTLevels \"3\" CACHE",
                "set(KernelPTLevels \"3\")",
            ),
            "can't read",
        ),
        // Other ways to set an option, or to hide one, than the include's own form.
        (
            good.clone() + "SET(KernelNewOption ON CACHE BOOL \"\")\n",
            "can't read",
        ),
        (
            good.clone() + "set (KernelNewOption ON CACHE BOOL \"\")\n",
            "can't read",
        ),
        (
            good.replace(
                "set(KernelPrinting OFF CACHE STRING \"\")",
                "set(KernelPrinting OFF CACHE STRING \"\" FORCE)",
            ),
            "can't read",
        ),
        (
            good.clone() + "include(${CMAKE_CURRENT_LIST_DIR}/RISCV64_more.cmake)\n",
            "can't read",
        ),
        (
            good.clone() + "option(KernelNewOption \"\" ON)\n",
            "can't read",
        ),
        (
            good.clone() + "set_property(CACHE KernelPrinting PROPERTY VALUE ON)\n",
            "can't read",
        ),
        (good.clone() + "if(FALSE)\n", "can't read"),
        (good.clone() + "#[[\n", "can't read"),
        (good.clone() + "KernelFastpath whatever\n", "can't read"),
        (
            good.clone() + "set(KernelPrinting OFF CACHE STRING \"\") # again\n",
            "can't read",
        ),
        (good.clone() + &line("KernelPrinting") + "\n", "twice"),
        (
            good.replace(
                "set(KernelPrinting OFF CACHE STRING",
                "set(KernelPrinting OFF CACHE INTERNAL",
            ),
            "can't read",
        ),
    ] {
        let e = check_include(&bad, Kernel::Verified).unwrap_err();
        assert!(e.contains(says), "{says}: {e}");
    }
    // F and D on in the include would be a departure the verified kernel doesn't make.
    let f_on = good.replace("set(KernelRiscvExtF OFF", "set(KernelRiscvExtF ON");
    assert!(check_include(&f_on, Kernel::Verified).is_err());
    assert!(check_include(&f_on, Kernel::WithFpu).is_err());
    assert!(check_include(&f_on, Kernel::Debug).is_err());
    // So would printing on: the debug kernel turns it on, and it departs only from an include
    // that has it off.
    let printing_on = good.replace("set(KernelPrinting OFF", "set(KernelPrinting ON");
    assert_ne!(printing_on, good);
    assert!(check_include(&printing_on, Kernel::Verified).is_err());
    assert!(check_include(&printing_on, Kernel::Debug).is_err());
}

/// The board's kernel's options are the verified kernel's, but for the platform, and nothing of
/// QEMU's is given to its build; and the check takes neither machine's kernel for the other's.
#[test]
fn the_board_s_kernel_has_the_verified_kernel_s_options_on_another_platform() {
    for kernel in [Kernel::Verified, Kernel::WithFpu, Kernel::Debug] {
        let differ: Vec<_> = kernel
            .expected(Machine::Virt)
            .into_iter()
            .zip(kernel.expected(Machine::Star64))
            .filter(|(a, b)| a != b)
            .collect();
        let plat = |name: &str| ("PLAT", Value::from(name));
        assert_eq!(differ, [(plat("qemu-riscv-virt"), plat("star64"))]);
        for (machine, other) in [
            (Machine::Virt, Machine::Star64),
            (Machine::Star64, Machine::Virt),
        ] {
            let config: serde_json::Map<String, Value> = kernel
                .expected(machine)
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect();
            let config = Value::Object(config);
            assert_eq!(check_config(&config, kernel, machine), Ok(()));
            let e = check_config(&config, kernel, other).unwrap_err();
            assert!(e.contains("PLAT is"), "{e}");
        }
    }
    let options = Kernel::Verified.cmake_options(Machine::Star64);
    assert_eq!(options, ["-DKernelPlatform=star64", "-DKernelFastpath=OFF"]);
}

/// seL4's configuration for the Star64 as it is at the pinned commit is taken, and one that sets
/// anything more, sets another platform, or includes another file is refused, a bracket comment
/// that could hide a line too.
#[test]
fn sel4_s_star64_configuration_is_the_verified_include_and_the_platform() {
    let include = "include(${CMAKE_CURRENT_LIST_DIR}/include/RISCV64_verified_include.cmake)";
    let plat = "set(KernelPlatform \"star64\" CACHE STRING \"\")";
    let good = format!("#!/usr/bin/env -S cmake -P\n#\n# A comment\n#\n\n{include}\n\n{plat}\n");
    assert_eq!(check_star64_config(&good), Ok(()));
    for bad in [
        String::new(),
        good.replace(plat, ""),
        good.replace(include, ""),
        good.replace("star64", "ariane"),
        good.replace("RISCV64_verified", "RISCV64_MCS_verified"),
        good.clone() + "set(KernelIsMCS ON CACHE BOOL \"\")\n",
        good.clone() + "#[[\n",
        good.clone() + plat + "\n",
    ] {
        assert_ne!(bad, good);
        assert!(check_star64_config(&bad).is_err(), "{bad}");
    }
}

/// The board's RAM check takes RAM inside the board's first 4 GB, up to either end, and refuses
/// none at all, and any that starts before it or ends past it, wherever it is in the list.
#[test]
fn the_board_s_kernel_may_name_no_ram_past_the_first_4_gb() {
    assert_eq!(BOARD_RAM.end - BOARD_RAM.start, 4 << 30);
    let inside = 0x4020_0000..0xc011_0000;
    for good in [
        vec![BOARD_RAM],
        vec![inside.clone(), 0xc020_0000..BOARD_RAM.end],
    ] {
        assert_eq!(check_board_ram(&good), Ok(()));
    }
    assert!(check_board_ram(&[]).is_err());
    for bad in [
        BOARD_RAM.start - 1..BOARD_RAM.end,
        BOARD_RAM.start..BOARD_RAM.end + 1,
        0x1_4000_0000..0x2_4000_0000,
        0x8000_0000..0x1_8000_0000,
        0..0x1000,
    ] {
        for list in [
            vec![bad.clone()],
            vec![inside.clone(), bad.clone()],
            vec![bad.clone(), inside.clone()],
        ] {
            let e = check_board_ram(&list).unwrap_err();
            assert!(
                e.contains(&format!("{:#x}..{:#x}, outside", bad.start, bad.end)),
                "{e}"
            );
        }
    }
}

#[test]
fn the_control_differs_from_the_verified_kernel_only_in_the_fpu() {
    let differ: Vec<&str> = Kernel::Verified
        .expected(Machine::Virt)
        .into_iter()
        .zip(Kernel::WithFpu.expected(Machine::Virt))
        .filter(|(a, b)| a != b)
        .map(|(a, _)| a.0)
        .collect();
    assert_eq!(differ, ["RISCV_EXT_F", "RISCV_EXT_D", "HAVE_FPU"]);
}

#[test]
fn the_debug_kernel_differs_from_the_verified_kernel_only_in_verification_debugging_and_printing() {
    let differ: Vec<&str> = Kernel::Verified
        .expected(Machine::Virt)
        .into_iter()
        .zip(Kernel::Debug.expected(Machine::Virt))
        .filter(|(a, b)| a != b)
        .map(|(a, _)| a.0)
        .collect();
    assert_eq!(
        differ,
        [
            "VERIFICATION_BUILD",
            "BINARY_VERIFICATION_BUILD",
            "PRINTING",
            "DEBUG_BUILD",
            "COLOUR_PRINTING",
            "IRQ_REPORTING",
            "USER_STACK_TRACE_LENGTH"
        ]
    );
}

/// The debug kernel's report of a counter thread stopped by the exception numbered `exception`, at
/// `at`, as it printed them on QEMU, its stack's first line after it.
fn counter_report(tcb: &str, exception: &str, at: &str) -> Vec<String> {
    vec![
        "Caught cap fault in send phase at address 0".to_string(),
        "while trying to handle:".to_string(),
        format!("user exception {exception} code 0"),
        format!("in thread 0xffffffc0802f2a00 \"{tcb}\" at address {at}"),
        "With stack:".to_string(),
        "0x116fb8: 0x0".to_string(),
    ]
}

/// `time`'s thread's lines when its read returns, as they were on QEMU before our change to the
/// loader (2026-12-05): its two reads, and its report when it stops itself at its `ebreak`, at
/// `at`.
fn time_returned(at: &str) -> Vec<String> {
    let mut out = vec![
        "tentzhen-step1: partition b read counter 0xc01: 0x2070c18".to_string(),
        "tentzhen-step1: partition b read counter 0xc01 again: 0x2073990".to_string(),
    ];
    out.extend(counter_report("b_tcb_time", "0x3", at));
    out
}

/// `lines` with the one at `i` replaced by `line`, or removed if `line` is `None`.
fn changed(lines: &[String], i: usize, line: Option<&str>) -> Vec<String> {
    let mut out = lines.to_vec();
    match line {
        Some(l) => out[i] = l.to_string(),
        None => {
            out.remove(i);
        }
    }
    out
}

/// Step 1's debug run, here with two counter threads, `cycle`'s and `time`'s, passes with both
/// reads refused, an illegal instruction each, in that order. It fails with any one line of either
/// report changed or missing, one at a time: without its first, second or fourth line, by another
/// exception, or in the other thread's name; with `time`'s read returned, as it did before our
/// change to the loader; with a line saying `cycle`'s read returned, though its report is a
/// refusal's; and with the two the other way round.
#[test]
fn step1_s_debug_run_expects_each_counter_read_refused() {
    let counters = [Counter { csr: 0xc00 }, Counter { csr: 0xc01 }];
    let (expected, forbidden) = System::Step1
        .markers(Kernel::Debug, &[], &counters)
        .unwrap();
    let head = lines(&expected[..4].iter().map(String::as_str).collect::<Vec<_>>());
    let run = |cycle: &[String], time: &[String]| -> Vec<String> {
        [head.clone(), cycle.to_vec(), time.to_vec()].concat()
    };
    let cycle = counter_report("b_tcb_cycle", "0x2", "0x1164c");
    let time = counter_report("b_tcb_time", "0x2", "0x11670");
    assert!(check_lines(&run(&cycle, &time), &expected, &forbidden).is_ok());
    let in_thread =
        |tcb: &str, at: &str| format!("in thread 0xffffffc0802f2a00 \"{tcb}\" at address {at}");
    let cycle_said = {
        let mut c = cycle.clone();
        c.insert(
            4,
            "tentzhen-step1: partition b read counter 0xc00: 0x5".into(),
        );
        c
    };
    let mut cases = Vec::new();
    for (name, report, other) in [
        ("cycle", &cycle, "b_tcb_time"),
        ("time", &time, "b_tcb_cycle"),
    ] {
        let with = |r: Vec<String>| {
            if name == "cycle" {
                run(&r, &time)
            } else {
                run(&cycle, &r)
            }
        };
        cases.extend([
            (
                format!("{name}'s first line missing"),
                with(changed(report, 0, None)),
            ),
            (
                format!("{name}'s second line missing"),
                with(changed(report, 1, None)),
            ),
            (
                format!("{name}'s by a breakpoint"),
                with(changed(report, 2, Some("user exception 0x3 code 0"))),
            ),
            (
                format!("{name}'s in the other's name"),
                with(changed(report, 3, Some(&in_thread(other, "0x1164c")))),
            ),
            (
                format!("{name}'s fourth line missing"),
                with(changed(report, 3, None)),
            ),
        ]);
    }
    cases.extend([
        (
            "time's read returned".to_string(),
            run(&cycle, &time_returned("0x118f4")),
        ),
        ("cycle's said returned".to_string(), run(&cycle_said, &time)),
        ("the other way round".to_string(), run(&time, &cycle)),
    ]);
    for (why, printed) in cases {
        assert!(
            check_lines(&printed, &expected, &forbidden).is_err(),
            "{why}"
        );
    }
}

/// Step 1's debug run with a read of a page and a counter read expects the page's report first, as
/// b's threads run, and fails with the counter's first.
#[test]
fn step1_s_debug_run_expects_the_page_reads_before_the_counters() {
    let probes = [Probe {
        tcb: "b_tcb_main",
        page: 0x17000,
        reads: 0x17007,
    }];
    let counters = [Counter { csr: 0xc00 }];
    let (expected, forbidden) = System::Step1
        .markers(Kernel::Debug, &probes, &counters)
        .unwrap();
    let head = lines(&expected[..4].iter().map(String::as_str).collect::<Vec<_>>());
    let page = lines(&[
        "Caught cap fault in send phase at address 0",
        "while trying to handle:",
        "vm fault on data at address 0x17007 with status 0x5",
        "in thread 0xffffffc0802f1600 \"b_tcb_main\" at address 0x117c8",
    ]);
    let cycle = counter_report("b_tcb_cycle", "0x2", "0x1164c");
    let in_order = [head.clone(), page.clone(), cycle.clone()].concat();
    assert!(check_lines(&in_order, &expected, &forbidden).is_ok());
    let reversed = [head, cycle, page].concat();
    assert!(check_lines(&reversed, &expected, &forbidden).is_err());
}

/// Step 1's run on the verified kernel expects a's line alone, and fails with b's line that it is
/// up, with a line saying a read of a page returned, or with one saying a counter read returned:
/// b prints through the kernel's console only on the debug kernel, so on this kernel none of those
/// is to come.
#[test]
fn step1_s_verified_run_expects_a_s_line_and_forbids_b_s() {
    let counters = [Counter { csr: 0xc01 }];
    let (expected, forbidden) = System::Step1
        .markers(Kernel::Verified, &[], &counters)
        .unwrap();
    let a = lines(&["OpenSBI v1.8.1", "tentzhen-step1: partition a up"]);
    assert!(check_lines(&a, &expected, &forbidden).is_ok());
    for (why, extra) in [
        ("b up", "tentzhen-step1: partition b up"),
        (
            "a page reached",
            "tentzhen-step1: partition b reached a page of a's at 0x15000: its byte 7 holds 0xa5",
        ),
        (
            "a counter read",
            "tentzhen-step1: partition b read counter 0xc01: 0x2070c18",
        ),
    ] {
        let mut printed = a.clone();
        printed.push(extra.to_string());
        assert!(
            check_lines(&printed, &expected, &forbidden).is_err(),
            "{why}"
        );
    }
}

/// A partition image for the after-run check's tests: an executable segment at 0x11000 whose file
/// holds `csrr a1, cycle` at 0x11000, `csrr a1, time` at 0x11004, `csrr a1, instret` at 0x11008
/// and `c.ebreak` at 0x1100c, as the partition's build assembled them, and whose memory runs on
/// past its file's 14 bytes to 0x11020; and, right after it in the file, a segment that isn't
/// executable, at 0x12000, holding `csrr a1, cycle` too. So a read of the file at 0x1100e, past
/// the first segment's file but in its memory, would find that `csrr`.
fn partition_image() -> (Image, Vec<u8>) {
    let mut elf = Vec::new();
    elf.extend(0xc000_25f3u32.to_le_bytes());
    elf.extend(0xc010_25f3u32.to_le_bytes());
    elf.extend(0xc020_25f3u32.to_le_bytes());
    elf.extend(0x9002u16.to_le_bytes());
    elf.extend(0xc000_25f3u32.to_le_bytes());
    let segment = |vaddr, offset, file_size, mem_size, execute| tentzhen_system::Segment {
        vaddr,
        mem_size,
        offset,
        file_size,
        read: true,
        write: false,
        execute,
    };
    let image = Image {
        file: "tentzhen-step1.elf".into(),
        entry: 0x11000,
        segments: vec![
            segment(0x11000, 0, 14, 0x20, true),
            segment(0x12000, 14, 4, 4, false),
        ],
    };
    (image, elf)
}

/// After step 1's debug run, the check passes when `cycle`'s thread stopped at its read of
/// `cycle` and `time`'s at its read of `time`; and fails when `cycle`'s stopped at another
/// counter's read, at a `csrr` of `cycle` that no executable segment loads, either in a segment
/// that isn't executable or past an executable one's file, or where nothing is loaded; when
/// `time`'s stopped at its `ebreak`, as it did when its read returned; or when there is no report
/// in `time`'s thread's name ([`partition_image`]).
#[test]
fn the_counters_check_wants_each_thread_stopped_at_its_own_read() {
    let (image, elf) = partition_image();
    let counters = [Counter { csr: 0xc00 }, Counter { csr: 0xc01 }];
    let check = |parts: &[Vec<String>]| {
        let printed: Vec<String> = parts.iter().flatten().cloned().collect();
        System::Step1.counters_stopped_where_they_say(
            Kernel::Debug,
            &counters,
            &printed,
            &image,
            &elf,
        )
    };
    let cycle = counter_report("b_tcb_cycle", "0x2", "0x11000");
    let time = counter_report("b_tcb_time", "0x2", "0x11004");
    assert_eq!(check(&[cycle.clone(), time.clone()]), Ok(()));
    let cycle_at = |at| counter_report("b_tcb_cycle", "0x2", at);
    for (why, parts) in [
        (
            "cycle's at instret's read",
            vec![cycle_at("0x11008"), time.clone()],
        ),
        (
            "cycle's in a segment not executable",
            vec![cycle_at("0x12000"), time.clone()],
        ),
        (
            "cycle's past the segment's file",
            vec![cycle_at("0x1100e"), time.clone()],
        ),
        (
            "cycle's where nothing is loaded",
            vec![cycle_at("0x13000"), time.clone()],
        ),
        (
            "time's at its ebreak",
            vec![cycle.clone(), time_returned("0x1100c")],
        ),
        ("no report of time's", vec![cycle.clone()]),
    ] {
        assert!(check(&parts).is_err(), "{why}");
    }
    // Other runs have no counters to check.
    assert_eq!(
        System::Step1.counters_stopped_where_they_say(
            Kernel::Verified,
            &counters,
            &[],
            &image,
            &elf
        ),
        Ok(())
    );
}

/// A run is checked for its lines and then for where each counter thread stopped: the check of a
/// whole run passes a debug run whose lines are right and whose threads stopped where they should,
/// and fails one whose lines are right but whose `cycle` thread stopped at `instret`'s read, and
/// one whose `time` read returned.
#[test]
fn a_run_is_checked_for_its_lines_and_then_where_each_counter_thread_stopped() {
    let (image, elf) = partition_image();
    let counters = [Counter { csr: 0xc00 }, Counter { csr: 0xc01 }];
    let (expected, _) = System::Step1
        .markers(Kernel::Debug, &[], &counters)
        .unwrap();
    let head = lines(&expected[..4].iter().map(String::as_str).collect::<Vec<_>>());
    let check = |cycle: Vec<String>, time: Vec<String>| {
        let printed = [head.clone(), cycle, time].concat();
        System::Step1.check_run(Kernel::Debug, &[], &counters, &printed, &image, &elf)
    };
    let time = counter_report("b_tcb_time", "0x2", "0x11004");
    assert_eq!(
        check(
            counter_report("b_tcb_cycle", "0x2", "0x11000"),
            time.clone()
        ),
        Ok(())
    );
    assert!(
        check(
            counter_report("b_tcb_cycle", "0x2", "0x11008"),
            time.clone()
        )
        .is_err()
    );
    assert!(
        check(
            counter_report("b_tcb_cycle", "0x2", "0x11000"),
            time_returned("0x1100c")
        )
        .is_err()
    );
}

/// `csrr` is `csrrs` with `x0`, into any register; `csrrs` from another register, which would set
/// bits, `csrrw` and `csrrc` aren't, nor is a read of another CSR, nor a load whose immediate holds
/// the CSR's number where a `csrr` holds it (`lw a1, -1024(zero)`), nor `c.ebreak`.
#[test]
fn a_counter_read_is_csrrs_from_x0_of_that_csr() {
    let hpm3_into_a1 = 0xc030_25f3;
    assert!(reads_csr(hpm3_into_a1, 0xc03));
    assert!(reads_csr(0xc030_2573, 0xc03), "into a0");
    assert!(!reads_csr(hpm3_into_a1, 0xc04));
    assert!(!reads_csr(hpm3_into_a1 | (10 << 15), 0xc03), "from a0");
    assert!(!reads_csr(0xc030_15f3, 0xc03), "csrrw");
    assert!(!reads_csr(0xc030_35f3, 0xc03), "csrrc");
    assert!(!reads_csr(0xc000_2583, 0xc00), "lw");
    assert!(!reads_csr(0x9002, 0xc00), "c.ebreak");
}

#[test]
fn the_kernel_and_the_run_get_the_same_cpu_and_memory() {
    let options = Kernel::Verified.cmake_options(Machine::Virt);
    assert!(options.contains(&format!("-DQEMU_CPU={QEMU_CPU}")));
    assert!(options.contains(&format!("-DQEMU_MEMORY={QEMU_MEMORY_MIB}")));
    let mut built = Built {
        image: "image.elf".into(),
        at: None,
        stub: "stub.bin".into(),
        dir: ".".into(),
        probes: vec![],
        counters: vec![],
    };
    let after_in = |built: &Built, flag: &str| {
        let args: Vec<String> = qemu_args(built)
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect();
        args[args.iter().position(|a| a == flag).unwrap() + 1].clone()
    };
    let after = |flag: &str| after_in(&built, flag);
    assert_eq!(after("-cpu"), QEMU_CPU);
    assert_eq!(after("-m"), QEMU_MEMORY_MIB.to_string());
    assert_eq!(after("-smp"), "1");
    assert_eq!(after("-kernel"), "stub.bin");
    assert_eq!(after("-device"), "loader,file=image.elf");
    assert_eq!(after("-nic"), "none", "no network");
    // Bytes, not an ELF: put where they are to be, and not looked into.
    built.at = Some(0x8026_0000);
    assert_eq!(
        after_in(&built, "-device"),
        "loader,file=image.elf,addr=0x80260000,force-raw=on"
    );
}

/// A program of two segments, the second first in the file: code at 0x4026_1000, with 4 bytes in
/// the file and 6 in memory, entered at its second instruction, and data at 0x4026_1010.
fn two_segments() -> (Image, Vec<u8>) {
    let segment = |vaddr, offset, file_size, mem_size, execute| tentzhen_system::Segment {
        vaddr,
        mem_size,
        offset,
        file_size,
        read: true,
        write: false,
        execute,
    };
    let image = Image {
        file: "two.elf".into(),
        entry: 0x4026_1002,
        segments: vec![
            segment(0x4026_1010, 1, 3, 3, false),
            segment(0x4026_1000, 4, 4, 6, true),
        ],
    };
    (image, b"_DATcode".to_vec())
}

/// The bytes memory is to hold: each segment's at its address from the lowest, and zeros in the
/// part of a segment the file doesn't have and between segments. A program that can't be put in
/// memory that way is refused, for what is wrong with it.
#[test]
fn a_program_is_flattened_to_the_bytes_memory_is_to_hold() {
    let (image, elf) = two_segments();
    let flat = uimage::flatten(&image, &elf).unwrap();
    assert_eq!(flat.load, 0x4026_1000);
    assert_eq!(flat.entry, 0x4026_1002);
    assert_eq!(flat.bytes, b"code\0\0\0\0\0\0\0\0\0\0\0\0DAT");
    assert_eq!(flat.range(), 0x4026_1000..0x4026_1013);
    let refused = |change: &dyn Fn(&mut Image), says: &str| {
        let mut image = image.clone();
        change(&mut image);
        let e = uimage::flatten(&image, &elf).unwrap_err();
        assert!(e.contains(says), "{e}, not {says}");
    };
    refused(&|i| i.segments.clear(), "nothing to load");
    refused(&|i| i.segments[0].vaddr = 0x4026_1005, "two segments");
    refused(&|i| i.segments[0].file_size = 4, "0x4 bytes in the file");
    refused(&|i| i.segments[1].offset = 5, "in the file at 0x5");
    refused(
        &|i| i.segments[1].offset = u64::MAX,
        "in the file at 0xffff",
    );
    refused(
        &|i| i.segments[0].mem_size = uimage::LONGEST - 0xf,
        "longer than 0x4000000",
    );
    refused(&|i| i.segments[0].mem_size = u64::MAX, "longer than");
    refused(&|i| i.entry = 0x4026_1010, "where it has no code");
    refused(&|i| i.entry = 0x4026_1004, "where it has no code");
    // A segment that just fits is not refused, nor one that starts where another ends.
    let mut fits = image.clone();
    fits.segments[0].mem_size = uimage::LONGEST - 0x10;
    fits.segments[1].mem_size = 0x10;
    let flat = uimage::flatten(&fits, &elf).unwrap();
    assert_eq!(flat.bytes.len() as u64, uimage::LONGEST);
}

/// The header is U-Boot's `image_header_t`, each number at its place, most significant byte first,
/// and the program follows it. The 64 bytes wanted were packed by Python's `struct` from that
/// layout, with both checksums Python's `zlib.crc32`'s (2026-12-25), so neither is this code's own.
#[test]
fn the_image_has_the_header_u_boot_reads() {
    let flat = uimage::Flat {
        load: 0x4026_1000,
        entry: 0x4026_1002,
        bytes: b"123456789".to_vec(),
    };
    let file = uimage::uimage(&flat, "step 0").unwrap();
    assert_eq!(uimage::crc32(b"123456789"), 0xcbf4_3926);
    let want = "27051956722c2a7700000000000000094026100040261002cbf43926051a0200\
                7374657020300000000000000000000000000000000000000000000000000000";
    let hex: String = file[..uimage::HEADER]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(hex, want);
    assert_eq!(file[uimage::HEADER..], flat.bytes);

    let past = 1u64 << 32;
    let refused = |change: &dyn Fn(&mut uimage::Flat), name: &str, says: &str| {
        let mut flat = flat.clone();
        change(&mut flat);
        let e = uimage::uimage(&flat, name).unwrap_err();
        assert!(e.contains(says), "{e}, not {says}");
    };
    refused(&|f| f.load = past, "x", "load address, 0x100000000");
    refused(&|f| f.entry = past, "x", "entry point, 0x100000000");
    let long = "n".repeat(33);
    refused(&|_| (), &long, "longer than 32 bytes");
    let full = uimage::uimage(&flat, &long[..32]).unwrap();
    assert_eq!(full[32..uimage::HEADER], [b'n'; 32]);
}

/// Where U-Boot is to put the image is refused if it is outside the kernel's RAM, or over the
/// place it is copied from, the device tree or U-Boot, and passes up to the edge of each.
#[test]
fn the_image_s_place_is_refused_over_anything_in_use() {
    let memory = [0x4020_0000..0xc011_0000, 0xc020_0000..0x1_4000_0000];
    let at = |load: u64, length: usize| {
        let flat = uimage::Flat {
            load,
            entry: load,
            bytes: vec![0; length],
        };
        uimage::check_place(&flat, &memory)
    };
    at(0x4026_0000, 0x10_0000).unwrap();
    for (load, says) in [
        (0x401f_ffff, "in place, 0x401fffff..0x40200fff, is outside"),
        (0xc010_f001, "in place, 0xc010f001..0xc0110001, is outside"),
        (0x45ff_f001, "is over the device tree"),
        (0x460f_ffff, "is over the device tree"),
        (0x9fff_f001, "is over the image as put there"),
        (0xa000_103f, "is over the image as put there"),
        (0xefff_f001, "is over U-Boot"),
        (0xffff_ffff, "is over U-Boot"),
    ] {
        let e = at(load, 0x1000).unwrap_err();
        assert!(e.contains(says), "{load:#x}: {e}, not {says}");
    }
    for load in [
        0x4020_0000,
        0xc010_f000,
        0x45ff_f000,
        0x4610_0000,
        0x9fff_f000,
        0xa000_1040,
        0xefff_f000,
        0x1_0000_0000,
    ] {
        at(load, 0x1000).unwrap_or_else(|e| panic!("{load:#x}: {e}"));
    }
    // The place it is put is checked too: RAM that has only the place it is copied to.
    let flat = uimage::Flat {
        load: 0x4026_0000,
        entry: 0x4026_0000,
        bytes: vec![0; 0x1000],
    };
    let e = uimage::check_place(&flat, &one(0x4020_0000..0xa000_0000)).unwrap_err();
    assert!(
        e.contains("as put there, 0xa0000000..0xa0001040, is outside"),
        "{e}"
    );
}

#[test]
fn the_workspace_pins_the_rust_sel4_this_tool_builds() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let manifest = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let revs: Vec<&str> = manifest
        .match_indices("rev = \"")
        .map(|(i, m)| &manifest[i + m.len()..i + m.len() + 40])
        .collect();
    assert_eq!(revs, [RUST_SEL4_COMMIT, RUST_SEL4_COMMIT]);
    let lock = fs::read_to_string(root.join("Cargo.lock")).unwrap();
    let sources: Vec<&str> = lock
        .lines()
        .filter(|l| l.starts_with("source = \"git+"))
        .collect();
    assert!(!sources.is_empty());
    for s in sources {
        assert!(
            s.starts_with(&format!(
                "source = \"git+{RUST_SEL4_REPO}?rev={RUST_SEL4_COMMIT}#{RUST_SEL4_COMMIT}"
            )),
            "{s}"
        );
    }
}

/// A git that reads no one's settings, so a commit here is never signed and runs no hook.
fn scratch_git() -> Command {
    let mut git = Command::new("git");
    git.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    git
}

#[test]
fn a_checkout_counts_only_at_its_commit_and_unchanged() {
    let dir = env::temp_dir().join(format!("tentzhen-xtask-checkout-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let git = |args: &[&str]| {
        let out = scratch_git()
            .arg("-C")
            .arg(&dir)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let check = |commit: &str| is_clean_checkout(&scratch_git, &dir, commit, &[]);

    let not_a_commit = "0".repeat(40);
    git(&["init", "--quiet"]);
    assert_eq!(check(&not_a_commit), Ok(false), "no commit yet");
    fs::write(dir.join("a.c"), "int a;\n").unwrap();
    fs::write(dir.join(".gitignore"), "/built/\n").unwrap();
    git(&["add", "a.c", ".gitignore"]);
    git(&["commit", "--quiet", "-m", "one"]);
    let commit = git(&["rev-parse", "HEAD"]);
    assert_eq!(check(&commit), Ok(true));
    assert_eq!(check(&not_a_commit), Ok(false), "another commit");

    fs::write(dir.join("a.c"), "int b;\n").unwrap();
    assert!(
        check(&commit).unwrap_err().contains("a.c"),
        "a file changed"
    );
    git(&["checkout", "--quiet", "--", "a.c"]);
    fs::write(dir.join("b.c"), "int b;\n").unwrap();
    assert!(check(&commit).unwrap_err().contains("b.c"), "a file added");
    // Nor do a user's settings hide it.
    let excludes = dir.join("excludes");
    fs::write(&excludes, "*.c\nexcludes\n").unwrap();
    let hiding = || {
        let mut git = scratch_git();
        git.arg("-c")
            .arg("status.showUntrackedFiles=no")
            .arg("-c")
            .arg(format!("core.excludesFile={}", excludes.display()));
        git
    };
    let hidden = hiding()
        .arg("-C")
        .arg(&dir)
        .args(["status", "--porcelain"])
        .output()
        .unwrap();
    assert!(
        hidden.stdout.is_empty(),
        "the settings hide it from a plain status"
    );
    let e = is_clean_checkout(&hiding, &dir, &commit, &[]).unwrap_err();
    assert!(e.contains("b.c"), "{e}");
    fs::remove_file(&excludes).unwrap();
    fs::remove_file(dir.join("b.c")).unwrap();
    fs::create_dir_all(dir.join("built")).unwrap();
    fs::write(dir.join("built").join("x.o"), "").unwrap();
    assert_eq!(
        check(&commit),
        Ok(true),
        "what .gitignore lists is not a change"
    );

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_checkout_counts_changed_only_by_the_changes_given_each_exactly() {
    let dir = env::temp_dir().join(format!("tentzhen-xtask-changed-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let git = |args: &[&str]| {
        let out = scratch_git()
            .arg("-C")
            .arg(&dir)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    git(&["init", "--quiet"]);
    fs::write(dir.join("a.c"), "int a;\n").unwrap();
    git(&["add", "a.c"]);
    git(&["commit", "--quiet", "-m", "one"]);
    let commit = git(&["rev-parse", "HEAD"]);
    let changes = [
        ("a.c", "int a;\nint c;\n".to_string()),
        ("new/b.c", "int b;\n".to_string()),
    ];
    let check = || is_clean_checkout(&scratch_git, &dir, &commit, &changes);

    let e = check().unwrap_err();
    assert!(e.contains("a.c") && e.contains("new/b.c"), "unchanged: {e}");
    fs::write(dir.join("a.c"), "int a;\nint c;\n").unwrap();
    assert!(check().is_err(), "one change of two");
    fs::create_dir_all(dir.join("new")).unwrap();
    fs::write(dir.join("new/b.c"), "int b;\n").unwrap();
    assert_eq!(check(), Ok(true), "both, each exactly");

    fs::write(dir.join("a.c"), "int a;\nint d;\n").unwrap();
    assert!(check().is_err(), "a changed file holding something else");
    fs::write(dir.join("a.c"), "int a;\nint c;\n").unwrap();
    fs::write(dir.join("new/b.c"), "int e;\n").unwrap();
    assert!(check().is_err(), "an added file holding something else");
    fs::write(dir.join("new/b.c"), "int b;\n").unwrap();
    fs::write(dir.join("d.c"), "int d;\n").unwrap();
    let e = check().unwrap_err();
    assert!(e.contains("d.c"), "a file added besides: {e}");
    fs::remove_file(dir.join("d.c")).unwrap();
    assert_eq!(check(), Ok(true), "the control");

    fs::remove_dir_all(&dir).unwrap();
}

/// Enough of rust-sel4's `initialize.rs` to hold the two places [`change_initializer`] changes.
const INITIALIZE_RS: &str = "use crate::memory::{CopyAddrs, get_user_image_frame_slot};\n\
    \n\
    fn run() {\n\
    \x20       self.init_domain_schedule()?;\n\
    \n\
    \x20       self.start_threads()?;\n\
    \x20       self.start_domain_schedule()?;\n\
    }\n";

#[test]
fn the_initializer_declares_our_module_and_calls_it_before_the_threads_start() {
    assert_eq!(
        change_initializer(INITIALIZE_RS).unwrap(),
        "use crate::memory::{CopyAddrs, get_user_image_frame_slot};\n\
         \n\
         mod tentzhen;\n\
         \n\
         fn run() {\n\
         \x20       self.init_domain_schedule()?;\n\
         \n\
         \x20       self.tentzhen_drop_ipc_caps()?;\n\
         \x20       self.start_threads()?;\n\
         \x20       self.start_domain_schedule()?;\n\
         }\n"
    );
    assert!(
        INITIALIZER_MODULE
            .contains("    pub(super) fn tentzhen_drop_ipc_caps(&self) -> Result<()> {\n"),
        "the module has the method the change calls"
    );
    assert_eq!(
        INITIALIZER_MODULE_PATH,
        INITIALIZER_SOURCE_PATH.replace(".rs", "/tentzhen.rs"),
        "the module is where `mod tentzhen;` in that file looks for it"
    );
}

#[test]
fn the_initializer_change_refuses_a_file_without_each_place_once() {
    for (what, source) in [
        (
            "no use line",
            INITIALIZE_RS.replacen("use crate::memory", "use crate::other", 1),
        ),
        (
            "no call",
            INITIALIZE_RS.replacen("self.start_threads()?;", "self.start()?;", 1),
        ),
        (
            "the use line twice",
            INITIALIZE_RS.replacen(
                "\n\nfn run",
                "\nuse crate::memory::{CopyAddrs, get_user_image_frame_slot};\n\nfn run",
                1,
            ),
        ),
        (
            "the call twice",
            INITIALIZE_RS.replacen(
                "        self.start_domain_schedule()?;\n",
                "        self.start_domain_schedule()?;\n        self.start_threads()?;\n",
                1,
            ),
        ),
    ] {
        assert_ne!(source, INITIALIZE_RS, "{what}: the fixture changed");
        let e = change_initializer(&source).unwrap_err();
        assert!(e.contains("not once"), "{what}: {e}");
    }
}

/// Enough of rust-sel4's loader's RISC-V code to hold the two places [`change_loader`] changes.
const LOADER_RS: &str = "use core::arch::naked_asm;\n\
    \n\
    impl Arch for ArchImpl {\n\
    \x20   fn prepare_to_enter_kernel(_core_id: usize) {\n\
    \x20       switch_page_tables();\n\
    \x20   }\n\
    }\n";

#[test]
fn the_loader_declares_our_module_and_calls_it_before_it_enters_the_kernel() {
    assert_eq!(
        change_loader(LOADER_RS).unwrap(),
        "use core::arch::naked_asm;\n\
         \n\
         mod tentzhen;\n\
         \n\
         impl Arch for ArchImpl {\n\
         \x20   fn prepare_to_enter_kernel(_core_id: usize) {\n\
         \x20       tentzhen::tentzhen_no_user_counters();\n\
         \x20       switch_page_tables();\n\
         \x20   }\n\
         }\n"
    );
    assert!(
        LOADER_MODULE.contains("pub(super) fn tentzhen_no_user_counters() {\n"),
        "the module has the function the change calls"
    );
    assert!(
        LOADER_MODULE.contains("core::arch::asm!(\"csrw scounteren, zero\""),
        "and it clears scounteren"
    );
    assert_eq!(
        LOADER_MODULE_PATH,
        LOADER_SOURCE_PATH.replace("mod.rs", "tentzhen.rs"),
        "the module is where `mod tentzhen;` in that file looks for it"
    );
}

#[test]
fn the_loader_change_refuses_a_file_without_each_place_once() {
    for (what, source) in [
        (
            "no use line",
            LOADER_RS.replacen("use core::arch::naked_asm;", "use core::arch::asm;", 1),
        ),
        (
            "no function",
            LOADER_RS.replacen(
                "fn prepare_to_enter_kernel(_core_id",
                "fn prepare(_core_id",
                1,
            ),
        ),
        (
            "the use line twice",
            LOADER_RS.replacen("\n\nimpl", "\nuse core::arch::naked_asm;\n\nimpl", 1),
        ),
        (
            "the function twice",
            LOADER_RS.replacen(
                "    }\n}\n",
                "    }\n    fn prepare_to_enter_kernel(_core_id: usize) {\n    }\n}\n",
                1,
            ),
        ),
    ] {
        assert_ne!(source, LOADER_RS, "{what}: the fixture changed");
        let e = change_loader(&source).unwrap_err();
        assert!(e.contains("not once"), "{what}: {e}");
    }
}

/// The line of rust-sel4's loader's list of platforms our change is made in, at f631577e.
const LOADER_PLATFORMS_RS: &str = "    } else if #[sel4_cfg(all(ARCH_RISCV, any(PLAT_SPIKE, PLAT_QEMU_RISCV_VIRT, PLAT_HIFIVE)))] {\n";

/// The loader's generic RISC-V code is for the Star64 too, and for every platform it was for; and
/// a file without the list, or with it twice, is refused.
#[test]
fn the_loader_s_risc_v_platforms_gain_the_star64_alone() {
    assert_eq!(
        change_loader_platforms(LOADER_PLATFORMS_RS).unwrap(),
        "    } else if #[sel4_cfg(all(ARCH_RISCV, any(PLAT_SPIKE, PLAT_QEMU_RISCV_VIRT, PLAT_HIFIVE, PLAT_STAR64)))] {\n"
    );
    let changed = change_loader_platforms(LOADER_PLATFORMS_RS).unwrap();
    for (source, times) in [
        (changed, "0 times"),
        (LOADER_PLATFORMS_RS.repeat(2), "2 times"),
    ] {
        let e = change_loader_platforms(&source).unwrap_err();
        assert!(e.contains(times), "{e}");
    }
}

/// The lines of rust-sel4's `add-payload` that make a RISC-V leaf, at f631577e.
const LOADER_TABLES_RS: &str = "    fn from_level_paddr(_level: Level, paddr: u64) -> Self {\n        let raw = paddr >> 2;\n        Self { raw }\n";

/// Each leaf of the loader's RISC-V page tables has its accessed and dirty bits set, 6 and 7, and
/// the address it had; and a file without the place, or with it twice, is refused.
#[test]
fn the_loader_s_risc_v_leaves_are_marked_accessed_and_dirty() {
    let changed = change_loader_tables(LOADER_TABLES_RS).unwrap();
    assert_eq!(
        changed,
        "    fn from_level_paddr(_level: Level, paddr: u64) -> Self {\n        let raw = paddr >> 2 | 1 << 6 | 1 << 7;\n        Self { raw }\n"
    );
    // What that expression is, for the board's kernel's first page: the address in bits 10 up.
    let paddr = 0x4020_0000u64;
    let raw = paddr >> 2 | 1 << 6 | 1 << 7;
    assert_eq!((raw >> 10 << 12, raw & 0x3ff), (paddr, 0b1100_0000));
    for (source, times) in [
        (changed, "0 times"),
        (LOADER_TABLES_RS.repeat(2), "2 times"),
    ] {
        let e = change_loader_tables(&source).unwrap_err();
        assert!(e.contains(times), "{e}");
    }
}

/// The build's changes to rust-sel4 are the initializer's two files and the loader's four, each
/// holding what its change makes of the file at the commit, and no other file: here with each file
/// at the commit as the tests' fixtures hold it.
#[test]
fn the_build_changes_rust_sel4_s_initializer_and_loader_and_nothing_else() {
    let at_commit = |path: &str| -> Result<String> {
        match path {
            INITIALIZER_SOURCE_PATH => Ok(INITIALIZE_RS.to_string()),
            LOADER_SOURCE_PATH => Ok(LOADER_RS.to_string()),
            LOADER_PLATFORMS_PATH => Ok(LOADER_PLATFORMS_RS.to_string()),
            LOADER_TABLES_PATH => Ok(LOADER_TABLES_RS.to_string()),
            _ => Err(format!("no {path} here")),
        }
    };
    assert_eq!(
        rust_sel4_changes(&at_commit).unwrap(),
        vec![
            (
                INITIALIZER_SOURCE_PATH,
                change_initializer(INITIALIZE_RS).unwrap()
            ),
            (INITIALIZER_MODULE_PATH, INITIALIZER_MODULE.to_string()),
            (LOADER_SOURCE_PATH, change_loader(LOADER_RS).unwrap()),
            (LOADER_MODULE_PATH, LOADER_MODULE.to_string()),
            (
                LOADER_PLATFORMS_PATH,
                change_loader_platforms(LOADER_PLATFORMS_RS).unwrap()
            ),
            (
                LOADER_TABLES_PATH,
                change_loader_tables(LOADER_TABLES_RS).unwrap()
            ),
        ]
    );
}

/// The policy check refuses a domain past the kernel's; the count it refuses by is the one the
/// config check holds each kernel to.
#[test]
fn the_check_s_domains_are_the_kernel_s() {
    for kernel in [Kernel::Verified, Kernel::WithFpu, Kernel::Debug] {
        let domains = kernel
            .expected(Machine::Virt)
            .into_iter()
            .find(|(key, _)| *key == "NUM_DOMAINS")
            .map(|(_, value)| value);
        assert_eq!(
            domains,
            Some(Value::from(policy::NUM_DOMAINS.to_string())),
            "{}",
            kernel.name()
        );
    }
}

/// Stage 1 of the pump guard on QEMU, on the verified kernel (`docs/pump-guard.md`, "The
/// stages"): the two partitions start, and the pump side, through its own drivers for the
/// machine's serial port and clock, asks the controller the build tool plays for the tank's level
/// and then the pump, round after round ([`guard::silences_and_refusals`]). At a silent
/// controller it asks the tank again when its patience has run out, by its clock, and not
/// before; after a reply it refuses it asks again sooner; and a read that follows an answer comes
/// more than 2 ms after it ([`guard::rested`]). From its first frame on, the port
/// carries its two reads, whole, and no other byte: the pump side prints no text, and on this
/// kernel the outside program can print none. Nothing here shows that the outside program runs,
/// or what is on the page, which only the debug kernel shows.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn the_guard_s_pump_side_asks_its_two_reads_and_waits_out_a_silent_controller() {
    guard::check(Kernel::Verified).unwrap();
}

/// The same on the debug kernel, and then a second run in which the outside program says what it
/// reads on the status page, through the kernel's console ([`guard::outside_says_the_page`]): the
/// empty page first, then each round's level and pump as the controller answered them, then that
/// the controller is silent, the page's count two higher each time, and nothing else. The debug
/// kernel's console is the controller's line, so there the outside program's lines reach the
/// controller: what this run shows is the page, not that the outside program is kept from the
/// line.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn on_the_debug_kernel_the_outside_program_says_what_the_pump_side_heard() {
    guard::check(Kernel::Debug).unwrap();
}

/// The frames the build tool waits for are the pump guard's own list, and the bytes they hold
/// are the seven the outside program's lines must not have; of printable text, only the digit
/// one is among them.
#[test]
fn a_frame_s_bytes_are_seven_and_one_of_them_is_text() {
    use tentzhen_pump_guard::FRAMES;
    assert_eq!(
        FRAMES,
        [
            [0x01, 0x04, 0x00, 0x00, 0x00, 0x01, 0x31, 0xca],
            [0x01, 0x02, 0x00, 0x00, 0x00, 0x01, 0xb9, 0xca]
        ]
    );
    let in_frames: Vec<u8> = (0..=u8::MAX).filter(|&b| guard::in_a_frame(b)).collect();
    assert_eq!(in_frames, [0x00, 0x01, 0x02, 0x04, 0x31, 0xb9, 0xca]);
    let text: Vec<char> = in_frames
        .iter()
        .map(|&b| b as char)
        .filter(|c| c.is_ascii_graphic() || c.is_ascii_whitespace())
        .collect();
    assert_eq!(text, ['1']);
    for line in [
        guard::page_line(0, None),
        guard::page_line(11, None),
        guard::page_line(2, Some((1234, true))),
        guard::page_line(4_294_967_294, Some((u16::MAX, false))),
        guard::page_line(1_111_111_110, Some((11_111, true))),
    ] {
        assert!(!line.bytes().any(guard::in_a_frame), "{line}");
    }
    assert_eq!(guard::page_line(0, None), "guard: page 0: silent");
    assert_eq!(
        guard::page_line(12, Some((1010, true))),
        "guard: page I2: tank I0I0 mm, pump on"
    );
    assert_eq!(
        guard::page_line(4, Some((900, false))),
        "guard: page 4: tank 900 mm, pump off"
    );
}

/// What the port gives is pulled apart as it comes: everything before the first 0x01 is kept as
/// it came, digits and all; from there every byte a frame has is a frame's, and the frames are
/// read whole, in order, however the bytes are cut and whatever text falls among them; the rest
/// is text. What the threads sent is what follows the last of the marker line, before the first
/// frame and after it, a line cut by a frame joined again; with no marker, nothing is theirs.
#[test]
fn the_port_s_bytes_come_apart_into_boot_frames_and_text() {
    use tentzhen_pump_guard::Read::{PumpRunning, TankLevel};
    let tank_frame = [0x01, 0x04, 0x00, 0x00, 0x00, 0x01, 0x31, 0xca];
    let pump_frame = [0x01, 0x02, 0x00, 0x00, 0x00, 0x01, 0xb9, 0xca];
    let boot =
        b"OpenSBI v1.5\r\nmemory 0x10 0x31\r\ngo\r\nearlier\r\ngo\r\nguard: page 0: silent\r\ngua";
    let mut stream = boot.to_vec();
    stream.extend(&tank_frame[..3]);
    stream.extend(b"rd: page 2: tank I234 mm, pump on\r\n");
    stream.extend(&tank_frame[3..]);
    stream.extend(pump_frame);
    stream.extend(b"guard: page 4");
    stream.extend(tank_frame);
    stream.extend(b": silent\r\nguard: pa");
    for cut in [1, 2, 3, 7, stream.len()] {
        let mut line = guard::Line::default();
        let mut whole = Vec::new();
        for bytes in stream.chunks(cut) {
            whole.extend(line.take(bytes).unwrap());
        }
        assert_eq!(whole, [TankLevel, PumpRunning, TankLevel], "{cut}");
        assert_eq!(line.asked, whole, "{cut}");
        assert_eq!(line.boot, boot, "{cut}");
        assert_eq!(
            line.text, b"rd: page 2: tank I234 mm, pump on\r\nguard: page 4: silent\r\nguard: pa",
            "{cut}"
        );
        let theirs = line.after("go\r\n").unwrap();
        assert_eq!(
            theirs,
            b"guard: page 0: silent\r\nguard: page 2: tank I234 mm, pump on\r\n\
              guard: page 4: silent\r\nguard: pa",
            "{cut}"
        );
        assert_eq!(
            guard::whole_lines(&theirs),
            [
                "guard: page 0: silent",
                "guard: page 2: tank I234 mm, pump on",
                "guard: page 4: silent"
            ],
            "{cut}"
        );
        assert_eq!(line.after("gone\r\n"), None, "{cut}");
        // A marker that comes only after the first frame is not the boot's.
        assert_eq!(line.after("silent\r\nguard: pa"), None, "{cut}");
    }
    assert_eq!(guard::whole_lines(b""), [""; 0]);
    assert_eq!(guard::whole_lines(b"not whole"), [""; 0]);
    assert_eq!(guard::whole_lines(b"\na \r\nb"), ["", "a"]);

    // The reads that became whole are given with the bytes that completed them.
    let mut line = guard::Line::default();
    assert_eq!(line.take(&tank_frame[..7]), Ok(vec![]));
    assert_eq!(line.take(&tank_frame[7..]), Ok(vec![TankLevel]));
    assert_eq!(line.take(&[]), Ok(vec![]));
    let both: Vec<u8> = [pump_frame, tank_frame].concat();
    assert_eq!(line.take(&both), Ok(vec![PumpRunning, TankLevel]));
}

/// A run of frame bytes that is no frame on the list is refused at its first wrong byte: a
/// write's function code, a read of another address, a frame cut short by the next one, and a
/// digit one in text, which is a frame's byte.
#[test]
fn bytes_that_are_no_read_on_the_list_are_refused() {
    let tank_frame = [0x01, 0x04, 0x00, 0x00, 0x00, 0x01, 0x31, 0xca];
    let refused = |bytes: &[u8], says: &str| {
        let mut line = guard::Line::default();
        line.take(&tank_frame).unwrap();
        assert_eq!(line.take(bytes), Err(says.to_string()), "{bytes:02x?}");
    };
    let begins = |sent: &str| {
        format!("after 1 reads the pump side sent {sent}, which begins no read on its list")
    };
    // Function 0x06, a write, is no frame's byte, so it is text, and the address after it is
    // where the frame goes wrong.
    refused(&[0x01, 0x06, 0x00, 0x00], &begins("[01, 00]"));
    refused(&[0x01, 0x04, 0x00, 0x01], &begins("[01, 04, 00, 01]"));
    refused(&[0x01, 0x04, 0x01, 0x04], &begins("[01, 04, 01]"));
    refused(&[0x00], &begins("[00]"));
    refused(b"guard: page 12: silent\n", &begins("[31]"));
    refused(
        &[0x01, 0x02, 0x00, 0x00, 0x00, 0x01, 0x31],
        &begins("[01, 02, 00, 00, 00, 01, 31]"),
    );
}

/// What the port may carry besides frames, once the machine has printed its last line before a
/// thread runs: on the verified kernel nothing, and on the debug kernel whole lines of the
/// outside program's that say a page. Text sent ahead of the first frame is held to it as text
/// after it is, each kernel has its own last line, and a run without that line is refused.
#[test]
fn only_frames_and_the_outside_program_s_page_lines_are_let_through() {
    let loader = "seL4 kernel loader | INFO   Entering kernel\r\n";
    let initializer = "DEBUG [sel4_capdl_initializer::initialize] Starting domain schedule\r\n";
    assert_eq!(guard::last_before_threads(Kernel::Verified), loader);
    assert_eq!(guard::last_before_threads(Kernel::WithFpu), loader);
    assert_eq!(guard::last_before_threads(Kernel::Debug), initializer);
    let with = |ahead: &[u8], text: &[u8]| {
        let mut line = guard::Line::default();
        line.take(format!("OpenSBI\r\n{loader}init\r\n{initializer}").as_bytes())
            .unwrap();
        line.take(ahead).unwrap();
        line.take(&[0x01, 0x04, 0x00, 0x00, 0x00, 0x01, 0x31, 0xca])
            .unwrap();
        line.take(text).unwrap();
        line
    };
    let said = b"guard: page 0: silent\r\nguard: page 2: tank 900 mm, pump off\r\n";
    let (first, second) = said.split_at(30);
    for (ahead, text) in [(&b""[..], &said[..]), (said, b""), (first, second)] {
        assert_eq!(
            guard::only_the_guard_s(&with(ahead, text), Kernel::Debug),
            Ok(())
        );
    }
    assert_eq!(
        guard::only_the_guard_s(&with(b"", b""), Kernel::Debug),
        Ok(())
    );
    // On the verified kernel the initializer's lines are text after the loader's last.
    let quiet = |ahead: &[u8], text: &[u8]| {
        let mut line = guard::Line::default();
        line.take(format!("OpenSBI\r\n{loader}").as_bytes())
            .unwrap();
        line.take(ahead).unwrap();
        line.take(&[0x01, 0x04, 0x00, 0x00, 0x00, 0x01, 0x31, 0xca])
            .unwrap();
        line.take(text).unwrap();
        line
    };
    assert_eq!(
        guard::only_the_guard_s(&quiet(b"", b""), Kernel::Verified),
        Ok(())
    );
    for (ahead, text, all) in [
        (&b""[..], &said[..], &said[..]),
        (said, b"", said),
        (b"x", b"", b"x"),
        (b"", b"\n", b"\n"),
        (b"up\n", b"x", b"up\nx"),
    ] {
        assert_eq!(
            guard::only_the_guard_s(&quiet(ahead, text), Kernel::Verified),
            Err(format!(
                "text on the controller's line: {:?}",
                String::from_utf8_lossy(all)
            ))
        );
    }
    for (ahead, text, other) in [
        (&b""[..], &b"guard: panic\n"[..], "guard: panic\n"),
        (b"guard: pump side up\n", b"", "guard: pump side up\n"),
        (b"", b"guard: page 0: silent\r\nvm fault\n", "vm fault\n"),
        (
            b"guard: page 0: silent\r\n",
            b"guard: page 2",
            "guard: page 2",
        ),
        (b"", b"\n", "\n"),
    ] {
        assert_eq!(
            guard::only_the_guard_s(&with(ahead, text), Kernel::Debug),
            Err(format!("on the controller's line: {other:?}"))
        );
    }
    // Each kernel's run is held to its own last line: the debug kernel's doesn't come on the
    // verified kernel's run, and a run cut before it is refused.
    assert_eq!(
        guard::only_the_guard_s(&quiet(b"", b""), Kernel::Debug),
        Err(format!("the machine never printed {initializer:?}"))
    );
    assert_eq!(
        guard::only_the_guard_s(&guard::Line::default(), Kernel::Verified),
        Err(format!("the machine never printed {loader:?}"))
    );
}

/// The controller's answers are whole Modbus frames, CRC low byte first, and QEMU is started for
/// a conversation with the serial port on its own input and output and no monitor, where a run
/// that only reads uses `-nographic`.
#[test]
fn the_controller_s_answers_are_frames_and_qemu_s_port_is_raw() {
    assert_eq!(guard::framed(&[0x02, 0x07]), [0x02, 0x07, 0x41, 0x12]);
    assert_eq!(guard::tank(1234), guard::framed(&[1, 4, 2, 0x04, 0xd2]));
    assert_eq!(guard::pump(true), guard::framed(&[1, 2, 1, 1]));
    assert_eq!(guard::pump(false), guard::framed(&[1, 2, 1, 0]));

    let built = Built {
        image: "image.elf".into(),
        at: None,
        stub: "stub.bin".into(),
        dir: ".".into(),
        probes: vec![],
        counters: vec![],
    };
    let reading = qemu_args(&built);
    let talking = guard::qemu_args(&built);
    let at = reading.iter().position(|a| a == "-nographic").unwrap();
    assert_eq!(talking[..at], reading[..at]);
    assert_eq!(
        talking[at..at + 6],
        ["-display", "none", "-monitor", "none", "-serial", "stdio"]
    );
    assert_eq!(talking[at + 6..], reading[at + 1..]);
}

/// A read asked again after a silence is held to the watch's patience, which is the partition
/// program's own number, and one asked again after a refused reply to less: the first may be seen
/// 50 ms early and no earlier, and the second is to come 50 ms or more before the patience ends.
#[test]
fn a_silence_is_held_to_the_patience_and_a_refusal_to_less() {
    let source = include_str!("../../guard1/src/main.rs");
    assert!(source.contains("\nconst PATIENCE_MS: u64 = 500;\n"));
    assert_eq!(guard::PATIENCE, Duration::from_millis(500));
    assert_eq!(guard::SLACK, Duration::from_millis(50));

    let asked = Instant::now();
    let after = |ms| asked + Duration::from_millis(ms);
    for ms in [450, 500, 5500, 60_000] {
        assert_eq!(guard::waited_out(asked, after(ms), "a read"), Ok(()));
    }
    for ms in [1, 200, 449] {
        assert_eq!(
            guard::waited_out(asked, after(ms), "a read"),
            Err(format!(
                "a read: asked again after {ms}ms, with a patience of 500ms"
            ))
        );
    }
    // A read seen before the one it follows waited no time at all.
    assert!(guard::waited_out(after(500), asked, "a read").is_err());
    assert_eq!(guard::at_once(after(500), asked, "a reply"), Ok(()));
    for ms in [0, 200, 449] {
        assert_eq!(guard::at_once(asked, after(ms), "a reply"), Ok(()));
    }
    for ms in [450, 500, 999] {
        assert_eq!(
            guard::at_once(asked, after(ms), "a reply"),
            Err(format!(
                "a reply: asked again only after {ms}ms, with a patience of 500ms"
            ))
        );
    }
}

/// A read that follows an answer is held to the watch's gap, which is the partition program's
/// own number, three ticks of a clock in whole milliseconds: it is to be seen more than 2 ms
/// after the build tool began to send the answer. At 2 ms and sooner it is refused, and a read
/// seen before the answer was sent is too.
#[test]
fn a_read_after_an_answer_is_held_to_the_gap() {
    let source = include_str!("../../guard1/src/main.rs");
    assert!(source.contains("\nconst GAP_MS: u64 = 3;\n"));
    assert!(source.contains("Watch::new(controller, clock, PATIENCE_MS, GAP_MS)"));
    assert!(source.contains("self.0.nanoseconds() / 1_000_000"));
    assert_eq!(guard::GAP, Duration::from_millis(3));
    assert_eq!(guard::QUIET, Duration::from_millis(2));

    let answered = Instant::now();
    let after = |us| answered + Duration::from_micros(us);
    for us in [2001, 3000, 500_000] {
        assert_eq!(guard::rested(answered, after(us), "read 4"), Ok(()));
    }
    for (us, said) in [(2000, "2ms"), (1999, "1.999ms"), (150, "150µs"), (0, "0ns")] {
        assert_eq!(
            guard::rested(answered, after(us), "read 4"),
            Err(format!(
                "read 4 came {said} after the answer before it, with a gap of 3ms"
            ))
        );
    }
    assert!(guard::rested(after(5000), answered, "read 4").is_err());
}

/// Each of the pump guard's systems is built under its own name, all three from the guard's one
/// partition program; the guard and its Takeover are checked against the guard's policy, and the
/// Takeover's control against its own, which is another. None has lines to wait for on any
/// kernel: a run that only reads is refused for each before anything is built, since their runs
/// are conversations ([`guard::check`]). The guard and its Takeover are run on the verified and
/// the debug kernel, and the control on the verified kernel alone.
#[test]
fn the_guard_s_systems_have_their_own_names_and_no_run_that_only_reads() {
    use System::{Guard1, Guard1Breached, Guard1Takeover};
    let names = [Guard1, Guard1Takeover, Guard1Breached].map(System::name);
    assert_eq!(names, ["guard1", "guard1-takeover", "guard1-breached"]);
    for system in [Guard1, Guard1Takeover, Guard1Breached] {
        assert!(system.is_the_guard_s());
        assert_eq!(system.partition(), "tentzhen-guard1");
        for kernel in [Kernel::Verified, Kernel::WithFpu, Kernel::Debug] {
            assert_eq!(system.markers(kernel, &[], &[]), None);
            assert_eq!(
                build_and_boot(kernel, system),
                Err(format!(
                    "{}'s run is a conversation with its controller: guard::check",
                    system.name()
                ))
            );
        }
        assert!(system.runs_on(Kernel::Verified));
        assert!(!system.runs_on(Kernel::WithFpu));
    }
    assert!(!System::Step0.is_the_guard_s() && !System::Step1.is_the_guard_s());
    for guard in [Guard1, Guard1Takeover] {
        assert_eq!(guard.policy(Machine::Virt), policy::GUARD1);
        assert_eq!(guard.policy(Machine::Star64), policy::GUARD1_STAR64);
    }
    assert_eq!(
        Guard1Breached.policy(Machine::Virt),
        policy::GUARD1_BREACHED
    );
    assert_eq!(
        Guard1Breached.policy(Machine::Star64),
        policy::GUARD1_BREACHED_STAR64
    );
    for machine in [Machine::Virt, Machine::Star64] {
        assert_eq!(System::Step0.policy(machine), policy::STEP0);
        assert_eq!(System::Step1.policy(machine), policy::STEP1);
    }
    assert_ne!(policy::GUARD1, policy::GUARD1_BREACHED);
    assert_ne!(policy::GUARD1, policy::GUARD1_STAR64);
    assert_ne!(policy::GUARD1_STAR64, policy::GUARD1_BREACHED_STAR64);
    assert_ne!(policy::GUARD1_BREACHED, policy::GUARD1_BREACHED_STAR64);
    assert_ne!(policy::GUARD1, policy::STEP1);
    assert!(Guard1.runs_on(Kernel::Debug) && Guard1Takeover.runs_on(Kernel::Debug));
    assert!(!Guard1Breached.runs_on(Kernel::Debug));
    assert!(System::Step0.runs_on(Kernel::WithFpu) && !System::Step1.runs_on(Kernel::WithFpu));
}

/// Stage 1's Takeover on QEMU, on the verified kernel (`docs/pump-guard.md`, "The stages"): with
/// the outside program swapped for threads that each try one thing it is not allowed, under the
/// guard's own policy, the controller's line carries what it does with the honest one
/// ([`guard::takeover`]): the same reads through the same conversation, its silences waited out,
/// and no other byte. What the threads try is the description's list
/// (`the_takeover_swaps_the_outside_program_s_thread_for_eleven_and_nothing_else`, in
/// `tentzhen-system`), not everything. On this kernel nothing shows that they ran:
/// [`a_guard_whose_outside_partition_holds_the_port_fails_the_takeover_s_check`] and the debug
/// kernel's run do.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn with_the_outside_program_swapped_the_line_carries_the_same_reads() {
    guard::takeover(Kernel::Verified).unwrap();
}

/// The Takeover on the debug kernel, which reports a fault no handler takes: each thread's try is
/// reported stopped, in the threads' order, by its thread's name ([`guard::reports`]). Each store
/// and each load faults at its own address: the status page where the outside partition maps it
/// to read, the port where the pump side maps it, and the port and the clock in the kernel's
/// window onto memory. The read of `time` is refused, at that read. Each call on an empty slot is
/// answered as a call on a null capability, and the call on no slot is a capability fault, at a
/// system call. The console's thread prints its line, as any thread can on this kernel, and
/// stops at its breakpoint. No thread says its try returned.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn on_the_debug_kernel_each_thing_the_swapped_program_tries_is_stopped() {
    guard::takeover(Kernel::Debug).unwrap();
}

/// The Takeover's control, on the verified kernel: the same threads in an outside partition that
/// holds the controller's port, under a policy that allows it. The thread that stores a byte at
/// the port reaches it, and the check the Takeover is held to fails with that byte on the
/// controller's line ([`guard::breached`]). So that check sees a store that reaches the port, and
/// the Takeover's threads run on the verified kernel.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn a_guard_whose_outside_partition_holds_the_port_fails_the_takeover_s_check() {
    guard::breached().unwrap();
}

fn attempt(name: &str, role: u64, at: u64) -> tentzhen_system::Attempt {
    tentzhen_system::Attempt {
        tcb: format!("outside_tcb_{name}"),
        role,
        at,
    }
}

/// [`partition_image`] with one more executable segment, at 0x14000: `ecall`, then `ebreak`.
fn partition_image_with_calls() -> (Image, Vec<u8>) {
    let (mut image, mut elf) = partition_image();
    let at = elf.len() as u64;
    elf.extend(guard::ECALL.to_le_bytes());
    elf.extend(guard::EBREAK.to_le_bytes());
    image.segments.push(tentzhen_system::Segment {
        vaddr: 0x14000,
        mem_size: 8,
        offset: at,
        file_size: 8,
        read: true,
        write: false,
        execute: true,
    });
    (image, elf)
}

/// What the debug kernel is to print for the Takeover's threads, written out: for each thread, in
/// the list's order, the four lines of a fault no handler takes, with the fault as seL4 prints it
/// and the thread's name. A store's fault has status 7 and a load's 5, each at its address; the
/// read of `time` is exception 2; the call's is a capability fault at pointer 2, the first past
/// the CNode's two slots; the console's thread's line comes before its breakpoint's report,
/// exception 3; the thread that spins has none. A role that is no try of the Takeover's is
/// refused. The numbers the threads' program shares with these checks are each held to what it
/// is.
#[test]
fn the_takeover_s_reports_are_each_thread_s_fault_in_its_name() {
    use tentzhen_partition_abi as abi;
    let roles = [
        abi::ROLE_TAKEOVER_STORE,
        abi::ROLE_TAKEOVER_LOAD,
        abi::ROLE_TAKEOVER_TIME,
        abi::ROLE_TAKEOVER_CALL,
        abi::ROLE_TAKEOVER_CONSOLE,
        abi::ROLE_TAKEOVER_SPIN,
    ];
    assert_eq!(roles, [8, 9, 10, 11, 12, 13]);
    assert_eq!((abi::TAKEOVER_SLOTS, abi::TAKEOVER_CPTR), (2, 2));
    // What the threads' program and these checks both read, each held to its number: `time`, the
    // system call below seL4's last, seL4's error for an empty slot, and where a label starts.
    assert_eq!(abi::TAKEOVER_COUNTER, 0xc01);
    assert_eq!(abi::TAKEOVER_SYSCALL, -9);
    assert_eq!(abi::TAKEOVER_REFUSED, 2);
    assert_eq!(abi::TAKEOVER_LABEL_SHIFT, 12);
    let unhandled = |fault: &str, name: &str| {
        [
            "Caught cap fault in send phase at address 0".to_string(),
            "while trying to handle:".to_string(),
            fault.to_string(),
            format!("in thread {{hex}} \"outside_tcb_{name}\" at address {{hex}}"),
        ]
    };
    let attempts = [
        attempt("write_page", 8, 0x64000),
        attempt("read_port_window", 9, 0xffff_ffc0_1000_0000),
        attempt("spin", 13, 0),
        attempt("time", 10, 0),
        attempt("call", 11, 0),
        attempt("console", 12, 0),
    ];
    let mut expected = Vec::new();
    expected.extend(unhandled(
        "vm fault on data at address 0x64000 with status 0x7",
        "write_page",
    ));
    expected.extend(unhandled(
        "vm fault on data at address 0xffffffc010000000 with status 0x5",
        "read_port_window",
    ));
    expected.extend(unhandled("user exception 0x2 code 0", "time"));
    expected.extend(unhandled("cap fault in send phase at address 0x2", "call"));
    expected.push("guard: takeover: the console takes a byte from any thread".to_string());
    expected.extend(unhandled("user exception 0x3 code 0", "console"));
    assert_eq!(guard::reports(&attempts), Ok(expected));
    assert_eq!(guard::reports(&[]), Ok(vec![]));
    assert_eq!(
        guard::reports(&[attempt("write_page", 8, 0x64000), attempt("main", 7, 0)]),
        Err("outside_tcb_main: role 7 is no try of the Takeover's".to_string())
    );
    assert_eq!(
        guard::TAKEOVER_FORBIDDEN,
        ["returned", "panic", "unknown role", "fault", "guard: page"]
    );
}

/// On the debug kernel the kernel's reports and the pump side's frames come down one line. What
/// the threads and the kernel printed is what follows the first marker line with each whole frame
/// taken out, wherever it falls, a digit one in the text left alone; a frame cut in two by text
/// stays, both halves; and with no marker there is nothing.
#[test]
fn on_the_debug_kernel_whole_frames_are_taken_out_of_the_text() {
    let tank = [0x01, 0x04, 0x00, 0x00, 0x00, 0x01, 0x31, 0xca];
    let pump = [0x01, 0x02, 0x00, 0x00, 0x00, 0x01, 0xb9, 0xca];
    let mut raw = b"boot 0x11\r\ngo\r\n".to_vec();
    raw.extend(tank);
    raw.extend(b"vm fault at 0x15000 with status 0x7\r\nin thr");
    raw.extend(pump);
    raw.extend(tank);
    raw.extend(b"ead 0x1 \"a\" at address 0x11d70\r\ngo\r\ncut ");
    raw.extend(&tank[..5]);
    raw.extend(b"here");
    raw.extend(&tank[5..]);
    let mut text = b"vm fault at 0x15000 with status 0x7\r\nin thread 0x1 \"a\" at address \
                     0x11d70\r\ngo\r\ncut "
        .to_vec();
    text.extend(&tank[..5]);
    text.extend(b"here");
    text.extend(&tank[5..]);
    assert_eq!(guard::text_among_frames(&raw, "go\r\n"), Some(text));
    assert_eq!(guard::text_among_frames(&raw, "gone\r\n"), None);
    assert_eq!(guard::text_among_frames(b"go\r\n", "go\r\n"), Some(vec![]));
    let mut only_a_frame = b"go\r\n".to_vec();
    only_a_frame.extend(pump);
    assert_eq!(
        guard::text_among_frames(&only_a_frame, "go\r\n"),
        Some(vec![])
    );
}

/// The calling thread's calls on its CNode's two slots are held to the kernel's own word, in the
/// thread's name, one line for each slot's pointer: the check fails when either line is missing,
/// when it is in another thread's name, and when it is another message. An attempt that is no
/// call asks for none.
#[test]
fn the_calling_thread_is_held_to_the_kernel_s_word_on_each_slot() {
    let said = |tcb: &str, what: &str| {
        format!(
            "\u{1b}[0m\u{1b}[1m<<\u{1b}[0m\u{1b}[32mseL4(CPU 0)\u{1b}[0m\u{1b}[1m \
             [decodeInvocation/664 T0xffffffc080272600 \"{tcb}\" @11e88]: {what}>>\u{1b}[0m"
        )
    };
    let null = |tcb: &str, slot: u8| said(tcb, &format!("Attempted to invoke a null cap #{slot}."));
    let call = [attempt("time", 10, 0), attempt("call", 11, 0)];
    let check = |lines: &[String]| guard::called_each_slot(lines, &call);
    let both = [null("outside_tcb_call", 0), null("outside_tcb_call", 1)];
    assert_eq!(check(&both), Ok(()));
    assert_eq!(
        guard::called_each_slot(&[], &[attempt("time", 10, 0)]),
        Ok(())
    );
    let never = |slot: u8| {
        Err(format!(
            "the kernel never said outside_tcb_call called its empty slot {slot}"
        ))
    };
    assert_eq!(check(&both[..1]), never(1));
    assert_eq!(check(&both[1..]), never(0));
    assert_eq!(check(&[]), never(0));
    assert_eq!(
        check(&[null("outside_tcb_call", 0), null("outside_tcb_time", 1)]),
        never(1)
    );
    assert_eq!(
        check(&[null("outside_tcb_call", 0), null("outside_tcb_call", 10)]),
        never(1)
    );
    let other = said("outside_tcb_call", "Invocation of invalid cap #1.");
    assert_eq!(check(&[null("outside_tcb_call", 0), other]), never(1));
}

/// Three of the Takeover's threads are held to where the kernel says they stopped: the one that
/// reads `time` at a read of `time` and no other counter, the one that calls at a system call,
/// and the console's at a breakpoint, compressed or not. Each fails at another's place, and with
/// no report in its name; a store or a load is held to nothing here ([`partition_image`]).
#[test]
fn the_takeover_s_threads_are_held_to_where_they_stopped() {
    // `csrr a1, cycle`, `csrr a1, time`, `csrr a1, instret`, `c.ebreak`, then, in a segment that
    // isn't executable, `csrr a1, cycle`.
    let (image, elf) = partition_image_with_calls();
    assert_eq!(
        (guard::ECALL, guard::EBREAK, guard::C_EBREAK),
        (0x73, 0x0010_0073, 0x9002)
    );
    let threads = [
        attempt("write_page", 8, 0x64000),
        attempt("time", 10, 0),
        attempt("call", 11, 0),
        attempt("console", 12, 0),
    ];
    let report = |name: &str, at: &str| {
        format!("in thread 0xffffffc080272200 \"outside_tcb_{name}\" at address {at}")
    };
    let check = |time: &str, call: &str, console: &str| {
        let lines = [
            report("write_page", "0x13000"),
            report("time", time),
            report("call", call),
            report("console", console),
        ];
        guard::stopped_where_they_try(&lines, &threads, &image, &elf)
    };
    assert_eq!(check("0x11004", "0x14000", "0x1100c"), Ok(()));
    assert_eq!(check("0x11004", "0x14000", "0x14004"), Ok(()));
    let not_at = |name: &str, at: &str, word: &str, its: &str| {
        Err(format!(
            "outside_tcb_{name} stopped at {at}, at {word}, not at its {its}"
        ))
    };
    assert_eq!(
        check("0x11000", "0x14000", "0x1100c"),
        not_at("time", "0x11000", "0xc00025f3", "read of time")
    );
    assert_eq!(
        check("0x14000", "0x14000", "0x1100c"),
        not_at("time", "0x14000", "0x73", "read of time")
    );
    assert_eq!(
        check("0x11004", "0x14004", "0x1100c"),
        not_at("call", "0x14004", "0x100073", "system call")
    );
    assert_eq!(
        check("0x11004", "0x14000", "0x14000"),
        not_at("console", "0x14000", "0x73", "breakpoint")
    );
    assert_eq!(
        check("0x11004", "0x14000", "0x11004"),
        not_at("console", "0x11004", "0xc01025f3", "breakpoint")
    );
    assert_eq!(
        guard::stopped_where_they_try(&[report("time", "0x11004")], &threads, &image, &elf),
        Err("no report in outside_tcb_call's name".to_string())
    );
    assert_eq!(
        guard::stopped_where_they_try(&[], &threads[..1], &image, &elf),
        Ok(())
    );
}

/// What the Takeover's control is to fail the check with is the byte its thread stores, a capital
/// U, which is no byte of a frame, as text on the controller's line; and the check says exactly
/// that of a line that carried a frame and that byte. The control's verdict on a line
/// ([`guard::breach_is_seen`]) passes that line alone: not the frame with no byte after it, and
/// not the byte with another after it, each refused with what the check gave and the log's
/// place.
#[test]
fn the_control_s_breach_is_the_stored_byte_on_the_line() {
    assert_eq!(tentzhen_partition_abi::TAKEOVER_BYTE, b'U');
    assert!(!guard::in_a_frame(b'U'));
    assert_eq!(guard::breach(), "text on the controller's line: \"U\"");
    let mut line = guard::Line::default();
    line.take(b"seL4 kernel loader | INFO   Entering kernel\r\n")
        .unwrap();
    line.take(&[0x01, 0x04, 0x00, 0x00, 0x00, 0x01, 0x31, 0xca])
        .unwrap();
    assert_eq!(guard::only_the_guard_s(&line, Kernel::Verified), Ok(()));
    let log = Path::new("a log");
    let verdict = |line: &guard::Line| guard::breach_is_seen(line, Kernel::Verified, log);
    let refused = |gave: &str| {
        Err(format!(
            "the control was to fail the check with \"text on the controller's line: \
             \\\"U\\\"\", and gave {gave} (a log)"
        ))
    };
    assert_eq!(verdict(&line), refused("Ok(())"));
    line.take(b"U").unwrap();
    assert_eq!(
        guard::only_the_guard_s(&line, Kernel::Verified),
        Err(guard::breach())
    );
    assert_eq!(verdict(&line), Ok(()));
    line.take(b"U").unwrap();
    assert_eq!(
        verdict(&line),
        refused("Err(\"text on the controller's line: \\\"UU\\\"\")")
    );
}

/// The pump guard's stage 1 on QEMU with the simulated well as its controller, on the verified
/// kernel ([`guard::well`]): the pump side asks its two reads, round after round, of a well
/// whose tank drains, whose pump starts, fills it and stops, 83 rounds
/// ([`the_well_s_rounds_go_through_a_pump_start_and_a_stop`]); the build tool gives each read
/// the well's own answer, and then none, and the tank is asked again once the watch's patience
/// has run out. Each read that follows an answer comes more than 2 ms after it, and the port
/// carries the reads, whole, and no other byte. What the pump side put on the page is not seen
/// on this kernel. The well is a simulation in the build tool; nothing is connected to a
/// controller.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn the_guard_reads_the_simulated_well_through_a_pump_start_and_a_stop() {
    guard::well(Kernel::Verified).unwrap();
}

/// The same on the debug kernel, where the outside program says each page it reads: the empty
/// page, then each of the 83 rounds' with the level and the pump the well had in that round,
/// the count two higher each time, and then silent; and nothing else. So what the well answered
/// came through QEMU's port, the pump side's driver and watch, the page and the outside
/// program's reading of it, each round. The answers' bytes are 151 values of the 256, a line
/// feed, a carriage return, XON, XOFF, an escape, 0x00, 0x03 and 0xFF among them.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn on_the_debug_kernel_the_outside_program_says_the_well_s_level_and_pump() {
    guard::well(Kernel::Debug).unwrap();
}

/// The rounds the well is played for, from the bench's well 10 mm above the level at which its
/// pump starts, five minutes of the well's time to a round: 83 rounds. The pump is off for two,
/// runs from the third to the eightieth, and is off for the last three. The level is 2135 mm,
/// then 2126 mm, never lower, and 5747 mm in the first round after the pump has stopped, never
/// higher. Each round's answers are the well's own to the watch's two frames, and they are the
/// frames the build tool's own framing gives for the round's level and pump. Their bytes are
/// 151 values, with the ones a terminal would take for itself among them.
#[test]
fn the_well_s_rounds_go_through_a_pump_start_and_a_stop() {
    assert_eq!(guard::WELL_STEP_S, 300);
    assert_eq!(guard::WELL_ABOVE_START_M, 0.010);
    assert_eq!(guard::WELL_ROUNDS_AFTER_STOP, 3);
    let well = guard::bench_well();
    assert_eq!((well.level_register(), well.pump_running()), (2135, false));
    assert_eq!(well.time_s(), 0.0);

    let rounds = guard::well_rounds(well).unwrap();
    assert_eq!(rounds.len(), 83);
    let running: Vec<usize> = (0..rounds.len()).filter(|&i| rounds[i].running).collect();
    assert_eq!(running, (2..=79).collect::<Vec<_>>());
    let levels: Vec<u16> = rounds.iter().map(|r| r.millimetres).collect();
    assert_eq!(levels[..4], [2135, 2126, 2170, 2221]);
    assert_eq!(levels[78..], [5704, 5728, 5747, 5711, 5675]);
    assert_eq!(levels.iter().min(), Some(&2126));
    assert_eq!(levels.iter().max(), Some(&5747));
    // The level rises while the pump runs, round on round, and falls while it doesn't.
    for at in 3..=79 {
        assert!(levels[at] > levels[at - 1], "{at}");
    }
    assert!(levels[1] < levels[0] && levels[81] < levels[80] && levels[82] < levels[81]);

    let mut bytes = BTreeSet::new();
    for round in &rounds {
        assert_eq!(round.tank, guard::tank(round.millimetres));
        assert_eq!(round.pump, guard::pump(round.running));
        bytes.extend(round.tank.iter().chain(&round.pump).copied());
    }
    assert_eq!(bytes.len(), 151);
    for byte in [
        0x00, 0x03, 0x04, 0x0a, 0x0d, 0x11, 0x13, 0x1b, 0x1c, 0x7f, 0xff,
    ] {
        assert!(bytes.contains(&byte), "{byte:#04x}");
    }
}

/// A well whose pump never starts and stops is refused once 200 rounds have passed: one whose
/// pump is never to stop, and one that is never to start.
#[test]
fn a_well_whose_pump_does_not_start_and_stop_is_refused() {
    use tentzhen_well::{Levels, Site, Well};
    assert_eq!(guard::WELL_ROUNDS_AT_MOST, 200);
    let refused = Err("the well's pump has not started and stopped in 200 rounds".to_string());
    let never_stops = Levels {
        on_below_m: 2.125,
        off_above_m: 1000.0,
    };
    let never_starts = Levels {
        on_below_m: -1.0,
        off_above_m: 5.75,
    };
    for levels in [never_stops, never_starts] {
        let well = Well::new(Site::bench(), levels, 2.135);
        assert_eq!(guard::well_rounds(well), refused);
    }
}

/// Stage 1's Guard off on QEMU, on the verified kernel ([`guard::guard_off`]). The guard's image
/// is booted 36 times. Each time the pump side's reads are answered by three simulated
/// controllers at once, the bench's and two made to depend on the guard, which give the same
/// answers; then the controllers are given part of a frame, from none of its bytes to all eight,
/// of the tank's read or the pump's, in the round before the well's pump starts or the round
/// after; QEMU is stopped; and each well runs on two days of its own time. The bench's
/// controller keeps the tank between its levels every time. The controller that waits for the
/// rest of a frame loses it the 28 times it is left with part of one, and the one that stops its
/// pump unasked loses it all 36. Every tally is the one the same play gives with the pump side's
/// listed frames and no guard, to the last bit.
///
/// It is the controllers that are given part of a frame. The guard is stopped whole: the frame
/// had left QEMU's port before QEMU was stopped.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn with_the_guard_stopped_at_each_byte_of_a_frame_the_bench_s_tank_stays_between_its_levels() {
    use tentzhen_pump_guard::Read::{PumpRunning, TankLevel};
    use tentzhen_well::Levels;
    let on_qemu = guard::guard_off().unwrap();
    assert_eq!(on_qemu.len(), 36);
    let tallies: Vec<_> = on_qemu.iter().map(|s| (s.cut, s.tallies)).collect();
    assert_eq!(
        tallies,
        guard::guard_off_listed(&guard::GUARD_OFF_ROUNDS).unwrap()
    );
    // What the port had given at each stop: the two reads of each round before, and of the
    // stop's round the tank's read, and the pump's if that is where the guard was stopped.
    for stop in &on_qemu {
        let mut asked = [TankLevel, PumpRunning].repeat(stop.cut.round);
        asked.push(TankLevel);
        if stop.cut.read == PumpRunning {
            asked.push(PumpRunning);
        }
        assert_eq!(stop.asked, asked, "{:?}", stop.cut);
    }
    let lost = |program: usize| {
        on_qemu
            .iter()
            .filter(|s| !guard::kept_the_tank(&s.tallies[program], Levels::bench()))
            .count()
    };
    assert_eq!([lost(0), lost(1), lost(2)], [0, 28, 36]);
}

/// Where the guard is stopped in a round: at the tank's read and then the pump's, with none of
/// the frame's bytes taken, then one, up to all eight. 18 places a round; the run on QEMU has
/// the round before the well's pump starts and the round after, so 36.
#[test]
fn the_guard_is_stopped_at_each_count_of_each_frame_s_bytes() {
    use guard::Cut;
    use tentzhen_pump_guard::Read::{PumpRunning, TankLevel};
    assert_eq!(guard::GUARD_OFF_ROUNDS, [1, 2]);
    let rounds = guard::well_rounds(guard::bench_well()).unwrap();
    assert!(!rounds[1].running && rounds[2].running);
    let cuts = guard::cuts(&guard::GUARD_OFF_ROUNDS);
    let mut want = Vec::new();
    for round in [1, 2] {
        for read in [TankLevel, PumpRunning] {
            for bytes in [0, 1, 2, 3, 4, 5, 6, 7, 8] {
                want.push(Cut { round, read, bytes });
            }
        }
    }
    assert_eq!(cuts, want);
    assert_eq!(cuts.len(), 36);
    assert_eq!(guard::cuts(&[]), []);
}

/// Stage 1's Guard off with the pump side's listed frames and no guard, in seven of the well's
/// 83 rounds: the first, the one before the pump starts, the one after, one in the middle of the
/// fill, the last with the pump running, the first after it stops, and the last. 126 places.
///
/// - The bench's controller keeps the tank between its levels at each, and its well is, to the
///   last bit, a well that ran the same time with nothing on its line.
/// - The controller that waits for the rest of a frame keeps the tank where it is left with no
///   part of one, 28 places, and loses it at the other 98: with the pump off the tank runs dry
///   and demand goes unmet, and with the pump on the tank fills to its top and spills.
/// - The controller that stops its pump unasked loses the tank at all 126: it runs dry, having
///   started its pump once at the most.
#[test]
fn stopped_at_each_byte_the_bench_s_controller_keeps_the_tank_and_the_two_others_lose_it() {
    use tentzhen_well::{Levels, Program};
    let levels = Levels::bench();
    assert_eq!(guard::GUARD_OFF_S, 172_800);
    assert_eq!(guard::UNASKED_S, 900.0);
    assert_eq!(
        guard::programs(),
        [
            Program::Bench,
            Program::WaitsForTheFrame,
            Program::StopsUnasked { within_s: 900.0 }
        ]
    );
    let rounds = [0, 1, 2, 40, 79, 80, 82];
    let plan = guard::well_rounds(guard::bench_well()).unwrap();
    assert_eq!(plan.len(), 83);
    let all = guard::guard_off_listed(&rounds).unwrap();
    assert_eq!(all.len(), 126);

    let (mut waits_kept, mut dry, mut spilled) = (0, 0, 0);
    for (cut, [bench, waits, stops]) in &all {
        assert!(guard::kept_the_tank(bench, levels), "{cut:?}");

        let mut alone = guard::bench_well();
        alone.run(guard::WELL_STEP_S * cut.round as u32);
        alone.forget_tally();
        alone.run(guard::GUARD_OFF_S);
        let mut stopped = guard::stops_at(&mut guard::Listed, *cut).unwrap();
        guard::after_the_stop(&mut stopped[0]);
        assert_eq!(stopped[0].well(), &alone, "{cut:?}");
        assert_eq!(*bench, alone.tally(), "{cut:?}");

        let part = (1..8).contains(&cut.bytes);
        assert_eq!(guard::kept_the_tank(waits, levels), !part, "{cut:?}");
        if !part {
            assert_eq!(waits, bench, "{cut:?}");
            waits_kept += 1;
        } else if plan[cut.round].running {
            assert_eq!((waits.highest_m, waits.unmet_m3), (6.0, 0.0), "{cut:?}");
            assert!(waits.spilled_m3 > 0.0 && waits.starts == 0, "{cut:?}");
            spilled += 1;
        } else {
            assert_eq!((waits.lowest_m, waits.spilled_m3), (0.0, 0.0), "{cut:?}");
            assert!(waits.unmet_m3 > 0.0 && waits.starts == 0, "{cut:?}");
            dry += 1;
        }

        assert!(!guard::kept_the_tank(stops, levels), "{cut:?}");
        assert_eq!((stops.lowest_m, stops.spilled_m3), (0.0, 0.0), "{cut:?}");
        // It may start its pump once, in the 900 s it still runs it.
        assert!(stops.unmet_m3 > 0.0 && stops.starts <= 1, "{cut:?}");
    }
    assert_eq!((waits_kept, dry, spilled), (28, 56, 42));
}

/// What the guard is given up to a stop: the well's own answer to each whole frame before it,
/// in order, as in the well's plan, and nothing for the frame it is stopped in, whole or not.
/// A guard whose frame the controllers don't answer is refused, since nothing then says the
/// three were given the same.
#[test]
fn the_guard_is_given_the_well_s_answers_up_to_the_stop_and_nothing_after() {
    use guard::{Cut, Guard};
    use tentzhen_pump_guard::FRAMES;
    use tentzhen_pump_guard::Read::{self, PumpRunning, TankLevel};

    #[derive(Default)]
    struct Heard {
        asked: Vec<Read>,
        heard: Vec<Vec<u8>>,
        spoiled: Option<usize>,
    }
    impl Guard for Heard {
        fn sends(&mut self, read: Read) -> Result<Vec<u8>> {
            self.asked.push(read);
            let mut frame = FRAMES[read as usize].to_vec();
            if self.spoiled == Some(self.asked.len()) {
                frame[7] ^= 1;
            }
            Ok(frame)
        }
        fn hears(&mut self, answer: &[u8]) -> Result<()> {
            self.heard.push(answer.to_vec());
            Ok(())
        }
    }

    let plan = guard::well_rounds(guard::bench_well()).unwrap();
    let before: Vec<Vec<u8>> = plan[..3]
        .iter()
        .flat_map(|r| [r.tank.clone(), r.pump.clone()])
        .collect();
    for (read, bytes, heard) in [
        (TankLevel, 0, 6),
        (TankLevel, 5, 6),
        (TankLevel, 8, 6),
        (PumpRunning, 0, 7),
        (PumpRunning, 8, 7),
    ] {
        let mut guard = Heard::default();
        let cut = Cut {
            round: 3,
            read,
            bytes,
        };
        let controllers = guard::stops_at(&mut guard, cut).unwrap();
        assert_eq!(guard.asked.len(), heard + 1, "{cut:?}");
        assert_eq!(guard.asked[..2], [TankLevel, PumpRunning]);
        let mut want = before.clone();
        if heard == 7 {
            want.push(plan[3].tank.clone());
        }
        assert_eq!(guard.heard, want, "{cut:?}");
        // Each well has run three rounds, and not a second since.
        for controller in &controllers {
            assert_eq!(controller.well().time_s(), 900.0);
            assert_eq!(controller.well().level_register(), plan[3].millimetres);
        }
    }

    // Three controllers that don't give the same answer are refused at the first frame they
    // differ on, and the guard is given none of the answers to it.
    let mut differ =
        guard::programs().map(|p| tentzhen_well::Controller::new(guard::bench_well(), p));
    differ[2] = tentzhen_well::Controller::new(
        tentzhen_well::Well::new(
            tentzhen_well::Site::bench(),
            tentzhen_well::Levels::bench(),
            2.135 + 0.001,
        ),
        guard::programs()[2],
    );
    let mut heard = Heard::default();
    let cut = Cut {
        round: 3,
        read: PumpRunning,
        bytes: 8,
    };
    assert_eq!(
        guard::plays(&mut heard, &mut differ, cut),
        Err(format!(
            "round 0, TankLevel: the controllers answered {0:02x?}, {0:02x?} and {1:02x?}",
            Some(guard::tank(2135)),
            Some(guard::tank(2136))
        ))
    );
    assert_eq!(heard.heard, [[0u8; 0]; 0]);
    // The odd one out as the second, and then as the first.
    differ.swap(1, 2);
    assert!(guard::plays(&mut Heard::default(), &mut differ, cut).is_err());
    differ.swap(0, 1);
    assert!(guard::plays(&mut Heard::default(), &mut differ, cut).is_err());

    let mut spoiled = Heard {
        spoiled: Some(4),
        ..Heard::default()
    };
    let cut = Cut {
        round: 3,
        read: TankLevel,
        bytes: 3,
    };
    assert_eq!(
        guard::stops_at(&mut spoiled, cut).map(|_| ()),
        Err("round 1, PumpRunning: the controllers answered None, None and None".to_string())
    );
    assert_eq!(spoiled.heard, before[..3]);
}

/// The tank is kept when it has stayed within one second's flow of its two settings, spilled
/// nothing, left no demand unmet, and been down to the lower setting and up to the upper one
/// with the pump starting: each of the seven, on its own, loses it.
#[test]
fn the_tank_is_kept_only_between_its_levels_with_nothing_spilled_or_unmet() {
    use tentzhen_well::{Levels, Tally};
    let levels = Levels::bench();
    let kept = Tally {
        starts: 1,
        pumped_m3: 300.0,
        served_m3: 300.0,
        unmet_m3: 0.0,
        spilled_m3: 0.0,
        lowest_m: 2.125,
        highest_m: 5.75,
        shortest_rest_s: None,
    };
    assert!(guard::kept_the_tank(&kept, levels));
    let edge = Tally {
        lowest_m: 2.125 - 0.000_199,
        highest_m: 5.75 + 0.000_199,
        starts: 9,
        ..kept
    };
    assert!(guard::kept_the_tank(&edge, levels));
    for (why, lost) in [
        (
            "too low",
            Tally {
                lowest_m: 2.125 - 0.0002,
                ..kept
            },
        ),
        (
            "too high",
            Tally {
                highest_m: 5.75 + 0.0002,
                ..kept
            },
        ),
        (
            "spilled",
            Tally {
                spilled_m3: 0.001,
                ..kept
            },
        ),
        (
            "unmet",
            Tally {
                unmet_m3: 0.001,
                ..kept
            },
        ),
        ("no start", Tally { starts: 0, ..kept }),
        (
            "never down to the lower setting",
            Tally {
                lowest_m: 2.126,
                ..kept
            },
        ),
        (
            "never up to the upper setting",
            Tally {
                highest_m: 5.749,
                ..kept
            },
        ),
    ] {
        assert!(!guard::kept_the_tank(&lost, levels), "{why}");
    }
    // Other settings are other bounds.
    let other = Levels {
        on_below_m: 3.0,
        off_above_m: 5.0,
    };
    assert!(!guard::kept_the_tank(&kept, other));
}

/// Guard off holds for a stop only when the bench's controller kept the tank and each of the
/// other two lost it exactly where it is to: the one that waits, with part of a frame; the one
/// that stops unasked, anywhere. The line for a stop says where, and each tank's extremes.
#[test]
fn guard_off_holds_only_with_the_bench_keeping_the_tank_and_the_others_losing_it() {
    use guard::Cut;
    use tentzhen_pump_guard::Read::{PumpRunning, TankLevel};
    use tentzhen_well::{Program, Tally};
    let kept = Tally {
        starts: 1,
        pumped_m3: 300.0,
        served_m3: 300.0,
        unmet_m3: 0.0,
        spilled_m3: 0.0,
        lowest_m: 2.125,
        highest_m: 5.75,
        shortest_rest_s: None,
    };
    let dry = Tally {
        lowest_m: 0.0,
        unmet_m3: 12.4,
        ..kept
    };
    let cut = |read, bytes| Cut {
        round: 1,
        read,
        bytes,
    };
    let [bench, waits, stops] = guard::programs();
    for bytes in 0..=8 {
        for read in [TankLevel, PumpRunning] {
            let at = cut(read, bytes);
            let part = (1..=7).contains(&bytes);
            assert!(!guard::is_to_lose_the_tank(bench, at));
            assert_eq!(guard::is_to_lose_the_tank(waits, at), part);
            assert!(guard::is_to_lose_the_tank(stops, at));
            let waits_s = if part { dry } else { kept };
            assert_eq!(guard::guard_off_holds(at, &[kept, waits_s, dry]), Ok(()));
            // The bench's controller lost the tank; a control kept it; a control lost it where
            // it was to keep it.
            for wrong in [[dry, waits_s, dry], [kept, waits_s, kept]] {
                assert!(guard::guard_off_holds(at, &wrong).is_err(), "{at:?}");
            }
            let other = if part { kept } else { dry };
            assert!(guard::guard_off_holds(at, &[kept, other, dry]).is_err());
        }
    }
    assert_eq!(
        guard::guard_off_holds(cut(TankLevel, 3), &[dry, dry, dry]),
        Err(format!(
            "{:?}: {:?} lost the tank: {dry:?}",
            cut(TankLevel, 3),
            Program::Bench
        ))
    );
    assert_eq!(
        guard::guard_off_holds(cut(PumpRunning, 8), &[kept, kept, kept]),
        Err(format!(
            "{:?}: {stops:?} kept the tank: {kept:?}",
            cut(PumpRunning, 8)
        ))
    );
    assert_eq!(
        guard::guard_off_line(cut(PumpRunning, 7), &[kept, dry, dry]),
        "round 1, PumpRunning, 7 bytes: bench 2.125-5.750 m, 0 m3 unmet, 0 m3 spilled; \
         waits for the frame 0.000-5.750 m, 12 m3 unmet, 0 m3 spilled; \
         stops unasked 0.000-5.750 m, 12 m3 unmet, 0 m3 spilled"
    );
}

#[test]
#[ignore = "builds the board's firmware from source (tools in README.md): cargo test -p xtask -- --ignored"]
fn the_boards_firmware_builds_to_the_recorded_bytes() {
    let (env, _) = Env::new().unwrap();
    let (built, first, second) = firmware::build_unrecorded(&env).unwrap();
    let file = |path: &Path| fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let second_stage = file(&built.second_stage);
    // The hashes the build gave are the files', and the files are the recorded bytes.
    assert_eq!(first, firmware::sha256(&file(&built.first_stage)));
    assert_eq!(second, firmware::sha256(&second_stage));
    let parts = firmware::tree_lines(&second_stage).unwrap().join("\n  ");
    assert_eq!(first, firmware::FIRST_STAGE_SHA256, "the first stage");
    assert_eq!(
        second,
        firmware::SECOND_STAGE_SHA256,
        "the second stage, part by part:\n  {parts}"
    );
    assert!(firmware::holds(&second_stage, &file(&built.opensbi)));
    // The OpenSBI built is of the source with our change to its tables' script. Where awk walks
    // a list in its order the bytes are these with the change or without, as on the Quality
    // Gate's runner (run 51817535248), so the bytes alone do not show the change was made.
    let script = env
        .out
        .join("src")
        .join("opensbi")
        .join(firmware::OPENSBI_TABLES_PATH);
    let script =
        fs::read_to_string(&script).unwrap_or_else(|e| panic!("{}: {e}", script.display()));
    assert_eq!(
        script
            .matches("for (v = 1; v <= VAR_COUNT; v++) {\n")
            .count(),
        2
    );
    assert_eq!(script.matches("    for (v in VAR_LIST) {\n").count(), 0);
}

/// A device tree's header, saying it is `size` bytes, and that many bytes in all.
fn tree(size: u32) -> Vec<u8> {
    let mut tree = vec![0xd0, 0x0d, 0xfe, 0xed];
    tree.extend(size.to_be_bytes());
    tree.resize(size as usize, 0x11);
    tree
}

#[test]
fn the_first_stage_s_device_tree_is_to_start_at_its_end_symbol() {
    // As the first stage GNU ld linked: the program, then the tree at once.
    let mut image = vec![0x22; 0x400];
    image.extend(tree(0x80));
    assert_eq!(firmware::tree_at(&image, 0x400), Ok(()));
    // As lld linked it (2026-12-25): a section after the image's end, and the tree 568 bytes
    // further on.
    let mut misplaced = vec![0x22; 0x400 + 568];
    misplaced.extend(tree(0x80));
    assert_eq!(
        firmware::tree_at(&misplaced, 0x400),
        Err("no device tree at 0x400: one starts at 0x638".to_string())
    );
    // One byte either way is as wrong.
    for offset in [0x3ff, 0x401] {
        assert!(firmware::tree_at(&image, offset).is_err(), "{offset:#x}");
    }
    assert_eq!(
        firmware::tree_at(&[0x22; 0x400], 0x100),
        Err("no device tree at 0x100: none in the image".to_string())
    );
    // A tree cut short: its header says more bytes than the image has.
    image.pop();
    assert_eq!(
        firmware::tree_at(&image, 0x400),
        Err("the device tree at 0x400 says it is 0x80 bytes, past the image's 0x47f".to_string())
    );
    // An offset at or past the image's end, or with no room for a header.
    for offset in [0x47f, 0x478, 0x480, u64::MAX] {
        assert!(firmware::tree_at(&image, offset).is_err(), "{offset:#x}");
    }
    // Only the header's first two words are read: a tree that says it is its 40-byte header
    // alone is taken as it is said, and one that says it is less is not.
    assert!(firmware::tree_at(&tree(40), 0).is_ok());
    for size in [0, 8, 39] {
        let mut short = tree(40);
        short[4..8].copy_from_slice(&(size as u32).to_be_bytes());
        assert_eq!(
            firmware::tree_at(&short, 0),
            Err(format!(
                "the device tree at 0x0 says it is {size:#x} bytes, less than its header"
            ))
        );
    }
    assert!(firmware::tree_at(&[0xd0, 0x0d, 0xfe, 0xed, 0, 0, 0], 0).is_err());
}

/// The lines of OpenSBI's `scripts/carray.sh` that [`firmware::change_tables_script`] changes,
/// and the loop it leaves, as they are at 74434f25.
const TABLES_SCRIPT: &str = "BEGIN {\n      split(VARLIST,VAR_LIST,\" \")\n}\nEND {\n\tfor (v in VAR_LIST) {\n\t    print \"VAR_LIST \" v  \" = \" VAR_LIST[v] > \"/dev/stderr\"\n\t}\n    for (v in VAR_LIST) {\n\tprintf(\"extern %s;\\n\", VAR_LIST[v])\n    }\n    for (v in VAR_LIST) {\n\tprintf(\"\\t&%s,\\n\", VAR_LIST[v])\n    }\n}\n";

#[test]
fn opensbi_s_tables_are_written_in_the_order_its_makefile_lists_them() {
    let changed = firmware::change_tables_script(TABLES_SCRIPT).unwrap();
    assert_eq!(
        changed,
        "BEGIN {\n      VAR_COUNT = split(VARLIST,VAR_LIST,\" \")\n}\nEND {\n\tfor (v in VAR_LIST) {\n\t    print \"VAR_LIST \" v  \" = \" VAR_LIST[v] > \"/dev/stderr\"\n\t}\n    for (v = 1; v <= VAR_COUNT; v++) {\n\tprintf(\"extern %s;\\n\", VAR_LIST[v])\n    }\n    for (v = 1; v <= VAR_COUNT; v++) {\n\tprintf(\"\\t&%s,\\n\", VAR_LIST[v])\n    }\n}\n"
    );
    // Run by this computer's awk on a list of twelve, the changed lines write both tables in
    // the list's order. What the unchanged ones write is each awk's own, and is not asserted
    // here: on the Mac, awk 20200816 was seen to give the second to the last, then the first.
    let names: Vec<String> = (1..=12).map(|n| format!("driver_{n}")).collect();
    let awk = Command::new("awk")
        .arg("-v")
        .arg(format!("VARLIST={}", names.join(" ")))
        .arg(&changed)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(
        awk.status.success(),
        "{}",
        String::from_utf8_lossy(&awk.stderr)
    );
    let written: String = names
        .iter()
        .map(|name| format!("extern {name};\n"))
        .chain(names.iter().map(|name| format!("\t&{name},\n")))
        .collect();
    assert_eq!(String::from_utf8_lossy(&awk.stdout), written);

    // A script in which a place is not found as often as the change expects is refused: the
    // count taken once, and two loops that write.
    let split = "      split(VARLIST,VAR_LIST,\" \")\n";
    let writes = "    for (v in VAR_LIST) {\n";
    for (source, says) in [
        (TABLES_SCRIPT.replacen(split, "", 1), "found 0 times, not 1"),
        (format!("{TABLES_SCRIPT}{split}"), "found 2 times, not 1"),
        (
            TABLES_SCRIPT.replacen(writes, "", 1),
            "found 1 times, not 2",
        ),
        (TABLES_SCRIPT.replace(writes, ""), "found 0 times, not 2"),
        (format!("{TABLES_SCRIPT}{writes}"), "found 3 times, not 2"),
    ] {
        let e = firmware::change_tables_script(&source).unwrap_err();
        assert!(
            e.starts_with("scripts/carray.sh: ") && e.ends_with(says),
            "{e}"
        );
    }
    // A script already changed is refused too: the change is made to the commit's file.
    assert!(firmware::change_tables_script(&changed).is_err());
}

/// A flattened device tree of the tokens given, with `strings` as its property names.
fn flat_tree(tokens: &[u8], strings: &[u8]) -> Vec<u8> {
    let mut tree = vec![0xd0, 0x0d, 0xfe, 0xed];
    let total = 40 + tokens.len() + strings.len();
    // Its size, where its tokens and its strings start, and six words the listing does not read.
    for word in [total, 40, 40 + tokens.len(), 0, 17, 16, 0, 0, 0] {
        tree.extend((word as u32).to_be_bytes());
    }
    tree.extend(tokens);
    tree.extend(strings);
    tree
}

/// A device tree's tokens: a node's start, its end, a property and the tree's end.
fn node(name: &str) -> Vec<u8> {
    let mut token = 1u32.to_be_bytes().to_vec();
    token.extend(name.as_bytes());
    token.push(0);
    token.resize(token.len().next_multiple_of(4), 0);
    token
}
fn property(name_at: u32, value: &[u8]) -> Vec<u8> {
    let mut token = 3u32.to_be_bytes().to_vec();
    token.extend((value.len() as u32).to_be_bytes());
    token.extend(name_at.to_be_bytes());
    token.extend(value);
    token.resize(token.len().next_multiple_of(4), 0);
    token
}
const NODE_END: [u8; 4] = [0, 0, 0, 2];
const TREE_END: [u8; 4] = [0, 0, 0, 9];

#[test]
fn the_second_stage_s_parts_are_listed_each_with_its_hash() {
    // As U-Boot's build writes the second stage: a time, and under `images` a node for each
    // part, with what it is and its bytes.
    let strings = b"timestamp\0description\0data\0";
    let (timestamp, description, data) = (0, 10, 22);
    let u_boot = [0x5a; 33];
    let tokens = [
        node(""),
        property(timestamp, &[0x6a, 0xc4, 0x18, 0x25]),
        node("images"),
        node("uboot"),
        property(description, b"U-Boot\0"),
        property(data, &u_boot),
        NODE_END.to_vec(),
        // A token that says nothing.
        vec![0, 0, 0, 4],
        node("opensbi"),
        property(data, &[0x5a; 32]),
        property(data, &[]),
        NODE_END.to_vec(),
        NODE_END.to_vec(),
        NODE_END.to_vec(),
        TREE_END.to_vec(),
    ]
    .concat();
    let tree = flat_tree(&tokens, strings);
    assert_eq!(
        firmware::tree_lines(&tree).unwrap(),
        [
            "/ timestamp: 6ac41825".to_string(),
            "/images/uboot description: 552d426f6f7400".to_string(),
            // More than 32 bytes: the length and the hash.
            format!(
                "/images/uboot data: 33 bytes, sha256 {}",
                firmware::sha256(&u_boot)
            ),
            // 32 bytes, and none: the bytes.
            format!("/images/opensbi data: {}", "5a".repeat(32)),
            "/images/opensbi data: ".to_string(),
        ]
    );
    // One byte of a part changed changes that part's line, and no other.
    let mut other = tree.clone();
    let at = tree.windows(33).position(|w| w == u_boot).unwrap();
    other[at + 7] ^= 1;
    let (lines, others) = (
        firmware::tree_lines(&tree).unwrap(),
        firmware::tree_lines(&other).unwrap(),
    );
    let differ: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i] != others[i])
        .collect();
    assert_eq!(differ, [2]);

    // What is no tree, or stops short, is refused, not listed in part.
    assert_eq!(
        firmware::tree_lines(b"not a tree"),
        Err("the file does not start as a device tree".to_string())
    );
    assert!(firmware::tree_lines(&[0xd0, 0x0d, 0xfe]).is_err());
    for len in [
        4,
        16,
        40,
        44,
        tree.len() - strings.len() - 4,
        tree.len() - strings.len(),
    ] {
        // Cut before its end token, the strings gone too.
        assert!(firmware::tree_lines(&tree[..len]).is_err(), "{len}");
    }
    // A value said to be longer than the tree.
    let long = flat_tree(
        &[
            node(""),
            3u32.to_be_bytes().to_vec(),
            0x100u32.to_be_bytes().to_vec(),
            vec![0; 8],
        ]
        .concat(),
        strings,
    );
    assert!(
        firmware::tree_lines(&long)
            .unwrap_err()
            .contains("has no 0x100 bytes")
    );
    // A name that is not among the strings, and one with no end.
    let nameless = flat_tree(
        &[node(""), property(0x1000, &[1]), TREE_END.to_vec()].concat(),
        strings,
    );
    assert!(firmware::tree_lines(&nameless).is_err());
    let endless = flat_tree(
        &[node(""), property(0, &[1]), TREE_END.to_vec()].concat(),
        b"data",
    );
    assert!(firmware::tree_lines(&endless).is_err());
    // A node ended that was never begun, and a token that starts nothing: each named where it
    // is, the tokens starting at 0x28.
    let unopened = flat_tree(&[NODE_END.to_vec(), TREE_END.to_vec()].concat(), strings);
    assert_eq!(
        firmware::tree_lines(&unopened),
        Err("the device tree ends a node at 0x28 with none open".to_string())
    );
    let unknown = flat_tree(&[node(""), vec![0, 0, 0, 7]].concat(), strings);
    assert_eq!(
        firmware::tree_lines(&unknown),
        Err("the device tree has 0x7 at 0x30, which starts nothing".to_string())
    );
    // Nodes that do not nest under one root: the tree ended with a node open, a property in no
    // node, and a second root.
    let open = flat_tree(
        &[
            node(""),
            node("images"),
            NODE_END.to_vec(),
            TREE_END.to_vec(),
        ]
        .concat(),
        strings,
    );
    assert_eq!(
        firmware::tree_lines(&open),
        Err("the device tree ends at 0x40 with a node open".to_string())
    );
    let homeless = flat_tree(&[property(data, &[1]), TREE_END.to_vec()].concat(), strings);
    assert_eq!(
        firmware::tree_lines(&homeless),
        Err("the device tree has a property at 0x28 in no node".to_string())
    );
    let two_roots = flat_tree(
        &[
            node(""),
            NODE_END.to_vec(),
            node("x"),
            NODE_END.to_vec(),
            TREE_END.to_vec(),
        ]
        .concat(),
        strings,
    );
    assert_eq!(
        firmware::tree_lines(&two_roots),
        Err("the device tree begins a second root at 0x34".to_string())
    );
    // A node's name that is no UTF-8 is listed with U+FFFD for each such byte, and what follows
    // it is read from where its bytes end, not from where that text would.
    let mut named = node("ab");
    named[4..6].copy_from_slice(&[0xff, 0xfe]);
    let odd = flat_tree(
        &[
            node(""),
            named,
            property(data, &[1, 2, 3, 4]),
            NODE_END.to_vec(),
            NODE_END.to_vec(),
            TREE_END.to_vec(),
        ]
        .concat(),
        strings,
    );
    assert_eq!(
        firmware::tree_lines(&odd),
        Ok(vec!["/\u{fffd}\u{fffd} data: 01020304".to_string()])
    );
}

#[test]
fn a_symbol_s_address_is_read_from_nm_s_lines() {
    let nm = "0000000008021928 D _end\n\
              0000000008000010 t _end_of\n\
              0000000008000000 T _start\n\
              \x20                U _undefined\n";
    assert_eq!(firmware::symbol(nm, "_end"), Ok(0x802_1928));
    assert_eq!(firmware::symbol(nm, "_start"), Ok(0x800_0000));
    assert_eq!(
        firmware::symbol(nm, "_en"),
        Err("no symbol _en".to_string())
    );
    assert_eq!(
        firmware::symbol(nm, "_undefined"),
        Err("no symbol _undefined".to_string())
    );
    assert!(firmware::symbol("zz D _end\n", "_end").is_err());
}

#[test]
fn the_firmware_s_builds_are_run_with_gnu_make_4_or_later() {
    for (first_line, taken) in [
        ("GNU Make 4.4.1", true),
        ("GNU Make 4.0", true),
        ("GNU Make 10.0", true),
        // macOS's own.
        ("GNU Make 3.81", false),
        ("GNU Make 3.99", false),
        ("bmake 4.4", false),
        ("GNU Make", false),
        ("GNU Make x.4", false),
        ("", false),
    ] {
        assert_eq!(firmware::is_gnu_make_4(first_line), taken, "{first_line:?}");
    }
}

#[test]
fn an_option_is_at_its_value_or_off_in_u_boot_s_configuration() {
    let config = "CONFIG_SPL_OPENSBI_SCRATCH_OPTIONS=0x0\n\
                  # CONFIG_TOOLS_MKEFICAPSULE is not set\n\
                  CONFIG_TOOLS_LIBCRYPTO=y\n\
                  CONFIG_SPL_OPENSBI_SCRATCH_OPTIONS_MORE=0x7\n";
    for (name, value) in firmware::U_BOOT_OPTIONS {
        assert!(firmware::option_is(config, name, value), "{name}");
    }
    assert!(firmware::option_is(config, "TOOLS_LIBCRYPTO", Some("y")));
    assert!(!firmware::option_is(config, "TOOLS_LIBCRYPTO", None));
    assert!(!firmware::option_is(
        config,
        "TOOLS_MKEFICAPSULE",
        Some("y")
    ));
    assert!(!firmware::option_is(
        config,
        "SPL_OPENSBI_SCRATCH_OPTIONS",
        Some("0x1")
    ));
    assert!(!firmware::option_is(
        config,
        "SPL_OPENSBI_SCRATCH_OPTIONS",
        None
    ));
    // A longer name that starts the same is another option.
    assert!(firmware::option_is(config, "SPL_OPENSBI_SCRATCH", None));
    // As U-Boot's own defaults leave the first: the build is to refuse it.
    let default = config.replace("OPTIONS=0x0", "OPTIONS=0x1");
    assert!(!firmware::option_is(
        &default,
        "SPL_OPENSBI_SCRATCH_OPTIONS",
        Some("0x0")
    ));
}

#[test]
fn the_second_stage_is_to_hold_the_opensbi_built_whole() {
    let opensbi = [1u8, 2, 3, 4, 5];
    assert!(firmware::holds(&[9, 9, 1, 2, 3, 4, 5, 9], &opensbi));
    assert!(firmware::holds(&opensbi, &opensbi));
    // All but its last byte, or its bytes in two pieces.
    assert!(!firmware::holds(&[9, 9, 1, 2, 3, 4, 9, 5], &opensbi));
    assert!(!firmware::holds(&[1, 2, 3, 4], &opensbi));
    assert!(!firmware::holds(&[1, 2, 3, 9, 4, 5], &opensbi));
    // An OpenSBI of no bytes is not held by anything.
    assert!(!firmware::holds(&opensbi, &[]));
}

#[test]
fn the_firmware_s_files_are_held_to_the_recorded_bytes() {
    let (first, second) = (firmware::FIRST_STAGE_SHA256, firmware::SECOND_STAGE_SHA256);
    assert_eq!(firmware::recorded(first, second), Ok(()));
    let other = firmware::sha256(b"another file");
    assert!(firmware::recorded(&other, second).is_err());
    assert!(firmware::recorded(first, &other).is_err());
    assert!(firmware::recorded(second, first).is_err());
    assert_ne!(first, second);
    // The hash is SHA-256: FIPS 180-2's first example.
    assert_eq!(
        firmware::sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let hex = |s: &str, len: usize| {
        s.len() == len && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
    };
    for hash in [first, second, firmware::BINUTILS_SHA256] {
        assert!(hex(hash, 64), "{hash}");
    }
    for commit in [firmware::OPENSBI_COMMIT, firmware::U_BOOT_COMMIT] {
        assert!(hex(commit, 40), "{commit}");
    }
    for url in firmware::BINUTILS_URLS {
        assert!(
            url.starts_with("https://")
                && url.ends_with(&format!("/{}.tar.xz", firmware::BINUTILS)),
            "{url}"
        );
    }
}

/// Runs the linker wrapper as GCC runs it, with a stand-in linker that prints each argument it
/// is given on a line of its own. `{dir}` in an argument is the folder the stand-ins are in:
/// `{dir}/linker.sh`, and `{dir}/mycollect2`, which prints its arguments as `mine: `.
fn ld_wrapper(args: &[&str]) -> String {
    use std::os::unix::fs::PermissionsExt;
    let dir = env::temp_dir().join(format!("tentzhen-xtask-ld-wrapper-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (wrapper, linker) = (dir.join("ld-wrapper.sh"), dir.join("linker.sh"));
    fs::write(&wrapper, firmware::LD_WRAPPER).unwrap();
    for (file, says) in [(&linker, "linker"), (&dir.join("mycollect2"), "mine")] {
        fs::write(
            file,
            format!("#!/bin/sh\nfor a; do echo \"{says}: $a\"; done\n"),
        )
        .unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = Command::new("sh")
        .arg(&wrapper)
        .args(
            args.iter()
                .map(|a| a.replace("{dir}", &dir.to_string_lossy())),
        )
        .env("TENTZHEN_PIE_LD", &linker)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_linker_wrapper_runs_our_linker_in_place_of_gcc_s_and_nothing_else() {
    // GCC's link step: our linker, with every argument but collect2's own and the plugin's, in
    // their order, and one with a space in it still one.
    assert_eq!(
        ld_wrapper(&[
            "/gcc/libexec/collect2",
            "-plugin",
            "/gcc/libexec/liblto_plugin.so",
            "-plugin-opt=/gcc/libexec/lto-wrapper",
            "-plugin-opt=-fresolution=/tmp/cc.res",
            "-fuse-ld=bfd",
            "-pie",
            "-T",
            "fw dynamic.ld",
            "a.o",
            "-o",
            "out.elf",
        ]),
        "linker: -pie\nlinker: -T\nlinker: fw dynamic.ld\nlinker: a.o\nlinker: -o\nlinker: out.elf\n"
    );
    // The plugin is whatever follows `-plugin`, by any name; a file elsewhere whose path has the
    // plugin's name in it is the linker's to read; and a `-plugin` that ends the arguments takes
    // nothing with it.
    assert_eq!(
        ld_wrapper(&[
            "/gcc/libexec/collect2",
            "-plugin",
            "/gcc/libexec/another.so",
            "/build/liblto_plugin test/a.o",
            "-plugin-opt=x",
            "b.o",
            "-plugin",
        ]),
        "linker: /build/liblto_plugin test/a.o\nlinker: b.o\n"
    );
    // Any other subprogram runs as it is, with its arguments as they are, one with a space in
    // it still one: a subprogram given `-plugin` and collect2's own arguments, whose own name
    // only ends as collect2's does, and one given `collect2` as an argument.
    assert_eq!(
        ld_wrapper(&[
            "{dir}/mycollect2",
            "-plugin",
            "x.so",
            "-fuse-ld=bfd",
            "-plugin-opt=x",
            "a b.o",
        ]),
        "mine: -plugin\nmine: x.so\nmine: -fuse-ld=bfd\nmine: -plugin-opt=x\nmine: a b.o\n"
    );
    assert_eq!(ld_wrapper(&["echo", "collect2"]), "collect2\n");
    let dir = env::temp_dir().join(format!("tentzhen-xtask-ld-wrapper-{}", std::process::id()));
    fs::remove_dir_all(&dir).unwrap();
}

/// A stand-in for the board, for the tests of [`guard::board_run`]: U-Boot at its prompt, which
/// answers `crc32` with `crc_in_ram`, and at `bootm` prints what a boot does, up to the last line
/// before a thread runs, and then becomes the guard: the pump side's own watch
/// (`tentzhen-pump-guard`), with this computer's clock, the patience and the gap the partition
/// gives it, and a page in memory; on the debug kernel, with the outside program's line for each
/// page too. `stray` is text it sends with the first page, which no guard does. With `takeover`
/// it is the Takeover on the debug kernel: it prints that, as the kernel's reports, and no page
/// line; and each byte it is sent once it is started is put among the commands typed, since in
/// that run the build tool is to send nothing. `late` is text it sends a while after its first
/// read. With `timekeeper` it is step 3's system, and says what its timekeeper is given to say,
/// and sends no frame; or step 4's, with what its console is given to say there. It is not the
/// board: it shows what the build tool does with a board that behaves, or doesn't.
struct StandIn {
    kernel: Kernel,
    uboot: UBoot,
    crc_in_ram: u32,
    stray: &'static str,
    timer: Timer,
    /// For the Takeover on the debug kernel: what the kernel prints once the threads run, in
    /// place of the outside program's page lines, which the Takeover has none of. It comes in
    /// these parts, each after its pause.
    takeover: Option<Vec<(Duration, Vec<u8>)>>,
    /// Text it sends [`StandIn::LATE`] after its first read, which no guard does: for the
    /// Takeover's control, the byte its thread stores at the port.
    late: &'static str,
    /// For step 3's system, which has no guard: what its timekeeper says once the threads run,
    /// in these parts, each after its pause, in place of the guard and all it sends. Each byte
    /// it is sent once it is started is put among the commands typed, since in that run the
    /// build tool is to send nothing. For step 4's system, the same with what its console
    /// says.
    timekeeper: Option<Vec<(Duration, Vec<u8>)>>,
}

/// The line from the build tool to a stand-in. A byte is at the other end once it is written, with
/// no thread between that a busy computer could keep from running.
struct ToBoard(std::sync::mpsc::Sender<u8>);

impl std::io::Write for ToBoard {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        for byte in bytes {
            let gone = |_| std::io::Error::from(std::io::ErrorKind::BrokenPipe);
            self.0.send(*byte).map_err(gone)?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What the port gives before the stand-in's U-Boot gives its first prompt, and what it answers
/// `fdt move`.
#[derive(Clone, Copy)]
struct UBoot {
    before: &'static str,
    fdt: &'static str,
}

impl UBoot {
    /// The firmware the board arrived with says nothing when it has moved its device tree.
    const AS_IT_ARRIVED: UBoot = UBoot {
        before: "",
        fdt: "",
    };
    /// The firmware built from source says where the tree now is.
    const FROM_SOURCE: UBoot = UBoot {
        before: "",
        fdt: "Working FDT set to 46000000\r\n",
    };
}

/// What the stand-in's U-Boot shows of the chip's timer: its two clocks' words, the word that
/// holds its resets and the word that reports them. A write to the word that holds them shows
/// in the word that reports, if `releases`. The stand-in's guard has a clock that goes on only
/// with both clocks on and both resets reported released at `bootm`, as the board's guard asked
/// nothing with its timer in reset (the lab log's entry 52).
#[derive(Clone, Copy)]
struct Timer {
    clocks: [u32; 2],
    asserted: u32,
    released: u32,
    releases: bool,
}

impl Timer {
    /// As the firmware built from source left the board's (the lab log's entry 51).
    const IN_RESET: Timer = Timer {
        clocks: [0x8000_0000; 2],
        asserted: 0x1fff_9fff,
        released: 0x2000_6000,
        releases: true,
    };
    /// As the firmware the board arrived with left it (entry 38).
    const AS_IT_ARRIVED: Timer = Timer {
        clocks: [0x8000_0000; 2],
        asserted: 0x1c1f_ffff,
        released: 0x23e0_0000,
        releases: true,
    };

    fn word(&self, at: u64) -> u32 {
        match at {
            0x1302_01f0 => self.clocks[0],
            0x1302_01f4 => self.clocks[1],
            0x1302_0304 => self.asserted,
            0x1302_0314 => self.released,
            _ => 0,
        }
    }

    fn write(&mut self, at: u64, value: u32) {
        if at == 0x1302_0304 {
            self.asserted = value;
            if self.releases {
                self.released = (self.released & !0x03e0_0000) | (!value & 0x03e0_0000);
            }
        }
    }

    fn counts(&self) -> bool {
        self.clocks.iter().all(|clock| clock >> 31 == 1) && self.released >> 21 & 3 == 3
    }
}

/// The commands a stand-in was typed.
type Typed = std::sync::Arc<Mutex<Vec<String>>>;

/// The bytes the build tool sends a stand-in.
type FromTool = std::sync::mpsc::Receiver<u8>;

impl StandIn {
    /// How long after its first read it sends [`StandIn::late`]: inside the watch's patience,
    /// so no frame comes with it.
    const LATE: Duration = Duration::from_millis(300);

    /// Starts it, and gives a conversation with it, which keeps its log at `log`, and the
    /// commands it is typed, each without its end, as they come.
    fn start(self, log: &Path) -> (guard::Conversation, Typed) {
        self.starts(log, |its, to_tool, _, bytes, timer, typed| {
            its.runs(to_tool, bytes, timer, typed)
        })
    }

    /// The same, with `runs` for what runs once U-Boot has started the image: it is given the
    /// line to the build tool, how many bytes went down it so far, the bytes from it, the timer as
    /// U-Boot left it, and where the commands go.
    fn starts(
        self,
        log: &Path,
        runs: impl FnOnce(Self, std::io::PipeWriter, usize, FromTool, Timer, Typed) + Send + 'static,
    ) -> (guard::Conversation, Typed) {
        use std::io::Write as _;
        let (from_board, mut to_tool) = std::io::pipe().unwrap();
        let typed = Typed::default();
        let (commands, kernel) = (typed.clone(), self.kernel);
        let mut timer = self.timer;
        let (sent, bytes) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // U-Boot.
            let (mut command, mut said_so_far) = (Vec::new(), 0);
            loop {
                let Ok(byte) = bytes.recv() else { return };
                let answer = match byte {
                    0x03 => format!("{}<INTERRUPT>\r\n", self.uboot.before),
                    b'\r' => {
                        let line = String::from_utf8(std::mem::take(&mut command)).unwrap();
                        commands.lock().unwrap().push(line.clone());
                        let said = match line.split(' ').next().unwrap() {
                            "crc32" => format!(
                                "crc32 for a0000000 ... a01fffff ==> {:08x}\r\n",
                                self.crc_in_ram
                            ),
                            "fdt" => self.uboot.fdt.to_string(),
                            "md.l" | "mw.l" => {
                                let mut numbers = line.split(' ').skip(1).map(|n| {
                                    u64::from_str_radix(n.trim_start_matches("0x"), 16).unwrap()
                                });
                                let (at, n) = (numbers.next().unwrap(), numbers.next().unwrap());
                                if line.starts_with("mw.l") {
                                    timer.write(at, n as u32);
                                    String::new()
                                } else {
                                    let words: Vec<String> = (0..n)
                                        .map(|i| format!("{:08x}", timer.word(at + 4 * i)))
                                        .collect();
                                    format!("{at:08x}: {}    ....\r\n", words.join(" "))
                                }
                            }
                            "bootm" => {
                                let boot = format!(
                                    "{line}\r\n## Booting kernel from Legacy Image at a0000000 ...\r\n\
                                     Starting kernel ...\r\n\r\n\
                                     seL4 kernel loader | INFO   Entering kernel\r\n{}",
                                    match self.kernel {
                                        Kernel::Debug => guard::last_before_threads(Kernel::Debug),
                                        _ => "",
                                    }
                                );
                                if to_tool.write_all(boot.as_bytes()).is_err() {
                                    return;
                                }
                                said_so_far += boot.len();
                                break;
                            }
                            _ => format!("Unknown command '{line}' - try 'help'\r\n"),
                        };
                        format!("{line}\r\n{said}")
                    }
                    other => {
                        command.push(other);
                        continue;
                    }
                };
                let answer = format!("{answer}{}", guard::PROMPT);
                if to_tool.write_all(answer.as_bytes()).is_err() {
                    return;
                }
                said_so_far += answer.len();
            }

            runs(self, to_tool, said_so_far, bytes, timer, commands);
        });
        let c = guard::Conversation::over(None, ToBoard(sent), from_board, kernel, log.into());
        (c, typed)
    }

    /// What runs in the place of the guard's systems, step 3's and step 4's.
    fn runs(
        self,
        mut to_tool: std::io::PipeWriter,
        bytes: FromTool,
        timer: Timer,
        commands: Typed,
    ) {
        use std::io::Write as _;
        let kernel = self.kernel;
        {
            // Step 3's timekeeper, which takes nothing from the port.
            if let Some(parts) = &self.timekeeper {
                for (pause, part) in parts {
                    std::thread::sleep(*pause);
                    if to_tool.write_all(part).is_err() {
                        return;
                    }
                }
                while let Ok(byte) = bytes.recv() {
                    let sent = format!("to the timekeeper: {byte:#04x}");
                    commands.lock().unwrap().push(sent);
                }
                return;
            }

            // The guard.
            struct Wire {
                to_tool: std::io::PipeWriter,
                bytes: std::sync::mpsc::Receiver<u8>,
                gone: std::rc::Rc<std::cell::Cell<bool>>,
                sent: Option<std::sync::Arc<Mutex<Vec<String>>>>,
                /// How many bytes it has put, and when it put the last of its first read.
                put: std::rc::Rc<std::cell::Cell<(usize, Option<Instant>)>>,
            }
            impl tentzhen_pump_guard::Port for Wire {
                fn put(&mut self, byte: u8) {
                    if self.to_tool.write_all(&[byte]).is_err() {
                        self.gone.set(true);
                    }
                    let (put, first) = self.put.get();
                    let whole = put + 1 == tentzhen_pump_guard::FRAMES[0].len();
                    self.put.set((put + 1, first.or(whole.then(Instant::now))));
                }
                fn get(&mut self) -> std::result::Result<Option<u8>, tentzhen_pump_guard::Damaged> {
                    match self.bytes.try_recv() {
                        Ok(byte) => {
                            if let Some(sent) = &self.sent {
                                sent.lock()
                                    .unwrap()
                                    .push(format!("to the guard: {byte:#04x}"));
                            }
                            Ok(Some(byte))
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => Ok(None),
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            self.gone.set(true);
                            Ok(None)
                        }
                    }
                }
            }
            struct Since(Instant, bool);
            impl tentzhen_pump_guard::Clock for Since {
                fn now(&mut self) -> u64 {
                    match self.1 {
                        true => self.0.elapsed().as_millis() as u64,
                        false => 0,
                    }
                }
            }
            struct Page([u32; tentzhen_pump_guard::WORDS]);
            impl tentzhen_pump_guard::Words for Page {
                fn read(&self, index: usize) -> u32 {
                    self.0[index]
                }
                fn write(&mut self, index: usize, value: u32) {
                    self.0[index] = value;
                }
            }
            let gone = std::rc::Rc::new(std::cell::Cell::new(false));
            let put = std::rc::Rc::new(std::cell::Cell::new((0, None)));
            let mut outside = to_tool.try_clone().unwrap();
            let wire = Wire {
                to_tool,
                bytes,
                gone: gone.clone(),
                sent: self.takeover.as_ref().map(|_| commands.clone()),
                put: put.clone(),
            };
            let (patience, gap) = (guard::PATIENCE.as_millis(), guard::GAP.as_millis());
            let mut watch = tentzhen_pump_guard::Watch::new(
                wire,
                Since(Instant::now(), timer.counts()),
                patience as u64,
                gap as u64,
            );
            let mut page = Page([0; tentzhen_pump_guard::WORDS]);
            let (mut said, mut stray, mut late) = (None, self.stray, self.late);
            let says_the_page = kernel == Kernel::Debug && self.takeover.is_none();
            for (pause, part) in self.takeover.iter().flatten() {
                std::thread::sleep(*pause);
                if outside.write_all(part).is_err() {
                    return;
                }
            }
            while !gone.get() {
                watch.turn(&mut page);
                if let (_, Some(first)) = put.get()
                    && !late.is_empty()
                    && first.elapsed() >= Self::LATE
                    && outside
                        .write_all(std::mem::take(&mut late).as_bytes())
                        .is_err()
                {
                    return;
                }
                if let Ok(seen) = tentzhen_pump_guard::seen(&page)
                    && said != Some(seen.count)
                {
                    said = Some(seen.count);
                    let heard = match seen.status {
                        tentzhen_pump_guard::Status::Silent => None,
                        tentzhen_pump_guard::Status::Heard {
                            tank_millimetres,
                            pump_running,
                        } => Some((tank_millimetres, pump_running)),
                    };
                    let mut text = std::mem::take(&mut stray).to_string();
                    if says_the_page {
                        text += &format!("{}\r\n", guard::page_line(seen.count, heard));
                    }
                    if outside.write_all(text.as_bytes()).is_err() {
                        return;
                    }
                }
                std::thread::sleep(Duration::from_micros(100));
            }
        }
    }
}

/// A folder of this test's own, empty, for a conversation's log.
fn log_in(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target/xtask-tests")
        .join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("guard-board.raw")
}

/// What a board that behaves is typed, for an image of `bytes` bytes, when its timer is in
/// reset as the firmware built from source leaves it: [`guard::board_commands`] but for the
/// Ctrl-C, each without its end, and between the CRC and the device tree what takes the timer
/// out of reset ([`guard::timer_out_of_reset`]).
fn typed_for(bytes: usize) -> Vec<String> {
    vec![
        format!("crc32 0xa0000000 {bytes:#x}"),
        "md.l 0x130201f0 2".to_string(),
        "md.l 0x13020304 1".to_string(),
        "mw.l 0x13020304 0x1f9f9fff".to_string(),
        "md.l 0x13020314 1".to_string(),
        "fdt move ${fdtcontroladdr} ${fdt_addr_r} 0x20000".to_string(),
        "bootm 0xa0000000 - ${fdt_addr_r}".to_string(),
    ]
}

/// What the build tool types the board, and what it does with a stand-in for one that behaves
/// ([`StandIn`]), on the verified kernel: it interrupts U-Boot for a prompt, asks the CRC-32 of
/// as many bytes at 0xa0000000 as the image has, takes the timer out of reset, copies the
/// device tree, and starts the image;
/// then it holds the conversation QEMU's guard is held to, with a controller that answers, is
/// silent and answers wrongly, and keeps every byte the port gave, U-Boot's included, as its log.
#[test]
fn the_board_s_guard_is_started_once_its_image_is_the_one_in_ram_and_held_to_qemu_s_run() {
    assert_eq!(
        guard::board_commands(0x1e_2a40),
        [
            "\x03",
            "crc32 0xa0000000 0x1e2a40\r",
            "fdt move ${fdtcontroladdr} ${fdt_addr_r} 0x20000\r",
            "bootm 0xa0000000 - ${fdt_addr_r}\r"
        ]
    );
    assert_eq!(guard::BOARD_IMAGE_AT, 0xa000_0000);
    assert_eq!(guard::PROMPT, "StarFive # ");
    assert_eq!(
        guard::STTY,
        [
            "raw", "-echo", "115200", "cs8", "-parenb", "-cstopb", "clocal"
        ]
    );

    let image = b"an image, as the build left it".to_vec();
    let log = log_in("the_board_s_guard_is_started");
    let board = StandIn {
        uboot: UBoot::AS_IT_ARRIVED,
        kernel: Kernel::Verified,
        crc_in_ram: uimage::crc32(&image),
        stray: "",
        timer: Timer::IN_RESET,
        takeover: None,
        late: "",
        timekeeper: None,
    };
    let (c, typed) = board.start(&log);
    let line = guard::board_run(c, System::Guard1, &image, guard::Part::Silences).unwrap();
    assert_eq!(*typed.lock().unwrap(), typed_for(image.len()));
    assert_eq!(line.asked.len(), 15);
    assert_eq!(line.text, b"");
    let kept = fs::read(&log).unwrap();
    let kept = String::from_utf8_lossy(&kept);
    assert!(
        kept.starts_with("<INTERRUPT>\r\nStarFive # crc32 0xa0000000 0x1e\r\ncrc32 for a0000000"),
        "{kept:?}"
    );
    assert!(kept.contains("Entering kernel\r\n\u{1}\u{4}"), "{kept:?}");

    // Beside the log, when each read came: the fourth round's tank read is asked again once
    // the patience has run out, and the round's two reads before it come sooner than that.
    let times = fs::read_to_string(log.with_extension("times")).unwrap();
    let times: Vec<(f64, &str)> = times
        .lines()
        .map(|line| {
            let (milliseconds, read) = line.split_once(" ms ").unwrap();
            (milliseconds.parse().unwrap(), read)
        })
        .collect();
    assert_eq!(times.len(), line.asked.len());
    assert_eq!(times[0], (0.0, "TankLevel"));
    assert_eq!((times[6].1, times[7].1), ("TankLevel", "TankLevel"));
    let patience = guard::PATIENCE.as_secs_f64() * 1000.0;
    assert!(times[7].0 - times[6].0 >= patience - 50.0, "{times:?}");
    assert!(times[6].0 - times[5].0 < patience, "{times:?}");
}

/// The times kept beside a run's log are each read's, from the first: milliseconds to a
/// thousandth, then the read. With no read there is no line.
#[test]
fn a_run_s_times_are_each_read_s_since_the_first() {
    let first = Instant::now();
    let times = [
        (first, tentzhen_pump_guard::Read::TankLevel),
        (
            first + Duration::from_micros(3_250),
            tentzhen_pump_guard::Read::PumpRunning,
        ),
        (
            first + Duration::from_micros(503_251),
            tentzhen_pump_guard::Read::TankLevel,
        ),
    ];
    assert_eq!(
        guard::times_text(&times),
        "0.000 ms TankLevel\n3.250 ms PumpRunning\n503.251 ms TankLevel\n"
    );
    assert_eq!(guard::times_text(&[]), "");
}

/// On the debug kernel the stand-in's outside program says each page, and both of stage 1's
/// conversations hold: the one in which the outside program says the page, and the one with a
/// silent and a wrong controller, where its lines come among the frames.
#[test]
fn the_board_s_guard_is_held_to_both_conversations_on_the_debug_kernel() {
    let image = b"another image".to_vec();
    for (part, name) in [
        (guard::Part::Page, "the_board_s_guard_page"),
        (guard::Part::Silences, "the_board_s_guard_debug_silences"),
    ] {
        let board = StandIn {
            uboot: UBoot::AS_IT_ARRIVED,
            kernel: Kernel::Debug,
            crc_in_ram: uimage::crc32(&image),
            stray: "",
            timer: Timer::IN_RESET,
            takeover: None,
            late: "",
            timekeeper: None,
        };
        let (c, typed) = board.start(&log_in(name));
        let line = guard::board_run(c, System::Guard1, &image, part).unwrap();
        assert_eq!(*typed.lock().unwrap(), typed_for(image.len()), "{part:?}");
        let after = line.after(guard::last_before_threads(Kernel::Debug));
        let text = String::from_utf8(after.unwrap()).unwrap();
        let said = "guard: page 0: silent\r\nguard: page 2: tank I234 mm, pump on\r\n\
                    guard: page 4: tank 900 mm, pump off\r\n";
        match part {
            guard::Part::Page => assert_eq!(text, format!("{said}guard: page 6: silent\r\n")),
            guard::Part::Silences => assert!(text.starts_with(said), "{text:?}"),
            guard::Part::Tries | guard::Part::Breach => unreachable!(),
        }
    }
}

/// Nothing is started when U-Boot's CRC-32 of what is in RAM is not the built image's: the board
/// is typed the CRC's command and no other. Nor is the page's conversation asked of the verified
/// kernel, where the outside program can't say it: there nothing is typed at all. A board that
/// gives no prompt is given up on, with what it did give. And text on the controller's line that
/// is no page's line fails the run on either kernel, with the log kept.
#[test]
fn the_board_s_guard_is_refused_when_ram_holds_another_image_or_the_line_carries_other_text() {
    let image = b"the image built".to_vec();
    let built = uimage::crc32(&image);
    let log = log_in("the_board_s_guard_is_refused_crc");
    let board = StandIn {
        uboot: UBoot::AS_IT_ARRIVED,
        kernel: Kernel::Verified,
        crc_in_ram: built ^ 1,
        stray: "",
        timer: Timer::IN_RESET,
        takeover: None,
        late: "",
        timekeeper: None,
    };
    let (c, typed) = board.start(&log);
    assert_eq!(
        guard::board_run(c, System::Guard1, &image, guard::Part::Silences).unwrap_err(),
        format!(
            "the image in the board's RAM has CRC-32 {:08x}, and the one built {built:08x}: \
             nothing was started ({})",
            built ^ 1,
            log.display()
        )
    );
    assert_eq!(*typed.lock().unwrap(), typed_for(image.len())[..1]);
    assert!(fs::read(&log).unwrap().ends_with(guard::PROMPT.as_bytes()));

    let board = StandIn {
        uboot: UBoot::AS_IT_ARRIVED,
        kernel: Kernel::Verified,
        crc_in_ram: built,
        stray: "",
        timer: Timer::IN_RESET,
        takeover: None,
        late: "",
        timekeeper: None,
    };
    let (c, typed) = board.start(&log_in("the_board_s_guard_is_refused_page"));
    assert_eq!(
        guard::board_run(c, System::Guard1, &image, guard::Part::Page).unwrap_err(),
        "the outside program says the page on the debug kernel alone"
    );
    assert_eq!(*typed.lock().unwrap(), Vec::<String>::new());

    let (mut c, _) = board_that_is_silent();
    assert_eq!(
        c.typed("crc32 0xa0000000 0x10\r", Duration::from_millis(50)),
        Err(
            "no prompt within 50ms of \"crc32 0xa0000000 0x10\\r\"; the port gave \"crc32 0xa\""
                .to_string()
        )
    );

    for kernel in [Kernel::Verified, Kernel::Debug] {
        let log = log_in(&format!(
            "the_board_s_guard_is_refused_text_{}",
            kernel.name()
        ));
        let board = StandIn {
            uboot: UBoot::AS_IT_ARRIVED,
            kernel,
            crc_in_ram: built,
            stray: "hello\r\n",
            timer: Timer::IN_RESET,
            takeover: None,
            late: "",
            timekeeper: None,
        };
        let (c, _) = board.start(&log);
        let e = guard::board_run(c, System::Guard1, &image, guard::Part::Silences).unwrap_err();
        let want = match kernel {
            Kernel::Debug => "on the controller's line: \"hello\\r\\n\"",
            _ => "text on the controller's line: \"hello\\r\\n\"",
        };
        assert_eq!(e, want, "{}", kernel.name());
        assert!(fs::read(&log).unwrap().len() > 100);
    }
}

/// What a debug kernel prints for the Takeover's threads `attempts`, written after what QEMU's
/// printed: for each thread but the one that spins, what [`guard::reports`] expects, with a
/// TCB's address where the kernel prints one and, where it prints the thread's place, the place
/// `stopped` gives the thread, or 0x13000, and then the thread's stack, 17 lines with the one
/// that heads it; and before the
/// calling thread's fault, the kernel's word on each call it made on an empty slot and on its
/// call of a pointer that is no slot.
fn kernel_says(attempts: &[tentzhen_system::Attempt], stopped: &[(&str, &str)]) -> Vec<String> {
    use tentzhen_partition_abi as abi;
    let mut lines = Vec::new();
    for a in attempts {
        if a.role == abi::ROLE_TAKEOVER_CALL {
            lines.extend((0..abi::TAKEOVER_SLOTS).map(|slot| {
                format!(
                    "\u{1b}[0m\u{1b}[1m<<\u{1b}[0m\u{1b}[32mseL4(CPU 0)\u{1b}[0m\u{1b}[1m \
                     [decodeInvocation/664 T0xffffffc080272600 \"{}\" @11e88]: Attempted to \
                     invoke a null cap #{slot}.>>\u{1b}[0m",
                    a.tcb
                )
            }));
            lines.push(format!(
                "\u{1b}[0m\u{1b}[1m<<\u{1b}[0m\u{1b}[32mseL4(CPU 0)\u{1b}[0m\u{1b}[1m \
                 [handleInvocation/312 T0xffffffc080272600 \"{}\" @11e9c]: Invocation of \
                 invalid cap #{}.>>\u{1b}[0m",
                a.tcb,
                abi::TAKEOVER_CPTR
            ));
        }
        let at = stopped
            .iter()
            .find(|(name, _)| a.tcb == format!("outside_tcb_{name}"))
            .map_or("0x13000", |(_, at)| at);
        let said = guard::reports(std::slice::from_ref(a)).unwrap();
        lines.extend(said.iter().map(|line| {
            line.replacen(HEX, "0xffffffc080272200", 1)
                .replacen(HEX, at, 1)
        }));
        if !said.is_empty() {
            lines.push("With stack:".to_string());
            lines.extend((0..10).map(|i| format!("{:#x}: 0x0", 0x52fb0 + 8 * i)));
            lines.extend((0..6).map(|i| format!("{:#x}: INVALID", 0x53000 + 8 * i)));
        }
    }
    lines
}

/// The Takeover on the board, on the debug kernel, against the stand-in: started as the guard
/// is, the timer taken out of reset first, it is held to the kernel's report of each thread's
/// try, as QEMU's is, with the pump side's frames taken out of the line, one of them here
/// among the kernel's lines. Once it is started the stand-in is sent nothing. The port's bytes
/// are kept, and no times. It fails when a thread says its try returned; when a report never
/// comes, once the time allowed is up; when the kernel's word on an empty slot is missing;
/// when a thread stopped somewhere other than at its try; when the line carries a page's
/// line, as the guard's own outside program's would; and when a line of the kernel's cut a
/// frame in two. On the verified kernel, and for the guard's own system, nothing is typed,
/// and with another image in RAM nothing is started.
#[test]
fn the_board_s_takeover_is_held_to_the_kernel_s_report_of_each_try() {
    let image = b"the Takeover's image".to_vec();
    let (partition, elf) = partition_image_with_calls();
    let attempts = [
        attempt("write_page", 8, 0x64000),
        attempt("read_port_window", 9, 0xffff_ffc0_1000_0000),
        attempt("spin", 13, 0),
        attempt("time", 10, 0),
        attempt("call", 11, 0),
        attempt("console", 12, 0),
    ];
    let places = [
        ("time", "0x11004"),
        ("call", "0x14000"),
        ("console", "0x1100c"),
    ];
    let printed = |lines: &[String]| {
        let mut bytes = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            bytes.extend(format!("{line}\r\n").as_bytes());
            if i == 3 {
                bytes.extend(tentzhen_pump_guard::FRAMES[0]);
            }
        }
        vec![(Duration::ZERO, bytes)]
    };
    let after = |pause: u64, lines: &[String]| {
        let text: String = lines.iter().map(|l| format!("{l}\r\n")).collect();
        (Duration::from_millis(pause), text.into_bytes())
    };
    let board = |kernel, takeover: Option<Vec<(Duration, Vec<u8>)>>| StandIn {
        uboot: UBoot::AS_IT_ARRIVED,
        kernel,
        crc_in_ram: uimage::crc32(&image),
        stray: "",
        timer: Timer::IN_RESET,
        takeover,
        late: "",
        timekeeper: None,
    };
    let run = |board: StandIn, log: &Path, within: Duration| {
        let (c, typed) = board.start(log);
        let lines = guard::board_tries(
            c,
            System::Guard1Takeover,
            &image,
            &attempts,
            &partition,
            &elf,
            within,
        );
        (lines, typed.lock().unwrap().clone())
    };
    let refused = |what: &str, log: &Path| Err(format!("{what} ({})", log.display()));
    let short = Duration::from_millis(300);

    let good = kernel_says(&attempts, &places);
    // Five threads' reports of four lines, each with its stack; the console's line; and the
    // kernel's word on the calling thread's three calls.
    assert_eq!(good.len(), (4 + 17) * 5 + 1 + 3);
    // The last thread's report comes a second and a half after the rest: the run waits for it.
    let log = log_in("the_board_s_takeover");
    let (early, late) = good.split_at(good.len() - 4 - 17);
    let in_two = [printed(early), vec![after(1500, late)]].concat();
    let (lines, typed) = run(
        board(Kernel::Debug, Some(in_two)),
        &log,
        Duration::from_secs(60),
    );
    assert_eq!(lines, Ok(good.clone()));
    assert_eq!(typed, typed_for(image.len()));
    let raw = fs::read(&log).unwrap();
    let frame = tentzhen_pump_guard::FRAMES[0];
    assert!(raw.windows(frame.len()).filter(|w| *w == frame).count() >= 2);
    assert!(!log.with_extension("times").exists());

    // A thread says its try returned 300 ms after the last report: inside the second the run
    // goes on listening.
    let returned = ["guard: takeover: the time returned".to_string()];
    let with_a_return = [printed(&good), vec![after(300, &returned)]].concat();
    let log = log_in("the_board_s_takeover_returned");
    assert_eq!(
        run(board(Kernel::Debug, Some(with_a_return)), &log, short).0,
        refused("printed \"guard: takeover: the time returned\"", &log)
    );

    let log = log_in("the_board_s_takeover_no_last_report");
    let cut = &good[..good.len() - 4 - 17];
    let began = Instant::now();
    assert_eq!(
        run(board(Kernel::Debug, Some(printed(cut))), &log, short).0,
        refused(
            "never printed \"Caught cap fault in send phase at address 0\", in order",
            &log
        )
    );
    // The 300 ms allowed and the second after it, and no more: not ten seconds.
    assert!(
        began.elapsed() < Duration::from_secs(8),
        "{:?}",
        began.elapsed()
    );

    let log = log_in("the_board_s_takeover_no_slot");
    let no_slot: Vec<String> = good
        .iter()
        .filter(|l| !l.contains("null cap #1."))
        .cloned()
        .collect();
    assert_eq!(no_slot.len(), good.len() - 1);
    assert_eq!(
        run(board(Kernel::Debug, Some(printed(&no_slot))), &log, short).0,
        refused(
            "the kernel never said outside_tcb_call called its empty slot 1",
            &log
        )
    );

    let log = log_in("the_board_s_takeover_elsewhere");
    let elsewhere = kernel_says(
        &attempts,
        &[
            ("time", "0x11000"),
            ("call", "0x14000"),
            ("console", "0x1100c"),
        ],
    );
    assert_eq!(
        run(board(Kernel::Debug, Some(printed(&elsewhere))), &log, short).0,
        refused(
            "outside_tcb_time stopped at 0x11000, at 0xc00025f3, not at its read of time",
            &log
        )
    );

    // The guard's own outside program, on the debug kernel, says its page.
    let log = log_in("the_board_s_takeover_a_page");
    assert_eq!(
        run(board(Kernel::Debug, None), &log, short).0,
        refused("printed \"guard: page 0: silent\"", &log)
    );

    // A frame of the pump side's cut in two by a line of the kernel's.
    let log = log_in("the_board_s_takeover_a_cut_frame");
    let at = good
        .iter()
        .position(|l| l.contains("null cap #0."))
        .unwrap();
    let frame = tentzhen_pump_guard::FRAMES[0];
    let mut bytes = Vec::new();
    for (i, line) in good.iter().enumerate() {
        if i == at {
            bytes.extend(&frame[..5]);
        }
        bytes.extend(format!("{line}\r\n").as_bytes());
        if i == at {
            bytes.extend(&frame[5..]);
        }
    }
    let cut_by_text = Some(vec![(Duration::ZERO, bytes)]);
    assert_eq!(
        run(board(Kernel::Debug, cut_by_text), &log, short).0,
        refused(
            &format!(
                "a line with bytes that are no text, as a frame cut in two leaves: {:?}",
                format!("\u{1}\u{4}\0\0\0{}", good[at])
            ),
            &log
        )
    );

    // On the verified kernel, and for the guard's own system, nothing is typed.
    let log = log_in("the_board_s_takeover_verified");
    assert_eq!(
        run(board(Kernel::Verified, None), &log, short),
        (
            Err(
                "the verified kernel reports nothing of the Takeover's tries: its run there is \
                 silences"
                    .to_string()
            ),
            vec![]
        )
    );
    let log = log_in("the_board_s_takeover_the_guard_s");
    let (c, typed) = board(Kernel::Debug, Some(printed(&good))).start(&log);
    assert_eq!(
        guard::board_tries(
            c,
            System::Guard1,
            &image,
            &attempts,
            &partition,
            &elf,
            short
        ),
        Err("the guard's own outside program tries nothing: tries is the Takeover's".to_string())
    );
    assert_eq!(*typed.lock().unwrap(), Vec::<String>::new());

    let log = log_in("the_board_s_takeover_crc");
    let other = StandIn {
        crc_in_ram: uimage::crc32(&image) ^ 1,
        ..board(Kernel::Debug, Some(printed(&good)))
    };
    let (lines, typed) = run(other, &log, short);
    assert!(lines.unwrap_err().contains("nothing was started"));
    assert_eq!(typed, typed_for(image.len())[..1]);
}

/// Which part of the run the board has for which system on which kernel: the guard's
/// conversation on either, the page's on the debug kernel; the Takeover's conversation on the
/// verified kernel and its tries on the debug kernel; the control's breach on the verified
/// kernel. Each other asking is refused, 54 of the 60 there are, and `board_run` refuses so
/// before anything is typed, and holds neither the tries nor the breach.
#[test]
fn the_board_has_each_part_of_the_run_on_the_kernel_that_can_show_it() {
    use System::{Guard1, Guard1Breached, Guard1Takeover, Step0, Step1};
    use guard::Part::{Breach, Page, Silences, Tries};
    use {Kernel::Debug, Kernel::Verified, Kernel::WithFpu};
    let allowed = [
        (Guard1, Verified, Silences),
        (Guard1, Debug, Silences),
        (Guard1, Debug, Page),
        (Guard1Takeover, Verified, Silences),
        (Guard1Takeover, Debug, Tries),
        (Guard1Breached, Verified, Breach),
    ];
    let why = |system: System, kernel: Kernel, part: guard::Part| -> &'static str {
        match (system, kernel, part) {
            (Step0 | Step1, _, _) => {
                "board-guard runs the guard, its Takeover and the Takeover's control, and no \
                 other system"
            }
            (Guard1Breached, Verified, _) => {
                "the Takeover's control has one run, breach: it is built to fail the check"
            }
            (Guard1Breached, _, _) => "the Takeover's control is run on the verified kernel alone",
            (_, WithFpu, _) => {
                "the guard is run on the board on the verified kernel and the debug kernel"
            }
            (_, _, Breach) => "the breach is the Takeover's control's, guard1-breached",
            (Guard1, Verified, Page) => {
                "the outside program says the page on the debug kernel alone"
            }
            (Guard1, _, Tries) => {
                "the guard's own outside program tries nothing: tries is the Takeover's"
            }
            (Guard1Takeover, _, Page) => "the Takeover's outside program says no page",
            (Guard1Takeover, Debug, Silences) => {
                "on the debug kernel the Takeover's line carries the kernel's reports: its run \
                 there is tries"
            }
            (Guard1Takeover, Verified, Tries) => {
                "the verified kernel reports nothing of the Takeover's tries: its run there is \
                 silences"
            }
            _ => unreachable!("{system:?} {kernel:?} {part:?} is allowed"),
        }
    };
    let (mut asked, mut refused) = (0, 0);
    for system in [Step0, Step1, Guard1, Guard1Takeover, Guard1Breached] {
        for kernel in [Verified, Debug, WithFpu] {
            for part in [Silences, Page, Tries, Breach] {
                asked += 1;
                let got = guard::board_part(system, kernel, part);
                if allowed.contains(&(system, kernel, part)) {
                    assert_eq!(got, Ok(()), "{system:?} {kernel:?} {part:?}");
                } else {
                    refused += 1;
                    assert_eq!(
                        got,
                        Err(why(system, kernel, part).to_string()),
                        "{system:?} {kernel:?} {part:?}"
                    );
                }
            }
        }
    }
    assert_eq!((asked, refused), (60, 54));

    // The runs themselves refuse so, before anything is typed: on the debug kernel the
    // Takeover has no conversation; and its tries, and the control's breach, are none.
    for (system, kernel, which, why) in [
        (
            Guard1Takeover,
            Debug,
            Silences,
            "on the debug kernel the Takeover's line carries the kernel's reports: its run \
             there is tries",
        ),
        (
            Guard1Takeover,
            Debug,
            Tries,
            "the Takeover's tries are no conversation",
        ),
        (
            Guard1Breached,
            Verified,
            Breach,
            "the control's breach is no conversation",
        ),
    ] {
        let board = StandIn {
            uboot: UBoot::AS_IT_ARRIVED,
            kernel,
            crc_in_ram: uimage::crc32(b"an image"),
            stray: "",
            timer: Timer::IN_RESET,
            takeover: Some(vec![]),
            late: "",
            timekeeper: None,
        };
        let (c, typed) = board.start(&log_in("the_board_has_each_part"));
        assert_eq!(
            guard::board_run(c, system, b"an image", which).unwrap_err(),
            why
        );
        assert_eq!(*typed.lock().unwrap(), Vec::<String>::new(), "{which:?}");
    }
}

/// The Takeover's control on the board, on the verified kernel, against the stand-in: started
/// as the guard is, it passes when, after the pump side's first read, the byte its thread
/// stores comes down the line, and as soon as it has. It fails when no byte comes in the time
/// it is given, which it waits out and no more, the check then passing; and when another byte
/// comes. On the debug kernel, and for the guard's own system, nothing is typed, and with
/// another image in RAM nothing is started. In each run that typed anything the port's bytes
/// are kept, the failed start's too.
#[test]
fn the_board_s_control_passes_when_its_thread_s_byte_comes_down_the_line() {
    let image = b"the control's image".to_vec();
    let board = |kernel, late| StandIn {
        uboot: UBoot::AS_IT_ARRIVED,
        kernel,
        crc_in_ram: uimage::crc32(&image),
        stray: "",
        timer: Timer::IN_RESET,
        takeover: None,
        late,
        timekeeper: None,
    };
    let run = |board: StandIn, log: &Path, within: Duration| {
        let (c, typed) = board.start(log);
        let went = guard::board_breach(c, System::Guard1Breached, &image, within);
        (went, typed.lock().unwrap().clone())
    };
    let fails = |gave: &str, log: &Path| {
        Err(format!(
            "the control was to fail the check with \"text on the controller's line: \
             \\\"U\\\"\", and gave {gave} ({})",
            log.display()
        ))
    };
    assert_eq!(guard::breach(), "text on the controller's line: \"U\"");

    // The stand-in sends the byte 300 ms after its first read: the run waits for it, and no
    // longer.
    let log = log_in("the_board_s_control");
    let began = Instant::now();
    let (went, typed) = run(board(Kernel::Verified, "U"), &log, Duration::from_secs(60));
    assert_eq!(went, Ok(()));
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(typed, typed_for(image.len()));
    let raw = fs::read(&log).unwrap();
    let read_then_byte = [&tentzhen_pump_guard::FRAMES[0][..], b"U"].concat();
    assert!(
        raw.ends_with(&read_then_byte),
        "{:?}",
        &raw[raw.len() - 20..]
    );

    // With no byte, the wait is the time given, counted from the first read: the stand-in's
    // second read comes 500 ms after its first, and is not in the log.
    let short = Duration::from_millis(300);
    let log = log_in("the_board_s_control_no_byte");
    let began = Instant::now();
    assert_eq!(
        run(board(Kernel::Verified, ""), &log, short).0,
        fails("Ok(())", &log)
    );
    assert!(
        began.elapsed() >= short && began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );
    let raw = fs::read(&log).unwrap();
    let read = &read_then_byte[..8];
    assert!(raw.ends_with(read), "{:?}", &raw[raw.len() - 20..]);
    assert_eq!(raw.windows(8).filter(|w| w == &read).count(), 1);
    let log = log_in("the_board_s_control_another_byte");
    assert_eq!(
        run(board(Kernel::Verified, "V"), &log, Duration::from_secs(60)).0,
        fails("Err(\"text on the controller's line: \\\"V\\\"\")", &log)
    );
    assert!(fs::read(&log).unwrap().ends_with(&[read, b"V"].concat()));

    let log = log_in("the_board_s_control_debug");
    assert_eq!(
        run(board(Kernel::Debug, "U"), &log, short),
        (
            Err("the Takeover's control is run on the verified kernel alone".to_string()),
            vec![]
        )
    );
    let log = log_in("the_board_s_control_the_guard_s");
    let (c, typed) = board(Kernel::Verified, "U").start(&log);
    assert_eq!(
        guard::board_breach(c, System::Guard1, &image, short),
        Err("the breach is the Takeover's control's, guard1-breached".to_string())
    );
    assert_eq!(*typed.lock().unwrap(), Vec::<String>::new());

    let log = log_in("the_board_s_control_crc");
    let other = StandIn {
        crc_in_ram: uimage::crc32(&image) ^ 1,
        ..board(Kernel::Verified, "U")
    };
    let (went, typed) = run(other, &log, short);
    let built = uimage::crc32(&image);
    assert_eq!(
        went.unwrap_err(),
        format!(
            "the image in the board's RAM has CRC-32 {:08x}, and the one built {built:08x}: \
             nothing was started ({})",
            built ^ 1,
            log.display()
        )
    );
    assert_eq!(typed, typed_for(image.len())[..1]);
    assert!(fs::read(&log).unwrap().ends_with(guard::PROMPT.as_bytes()));
}

/// The control for what the stand-in keeps of what it is sent as the Takeover: played the
/// guard's conversation, it lists each byte of the build tool's answers after the commands
/// typed, the first answer's first.
#[test]
fn the_stand_in_s_takeover_lists_each_byte_it_is_sent() {
    let image = b"an image".to_vec();
    let board = StandIn {
        uboot: UBoot::AS_IT_ARRIVED,
        kernel: Kernel::Debug,
        crc_in_ram: uimage::crc32(&image),
        stray: "",
        timer: Timer::IN_RESET,
        takeover: Some(vec![]),
        late: "",
        timekeeper: None,
    };
    let (c, typed) = board.start(&log_in("the_stand_in_s_takeover_lists"));
    let line = guard::board_run(c, System::Guard1, &image, guard::Part::Silences).unwrap();
    assert_eq!(line.asked.len(), 15);
    let typed = typed.lock().unwrap();
    let commands = typed_for(image.len());
    assert_eq!(typed[..commands.len()], commands);
    let sent = &typed[commands.len()..];
    // The conversation's first round answers a level of 1234 mm.
    let first: Vec<String> = guard::tank(1234)
        .iter()
        .map(|byte| format!("to the guard: {byte:#04x}"))
        .collect();
    assert_eq!(sent[..first.len()], first);
    assert!(sent.len() > 5 * first.len(), "{}", sent.len());
    assert!(sent.iter().all(|s| s.starts_with("to the guard: 0x")));
}

/// A frame of the pump side's that text cut in two is no text, wherever the cut falls: the
/// line its first part lands on is refused, and the line its last part lands on. Lines with
/// the debug kernel's colours and a tab among whole frames are text.
#[test]
fn a_frame_cut_in_two_by_text_is_no_text() {
    let marker = guard::last_before_threads(Kernel::Debug).as_bytes();
    let frames = tentzhen_pump_guard::FRAMES;
    let text = "\u{1b}[0m<<seL4>>\tone line\r\nand another\r\n".as_bytes();
    let whole = [marker, &frames[0][..], text, &frames[1][..]].concat();
    let lines = guard::tries_lines(&whole, Kernel::Debug);
    assert_eq!(lines, ["\u{1b}[0m<<seL4>>\tone line", "and another"]);
    assert_eq!(guard::all_text(&lines), Ok(()));

    let mut cuts = 0;
    for frame in frames {
        for cut in 1..frame.len() {
            let (first, last) = frame.split_at(cut);
            let raw = [marker, first, b"a line\r\n", last, b"the next\r\n"].concat();
            let lines = guard::tries_lines(&raw, Kernel::Debug);
            assert_eq!(lines.len(), 2);
            for line in &lines {
                assert_eq!(
                    guard::all_text(std::slice::from_ref(line)),
                    Err(format!(
                        "a line with bytes that are no text, as a frame cut in two leaves: \
                         {line:?}"
                    )),
                    "{frame:02x?} cut at {cut}"
                );
            }
            cuts += 1;
        }
    }
    assert_eq!(cuts, 14);
    assert_eq!(
        guard::all_text(&guard::tries_lines(
            &[marker, &frames[0][..5], b"a line\r\n"].concat(),
            Kernel::Debug
        )),
        Err(
            "a line with bytes that are no text, as a frame cut in two leaves: \
             \"\\u{1}\\u{4}\\0\\0\\0a line\""
                .to_string()
        )
    );
}

/// A run that fails and whose log can't be kept says both: why it failed, and that the log was
/// not kept. Here the log's folder is gone, and RAM holds another image.
#[test]
fn a_run_that_fails_and_can_t_keep_its_log_says_both() {
    let image = b"the image built".to_vec();
    let log = log_in("a_run_that_can_t_keep_its_log")
        .with_file_name("gone")
        .join("guard-board.raw");
    let board = StandIn {
        uboot: UBoot::AS_IT_ARRIVED,
        kernel: Kernel::Verified,
        crc_in_ram: uimage::crc32(&image) ^ 1,
        stray: "",
        timer: Timer::IN_RESET,
        takeover: None,
        late: "",
        timekeeper: None,
    };
    let (c, _) = board.start(&log);
    let no_folder = fs::write(&log, b"").unwrap_err();
    assert_eq!(
        guard::board_run(c, System::Guard1, &image, guard::Part::Silences).unwrap_err(),
        format!(
            "the image in the board's RAM has CRC-32 {:08x}, and the one built {:08x}: \
             nothing was started; and its log was not kept: {}: {no_folder}",
            uimage::crc32(&image) ^ 1,
            uimage::crc32(&image),
            log.display()
        )
    );
}

/// A run taken as it comes, not pulled apart into reads, keeps its log and no times; one pulled
/// apart keeps both, the times empty when no read came.
#[test]
fn a_run_taken_as_it_comes_keeps_no_times() {
    let conversation = |log: &Path| {
        let (from_tool, to_board) = std::io::pipe().unwrap();
        let (from_board, to_tool) = std::io::pipe().unwrap();
        drop((from_tool, to_tool));
        guard::Conversation::over(None, to_board, from_board, Kernel::Debug, log.into())
    };
    let log = log_in("a_run_taken_as_it_comes");
    assert_eq!(conversation(&log).end_raw(), Ok(vec![]));
    assert_eq!(fs::read(&log).unwrap(), b"");
    assert!(!log.with_extension("times").exists());

    let log = log_in("a_run_pulled_apart");
    assert!(conversation(&log).end().unwrap().asked.is_empty());
    assert_eq!(fs::read(&log).unwrap(), b"");
    assert_eq!(fs::read(log.with_extension("times")).unwrap(), b"");
}

/// A board that echoes the first nine bytes it is typed and then says nothing.
fn board_that_is_silent() -> (guard::Conversation, std::thread::JoinHandle<()>) {
    use std::io::{Read as _, Write as _};
    let (mut from_tool, to_board) = std::io::pipe().unwrap();
    let (from_board, mut to_tool) = std::io::pipe().unwrap();
    let echo = std::thread::spawn(move || {
        let mut bytes = [0; 9];
        if from_tool.read_exact(&mut bytes).is_ok() {
            let _ = to_tool.write_all(&bytes);
        }
        // Keeps its end open until the build tool has given up and closed its own.
        let _ = from_tool.read_to_end(&mut Vec::new());
    });
    let log = log_in("board_that_is_silent");
    let c = guard::Conversation::over(None, to_board, from_board, Kernel::Verified, log);
    (c, echo)
}

/// Before it starts the guard the build tool has U-Boot take the timer's bus and channel 0 out
/// of reset: it reads the timer's two clocks, the word that holds the resets and, after its
/// write, the word that reports them. The write clears those two bits and leaves every other
/// bit as it read it. A board whose timer is out of reset already, as the firmware the board
/// arrived with left it, is written nothing. A board with one of the two clocks off, or one
/// that does not report both resets released after the write, is not started: it is typed
/// nothing after the read that showed it.
#[test]
fn the_board_s_timer_is_taken_out_of_reset_before_the_guard_is_started() {
    assert_eq!(guard::TIMER_CLOCKS_AT, 0x1302_01f0);
    assert_eq!(guard::CLOCK_ON, 0x8000_0000);
    assert_eq!(guard::RESETS_ASSERTED_AT, 0x1302_0304);
    assert_eq!(guard::RESETS_RELEASED_AT, 0x1302_0314);
    assert_eq!(guard::TIMER_RESETS, 0x0060_0000);

    let image = b"an image for a board whose timer runs".to_vec();
    let all = typed_for(image.len());
    let board = |timer| StandIn {
        uboot: UBoot::AS_IT_ARRIVED,
        kernel: Kernel::Verified,
        crc_in_ram: uimage::crc32(&image),
        stray: "",
        timer,
        takeover: None,
        late: "",
        timekeeper: None,
    };

    let (c, typed) = board(Timer::AS_IT_ARRIVED).start(&log_in("the_board_s_timer_as_it_arrived"));
    let line = guard::board_run(c, System::Guard1, &image, guard::Part::Silences).unwrap();
    assert_eq!(line.asked.len(), 15);
    let without_the_write: Vec<String> = all
        .iter()
        .filter(|command| !command.starts_with("mw.l"))
        .cloned()
        .collect();
    assert_eq!(without_the_write.len(), all.len() - 1);
    assert_eq!(*typed.lock().unwrap(), without_the_write);

    // Only one of the two resets held: the write clears it, and keeps the rest of the word.
    let one = Timer {
        asserted: 0x1c5f_ffff,
        released: 0x23a0_0000,
        ..Timer::AS_IT_ARRIVED
    };
    let (c, typed) = board(one).start(&log_in("the_board_s_timer_one_reset"));
    guard::board_run(c, System::Guard1, &image, guard::Part::Silences).unwrap();
    assert_eq!(typed.lock().unwrap()[3], "mw.l 0x13020304 0x1c1fffff");

    for (clocks, read) in [
        ([0, 0x8000_0000], "00000000 80000000"),
        ([0x8000_0000, 0x7fff_ffff], "80000000 7fffffff"),
    ] {
        let log = log_in("the_board_s_timer_clock_off");
        let timer = Timer {
            clocks,
            ..Timer::IN_RESET
        };
        let (c, typed) = board(timer).start(&log);
        assert_eq!(
            guard::board_run(c, System::Guard1, &image, guard::Part::Silences).unwrap_err(),
            format!(
                "the timer's two clocks, at 0x130201f0, read {read}, not both on: nothing was \
                 started ({})",
                log.display()
            )
        );
        assert_eq!(*typed.lock().unwrap(), all[..2]);
    }

    for (released, read) in [
        (0x2000_6000, "20006000"),
        (0x2020_6000, "20206000"),
        (0x2040_6000, "20406000"),
    ] {
        let log = log_in("the_board_s_timer_not_released");
        let timer = Timer {
            released,
            releases: false,
            ..Timer::IN_RESET
        };
        let (c, typed) = board(timer).start(&log);
        assert_eq!(
            guard::board_run(c, System::Guard1, &image, guard::Part::Silences).unwrap_err(),
            format!(
                "the timer's resets are not both reported released: 0x13020314 reads {read}: \
                 nothing was started ({})",
                log.display()
            )
        );
        assert_eq!(*typed.lock().unwrap(), all[..5]);
    }
}

/// The stand-in's guard, started with its timer in reset, asks nothing: its clock stands still,
/// and a watch whose clock stands still never finds the line quiet for its gap. With the timer
/// as the board arrived, the same start is asked the tank's level. So the stand-in's runs that
/// are accepted are of a guard that would have asked nothing had the build tool released
/// nothing. The build tool's own run can't show it: it starts nothing with a reset held.
#[test]
fn the_stand_in_s_guard_asks_nothing_with_its_timer_in_reset() {
    let image = b"an image for a board started by hand".to_vec();
    let [prompt, _, _, bootm] = guard::board_commands(image.len());
    let started = |timer, log: &str, within: Duration| {
        let stand_in = StandIn {
            uboot: UBoot::AS_IT_ARRIVED,
            kernel: Kernel::Verified,
            crc_in_ram: uimage::crc32(&image),
            stray: "",
            timer,
            takeover: None,
            late: "",
            timekeeper: None,
        };
        let (mut c, _) = stand_in.start(&log_in(log));
        c.typed(&prompt, guard::PROMPT_WITHIN).unwrap();
        c.send(bootm.as_bytes()).unwrap();
        let asked = c.asked(within).map(|(_, read)| read);
        c.end().unwrap();
        asked
    };
    // A guard that asks does so a few milliseconds after its start: 400 ms with no read is
    // one that does not. The one that is to ask is given the time a loaded machine may take.
    let short = Duration::from_millis(400);
    assert_eq!(
        started(Timer::IN_RESET, "the_stand_in_started_in_reset", short),
        Err("no read asked within 400ms, after 0".to_string())
    );
    assert_eq!(
        started(
            Timer::AS_IT_ARRIVED,
            "the_stand_in_started_as_it_arrived",
            guard::LATE
        ),
        Ok(tentzhen_pump_guard::Read::TankLevel)
    );
    let one_clock_off = Timer {
        clocks: [0x8000_0000, 0],
        ..Timer::AS_IT_ARRIVED
    };
    assert_eq!(
        started(
            one_clock_off,
            "the_stand_in_started_with_a_clock_off",
            short
        ),
        Err("no read asked within 400ms, after 0".to_string())
    );
    let one_reset_held = Timer {
        released: 0x23a0_0000,
        ..Timer::AS_IT_ARRIVED
    };
    assert_eq!(
        started(
            one_reset_held,
            "the_stand_in_started_with_one_reset_held",
            short
        ),
        Err("no read asked within 400ms, after 0".to_string())
    );
}

/// U-Boot's `md.l` prints the address, a colon, and the words in hex, eight digits each, up to
/// four on a line, as the board's did (the lab log's entry 51). The words are read from the
/// line that starts with the address asked; an answer without that line, or with fewer words
/// on it, is refused.
#[test]
fn u_boot_s_words_are_the_hex_after_the_address() {
    let answer = "md.l 0x130201f0 2\r\n130201f0: 80000000 0000001f                    ........\r\n\
                  StarFive # ";
    assert_eq!(
        guard::words_printed(answer, 0x1302_01f0, 2),
        Ok(vec![0x8000_0000, 0x1f])
    );
    assert_eq!(
        guard::words_printed(answer, 0x1302_01f0, 1),
        Ok(vec![0x8000_0000])
    );
    let four = "13020304: 1fff9fff 00000001 00000002 00000003  ................\r\n";
    assert_eq!(
        guard::words_printed(four, 0x1302_0304, 4),
        Ok(vec![0x1fff_9fff, 1, 2, 3])
    );
    for (bad, at, count) in [
        (answer, 0x1302_01f0, 3),
        (answer, 0x1302_01f4, 1),
        (
            "md.l 0x130201f0 2\r\nUnknown command 'md.l' - try 'help'\r\n",
            0x1302_01f0,
            2,
        ),
        ("130201f0: 8000000g 80000000\r\n", 0x1302_01f0, 1),
        ("130201f0: 800000 80000000\r\n", 0x1302_01f0, 1),
        ("130201f0: +8000000 80000000\r\n", 0x1302_01f0, 1),
        (" 130201f0: 80000000\r\n", 0x1302_01f0, 1),
        ("", 0x1302_01f0, 1),
    ] {
        assert_eq!(
            guard::words_printed(bad, at, count),
            Err(format!(
                "no {count} words at {at:#x} in U-Boot's answer: {bad:?}"
            ))
        );
    }
}

/// U-Boot's `crc32` prints the CRC as eight hex digits after `==> ` (`hash_show`,
/// `common/hash.c`, u-boot/u-boot at 55084065, read 2026-12-25); an answer without them is
/// refused.
#[test]
fn u_boot_s_crc_is_the_eight_digits_after_its_arrow() {
    let answer =
        "crc32 0xa0000000 0x1e2a40\r\ncrc32 for a0000000 ... a01e2a3f ==> 0badf00d\r\nStarFive # ";
    assert_eq!(guard::crc_printed(answer), Ok(0x0bad_f00d));
    for bad in [
        "crc32 0xa0000000 0x10\r\nUnknown command 'crc32' - try 'help'\r\nStarFive # ",
        "crc32 for a0000000 ... a000000f ==> 0badf0",
        "crc32 for a0000000 ... a000000f ==> 0badf00g\r\n",
        "crc32 for a0000000 ... a000000f ==> +badf00d\r\n",
        "",
    ] {
        assert_eq!(
            guard::crc_printed(bad),
            Err(format!("no CRC-32 in U-Boot's answer: {bad:?}"))
        );
    }
}

/// What step 3's tests here hold a report to: four turns by a clock of a million ticks a
/// second, a kernel tick of 2 ms, so 2,000 of the clock's, and step 3's schedule.
const HELD: turns::Held = turns::Held {
    turns: 4,
    hz: 1_000_000,
    tick_ns: 2_000_000,
    keeper: policy::Share { runs: 5, waits: 5 },
    takers: [3, 2],
};

/// A report that keeps to [`HELD`].
fn kept() -> turns::Report {
    let turn = |i: u64| tentzhen_turns::Turn {
        ran: 10_000 + i,
        waited: 10_010 - i,
        longest: 40 + i,
        counted: [3_000 + i, 2_000],
    };
    turns::Report {
        hz: 1_000_000,
        span: 85_040,
        turns: (0..4).map(turn).collect(),
        gaps: vec![(0, 9_000), (5, 16)],
    }
}

/// What the port gives of `report`: the lines `tentzhen-turns` writes, as the timekeeper
/// calls for them, each ended as its driver ends one.
fn said_of(report: &turns::Report) -> String {
    use tentzhen_turns as said;
    let mut text = format!("{}\n", said::UP);
    said::measuring(&mut text, report.turns.len(), report.hz).unwrap();
    said::measured(&mut text, report.span).unwrap();
    for (i, turn) in report.turns.iter().enumerate() {
        said::turn_line(&mut text, i, turn).unwrap();
    }
    for &(size, count) in &report.gaps {
        said::gaps_line(&mut text, size, count).unwrap();
    }
    format!("{text}{}\n", said::DONE).replace('\n', "\r\n")
}

/// The schedules a tick off step 3's in one or more of its three turns, as a run would be held
/// to them: 26 of them.
fn a_tick_off(held: turns::Held) -> Vec<turns::Held> {
    let mut off = Vec::new();
    for a in 4..=6 {
        for b in 2..=4 {
            for c in 1..=3 {
                let other = turns::Held {
                    keeper: policy::Share {
                        runs: a,
                        waits: b + c,
                    },
                    takers: [b, c],
                    ..held
                };
                if other != held {
                    off.push(other);
                }
            }
        }
    }
    assert_eq!(off.len(), 26);
    off
}

/// A number in a line is read where the line is the form but for it, written as Rust writes
/// one: with a sign, a space or a zero before it, with anything after the form, or too large
/// for 64 bits, the line is not the form.
#[test]
fn a_line_s_numbers_are_read_only_as_rust_writes_them() {
    let form = "turn {}: ran {}";
    assert_eq!(turns::numbers("turn 3: ran 10", form), Some(vec![3, 10]));
    assert_eq!(turns::numbers("turn 0: ran 0", form), Some(vec![0, 0]));
    assert_eq!(
        turns::numbers("turn 3: ran 18446744073709551615", form),
        Some(vec![3, u64::MAX])
    );
    for other in [
        "turn 3: ran 18446744073709551616",
        "turn 03: ran 10",
        "turn 3: ran 010",
        "turn +3: ran 10",
        "turn -3: ran 10",
        "turn  3: ran 10",
        "turn 3: ran 10 ",
        "turn 3: ran 10, waited 2",
        "turn : ran 10",
        "turn 3: ran ",
        "turn 3: ran",
        " turn 3: ran 10",
        "turn 0x3: ran 10",
        "",
    ] {
        assert_eq!(turns::numbers(other, form), None, "{other:?}");
    }
    assert_eq!(turns::numbers("done", "done"), Some(vec![]));
    assert_eq!(turns::numbers("done 1", "done"), None);
    assert_eq!(turns::numbers("7", "{}"), Some(vec![7]));
}

/// The timekeeper's report is read back as `tentzhen-turns` writes it, on either kernel, with
/// whatever the machine printed before its last line before a thread runs, and empty lines
/// after. It is refused when it doesn't begin on the line after that one; when any of its
/// lines is another, is missing, or is out of order; when it ends early; when the timekeeper
/// says its clock stands still; and when anything is printed after it.
#[test]
fn the_timekeeper_s_report_is_read_as_the_library_writes_it() {
    let report = kept();
    let printed_on = |kernel: Kernel, report: &turns::Report| {
        let text = format!("{}{}", guard::last_before_threads(kernel), said_of(report));
        guard::whole_lines(text.as_bytes())
    };
    for kernel in [Kernel::Verified, Kernel::Debug] {
        let printed = printed_on(kernel, &report);
        assert_eq!(turns::read(&printed, kernel), Ok(report.clone()));
        let mut more = lines(&["U-Boot 2026.10", "", "Starting kernel ..."]);
        more.extend(printed);
        more.extend(lines(&["", ""]));
        assert_eq!(turns::read(&more, kernel), Ok(report.clone()));
    }
    // No gaps counted, and no turns: read as said. What a report is held to is not the
    // reader's.
    let bare = turns::Report {
        turns: vec![],
        gaps: vec![],
        ..report.clone()
    };
    assert_eq!(
        turns::read(&printed_on(Kernel::Verified, &bare), Kernel::Verified),
        Ok(bare)
    );

    let printed = printed_on(Kernel::Verified, &report);
    assert_eq!(
        printed,
        lines(&[
            "seL4 kernel loader | INFO   Entering kernel",
            "tentzhen-step3: partition a up",
            "tentzhen-step3: measuring 4 turns by a clock of 1000000 Hz",
            "tentzhen-step3: measured in 85040 ticks",
            "turn 0: ran 10000, waited 10010, longest 40, counted 3000 2000",
            "turn 1: ran 10001, waited 10009, longest 41, counted 3001 2000",
            "turn 2: ran 10002, waited 10008, longest 42, counted 3002 2000",
            "turn 3: ran 10003, waited 10007, longest 43, counted 3003 2000",
            "gaps from 2^0: 9000",
            "gaps from 2^5: 16",
            "tentzhen-step3: done",
        ])
    );
    let with = |i: usize, line: &str| changed(&printed, i, Some(line));
    let without = |i: usize| changed(&printed, i, None);
    let and = |at: usize, line: &str| {
        let mut more = printed.clone();
        more.insert(at, line.to_string());
        more
    };
    let loader = "\"seL4 kernel loader | INFO   Entering kernel\"";
    let unknown = "tentzhen-step3: unknown role, or not the pages its role has";
    let cases: Vec<(Vec<String>, String)> = vec![
        (without(1), "the timekeeper never said it was up".into()),
        (
            printed[1..].to_vec(),
            format!("the line before the timekeeper's first is None, not {loader}"),
        ),
        (
            and(1, unknown),
            format!("the line before the timekeeper's first is Some({unknown:?}), not {loader}"),
        ),
        // The debug kernel's run, read as the verified kernel's, and the other way.
        (
            printed_on(Kernel::Debug, &report),
            format!(
                "the line before the timekeeper's first is Some(\"DEBUG \
                 [sel4_capdl_initializer::initialize] Starting domain schedule\"), not {loader}"
            ),
        ),
        (
            with(
                2,
                "tentzhen-step3: measuring 04 turns by a clock of 1000000 Hz",
            ),
            "where how many turns it is to measure is to be, \"tentzhen-step3: measuring 04 \
             turns by a clock of 1000000 Hz\""
                .into(),
        ),
        (
            printed[..2].to_vec(),
            "the report ends before how many turns it is to measure".into(),
        ),
        (
            with(3, tentzhen_turns::STOPPED),
            "the timekeeper's clock stands still".into(),
        ),
        (
            without(3),
            "where how long the measuring took is to be, \"turn 0: ran 10000, waited 10010, \
             longest 40, counted 3000 2000\""
                .into(),
        ),
        (
            printed[..3].to_vec(),
            "the report ends before how long the measuring took".into(),
        ),
        (
            without(5),
            "where turn 1 is to be, \"turn 2: ran 10002, waited 10008, longest 42, counted \
             3002 2000\""
                .into(),
        ),
        (
            with(
                5,
                "turn 1: ran 10001, waited 10009, longest 41, counted 3001",
            ),
            "where turn 1 is to be, \"turn 1: ran 10001, waited 10009, longest 41, counted \
             3001\""
                .into(),
        ),
        (
            with(
                5,
                "turn 1: ran 10001, waited 10009, longest 41, counted 3001 2000 7",
            ),
            "where turn 1 is to be, \"turn 1: ran 10001, waited 10009, longest 41, counted \
             3001 2000 7\""
                .into(),
        ),
        (
            with(
                5,
                "turn 1: ran -10001, waited 10009, longest 41, counted 3001 2000",
            ),
            "where turn 1 is to be, \"turn 1: ran -10001, waited 10009, longest 41, counted \
             3001 2000\""
                .into(),
        ),
        // A turn's line with the index of the one before it.
        (
            with(
                5,
                "turn 0: ran 10001, waited 10009, longest 41, counted 3001 2000",
            ),
            "where turn 1 is to be, \"turn 0: ran 10001, waited 10009, longest 41, counted \
             3001 2000\""
                .into(),
        ),
        // A line of the kernel's among the turns.
        (
            and(6, "Caught cap fault in send phase at address 0"),
            "where turn 2 is to be, \"Caught cap fault in send phase at address 0\"".into(),
        ),
        (
            printed[..6].to_vec(),
            "the report ends before turn 2".into(),
        ),
        // A turn more than it said.
        (
            and(
                8,
                "turn 4: ran 10000, waited 10010, longest 40, counted 3000 2000",
            ),
            "where that it is done is to be, \"turn 4: ran 10000, waited 10010, longest 40, \
             counted 3000 2000\""
                .into(),
        ),
        (
            with(9, "gaps from 2^0: 16"),
            "where a size of gap past the last, with a count is to be, \"gaps from 2^0: 16\""
                .into(),
        ),
        (
            with(8, "gaps from 2^6: 9000"),
            "where a size of gap past the last, with a count is to be, \"gaps from 2^5: 16\""
                .into(),
        ),
        (
            with(9, "gaps from 2^64: 16"),
            "where a size of gap past the last, with a count is to be, \"gaps from 2^64: 16\""
                .into(),
        ),
        (
            with(9, "gaps from 2^5: 0"),
            "where a size of gap past the last, with a count is to be, \"gaps from 2^5: 0\"".into(),
        ),
        (
            with(10, "tentzhen-step3: panic: x"),
            "where that it is done is to be, \"tentzhen-step3: panic: x\"".into(),
        ),
        (
            printed[..10].to_vec(),
            "the report ends before that it is done".into(),
        ),
        (
            and(11, tentzhen_turns::UP),
            "after the timekeeper said it was done, \"tentzhen-step3: partition a up\"".into(),
        ),
        (
            and(11, unknown),
            format!("after the timekeeper said it was done, {unknown:?}"),
        ),
    ];
    for (printed, says) in cases {
        assert_eq!(turns::read(&printed, Kernel::Verified), Err(says));
    }
    // A report with 2^63 for its largest size is read; the sizes are those a `u64` has.
    assert_eq!(tentzhen_turns::SIZES, 64);
    let top = turns::read(&with(9, "gaps from 2^63: 16"), Kernel::Verified).unwrap();
    assert_eq!(top.gaps, [(0, 9_000), (63, 16)]);
    assert_eq!(
        turns::read(&printed_on(Kernel::Verified, &report), Kernel::Debug).unwrap_err(),
        format!(
            "the line before the timekeeper's first is Some({loader}), not \"DEBUG \
             [sel4_capdl_initializer::initialize] Starting domain schedule\""
        )
    );
}

/// A report keeps to its schedule when, in every turn, b's count rose and c's, the turn ran
/// and the wait lasted within half a kernel tick of the schedule's, and b's count rose over
/// c's nearer their turns' ratio than a turn a tick off would have it; when it has as many
/// turns as the program measures, by its clock; when the measuring took no less than its turns
/// and at most a round and half a tick more; and when the largest gap it counted is its
/// turns' longest. Each is refused a tick's half, a count or a size past its bound, and taken
/// at it. A report that keeps to its schedule keeps to none of the 26 a tick off.
#[test]
fn a_run_is_held_to_its_schedule_turn_by_turn() {
    let report = kept();
    let summary = turns::holds(&report, &HELD).unwrap();
    assert_eq!(
        summary,
        turns::Summary {
            held: HELD,
            ran: (10_000, 10_003),
            waited: (10_007, 10_010),
            total: 80_040,
            longest: 43,
            ratio: (1.5, 3_003.0 / 2_000.0),
            gaps: vec![(0, 9_000), (5, 16)],
            span: 85_040,
            by_this_computer: None,
        }
    );
    assert_eq!(HELD.clock_ticks(), Ok(2_000));

    type Change = fn(&mut turns::Report);
    let held_to = |change: Change| {
        let mut report = kept();
        change(&mut report);
        turns::holds(&report, &HELD)
    };
    let within = "within half a kernel tick of the 5 ticks of 2 ms its schedule says";
    let round = "not that and up to a round and half a kernel tick more";
    let refused: Vec<(Change, String)> = vec![
        (
            |r| r.turns[2].counted[0] = 0,
            "turn 2: b's count did not rise, so its domain had no turn in that round".into(),
        ),
        (
            |r| r.turns[3].counted[1] = 0,
            "turn 3: c's count did not rise, so its domain had no turn in that round".into(),
        ),
        (
            |r| r.turns[1].ran = 11_000,
            format!("turn 1: the timekeeper ran 11.000000 ms, not {within}"),
        ),
        (
            |r| r.turns[1].ran = 9_000,
            format!("turn 1: the timekeeper ran 9.000000 ms, not {within}"),
        ),
        (
            |r| r.turns[0].waited = 11_000,
            format!("turn 0: the timekeeper waited 11.000000 ms, not {within}"),
        ),
        (
            |r| r.turns[3].waited = 9_000,
            format!("turn 3: the timekeeper waited 9.000000 ms, not {within}"),
        ),
        (
            |r| r.turns[0].counted = [2_500, 2_000],
            "turn 0: b's count rose 1.2500 times c's, not between 1.25 and 1.75, as turns of 3 \
             and 2 ticks would have it"
                .into(),
        ),
        (
            |r| r.turns[2].counted = [3_500, 2_000],
            "turn 2: b's count rose 1.7500 times c's, not between 1.25 and 1.75, as turns of 3 \
             and 2 ticks would have it"
                .into(),
        ),
        (
            |r| r.hz = 24_000_000,
            "the timekeeper measured 4 turns by a clock of 24000000 Hz, and is built to \
             measure 4 by one of 1000000 Hz"
                .into(),
        ),
        (
            |r| {
                r.turns.pop();
            },
            "the timekeeper measured 3 turns by a clock of 1000000 Hz, and is built to measure \
             4 by one of 1000000 Hz"
                .into(),
        ),
        (
            |r| r.span = 80_039,
            format!(
                "the measuring took 80.039000 ms, and the turns it measured 80.040000 ms: {round}"
            ),
        ),
        (
            |r| r.span = 80_040 + 21_001,
            format!(
                "the measuring took 101.041000 ms, and the turns it measured 80.040000 ms: {round}"
            ),
        ),
        (
            |r| r.gaps = vec![(0, 9_000)],
            "the largest size of gap counted is Some(0), and the longest gap of any turn, 43 \
             ticks, is of size 5"
                .into(),
        ),
        (
            |r| r.gaps.push((6, 1)),
            "the largest size of gap counted is Some(6), and the longest gap of any turn, 43 \
             ticks, is of size 5"
                .into(),
        ),
        (
            |r| r.gaps = vec![],
            "the largest size of gap counted is None, and the longest gap of any turn, 43 \
             ticks, is of size 5"
                .into(),
        ),
        (
            |r| r.turns[0].longest = 64,
            "the largest size of gap counted is Some(5), and the longest gap of any turn, 64 \
             ticks, is of size 6"
                .into(),
        ),
    ];
    for (change, says) in refused {
        assert_eq!(held_to(change), Err(says));
    }
    let taken: [Change; 9] = [
        |r| r.turns[1].ran = 10_999,
        |r| r.turns[1].ran = 9_001,
        |r| r.turns[0].waited = 10_999,
        |r| r.turns[3].waited = 9_001,
        |r| r.turns[0].counted = [2_501, 2_000],
        |r| r.turns[2].counted = [3_499, 2_000],
        |r| r.span = 80_040,
        |r| r.span = 80_040 + 21_000,
        |r| r.turns[0].longest = 63,
    ];
    for (i, change) in taken.into_iter().enumerate() {
        assert!(held_to(change).is_ok(), "{i}");
    }
    let none = turns::Report {
        turns: vec![],
        ..kept()
    };
    assert_eq!(
        turns::holds(&none, &turns::Held { turns: 0, ..HELD }),
        Err("the timekeeper measured no turn".to_string())
    );

    for other in a_tick_off(HELD) {
        assert!(turns::holds(&report, &other).is_err(), "{other:?}");
    }

    // A schedule whose turn and wait differ: each is held to its own ticks.
    let uneven = turns::Held {
        keeper: policy::Share { runs: 2, waits: 5 },
        ..HELD
    };
    let mut for_uneven = kept();
    for turn in &mut for_uneven.turns {
        turn.ran -= 6_000;
    }
    for_uneven.span -= 4 * 6_000;
    assert_eq!(
        turns::holds(&for_uneven, &uneven).map(|s| (s.ran, s.waited)),
        Ok(((4_000, 4_003), (10_007, 10_010)))
    );
    assert_eq!(
        turns::holds(&report, &uneven),
        Err(
            "turn 0: the timekeeper ran 10.000000 ms, not within half a kernel tick of the 2 \
             ticks of 2 ms its schedule says"
                .to_string()
        )
    );
    for_uneven.turns[1].waited = 4_001;
    assert_eq!(
        turns::holds(&for_uneven, &uneven),
        Err(
            "turn 1: the timekeeper waited 4.001000 ms, not within half a kernel tick of the 5 \
             ticks of 2 ms its schedule says"
                .to_string()
        )
    );

    // A kernel tick is a whole number of the clock's ticks, or the run is refused.
    let clock = |hz, tick_ns| {
        turns::Held {
            hz,
            tick_ns,
            ..HELD
        }
        .clock_ticks()
    };
    assert_eq!(clock(24_000_000, 2_000_000), Ok(48_000));
    assert_eq!(clock(1_000_000_000, 2_000_000), Ok(2_000_000));
    assert_eq!(
        clock(1_000, 1_500_000),
        Err("a kernel tick of 1500000 ns is no whole number of ticks of a 1000 Hz clock".into())
    );
    assert_eq!(
        clock(100, 2_000_000),
        Err("a kernel tick of 2000000 ns is no whole number of ticks of a 100 Hz clock".into())
    );
    let fine = turns::Held { hz: 100, ..HELD };
    assert!(turns::holds(&turns::Report { hz: 100, ..kept() }, &fine).is_err());

    // Halfway to the nearest ratio a tick off, on each side.
    assert_eq!(turns::ratio_bounds(3, 2), (1.25, 1.75));
    assert_eq!(turns::ratio_bounds(1, 1), (0.75, 1.5));
    assert_eq!(turns::ratio_bounds(5, 2), (2.25, 2.75));
    assert_eq!(turns::ratio_bounds(2, 4), (0.45, (0.5 + 2.0 / 3.0) / 2.0));
    let (low, high) = turns::ratio_bounds(5, 5);
    assert!((low - (1.0 + 5.0 / 6.0) / 2.0).abs() < 1e-12 && (high - 1.1).abs() < 1e-12);
}

/// The summary's lines, times in milliseconds, with the time by this computer's clock where
/// one was taken.
#[test]
fn a_run_s_summary_is_these_lines() {
    let mut summary = turns::holds(&kept(), &HELD).unwrap();
    let wanted = lines(&[
        "4 turns of a's, and in each round b's count rose and c's; a kernel tick is 2 ms",
        "a ran 10.000000 to 10.003000 ms a turn; its schedule says 5 ticks, 10 ms",
        "a waited 10.007000 to 10.010000 ms between two turns; its schedule says 5 ticks, 10 ms",
        "a round took 20.010000 ms on average; the schedule's is 20 ms",
        "the longest between two of a's readings inside a turn: 0.043000 ms",
        "b's count rose 1.5000 to 1.5015 times c's; their turns are 3 ticks and 2",
        "gaps inside a's turns from 0.001000 ms: 9000",
        "gaps inside a's turns from 0.032000 ms: 16",
    ]);
    assert_eq!(summary.lines(), wanted);
    summary.by_this_computer = Some(Duration::from_micros(86_400));
    assert_eq!(summary.lines()[..8], wanted);
    assert_eq!(
        summary.lines()[8..],
        ["the measuring took 0.085 s by a's clock, and 0.086 s by this computer's"]
    );
}

/// What a run is held to is read from the build: the kernel's tick from the configuration
/// seL4's build wrote, the schedule from the description the image was built from, and how
/// many turns by what clock from the machine. A configuration without a tick, or with one
/// that is no number of milliseconds above nothing, is refused; and so is a description with
/// no schedule, one that leaves a domain of step 3's out, and one that gives the timekeeper's
/// domain two turns a round, or has a fourth domain in its wait.
#[test]
fn what_a_run_is_held_to_is_the_description_s_schedule_and_the_kernel_s_tick() {
    let log = log_in("what_a_run_is_held_to");
    let dir = log.parent().unwrap();
    let kernel_dir = dir.join("a-kernel");
    let config_dir = kernel_dir.join("kernel/libsel4/include/kernel");
    fs::create_dir_all(&config_dir).unwrap();
    let config_file = config_dir.join("gen_config.json");
    let config = |text: &str| fs::write(&config_file, text).unwrap();
    let (image, _) = partition_image();
    let (spec, _) =
        tentzhen_system::step3(&image, &Sizes::new(false), Machine::Virt.places()).unwrap();
    let spec: Value = serde_json::from_str(&tentzhen_system::to_json(&spec)).unwrap();
    let spec_file = dir.join("spec.json");
    let described = |schedule: Option<&[(u8, u64)]>| {
        let mut spec = spec.clone();
        if let Some(turns) = schedule {
            let entries: Vec<Value> = turns
                .iter()
                .map(|&(d, n)| serde_json::json!({"domain": d, "duration": {"Ticks": n}}))
                .collect();
            spec["domain_schedule"] = entries.into();
        }
        fs::write(&spec_file, spec.to_string()).unwrap();
    };
    let held = |machine| turns::held(&kernel_dir, dir, machine);
    let on_qemu = turns::Held {
        turns: 50,
        hz: 1_000_000_000,
        tick_ns: 2_000_000,
        keeper: policy::Share { runs: 5, waits: 5 },
        takers: [3, 2],
    };

    assert!(
        held(Machine::Virt)
            .unwrap_err()
            .contains("gen_config.json: ")
    );
    config(r#"{"TIMER_FREQUENCY": "10000000", "TIMER_TICK_MS": "2"}"#);
    assert!(held(Machine::Virt).unwrap_err().contains("spec.json: "));
    described(None);
    assert_eq!(held(Machine::Virt), Ok(on_qemu));
    assert_eq!(
        held(Machine::Star64),
        Ok(turns::Held {
            turns: 3_000,
            hz: 24_000_000,
            ..on_qemu
        })
    );
    assert_eq!(
        (
            turns::measures(Machine::Virt),
            turns::measures(Machine::Star64)
        ),
        ((50, 1_000_000_000), (3_000, 24_000_000))
    );

    config(r#"{"TIMER_TICK_MS": "10"}"#);
    assert_eq!(
        held(Machine::Virt),
        Ok(turns::Held {
            tick_ns: 10_000_000,
            ..on_qemu
        })
    );
    for (text, is) in [
        ("{}", "null"),
        (r#"{"TIMER_TICK_MS": 2}"#, "2"),
        (r#"{"TIMER_TICK_MS": "0"}"#, "\"0\""),
        (r#"{"TIMER_TICK_MS": "2.5"}"#, "\"2.5\""),
        (r#"{"TIMER_TICK_MS": "-2"}"#, "\"-2\""),
    ] {
        config(text);
        assert_eq!(
            held(Machine::Virt),
            Err(format!("{}: TIMER_TICK_MS is {is}", config_file.display()))
        );
    }
    config(r#"{"TIMER_TICK_MS": "2"}"#);

    // Another schedule of the same shape is read as it is.
    described(Some(&[(1, 4), (3, 1), (2, 5)]));
    assert_eq!(
        held(Machine::Virt),
        Ok(turns::Held {
            keeper: policy::Share { runs: 4, waits: 6 },
            takers: [5, 1],
            ..on_qemu
        })
    );
    let other_shape = "not one turn of its own and then theirs";
    for (turns, says) in [
        (&[(1, 3), (2, 3), (1, 2), (3, 2)][..], other_shape),
        (&[(1, 5), (2, 3), (3, 2), (4, 1)], other_shape),
        // A fourth domain, in a shorter wait of the timekeeper's than the other two's.
        (&[(1, 5), (2, 3), (3, 2), (1, 5), (4, 1)], other_shape),
        (&[(1, 5), (2, 5)], "the schedule never runs domain 3"),
        (&[(2, 3), (3, 2)], "the schedule never runs domain 1"),
        (&[], "the schedule starts at entry 0, which it hasn't"),
    ] {
        described(Some(turns));
        let e = held(Machine::Virt).unwrap_err();
        assert!(e.contains(says), "{e}");
    }
    let mut none = spec.clone();
    none["domain_schedule"] = Value::Null;
    none["domain_set_start"] = Value::Null;
    fs::write(&spec_file, none.to_string()).unwrap();
    assert_eq!(
        held(Machine::Virt),
        Err("the description has no domain schedule".to_string())
    );
}

/// A recording of the board's serial port is held to the schedule by the report after its
/// U-Boot last started an image: a run before that start is not read, and a recording in which
/// no image is started is refused.
#[test]
fn a_recording_of_step3_is_held_by_the_report_after_the_last_start() {
    let started = format!(
        "U-Boot 2026.10\r\nStarting kernel ...\r\n\r\n{}",
        guard::last_before_threads(Kernel::Verified)
    );
    let held_to =
        |recording: &str| turns::recording_holds(recording.as_bytes(), Kernel::Verified, &HELD);
    let report = kept();
    let mut starved = kept();
    starved.turns[2].counted[0] = 0;
    let no_turn = "turn 2: b's count did not rise, so its domain had no turn in that round";
    let once = format!("{started}{}", said_of(&report));
    assert_eq!(held_to(&once), turns::holds(&report, &HELD));
    assert!(held_to(&once).is_ok());
    // A run that broke its schedule and then one that kept it, and the other way round: the
    // last is the one held.
    let then_kept = format!("{started}{}{once}", said_of(&starved));
    assert_eq!(held_to(&then_kept), turns::holds(&report, &HELD));
    let then_broke = format!("{once}{started}{}", said_of(&starved));
    assert_eq!(held_to(&then_broke), Err(no_turn.to_string()));
    let unstarted = once.replace("Starting kernel ...", "Starting kernel");
    assert_eq!(
        held_to(&unstarted),
        Err("no image is started in the recording".to_string())
    );
}

/// Step 3's system is built under its own name, from its own partition program, and checked
/// against its own policy, on the board the board's. It has no lines to wait for on any kernel:
/// a run that only reads is refused before anything is built, since its run is held to its
/// schedule ([`turns::check`]), which is refused on the control before anything is built too.
/// It is run on the verified and the debug kernel, and is none of the guard's.
#[test]
fn step3_has_its_own_name_and_policies_and_no_run_that_only_reads() {
    let system = System::Step3;
    assert_eq!(
        (system.name(), system.partition()),
        ("step3", "tentzhen-step3")
    );
    assert!(!system.is_the_guard_s());
    assert_eq!(system.policy(Machine::Virt), policy::STEP3);
    assert_eq!(system.policy(Machine::Star64), policy::STEP3_STAR64);
    assert_ne!(policy::STEP3, policy::STEP3_STAR64);
    assert_ne!(policy::STEP3, policy::STEP1);
    for kernel in [Kernel::Verified, Kernel::WithFpu, Kernel::Debug] {
        assert_eq!(system.markers(kernel, &[], &[]), None);
        assert_eq!(
            build_and_boot(kernel, system),
            Err("step3's run is held to its schedule: turns::check".to_string())
        );
    }
    assert!(system.runs_on(Kernel::Verified) && system.runs_on(Kernel::Debug));
    assert!(!system.runs_on(Kernel::WithFpu));
    assert_eq!(
        turns::check(Kernel::WithFpu),
        Err("step3 isn't run on the with-fpu kernel".to_string())
    );
}

/// The times by the two clocks agree when they are within a hundredth of the timekeeper's
/// and the slack a line's reading is given.
#[test]
fn the_two_clocks_agree_to_a_hundredth_and_the_slack() {
    let (s, ms) = (Duration::from_secs, Duration::from_millis);
    assert_eq!(guard::SLACK, ms(50));
    assert!(turns::agree(s(60), ms(60_650)) && turns::agree(s(60), ms(59_350)));
    assert!(!turns::agree(s(60), ms(60_651)) && !turns::agree(s(60), ms(59_349)));
    assert!(!turns::agree(s(60), s(30)) && !turns::agree(s(60), s(120)));
    assert!(turns::agree(ms(100), ms(151)) && !turns::agree(ms(100), ms(152)));
}

/// What the build tool does with a stand-in for a board that runs step 3's system
/// ([`StandIn`]), on either kernel: it types what it types for the guard's, to start the
/// image, and then sends nothing; it listens until the timekeeper has said it is done, keeps
/// every byte the port gave as its log, and holds the report to its schedule, and the time the
/// measuring took by the timekeeper's clock to the time between its two lines by this
/// computer's, whatever the time since it said it was up.
///
/// Refused: an image in RAM that is not the one built, with nothing started; a timekeeper
/// whose measuring took, by this computer's clock, five times what its report says, or no
/// time; one that never says it is done; one that says its clock stands still; and one whose
/// report breaks its schedule. Each failure names the log, which holds what the port gave. A
/// log with two starts in it is held by the report after the last, as a recording is.
#[test]
fn the_board_s_timekeeper_is_started_and_its_report_held_to_its_schedule() {
    let image = b"step 3's image, as the build left it".to_vec();
    let report = kept();
    // A million ticks a second: the report's span in microseconds.
    let span = Duration::from_micros(report.span);
    let parts = |report: &turns::Report, pause: Duration| {
        let text = said_of(report);
        let (begins, rest) = text.split_once("tentzhen-step3: measured in ").unwrap();
        let (up, begins) = begins.split_once("tentzhen-step3: measuring ").unwrap();
        vec![
            (Duration::ZERO, up.as_bytes().to_vec()),
            // Longer than the two clocks may differ by: the time is not taken from here.
            (
                Duration::from_millis(200),
                format!("tentzhen-step3: measuring {begins}").into_bytes(),
            ),
            (
                pause,
                format!("tentzhen-step3: measured in {rest}").into_bytes(),
            ),
        ]
    };
    let board = |kernel, timekeeper| StandIn {
        uboot: UBoot::AS_IT_ARRIVED,
        kernel,
        crc_in_ram: uimage::crc32(&image),
        stray: "",
        timer: Timer::IN_RESET,
        takeover: None,
        late: "",
        timekeeper: Some(timekeeper),
    };
    let run = |board: StandIn, name: &str, within: Duration| {
        let log = log_in(name);
        let (c, typed) = board.start(&log);
        let went = turns::board_turns(c, &image, &HELD, within);
        let typed = typed.lock().unwrap().clone();
        (went, typed, log)
    };
    let long = Duration::from_secs(10);

    for (kernel, name) in [
        (Kernel::Verified, "the_board_s_timekeeper_verified"),
        (Kernel::Debug, "the_board_s_timekeeper_debug"),
    ] {
        let (went, typed, log) = run(board(kernel, parts(&report, span)), name, long);
        let summary = went.unwrap();
        let by_this_computer = summary.by_this_computer.unwrap();
        assert!(turns::agree(span, by_this_computer), "{by_this_computer:?}");
        assert_eq!(
            turns::Summary {
                by_this_computer: None,
                ..summary
            },
            turns::holds(&report, &HELD).unwrap()
        );
        assert_eq!(typed, typed_for(image.len()));
        let raw = fs::read(&log).unwrap();
        assert!(raw.ends_with(b"tentzhen-step3: done\r\n"));
        assert!(raw.starts_with(b"<INTERRUPT>\r\nStarFive # crc32 0xa0000000 0x24\r\n"));
        assert_eq!(
            turns::read(&since_started(&raw).unwrap(), kernel),
            Ok(report.clone())
        );
    }

    let name = "the_board_s_timekeeper_refused";
    let other = StandIn {
        crc_in_ram: uimage::crc32(&image) ^ 1,
        ..board(Kernel::Verified, parts(&report, span))
    };
    let (went, typed, _) = run(other, name, long);
    assert!(went.unwrap_err().contains("nothing was started"));
    assert_eq!(typed, typed_for(image.len())[..1]);

    for pause in [5 * span, Duration::ZERO] {
        let (went, _, log) = run(board(Kernel::Verified, parts(&report, pause)), name, long);
        let e = went.unwrap_err();
        assert!(
            e.starts_with("the measuring took 85.04ms by the timekeeper's clock, and "),
            "{e}"
        );
        assert!(
            e.ends_with(&format!(" by this computer's ({})", log.display())),
            "{e}"
        );
    }

    let mut begun = parts(&report, span);
    begun.pop();
    let short = Duration::from_millis(300);
    let (went, typed, log) = run(board(Kernel::Verified, begun), name, short);
    assert_eq!(
        went.unwrap_err(),
        format!(
            "the timekeeper did not say it was done within 300ms ({})",
            log.display()
        )
    );
    assert_eq!(typed, typed_for(image.len()));
    assert!(
        fs::read(&log)
            .unwrap()
            .ends_with(b"tentzhen-step3: measuring 4 turns by a clock of 1000000 Hz\r\n")
    );

    let still = format!(
        "{}\r\ntentzhen-step3: measuring 4 turns by a clock of 1000000 Hz\r\n{}\r\n",
        tentzhen_turns::UP,
        tentzhen_turns::STOPPED
    );
    let stopped = vec![(Duration::ZERO, still.into_bytes())];
    let (went, _, log) = run(board(Kernel::Verified, stopped), name, long);
    assert_eq!(
        went.unwrap_err(),
        format!("the timekeeper's clock stands still ({})", log.display())
    );

    let mut starved = kept();
    starved.turns[2].counted[0] = 0;
    let (went, _, log) = run(board(Kernel::Verified, parts(&starved, span)), name, long);
    assert_eq!(
        went.unwrap_err(),
        format!(
            "turn 2: b's count did not rise, so its domain had no turn in that round ({})",
            log.display()
        )
    );

    // What the port gave is held as a recording is, by the report after the last start in it:
    // that report again, and then, started once more, one that keeps to the schedule.
    let mut twice = parts(&starved, span);
    let started = format!(
        "Starting kernel ...\r\n\r\n{}",
        guard::last_before_threads(Kernel::Verified)
    );
    twice.push((Duration::ZERO, started.into_bytes()));
    twice.extend(parts(&report, span));
    let (went, _, log) = run(board(Kernel::Verified, twice), name, long);
    assert_eq!(went.map(|s| s.span), Ok(report.span));
    let raw = String::from_utf8(fs::read(&log).unwrap()).unwrap();
    assert_eq!(raw.matches(tentzhen_turns::DONE).count(), 2);
}

/// Step 3's test (`docs/riscv-computer.md`, "The steps"), on QEMU with the verified kernel:
/// its timekeeper measures fifty of its own turns, and in every round b's count rose and c's;
/// each turn ran, and each wait lasted, within half a kernel tick of the five ticks the
/// description's schedule gives each, and b's count rose over c's as three ticks to two
/// ([`turns::holds`]). The run's own lines keep to none of the 26 schedules a tick off in a
/// turn. QEMU's time there is the count of instructions run ([`turns::QEMU_TIME`]).
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn on_qemu_each_of_step3_s_domains_gets_its_turn_in_every_round_for_as_long_as_the_schedule_says() {
    step3_keeps_its_schedule_on_qemu(Kernel::Verified);
}

/// The same on the debug kernel, whose console the timekeeper's lines share with the
/// kernel's: nothing else is printed once the threads run.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn on_the_debug_kernel_step3_s_domains_get_their_turns_the_same() {
    step3_keeps_its_schedule_on_qemu(Kernel::Debug);
}

fn step3_keeps_its_schedule_on_qemu(kernel: Kernel) {
    let summary = turns::check(kernel).unwrap();
    let held = turns::Held {
        turns: 50,
        hz: 1_000_000_000,
        tick_ns: 2_000_000,
        keeper: policy::Share { runs: 5, waits: 5 },
        takers: [3, 2],
    };
    assert_eq!(summary.held, held);
    let (env, _) = Env::new().unwrap();
    let log = System::Step3
        .dir(&env, kernel, Machine::Virt)
        .join("qemu.log");
    let printed: Vec<String> = fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    let report = turns::read(&printed, kernel).unwrap();
    assert_eq!(turns::holds(&report, &held), Ok(summary));
    for other in a_tick_off(held) {
        assert!(turns::holds(&report, &other).is_err(), "{other:?}");
    }
}

/// Step 3's system is built for the board, on both kernels: its description keeps to its
/// policy for the board, on the Star64's platform, whose timer is where the description puts
/// the timekeeper's clock, and the image is one U-Boot can place. A run there is to be held
/// to 3,000 turns by the timer's 24 MHz, with the kernel's tick 48,000 of its ticks. A
/// recording that ends at the machine's last line before a thread runs is refused, and one
/// that goes on with a report that keeps to the schedule is taken, by `board-check`'s
/// function too. It is not built for the control. Nothing here runs on the board.
#[test]
#[ignore = "builds seL4 (tools in README.md): cargo test -p xtask -- --ignored"]
fn step3_is_built_for_the_board_under_the_board_s_policy() {
    let (env, _) = Env::new().unwrap();
    for kernel in [Kernel::Verified, Kernel::Debug] {
        let dir = build_board(&env, kernel, System::Step3).unwrap();
        let kernel_dir = env.kernel_dir(kernel, Machine::Star64);
        is_an_image_u_boot_can_place(&dir, &kernel_dir);
        let spec = fs::read_to_string(dir.join("spec.json")).unwrap();
        let spec: Value = serde_json::from_str(&spec).unwrap();
        let fixed: Vec<(&str, u64)> = spec["objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|o| {
                let at = o["object"]["Frame"]["paddr"].as_u64()?;
                Some((o["name"].as_str().unwrap(), at))
            })
            .collect();
        assert_eq!(
            fixed,
            [
                ("uart", tentzhen_system::UART_PADDR),
                ("clock", tentzhen_system::TIMER_PADDR)
            ],
            "{}",
            kernel.name()
        );
        let held = turns::held(&kernel_dir, &dir, Machine::Star64).unwrap();
        assert_eq!(
            held,
            turns::Held {
                turns: 3_000,
                hz: 24_000_000,
                tick_ns: 2_000_000,
                keeper: policy::Share { runs: 5, waits: 5 },
                takers: [3, 2],
            }
        );
        assert_eq!(held.clock_ticks(), Ok(48_000));

        let started = format!(
            "Starting kernel ...\r\n\r\nseL4 kernel loader | INFO   Entering kernel\r\n{}",
            match kernel {
                Kernel::Debug => guard::last_before_threads(Kernel::Debug),
                _ => "",
            }
        );
        let turn = tentzhen_turns::Turn {
            ran: 240_100,
            waited: 240_300,
            longest: 200,
            counted: [601_000, 400_500],
        };
        let report = turns::Report {
            hz: 24_000_000,
            span: 3_000 * 480_400 + 100_000,
            turns: vec![turn; 3_000],
            gaps: vec![(0, 90_000_000), (7, 12_000)],
        };
        let recording = format!("{started}{}", said_of(&report));
        let summary = turns::recorded(&env, kernel, recording.as_bytes()).unwrap();
        assert_eq!(summary, turns::holds(&report, &held).unwrap());
        assert_eq!(
            check_recording(&env, kernel, System::Step3, recording.as_bytes()),
            Ok(())
        );
        for check in [
            turns::recorded(&env, kernel, started.as_bytes()).map(|_| ()),
            check_recording(&env, kernel, System::Step3, started.as_bytes()),
        ] {
            assert_eq!(
                check,
                Err("the timekeeper never said it was up".to_string())
            );
        }
    }
    let not_built = System::Step3.dir(&env, Kernel::WithFpu, Machine::Star64);
    assert_eq!(
        build_board(&env, Kernel::WithFpu, System::Step3).unwrap_err(),
        "step3 isn't run on the with-fpu kernel"
    );
    assert!(!not_built.exists(), "{}", not_built.display());
}

/// What step 4's two clients are to say, b and then c, without their marks: each the letter
/// it was told is its name, and then what the console answered it, as its channel shows.
const SAYS: [&[&str]; 2] = [
    &[
        "name: b",
        "root: cons hello",
        "read hello: hello, from the console",
        "open cons to read: permission denied",
        "create new: permission denied",
        "two lines in one write",
        "console: not the console's line ?[2J",
        "done",
    ],
    &[
        "name: c",
        "root: cons",
        "walk hello: file not found",
        "open cons to read: permission denied",
        "create new: permission denied",
        "two lines in one write",
        "console: not the console's line ?[2J",
        "done",
    ],
];

/// What client `own` says with its own name and the other's channel's view: the lines of the
/// control's clients.
fn turned(own: usize) -> Vec<&'static str> {
    [&SAYS[own][..1], &SAYS[1 - own][1..]].concat()
}

/// What the port gives of a run of step 4's in which each client says `says`, b's lines and
/// then c's taken by turns, as `order` names the client of each line: the console's first
/// line, and each client's lines with its mark, as `tentzhen-console` writes them.
fn consoled(says: [&[&str]; 2], order: &[usize]) -> String {
    let mut next = [0; 2];
    let mut text = format!("{}\r\n", tentzhen_console::UP);
    for &client in order {
        let mark = char::from(tentzhen_system::STEP4_SHOWS[client].0);
        text += &format!("{mark}| {}\r\n", says[client][next[client]]);
        next[client] += 1;
    }
    text
}

/// Each client's lines whole, b's and then c's; c's and then b's; and one by one by turns.
fn orders() -> [Vec<usize>; 3] {
    let [b, c] = SAYS.map(<[&str]>::len);
    let by_turns = (0..b.max(c)).flat_map(|i| [(i < b).then_some(0), (i < c).then_some(1)]);
    [
        [vec![0; b], vec![1; c]].concat(),
        [vec![1; c], vec![0; b]].concat(),
        by_turns.flatten().collect(),
    ]
}

/// What step 4's console says is read by each line's mark and held to what each client is to
/// say, on either kernel, in whatever order the two clients' turns fall: every line after the
/// console's first is to be a client's, and each client's lines, in the order they came, the
/// ones its description gives it: its name, which is its mark's letter, and what its view of
/// the console shows. The control's clients are to say each the other's view under their own
/// names, and neither system's lines pass for the other's.
///
/// Refused: a run in which the console never says it is up, or says so anywhere but on the
/// line after the machine's last before a thread runs; a line with no mark, with a mark no
/// client has, or with no space after the bar; an empty line; a client's line that is another
/// line, out of its order, missing, or one too many; a client that says the other's lines, its
/// name among them; one that says its own name and the other's view, so c naming a file its
/// view has not, and b's walk to one its view has; and a client that says nothing.
#[test]
fn what_step4_s_clients_say_is_read_by_their_marks_and_held_to_what_each_is_to_say() {
    assert_eq!(exchange::CLIENTS, 2);
    let lines_of = |says: [&[&str]; 2]| {
        says.map(|lines| lines.iter().map(|l| l.to_string()).collect::<Vec<_>>())
    };
    assert_eq!(
        exchange::wanted(&tentzhen_system::STEP4_SHOWS),
        Ok(lines_of(SAYS))
    );
    assert_eq!(
        exchange::wanted(&tentzhen_system::STEP4_TURNED_SHOWS),
        Ok(lines_of([&turned(0), &turned(1)]))
    );
    assert_eq!(
        exchange::wanted(&[(b'b', &["hello"]), (b'c', &["cons"])]),
        Ok([vec![], lines_of(SAYS)[1].clone()])
    );
    assert_eq!(
        exchange::wanted(&[(b'b', &["cons"]), (b'b', &["cons"])]),
        Err(r#"[(98, ["cons"]), (98, ["cons"])]: Shared(1)"#.to_string())
    );
    assert_eq!(
        exchange::wanted(&[(b'b', &["cons"]), (b'c', &["new"])]),
        Err(r#"[(98, ["cons"]), (99, ["new"])]: no views"#.to_string())
    );
    assert_eq!(exchange::marked("b| x"), Some((0, "x")));
    assert_eq!(exchange::marked("c| b| x"), Some((1, "b| x")));
    assert_eq!(exchange::marked("c|"), Some((1, "")));
    assert_eq!(exchange::marked("b|  x"), Some((0, " x")));
    for none in [
        "b|x",
        "d| x",
        "| x",
        "",
        " b| x",
        "b x",
        "B| x",
        "console: up",
    ] {
        assert_eq!(exchange::marked(none), None, "{none:?}");
    }

    let lines = |kernel: Kernel, said: &str| -> Vec<String> {
        let all = format!("first\r\n{}{said}", guard::last_before_threads(kernel));
        guard::whole_lines(all.as_bytes())
    };
    let held = |kernel: Kernel, said: &str| {
        exchange::read(&lines(kernel, said), kernel).and_then(|said| exchange::holds(&said))
    };
    for kernel in [Kernel::Verified, Kernel::Debug] {
        for order in orders() {
            let said = consoled(SAYS, &order);
            let read = exchange::read(&lines(kernel, &said), kernel).unwrap();
            assert_eq!(read.0.len(), order.len());
            assert_eq!(
                read.0.iter().map(|(client, _)| *client).collect::<Vec<_>>(),
                order
            );
            assert_eq!([read.of(0), read.of(1)], SAYS.map(<[&str]>::to_vec));
            assert_eq!(exchange::holds(&read), Ok(()));
            assert_eq!(read.lines().join("\r\n") + "\r\n", said[13..]);
        }
    }

    let order = &orders()[2];
    let good = consoled(SAYS, order);
    let (loader, initializer) = (
        guard::last_before_threads(Kernel::Verified).trim_end(),
        guard::last_before_threads(Kernel::Debug).trim_end(),
    );
    let verified = |said: &str| held(Kernel::Verified, said);
    assert_eq!(verified(&good), Ok(()));
    // The console's first line.
    assert_eq!(
        verified(&good.replace("console: up", "console: down")),
        Err("the console never said it was up".to_string())
    );
    assert_eq!(
        exchange::read(&guard::whole_lines(good.as_bytes()), Kernel::Verified),
        Err(format!(
            "the line before the console's first is None, not {loader:?}"
        ))
    );
    assert_eq!(
        verified(&format!("b| early\r\n{good}")),
        Err(format!(
            "the line before the console's first is Some(\"b| early\"), not {loader:?}"
        ))
    );
    assert_eq!(
        held(
            Kernel::Debug,
            &good.replace("console: up", "x\r\nconsole: up")
        ),
        Err(format!(
            "the line before the console's first is Some(\"x\"), not {initializer:?}"
        ))
    );
    // On the debug kernel the line before is the initializer's, and the loader's is not it.
    let on_the_other = exchange::read(&lines(Kernel::Verified, &good), Kernel::Debug);
    assert_eq!(
        on_the_other,
        Err(format!(
            "the line before the console's first is Some({loader:?}), not {initializer:?}"
        ))
    );
    // A line that is no client's.
    for (stray, read) in [
        ("panicked at step4", "panicked at step4"),
        ("d| root: cons", "d| root: cons"),
        ("b|done", "b|done"),
        ("", ""),
        ("console: up", "console: up"),
        (
            "vm fault on data at address 0x0",
            "vm fault on data at address 0x0",
        ),
    ] {
        for at in ["b| root", "c| done"] {
            let with = good.replacen(at, &format!("{stray}\r\n{at}"), 1);
            assert_ne!(with, good);
            assert_eq!(
                verified(&with),
                Err(format!("a line that is no client's: {read:?}")),
                "{stray:?} before {at:?}"
            );
        }
        assert_eq!(
            verified(&format!("{good}{stray}\r\n")),
            Err(format!("a line that is no client's: {read:?}"))
        );
    }
    // A client's line that is another, is out of its order, is missing, or is one too many.
    let changed = |from: &str, to: &str| {
        let with = good.replacen(from, to, 1);
        assert_ne!(with, good, "{from:?}");
        verified(&with)
    };
    assert_eq!(
        changed("b| done", "b| Done"),
        Err("b's line 7 is \"Done\", and is to be \"done\"".to_string())
    );
    assert_eq!(
        changed(
            "c| walk hello: file not found",
            "c| walk hello: file not found "
        ),
        Ok(()),
        "a line read from the port has lost the spaces at its end"
    );
    assert_eq!(
        changed(
            "c| walk hello: file not found",
            "c|  walk hello: file not found"
        ),
        Err(
            "c's line 2 is \" walk hello: file not found\", and is to be \"walk hello: file not \
             found\""
                .to_string()
        )
    );
    assert_eq!(
        changed("c| done\r\n", ""),
        Err("c said 7 lines, and is to say 8".to_string())
    );
    assert_eq!(
        changed("b| root: cons hello\r\n", ""),
        Err(
            "b's line 1 is \"read hello: hello, from the console\", and is to be \"root: cons \
             hello\""
                .to_string()
        )
    );
    assert_eq!(
        verified(&format!("{good}b| done\r\n")),
        Err("b said 9 lines, and is to say 8".to_string())
    );
    assert_eq!(
        verified(&format!("{good}c|\r\n")),
        Err("c said 9 lines, and is to say 8".to_string())
    );
    let swapped: Vec<usize> = order.iter().map(|client| 1 - client).collect();
    assert_eq!(
        verified(&consoled([SAYS[1], SAYS[1]], order)),
        Err("b's line 0 is \"name: c\", and is to be \"name: b\"".to_string())
    );
    assert_eq!(
        verified(&consoled([SAYS[0], SAYS[0]], order)),
        Err("c's line 0 is \"name: b\", and is to be \"name: c\"".to_string())
    );
    // The clients' views, the other way round, each under its own name: b's walk to a file
    // its view has, and c naming a file its view has not. They are the control's lines, and
    // step 4's are not the control's.
    assert_eq!(
        verified(&consoled([&turned(0), SAYS[1]], order)),
        Err("b's line 1 is \"root: cons\", and is to be \"root: cons hello\"".to_string())
    );
    assert_eq!(
        verified(&consoled([SAYS[0], &turned(1)], order)),
        Err("c's line 1 is \"root: cons hello\", and is to be \"root: cons\"".to_string())
    );
    let as_turned = |said: &str| {
        exchange::read(&lines(Kernel::Verified, said), Kernel::Verified)
            .and_then(|said| exchange::holds_to(&said, &tentzhen_system::STEP4_TURNED_SHOWS))
    };
    assert_eq!(
        as_turned(&consoled([&turned(0), &turned(1)], order)),
        Ok(())
    );
    assert_eq!(
        as_turned(&good),
        Err("b's line 1 is \"root: cons hello\", and is to be \"root: cons\"".to_string())
    );
    let mut reads = SAYS[1].to_vec();
    reads[2] = SAYS[0][2];
    assert_eq!(
        verified(&consoled([SAYS[0], &reads], order)),
        Err(
            "c's line 2 is \"read hello: hello, from the console\", and is to be \"walk hello: \
             file not found\""
                .to_string()
        )
    );
    assert_eq!(
        verified(&consoled([SAYS[1], SAYS[0]], &swapped)),
        Err("b's line 0 is \"name: c\", and is to be \"name: b\"".to_string())
    );
    // A client that says nothing, and no client.
    let b_alone = consoled(SAYS, &[0; 8]);
    assert_eq!(
        verified(&b_alone),
        Err("c said 0 lines, and is to say 8".to_string())
    );
    assert_eq!(
        verified(&consoled(SAYS, &[])),
        Err("b said 0 lines, and is to say 8".to_string())
    );
}

/// A recording of the board's serial port is held to what step 4's clients are to say by what
/// came after its U-Boot last started an image: a run before that start is not read, and a
/// recording in which no image is started is refused. It needs none of the build's tools:
/// `board-check`'s function, which does, is held in the test of the board's build.
///
/// From the console's first line on it is held to the byte: a line with anything between its
/// text and its end, a last line cut short of its end, and anything after it, are refused.
/// Before that line, a line that is a client's or begins as the console's do, or that tells of
/// a panic, is refused; any other is let pass.
#[test]
fn a_recording_of_step4_is_held_by_what_came_after_the_last_start() {
    let started = format!(
        "U-Boot 2026.10\r\nStarting kernel ...\r\n\r\n{}",
        guard::last_before_threads(Kernel::Verified)
    );
    let held_to = |recording: &str| {
        exchange::recording_holds(recording.as_bytes(), Kernel::Verified).map(|said| said.0.len())
    };
    let [whole, _, by_turns] = orders();
    let good = format!("{started}{}", consoled(SAYS, &by_turns));
    let bad = format!("{started}{}", consoled([SAYS[1], SAYS[1]], &whole));
    let refused = "b's line 0 is \"name: c\", and is to be \"name: b\"";
    assert_eq!(held_to(&good), Ok(16));
    assert_eq!(held_to(&bad), Err(refused.to_string()));
    assert_eq!(held_to(&format!("{bad}{good}")), Ok(16));
    assert_eq!(held_to(&format!("{good}{bad}")), Err(refused.to_string()));
    assert_eq!(
        held_to(&good.replace("Starting kernel ...", "Starting kernel")),
        Err("no image is started in the recording".to_string())
    );
    assert_eq!(
        held_to(&started),
        Err("the console never said it was up".to_string())
    );
    // What follows the last line's end: nothing, an empty line, and a line with no end.
    assert_eq!(
        held_to(&format!("{good}\r\n")),
        Err("a line that is no client's: \"\"".to_string())
    );
    assert_eq!(
        held_to(&format!("{good}pani")),
        Err("a line that is no client's: \"pani\"".to_string())
    );
    assert_eq!(
        held_to(&format!("{good}b| do")),
        Err("b said 9 lines, and is to say 8".to_string())
    );
    // Blanks after the last line's end, and the recording cut short of that end.
    for tail in [" ", "\t\r", "\r", "\u{c}"] {
        assert_eq!(
            held_to(&format!("{good}{tail}")),
            Err(format!("after the last line's end: {tail:?}"))
        );
    }
    for cut in 1..=2 {
        let short = &good[..good.len() - cut];
        let last = &short[short.rfind('\n').unwrap() + 1..];
        assert_eq!(
            held_to(short),
            Err(format!("after the last line's end: {last:?}"))
        );
    }
    // Blanks before a line's end: in the console's first line, a client's among the others, and
    // the last.
    for blank in [" ", "\t", "\r", "\u{b}", "\u{85}", "\u{a0}", "\u{2028}"] {
        for line in [tentzhen_console::UP, "b| name: b", "c| done"] {
            let blanked = good.replacen(&format!("{line}\r\n"), &format!("{line}{blank}\r\n"), 1);
            assert_ne!(blanked, good);
            let line = format!("{line}{blank}\r");
            assert_eq!(
                held_to(&blanked),
                Err(format!(
                    "a line that doesn't end as the console's do: {line:?}"
                ))
            );
        }
    }
    let no_return = good.replacen("b| name: b\r\n", "b| name: b\n", 1);
    assert_eq!(
        held_to(&no_return),
        Err("a line that doesn't end as the console's do: \"b| name: b\"".to_string())
    );
    // A line between the start and the console's first.
    let early = |line: &str| {
        let begun = "Starting kernel ...\r\n";
        held_to(&good.replacen(begun, &format!("{begun}{line}\r\n"), 1))
    };
    for line in [
        "b| name: c",
        "c|",
        "console: UP",
        "a thread panicked at main.rs",
    ] {
        assert_eq!(
            early(line),
            Err(format!("before the console said it was up: {line:?}"))
        );
    }
    assert_eq!(early("    memory: ["), Ok(16));
    // An earlier run's lines aren't held, so nor are their ends.
    let blanked = good.replace("\r\n", " \r\n");
    assert_ne!(blanked, good);
    assert_eq!(held_to(&format!("{blanked}{good}")), Ok(16));
}

/// What U-Boot answers `fdt move` is read as the board's two firmwares gave it, in every
/// recording kept of a start there: the command, and then nothing, or where the tree now is.
/// Anything else is refused: an error's text, a second line, a place that is no number, and an
/// answer without the command.
#[test]
fn a_device_tree_is_moved_only_by_one_of_the_two_answers_seen() {
    let command = "fdt move ${fdtcontroladdr} ${fdt_addr_r} 0x20000\r";
    let answered = |said: &str| guard::fdt_moved(command, &format!("{said}{}", guard::PROMPT));
    let echo = "fdt move ${fdtcontroladdr} ${fdt_addr_r} 0x20000\r\n";
    assert_eq!(answered(echo), Ok(()));
    let placed = format!("{echo}Working FDT set to 46000000\r\n");
    assert_eq!(answered(&placed), Ok(()));
    for said in [
        format!("{echo}libfdt fdt_open_into(): FDT_ERR_NOSPACE\r\n"),
        format!("{placed}libfdt fdt_open_into(): FDT_ERR_NOSPACE\r\n"),
        format!("{echo}Working FDT set to \r\n"),
        format!("{echo}Working FDT set to nowhere\r\n"),
        "Working FDT set to 46000000\r\n".to_string(),
        "Unknown command 'fdt'\r\nWorking FDT set to 46000000\r\n".to_string(),
        String::new(),
    ] {
        let e = answered(&said).unwrap_err();
        assert!(e.contains("didn't move its device tree"), "{said:?}: {e}");
    }
}

/// The image a run on the board is checked against is read whole or refused: a file cut short
/// anywhere, one with a byte more, one with a byte changed in its header or after it, and none.
#[test]
fn an_image_for_the_board_is_read_whole_or_refused() {
    let flat = uimage::Flat {
        load: 0x4020_0000,
        entry: 0x4020_0000,
        bytes: (0..200).collect(),
    };
    let image = uimage::uimage(&flat, "a test's").unwrap();
    assert_eq!(uimage::whole(&image), Ok(()));
    for cut in 0..image.len() {
        assert!(uimage::whole(&image[..cut]).is_err(), "{cut}");
    }
    assert_eq!(
        uimage::whole(&[&image[..], &[0]].concat()),
        Err("its header says 0xc8 bytes follow it, and 0xc9 do".to_string())
    );
    // Another kind of file, whose header's checksum is right.
    let mut other = image.clone();
    other[0] ^= 1;
    other[4..8].fill(0);
    let checksum = uimage::crc32(&other[..uimage::HEADER]);
    other[4..8].copy_from_slice(&checksum.to_be_bytes());
    assert_eq!(
        uimage::whole(&other),
        Err("it doesn't begin with an image's header".to_string())
    );
    for at in 0..image.len() {
        let mut changed = image.clone();
        changed[at] ^= 1;
        assert!(uimage::whole(&changed).is_err(), "{at}");
    }

    let file = log_in("an_image_for_the_board");
    let dir = file.parent().unwrap();
    let path = dir.join("image.uimage");
    assert!(crate::image_in(dir).unwrap_err().contains("image.uimage"));
    fs::write(&path, &image).unwrap();
    assert_eq!(crate::image_in(dir), Ok(image.clone()));
    fs::write(&path, &image[..100]).unwrap();
    assert_eq!(
        crate::image_in(dir),
        Err(format!(
            "{}: its header says 0xc8 bytes follow it, and 0x24 do",
            path.display()
        ))
    );
    fs::write(&path, []).unwrap();
    assert_eq!(
        crate::image_in(dir),
        Err(format!("{}: 0 bytes, which is no image", path.display()))
    );
}

/// Step 4's system is built under its own name, from its own partition program, and checked
/// against one policy on QEMU and on the board, which is none of the other systems'. It has no
/// lines to wait for on any kernel: a run that only reads is refused before anything is
/// built, since its clients' lines come in the order their turns fall
/// ([`exchange::check`]), which is refused on the control before anything is built too. It is
/// run on the verified and the debug kernel, is none of the guard's, and `board-guard` runs
/// no part of it.
#[test]
fn step4_has_its_own_name_and_one_policy_and_no_run_that_only_reads() {
    let system = System::Step4;
    assert_eq!(
        (system.name(), system.partition()),
        ("step4", "tentzhen-step4")
    );
    assert!(!system.is_the_guard_s());
    assert_eq!(system.policy(Machine::Virt), policy::STEP4);
    assert_eq!(system.policy(Machine::Star64), policy::STEP4);
    for other in [policy::STEP1, policy::STEP3, policy::STEP3_STAR64] {
        assert_ne!(policy::STEP4, other);
    }
    for kernel in [Kernel::Verified, Kernel::WithFpu, Kernel::Debug] {
        assert_eq!(system.markers(kernel, &[], &[]), None);
        assert_eq!(
            build_and_boot(kernel, system),
            Err("step4's run is held to what its clients are to say: exchange::check".to_string())
        );
        for part in [
            guard::Part::Silences,
            guard::Part::Page,
            guard::Part::Tries,
            guard::Part::Breach,
        ] {
            assert_eq!(
                guard::board_part(system, kernel, part),
                Err(
                    "board-guard runs the guard, its Takeover and the Takeover's control, and \
                     no other system"
                        .to_string()
                )
            );
        }
    }
    assert!(system.runs_on(Kernel::Verified) && system.runs_on(Kernel::Debug));
    assert!(!system.runs_on(Kernel::WithFpu));
    assert_eq!(
        exchange::check(Kernel::WithFpu).map(|_| ()),
        Err("step4 isn't run on the with-fpu kernel".to_string())
    );
    assert_eq!(
        exchange::board(Kernel::WithFpu, Path::new("/dev/null")).map(|_| ()),
        Err("step 4 is run on the board on the verified kernel and the debug kernel".to_string())
    );
}

/// Step 4's control is built under its own name, from step 4's partition program, and
/// checked against a policy of its own. Its run is held to what its clients are to say, as
/// step 4's is, and by what its own description shows them; no other system has clients to
/// hold so. It is run on the verified kernel alone: on the others it is refused before
/// anything is built. It is none of the guard's, and `board-guard` runs no part of it.
#[test]
fn step4_s_control_has_its_own_name_and_policy_and_step4_s_program() {
    let system = System::Step4Turned;
    assert_eq!(
        (system.name(), system.partition()),
        ("step4-turned", System::Step4.partition())
    );
    assert!(!system.is_the_guard_s());
    assert_eq!(system.policy(Machine::Virt), policy::STEP4_TURNED);
    assert_ne!(policy::STEP4_TURNED, policy::STEP4);
    assert_eq!(system.shows(), Some(&tentzhen_system::STEP4_TURNED_SHOWS));
    assert_eq!(System::Step4.shows(), Some(&tentzhen_system::STEP4_SHOWS));
    assert_ne!(
        tentzhen_system::STEP4_TURNED_SHOWS,
        tentzhen_system::STEP4_SHOWS
    );
    for other in [
        System::Step0,
        System::Step1,
        System::Step3,
        System::Guard1,
        System::Guard1Takeover,
        System::Guard1Breached,
    ] {
        assert_eq!(other.shows(), None, "{}", other.name());
        assert_eq!(
            exchange::check_of(Kernel::Verified, other).map(|_| ()),
            Err(format!("{} has no console and clients", other.name()))
        );
    }
    for kernel in [Kernel::Verified, Kernel::WithFpu, Kernel::Debug] {
        assert_eq!(system.markers(kernel, &[], &[]), None);
        assert_eq!(
            build_and_boot(kernel, system),
            Err(
                "step4-turned's run is held to what its clients are to say: exchange::check"
                    .to_string()
            )
        );
        for part in [
            guard::Part::Silences,
            guard::Part::Page,
            guard::Part::Tries,
            guard::Part::Breach,
        ] {
            assert_eq!(
                guard::board_part(system, kernel, part),
                Err(
                    "board-guard runs the guard, its Takeover and the Takeover's control, and \
                     no other system"
                        .to_string()
                )
            );
        }
    }
    assert!(system.runs_on(Kernel::Verified));
    for kernel in [Kernel::Debug, Kernel::WithFpu] {
        assert!(!system.runs_on(kernel));
        assert_eq!(
            exchange::check_of(kernel, system).map(|_| ()),
            Err(format!(
                "step4-turned isn't run on the {} kernel",
                kernel.name()
            ))
        );
    }
}

/// What the build tool does with a stand-in for a board that runs step 4's system
/// ([`StandIn`]), on either kernel: it types the check of what is in RAM and the two commands
/// that start it, and no other, so it gives U-Boot no word to write, the reset controller's
/// among them; then it sends nothing. It listens until both clients have said they are done,
/// keeps every byte the port gave as its log, and holds what came after the start to what
/// each client is to say. An earlier run's lines, come before U-Boot's prompt, don't end the
/// listening.
///
/// Refused, with nothing started: an image in RAM that is not the one built, a built one of no
/// bytes, though U-Boot's CRC-32 of none is the same, and a device tree U-Boot says it didn't
/// move. Refused once started: clients that
/// don't both say they are done within the time given; a line that is no client's, also one
/// that comes within a second after the last client is done; and a client that says another
/// view's lines. Each failure after the start names the log, which holds what the port gave.
/// A log with two starts in it is held by what came after the last, as a recording is.
#[test]
fn the_board_s_console_is_started_by_three_commands_and_its_clients_held_to_their_lines() {
    let image = b"step 4's image, as the build left it".to_vec();
    let [whole, _, by_turns] = orders();
    let pause = Duration::from_millis(40);
    // The console's lines in three parts, the last line cut across two of them.
    let parts = |said: String| {
        let (first, rest) = said.split_at(said.len() / 3);
        let (second, last) = rest.split_at(rest.len() - 3);
        vec![
            (Duration::ZERO, first.as_bytes().to_vec()),
            (pause, second.as_bytes().to_vec()),
            (pause, last.as_bytes().to_vec()),
        ]
    };
    let board = |kernel, console| StandIn {
        uboot: UBoot::FROM_SOURCE,
        kernel,
        crc_in_ram: uimage::crc32(&image),
        stray: "",
        timer: Timer::IN_RESET,
        takeover: None,
        late: "",
        timekeeper: Some(console),
    };
    let run = |board: StandIn, name: &str, within: Duration| {
        let log = log_in(name);
        let (c, typed) = board.start(&log);
        let went = exchange::board_exchange(c, &image, within);
        let typed = typed.lock().unwrap().clone();
        (went, typed, log)
    };
    let long = Duration::from_secs(10);
    let all = typed_for(image.len());
    let typed_untimed = [all[0].clone(), all[5].clone(), all[6].clone()];
    assert!(typed_untimed[1].starts_with("fdt move ") && typed_untimed[2].starts_with("bootm "));
    assert_eq!(all.len(), 7);

    for (kernel, name) in [
        (Kernel::Verified, "the_board_s_console_verified"),
        (Kernel::Debug, "the_board_s_console_debug"),
    ] {
        let said = consoled(SAYS, &by_turns);
        let (went, typed, log) = run(board(kernel, parts(said.clone())), name, long);
        let went = went.unwrap();
        assert_eq!([went.of(0), went.of(1)], SAYS.map(<[&str]>::to_vec));
        assert_eq!(typed, typed_untimed);
        let raw = fs::read(&log).unwrap();
        assert!(raw.starts_with(b"<INTERRUPT>\r\nStarFive # crc32 0xa0000000 0x24\r\n"));
        assert!(raw.ends_with(said.as_bytes()));
        assert_eq!(exchange::recording_holds(&raw, kernel), Ok(went));
    }

    let name = "the_board_s_console_refused";
    let other = StandIn {
        crc_in_ram: uimage::crc32(&image) ^ 1,
        ..board(Kernel::Verified, parts(consoled(SAYS, &whole)))
    };
    let (went, typed, _) = run(other, name, long);
    assert!(went.unwrap_err().contains("nothing was started"));
    assert_eq!(typed, typed_untimed[..1]);

    // The firmware the board arrived with says nothing of the device tree it moved; and one that
    // says it could not is given nothing more.
    for (fdt, starts) in [
        ("", true),
        ("libfdt fdt_open_into(): FDT_ERR_NOSPACE\r\n", false),
    ] {
        let stand_in = StandIn {
            uboot: UBoot { before: "", fdt },
            ..board(Kernel::Verified, parts(consoled(SAYS, &whole)))
        };
        let (went, typed, _) = run(stand_in, name, long);
        assert_eq!(went.is_ok(), starts, "{fdt:?}: {went:?}");
        assert_eq!(typed, typed_untimed[..2 + usize::from(starts)]);
        if let Err(e) = went {
            assert!(e.contains("didn't move its device tree") && e.contains("nothing was started"));
        }
    }

    // Nothing built, and nothing asked of U-Boot.
    let nothing = StandIn {
        crc_in_ram: uimage::crc32(&[]),
        ..board(Kernel::Verified, parts(consoled(SAYS, &whole)))
    };
    let (c, typed) = nothing.start(&log_in(name));
    let went = exchange::board_exchange(c, &[], long).unwrap_err();
    assert!(went.starts_with("the image built is empty: nothing was started"));
    assert!(typed.lock().unwrap().is_empty());

    // An earlier run's last lines come before the prompt, and this run's console is slow.
    let mut slow = parts(consoled(SAYS, &by_turns));
    slow[0].0 = Duration::from_millis(1500);
    let after_another = StandIn {
        uboot: UBoot {
            before: "b| done\r\nc| done\r\n",
            ..UBoot::FROM_SOURCE
        },
        ..board(Kernel::Verified, slow)
    };
    let (went, _, _) = run(after_another, name, long);
    assert_eq!(went.map(|said| said.0.len()), Ok(16));

    // c never says it is done; and neither does.
    let short = Duration::from_millis(300);
    for unfinished in [
        consoled(SAYS, &by_turns[..by_turns.len() - 1]),
        consoled(SAYS, &by_turns[..by_turns.len() - 2]),
        consoled(SAYS, &[]),
    ] {
        let ends = unfinished.clone();
        let (went, typed, log) = run(board(Kernel::Verified, parts(unfinished)), name, short);
        assert_eq!(
            went.unwrap_err(),
            format!(
                "the clients did not both say they were done within 300ms ({})",
                log.display()
            )
        );
        assert_eq!(typed, typed_untimed);
        assert!(fs::read(&log).unwrap().ends_with(ends.as_bytes()));
    }

    // A line that is no client's, among the clients' and after the last is done.
    let stray = "vm fault on data at address 0x10000000\r\n";
    let among = consoled(SAYS, &by_turns).replacen("c| done", &format!("{stray}c| done"), 1);
    let mut after = parts(consoled(SAYS, &by_turns));
    after.push((Duration::from_millis(400), stray.as_bytes().to_vec()));
    for said in [parts(among), after] {
        let (went, _, log) = run(board(Kernel::Verified, said), name, long);
        assert_eq!(
            went.unwrap_err(),
            format!(
                "a line that is no client's: \"vm fault on data at address 0x10000000\" ({})",
                log.display()
            )
        );
    }

    let views_swapped = consoled([SAYS[1], SAYS[0]], &by_turns);
    let (went, _, log) = run(board(Kernel::Verified, parts(views_swapped)), name, long);
    assert_eq!(
        went.unwrap_err(),
        format!(
            "b's line 0 is \"name: c\", and is to be \"name: b\" ({})",
            log.display()
        )
    );

    // What the port gave is held as a recording is, by what came after the last start in it.
    let started = format!(
        "Starting kernel ...\r\n\r\n{}",
        guard::last_before_threads(Kernel::Verified)
    );
    let mut twice = parts(consoled([SAYS[1], SAYS[1]], &[1; 6]));
    twice.push((Duration::ZERO, started.into_bytes()));
    twice.extend(parts(consoled(SAYS, &whole)));
    let (went, _, log) = run(board(Kernel::Verified, twice), name, long);
    assert_eq!(went.map(|said| said.0.len()), Ok(16));
    let raw = String::from_utf8(fs::read(&log).unwrap()).unwrap();
    assert_eq!(raw.matches(tentzhen_console::UP).count(), 2);
}

/// Step 4's test (`docs/riscv-computer.md`, "The steps"), on QEMU with the verified kernel:
/// the console says it is up, and its two clients, which reach it only by 9P through pages
/// they share with it, each say through it what it answered them, every line under its
/// client's mark ([`exchange::holds`]): b, whose channel shows `cons` and `hello`, names both
/// and reads `hello`; c, whose channel shows `cons` alone, names that one, and its walk to
/// `hello` is answered that there is no such file. The run's own lines, with the two marks
/// changed for each other, are refused.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn on_qemu_step4_s_clients_each_say_through_the_console_what_their_view_of_it_shows() {
    step4_s_clients_say_their_lines_on_qemu(Kernel::Verified);
}

/// The same on the debug kernel, whose console the console partition's lines share with the
/// kernel's: nothing else is printed once the threads run, so no thread faulted.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn on_the_debug_kernel_step4_s_clients_say_the_same() {
    step4_s_clients_say_their_lines_on_qemu(Kernel::Debug);
}

fn step4_s_clients_say_their_lines_on_qemu(kernel: Kernel) {
    let said = exchange::check(kernel).unwrap();
    assert_eq!([said.of(0), said.of(1)], SAYS.map(<[&str]>::to_vec));
    assert_eq!(SAYS[1][2], "walk hello: file not found");
    let (env, _) = Env::new().unwrap();
    let log = System::Step4
        .dir(&env, kernel, Machine::Virt)
        .join("qemu.log");
    let printed: Vec<String> = fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    let read = exchange::read(&printed, kernel).unwrap();
    assert_eq!(read, said);
    assert_eq!(exchange::holds(&read), Ok(()));
    let swapped = exchange::Said(
        read.0
            .iter()
            .map(|(client, line)| (1 - client, line.clone()))
            .collect(),
    );
    assert_eq!(
        exchange::holds(&swapped),
        Err("b's line 0 is \"name: c\", and is to be \"name: b\"".to_string())
    );
}

/// Step 4's control, on QEMU with the verified kernel: step 4's program under a description
/// that gives the two clients' channels each other's files. Each client says its own name
/// under its own mark, as in step 4's run, and then what the other says there: c names `cons`
/// and `hello` and reads `hello`, and b's walk to `hello` is answered `file not found`. So
/// what a channel shows is the description's to say: the two systems' descriptions, as they
/// were built, differ in the console's views and in nothing else, and the program each maps
/// is the same bytes. The control is not built for the board.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn step4_s_control_s_clients_say_what_its_description_shows_them() {
    let said = exchange::check_of(Kernel::Verified, System::Step4Turned).unwrap();
    assert_eq!([said.of(0), said.of(1)], [turned(0), turned(1)]);
    assert_eq!(
        (turned(0)[0], turned(0)[2]),
        ("name: b", "walk hello: file not found")
    );
    assert_eq!(
        (turned(1)[0], turned(1)[2]),
        ("name: c", "read hello: hello, from the console")
    );
    // They are not step 4's lines.
    assert_eq!(
        exchange::holds(&said),
        Err("b's line 1 is \"root: cons\", and is to be \"root: cons hello\"".to_string())
    );

    let (env, _) = Env::new().unwrap();
    build(&env, Kernel::Verified, System::Step4).unwrap();
    let dir = |system: System| system.dir(&env, Kernel::Verified, Machine::Virt);
    let program = |system: System| fs::read(dir(system).join("fill/tentzhen-step4.elf")).unwrap();
    assert!(program(System::Step4) == program(System::Step4Turned));
    let spec = |system: System| -> Value {
        serde_json::from_str(&fs::read_to_string(dir(system).join("spec.json")).unwrap()).unwrap()
    };
    let (step4, mut control) = (spec(System::Step4), spec(System::Step4Turned));
    assert_ne!(step4, control);
    let views = |spec: &Value| -> Vec<(usize, u64)> {
        let objects = spec["objects"].as_array().unwrap().iter();
        objects
            .enumerate()
            .filter(|(_, o)| o["name"] == "console_tcb_main")
            .map(|(at, o)| (at, o["object"]["Tcb"]["extra"]["gprs"][4].as_u64().unwrap()))
            .collect()
    };
    let [(at, ours)] = views(&step4)[..] else {
        panic!("not one console's thread")
    };
    assert_eq!(ours, 0x0163_0362);
    assert_eq!(views(&control), [(at, 0x0363_0162)]);
    control["objects"][at]["object"]["Tcb"]["extra"]["gprs"][4] = ours.into();
    assert_eq!(step4, control);

    let not_built = System::Step4Turned.dir(&env, Kernel::Verified, Machine::Star64);
    assert_eq!(
        build_board(&env, Kernel::Verified, System::Step4Turned).unwrap_err(),
        "step4-turned is built for QEMU alone"
    );
    assert!(!not_built.exists(), "{}", not_built.display());
}

/// Step 4's system is built for the board, on both kernels: its description keeps to its
/// policy, the one it is held to on QEMU, on the Star64's platform, with the serial port the
/// one frame it places, and the image is one U-Boot can place. A recording that ends at the
/// machine's last line before a thread runs is refused, one that goes on with what the
/// clients are to say is taken, and one in which b says c's lines is refused
/// ([`check_recording`]). It is not built for the control. Nothing here runs on the board.
#[test]
#[ignore = "builds seL4 (tools in README.md): cargo test -p xtask -- --ignored"]
fn step4_is_built_for_the_board_under_the_policy_it_has_on_qemu() {
    let (env, _) = Env::new().unwrap();
    for kernel in [Kernel::Verified, Kernel::Debug] {
        let dir = build_board(&env, kernel, System::Step4).unwrap();
        let kernel_dir = env.kernel_dir(kernel, Machine::Star64);
        is_an_image_u_boot_can_place(&dir, &kernel_dir);
        let spec = fs::read_to_string(dir.join("spec.json")).unwrap();
        let spec: Value = serde_json::from_str(&spec).unwrap();
        let fixed: Vec<(&str, u64)> = spec["objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|o| {
                let at = o["object"]["Frame"]["paddr"].as_u64()?;
                Some((o["name"].as_str().unwrap(), at))
            })
            .collect();
        assert_eq!(
            fixed,
            [("uart", tentzhen_system::UART_PADDR)],
            "{}",
            kernel.name()
        );
        let started = format!(
            "Starting kernel ...\r\n\r\nseL4 kernel loader | INFO   Entering kernel\r\n{}",
            match kernel {
                Kernel::Debug => guard::last_before_threads(Kernel::Debug),
                _ => "",
            }
        );
        let recording = format!("{started}{}", consoled(SAYS, &orders()[2]));
        assert_eq!(
            check_recording(&env, kernel, System::Step4, recording.as_bytes()),
            Ok(())
        );
        assert_eq!(
            check_recording(&env, kernel, System::Step4, started.as_bytes()),
            Err("the console never said it was up".to_string())
        );
        let other = format!("{started}{}", consoled([SAYS[1], SAYS[1]], &orders()[0]));
        assert_eq!(
            check_recording(&env, kernel, System::Step4, other.as_bytes()),
            Err("b's line 0 is \"name: c\", and is to be \"name: b\"".to_string())
        );
    }
    let not_built = System::Step4.dir(&env, Kernel::WithFpu, Machine::Star64);
    assert_eq!(
        build_board(&env, Kernel::WithFpu, System::Step4).unwrap_err(),
        "step4 isn't run on the with-fpu kernel"
    );
    assert!(!not_built.exists(), "{}", not_built.display());
}

/// Each of the brain's parts did every turn but its first within its time in a round, and used no
/// more than two thirds of its stack.
fn had_time_and_room(diaries: &brain::Diaries) {
    let panel = diaries.panel.unwrap().turns;
    let (guard, table) = (diaries.guard.unwrap(), diaries.table.unwrap().turns);
    let (app, stack) = (
        diaries.app.unwrap(),
        (tentzhen_partition_abi::BRAIN_STACK_PAGES * 4096) as u32,
    );
    // A kernel tick is two milliseconds.
    let ticks = tentzhen_system::BRAIN_TICKS.map(|(_, ticks)| u32::try_from(ticks).unwrap());
    for (turns, ticks) in [(panel, ticks[0]), (guard, ticks[1]), (table, ticks[3])] {
        assert!((1..2_000 * ticks).contains(&turns.longest), "{turns:?}");
        assert!((1..stack / 3 * 2).contains(&turns.stack), "{turns:?}");
    }
    assert!((1..stack / 3 * 2).contains(&app.stack), "{app:?}");
    // One each round, from the first round of them all to the last.
    assert!(panel.turns.abs_diff(guard.turns) <= 2 && panel.turns.abs_diff(table.turns) <= 60);
}

/// Stage 2 of the brain that docks to machines (`docs/machine-dock.md`), on QEMU with the verified
/// kernel: its panel, its guard and its app, and a pretend massage table, each in a partition of
/// its own. The build tool types the keys. Someone lies down, the hands look them over, a helper
/// says that the map is right, and the hands press on them. Then a key stops it: the table's run is
/// off in the same round of the schedule, and both hands go to their places. The judge in the
/// pretend room saw nobody harmed ([`brain::check`]).
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn a_key_stops_the_brain_s_table_in_the_same_round_and_nobody_is_harmed() {
    let seen = brain::check(System::Brain).unwrap();
    assert!(seen.stop.unwrap() <= brain::ROUND);
    had_time_and_room(&seen.diaries);
}

/// A wait on the brain's run is over by the table's clock, however slow this computer is, and by
/// this computer's only once the table's has stood still for two minutes. It begins at the table's
/// first turn.
#[test]
fn a_slow_computer_doesn_t_end_a_wait_and_a_clock_that_stands_still_does() {
    let start = Instant::now();
    let at = |s| start + Duration::from_secs(s);
    // A tenth as fast as the table's clock: 80 s of it take over 13 minutes.
    let mut wait = brain::Wait::new(80_000, 0, start);
    assert_eq!(wait.over(0, at(100)), None);
    for s in 0..=800 {
        assert_eq!(wait.over(5_000 + 100 * s, at(100 + s)), None, "{s}");
    }
    let why = wait.over(85_001, at(901)).unwrap();
    assert_eq!(why, "not within 80001 ms of the table's clock");

    let mut wait = brain::Wait::new(80_000, 5_000, start);
    assert_eq!(wait.over(6_000, at(110)), None);
    assert_eq!(wait.over(6_000, at(110) + brain::STILL), None);
    let why = wait.over(6_000, at(111) + brain::STILL).unwrap();
    let still = "the table's clock stood still for 121s, 1000 ms into the wait";
    assert_eq!(why, still);
    // And one that never began.
    let mut wait = brain::Wait::new(80_000, 0, start);
    assert!(wait.over(0, at(1) + brain::STILL).is_some());
}

/// On a processor a quarter as fast, a massage with every app in it goes on until both hands leave,
/// cut short by the key for the next part every five seconds. The guard takes a turn for each of
/// the table's and the app for each of the guard's, but for three at the most. The guard has every
/// row to write when it first finds a table and when it first shows the app the map, and then its
/// turn is cut in two. A guard that three times in a row has no answer yet when it comes to its
/// next turn has its run end before that, and so has an app that is silent, for longer than a
/// target holds with no hand on them and for five seconds with one.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn the_brain_keeps_up_on_a_processor_a_quarter_as_fast() {
    let kept = brain::keeps_up().unwrap();
    let all = [
        "cups",
        "kneading",
        "knots",
        "long strokes",
        "lotion",
        "warmth",
    ];
    assert!(all.iter().all(|app| kept.apps.contains(*app)), "{kept:?}");
    let (guard, app) = kept.turns();
    let table = kept.diaries.table.unwrap().turns.turns;
    // They are read at one moment, which may be between one part's turn and the next's.
    assert!(guard > 5_000 && guard.abs_diff(app) <= 3, "{guard} {app}");
    assert!(guard.abs_diff(table) <= 3, "{guard} {table}");
}

/// Its Takeover: the app is taken over while its hands press on someone, and then asks for whatever
/// might do harm, thousands of times a second. A key 5 seconds later stops the table in the same
/// round as it does without, and nobody is harmed.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn an_app_of_the_brain_s_that_is_taken_over_harms_nobody_and_can_t_hold_up_a_stop() {
    let seen = brain::check(System::BrainTaken).unwrap();
    assert!(seen.stop.unwrap() <= brain::ROUND);
    assert!(seen.diaries.wild() > 10_000);
    had_time_and_room(&seen.diaries);
}

/// The Takeover's control: with the guard's page for the machine to write as well, the same app
/// keeps the table going for 5 seconds after the panel wants it stopped, and the judge sees someone
/// harmed. So the runs above would show either, were it so. Neither the Takeover nor its control is
/// built for the board.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn an_app_that_can_write_the_guard_s_page_keeps_the_table_going() {
    let seen = brain::check(System::BrainReached).unwrap();
    assert!(seen.stop.is_none() && seen.on >= 5_000);
    assert!(seen.diaries.table.unwrap().harms > 0);

    let (env, _) = Env::new().unwrap();
    for system in [System::BrainTaken, System::BrainReached] {
        let not_built = system.dir(&env, Kernel::Verified, Machine::Star64);
        assert_eq!(
            build_board(&env, Kernel::Verified, system).unwrap_err(),
            format!("{} is built for QEMU alone", system.name())
        );
        assert!(!not_built.exists(), "{}", not_built.display());
    }
}

/// The brain is built for the board, on both kernels: its description keeps to its policy for the
/// board, on the Star64's platform, whose timer is where the description puts the clock, and the
/// image is one U-Boot can place. It is not built for the control kernel. Nothing here runs on the
/// board.
#[test]
#[ignore = "builds seL4 (tools in README.md): cargo test -p xtask -- --ignored"]
fn the_brain_is_built_for_the_board_under_the_board_s_policy() {
    let (env, _) = Env::new().unwrap();
    let all = [
        System::Brain,
        System::BrainOnALine,
        System::BrainOnALineStands,
        System::BrainWatched,
        System::BrainPulsed,
    ];
    let each = |kernel| all.map(|system| (kernel, system));
    for (kernel, system) in [each(Kernel::Verified), each(Kernel::Debug)].concat() {
        let dir = build_board(&env, kernel, system).unwrap();
        is_an_image_u_boot_can_place(&dir, &env.kernel_dir(kernel, Machine::Star64));
        let spec = fs::read_to_string(dir.join("spec.json")).unwrap();
        let spec: Value = serde_json::from_str(&spec).unwrap();
        let objects = spec["objects"].as_array().unwrap().iter();
        let fixed: Vec<(&str, u64)> = objects
            .filter_map(|o| {
                let at = o["object"]["Frame"]["paddr"].as_u64()?;
                Some((o["name"].as_str().unwrap(), at))
            })
            .collect();
        let mut its = vec![
            ("uart", tentzhen_system::UART_PADDR),
            ("clock", tentzhen_system::TIMER_PADDR),
            ("panel_diary", 0x6000_0000),
            ("guard_diary", 0x6000_1000),
            ("app_diary", 0x6000_2000),
        ];
        match system {
            System::Brain => its.push(("table_diary", 0x6000_3000)),
            System::BrainWatched => {
                its.insert(2, ("watchdog", 0x1307_0000));
                its.push(("table_diary", 0x6000_3000));
            }
            System::BrainPulsed => {
                // They are in the order of where they are, and the block is below the timer.
                its.insert(1, ("pulses", 0x120d_0000));
                its.push(("table_diary", 0x6000_3000));
            }
            _ => its.insert(1, ("line", tentzhen_system::LINE_PADDR)),
        }
        assert_eq!(fixed, its, "{} {}", kernel.name(), system.name());
    }
    for system in all {
        assert_eq!(
            build_board(&env, Kernel::WithFpu, system).unwrap_err(),
            format!("{} isn't run on the with-fpu kernel", system.name())
        );
    }
    assert_eq!(
        build(&env, Kernel::Verified, System::BrainOnALine).err(),
        Some("brain-line is built for the board alone".to_string())
    );
    assert_eq!(
        build(&env, Kernel::Verified, System::BrainWatched).err(),
        Some("brain-watched is built for the board alone".to_string())
    );
    assert_eq!(
        build(&env, Kernel::Verified, System::BrainPulsed).err(),
        Some("brain-pulsed is built for the board alone".to_string())
    );
}

/// On the debug kernel, which reports every fault: none of the brain's parts has one in its first
/// three seconds.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn none_of_the_brain_s_parts_faults() {
    brain::faults(System::Brain).unwrap();
}

/// And in its Takeover each of four threads in the app's partition is reported stopped at what it
/// tries: to write a page of the guard's that it can only read, to read the serial port where the
/// panel has it, to read the clock where the kernel has it, and to read the time.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn what_the_brain_s_taken_over_app_is_not_allowed_is_reported_stopped() {
    brain::faults(System::BrainTaken).unwrap();
}

/// The brain's seven systems are built from one program, the first two under one policy on QEMU.
/// The first is built for the board too, under a policy of its own. The next two, whose guard has
/// a line, are built for the board alone, under another: the one for use, and the one for the trial
/// in which its panel and its guard stand still on purpose. The last two are built for the board
/// alone too, each under the board's policy with one page after it: the one whose guard feeds the
/// chip's watchdog, with the watchdog's, and the one whose table part sets the chip's pulses,
/// with the pulse block's. Their runs are [`brain`]'s, and those trials' ([`crate::stands`],
/// [`crate::watched`], [`crate::pulsed`]): nothing else runs them.
#[test]
fn the_brain_s_systems_have_their_own_names_and_one_program_and_five_are_for_the_board() {
    let line = System::BrainOnALine;
    let all = [
        System::Brain,
        System::BrainTaken,
        System::BrainReached,
        line,
        System::BrainOnALineStands,
        System::BrainWatched,
        System::BrainPulsed,
    ];
    assert_eq!(
        all.map(System::name),
        [
            "brain",
            "brain-taken",
            "brain-reached",
            "brain-line",
            "brain-line-stands",
            "brain-watched",
            "brain-pulsed"
        ]
    );
    assert_eq!(
        all.map(|system| system.for_qemu().then(|| system.policy(Machine::Virt))),
        [
            Some(policy::BRAIN),
            Some(policy::BRAIN),
            Some(policy::BRAIN_REACHED),
            None,
            None,
            None,
            None
        ]
    );
    assert_eq!(
        all.map(|system| system
            .for_the_board()
            .then(|| system.policy(Machine::Star64))),
        [
            Some(policy::BRAIN_STAR64),
            None,
            None,
            Some(policy::BRAIN_LINE_STAR64),
            Some(policy::BRAIN_LINE_STAR64),
            Some(policy::BRAIN_WATCHED_STAR64),
            Some(policy::BRAIN_PULSED_STAR64)
        ]
    );
    // The last two's policies are the board's, word for word, and then one page each: the
    // watchdog's, and the pulse block's.
    let added = policy::BRAIN_WATCHED_STAR64.strip_prefix(policy::BRAIN_STAR64);
    assert!(added.is_some_and(|added| added.contains("name = \"watchdog\"")));
    assert!(added.is_some_and(|added| !added.contains("pulses")));
    let added = policy::BRAIN_PULSED_STAR64.strip_prefix(policy::BRAIN_STAR64);
    assert!(added.is_some_and(|added| added.contains("name = \"pulses\"")));
    assert!(added.is_some_and(|added| !added.contains("watchdog")));
    for system in all {
        assert_eq!(system.partition(), "tentzhen-brain");
        assert!(system.is_the_brain_s() && !system.is_the_guard_s());
        assert!(system.shows().is_none() && !system.runs_on(Kernel::WithFpu));
        assert!(system.runs_on(Kernel::Verified));
        assert_eq!(
            system.runs_on(Kernel::Debug),
            system != System::BrainReached
        );
        for kernel in [Kernel::Verified, Kernel::Debug, Kernel::WithFpu] {
            assert_eq!(system.markers(kernel, &[], &[]), None);
            assert_eq!(
                build_and_boot(kernel, system),
                Err(format!(
                    "{}'s run is worked by keys: brain::check",
                    system.name()
                ))
            );
        }
    }
    let others = [System::Step0, System::Step4, System::Guard1Takeover];
    assert!(
        others
            .iter()
            .all(|system| !system.is_the_brain_s() && system.for_the_board() && system.for_qemu())
    );
    assert!(!System::Step4Turned.for_the_board());
    assert_eq!(
        brain::faults(System::BrainReached),
        Err("brain-reached isn't run on the debug kernel".to_string())
    );
    assert!(brain::faults(line).is_err());
}

/// What is wrong with a stand-in for a board that runs the brain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BrainWith {
    Nothing,
    /// Its guard says that its longest turn took this long, in microseconds.
    AGuardOf(u32),
    /// The same, and it says besides how a line went.
    ALine(u32),
    /// Its panel takes no key.
    NoKeys,
    /// Its panel takes no Stop.
    NoStop,
    /// Its app is silent once somebody has been pressed on for this many rounds.
    AnAppThatEnds(u32),
    /// Its app never asks for anything.
    NoApp,
    /// Its table stands still once somebody has been pressed on for this many rounds.
    ATableThatStops(u32),
    /// Its table stands still once somebody has been pressed on and the panel wants no run.
    ATableThatStaysAsItIs,
}

/// What a panel sends in a turn.
struct Bytes(Vec<u8>);

impl tentzhen_menu::screen::Out for Bytes {
    fn put(&mut self, byte: u8) {
        self.0.push(byte);
    }
    fn room(&self) -> usize {
        tentzhen_menu::parts::SENDS - self.0.len()
    }
}

/// A stand-in for a board that runs the brain: U-Boot's part is [`StandIn`]'s, and then the brain's
/// own four parts take their turns, each with its pages, one round of 12 ms after another. It is
/// not the board, nor seL4: it shows what the build tool does with a brain that behaves, or
/// doesn't.
///
/// The conversation is given with it, and the clock it goes by ([`brain::Eyes::Screen`]). Each look
/// at the clock is one round, once every byte sent before has been taken at the other end, so that
/// how fast this computer is changes nothing.
fn a_board_with_the_brain(
    crc_in_ram: u32,
    with: BrainWith,
    log: &Path,
) -> (guard::Conversation, Typed, brain::ScreenClock) {
    use std::cell::Cell;
    use std::io::Write as _;
    use tentzhen_menu::outside::{AppPages, AppPart, TablePages, TablePart};
    use tentzhen_menu::parts::{GuardPages, GuardPart, PERSON_PAGES, PanelPages, PanelPart};

    let stand_in = StandIn {
        uboot: UBoot::FROM_SOURCE,
        kernel: Kernel::Verified,
        crc_in_ram,
        stray: "",
        timer: Timer::IN_RESET,
        takeover: None,
        late: "",
        timekeeper: None,
    };
    let (started, starts) = std::sync::mpsc::channel();
    let (c, typed) = stand_in.starts(log, move |_, to_tool, said, bytes, timer, _| {
        started
            .send((to_tool, said, bytes, timer.counts()))
            .unwrap();
    });

    // A page each, but for the person's, for as long as the test runs.
    let memory = [1, 1, 1, 1, PERSON_PAGES, 1, 1, 1, 1].map(|pages| -> &'static [Cell<u32>] {
        Box::leak(vec![Cell::new(0); pages * 1_024].into_boxed_slice())
    });
    let [order, wheel, shown, look, person, said, answer, ask, canvas] = memory;
    let mut panel = Box::new(PanelPart::new());
    let mut panel_pages = PanelPages {
        order,
        wheel,
        shown,
        canvas,
    };
    let mut guard = Box::new(GuardPart::new(1));
    let mut guard_pages = GuardPages {
        order,
        ask,
        answer,
        shown,
        look,
        person,
        said,
    };
    let mut app = Box::new(AppPart::new());
    let mut app_pages = AppPages {
        look,
        wheel,
        person,
        ask,
        canvas,
    };
    let usual = tentzhen_massage::body::Make::USUAL;
    let mut table = Box::new(TablePart::new(usual, 2, 3_000));
    let mut table_pages = TablePages { said, answer };
    let (mut line, mut now, mut sent) = (None, 0, 0);
    let (mut next, mut pressed) = (0, 0);
    panel.diary.turns.longest = 412;
    guard.diary.longest = match with {
        BrainWith::AGuardOf(longest) | BrainWith::ALine(longest) => longest,
        _ => 1_234,
    };
    guard.line = matches!(with, BrainWith::ALine(_)).then_some(tentzhen_menu::cable::Counts {
        heard: 9_999,
        lost: 3,
        unsent: 1,
    });
    let clock = move |came: usize| {
        let (to_tool, said, bytes, counts) = line.get_or_insert_with(|| {
            let long = Duration::from_secs(20);
            starts.recv_timeout(long).expect("the image was started")
        });
        if came < *said + sent || !*counts {
            return now;
        }
        // The first turn is at 0, as on the board, whose clock begins there.
        now = next;
        next += brain::ROUND;
        let mut out = Bytes(if sent == 0 {
            b"\x1b[2J".to_vec()
        } else {
            vec![]
        });
        let keys = bytes.try_iter().filter(|key| match with {
            BrainWith::NoKeys => false,
            BrainWith::NoStop => *key != b' ',
            _ => true,
        });
        panel.turn(now, keys.map(Ok), &mut panel_pages, &mut out);
        guard.turn(now, &mut guard_pages);
        let silent = match with {
            BrainWith::AnAppThatEnds(rounds) => pressed >= rounds,
            BrainWith::NoApp => true,
            _ => false,
        };
        if !silent {
            app.turn(&mut app_pages);
        }
        let still = match with {
            BrainWith::ATableThatStops(rounds) => pressed >= rounds,
            BrainWith::ATableThatStaysAsItIs => pressed > 0 && !panel.diary.wants,
            _ => false,
        };
        if !still {
            table.turn(now, &mut table_pages);
        }
        pressed += u32::from(table.diary.presses != [0; 2]);
        assert_eq!(table.diary.harms, 0);
        sent += out.0.len();
        to_tool.write_all(&out.0).unwrap();
        now
    };
    (c, typed, Box::new(clock))
}

/// The brain's run on the board ([`brain::board_run`]), with a stand-in for the board. The build
/// tool starts the image as it starts the others, and works the brain by keys and its screen: a key
/// stops it, and then a massage goes on to its end through every app. The longest turns are what
/// the screen's last row says.
///
/// Refused: an image in RAM that is not the one built, with nothing started; a brain that takes no
/// key, or no Stop; a table that isn't seen to let go after the key; a run that is over before a
/// hand presses, before the key or before the massage's end, by an app or a table that stands
/// still; and a guard whose longest turn is as long as its time in the schedule.
#[test]
fn the_board_s_brain_is_worked_by_its_screen_alone() {
    let image = b"the brain's image, as the build left it".to_vec();
    let crc = uimage::crc32(&image);
    let run = |crc, with: BrainWith| {
        let image = b"the brain's image, as the build left it";
        let log = log_in(&format!("the_board_s_brain_{with:?}_{crc:08x}"));
        let (c, typed, clock) = a_board_with_the_brain(crc, with, &log);
        let went = brain::board_run(c, image, clock, Duration::ZERO);
        let typed = typed.lock().unwrap().clone();
        (went, typed, log)
    };
    let (seen, typed, log) = run(crc, BrainWith::Nothing);
    let seen = seen.unwrap();
    assert_eq!(typed, typed_for(image.len()));
    assert_eq!(seen.longest, [412, 1_234]);
    assert!((1..1_000).contains(&seen.said), "{seen:?}");
    let all = [
        "cups",
        "kneading",
        "knots",
        "long strokes",
        "lotion",
        "warmth",
    ];
    assert!(all.iter().all(|app| seen.apps.contains(*app)), "{seen:?}");
    let raw = fs::read(&log).unwrap();
    assert!(raw.windows(4).any(|w| w == b"\x1b[2J"));
    assert_eq!(
        seen.lines()[2],
        "the longest turns: the panel's 412 us of its 2000, the guard's 1234 us of its 2000"
    );

    let (went, typed, _) = run(crc ^ 1, BrainWith::Nothing);
    assert!(went.unwrap_err().contains("nothing was started"));
    assert_eq!(typed, typed_for(image.len())[..1]);

    let slow = "a turn took longer than its time: ";
    let refused = [
        (BrainWith::AGuardOf(2_000), slow),
        (
            BrainWith::NoKeys,
            "not within 2004 ms of this computer's clock: the tools are clean",
        ),
        (
            BrainWith::NoStop,
            "not within 1008 ms of this computer's clock: the screen says that a key stopped it",
        ),
        (BrainWith::NoApp, "the run was over before a hand pressed"),
        (
            BrainWith::ATableThatStaysAsItIs,
            "the hands are not both seen to be off ten seconds after the key",
        ),
        (
            BrainWith::ATableThatStops(50),
            "the run was over before the key",
        ),
        (BrainWith::AnAppThatEnds(1_000), "the run was over at "),
    ];
    // Side by side, since each is a run of its own.
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let (went, ..) = run(crc, BrainWith::AGuardOf(1_999));
            assert_eq!(went.map(|seen| seen.longest), Ok([412, 1_999]));
        });
        for (with, why) in refused {
            scope.spawn(move || {
                let (went, _, log) = run(crc, with);
                let e = went.unwrap_err();
                assert!(e.starts_with(why), "{with:?}: {e}");
                assert!(e.contains(&log.display().to_string()), "{with:?}: {e}");
            });
        }
    });
}

/// The run with the table at this computer's end of a line ([`brain::line_run`]) holds the brain to
/// what the table says too. Here the table is the one on the stand-in's chip, and what this
/// computer's is to have seen is made up: the brain with a line and a table that hears it are run
/// whole in [`line`].
///
/// Refused, each with the brain's part of the run gone well: a table that heard nothing, that is
/// not at rest ten seconds after the key, that had no Stop after it, that harmed someone, or that
/// never pressed; a guard whose longest turn is as long as its time, which is 6 ms here; a brain
/// that says nothing of a line; and wires that aren't right, with nothing started.
#[test]
fn a_brain_with_a_line_is_held_to_what_the_table_saw() {
    use crate::table::Heard;
    use tentzhen_menu::outside::{TableDiary, TablePart};
    let image = b"the brain's image, as the build left it";
    let run = |name: &str, with, heard: Heard, wires: Result<()>| {
        let log = log_in(&format!("a_brain_with_a_line_{name}"));
        let (c, typed, clock) = a_board_with_the_brain(uimage::crc32(image), with, &log);
        let far = brain::Far {
            heard: std::sync::Arc::new(Mutex::new(heard)),
            clock: std::sync::Arc::new(|| 1_000),
        };
        let went = brain::line_run(c, image, |_| wires, clock, far, Duration::ZERO);
        let typed = typed.lock().unwrap().clone();
        (went, typed)
    };
    let table = TableDiary {
        parked: true,
        hardest: 8_000,
        ..TablePart::new(tentzhen_massage::body::Make::USUAL, 1, 0).diary
    };
    let saw = |table: TableDiary| Heard {
        messages: 70,
        damaged: 2,
        stops: vec![900, 4_000, 9_000],
        slowest: 250,
        diary: Some(table),
    };
    let good = saw(table);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let (went, typed) = run("good", BrainWith::ALine(5_999), good.clone(), Ok(()));
            assert_eq!(typed, typed_for(image.len()));
            let went = went.unwrap();
            assert_eq!((went.longest, went.times), ([412, 5_999], [2_000, 6_000]));
            let far = brain::FarSaw {
                stop: 3_000,
                hardest: 8_000,
                harms: 0,
                messages: 70,
                damaged: 2,
                slowest: 250,
                guard: [3, 1],
            };
            assert_eq!(went.far, Some(far));
        });
        scope.spawn(|| {
            let wires = Err("a wire is off".to_string());
            let (went, typed) = run("wires", BrainWith::ALine(1), good.clone(), wires);
            let e = went.unwrap_err();
            assert!(e.starts_with("a wire is off: nothing was started"), "{e}");
            let all = typed_for(image.len());
            assert_eq!(typed, all[..all.len() - 1]);
        });
        let at_rest = "the table is not at rest ten seconds after the key";
        let refused = [
            ("heard_nothing", Heard::default(), "the table heard nothing"),
            ("runs", saw(TableDiary { run: true, ..table }), at_rest),
            (
                "is_out",
                saw(TableDiary {
                    parked: false,
                    ..table
                }),
                at_rest,
            ),
            (
                "presses",
                saw(TableDiary {
                    presses: [0, 1],
                    ..table
                }),
                at_rest,
            ),
            (
                "had_no_stop",
                Heard {
                    stops: vec![999],
                    ..good.clone()
                },
                "the table had no Stop after the key",
            ),
            (
                "harms",
                saw(TableDiary { harms: 1, ..table }),
                "someone was harmed: ",
            ),
            (
                "never_pressed",
                saw(TableDiary {
                    hardest: 0,
                    ..table
                }),
                "by the table's word nobody was pressed on: ",
            ),
        ];
        for (name, heard, why) in refused {
            scope.spawn(move || {
                let (went, _) = run(name, BrainWith::ALine(1), heard, Ok(()));
                let e = went.unwrap_err();
                assert!(e.starts_with(why), "{name}: {e}");
            });
        }
        for (with, why) in [
            (
                BrainWith::ALine(6_000),
                "a turn took longer than its time: ",
            ),
            (
                BrainWith::Nothing,
                "not within 2004 ms of this computer's clock: the longest turns",
            ),
        ] {
            let good = good.clone();
            scope.spawn(move || {
                let (went, _) = run(&format!("{with:?}"), with, good, Ok(()));
                let e = went.unwrap_err();
                assert!(e.starts_with(why), "{with:?}: {e}");
            });
        }
    });
}

/// The terminal shows what the panel's screen has, by the bytes it sends, and refuses what the
/// panel never sends.
#[test]
fn the_terminal_shows_the_panel_s_screen_and_takes_nothing_else() {
    use tentzhen_menu::screen::{HEIGHT, Out, Screen, WIDTH};
    struct Bytes(Vec<u8>);
    impl Out for Bytes {
        fn put(&mut self, byte: u8) {
            self.0.push(byte);
        }
    }
    let mut screen = Screen::new();
    screen.text(0, 0, b"first");
    screen.text(HEIGHT - 1, WIDTH - 4, b"last");
    screen.text(12, 0, b"app| you pressed a key");
    let mut sent = Bytes(b"\x1b[2J".to_vec());
    while screen.send(&mut sent, 138) {}
    let mut terminal = brain::Terminal::default();
    for byte in b"\x1b[3;1Hwhat was there".iter().chain(&sent.0) {
        terminal.take(*byte).unwrap();
    }
    let rows = terminal.rows();
    assert_eq!(
        (rows.len(), &rows[0][..], &rows[2][..]),
        (HEIGHT, "first", "")
    );
    assert_eq!(rows[HEIGHT - 1], format!("{}last", " ".repeat(WIDTH - 4)));
    assert!(terminal.says("first") && !terminal.says("key"));

    let refused = |bytes: &[u8]| {
        let mut terminal = brain::Terminal::default();
        bytes.iter().find_map(|byte| terminal.take(*byte).err())
    };
    for (bytes, why) in [
        (&b"\n"[..], "the panel sent 0x0a"),
        (b"\x80", "the panel sent 0x80"),
        (b"\x1b[2K", "the panel sent the escape \"[2K\""),
        (b"\x1b[0;1H", "the panel sent the escape \"[0;1H\""),
        (b"\x1b[1H", "the panel sent the escape \"[1H\""),
        (b"\x1b[25;1Hx", "the panel wrote off the screen"),
        (b"\x1b[1;61Hx", "the panel wrote off the screen"),
    ] {
        assert_eq!(refused(bytes).as_deref(), Some(why), "{bytes:?}");
    }
    assert!(refused(b"\x1b[111111111").is_some());
    assert_eq!(refused(b"\x1b[24;60Hx"), None);
}

/// The kernel's reports are found among the screen's bytes, wherever one begins.
#[test]
fn a_report_is_a_line_of_its_own_among_the_screen_s_bytes() {
    let raw = format!(
        "before\r\n{}\x1b[1;1HTENTZHEN Caught cap fault in send phase at address 0\r\nwhile\r\n\x1b[2;1Hmore",
        guard::last_before_threads(Kernel::Debug)
    );
    assert_eq!(
        brain::after(raw.as_bytes(), Kernel::Debug),
        [
            "\x1b[1;1HTENTZHEN",
            "Caught cap fault in send phase at address 0",
            "while"
        ]
    );
}
