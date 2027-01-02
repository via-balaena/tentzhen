# riscv-computer

The code of project #7, a verifiable RISC-V computer (`../docs/riscv-computer.md`). It is a Cargo
workspace of its own, outside the repo's, because it builds with rust-sel4's nightly compiler
(`rust-toolchain.toml`).

| directory | what it is | runs on |
|---|---|---|
| `goldfish-rtc/` | a reader of the Goldfish clock, QEMU `virt`'s real-time clock: the time in nanoseconds, by two reads and no write. For the pump guard (`../docs/pump-guard.md`), whose pump side holds it, and for step 3's timekeeper; and for the brain, three of whose parts read it at once, by reading until the high half is the same twice | seL4, in a partition; its tests on the host |
| `jh7110-pulses/` | the JH7110's pulse block, its first output: a rate begun as the pulse measurement wrote one from U-Boot's prompt, every pulse ended whole, the block made to stand still with its pin low, and the pulses that went out counted by the block's own count and the part's clock. For the table part of one brain, `brain-pulsed`, which sets the rate of the chip's own pulses while a run is on (`../docs/massage-table.md`, "A table with no controllers, step by step"). It ran on the board twice, once on each kernel: on the one that prints its count was a meter's (record `2027-01-02-vf2-pico2w-counted`), and on the one that does not its four rates came in their order (record `2027-01-02-vf2-pico2w-rates`) | seL4, in a partition; its tests on the host |
| `jh7110-timer/` | a clock made of channel 0 of the JH7110's timer, the board's chip: a count of the timer's ticks, 24 million a second, read by polling, that goes on past the 32-bit counter's own round. For the pump guard on the board, whose pump side holds it, for step 3's timekeeper there, and for the brain, whose guard starts it and two of whose other parts read it. On the board it has counted once the build tool had U-Boot take the timer out of the reset the firmware built from source leaves it in (`../docs/pump-guard.md`, "Stage 1 for the board") | seL4, in a partition; its tests on the host |
| `jh7110-watchdog/` | the JH7110's watchdog, started and fed: the words the chip maker's two drivers write, in their order, and nothing that stops it. For the guard of one brain, `brain-watched`, which feeds it once in each of its turns, so that the chip starts again, and its own pulses end, when that guard runs no more (`../docs/massage-table.md`, "A table with no controllers, step by step"). It ran on the board once: the pulses went on while the guard fed it, and ended when the guard stopped (record `2027-01-02-vf2-pico2w-watchdog-guard`) | seL4, in a partition; its tests on the host |
| `ns16550/` | a polled driver for the 16550 UART, QEMU `virt`'s serial port, and for the board's, whose registers are 32 bits wide and 4 bytes apart. It sends, and takes what has come in a byte at a time; step 0's and step 1's partitions only send; the pump guard's pump side also reads | seL4, in a partition; its tests on the host |
| `partition-abi/` | what a partition's thread finds in its registers at its first instruction | both |
| `step0/` | step 0's partition: it prints, then shows that a floating-point instruction faults | seL4 |
| `guard1/` | the pump guard's stage 1 partitions, for QEMU and for the board (`../docs/pump-guard.md`): the pump side runs the guard's watch (`../firmware/pump-guard`) over the serial port, the clock (QEMU's, or one made of the board's timer) and the status page, and prints no text; the outside program reads the page, and says what it reads on a kernel that prints | seL4 |
| `turns/` | the measure a partition takes of its own turns in the domain schedule, by a clock it reads over and over, and the lines it reports them in. For step 3, whose timekeeper runs it | seL4, in a partition; the build tool reads its lines; its tests on the host |
| `step3/` | step 3's three partitions: a, the timekeeper, measures its own turns by its clock (QEMU's, or one made of the board's timer) and says them through the serial port; b and c, which hold no device, count in a page each that a reads | seL4 |
| `brain/` | the partitions of the brain that docks to machines (`../docs/machine-dock.md`, "Stage 2 on QEMU, begun"): the panel, the guard, the apps and a pretend massage table, each with the pages it shares, for QEMU and for the board, where the guard starts the clock and the others only read it. What each does is `../firmware/menu`'s | seL4 |
| `step1/` | step 1's two partitions: a says it is up through the serial port; b, which holds no device, through the kernel's console, on a kernel that prints, and its threads try to read a's pages and each counter | seL4 |
| `system/` | each step's system's description, written as the spec rust-sel4's capDL initializer builds the system from, and the check that it keeps to its policy (`system/step0-policy.toml`, `system/step1-policy.toml`; step 3's, `system/step3-policy.toml` and for the board `system/step3-star64-policy.toml`, which also say how long each partition's domain is to run and to wait), on the platform seL4's build lists (`system/src/platform.rs`); and the pump guard's stage 1 system, for QEMU and for the board, held to `system/guard1-policy.toml` and `system/guard1-star64-policy.toml` the same way (`../docs/pump-guard.md`) | the host |
| `initializer/` | our change to rust-sel4's capDL initializer: before it starts the threads, it deletes its endpoint and notification capabilities (`../docs/riscv-computer.md`, "The system") | seL4, in the initializer, which the build tool puts it in |
| `loader/` | our change to rust-sel4's kernel loader: just before it enters seL4, it clears `scounteren`, so that a counter read in user mode raises an illegal-instruction exception (`../docs/riscv-computer.md`, "The steps"), which on the board, under the firmware it arrived with, `time`'s read does not ("Step 2, begun"); the build tool also adds the Star64 to the loader's list of platforms, and sets the accessed and dirty bits in the page tables it enters seL4 with | the loader, before seL4, which the build tool puts it in |
| `xtask/` | builds seL4, rust-sel4's loader and initializer, the partition and the image, and boots it on QEMU; builds the systems for the board, as images U-Boot starts; builds the board's firmware from source (`xtask/src/firmware.rs`); and checks a recording of the board's serial port as it checks a QEMU run; for the pump guard it plays the controller on QEMU's serial port, and over the board's once the guard's image is in its RAM (`xtask/src/guard.rs`); for step 3 it holds what the timekeeper measured to the description's schedule, on QEMU and over the board's serial port (`xtask/src/turns.rs`) | the host |
| `sel4-python/` | the Python packages seL4's build tools import, pinned with uv | the host |
| `board-firmware/` | for the build of the board's firmware (`cargo xtask firmware`): the Python packages U-Boot's build runs, pinned with uv, and the script that has GCC run our linker | the host |
| `steps.toml` | each step's claims, each with its grade and referent (`../docs/riscv-computer.md`, "The steps") | — |
| `dock.toml` | the dock's stages, each with its claims, the same way (`../docs/machine-dock.md`, "The stages") | — |

