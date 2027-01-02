# A brain that docks to machines

**Draft, 2026-12-28, revised the same day after an independent review ("How it was reviewed"). Of
the stages below, the first is written, the second runs on QEMU, and the third ran on the VisionFive
2, once with a pretend table on its chip and once with that table on a Mac, down a wire. The
fourth's program is written and tried on a Mac, and has run on a Pico, by itself and once through
the board's brain. What fails on the brain's side is written, and its trial came to its end on both
at the second try: each time is within its limits, and what was said is not as planned in 15 tries
of 33. No machine is built.** Every other claim here is `unknown` until a stage earns it a grade
(`verification.md`). It rests on what project
#7 has shown so far (`riscv-computer.md`, "Step 4 has begun"), and it is part of that project.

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
- **Every stop ends the talk too,** with a run on or not, and so does letting the button go or
  closing the wire. The brain has to ask who the machine is again before a Start is any good. So a
  Start that was still on the wire when the button was pressed is refused when it comes.
- **The guard begins by saying Stop,** and comes back to it whenever an answer doesn't fit. A Start
  goes out once: if it is lost or refused, the person starts again.
- **One target is on its way at a time.** The guard sends the next only when its last message has
  been answered. Otherwise a line that holds messages back could let them out one after another, and
  the machine would go on for a hold with each.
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

- it powers up stopped, and moves only in a run, on a target of that run, or to let go when one
  ends;
- its own number in Hello is new each time it powers up;
- its clock goes on. A target's time runs out by that clock alone, so what cuts the motors when the
  clock stands still has to run off another;
- it ends the run itself when a target runs out, when the dock's one wire opens, for however short a
  time, when the button is pressed, on a fault, and on Stop; and it drops whatever had already come
  in;
- it keeps its own limits, whatever it is told;
- its stop button cuts the motors' power with no software in the way, and its motors go off when its
  own program hangs;
- it says what "stopped" is for it: to coast, to brake or to hold. A raised arm that lets go falls,
  so this is each machine's own answer;
- if it has to move to stop, as one that presses on something has to let go of it, it does that by
  itself, outside a run, in an order no message can change, and says it has not stopped until it is
  done. The guard says Stop until then, and no Start is taken.

## What is built

**Stage 1's words** (2026-12-28), in `firmware/dock`, which both ends are to be built from. It has
no standard library, and depends on nothing.

| what | grade | shown by |
|---|---|---|
| The reader takes a frame as its layout has it and no other way: exactly when the message can be written and the frame is that message's, check value and all | `proven` | Verus 0.2026.07.12, `firmware/dock/src/layout.rs` |
| That layout is the one written in words beside it (`SHAPE`, `firmware/dock/src/lib.rs`) | `trusted` | `dock-layout` in `trusted-base.toml`; on 20,000 messages the two agree (`every_message_is_laid_out_as_the_shape_says_and_read_back`) |
| Seven frames written out by hand are the messages | `tested` | `the_frames_written_by_hand_are_the_messages` |
| Damage: any one byte of those frames changed, lost or added, the bytes that mark the ends too, never makes another message, and the next frame is heard. So it is of the longest frames, on fewer values of each byte | `tested` | `a_damaged_frame_is_never_another_message_and_the_next_is_heard`, `the_longest_frames_damaged_are_never_another_message` |
| A bad line: bytes lost, changed, added, held back and old frames said again, with the button, the wire, faults and restarts at any time. A judge that asks neither end finds the machine driven only in a run a person started after the last stop | `tested` | `on_a_bad_line_the_machine_never_moves_outside_a_run`, and its control, `on_a_good_line_a_start_begins_a_run` |
| Swapped: another machine in its place, alike in all but its serial number or its kind, refuses | `tested` | `another_machine_in_its_place_refuses_what_was_for_the_first` |
| After a person's stop, with every Stop lost and the line holding back what was sent before, the machine is driven for less than two holds | `tested` | `what_was_sent_before_a_stop_drives_for_two_holds_at_the_most` |
| Button and plug: come and gone, and nothing moves until a person starts it | `tested` | `a_button_or_a_plug_let_go_starts_nothing`, `a_start_from_before_a_button_was_let_go_is_refused` |
| From any state the machine's end can be in, no one message and no one look drives it outside a run, begins a run but for a right Start, or keeps one on after a Stop. Of a Target it is checked with eight things at the most, and its limits tested with sixty-four | `checked` | Kani 0.68.0: `a_look_drives_only_in_a_run_that_was_on`, `a_start_begins_a_run_only_in_this_talk_with_nothing_held`, `a_target_changes_only_a_run_that_is_on`, `a_question_begins_no_run`, `a_machine_s_own_words_are_only_a_look`, `a_stop_always_ends_the_run` |
| The brain's end says a Start only when a person asked for one, and once, and a Target only in a run with its last message answered | `checked` | Kani 0.68.0: `a_start_is_said_only_when_a_person_asked`, `a_start_or_a_target_is_taken_only_when_it_may_be_sent` |

Every claim of the stage, with what each does not show, is in `riscv-computer/dock.toml`.

**A frame** is one byte that says which message, its fields, and a CRC-32C of all of that (RFC
3720), four bytes. Ask is two of the seven: "who are you" and "how are you". On the line it is
written with no 0 in it (COBS), so that a 0 can mark both ends, for three bytes more, and up to one
more for each 254 of a long frame's.

**A machine has sixty-four things at the most.** It was sixteen until 2026-12-29, when a massage
table was planned that has 51 (`massage-table.md`), and a unit was added then for force, a
thousandth of a newton. A Hello of them all is still one frame.

| message | bytes on the line | time at 115,200 baud |
|---|---|---|
| "who are you" | 12 | 1.0 ms |
| "how are you", or Stop | 26 | 2.3 ms |
| Target, for two things | 45 | 3.9 ms |
| Status, with three readings | 45 | 3.9 ms |
| Hello, with sixteen things | 253 | 22.0 ms |
| Hello, with sixty-four, the most there can be | 928 | 80.6 ms |

(Computed, not measured: ten bits to a byte.)

**To run it:** `cargo test -p tentzhen-dock`; `cargo kani -p tentzhen-dock`; and
`verus --crate-type=lib --edition=2024 firmware/dock/src/lib.rs`, whose last line is
"117 verified, 0 errors".

**What it doesn't show.** The rules rest on the controller saying what it sees: that the button was
in, or the wire open, at any moment since it last looked. They rest on its clock and on its new
number too, and each is shown to matter (`on_a_clock_that_stands_still_a_target_never_runs_out`,
`with_its_number_the_same_again_an_old_talk_moves_the_machine`). That is stage 4's to show, with
lights for motors ("The machine's end, with lights").
The brain's own limits, its panel and its apps are stage 2's, below. And no message says what
"stopped" is for a machine, to coast, to brake, to hold or to let go: a Status says only whether it
has stopped.

**Where it stays stopped and doesn't say why.** On a line that says every frame twice no run ever
begins. With a machine whose Stop or Status is laid out another way, the brain says Stop for ever,
and never gets to a Hello to see its version. So the guard has to tell the person when nothing it
hears makes sense (stage 2).

**Stage 2's parts** (2026-12-29), in `firmware/menu`: the panel, the guard, the checkup, the apps
and the pretend machines, with the dock's words between the guard and the machine. They take turns
in one program on a computer, so that the menu and the keys can be tried. **Nothing keeps them apart
there but the program's own manners.** That is seL4's to do, and below it does, on QEMU.

There are three pretend machines, each with an app:

- a **slider with a pump**: a carriage on a rail, a pump that is set to a level, and a gauge whose
  pressure goes on for a while after the pump is off. Its app goes back and forth and lays a bead
  one way, and the pump follows the speed;
- a **pen plotter**: two axes and a pen that is lifted. Its app draws a path, which is a list of
  places with speeds, and works out each axis's speed so that all arrive at once;
- a **massage table** with two hands and a person on it, whose app is a massage. A machine that
  touches people has five keys more that aren't Stop, and rules of its own in the guard
  (`massage-table.md`, "The simulation").

A fourth, of a kind the brain has no file for, is there to be looked at.

**To try it:** `cargo run -p tentzhen-menu --example play`, in a terminal of 80 columns and 33 rows
or more. `1` to `4` plug a machine in and `0` unplugs it, `b` is its stop button, and Ctrl-C ends
the program: those are your hands, and the brain doesn't see them. `,` and `.` go along the menu and
turn the wheel, Enter starts, and any other key stops. How to work the table is in
`massage-table.md`.

| what, on the Mac in one program | grade | shown by |
|---|---|---|
| Whatever the keys and the hands did, each Target was inside the brain's limits, in a run a person started | `tested` | `whatever_the_hands_and_the_keys_do_each_target_is_inside_the_limits_of_a_run_a_person_started` |
| One past a limit, the brain's or the machine's, is refused whole | `tested` | `a_place_one_past_any_limit_of_either_side_is_refused_and_not_trimmed` |
| Any key but the wheel's two stops the machine in the round it comes in, and so does a damaged one | `tested` | `any_key_but_the_wheel_s_stops_the_machine_and_so_does_a_damaged_one` |
| The panel, the guard and the app hung, each alone: the machine is driven no longer than 124 ms after | `tested` | `with_the_panel_the_guard_or_the_app_hung_alone_the_machine_stops` |
| What a person sees and does: the menu is the plugged machine's, a key hit over and over starts nothing, and a key meant for one machine starts nothing on the next | `tested` | `the_menu_is_the_plugged_machine_s_own`, `a_key_hit_over_and_over_stops_it_and_starts_nothing`, `a_key_meant_for_the_menu_before_starts_nothing_on_the_next_machine` |

The rest, with what is still to be shown, is in `riscv-computer/dock.toml`. The pretend motors start
and stop at once and miss nothing, so how well a real machine follows a path is `unknown`.

**The times it uses,** each a first guess to be tried: a target holds for 100 ms, the panel's count
may stand still for 100 ms, and the keys have to be quiet for half a second. **The wheel is not the
arrow keys:** one of those sends several bytes, and the first would be a Stop.

**Stage 2 on QEMU, begun** (2026-12-30), in `riscv-computer/brain`: the panel, the guard, the apps
and the pretend massage table, each in a partition of its own on seL4's verified kernel. A round of
the schedule is 12 ms, of which the panel and the guard get 2 each and the app and the table 4. The
panel has the serial port. The app has no device and no clock, and its only way to the table is to
ask the guard, in a page.

