# A verifiable RISC-V computer

Project #7 is a RISC-V computer whose layers can each be checked: a separation kernel in the style
of seL4, written in Rust on Asterinas's OSTD, whose own code is to be proved; Plan 9's file trees;
programs kept apart as Qubes keeps them; and a root of trust like OpenTitan's. Jon, 2026-12-02:
"i'd like a risc v, sel4 style verifiable computer, with open titan like trust-security. plan-9
elegance, qubes like separation of programs. lessons learned from baleen. ideally the starfive
visionfive 2 is our first pc to get this running on. we can also use my colorlight i9 fpgas." And
of the board: "we can develop the barebones stuff on it that we can bring with us to more modern
boards when they get restocked."

Jon set a condition on building it: "I dont want to make this unless truly nobody else is trying to
solve this problem". Of what was searched ("What was searched"), seL4 already solves this project's
core, a kernel proved on this board's chip, and its reviewers won't review code written with an LLM
("Working with others"). Asterinas builds what would be its bottom layer, and is proving it; it
takes AI-assisted work, and builds a Linux replacement on that layer. No project found builds a
proved separation kernel in Rust for a 64-bit RISC-V board. So this one builds that on Asterinas's
bottom layer, OSTD. Jon, 2026-12-02: "I love the Asterinas route."

Nothing is built yet. Every claim here about the computer itself is `unknown` until a step below
earns it a grade (`verification.md`). This page is the plan, for review before any code.

## The goal, layer by layer

| layer | what makes it checkable | on the VisionFive 2 | on the i9 | later |
|---|---|---|---|---|
| CPU core | the core checked against the RISC-V specification | SiFive's U74 cores, closed: to be an entry in `trusted-base.toml` | a soft core we build. VexRiscv is `trusted` (`verification.md`); Lightbulb's one theorem covers its core, compiler, drivers and program, and it ran on an ECP5-85k (`verification.md`, "What does apply: Lightbulb, on the same FPGA family") | our own silicon |
| Root of trust, as OpenTitan's | a fixed boot ROM; each stage's secret derived from the one before and the measurement of the code it starts, as DICE does; measured boot | StarFive's boot ROM, closed; for measured boot, ST's TPM board, which Jon said he would order (`fab-security.md`, "One board first" and "Its TPM") | a boot ROM we write. Tillitis TKey does "DICE-like measured boot" on an FPGA (`prior-art.md`) | a root of trust on our own chip |
| Firmware | built from source | OpenSBI, which stays under the kernel ("The board"), and U-Boot, toward source-built (`fab-security.md`, "Toward firmware with no binary after the boot ROM") | ours, from the reset vector | ours |
| Kernel's base | its `unsafe` code proved | Asterinas's OSTD, which Asterinas's own project is proving ("Built on OSTD") | — | the same |
| Kernel, as seL4's | its own code proved | ours, in safe Rust on OSTD | — | the same kernel |
| System, as Plan 9's and Qubes' | small partitions, each able to name only what is mounted for it | yes | — | yes, with VMs where the board can run them |
| Programs | each in its own partition | CortenForge ("CortenForge on it") | — | — |