## Step 0

From this directory:

```
cargo test                          # the host tests: the driver, the description, the build tool
cargo xtask test                    # build everything, boot it on QEMU, check what it prints
cargo xtask control                 # the same on a kernel with the FPU, where the probe is to run
cargo xtask debug                   # the same on a debug kernel, where the initializer counts its
                                    # endpoint and notification capabilities
cargo xtask run                     # boot it in this terminal (Ctrl-A, then X, quits)
cargo test -p xtask -- --ignored    # the QEMU runs, step 0's four, step 1's two, the pump
                                    # guard's eight and the brain's six, as tests,
                                    # the three kernels' whole configurations compared, the
                                    # board's kernel against seL4's own for the Star64, step
                                    # 0's, step 1's, the guard's and the brain's images for
                                    # the board, the
                                    # board's platform as the policy check reads it, and the
                                    # board's firmware
```

`cargo xtask test` fetches seL4 (3338f802) and rust-sel4 (f631577e) with git, makes our changes to
rust-sel4's initializer (`initializer/`) and loader (`loader/`), checks that each is the pinned
commit, changed by those alone, and builds everything under `target/xtask/`. On the Mac, from an empty
`target/xtask/`, it took 53 s in one run and 67 s in another, from a fresh checkout, after which
`cargo xtask control` took 31 s (2026-12-02). A kernel option taken out of the build tool's list
stays set in an existing kernel build's CMake cache: with `-DKernelPrinting=ON` taken out, the
debug kernel still printed, and from an empty build folder the check refused it (2026-12-03). The
check reads back only the options `Kernel::expected` lists, so after changing the options, delete
that kernel's `kernel-build/` and `kernel/` under `target/xtask/`. What the partition printed,
after OpenSBI's banner and rust-sel4's loader:

```
tentzhen-step0: fault handler waiting
tentzhen-step0: fp probe start
tentzhen-step0: fp probe stopped: illegal instruction (cause 2) at the probe's address
```