| what, on QEMU | grade | shown by |
|---|---|---|
| Someone lies down, the hands look them over and press on them, and a key stops it: the table's run is off within a round of when the panel took the key, and both hands go to their places | `tested` | `a_key_stops_the_brain_s_table_in_the_same_round_and_nobody_is_harmed` |
| **Takeover:** the same with the app hostile from the moment its hands are on someone. It holds up no stop, and none of the judge's lines is crossed | `tested` | `an_app_of_the_brain_s_that_is_taken_over_harms_nobody_and_can_t_hold_up_a_stop` |
| **Its control:** when that app can also write the page the guard speaks to the machine by, the table goes on after a stop and lines are crossed | `tested` | `an_app_that_can_write_the_guard_s_page_keeps_the_table_going` |
| On a processor a quarter as fast, a massage with every app in it, cut short by the key for the next part every five seconds, goes on until both hands leave. The guard and the app each miss three turns at the most | `tested` | `the_brain_keeps_up_on_a_processor_a_quarter_as_fast` |
| Writing a page it may only read, and reading the serial port, the clock and the processor's counter: the kernel stops each, and the debug kernel, on which this is run, reports it | `tested` | `what_the_brain_s_taken_over_app_is_not_allowed_is_reported_stopped` |
| The description gives each page one part that writes it and one that reads it | `tested` | `the_brain_is_four_partitions_and_each_page_has_one_that_writes_it` |

What one run of each gave (2026-12-31; the tests hold bounds and not these figures):

| run | after a key | hardest press | judge's lines crossed |
|---|---|---|---|
| the brain | off in 8 ms | 8.7 N | 0 |
| taken over, 463,662 hostile turns | off in 8 ms | 8.8 N | 0 |
| the control | still on 5 s later | 22 N | 3 |

**To run it,** from `riscv-computer/`: `cargo xtask test brain`, then `brain-taken` and
`brain-reached`, and `cargo xtask keeps-up` for the slower processor. Each builds the system, types
the keys itself and says what it saw.

**What it doesn't show.** The apps share one partition, so nothing keeps one app from another, and
no app that was not started has been tried. No part was hung there. The slider and the plotter were
not run there. The times are the schedule's, by QEMU's count of instructions at 2 ns each, and no
real computer's; and how long a key takes to reach the panel is not in them. Each result is of one
run with one person on the table, and one hostile app. The massage goes on at a quarter of the
speed, 8 ns an instruction, and nothing slower was tried. How fast the board is at this is
`unknown`.

**What running it apart found,** which one program on the Mac had not:

- **The pages were too slow.** Written out a byte at a time and then copied, what the guard lets the
  app read of the person took so long that one of the guard's turns was cut in five by the schedule.
  Each field is now a word of its own, written in place (`firmware/pages`). postcard and zerocopy
  are made for such things (their lines on crates.io, 2026-12-30; neither was read). Ours is one
  more thing the guard trusts, and so would theirs be.
- **A clock that several read can jump.** QEMU's clock keeps the high half of its time from the last
  read of the low half, by whoever it was. A partition stopped between the two got a time 4.3
  seconds ahead, and the guard ended the run. The three that share it now read both halves until the
  high one is the same twice (`a_time_is_right_wherever_another_reads_the_clock_meanwhile`).
- **The app's stack overflowed,** by reading the person's map as a value. It is read in place now,
  and each stack has as many pages with nothing in them below it, so that an overflow is a fault.
- **The app thought for too long at once.** To find where its hands may go, the massage judged every
  way along the back in one turn, for four or five rounds, and on a processor half as fast for so
  long that the machine stopped by itself, as it should when an app is silent. Now it judges five
  ways a turn while the hands rest, and begins as they rest anyway from one app to the next
  (`firmware/masseur/src/finder.rs`). It finds the same ways as before
  (`a_step_judged_once_says_what_it_said_three_times`), with a tenth of the work in a turn at the
  most (`no_turn_of_the_app_s_is_long`). With the old search put back, a run at half the speed
  fails (by hand, the same day).
- **The guard wrote everything again each round.** What the app may read of the person is over
  10,000 words, and from one turn to the next of a whole massage usually about 30 of them change
  (counted on the Mac, 2026-12-31). They lie in 40 strips now, one for each row of the back, each
  with a count of its own. The guard writes the strips that changed, and the app reads those whose
  count is new (`only_the_strips_that_changed_are_written_and_read`). It knows all that the guard
  has, whoever lies down, moves or leaves
  (`what_the_app_knows_of_the_person_is_what_the_guard_has`). And what fades with rest, once a
  second, fades one row after another and not all in one turn
  (`each_row_rests_once_a_second_and_one_at_a_time`).
- **At a quarter of the speed the brain stopped itself,** and the screen said "the machine refused".
  The guard's turns were longer than its time in the schedule, which cut them in two. Three times in
  a row its last message had no answer yet when it came to the next, and then it stops the machine,
  by its own rule (seen by hand, 2026-12-31, with a log of each turn). With the strips the massage
  goes on. A guard that was slowed on purpose had its turns cut too, and went on, so not every run
  with such turns ends so. The screen now says that the brain and the machine lost touch
  (`a_table_that_answers_late_three_times_in_a_row_is_stopped`).

## The second serial port

Read 2026-12-31, for stage 3, in StarFive's papers and in Linux v6.18's drivers, and the same day on
the board, in one run ("What the board said", below).

| what | how it is | where it says so |
|---|---|---|
| the port | UART1, at 0x10010000, the same kind as the first, with its registers four bytes apart | seL4's tree for the Star64 (`tools/dts/star64.dts`, at 3338f802), where it is `disabled` |
| its pins | the board sends on GPIO63, pin 35 of the header, and hears on GPIO60, pin 37; ground is pin 39. The adapter's pins are to be 3.3 V | StarFive's guide to the header, 1.3, its figures 8-3 and 8-4 |
| its two clocks | off until something turns them on: bit 31 at 0x1302024c and 0x13020250 | the chip's manual, preliminary V2, tables 148 and 149 |
| its two resets | held: bits 21 and 22 at 0x13020300, and 0x13020310 says when they are let go | the same, tables 193 and 197, and Linux's numbers for them, 85 and 86. On the board both are held, under the firmware built from source and under the one it came with (`measured`: the lab log's entries 51 and 38, the third word of each kind) |
| which signal is on which pin | a byte for each pin at 0x1304003c and 0x1304007c, and the top byte at 0x130400b4 for what it hears | the same manual, and `pinctrl-starfive-jh7110.c` |

**Who switches it on.** The pump guard's timer was held in reset too, and the build tool has U-Boot
let it go before seL4 starts (`pump-guard.md`, "Who sets the timer up"). The same way would do here:
a few words written at U-Boot's prompt, gone when the power is. The guard's partition then gets the
port's page and neither the clocks' nor the pins', so a guard gone wrong can't move them.

**What the board said** (`measured`: `lab/records/2026-12-31-vf2-second-serial-port.toml`, one run,
under the firmware built from source). The second port holds 16 bytes that came in and 16 that are
to go out, and not the 256 and 384 that the datasheet gives as the most. It was joined to itself
inside the chip, which needs no wire: of 400 bytes it gave back the first 16. The register in which
such a port may say how it was made reads 0, at the first port and at the second, so the chip
doesn't say it can hold a sender back by itself. The firmware leaves the second port's two clocks
off and its two resets held, and by its words neither of its pins drives. The first port's queues
are on, and how much they hold was not measured.

`cargo xtask board-ports` asked it, at U-Boot's prompt, and switched the port off as it was. Before
that it was tried on a pretend board, which does what the papers say:

| what, on the pretend board | grade | shown by |
|---|---|---|
| Ports of nine sizes, from 1 byte to 2,048, that say how they were made or don't, are found as they are. The second is switched off as it was, and nothing goes out of its pin | `tested` | `a_board_s_ports_are_found_as_they_are_and_the_second_is_left_as_it_was` |
| It is touched only while it is on, and nothing else is written but its clocks and its resets | `tested` | `the_second_port_is_touched_only_between_its_switching_on_and_off` |
| If the firmware left it out of reset, something may be using it, and nothing is written | `tested` | `a_second_port_that_is_out_of_reset_is_not_touched` |
| Sixteen things that can go wrong in the chip are each said, and it is switched off again if it can be | `tested` | `whatever_goes_wrong_is_said_and_the_second_port_is_switched_off` |
| A line that comes to U-Boot changed is not carried out, and is typed again | `tested` | `a_line_that_came_to_the_board_changed_is_typed_again_and_not_carried_out` |

On the board it typed 510 lines in about 4 s. What the chip does when a port that is off is touched
is `unknown`; the pretend board hangs, and the tool doesn't touch one.

**What it needs then.** A second USB serial adapter: the lab's Debug Probe has one port, and the
panel's keys and screen are on it. It has to do 1,500,000 baud at 3.3 V, and hold back what it sends
when its CTS pin says so ("The line, on the Mac"). By its papers a Pico 2 W can be that adapter, and
there is one on hand, so nothing is to be bought.

### A Pico 2 W as the adapter

Looked up on paper, its program written, tried on a Pico 2 W by itself and then on four wires to the
board, 2026-12-31. The brain's line went through it the same day ("The brain, with the table down a
wire").

| what the line asks | a Pico 2 W | where it says so |
|---|---|---|
| 1,500,000 baud | its serial port goes to a sixteenth of its clock, "7.8 Mbaud at 125 MHz" | RP2350 datasheet, build-date 2026-11-19, 12.1 |
| stops within 0.25 ms of being told | it looks at CTS "before transmitting each byte", and ends the byte it is on: 0.007 ms at this speed (computed) | the same, 12.1.4.2 |
| 3.3 V | its pins are supplied with 3.3 V | Pico 2 W datasheet, release 3 |
| a message's answer begins within 7 ms, with the Mac in it | both ways through the adapter and a Mac that did little else took 0.37 ms at the longest of 10,000 (`measured`). What the Mac's program does to make an answer comes on top | `lab/records/2026-12-31-pico2w-line-adapter-two-wires.toml` |

**The wires,** four of them. The three signals on the board's side are GPIO60, 61 and 63, whose
bytes are in the same two words of the chip's, so the third adds no word to write. Linux v6.18's
tree for the VisionFive 2 gives none of the three to anything, and its `jh7110-pinfunc.h` numbers
the port's RTS 67.

| from the board's header | to the Pico | what goes along it |
|---|---|---|
| pin 35, GPIO63 | GP5, UART1's RX | what the guard sends |
| pin 37, GPIO60 | GP4, UART1's TX | what the table answers |
| pin 38, GPIO61 | GP6, UART1's CTS | the guard's "send" and "wait" |
| pin 39 | a GND | ground |

**Its program is ours, in Rust, on the chip's RISC-V cores** (`pico/line-adapter`), with no
operating system. The chip has two kinds of core, and the boot ROM starts the kind a program is
marked for. The language policy puts Tock first and then Embassy, but Tock's `chips/rp2350` is for
the Arm cores and has no driver for this chip's USB (tock/tock at 92e82eda, and the branches of
Jon's fork, listed 2026-12-31), and Embassy's `embassy-rp` 0.10.0 doesn't build for the RISC-V ones
(tried the same day). `rp235x-hal` 0.4.0 does. One thing is given up by it: the chip can be told
once and for good to start signed programs alone, and only its Arm cores do that (RP2350 datasheet,
10.3).

What it does with the bytes is in a crate that needs no chip (`firmware/line-adapter`), so its tests
run on a computer. It is one loop that waits for nothing. It keeps 4,096 bytes each way. The
computer finds two serial ports: the line, at 1,500,000 baud whatever it is set to, and a second one
on which the adapter says how it is.

