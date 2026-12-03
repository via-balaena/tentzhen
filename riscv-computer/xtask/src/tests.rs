use super::*;

/// Step 0's test (`docs/riscv-computer.md`, "The steps"): seL4 with the verified configuration's
/// options and the fast path off boots on QEMU, rust-sel4's capDL initializer starts the partition,
/// the partition prints through its own serial driver, and its floating-point instruction faults.
#[test]
#[ignore = "builds seL4 and boots QEMU (tools in README.md): cargo test -p xtask -- --ignored"]
fn step0_boots_and_the_fp_probe_is_stopped() {
    let lines = build_and_boot(Kernel::Verified).unwrap();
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
    build_and_boot(Kernel::WithFpu).unwrap();
}

fn lines(s: &[&str]) -> Vec<String> {
    s.iter().map(|l| l.to_string()).collect()
}

#[test]
fn the_expected_lines_must_all_come_in_order() {
    let ok = lines(&["OpenSBI", "a", "noise", "b", "c"]);
    assert!(check_lines(&ok, &["a", "b", "c"], &["bad"]).is_ok());
    let swapped = lines(&["b", "a", "c"]);
    assert!(
        check_lines(&swapped, &["a", "b", "c"], &[])
            .unwrap_err()
            .contains("\"b\"")
    );
    let short = lines(&["a", "b"]);
    assert!(
        check_lines(&short, &["a", "b", "c"], &[])
            .unwrap_err()
            .contains("\"c\"")
    );
    let partial = lines(&["a", "b", "c and more"]);
    assert!(
        check_lines(&partial, &["a", "b", "c"], &[]).is_err(),
        "a line must match whole"
    );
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
    for kernel in [Kernel::Verified, Kernel::WithFpu] {
        let good: serde_json::Map<String, Value> = kernel
            .expected()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        assert!(check_config(&Value::Object(good.clone()), kernel).is_ok());
        for (key, value) in kernel.expected() {
            let mut bad = good.clone();
            let other = match value {
                Value::Bool(b) => Value::Bool(!b),
                _ => Value::String("other".into()),
            };
            bad.insert(key.to_string(), other);
            let e = check_config(&Value::Object(bad.clone()), kernel).unwrap_err();
            assert!(e.contains(key), "{e}");
            bad.remove(key);
            assert!(
                check_config(&Value::Object(bad), kernel).is_err(),
                "{key} missing"
            );
        }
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
            .expected()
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
    for kernel in [Kernel::Verified, Kernel::WithFpu] {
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
}

#[test]
fn the_control_differs_from_the_verified_kernel_only_in_the_fpu() {
    let differ: Vec<&str> = Kernel::Verified
        .expected()
        .into_iter()
        .zip(Kernel::WithFpu.expected())
        .filter(|(a, b)| a != b)
        .map(|(a, _)| a.0)
        .collect();
    assert_eq!(differ, ["RISCV_EXT_F", "RISCV_EXT_D", "HAVE_FPU"]);
}

#[test]
fn the_kernel_and_the_run_get_the_same_cpu_and_memory() {
    let options = Kernel::Verified.cmake_options();
    assert!(options.contains(&format!("-DQEMU_CPU={QEMU_CPU}")));
    assert!(options.contains(&format!("-DQEMU_MEMORY={QEMU_MEMORY_MIB}")));
    let built = Built {
        image: "image.elf".into(),
        stub: "stub.bin".into(),
        dir: ".".into(),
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
    let check = |commit: &str| is_clean_checkout(&scratch_git, &dir, commit);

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
    let e = is_clean_checkout(&hiding, &dir, &commit).unwrap_err();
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