Two things follow. Programs are kept apart by the kernel's partitions, not by VMs: VMs are needed
only to run Linux software, and that needs the hypervisor extension, which this board lacks ("The
board"). And no one board carries every layer. The VisionFive 2 carries the kernel and the system
on real hardware. The i9 carries the bottom layers we can own; OSTD builds for 64-bit RISC-V
("Built on OSTD") and the i9's soft core is 32-bit (`riscv32`, CLAUDE.md), so the kernel isn't
planned there. The two meet in our own silicon, which is the fab's to make (`fab.md`).

## Built on OSTD

Asterinas is "a Linux-compatible, general-purpose OS kernel written in Rust using the framekernel
architecture", whose "`unsafe` Rust is confined to OSTD (`ostd/`); the kernel (`kernel/`) is
entirely safe Rust" (`AGENTS.md`, asterinas/asterinas at 141dcb21, MPL-2.0). Its aim is "a
production-grade, memory-safe Linux alternative" (`README.md`). OSTD is published on its own, as
the crate `ostd` (0.19.0 on crates.io), "Rust OS framework that facilitates the development of and
innovation in OS kernels" (`ostd/Cargo.toml`). Its book's example is a kernel "in about 100 lines
of safe Rust" that runs a user program with OSTD's `VmSpace`, `UserMode` and `Task`
(`book/src/ostd/a-100-line-kernel.md`).

- **Taken:** what OSTD's book lists it provides: memory management, task management, user space,
  interrupt handling, timers, driver support ("performing DMA and MMIO"), boot support and
  synchronization (`book/src/ostd/README.md`). This project would otherwise write all of it in
  `unsafe` Rust and prove it alone.
- **Added, in our own files:** the separation kernel above OSTD: partitions, capabilities,
  CPU-time budgets, the system description and Plan 9's namespaces ("What it borrows"), in safe
  Rust.
- **Not taken:** Asterinas's own kernel, a Linux replacement: the programs it keeps apart share all
  of it. Here partitions are to share only a small kernel whose code is proved.
- **Sent upstream:** OSTD's support for the VisionFive 2, and the fixes it needs ("The board").
  MPL-2.0's copyleft works file by file: changes to OSTD's files stay MPL (§3.1), while "You may
  create and distribute a Larger Work under terms of Your choice" (§3.3), so our own files can be
  "MIT OR Apache-2.0" like the rest of Tentzhen (`Cargo.toml`).

Why OSTD:

- **It is being proved.** Asterinas's `vostd` is "a formally-verified version of OSTD", in Verus:
  "This work is ongoing. Our current focus is OSTD's memory management and synchronization
  subsystems" (asterinas/vostd at 153505ba, `README.md`). Its concurrency proofs for memory
  management are CortenMM, at SOSP '25.
- **Its people take AI-assisted work.** Its repository has an `AGENTS.md` and an AI code review
  (`.agents/skills/aster-code-review`). tatetian, who merged 49 of its last 100 merged pull
  requests (GitHub's API, read 2026-12-02), wrote: "We accept AI-generated commits, but the people
  who submit them must be responsible." That was on a pull request marked AI-generated, which was
  closed unmerged (asterinas/asterinas#3573).
- **It is active:** 108 contributors, and 499 commits from 2026-09-03 to 2026-12-02 (GitHub's
  API, read 2026-12-02).
- **It has RISC-V:** `ostd/src/arch/riscv`, at "Tier 2", "Actively developed with basic
  functionality working" (`README.md`).

What it doesn't settle, each `unknown` until a step measures it:

- **vostd proves a copy.** It carries its own OSTD, at the same version, 0.19.0 (its
  `Cargo.toml`). How that copy differs from the OSTD that ships is `unknown`. In its `ostd/src`,
  `verifier::external_body`, which marks an item whose body Verus doesn't check, appears 92 times,
  `assume(` 29 times and `admit()` 4 times (grep, at 153505ba).
- **Its RISC-V is tested on QEMU only.** Its RISC-V CI (`.github/workflows/test_riscv.yml`) runs
  QEMU, and the RISC-V arguments its `OSDK.toml` takes from `tools/qemu_args.sh` are `-machine virt`
  with `-cpu rv64,svpbmt=true,zkr=true`. So it takes OSTD's paths for Sv48 and for Zkr, and on QEMU
  11.1.3 that CPU also lists Sstc ("The steps"): none of the three is on this board ("The board").
  No RISC-V board's support was found merged; one for the Milk-V Duo 256M is a pull request (#3854,
  open).
- **Whether its design suits a separation kernel.** Its scheduler, timers and user mode serve
  Asterinas's kernel. Step 0 tries them.
- **Its compiler is a nightly,** `nightly-2026-11-16` (its `rust-toolchain.toml`), and its kernel
  target `riscv64imac-unknown-none-elf` (`osdk/src/arch.rs`); Tentzhen's compiler is 1.96.0. So the
  kernel's code stays outside Tentzhen's Cargo workspace, with a toolchain file of its own.

## The board

The StarFive VisionFive 2, one ordered 2026-11-30 (`fab-security.md`, "One board first"). Its
JH-7110 has four SiFive U74 cores (`sifive,u74-mc`), each `rv64imafdc_zba_zbb` with an Sv39 MMU,
and one S7 core, `cpu@0`, `rv64imac_zba_zbb`, with no MMU listed, disabled in Linux's device tree
(`arch/riscv/boot/dts/starfive/jh7110.dtsi`, torvalds/linux at 0810bd27). The U74s'
`riscv,isa-extensions` list has no `h`, `v`, `sstc`, `svade`, `svadu` or `zkr`, and the file has no
IOMMU node. So, on this board, with what OSTD does about each (paths at asterinas/asterinas
141dcb21):

- **No VMs in hardware.** The hypervisor extension (`h`) is missing.
- **No timer of the kernel's own.** Without Sstc, the privileged specification says, timer
  services for the supervisor "have to all be provided by M-mode - via SBI calls from S/HS-mode up
  to M-mode", and "the M-mode timer interrupt handler passes timer interrupts back down"
  (riscv/riscv-isa-manual at bbc8ddc3, `src/priv/sstc.adoc`). So OpenSBI doesn't finish at boot:
  it stays in machine mode, under the kernel, sets each timer the kernel asks for (`sbi_set_timer`,
  riscv-non-isa/riscv-sbi-doc at 8a545eff, `src/ext-time.adoc`), and hands every timer interrupt
  down to it. OSTD calls `sbi_rt::set_timer` when the CPU lacks Sstc
  (`ostd/src/arch/riscv/timer/mod.rs`).
- **Sv39 only.** OSTD uses Sv48 unless it is built with its `riscv_sv39_mode` feature
  (`ostd/src/arch/riscv/mm/mod.rs`). Its `sifive_u` scheme, for QEMU's SiFive board, turns it on
  (`OSDK.toml`); no workflow in its `.github` runs that scheme.
- **Who sets the page tables' A and D bits.** The device tree lists neither `svade` nor `svadu`.
  Linux's binding says that then "It is technically unknown whether the platform uses Svade or
  Svadu. Supervisor software should be prepared to handle either hardware updating of the PTE A/D
  bits or page faults when they need updated." (`Documentation/devicetree/bindings/riscv/
  extensions.yaml`, at 0810bd27). OSTD sets them itself only when the device tree lists `svade`
  (`ostd/src/arch/riscv/mm/mod.rs`), and its issue #3589, open, is "Boot fails when hardware PTE
  A/D updates are disabled (Svade)". Which the U74s do is `unknown` until the board runs it.
- **No entropy instruction.** OSTD reads randomness through Zkr's `seed` register and returns none
  without it (`read_random`, `ostd/src/arch/riscv/mod.rs`). The chip has a random number
  generator, `starfive,jh7110-trng` (`jh7110.dtsi`), which would need a driver.
- **Drivers for devices that write memory directly are trusted.** seL4's FAQ says its proof
  "assumes that DMA is off", so "drivers and hardware for DMA devices need to be trusted"
  (seL4/website at 99385895, `About/FAQ.md`, "What about DMA?"). Linux's device tree describes no
  IOMMU for this chip, seL4's page for the Star64 says `iommu: false` (seL4/docs at 97021d2f,
  `Hardware/Star64/index.md`), and until a source from StarFive says it has one, the same holds
  for any kernel here. The serial port comes first ("The steps"), and drivers for devices that
  write memory directly are kept few.
- **A fifth core.** The S7 is hart 0 and the first U74 is hart 1, as seL4's port for this chip has
  it (`src/plat/star64/config.cmake`, seL4/seL4 at 3338f802). OSTD starts only harts whose
  device-tree node has an `mmu-type`: "Here we simply skip those harts without MMU", in a comment
  marked FIXME (`ostd/src/arch/riscv/boot/smp.rs`). What runs on the S7 after boot, and what memory
  it can reach, are `unknown`.
- **State to keep apart:** the floating-point registers and the counters (`zicntr`, `zihpm` in the
  same list). OSTD's `FpuContext` saves and loads the first on a CPU with F, D or Q
  (`ostd/src/arch/riscv/cpu/context.rs`), but its task switch doesn't call it ("fpu" is in no file
  under `ostd/src/task/` or `ostd/src/arch/riscv/task/`): Asterinas's kernel calls it
  (`kernel/core/src/process/posix_thread/`), and ours must. A partition reading the `cycle`, `time`,
  `instret` or `hpmcounter` registers raises an exception when the kernel's `scounteren` bit for it
  is clear (`src/priv/supervisor.adoc`, "Counter-Enable"). No vector registers (`v`).

For Pine64's Star64, which has the same chip, Microkit's manual gives the boot order as "OpenSBI",
"U-Boot", "Operating System", and loads the system image with U-Boot's `bootm` (seL4/microkit at
eb16d479, `docs/manual.md`, "Pine64 Star64"). Here the board's own U-Boot is to load the kernel
into RAM from an SD card or the network, writing nothing to the board's flash. OSTD starts with
the hart's id and the device tree's address "passed from SBI" (`ostd/src/arch/riscv/boot/
bsp_boot.S`); in QEMU its tools load it directly (`boot.method = "vmm-direct"`, `OSDK.toml`), and
the Milk-V Duo's pull request boots it "as a flat binary through U-Boot" (#3854). The firmware
itself, U-Boot's first stage, OpenSBI and U-Boot, stays in the board's flash: U-Boot's guide marks
the boot ROM's SD-card mode "deprecated", and its first stage supports "QSPI Flash and UART Serial
XMODEM loader" (`doc/board/starfive/jh7110_common.rst`, u-boot/u-boot at 55e5c6c3). OSTD's early
console writes through the firmware (`sbi_rt::console_write_byte`, `ostd/src/arch/riscv/
serial.rs`), which here is the debug UART, read through the Raspberry Pi Debug Probe's "U" port
(`builds/debug-probe/v2.toml`). If the board's flash were ever damaged, its boot ROM has a "UART
Serial XMODEM loader" (`fab-security.md`, "Toward firmware with no binary after the boot ROM").

## Newer boards

Newer RISC-V chips add what this one lacks. In Linux's device trees at the same commit, SpacemiT's
K3 lists the `h`, `v` and `sstc` extensions (`spacemit/k3.dtsi`), and ESWIN's EIC7700 lists `h`
(`eswin/eic7700.dtsi`). Neither file has an IOMMU node, so whether either chip has one is
`unknown`, and so is whether either is in stock.

So the kernel is built to move. Carried to a 64-bit RISC-V board with Sv39: our kernel and its
proofs, the system layer and the programs, on OSTD's RISC-V code. Kept at the edge, one per board,
mostly in OSTD's support for it, with what differs between QEMU's `virt` machine (steps 0 and 1)
and the VisionFive 2 (step 2):

- the memory map: RAM starts at 0x80000000 on `virt` and at 0x40000000 on the board;
- the serial port: `virt` has a 16550A, the board a DesignWare UART whose registers are 4 bytes
  apart (`reg-shift = <2>`);
- the timer's frequency: 10 MHz on `virt`, 4 MHz on the board;
- the interrupt controller's setup, which harts to start, and how the timer is set: through the
  firmware, or directly on a board with Sstc.

The board's values are from Linux's `jh7110.dtsi` and `jh7110-common.dtsi` (at 0810bd27); `virt`'s
from its device tree, dumped from QEMU 11.1.3 (`-machine virt,dumpdtb=virt.dtb`) on 2026-12-02.
Room is left for what newer boards add:

- **The hypervisor extension:** VMs, to run Linux software. The core assumes none, but its
  capabilities can name a VM later. OSTD's hypervisor support is for Intel's x86
  (`book/src/ostd/a-100-line-hypervisor.md`).
- **An IOMMU:** drivers that need not be trusted.
- **Vector registers:** kept apart the way floating-point registers are, under the same proof.
- **A direct timer (Sstc):** OSTD already uses it where the CPU lists it ("The board").

## What it borrows

Designs, not code. seL4's kernel files are marked GPL-2.0-only (for example
`configs/RISCV64_star64_verified.cmake`, seL4/seL4 at 3338f802).

From seL4:

- **Capabilities.** A partition can use only what it has been handed, and revoking a capability
  removes the access. In baleen, "a monitor's read survived revocation" of the grant that allowed
  it (`docs/CARRY-FORWARD.md`, §7).
- **CPU time as a capability**, as in seL4's MCS configuration: a budget per period. seL4's news,
  2026-06-29: "Functional correctness proof for MCS seL4 completed on RISC-V" (seL4/website at
  99385895, `_news-items/2026-06-29-mcs.html`).
- **One file describing the system,** as Microkit's system description: every partition, its
  memory and its channels, checked before boot.

From Plan 9:

- **Services as file trees,** over one protocol, 9P.
- **A namespace per partition:** what is mounted for it is all it can name, so a namespace is a
  set of capabilities, and the two designs meet there.
- **Secrets in one partition,** as Plan 9's factotum keeps them, which the others ask to use them.

From OpenTitan, the root of trust in the table above. OpenTitan is lowRISC/opentitan, Apache-2.0
(`littlebit.md`, "Security at the hardware level").

## What carries from baleen

baleen is Jon's type-1 hypervisor in Rust (via-balaena/baleen at c0e17ec9). What it is, from its
own pages:

- It runs "two unmodified Alpine kernels" as guests at EL2 on 64-bit Arm, "Single-CPU, one board,
  QEMU-only", in two guest slots fixed in its build (`hv-part`). Its README calls it "Xen-shaped,
  not seL4-shaped".
- Its proofs, 137 Kani harnesses and 117 Verus obligations at 0.53 lines of proof per line of
  code, cover its model's isolation invariants and some of the code the hardware runs on, among it
  `hv-s2`, which emits Arm's Stage-2 page tables from the model, so that "the page tables the
  hardware obeys are the page tables the proof is about" (`hv-s2/README.md`). Its README says "Not
  seL4-tier".
- "Baleen is paused as a project and complete as research" (`docs/CARRY-FORWARD.md`).

None of its code carries: half of its Rust, 1.93 of 3.86 MB (bytes of `.rs` files at c0e17ec9,
from GitHub's tree listing), works only on Arm, and the rest serves its Xen-shaped model. Its
method carries:

- **One line for `unsafe` and for proof.** baleen's: "The southbound fence is the same line as the
  `unsafe` boundary, and the same line as the proof boundary." (`README.md`). OSTD's line is the
  same one, and our kernel sits above it, in safe Rust.
- **Logic simulated on a laptop** (`hv-sim`), Kani and Verus in CI, fuzzing, and the honest record
  of what is and isn't proved, which its carry-forward says "cannot be produced retroactively".
- **Its lessons** ("Lessons from baleen").

baleen stays where it is. Whether its record gets an entry pointing here is Jon's ("Open").

## The proof bar

Two layers, proved by two teams:

- **OSTD,** by Asterinas's `vostd` ("Built on OSTD"). Until its proofs cover the OSTD this kernel
  runs, OSTD is an entry in `trusted-base.toml`.
- **Our kernel,** in Verus, as Atmosphere's is. Safe Rust gives memory safety from the compiler;
  the proofs are for what the compiler can't see: that partitions stay apart, that revocation
  takes effect, that budgets are kept. Atmosphere's authors report "6K lines of executable code"
  at a "proof-to-code ratio of 3.32:1", in "less than 2.5 person-years", and put seL4's first
  proof at "11 person-years", with "an additional 9 person-years" for its "formal language
  frameworks, proof tools, and libraries" (Chen et al., SOSP '25,
  mars-research.github.io/doc/2025-sosp-atmo.pdf). Kani checks what is bounded.

A step closes when its kernel code is proved, or when each part of it that isn't is an entry in
`trusted-base.toml`, its size counted in CI against the proved code ("Lessons from baleen").

Outside any proof here, each to be an entry in `trusted-base.toml`, or measured:

- the hardware and StarFive's boot ROM;
- the firmware: U-Boot, before the kernel, and OpenSBI, under it for as long as it runs ("The
  board");
- the S7 core, and whatever runs on it ("The board");
- OSTD, until vostd covers it, and the board's support in it;
- drivers for devices that write memory directly, on this board ("The board");
- timing through shared caches. Atmosphere's paper says the same of its own proof: user processes
  "can introduce timing channels in shared caches and other hardware resources";
- the tools: Atmosphere's trusted base lists "The Verus frontend", "The underlying SMT solver
  (Z3)" and "The Rust compiler", and so does this list, with a nightly compiler.

## Lessons from baleen

From its carry-forward (`docs/CARRY-FORWARD.md`), each with where it lands here:

- "It broke on time, not on space": from step 1 the kernel alone sets the timer (through OpenSBI,
  on this board), and CPU-time budgets are step 3.
- "A safety invariant does not see liveness": step 3 proves that the scheduler gives every
  partition with budget left its turn, not only that none breaks isolation.
- "The trusted layer grew larger than the verified one": the unproved code's size, ours and
  OSTD's, is counted in CI from step 1, and ours is kept smaller than our proved code.
- "Verify per-architecture, per-board, per-component": every claim names its board and
  configuration.
- "Check that revocation actually bites": a probe for each revocation, run.
- "QEMU is not the platform": QEMU only until the board arrives; step 2 is the first result that
  counts. OSTD's own RISC-V CI is QEMU only ("Built on OSTD").

## CortenForge on it

A partition gets a heap (`alloc`) and a small maths library, not Rust's standard library. Of
CortenForge's 70 library crates (each `src/lib.rs` outside tests and examples, at 35d5ca3b), one
declares `no_std`: `firmware/pbit-fw-core`, "Host-testable core of the D4 physical-pbit firmware",
which uses `libm` for floating point. So it is the first CortenForge code to run here (step 4).
`sim-core` depends on `cf-geometry`, `sim-types`, `sim-qhull`, `nalgebra`, `thiserror` and `log`,
with `serde` and `rayon` optional; the thermostat adds `rand` and `rand_chacha`. Whether they build
without the standard library is `unknown` until step 6 measures it. The kernel itself builds for
`riscv64imac-unknown-none-elf`, with no floating point (`osdk/src/arch.rs`); partitions are to
build for `riscv64gc-unknown-none-elf`, with it.

## The steps

| step | what it shows | checked by | needs |
|---|---|---|---|
| 0 | OSTD's 100-line kernel, ported to RISC-V, runs on QEMU with the U74's CPU and Sv39 (below). Its book's version is x86 only: its user program is x86 assembly, and the kernel reads its system calls from x86's registers (`rax`, `rdi`) (`osdk/tests/examples_in_book/write_a_kernel_in_100_lines_templates/`) | the port's output in a QEMU run, kept as a test; which of OSTD's paths it takes there (the timer through SBI, A and D bits, no Zkr) | nothing bought; OSTD's tools and nightly compiler on the Mac |
| 1 | our kernel on OSTD, on the same QEMU: it prints over the UART and runs two partitions that can't reach each other's memory; it alone sets the timer | a QEMU test in CI: boot markers, and a probe in which one partition reads the other's memory and is stopped | step 0 |
| 2 | OSTD on the VisionFive 2, then step 1's kernel on it, loaded into RAM by its U-Boot; the board's support sent to Asterinas | the serial log's boot markers and the probe, as a measurement record; the pull request | the board in hand; its entry in `lab/targets.toml`, or Jon's approval each time ("Rules for the board"); the Debug Probe; Jon's go to post upstream |
| 3 | CPU time handed out in budgets; no partition can stop another from running | a Verus proof that the scheduler gives every partition with budget left its turn within its period, once the timer interrupt arrives; the worst-case delay, the interrupt's path through OpenSBI included, measured on the board | step 2 |
| 4 | floating-point state kept per partition; the counters closed to a partition unless granted | a proof that no partition reads another's floating-point registers, or a counter it wasn't granted; `pbit-fw-core` in a partition | step 3 |
| 5 | Plan 9's file trees between partitions; a namespace per partition; one partition holding secrets | proofs over the namespace model; probes that a partition can't open what isn't mounted for it | step 4 |
| 6 | CortenForge's simulation in a partition | `sim-core` built for `riscv64gc-unknown-none-elf` with `alloc`; the thermostat's results against its standard build | step 5 |
| later | VMs and untrusted drivers on a newer board; the root of trust on the i9 | — | a board with the hypervisor extension and an IOMMU, in stock; an i9 free of instrument #1 |

The QEMU CPU for steps 0 and 1 is QEMU's bare `rv64i` with the U74's extensions turned on:

```
-cpu rv64i,m=true,a=true,f=true,d=true,c=true,zba=true,zbb=true,zicsr=true,zifencei=true,\
zicntr=true,zihpm=true,sv39=true,sv48=false,sv57=false
```

QEMU 11.1.3's device tree for it lists `rv64imafdc` with `zba` and `zbb`, Sv39, and no `h`, `v`,
`sstc` or `zicbom`. Its default `rv64` CPU lists `h`, `sstc` and `zicbom` and offers Sv57, so a
kernel tested on it could use what the board lacks (both dumped 2026-12-02). OSTD is built with
`riscv_sv39_mode` for it. That the board's cores have everything this CPU lists, and update A and
D bits the way QEMU does, is `unknown` until step 2.

## Rules for the board

- **Loading code is flashing.** `lab/targets.toml`: "Loading any code into a board counts as
  flashing it: into its flash, its RAM, or an FPGA's configuration." Once the board is in hand and
  its serial is read, it can get an entry there, on Jon's approval (`approved_by`). A new field is
  to limit that entry to RAM, so that writing the board's flash or eMMC still needs Jon's approval
  each time; the field gets its type, loader and test in a PR of its own (`architecture.md`,
  "Rules"). Until then each load needs Jon's approval in the session, and each is logged as a
  `firmware.flash`.
- **No irreversible settings** (OTP, eFuses, secure-boot keys) without Jon's approval (CLAUDE.md).
- **The lab network only** (CLAUDE.md).
- **One board, two uses.** `fab-security.md`'s three checks run Fedora on it, and this project runs
  its own kernel, each from its own SD card. Both run on the firmware in the board's flash ("The
  board"), so a change to it for one is a change for the other, and each result records the
  firmware it ran on.

## Working with others

- **Asterinas:** OSTD is its code, so the board's support and the fixes it needs go to it, under
  its guidelines (`book/src/to-contribute/`), as pull requests that say they were written with
  Claude, and that a person answers for ("Built on OSTD"). Anything posted there is public, so the
  first post waits for Jon's go.
- **seL4, Microkit and sDDF:** designs to learn from. sDDF has drivers for this chip's serial port
  (`starfive,jh7110-uart`), timer (`starfive,jh7110-timer`) and Ethernet (`snps,dwmac-5.10a`)
  (au-ts/sddf at 30e0a87, `docs/drivers.md`), and the three drivers' files read are marked
  BSD-2-Clause. They are to read as references.
- **Upstream policies.** This project's code is written with Claude. seL4's pull-request guide
  says "Please do not use LLMs for pull requests or issue texts", and that its reviewers "are not
  willing to review LLM-generated code" (seL4/website at 99385895, `Contribute/pull-requests.md`,
  added 2026-11-20); Redox "does not accept contributions generated by LLMs" (redox-os/book at
  4741931d, `src/contributing.md`). A serious bug found in seL4 goes to them with "a human
  summary", as that guide asks.
- **Atmosphere** (mars-research/atmosphere at c7cece4b, MIT): a kernel proved in Rust with Verus,
  on x86-64 only, with drivers for Intel's e810 and ixgbe network cards, NVMe and a serial port;
  no VM code was found in it (its source, searched). Its method is this project's proof bar.
- **TickTock** (UCSD and NYU, SOSP '25): "a fork of the Tock kernel", with its process isolation
  proved in Rust with Flux "for all ARMv7-M platforms Tock supports and for three RISC-V 32-bit
  platforms", through their memory protection units, not an MMU (Rindisbacher et al.,
  cseweb.ucsd.edu/~dstefan/pubs/rindisbacher:2025:ticktock.pdf). Its RISC-V runs were on QEMU,
  for "difficulty obtaining RISC-V hardware supported by the Tock kernel". Verifying Tock's
  isolation "unearthed multiple, subtle bugs that broke isolation"; Tentzhen's Pico firmware runs
  on Tock (`trusted-base.toml`, `tock-isolation`).
- **A VisionFive 2 port of seL4** was begun by 37eex9 in 2026 (seL4/docs issue #320, open), on
  branches `bsp-visionfive2-1.3b` of their forks of seL4 and seL4_tools. Whether it boots is
  `unknown`.

## Open

For Jon:

- The kernel's name.
- Where its code lives. Proposed: in Tentzhen, in a directory of its own outside the Cargo
  workspace, with OSTD's toolchain file ("Built on OSTD").
- When to write to Asterinas's people, which is public.
- Whether baleen's record gets an entry pointing here.
- Which i9 the root of trust uses: instrument #1 has one (`scope.md`).
- Which newer board, once one with the hypervisor extension and an IOMMU is in stock.

## What was searched

On 2026-12-02, my own reads:

- **Asterinas:** asterinas/asterinas at 141dcb21, downloaded and searched (`ostd/src/arch/riscv/`,
  `OSDK.toml`, `tools/qemu_args.sh`, `.github/workflows/`, `AGENTS.md`, `book/src/ostd/`,
  `book/src/to-contribute/`, `rust-toolchain.toml`); asterinas/vostd at 153505ba, downloaded and
  searched; its pull requests #3573 and #3854 and issue #3589; its contributor and commit counts,
  who merged its last 100 merged pull requests, and the `ostd` crate on crates.io; GitHub's code
  search of it for "visionfive" and "jh7110" (no hits).
- **seL4:** seL4/seL4 at 3338f802 (`configs/`, `src/plat/star64/`); seL4/microkit at eb16d479
  (`build_sdk.py`, `docs/manual.md`, `.github/CONTRIBUTING.md`); seL4/docs at 97021d2f, downloaded
  and searched; seL4/website at 99385895, downloaded and searched; seL4/rust-sel4 at f631577e;
  GitHub issue and pull-request search of the seL4 organisation for "visionfive"; 37eex9's forks,
  through GitHub's compare API.
- **RISC-V:** the privileged specification's `src/priv/sstc.adoc` and `supervisor.adoc`'s
  counter-enable section (riscv/riscv-isa-manual at bbc8ddc3), and the SBI specification's
  `src/ext-time.adoc` (riscv-non-isa/riscv-sbi-doc at 8a545eff); U-Boot's
  `doc/board/starfive/jh7110_common.rst` (u-boot/u-boot at 55e5c6c3); QEMU 11.1.3's `virt` device
  tree, dumped for its default CPU and for step 0's.
- **Trustworthy Systems:** au-ts/sddf at 30e0a87 and au-ts/lionsos at 059fb11, downloaded and
  searched (LionsOS "is aimed at embedded, IoT and cyberphysical systems", its `README.md`);
  au-ts/libvmm at 3a47c877.
- **Atmosphere:** mars-research/atmosphere at c7cece4b, downloaded and searched, and its SOSP '25
  paper. **TickTock's** SOSP '25 paper.
- **Spectrum OS:** spectrum-os.org/git/spectrum at 77d2389, cloned and read (`Documentation/`).
  Compartments in cloud-hypervisor VMs on Linux and KVM; "Spectrum currently only works on
  x86_64"; no proof. Not taken: its trusted base is Linux.
- **Genode:** codeberg.org/genodelabs/genode-riscv at 05d10c42, whose README says "Currently
  available boards: 'migv'", and whose `board/` directory has `migv` and QEMU's
  `virt_qemu_riscv`.
- **baleen** at c0e17ec9 (`README.md`, `docs/CARRY-FORWARD.md`, `docs/ROADMAP.md`,
  `hv-s2/README.md`, its tree), and **CortenForge** at 35d5ca3b (its tree, every library crate's
  `src/lib.rs`, three `Cargo.toml`s).
- **Linux** at 0810bd27: `arch/riscv/boot/dts/` for SpacemiT K1 and K3, Sophgo SG2042 and SG2044,
  ESWIN EIC7700, T-Head TH1520, SiFive FU740 and StarFive JH-7110 (`jh7110.dtsi`,
  `jh7110-common.dtsi`), and `Documentation/devicetree/bindings/riscv/extensions.yaml`.
- **Redox:** its book at 4741931d, downloaded and searched (for project #7's first plan, #78,
  closed unmerged).
- Web searches, eight: an seL4 policy on AI (it found none; the policy was in seL4/website),
  Verus-verified kernels, Spectrum OS's status, CortenMM and Asterinas, TickTock, Verus kernels on
  RISC-V, Asterinas on the VisionFive 2, and Genode on RISC-V.

Not seen: seL4's, Redox's and Asterinas's mailing lists and chat; Atmosphere's SMP repository
(created 2026-11-23); SiFive's U74 manual and StarFive's JH-7110 manual; which newer RISC-V boards
are in stock; sources not in English. Not read: Plan 9's own papers and manual pages, and of the
RISC-V specifications all but the parts above; what this plan takes from Plan 9 (9P, namespaces,
factotum) is named from memory, and is to be read before step 5. The first searches missed
TickTock and Asterinas, which a review's searches found. What it can show is what these found, not
that nothing closer exists.
