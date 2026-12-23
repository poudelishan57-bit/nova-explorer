//! Windows resource embedding: application icon, version metadata and the
//! application manifest (DPI awareness + long-path support).
//!
//! Toolchain-aware: `rc.exe` (MSVC, present on Windows builders) when the
//! target env is `msvc`, `windres` (MinGW/llvm-mingw) when the target env
//! is `gnu`. On non-Windows targets this script is a no-op. The resource
//! step is best-effort: if no resource compiler is available the build
//! still succeeds (the executable simply lacks embedded metadata), and a
//! warning is printed so the gap is never silent.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/nova.rc");
    println!("cargo:rerun-if-changed=assets/nova.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-env-changed=WINDRES");
    println!("cargo:rerun-if-env-changed=RC");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let rc_file = manifest_dir.join("assets/nova.rc");
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    let mut compiled = false;

    if target_env == "msvc" {
        // Use the manifest already embedded in assets/nova.rc.
        println!("cargo:rustc-link-arg=/MANIFEST:NO");
        // Microsoft resource compiler: produces a .res that link.exe accepts.
        let res = out.join("nova-res.res");
        let candidates = [
            std::env::var("RC").ok(),
            Some("rc.exe".to_string()),
            Some("rc".to_string()),
        ];
        for tool in candidates.into_iter().flatten() {
            let status = Command::new(&tool)
                .args(["/nologo", "/i"])
                .arg(manifest_dir.join("assets"))
                .arg("/fo")
                .arg(&res)
                .arg(&rc_file)
                .status();
            if let Ok(st) = status
                && st.success()
            {
                println!("cargo:rustc-link-arg={}", res.display());
                compiled = true;
                break;
            }
        }
    } else {
        // GNU toolchains: windres flavors produce a COFF object.
        let obj = out.join("nova-res.o");
        let candidates = [
            std::env::var("WINDRES").ok(),
            Some("x86_64-w64-mingw32-windres".to_string()),
            Some("llvm-windres".to_string()),
            Some("windres".to_string()),
        ];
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
    }

    if !compiled {
        println!(
            "cargo:warning=no resource compiler found for target env '{target_env}' \
             (rc.exe / WINDRES / windres); building without embedded icon/version metadata"
        );
    }
}