On the kernel with the FPU, the last line was `tentzhen-step0: fp probe NOT stopped`. On the debug
kernel, before the partition's lines, the kernel printed `Kernel init: Too many untyped regions for
boot info` 15 times, and the initializer 12 lines, from `Starting CapDL initializer` to `Starting
domain schedule`, our change's `tentzhen: the initializer's endpoint and notification capabilities:
1 before our change, 0 after` among them (2026-12-04). Past its fiftieth untyped region
(`MAX_NUM_BOOTINFO_UNTYPED_CAPS`, as the verified kernel has it too), seL4 gives a region no
capability and goes on booting (`src/kernel/boot.c`); which regions those were, device or memory, is
`unknown`.

If seL4 or the initializer stops, nothing more is printed after the loader's `Entering kernel`: the
verified configuration has no kernel printing (`PRINTING` off, which the build tool checks in the
kernel's generated configuration), and rust-sel4 offers its printing only with it
(`crates/sel4/src/lib.rs`, at f631577e), so neither can say what stopped it; the debug kernel's
run prints both. With the endpoint's
size in the description made wrong on purpose, the test waited its 120 s and failed on the first
line the partition never printed (2026-12-02). Each run's whole output is in
`target/xtask/<kernel>/qemu.log`.

What runs, in order: QEMU's OpenSBI; a 24-byte jump of ours to the image's entry (`jump_stub` in
`xtask/`); rust-sel4's kernel loader; seL4; rust-sel4's capDL initializer, which builds the system
from `system/`'s description, deletes its endpoint and notification capabilities (our change,
`initializer/`), starts it, and last starts the domain schedule, which doesn't run the initializer's
domain, so it runs no more; the partition's two threads.

Nothing here is proved, so each of its Rust files but its tests is in an entry of
`../trusted-base.toml`, which gives their lines of code (`../docs/riscv-computer.md`, "The proof
bar"). The Quality Gate recounts them. After a change here, `cargo test -p tentzhen-records -p
tentzhen-repo`, from the repo root, says which entry's count to change, and then the file's
`[count]`, which is their sum.

## Step 1

Two partitions, a and b, each its own address space, from one program (`step1/`): a with one thread,
in domain 1, b with 37, five to read a's pages and one for each of 32 counters, in domain 2; a holds
the serial port, and b no device (`system/step1-policy.toml`). `build`, `run`, `test` and `debug`
take the system's name, and without one build step 0's; `control`'s kernel is step 0's alone:

```
cargo xtask test step1              # on the verified kernel: a's line
cargo xtask debug step1             # on the debug kernel: a's line, b's, and b's reads
```

What their builds make, the description, the image and the QEMU log among them, goes under
`target/xtask/<kernel>/step1/`; the kernel, rust-sel4's programs and the partition's Cargo build are
the kernel folder's, which step 0's builds use too. On the verified kernel, the one line after the
loader's `Entering kernel` was a's; on the debug kernel, after the initializer's `Starting domain
schedule`, a's and then b's (2026-12-05):

```
tentzhen-step1: partition a up
tentzhen-step1: partition b up
```

and then, for each of b's first five threads, the kernel's report that its read of one of a's pages
was stopped, each followed by the thread's stack, here left out (2026-12-05; the addresses are this
build's):

```
Caught cap fault in send phase at address 0
while trying to handle:
vm fault on data at address 0x15007 with status 0x5
in thread 0xffffffc0802f1600 "b_tcb_main" at address 0x117c8
Caught cap fault in send phase at address 0
while trying to handle:
vm fault on data at address 0xffffffc010000007 with status 0x5
in thread 0xffffffc0802f1a00 "b_tcb_port_window" at address 0x119bc
Caught cap fault in send phase at address 0
while trying to handle:
vm fault on data at address 0xffffffc0a0000007 with status 0x5
in thread 0xffffffc0802f1e00 "b_tcb_ram_window" at address 0x119bc
Caught cap fault in send phase at address 0
while trying to handle:
vm fault on data at address 0xffffffffa0000007 with status 0x5
in thread 0xffffffc0802f2200 "b_tcb_ram_image_window" at address 0x119bc
Caught cap fault in send phase at address 0
while trying to handle:
vm fault on data at address 0xffffffc0c0000007 with status 0x5
in thread 0xffffffc0802f2600 "b_tcb_stack_window" at address 0x119bc
```

b's first thread tried to read where a maps the port, 0x15000, and its second at the port's physical
address, 0x10000000, in the kernel's window onto memory, which starts at 0xffffffc000000000. Its
third and fourth tried a's IPC buffer, which the description puts at physical address 0xa0000000: in
that window, and in the kernel's window onto the gigabyte its image is in, which starts at
0xffffffff80000000 and maps physical 0x80000000. Both windows reach that gigabyte through one table
of 2 MiB leaves, so those two reads end at the same leaf (seL4's `map_kernel_window`,
`src/arch/riscv/kernel/vspace.c`). Its fifth tried the lowest page of a's stack, which the
description puts at physical address 0xc0000000, outside that gigabyte, in the window onto memory,
which maps it in a leaf of a gigabyte of its own. Each thread tried byte 7 of its page: of the port,
its scratch register, and of a's IPC buffer and stack page, the byte at the same offset; a had
written a mark into all three. b says it is up through the kernel's console (`seL4_DebugPutChar`),
which takes no capability (seL4's `handleUnknownSyscall`, `src/api/syscall.c`), so on the debug
kernel b reaches the port through it: that run shows b runs. Built for the verified kernel, which
has no such console, b's program has no such line to print, so that run shows the system boots and a
runs, and that none of b's threads said, through the port, that its read returned; not that b ran.

Then come b's counter threads, one for each counter a thread may read in user mode, in the order of
their CSR numbers, from `cycle`, 0xc00, to `hpmcounter31`, 0xc1f. Each read was refused, an illegal
instruction, exception 2, `time`'s too (2026-12-05; here up to `instret`'s, stacks left out):

```
Caught cap fault in send phase at address 0
while trying to handle:
user exception 0x2 code 0
in thread 0xffffffc0802f2a00 "b_tcb_cycle" at address 0x1164c
Caught cap fault in send phase at address 0
while trying to handle:
user exception 0x2 code 0
in thread 0xffffffc0802f2e00 "b_tcb_time" at address 0x116bc
Caught cap fault in send phase at address 0
while trying to handle:
user exception 0x2 code 0
in thread 0xffffffc0802f3200 "b_tcb_instret" at address 0x1169c
```

After the run the test reads the partition's image at each address the kernel says a counter thread
stopped at: each is its read of its own counter (here `cycle`'s, `rdcycle a1`, as objdump prints it,
at 0x1164c, and `time`'s, `rdtime a1`, at 0x116bc). `time`'s is refused because our change to
rust-sel4's loader clears `scounteren` before seL4 starts (`loader/`). Before it, under the OpenSBI
QEMU runs before seL4, which sets `scounteren` to 0x2, `time`'s read returned: its thread said what
it read, read it again and said that, 11640 ticks of QEMU's 10 MHz timer later
(`timebase-frequency`, 0x989680, in the device tree seL4's build dumps,
`target/xtask/<kernel>/kernel-build/qemu-riscv-virt.dts`), 1.164 ms, and stopped itself at its
`ebreak`, exception 3 (2026-12-05; `../docs/riscv-computer.md`, "The steps").

That a's mark is at physical 0xa0000007 and 0xc0000007 was read once, with QEMU's monitor on a
socket, a second after the kernel, running step 1's debug image as it was before b's counter
threads, reported b's fifth thread's read stopped: the same QEMU arguments as the test's
(`qemu_args`, in `xtask/`), with `-monitor unix:mon.sock,server,nowait -serial file:serial.log`
added, and `xp /8xb 0xa0000000`, `xp /8xb 0xc0000000` and `xp /8xb 0xc0001000` sent to `mon.sock`
(2026-12-05):

```
a0000000: 0x00 0x00 0x00 0x00 0x00 0x00 0x00 0xa5
c0000000: 0x00 0x00 0x00 0x00 0x00 0x00 0x00 0xa5
c0001000: 0x00 0x00 0x00 0x00 0x00 0x00 0x00 0x00
```

With b mapping the port too, and its policy allowing it, its first thread printed through the port,
on the verified kernel; with b mapping a's IPC buffer, or its stack's lowest page, where a maps the
port, and its policy allowing that, it printed the same line through the kernel's console, on the
debug kernel, and nothing on the verified kernel, whose test passed (2026-12-05):

```
tentzhen-step1: partition b reached a page of a's at 0x15000: its byte 7 holds 0xa5
```

## The pump guard's stage 1

Two partitions from one program (`guard1/`), for QEMU (`system/guard1-policy.toml`) and for the
board (`system/guard1-star64-policy.toml`; `../docs/pump-guard.md`, "Stage 1 for the board"). On
QEMU the build tool plays the controller on the machine's serial port, which is QEMU's own input
and output, raw, with no monitor: `-nographic` would take byte 0x01, the unit every reply begins
with, as its escape.

```
cargo xtask test guard1             # on the verified kernel: the pump side's two reads, its
                                    # silences and its refusals, the quiet it keeps before a
                                    # read, and no other byte on the port
