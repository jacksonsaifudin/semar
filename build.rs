//! build.rs nol-dependensi untuk menanamkan `semar.manifest` (Per-Monitor V2 DPI)
//! pada target MSVC maupun cross-compile GNU (`x86_64-pc-windows-gnu`).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn strip_verbatim_prefix(p: &Path) -> String {
    let s = p.display().to_string();
    s.strip_prefix("\\\\?\\").unwrap_or(&s).to_string()
}

fn main() {
    println!("cargo:rerun-if-changed=semar.manifest");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_rel = Path::new("semar.manifest");
    if !manifest_rel.exists() {
        println!(
            "cargo:warning=semar.manifest tidak ditemukan di root proyek; DPI V2 manifest dilewati"
        );
        return;
    }
    let manifest_abs = manifest_rel
        .canonicalize()
        .unwrap_or_else(|_| manifest_rel.to_path_buf());
    let manifest_clean = strip_verbatim_prefix(&manifest_abs);
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "msvc" {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{manifest_clean}");
    } else if target_env == "gnu" {
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap_or_else(|_| ".".into()));
        let rc_path = out_dir.join("semar_manifest.rc");
        let obj_path = out_dir.join("semar_manifest.o");
        let rc_content = format!("1 24 \"{}\"\n", manifest_clean.replace('\\', "/"));
        if fs::write(&rc_path, rc_content).is_err() {
            println!("cargo:warning=gagal menulis semar_manifest.rc");
            return;
        }

        let candidates = ["x86_64-w64-mingw32-windres", "windres", "llvm-windres"];
        let mut compiled = false;
        for tool in candidates {
            if let Ok(st) = Command::new(tool)
                .arg(&rc_path)
                .arg("-O")
                .arg("coff")
                .arg("-o")
                .arg(&obj_path)
                .status()
            {
                if st.success() {
                    println!("cargo:rustc-link-arg-bins={}", obj_path.display());
                    compiled = true;
                    break;
                }
            }
        }
        if !compiled {
            println!("cargo:warning=windres tidak ditemukan; manifest DPI tidak tertanam (pasang mingw-w64-tools)");
        }
    }
}
