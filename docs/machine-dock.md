# A brain that docks to machines

**Draft, 2026-12-28, revised the same day after an independent review ("How it was reviewed").
Nothing here is built.** Every claim about it is `unknown` until a stage below earns it a grade
(`verification.md`). It rests on what project #7 has shown so far (`riscv-computer.md`, "Step 4 has
begun"), and it is part of that project.

One small computer that plugs into a machine to run it, then unplugs and runs another. Jon,
2026-12-28: "one machine at a time, like an ipod. Almost like an old school ipod plugged into a
dock for playing it out loud, or wired headphones. you plug this into the machine to use the
machine. almost like an obd2 tool in a way, but the apps are for different robots/tools."

So there is a brain, a dock, and an app for each kind of machine. The brain is the VisionFive 2,
running programs kept apart by seL4. What others have built is in `prior-art.md` ("One brain, many
machines").

## The parts

```
 the brain                                                the dock      the machine

 person -- [ panel ] --start, stop--> [ guard ] --serial line--> [ controller ] --> motors
             ^  |                       ^  |      + one wire                          ^
   its lines |  | wheel          target |  | status, limits      cuts their power,    |
             |  v                       |  v                     with no software     |
            [ app: one live, of several     ]                           [ stop button ]
```

| part | what it does | trusted? |
|---|---|---|
| panel | shows the menu and the status, starts one app, and stops it. First as text; a screen and a wheel later | yes |
| app | one for each kind of machine. It decides where the machine should go next, and asks | no: assumed hacked or wrong |
| guard | the only part that can reach the dock. It reads the live app's ask, checks it, and writes a message of its own | yes, and the part to prove |
| controller | a microcontroller in the machine, a Raspberry Pi Pico 2 W first. It times the motors, reads the sensors, and holds the last limits | yes, for its own machine |
| stop button | cuts the motors' power by itself, and stays pressed until it is released by hand | yes, and it is no software |

- **The guard never passes a message on.** It writes its own, as the pump's guard does
  (`pump-guard.md`).
- **An app sees files, not a wire,** over 9P as in step 4. From the guard it gets `status` and
  `limits` to read and `target` to write. From the panel it gets `wheel` to read and `cons` to
  write, and what it writes there is marked as the app's, as step 4's console marks each client's
  lines. Whether the machine is stopped is said by the guard, never by an app.
- **While an app is live, any key is Stop,** but for the two that turn its wheel. The panel takes
  the keys, so an app can't miss one or hide one. A byte that comes in damaged is a Stop too.
- **The motors are not the brain's to time.** Each part gets its turn in ticks of 2 ms
  (`riscv-computer.md`, "Step 3 has begun"). Six parts with one tick each come round every 12 ms, so
  a target changes 83 times a second at most; with fifteen it is 33 (computed, not measured). Step
  pulses need finer timing than that, and are the controller's.

## Plugging in

1. **The machine says what it is:** its kind, its serial number, what it can move, switch and
   sense, and its own limits.
2. **The menu shows the apps for that kind.** A machine the brain doesn't know can be looked at and
   not moved.
3. **One app is for every machine:** a checkup, which reads status and faults. It is given no
   `target` file, so it can't ask for a move. It is the OBD2 part.
4. **The person starts an app, and that begins a run.** The machine moves only inside a run.
5. **Any stop ends the run:** a key, the stop button, the plug, a fault, or the brain falling
   silent.
6. **Only a person starts another.** Plugging back in, or letting the button go, starts nothing. To
   change apps, the machine has to say it has stopped.

**The limits are on both sides, and the stricter wins.** The brain has a file for each kind of
machine it can move, with that kind's limits. The machine states its own. A machine can ask for less
than the brain's file allows, never for more. A machine's file can live outside this repo, and the
build is told where; the repo's own machines are pretend ones.

## What the dock says

Six messages. The machine speaks only when it is asked.

| message | from | what it says |
|---|---|---|
| Ask | brain | "who are you", with a new number of the brain's, or "how are you". It moves nothing |
| Hello | machine | the answer to "who are you": the dock's version, the kind, the serial number, the brain's number and a new one of its own, and each thing it can move, switch or sense, with its unit and limits |
| Start | brain | a person started an app: begin a run |
| Target | brain | where everything the machine can move or switch should be, how fast, and how long that holds |
| Stop | brain | stop, and end the run |
| Status | machine | the answer to all the rest: which message it answers and whether that one was obeyed, each reading, any fault, and whether the machine has stopped |

- **A target runs out.** Each says how long it holds. When that time ends with no new one, the
  machine stops and the run is over. Klipper does this for a heater's pin, so that a host can't
  "enable the heater and then go off-line" (its `max_duration`).
- **A target says all of it at once,** so nothing is left on by an old one while newer ones move
  something else.
- **Every message after Hello carries both sides' numbers, the kind and the serial number, and a
  count.** An old message, one from before a restart, and one meant for another machine are refused.
- **Stop is the exception.** The machine obeys it whatever its numbers or count. The guard says it
  again until a Status that answers it says the machine has stopped.
- **Numbers are whole numbers in a named unit.** The kernel's proved configuration has no floating
  point (`riscv-computer.md`, "Built on seL4").
- **What the guard is asked and can't allow, it refuses.** It doesn't trim it to fit. The app gets
  an error, and if it asks for nothing better the last target runs out.
- **The guard stops too when the panel does.** The panel raises a count each turn, and when the
  count stands still the guard sends Stop. Otherwise a hung panel would leave the machine moving
  with no key to stop it.
- **A start is clean.** Asks from an app that isn't live are refused, and so is anything asked
  before the start. After a Stop the menu takes no start until the keys have been quiet for a time,
  so a key hit over and over stops the machine and doesn't start it again.

**What is asked of the machine's end.** The brain can't make these true:

- it powers up stopped, and moves only in a run, on a target of that run;
- it ends the run itself when a target runs out, when the dock's one wire opens, for however short a
  time, when the button is pressed, on a fault, and on Stop; and it drops whatever had already come
  in;
- it keeps its own limits, whatever it is told;
- its stop button cuts the motors' power with no software in the way, and its motors go off when its
  own program hangs;
- it says what "stopped" is for it: to coast, to brake or to hold. A raised arm that lets go falls,
  so this is each machine's own answer.

## Is the dock's language just Rust?

Jon asked, 2026-12-28. The types are: one crate, with no standard library, holds the six messages,
and both ends are built from it. The bytes on the wire are written down beside it, because Rust
doesn't promise them: "Type layout can be changed with each compilation" (the Rust reference,
`type-layout.md`). The two ends are different chips, 64-bit and 32-bit, built on different days, and
someone's machine may not run our code at all.