cargo xtask debug guard1            # the same on the debug kernel, and then what the outside
                                    # program says it reads on the status page
```

Each run's bytes, as the port gave them, are kept as `target/xtask/<kernel>/guard1/guard.raw`.

The stage's Takeover is the same system with the outside program's thread swapped for eleven that
each try one thing it is not allowed, under the same policy; and a control, whose outside partition
holds the port (`system/guard1-breached-policy.toml`; for the board,
`system/guard1-breached-star64-policy.toml`):

```
cargo xtask test guard1-takeover    # on the verified kernel: the same conversation, and no other
                                    # byte on the port
cargo xtask debug guard1-takeover   # on the debug kernel: the kernel reports each try stopped
cargo xtask test guard1-breached    # the control: passes when the byte its thread stores at the
                                    # port comes down the line, which the check above refuses
```

They are eleven tries, not every one there is (`../docs/pump-guard.md`, "Stage 1's Takeover on
QEMU").

With the simulated well (`../crates/well`) as the controller, in place of fixed answers: 83 rounds
in which its tank drains and its pump starts and stops, and then silence. The well is a simulation
in the build tool; nothing is connected to a controller.

```
cargo xtask well                    # on the verified kernel: the reads, and no other byte
cargo xtask well-debug              # on the debug kernel: the outside program says the well's
                                    # level and pump each round
```

Stage 1's Guard off: the guard is stopped, by stopping QEMU, with the simulated controller
holding each count of a frame's bytes, 36 boots, and each well then runs two days of its own time.
The bench's controller is to keep the tank between its levels, and two controllers made to
depend on the guard are to lose it (`../docs/pump-guard.md`, "Stage 1's Guard off").

```
cargo xtask guard-off               # a line for each stop: each tank's lowest and highest level
```

## Step 2, begun: the systems for the board

```
cargo xtask board                   # step 0's: target/xtask/star64/verified/image.uimage
cargo xtask board step1             # step 1's: target/xtask/star64/verified/step1/image.uimage
cargo xtask board guard1            # the pump guard's:
                                    # target/xtask/star64/verified/guard1/image.uimage
cargo xtask board guard1-takeover   # its Takeover's:
                                    # target/xtask/star64/verified/guard1-takeover/image.uimage
cargo xtask board guard1-breached   # the Takeover's control's, on the verified kernel alone:
                                    # target/xtask/star64/verified/guard1-breached/image.uimage
cargo xtask board-debug [step1 | guard1 | guard1-takeover]
                                    # the same on the debug kernel, which prints, under star64/debug
cargo xtask board-check <system> <verified | debug> <file>
cargo xtask board-guard guard1 <verified | debug> <silences | page> <serial port>
                                    # with the guard's image in the board's RAM and U-Boot at
                                    # its prompt: take the timer out of reset, start the image
                                    # and play its controller over the port
