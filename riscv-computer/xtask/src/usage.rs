//! What the build tool says of its commands, and which of them name a system.

/// The build tool's help.
pub const USAGE: &str = "usage: cargo xtask <command>
           [step0 | step1 | step3 | step4 | step4-turned | guard1 | guard1-takeover |
            guard1-breached | brain | brain-taken | brain-reached | brain-line |
            brain-line-stands | brain-watched | brain-pulsed],
       step 0's system if none is named
  build    build the system's image (step 0's: target/xtask/verified/image.elf; step 1's:
           target/xtask/verified/step1/image.elf)
  run      build it and boot it on QEMU, in this terminal (Ctrl-A then X quits)
  test     build it, boot it, and check what it prints: step 0's probe is to be stopped, and
           step 1's partition a is to say it is up, and b nothing
           step3: its timekeeper is to measure fifty of its own turns in the schedule, and in
           each round b's count is to have risen and c's, each turn and each wait as long as
           the description's schedule says to within half a kernel tick; QEMU's time is the
           count of instructions run
           step4: its console is to say it is up, and then each of its two clients, which
           speak 9P to it through pages they share with it, is to say through it what it was
           answered: b the two files its channel shows, and c its one, with its walk to the
           other refused; every line is to carry its client's mark, and each client's first
           is to say the letter it was told, which is to be the mark's
           step4-turned, on the verified kernel alone: step 4's control, the same program
           under a description that gives the two clients each other's files; c is to say
           the two files, and b the one
           guard1, the pump guard's stage 1: the build tool plays its controller, and the
           pump side is to send only its two reads, wait out a silent controller, and ask
           again at once after a reply it refuses; on debug, the outside program is also to
           say what the pump side heard
           guard1-takeover, the same with the outside program swapped for threads that each
           try one thing it is not allowed: the port is to carry what it does with the honest
           one; on debug, the kernel is to report each try stopped
           guard1-breached, on the verified kernel alone: the Takeover's control, whose
           outside partition holds the port; it passes when the port carries the byte its
           thread stores
           brain, the brain that docks to machines: the build tool types the keys that take
           someone from the menu to a massage at a pretend table, and then one that stops it;
           the table's run is to be off within a round of the schedule, and nobody harmed; on
           debug, every part is to take turns with no fault reported
           brain-taken, the same with the app taken over with its hands on someone; on debug,
           the kernel is to report each thing it tries stopped
           brain-reached, on the verified kernel alone: the Takeover's control, whose app can
           write the guard's page for the machine; it passes when the run goes on after the
           key
           brain-line, the brain whose guard has a second serial port to its machine, is for
           board and board-debug alone, since QEMU's machine has one port: board-brain-line
           runs it
           brain-line-stands, the same brain for one trial alone, in which its panel and its
           guard stand still on purpose, is for board and board-debug alone: board-stands runs it
           brain-watched, the brain for one trial alone, in which its guard feeds the chip's
           own watchdog and stops for good on purpose once a run has begun, is for board and
           board-debug alone: board-watched runs it
           brain-pulsed, the brain for one trial alone, in which its table part sets the rate
           of the chip's own pulses while a run is on, is for board and board-debug alone:
           board-pulsed runs the one, and board-counted the other
  control  step 0's on a kernel with the FPU: the probe is to run
  debug    the same as test on a debug kernel: the initializer is to hold no endpoint or
           notification, step 1's partitions are each to say they are up, and the kernel is
           to report each of b's five reads of a's pages stopped, and each of its counter
           reads refused; step3's timekeeper is to measure the same, and step4's clients to
           say the same, and nothing else is to be printed once the threads run
  keeps-up the brain on QEMU with a processor a quarter as fast as in its other runs, through a
           massage with every app in it, cut short by the key for the next part every five
           seconds: it is to go on until both hands leave; whatever system is named
  well     the pump guard's stage 1 on QEMU with the simulated well as its controller
           (crates/well), through a pump start and a stop, and then silent: the pump side's
           reads, and no other byte on the port; whatever system is named
  well-debug  the same on the debug kernel, where the outside program is to say the well's
           level and pump each round
  guard-off  the pump guard's stage 1 Guard off on QEMU: the guard is stopped with the simulated
           well's controller holding each count of a frame's bytes, and the well runs on two
           days; the bench's controller is to keep the tank between its levels, and two made to
           depend on the guard are to lose it; whatever system is named
  board    build the system for the board, on seL4's Star64 platform with 4 GB of RAM, as an
           image its U-Boot is to start (step 0's: target/xtask/star64/verified/image.uimage;
           step 1's: target/xtask/star64/verified/step1/image.uimage; step 3's:
           target/xtask/star64/verified/step3/image.uimage; step 4's:
           target/xtask/star64/verified/step4/image.uimage; the guard's:
           target/xtask/star64/verified/guard1/image.uimage; its Takeover's:
           target/xtask/star64/verified/guard1-takeover/image.uimage; the Takeover's
           control's: target/xtask/star64/verified/guard1-breached/image.uimage; the brain's:
           target/xtask/star64/verified/brain/image.uimage; and the brain's with a line:
           target/xtask/star64/verified/brain-line/image.uimage); it loads nothing
  board-debug  the same on the debug kernel (under target/xtask/star64/debug), but for the
           Takeover's control, which is not built for it
  board-check <system> <verified | debug> <file>
           hold what a recording of the board's serial port has after U-Boot last started an
           image to what test, or debug, holds a QEMU run to; step3's, to 3,000 turns by the
           board's timer
  board-exchange step4 <verified | debug> <serial port>
           with step 4's image for that kernel, as board or board-debug last built it, in the
           board's RAM at 0xa0000000 and U-Boot at its prompt: start it, send nothing more,
           listen until both clients say they are done, a minute at most, and hold what the
           port gave to what test holds a QEMU run to; it prints the clients' lines. It loads
           nothing, and gives U-Boot no word to write; to start the image U-Boot copies
           its device tree and the image within RAM. It starts nothing if the image file is
           not whole, if what is in RAM is not that image, or if U-Boot answers the copying
           of its device tree with anything but nothing or where the tree now is
  board-turns step3 <verified | debug> <serial port>
           with step 3's image for that kernel, as board or board-debug last built it, in the
           board's RAM at 0xa0000000 and U-Boot at its prompt: start it, send nothing more,
           listen until its timekeeper says it is done, three minutes at most, and hold what
           it measured to the description's schedule, and the time the measuring took by its
           clock to this computer's; it prints what was measured. It loads nothing. Before
           the start it has U-Boot write one word of the chip's reset controller, as
           board-guard does, and starts nothing where board-guard starts nothing
  board-guard <guard1 | guard1-takeover | guard1-breached> <verified | debug>
           <silences | page | tries | breach> <serial port>
           with the guard's image for that kernel, its Takeover's or the Takeover's control's,
           as board or board-debug last built it, in the board's RAM at 0xa0000000 and U-Boot
           at its prompt: start it, and play its controller over the board's serial port, as
           test and debug do on QEMU;
           silences is the run with a controller that answers, is silent and answers wrongly,
           the guard's on either kernel and the Takeover's on verified; page, the guard's on
           debug alone, the one in which the outside program says the page; tries, the
           Takeover's on debug alone, the one in which the kernel reports each thread's try
           stopped, with a controller that is silent; and breach, the control's on verified
           alone, which passes when the byte its thread stores at the port comes down the
           line. It loads nothing. Before the start it
           has U-Boot write one word of the chip's reset controller, at 0x13020304, if the
           timer's bus or its channel 0 is held in reset. It starts nothing if what is in RAM
           is not the image built, if the timer's bus clock or channel 0's is off, or if
           either reset is not then reported released
  board-ports <serial port>
           with U-Boot at its prompt: ask the chip what its first two serial ports are, and how
           many bytes the second holds, by switching it on, joining it to itself inside the chip
           and filling it; then switch it off again. Nothing is to be wired to the second. It
           loads and starts nothing. It has U-Boot write the second port's registers and three
           words of the chip's clock and reset controller, 0x1302024c, 0x13020250 and
           0x13020300, and writes nothing if the firmware left that port out of reset
  board-pulses <serial port> <the meter's serial port>
           with U-Boot at its prompt, and on the other port the Pico 2 W that runs
           pico/pulse-meter, whose GP5 has the wire from pin 35 of the board's header: switch on
           the block of the chip that makes pulses by itself, have its first output on that pin,
           and have the meter time the pulses, at four rates and then while the rate is set again
           and while it is moved, for about a minute. It prints what the meter found, and leaves
           the pulses on. It loads and starts nothing. It has U-Boot write that block's
           registers, two words of the chip's clock and reset controller, 0x130201e4 and
           0x13020304, and three that set the pin, 0x1304003c, 0x1304007c and 0x1304021c; it
           writes nothing if the meter's pin is not high and still, if the firmware left that
           block out of reset, or if the pin is in use; and if anything goes wrong it puts them
           back
  board-stop <serial port> <the meter's serial port>
           with U-Boot at its prompt and the chip's pulses on, as board-pulses leaves them, and
           the meter on the other port: start the chip's own watchdog, feed it for 24 seconds,
           and then feed it no more, for about a minute in all. It prints whether the pulses
           went on while the watchdog was fed, and when they ended once it was not. It loads and
           starts nothing. It has U-Boot write the watchdog's registers, its two clocks'
           switches, 0x130201e8 and 0x130201ec, and one word of the reset controller,
           0x13020304; it writes nothing if no pulses come to the meter, and none of the
           watchdog's words if the watchdog is on already. A watchdog that is not fed starts
           the chip again: what was loaded into the board is gone then, and it is to be loaded
           again
  board-watched <serial port> <the meter's serial port>
           with U-Boot at its prompt, the chip's pulses on, as board-pulses leaves them, the
           image that `board brain-watched` built in the board's memory, and the meter on the
           other port: start the image, whose guard feeds the chip's own watchdog, watch the
           pulses for 24 seconds, then send the key that begins a run, at which that guard
           stops for good, about a minute in all. It prints whether the pulses went on while
           the guard fed the watchdog, and when they ended after the key. It loads nothing. It
           has U-Boot write the watchdog's two clocks' switches, 0x130201e8 and 0x130201ec, and
           one word of the reset controller, 0x13020304, and none of the watchdog's own words;
           it types nothing if no pulses come to the meter, and starts nothing if the watchdog
           is on already. A watchdog that is not fed starts the chip again: what was loaded
           into the board is gone then, and it is to be loaded again
  board-pulsed <serial port> <the meter's serial port>
           with U-Boot at its prompt, the chip's pulses on, as board-pulses leaves them, the
           image that `board brain-pulsed` built in the board's memory, and the meter on the
           other port: start the image, whose table part has the chip's pulse block stand
           still, send the key that begins a run, watch the pulses go through four rates for
           four seconds each, and send the key that stops the run, about half a minute in all.
           It prints when the pulses began and ended after each key, and what the meter found
           at each rate. It loads nothing, and has U-Boot write nothing; it types nothing if
           the pulses that come to the meter are not as board-pulses leaves them. The brain
           still runs after it: the board is to be reset before the meter loses its power
  board-counted <serial port> <the meter's serial port>
           the same with the image that `board-debug brain-pulsed` built, on the kernel that
           prints: the table part tells how many pulses went out, by the block's own count,
           among the bytes of the screen, and that is held to how many times the meter's pin
           rose in the run, by its chip's own count. It prints both, and fails if the meter's
           is not the part's, or not within the least and the most that the part told
  pulse-watch <the meter's serial port> <seconds>
           with the Pico 2 W that runs pico/pulse-meter on that port: take what it tells of the
           pulses on its pin for so many seconds, and print how steady they were and how many
           times the pin rose. It asks the meter alone, and loads nothing
  pin-watch <the meter's serial port> <seconds>
           with the same meter: take what it tells for so many seconds, whether pulses come or
           not, and print what its pin did report by report, how many times it rose and what
           it read at each report's end. For a pin of the board's that nothing has set, from
           the board's reset until a brain runs. It asks the meter alone, and loads nothing
  board-brain <serial port>
           with the brain's image, as board brain last built it, in the board's RAM at
           0xa0000000 and U-Boot at its prompt: start it, and work it by keys and its screen, for
           about three minutes. Someone lies down on its pretend table, a key stops the hands, and
           then a massage goes on to its end; it prints how long the panel's longest turn took,
           and the guard's. It loads nothing. Before the start it has U-Boot write one word of
           the chip's reset controller, as board-guard does, and starts nothing where
           board-guard starts nothing
  board-brain-line <serial port> <the line's serial port> <the second serial port>
           with the image of the brain whose guard has a line, as board brain-line last built it,
           in the board's RAM at 0xa0000000 and U-Boot at its prompt, and the Pico 2 W and its
           wires as board-wires has them: find the wires right as board-wires does, leave the
           second port on, start the brain, and play the massage table to it over the line, for
           about three minutes. The brain is worked as board-brain works it. It prints what
           board-brain does, and when the table had the Stop after the key, how hard anybody was
           pressed on, whether anybody was harmed, and how the line went. What went over the line
           is kept as brain-line.txt beside the image. It loads nothing. It has U-Boot write what
           board-guard and board-wires do, and the byte the second port keeps for its owner,
           0x1001001c; if a wire isn't right it puts all but the timer's word back, and it starts
           nothing then, nor where board-guard starts nothing
  board-wires <serial port> <the line's serial port> <the second serial port>
           with U-Boot at its prompt on the first, and on the other two a Raspberry Pi Pico 2 W
           that runs pico/line-adapter, with its GP4, GP5, GP6 and a ground wired to pins 37, 35,
           38 and 39 of the board's header: find the wire the Pico drives before the board drives
           any pin, then send 256 bytes each way, those to the board held back by its wire first,
           and put all back as it was. It loads and starts nothing. It has U-Boot write the
           second port's registers, the three words of the chip's clock and reset controller that
           board-ports writes, and six that set the pins, 0x1304003c, 0x1304007c, 0x130400b4,
           0x13040210, 0x13040214 and 0x1304021c. It writes nothing if the firmware left that
           port out of reset or one of the pins driven
  adapter-test <the line's serial port> <the second serial port>
           with a Raspberry Pi Pico 2 W on USB that runs pico/line-adapter, a wire from its GP4 to
           its GP5 and one from its GP7 to its GP6, and no board: send it 10,000 messages as long
           as a massage's, time each until it is back, send it 100,000 bytes at once, and have it
           measure 100 times how soon it stops when it is told to. It takes about a minute if each
           message takes 6 ms, and fails if the guard's end of the line can't do with what it
           found. It loads nothing
  controller-trial <the second serial port>
           with a Raspberry Pi Pico 2 W on USB that runs pico/controller-trial: say
           which of its wires it waits for, if it does, until it has begun by itself and is over.
           Then read what it found, and hold it to what the plan says. It fails if a light was
           on for longer than that after any of the failures, or if the trial's own controls did
           not come out as they have to. It loads nothing
  board-controller <serial port> <the line's serial port> <the second serial port>
           with the board and its image as board-brain-line has them, and on the other two ports the
           Pico 2 W that runs pico/controller-trial, whose own trial is over: find the four wires
           right as board-wires does, leave the board's second port on, have the Pico begin its
           trial again with the board's brain in place of its own, start that brain, and press the
           key that starts each of its 90 runs, for two and a half minutes. Then read what the Pico
           found, and hold it and what the brain's screen said to the plan. It loads nothing. It has
           U-Boot write what board-brain-line does, and starts nothing where that starts nothing, nor
           if either of the Pico's own wires is off
  board-stands <serial port> <the line's serial port> <the second serial port>
           with the board and the image that `board brain-line-stands` built, whose panel and guard
           stand still on purpose, and on the other two ports the Pico 2 W that runs
           pico/controller-trial, whose own trial is over: find the four wires right as board-wires
           does, leave the board's second port on, have the Pico begin the trial in which it only
           looks at its lights, start that brain, and press the key that starts each of 33 runs,
           for about five minutes. In the first thirty a part of the brain stands still by itself.
           In the last three it says when to pull the plug's wire by hand, the Pico's loop on pins
           13 and 14, which it names before the first run, and when to put it back. Then read what
           the Pico found, and hold it and what the brain's screen said to the
           plan. It loads nothing. It has U-Boot write what board-brain-line does, and starts nothing
           where that starts nothing, nor if the Pico's own trial ended early
  firmware build the board's firmware from source, OpenSBI and U-Boot, as the two files its
           boot ROM's serial loader and U-Boot's first stage take, and hold them to the bytes
           recorded (target/xtask/firmware/u-boot/spl/u-boot-spl.bin.normal.out and
           target/xtask/firmware/u-boot/u-boot.itb); it loads nothing; whatever system is named";

/// Whether the command names no system of ours, so that its first word is a serial port. The first
/// asks the chip, and no system of ours is in it. The next two are the brain's alone, and so are
/// `board-watched`, `board-pulsed` and `board-counted`. The others ask a Pico.
pub fn names_no_system(command: &str) -> bool {
    matches!(
        command,
        "board-ports"
            | "board-brain"
            | "board-brain-line"
            | "board-wires"
            | "board-controller"
            | "board-stands"
            | "adapter-test"
            | "controller-trial"
            | "board-pulses"
            | "board-stop"
            | "board-watched"
            | "board-pulsed"
            | "board-counted"
            | "pulse-watch"
            | "pin-watch"
    )
}