| what, on the Mac, with the chip, the line and the computer played | grade | shown by |
|---|---|---|
| 50,000 bytes go on each way, in order, none lost, however few either side takes at a time | `tested` | `every_byte_goes_on_in_order_both_ways` |
| While the guard says "wait", what it sends goes on to the computer | `tested` | `while_the_line_is_held_back_what_comes_goes_on` |
| A computer that takes nothing holds up nothing, and what is lost is counted | `tested` | `a_computer_that_takes_nothing_holds_nothing_up` |
| It measures how soon its own line stops | `tested` | `how_soon_the_line_stops_is_measured` |
| A computer finds it, with its two ports | `tested` | `a_computer_finds_two_serial_ports` |

**Its radio is to stay off.** A machine's end is no place for one: whoever got in by it could answer
as the machine does. The Wi-Fi and the Bluetooth are one chip apart, and one pin of the Pico's,
GPIO23, feeds both of its switches (Raspberry Pi's schematic of the Pico 2 W, 2024-07-19, sheet 2).
With both low "the regulators are disabled" (Infineon 002-30348 Rev. *B, table 1). That is how it
starts: the pin is pulled down at reset (RP2350 datasheet, the pad's register), and in the chip as
well.

So the program holds that pin low before it does anything else, and says what the pin reads each
time the Mac asks. It has no driver of the radio's. Nor has it room for the radio's own program,
which the Pico would have to load into it at each start: that takes 231,077 bytes, and the linker
gives ours 65,536. A test refuses a change to any of it (`the_line_adapter_has_no_radio_in_it`), and
the Quality Gate builds the program. The board's light is on the radio's chip, so it stays dark.
This holds only for our program: whoever can hold the Pico's button and load another can switch the
radio on. On the Pico the pin read low (`measured`, the record below). That the radio is then off is
not measured. A plain Pico 2 has none, and would do as well.

**Why not Raspberry Pi's own,** debugprobe (MIT; at 262f9625). It can heed CTS, though not as it is
set up for a Pico, and by its code it can pass on 1,600,000 baud's worth (computed). But one loop
does both ways, and while CTS says "wait" and its queue is full, that loop stands still and reads
nothing. If an answer was late, what the guard sends meanwhile would be lost past 32 bytes, a Stop
among it.

**An Arduino Nano can't do it.** Its ATmega328P runs at 16 MHz, from which its serial port makes
2,000,000 or 1,000,000 baud and nothing between (its datasheet, 7810D, tables 19-1 and 19-12), and
the board's port makes 1,500,000 or 750,000 there. It has no CTS, and its pins are at 5 V, which the
board's are not to be given.

**First without the board.** Two wires on the Pico bring the line back to itself: GP4 to GP5, and
GP7 to GP6. The Mac then sends it 10,000 messages as long as a massage's, times each until it is
back, and has it measure 100 times how soon it stops. `cargo xtask adapter-test`, in
`riscv-computer/`, does that and says whether the guard's end of the line can do with what it found.
It was tried on pretend adapters first: one that works, and 13 that don't, each of which it finds
out (`tested`: `an_adapter_that_works_is_found_to`, `what_is_wrong_with_an_adapter_is_said`).

On a Pico 2 W it ran once, for 20 s (`measured`,
`lab/records/2026-12-31-pico2w-line-adapter-two-wires.toml`):

| what | the guard's end needs | the Pico and the Mac |
|---|---|---|
| a message away, both ways, less its bytes' own time | 7 ms at the most | 0.37 ms at the longest, 0.16 ms on average |
| the line stops once told to wait | within 0.25 ms | within 0.007 ms, 100 times |
| bytes lost or damaged, of 2,670,000 | none | none |
| from one turn of the adapter's to the next | 0.213 ms, or its chip may lose a byte | 0.013 ms at the longest |

The Mac was doing little else. What a busy one does to the first row is `unknown`, and so is what a
wire to the board does to any of them.

The program is built with `cargo build --release` in `pico/`. Raspberry Pi's `picotool` loads it
into the chip's memory, once the Pico is plugged in with its button held. Nothing in its flash
changes, and the program is gone when it is unplugged. Loading it needs Jon's approval, and no
VisionFive 2. A MacBook asks whether to allow a new accessory, and lists its serial ports only once
someone says yes.

**Then the four wires, before any brain.** `cargo xtask board-wires`, in `riscv-computer/`, tries
them from U-Boot's prompt. A wire on the wrong pin could join two pins that both drive. So the board
first only listens, while the Pico holds the wire on its GP4 low: that wire is to be on pin 37 and
on no other of the board's three. The Pico's other two pins only listen, so once this wire is right
none of the board's can meet one of the Pico's that drives. Then the board drives pin 38 alone, and
pin 35 is not to follow it: were the two joined, both would drive one wire. Then 256 bytes go each
way at 1,500,000 baud, and those to the board wait in the Pico until the board says "send". At the
end every word that was written is put back and read again.

| what, on a pretend board and adapter with each wire high or low bit by bit | grade | shown by |
|---|---|---|
| Of the 512 ways to join the Pico's three pins to the board's three, each to any of them, to several or to none, one is right and is found to be. The others are each found out. In none do two ends drive one wire, two of the board's own among them | `tested` | `of_every_way_to_wire_it_one_is_right_and_none_has_two_ends_drive_a_wire` |
| If the port or one of its pins may be in use, or the Pico's radio is on, nothing is written | `tested` | `nothing_is_written_if_the_port_or_a_pin_is_in_use` |
| Twenty-three things that can go wrong with the right wires are each said, and every word is as it was | `tested` | `whatever_goes_wrong_is_said_and_every_word_is_put_back` |
| A word that can't be put back is named, and so is a board that hangs, where nothing is | `tested` | `what_is_not_as_it_was_is_said`, `a_board_that_hangs_is_said_to` |

On the board it ran once, for 10 s, and found the wires right (`measured`,
`lab/records/2026-12-31-vf2-pico2w-four-wires.toml`):

| what | the board and the Pico |
|---|---|
| the wire on the Pico's GP4 | on pin 37: held low, that pin alone of the three read low |
| to the board, 16 bytes at once | 256 of 256 right, and none came while the board said "wait" |
| from the board, one byte at a time | 256 of 256 right |
| lost or damaged, by the Pico's count | none |
| the nine words outside the port that were written | as they were before |

Two steps came after that, from a review of the code: pin 38 drives alone first, and the Pico is
asked whether it hears what it sends, which it does if its GP4 and GP5 are joined. They have run on
the board once, in the check before the trial through the board's brain, and neither found anything
(record `2027-01-01-vf2-pico2w-controller-trial`). That they find two pins that are joined has not
been tried there.

It doesn't look for the ground wire, nor for a wire on another pin than these six. One on the Pico's
3.3 V reads like a free pin, and the board would drive against it. So the wires are looked at first.
U-Boot sends its bytes one at a time, so a message as the brain
sends it, with no gap between its bytes, is not tried by it. Nor is how soon the Pico stops when it
is the board that says "wait". The brain has since sent its messages over these wires ("The brain,
with the table down a wire"). The Pico's program has a word more for this than the one that was
tried on two wires.

In stage 4 a Pico 2 W is the machine's own end. It can be this one, on the same four wires.

### The line, on the Mac

The guard's end of the line is written (`firmware/menu/src/cable.rs`, 2026-12-31), and runs on the
Mac against a pretend line, through the driver the board is to have. QEMU can't show this: its
machine has one serial port, and that keeps a sender waiting where a real line loses bytes. The
pretend port holds 16 bytes each way, each byte takes its time, and the schedule takes the processor
from the guard wherever it is. The panel, the guard, the app and the pretend table are the ones that
run on seL4.

**One wire more is enough there,** the board's RTS to the adapter's CTS. In each of its turns the
guard lets the table send, listens until the answer is in, holds the table back, does its own work
and sends. The other wire, by which the adapter would hold the guard back, is not used: the pretend
adapter takes all it is sent. The real one did in one run ("The brain, with the table down a wire").

**And a longer turn.** An answer, a target and the guard's work take 4 ms (computed), and its turn
is 2. On the board the table is no longer on the chip, so its 4 ms are free, and here the guard has
6 of each 12.

| what, on a pretend line at 1,500,000 baud | grade | shown by |
|---|---|---|
| With six people, one after another, a massage goes on for 40 s after the helper says that the map is right, with the key for the next part every five seconds. No byte is lost, no turn of the guard's is cut off, and the table has the Stop within 12 ms of the panel's turn that took the key | `tested` | `over_a_line_that_is_held_back_a_massage_goes_on_and_a_key_stops_it` |
| Its control: without the wire the port loses over 10,000 bytes in three seconds, and the brain never comes to know the table | `tested` | `without_the_wire_the_brain_never_knows_the_table` |
| The line fails in the middle of a massage: the wire off, or saying "wait" for ever; nothing coming to the table, or to the guard; an adapter that never stops sending; a jammed port. The table is driven for 112 ms more at the most, both hands go to their places, and nobody is harmed. Once the line is well, no run begins by itself | `tested` | `a_line_that_fails_ends_the_run_and_none_begins_by_itself` |
| A Hello that is lost is asked for again | `tested` | `a_hello_that_is_lost_is_asked_for_again` |

**How slow each end may be,** alone, with the others as in the second column
(`how_slow_each_end_of_the_line_may_be`; what lies between the last two columns was not looked at):

| what | in the plan | still goes on | no longer |
|---|---|---|---|
| from a message's end to its answer's start: the adapter and the Mac, both ways | 2 ms | 7 ms | 8 ms |
| how late the adapter does as the wire says | 0.02 ms | 0.25 ms | 0.3 ms |
| the guard's own work in a turn | 0.6 ms | 2 ms | 4 ms |
| one look at the port or the clock | 0.5 µs | 3 µs | 5 µs |
| the guard's time in each round | 6 ms | 4.5 ms | 4 ms |
| the line's speed | 1,500,000 | 1,500,000 | 750,000 |

The first is the round's: the answer, the guard's work, its message and the wait have to fit in one
round of 12 ms. If they don't, each answer comes a little later in the guard's turn than the one
before, until one is missed.

**What it doesn't show.** The plan's own numbers are guesses, but for the 0.6 ms, which is the
guard's longest turn on QEMU. A real adapter and the Mac have since taken less than the plan has
("A Pico 2 W as the adapter"). A real line's noise is not in it. What the guard's end did on seL4 is
below ("The brain, with the table down a wire"). How long a look at the port takes there is
`unknown`.

## The brain, built for the board

Stage 3 is to have the Mac play the machine. Before that, stage 2's brain is built for the
VisionFive 2 as it is, with the pretend table still on the chip (2026-12-31). That needs nothing
bought: the keys and the screen are on the one serial port the lab has an adapter for. It ran there
once, the same day ("What the board did", below).

**Two things differ from QEMU's.** The serial port's registers are four bytes apart. And the clock
is the chip's timer, which stands still until a program starts it. The guard does, and it alone may
write it: the panel and the table can only read it, and the app not even that. So none of them can
stop the clock the guard's rules go by.

**The panel waits for none of its bytes.** It has 32 to send in a turn, which at 115,200 baud take
2.8 ms, and its turn is 2 (computed). They now go when the port takes them, in the turn and in what
is left of the panel's time.

**The screen says how long the longest turns took,** the panel's and the guard's, on its last row
while nothing runs. On QEMU the build tool reads that from the computer's memory, which nobody
outside can do on the board. The guard leaves its number on the page it has for the panel, so no
part gets a new way to another.

| what | grade | shown by |
|---|---|---|
| The brain is built for the board on both kernels, under a policy of its own, as an image U-Boot can place | `tested` | `the_brain_is_built_for_the_board_under_the_board_s_policy` |
| That policy is QEMU's but for the clock's place and that the guard may write it, and everything else each part has is where it is on QEMU | `tested` | `the_board_s_brain_policy_is_qemu_s_but_for_the_clock` |
| A part that only reads the timer writes nothing to it, and counts as the guard does from when the timer first moves | `tested` | `a_clock_that_watches_counts_from_when_the_channel_moves_and_writes_nothing` |
| The panel gives the port no more than there is room for, and the whole screen gets there | `tested` | `the_panel_sends_no_more_than_there_is_room_for_and_says_how_long_turns_took` |
| The build tool can work the brain by its keys and its screen alone. Tried on a pretend board that runs the brain's real parts: a key stops the hands, and then a massage goes on to its end. Eight things that can go wrong there are each said | `tested` | `the_board_s_brain_is_worked_by_its_screen_alone` |

`cargo xtask board-brain` is that run, which took 160 s of the pretend board's time. It fails too if
a turn of the panel's or the guard's, but for its first, takes as long as its 2 ms.

**What the board did** (`measured`: `lab/records/2026-12-31-vf2-brain-on-the-board.toml`, one run,
lab log 98 to 100). On the verified kernel, a key stopped hands that were pressing on the pretend
person. The screen said so 482 ms after the key was sent, by the Mac's clock, with the line both
ways in it; on the pretend board it was 516. Then a massage went on through all six of its apps to
its end. The guard's longest turn took 0.32 ms of its 2, and the panel's 0.15. No letter was found
missing on the screen.

**What that run doesn't show.** Whether the judge in the pretend room saw anyone harmed, and when
the table's run was off: both are in the table's own diary, and not on the screen. No real machine
moved.

## Is the dock's language just Rust?

Jon asked, 2026-12-28. The types are: one crate, with no standard library, holds the six messages,
and both ends are built from it. The bytes on the wire are written down beside it, because Rust
doesn't promise them: "Type layout can be changed with each compilation" (the Rust reference,
`type-layout.md`). The two ends are different chips, 64-bit and 32-bit, built on different days, and
someone's machine may not run our code at all.

| way to the bytes | for | against |
|---|---|---|
| **A fixed layout of our own, with a proved reader** (what stage 1 built) | step 4 has done it for 9P, whose reader is proved with Verus to read a frame as its layout has it (`nine-p-proved`, `riscv-computer/steps.toml`). Six small messages | ours to write and keep |
| postcard, a common one for small Rust devices | a written format, stable since 1.0; both ends for free | takes more than one encoding of a value: `[0x80, 0x00]` is accepted as 0. Leaves versions to its users. No proof of it was found |
| Vest, which makes proved readers from a description | proofs without writing them | "a research tool under active development", whose description language isn't itself verified. Its current version pins a newer Verus than ours |

From postcard-rpc comes one idea to keep: its messages carry a number made from the shape of the
type, so two ends built from different shapes notice. Hello's version does that. It is the CRC-32C
of the layout as written in words, so a changed layout is a new version. It is seen only while Stop,
Status and "who are you" stay as they are, since those come before a Hello.

## The brain, with the table down a wire

The rest of stage 3 (2026-12-31): the table is no longer on the chip. The guard has the board's
second port, and the Mac plays the table at the other end, through the Pico. It was tried whole on
the Mac first, and then ran once on the board ("What the board did with it", below).

**What is different on the board.** Three parts take turns and not four: in each 12 ms the panel has
2, the guard 6 and the app 4. The guard maps the second port's registers where it had the table's
pages, and nobody else does. QEMU's machine has one serial port, so this guard runs on seL4 on the
board alone. A part takes its next turn 9 ms after its last began, or later, and not 6: with 6
ms of its own a guard would else take two in some rounds.

**Who switches the port on.** The build tool, from U-Boot's prompt, once the image in RAM is known
to be the one that was built. It finds the four wires right as `board-wires` does, and then leaves
the port on, saying "wait". If anything is wrong by then it puts the port and the pins back and
starts nothing. After that the port and its two pins stay on until the board is reset, whatever
comes of the run, and a run that fails says so.

**Where the two numbers in Hello begin.** The table's is four bytes from the Mac's own source of
random ones. The board has no such source. So the build tool leaves a byte in the port, in a
register that does nothing but keep one, and the guard's number begins with it. The rest is the
guard's clock. The byte comes from the Mac's clock, another every 64 s and the same again after four
and a half hours. Two starts that far apart, to the minute, can begin with one number.

**The Mac's table is the pretend one,** with its person and its judge, in a program and not on the
chip. So a run says whether anybody was harmed, by the table's own word, which the run with the
table on the chip could not.

| what | grade | shown by |
|---|---|---|
| The brain with a line is built for the board on both kernels, under a policy of its own, and for QEMU not at all | `tested` | `the_brain_is_built_for_the_board_under_the_board_s_policy` |
| That policy is the board's with the second port in the place of the table and its pages, and neither holds the other's description | `tested` | `the_line_s_policy_is_the_board_s_with_a_port_in_the_table_s_place` |
| After the wire check the port stays on and says "wait", with nothing in it but the byte that was left, or all is put back if anything was wrong | `tested` | `for_a_brain_the_port_stays_on_and_says_wait`, `a_port_that_was_to_stay_on_is_put_back_if_anything_is_wrong` |
| The whole run on a pretend board, from U-Boot's prompt on: a key stops the hands, and then a massage goes on through all six apps to its end. No byte is lost, and nobody is harmed | `tested` | `the_brain_and_its_table_at_the_end_of_a_line_go_through_a_massage` |
| Another image in RAM, or a wire that isn't right, and nothing is started. With either of the two wires that carry bytes off while a hand presses, the hands let go and the run is over. If the adapter is gone or its radio's pin is not low at the end, the run fails | `tested` | `a_line_that_is_not_right_starts_nothing_and_one_that_breaks_ends_the_run` |
| A run fails if the table wasn't at rest ten seconds after the key, had no Stop after it, harmed anybody or never pressed | `tested` | `a_brain_with_a_line_is_held_to_what_the_table_saw` |

The pretend board has the brain's own panel, guard and app, the port and the wires bit by bit, and
the adapter's own program. The guard reaches the port with the driver it has on the board, and finds
it as the wire check left it. The other side is the build tool as it is.

`cargo xtask board-brain-line` is that run. It says when the table had the Stop after the key, how
hard anybody was pressed on, and how the line went, and keeps every byte of it with its time. The
screen says how many bytes the guard's port lost and how many of its messages were cut short.

**What the pretend board doesn't show.** seL4 is not in it, nor how long the board's guard takes.
Nor is this computer's speed: the pretend board's clock stands while the Mac thinks.

**What the board did with it** (`measured`:
`lab/records/2026-12-31-vf2-brain-with-the-table-down-a-wire.toml`, one run, lab log 106 to 109). A
key stopped the hands, and then a massage went on through all six apps to its end:

| what | on the board |
|---|---|
| from the key to the Stop at the table | 6.3 ms, by the Mac's clock |
| from the key to the screen's word that it stopped | 508 ms |
| messages and answers | 13,305 of each: none lost, damaged or cut short, by the counts of the guard, the adapter and the Mac |
| the hardest press on the pretend person | 8.7 N, and none of the judge's lines crossed, by the table's word |
| the guard's longest turn | 4.0 ms of its 6, with the listening and the sending in it |
| the Mac's longest time to an answer | 0.86 ms, and 0.08 on average |

Once, 54.21 s after the run's first target, the guard sent no target in a turn. The pretend board
has the same turn, at 54.25 s and with the same aims before it and after it. It is the one in which
the helper's word that the map is right reaches the guard. Until then the guard moves the hands
itself, and from then on the app does, which had no map before and has asked for nothing yet
(`the_brain_and_its_table_at_the_end_of_a_line_go_through_a_massage` counts it). The table keeps to
its last target meanwhile: the next came 24 ms after that one, and a target holds for 100.

**What that run doesn't show.** It is one run and one key. A busy Mac, a wire that comes off while
it runs and a real machine are not in it. Nor is a port that jams. The guard goes on trying to send
until 5.8 ms of its 6 then. One turn in 256 looks through its stack first, which the pretend board
leaves out, so such a turn may take longer than its 6: `unknown`. No real machine moved.

## The machine's end, with lights

Stage 4, begun (2026-12-31). The Pico is no adapter here. It is the controller inside the machine,
and the brain's line goes straight to it, on the same four wires. The machine is a slider with a
pump, since the brain has a file and an app for one. It has no motors yet: a light is on while the
carriage's would turn, and another while the pump's would.

Its program is ours, in Rust: `firmware/controller`, which needs no chip, and `pico/controller`,
which joins it to one. It keeps the dock's rules with the code that Kani checked (`firmware/dock`),
and it is one loop that waits for nothing. **It has run on a chip only within the trial below.**

**Two clocks watch each other.** The plan asks that the lights go out when the program hangs, and
when its clock stops. The program and its time run off the board's crystal. The chip's watchdog
turns every pin off when it isn't set again in time. As a rule it runs off the crystal as well, and
would stop with it. Here it runs off a second clock, a ring inside the chip that needs no crystal
(RP2350 datasheet, 8.1.2.2 and 8.5). Once each millisecond the program looks how far the watchdog
has counted, and sets it again.

**Whether the watchdog needs the crystal all the same is `unknown`.** The ring gives it its ticks.
A tick is no clock, though: ticks "do not drive the clock inputs of any registers on the chip"
(8.5.1), and the one clock that the datasheet's list of clocks gives the watchdog is the program's
own (register WAKE_EN1, CLK_SYS_WATCHDOG; read 2027-01-01). Stopping that one "normally causes an
unrecoverable lock-up of the cores" (8.1.5). So with the program's clock stopped outright the
watchdog may count nothing. The made-up chip of the tests has it count on, which is how 8.5 was
first read, and no run on a Pico has shown either.

**And the program watches the crystal itself.** Between the two is a part that makes a faster clock
of the crystal's, the PLL. When the crystal stops, that part "may behave erratically", such as
"increasing to a very high frequency" (RP2350 datasheet, 6.5.3), and the program may go on at that
speed, setting the watchdog. The first version of this program took the crystal's stopping for its
own. On a made-up chip it noticed nothing when the program went on at a fifth of its speed with the
ring at its slowest, or at five times it with the ring at its fastest. Now each look also has the
crystal count by itself, 0.9 ms one time and 1.5 the next: the first is to be over by the next look,
and the second is not. All that can be read of the count is whether it goes on. What that says of a
stopped crystal is `unknown`, and either answer is wrong for one of the two.

| what fails, each alone | what turns the lights off | how soon at the most |
|---|---|---|
| the plug is pulled, for however short a time | the program | two turns of its loop |
| the stop button | the button itself: it cuts what the lights share, with no program in the way | at once |
| the line is cut, or the brain's power | the last target runs out | 100 ms, and two turns |
| the panel, the guard or the app hangs | the guard, or the last target running out | 124 ms |
| the program hangs, or stops with the crystal, or its time stands still | the watchdog | 21 ms, with the ring at its slowest |
| the crystal stops, and the program goes on, at a tenth of its speed to six times it | the program, or the watchdog if that is sooner | 21 ms |
| the ring stops, or the watchdog is off | the program, which then has a fault until it is powered up again | 2 ms, and four turns: one that stops just before a look is found at the next |

Each row is `tested`, on the Mac, with the brain's own parts, a made-up chip and a made-up line.
Each was tried with the ring at 4.6, 11 and 24 MHz, and at ten moments of the brain's round and of
the millisecond between two looks.

| what | grade | shown by |
|---|---|---|
| A person starts it, both lights come on, and a key turns them off within two rounds | `tested` | `a_person_starts_it_and_a_key_stops_it` |
| The rows above | `tested` | `the_plug_pulled_for_a_moment_turns_the_lights_off_at_once`, `the_button_cuts_the_lights_with_no_program_in_the_way`, `with_the_line_cut_or_the_brain_dead_the_last_target_runs_out`, `with_a_part_of_the_brain_hung_the_lights_go_off`, `with_the_program_hung_or_its_clock_stopped_the_watchdog_turns_the_lights_off`, `with_the_crystal_stopped_and_the_program_going_on_the_lights_go_off`, `with_the_watchdog_s_clock_stopped_the_program_turns_the_lights_off` |
| Their control: with no watchdog, a program that hangs leaves the lights on | `tested` | `with_the_program_hung_or_its_clock_stopped_the_watchdog_turns_the_lights_off` |
| Keys, the button, the plug, a cut line and damaged bytes, at any time for a minute: a light is on only in a run a person started, with neither the button nor the plug touched since | `tested` | `whatever_the_hands_and_the_line_do_the_lights_are_on_only_in_a_run` |
| With another number at the next power-up, a start from before it is refused | `tested` | `a_number_of_its_own_tells_one_power_up_from_the_next` |
| It keeps up with the line if a turn of its loop takes 200 microseconds or less | `tested` | `a_program_that_takes_200_microseconds_for_a_turn_keeps_up` |

**What the clocks can't see of each other.** The program's clock may go at seven tenths of its speed
beside the crystal and pass for right. If the brain dies as well, the last target drives for up to
145 ms and not 100 (`a_program_s_clock_a_fifth_too_fast_or_four_tenths_too_slow_is_found_out`). The
crystal itself is held only to the ring, which may run anywhere from 4.6 to 24 MHz, by the
datasheet. So a crystal that goes five times too slowly can pass too, and the last target then
drives for half a second (`a_crystal_six_times_too_fast_or_ten_times_too_slow_is_found_out`).

**The wires.** The first four stay as they are ("A Pico 2 W as the adapter"). The rest:

| the Pico's pin | what goes to it |
|---|---|
| GP10, pin 14 | the plug: a jumper wire to one of the board's grounds. Pulling it is unplugging |
| GP11, pin 15 | the row that both lights share |
| GP12, pin 16 | a resistor of 330 ohms to 1k, then the carriage's light, then the shared row |
| GP13, pin 17 | the same for the pump's light |
| GND, pin 18 | the stop button, or a jumper wire in its place, then the shared row. Pulling it is pressing |

A light's long leg is on the resistor's side. Both sensing pins are pulled high inside the chip, so
a wire that falls off counts as a plug pulled or a button pressed. The radio's switch is held low
from the first act, as in the adapter (`the_controller_has_no_radio_in_it`).

**Its number** is one the boot ROM draws at each start (RP2350 datasheet, 5.4.8.17).

**What others do.** Machine tools have a "charge pump": the computer sends a pulse that has to keep
coming, and a circuit cuts the motors' power when it stops, whatever stopped it (`prior-art.md`,
"One brain, many machines"). That rests on no clock of the chip's at all, and takes a few parts.
Whether a motor is to have one is stage 5's to settle.

**What this doesn't show.** The chip is made up, from its datasheet. What the real one does when
each of these fails is the trial's to say, below. Of a crystal that stops it has said only that
the chip, held so, told nothing more (record `2027-01-01-pico2w-controller-trial-silent`): nothing
on the chip is shown to turn the lights off then, which is one more reason for the circuit above. A
turn took 191 microseconds at the longest in the trial's runs, by the chip's own clock
(record `2026-12-31-pico2w-controller-alone`), and with more than 213 the chip may lose a byte. A
pin that is stuck on, by a short or a burnt chip, is seen by nobody: the stop button still cuts it.
And a program that is only in the chip's memory is not what starts after the watchdog: whatever is
in its flash is.

## The trial of the Pico alone

What the Pico does when its own program or one of its clocks fails needs no brain on a board to find
out. `pico/controller-trial` is the controller as it is, with a small brain in the same chip that
keeps both lights on. Then one thing fails, and the trial times when the lights' pins go off. It
does so for eight kinds of failure and a start with none, ten times each, and tells the Mac what it
found. **It has run through once on a Pico, and all but one went as the plan has it.** That one, the
crystal's, was not measured (record `2026-12-31-pico2w-controller-alone`). Two runs before it tried
nothing, for a wire that was off, and now it waits for both. **With another way to time the
crystal's it did not come to its end on a Pico** (record
`2027-01-01-pico2w-controller-trial-silent`). **So the Pico's program now leaves the crystal's out,
and starts 80 times. As that it has run through once on a Pico, all of it as the plan has it**
(record `2027-01-01-vf2-pico2w-controller-trial`).