| way to the bytes | for | against |
|---|---|---|
| **A fixed layout of our own, with a proved reader** (proposed) | step 4 has done it for 9P, whose reader is proved with Verus to read a frame as its layout has it (`nine-p-proved`, `riscv-computer/steps.toml`). Six small messages | ours to write and keep |
| postcard, a common one for small Rust devices | a written format, stable since 1.0; both ends for free | takes more than one encoding of a value: `[0x80, 0x00]` is accepted as 0. Leaves versions to its users. No proof of it was found |
| Vest, which makes proved readers from a description | proofs without writing them | "a research tool under active development", whose description language isn't itself verified. Its current version pins a newer Verus than ours |

From postcard-rpc comes one idea to keep: its messages carry a number made from the shape of the
type, so two ends built from different shapes notice. Hello's version is to do that.

## The stages

Each load of a board needs Jon's approval (`riscv-computer.md`, "Rules for the board").

| stage | what it does | what shows it works | needs |
|---|---|---|---|
| 1. The words | the six messages, in Rust, as fixed bytes ending in a check value, and the two ends' rules about runs, on the Mac | **One reading:** a Verus proof that the reader takes a frame as the layout has it and no other way. **By hand:** frames written out by hand, and the crate built for both chips. **Damage:** a frame with a byte changed, lost or added is refused, the bytes that mark a frame's ends among them. **A bad line:** the two ends talk over a stream that loses, cuts, repeats and delays bytes, and the machine never moves outside a run. **Swapped:** the other machine is there between one message and the next, with the same count, and refuses. **Button and plug:** pressed and let go, or open for less than one message, and nothing moves until a Start | nothing bought |
| 2. The menu, on QEMU | a panel that takes keys, a guard, the checkup, two apps, and a pretend machine in a part of its own | **Limits:** a Verus proof that whatever an app asks, each Target the guard writes is inside both sides' limits, and none is written outside a run, for the checkup, to another kind of machine, or once the panel's count stands still. **By value:** the Targets that arrive are judged by what they say, not by how the machine moved. **Takeover,** on the verified kernel: with the live app swapped for one that tries everything, Stop still reaches the machine, in a counted number of rounds. **One live:** an app that was not started asks, before and after, and nothing reaches the machine. **Policy:** the description gives each app its files and nothing else. **Hung:** the guard, the panel and the app, each stopped alone, and the machine stops. **Controls:** a guard that skips the limits, one that ignores the panel's count, and a machine whose targets never run out each fail their test | stage 1; from step 4, a console that takes input, files whose contents change, and a client of two servers; a clock for the panel, the guard and the pretend machine that no app can read |
| 3. The brain on the board | stage 2's brain on the VisionFive 2, with the Mac playing the machine down a second serial port | measurement records, with the time from the key to the Stop on the line | a second serial port ("Open"); Jon's approval for each run |
| 4. A real machine's end | the controller's program on a Pico 2 W, with lights where motors would be, and the plug | the lights go out for each of these alone, each timed: the wire opened while targets still come; the serial line cut while the wire stays closed; the panel, the guard and the whole brain hung; the brain's power cut; the controller's program hung | the Pico as a lab target, or Jon's approval each time; the plug |
| 5. One small motor | one axis on the bench, on a low-voltage supply | the same, with the motor turning, and the button pressed and let go with the controller's program running and hung | its limits in `lab/limits.toml`; Jon's approval |
| later | starting by itself; a screen and a wheel; new apps with no rebuild; settings and patterns kept as data, played inside the guard's limits | — | a write to the board's storage, which is Jon's to approve; namespaces that change while running (`riscv-computer.md`, "The steps") |