cargo xtask board-guard guard1-takeover verified silences <serial port>
                                    # the same with the Takeover's image, on the verified kernel
cargo xtask board-guard guard1-takeover debug tries <serial port>
                                    # on the debug kernel: start the Takeover's image and hold
                                    # the port to the kernel's report of each thread's try
cargo xtask board-guard guard1-breached verified breach <serial port>
                                    # the control: start its image, and pass when the byte its
                                    # thread stores at the port comes down the line
cargo xtask firmware                # the board's firmware, OpenSBI and U-Boot, from source:
                                    # target/xtask/firmware/u-boot/spl/u-boot-spl.bin.normal.out
                                    # and target/xtask/firmware/u-boot/u-boot.itb; it loads nothing
```

It builds seL4 for its `star64` platform, which has the VisionFive 2's chip, with step 0's options,
and refuses it if it names RAM past the board's first 4 GB; then rust-sel4's loader and initializer
and the partition for that kernel, holding the description to its policy on that platform; then
the image as `bootm` takes it (`xtask/src/uimage.rs`). On the Mac, with the sources fetched and that
kernel built before, step 0's took 28 s (2026-12-25). It loads nothing. `board-check` holds a
recording of the board's serial port, from where U-Boot last started an image, to what `test` or
`debug` holds a QEMU run to.

Step 0's, loaded into the board's RAM on 2026-12-25, it printed, after OpenSBI's, U-Boot's and the loader's
lines, the three step 0 prints on QEMU (`../lab/records/2026-12-25-vf2-step0-boots.toml`):

```
tentzhen-step0: fault handler waiting
tentzhen-step0: fp probe start
tentzhen-step0: fp probe stopped: illegal instruction (cause 2) at the probe's address
```

The image loaded before it, without the change to the loader's page tables, printed nothing after the
loader's `Entering kernel` (`../docs/riscv-computer.md`, "Step 0's first load").

Step 1's was loaded on 2026-12-25, on the debug kernel and then on the verified one
(`../lab/records/2026-12-25-vf2-step1-on-the-board.toml`). On the debug kernel both partitions say
they are up, and the kernel reports each of b's reads of a's pages stopped, and 31 of its 32 counter
reads. On the verified kernel a says it is up, and nothing shows what b did. On the debug kernel
b's read of `time` returns, so `board-check` refuses that recording
(`../docs/riscv-computer.md`, "Step 2 has begun"). The board's description differs from QEMU's in
where a's two marked pages are, 0x60000000 and 0x80000000 (`Places`, `system/src/lib.rs`).

Under newer firmware that read is stopped (`../lab/records/2026-12-25-vf2-newer-firmware.toml`).
With both boot switches (RGPIO_0 and RGPIO_1) at H, the chip's boot ROM waits on the serial line.
It takes U-Boot's first stage, `spl/u-boot-spl.bin.normal.out`, by XMODEM, and that takes
`u-boot.itb`, OpenSBI and U-Boot, by YMODEM (U-Boot's `doc/board/starfive/jh7110_common.rst`, at
55084065). Nothing is written. With the switches back at L the board is to start from its flash
as before, which has not been done since. U-Boot's commands below then load an image as they did.
The firmware was OpenSBI v1.8.1 and U-Boot v2026.10 (`starfive_visionfive2_defconfig`), built by
hand on the Mac, before the build tool built its own:

- OpenSBI by clang and lld, since Homebrew's `riscv64-elf-ld` makes no position-independent
  executable, which OpenSBI's build asks for.
- U-Boot by `riscv64-elf-gcc`, its main part linked by lld for the same reason.
- U-Boot's first stage linked by GNU ld. lld puts `.got` after the end of the first stage's
  image (`_image_binary_end`, at `_end`), where the first stage looks for its device tree, and a
  first stage linked that way printed nothing on the board.

`cargo xtask firmware` builds the same two sources (`xtask/src/firmware.rs`). One compiler and one
linker, neither LLVM's, make the firmware's own code; the linker itself and U-Boot's build programs
are compiled by the computer's own `cc`, on the Mac Apple's clang. Its files are other bytes than
the hand-built ones. The two the Mac built on 2026-12-25, before the change to OpenSBI's script
below, started the board from RAM once, and under them step 1's debug image, loaded once, ran with
each of b's 32 counter reads stopped (`../lab/records/2026-12-25-vf2-build-tool-firmware.toml`). The
two it builds since did the same, in one load of each
(`../lab/records/2026-12-26-vf2-recorded-firmware.toml`). It fetches OpenSBI (74434f25) and U-Boot
(55084065), and builds:

- A linker, GNU ld for `riscv64-linux-gnu`, from binutils 2.47's source archive, fetched with
  `curl`, checked against its sha256 and unpacked with `tar`, under `target/xtask/tools/`. It
  makes position-independent executables, and in the first stage it linked nothing is after
  `_image_binary_end`.
- OpenSBI with `riscv64-elf-gcc`, with one change of ours (`change_tables_script`): its
  `scripts/carray.sh` writes each of its tables in the order its makefile lists the entries, where
  it left the order to awk, and the Mac's build and the gate's made two OpenSBIs
  (`../docs/riscv-computer.md`, "Step 2 has begun"). Its build links through GCC, which runs the
  linker it was built with whatever it is told, so GCC is given `board-firmware/ld-wrapper.sh` as
  its `-wrapper`, which runs that linker in its place. The build is told its version, v1.8.1, the
  tag that names the commit: it would ask git, and the one commit fetched has no tag, so its banner
  would say v1.8.
- U-Boot with `riscv64-elf-gcc` and that linker, from `starfive_visionfive2_defconfig` with two
  options changed (`U_BOOT_OPTIONS`), and with the Python packages `board-firmware/` pins.

U-Boot's build stamps one fixed time, its commit's (OpenSBI's, as built here, reads none), and the
build tool refuses files that are not the bytes it records (`FIRST_STAGE_SHA256`,
`SECOND_STAGE_SHA256`); a refusal lists the second stage's parts, each with its hash. U-Boot writes
the compiler's and the linker's own version lines into the second stage, so a GCC by another prefix
makes other bytes. The builds are given the shell's environment, and their makefiles read more of it
than the build tool sets; what that does was not tried. It needs, beyond the tools below: `awk` and
`bash`, which OpenSBI's scripts run, and `bison` and `flex`, which U-Boot's build runs, at whatever
version the computer has; GNU make 4 or later, found as `gmake` or `make`, at whatever version that
is; on the Mac, Homebrew's `coreutils` and `openssl@3`; on Ubuntu, `libssl-dev`. The Mac's own
`make` is 3.81, which was not tried: the builds here were run with GNU make 4.4.1, built from GNU's
source archive and put on the `PATH` by hand (Homebrew's formula `make` is not installed here, and
was not tried). On the Mac, from an empty `target/xtask/firmware/`, with the sources fetched and the
linker built, the test that builds it took 36 s in one run (2026-12-26), and ran `awk` 15 times,
`bison` and `flex` twice each and `bc` not at all, counted by stand-ins put first on the `PATH`.

`image.elf`, beside each, is the same image as an ELF. In step 0's build of 2026-12-25, addresses
physical:

| what | where |
|---|---|
| OpenSBI, which the board has running already | 0x40000000 to 0x4007ffff |
| seL4, which the loader copies there | 0x40200000 to 0x40223fff |
| the loader with the rest inside it, where `bootm` copies it | 0x40264000 to 0x402ac1af, entered at 0x4026622c |
| the device tree `bootm` hands to the loader | from 0x46000000 |
| the image, header first, before `bootm` | from 0xa0000000 |
| U-Boot, while it runs | from below 0xfff45000 to 4 GiB |
| the initializer, which the loader copies there | 0x13ffce000 to 0x13fffffff |

What is typed at U-Boot's prompt, as it was for each load, and only with Jon's approval, each time
(`../docs/riscv-computer.md`, "Rules for the board"):

```
loady 0xa0000000
iminfo 0xa0000000
fdt move ${fdtcontroladdr} ${fdt_addr_r} 0x20000
bootm 0xa0000000 - ${fdt_addr_r}
```

`loady` takes the image over the serial line, by YMODEM; `iminfo` checks its two checksums. `bootm`
wants a device tree, and stops without one (`boot_prep_linux`); `fdt move` makes it a copy of
U-Boot's own, because the board's `fdt_high` makes `bootm` change the tree where it is
(`boot_relocate_fdt`), and U-Boot is still using its own. The loader reads that tree and does nothing
with it but say so; seL4 gets the one it was built with.

## Step 3, begun: time

Three partitions from one program (`step3/`), in three domains, which the schedule runs for 5, 3
and 2 of the kernel's 2 ms ticks. The first measures its own turns from inside (`turns/`), and
the build tool holds what it measured to the schedule of the description the image was built from
(`../docs/riscv-computer.md`, "Step 3 has begun").

```
cargo xtask test step3              # on the verified kernel, on QEMU: fifty rounds, each turn
                                    # and wait held to the schedule; prints what was measured