**Who holds the watch.** A program that hangs can't time its own end, and the watchdog's reset ends
everything but a few registers, the memory, and the chip's third clock. That one is made for
sleeping, and goes on through a reset. It may be wrong by a fifth, so each time it is first held to
the crystal, for the third of a second that the lights are on. The boot ROM is told to start the
trial again from memory after each reset (RP2350 datasheet, 5.2.4 and 5.2.5, and its published
source, `varm_boot_path.c`), so what is in the flash is never started. The first thing the trial
does then is to look at the two pins, before the chip's library takes them: that resets every pin,
so a light that the watchdog had left on would be off by the library's hand. Then it reads the third
clock. So a time from such a start is the latest that the lights can have gone off, and the chip's
own start is in it. How long that takes is measured by itself, with nothing failing. Where the
program goes on, its own time does, to the microsecond.

**Once the crystal has stopped, nobody does until the next start.** In the run on the Pico the third
clock read what can't be then, before the failure or far past it. Why is `unknown`. So now the
program asks no clock: it looks at the two pins, and starts the chip again as soon as both are off.
The next start, whose crystal is right, asks the third clock, less how long a start takes. If the
lights are still on after 50,000 looks it says so, with no time. A reading that can't be, ten
seconds or more from the failure, is counted as lost and is in none of the times. One that is sooner
than a start takes isn't as the plan has it either. What the third
clock read meanwhile is told as well, for whoever would know why. On the made-up chip, whose third
clock now reads as wrong as the real one's did, this does as it should.

