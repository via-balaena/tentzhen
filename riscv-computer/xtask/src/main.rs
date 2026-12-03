//! `cargo xtask <command>`, from riscv-computer/ (see README.md).

use std::process::{Command, ExitCode};

use xtask::{Env, Kernel};

const USAGE: &str = "usage: cargo xtask <command>
  build    build step 0's image (target/xtask/verified/image.elf)
  run      build it and boot it on QEMU, in this terminal (Ctrl-A then X quits)
  test     build it, boot it, and check what it prints: the probe is to be stopped
  control  the same on a kernel with the FPU: the probe is to run
  debug    the same on a debug kernel: the initializer is to hold no endpoint or notification";

fn main() -> ExitCode {
    let command = std::env::args().nth(1).unwrap_or_default();
    let result = match command.as_str() {
        "build" => Env::new().and_then(|(env, _)| {
            xtask::build(&env, Kernel::Verified).map(|b| {
                println!("{}", b.image.display());
            })
        }),
        "run" => Env::new().and_then(|(env, _)| {
            let built = xtask::build(&env, Kernel::Verified)?;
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
        "test" => xtask::build_and_boot(Kernel::Verified).map(|lines| print(&lines)),
        "control" => xtask::build_and_boot(Kernel::WithFpu).map(|lines| print(&lines)),
        "debug" => xtask::build_and_boot(Kernel::Debug).map(|lines| print(&lines)),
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

fn print(lines: &[String]) {
    for line in lines {
        println!("{line}");
    }
}
