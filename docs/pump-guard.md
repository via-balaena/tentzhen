# A guard for a small town's pump

**Draft, 2026-12-24, revised the same day after an independent review ("How it was reviewed").
Nothing here is built.** Every claim about the guard is `unknown` until a stage below earns it a
grade (`verification.md`).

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
                                    .------ [ checker ] ------.            from stage 2
                                    |                         v
internet -- network box --serial-- [ outside ] <--page-- [ pump side ] --serial-- controller
              hacked?                hacked?                relied on              simulated
```

| part | what it does | what it can reach |
|---|---|---|
| network box | opens connections out to the town's operator, and accepts none; a cheap computer of its own | its serial line to the board |
| outside, a program on the board | sends status out; from stage 2, takes commands in | its serial port; the status page, to read; from stage 2, a way to give the checker bytes |
| pump side, a program on the board | asks the controller for its status, in messages it writes itself; from stage 2, holds the guard's limits | the controller's serial port; the status page, to write |
| checker, from stage 2, a program on the board with a partition, a label and a domain of its own | decides who may ask: the signature, the expiry, and commands seen before | bytes from the outside program; an accepted command, to hand to the pump side |

- **The network box and the outside program are assumed hacked.** In one reported case, attackers
  used SSH software on victims' modems to get remote access (FBI, CISA and others, AA26-097A). seL4
  is to keep the outside program from the rest, under a policy file as step 1's is
  (`riscv-computer.md`, "The system"). That step 1's two partitions are kept apart on the board is
  `unknown` until it is loaded there ("The steps").
- **The internet is not plugged into this board.** On this board a driver for a device that writes
  memory directly has to be trusted, and Ethernet's would be one (`riscv-computer.md`, "The board"
  and "The system").
- **The network box is never on the debug port.** After a reset the board is its firmware, not the
  guard: U-Boot waits at a prompt on the debug port and starts the image it is sent there, which is
  how this project loads its own (`lab/records/2026-12-25-vf2-step0-boots.toml`). So the debug port
  is the controller's line, and the network box's line is another port. The firmware's start-up text
  goes down the controller's line before the guard runs
  (`lab/records/2026-12-25-vf2-arrival-firmware.toml`); what a real controller makes of it is
  `unknown`. In stage 1 that line has one signal wire, from the board out, so nothing can come in by
  it.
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
| 2. Signed commands | three commands: run, stop, and back to automatic. Run and stop each expire, back to automatic | **Refusals:** a test each for a command that is unsigned, altered, signed for another guard, replayed, replayed after a restart, expired or unknown. **Hand-on:** a proof, in Verus or by Kani, that the checker hands on only a command whose signature verified over exactly the bytes it parsed. **Limits:** a Verus proof over the pump side together with a model of the controller, with a restart of each as a step: the pump never starts sooner than its motor's rest time after it last stopped, whoever starts it, and never runs with the tank full or the well low. **Wire:** Kani finds that every frame the pump side can write is one of stage 1's reads or one of a fixed list of writes, none of which names an address, a password or a program. **Guard off, mid-command:** with the guard stopped at each byte of a run or a stop, the simulated controller goes back to automatic by itself, with a control as in stage 1 | stage 1; a wire in on the network box's line; a time source ("Open"); a signature scheme, its code an entry in `trusted-base.toml`; what follows of the controller |
| later | signed status ("Open"); the message's shape checked in the i9's gateware before any software reads it, on an i9 the board can't reprogram | — | step 5's secrets partition; an i9 free of instrument #1 |

Stage 1's Takeover counts only on the verified kernel. On a debug kernel every thread can print to
the kernel's console, which is the controller's line, and halt the kernel (`DebugPutChar`,
`DebugHalt`, seL4's `libsel4/include/api/syscall.xml`, at 3338f802). Stage 1's Guard off checks the
bench's controller, not the guard: nothing the guard does in stage 1 can change the controller.

**What stage 2 asks of the controller's program.** The guard can't make these true. The simulated
controller is to have them, and a real one would have to:

- its hand switch overrides anything remote;
- a remote run or stop ends by itself, back to automatic, after a time the controller keeps;
- a remote run doesn't override its high-level cut-off;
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
stage 2's commands have no way in ("Open"). Then each stage runs on the board, with Jon's approval
for every load, as a measurement record.

## What it can't do

- **It protects only the way in that it guards.** Any other connection to the controller goes around
  it. A town would have to find every other way in.
- **Someone at the controller can do anything.** So can someone at the board, whose firmware starts
  any image sent to its debug port.
- **A hacked outside program can show a false status, a stale one or none.** In stage 2 that can
  lead an honest operator to sign a stop or a run. It also chooses which signed commands arrive, and
  when within their life: it can deliver a run and drop the stop that follows.
- **A stolen signing key can run or stop the pump,** within the limits, until the key is replaced.
  As drafted, nothing ends a stop but its expiry ("Open").
- **It is not what the UK's guidance calls cross domain,** which expects untrusted content "to be
  structurally verified in hardware" (NCSC, CISA and others, "Secure connectivity principles for
  operational technology"). The later gateware check is a step toward that.
- **It rests on what project #7 rests on,** the board's closed boot ROM and its firmware among them,
  which have no entry in `trusted-base.toml` yet (`riscv-computer.md`, "The proof bar": each is to
  be one, or measured).

## Open

For Jon:

- **Whether status is signed before any command is taken.** The table has signed status later. The
  review's case against that: in stage 2 a hacked outside program shows a tank overflowing, and the
  operator signs a stop. Signing status first would make it stage 2 and commands stage 3. Stage 1's
  status goes out unsigned either way, since stage 1 changes nothing at the pump.
- **Whether a remote stop can hold the pump off with the tank low.** As drafted it can, until it
  expires, and a stolen key can repeat it. The other way, a remote stop ends at the tank's low
  level, and the full stop is the hand switch's.

To find out, before the stage that needs it:

- **The ports (stage 1).** seL4's device tree for the Star64 lists six serial ports and marks five
  `disabled` (`tools/dts/star64.dts`, at 3338f802). Whether the board's firmware leaves a second one
  ready is `unknown`. If it doesn't, something has to set the chip's pin, clock and reset
  controllers first, and what holds those could move a port's pins. Whether U-Boot listens on any
  port but the debug port is `unknown` too.
- **Reading and time (stage 1).** Our serial driver only writes (`riscv-computer/ns16550`). The pump
  side would read by polling, in its domain's turns, and how many bytes the board's port keeps
  between turns is `unknown`. No partition can read a clock: the loader turns the user-mode counters
  off for all of them (step 1's `no-user-counters`), and step 3 is every domain getting its turn,
  not a clock. A reply's time-out in stage 1, and the expiry and the rest time in stage 2, need a
  time source the outside program can't read. None is chosen.
- **The outside program on QEMU (stage 1).** A line of its own there, out and in.
- **What real towns run (stage 1).** The attack notice names two controllers, the MicroLogix 1100
  and 1400. The simulated one speaks Modbus over serial, because it is simple and open; how well
  that stands for them is `unknown`.
- **After a restart (stage 2).** The guard has lost the last number it gave out for a command to
  carry, when the pump last stopped, and whether a run is in force. A number it never repeats needs
  storage or the chip's random number generator, and a driver for either.
- **The signature (stage 2),** chosen with "Post-quantum readiness" in mind (`riscv-computer.md`).
- **The limits (stage 2).** No limit on a pump's starts was found in the standard that was read
  (`prior-art.md`). The simulated motor's rest time is made up, and is to say so.

## How it was reviewed

The first draft (commit 47daa04) was read once, cold, by a separate session that was given the files
and none of the author's reasoning. It reported 14 findings. Each is answered above, or left as a
question in "Open". The facts cited above were then re-read in the files they name. Its scenarios
are reasoning and were not run, since there is no code. It did not read seL4's proofs, so whether
their integrity theorem covers a page one domain writes and another reads is not known here; nor
could it see the board's ports or a real controller.
