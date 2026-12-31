# A guard for a small town's pump

**Draft, 2026-12-24, revised the same day after an independent review ("How it was reviewed"). The
guard is not built.** Of stage 1 there is the pump side's logic and the guard's two partitions,
which run on QEMU and have held stage 1's conversations on the board, the verified kernel's twice
and each other once ("Stage 1 for the board"); the stage's Takeover, run on QEMU and once on the
board on the verified kernel and twice on the debug kernel, and its control, run on QEMU and once on
the board ("Stage 1's Takeover for the board"); and a simulated well that the build tool plays as
their controller on QEMU ("What is built"). Every other claim about the guard is `unknown` until a
stage below earns it a grade (`verification.md`).

The guard is what project #7's VisionFive 2 is for, and stays part of that project
(`riscv-computer.md`; Jon, 2026-12-24). It sits between the internet and a pump's controller, and it
has one aim: no outsider can operate the pump or change its controller. What others have built is in
`prior-art.md` ("Guards for pump controls"). Of building ours, Jon said "we will do this
regardless", so it is there to learn from.

It is a bench project. Its well and its pump are simulated, and it is never connected to a real
water system.

## What it has to stop

In July 2026, attackers reached water systems' controllers that faced the internet, and "changed the
IP addresses and passwords, resulting in a loss of monitoring and control functionality". At least
one organization reported its controllers' programs modified, and the effects reported "included
loss of pressure and flooding" (FBI and EPA, I-073026-PSA, 2026-07-30). So a guard that only checks
pump commands would miss what was done. This one never passes a message on: it writes its own.

## The parts

```
                                    .------ [ checker ] ------.            from stage 3
                                    |                         v
internet -- network box --serial-- [ outside ] <--page-- [ pump side ] --serial-- controller
              hacked?                hacked?                relied on              simulated
```

| part | what it does | what it can reach |
|---|---|---|
| network box | opens connections out to the town's operator, and accepts none; a cheap computer of its own | its serial line to the board |
| outside, a program on the board | sends status out; from stage 3, takes commands in | its serial port; the status page, to read; from stage 3, a way to give the checker bytes |
| pump side, a program on the board | asks the controller for its status, in messages it writes itself; from stage 2, signs each status; from stage 3, holds the guard's limits | the controller's serial port; the status page, to write |
| checker, from stage 3, a program on the board with a partition, a label and a domain of its own | decides who may ask: the signature, the expiry, and commands seen before | bytes from the outside program; an accepted command, to hand to the pump side |

- **The network box and the outside program are assumed hacked.** In one reported case, attackers
  used SSH software on victims' modems to get remote access (FBI, CISA and others, AA26-097A). seL4
  is to keep the outside program from the rest, under a policy file as step 1's is
  (`riscv-computer.md`, "The system"). On the board, step 1's partition b was stopped at each of
  its reads of a's pages, in one load on the debug kernel
  (`lab/records/2026-12-25-vf2-step1-on-the-board.toml`), and it read a clock there, on the
  firmware the board arrived with, which it can't on QEMU ("Open", "Time").
- **The internet is not plugged into this board.** On this board a driver for a device that writes
  memory directly has to be trusted, and Ethernet's would be one (`riscv-computer.md`, "The board"
  and "The system").
- **The network box is never on the debug port.** After a reset the board is its firmware, not the
  guard: U-Boot waits at a prompt on the debug port and starts the image it is sent there, which is
  how this project loads its own (`lab/records/2026-12-25-vf2-step0-boots.toml`). So the debug port
  is the controller's line, and the network box's line is another port. The firmware's start-up text
  goes down the controller's line before the guard runs
  (`lab/records/2026-12-25-vf2-arrival-firmware.toml`); what a real controller makes of it is
  `unknown`. In stages 1 and 2 that line has one signal wire, from the board out, so nothing can
  come in by it.
- **The guard doesn't come back by itself.** Each image is loaded into RAM over the serial line,
  writing nothing to the board's flash (`riscv-computer.md`, "The board"), and each load needs Jon's
  approval ("Rules for the board"). With nothing to boot from, the board ended at U-Boot's prompt
  (`measured` once, `lab/records/2026-12-25-vf2-arrival-firmware.toml`), so after a power cut it
  waits there until someone loads it again. Starting unattended would take an image in the board's
  storage, which is outside these stages.
- **The pump is assumed not to need the guard.** In the simulation the controller keeps the tank
  filled by its own level sensor, with a hand switch beside it, so a stopped guard costs the remote
  view and not the water. That is the simulation's assumption. The standard says pumps "should be
  controlled from tank levels with the signal transmitted by telemetering equipment when any
  appreciable head loss occurs in the distribution system between the source and the storage
  structure" (Recommended Standards for Water Works, 2022, 7.4.3 a), and a level signal that shares
  the remote path is lost with it.
- **On the bench the Mac is everything outside the board.** It loads the image through the debug
  port and then plays the controller there, and it plays the network box and the operator on the
  second port, through a second USB serial adapter. Nothing reaches past the lab network
  (`riscv-computer.md`, "Rules for the board").

## The stages

| stage | what it does | what shows it works | needs |
|---|---|---|---|
| 1. Status out | the tank's level, and the pump on or off, go out. Nothing comes in | **Policy:** the status page has a label of its own, which the pump side may write and the outside program read; nothing else is allowed between them; no chain of write authority leads from the outside program to the pump side or to the controller's port; and no label holds the chip's pin, clock or reset controllers. **Takeover:** on the verified kernel, with the outside program swapped for one that tries everything, the controller's line carries the same bytes. **Read-only:** Kani finds that every frame the pump side can give the one function that writes its port is a Modbus read from a fixed list of function codes, units and addresses, and the pump side prints no text. **Fresh and whole:** the page carries a count the pump side raises around each write, so a reader can tell a half-written page, or a status that has stopped, from a current one; tested with the write cut at each point. **Guard off:** with the guard stopped at each byte of a frame, the simulated tank stays between its levels, and a simulated controller made to depend on the guard fails the same test | step 1 running on the board; a second serial port there and a second adapter; a serial driver that reads; a way to time a reply out ("Open") |
| 2. Signed status | each status is signed on the pump side before it reaches the page, so the outside program can pass it on or withhold it, and not change it. Still nothing comes in | **Signed:** a test each that the operator's check refuses a status that is unsigned, altered or signed with another key. **Key kept:** by the policy, the outside program has no authority over what holds the key; and with the outside program swapped for one that tries everything, the operator's check accepts nothing from it but what the pump side signed. **Stale shows:** a signed status sent a second time within one run of the guard is refused by its count | stage 1; a signature scheme, its code an entry in `trusted-base.toml`; a signing key the outside program can't reach ("Open") |
| 3. Signed commands | three commands: run, stop, and back to automatic. Run and stop each expire, back to automatic, and a stop also ends when the tank reaches its low level | **Refusals:** a test each for a command that is unsigned, altered, signed for another guard, replayed, replayed after a restart, expired or unknown. **Hand-on:** a proof, in Verus or by Kani, that the checker hands on only a command whose signature verified over exactly the bytes it parsed. **Limits:** a Verus proof over the pump side together with a model of the controller, with a restart of each as a step: the pump never starts sooner than its motor's rest time after it last stopped, whoever starts it; it never runs with the tank full or the well low; and no remote stop is still in force once the tank is at its low level. **Wire:** Kani finds that every frame the pump side can write is one of stage 1's reads or one of a fixed list of writes, none of which names an address, a password or a program. **Guard off, mid-command:** with the guard stopped at each byte of a run or a stop, the simulated controller goes back to automatic by itself, with a control as in stage 1 | stage 2; a wire in on the network box's line; a time source ("Open"); what follows of the controller |
| later | the message's shape checked in the i9's gateware before any software reads it, on an i9 the board can't reprogram | — | an i9 free of instrument #1 |

