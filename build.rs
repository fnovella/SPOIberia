use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/spoiberia-icon.ico");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let out_dir = match env::var("OUT_DIR") {
        Ok(v) => PathBuf::from(v),
        Err(_) => return,
    };
    let manifest_dir = match env::var("CARGO_MANIFEST_DIR") {
        Ok(v) => PathBuf::from(v),
        Err(_) => return,
    };
    let ico_path = manifest_dir.join("assets").join("spoiberia-icon.ico");
    if !ico_path.exists() {
        println!("cargo:warning=Missing assets/spoiberia-icon.ico; skipping Windows icon embedding");
        return;
    }

    let rc_path = out_dir.join("spoiberia.rc");
    let res_path = out_dir.join("spoiberia.res");
    let ico_escaped = ico_path.to_string_lossy().replace('\\', "\\\\");
    let rc_contents = format!("1 ICON \"{}\"\n", ico_escaped);
    if fs::write(&rc_path, rc_contents).is_err() {
        return;
    }

    // Try MinGW windres first (Linux cross-compile), then generic windres/rc.exe
    let windres_candidates = ["x86_64-w64-mingw32-windres", "windres"];
    for bin in windres_candidates {
        if let Ok(status) = Command::new(bin)
            .args([
                rc_path.to_string_lossy().as_ref(),
                "-O",
                "coff",
                "-o",
                res_path.to_string_lossy().as_ref(),
            ])
            .status()
        {
            if status.success() {
                println!("cargo:rustc-link-arg-bins={}", res_path.display());
                return;
            }
        }
    }

    if let Ok(status) = Command::new("rc.exe")
        .args([
            "/nologo",
            &format!("/fo{}", res_path.display()),
            rc_path.to_string_lossy().as_ref(),
        ])
        .status()
    {
        if status.success() {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
            return;
        }
    }

    println!("cargo:warning=No Windows resource compiler (windres/rc.exe) found; building without embedded .exe icon");
}
