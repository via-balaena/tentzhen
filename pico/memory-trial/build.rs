//! Puts the linker's script where the linker finds it. It is the line adapter's, but for how much
//! of the memory is the program's to keep things in while it runs, its stack among them: 4 kB
//! here. The rest is what the trial fills. The linker is to refuse a program that places more
//! there than fits, which was not tried.

use std::{env, fs, path::PathBuf};

const THEIRS: &str = "    RAM : ORIGIN = 0x20010000, LENGTH = 448K\n";
const OURS: &str = "    RAM : ORIGIN = 0x20010000, LENGTH = 4K\n";

fn main() {
    let script = "../line-adapter/rp235x_riscv.x";
    let text = fs::read_to_string(script).expect("the script is read");
    assert_eq!(text.matches(THEIRS).count(), 1, "the script has that line");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let ours = text.replace(THEIRS, OURS);
    fs::write(out.join("rp235x_riscv.x"), ours).expect("the script is written");
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed={script}");
    println!("cargo:rerun-if-changed=build.rs");
}
