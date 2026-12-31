//! Puts the linker's script where the linker finds it.

use std::{env, fs, path::PathBuf};

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    fs::copy("rp235x_riscv.x", out.join("rp235x_riscv.x")).expect("the script is copied");
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed=rp235x_riscv.x");
    println!("cargo:rerun-if-changed=build.rs");
}
