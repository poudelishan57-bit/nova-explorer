//! Windows resource embedding: application icon, version metadata and the
//! application manifest (DPI awareness + long-path support).
//!
//! Uses `windres` (MinGW/llvm-mingw) when targeting Windows; on other
//! targets this script is a no-op. The resource step is best-effort: if no
//! resource compiler is available the build still succeeds (the executable
//! simply lacks embedded metadata), and a warning is printed so the gap is
//! never silent.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/nova.rc");
    println!("cargo:rerun-if-changed=assets/nova.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-env-changed=WINDRES");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let rc_file = manifest_dir.join("assets/nova.rc");
    let obj = out.join("nova-res.o");

    // Prefer an explicit WINDRES, then the cross prefix, then plain windres.
    let candidates = [
        std::env::var("WINDRES").ok(),
        Some("x86_64-w64-mingw32-windres".to_string()),
        Some("llvm-windres".to_string()),
        Some("windres".to_string()),
    ];
    let mut compiled = false;
    for tool in candidates.into_iter().flatten() {
        let status = Command::new(&tool)
            .args(["-O", "coff", "-I"])
            .arg(manifest_dir.join("assets"))
            .arg(&rc_file)
            .arg("-o")
            .arg(&obj)
            .status();
        if let Ok(st) = status
            && st.success()
        {
            println!("cargo:rustc-link-arg={}", obj.display());
            compiled = true;
            break;
        }
    }
    if !compiled {
        println!(
            "cargo:warning=no resource compiler found (WINDRES/x86_64-w64-mingw32-windres/windres); \
             building without embedded icon/version metadata"
        );
    }
}
