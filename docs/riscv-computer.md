# A verifiable RISC-V computer

Project #7 is a RISC-V computer whose layers can each be checked: a kernel in the style of seL4
whose own code is proved, written in Rust; Plan 9's file trees; programs kept apart as Qubes keeps
them; and a root of trust like OpenTitan's. Jon, 2026-12-02: "i'd like a risc v, sel4 style
verifiable computer, with open titan like trust-security. plan-9 elegance, qubes like separation of
programs. lessons learned from baleen. ideally the starfive visionfive 2 is our first pc to get
this running on. we can also use my colorlight i9 fpgas." And of the board: "we can develop the
barebones stuff on it that we can bring with us to more modern boards when they get restocked."

Nothing is built yet. Every claim here about the computer itself is `unknown` until a step below
earns it a grade (`verification.md`). This page is the plan, for review before any code.

## The goal, layer by layer

| layer | what makes it checkable | on the VisionFive 2 | on the i9 | later |
|---|---|---|---|---|
| CPU core | the core checked against the RISC-V specification | SiFive's U74 cores, closed: `trusted` | a soft core we build. VexRiscv is `trusted` (`verification.md`); Lightbulb's one theorem covers its core, compiler, drivers and program, and it ran on an ECP5-85k (`verification.md`, "What does apply: Lightbulb, on the same FPGA family") | our own silicon |
| Root of trust, as OpenTitan's | a fixed boot ROM; each stage's secret derived from the one before and the measurement of the code it starts, as DICE does; measured boot | StarFive's boot ROM, closed; for measured boot, ST's TPM board, which Jon said he would order (`fab-security.md`, "One board first" and "Its TPM") | a boot ROM we write. Tillitis TKey does "DICE-like measured boot" on an FPGA (`prior-art.md`) | a root of trust on our own chip |
| Firmware | built from source | OpenSBI and U-Boot, toward source-built (`fab-security.md`, "Toward firmware with no binary after the boot ROM") | ours, from the reset vector | ours |
| Kernel, as seL4's | its own code proved | the first target | perhaps, in 32-bit, later | the same kernel |
| System, as Plan 9's and Qubes' | small partitions, each able to name only what is mounted for it | yes | small | yes, with VMs where the board can run them |
| Programs | each in its own partition | CortenForge (below) | — | — |

Two things follow. Programs are kept apart by the kernel's partitions, not by VMs: VMs are needed
only to run Linux software, and that needs the hypervisor extension, which this board lacks ("The
board"). And no one board carries every layer. The VisionFive 2 carries the kernel and the system
on real hardware; the i9 carries the bottom layers we can own; they meet in our own silicon,
which is the fab's to make (`fab.md`).

## The board

The StarFive VisionFive 2, one ordered 2026-11-30 (`fab-security.md`, "One board first"). Its
JH-7110 has four SiFive U74 cores (`sifive,u74-mc`), each `rv64imafdc_zba_zbb` with an Sv39 MMU, and
one S7 core, `cpu@0`, `rv64imac_zba_zbb`, disabled in Linux's device tree
(`arch/riscv/boot/dts/starfive/jh7110.dtsi`, torvalds/linux at 0810bd27). The U74's
`riscv,isa-extensions` list has no `h` and no `v`, and the file has no IOMMU node. So, on this
board:

- **No VMs in hardware.** The hypervisor extension (`h`) is missing.
- **Every driver for a device that writes memory directly is trusted.** seL4's FAQ says its proof
  "assumes that DMA is off", so "drivers and hardware for DMA devices need to be trusted"
  (seL4/website at 99385895, `About/FAQ.md`, "What about DMA?"). With no IOMMU, the same holds for
  any kernel on this chip. The serial port comes first ("The steps"), and drivers for devices that
  write memory directly are kept few.
- **No vector registers** (`v`) to keep apart, only the floating-point ones.

For Pine64's Star64, which has the same chip, Microkit's manual gives the boot order as "OpenSBI",
"U-Boot", "Operating System", and loads the system image with U-Boot's `bootm` (seL4/microkit at
eb16d479, `docs/manual.md`, "Pine64 Star64"). Here the board's own U-Boot is to load the kernel
into RAM from an SD card or the network, writing nothing to the board's flash. The console is the
debug UART, through the Raspberry Pi Debug Probe's "U" port (`builds/debug-probe/v2.toml`). If the
board's flash were ever damaged, its boot ROM has a "UART Serial XMODEM loader" (`fab-security.md`,
"Toward firmware with no binary after the boot ROM").