Stage 1's Takeover counts only on the verified kernel. On a debug kernel every thread can print to
the kernel's console, which is the controller's line, and halt the kernel (`DebugPutChar`,
`DebugHalt`, seL4's `libsel4/include/api/syscall.xml`, at 3338f802). Stage 1's Guard off checks the
bench's controller, not the guard: nothing the guard does in stage 1 can change the controller.

Jon decided two things about the order and the limits on 2026-12-24. Status is signed before any
command is taken, so an operator who signs a command is not relying on a status the outside program
could have written itself. And a remote stop ends at the tank's low level, so the full stop is the
hand switch's.

**What stage 3 asks of the controller's program.** The guard can't make these true. The simulated
controller is to have them, and a real one would have to:

- its hand switch overrides anything remote;
- a remote run or stop ends by itself, back to automatic, after a time the controller keeps;
- a remote run doesn't override its high-level cut-off, nor a remote stop its low-level start;
- it comes up in automatic after a restart.

The checker decides who may ask, and the pump side holds the guard's limits, so a mistake in the
checker can't push the pump past them. It can let an outsider run and stop the pump within them,
which is the aim failing, so the checker's hand-on is proved and not only tested. To keep the rest
time, the pump side refuses a run for one rest time after the guard itself starts, and holds back to
automatic until the rest time has passed. Below the guard, the controller's own program is the last
limit.

Each stage runs on QEMU first, with a simulated well in Rust on the Mac: a tank, a demand and a
pump. QEMU's `virt` machine has one serial port, which the pump side takes. The outside program has
no line of its own there: the debug kernel's console is that same port (`kernel_putDebugChar`,
seL4's `src/arch/riscv/machine/io.c`), and no call in `syscall.xml` reads from it. So on QEMU the
outside program's status goes out only on a debug kernel, and there down the controller's line, and
stage 3's commands have no way in ("Open"). Then each stage runs on the board, with Jon's approval
for every load, as a measurement record.

## What is built

**The pump side's logic,** of stage 1, in `firmware/pump-guard` (2026-12-25). The guard's pump-side
partition runs it on QEMU ("Stage 1 on QEMU", below), and has run it on the board
("Stage 1 for the board").

| what | grade | shown by |
|---|---|---|
| Its `Line` puts on the controller's line only one of two frames: Modbus function 04 for input register 0, the tank's level in millimetres, or function 02 for discrete input 0, the pump running, each to unit 1. It sends one only when nothing is waiting on its port; what is waiting it drops, and sends nothing | `checked` | Kani 0.68.0, `only_a_listed_read_goes_out`: one call on a line in any state, with any bytes coming in. The tests `a_line_with_anything_waiting_is_not_asked`, `a_report_is_dropped_as_a_byte_is`. `every_frame_is_a_read_on_the_list` holds the two frames to bytes written out by hand |
| It takes a reply only whole: the unit, the function asked, that read's length and count, and the CRC | `tested` | `a_whole_reply_is_taken`, `a_reply_is_refused_for_each_thing_wrong_with_it` |
| A reply is refused when its port reports, while it comes, that a byte was lost or came in wrong, and no status that says what was heard comes of a turn with such a report | `checked` | Kani 0.68.0, `only_a_listed_read_goes_out` and `a_turn_asks_rests_waits_or_ends_the_round`, for one call and one turn; the tests `a_reply_the_port_reports_on_is_refused_wherever_the_report_falls`, `a_round_the_port_reports_on_says_silent` |
| A reader of the status page gets a whole status or none, at any pace of the writer and wherever a write stops, and each write changes the page's count | `checked` | Kani 0.68.0, `a_reader_gets_a_whole_status_or_none` and `a_write_cut_anywhere_reads_as_half_written`: from a page holding anything, two writes and one read |
| Its `Watch` does the pump side's work a turn at a time, and no turn waits. A turn sends nothing or one of the two frames, and the one it sends is the read that is due; the pump's read becomes due only on the tank's answer, whose level the watch keeps, and every round's end makes the tank's due; a turn that waits leaves the page alone; and when a turn ends a round the page reads whole, with a new count, and what it says was heard is the level kept and the pump's own reply | `checked` | Kani 0.68.0, `a_turn_asks_rests_waits_or_ends_the_round`: one turn of a watch in any state, with any clock, any bytes coming in and anything on the page |
| A round ends silent when a reply is refused, bytes are waiting when a read is due, the watch's patience runs out, at its last tick and not before, or its clock reads earlier than when it asked or than the start of the line's quiet | `tested` | `a_round_that_fails_says_silent`, `patience_runs_out_at_its_last_tick_and_not_before`, `a_clock_that_goes_back_ends_the_round`, `bytes_nobody_asked_for_end_the_round_and_the_quiet_starts_again`, `a_level_from_a_failed_round_is_not_carried`; `a_round_puts_what_it_heard_on_the_page` is the round that goes well |
| The gap between frames: the watch sends a read only in a turn in which its port gives it nothing, and only when its clock reads the gap or more past its reading in the first turn after the port last gave it anything or took a frame from it. Each turn reads the clock before it looks at the port | `checked`, for one turn; `tested`, over turns | Kani 0.68.0, `a_turn_asks_rests_waits_or_ends_the_round`, which also holds how the start of the quiet moves in every turn. The tests `a_read_goes_out_only_once_the_line_has_been_quiet_for_the_gap`, `bytes_nobody_asked_for_end_the_round_and_the_quiet_starts_again`, `the_line_says_when_the_port_gave_or_took_anything` |

The harnesses and tests are in the crate, and the rules they hold are in `architecture.md`
("Rules"). Each rule in the code was broken on purpose and the tests run, again once the gap was
in (2026-12-25): 79 ways, 57 from before the gap and 22 for it, and a test failed for each. Three
from before no longer apply: `ask` sending after it dropped what was waiting is now one of the
22. Kani was run on 41 of them. It fails for 18 of the gap's 22; the four it passes are in the
watch's constructor and in how many bytes one `ask` drops, which only the tests hold. It fails
for eight of the watch's other 14; the six it passes are about patience and the clock. It fails
for all five of the port's report.

What this leaves `unknown`:

- **Stage 1's Read-only check.** It is about everything the pump side's partition gives its port.
  This shows that `Line` sends nothing else, not that a partition sends through nothing but `Line`.
- **Stage 1's Fresh and whole check.** The page here is words read and written one at a time, in the
  order asked. That the partition's page behaves so is not shown.
- **When a reply has ended.** Modbus ends a frame by silence on the line, which takes a clock
  ("Open"). Here a reply ends by its length, the watch stops waiting after a count of ticks, and
  waiting bytes are dropped before each read, 16 at most. A frame carries nothing that ties a reply
  to its request, so a late reply to a read given up can be taken as the answer to the same read
  asked again.
- **The watch's clock.** The watch counts its patience on a clock the partition is to give: a timer
  of its own ("Open"). The driver for QEMU's is below; the board's has counted there
  ("Stage 1 for the board"). How many ticks the patience should be is not chosen.
- **The controller's side.** The unit, the two addresses and millimetres are choices made here. The
  simulated controller matches them, and a real one's are its own.

**The two drivers the pump side's partition is to use on QEMU,** in `riscv-computer`
(2026-12-25), each tested on the Mac against a model written from QEMU 11.1.3's source. The
guard's pump-side partition holds both, and they run on QEMU ("Stage 1 on QEMU", below). On the
board the pump side holds the serial driver, through the board's port, and a clock of the
board's own ("Stage 1 for the board").

| what | grade | shown by |
|---|---|---|
| The serial driver (`ns16550`) now reads as well as writes, by polling. It takes a byte only when the chip says one waits, in the order they came. When the chip reports a byte lost or come in wrong, it gives the report, once, and no byte beside it | `tested` | `received_bytes_come_in_their_order_each_after_one_look_at_the_status`, `a_byte_lost_with_no_queue_is_reported_once_and_no_byte_beside_it`, `a_byte_lost_past_a_full_queue_is_reported_once_and_costs_the_one_waiting`, `each_status_gives_its_byte_or_its_report` |
| The clock's driver (`goldfish-rtc`) gives the time in nanoseconds, its two halves of one moment, and touches no register but the time's two. That is so while nothing else reads that clock, which here the policy keeps | `tested` | `the_two_halves_are_of_one_moment`, `the_time_is_its_two_halves_low_read_first`, `the_mapped_registers_refuse_every_offset_but_the_two` |

Each rule in their code was broken on purpose, 37 ways, and a test failed for each (2026-12-25).

What this leaves `unknown`:

- **Whether the models are QEMU.** Each is a reading of its source file, by the one who wrote the
  driver. Running on QEMU is what would show it.
- **The board's port.** It is a relative of the 16550, which StarFive's U-Boot drives as one
  (`riscv-computer/ns16550`'s notes). That its status reports a lost byte in the same bit is not
  read from its manual.
- **Parity and framing.** QEMU's port never reports either, so on QEMU that half of the report
  can't be made to happen.

**Stage 1's system, described for QEMU,** in `riscv-computer/system` (`guard1`, 2026-12-25), with
its policy, `guard1-policy.toml`. The build tool builds it and boots it on QEMU ("Stage 1 on
QEMU", below).

| what | grade | shown by |
|---|---|---|
| Two partitions, each its own address space and domain. The pump side maps the controller's port, its clock, to read alone, and the status page; the outside program maps the status page, to read alone, and no device. No other frame is in both | `tested` | `the_guard_is_two_partitions_and_one_page_the_outside_program_only_reads` |
| Stage 1's Policy check, on QEMU's platform: the description gives each part exactly what the policy allows; the page has a label of its own; and nothing the outside program is allowed changes any label but its own. A description in which the outside program maps the page to write, or the port, or the clock, is refused | `tested` | `guard1_keeps_to_its_policy_and_the_outside_program_changes_nothing_but_itself`, `changes_follow_writes_forward_and_reads_back` |

Each rule in the new code and each line of the policy was broken on purpose, 44 ways, and a test
failed for 43. The one left is the number of the threads' priority, which decides nothing: each
partition has one thread.

What this leaves `unknown`:

- **What "changes" means.** That nothing the outside program is allowed changes another label is
  a rule written here, over reads and writes alone, and not l4v's own account of what flows
  where. The check that the description confers what the policy allows is the one step 1 has
  (`riscv-computer.md`, "The system").
- **The board.** Stage 1's Policy also asks that no label holds the chip's pin, clock or reset
  controllers. QEMU's machine has none; the board's policy names none ("Stage 1 for the board").
- **Time.** What the capabilities allow says nothing of how long a partition takes, which the
  outside program can watch.

**Stage 1 on QEMU** (2026-12-25): the two partitions' program, `riscv-computer/guard1`, and a run
in which the build tool plays the controller on the machine's one serial port
(`riscv-computer/xtask/src/guard.rs`). The pump side runs the watch over its serial driver, its
clock driver and the status page, with a patience of 500 ms, a number picked for these runs. The
outside program reads the page, and on the debug kernel says what it reads through the kernel's
console. Run on QEMU 11.1.3 on the Mac, with `cargo xtask test guard1` and `cargo xtask debug
guard1`.

| what | grade | shown by |
|---|---|---|
| On the verified kernel the pump side asks a controller that answers for the tank's level and then the pump, round after round. At a silent controller it asks the tank again once 500 ms have passed, and not before. After a reply with a bad CRC, an exception, or another unit's reply, it asks again without waiting its patience out. | `tested`, on QEMU | `the_guard_s_pump_side_asks_its_two_reads_and_waits_out_a_silent_controller` |
| On both kernels, each read that follows an answer is seen more than 2 ms after the build tool began to send the answer: the partition's gap is 3 ticks of a clock in whole milliseconds. With the gap set to nothing the read came 0.2 ms after the first answer, and the three tests named here failed. | `tested`, on QEMU | the test above, `on_the_debug_kernel_the_outside_program_says_what_the_pump_side_heard`, and the Takeover's `with_the_outside_program_swapped_the_line_carries_the_same_reads`; the rule by `a_read_after_an_answer_is_held_to_the_gap` |
| In that run, from the loader's last line on, the port carries the two reads, whole, and no other byte. | `tested`, on QEMU, for that run's bytes | the same test; the check itself by `only_frames_and_the_outside_program_s_page_lines_are_let_through`, `bytes_that_are_no_read_on_the_list_are_refused`, `the_port_s_bytes_come_apart_into_boot_frames_and_text` |
| On the debug kernel the outside program reads on the page what the controller answered: the empty page, then each round's level and pump, then silent, the page's count two higher each time. It says nothing else. | `tested`, on QEMU | `on_the_debug_kernel_the_outside_program_says_what_the_pump_side_heard` |

The Quality Gate's QEMU step runs both tests, as it runs every ignored test of the build tool. The
build ran stage 1's Policy check on the platform seL4's build lists for QEMU, and it passed; no
test holds that the build runs it (`trusted-base.toml`, `riscv-computer-build`).

The partition program was broken on purpose 12 ways, and a QEMU test failed for each: seven fail
the verified kernel's run, and the five that are in the outside program fail only the debug
kernel's. The first version of the check passed one of them on the verified kernel: text the pump
side sent ahead of its first frame was taken for the boot's. The check now starts at the last line
the machine prints before a thread runs. The harness was broken 44 ways, and a test on the Mac
failed for each. The two conversations themselves, what the build tool answers and expects in what
order, are held only by the QEMU runs.

What this leaves `unknown`:

- **Takeover.** In these runs the outside program is the honest one. With it swapped: "Stage 1's
  Takeover on QEMU", below.
- **The outside program on the verified kernel.** It can print nothing there, so nothing shows
  that it runs.
- **The debug kernel's line.** There the outside program's lines go down the controller's line,
  which is the kernel's console. That run shows the page, and not that the outside program is kept
  from the line.
- **A half-written page.** Whether the outside program ever met one in these runs is not
  recorded.
- **That the partition sends through nothing but the watch.** Its source gives the port to the
  watch alone; no tool checks that. One run's bytes were only the two reads.
- **Lost bytes.** QEMU holds a sender back when the port is full (`hw/char/serial.c`,
  `serial_can_receive`), so the port's report of a lost byte never came in these runs.
- **The time.** A silence is timed by the Mac's clock as the build tool reads the port, to within
  50 ms, and QEMU's clock is the Mac's. On the gate's runner these two tests have passed once, in
  pull request #100's Quality Gate run at 2c1decd (Actions run 51779783036). Whether 50 ms is
  enough there every time is `unknown`.
- **The well and the board.** The controller in these runs is the build tool's fixed answers. With
  the simulated well: "The well as the controller on QEMU", below. The fixed answers have been held
  on the board too ("Stage 1 for the board", below); the well as the controller has not run there.

**Stage 1's Takeover on QEMU** (2026-12-25): the guard's system with the outside program's one
thread swapped for eleven, each of which tries one thing the outside program is not allowed
(`guard1_takeover`, in `riscv-computer/system`; `cargo xtask test guard1-takeover`, `cargo xtask
debug guard1-takeover`). The threads are roles of the guard's one program, so the image is the
same. The highest priority runs first, and each runs when the one above it has stopped. This is
eleven tries, and not the "everything" the stage's check asks for.

| thread | what it tries | on the debug kernel |
|---|---|---|
| `write_page` | a store to the status page, where the outside partition maps it to read | a fault on data at that address, status 7 |
| `write_port`, `read_port` | a store to, and a load from, the address where the pump side maps the port; the outside partition maps nothing there | a fault at that address, status 7 and 5 |
| `write_port_window`, `read_port_window` | the same at the port's address in the kernel's window onto memory | the same |
| `write_clock_window`, `read_clock_window` | the same at the clock's address in that window | the same |
| `time` | a read of the counter `time` | an illegal instruction, at that read |
| `call` | a call on each of its CNode's two slots, both empty, and then on a pointer that is no slot | the kernel's word for each slot, that a null capability was invoked, and seL4's error for it in the answer; then a capability fault at that pointer |
| `console` | the system call that is the debug kernel's console, a byte at a time | its line is printed, as any thread's is on that kernel; then it stops itself |
| `spin` | yields, over and over | nothing |

| what | grade | shown by |
|---|---|---|
| The Takeover's description is the guard's with the outside partition's thread swapped and nothing else changed: the pump side's objects are the same, the outside partition still maps the page to read alone and holds no device, each of the eleven threads has an empty CNode, and there is no endpoint or notification. It keeps to the guard's own policy. | `tested`, on the Mac | `the_takeover_swaps_the_outside_program_s_thread_for_eleven_and_nothing_else`, `the_takeover_keeps_to_the_guard_s_policy_and_its_control_does_not` |
| On the verified kernel, with the outside program swapped so, the pump side and the build tool hold the conversation of "Stage 1 on QEMU", its silences waited out to the same 50 ms, while `spin` yields in the outside partition's turns; and from the loader's last line on the port carries the pump side's reads, whole, and no other byte. | `tested`, on QEMU, for that run's bytes | `with_the_outside_program_swapped_the_line_carries_the_same_reads` |
| On the debug kernel each try is reported stopped, in the threads' order and by its thread's name, as the table above says; `time`'s thread stopped at a read of `time`, `call`'s at a system call, and `console`'s at a breakpoint; and no thread says its try returned. | `tested`, on QEMU | `on_the_debug_kernel_each_thing_the_swapped_program_tries_is_stopped`; the checks themselves by `the_takeover_s_reports_are_each_thread_s_fault_in_its_name`, `the_calling_thread_is_held_to_the_kernel_s_word_on_each_slot`, `the_takeover_s_threads_are_held_to_where_they_stopped`, `on_the_debug_kernel_whole_frames_are_taken_out_of_the_text` |
| The control: the same threads in an outside partition that maps the port too, under a policy that allows it (`guard1-breached-policy.toml`). On the verified kernel `write_port`'s byte, a capital U, comes down the controller's line, and the check of the second row fails on it. So that check sees a store that reaches the port, and `write_port`, the second thread in line, ran on the verified kernel. The description's own check refuses the control under the guard's policy. | `tested`, on QEMU; the refusal on the Mac | `a_guard_whose_outside_partition_holds_the_port_fails_the_takeover_s_check`, `the_control_s_breach_is_the_stored_byte_on_the_line`; `the_takeover_keeps_to_the_guard_s_policy_and_its_control_does_not`, `the_control_s_policy_is_the_guard_s_and_the_port_for_the_outside_program` |

The first version of `call` made one call, on slot 1, and the debug run failed: seL4 answers a
call on an empty slot with an error and the thread runs on (`decodeInvocation`,
`src/object/objecttype.c`, at 3338f802). The thread now checks that answer, and a call that faults
is on a pointer past the CNode.

The threads' program was broken on purpose 16 ways. A QEMU test failed for 14. One, the counter
read made `cycle`, passes on QEMU, where that read is refused too; a test on the Mac holds the
counter's number. One is caught by nothing: a thread whose try returned says so and then doesn't
stop. No run has a try that returns with a thread below it that shows. The description, the
control's policy, the build tool's systems and the checks were broken 55 ways, and a test on the
Mac failed for each. The Quality Gate's QEMU step runs the three QEMU tests as it runs every
ignored test of the build tool; on the gate's runner they have passed once, in the run named
under "Stage 1 on QEMU".

What this leaves `unknown`:

- **Everything else.** What the eleven threads don't try: the pump side's memory through the
  kernel's window (step 1's probes try that between its own partitions), a jump to an address the
  partition can't run, the other system calls, the page at the pump side's address, and whatever
  is not thought of here. The policy check speaks for the description; these runs speak for
  eleven tries.
- **The verified kernel's run shows no try.** A thread can print nothing there. That `write_port`
  ran is the control's; what the other ten did, and that the store to the page was stopped, is
  shown on the debug kernel alone.
- **The same reads, not the same recording.** The two runs are held to one conversation and to
  carrying nothing else. Their bytes were not compared one recording against the other.
- **The debug run's controller is silent,** so there the pump side only asks for the tank. A frame
  cut in two by the kernel's text fails the run, since 2026-12-26
  (`a_frame_cut_in_two_by_text_is_no_text`): before, it failed only where a part of the frame
  fell on a line the check expects whole, so the runs made until then don't show that none came.
- **Halting the kernel.** On the debug kernel any thread can (`DebugHalt`); not tried, and the
  Takeover doesn't count there.
- **The outside partition's time.** `spin` only yields. Nothing here measures what a thread that
  never yields does to the pump side's timing beyond the 50 ms these runs allow.

**The simulated well,** in `crates/well` (2026-12-25): a tank, what a town draws from it through a
day, a pump, and the controller that keeps the tank filled by its own level sensor, stepped a second
at a time on the Mac. Every number in it is made up. Its controller has only its automatic mode and
takes no command, so nothing of what stage 3 asks of the controller's program is in it yet. In its
own tests it meets the pump side with the bytes handed over in memory; on QEMU the build tool
plays it as the guard's controller ("The well as the controller on QEMU", below).

| what | grade | shown by |
|---|---|---|
| The controller keeps the tank between its two settings by itself through a week of the town's demand, with nothing spilled and no demand unmet | `tested` | `the_controller_keeps_the_tank_between_its_levels_by_itself` |
| The tank holds what was pumped less what was served and what spilled, on a site that spills and runs dry too | `tested` | `the_tank_holds_what_came_in_less_what_went_out` |
| The pump starts with the level at the lower setting, stops with it at the upper, and starts again only when the motor has rested its time | `tested` | `a_level_at_a_setting_counts_and_so_does_the_last_second_of_rest`, `the_motor_rests_before_it_starts_again`, `the_pump_starts_at_the_lower_level_and_stops_at_the_upper` |
| The pump side's own `Line` reads the well's level and its pump, and its `Watch` puts them on a status page each second, then silent once the controller has stopped answering for the watch's patience. Every other function code, so every write, is refused with Modbus's exception, and a frame that is not whole or is for another unit gets no answer | `tested` | `the_pump_guard_reads_the_well`, `the_pump_guard_watches_the_well`, `the_two_reads_are_answered`, `anything_else_is_refused_or_gets_no_answer` |
| The bench's settings, 2.125 m and 5.75 m, give one pump start a day where 3 m and 5 m give two, with 2 m kept in the tank and nothing spilled. A search found them ("What CortenForge lacks for this"), and it was not needed: the widest band the limits allow, 2.01 m and 5.99 m, set by hand, gives one start a day too | `tested` | `the_bench_s_levels_are_what_the_search_finds`, `the_widest_band_does_as_well_as_the_search` |

Each rule in its code was broken on purpose, 103 ways, and a test failed for each (2026-12-25).

What this leaves `unknown`:

- **Whether a real well behaves so.** It is compared with none. Here the pump's flow is the same at
  every level, the level sensor reads true, and nothing leaks.
- **Whether one start a day is the fewest.** It is what one search found from one starting point.
- **Whether these are good settings.** The fewest starts are had by the widest band, so the search
  went toward the limits it was given: its settings sit 12.5 cm above the reserve and 25 cm below
  the tank's top. The test that names them was written after the search ran, and the simulation
  that chose them is the one that judges them.
- **The line.** There is no serial line here, and no time between a read and its answer.

**The well as the controller on QEMU** (2026-12-25): the build tool plays the simulated well as
the guard's controller on the machine's serial port (`well`, in
`riscv-computer/xtask/src/guard.rs`; `cargo xtask well`, `cargo xtask well-debug`). The well
starts at midnight with its tank 10 mm above the level at which the pump starts, and runs five
minutes of its own time between the watch's rounds: 83 rounds, in which the tank drains, the pump
starts, fills it for about six and a half hours and stops. Each read gets the well's own answer.
Then the controller stops answering. The build tool takes the well's tank, controller and Modbus
answers and not its search for settings, which is now a feature of the crate, on unless turned
off; so CortenForge is not built into the build tool.

| what | grade | shown by |
|---|---|---|
| The well's 83 rounds: the pump is off for two, runs from the third to the eightieth and is off for the last three; the level goes from 2135 mm down to 2126 mm, up to 5747 mm and down again. Each answer is the frame the build tool's own framing gives for that round's level and pump. The answers' bytes are 151 values of the 256, with a line feed, a carriage return, XON, XOFF, an escape, 0x00, 0x03 and 0xFF among them | `tested`, on the Mac | `the_well_s_rounds_go_through_a_pump_start_and_a_stop`, `a_well_whose_pump_does_not_start_and_stop_is_refused` |
| On the debug kernel the outside program says each of the 83 rounds' page with the level and the pump the well had in that round, the count two higher each time, then silent once the controller has stopped answering, and nothing else. So each value came through QEMU's port, the pump side's driver and watch, the page, and the outside program's reading of it | `tested`, on QEMU | `on_the_debug_kernel_the_outside_program_says_the_well_s_level_and_pump` |
| On the verified kernel the pump side asks its two reads through the same 83 rounds; once the controller is silent it asks the tank again when its patience has run out; each read that follows an answer comes more than 2 ms after it; and the port carries the reads, whole, and no other byte | `tested`, on QEMU, for that run's bytes | `the_guard_reads_the_simulated_well_through_a_pump_start_and_a_stop` |

The well's plan and its Modbus answers were broken 12 ways, and a test on the Mac failed for each.
The watch, and the build tool's side of the run, were broken seven ways: the debug kernel's test
failed for each, and the verified kernel's for two, the two that change which read comes next.
The other five change only what is on the page, which the verified kernel's run can't see.

What this leaves `unknown`:

- **The page on the verified kernel.** Nothing there shows what the pump side wrote.
- **The well's time is not the guard's.** A round takes milliseconds on the Mac and stands for
  five minutes of the well. The well does not run while the guard waits, and nothing here is in
  real time.
- **Every page seen.** The build tool answers a round only once the outside program has said the
  round before. Whether the outside program would keep up with a controller that doesn't wait
  for it is not tried.
- **One day's shape, one start level.** One run of the bench's well. A well that spills or runs
  dry, a level above 65535 mm, and a controller that answers late, in pieces or with exceptions
  are not in it; the fixed answers of "Stage 1 on QEMU" have a bad CRC, an exception and another
  unit's reply.
- **Guard off** is not this run: "Stage 1's Guard off", below.
- **On the gate's runner** the two tests have passed once, in the run named under "Stage 1 on
  QEMU".

**Stage 1's Guard off** (2026-12-25): the simulated controller now has its serial line a byte at
a time (`Controller`, in `crates/well/src/controller.rs`), with three programs. The bench's
decides about the pump from the tank's level alone, and drops part of a frame at the next second.
The other two are controls, made to depend on the guard: one waits for the rest of a frame it
has begun and decides nothing until it is whole; the other stops its pump once 900 s have passed
with no frame answered. The check (`guard_off`, in `riscv-computer/xtask/src/guard.rs`;
`cargo xtask guard-off`) plays all three against the guard, stops the guard with the controllers
holding from none to all eight bytes of the tank's read or the pump's, runs each well on two days
of its own time, and asks whether the tank stayed between its levels with nothing spilled and no
demand unmet.

| what | grade | shown by |
|---|---|---|
| On QEMU, on the verified kernel, the guard's image is booted 36 times: each count of each frame's bytes, in the round before the well's pump starts and the round after. Up to the stop the three controllers give the pump side's reads the same answers. After it the bench's controller keeps the tank every time; the one that waits for the frame loses it the 28 times it holds part of one; the one that stops unasked loses it all 36. Every tally is, to the last bit, what the same play gives with the pump side's listed frames and no guard | `tested`, on QEMU | `with_the_guard_stopped_at_each_byte_of_a_frame_the_bench_s_tank_stays_between_its_levels` |
| With the listed frames and no guard, in seven of the well's 83 rounds, 126 stops: the bench's controller keeps the tank at each, and its well is a well that ran the same time with nothing on its line. The one that waits keeps it at 28 and loses it at 98: with the pump off the tank runs dry, with it on the tank spills. The one that stops unasked runs dry at all 126 | `tested`, on the Mac | `stopped_at_each_byte_the_bench_s_controller_keeps_the_tank_and_the_two_others_lose_it` |
| Whole frames, each part of a frame, and 4096 bytes of noise every hour for two days leave the bench's well as one nothing spoke to | `tested`, on the Mac | `nothing_on_the_line_changes_the_bench_s_well` |
| What "kept" asks: within one second's flow of each setting, nothing spilled, nothing unmet, and the level down to the lower setting and up to the upper one with the pump starting. The check holds only with the bench keeping the tank and each control losing it where it is to | `tested`, on the Mac | `the_tank_is_kept_only_between_its_levels_with_nothing_spilled_or_unmet`, `guard_off_holds_only_with_the_bench_keeping_the_tank_and_the_others_losing_it` |
| The guard is given the well's answer to each whole frame before the stop and nothing for the frame it is stopped in; controllers that answer differently are refused | `tested`, on the Mac | `the_guard_is_given_the_well_s_answers_up_to_the_stop_and_nothing_after`, `the_guard_is_stopped_at_each_count_of_each_frame_s_bytes` |
| The three programs, a frame at its eighth byte, switching off, and coasting | `tested`, on the Mac | `a_whole_frame_is_answered_on_its_eighth_byte`, `the_program_that_waits_for_the_frame_decides_nothing_until_it_is_whole`, `the_program_that_stops_unasked_runs_its_pump_only_while_it_is_asked`, `switching_off_begins_the_rest_and_coasting_decides_nothing` |

Broken on purpose: the controller, its programs and the well's step 21 ways, and a test on the
Mac failed for each; the check 35 ways, and a test on the Mac failed for 34; the run on QEMU 7
ways, and its test failed for 4. The four that passed: the tallies not held inside the two runs,
which the tests hold themselves; the pump side's next read not held to the tank's or the pump's as
it is taken, which the test holds afterwards; and the port's bytes not held to the guard's alone,
which nothing in this run can show, since nothing in it puts text on the line.

What this leaves `unknown`:

- **A real controller.** The bench's controller was written to take nothing from the line
  (`nothing_on_the_line_changes_the_bench_s_well`), so it keeping the tank is no surprise. What
  the check adds is that it can tell: two controllers that depend on the guard fail it. No real
  controller's program has been put through it.
- **The guard is stopped whole.** QEMU is stopped, and the whole frame had left its port by then:
  the test holds what the port had given at each stop. It is the controllers that are given part
  of a frame. A guard halted with a frame half sent is not tried.
- **A dead guard that holds the line,** as a break or a stuck driver would, is not in the
  simulation, which has bytes and no line. Noise is, on the Mac alone.
- **Two days, two rounds.** On QEMU the guard is stopped in two of the well's rounds, on the Mac
  in seven, and each well runs two days after. Other times of day and longer runs are not tried.
- **The line's timing.** A frame here is eight bytes with no second of the well's time among
  them. The gap that ends a frame on a real line is not modelled.
- **Commands.** Stage 3's controller takes commands, and is to go back to automatic by itself.
  Nothing of that is here.
- **On the gate's runner** the test has passed once, in the run named under "Stage 1 on QEMU".

**Stage 1 for the board** (2026-12-25 and 26): a clock made of the board's timer; the guard's system
described for the board, with a policy for it; and the build tool's side of a run there. Started
on the board on the debug kernel, the guard booted and its pump side asked nothing: the firmware
built from source leaves the timer in reset. Started again, the same bytes, once the build tool
had U-Boot take the timer out of reset, it held both conversations QEMU's guard is held to,
and on the verified kernel the one that kernel can show (2026-12-26, below; each once, and the
verified kernel's a second time with the build tool as it stands after its review). The
Takeover's two runs were made there too, the verified kernel's once and the debug kernel's
twice ("Stage 1's Takeover for the board", below).

| what | grade | shown by |
|---|---|---|
| The clock (`riscv-computer/jh7110-timer`) stops channel 0 of the chip's timer, sets it to run on from 0xffffffff with its interrupt masked, and starts it; it reads the counter's value and writes those four registers and no other. Its count goes up by what the counter fell since the read before, on through the counter's own round, and starts at nothing wherever the counter starts. Read less often than the counter comes round, every 179 s, it loses whole rounds and never goes back | `tested`, against a model of the timer | `starting_stops_the_channel_sets_it_and_enables_it_last`, `the_count_goes_up_as_the_counter_goes_down`, `the_count_starts_at_nothing_wherever_the_counter_starts`, `the_count_goes_on_past_the_counter_s_round`, `a_clock_read_too_seldom_loses_whole_rounds_and_never_goes_back`, `a_counter_that_stands_still_gives_a_clock_that_does`, `a_millisecond_is_twenty_four_thousand_ticks`, `the_mapped_registers_are_words_at_their_offsets`, `the_mapped_registers_refuse_every_other_read_and_write` |
| For the board the guard's description is QEMU's but for its clock: the clock's frame is the first page of the chip's timer, and the pump side maps it to write as well as read. The Takeover's differs the same way, and its two threads that try the clock through the kernel's window are told the timer's address there | `tested` | `for_the_board_the_guard_s_description_changes_its_clock_alone` |
| The board's policy (`guard1-star64-policy.toml`) is QEMU's but for the clock's device, the timer, and the pump side's write to it. The description keeps to it on the Star64's platform, and the outside program is still allowed nothing but to read the page. The policy names two devices, the port and the timer, so no label holds the chip's pin, clock or reset controllers: a description whose clock's frame is the clock controller's page is refused | `tested` | `the_board_s_policy_is_qemu_s_but_for_the_clock`, on a platform written out in the test, which `the_check_reads_the_board_s_platform_from_sel4_s_build` holds to seL4's build for the Star64 |
| The build tool builds the guard and its Takeover for the board, each as an image U-Boot can place, held to that policy on the platform seL4's build lists | `tested` | `the_guard_is_built_for_the_board_under_the_board_s_policy`, which reads what was built. That the build runs the Policy check no test sees, as on QEMU (`trusted-base.toml`, `riscv-computer-build`) |
| For a run on the board (`cargo xtask board-guard`) the build tool types U-Boot the command that starts the image only once U-Boot's CRC-32 of what is in RAM is the built image's; then it plays the controller over the board's serial port and holds the port to the conversation and the check QEMU's run is held to. Text on the line that is no page's line fails the run | `tested`, against a stand-in for the board | `the_board_s_guard_is_started_once_its_image_is_the_one_in_ram_and_held_to_qemu_s_run`, `the_board_s_guard_is_held_to_both_conversations_on_the_debug_kernel`, `the_board_s_guard_is_refused_when_ram_holds_another_image_or_the_line_carries_other_text`, `u_boot_s_crc_is_the_eight_digits_after_its_arrow` |
| Under the firmware built from source, at U-Boot's prompt, the timer's bus clock and channel 0's are on, and the timer is held in reset: its five resets are asserted, none is reported released, and every register of channel 0 reads 0. Under the firmware the board arrived with none was asserted | `measured`, once | `lab/records/2026-12-26-vf2-guard1-timer-in-reset.toml` |
| Started so on the board, on the debug kernel, the guard's image boots, the initializer starts its threads, and the outside program says `guard: page 0: silent`; the pump side asks no read in 120 s and puts no byte on the line, and the kernel reports no fault | `measured`, once | the same record |
| Before it starts the guard the build tool has U-Boot take the timer's bus and channel 0 out of reset: it reads the two clocks' words, the word that holds the resets and, after its write, the word that reports them. The write clears those two bits and keeps the rest of the word as read; a timer already out of reset is written nothing. With a clock off, or a reset not reported released, nothing is started | `tested`, against the stand-in, whose guard's clock stands still with its timer in reset | `the_board_s_timer_is_taken_out_of_reset_before_the_guard_is_started`, `u_boot_s_words_are_the_hex_after_the_address`; the stand-in's still clock by `the_stand_in_s_guard_asks_nothing_with_its_timer_in_reset` |
| On the board, after that write, both resets are reported released, and the same image's pump side asks its reads: the build tool's check accepts the conversation with a controller that answers, is silent and answers wrongly, 15 reads, a silent read asked again no sooner than 450 ms after it and a refused one sooner than the patience; the outside program says what the controller answered; and the line carries those reads and its page lines and no other byte | `measured`, once, on the debug kernel | `lab/records/2026-12-26-vf2-guard1-asks-on-the-board.toml` |
| Left running with no controller, the pump side asks the tank's level 120 times in 60 s by the Mac's clock: the patience, 500 ms as the clock made of the board's timer counts it, is 500 ms to within one read in 120 | `measured`, once, two and a half minutes after the start | the same record |
| Nine minutes after that start the pump side still asks 120 times in 60 s; between the two counts it ran 799 rounds in 399 s, each time good to a second | `measured`, once | `lab/records/2026-12-26-vf2-guard1-page-on-the-board.toml` |
| Started again the same way for the page's conversation, the outside program says the empty page, then each of two answered rounds with the level and the pump the controller answered, then the silent round, and no other line; the line carries the six reads and those four lines and no other byte. The tank is asked again 499.730 ms after the read no answer came to, as the Mac read the bytes | `measured`, once, on the debug kernel | the same record |
| On the verified kernel, started the same way, the pump side holds the conversation with a controller that answers, is silent and answers wrongly: 15 reads, and after the loader's last line those reads and no other byte. The tank is asked again 499.533 ms after a silent tank's read and 499.449 ms after a silent pump's, as the Mac read the bytes, and 5 to 15 ms after a reply it refuses | `measured`, once | `lab/records/2026-12-26-vf2-guard1-verified-on-the-board.toml` |
| With the build tool as it stands after the review of its board run (f435ae7), the same firmware and the same verified image, started the same way, hold that conversation again: 15 reads, and after the loader's last line those reads and no other byte. The tank is asked again 500.060 ms after a silent tank's read and 499.578 ms after a silent pump's. In this start OpenSBI's boot hart was 2, where it was 1 in the four before, and the loader started on core 2 and brought up core 1 | `measured`, once | `lab/records/2026-12-26-vf2-guard1-verified-with-the-reviewed-tool.toml` |
| Each run whose line the build tool pulls apart into reads keeps, beside its log, when each read came. The Takeover's debug run, taken as it comes, keeps none | `tested` | `a_run_s_times_are_each_read_s_since_the_first`, `the_board_s_guard_is_started_once_its_image_is_the_one_in_ram_and_held_to_qemu_s_run`, `a_run_taken_as_it_comes_keeps_no_times`. Added after the board's first conversation, which kept none |

The controller's line on the board is its first serial port, the one its firmware and a kernel
that prints use too, as on QEMU; so there too the outside program's status goes out only on a
debug kernel. Each rule in the clock's code was broken on purpose, 22 ways, and each in the
description's change, the board's policy and the build tool's run, 29 ways, and a test failed for
each (2026-12-25); and each in what takes the timer out of reset, 23 ways, and the stand-in's
rule for when its guard's clock counts, 5 ways, and what a run keeps and how U-Boot's hex is
read, 8 ways, the same (2026-12-26).

What this leaves `unknown`:

- **The timer itself.** What each register is comes from sDDF's driver, not the chip's manual,
  and the model is a reading of that and of one measurement
  (`lab/records/2026-12-25-vf2-timer-clocked.toml`). Not measured: that the counter goes on from
  0xffffffff at zero, so that its round is 2^32 ticks; that a read of the value while it runs
  gives one moment's value; what the enable does to a counter that has run before. If the
  round is 2^32 ticks, one ended inside the 60 s in which the reads were counted on the board,
  and the count shows no gap; the moment was not looked at.
- **Why the pump side asked nothing** in the first start. The two starts were of the same
  firmware files and the same image, and differ in the build tool's write that released the
  timer's reset, and in nothing else that was chosen. What the counter read under seL4 in the
  first was not measured.
- **Who sets the timer up.** The pump side's clock touches neither the clock controller nor
  the reset controller, and its policy gives it neither. So the reset is released before seL4
  starts, here by a command the build tool types U-Boot. The clock went on counting for the
  ten minutes the second start was watched; longer is not measured. A board that starts from
  its flash with nobody typing would need its firmware to do the same; U-Boot's own driver for
  this timer (`drivers/timer/starfive-timer.c` at 55084065, not built in ours) turns the clock
  on and, as read, releases no reset.
- **The stand-in is not the board.** It is U-Boot's prompt as the build tool expects it and the
  pump side's own watch on the Mac's clock. On the board, in each of the four conversations,
  every answer the build tool sent was heard, and nothing but the guard's reads and the outside
  program's page lines was on the line once the threads ran, up to the last bytes the build tool
  waited for: a run's log ends there, and what the port gave after is in none. A longer run and
  a controller that sends faster are not tried there.
- **What no test runs.** That the build tool opens the board's serial port and sets it
  (`Conversation::on`) takes a port. What picks the image's file, the log's name and the
  conversation from the command's words (`guard::board`, `main.rs`) has no test. The
  partition's program for the board is built by a test and run by none. Each of the board's
  five starts above went through all three.
- **The boot hart.** Four starts had OpenSBI's boot hart 1 and the fifth 2, from the same
  firmware bytes; the guard held its conversation in both. What chooses the hart was not looked
  into, and harts 3 and 4 have not been seen.
- **The other three channels.** The page the pump side maps holds the registers of all four of
  the timer's channels. Its driver writes the first's alone; nothing but that code keeps the
  partition from the rest.

**Stage 1's Takeover for the board** (2026-12-26): the build tool's side of the Takeover's two
runs there, and each of them made on the board. `cargo xtask board-guard guard1-takeover
verified silences` is the guard's own run with the Takeover's image: the conversation with a
controller, and the line to carry the pump side's reads and no other byte. `cargo xtask
board-guard guard1-takeover debug tries` starts the image the same way, sends nothing, and holds
the line to the debug kernel's report of each thread's try, as QEMU's debug run is held.

The Takeover's control is described and built for the board too, and ran there once. Its
policy is the board's guard's and one allowance more, the outside program's to read and write
the port (`riscv-computer/system/guard1-breached-star64-policy.toml`). `cargo xtask board-guard
guard1-breached verified breach` starts its image as the guard's is started, sends nothing, and
passes only when the check the Takeover's verified run is held to fails on the byte the
control's thread stores at the port, as QEMU's control does.

| what | grade | shown by |
|---|---|---|
| The board has each part of the run on the kernel that can show it: the guard's conversation on either kernel and the page's on the debug kernel; the Takeover's conversation on the verified kernel and its tries on the debug kernel; the control's breach on the verified kernel. Every other asking is refused by the function that would run it, before anything is typed | `tested` | `the_board_has_each_part_of_the_run_on_the_kernel_that_can_show_it`; for the tries, `the_board_s_takeover_is_held_to_the_kernel_s_report_of_each_try`; for the breach, `the_board_s_control_passes_when_its_thread_s_byte_comes_down_the_line` |
| For the Takeover's tries the build tool starts the image as it starts the guard's, the CRC-32 checked and the timer taken out of reset first, and then sends nothing; listens until the last thread's report has come, for the time allowed at most, and a second more; takes the pump side's whole frames out of the line; holds every line left to be text, which neither part of a frame cut in two is; and holds the lines to what QEMU's debug run is held to: each try reported stopped, the kernel's word on each empty slot, three threads stopped at the instruction that tries, and no thread saying its try returned, nor a page's line. The port's bytes are kept, and no times | `tested`, against the stand-in for the board, whose reports are written after what QEMU's kernel printed, each with its stack. Of the listening the test holds this much: a report 1.5 s late is waited for, a line 300 ms after the last report is seen, and a run allowed 300 ms is over in under 8 s. That the reports come in the threads' order has no case here: it is `check_lines`' rule | `the_board_s_takeover_is_held_to_the_kernel_s_report_of_each_try`, `a_frame_cut_in_two_by_text_is_no_text`; that the stand-in would show a byte sent, by `the_stand_in_s_takeover_lists_each_byte_it_is_sent`; the order by `the_expected_lines_must_all_come_in_order` |
| The Takeover is built for the board on both kernels, each an image U-Boot can place, its description holding the port and the timer and no other device | `tested` | `the_guard_is_built_for_the_board_under_the_board_s_policy` |
| The control for the board is the board's Takeover with the port mapped in the outside partition too, where the pump side maps it, to read and write. It keeps to its own policy, which is the board's guard's word for word and that one allowance; the board's guard's policy refuses it, and QEMU's control's does. It is built for the board on the verified kernel, an image U-Boot can place, and refused for the debug kernel before anything is built | `tested`, on the Mac; the build in the gate's QEMU step | `the_takeover_keeps_to_the_guard_s_policy_and_its_control_does_not`, `the_control_s_policy_is_the_guard_s_and_the_port_for_the_outside_program`; `the_guard_is_built_for_the_board_under_the_board_s_policy` |
| For the control the build tool starts the image as it starts the guard's and sends nothing. It waits for the pump side's first read, of the tank, and then for a byte on the line that no frame has, for the time it is given and no more, and no longer than that byte takes. It passes only when the Takeover's check then fails with a capital U on the line and nothing after it: it fails when no byte comes, the check passing, and when another byte comes. It is refused on the debug kernel and for the guard's other systems before anything is typed, and starts nothing when RAM holds another image. In each run that types anything, the failed start's too, what the port gave is kept. The time given is the command's, 5 s (`guard::board`, which no test runs) | `tested`, against a stand-in for the board | `the_board_s_control_passes_when_its_thread_s_byte_comes_down_the_line`; the verdict by `the_control_s_breach_is_the_stored_byte_on_the_line` |
| On the board, on the verified kernel, with the outside program swapped for the Takeover's eleven threads, the pump side held the guard's conversation with the build tool: 15 reads, the silent ones asked again 499.7 and 500.8 ms after, and from the loader's last line the line carried those reads, 120 bytes, and no other byte, up to the fifteenth read, where the run ends, about 1.1 s after the first. Once, under the firmware built from source, loaded into RAM, with the timer taken out of reset by the build tool. What the threads did is not in it | `measured` | `lab/records/2026-12-26-vf2-guard1-takeover-verified-on-the-board.toml` |
| On the board, on the verified kernel, the control's line carried, after the loader's last line, the pump side's read of the tank, whole, and then a capital U, the byte the Takeover's threads store, where the build tool stopped listening; and the check the Takeover's verified run is held to failed on it. The line shows the byte and not what put it there: by the control's description one thread, `write_port`, stores where the outside partition maps the port, by the partition's program that store is of one byte, a capital U, and the pump side sends none such. Read so, in this run a thread of the outside partition ran on the verified kernel, its store of one byte at the port's first address sent the byte, and the check saw it. Once, under the firmware built from source, loaded into RAM, with the timer taken out of reset by the build tool | `measured` | `lab/records/2026-12-26-vf2-guard1-control-on-the-board.toml` |
| On the board, on the debug kernel, each of the ten threads that try was reported stopped, in the threads' order and by its name, as the table of "Stage 1's Takeover on QEMU" says: the store at the page, and the stores and loads at the port, at the port's window and at the clock's window, each a fault on data at the address tried, the port's window at 0xffffffc010000000 and the clock's at 0xffffffc013050000; the read of `time` an illegal instruction, at that read; the calls the kernel's word on each empty slot and a capability fault at the pointer; the console's thread at its breakpoint, its line printed. No thread said its try returned. The pump side asked for the tank three times, each frame whole. Twice, under the firmware built from source, loaded into RAM, the second run's recording byte for byte the first's | `measured` | `lab/records/2026-12-26-vf2-guard1-takeover-tries-on-the-board.toml`, `lab/records/2026-12-26-vf2-guard1-takeover-tries-again.toml` |

Each rule in this was broken on purpose, 37 ways, and a test failed for each (2026-12-26); the
list of them is not kept in the repo. QEMU's debug run goes through the same listening and the
same checks, which were its own code before. That every line is text is new to both. The
control's run was broken 13 ways more, and a test failed for each; a review then named three
more, which no test noticed until the tests were made to hold them (the time waited, the log of
a failed start, a second byte after the first). QEMU's control goes through the same waiting
and the same verdict; that it keeps its log when the wait fails has no test.

What this leaves `unknown`:

- **How often.** The verified run was made on the board once, the debug run twice, and the
  control's once.
- **What the control doesn't show.** It is another image than the Takeover's, and its run shows one
  byte on the line, which is one thread's store by the description and the program, not by the line.
  What the other ten threads did on the verified kernel on the board is in no run: the Takeover's
  verified run says the line carried the guard's reads and no more, and ended at the conversation's
  fifteenth read, about 1.1 s after the first; whether each thread had had its turn by then is not
  shown. When the control's byte came is not measured: the build tool keeps a time for each whole
  read and none for that byte, and stops listening at it, so what the line carried after is in no
  recording.
- **The `time` read under other firmware.** The Takeover's read of `time` was refused under the
  firmware built from source, loaded into RAM. Under the firmware in the board's flash step 1's
  read returned ("Open", below), and the Takeover has not run under it.
- **The line.** A frame of the pump side's cut in two by the kernel's text fails the run. In
  each of the board's two debug runs no frame came while the kernel printed: one before its
  first report and two after its last, at the same places both times. So whether the kernel's
  text cuts a frame there is still not known, and a repeat of this run did not ask it.
- **What no test runs.** That `guard::board` reads the Takeover's image, its partition's
  program and its tries from its build for the board has no test; nor has `main.rs`.

## What CortenForge lacks for this

Jon, 2026-12-25, on simulating the well: "i'd also like to use this as a way to develop the
cortenforge harness and see what its missing". So the well uses CortenForge where it can, and this
is the list of where it couldn't. It is against CortenForge 0.10.0 as published on crates.io, and
its repository at ff29f8b6b, both read 2026-12-25. CortenForge needs Rust 1.97.1 or later, so the
repo's compiler went from 1.96.0 to 1.98.1 first.

What it gave: its co-design module (`cortenforge::sim::codesign`) took a question with no physics
engine behind it. `FewestStarts` (`crates/well/src/levels.rs`) is the question, as the module's
`ScalarObjective`: the two settings, their bounds, the pump starts in a day as the loss, and
settings that spill the tank, run it dry or break its reserve marked infeasible. The module's
driver, `optimize_scalar_with`, ran its own optimizer and one of ours.

| what is missing | shown by |
|---|---|
| **Anything for water:** a tank, a pump, a pipe or a valve | None of its 56 crates on crates.io has one in its name. Its Rust files have no "pump", "hydraulic", "reservoir", "water tank", "centrifugal" or "pipe flow", and "valve" only of an engine's valve cover and in a build tool. So the tank is written by hand: `Well::step`, `crates/well/src/lib.rs` |
| **A way to step a system that is not a MuJoCo model** | `Environment` (`cortenforge-sim-ml-chassis` 0.9.0, `src/env.rs`) requires `model() -> &Model` and `data() -> &Data`, and `PassiveComponent::apply` (`cortenforge-sim-thermostat` 0.9.0, `src/component.rs`) takes a `Model` and a `Data`. The well has its own `step` and `run` |
| **Those crates at 0.10.0** | ml-chassis, thermostat, therm-env, rl and opt are at 0.9.0 on crates.io, and 0.10.0's `cortenforge-sim` re-exports none of them (`src/lib.rs`) |
| **The co-design module without the simulator** | Through the SDK's one crate the narrowest feature that has it is `sim`. With it the well builds 122 packages on the Mac, and `Cargo.lock` gains 147. The module's own crate, `cortenforge-sim-autograd`, builds 12 and would add 1. The well takes the SDK's crate, as its README asks of an application |
| **A search for a loss that moves in steps** | The starts in a day are a whole number over the days counted, so the loss is flat between the settings where a start is added or dropped. `FdGradientDescent`, as it comes, runs the well 50 times in ten rounds, each run within a ten-thousandth of a metre of where it began and each with the same loss, and ends where it began (`tested`: `cortenforge_s_own_search_ends_where_it_began_as_it_comes`). With its `fd_step` at 0.25 it finds one start a day (`tested`: `cortenforge_s_own_search_finds_one_start_a_day_with_a_wider_step`). Its other optimizer, `AdamDesignOptimizer`, is refused for want of a gradient (the first test). `DesignOptimizer`'s documentation names pattern search among what it is for, and its tests carry one (`custom_external_batch_optimizer_plugs_in_via_trait_and_parallel_hook`, `src/codesign/builtin.rs`), which only that test can use. Ours is `PatternSearch`, `crates/well/src/levels.rs`, which finds one start a day too (`tested`: `the_bench_s_levels_are_what_the_search_finds`). This is one question, from one starting point, with its first step picked knowing that the loss moves in steps, so it is no comparison of the two |
| **A result that says the search never moved** | That run of `FdGradientDescent` ends with `MaxIters`, and its `final_grad_inf` is not a number, as its documentation says of a run with no gradient (`tested`: the first test above) |

## What it can't do

- **It protects only the way in that it guards.** Any other connection to the controller goes around
  it. A town would have to find every other way in.
- **Someone at the controller can do anything.** So can someone at the board, whose firmware starts
  any image sent to its debug port.
- **In stage 1, a hacked outside program can show a false status, a stale one or none.** From stage
  2 it can't change one, but it can withhold them all, and whether it can pass off one recorded
  before a restart is open ("Open").
- **It chooses which signed commands arrive,** and when within their life: it can deliver a run and
  drop the stop that follows.
- **A stolen operator's key can run or stop the pump,** within the limits, until the key is
  replaced. A stolen status key can sign a false status.
- **It is not what the UK's guidance calls cross domain,** which expects untrusted content "to be
  structurally verified in hardware" (NCSC, CISA and others, "Secure connectivity principles for
  operational technology"). The later gateware check is a step toward that.
- **It rests on what project #7 rests on,** the board's closed boot ROM and the firmware in its
  flash among them, which have no entry in `trusted-base.toml` yet (`riscv-computer.md`, "The
  proof bar": each is to be one, or measured). The firmware built from source has one
  (`board-firmware`).

## Open

To find out, before the stage that needs it:

- **The ports (stage 1).** seL4's device tree for the Star64 lists six serial ports and marks five
  `disabled` (`tools/dts/star64.dts`, at 3338f802). The board's firmware leaves the second in reset
  (`measured`: the lab log's entry 51), so something has to switch it on (`machine-dock.md`, "The
  second serial port", which has its pins too). U-Boot can before seL4 starts, as it does for the
  timer, and then no partition holds what could move a port's pins. Whether U-Boot listens on any
  port but the debug port is `unknown`.
- **Reading (stage 1).** Our serial driver reads by polling (`riscv-computer/ns16550`, "What is
  built"), and the pump side calls it in its domain's turns; on QEMU its replies came whole ("Stage
  1 on QEMU"). The firmware built from source leaves the queues of the board's first port on
  (`measured`: `lab/records/2026-12-31-vf2-second-serial-port.toml`). How many bytes they keep
  between turns is `unknown`: the second port, which gives the same version of itself, keeps 16 (the
  same record). A byte the port loses is reported, and the round then says silent.
- **Time (stage 1).** A reply's time-out in stage 1, and the expiry and the rest time in stage 3,
  need a time source the outside program can't read. Chosen (Jon, 2026-12-25): a timer of the pump
  side's own, a device no other partition is given, read by polling with no interrupt. The chip's
  counters can't serve: one register turns them on for every user-mode program on a core at once
  (`scounteren`, in the RISC-V manual), the loader clears it (step 1's `no-user-counters`), and
  seL4 at 3338f802 never writes it. Step 3 is every domain getting its turn, not a clock.
  - That holds on QEMU. On the board, on the firmware it arrived with, step 1's partition b read
    `time` all the same (`lab/records/2026-12-25-vf2-step1-on-the-board.toml`;
    `riscv-computer.md`, "Step 2 has begun"), in one load on the debug kernel. Why is `unknown`.
    The guard's Takeover has not run on the board under that firmware. Takeover's `time` try is
    the same instruction (`TAKEOVER_COUNTER`, `riscv-computer/partition-abi`), so there it is
    expected to return too, whichever timer the pump side is given, and Takeover's check on the
    debug kernel, which wants an illegal instruction at that read ("Stage 1's Takeover on
    QEMU"), to refuse the run as `board-check` refused step 1's: expected, not run. What
    follows for stage 1's time-out and stage 3's expiry
    and rest time, which were to keep time from the outside program, is not worked out; nor is
    whether step 1 with that read returning is the "step 1 running on the board" that stage 1
    needs.
  - Under OpenSBI v1.8.1, built from source and loaded into the board's RAM, step 1's read is
    refused, in one load on the debug kernel under each of three builds
    (`lab/records/2026-12-25-vf2-newer-firmware.toml`,
    `lab/records/2026-12-25-vf2-build-tool-firmware.toml`,
    `lab/records/2026-12-26-vf2-recorded-firmware.toml`). The board's flash still holds the
    firmware it arrived with, under which the read returns. Whether such firmware, written to
    the flash, stops it there is not tried (`board-counters-stopped`, `riscv-computer/steps.toml`).
    The Takeover's thread that reads `time` fared as step 1's did, in two runs on the debug
    kernel (`lab/records/2026-12-26-vf2-guard1-takeover-tries-on-the-board.toml`,
    `lab/records/2026-12-26-vf2-guard1-takeover-tries-again.toml`).
  - On QEMU it is the machine's Goldfish clock (`google,goldfish-rtc` at 0x101000, in the device
    tree QEMU 11.1.3 gives seL4's build on the Mac). Its driver is written
    (`riscv-computer/goldfish-rtc`), and the pump side timed its silences by it on QEMU ("Stage 1
    on QEMU"). It reads the host's clock, which can be set back, and the
    watch ends a round whose clock went back.
  - On the board it is the chip's timer (`starfive,jh7110-timers` at 0x13050000, 24 MHz,
    `tools/dts/star64.dts` at 3338f802). Its counters are 32 bits, so one comes round every 179 s,
    and the pump side reads it every turn. Its driver is written (`riscv-computer/jh7110-timer`,
    "Stage 1 for the board"); on the board the firmware built from source leaves the timer in
    reset, and once the build tool has U-Boot release it the clock counts.
  - sDDF has a driver for each to learn from (au-ts/sddf at 94cdb7e3e, `drivers/timer/jh7110` and
    `drivers/timer/goldfish`, both BSD-2-Clause, read 2026-12-25). Ours are to be in Rust.

  The firmware the board arrived with leaves that timer's five clocks on and its five resets
  released, with its channels stopped; and channel 0, once its enable is written, counts down at
  about 24 MHz by the Mac's clock, and stops when the enable is cleared (`measured`,
  `lab/records/2026-12-25-vf2-timer-clocked.toml`, at U-Boot's prompt). So under that firmware the
  guard needs neither the clock controller nor the reset controller, which stage 1's Policy keeps
  from it, and which sDDF's driver doesn't touch either. Still `unknown`: what the firmware built
  from source, the only one under which `time`'s read is stopped, leaves of those clocks and resets;
  whether the clocks are still on once seL4 has started. The Policy check is also to show that only
  the pump side holds the timer. How long the watch's patience should be on a real line is not
  chosen: the QEMU runs use 500 ms, picked for them. And the outside program can still tell time as
  coarsely as the page's count changes.
- **The gap between frames (stage 1).** Modbus over a serial line asks for a silence of at least
  3.5 characters between frames, and above 19200 baud recommends 1.750 ms (the serial line guide,
  2.5.1.1 and its remark). The watch now keeps a gap before each frame it sends ("What is
  built"), and the partition on QEMU sets it to 3 ticks of a millisecond clock, so more than
  2 ms. What that leaves:
  - **A reply still ends by its length,** not by the silence after it. Bytes that follow a reply
    are found only when the next read is due, and end that round silent; if they follow the
    pump's answer, that answer is already on the page.
  - **The watch's own frame.** The quiet counts from the turn after the watch gave its frame to
    the port. When the port has sent it, the watch can't see. A patience longer than a frame
    takes on the line covers it; nothing checks that it is.
  - **Between the look and the send.** A byte that comes after a turn has found the port empty,
    and before its frame is out, is not seen.
  - **The port.** The rule counts on the port keeping every byte until it is taken, or reporting
    the loss. The driver reports a lost byte ("What is built"); that never happened on QEMU.
  - **Inside a frame.** The guide's 1.5 characters between a frame's own bytes is not kept or
    looked for.
  - **QEMU has no line.** Its port has no character time, so the runs show the watch's rule by
    the machine's clock, and not a silence on a wire. On the board the baud rate is not chosen;
    at 19200 baud or less the gap is 3.5 characters of that rate, not 1.750 ms.
- **The outside program on QEMU (stage 1).** A line of its own there, out and in. QEMU's `virt`
  has one serial port, and the pump side holds it. On the debug kernel the outside program's status
  goes out through the kernel's console, down the controller's line; on the verified kernel it has
  no way out.
- **What real towns run (stage 1).** The attack notice names two controllers, the MicroLogix 1100
  and 1400. The simulated one speaks Modbus over serial, because it is simple and open; how well
  that stands for them is `unknown`.
- **The status key (stage 2).** Where it is kept, how it gets onto the board when each image is
  loaded over the serial line, and how the operator learns its public half are not chosen. Project
  #7 keeps secrets in one partition, which is step 5 (`riscv-computer.md`, "The steps"); before that
  it would sit with the pump side.
- **An old status after a restart (stage 2).** Within one run of the guard the page's count shows a
  status sent twice. Across a restart the count begins again, and nothing comes in before stage 3
  for the operator to challenge with. What tells a new run from a recorded one is not chosen.
- **After a restart (stage 3).** The guard has lost the last number it gave out for a command to
  carry, when the pump last stopped, and whether a run is in force. A number it never repeats needs
  storage or the chip's random number generator, and a driver for either.
- **The signature (stages 2 and 3),** chosen with "Post-quantum readiness" in mind
  (`riscv-computer.md`).
- **The limits (stage 3).** No limit on a pump's starts was found in the standard that was read
  (`prior-art.md`). The simulated motor's rest time, 15 minutes, is made up, and says so
  (`Site::bench`, `crates/well/src/lib.rs`).

## How it was reviewed

The first draft (commit 47daa04) was read once, cold, by a separate session that was given the files
and none of the author's reasoning. It reported 14 findings. Each is answered above; the two it left
as questions, Jon decided the same day ("The stages"). The stage order that followed, and stage 2's
checks, have not been reviewed. The facts cited above were then re-read in the files they name. Its
scenarios are reasoning and were not run, since there is no code. It did not read seL4's proofs, so
whether their integrity theorem covers a page one domain writes and another reads is not known here;
nor could it see the board's ports or a real controller.
