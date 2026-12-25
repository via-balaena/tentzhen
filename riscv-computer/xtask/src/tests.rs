use super::*;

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
    let ours = build_board_kernel(&env).unwrap();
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

    // The policy check's reader has no case yet for the board's device tree.
    let e = platform(&ours).unwrap_err();
    assert!(e.starts_with("/soc/e24@0: translates"), "{e}");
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
/// build, 2026-12-05): it takes the image anywhere in the gigabyte [`KERNEL_IMAGE_GIB`] names, and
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
    assert_eq!(check_kernel_windows(hardware, devices), Ok(()));
    assert_eq!(
        check_kernel_windows(hardware, &devices.replace("0x80200000", "0xbfe00000")),
        Ok(())
    );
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
                "KERNEL_IMAGE_GIB is 0x80000000, and PHYS_BASE_RAW rounded down to a gigabyte \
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
            check_kernel_windows(&hardware, &devices),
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
    let built = Built {
        image: "image.elf".into(),
        stub: "stub.bin".into(),
        dir: ".".into(),
        probes: vec![],
        counters: vec![],
    };
    let args: Vec<String> = qemu_args(&built)
        .into_iter()
        .map(|a| a.into_string().unwrap())
        .collect();
    let after = |flag: &str| args[args.iter().position(|a| a == flag).unwrap() + 1].clone();
    assert_eq!(after("-cpu"), QEMU_CPU);
    assert_eq!(after("-m"), QEMU_MEMORY_MIB.to_string());
    assert_eq!(after("-smp"), "1");
    assert_eq!(after("-kernel"), "stub.bin");
    assert_eq!(after("-device"), "loader,file=image.elf");
    assert_eq!(after("-nic"), "none", "no network");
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

/// The build's changes to rust-sel4 are the initializer's two files and the loader's two, each
/// holding what its change makes of the file at the commit, and no other file: here with each file
/// at the commit as the tests' fixtures hold it.
#[test]
fn the_build_changes_rust_sel4_s_initializer_and_loader_and_nothing_else() {
    let at_commit = |path: &str| -> Result<String> {
        match path {
            INITIALIZER_SOURCE_PATH => Ok(INITIALIZE_RS.to_string()),
            LOADER_SOURCE_PATH => Ok(LOADER_RS.to_string()),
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