Stages 1 and 2 are the seL4 side, and need nothing bought. In stage 2 the pretend machine is a part
beside the guard, so the guard's serial line first runs in stage 3: QEMU's machine has one serial
port (`pump-guard.md`, "The stages"), and the panel has it.

## What it can't do

- **A bad app can still move the machine badly,** any way the limits allow, at any moment its run is
  on. The limits are the whole of the protection.
- **It doesn't know what is in the way.** Nothing here senses a hand. It is no certified safety
  system (`DISCLAIMER.md`), and a machine that can hurt someone needs its own protection, below all
  of this.
- **The menu's Stop is software.** It rests on the panel, the guard, the kernel, the line and the
  controller. The stop button is the one that doesn't.
- **A machine can lie.** One that says it is another kind is moved by the wrong file. Only its own
  limits are left then.
- **Whoever holds the brain can use it.** There is no lock on it.
- **Apps are built in, thirteen at most.** A new one is a rebuild and a restart. The verified kernel
  has 16 domains, one the initializer's (`riscv-computer.md`, "Built on seL4"), and the policy check
  wants one for each part (`domains-apart`, `riscv-computer/steps.toml`), so the panel and the guard
  leave 13.

## Open

- **How much the board's port holds (stage 3).** At 115,200 baud a 2 ms turn is time for 23 bytes
  (computed). What comes between the guard's turns waits in the port, or is lost. QEMU's holds 16
  bytes and the board's is `unknown` (`riscv-computer/ns16550`). So the machine speaks only when
  asked, and an answer has to fit, or come in parts, Hello above all. Wires that hold the sender
  back are the other way.
- **The second serial port (stage 3).** seL4's device tree for the Star64 lists six and marks five
  `disabled`; the pump's guard needs one too (`pump-guard.md`, "Open", "The ports").
- **How a frame's start is found (stage 1),** when the plug goes in halfway through one. COBS
  (Cheshire and Baker) takes one byte value out of the data so that it can mark the ends, for one
  byte more in a frame of up to 254. It is the candidate. Which check value ends a frame is not
  chosen either.
- **The two numbers in Hello (stage 1).** Two are there so that a restart of one side shows. If both
  restart at once with nothing random and nothing stored, they can come out the same as before.
- **The times (stage 2):** how long a target holds, how long the panel's count may stand still, and
  how long the keys must be quiet. Shorter stops sooner; too short, and one lost message ends the
  run. The first is to be chosen for each kind, in its file.
- **The plug (stage 4).** One wire is a loop through the brain's side, which opens when the plug
  leaves. An electric car's plug has its signal pin shorter than the others, so that it lets go
  first (Wikipedia, "SAE J1772"; the standard was not read). Which connector is not chosen, nor
  whether it carries the brain's power.
- **Starting by itself (later).** Today the Mac loads the board's RAM each time. A brain that is
  carried has to start from its own storage.
- **Order.** The pump's guard and this share the serial line, the way it is watched, and the second
  port. Which goes on the board first is Jon's to say.

## How it was reviewed

The first draft, which was not committed, was read once, cold, by a separate session that was given
the file and none of the author's reasoning. It reported 12 findings, and each is answered above.
The worst were three ways the machine could move again with nobody starting it, a hung panel that
left it moving, and a machine swapped for another unnoticed. Runs, the second number in Hello, and
the panel's count came of them. These answers have not been reviewed. The scenarios are reasoning
and were not run, since there is no code.
