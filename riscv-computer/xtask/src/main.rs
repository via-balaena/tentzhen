//! `cargo xtask <command> [<system>]`, from riscv-computer/ (see README.md).

use std::process::{Command, ExitCode};

use xtask::usage::{USAGE, names_no_system};
use xtask::{Env, Kernel, System};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let named = match names_no_system(&command) {
        true => None,
        false => args.next(),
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
        Some("brain-watched") => System::BrainWatched,
        Some("brain-pulsed") => System::BrainPulsed,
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
        "board-pulses" => match (args.next(), args.next()) {
            (Some(board), Some(meter)) => {
                let [board, meter] = [&board, &meter].map(std::path::Path::new);
                xtask::pulses::board(board, meter).map(|lines| print(&lines))
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        },
        "board-stop" => match (args.next(), args.next()) {
            (Some(board), Some(meter)) => {
                let [board, meter] = [&board, &meter].map(std::path::Path::new);
                xtask::stop::board(board, meter).map(|lines| print(&lines))
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        },
        "board-watched" => match (args.next(), args.next()) {
            (Some(board), Some(meter)) => {
                let [board, meter] = [&board, &meter].map(std::path::Path::new);
                xtask::watched::board(board, meter).map(|lines| print(&lines))
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        },
        "board-pulsed" | "board-counted" => match (args.next(), args.next()) {
            (Some(board), Some(meter)) => {
                let [board, meter] = [&board, &meter].map(std::path::Path::new);
                let found = match command.as_str() {
                    "board-pulsed" => xtask::pulsed::board(board, meter),
                    _ => xtask::pulsed::counted(board, meter),
                };
                found.map(|lines| print(&lines))
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        },
        "pulse-watch" | "pin-watch" => {
            match (args.next(), args.next().map(|seconds| seconds.parse())) {
                (Some(meter), Some(Ok(seconds))) => {
                    let meter = std::path::Path::new(&meter);
                    let seen = match command.as_str() {
                        "pulse-watch" => xtask::pulses::watch(meter, seconds),
                        _ => xtask::pin::watch(meter, seconds),
                    };
                    seen.map(|lines| print(&lines))
                }
                _ => {
                    eprintln!("{USAGE}");
                    return ExitCode::FAILURE;
                }
            }
        }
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