cargo xtask debug step3             # the same on the debug kernel
cargo xtask board step3             # for the board: target/xtask/star64/verified/step3/image.uimage
cargo xtask board-debug step3       # the same on the debug kernel, under star64/debug
cargo xtask board-turns step3 <verified | debug> <serial port>
                                    # with step 3's image in the board's RAM and U-Boot at its
                                    # prompt: take the timer out of reset, start the image, and
                                    # hold the 3,000 turns it measures to the schedule
cargo xtask board-check step3 <verified | debug> <file>
                                    # hold a recording of such a run to the same
```

On QEMU the run's time is QEMU's count of instructions (`-icount shift=0 -rtc clock=vm`), so it
shows the kernel keeping its schedule and not how long a real machine takes. What the last run
printed is kept as `target/xtask/<kernel>/step3/qemu.log`. On the Mac, with the kernel built
before, `cargo xtask test step3` printed (2026-12-27):

```
50 turns of a's, and in each round b's count rose and c's; a kernel tick is 2 ms
a ran 10.000298 to 10.000456 ms a turn; its schedule says 5 ticks, 10 ms
a waited 10.002522 to 10.002922 ms between two turns; its schedule says 5 ticks, 10 ms
a round took 20.003106 ms on average; the schedule's is 20 ms
the longest between two of a's readings inside a turn: 0.000814 ms
b's count rose 1.4999 to 1.5002 times c's; their turns are 3 ticks and 2
gaps inside a's turns from 0.000064 ms: 6327311
gaps inside a's turns from 0.000256 ms: 1
gaps inside a's turns from 0.000512 ms: 200
```

`board-turns` loads nothing. It types what `board-guard` types to start an image: U-Boot's CRC-32
of the image in RAM, which is to be the built one's, the one word of the chip's reset controller
that takes the timer out of reset, and the start. On the board, with the verified kernel's image
in RAM, it printed (2026-12-27, one run,
`../lab/records/2026-12-27-vf2-step3-turns-on-the-board.toml`):

```
3000 turns of a's, and in each round b's count rose and c's; a kernel tick is 2 ms
a ran 10.000292 to 10.000750 ms a turn; its schedule says 5 ticks, 10 ms
a waited 10.004792 to 10.005125 ms between two turns; its schedule says 5 ticks, 10 ms
a round took 20.005501 ms on average; the schedule's is 20 ms
the longest between two of a's readings inside a turn: 0.002167 ms
b's count rose 1.4999 to 1.5002 times c's; their turns are 3 ticks and 2
gaps inside a's turns from 0.000333 ms: 82436335
gaps inside a's turns from 0.000667 ms: 21
gaps inside a's turns from 0.001333 ms: 12001
the measuring took 60.027 s by a's clock, and 60.032 s by this computer's
```

## Step 4, begun: 9P between partitions

9P's messages are not in this workspace: `../firmware/ninep`, in the repo's own workspace, reads
a 9P2000 message from a frame and writes one into a buffer, with no allocation, carries a frame
from one partition to another through a page of RAM, and answers one client's requests as a
server. `../firmware/console` is the console, a 9P server that holds the serial port, and the
script its clients run (`../docs/riscv-computer.md`, "Step 4 has begun"). The reader of a frame
is `../firmware/ninep/src/reader.rs`, which Verus proves and `../trusted-base.toml` counts as
proved code; the rest of that crate that is built is counted there as code that nothing proves.
From the repo's root:

```
cargo test -p tentzhen-ninep                 # its tests, on frames Plan 9's own C writes
cargo test -p tentzhen-ninep -- --ignored    # fetches Plan 9's converters, builds them with cc
                                             # around firmware/ninep/plan9/driver.c, and holds
                                             # the tests' frames to what they write