**On a Pico the trial told nothing more with this in it.** In four loads of two builds the Mac never
found its port, in up to 13 minutes, and the build from before it, loaded between them, came to its
end in 54 seconds (record `2027-01-01-pico2w-controller-trial-silent`). The earlier of the two
differs from that one in the trial's own logic alone. So the chip stops in what this adds: it is
held with its crystal off, which the datasheet says not to do while the PLL runs (6.5.3), where the
first version left at the first look. Where it stops is `unknown`, and so is whether the lights'
pins were on. There were no lights, and the boot ROM erases the memory before the Mac can read it
(5.2.2).

**So on a Pico the crystal's try is left out.** The program that is loaded into one says so at each
beginning (`LEAVES`, in `pico/controller-trial`), tries the other eight, and tells what it left
out. The Mac takes the crystal's as left out, and no other. The made-up chip still tries all nine.
One made-up chip goes no further once its crystal has stopped, its lights on, as far as is known of
the real one: with the try in it the trial never ends there, and with it left out the other eight
are as planned (`a_trial_that_leaves_the_crystal_s_out_ends_on_a_chip_that_it_would_stop`). What a
Pico does when its crystal stops is as `unknown` as before, and now nothing here asks it.

| what fails | how | what is to turn the lights off |
|---|---|---|
| nothing | the chip is told to start again | the reset, and this times the start |
| the program, with the watchdog off | it only looks at the pins | nothing: they are to stay on, or the rest shows nothing |
| the program | the same, with the watchdog on | the watchdog |
| its time | the timer is stopped | the watchdog |
| the plug | the chip is told to read its pin as open | the program |
| the brain | it says nothing more | the last target running out |
| the watchdog | it is switched off | the program |
| the crystal, on the made-up chip alone | it is switched off | the program, or the watchdog |
| the ring | it is switched off | the program |

**What the Pico did**, ten times each, `measured`:

| what failed | the lights' pins were off | by |
|---|---|---|
| the program | within 8.43 ms, and on until 8.36 | the watchdog |
| its time | within 8.50 ms, and on until 8.42 | the watchdog |
| the plug | after 9 microseconds at the most | the program |
| the brain | after 88.2 to 98.9 ms | the last target running out |
| the watchdog | after 0.69 to 1.60 ms | the program |
| the ring | after 0.69 to 1.59 ms | the program |
| the program, with the watchdog off | never, in the 300 ms it was watched | |
| the crystal | `unknown` | |

A start took 12.1 to 12.2 ms. When the crystal was stopped, the first reading of the third clock was
before the failure or far past it, each time, and the trial took its time as over. The other way to
time that one, above, was written after this run, and on a Pico it never came to its end.

With the crystal's left out it ran again on 2027-01-01, and the Mac held what it found to the same
plan. That run's figures are in record `2027-01-01-vf2-pico2w-controller-trial`.

Stopping the crystal or the ring may leave a chip dead that isn't as its datasheet says, so they
come last. It also says how long the controller's longest turn took, how fast the ring went, and
whether any of its starts had a number that one before had.

