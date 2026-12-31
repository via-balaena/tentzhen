# A verifiable RISC-V computer

Project #7 is a RISC-V computer whose layers can each be checked: Plan 9's file trees and
namespaces, built as small parts kept apart by seL4, whose kernel is proved; programs kept apart as
Qubes keeps them; and a root of trust like OpenTitan's. Jon, 2026-12-02: "i'd like a risc v, sel4
style verifiable computer, with open titan like trust-security. plan-9 elegance, qubes like
separation of programs. lessons learned from baleen. ideally the starfive visionfive 2 is our first
pc to get this running on. we can also use my colorlight i9 fpgas." Of the board: "we can develop
the barebones stuff on it that we can bring with us to more modern boards when they get
restocked." And of this plan: "Plan 9's ideas with seL4's guarantees is what I'd like. with
qubes/baleens security concerns also baked in."

Jon set a condition on building it: "I dont want to make this unless truly nobody else is trying to
solve this problem". Of what was searched ("What was searched"), seL4 already solves the bottom of
it: a proved kernel, with a verified configuration for a board that has this board's chip ("Built on
seL4"). For the layer above it, a second search, on 2026-12-25, found projects the first could not
see (`prior-art.md`, "A verifiable RISC-V computer"). Two are nearest. Cohesix is on seL4 and takes
Plan 9's namespace as its design; a program on the host speaks its 9P, its parts on seL4 don't, and
it doesn't present its seL4 as a verified configuration. TriOS plans what this plan does, servers
that speak 9P, held apart by capabilities, and then proofs, on a kernel of its own for RISC-V, with
nothing proved yet. No project found builds Plan 9's namespaces from parts that speak 9P to each
other on seL4, or builds them on one of seL4's verified configurations. That layer is this
project's, in Rust. Whether TriOS's aim bears on the condition is Jon's to say ("Open").

Step 0 runs on QEMU and on the board. Step 1 runs on QEMU, and on the board. On the firmware the
board arrived with, one probe is not stopped there: a partition can read a clock, seen in one load
on the debug kernel. Under newer firmware, built from source and loaded into RAM, it is stopped, in
one load under each of three builds of it ("Step 2 has begun"). Step 3 runs on QEMU: a partition
measures its own turns in the schedule, and each of three domains gets its turn in every round, for
as long as the schedule says. On the board it ran once, on the verified kernel: in 3,000 rounds
each domain got its turn, and the timekeeper's turns and waits were each within 5.2 µs of the
schedule's 10 ms, by the chip's timer ("Step 3 has begun"). Step 4 has four pieces. 9P's messages
as bytes, read and written with no allocation, are tested on frames Plan 9's own C writes and
checked by Kani to a bound; and their reader is proved, with Verus, to read a frame as a layout
written out from the manual has it, and no other way. And on QEMU a console partition, which holds
the serial port, serves two client partitions over 9P, through pages each shares with it: each
client says through the console what its own view of it shows, and one's walk to a file its view
lacks is refused. And what each client is shown is in the system's description, which the policy
holds: the same program under a description with the two the other way round says the other way
round. On the board it ran three times, on the verified kernel: once as an earlier program, with the
views in the console's own code; once with them in the description, when each client said its own
letter under its own mark and then what its view shows; and once with the proved reader and a
review's changes to the console, the server, the page and the channel, when each said the same
("Step 4 has begun"). What the board is for first is a guard for a small town's pump, on the bench
only (`pump-guard.md`; Jon, 2026-12-24). Jon wants it too as a brain that docks to machines, one at
a time, with an app for each (2026-12-28; `machine-dock.md`, a plan whose first stage, what the dock
says, is written, and whose second, the menu, is begun; it runs on QEMU, and ran twice on the board,
with a pretend machine on the chip and then with one on a Mac, down a wire). Every claim here about
the computer itself is `unknown` until a step below earns it a grade (`verification.md`).

## The goal, layer by layer

| layer | what makes it checkable | on the VisionFive 2 | on the i9 | later |
|---|---|---|---|---|
| CPU core | the core checked against the RISC-V specification | SiFive's U74 cores, closed: to be an entry in `trusted-base.toml` | a soft core we build. VexRiscv is `trusted` (`verification.md`); Lightbulb's one theorem covers its core, compiler, drivers and program, and it ran on an ECP5-85k (`verification.md`, "What does apply: Lightbulb, on the same FPGA family") | our own silicon |
| Root of trust, as OpenTitan's | a fixed boot ROM; each stage's secret derived from the one before and the measurement of the code it starts, as DICE does; measured boot | StarFive's boot ROM, closed; for measured boot, ST's TPM board, which Jon said he would order (`fab-security.md`, "One board first" and "Its TPM") | a boot ROM we write. Tillitis TKey does "DICE-like measured boot" on an FPGA (`prior-art.md`) | a root of trust on our own chip |
| Firmware | built from source | OpenSBI, which stays under the kernel ("The board"), and U-Boot, toward source-built (`fab-security.md`, "Toward firmware with no binary after the boot ROM"); both, built from source, started the board from RAM on 2026-12-25, and the build tool builds both since ("Step 2 has begun") | ours, from the reset vector | ours |
| Kernel | proved | seL4, in the configuration its proofs cover for a board with this chip ("Built on seL4") | — | seL4, on a board its proofs cover |
| System, as Plan 9's and Qubes' | small parts, each able to reach only the services named for it; a policy checked against the system's description | ours, in Rust ("The system") | — | the same |
| Programs | each in its own partition | CortenForge ("CortenForge on it") | — | — |

Two things follow. Programs are kept apart by seL4's partitions, not by VMs: VMs are needed only to
run Linux software, and that needs the hypervisor extension, which this board lacks ("The board").
And no one board carries every layer. The VisionFive 2 carries the kernel and the system on real
hardware. The i9 carries the bottom layers we can own; its soft core is 32-bit (`riscv32`,
CLAUDE.md) and seL4 "has verified configurations for RV64 and ARM, not RV32" (`verification.md`),
so the kernel isn't planned there. The two meet in our own silicon, which is the fab's to make
(`fab.md`).

## Built on seL4

seL4's verified configurations for 64-bit RISC-V have three properties proved: "C-level functional
correctness, no fast path", "integrity and availability (access control)" and "confidentiality
(information flow)". Their features: "Floating point support: No", "Hypervisor mode: No"
(seL4/docs at 97021d2f, `projects/sel4/verified-configurations.md`). One of them is for this
board's chip: `RISCV64_star64_verified`, for Pine64's Star64, whose page says `soc: StarFive
JH7110` and `verification: [RISCV64]` (seL4/seL4 at 3338f802, `configs/`; seL4/docs,
`Hardware/Star64/index.md`). Its options (`configs/include/RISCV64_verified_include.cmake`) are
the kernel this plan runs:

- **One core:** `KernelMaxNumNodes "1"`. The board's other three U74s stay idle. seL4's build
  allows more than one core only with one domain (`DEPENDS "${KernelNumDomains} EQUAL 1"`,
  `config.cmake`), so in one kernel more cores give up the domains below. seL4's roadmap has
  "Multikernel Verification", "scheduled to complete Q3/28" (seL4/website at 99385895,
  `roadmap.html`).
- **No floating point:** `KernelRiscvExtF OFF`, `KernelRiscvExtD OFF`. seL4 turns the FPU off at
  boot (`set_fs_off`, `src/arch/riscv/kernel/boot.c`) and starts each thread with `sstatus` set to
  `SSTATUS_SPIE` alone (`include/arch/riscv/arch/machine/registerset.h`), so a partition's
  floating-point instruction is to fault: step 0's probe tests it.
- **Sv39:** `KernelPTLevels "3"`, the U74's only mode ("The board").
- **The fast path:** the verified RISC-V properties say "C-level functional correctness, no fast
  path", and the configuration sets `KernelFastpath ON`, which compiles the IPC fast path into the
  kernel (`CONFIG_FASTPATH`, `src/arch/riscv/c_traps.c` and `traps.S`). This plan builds with it
  `OFF`, matching "no fast path"; whether l4v's RISC-V proof is of a kernel built that way is
  `unknown` until l4v is read.
- **No printing:** `KernelPrinting` `DEPENDS "NOT KernelVerificationBuild"` (`config.cmake`), so
  the kernel has no `seL4_DebugPutChar` (`libsel4/include/api/syscall.xml`), and rust-sel4's
  root-task runtime prints nothing without it (`crates/sel4-root-task/src/printing.rs`). Output
  comes only from a partition that drives a serial port itself.
- **Not MCS:** seL4's `KernelIsMCS` defaults to `OFF` (`config.cmake`), and the configuration
  doesn't set it. Time between partitions comes from the domain scheduler (`KernelNumDomains 16`):
  "seL4 switches between the domains according to a cyclical schedule where each domain runs for a
  static duration", and domains "isolate independent subsystems ... and limit information flow
  between them" (seL4/microkit at eb16d479, `docs/manual.md`, "Domain Scheduling"). The schedule
  is written while the system runs, by whoever holds the domain capability
  (`DomainScheduleConfigure`, `src/object/domain.c`). rust-sel4's capDL initializer writes it from
  the system's description (`init_domain_schedule`, in `crates/sel4-capdl-initializer/`), and no
  partition is to hold that capability ("The system").

What the proofs leave out, from seL4's own pages:

- **Timing:** "the confidentiality proof makes no guarantees about the absence of covert timing
  channels" (seL4/website, `About/FAQ.md`).
- **DMA:** its proof "assumes that DMA is off", so "drivers and hardware for DMA devices need to be
  trusted" (`About/FAQ.md`, "What about DMA?").
- **Boot:** "the proof currently is about the operation of the kernel after it has been loaded
  correctly into memory and brought into a consistent, minimal initial state. This leaves out
  about 1,200 lines" (`Verification/assumptions.html`), and the verified configurations don't
  "take into account" "the kernel startup at boot" (seL4/docs, `verified-configurations.md`,
  "Unverified Features").
- **Assembly, caches and TLB:** the kernel's assembly, "mainly entry to and exit from the kernel",
  and its cache and TLB management are assumed correct (`Verification/assumptions.html`).
- **The system's start:** a proved capDL initialiser is listed only for 32-bit Arm, as "model-level
  functional correctness of the capDL user-level system initialiser/root task"
  (`verified-configurations.md`). On RISC-V, rust-sel4's initializer, which runs with every
  capability and builds the system, is trusted, with a change of ours: before it starts the threads,
  it deletes its capabilities to the system's endpoints and notifications
  (`riscv-computer/initializer`), so that, once it is done, the policy can be well formed with each
  partition's label as the subject ("The system").
- **Our build:** "The formal verification of seL4 applies to a specific set of seL4 configuration
  only" (`docs/manual.md`, "Proofs"). Whether a build for the VisionFive 2 stays inside the Star64's
  configuration is `unknown` until step 2. seL4's roadmap item "Automated Platform Port
  Verification" is for "Making the seL4 proofs applicable to a broader range of platforms", and
  says "Verification support for all Arm and RISC-V platforms platforms now available"; whether it
  would cover a platform of our own for the VisionFive 2 is `unknown`.

What the proofs ask of a system: "The security theorem statements provide requirements on how the
system must be set up. For instance, for integrity to hold, isolated components cannot be given
write access to each other, and confidentiality holds between security domains of seL4's domain
scheduler, not between arbitrary threads" (seL4/website, `Verification/proofs.html`). Of a system,
l4v's confidentiality theorem assumes, among more (`valid_initial_state_noenabled`,
`proof/infoflow/ADT_IF.thy`, l4v at dae24f4c): that each domain holds the threads of one label
(`pas_domains_distinct`, `InfoFlow.thy`); that every label is well formed as the subject but
`SilcLabel`, l4v's own label for capabilities shared between labels, which no domain may hold
(`pas_wellformed_noninterference`, `PasUpdates.thy`); and that no capability is a domain capability,
IRQ control or an interrupt handler, and no interrupt but the kernel's own is on (`domain_sep_inv`,
`proof/access-control/DomainSepInv.thy`). Where one fails, it says nothing of the system. So
partitions that must not learn from each other have labels of their own, each in a domain of its
own, of which this configuration has 16, domain 0 the initializer's ("The system").

**Not Microkit, for now.** Microkit is seL4's framework for "statically structured systems"
(seL4/docs, `projects/microkit/index.md`), and seL4's docs recommend it for production code
(`projects/user_libs/index.md`). But "Currently Microkit always uses the MCS configuration of seL4",
so "making a *release* build of a Microkit system does not imply that the seL4 kernel being used is
verified" (`docs/manual.md`, "Proofs"). Its build turns on `KernelIsMCS` for every board and leaves
floating point at seL4's default, on (`build_sdk.py` at eb16d479; `src/arch/riscv/config.cmake` at
3338f802). For MCS on RISC-V, seL4's roadmap says "C verification completed" (`roadmap.html`), the
news of 2026-06-29 calls it the "Functional correctness proof", and its verified MCS configuration
is for SiFive's board, `hifive` (`configs/RISCV64_MCS_verified.cmake`). Integrity and
confidentiality aren't proved for MCS: on seL4's proofs' MCS branch, `rt`, the test runner leaves
the integrity proof, `"Access"`, out for every architecture, RISC-V among them (`run_tests`,
seL4/l4v at bbb50fd8f4), and the confidentiality proof builds on it (`session InfoFlow in "infoflow"
= Access +`, `proof/ROOT`, at dae24f4cf3). No item on seL4's roadmap names them. So this plan
describes its system the way Microkit does, statically, in capDL, the description Microkit's own
tool builds on, and loads it with rust-sel4's capDL initializer, whose code has branches for kernels
with MCS and without (`crates/sel4-capdl-initializer`, seL4/rust-sel4 at f631577e). It moves to
Microkit when Microkit's kernel configuration has the proofs this one relies on ("Open").

**In Rust.** rust-sel4 has seL4 targets for `riscv64imac` and `riscv64gc`, a root-task runtime and a
Microkit runtime (its `support/targets/`, `crates/`, `README.md`). Its own builds turn a capDL
description into the initializer's input with seL4's tools, `parse-capDL`, in Haskell, or a Python
one (its Nix files, `hacking/nix/scope/world/capdl/`). Here that step is ours, in Rust: a tool that
writes the initializer's spec with rust-sel4's own types for it, `sel4-capdl-initializer-types`,
which derive `serde`'s `Serialize` under their `serde` feature, as JSON for its
`sel4-capdl-initializer-add-spec` (`--spec-json`). The policy check ("The system") reads the
description that JSON is written from, and it reads back the same
(`the_json_reads_back_as_the_same_description`), so it checks the objects and capabilities the
initializer is given: `add-spec` changes none of them. It fills frames, and embeds those it can
in the initializer's own image (`embed_fill`, `can_embed`, `types/src/transform.rs`), which the
initializer then maps instead of making them from untyped memory; it also notes where the
initializer is to keep each original capability, sets its log level, and drops objects' names
(`reserialize_spec.rs`). rust-sel4's compiler is
a nightly, `nightly-2026-10-28` (its `rust-toolchain.toml`), and Tentzhen's is 1.98.1, so this
project's code stays outside Tentzhen's Cargo workspace, with a toolchain file of its own. The
kernel is seL4's, in C; every part of ours is Rust.

## The board

The StarFive VisionFive 2, one ordered 2026-11-30 (`fab-security.md`, "One board first") and here
since 2026-12-24: a v1.3B, whose start is a record
(`lab/records/2026-12-25-vf2-arrival-firmware.toml`). Its JH-7110 has four SiFive U74 cores
(`sifive,u74-mc`), each `rv64imafdc_zba_zbb` with an Sv39 MMU,
and one S7 core, `cpu@0`, `rv64imac_zba_zbb`, with no MMU listed, disabled in Linux's device tree
(`arch/riscv/boot/dts/starfive/jh7110.dtsi`, torvalds/linux at 0810bd27). The U74s'
`riscv,isa-extensions` list has no `h`, `v`, `sstc`, `svade`, `svadu` or `zkr`, and the file has no
IOMMU node. So, on this board, with what seL4 does about each (paths at seL4/seL4 3338f802):

- **No VMs in hardware.** The hypervisor extension (`h`) is missing.
- **No timer of the kernel's own.** Without Sstc, the privileged specification says, timer
  services for the supervisor "have to all be provided by M-mode - via SBI calls from S/HS-mode up
  to M-mode", and "the M-mode timer interrupt handler passes timer interrupts back down"
  (riscv/riscv-isa-manual at bbc8ddc3, `src/priv/sstc.adoc`). So OpenSBI doesn't finish at boot:
  it stays in machine mode, under the kernel, sets each timer the kernel asks for (`sbi_set_timer`,
  riscv-non-isa/riscv-sbi-doc at 8a545eff, `src/ext-time.adoc`), and hands every timer interrupt
  down to it. seL4 sets its timer only that way (`sbi_set_timer`, `src/arch/riscv/machine/
  hardware.c`, `include/arch/riscv/arch/machine/timer.h`).
