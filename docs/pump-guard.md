# A guard for a small town's pump

**Draft, 2026-12-24. Nothing here is built.** Every claim about the guard is `unknown` until a stage
below earns it a grade (`verification.md`).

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
internet -- network box --serial-- [ outside ] --page-- [ pump side ] --serial-- controller
              hacked?                hacked?               trusted               simulated
```

| part | what it does | what it can reach |
|---|---|---|
| network box | opens connections out to the town's operator, and accepts none; a cheap computer of its own | the serial line to the board |
| outside, a program on the board | sends status out; later, takes commands in | its serial port; the status page, to read |
| pump side, a program on the board | asks the controller for its status, in messages it writes itself | its serial port; the status page, to write |
| checker, from stage 2 | decides who may ask for something | the command from outside; an accepted one, to hand to the pump side |

- **The network box and the outside program are assumed hacked.** seL4 keeps the outside program
  from the rest, and a policy file says what it can reach, as in step 1 (`riscv-computer.md`, "The
  system").
- **The internet is not plugged into this board.** Its Ethernet hardware writes memory directly, and
  the board has nothing known to confine that, so whoever held the network driver could hold
  everything (`riscv-computer.md`, "The board"). A serial line carries bytes and nothing else.
- **The pump doesn't need the guard.** The controller keeps the tank filled by its own level sensor,
  with a hand switch beside it. If the guard stops, the town loses the remote view, not the water.

## The stages

| stage | what it does | what shows it works | needs |
|---|---|---|---|
| 1. Status out | the tank's level, and the pump on or off, go out. Nothing comes in | **policy:** the outside program can read one page of the pump side's, and reach nothing else of it. **Takeover:** with the outside program swapped for one that tries everything, the controller's line carries the same bytes. **Read-only:** Kani finds no message the pump side can write that isn't a Modbus read. **Guard off:** with the guard stopped, the simulated tank stays between its levels | step 1 running on the board; a second serial port there |
| 2. Signed commands | three commands: run, stop, and back to automatic. Run and stop each expire, back to automatic | **refusals:** a test each for a command that is unsigned, altered, replayed, expired or unknown. **Limits:** a Verus proof that no sequence of commands starts the pump sooner than its motor's rest time, or runs it with the tank full or the well low. **Guard off, mid-command:** with the guard stopped during a run or a stop, the simulated controller goes back to automatic by itself. **July:** no command exists that names an address, a password or a program | stage 1; a clock (step 3); a signature scheme; a way to refuse old commands after a power cut |
| later | signed status, so a hacked outside program can't lie about the tank; the message's shape checked in the i9's gateware before any software reads it | — | step 5's secrets partition; an i9 free of instrument #1 |

The checker decides who may ask, and the pump side holds the limits, so a mistake in the checker
can't push the pump past them. This is the project's rule for its own bench: limits sit below
whatever asks (CLAUDE.md).

Each stage runs on QEMU first, with a simulated well in Rust on the Mac: a tank, a demand and a
pump. QEMU's `virt` machine has one serial port, which the pump side takes, and the outside program
speaks through the debug kernel's console, as step 1's second partition does. Then each stage runs
on the board, with Jon's approval for every load, as a measurement record. The Mac stands in for the
network box, so nothing has to be bought to finish stage 1 on QEMU.

## What it can't do

- **It protects only the way in that it guards.** A vendor's forgotten modem goes around it, and
  attackers have used victims' modems (CISA, AA26-097A). A town would have to find every other way
  in.
- **Someone at the controller can do anything.** So can someone who changes the guard's own software
  at the board.
- **In stage 1, a hacked outside program can show a false status,** or none.
- **A stolen signing key can run or stop the pump,** within the limits, until the key is replaced.
- **It is not what the UK's guidance calls cross domain,** which expects untrusted content "to be
  structurally verified in hardware" (NCSC, CISA and others, "Secure connectivity principles for
  operational technology"). The later gateware check is a step toward that.
- **It rests on what project #7 rests on,** the board's closed boot ROM and its firmware among them
  (`trusted-base.toml`).

## Open

For Jon:

- Whether stage 1's status should wait for signing. The draft says no: stage 1 changes nothing at
  the pump, whatever the status says.

To find out, before the stage that needs it:

- **A second serial port (stage 1).** seL4's device tree for the Star64 lists six and marks five
  `disabled` (`tools/dts/star64.dts`, at 3338f802). Whether the board's firmware leaves a second one
  ready to use is `unknown`.
- **What real towns run (stage 1).** The attack notice names two controllers, the MicroLogix 1100
  and 1400. The simulated one speaks Modbus over serial, because it is simple and open; how well
  that stands for them is `unknown`.
- **Replayed commands (stage 2).** The pump side could send out a fresh number for each command to
  sign. After a power cut it must never repeat one, which needs storage or the chip's random number
  generator, and a driver for either.
- **The signature (stage 2),** chosen with "Post-quantum readiness" in mind (`riscv-computer.md`).
- **The limits (stage 2).** A motor's rest time comes from its maker. The simulated one's is made
  up, and is to say so.
