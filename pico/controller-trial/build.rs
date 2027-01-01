//! Puts the linker's script where the linker finds it. It is the line adapter's.

use std::{env, fs, path::PathBuf};

fn main() {
    let script = "../line-adapter/rp235x_riscv.x";
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    fs::copy(script, out.join("rp235x_riscv.x")).expect("the script is copied");
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed={script}");
    println!("cargo:rerun-if-changed=build.rs");
}