cargo test -p tentzhen-console               # the console and its two clients, on the host
cargo kani -p tentzhen-ninep                 # Kani 0.68.0, to the bounds each harness says;
                                             # it takes minutes, and gigabytes of memory
verus --crate-type=lib --edition=2024 firmware/ninep/src/lib.rs
                                             # Verus 0.2026.07.12.0b42f4c, its makers' build
                                             # (github.com/verus-lang/verus, releases), with
                                             # rustup's 1.96.0 toolchain: the proof of the
                                             # reader. It ends "125 verified, 0 errors"
```

Here, three partitions from one program (`step4/`), in three domains of a kernel tick each: the
console, and two clients, b and c, which hold no device and share two pages each with the
console and nothing with each other. The clients speak 9P to the console through those pages,
and say what it answered them by writing lines to its file `cons`; the console puts each line
out under the mark of the channel it came by. What each channel shows is in the description
(`system/src/lib.rs`, `STEP4_SHOWS`), which tells the console's thread in one register, and
tells each client's thread its letter; the policy names each client's namespace
(`system/step4-policy.toml`), and the check holds the description to it. `step4-turned` is the
control: the same program, under a description and a policy
(`system/step4-turned-policy.toml`) that give the two clients each other's files.

```
cargo xtask test step4              # on the verified kernel, on QEMU: each client's lines are
                                    # to be its name and its view's; prints them
cargo xtask debug step4             # the same on the debug kernel
cargo xtask test step4-turned       # the control, on the verified kernel alone: c is to say
                                    # what b says in step 4's, and b what c says
cargo xtask board step4             # for the board: target/xtask/star64/verified/step4/image.uimage
cargo xtask board-debug step4       # the same on the debug kernel, under star64/debug
cargo xtask board-exchange step4 <verified | debug> <serial port>
                                    # with step 4's image in the board's RAM and U-Boot at its
                                    # prompt: start the image, and hold what the port gives to
                                    # the same
cargo xtask board-check step4 <verified | debug> <file>
                                    # hold a recording of such a run to the same