## Newer boards

Newer RISC-V chips add what this one lacks. In Linux's device trees at the same commit, SpacemiT's
K3 lists the `h` and `v` extensions (`spacemit/k3.dtsi`), and ESWIN's EIC7700 lists `h`
(`eswin/eic7700.dtsi`). Neither file has an IOMMU node, so whether either chip has one is
`unknown`, and so is whether either is in stock.

So the kernel is built to move. Carried to any 64-bit RISC-V board: the kernel's core and its
proofs, trap handling, Sv39 page tables, the firmware's timer call, the system layer and the
programs. Kept at the edge, one per board: the memory map and device tree, the serial driver, the
interrupt controller's setup and the timer's frequency. Room is left for what newer boards add:

- **The hypervisor extension:** VMs, to run Linux software. The core assumes none, but its
  capabilities can name a VM later.
- **An IOMMU:** drivers that need not be trusted.
- **Vector registers:** kept apart the way floating-point registers are, under the same proof.
- **A direct timer (Sstc):** in place of the firmware call.

## What it borrows

Designs, not code. seL4's kernel files are marked GPL-2.0-only (for example
`configs/RISCV64_star64_verified.cmake`, seL4/seL4 at 3338f802), and baleen is "Apache-2.0 OR MIT"
(via-balaena/baleen at c0e17ec9, `README.md`).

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

## Built on baleen

baleen is Jon's type-1 hypervisor in Rust (via-balaena/baleen at c0e17ec9). What it is, from its
own pages:

- It runs unmodified Linux guests at EL2 on 64-bit Arm, in QEMU only, on one CPU, with two guests
  fixed at build time. Its core is modelled on Xen: `hv-core`'s modules are `grant`, `evtchn`,
  `p2m`, `sched`, `policy` and `hypervisor`, and its hardware interface (`hv-hal`) has the traits
  `GuestMemory`, `TimeSource` and `VcpuOps`.
- Its proofs are of a model: 137 Kani harnesses and 117 Verus obligations, at 0.53 lines of proof
  per line of code (`README.md`), which says of itself "Not seL4-tier". The hardware layer asks the
  model before each step and halts on a refusal; nothing proves that layer.
- "Baleen is paused as a project and complete as research" (`docs/CARRY-FORWARD.md`).

**Kept:** pure logic behind a narrow hardware interface, simulated on a laptop (`hv-sim`); the
build gates (`xtask`); Kani and Verus in CI; fuzzing; and the honest record of what is and isn't
proved, which its carry-forward says "cannot be produced retroactively".

**Dropped:** about 1.6 MB of its 3.7 MB of Rust works only on Arm: `hv-metal` (1,371 KB), `hv-vdev`
(GICv3 and PL011 models), `fvp-probe` and `board-probe`. Also dropped: the Xen-shaped model, since
this kernel's core objects are capabilities, CPU-time budgets and native partitions, so baleen's
proofs (`hv-verify`, 616 KB) cover a model being replaced. Sizes are bytes of `.rs` source in its
tree at c0e17ec9.

**Where the code goes (proposed, for Jon to confirm):** in baleen's repository, as its next
version, after its research state is tagged, so its record carries on. Its carry-forward advised
building next on seL4, Microkit and libvmm. That isn't followed here, for reasons the sources
give: Microkit has a board for the Star64 but none for the VisionFive 2 (`docs/manual.md` at
eb16d479); seL4's verified RISCV64 configurations have "Floating point support: No"
(seL4/docs at 97021d2f, `projects/sel4/verified-configurations.md`), while CortenForge computes in
floating point (`sim/L0/core/src/lib.rs` uses `std::f64::consts`, via-balaena/CortenForge at
35d5ca3b); and "Verification of the multicore kernel is in progress" (seL4/website at
99385895, `About/FAQ.md`). The record entry in baleen's
repository is to say so.

## The proof bar

The kernel's own code is to be proved in Verus, as Atmosphere's is. Atmosphere's authors report "6K
lines of executable code" at a "proof-to-code ratio of 3.32:1", in "less than 2.5 person-years",
and put seL4's first proof at "11 person-years", with "an additional 9 person-years" for its
"formal language frameworks, proof tools, and libraries" (Chen et al., SOSP '25,
mars-research.github.io/doc/2025-sosp-atmo.pdf). Kani checks what is bounded. A step closes when
its kernel code is proved, or when what isn't proved is written down where the step's result is.

