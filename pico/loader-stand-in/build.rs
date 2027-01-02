//! Puts the linker's script where the linker finds it. It is the line adapter's, but for where the
//! program lies: in the last 64 kB of the first 512 of the chip's memory, half for the program
//! and half for what it keeps while it runs. All below that is the room for what it takes in
//! (`firmware/loader`, `rom::ROOM`), which is to lie where the boot ROM's loader would put it.

use std::{env, fs, path::PathBuf};

const THEIRS: [&str; 2] = [
    "    FLASH : ORIGIN = 0x20000000, LENGTH = 64K\n",
    "    RAM : ORIGIN = 0x20010000, LENGTH = 448K\n",
];
const OURS: [&str; 2] = [
    "    FLASH : ORIGIN = 0x20070000, LENGTH = 32K\n",
    "    RAM : ORIGIN = 0x20078000, LENGTH = 32K\n",
];

fn main() {
    let script = "../line-adapter/rp235x_riscv.x";
    let mut text = fs::read_to_string(script).expect("the script is read");
    for (theirs, ours) in THEIRS.into_iter().zip(OURS) {
        assert_eq!(text.matches(theirs).count(), 1, "the script has that line");
        text = text.replace(theirs, ours);
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    fs::write(out.join("rp235x_riscv.x"), text).expect("the script is written");
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed={script}");
    println!("cargo:rerun-if-changed=build.rs");
}
