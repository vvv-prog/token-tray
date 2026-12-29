use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-env-changed=WINDRES");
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
    if cvtres.is_file() {
        if let Some(rc) = sdk {
            assert!(Command::new(rc)
                .current_dir("packaging")
                .args(["/nologo", "/fo"])
                .arg(&resource)
                .arg("icon.rc")
                .status()
                .unwrap()
                .success());
        } else {
            // A standard Windows installation includes cvtres even without the SDK.
            fs::write(
                &resource,
                icon_resource(&fs::read("packaging/TokenTray.ico").unwrap()),
            )
            .unwrap();
        }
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

// Encode the single "1 ICON" declaration in icon.rc as Win32 .res records.
// Each RT_ICON holds the original image. RT_GROUP_ICON replaces ICO file
// offsets with the corresponding 16-bit resource IDs.
fn icon_resource(ico: &[u8]) -> Vec<u8> {
    fn record(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(32u32.to_le_bytes());
        for word in [0xffff, kind, 0xffff, id] {
            out.extend(word.to_le_bytes());
        }
        out.extend(0u32.to_le_bytes()); // DataVersion
        out.extend(if kind == 0 { 0u16 } else { 0x1030u16 }.to_le_bytes());
        out.extend(0u16.to_le_bytes()); // neutral language
        out.extend([0; 8]); // Version and Characteristics
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    assert_eq!(&ico[..4], &[0, 0, 1, 0]);
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    assert!(count > 0);
    let mut out = Vec::new();
    record(&mut out, 0, 0, &[]); // required null header
    let mut group = ico[..6].to_vec();
    for (id, entry) in (1..=count).zip(ico[6..6 + 16 * count as usize].chunks_exact(16)) {
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let start = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        record(&mut out, 3, id, &ico[start..start + size]);
        group.extend(&entry[..12]);
        group.extend(id.to_le_bytes());
    }
    record(&mut out, 14, 1, &group);
    out
}