Outside any proof here, so `trusted` or measured:

- the hardware, StarFive's boot ROM, and the firmware before the kernel;
- drivers for devices that write memory directly, on this board ("The board");
- timing through shared caches. Atmosphere's paper says the same of its own proof: user processes
  "can introduce timing channels in shared caches and other hardware resources";
- the tools: Atmosphere's trusted base lists "The Verus frontend", "The underlying SMT solver
  (Z3)" and "The Rust compiler", and so does this.

## Lessons from baleen

From its carry-forward (`docs/CARRY-FORWARD.md`), each with where it lands here:

- "It broke on time, not on space": the kernel owns the timer from step 1, and CPU-time budgets
  are step 3.
- "A safety invariant does not see liveness": step 3 proves that every partition with budget
  left runs, not only that none breaks isolation.
- "The trusted layer grew larger than the verified one": the unproved layer's size is counted in
  CI from step 1, and kept smaller than the proved core.
- "Verify per-architecture, per-board, per-component": every claim names its board and
  configuration.
- "Check that revocation actually bites": a probe for each revocation, run.
- "QEMU is not the platform": QEMU only until the board arrives; step 2 is the first result that
  counts.

## CortenForge on it

A partition gets a heap (`alloc`) and a small maths library, not Rust's standard library. Of
CortenForge's 70 library crates (each `src/lib.rs` outside tests and examples, at 35d5ca3b), one
declares `no_std`: `firmware/pbit-fw-core`, "Host-testable core of the D4 physical-pbit firmware",
which uses `libm` for floating point. So it is the first CortenForge code to run here (step 4).
`sim-core` depends on `cf-geometry`, `sim-types`, `sim-qhull`, `nalgebra`, `thiserror` and `log`,
with `serde` and `rayon` optional; the thermostat adds `rand` and `rand_chacha`. Whether they build
without the standard library is `unknown` until step 6 measures it.

## The steps

| step | what it shows | checked by | needs |
|---|---|---|---|
| 0 | baleen's research state tagged; this plan's choices written in its record | the tag; the record entry | Jon's go, in baleen's repository |
| 1 | the kernel boots on QEMU's `virt` machine, with a CPU set without the hypervisor extension; it prints over the UART and runs two partitions that can't reach each other's memory; it owns the timer | a QEMU test in CI: boot markers, and a probe in which one partition reads the other's memory and is stopped | nothing bought |
| 2 | the same image on the VisionFive 2, loaded into RAM by its U-Boot | the serial log's boot markers and the probe, as a measurement record | the board in hand; its entry in `lab/targets.toml`, or Jon's approval each time ("Rules for the board"); the Debug Probe |
| 3 | CPU time handed out in budgets; no partition can stop another from running | a Verus proof that every partition with budget left runs within its period; the worst-case delay measured on the board | step 2 |
| 4 | floating-point state kept per partition | a proof that no partition reads another's floating-point registers; `pbit-fw-core` in a partition | step 3 |
| 5 | Plan 9's file trees between partitions; a namespace per partition; one partition holding secrets | proofs over the namespace model; probes that a partition can't open what isn't mounted for it | step 4 |
| 6 | CortenForge's simulation in a partition | `sim-core` built for `riscv64gc-unknown-none-elf` with `alloc`; the thermostat's results against its standard build | step 5 |
| later | VMs and untrusted drivers on a newer board; the root of trust on the i9 | — | a board with the hypervisor extension and an IOMMU, in stock; an i9 free of instrument #1 |

## Rules for the board

- **Loading code is flashing.** `lab/targets.toml`: "Loading any code into a board counts as
  flashing it: into its flash, its RAM, or an FPGA's configuration." Once the board is in hand and
  its serial is read, it gets an entry there. A new field is to limit that entry to RAM, so that
  writing the board's flash or eMMC still needs Jon's approval each time; the field gets its type,
  loader and test in a PR of its own (`architecture.md`, "Rules"). Until then each load needs
  Jon's approval in the session, and each is logged as a `firmware.flash`.
- **No irreversible settings** (OTP, eFuses, secure-boot keys) without Jon's approval (CLAUDE.md).
- **The lab network only** (CLAUDE.md).
- **One board, two uses.** `fab-security.md`'s three checks run Fedora on it, and this project
  runs its own kernel, each from its own SD card.