**What it needs** is a Pico 2 W on the Mac's USB and the wires above, with the plug's wire to a
ground of the Pico's own (pin 13). The four to the board can be off. **They go on, and come off,
with both boards unpowered. While they are on, the board has to have power before the Pico does, and
keep it until the Pico has none:** the Pico drives one of them high, and whether the board's chip
stands that while it is off is `unknown`. The board is to be seen alive before the Pico is loaded,
by what its serial port says: on 2027-01-01 its power cable was out, and the Pico ran on its wires
for about five minutes before anyone looked. And with the four on and the board powered, the Mac
did not find a Pico that was plugged in with its button held, four times of four, and with them off
it did; why is `unknown` (record `2027-01-01-pico2w-controller-trial-silent`). Later that day it
found one so at the first try, and what differed is `unknown` too (record
`2027-01-01-vf2-pico2w-controller-trial`). The lights are for a
person to see. Without them, a wire
from GP11 (pin 15) to a ground will do. It is loaded into the chip's memory as the adapter is, and
needs Jon's approval as that does. `picotool info -a` is to say first what is in the flash, without
writing: were the restart from memory not to work, that is what would start. It takes about 50
seconds, and only then does the Mac find its two serial ports: between two runs it is the line
adapter, for what comes next. `cargo xtask controller-trial <the second serial port>`, in
`riscv-computer/`, reads what it found and says what isn't as the plan has it. If the lights stay
off for a wire, it tries nothing, and `controller-trial` says which it is and how both are now. Once
both have been good for two seconds the trial begins anew by itself, so one load is enough. If they
stay off for another reason, it says what fault the controller has. If the port never comes, and the
Mac isn't asking whether to allow it, the chip may have stopped in one of the tries: that is a
finding too, and whether the lights are still on is the first thing to look at. Unplugging it ends
it. That is what came of four loads on 2027-01-01, each with the crystal's try in it, with no lights
to look at.

| what | grade | shown by |
|---|---|---|
| When it says that the pins went off is when their power went, but for a start's own time and what its clocks can't tell apart, on a made-up chip | `tested` | `what_a_trial_says_is_what_was_so_whatever_the_clocks_are` |
| A chip that isn't as it should be shows, in each way tried | `tested` | `a_chip_that_isn_t_as_it_should_be_is_told_from_one_that_is` |
| The Mac holds it to the plan, and names each way tried in which it isn't | `tested` | `a_controller_s_trial_is_held_to_the_plan` |
| With the crystal stopped, what the third clock reads is in none of the times, and the next start's is, whoever turned the lights off | `tested` | `what_a_trial_says_is_what_was_so_whatever_the_clocks_are`, `a_crystal_s_try_is_told_by_what_is_known_of_it` |
| Lights that never come on are told with which wire is off, or which fault there is | `tested` | `lights_that_never_come_on_are_told_with_what_the_controller_saw` |
| One that waits for a wire begins anew once both have been good for two seconds, and not before; the Mac waits with it | `tested` | `a_trial_that_waits_for_a_wire_begins_anew_once_both_are_good`, `a_trial_is_watched_until_its_wires_are_good_and_it_is_over` |
| What the real chip does when each fails but the crystal | `measured` | record `2026-12-31-pico2w-controller-alone` |
| With the crystal's other timing in it, it did not come to its end on a Pico, and as it was before that it did | `measured` | record `2027-01-01-pico2w-controller-trial-silent` |
| With the crystal's left out it ends on a made-up chip that its stopping would end, the other eight as planned, and with it in it never ends there | `tested` | `a_trial_that_leaves_the_crystal_s_out_ends_on_a_chip_that_it_would_stop` |
| With the crystal's left out it came to its end on a Pico, the other eight as planned | `measured` | record `2027-01-01-vf2-pico2w-controller-trial` |
| What it does when the crystal stops | `unknown` | |

**What it can't show.** It reads the pins, not the light. If the third clock lost time while the
crystal was stopped, but less than the lights took to go off, that time would look shorter than it
was, and nothing here would notice. A start that finds a light on ends the trial, and none is made
to on purpose: that it would be seen rests on the datasheet, and on the same register showing both
lights on while the program runs. It pulls no real wire and presses no real button, and its brain is
not the board's: the four wires and the VisionFive 2 are in the section after this, and a hand comes
after them.

## The trial through the board's brain

The same trial, with the brain on the VisionFive 2 in place of the one in the Pico: the keys, the
panel, the guard, the app and the four wires are the real machine's. The Pico still makes its own
program and clocks fail, ten times each. **It has run on the board once, with the crystal's left
out: a key started each of 80 runs, and both ends were as the plan has it** (record
`2027-01-01-vf2-pico2w-controller-trial`). A run begun earlier that day went no further than the
Pico, whose own run never ended with the crystal's in it (record
`2027-01-01-pico2w-controller-trial-silent`).

**One load of the Pico does both.** Once its run by itself is over it is the line adapter, so the
Mac finds the four wires right with the check that "A Pico 2 W as the adapter" has. Then it
tells the Pico to begin again, with the board's brain this time, and starts that brain. The Pico
waits up to 30 seconds for its lights.

**A key starts each run**, 80 of them with the crystal's left out, as the Pico's program has it,
and 90 on the made-up chip that tries all nine. The chip starts anew after each failure, with a new
number,
and the dock's rule is that only a person starts a machine. So the brain has to find it, and wait.
The Mac is that person: it waits until the screen says "Enter starts", lets 0.7 seconds pass, in
which no run may begin, and presses the key. Both lights are on while the carriage goes out, and the
failure comes 0.3 seconds in.

**Two ends are asked, and neither knows the other's answer.** The Pico says how soon its lights went
off, by the same clocks and to the same limits as by itself. A light that is on within half a second
of a start ends its trial: no key can have come so soon. The brain's screen says why the run was
over:

| what fails | what the screen is to say |
|---|---|
| the plug | "it was unplugged" |
| the watchdog, or the ring | "the machine has a fault" |
| the line, which the Pico no longer listens to | "the machine stopped answering" |
| anything that starts the chip again, or hangs it | that, or "the brain and the machine lost touch" |

`cargo xtask board-controller <the board's serial port> <the Pico's first> <the Pico's second>`, in
`riscv-computer/`, does all of it, in two and a half minutes by the pretend board's clock, and in
less with the crystal's left out. It starts
nothing if the image in the board's memory is another, if a wire is found to be off, or if the
Pico's own run ended early. If the brain stops short, the Pico is asked all the same.

**What it needs** is what the trial of the Pico alone does, and the four wires, with the board's
power on first. The Pico's own run is to be over, and as planned, before anything is loaded into the
board. The board is at U-Boot's prompt with the brain's image in its memory, as for "The
brain, with the table down a wire". What the Pico found in its last run is said first, since it
forgets that once the next begins. A run with the board that ended early can be tried again with no
new load of the Pico.

**What the run found**, ten times each, `measured` (record
`2027-01-01-vf2-pico2w-controller-trial`):

| what failed | the lights' pins were off | by | the screen said |
|---|---|---|---|
| nothing: a start on purpose | | | "the machine stopped answering" |
| the program | within 8.40 ms | the watchdog | "the machine stopped answering" |
| its time | within 8.27 ms | the watchdog | "the machine stopped answering" |
| the plug | within 0.00 ms, to the two places the Pico gives | the program | "it was unplugged" |
| the line | within 99.12 ms | the program | "the machine stopped answering" |
| the watchdog | within 1.57 ms | the program | "the machine has a fault" |
| the ring | within 1.47 ms | the program | "the machine has a fault" |
| the program, with the watchdog off | never, in the 300 ms it was watched | | "the machine stopped answering" |
| the crystal | left out | | |

The brain's longest turns were 139 microseconds for the panel, of its 2000, and 3220 for the guard,
of its 6000, by its own count, and its guard's port lost no byte, by its own word. The Mac's tool
took 142 seconds, by the Mac's clock to the second.

| what | grade | shown by |
|---|---|---|
| The whole of it, on a pretend board that runs the brain's own parts, with the trial's own program at the other end of a line that goes bit by bit: 90 runs, each by a key, all as the plan has it. So too with the wire low while the chip starts, and with a wire that is loose for a moment. And 80 runs with the crystal's left out, on a made-up chip that its stopping would end | `tested` | `a_controller_s_trial_goes_through_the_board_s_brain` |
| It starts no brain where it is to start none: five ways | `tested` | `a_controller_s_trial_with_a_wire_off_starts_no_brain` |
| A slow watchdog, a dead light, a light that comes on again, one that is on before any key, a restart where none should be and a key that nobody pressed are each found | `tested` | `a_controller_s_trial_that_goes_wrong_with_the_brain_says_where`, `a_chip_that_isn_t_as_it_should_be_is_told_from_one_that_is` |
| Any other words on the screen are said to be wrong | `tested` | `what_the_brain_s_screen_says_of_a_trial_is_held_to_the_plan` |
| Between two runs the Pico is the adapter, and begins one with the board only when told to, with both of its own wires good | `tested` | `between_two_runs_it_is_the_adapter_and_tells_what_was_found_and_begins_the_next` |
| The same on the VisionFive 2 and a Pico, with the crystal's left out: 80 runs, each by a key, both ends as the plan has it, once | `measured` | record `2027-01-01-vf2-pico2w-controller-trial` |
| The crystal's, on the two | `unknown` | |

**What it can't show.** Stage 4 also asks for what fails on the brain's side: its power cut, and the
panel, the guard or the whole brain hung. Nothing here does that. The plug is a pin that is told to
read open, and the line is cut by the Pico's own program, not by a hand. The section after this is
for the three parts hung and for a hand on the plug's wire. And only the controller's turn is timed,
not the trial's own work between two, so whether the Pico's chip lost a byte of the board's isn't
known.

## The trial of the brain's side

What stage 4 asks of the brain's side: the panel, the guard and the whole brain hung, each alone,
and the plug's wire pulled by a hand while a run goes on. **It is written, and tried on a pretend
board and a made-up chip. It ran on the VisionFive 2 and a Pico twice, on 2027-01-01. The first run
did not come to its end. The second did: every time is within the limits below, and what the
controller and the screen said is not as planned in 15 tries of 33 ("What the boards did",
below).** The brain's power cut is not in it ("What it can't show", below).

**The Pico makes nothing fail this time.** Its controller runs as it is, with the board's brain at
the other end of the wires, and the trial only looks at the two pins that the lights are on. There
are 33 tries, each one start of the chip: ten with the panel still, ten with the guard, ten with
both, and three in which a hand pulls the plug's wire.

**A part of the brain stands still on purpose.** One image of the brain is built for this trial and
for nothing else, `brain-line-stands`. It is the brain with a line, under that brain's policy, and
its description tells the panel and the guard another role each. In that role a part counts the
runs that begin, and in its own ten it does nothing at all for two seconds, and then goes on as if
nothing had been. In the third ten both do. The app can say nothing to the machine by itself, so
with both still the whole brain is. No other description of the brain gives those roles.

**From when.** The Pico can't see a part of the brain stand still, and no wire tells it. So the
part stands still on a word that the Pico's own controller says: that its carriage is 16 mm from
the middle of its rail, which is 0.3 seconds into a run. The part can't have that word before it is
said. So the lights were on for no longer after the part stood still than after the start of the
controller's turn in which the last byte of that word went to the line. What the Pico tells is that
time, which is the longest it can have been. A pull of the wire is timed from the start of the last
turn in which the wire still read to go to a ground.

**Off** is both pins off with no run on. Both lights are off for a moment at each end of the rail,
with the run still on: the carriage is where it was to go, and the pump is off. The pretend board
showed that (below), so the controller now says whether a run is on, and the trial asks it.

