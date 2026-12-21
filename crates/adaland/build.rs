//! Puts the icon and the version into adaland.exe. Needs `windres` (MinGW binutils)
//! on the PATH; without it the program has no icon, but it builds.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let script = dir.join("adaland.rc");
    for path in [&script, &dir.join("../../assets/brand/icon/adaland.ico")] {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let part = |name: &str| std::env::var(name).unwrap();
    let text = std::fs::read_to_string(&script)
        .unwrap()
        .replace("@VERSION@", &version)
        .replace("@MAJOR@", &part("CARGO_PKG_VERSION_MAJOR"))
        .replace("@MINOR@", &part("CARGO_PKG_VERSION_MINOR"))
        .replace("@PATCH@", &part("CARGO_PKG_VERSION_PATCH"));
    // The paths in the script are relative to its own folder.
    let filled = dir.join("target-adaland.rc");
    std::fs::write(&filled, text).unwrap();
    let object = out.join("resources.o");
    let made = Command::new("windres").arg(&filled).arg("-O").arg("coff").arg("-o").arg(&object).status();
    let _ = std::fs::remove_file(&filled);
    match made {
        // An object file on the link line keeps its resources; a library would lose them.
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bins={}", object.display()),
        _ => println!("cargo:warning=windres failed or is missing: adaland.exe gets no icon"),
    }
}