## Working with others

- **Atmosphere** (mars-research/atmosphere at c7cece4b, MIT): its proved page-table and memory
  code is a candidate to adapt to Sv39, with credit, after writing to its authors. How much work
  that is, is `unknown`. It runs on x86-64 only, with drivers for Intel's e810 and ixgbe network
  cards, NVMe and a serial port, and no VM code was found in it (its source, searched).
- **seL4, Microkit and sDDF:** designs to learn from. sDDF has drivers for this chip's serial port
  (`starfive,jh7110-uart`), timer (`starfive,jh7110-timer`) and Ethernet (`snps,dwmac-5.10a`)
  (au-ts/sddf at 30e0a87, `docs/drivers.md`), and the three drivers' files read are marked
  BSD-2-Clause. They are to read as references.
- **Upstream policies.** This project's code is written with Claude. seL4's pull-request guide
  says "Please do not use LLMs for pull requests or issue texts" (seL4/website at 99385895,
  `Contribute/pull-requests.md`, added 2026-11-20), and Redox "does not accept contributions
  generated by LLMs" (redox-os/book at 4741931d, `src/contributing.md`). So this work stays in our
  own repositories. A serious bug found in seL4 goes to them with "a human summary", as that guide
  asks.
- **A VisionFive 2 port of seL4** was begun by 37eex9 in 2026 (seL4/docs issue #320, open), on
  branches `bsp-visionfive2-1.3b` of their forks of seL4 and seL4_tools. Whether it boots is
  `unknown`.

## Open

For Jon:

- The kernel's name. baleen's README calls "Baleen" an "interim working name".
- Whether the code goes in baleen's repository, as proposed.
- Which i9 the root of trust uses: instrument #1 has one (`scope.md`).
- Which newer board, once one with the hypervisor extension and an IOMMU is in stock.

## What was searched

On 2026-12-02, my own reads:

- **seL4:** seL4/seL4 at 3338f802 (`configs/`, `src/plat/star64/`); seL4/microkit at eb16d479
  (`build_sdk.py`, `docs/manual.md`, `.github/CONTRIBUTING.md`); seL4/docs at 97021d2f, downloaded
  and searched; seL4/website at 99385895, downloaded and searched; seL4/rust-sel4 at f631577e;
  GitHub issue and pull-request search of the seL4 organisation for "visionfive"; 37eex9's forks,
  through GitHub's compare API.
- **Trustworthy Systems:** au-ts/sddf at 30e0a87 and au-ts/lionsos at 059fb11, downloaded and
  searched; au-ts/libvmm at 3a47c877.
- **Atmosphere:** mars-research/atmosphere at c7cece4b, downloaded and searched, and its SOSP '25
  paper.
- **Spectrum OS:** spectrum-os.org/git/spectrum at 77d2389, cloned and read (`Documentation/`).
  Compartments in cloud-hypervisor VMs on Linux and KVM; "Spectrum currently only works on x86_64";
  no proof. Not taken: its trusted base is Linux.
- **baleen** at c0e17ec9 (`README.md`, `docs/CARRY-FORWARD.md`, `docs/ROADMAP.md`, its tree), and
  **CortenForge** at 35d5ca3b (its tree, every library crate's `src/lib.rs`, three `Cargo.toml`s).
- **Linux** at 0810bd27: `arch/riscv/boot/dts/` for SpacemiT K1 and K3, Sophgo SG2042 and SG2044,
  ESWIN EIC7700, T-Head TH1520, SiFive FU740 and StarFive JH-7110.
- **Redox:** its book at 4741931d, downloaded and searched (for project #7's first plan, #78,
  closed unmerged).
- Web searches: one for an seL4 policy on AI (it found none; the policy was in seL4/website), one
  for Verus-verified kernels, and one for Spectrum OS's status.

Not seen: seL4's and Redox's mailing lists and chat; Atmosphere's SMP repository (created
2026-11-23); which newer RISC-V boards are in stock; sources not in English. Not read: Plan 9's own
papers and manual pages, and the RISC-V specifications; what this plan takes from Plan 9 (9P,
namespaces, factotum) and the extensions it names (Sstc) are named from memory, and are to be read
before the steps that use them. What it can show is
what these found, not that nothing closer exists.
