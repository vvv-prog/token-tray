// Embed two complete, signed launcher variants. Never re-sign a user's installed app.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/agy_peer.c");
    cc::Build::new().file("src/agy_peer.c").compile("agy_peer");
    println!("cargo:rerun-if-changed=icons");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let launcher = out.join("Launch");
    assert!(Command::new("/usr/bin/clang")
        .args([
            "-arch",
            "arm64",
            "-mmacosx-version-min=13.0",
            "-Os",
            "icons/launch.c",
            "-o"
        ])
        .arg(&launcher)
        .status()
        .unwrap()
        .success());
    for name in ["Glass", "Graphite"] {
        let bundle = out.join(format!("{name}.app"));
        let root = bundle.join("Contents");
        fs::create_dir_all(root.join("Resources")).unwrap();
        fs::create_dir_all(root.join("MacOS")).unwrap();
        fs::copy("icons/Info.plist", root.join("Info.plist")).unwrap();
        fs::copy(
            format!("icons/{name}.icns"),
            root.join("Resources/AppIcon.icns"),
        )
        .unwrap();
        fs::copy(&launcher, root.join("MacOS/Launch")).unwrap();
        assert!(Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(&bundle)
            .status()
            .unwrap()
            .success());
    }
}