| what fails | the lights are to be off | what turns them off | the screen is to say |
|---|---|---|---|
| the panel stands still | 99.0 to 157.4 ms after the word | the guard, which gives its panel 100 ms and then says Stop | "the panel stood still" |
| the guard stands still | 98.6 to 119.4 ms after the word | nobody: the guard's last target holds for 100 ms | "the app asked for nothing more" |
| both stand still | the same | the same | that, or "the panel stood still" |
| a hand pulls the plug's wire | within 0.43 ms of the last turn in which it read closed | the controller's program | "it was unplugged" |

Where each number comes from is written beside it (`What::within`, in
`riscv-computer/xtask/src/stands.rs`). The controller is also to say why its run ended: a Stop, a
target that ran out, the wire. And once the lights are off the Pico looks on for three seconds, or
ten after a hand, while the part goes on again or the wire is put back. No light may come on again
then: only a key starts a machine.

**The screen has no words for a guard that stood still.** When the guard goes on, it finds a
machine whose target ran out, and the screen says "the app asked for nothing more". That blames the
app for what the guard did. It is what the pretend board showed, and it is not changed here
("Open").

`cargo xtask board brain-line-stands` builds the image, and
`cargo xtask board-stands <the board's serial port> <the Pico's first> <the Pico's second>`, in
`riscv-computer/`, does the rest: the four wires are found right, the Pico is told to begin, the
brain is started, and the Mac presses the key for each run as in the section before this. For the
last three it says when to pull the wire, 0.3 seconds into the run, and when to put it back. With
the wire still out the controller starts nothing, and the Mac says so and tries again. It takes
about four and a half minutes by the pretend board's clock. If a run does not begin, the Mac
presses no more keys, and asks the Pico for what it found for up to 285 seconds: a hand's try is
given up only after two minutes, and the one after it waits as long for its lights. What the Pico
says is kept as it came, as `controller-stands.raw` in `riscv-computer/target/xtask/`.

**What it needs** is what the trial through the board's brain does, and three things more. The
Pico's program is to be this one: the one loaded on 2027-01-01 has no such trial. The image in the
board's memory is to be `brain-line-stands`. And a person is at the bench for the last three runs,
with the plug's wire in reach: the one from the Pico's pin 14 (GP10) to its pin 13. Two of the
Pico's wires go from the Pico to the Pico. It is the one whose ends are on pins next to each other,
and the other, from pin 15 to pin 18, stays on. In the first run on 2027-01-01 the person did not
know which was meant, and pulled none.

| what | grade | shown by |
|---|---|---|
| On a made-up chip, with a brain at the other end that says Stop or falls silent when it has the word, and a hand on the wire: each of 33 tries is told as it was, to within four turns of the program's, with why the run ended, and nothing comes on again | `tested` | `what_fails_at_the_other_end_is_timed_from_the_controller_s_own_word_or_its_wire` |
| Lights that are off for a moment in a run that goes on are not taken for off, nor for a light that came on again | `tested` | `lights_that_are_off_for_a_moment_in_a_run_that_goes_on_are_not_off` |
| A brain that goes on, one that begins again by itself, no key, a hand that never pulls, a wire left out, a chip that starts again and a light that is on too soon are each told | `tested` | `what_goes_wrong_at_the_other_end_is_told` |
| A part stands still once in a run, when the carriage is far after it was near, for two seconds, in its own runs alone | `tested` | `a_part_stands_still_once_in_a_run_when_the_carriage_is_far_and_in_its_own_runs_alone` |
| The trial's description of the brain is the line's but for the two roles, and no other gives them | `tested` | `the_brain_whose_parts_stand_still_is_the_line_s_but_for_two_roles` |
| The whole of it, on a pretend board that runs the brain's own parts with those two standing still, and the trial's own program at the other end of a line that goes bit by bit: 33 runs, each by a key, both ends as the plan has it. There the lights were off 110 to 135 ms after the word with the panel still, 100 to 105 ms with the guard or both, and 0.04 ms after the wire. Each of the two parts did nothing for two seconds in twenty of the runs, by the pretend board's count | `tested` | `the_brain_s_side_fails_and_the_machine_stops_each_time` |
| It starts no brain with another image in the board's memory, or with a Pico whose own run ended early | `tested` | `a_trial_of_the_brain_s_side_with_something_off_starts_no_brain` |
| A brain whose parts never stand still, two keys that nobody pressed, a hand that never pulls and one that leaves the wire out are each found, and both ends are asked | `tested` | `a_trial_of_the_brain_s_side_that_goes_wrong_says_where` |
| A pull while both lights are off with the run on is told with no light seen on after the wire; a wire that is out at the chip's start, one that goes back for a moment once the lights are off, and a pull after a Stop are each told as they were | `tested` | `a_pull_in_the_dark_a_wire_out_at_the_start_a_bounce_and_a_late_pull_are_told_as_they_were` |
| Each try is held to its limits, to a light seen on after the word or the wire, to why its run ended and to a wire put back, and each run to its words. The two ends count the same runs by the same word, and the plan's numbers and words are held as they are written here | `tested` | `what_the_pico_found_of_the_brain_s_side_is_held_to_the_plan`, `what_the_screen_says_of_the_brain_s_side_is_held_to_the_plan`, `both_ends_of_the_trial_of_the_brain_s_side_go_by_the_same_plan` |
| The brain for this trial is built for the board on both kernels, under the line's policy, as an image U-Boot can place | `tested` | `the_brain_is_built_for_the_board_under_the_board_s_policy` |
| On the VisionFive 2 and a Pico, in the second of two runs: a key started each of 33 runs, and the lights' pins were off 120.66 to 120.70 ms after the word with the panel still, 99.82 to 100.67 ms with the guard, 99.78 to 100.70 ms with both, and 0.01 ms after the wire in each of three pulls. Each is within its limits, and nothing came on again. In each try a light was seen on after the word, or after the wire last read closed | `measured` | record `2027-01-01-vf2-pico2w-brain-side-stands-timed` |
| There the screen said "the brain and the machine lost touch" after 11 of the 20 runs with the guard or both still, and "the machine stopped answering" after one pull of three; and the controller did not say why its run ended in 15 tries of 33. The plan has none of the three | `measured` | record `2027-01-01-vf2-pico2w-brain-side-stands-timed` |
| In the first run: a key started each of 31 runs, "lost touch" after 12 of those 20, no pull, and a Pico that was silent from about 16 seconds into the run nobody pulled in | `measured` | record `2027-01-01-vf2-pico2w-brain-side-stands` |
| Why the screen says "lost touch", why the controller does not say why its run ended, and what a Pico does when nobody pulls | `unknown` | |

**What the boards did** (`measured`, two runs on 2027-01-01, lab log 129 to 140).

*The second run* came to its end, and the Pico told all 33 tries (record
`2027-01-01-vf2-pico2w-brain-side-stands-timed`). A key started each run. The times are the Pico's
own:

| what failed | the lights' pins were off | the limits | the controller said why its run ended | the screen said |
|---|---|---|---|---|
| the panel stood still, 10 | 120.66 to 120.70 ms after the word | 99.0 to 157.4 ms | a Stop, 7 times; nothing, 3 | "the panel stood still", 10 |
| the guard stood still, 10 | 99.82 to 100.67 ms after the word | 98.6 to 119.4 ms | a target that ran out, 5; nothing, 5 | "the app asked for nothing more", 5; "the brain and the machine lost touch", 5 |
| both were to stand still, 10 | 99.78 to 100.70 ms after the word | the same | ran out, 4; nothing, 6 | "nothing more", 4; "lost touch", 6 |
| a hand pulled the wire, 3 | 0.01 ms after it last read closed | within 0.43 ms | the wire, 2; nothing, 1 | "it was unplugged", 2; "the machine stopped answering", 1 |

- **Every time is within its limits,** and in no try did a light come on again while the Pico
  looked on. In each try a light was seen on 7 or 8 microseconds before both were seen off, so
  each of the three pulls came with a light on.
- **Both is not told from the guard alone.** In the ten runs in which both were to stand still,
  the times and the words are the guard's. Nothing that the trial reads shows that the panel
  stood still there too ("What it can't show").
- **What was said is not as planned in 15 tries of 33.** The plan has the controller say why its
  run ended each time, and has no "lost touch" and no "stopped answering" on the screen. The
  pretend board showed none of the three. The eleven runs with "lost touch" are the eleven tries
  with the guard or both still in which the controller did not say. Why is `unknown`. The guard's
  port lost no byte, by its own count.
- **The third pull.** The wire was back for the last 4.4 and 6.1 seconds of the ten the Pico looks
  on after the first two pulls, and was not read back in the ten after the third.
- The build tool held all of that to the plan, and so did not accept the run.

*The first run* did not come to its end (record `2027-01-01-vf2-pico2w-brain-side-stands`). A key
started each of 31 runs, and the screen said "lost touch" after 12 of the 20 with the guard or
both still. Then:

