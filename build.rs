use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=packaging/icon.rc");
    println!("cargo:rerun-if-changed=packaging/TokenTray.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The Rust GNU toolchain bundles a linker but may omit windres.
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let obj = out.join("icon.obj");
    let resource = out.join("icon.res");
    let sdk = env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .and_then(|root| fs::read_dir(root.join("Windows Kits/10/bin")).ok())
        .and_then(|dirs| {
            dirs.flatten()
                .map(|d| d.path().join("x64/rc.exe"))
                .filter(|file| file.is_file())
                .max()
        });
    let cvtres = PathBuf::from(env::var_os("SystemRoot").unwrap_or_default())
        .join("Microsoft.NET/Framework64/v4.0.30319/cvtres.exe");
    if let Some(rc) = sdk.filter(|_| cvtres.is_file()) {
        assert!(Command::new(rc)
            .current_dir("packaging")
            .args(["/nologo", "/fo"])
            .arg(&resource)
            .arg("icon.rc")
            .status()
            .unwrap()
            .success());
        assert!(Command::new(cvtres)
            .args(["/nologo", "/machine:x64"])
            .arg(format!("/out:{}", obj.display()))
            .arg(resource)
            .status()
            .unwrap()
            .success());
    } else {
        let windres = env::var_os("WINDRES").unwrap_or_else(|| "windres".into());
        if !Command::new(windres)
            .current_dir("packaging")
            .args(["icon.rc", "-O", "coff", "-o"])
            .arg(&obj)
            .status()
            .is_ok_and(|s| s.success())
        {
            println!("cargo:warning=No resource compiler available, skipping the EXE icon");
            return;
        }
    }
    println!("cargo:rustc-link-arg={}", obj.display());
}
