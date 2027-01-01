//! `cargo xtask <command> [<system>]`, from riscv-computer/ (see README.md).

use std::process::{Command, ExitCode};

use xtask::{Env, Kernel, System};

const USAGE: &str = "usage: cargo xtask <command>
           [step0 | step1 | step3 | step4 | step4-turned | guard1 | guard1-takeover |
            guard1-breached | brain | brain-taken | brain-reached | brain-line |
            brain-line-stands],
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
           In the last three it says when to pull the Pico's short wire by hand, and when to put it
           back. Then read what the Pico found, and hold it and what the brain's screen said to the
           plan. It loads nothing. It has U-Boot write what board-brain-line does, and starts nothing
           where that starts nothing, nor if the Pico's own trial ended early
  firmware build the board's firmware from source, OpenSBI and U-Boot, as the two files its
           boot ROM's serial loader and U-Boot's first stage take, and hold them to the bytes
           recorded (target/xtask/firmware/u-boot/spl/u-boot-spl.bin.normal.out and
           target/xtask/firmware/u-boot/u-boot.itb); it loads nothing; whatever system is named";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    // The first asks the chip, and no system of ours is in it. The next two are the brain's alone.
    // The others ask a Pico.
    let named = match command.as_str() {
        "board-ports" | "board-brain" | "board-brain-line" | "board-wires" | "board-controller"
        | "adapter-test" | "controller-trial" | "board-stands" => None,
        _ => args.next(),
    };
    let system = match named.as_deref() {
        None | Some("step0") => System::Step0,
        Some("step1") => System::Step1,
        Some("step3") => System::Step3,
        Some("step4") => System::Step4,
        Some("step4-turned") => System::Step4Turned,
        Some("guard1") => System::Guard1,
        Some("guard1-takeover") => System::Guard1Takeover,
        Some("guard1-breached") => System::Guard1Breached,
        Some("brain") => System::Brain,
        Some("brain-taken") => System::BrainTaken,
        Some("brain-reached") => System::BrainReached,
        Some("brain-line") => System::BrainOnALine,
        Some("brain-line-stands") => System::BrainOnALineStands,
        Some(_) => {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let result = match command.as_str() {
        "build" => Env::new().and_then(|(env, _)| {
            xtask::build(&env, Kernel::Verified, system).map(|b| {
                println!("{}", b.image.display());
            })
        }),
        "run" => Env::new().and_then(|(env, _)| {
            let built = xtask::build(&env, Kernel::Verified, system)?;
            let status = Command::new("qemu-system-riscv64")
                .args(xtask::qemu_args(&built))
                .status()
                .map_err(|e| e.to_string())?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("QEMU: {status}"))
            }
        }),
        "guard-off" => xtask::guard::guard_off().map(|all| {
            for stop in all {
                println!("{}", xtask::guard::guard_off_line(stop.cut, &stop.tallies));
            }
        }),
        "firmware" => Env::new().and_then(|(env, _)| {
            let firmware = xtask::firmware::build(&env)?;
            for (file, hash) in [
                (&firmware.first_stage, xtask::firmware::FIRST_STAGE_SHA256),
                (&firmware.second_stage, xtask::firmware::SECOND_STAGE_SHA256),
            ] {
                println!("{}  sha256 {hash}", file.display());
            }
            Ok(())
        }),
        "well" => xtask::guard::well(Kernel::Verified),
        "well-debug" => xtask::guard::well(Kernel::Debug),
        "test" if system == System::Step3 => xtask::turns::check(Kernel::Verified).map(summed),
        "debug" if system == System::Step3 => xtask::turns::check(Kernel::Debug).map(summed),
        "test" if system.shows().is_some() => {
            xtask::exchange::check_of(Kernel::Verified, system).map(said)
        }
        "debug" if system.shows().is_some() => {
            xtask::exchange::check_of(Kernel::Debug, system).map(said)
        }
        "test" if system == System::Guard1 => xtask::guard::check(Kernel::Verified),
        "debug" if system == System::Guard1 => xtask::guard::check(Kernel::Debug),
        "test" if system == System::Guard1Takeover => xtask::guard::takeover(Kernel::Verified),
        "debug" if system == System::Guard1Takeover => xtask::guard::takeover(Kernel::Debug),
        "test" if system == System::Guard1Breached => xtask::guard::breached(),
        "test" if system.is_the_brain_s() => {
            xtask::brain::check(system).map(|seen| print(&seen.lines()))
        }
        "debug" if system.is_the_brain_s() => xtask::brain::faults(system),
        "keeps-up" => xtask::brain::keeps_up().map(|kept| print(&kept.lines())),
        "test" => xtask::build_and_boot(Kernel::Verified, system).map(|lines| print(&lines)),
        "control" => xtask::build_and_boot(Kernel::WithFpu, system).map(|lines| print(&lines)),
        "debug" => xtask::build_and_boot(Kernel::Debug, system).map(|lines| print(&lines)),
        "board" => Env::new().and_then(|(env, _)| {
            xtask::build_board(&env, Kernel::Verified, system)
                .map(|dir| println!("{}", dir.join("image.uimage").display()))
        }),
        "board-debug" => Env::new().and_then(|(env, _)| {
            xtask::build_board(&env, Kernel::Debug, system)
                .map(|dir| println!("{}", dir.join("image.uimage").display()))
        }),
        "board-guard" => {
            let kernel = match args.next().as_deref() {
                Some("verified") => Kernel::Verified,
                Some("debug") => Kernel::Debug,
                _ => {
                    eprintln!("{USAGE}");
                    return ExitCode::FAILURE;
                }
            };
            let part = match args.next().as_deref() {
                Some("silences") => xtask::guard::Part::Silences,
                Some("page") => xtask::guard::Part::Page,
                Some("tries") => xtask::guard::Part::Tries,
                Some("breach") => xtask::guard::Part::Breach,
                _ => {
                    eprintln!("{USAGE}");
                    return ExitCode::FAILURE;
                }
            };
            match args.next() {
                Some(port) => {
                    xtask::guard::board(system, kernel, part, std::path::Path::new(&port))
                }
                _ => {
                    eprintln!("{USAGE}");
                    return ExitCode::FAILURE;
                }
            }
        }
        "board-turns" => {
            let kernel = match args.next().as_deref() {
                Some("verified") => Kernel::Verified,
                Some("debug") => Kernel::Debug,
                _ => {
                    eprintln!("{USAGE}");
                    return ExitCode::FAILURE;
                }
            };
            match args.next() {
                Some(port) if system == System::Step3 => {
                    xtask::turns::board(kernel, std::path::Path::new(&port)).map(summed)
                }
                _ => {
                    eprintln!("{USAGE}");
                    return ExitCode::FAILURE;
                }
            }
        }
        "board-exchange" => {
            let kernel = match args.next().as_deref() {
                Some("verified") => Kernel::Verified,
                Some("debug") => Kernel::Debug,
                _ => {
                    eprintln!("{USAGE}");
                    return ExitCode::FAILURE;
                }
            };
            match args.next() {
                Some(port) if system == System::Step4 => {
                    xtask::exchange::board(kernel, std::path::Path::new(&port)).map(said)
                }
                _ => {
                    eprintln!("{USAGE}");
                    return ExitCode::FAILURE;
                }
            }
        }
        "board-ports" => match args.next() {
            Some(port) => {
                xtask::ports::board(std::path::Path::new(&port)).map(|lines| print(&lines))
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        },
        "board-wires" | "board-brain-line" | "board-controller" | "board-stands" => {
            match (args.next(), args.next(), args.next()) {
                (Some(board), Some(line), Some(words)) => {
                    let [board, line, words] = [&board, &line, &words].map(std::path::Path::new);
                    let run = match command.as_str() {
                        "board-wires" => xtask::wires::board,
                        "board-controller" => xtask::joined::board,
                        "board-stands" => xtask::stands::board,
                        _ => xtask::brain::line,
                    };
                    run(board, line, words).map(|lines| print(&lines))
                }
                _ => {
                    eprintln!("{USAGE}");
                    return ExitCode::FAILURE;
                }
            }
        }
        "adapter-test" => match (args.next(), args.next()) {
            (Some(line), Some(words)) => {
                let [line, words] = [&line, &words].map(std::path::Path::new);
                xtask::adapter::board(line, words).map(|lines| print(&lines))
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        },
        "controller-trial" => match args.next() {
            Some(port) => {
                xtask::trial::board(std::path::Path::new(&port)).map(|lines| print(&lines))
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        },
        "board-brain" => match args.next() {
            Some(port) => {
                xtask::brain::board(std::path::Path::new(&port)).map(|seen| print(&seen.lines()))
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        },
        "board-check" => {
            let kernel = match args.next().as_deref() {
                Some("verified") => Kernel::Verified,
                Some("debug") => Kernel::Debug,
                _ => {
                    eprintln!("{USAGE}");
                    return ExitCode::FAILURE;
                }
            };
            let Some(file) = args.next() else {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            };
            Env::new().and_then(|(env, _)| {
                let recording = std::fs::read(&file).map_err(|e| format!("{file}: {e}"))?;
                if system == System::Step3 {
                    return xtask::turns::recorded(&env, kernel, &recording).map(summed);
                }
                if system == System::Step4 {
                    return xtask::exchange::recording_holds(&recording, kernel).map(said);
                }
                xtask::check_recording(&env, kernel, system, &recording)
            })
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Prints what a run of step 3's that kept to its schedule measured.
fn summed(summary: xtask::turns::Summary) {
    print(&summary.lines());
}

/// Prints what step 4's clients said through its console, in a run that passed.
fn said(said: xtask::exchange::Said) {
    print(&said.lines());
}

fn print(lines: &[String]) {
    for line in lines {
        println!("{line}");
    }
}