- **The page tables' A and D bits.** The device tree lists neither `svade` nor `svadu`, and Linux's
  binding says that then "It is technically unknown whether the platform uses Svade or Svadu"
  (`Documentation/devicetree/bindings/riscv/extensions.yaml`, at 0810bd27). seL4 sets both bits in
  every leaf entry it writes (`src/arch/riscv/kernel/vspace.c`), so neither choice faults on those.
  The page tables rust-sel4's loader enters seL4 with had both clear in every leaf
  (`crates/sel4-kernel-loader/add-payload/src/page_tables/scheme.rs`, at f631577e), and a CPU that
  leaves them to software faults on the first instruction it fetches through them. So the build tool
  sets both there too (step 2's `loader-tables`). The board went quiet at seL4's start with them clear
  and booted with them set, one load of each, from images alike but for those bits (`measured`,
  `lab/records/2026-12-25-vf2-step0-boots.toml`). What the U74's manual says of them has not been read.
- **No entropy instruction** (`zkr`). The chip has a random number generator,
  `starfive,jh7110-trng` (`jh7110.dtsi`), which would need a driver of our own.
- **Drivers for devices that write memory directly are trusted** ("Built on seL4"). Linux's device
  tree describes no IOMMU for this chip, seL4's Star64 page says `iommu: false`, and until a source
  from StarFive says it has one, the same holds for any kernel here. Qubes' own FAQ says the same
  of its PCs: "Without VT-d/AMD-Vi/AMD IOMMU, any PCI device can access all the memory"
  (QubesOS/qubes-doc at a3a30a8e, `introduction/faq.rst`). The serial port comes first ("The
  steps"), and drivers for devices that write memory directly are kept few.
- **A fifth core.** The S7 is hart 0 and the first U74 is hart 1, and seL4's port starts at hart 1
  (`KernelPlatformFirstHartID ... 1`, `src/plat/star64/config.cmake`). What runs on the S7 after
  boot, and what memory it can reach, are `unknown`.
- **The counters** (`zicntr`, `zihpm` in the same list). A partition reading the `cycle`, `time`,
  `instret` or `hpmcounter` registers raises an exception when `scounteren`'s bit for it is clear
  (`src/priv/supervisor.adoc`, "Counter-Enable"). seL4's source never names `scounteren`, so seL4
  leaves it as it finds it, and a readable clock is what a timing channel needs. Under the OpenSBI
  QEMU bundles, partition b's threads could read `time`, a 10 MHz clock, and no other counter (step
  1's claim `counters`, 2026-12-05). So our change to rust-sel4's loader clears `scounteren` just
  before seL4 starts, and on QEMU none of b's counter reads returns, on the debug kernel
  (`no-user-counters`); a's would be refused too, as `scounteren` governs all of user mode (read,
  not tested). On this board the probe has run. Under the firmware it arrived with, `time` is read
  all the same, and the other 31 reads are stopped; under OpenSBI v1.8.1 all 32 are ("Step 2 has
  begun"). What the register holds there is `unknown`.
- **No vector registers** (`v`).

seL4's Star64 platform describes 4 GB of RAM at 0x40000000 (`tools/dts/star64.dts`), "by default"
(`src/plat/star64/config.cmake`), and has an 8 GB overlay
(`src/plat/star64/overlay-star64-8gb.dts`), added with `KernelCustomDTSOverlay` (seL4's top-level
`config.cmake`), which the verified configuration's file (`configs/RISCV64_star64_verified.cmake`)
doesn't set. seL4 hands out the memory that description names, built in (`avail_p_regs`,
`src/arch/riscv/kernel/boot.c`), not what the board reports. The board says it has 8 GB, as ordered
(Jon, 2026-12-02): its U-Boot prints the size its EEPROM gives, and nothing has tested the RAM (the
record above). Step 2 boots the 4 GB build first, then the overlay's; no build naming more RAM than
the board has is loaded, and the build tool refuses a kernel for the board that names any past its
first 4 GB (`check_board_ram`, `riscv-computer/xtask`). Whether seL4's proofs
assume anything of the 8 GB map is `unknown`. For the Star64, Microkit's manual gives the boot order
as "OpenSBI", "U-Boot", "Operating System", and loads the system image with U-Boot's `bootm`
(`docs/manual.md`, "Pine64 Star64"). Here U-Boot loads the system image into RAM over the serial
line, writing nothing to the board's flash ("Step 2 has begun"); an SD card and the network are
not tried.
The image is rust-sel4's kernel loader with seL4 and the initializer inside it, with the header
`bootm` reads (`riscv-computer/xtask/src/uimage.rs`); the loader starts hart 1 through
OpenSBI and stops the hart U-Boot ran on, if it was another (`crates/sel4-kernel-loader`,
`src/main.rs`). The firmware in the board's flash, U-Boot's first stage, OpenSBI and U-Boot, is
what it arrived with, and nothing here writes it: U-Boot's guide marks the boot ROM's SD-card mode
"deprecated", and its first stage supports
"QSPI Flash and UART Serial XMODEM loader" (`doc/board/starfive/jh7110_common.rst`, u-boot/u-boot at
55e5c6c3). The debug UART is read through the Raspberry Pi Debug Probe's "U" port
(`builds/debug-probe/v2.toml`). If the board's flash were ever damaged, its boot ROM has a "UART
Serial XMODEM loader" (`fab-security.md`, "Toward firmware with no binary after the boot ROM").
Step 2 has started newer firmware through it, from RAM ("Step 2 has begun").

## Newer boards

Newer RISC-V chips add what this one lacks. In Linux's device trees at the same commit, SpacemiT's
K3 lists the `h`, `v` and `sstc` extensions (`spacemit/k3.dtsi`), and ESWIN's EIC7700 lists `h`
(`eswin/eic7700.dtsi`); neither file has an IOMMU node. The K3's interrupt controllers are
`riscv,aplic` and `riscv,imsics` (`k3.dtsi`), not a PLIC, and seL4's only RISC-V interrupt driver is
for the PLIC (`include/drivers/irq/riscv_plic0.h`, at 3338f802), so the K3 waits for one. seL4 has
verified configurations for two boards with newer chips: `RISCV64_hifive-p550_verified`, for
SiFive's HiFive Premier P550, with ESWIN's EIC7700X (`src/plat/eswin/`), and
`RISCV64_bananapi-f3_verified`, for the Banana Pi BPI-F3, with SpacemiT's K1
(`src/plat/spacemit-k1/`). seL4's own device tree for the P550 lists `h` and an IOMMU, `compatible =
"arm,smmu-v3"` (`tools/dts/hifive-p550.dts`), and seL4's page for the board says `virtualization:
false` and `iommu: false` (seL4/docs, `Hardware/hifive-p550.md`); its tree for the BPI-F3 lists
`sstc` and `v`, and neither `h` nor an IOMMU (`tools/dts/bananapi-f3.dts`). Whether any of these
boards is in stock is `unknown`.

So the system is built to move. Carried to another seL4 platform: our parts, their proofs, the
system's description and the programs. Kept at the edge, one per board: seL4's platform for it and
our drivers. What differs between QEMU's `virt` machine (steps 0 and 1) and the VisionFive 2
(step 2):

- the memory map: RAM starts at 0x80000000 on `virt` and at 0x40000000 on the board;
- the serial port: `virt` has a 16550A, the board a DesignWare UART whose registers are 4 bytes
  apart (`reg-shift = <2>`);
- the timer's frequency: 10 MHz on `virt`, 4 MHz on the board (`TIMER_FREQUENCY 4000000`,
  `src/plat/star64/config.cmake`).

The board's values are from Linux's `jh7110.dtsi` and `jh7110-common.dtsi` (at 0810bd27); `virt`'s
from its device tree, dumped from QEMU 11.1.3 (`-machine virt,dumpdtb=virt.dtb`) on 2026-12-02.
Room is left for what newer boards add: the hypervisor extension (VMs, to run Linux software, as
Qubes runs them), an IOMMU (drivers that need not be trusted), vector registers, and a direct timer
(Sstc). Each waits for a seL4 configuration whose proofs cover it.

## The system

Plan 9, from its own papers: "First, resources are named and accessed like files in a hierarchical
file system. Second, there is a standard protocol, called 9P, for accessing these resources. Third,
the disjoint hierarchies provided by different services are joined together into a single private
hierarchical file name space." The client's name space "is held by the client system alone, not on
or with the server" (Pike et al., "Plan 9 from Bell Labs", 9p.io/sys/doc/9.pdf). And for secrets,
"a per-user self-contained agent called factotum", which "securely holds a copy of the user's keys
and negotiates authentication protocols", and "is implemented as a Plan 9 file server" (Cox et
al., "Security in Plan 9", 9p.io/sys/doc/auth.pdf).

Qubes, from its documentation (QubesOS/qubes-doc at a3a30a8e): "security by compartmentalization"
(`introduction/faq.rst`); service qubes, of which "`sys-net` and `sys-firewall` are examples"
(`user/reference/glossary.rst`); policy files that "set policy for each available RPC action that a
VM might call" (`developer/services/qrexec.rst`); Split GPG, which delegates "all crypto operations"
to "another, more trusted, network-isolated domain", where "each time the key is to be used the user
is asked for consent (with a definable time out, 5 minutes by default)"
(`user/security-in-qubes/split-gpg.rst`); disposables, each "a stateless qube", with "the same fresh
file system" every time it starts (`glossary.rst`); and "unforgeable colored window borders"
(`introduction/intro.rst`).

On seL4, each becomes a partition, and the parts meet:

- **A namespace is a set of capabilities.** A partition can reach only the services whose endpoints
  it holds, so what is mounted for it is all it can name, as in Plan 9, and is its policy, as in
  Qubes. An endpoint reaches all that its server serves; a narrower view, one file and not the next,
  is the server's to enforce, and so is among our parts to prove ("The proof bar"). The first
  namespaces are fixed in the system's description; binding and mounting while it runs comes later,
  through a partition that holds the capabilities and hands them out under the policy.
- **Services are 9P servers,** each in its own partition, reached over shared memory and
  notifications.
- **Drivers are service partitions,** as `sys-net` is: the serial port first, then Ethernet. On
  this board, one that uses DMA is trusted ("The board").
- **Secrets are in one partition,** in a domain of its own ("Built on seL4"), as factotum and Split
  GPG keep them, with no network, asked to use a key and never handing it out, and with each use
  shown on the trusted console. Split GPG also asks the user first; here that waits until the
  console takes input.
- **A trusted console** marks which partition each line of output comes from, the serial port's
  answer to Qubes' window borders. It removes control characters and terminal escape sequences from
  what partitions send, and breaks a long line, marked again, before a terminal of 80 columns would
  wrap it, so that none can forge another's mark or write over one.
- **Disposable partitions** start again from their image.
- **One description and one policy,** written in the terms seL4's integrity proof is stated in:
  labels, the objects each holds, and what one label may do to another, in l4v's `auth`
  (`riscv-computer/system/step0-policy.toml`, `step1-policy.toml`; seL4/l4v at dae24f4c,
  `proof/access-control/Types.thy`). A check computes what the description's capabilities confer, as
  l4v's `cdl_state_objs_to_policy` does for a capDL state (`proof/dpolicy/Dpolicy.thy`), and
  requires what one label gets over another to be the policy, nothing more and nothing less (l4v's
  `pcs_refined` asks only for nothing more). It also requires the policy to be well formed, as
  `policy_wellformed` says (`proof/access-control/Access.thy`), for each label that holds a thread
  (`step0_keeps_to_its_policy`, from step 0). It refuses a capability or an object it has no case
  for, among them every interrupt's and ASID's, and a capability naming an object of another kind:
  of the 21 kinds of capability in rust-sel4's capDL types, it takes eight, and the types have none
  for IRQ control or ASID control, which l4v's capDL has
  (`no_global_capability_nor_untyped_one_beyond_the_policy_passes_the_check`). In two places it
  departs from l4v's definition, which ignores whether a page may be run
  (`proof/access-control/RISCV64/ArchAccess.thy`). It refuses a page that may not be read, since
  seL4 maps one that may only be run (`makeUserPTE`, `src/arch/riscv/kernel/vspace.c`). And it
  takes a thread's IPC buffer to be read and written, whatever the description says, since the
  initializer gives seL4 the frame with every right. Until 2026-12-28 it did neither, and a
  description in which one partition could run another's page would have passed; a reader of the
  check found that, and no description built had such a page (`step4-frames`). The check is ours,
  written from l4v's definitions and `tested`, not proved to match them. The build tool runs it on
  the description it builds, which no test sees (`build-runs-checks` in `riscv-computer/steps.toml`,
  `trusted`). So a change to what one label can reach of another is a change to the policy file,
  which review sees. What a label can do to its own objects is not in the policy: step 0's rules for
  that are the description's tests (`riscv-computer/system`).

  rust-sel4's initializer is in the check as a label of its own. Once it is done, it keeps the
  originals it made the system's objects with, each with every right (seL4's `createObject`), and
  the capabilities it was given at boot (`initialize.rs`). The last thing it does is start the
  domain schedule, and seL4 switches to the schedule at once (`invokeDomainScheduleSetStart`,
  `src/object/domain.c`): step 0's doesn't run the initializer's domain, so the initializer runs no
  more and doesn't reach its suspend. On a debug kernel it logs that it starts the schedule, and
  not, up to a second after the partition's last line, that it is done
  (`the_initializer_drops_its_ipc_capabilities_and_runs_no_more_once_it_starts_the_schedule`). An
  endpoint's original confers every authority, Grant among them, and a notification's Receive, and
  with either no policy is well formed for a partition: the partition may do anything to its own
  label, so another label that grants or receives there needs Control both ways with it, and the
  partition may control only itself (`policy_wellformed`'s first three clauses;
  `with_what_the_unchanged_initializer_keeps_step0_s_policy_is_not_well_formed`). l4v's proved
  initializer, for 32-bit Arm, ends with as many of its free slots empty as the description has
  objects, copies of its capabilities to the CNodes and threads (`si_final_objects`) and of the
  frames' (`frame_duplicates_copied`), and its untyped capabilities; no endpoint or notification
  capability is among what the proof says it holds (seL4/l4v at dae24f4c, `sys-init/Proof_SI.thy`,
  `sys_init`). rust-sel4's has no option for that, so ours is changed: it deletes its endpoint and
  notification originals before the threads start. On a debug kernel, in a test the Quality Gate
  runs, its CNode holds one such capability before the change runs and none after
  (`the_initializer_drops_its_ipc_capabilities_and_runs_no_more_once_it_starts_the_schedule`). Over
  the system's objects, what it keeps then confers Control, Read and Write
  (`cdl_cap_auth_conferred`), the untyped capabilities it keeps from placing objects at fixed
  addresses among them (`hold_slots.rs`). The derivation tree's edges, which a description doesn't
  have, all run from it, since it makes every capability the description places from its originals
  (`init_cspaces`), and give DeleteDerived, and Control unless the copy is transferable
  (`csbta_cdt`). Its ASID pool, from which it gives every address space its ASID (`init_asids`),
  gives AAuth over those ASIDs (`csata_asidpool`). Over its own label it has every authority, by the
  master reply capability seL4 gives its thread (`setupReplyMaster`, `src/kernel/boot.c`). The check
  gives it those over every label of the policy and every authority over its own, and refuses an
  original it keeps that confers more, an endpoint or a notification no CNode holds, which the
  change would delete, and a domain capability in a CNode, a thread or a page table, which l4v
  counts as referring to every object, the initializer's among them (`cdl_obj_refs`). With those for
  the initializer, step 0's policy is well formed with each of its labels as the subject, and with
  Grant, Receive, Call or Reply over the partition it is not
  (`with_what_the_changed_initializer_keeps_step0_s_policy_is_well_formed_and_with_ipc_authority_not`).
  On RISC-V, of what seL4 gives the initializer, a description can name only that domain capability
  and the frames of its own image that `add-spec` embeds; the initializer makes every other object
  the description names, an untyped one from its own untyped memory (`orig_cslot` and
  `create_objects`, `initialize.rs`; step 1's claim `initializer-names`, `trusted`). What it keeps
  fails two of what l4v's confidentiality theorem assumes ("Built on seL4"), either enough to stop
  it applying; whether the system meets the rest is not checked. Its Control over every label: its
  label, which its thread in domain 0 puts in a domain (`tcb_domain_map_wellformed`, in
  `pas_refined`, which the theorem assumes too), is not well formed as the subject, while step 0's
  labels are (`the_initializer_s_label_is_not_well_formed_as_the_subject`). And the domain
  capability and IRQ control seL4 gives it at boot (`create_domain_cap`, `src/kernel/boot.c`;
  `init_irqs`, `src/arch/riscv/kernel/boot.c`), neither of which it deletes: read, not tested (step
  1's claim `initializer-keeps-global-caps`, `trusted`). For step 5's secrets, both are open.

  Domains are checked as l4v's `pcs_refined` and its confidentiality theorem ask
  (`cdl_tcb_domain_map_wellformed`, `pas_domains_distinct`): the policy names the one domain each
  label that holds a thread runs in, one label to a domain, and the check refuses a thread outside
  its label's domain. Domain 0 is the initializer's: seL4 starts its thread there
  (`create_initial_thread`, `src/kernel/boot.c`), and l4v puts the idle thread there too, in
  `default_domain`, which is 0 (`domidle`, `Dpolicy.thy`; `Structures_A.thy`), so no label may name
  it. A thread with no domain set is in it, since seL4 gives a new thread the domain it is made in
  (`createObject`), and that is 0 until the initializer starts the schedule
  (`each_thread_is_in_its_label_s_domain_and_no_domain_has_two_labels`). The check's own rules
  besides: a label that names a domain but holds no thread is refused, where l4v lets a domain that
  holds no thread be any one label's, and so is a domain past the kernel's 16, which seL4 would
  refuse at boot (`the_check_s_domains_are_the_kernel_s`, in `riscv-computer/xtask`, holds the
  check's count to the kernel's). And the description's domain schedule, read as seL4 runs it, from
  its start entry to its first end marker and round again (`nextDomain`, `src/kernel/thread.c`),
  must run each domain the policy names and never domain 0; where the policy names a domain, there
  must be a schedule, and started
  (`the_schedule_runs_each_label_s_domain_and_never_the_initializer_s`). seL4 runs only the current
  domain's threads (`chooseThread`), so a domain the schedule leaves out never runs its threads, and
  with a schedule that ran domain 0 too, the initializer ran again: on a debug kernel, it logged
  that it was done (2026-12-04). How long each domain runs is checked where its label says how
  long, as step 3's do: the ticks its domain is to run in each round, at the least, and the most
  it is to wait between two turns
  (`step3_keeps_to_its_policy_and_each_domain_runs_and_waits_as_it_says`). For a label that says
  neither, as step 0's, step 1's and the pump guard's, it is not checked. Step 0's threads run in
  domain 1, which its schedule runs alone
  (`step0_s_threads_run_in_one_domain_and_its_schedule_runs_that_one_alone`).

  Step 1's system is two partitions, a and b, each its own address space, mapped from one image in
  frames of its own, a with one thread and b with 37, five to read a's pages and one for each of 32
  counters, a's in domain 1 and b's in domain 2; its schedule runs a's domain and then b's, five
  ticks each (`step1_is_two_partitions_each_its_own_address_space_and_domain`). Its policy
  (`riscv-computer/system/step1-policy.toml`) allows nothing between them and gives the serial port
  to a alone: the port keeps what is written to its registers (its scratch register, offset 7: QEMU
  11.1.3's `hw/char/serial.c`), so a port both reached would be a path between them. No chain of
  allowances joins a and b, each allowance counted both ways whatever authority it gives, which can
  only add paths (`policy::reach`); and since the check holds what one label gets over another to
  the allowances, neither does a chain of the capabilities it reads, but through the initializer,
  which keeps Control over both (`step1_keeps_to_its_policy_which_keeps_the_partitions_apart`).
  Memory at the port's address is the port, and the check holds every object at a fixed address
  outside RAM to the devices its label names: step 1's policy names the port for the serial label
  alone, and a frame of b's own at the port's address is refused (`devices-named`, below). Step 1's
  description has three objects at a fixed address, the port, a's IPC buffer and a's stack's lowest
  page, and its policy test holds it to those three. On the verified kernel, the system boots and a
  says it is up through the port
  (`step1_boots_on_the_verified_kernel_and_partition_a_says_it_is_up`). b says it is up only through
  the kernel's console, which that kernel doesn't have, so there b's program has no such line to
  print. That b runs is shown only on the debug kernel, where it says so through that console, after
  a; the console takes no capability (`handleUnknownSyscall`, `src/api/syscall.c`), so there b
  reaches the port through it.

  Then b reaches for a's port itself, and is stopped. a writes a mark into the port's scratch
  register, and b's first two threads each try to read it at an address where b maps nothing: the
  first where a maps the port, which b's address space leaves empty; the second at the port's
  physical address in the kernel's window onto memory. seL4 maps that window, every physical address
  from 0 for 254 GiB, into every address space's page tables, in entries a user can't use
  (`copyGlobalMappings` and `pte_next`, `src/arch/riscv/kernel/vspace.c`, read). Of the kernel's
  windows it is the one that maps the port; `map_kernel_window` maps two more, onto the gigabyte of
  memory the kernel's image is in, and onto the devices the kernel uses itself, on QEMU its timer
  and interrupt controller (`kernel_device_frames`, in the build's `devices_gen.h`; read). On the
  debug kernel, the kernel reports each read stopped, as a fault on data at the address read, in
  that thread's name, and no other fault
  (`both_of_step1_s_partitions_run_and_b_s_reads_of_a_s_pages_are_stopped`). A read that returned
  would say so, and the test fails on that line: on the debug kernel through its console, whatever
  the read reached, and on the verified kernel through the port, so only if it reached the port.
  With b mapping the port too, and its policy allowing it, b read a's mark through the port on the
  verified kernel, and both kernels' tests failed; with b's first thread reading a page of its own,
  the debug kernel's test failed and the verified kernel's passed (2026-12-05). The test takes the
  addresses from the description, which a test of its own holds to them
  (`b_s_threads_are_told_to_read_a_s_pages_where_b_maps_nothing`). seL4 reports a load with no entry
  and one a user can't use alike (status 5, `handleVMFault`), so that the second read met the
  window's entry is read, not seen. On the verified kernel, which doesn't print, nothing shows the
  reads were stopped rather than never made. a's other pages are at addresses where b maps frames of
  its own, so a read by b there finds b's; that the initializer gives b those frames, as the
  description says, is trusted ("The proof bar").

  Then b reaches for a's RAM, through both windows that map it, and through both kinds of entry
  those windows map RAM in, and is stopped there too. The description puts two pages of a's RAM at
  fixed physical addresses: its IPC buffer at 0xa0000000, in the gigabyte both windows onto memory
  map, and the lowest page of its stack at 0xc0000000, in the next; and a writes the same mark into
  each, at the same offset. That the initializer puts the pages there is trusted (`rust-sel4`): it
  checks only that some untyped holds each object's address, then walks its untypeds in address
  order, filling each, with objects that have no address or with placeholders, up to the next object
  that has one, in the order listed, which it creates at the address it has reached, without
  comparing the two (`create_objects`, rust-sel4's `initialize.rs`, read), so each is where it says
  if they are listed in ascending order, as step 1's description lists them
  (`step1_is_two_partitions_each_its_own_address_space_and_domain`). At an address in no untyped it
  stops, and a never said it was up, on either kernel (2026-12-05). Each address is the start of a
  block of RAM the initializer was given on QEMU, [0xa0000000..0xc0000000) and
  [0xc0000000..0x100000000), from its own list, which it prints when an object's address is in none
  of them (debug kernel, 2026-12-05). b's third and fourth threads each try to read the mark in a's
  IPC buffer, through the window onto all of memory and through the one onto the kernel's image's
  gigabyte; its fifth tries the mark in a's stack page, through the window onto all of memory; and
  on the debug kernel the kernel reports each read stopped, as it does the port's
  (`both_of_step1_s_partitions_run_and_b_s_reads_of_a_s_pages_are_stopped`), at the addresses a test
  of its own holds the description to. xtask checks the windows' addresses against the kernel's
  sources and the build's generated headers at each build
  (`the_kernel_window_check_refuses_each_window_the_kernel_puts_elsewhere`). The two windows reach
  the kernel's image's gigabyte through one table of 2 MiB leaves, so the third and fourth reads
  differ only in their top-table entries and end at the same leaf; the window onto all of memory
  maps every other gigabyte in a leaf of its own, which the fifth read meets (`map_kernel_window`,
  read). Where a's other pages are is `unknown`. As with the port's second read, that the reads met
  the windows' entries, and not no entry, is read, not seen. With b mapping a's IPC buffer or its
  stack page too, where a maps the port, and its policy allowing it, b's first thread read a's mark
  there, and the debug kernel's test failed on the line it printed, `... its byte 7 holds 0xa5`; the
  verified kernel's passed, since that read didn't reach the port (2026-12-05). With a's IPC buffer
  at no fixed address, or b's third thread reading a page past it (both on #92's four threads), or
  b's fifth thread reading a page past a's stack page or a's IPC buffer in its place, the reads were
  stopped all the same and the QEMU test passed: a stopped read shows nothing of what it would have
  found, and only the description's test shows the reads are aimed at the addresses the description
  gives a's pages, and the fifth outside the kernel's image's gigabyte. That the pages, and a's mark
  in each, are there was seen once on this system: a second after the last thread's stop report,
  QEMU's monitor read 0xa5 at physical 0xa0000007 and 0xc0000007, and zeros in the first 8 bytes of
  the page after the stack page (`xp`, 2026-12-05). On the verified kernel, nothing shows these
  reads were stopped, and one that returned would print nothing there, since it didn't reach the
  port.

  Then b reaches for the counters, and on QEMU reads none. Each of b's other 32 threads tries to
  read one of the counters a thread may read in user mode, `cycle`, `time`, `instret` and
  `hpmcounter3` to `hpmcounter31`, CSRs 0xc00 to 0xc1f (`src/priv/csrs.adoc`, riscv/riscv-isa-manual
  at bbc8ddc3), told which in a register of its own, and they run one at a time in that order
  (`b_has_a_thread_for_each_counter_each_told_which`). On QEMU each read is refused, an illegal
  instruction, which seL4 takes as a fault of the thread's and stops it
  (`both_of_step1_s_partitions_run_and_b_s_reads_of_a_s_pages_are_stopped`). The reports look alike,
  so after the run the test reads the partition's image where the kernel reports each thread
  stopped, and wants each at its own counter's read: with `hpmcounter3`'s thread told
  `hpmcounter4`'s number, or the partition reading `hpmcounter4` in that thread, the kernel's
  reports were the same, and of the QEMU test's checks only that one failed (2026-12-05).

  On QEMU, `time`'s read is refused because of a change of ours. Before it, `time`'s read returned:
  its thread said what it read, read it again and said that, the second the larger, and stopped
  itself at an `ebreak` (2026-12-05). The OpenSBI QEMU bundles, v1.8.1, sets `scounteren` to 0x2, TM
  alone (`mstatus_init`, `lib/sbi/sbi_hart.c`), and neither seL4 nor rust-sel4's loader at f631577e,
  before our change, names `scounteren`: b's threads had a clock counting at 10 MHz (QEMU's device
  tree, `timebase-frequency` 0x989680), which a timing channel between domains needs, and a's could
  have had it too (read, not tested). Linux opens it itself: it writes 0x2 ("Enable time CSR",
  `arch/riscv/kernel/head.S`, torvalds/linux at 0fbf78feb38a). GitHub's code search found no code
  naming `scounteren` in the seL4 organisation (2026-12-05). So our change to rust-sel4's kernel
  loader (`riscv-computer/loader`) clears `scounteren` on each core just before the loader enters
  seL4, after OpenSBI has set the core up: the loader built with it starts `prepare_to_enter_kernel`
  with 0x10601073, `csrrw x0, scounteren, x0` (objdump 2.47 printed it as `.insn`, the loader's ELF
  naming no Zicsr, 2026-12-05; `scounteren` is CSR 0x106, `csrs.adoc`). With that write left out, or
  made a no-op, `time`'s read returned again and the test failed on its line (2026-12-05): the write
  is what refuses it (`no-user-counters`). seL4 keeps its own clock: it reads `time` in supervisor
  mode (`riscv_read_time`, `src/arch/riscv/machine/hardware.c`), which `mcounteren` governs, and the
  change leaves that alone. That this read still returns, the debug run shows: b runs only once a's
  turn has ended on the timer's ticks, which seL4 sets from it (`resetTimer`; `timerTick`,
  `src/kernel/thread.c`), and b's line is printed. That nothing writes `scounteren` again while seL4
  runs is read, and seen only at b's 32 reads, each counter's bit once, as its thread read it: seL4
  never names it, and OpenSBI v1.8.1 writes it only when it sets a hart up, as the hart starts or
  resumes from a suspend that loses its state (`sbi_hart_reinit`), and when it switches between
  domains of its own, which nothing in its tree calls; seL4's calls into OpenSBI start and suspend
  no hart (`include/arch/riscv/arch/sbi.h`).

  Why the other 31 reads were refused before the change, read in the sources, not tested: QEMU
  refuses a user-mode read of a counter whose bit in `scounteren` or `mcounteren` is clear, and of
  `hpmcounter19` to `hpmcounter31`, which this CPU doesn't have, whatever the bits (`ctr`,
  `target/riscv/tcg/csr.c`; OpenSBI's banner gives the hart `hpmcounter3` to `hpmcounter18`, and of
  OpenSBI's all-ones `mcounteren` QEMU keeps the bits of `cycle`, `time`, `instret` and those 16,
  `write_mcounteren`). OpenSBI takes the illegal-instruction exception first, answers none of these
  reads itself (`hpm_allowed` wants the `scounteren` bit, and `switchcase_hpm` refuses a counter the
  hart has: `sbi_emulate_csr.c`), and hands each on to seL4 (`truly_illegal_insn`,
  `sbi_illegal_insn.c`).

  This takes the clock away, not the timing channel. Each domain's turn still ends on the kernel's
  tick (`timerTick`, read); whether a partition could count how far its own loop gets in a turn, and
  see in that count what a does, through a cache they share, say, is `unknown`, and a probe that
  measures it is for a later claim. On the board this probe has run ("Step 2 has begun"): on the
  firmware it arrived with, `time` is read there all the same, and the other 31 reads are stopped;
  under newer firmware all 32 are. What the board's firmware leaves in `scounteren`, and which
  counters its cores have, are `unknown`. On the verified kernel b prints nothing, and nothing shows
  what its counter reads did.

  Where an object is, the check reads too, since memory at a device's address is the device. It
  reads the platform the kernel is built for from two files seL4's build writes under the kernel's
  `support/`: `kernel.dtb`, QEMU's device tree with seL4's overlay, and `platform_gen.json`, written
  from it, which lists the RAM and, as device memory, the rest of the address space below 512 GiB
  but the 2 MiB at the timer and the interrupt controller's 6 MiB, which the kernel keeps for itself
  (`tools/hardware/outputs/json.py`, read; `platform-read`, `platform-qemu`). An object the
  description puts at a fixed address may be anywhere in RAM. Outside RAM, each of its addresses is
  to be in a page of a device its label names, by the device's path in the tree, and every device
  whose registers it is over is to be one its label names (`devices-named`); a device is named once,
  by one label, and is to be in the tree, in device memory, with an object of its label at it
  (`devices-named-once`). So no label of the policy can hold OpenSBI's 2 MiB, which seL4 hands out
  as device memory but which is RAM in the tree. rust-sel4's initializer makes the root objects
  (`root_objects`) at no fixed address in RAM, and each object an untyped object covers inside that
  untyped object, whatever its label, so the check refuses an untyped object outside RAM that covers
  any, which it has no case for (`devices-named`). It makes each root object at a fixed address
  where its walk through untyped memory has reached, without comparing that with the description's
  address (`create_objects`, read), so the check refuses an object it would make elsewhere: one that
  isn't a root object, one after a root object at no fixed address, below the end of the one before
  it, or at an address that isn't a multiple of its size, which seL4 aligns it to
  (`placed-where-made`). For the board, the check reads the Star64's tree, which seL4 is built from:
  each step's description keeps to its policy there (`board-system-builds`). Two of that tree's nodes
  that translate their children's addresses have children, `/soc/e24@0` and `/soc/xrp@0`; neither has
  a register below it to translate, and the check refuses a tree in which such a node does
  (`platform-read`).

  Left out: interrupts, and of ASIDs all but the initializer's AAuth, which l4v's `pcs_refined` also
  covers (step 1's claim `policy-covers`); how long a domain of the schedule runs, where its label
  doesn't say; and where an
  object with no fixed address is, which the initializer chooses, in RAM. The check reads the
  description: that rust-sel4's initializer builds what it says is trusted ("The proof bar").

## What it borrows

Designs, and code only where its licence and this plan allow. seL4's kernel files are marked
GPL-2.0-only (for example `configs/RISCV64_star64_verified.cmake`), and the kernel's code is used as
seL4 publishes it, not copied into ours. If step 2 shows the board needs a platform of its own, its
files are kept apart in our repository under seL4's licence, outside the verified configuration.
rust-sel4's files read are marked BSD-2-Clause (its `rust-toolchain.toml`), and it is to be a
dependency; our build changes its initializer at the pinned commit, with a file of ours
(`riscv-computer/initializer`, "The system"). sDDF has drivers for this chip's serial port
(`starfive,jh7110-uart`), timer (`starfive,jh7110-timer`) and Ethernet (`snps,dwmac-5.10a`)
(au-ts/sddf at 30e0a87, `docs/drivers.md`), the three drivers' files read are marked BSD-2-Clause,
and it builds on Microkit (its `README.md`, "Dependencies"); ours are to be written in Rust, with
sDDF's read as references.

From seL4 and Microkit:

- **Capabilities.** A partition can use only what it has been handed, and revoking a capability
  removes the access. In baleen, "a monitor's read survived revocation" of the grant that allowed
  it (`docs/CARRY-FORWARD.md`, §7).
- **Domains for time,** a schedule written once at start, in the verified configuration ("Built on
  seL4"). seL4's MCS configuration makes CPU time a capability, a budget per period; its news,
  2026-06-29: "Functional correctness proof for MCS seL4 completed on RISC-V" (seL4/website,
  `_news-items/2026-06-29-mcs.html`). It waits for integrity and confidentiality proofs for MCS,
  which aren't run and aren't on seL4's roadmap ("Built on seL4").
- **One file describing the system,** as Microkit's: every partition, its memory and its channels,
  checked before boot.

From Plan 9 and Qubes, the system above. From OpenTitan, the root of trust in the table at the top.
OpenTitan is lowRISC/opentitan, Apache-2.0 (`littlebit.md`, "Security at the hardware level").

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
method carries: logic simulated on a laptop (`hv-sim`), Kani and Verus in CI, fuzzing, and the
honest record of what is and isn't proved, which its carry-forward says "cannot be produced
retroactively". And its lessons, each with where it lands here:

- "It broke on time, not on space": each partition's domain has a fixed share of time from step 1,
  and the delay a partition's turns saw on the board was measured in step 3, in one run. A bound
  on it was not ("Step 3 has begun").
- "A safety invariant does not see liveness": step 3 checks that every domain gets its turn in
  every cycle of the schedule, not only that none breaks isolation.
- "The trusted layer grew larger than the verified one": the size of what is trusted is counted in
  CI from step 0. seL4 counts as one entry in `trusted-base.toml`, and our code that nothing proves
  by its lines, which its entries give and `our_trusted_code_has_the_lines_its_entry_gives`
  (`crates/records`) recounts. Our unproved code is to be kept smaller than our proved code. Step 4
  has the first proof of ours, of the reader of 9P's frames, and since it the file counts three
  things apart. Our code that nothing proves is in its entries. Our code that is proved is listed
  beside them: files that hold functions, each under a contract, and nothing else
  (`a_proved_file_has_no_function_without_a_contract`, `crates/repo`), counted without their lines
  that are for Verus alone, the contracts first among them. And proof is those lines and the files
  that only the prover reads. A contract that says little counts like one that says much: what the
  contracts come to is read in the theorem, not in the count. The file's `[count]` gives the three
  sums; the load refuses it unless each is the sum of what the file lists, and
  `our_proved_code_and_its_proof_have_the_lines_given` (`crates/records`) recounts what it lists
  from the files. What a proof is read against is trusted, so it is counted with the unproved: for
  the reader, the layout and the statement of the theorem (`nine-p-layout`), which a test keeps
  apart from the proof's files (`nine-p-proof-held`). By that count the rule is not kept today: the
  unproved is the larger.
- "Verify per-architecture, per-board, per-component": every claim names its board and
  configuration.
- "Check that revocation actually bites": a probe for each revocation, run, once namespaces change
  while the system runs.
- "QEMU is not the platform": QEMU only until the board arrives; step 2 is the first result that
  counts.

## The proof bar

Three layers:

- **seL4,** proved by its own team. Its proofs are to be an entry in `trusted-base.toml`, naming
  the verified configuration and seL4's version, until we run them ourselves for the configuration
  we build ("Open").
- **Our parts,** in Verus: the 9P servers, the namespace partition and the secrets partition. seL4
  keeps partitions apart; our proofs are for what happens inside one: that a 9P message is parsed
  safely, that a namespace hands out only what the policy allows, that a key never leaves its
  partition. Kani checks what is bounded. Atmosphere's authors report "6K lines of executable code"
  at a "proof-to-code ratio of 3.32:1", in "less than 2.5 person-years", for a whole kernel (Chen
  et al., SOSP '25, mars-research.github.io/doc/2025-sosp-atmo.pdf); the kernel here is seL4's.
- **The system's description,** checked against its policy by a test ("The system").

A step closes when its own code is proved, or when each part of it that isn't is an entry in
`trusted-base.toml`, its size counted in CI against the proved code ("What carries from baleen").

Outside any proof here, each to be an entry in `trusted-base.toml`, or measured:

- the hardware and StarFive's boot ROM;
- the firmware: U-Boot, before the kernel, and OpenSBI, under it for as long as it runs ("The
  board"). What the build tool builds from source has an entry (`board-firmware`); what is in
  the board's flash has none;
- the S7 core, and whatever runs on it ("The board");
- seL4's build for this board, where it differs from the Star64's verified configuration;
- seL4's boot code, its assembly, and its cache and TLB management, which its proofs assume
  correct ("Built on seL4");
- rust-sel4's kernel loader, which runs before seL4, and its capDL initializer, which runs with
  every capability and builds the system, each with our change to it ("Built on seL4", "The
  board", "The steps");
- drivers for devices that write memory directly, on this board ("The board");
- timing channels, which seL4's confidentiality proof leaves out ("Built on seL4");
- the tools: Atmosphere's trusted base lists "The Verus frontend", "The underlying SMT solver
  (Z3)" and "The Rust compiler", and so does this list, with a nightly compiler, beside the C
  compiler that builds seL4. Verus and its solver have had their entry since step 4's proof
  (`verus`).

## Post-quantum readiness

For the computer to be "actually safe" it must hold against an adversary that does not exist yet. A
large quantum computer running Shor's algorithm breaks the public-key cryptography a boot chain and
remote attestation rest on — the signatures that vouch this is the system that was proved, and the fab
verifier's own check of this computer's quote (ECDSA on NIST P-256, `fab-security.md`). Being safe
there means those signatures move to a post-quantum scheme (NIST's ML-DSA or SLH-DSA) and any key
exchange to ML-KEM; the hashes and symmetric keys underneath survive, since Grover's algorithm speeds
up brute force only quadratically, so SHA-256 and a 256-bit key keep enough margin. Which seL4-world
and rust-sel4 signature formats can carry a post-quantum key, and when to migrate, is `unknown`; how
close the adversary is, the observatory tracks (`research.md`, `qram.md`). A key enrolled to last could
be broken within its service life, so it should be chosen with that in mind now; and any confidential
traffic recorded today could be read once the key exchange protecting it falls ("harvest now, decrypt
later").

## CortenForge on it

A partition gets a heap (`alloc`) and a small maths library, not Rust's standard library. Of
CortenForge's 70 library crates (each `src/lib.rs` outside tests and examples, at 35d5ca3b), one
declares `no_std`: `firmware/pbit-fw-core`, "Host-testable core of the D4 physical-pbit firmware",
which uses `libm` for floating point. It was to be the first CortenForge code to run here, in step
4. Jon paused the p-bit work on 2026-12-28, so it is under "later" in the steps below.
`sim-core` depends on `cf-geometry`, `sim-types`, `sim-qhull`, `nalgebra`, `thiserror` and `log`,
with `serde` and `rayon` optional; the thermostat adds `rand` and `rand_chacha`. Whether they build
without the standard library is `unknown` until step 6 measures it.

Partitions build for rust-sel4's `riscv64imac` target, with no floating-point registers, so the
kernel stays in its verified configuration ("Built on seL4") and floating point is done in
software. How much slower that makes CortenForge is `unknown` until step 6 measures it. Turning on
the FPU would leave the verified configuration, and is for Jon to weigh against that measurement.

## The steps

| step | what it shows | checked by | needs |
|---|---|---|---|
| 0 | seL4, built with the verified configuration's options, the fast path off, for QEMU's `virt` platform (`src/plat/qemu-riscv-virt`), boots on QEMU with the U74's CPU (below), and rust-sel4's capDL initializer starts one partition in Rust that prints through QEMU's serial port, with a driver of its own (the kernel has no printing: "Built on seL4") | its output in a QEMU run, kept as a test, in which a floating-point instruction in the partition faults (`step0_boots_and_the_fp_probe_is_stopped`), and the same run on a kernel with the FPU, in which it doesn't (`the_fp_probe_runs_on_a_kernel_with_an_fpu`) | nothing bought; rust-sel4's nightly compiler, seL4's build tools, a RISC-V GCC and QEMU on the Mac |
| 1 | two partitions in two domains, described in capDL, that can't reach each other's memory; the policy check; the counters probed | a QEMU test in CI: boot markers, a probe in which one partition reads the other's memory and is stopped, the policy test, and what each counter read does | step 0 |
| 2 | the board: first seL4's Star64 build, with the options above and no more RAM than the board has, then step 1's system on it, loaded into RAM by its U-Boot | the serial log's boot markers and the probes, as measurement records; how seL4's build for the board differs from the Star64's, listed | the board in hand; its entry in `lab/targets.toml`, or Jon's approval each time ("Rules for the board"); the Debug Probe |
| 3 | time: every domain gets its turn in every cycle of the schedule | a test over the schedule; the worst-case delay, the timer interrupt's path through OpenSBI included, measured on the board | step 2 |
| 4 | 9P between partitions: a server, clients, a namespace per partition fixed in the description | Verus proofs of the 9P parser, Kani on its bounds; probes that a partition can't open what isn't in its namespace | step 3 |
| 5 | the secrets partition, the trusted console, and driver partitions (serial, then Ethernet) | proofs that a key never leaves its partition; probes, among them that no partition's output can forge another's mark on the console; the Ethernet driver's DMA listed as trusted | step 4 |
| 6 | CortenForge's simulation in a partition, in software floating point | `sim-core` built for rust-sel4's `riscv64imac` target with `alloc`; the thermostat's results against its standard build, and the time each takes | step 5 |
| later | `pbit-fw-core` in a partition, moved here from step 4; namespaces that change while the system runs; disposable partitions; Microkit and MCS budgets, more cores (in one kernel, one domain: "Built on seL4"), the FPU and VMs, each when a proved configuration has it; the root of trust on the i9 | — | a newer board, in stock; an i9 free of instrument #1 |

Each step's claims, each with its grade and referent, are in `riscv-computer/steps.toml`. A step is
closed there only when none of its claims is `unknown` and the steps before it are closed
(`a_step_is_closed_only_when_none_of_its_claims_is_unknown`), and each test a claim names exists
(`a_code_referent_names_code_that_exists`). Step 1's claims were written there, `unknown`, before
its code; those its code meets carry their referents as it lands.

The QEMU CPU for steps 0 and 1 is QEMU's bare `rv64i` with the U74's extensions turned on, and the
supervisor and user modes and the MMU, which a bare `rv64i` leaves off:

```
-cpu rv64i,m=true,a=true,f=true,d=true,c=true,s=true,u=true,zba=true,zbb=true,zicsr=true,\
zifencei=true,zicntr=true,zihpm=true,sv39=true,sv48=false,sv57=false,svade=true,mmu=true,pmp=true
```

The line first written here had no `s`, `u`, `mmu` or `pmp`. On it QEMU 11.1.3 printed nothing at
all; with `s` and `u`, OpenSBI booted, but QEMU ignored seL4's page tables, and seL4's first
instruction fetch at one of its mapped addresses faulted; `pmp` gives OpenSBI physical memory
protection, of which it reports 16 regions (2026-12-02). The step 0 test builds the kernel for this
line and boots on it, and `the_riscv_computer_spec_names_the_cpu_its_qemu_test_runs` (`crates/repo`)
holds the line here to the one it runs.

`svade` was added on 2026-12-25, after the board's first load ("Step 2 has begun", below). With it,
the CPU faults on a page whose accessed bit is clear, or on a write to one whose dirty bit is.
Without it, steps 0 and 1 had passed on loader page tables that left both clear.

QEMU 11.1.3's device tree for it lists `rv64imafdc` with `zba` and `zbb`, Sv39, and no `h`, `v`,
`sstc` or `zicbom`. Its default `rv64` CPU lists `h`, `sstc` and `zicbom` and offers Sv57, so a
system tested on it could use what the board lacks (both dumped 2026-12-02). That the board's cores
have everything this CPU lists is `unknown` until step 2.

**Step 0 runs** (`riscv-computer/`, its `README.md`): `cargo xtask test` builds seL4 and rust-sel4
from source at the commits read here, the partition and the system's description, boots them on QEMU
and checks what the partition prints. It is `tested` on the Mac by
`step0_boots_and_the_fp_probe_is_stopped`, with QEMU 11.1.3 and GCC 16.2.0 (2026-12-02). Its host
tests run in the Quality Gate, and from step 1 its QEMU tests do too, on Ubuntu 24.04, with GCC,
binutils, dtc and QEMU at the README's versions, built there from their sources (`qemu-in-ci`).
What building it found:

- **seL4 is built with GCC.** With the fast path off, Clang 23.1.7 stops: `fastpath_call` and
  `fastpath_reply_recv` are declared `static inline` (`include/arch/riscv/arch/fastpath/fastpath.h`)
  and defined in `src/fastpath/fastpath.c`, which is compiled whatever the option says
  (`src/config.cmake`), and with nothing calling them, `-Werror,-Wunused-function` refuses them.
  Which GCC version seL4's verification used is `unknown`.
- **QEMU starts the image through a jump of ours.** QEMU's `-kernel` hands OpenSBI the lowest
  address an ELF loads at, not its entry point (`hw/riscv/boot.c`, QEMU v11.1.3), and rust-sel4's
  loader image starts with its header, not code. So QEMU loads the image with `-device loader` and
  starts a 24-byte jump to its entry (`jump_stub`, `riscv-computer/xtask`). On the board, U-Boot is
  to start the image.
- **The system's description is ours, in Rust** (`riscv-computer/system`): one address space, the
  probe's and the fault handler's threads, and one capability each, to one endpoint, which the probe
  can only send to and the handler only receive from. Its rules are its tests.
- **"Uncached" changes nothing on RISC-V seL4.** The description marks the serial port's page
  uncached, and rust-sel4's initializer gives seL4 the same attributes, 0, for cached and uncached
  (`crates/sel4-capdl-initializer/types/src/when_sel4.rs`); seL4 writes no cache bit into a page's
  entry (`makeUserPTE`, `src/arch/riscv/kernel/vspace.c`). Whether a device's page is cached is up
  to the chip: on QEMU every line reached the port, and on the board it is `unknown`.

By "The proof bar", a step closes "when its own code is proved, or when each part of it that isn't
is an entry in `trusted-base.toml`, its size counted in CI against the proved code". None of step
0's own code is proved, and each part of it is an entry, with its lines, which CI recounts: the
partition, its driver and what its threads start with (`riscv-computer-partition`), the system's
description (`riscv-computer-description`), and the build tool (`riscv-computer-build`). Nothing of
ours was proved for them to count against until step 4.
`every_rust_file_of_project_7_is_in_the_trusted_base` (`crates/repo`) holds each Rust file in
`riscv-computer/` but its tests to an entry, or to the file's list of proved code and its proof,
and each of a crate its manifests name outside it. So step 0
closes, and `riscv-computer/steps.toml` has it closed, with none of its claims `unknown`. Of what
"The proof bar" puts outside any proof, what step 0 uses is an entry too: seL4 as
built here (`sel4`), the tools its build runs (`sel4-build`), rust-sel4 (`rust-sel4`), QEMU and its
OpenSBI, which stand in for the board and its firmware (`qemu`), and the compilers (`riscv-gcc`,
and `rustc` with the nightly and the libraries it links in). Beyond that list, so are libclang,
which rust-sel4's build loads to read seL4's C headers (`libclang`), the crates it builds with
that are neither ours nor rust-sel4's (`riscv-computer-crates`), and the computers it is built and
tested on, with what fetches and installs its tools and sources (`riscv-computer-host`).

**Step 2 has begun.** seL4 and step 0's system boot on the board, and step 1's runs there: with one
probe not stopped on the firmware the board arrived with, and with all stopped under newer firmware
loaded into RAM. Seven things are done:

- **The board starts, on the firmware it arrived with** (`measured`,
  `lab/records/2026-12-25-vf2-arrival-firmware.toml`): U-Boot 2021.10, built 2023-02-12,
  and OpenSBI v1.2, from its QSPI flash. OpenSBI's boot hart is 1, the hart seL4's port starts at, its timer runs at 4
  MHz, as seL4's platform has it, and it lists 0x40000000 to 0x4007ffff with no access, inside the 2
  MiB seL4's Star64 platform leaves the firmware (0x40000000 to 0x401fffff,
  `src/plat/star64/overlay-star64.dts`).
- **The kernel for the board builds** (`tested`,
  `the_board_s_kernel_is_sel4_s_star64_build_but_for_the_fast_path`): the build tool builds seL4
  with step 0's options for the `star64` platform. This is the list of how it differs from seL4's own
  build for the Star64 (`configs/RISCV64_star64_verified.cmake`), over their whole generated
  configurations: the fast path, off here and on there. The RAM it names is 0x40200000 to 0xc010ffff
  and 0xc0200000 to 0x13fffffff; the 960 KiB between is `e24@c0000000`'s in the Star64's device tree.
  Whether that tree fits the VisionFive 2 in all seL4 reads from it is `unknown`. The board's U-Boot
  has a tree of its own, read out of its memory (`lab/log/2026-12-25.jsonl`, entry 33): the two put
  the serial port, the interrupt controller and the timer at the same addresses, and the serial
  port's registers 4 bytes apart.
- **Both steps' systems build for the board** (`tested`,
  `each_system_is_built_for_the_board_as_an_image_u_boot_can_place`): `cargo xtask board` makes an
  image for `bootm`. It took a second way for the partition's driver to reach the port's registers,
  32 bits at a time and 4 bytes apart; a case in the policy check's reader ("The system"); and one
  more change to rust-sel4's loader, whose list of platforms had no Star64 (`board-loader`). The
  U-Boot the board arrived with is linked at 0x40200000, where this kernel goes too, but has moved
  itself to 0xfff45000 by the time it prompts (`relocaddr`, the same log's entry 32), so `bootm` can
  put the image just past the kernel's place, and the loader can copy the kernel into it. On QEMU,
  which has no such board, the image built for QEMU boots from the bytes such an image holds
  (`image-flat-boots`). Step 1's description for the board has the two pages of a's that b reaches
  for elsewhere, in RAM the board has: the IPC buffer at 0x60000000, in the gigabyte the kernel's
  image is in there, and the lowest page of a's stack at 0x80000000, in the next. a's marks and b's
  reads are 32 bits wide, at byte 28 of each page, where the board's port has its scratch register
  (`board-places`).
- **Step 0 runs on the board** (`measured`, `lab/records/2026-12-25-vf2-step0-boots.toml`): loaded
  into RAM over the serial line by the board's own U-Boot, with Jon's approval and nothing written to
  its flash, it printed the three lines it prints on QEMU, through the board's serial port, the last
  saying that the floating-point probe was stopped by an illegal instruction at its address. It was
  loaded once.
- **Step 1 runs on the board, and one of its probes is not stopped there** (`measured`,
  `lab/records/2026-12-25-vf2-step1-on-the-board.toml`): loaded as step 0 was, once on the debug
  kernel and once on the verified one. On the debug kernel both partitions said they were up, and
  the kernel reported each of b's five reads of a's pages as a fault and 31 of its 32 counter reads
  as illegal instructions, each at its own counter's read. That last was checked by hand against
  the partition's program, as the test does on QEMU ("The system"): `board-check` refused the
  recording before its own check of it. The remaining read, `time`, returned: b printed a count,
  and a higher one when it read again, as it did on QEMU before the loader cleared `scounteren`
  ("The system"). `cargo xtask board-check` refuses that recording. On the verified kernel a said
  it was up and nothing else came before the recording ended, which is all that kernel's run
  shows: not that b ran. Before it started the initializer, the
  debug kernel printed `Kernel init: Too many untyped regions for boot info` 28 times; what it
  left out, and whether a later step needs it, is `unknown`.

  So on this board, on the firmware it arrived with, a partition can read a clock: seen in that one
  load, on the debug kernel. OpenSBI answers a read of `time` that traps to it. At v1.2, the version
  the board's firmware says it is, it does so with the comment "we don't check CSR permissions"
  (`lib/sbi/sbi_emulate_csr.c`, riscv-software-src/opensbi at 6b5188ca). At v1.8.1, the version QEMU
  11.1.3 says it runs, the same case first asks whether the caller is allowed the counter (the same
  file at 74434f25; both read 2026-12-25). The source the board's firmware was built from was not
  read, so that this is why is `unknown`. Firmware that refuses the read would be a change to the
  board's firmware, and loading any is Jon's to approve ("Loading code is flashing"). Jon,
  2026-12-25: "we can write newer firmware on the board or whatever will help us".
- **Newer firmware, built from source and loaded into RAM, stops that read** (`measured`,
  `lab/records/2026-12-25-vf2-newer-firmware.toml`): OpenSBI v1.8.1 and U-Boot v2026.10
  (riscv-software-src/opensbi at 74434f25, u-boot/u-boot at 55084065). With both boot switches at
  H, the chip's boot ROM takes U-Boot's first stage over the serial line, and that takes the rest
  (`doc/board/starfive/jh7110_common.rst`, at 55084065). Each load had Jon's approval. The flash
  was not written, and still holds the firmware the board arrived with. OpenSBI started on hart 1,
  and U-Boot reached its prompt and took step 1's debug image by the commands used before. The
  kernel reported each of b's 32 counter reads as an illegal instruction, `time`'s among them, and
  `cargo xtask board-check` accepts the recording. That is one load, on the debug kernel; the
  verified kernel was not loaded under this firmware.

  The first try went quiet once the boot ROM had the first stage. LLVM's linker had put a section
  after the end of the first stage's image, where it looks for its device tree
  (`_image_binary_end`, which its linker script puts at `_end`; `lib/fdtdec.c`, at 55084065), so
  the tree was 568 bytes further on. Linked by GNU ld from the same objects, with the tree there,
  it ran (the same record). That the tree's place is why the first was quiet was not isolated:
  the whole link differed. That firmware was built by hand on the Mac
  (`riscv-computer/README.md`, "Step 2, begun"), and its files carry the time it was built.
  Every stage after the boot ROM came from those two source trees; whether either tree holds a
  binary that its build links in was not checked.
- **The build tool builds firmware from those two trees, to recorded bytes** (`tested`,
  `the_boards_firmware_builds_to_the_recorded_bytes`): `cargo xtask firmware` fetches the two trees
  at those commits, makes one change of ours to a script of OpenSBI's build (below), and builds them
  with the GCC that builds seL4 and one linker, GNU ld of binutils 2.47 for `riscv64-linux-gnu`. It
  builds that linker from the archive the Quality Gate builds its own from, checked against its
  sha256. So nothing of LLVM's compiles or links the firmware's own code. The linker itself, and the
  programs U-Boot's build makes to put its files together, are compiled by the C compiler of the
  computer that builds, which on the Mac is Apple's clang (`trusted-base.toml`, `board-firmware`).
  The time U-Boot's build stamps is fixed, at its commit's; OpenSBI's, as it is built here, reads no
  time (its `Makefile`, under `BUILD_INFO`). The build has four checks, each a tested function: that
  the first stage's device tree starts where the first stage looks for it
  (`the_first_stage_s_device_tree_is_to_start_at_its_end_symbol`, which refuses the 568 bytes
  above); that U-Boot's configuration kept the two options the build changes
  (`an_option_is_at_its_value_or_off_in_u_boot_s_configuration`); and that the first stage holds the
  image that tree was checked in, and the second stage the OpenSBI built
  (`the_second_stage_is_to_hold_the_opensbi_built_whole`). Last, the command refuses two files that
  are not the bytes it records (`the_firmware_s_files_are_held_to_the_recorded_bytes`,
  `xtask/src/firmware.rs`). That the build calls those five, and what it builds from and with, is
  its code's, read and not tested (`trusted`, `riscv-computer-build`); the test that builds compares
  the two files with the recorded bytes itself, and reads the script of OpenSBI's it built from for
  our change. It passes on the Mac, from an empty output folder too (2026-12-26), with GNU make
  4.4.1 built from GNU's source for it, the Mac having none at 4 or later; and on Linux in the
  Quality Gate (run 51833630064; `qemu-in-ci`).

  The change to OpenSBI is to `scripts/carray.sh`, which writes its tables: of the drivers it tries
  on a device tree, of the SBI extensions it answers, and of the boards it has code for. It writes
  each with an awk loop over an array, in whatever order that awk walks one. On the Mac, awk
  20200816 was seen to give the second entry to the last and then the first, for lists of 2 to 17,
  the longest here; no test holds that. The first build of this firmware on the gate made the Mac's
  first stage and another second stage (run 51817535248), and a list of the second stage part by
  part (`the_second_stage_s_parts_are_listed_each_with_its_hash`) showed OpenSBI alone to differ, at
  the same length (run 51822759708). With the two loops that write a table changed to count through
  the list (`opensbi_s_tables_are_written_in_the_order_its_makefile_lists_them`), the Mac builds the
  second stage the gate had built, byte for byte, and the gate builds it still (run 51833630064);
  those are the bytes now recorded.

  The two files the Mac built before that change started the board from RAM, in one load
  (`measured`, `lab/records/2026-12-25-vf2-build-tool-firmware.toml`): the first stage, OpenSBI
  v1.8.1 on hart 1, and U-Boot to its prompt, with Jon's approval and the flash not written. Step
  1's debug image, loaded under them once, ran as it did under the hand-built firmware: the kernel
  reported each of b's 32 counter reads as an illegal instruction, `time`'s among them, and
  `board-check` accepts the recording, each thread stopped at its own counter's read. The verified
  kernel was not loaded under them.

  The two files the build tool builds now, the recorded bytes, started the board from RAM too, in
  one load (`measured`, `lab/records/2026-12-26-vf2-recorded-firmware.toml`), with Jon's approval
  and the flash not written. OpenSBI lists `time` first among its SBI extensions there, where the
  build before listed it last. That is the table's order: `time` is the first extension its makefile
  lists (`lib/sbi/objects.mk`), and it prints them in the order it took them from the table
  (`lib/sbi/sbi_ecall.c`, at 74434f25). Step 1's debug image, loaded under them once, ran with each
  of b's 32 counter reads stopped, and `board-check` accepts the recording. OpenSBI started on hart
  2 in this load, and on hart 1 in the two loads before it in which firmware from source got as far
  as OpenSBI. The loader started on hart 2 and printed that it started hart 1, neither of which it
  had done in the six loads of a system before (lab log entries 35, 36, 40, 41, 44 and 46); 887 of
  the 891 lines of the load before are here, in order. `unknown`: whether the tables' order or
  chance moved the boot hart, in one load against two, and whether the order changes anything else
  here. The verified kernel was not loaded under them.

**Step 0's first load**, before the one that booted, went quiet: the loader ran and printed
`Entering kernel`, and nothing came in the 15 s after. QEMU's build went quiet at the same line once
its CPU was made to fault on a clear accessed or dirty bit, and the build tool was changed to set both
in the loader's page tables ("The board"). The image that booted differs from the first in those bits
of 1,022 entries, and in its header's checksums, and in nothing else
(`lab/records/2026-12-25-vf2-step0-boots.toml`). Had it gone
quiet too, `cargo xtask board-debug` makes the same system on the kernel that prints.

The commands, and where each part goes in memory, are in `riscv-computer/README.md` ("Step 2,
begun"). What is `unknown`: whether either system, or the firmware from source, starts every time;
what step 1 does on the verified kernel under firmware from source, the hand-built or the build
tool's; what b's reads do on the verified kernel on the board, where nothing prints them; why
`time`'s read returns on the firmware the board arrived with, and what that firmware leaves in
`scounteren`; what the debug kernel's 28 lines left out; and whether the board's cores have all that
QEMU's CPU lists (`board-cpu`).

**Step 3 has begun.** Its system is three partitions from one program (`riscv-computer/step3`),
each in a domain of its own. Partition a, the timekeeper, holds the serial port and a clock. b and
c hold no device, and each counts, for as long as it runs, in a page of its own that a maps to
read (`three-partitions`). The schedule runs a's domain for 5 of the kernel's ticks, then b's for
3, then c's for 2: 10 ms, 6 ms and 4 ms at the 2 ms tick the kernels here are built with, a round
of 20 ms. The three lengths differ, so that a measure of one can't pass for another's.

- **The test over the schedule** (`tested`, `schedule-held`). Step 3's policy says, for each
  partition's label, how many ticks its domain is to run in a round, at the least, and how many it
  is to wait between two turns, at the most: a 5 and 5, b 3 and 7, c 2 and 8. The policy check
  holds the description's schedule to that, read as seL4 runs it, round after round
  (`schedule-shares`), and refuses one a tick short for any of them, or with a wait a tick long.
  It reads the description. A kernel keeping the schedule is what a run shows.
- **A run measures the schedule from inside a partition** (`riscv-computer/turns`, `measure`).
  a's thread reads its clock over and over, and prints nothing while it does. Two readings a
  millisecond or more apart are a wait: the end of one of its turns and the start of the next. For
  each turn it keeps how long the turn ran, how long the wait after it was, the longest it went
  between two readings inside the turn, and how far b's count and c's rose by the next turn; and it
  counts every gap between two readings inside a turn by its size, in powers of two. After its
  turns, 50 on QEMU and 3,000 on the board, it prints them. The build tool reads the report
  (`report-read`) and holds each turn to the schedule of the description the image was built
  from, by the tick in the kernel's own configuration (`held-from-build`, `run-held`): b's count
  rose and c's, so all three domains ran in that round; the turn ran, and the wait lasted, within
  half a tick of the schedule's ticks, nearer it than any schedule a tick off; and b's count rose
  over c's nearer 3 to 2 than a turn of either's a tick off would have it.
- **On QEMU it holds** (`tested`, `turns-on-qemu`, `turns-on-qemu-debug`). On the verified
  kernel, on the Mac (2026-12-27), in 50 rounds a ran 10.000298 to 10.000456 ms a turn and waited
  10.002522 to 10.002922 ms, and b's count rose 1.4999 to 1.5002 times c's. The longest a went
  between two readings inside a turn was 814 ns, and 200 of those gaps were of 512 ns or more:
  four a turn, as many as the kernel's ticks that fall inside a turn of five. QEMU's time in these
  runs is its count of instructions run, a nanosecond each, and its clock reads that time
  (`-icount shift=0 -rtc clock=vm`): four runs printed the same lines. So they show the kernel
  keeping its schedule, and nothing of how long a real machine takes.
- **Two things it measured that nothing here explains.** A round took 20.003106 ms on average,
  3.1 µs over the schedule's. seL4 sets each next tick 2 ms from the time it reads as it handles
  the last (`resetTimer`, `src/arch/riscv/machine/hardware.c`, read); whether that is the 3.1 µs
  was not isolated, and is `unknown`. And without those two options the timekeeper measured its
  turns of five ticks at 11.9 to 15.2 ms, in four runs, where the schedule's is 10 ms; with
  QEMU's clock on QEMU's own time but that time not its count of instructions, 12.2 to 15.2 ms,
  in two runs. Why is `unknown`. The test refuses such a run.
- **On the board it ran once** (`measured`,
  `lab/records/2026-12-27-vf2-step3-turns-on-the-board.toml`, lab log 80 to 82;
  `turns-on-board`). There the clock is channel 0 of the chip's timer, 24 MHz, which a sets and
  starts, so a maps the timer's first page, with all four channels' registers, to write too,
  under a policy of the board's own (`board-built`, `board-description`). With the image in the
  board's RAM, under the firmware built from source, `cargo xtask board-turns` started it as
  `board-guard` starts the pump guard's, and held the report as above, and the time the
  measuring took by the timer to the time between its two lines by the Mac's clock
  (`board-run-tool` is that tool against a stand-in for the board, where it sends nothing after
  the start). On the verified kernel, in 3,000 rounds, a minute: b's count rose and c's in every
  round; a ran 10.000292 to 10.000750 ms a turn and waited 10.004792 to 10.005125 ms; b's count
  rose 1.4999 to 1.5002 times c's; and the measuring took 60.027 s by the timer, and its two
  lines came 60.032 s apart by the Mac's clock, which is not quite the same interval. That is
  one run, on one kernel: the debug kernel's image is built for the board and has not run
  there. A second reader checked the record and the log against the recordings and the source:
  no figure was wrong, and where the record said as seen what only the program's source says,
  it now says which (lab log 83).
- **The delay it measured there** (`measured`, the same record; `worst-delay`). Of the 82,448,357
  gaps between two of a's readings inside its turns, all but 12,022 were of 8 to 15 of the
  timer's ticks, under 0.667 µs. The longest was 52 ticks, 2.167 µs, and in every one of the
  3,000 turns the longest was 49 to 52 ticks. 12,001 gaps were of 32 ticks or more, 1.333 µs:
  one more than four a turn, and four of the kernel's ticks fall inside a turn of five (the
  schedule, and seL4's `timerTick`). The count fits one such gap for each tick the kernel takes
  inside a's turn, the timer interrupt's path through OpenSBI and seL4 and back; nothing in the
  run says which gap is which. From the schedule's 10 ms, the furthest a turn of a's was is
  0.75 µs over, and the furthest a wait 5.125 µs over, each with its edges where the measure
  takes them, up to one gap between readings from the true ones; a round, which that doesn't
  touch, took 20.005501 ms on average, 5.5 µs over the schedule's. These are the largest of one
  run of a minute in which, by the description and the program, no device a partition holds
  interrupts and no partition calls the kernel. They are no bound, and what the delay is under
  either is `unknown` (`delay-bound`). So are why a round runs 5.5 µs over (on QEMU, 3.1), what
  the one gap over four a turn was, and what the 21 gaps of 16 to 31 ticks were.
- **Every build of a QEMU image differs in 32 bytes.** seL4's build, which the build tool runs
  each time, has QEMU dump its device tree (`src/plat/qemu-riscv-virt/config.cmake`), the dump
  carries a random `rng-seed`, and the image holds the tree: two builds of step 0's image from
  one source differed in those 32 bytes and no other (2026-12-27). So a QEMU image's hash doesn't say whether a change reached
  it. Each system's description and its partition's program do, and the board's images, built
  from seL4's own tree for the Star64. Rebuilt with step 3's change, the board's images of step
  1, the pump guard, its Takeover and the Takeover's control are the bytes the lab's records hold
  from their runs on the board (`lab/records/`, 2026-12-25 and 2026-12-26), and every description
  and program built before the change came out the same bytes after it. A comment can change
  them: lines of comment added to the two clock drivers' files, which moved the code below them,
  changed the pump guard's images and step 3's, and with the comments kept to the lines they
  replaced the images were the recorded bytes again (2026-12-27). What in an image holds a
  line's place was not looked for.

What a run doesn't show: b's and c's own turns and waits, which no clock of theirs measures (a
count is how often a loop came round, and no time); what ran in a wait beyond the two counts; and
a turn's length to better than the gap between two of a's readings. A stall inside a turn of a millisecond or more would be taken for a wait in which no
count rose, and the run refused.

Step 3's own code is in the trusted base, as step 0's is: the partitions and the measure
(`riscv-computer-partition`), the description and its check (`riscv-computer-description`), and
the build tool (`riscv-computer-build`). None of it is proved.

**Step 4 has begun.** Its first piece is 9P's messages as bytes (`firmware/ninep`), a crate
with no allocation, no `unsafe` and no dependency (`nine-p-alone`). It reads a 9P2000 message
from a frame and writes one into a buffer, for the partitions whose services are to be 9P
servers. No reader of plain 9P2000 in Rust that needs no allocation was found under a licence
this repo can take (`prior-art.md`; "What was searched"), so this one is ours, written from Plan
9's manual and its C. Its second piece is three partitions that speak it to each other, a
console and two clients, on QEMU and on the board; it is below, after the first. Its third
is each client's namespace, moved from the console's program into the description, on QEMU
and, twice, on the board; it is in the bullets of the second. Its fourth is a proof, with Verus,
of the first piece's reader; it is in the bullets of the first, and the last of the three images
that ran on the board has it.

- **What is read as a message** (`tested`). The format is the Plan 9 manual's, section 5: a
  frame is `size[4] type[1] tag[2]` and then its type's fields. A frame is read only when its
  size field is its length and its fields are all of it (`nine-p-frame-exact`, `nine-p-counts`),
  its type is one of 9P2000's twenty-seven (`nine-p-kinds`), and a walk has sixteen names at the
  most, or its reply sixteen qids (`nine-p-sixteen`). That is narrower than Plan 9's own reader,
  which takes a buffer with more after the message (`convM2S.c`, read): here whatever carries
  the frames is to cut them by the size field (`nine-p-size`). A message is written only into
  room for it (`nine-p-room`), and nothing too long for its count is written
  (`nine-p-too-long`). A walk's names and its reply's qids are packed, and come out, one by one
  (`nine-p-walks`). A file's stat, which a stat's reply and a directory's data carry, has a
  reader and a writer of its own (`nine-p-stats`, `nine-p-stat-exact`). A string is any bytes
  to the reader. Whether it is text, UTF-8 with no NUL, is a check of its own, for a server to
  make of the names it acts on (`nine-p-text`).
- **The tests' frames are Plan 9's own bytes** (`tested`, `nine-p-frames`, `nine-p-plan-9`).
  Thirty frames, one of each kind and three more walks, are read as their fields and written
  back as their bytes. A test builds Plan 9's own converters (plan9foundation/plan9 at
  ed1a9c21, each file held to its git id there) around a driver of ours
  (`firmware/ninep/plan9/driver.c`), and holds those frames, and two stats, to what Plan 9
  writes for the driver's fields. It fetches Plan 9's files and needs a C compiler, so
  `cargo test` leaves it out, and the Quality Gate runs it in a step of its own. The fields are
  written twice, in C for Plan 9 and in Rust for the tests, and only the bytes compare the two.
- **Kani, to a bound** (`checked`, the thirteen claims named `nine-p-…-bound`). Any frame of 40
  bytes or fewer, whatever is in it, is read or refused without a panic, and one that is read is
  written back at its length. A walk of 36 bytes or fewer that is read gives the names it says it
  has, one by one, and a reply to a walk of 232 or fewer its qids. Any message but a walk and its
  reply, with strings of four bytes or fewer; a walk of three names or fewer, each of two bytes or
  fewer; a walk's reply of three qids or fewer; and a stat with strings of two bytes or fewer: each
  is written into any room for it, refused any less, and read back as what was written. Any 64 bytes
  or fewer are read as a stat or refused, and any nine as a size field. The thirteen harnesses took
  264 s in each of two runs on an arm64 Mac, and the crate's twenty-three, with the ten of the
  second piece below, 633 s in one, which read 6.8 GB of memory at the most (2026-12-27). On the
  gate's runner the step that runs the twenty-three took 25 min 13 s in one run and 21 min 22 s in
  another (2026-12-28); the memory it read there is not measured. With the reader as Verus proves it
  (below) the twenty-three took 829 s and 809 s in two runs on that Mac, which read 7.1 GB and 7.9
  GB (2026-12-28), and the step 25 min 28 s on the runner in one run. As a review left the server
  and the page, they took 987 s of Kani's own time, in four runs two or three at once (2026-12-28);
  the step has not run with those.
- **What those bounds leave.** Longer frames, strings, walks and stats; of those the proof,
  next, has the reading of a frame of any length. Whether a frame that is
  read is written back as the same bytes: only the tests' thirty frames show it. And the
  harnesses that know their frame's type read it by the reader's own three steps with the type
  given, not through its entry: down the entry Kani took 21 s over a frame whose type the
  harness had set, and 1 s this way (each measured once; `read_as`, in the crate). Only the
  harness of any frame goes through the entry.
- **The reader of a frame is proved** (`proven`, `nine-p-proved`). Verus, at release
  0.2026.07.12.0b42f4c, ends "125 verified, 0 errors" over the crate. That is its count of what it
  checked, and not all of it bears on the reader: thirty constants and six derived `clone`s are in
  it, by its own report (2026-12-28). What bears is in two places. In
  `firmware/ninep/src/reader.rs`, which is the reader and nothing else, each function carries a
  contract and returns what the contract says, for a frame of any length: `read`, `size`, and the
  cursor and the readers of fields under them. `Message::read` carries none: it is one call of
  `read`. A contract is attributes that only Verus sees, so the compilers that build the crate are
  given the same functions, and the crate still depends on nothing. What the contracts are written
  in, and the lemmas, are two files that only Verus is given (`spec.rs`, `lemmas.rs`). And in
  `firmware/ninep/src/layout.rs` there is a layout written out forwards from the manual, with no
  word of the reader in it, and the theorem that what the contract on `read` says is that layout and
  nothing else: `read` gives a tag and a message exactly when the message can be written, the frame
  is no longer than a size field can say, and the frame is that message's with that tag
  (`a_frame_is_read_as_the_message_it_is`). So every other frame is refused, with which refusal the
  proof does not say; no two messages have one frame, and no two lists of names the same bytes
  (`a_frame_is_one_message_s`, `names_are_one_list`); and the size that `size` reads at a frame's
  start is the frame's length (`the_size_at_a_frame_s_start_is_its_length`). It took 10 s on an
  arm64 Mac, and the gate's step 28 s on its runner with fetching Verus, in one run (2026-12-28).
- **What holds the proof in the gate** (`tested`, `nine-p-proof-held`). The Quality Gate runs Verus
  in a step that fails on any other last line, so on a contract or a lemma taken away. A contract or
  a theorem made to say less it would pass, and so would one that Verus was told to take unproved.
  So a test holds the crate to have, word for word, the function that is proved, `size` with its
  contract, the one call of the proved function that `Message::read` is, the theorem and its
  corollary, each in the file it is counted in; to name what Verus alone sets in two forms and no
  other, each followed by one of a list, so that Verus is shown no code the other compilers are not
  given; to have nothing on a list of what tells Verus to take a thing unproved; and holds the step
  to read the crate under the edition Cargo builds it under. The lists are lists: that Verus has no
  other way is not shown. The same test keeps what is trusted apart from what is proof: the layout's
  file is the layout's entry and no proof's, and what the theorem and the contract on `read` are
  read against is defined there, with no use of a function that a proof's file defines. Another test
  holds a file listed as proved code to hold functions, each under a contract, a struct and its
  `impl`, and nothing else; to be declared under no attribute, and its proof's files for Verus
  alone; and all of them to be in the crate the gate runs Verus over (`tested`,
  `nine-p-reader-file`). What a contract says it does not hold.
- **What the proof rests on, and leaves.** That the layout written there is the manual's is
  `trusted` (`nine-p-layout`): nothing holds it to the manual but reading the two, and so with what
  a contract takes a message to be. It was read against the manual twice, the second time by a
  script that compares each type's number, the order of its fields and the kind of each with the
  manual's list, its pages and `fcall.h` (2026-12-28). The script is not in the repo, so nothing
  runs that reading again. On the tests' thirty frames it is Plan 9's own bytes, since the reader
  reads those as the tests say (`nine-p-frames`, `nine-p-plan-9`). A message there is one by its
  layout alone: its strings are any bytes, and nothing of a session is in it, such as a version's
  text, a tag in use, a fid, or the size agreed. Verus and the solver it brings are `trusted`
  (`nine-p-prover`), and with them that a `usize` is 32 bits or 64, and that the reader means to the
  compiler that builds it what it meant to the one Verus read it with. In the proof a walk's names
  are their count and their bytes, which are that many strings and nothing more; the qids of a
  walk's reply are their count and thirteen bytes for each; and a stat is its bytes. So what the
  iterators over the names and the qids give, and the reader of a stat, are not in it: Kani has
  those to its bounds. Nor is the writer, the server's side of a channel, the page, or the console.
  The reader's code was changed to be proved after the first two runs on the board (the record of
  each names its commit), and the console, the server and the channel's caller after it. The third
  run is of the program with all of that (`reviewed-on-board`).

The second piece is a console and two clients, each a partition, on QEMU and, three times, on the
board. The console is the first of the plan's services that are 9P servers, and the start of
step 5's trusted console; the clients are there to show it.

- **Three partitions, and four pages between them** (`tested`, `step4-partitions`,
  `step4-policy`). The system is three partitions from one program (`riscv-computer/step4`),
  each its own address space and scheduler domain with one thread, in a schedule of a tick
  each. The console alone maps a device, the serial port. Each client, b and c, shares two
  pages with the console and nothing with the other client: its own page, which it writes and
  the console reads, and the console's page for it, the other way round. By the policy, with
  the console's allowances taken away, what a client does changes its own page and nothing
  else: the console is the one way from one client to the other. A description in which a
  client maps a page of the other's channel, or the port, is refused. The description and its
  policy are the same on QEMU and on the board.
- **A frame through a page** (`tested`, the claims named `page-…`; `checked` by Kani, those named
  `page-…-bound`). A page carries one frame, as the pump guard's page carries its status: a count,
  the frame's length, the frame. The writer makes the count odd, writes, and makes it even; a reader
  takes a frame only when the count is even, new, and the same after its reading. A frame sent is
  taken as it was sent, a write cut at any point is not taken, and a reader at any pace against a
  writer gets a whole frame or none. Kani checks the same from a page holding anything, on a page of
  four words, for a frame of eight bytes and then one of five. The pages are polled: each end looks
  when its turn in the schedule comes, and no partition holds a notification (`exchange-notified`,
  `unknown`). A channel carries one request at a time: a call that stops waiting is answered and
  passed over before the next is sent (`channel-late`).
- **A server's side of a channel** (`tested`, the claims named `serve-…` that have a test;
  `checked`, those named `serve-…-bound`). `firmware/ninep`'s `serve` answers one client's requests
  by the manual's section 5: version, attach, flush, walk, open, read, write, clunk, remove and
  stat. What the channel shows is a list of files fixed when the session is made, a root and the
  files in it. A name not on the list is not found (`serve-walk`), and nothing is created, removed
  or changed (`serve-stat`, `serve-clunk`). A frame that is no message is answered with an error
  under its tag (`serve-no-message`), and no reply is longer than the size agreed (`serve-size`).
  Kani checks, to a bound, the answer to a message the session has read. Any message of each type,
  with strings of eight and of two bytes or fewer, sent to a session with fids at the root and at
  two files, one of them longer than the size agreed, is answered without a panic, with one message
  under its tag, no longer than the size agreed, and leaves no two fids the same. A request that
  names a fid is tried about six: the session's four and two it does not hold. A walk, of three
  short names, is tried from any fid to any. Kani checks apart what answers a frame that is no
  message. It does not check a frame read and answered in one, nor a request about any fid: given
  any frame of 24 bytes or fewer to read and answer, it was stopped after ten minutes, and the one
  harness that passed about any fid was in a run that took 17 GB of memory (`serve-whole-frame`,
  `unknown`). So what joins the reading to the answering is held by the tests.
- **The console** (`tested`, the claims named `console-…`). `firmware/console` holds the port and
  serves it as `cons`, a file that is written and not read. Each line a client writes goes out
  whole, after the mark of the channel it came by, a letter, a bar and a space; a byte that is no
  printing ASCII character goes out as `?`, and a line of more than 76 characters is broken into
  marked lines (`console-own-lines`). So on a terminal of 80 columns or more no row begins with what
  a client wrote, and none passes for another's line or the console's (`console-rows`). On a
  narrower one a client can make a row that does, since the terminal wraps a line with no mark.
  Until 2026-12-28 lines were broken at 100 characters, and a reader of the code showed it done at
  80 columns. A line with no end is kept until the client lets `cons` go (`console-ended`), and one
  request puts out no more than 20,402 bytes (`console-put-most`). What a channel shows is not in
  the console's program: it reads its channels' views from one word it is told, a mark and a set of
  its files for each, and refuses a word that is none (`console-views`, `console-shows`). On the
  host, every word the console writes to one client's page is the same whatever the other client
  does, with the scratch its answers are written in one for both (`console-same`). When an answer
  comes is not compared.
- **A namespace for each client, in the description** (`tested`, `namespace-described`,
  `namespace-policy`, `namespace-read`, `namespace-fixed`). A client's namespace is what it can
  name: the channel its partition maps, and the files the console shows on that channel. Both are
  the description's. It tells the console's thread, in one register, the word of its channels'
  views: b's shows `cons` and `hello`, c's `cons` alone. It tells each client's thread its letter.
  The policy names a namespace for each client, its two pages, its mark and its files, and the check
  holds the description to it by the page tables: the pages the console maps where its program finds
  a channel's are to be that namespace's, the files the word shows there the namespace's, and the
  client that maps those pages the one told that letter. A description that says another file,
  another letter or other pages is refused. To show that the views are the description's and not the
  program's there is a control, `step4-turned`: the same program, under a description and a policy
  that give the two channels each other's files. On QEMU its c names `cons` and `hello` and reads
  `hello`, and its b's walk to `hello` is answered `file not found`; the two descriptions, as built,
  differ in the console's one word, and the program each maps is the same bytes. With the console's
  program changed to take no notice of its word and show step 4's views, step 4's own runs passed
  and the control's was refused (2026-12-28, in each of two runs of the change, which was taken
  back): the control is what holds the program to the word. What this is not: a namespace here is
  one channel to one server, and its names are the files of one root. No partition has two servers
  yet, and nothing binds one name under another.
- **On QEMU** (`tested`, `exchange-on-qemu`, `exchange-on-debug`). Both clients run one script: each
  says, by writing lines to `cons`, the letter it was told is its name, and then what the console
  answered it. b names `cons` and `hello` in its root and reads `hello`. c names `cons`, and its
  walk to `hello` is answered `file not found`: the step's probe that a partition can't open what
  isn't in its namespace, held by the console. Beneath it, c maps no page of b's
  (`step4-partitions`), and that is seL4's to hold. Each client is refused `cons` to read, and a new
  file. A write of two lines, the second made up as a line of the console's own with an escape in
  it, comes out as two lines under the writer's mark. The build tool holds every line after the
  console's first to be a client's, and each client's lines to be its name, the letter of its mark,
  and then its view's, in whatever order their turns fall (`exchange-read`). On the debug kernel the
  lines are the same and nothing else is printed, so the kernel reported no fault.
- **Whose lines they are** (`tested`, `exchange-whose-lines`, `console-name`). The mark before a
  line is the console's, for the channel a request came by. The name in a client's first line is the
  client's own, the letter the description told its thread, and the check holds that letter to the
  channel whose pages the partition maps. So a run in which each mark's first line names that mark
  shows the console took each client's pages for that client's channel, as far as a client says the
  name it was told. With the program changed so that the console took each client's pages for the
  other's channel, the runs on QEMU were each refused, b's first line being `name: c` (2026-12-28,
  in each of two runs of the change, which was taken back). Before a client said its name the same
  change passed (once, 2026-12-27).
- **On the board the earlier program ran once** (`measured`,
  `lab/records/2026-12-28-vf2-step4-exchange-on-the-board.toml`, lab log 84 to 87;
  `exchange-on-board`). What ran was the program before the namespaces above: its console's views
  were in its program, and its clients said no name, seven lines each. The program with the
  namespaces ran there after it, in the next entry. The system is built for the board on both
  kernels, under the same policy (`step4-for-board`). The build tool starts it there as it starts
  step 3's, but gives U-Boot no word to write, since nothing in it reads a clock, and holds what the
  port gives to the same lines (`tested` against a stand-in, `exchange-board-tool`). With the
  firmware built from source and then the verified kernel's image in the board's RAM, U-Boot's
  CRC-32 of the image there was the built file's, and the tool started it. After the console's first
  line the port gave the seven lines each client was to say then, and no other. By them b's root
  names `cons` and `hello`, and b read `hello`; c's root names `cons`, and its walk to `hello` was
  answered `file not found`; each was refused `cons` to read, and a new file; and, by the script,
  each one's line made up as the console's came out after its own mark, the escape's first byte as
  `?`. OpenSBI's boot hart was 2 in this load, where it was 1 in step 3's, and by its lines the
  loader started on hart 2 and started hart 1. That is one run, on one kernel: the debug kernel's
  image is built for the board and has not run there. What it doesn't show is below, and that what
  crossed the pages was 9P: the run records the port. A second reader checked the record and the log
  against the recordings and the source, with a script of its own: no hash, count, line or time was
  wrong. It found that "writes no word of the board's", as this section and the build tool said of
  the start, had nothing behind it. They said next that no memory write is typed, which a later
  reader found false too: `fdt move`, which every start types, has U-Boot copy its device tree to
  another place in RAM. What a run shows is that U-Boot is given no word to write (`mw`); and by
  U-Boot's source its `bootm` removes, before it jumps, the devices it had started whose drivers ask
  for that, the USB controller's among them, which writes that controller's registers
  (`boot/bootm.c`, `bootm_final`, at 5508406582f6; not measured). The same holds of step 3's start,
  whose log entry counts the words typed to be written. The record and the tool now say which, and
  the log has two corrections (lab log 87 and 92).
- **On the board, with the namespaces, it ran once** (`measured`,
  `lab/records/2026-12-28-vf2-step4-namespaces-on-the-board.toml`, lab log 88 to 91;
  `namespace-on-board`). The same firmware and then the verified kernel's image of the program with
  the namespaces were loaded into the board's RAM. U-Boot's CRC-32 of the image there was the built
  file's, and the tool started it, giving U-Boot no word to write. After the console's first line
  the port gave the eight lines each client is to say, and no other. Each one's first is its name:
  `name: b` after b's mark, `name: c` after c's. So in that run the console took each client's pages
  for that client's channel, as far as a client says the name it was told. The seven after it are
  its view's: b's of `cons` and `hello`, c's of `cons` alone, which is what the word in the
  description built for the board gives the two channels. OpenSBI's boot hart was 1 in this load,
  and by its lines the loader started on hart 1 and names no other. That is one run, on one kernel.
  It doesn't show, on the board, that the views are the word's and not the program's: the control is
  not built for the board, and the program built for the board is other bytes than the one the
  control runs on QEMU. A second reader checked the record and the log against the recordings and
  the source, with a script of its own: no hash, count, line, time or order was wrong. Its findings
  were of clauses that said more than a kept file shows, and of wording carried over from the
  earlier run's log entries that their correction had already put right once; the record now says
  which, and the log has a correction (lab log 91).
- **On the board, as merged, it ran once** (`measured`,
  `lab/records/2026-12-28-vf2-step4-as-merged-on-the-board.toml`, lab log 93 to 95;
  `reviewed-on-board`). This is the program with the proved reader and with what a review changed in
  the console, the server, the page and the channel's caller. The same firmware and then the
  verified kernel's image were loaded into the board's RAM; U-Boot's CRC-32 of the image there was
  the built file's; U-Boot said where its device tree then was; and the tool started the image. Each
  client said the same eight lines as in the run before, under its own mark, and nothing else came
  until a second after the last, when the tool stops listening. The two clients' lines came in
  another order. That is one run, on one kernel. By the program, the proved reader read every
  request and every reply. No case came up that the review's changes were made for: by the clients'
  script no line is longer than 36 characters without its mark, each has its end, no client lets
  `cons` go, no error's text is too long, no call stops waiting, and none has too little room for
  its reply. Those are `tested` alone (`console-rows`, `console-ended`, `serve-let-go`,
  `serve-long-error`, `channel-late`, `page-long`). A second reader checked the record and the log
  against the recordings and the source, with a script of its own: no number was wrong. Its findings
  were of wording and of limits left out, and the record now has them.
- **What it doesn't show.** On the board, that the views are the description's and not the
  program's: the control is not built for the board (`namespace-on-board`). What a client that keeps
  to no script can do, beyond the tests' cases and Kani's bounds: one that said another's letter
  would still come out under its own channel's mark (`console-name`). How long one client can hold
  the console from the other: the console takes one request from each in turn, and sends all that a
  client's request puts out down the port before it looks at the other's page. That is a bound in
  bytes (`console-put-most`) and none in time (`exchange-held-back`, `unknown`). And the console
  takes no input: the port's other direction is not served.
- **Not proved** (`unknown`). Nothing proves the writer, the server or the console: the step's row
  asks a proof of the parser, which is the reader's, above.

Step 4's own code is in the trusted base, as step 0's is: the partitions' program, 9P's
messages and the console (`riscv-computer-partition`), the description and its check
(`riscv-computer-description`), and the build tool (`riscv-computer-build`). Of it the reader
of a frame is proved, and is no entry: it is a file of its own, listed there as proved code with
the proof's two files (`nine-p-reader`), and counted so (`tested`, `nine-p-counted`; "What
carries from baleen"). The layout the proof holds it to has an entry (`nine-p-layout`), and so
has Verus (`verus`).

## How it is reviewed

Each layer is finished before the next is built on it (Jon, 2026-12-03: "I like to build via
diamonding the foundational most layer, and build up by doing that"), and "the lower the level the
architecture, the more scrutiny" (Jon, 2026-12-02). So the architecture is kept in files that tests
hold, and a change to it is a change to them, which review sees in a pull request's diff:

- **What each label can reach of another:** the policy, which the description must confer
  exactly, from one label to another ("The system").
- **What is trusted, and how much of it is ours:** `trusted-base.toml`, whose lines of our code CI
  recounts ("The proof bar").
- **What each step shows, and how each claim is known:** `riscv-computer/steps.toml` ("The steps").

From step 1, CI also lists what the build compiles, loads and runs, by measurement, and refuses an
origin that no trusted-base entry names (step 1's claim `inventory`).

When a step closes, it is reviewed once against this list, and the review reports two numbers: its
findings, and how many of them the previous pass's own fixes wrote.

- Each of the step's claims has a referent, and the referent shows the claim, read or run.
- What the build uses is measured, not taken from this page's lists.
- Each sentence this page says of the step has a referent.
- An independent review is given the code and this page, not the reviewer's own conclusions.
- What the next step relies on of this one is held by a test that keeps running.

Step 0's review, on 2026-12-03, left the last open: the QEMU tests, which hold its boot, the
registers its threads start with and the objects' sizes, and the build they run, which checks the
kernel's options against seL4's include, ran by hand, until step 1's `qemu-in-ci` put them in the
Quality Gate; and that the build runs its checks at all is read, not tested (`build-runs-checks`,
`trusted`).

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
  its own system, each from its own SD card. Both start from the firmware in the board's flash
  ("The board"), so a change to it for one is a change for the other, and each result records the
  firmware it ran on. Step 2 has also run under newer firmware loaded into RAM, the flash not
  written ("Step 2 has begun").
- **The board's own firmware first.** Step 2 ran first on the firmware the board arrived with,
  before `fab-security.md`'s TPM check, which may change it: U-Boot can't reach a SPI TPM on this
  board without a change, and which bus works for U-Boot and Linux both is `unknown`
  (`fab-security.md`, "Its TPM"). So step 2's first results are on firmware nothing of ours has
  changed.

## Working with others

- **seL4, Microkit and rust-sel4.** This project's code is written with Claude. seL4's pull-request
  guide says "Please do not use LLMs for pull requests or issue texts", that its reviewers "are not
  willing to review LLM-generated code", and, of a serious issue found with one, "We would
  appreciate a human summary" (seL4/website at 99385895, `Contribute/pull-requests.md`, added
  2026-11-20). So nothing written with Claude is sent to seL4's repositories, and changes this
  plan needs in them, such as a platform for the VisionFive 2, are kept in our own repository.
  Whether Jon writes to seL4's people, in his own words, is his ("Open").
- **A VisionFive 2 port of seL4** was begun by 37eex9 in 2026 (seL4/docs issue #320, open). Its
  branch, `bsp-visionfive2-1.3b`, adds a platform (`src/plat/visionfive2-1.3b/`: a 30-line
  `config.cmake`, a 39-line overlay, and a 3,298-line device tree) and also changes kernel C files,
  among them `src/arch/riscv/machine/hardware.c` and `src/object/interrupt.c` (GitHub's compare
  API, 2026-12-02). Which of its changes the board needs, and whether it boots, are `unknown`.
- **Trustworthy Systems:** sDDF's drivers and LionsOS, which "is aimed at embedded, IoT and
  cyberphysical systems" and has file-system components, `fat` and `nfs` (au-ts/lionsos at
  059fb11, `README.md`, `components/fs/`), to read as references.
- **Redox** "does not accept contributions generated by LLMs" (redox-os/book at 4741931d,
  `src/contributing.md`).
- **Asterinas** (asterinas/asterinas at 141dcb21, MPL-2.0): a Rust kernel whose `unsafe` code is
  confined to its OS library, OSTD, which its `vostd` is proving with Verus; its repository has
  "Agents Guidelines for Asterinas" (`AGENTS.md`). An earlier version of this plan built on OSTD;
  seL4's proofs, which exist now for a board with this chip, replaced it (Jon, 2026-12-02).
- **Atmosphere** (mars-research/atmosphere at c7cece4b, MIT): a kernel proved in Rust with Verus,
  on x86-64 only. Its method is the proof bar for our parts.
- **TickTock** (UCSD and NYU, SOSP '25): "a fork of the Tock kernel", with its process isolation
  proved in Rust with Flux "for all ARMv7-M platforms Tock supports and for three RISC-V 32-bit
  platforms", through their memory protection units, not an MMU (Rindisbacher et al.,
  cseweb.ucsd.edu/~dstefan/pubs/rindisbacher:2025:ticktock.pdf). Verifying Tock's isolation
  "unearthed multiple, subtle bugs that broke isolation"; Tentzhen's Pico firmware runs on Tock
  (`trusted-base.toml`, `tock-isolation`).
- **Genode** has a base for seL4 in its repository (genodelabs/genode at 0f275e7a,
  `repos/base-sel4/`), none of whose 195 paths names RISC-V; its RISC-V repository's README
  says "Currently available boards: 'migv'" (codeberg.org/genodelabs/genode-riscv at 05d10c42). Not
  taken.

## Open

For Jon:

- Whether TriOS bears on the condition at the top, "unless truly nobody else is trying to solve this
  problem". It plans Plan 9's model on a capability kernel, with proofs to follow, as this plan
  does; its kernel is its own and not seL4, it runs on QEMU alone, and it has proved nothing yet
  (`prior-art.md`, found 2026-12-25).
- The kernel configuration: seL4's verified configuration with a capDL system (proposed above), or
  Microkit's MCS build, whose tools and drivers are ready but whose integrity and confidentiality
  aren't proved ("Built on seL4").
- The FPU for CortenForge, once step 6 has measured software floating point.
- Whether to run seL4's proofs ourselves for the configuration we build, which would make the
  kernel `proven` rather than `trusted` here.
- Whether and when to write to seL4's people, and whether that includes asking rust-sel4's
  initializer for an option to delete its endpoint and notification capabilities before it starts
  the threads, which our change does now ("The system").
- The system's name. Its code is in Tentzhen, in `riscv-computer/`, a Cargo workspace of its own
  with rust-sel4's compiler (Jon, 2026-12-02).
- Whether baleen's record gets an entry pointing here.
- Which i9 the root of trust uses: instrument #1 has one (`scope.md`).
- Which newer board. seL4 has verified configurations for the HiFive Premier P550, whose device
  tree in seL4 lists the hypervisor extension and an IOMMU, which seL4's page marks `iommu: false`,
  and for the Banana Pi BPI-F3 ("Newer boards"); whether either is in stock is `unknown`.

## What was searched

On 2026-12-02, my own reads:

- **seL4:** seL4/seL4 at 3338f802, downloaded and searched (`configs/`, `config.cmake`,
  `src/arch/riscv/`, `include/arch/riscv/`, `src/plat/star64/`, `src/plat/`, `tools/dts/`);
  seL4/microkit at eb16d479 (`docs/manual.md`, `build_sdk.py`, `.github/CONTRIBUTING.md`); seL4/docs
  at 97021d2f and seL4/website at 99385895, downloaded and searched (among them `roadmap.html`,
  `About/FAQ.md`, `Verification/` and `Hardware/`); seL4/rust-sel4 at f631577e, downloaded and
  searched; seL4/l4v, its `proof/ROOT` and CI workflows at dae24f4cf3 and its `rt` branch's
  `run_tests` at bbb50fd8f4; GitHub issue and pull-request search of the seL4 organisation for
  "visionfive"; 37eex9's branch, through GitHub's compare API.
- **Plan 9:** "Plan 9 from Bell Labs" (9p.io/sys/doc/9.pdf), "The Use of Name Spaces in Plan 9"
  (9p.io/sys/doc/names.pdf) and "Security in Plan 9" (9p.io/sys/doc/auth.pdf), read with
  pdftotext.
- **Qubes:** QubesOS/qubes-doc at a3a30a8e, downloaded and searched.
- **Prior art for the system layer:** GitHub repository searches for "sel4 9p", "sel4 plan9" and
  "microkit 9p" (no results), and a web search for Plan 9's 9P and namespaces on seL4 (nothing
  joining them).
- **RISC-V:** the privileged specification's `src/priv/sstc.adoc` and `supervisor.adoc`'s
  counter-enable section, and, on 2026-12-05, `csrs.adoc`'s table of CSRs and the unprivileged
  specification's `src/unpriv/intro.adoc`, `rv-32-64g.adoc` and `zca.adoc`, for instructions'
  lengths and encodings (riscv/riscv-isa-manual at bbc8ddc3), and the SBI specification's
  `src/ext-time.adoc` (riscv-non-isa/riscv-sbi-doc at 8a545eff); U-Boot's
  `doc/board/starfive/jh7110_common.rst` (u-boot/u-boot at 55e5c6c3); QEMU 11.1.3's `virt` device
  tree, dumped for its default CPU and for step 0's.
- **OpenSBI and QEMU, for the counters:** OpenSBI v1.8.1's `lib/sbi/sbi_hart.c`, `sbi_emulate_csr.c`
  and `sbi_illegal_insn.c` (riscv-software-src/opensbi), and QEMU v11.1.3's `target/riscv/tcg/csr.c`
  (qemu/qemu), read through GitHub at those tags (2026-12-05); later that day, OpenSBI v1.8.1 cloned
  at its tag (74434f25) and searched whole for `CSR_SCOUNTEREN` and for what calls
  `sbi_domain_context_enter` and `_exit`, seL4's `include/arch/riscv/arch/sbi.h` and
  `src/arch/riscv/machine/hardware.c`, rust-sel4's `crates/sel4-kernel-loader/src/main.rs` and
  `src/arch/riscv/mod.rs`, Linux's `arch/riscv/kernel/head.S` and `drivers/perf/riscv_pmu_sbi.c`
  (torvalds/linux at 0fbf78feb38a), and GitHub's code search for `scounteren` in the seL4 and au-ts
  organisations, which found device trees alone (au-ts/sddf, au-ts/microkit_sdf_gen).
- **For where an object is (`devices-named`):** rust-sel4's `create_objects`, in
  `crates/sel4-capdl-initializer/src/initialize.rs` at f631577e; seL4's `alignUp`
  (`src/object/untyped.c`), `create_untypeds` and `insert_region` (`src/kernel/boot.c`),
  `map_kernel_devices` (`src/arch/riscv/machine/hardware.c`), `arch_init_freemem`
  (`src/arch/riscv/kernel/boot.c`), and `tools/hardware/outputs/json.py` and
  `tools/hardware/fdt.py`, at 3338f802; the `fdt` crate 0.1.5; the Devicetree Specification v0.4,
  2.3.5 and 2.3.8 and chapter 5 (devicetree-org/devicetree-specification at its tag); seL4/microkit
  at eb16d479, whose tool refuses memory regions whose physical ranges overlap and checks their
  alignment (`sdf.rs`), and, as it walks the untyped memory as the initializer does, asserts that
  each object at a fixed address lands there (`capdl/allocation.rs`), where this check states when
  it will; and au-ts/sddf at 88d69de0, whose `examples/serial/meta.py` picks a driver's device by
  its path in the device tree (`board.serial.node_path`, through `acacia` from
  au-ts/microkit_sdf_gen, not read), generating a description rather than checking one. All read
  2026-12-05.
- **Trustworthy Systems:** au-ts/sddf at 30e0a87 and au-ts/lionsos at 059fb11, downloaded and
  searched; au-ts/libvmm at 3a47c877.
- **Asterinas:** asterinas/asterinas at 141dcb21 and asterinas/vostd at 153505ba, downloaded and
  searched, for this plan's previous version.
- **Atmosphere:** mars-research/atmosphere at c7cece4b, downloaded and searched, and its SOSP '25
  paper. **TickTock's** SOSP '25 paper.
- **Spectrum OS:** spectrum-os.org/git/spectrum at 77d2389, cloned and read (`Documentation/`).
  Compartments in cloud-hypervisor VMs on Linux and KVM; "Spectrum currently only works on
  x86_64"; no proof. Not taken: its trusted base is Linux.
- **Genode:** genodelabs/genode at 0f275e7a (its tree's paths) and codeberg.org/genodelabs/
  genode-riscv at 05d10c42.
- **baleen** at c0e17ec9 (`README.md`, `docs/CARRY-FORWARD.md`, `docs/ROADMAP.md`,
  `hv-s2/README.md`, its tree), and **CortenForge** at 35d5ca3b (its tree, every library crate's
  `src/lib.rs`, three `Cargo.toml`s).
- **Linux** at 0810bd27: `arch/riscv/boot/dts/` for SpacemiT K1 and K3, Sophgo SG2042 and SG2044,
  ESWIN EIC7700, T-Head TH1520, SiFive FU740 and StarFive JH-7110 (`jh7110.dtsi`,
  `jh7110-common.dtsi`), and `Documentation/devicetree/bindings/riscv/extensions.yaml`.
- **Redox:** its book at 4741931d, downloaded and searched (for project #7's first plan, #78,
  closed unmerged).
- Web searches, nine: an seL4 policy on AI (it found none; the policy was in seL4/website),
  Verus-verified kernels, Spectrum OS's status, CortenMM and Asterinas, TickTock, Verus kernels on
  RISC-V, Asterinas on the VisionFive 2, Genode on RISC-V, and Plan 9's 9P on seL4.

On 2026-12-03, for how it is reviewed ("The system", "How it is reviewed") and step 0's review:

- **seL4/l4v at dae24f4c:** `proof/access-control/Types.thy` (`auth`, `auth_graph`), `Access.thy`
  (`policy_wellformed`, `cap_auth_conferred`), `RISCV64/ArchAccess.thy`
  (`vspace_cap_rights_to_auth`), `proof/dpolicy/Dpolicy.thy` (`cdl_cap_auth_conferred`,
  `cdl_state_objs_to_policy`, `pcs_refined`) and `proof/infoflow/PolicyExample.thy`, read through
  GitHub's API.
- **seL4/capdl at 55d2ef24:** `capDL-tool/README.md` and `Main.hs`. Its tool reads capDL's text
  and writes Isabelle theories, XML, a Graphviz graph, C and JSON (`Main.hs`'s options). Not taken
  now: our description is written in Rust as rust-sel4's JSON, not as capDL's text. Whether its
  Isabelle output could let l4v itself check a policy is `unknown`.
- **rust-sel4 at f631577e:** `crates/sel4-capdl-initializer/src/initialize.rs`, which starts the
  domain schedule and then suspends the initializer, and `add-spec`'s `main.rs` and
  `reserialize_spec.rs` and `types/src/transform.rs`, for what `add-spec` changes.
- **QEMU v11.1.3:** `hw/char/serial.c`, through GitHub's mirror (qemu/qemu), for the serial port's
  scratch register.
- Web searches, three: a capability report from Microkit's tool (none found), capDL's tools and a
  graph of a capDL description, and requirements kept as text beside code. The last named
  StrictDoc, OpenFastTrace and Doorstop, which keep requirements as text files; none was read.
  Not taken: Tentzhen's claims already carry referents that its tests hold, in Rust.

Later on 2026-12-03, for step 1's change to the initializer ("The system"):

- **rust-sel4 at f631577e,** its head that day (GitHub's API): the rest of `initialize.rs`
  (`run`, `init_vspace`, `init_irqs`, `init_tcbs`, `copy`, `orig_cslot`), `hold_slots.rs`, and
  `lib.rs` and `lib_main.rs`, which make none of the initializer public.
- **seL4/l4v at dae24f4c:** `sys-init/README.md` and `sys-init/Proof_SI.thy` (`sys_init`,
  `si_final_objects`, `frame_duplicates_copied`), through GitHub's API.
- **seL4 at 3338f802:** `src/arch/riscv/object/objecttype.c` (`Arch_finaliseCap`: deleting a
  mapped frame's capability unmaps it), `src/object/cnode.c` (Move takes any capability;
  `setupReplyMaster`), `src/kernel/boot.c` (the initial thread's master reply capability, and
  `provide_untyped_cap`), `src/api/syscall.c` (`SysDebugCapIdentify`), `config.cmake`'s debug and
  printing options and those that follow printing, and
  `include/arch/riscv/arch/64/mode/object/structures.bf`, for the capability tags the debug
  kernel's count reads.
- **seL4/l4v at dae24f4c, from a review:** `proof/drefine/StateTranslation_D.thy` (`transform_cap`,
  `transform_tcb`: a thread's master reply capability is `MasterReplyCap`, in its reply slot).

Later on 2026-12-03, for step 1's QEMU tests in the Quality Gate (`qemu-in-ci`):

- **The tools' archives,** downloaded, each sha256 computed, and each held against a second source:
  binutils 2.47's and GCC 16.2.0's against their signatures with GNU's keyring
  (ftp.gnu.org/gnu/gnu-keyring.gpg), and QEMU 11.1.3's and dtc 1.8.1's against their signatures
  with the keys those name, fetched from keys.openpgp.org; GCC's and dtc's sha256 are also those
  of Homebrew's formulae, and CMake's, Ninja's and uv's those GitHub gives for their release
  assets.
- **Homebrew's formulae** for riscv64-elf-gcc 16.2.0, riscv64-elf-binutils 2.47, QEMU 11.1.3 and
  dtc 1.8.1, as installed on the Mac, for how each is configured; GCC 16.2.0's
  `contrib/download_prerequisites`, which fetches GMP, MPFR, MPC and gettext and checks them
  against the sha512s GCC's archive holds.

On 2026-12-25, for the system layer again:

- **GitHub's repository search, inside READMEs.** `9p sel4` finds no repository, as `sel4 9p` found
  none on 2026-12-02; `9p sel4 in:readme` finds 13. Also run with `in:readme`: `9p2000 sel4` (3),
  `"plan 9" sel4` (95), `9p microkit` (3), `9p verus` (9), `9p2000 no_std` (11), `9p2000 kani`
  (none), `9p genode` (3), `9p2000 "formally verified"` (11), `9p2000 riscv` (22) and `styx inferno
  microcontroller` (8). The first reading listed twelve repositories a query and judged most of them
  by their descriptions. In this change's review each query was run again, with `in:readme` and
  without, and with them the three of 2026-12-02 (`sel4 9p` 13, `sel4 plan9` 16, `microkit 9p` 3),
  keeping every result: 167 repositories. The README of each was fetched, and its every line that
  names seL4 read; for the 29 that describe an operating system or a kernel, every line that names
  9P, Plan 9, a namespace or a mount. Without `in:readme` those searches find one of the table's
  seven projects, NEXS, by `"plan 9" sel4`. What this can't see: a project whose README doesn't name
  seL4 beside 9P or Plan 9, and anything that isn't on GitHub.
- **Web searches in Chinese, four:** 9P in Rust for small systems; 9P on seL4 or a microkernel,
  which found Cohesix's page on its 9P; a proved 9P parser or server (none found); and 9P libraries
  on Gitee and in RT-Thread, HarmonyOS and openEuler (none found). One in English, for a 9P parser
  or server proved with Verus, Coq or Isabelle: none found.
- **Cohesix:** lukeb-aidev/cohesix at d9a76f9b, through GitHub's API: `README.md`,
  `docs/SECURE9P.md`, sections 1.1 and 1.2 of `docs/ARCHITECTURE.md`, and its tree's paths.
- **TriOS:** Mahan-Rastegar/TriOS at 6711c82b, cloned: `README.md`, `ROADMAP.md`, `CONTRIBUTION.md`,
  `docs/adr/0003`, `0004` and `0013`, `docs/verification/claims.md` and `index.md`, and the head and
  public items of `lib/ninep/src/lib.rs`.
- **Glenda:** Glenda-dev/Glenda at 01a53df1, its default branch `microkernel`, cloned: `README.md`,
  `AGENTS.md`, the paths of `kernel/src` and `platform/`, and the whole tree searched for the
  board's name and for 9P's message names; Glenda-dev/nexus at 7282b3b5 (`src/view.rs`, and
  `src/server.rs`'s lines on views); Glenda-dev/9 at a485010b (`src/syscall/ns.rs`); and nine more
  of its organisation's repositories, searched for 9P's message names: libglenda-rs at 1efbacd4
  (and the list of its `src/protocol`), warren at 527ca8f5, 9ball at 4cffa619, factotum at 5dc10a83,
  fossil at 4b5e90b8, unicorn at c1b1d764, gopher at 67aee86b, prism at 2162ddf3 and march at
  df2d3ef0. In review those twelve, and Glenda-Docs at 645517fb, were searched again in any case,
  and for `9p`, `ninep` and `styx` too: the one thing found is a link to Plan 9's site, in
  Glenda-Docs. Of its `next` branch, the paths and the eight latest commits' subjects.
- **erXos:** stass/erXos at 16930a57, through GitHub's API: `README.md` and the first 45 lines of
  `docs/design-files.md`.
- **The rest:** Pumaka-BIM/plan9-reborn at 69da3f25, cloned, `README.md`; jgmr2/gnu-sel4 at
  b2b6ea18, `README.md` and the head of `projects/gnu-sel4/apps/9pd/9pd.c`; Moripaf/underlord at
  648f6e4f, its `README.md`.
- **NEXS, in review:** olmox001/base-nexs at a7cd8f4f, `README.md` and `services/fs/p9_mnt.nx`; its
  `dev-wasm` branch at c61fa5fc, cloned: `hal/sel4/nexs_riscv64.system`,
  `hal/sel4/sel4_ipc_bridge.h`, `hal/sel4/sel4_pd_fs.c`, the head of `fs/9p.c`,
  `services/fs/p9_mnt.nx`, with `hal/sel4` searched for 9P's names and the whole tree for the 9P
  server's two functions; olmox001/nexs-kernel at 4bf40b8c, `README.md` and its `Makefile`'s lines
  on NEXS.
- **Six more kernels, in review,** each by its `README.md` alone, at the commits `prior-art.md`
  gives: jos, Nitrox, Kosmos, Avalon Nine, anonymOS and nerve.
- **Other forges, by name and description:** GitLab's API ("9p2000", "plan9", "styx", "ninep",
  "lib9p") and sourcehut's project search ("9p", "9p2000", "plan9", "styx", every page of results)
  list no project that names seL4. Not reached: Codeberg, whose search answered with HTTP 429 and
  then a check for robots, which was left alone; and Gitee, whose search API returned an empty list
  for each of four queries.
- None of these projects was built or run.
- **9P's messages as a library, for step 4's first piece,** searched 2026-12-25 and read again
  2026-12-27. crates.io's search for `9p`, `9p2000`, `styx`, `plan 9` and `ninep`; GitHub's
  repository search, nine queries; seven web searches. On 2026-12-25 the published files of
  thirteen 9P crates were downloaded and read by a script, for each its licence, dependencies,
  `no_std` line and counts of lines and tests; that script's output was not kept. Read again on
  2026-12-27, from crates.io's index and each published `.crate` file: `ninep-proto` 0.4.0
  (`Cargo.toml`, the first 30 lines of `src/lib.rs`), `ldlt-arm9p` 0.1.3 (`Cargo.toml`, the first
  32 lines of `src/lib.rs`), `ninep` 0.6.0 (`Cargo.toml`, the first 25 lines of `src/lib.rs`, the
  paths of `src/`, its lines that name 9P2000) and `p9` 0.3.2 (`Cargo.toml`, `src/server/mod.rs`'s
  lines that name 9P2000); every file of those four searched for Kani and Verus by name, and for
  fuzzing. From GitHub, silvertree-audio/ninep-rs at 19f9be81: its `README.md`, its paths, and of
  `p9-wire` the `README.md`, `Cargo.toml` and the first 70 lines of `src/lib.rs`; `p9-wire` is not
  a name on crates.io (its index answered 404). From sourcehut, ~ft/c9 at 8a4304a4: `README.md`
  and `LICENSE`. And Plan 9's own, plan9foundation/plan9 at ed1a9c21, MIT by its `LICENSE`:
  `sys/include/fcall.h` and, of `sys/man/5`, `0intro`, `attach`, `clunk`, `error`, `flush`,
  `open`, `read` and `remove` whole and the descriptions in `stat`, `version` and `walk`; and
  `convM2S.c`, `convS2M.c`, `convM2D.c` and `convD2M.c` of `sys/src/libc/9sys`, which were also
  compiled on the Mac to write the bytes `firmware/ninep`'s tests hold. Not read: the nine crates
  of the thirteen not named in `prior-art.md`, again; 9front's and plan9port's `lib9p`; Inferno's
  `libstyx`. None of the crates was built or run.

Not seen: seL4's, Redox's and Asterinas's mailing lists and chat; the theories of seL4's proofs
beyond those above, and so what they assume beyond seL4's own pages on them, and why the MCS
branch leaves out the integrity proof; SiFive's U74 manual and StarFive's JH-7110 manual;
Atmosphere's SMP repository (created 2026-11-23); which newer RISC-V boards are in stock; sources
not in English, but for the four searches in Chinese of 2026-12-25; TriOS's kernel's source,
Glenda's `next` branch beyond its paths, erXos's code, and Cohesix's code on seL4. The first
searches missed TickTock and Asterinas, which a review's searches found. They found none of the
seven projects in `prior-art.md`'s rows of 2026-12-25 either. GitHub dates each of those
repositories before 2026-12-02; what each said then was not checked. The search inside READMEs
finds all seven, and the same words without `in:readme` find NEXS alone. What it can show is what
these found, not that nothing closer exists.