- **No pull was made.** The person at the bench did not know which wire was meant ("What it
  needs" says it another way since, and the build tool says it before the first run).
- **The Pico fell silent.** About 16 seconds into run 31 the screen said that the machine stopped
  answering. From then on nothing answered on the line, and the Mac listed no port of the Pico's
  in the ten minutes it was looked for. On the pretend board a Pico whose wire nobody pulls goes
  on to its next try. Why this one did not is `unknown`, and so is whether its lights' pins were
  on.
- **What the Pico timed was not read.** It tells at the trial's end alone, and that never came.

**What it can't show.** A part that stands still for two seconds and goes on is not a part that
never comes back, nor one that a fault stopped: the kernel still gives it its time, and it still
holds what it held. The brain's power is not cut: with the four wires on, the board is to have
power for as long as the Pico does ("The trial of the Pico alone"), and cutting it breaks that
rule. A pull is timed from the start of the last turn in which the wire read closed before it
first read open, and the wire is read once a turn: what it did between two readings is not in the
time. A hand that pulls in the moment both lights are off at the rail's end has nothing to time.
The Pico tells that try with no light seen on after the wire, and the build tool counts it as not
as planned. And what the Pico tells of a part is the longest the lights can have been on, not how
long they were.

**Both is not told from the guard alone.** With both still, the Pico's times and the screen's
words are what they are with the guard alone, at the bench and on the pretend board. That the
panel stands still in those ten runs too is held by the part's own test, and by the pretend
board's count of the rounds in which each part did nothing. On the board nothing that the trial
reads shows it. The lines of the brain's program that hand each part its role run on seL4 alone,
and have no test off the board (`riscv-computer/brain/src/main.rs`).

**Not looked for.** Once the lights are off the Pico looks at the lights, and no longer at whether
a run is on. Whether it would tell a run that began again with both lights off is `unknown`: it
was read in `after`, in `firmware/controller-trial/src/theirs.rs`, and not tried. And the text
that the Pico tells carries no check of its own: a changed digit in a time is read as another
time.

## The stages

Each load of a board needs Jon's approval (`riscv-computer.md`, "Rules for the board").

| stage | what it does | what shows it works | needs |
|---|---|---|---|
| 1. The words | the six messages, in Rust, as fixed bytes ending in a check value, and the two ends' rules about runs, on the Mac | **One reading:** a Verus proof that the reader takes a frame as the layout has it and no other way. **By hand:** frames written out by hand, and the crate built for both chips. **Damage:** a frame with a byte changed, lost or added is refused, the bytes that mark a frame's ends among them. **A bad line:** the two ends talk over a stream that loses, cuts, repeats and delays bytes, and the machine never moves outside a run. **Swapped:** the other machine is there between one message and the next, with the same count, and refuses. **Button and plug:** pressed and let go, or open for less than one message, and nothing moves until a Start | nothing bought |
| 2. The menu, on QEMU | a panel that takes keys, a guard, the checkup, the apps, and a pretend machine in a part of its own | **Limits:** a Verus proof that whatever an app asks, each Target the guard writes is inside both sides' limits, and none is written outside a run, for the checkup, to another kind of machine, or once the panel's count stands still. **By value:** the Targets that arrive are judged by what they say, not by how the machine moved. **Takeover,** on the verified kernel: with the live app swapped for one that tries everything, Stop still reaches the machine, in a counted number of rounds. **One live:** an app that was not started asks, before and after, and nothing reaches the machine. **Policy:** the description gives each app its files and nothing else. **Hung:** the guard, the panel and the app, each stopped alone, and the machine stops. **Controls:** a guard that skips the limits, one that ignores the panel's count, and a machine whose targets never run out each fail their test | stage 1; from step 4, a console that takes input, files whose contents change, and a client of two servers; a clock for the panel, the guard and the pretend machine that no app can read |
| 3. The brain on the board | stage 2's brain on the VisionFive 2: first with the pretend table still on the chip ("The brain, built for the board"), and then with the Mac playing the machine down a second serial port | measurement records, with the time from the key to the Stop on the line | a second serial port ("Open"); Jon's approval for each run |
| 4. A real machine's end | the controller's program on a Pico 2 W, with lights where motors would be, and the plug. First on the Mac, on a made-up chip ("The machine's end, with lights"), then on the Pico by itself ("The trial of the Pico alone"), then with the board's brain ("The trial through the board's brain"), and then with that brain's own parts hung and a hand on the plug ("The trial of the brain's side") | the lights go out for each of these alone, each timed: the wire opened while targets still come; the serial line cut while the wire stays closed; the panel, the guard and the whole brain hung; the brain's power cut; the controller's program hung; the controller's clock stopped. And its number is another each time it powers up | the Pico as a lab target, or Jon's approval each time; the plug |
| 5. One small motor | one axis on the bench, on a low-voltage supply | the same, with the motor turning, and the button pressed and let go with the controller's program running and hung | its limits in `lab/limits.toml`; Jon's approval |
| 6. A path | two axes and a pen on the bench. A new message gives a short piece of a line: a few points, each with its time. The controller goes through them by its own clock, so that the axes arrive together | **First on the Mac:** the reader's proof takes in the new message; on a bad line, after a person's stop, the machine is driven for less than two holds, as in stage 1; and a path that ends with none after it ends the run. **Limits:** the guard's proof takes in every point, and the speed from each to the next. **On the bench:** how far the drawn line is from the one asked for, measured at more than one speed | stage 5; a second motor; its limits in `lab/limits.toml`; Jon's approval |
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

- **The second serial port (stage 3).** It can be had on the board's 40-pin header, holds 16 bytes
  each way, and is off until something switches it on ("The second serial port", above). Its three
  pins carried bytes both ways, RTS among them ("A Pico 2 W as the adapter"), and then a whole
  massage ("The brain, with the table down a wire"). How soon the Pico stops when the board says
  "wait" is `unknown`.
- **How fast the line has to be (stage 3).** The brain hears only the answer to the last message it
  sent, and the guard's next turn comes 12 ms after the last. In a massage a target is 277 bytes on
  the line, its answer 237 and Hello 743 (`a_target_and_its_answer_are_too_long_for_a_slow_line`).
  The times are computed:

  | baud | a target and its answer | Hello |
  |---|---|---|
  | 115,200 | 44.6 ms | 64.5 ms |
  | 500,000 | 10.3 ms | 14.9 ms |
  | 750,000 | 6.9 ms | 9.9 ms |
  | 1,500,000 | 3.4 ms | 5.0 ms |

  When three answers in a row are late the guard stops the machine, and when Hello is, the brain
  asks who is there for ever. So the last two would do, if the Mac and the cable's adapter are quick
  enough. At 1,500,000 they were, in one run on the board ("The brain, with the table down a wire").
  They are the most UART1 can do: its clock is 24 MHz, and the speeds
  between, 921,600 among them, it misses by far (computed).
- **The line's other end (stage 3).** The guard's end needs an adapter that stops within 0.25 ms of
  being told, and an answer within 7 ms, through the adapter, the Mac's program and back ("The line,
  on the Mac"). A Pico 2 W by itself does the first, and leaves the Mac's program over 6 ms of the
  second ("A Pico 2 W as the adapter"). On the wires to the board the two were quick enough for a
  whole massage, once, with the Mac doing little else. A busy Mac is `unknown`.
- **Where the two numbers in Hello begin (stage 4 and later).** Each has to begin anew at each
  start, from something random or something stored. With the Mac at the line both do ("The brain,
  with the table down a wire"). So is a machine's own end to: the Pico's boot ROM draws a new number
  at each start ("The machine's end, with lights"). A brain that starts by itself has no source for
  it yet: its clock begins at nothing each time. The machine's is the one that keeps it
  still: with the number it had before, an old talk that the line says again moves it, whatever the
  brain's number is. The brain's keeps what the brain believes true
  (`with_its_number_the_same_again_an_old_answer_ends_its_stops`).
- **The times (stage 2):** how long a target holds, how long the panel's count may stand still, and
  how long the keys must be quiet. Shorter stops sooner; too short, and one lost message ends the
  run. The first is to be chosen for each kind, in its file.
- **How a path is said (stage 6).** A target is one place, so a machine that draws needs many of
  them. At 10 mm/s, 83 a second are 0.12 mm apart (computed), and how a corner comes out is
  `unknown`. Klipper and maxon's drives are sent their moves ahead of time and keep them in a queue
  (`prior-art.md`, "One brain, many machines"). Here a queue is what a stop must never leave behind,
  so a path is to last no longer than a hold, and any stop drops all of it. Eight points for four
  things would be 173 bytes on the line, 15.0 ms at 115,200 baud (computed, with two bytes for each
  point's time). Not settled: whether the next path begins where the last one ends or takes over at
  once. Either way it has to be there in time, or the machine stops in the middle of a line. In
  stage 2 the guard's check of one place is to stand by itself, so that a path's points can use it.
- **The plug (stage 4).** One wire is a loop through the brain's side, which opens when the plug
  leaves. For the lights it is a jumper wire to one of the board's grounds. An electric car's plug
  has its signal pin shorter than the others, so that it lets go first (Wikipedia, "SAE J1772"; the
  standard was not read). Which connector is not chosen, nor whether it carries the brain's power.
- **What the screen says of a guard that stood still (stage 4).** It says "the app asked for
  nothing more", since that is what the guard finds when it goes on ("The trial of the brain's
  side"). The guard knows that it slept: it already begins nothing that was asked meanwhile. Words
  of its own for that are not written. On the board it said "the brain and the machine lost touch"
  as well, 12 times of 20 in one run and 11 in the next, and why is `unknown`.
- **Why a run ended, untold (stage 4).** On the board the controller did not say why its run ended
  in 15 tries of 33, in the three seconds the Pico looks on, or ten after a hand ("What the
  boards did"). On the pretend board it said each time. With the guard or both still, those are
  the runs in which the screen said "lost touch". Which of the two ends stops talking first is
  `unknown`.
- **A Pico whose wire nobody pulls (stage 4).** On the board it fell silent about 16 seconds into
  such a run, and stayed so ("What the boards did"). Where its program stopped is `unknown`, as it
  is for the crystal's try: nothing shows what a silent Pico does. Lights on its two pins would.
  With them fitted, a run in which nobody pulls on purpose would show it.
- **A trial that tells only at its end (stage 4).** One run that goes wrong loses what the Pico
  timed in every run before it, as on 2027-01-01. The thirty runs without a hand could be told
  before the hand's three begin.
- **The whole brain hung, unseen (stage 4).** With both parts still the trial reads what it reads
  with the guard alone, so the board has not shown its panel still in those runs ("The trial of
  the brain's side", "What it can't show").
- **Starting by itself (later).** Today the Mac loads the board's RAM each time. A brain that is
  carried has to start from its own storage.
- **The guard's time (stage 3).** Of its 2 ms in a round, its longest turn takes 0.6 on QEMU at 2 ns
  an instruction, and took 0.9 before the strips. With hands on someone it takes about 0.3. Two
  turns have every row to write: when it first finds a table, and when it first shows the app the
  map. At a quarter of the speed the schedule cuts those two (by hand, 2026-12-31). On the board its
  longest took 0.32 in one run ("The brain, built for the board"). With the line it has 6 ms, and
  its longest took 4.0 there, the listening and the sending in it. How much of that is its own work
  is `unknown`.
- **The next machine (stage 2).** A massage table, as a pretend one, since this brain is for
  machines a person is with (`massage-table.md`, a draft). It asks more of the dock than the slider
  and the plotter do. The words have it since 2026-12-29: 64 things, a unit for force, and a machine
  that lets go when a run ends. A pretend one is built (above), and no real one.
- **Several controllers on one line (the massage table).** A real table has more parts than one
  controller has pins. Its plan has several on one shared line, each named in the frame, none
  speaking for the others, and each loaded by the brain at every plugging in (`massage-table.md`,
  "On the table: its controllers"). Nothing of it is built, and the brain's first question names
  nobody.
- **Order.** The pump's guard and this share the serial line, the way it is watched, and the second
  port. Which goes on the board first is Jon's to say.

## How it was reviewed

The first draft, which was not committed, was read once, cold, by a separate session that was given
the file and none of the author's reasoning. It reported 12 findings, and each is answered above.
The worst were three ways the machine could move again with nobody starting it, a hung panel that
left it moving, and a machine swapped for another unnoticed. Runs, the second number in Hello, and
the panel's count came of them. The scenarios were reasoning and were not run, since there was no
code.

Stage 1 ran them. Two rules came of writing it. A Start still on the wire when the button is pressed
and let go would have begun a run, so every stop now ends the talk. And Kani found that a clock that
goes back with no run on left the talk as it was, so that ends it too.

The code was then read once, cold, by a separate session, which ran its own tests against it. It
found no way for the machine to move outside a run while both numbers are new and the clock goes on.
What it found and what came of it:

- the first version of this page said one new number of the two was enough. It is the machine's that
  has to be new;
- a clock that stands still keeps the last target on, which nothing had asked of the controller;
- targets held back on the line added up to more than three holds after a stop. The brain now has
  one on its way at a time;
- the last Status of a machine was given beside the next one's name. A Hello now lets go of it;
- some claims said more than their checks showed. Checks were made to hold more, and what they
  still don't hold was taken out of the claims.

What was written to answer it has not been read by anyone else.

Last, the code was broken on purpose, one change at a time, by a script that is not in the repo. Of
127 changes, a test or Verus noticed each. Of 36 made against the Kani checks, the check for that
rule noticed each. They are the changes its author thought of: a mistake nobody thought of is not
among them.
