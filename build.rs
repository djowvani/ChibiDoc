use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/minidocviewer.ico");
    println!("cargo:rerun-if-changed=assets/minidocviewer.rc");
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" {
        return;
    }

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let obj = out.join("minidocviewer-res.o");
    let windres = if env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default() == "gnu" {
        "x86_64-w64-mingw32-windres"
    } else {
        "windres"
    };

    let status = Command::new(windres)
        .current_dir(manifest.join("assets"))
        .arg("minidocviewer.rc")
        .args(["-O", "coff", "-o"])
        .arg(&obj)
        .status()
        .unwrap_or_else(|err| panic!("failed to run {windres}: {err}"));
    if !status.success() {
        panic!("{windres} failed to embed the application icon");
    }

    // GNU ld and the MSVC linker both accept a COFF resource object here.
    println!("cargo:rustc-link-arg-bins={}", obj.display());
}