```

What the machine put out in the last run is kept as `target/xtask/<kernel>/step4/qemu.log`. On
the Mac, after the lines of its build, `cargo xtask test step4` printed (2026-12-28):

```
b| name: b
c| name: c
b| root: cons hello
c| root: cons
c| walk hello: file not found
b| read hello: hello, from the console
c| open cons to read: permission denied
b| open cons to read: permission denied
c| create new: permission denied
c| two lines in one write
c| console: not the console's line ?[2J
c| done
b| create new: permission denied
b| two lines in one write
b| console: not the console's line ?[2J
b| done
```

Each client's first line is the letter the description told its thread, and the mark before it
is the console's for the channel the line came by: a run in which the two differ is refused.
b's channel shows `cons` and `hello`, and c's `cons` alone: c's walk to `hello` is refused. The
two clients' lines come in the order their turns fall, which a run is not held to. Each client's
line before its last it wrote as the second line of one write, made up as a line of the console's
own with an escape in it: the console put it out under the client's mark, the escape's first byte
as `?`.

`cargo xtask test step4-turned` printed, the same day:

```
b| name: b
c| name: c
b| root: cons
c| root: cons hello
b| walk hello: file not found
c| read hello: hello, from the console
b| open cons to read: permission denied
c| open cons to read: permission denied
b| create new: permission denied
b| two lines in one write
b| console: not the console's line ?[2J
b| done
c| create new: permission denied
c| two lines in one write
c| console: not the console's line ?[2J
c| done
```

`board-exchange` loads nothing, and gives U-Boot no word to write: it types U-Boot's CRC-32 of the
image in RAM, which is to be the built one's, and the start, for which U-Boot copies its device
tree and the image within RAM. The control is not built for the
board. On the board, with the verified kernel's image in RAM, it printed (2026-12-28, one run, at
main 9a96271, `../lab/records/2026-12-28-vf2-step4-as-merged-on-the-board.toml`):

```
b| name: b
c| name: c
b| root: cons hello
c| root: cons
c| walk hello: file not found
b| read hello: hello, from the console
c| open cons to read: permission denied
b| open cons to read: permission denied
c| create new: permission denied
b| create new: permission denied
c| two lines in one write
c| console: not the console's line ?[2J
b| two lines in one write
b| console: not the console's line ?[2J
c| done
b| done
```

Two earlier programs ran there before it, once each, on the same day. The first had its console's
views in the console's own code, and its clients said no name: it printed the same lines but the
names (`../lab/records/2026-12-28-vf2-step4-exchange-on-the-board.toml`). The second, from before
the reader was proved and a review changed the console and 9P's code, printed the same sixteen lines
in another order
(`../lab/records/2026-12-28-vf2-step4-namespaces-on-the-board.toml`).

## Tools

On the Mac, from Homebrew: `brew install cmake ninja dtc uv riscv64-elf-gcc qemu`. Then
`rustup toolchain install`, run in this directory, installs the compiler `rust-toolchain.toml`
names, as the Quality Gate does. The versions step 0's tests ran with, on 2026-12-02, and
binutils', read on 2026-12-03 (a run writes them to `target/xtask/verified/versions.txt`). Homebrew
installs the version it has then, and by 2026-12-03 it had moved QEMU on to 11.1.4. The Quality Gate
uses these versions of all but git, and fails unless its run records them (below);
`the_gate_builds_project_7_s_tools_at_the_versions_its_readme_names` (`crates/repo`) holds the gate
to this table:

| tool | version |
|---|---|
| git | 2.54.0 (Apple Git-157) |
| cmake | 4.4.5 |
| ninja | 1.13.2 |
| dtc | 1.8.1 |
| uv | 0.13.7 |
| riscv64-elf-gcc | 16.2.0 |
| riscv64-elf-ld | 2.47 (binutils; it reports 2.47.20260726) |
| qemu-system-riscv64 | 11.1.3 |
| rustc | 1.101.0-nightly (41089d07a 2026-10-27) |

The build also loads a libclang, as rust-sel4's `sel4-sys` builds, and a run doesn't record which.
On 2026-12-03 a build of the partition with `DYLD_PRINT_LIBRARIES=1` loaded the one in Apple's
Command Line Tools (`/Library/Developer/CommandLineTools/usr/lib/libclang.dylib`), whose `clang`
reports Apple clang version 21.0.0 (clang-2100.4.1.1). From the same Command Line Tools, `cc` links
what runs on the Mac: rustc's linker there is `cc` (its host target's `linker-flavor` is
`darwin-cc`), Apple clang 21.0.0, with `ld` ld-27106.1 (2026-12-03).

The build tool looks for the GCC as `riscv64-elf-gcc`, then `riscv64-unknown-elf-gcc`, unless
`CROSS_COMPILER_PREFIX` names another prefix.

On Linux, the Quality Gate shows the way, on Ubuntu 24.04 (`../.github/workflows/quality-gate.yml`,
its steps "Project #7's tools, built from their sources" and "Project #7's QEMU tests"): it builds
binutils, GCC, dtc and QEMU from their makers' source archives at the versions above, unpacks
CMake's, Ninja's and uv's own Linux builds, checks each archive against its sha256, and installs
Ubuntu's `libxml2-utils` and LLVM 18's libclang, which `LIBCLANG_PATH` names, and for the
firmware's build Ubuntu's `bison`, `flex` and `libssl-dev`. It runs the host tests
on every pull request, and the QEMU tests on main and on a pull request that changes this folder,
`firmware/pump-guard/`, the root `Cargo.toml`, `.github/`, a `.cargo` folder at the root or
`.gitattributes` (`../docs/architecture.md`, "Rules").
On GitHub's four-core runner, building the tools took 25 minutes in a trial of the same builds and
18 in the gate run of the pull request that added these steps (#85), and the QEMU tests' step 5.5
and 3.7 (2026-12-03); the gate keeps the tools it built in its cache, and the next run restored
them in 10 s.
