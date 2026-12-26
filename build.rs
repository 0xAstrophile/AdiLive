//! AdiLive Windows resource embedding (icon + version metadata).
//!
//! Same approach as AdiPlay: `embed-resource` names the llvm-rc output
//! "icon.lib" even though it is really a `.res` file, and lld-link then
//! drops it, leaving the EXE without a `.rsrc` section (generic icon in
//! Explorer, Start Menu, and the taskbar). Compiling `assets/icon.rc`
//! ourselves to `icon.res` and passing it to the linker keeps the icon.
//!
//! Requires in Cargo.toml:
//!     [build-dependencies]
//!     embed-resource = "3"
//! (only used as the fallback on a native Windows toolchain with rc.exe).

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/icon.rc");
    println!("cargo:rerun-if-env-changed=LLVM_RC");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let res = out.join("icon.res");
    let home = std::env::var("HOME").unwrap_or_default();
    let user_profile = std::env::var("USERPROFILE").unwrap_or_default();
    let candidates = [
        std::env::var("LLVM_RC").unwrap_or_default(),
        "llvm-rc".into(),
        "llvm-rc.exe".into(),
        "/usr/bin/llvm-rc-23".into(),
        "/usr/lib/llvm-23/bin/llvm-rc".into(),
        format!("{home}/workspace/.tools/llvm-mingw-20250528-ucrt-ubuntu-22.04-x86_64/bin/llvm-rc"),
        format!(r"{user_profile}\.tools\llvm-mingw\bin\llvm-rc.exe"),
        r"C:\Program Files\LLVM\bin\llvm-rc.exe".into(),
    ];
    for rc in candidates.iter().filter(|c| !c.is_empty()) {
        let ok = Command::new(rc)
            .arg(format!("/fo{}", res.display()))
            .arg("/Iassets")
            .arg("assets/icon.rc")
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok && res.exists() {
            println!("cargo:rustc-link-arg-bins={}", res.display());
            return;
        }
    }

    // Fallback (e.g. a native Windows build where rc.exe is available).
    embed_resource::compile("assets/icon.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
