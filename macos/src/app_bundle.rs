//! Strict reader for the project's macOS zip -X release layout. Callers must
//! authenticate the archive separately; ad-hoc signing is an integrity check.
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process::Command,
};

const APP: &str = "TokenTray.app";
const EXE: &str = "Contents/MacOS/TokenTray";
const LIMIT: usize = 32 * 1024 * 1024;
const BAD: &str = "Invalid release ZIP";
const FILE_ERR: &str = "Cannot stage release";
const INVALID: &str = "Unexpected app layout";
// Paths are relative to the bundle. A zero size limit indicates a directory.
// The actual fs paths are always built from these constants, not ZIP strings.
const LAYOUT: [(&str, usize); 11] = [
    ("", 0),
    ("Contents/", 0),
    ("Contents/MacOS/", 0),
    ("Contents/Resources/", 0),
    ("Contents/_CodeSignature/", 0),
    (EXE, 24 * 1024 * 1024),
    ("Contents/Info.plist", 16 * 1024),
    ("Contents/Resources/background.sh", 128 * 1024),
    ("Contents/Resources/LICENSE", 128 * 1024),
    ("Contents/Resources/THIRD-PARTY-NOTICES.txt", 1024 * 1024),
    ("Contents/_CodeSignature/CodeResources", 128 * 1024),
];

fn word(data: &[u8], n: usize) -> usize {
    u16::from_le_bytes([data[n], data[n + 1]]) as usize
}
fn dword(data: &[u8], n: usize) -> usize {
    word(data, n) | (word(data, n + 2) << 16)
}

#[repr(C)]
struct Stream {
    dst: *mut u8,
    remaining: usize,
    src: *const u8,
    unused: usize,
    state: *mut libc::c_void,
}
#[link(name = "compression")]
extern "C" {
    fn compression_stream_init(s: *mut Stream, op: i32, algorithm: i32) -> i32;
    fn compression_stream_process(s: *mut Stream, flags: i32) -> i32;
    fn compression_stream_destroy(s: *mut Stream) -> i32;
}
#[link(name = "z")]
extern "C" {
    fn crc32(crc: libc::c_ulong, buf: *const u8, len: libc::c_uint) -> libc::c_ulong;
}
fn inflate(input: &[u8], size: usize) -> Result<Vec<u8>, String> {
    // One extra byte distinguishes exact completion from truncated output.
    let mut bytes = vec![0; size + 1];
    // SAFETY: C layout follows compression.h. Init sets every field, the
    // two non-overlapping buffers stay live through process and destroy.
    unsafe {
        let mut raw = std::mem::MaybeUninit::<Stream>::uninit();
        if compression_stream_init(raw.as_mut_ptr(), 1, 0x205) != 0 {
            return Err(BAD.into());
        }
        let stream = raw.assume_init_mut();
        stream.src = input.as_ptr();
        stream.unused = input.len();
        stream.dst = bytes.as_mut_ptr();
        stream.remaining = bytes.len();
        let done = loop {
            let before = (stream.unused, stream.remaining);
            match compression_stream_process(stream, 1) {
                1 => break stream.unused == 0 && stream.remaining == 1,
                0 if stream.remaining > 0 && (stream.unused, stream.remaining) != before => {
                    continue
                }
                _ => break false,
            }
        };
        compression_stream_destroy(stream);
        if !done {
            return Err(BAD.into());
        }
    }
    bytes.truncate(size);
    Ok(bytes)
}
fn checksum(bytes: &[u8]) -> usize {
    // SAFETY: entry lengths are bounded well below UINT_MAX.
    unsafe { crc32(0, bytes.as_ptr(), bytes.len() as u32) as usize }
}

fn decode(buf: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    // Only single-disk classic ZIPs with no extras, comments or data descriptors.
    let end = buf.len().checked_sub(22).ok_or(BAD)?;
    let tail = &buf[end..];
    let mut cd = dword(tail, 16);
    if buf.len() > LIMIT
        || &tail[..4] != b"PK\x05\x06"
        || dword(tail, 4) != 0
        || word(tail, 20) != 0
        || word(tail, 8) != LAYOUT.len()
        || word(tail, 10) != LAYOUT.len()
        || cd + dword(tail, 12) != end
    {
        return Err(BAD.into());
    }
    let start = cd;
    let mut pos = 0;
    let mut entries: Vec<Option<Vec<u8>>> = vec![None; LAYOUT.len()];
    for _ in LAYOUT {
        let central = buf.get(cd..cd + 46).ok_or(BAD)?;
        let local = buf.get(pos..pos + 30).ok_or(BAD)?;
        let n = word(central, 28);
        if &central[..4] != b"PK\x01\x02"
            || &local[..4] != b"PK\x03\x04"
            || central[5] != 3
            || word(central, 8) != 0
            || central[6..30] != local[4..28]
            || central[30..36] != [0; 6]
            || word(local, 28) != 0
            || dword(central, 42) != pos
        {
            return Err(BAD.into());
        }
        let name = buf.get(cd + 46..cd + 46 + n).ok_or(BAD)?;
        if Some(name) != buf.get(pos + 30..pos + 30 + n) {
            return Err(BAD.into());
        }
        cd += 46 + n;
        pos += 30 + n;
        let i = LAYOUT
            .iter()
            .position(|(p, _)| format!("{APP}/{p}").as_bytes() == name)
            .ok_or(INVALID)?;
        let (path, limit) = LAYOUT[i];
        let mode = word(central, 40);
        let size = dword(central, 24);
        let compressed = dword(central, 20);
        let method = word(central, 10);
        if entries[i].is_some()
            || (compressed == 0 && size != 0)
            || size > limit
            || (size == 0) != (limit == 0)
            || !mode_ok(path, limit, mode as u32)
            || pos + compressed > start
        {
            return Err(BAD.into());
        }
        let input = buf.get(pos..pos + compressed).ok_or(BAD)?;
        pos += compressed;
        let bytes = match method {
            0 if compressed == size => input.to_owned(),
            8 if limit != 0 => inflate(input, size)?,
            _ => return Err(BAD.into()),
        };
        if checksum(&bytes) != dword(central, 16) {
            return Err("Release CRC mismatch".into());
        }
        entries[i] = Some(bytes);
    }
    if pos != start || cd != end {
        return Err(BAD.into());
    }
    entries
        .into_iter()
        .map(|data| data.ok_or_else(|| BAD.to_owned()))
        .collect()
}

fn mode_ok(path: &str, limit: usize, mode: u32) -> bool {
    if limit == 0 {
        matches!(mode, 0o040755 | 0o040700)
    } else if path == EXE {
        matches!(mode, 0o100755 | 0o100700)
    } else {
        matches!(mode, 0o100644 | 0o100600)
    }
}
fn quarantine(file: &File) -> Result<Option<Vec<u8>>, String> {
    let mut bytes = vec![0; 4096];
    // SAFETY: valid descriptor and writable slice of exactly the supplied size.
    let n = unsafe {
        libc::fgetxattr(
            file.as_raw_fd(),
            c"com.apple.quarantine".as_ptr(),
            bytes.as_mut_ptr().cast(),
            bytes.len(),
            0,
            0,
        )
    };
    if n < 0 {
        if std::io::Error::last_os_error().raw_os_error() == Some(libc::ENOATTR) {
            return Ok(None);
        }
        return Err("Cannot read quarantine".into());
    }
    bytes.truncate(n as usize);
    Ok(Some(bytes))
}
fn preserve(file: &File, attr: Option<&[u8]>) -> Result<(), String> {
    if let Some(v) = attr {
        // SAFETY: the slice and fd live through this call. Never clear or
        // replace an existing quarantine marker.
        let status = unsafe {
            libc::fsetxattr(
                file.as_raw_fd(),
                c"com.apple.quarantine".as_ptr(),
                v.as_ptr().cast(),
                v.len(),
                0,
                libc::XATTR_CREATE,
            )
        };
        if status != 0 && quarantine(file)?.as_deref() != Some(v) {
            return Err("Cannot preserve quarantine".into());
        }
    }
    Ok(())
}
pub fn unpack(zip: &Path, dest: &Path, version: &str) -> Result<PathBuf, String> {
    let dir = dest.symlink_metadata().map_err(|_| FILE_ERR)?;
    // SAFETY: geteuid takes no arguments.
    if !dir.is_dir()
        || dir.mode() & 0o777 != 0o700
        || dir.uid() != unsafe { libc::geteuid() }
        || fs::read_dir(dest).map_err(|_| FILE_ERR)?.next().is_some()
    {
        return Err("Expected empty private directory".into());
    }
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(zip)
        .map_err(|_| BAD)?;
    let meta = file.metadata().map_err(|_| BAD)?;
    if !meta.is_file() || meta.len() > LIMIT as u64 {
        return Err(BAD.into());
    }
    let attr = quarantine(&file)?;
    let mut buf = Vec::with_capacity(meta.len() as usize);
    file.take((LIMIT + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|_| BAD)?;
    let bytes = decode(&buf)?;
    let app = dest.join(APP);
    fs::create_dir(&app).map_err(|_| FILE_ERR)?;
    let stage = || -> Result<(), String> {
        for ((name, limit), content) in LAYOUT.into_iter().zip(bytes) {
            let path = app.join(name.trim_end_matches('/'));
            if limit == 0 {
                if !name.is_empty() {
                    fs::create_dir(&path).map_err(|_| FILE_ERR)?
                }
                preserve(&File::open(&path).map_err(|_| FILE_ERR)?, attr.as_deref())?;
            } else {
                let mut f = OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(path)
                    .map_err(|_| FILE_ERR)?;
                preserve(&f, attr.as_deref())?;
                f.write_all(&content).map_err(|_| FILE_ERR)?;
                f.set_permissions(fs::Permissions::from_mode(if name == EXE {
                    0o755
                } else {
                    0o644
                }))
                .map_err(|_| FILE_ERR)?;
                f.sync_all().map_err(|_| FILE_ERR)?;
            }
        }
        verify(&app, version)
    };
    if let Err(e) = stage() {
        let _ = fs::remove_dir_all(&app);
        return Err(e);
    }
    Ok(app)
}

fn layout(app: &Path) -> Result<(), String> {
    // Visit parents before children, rejecting links before traversing.
    let mut found = 1;
    for (name, limit) in LAYOUT {
        let p = if name.is_empty() {
            app.to_owned()
        } else {
            app.join(name.trim_end_matches('/'))
        };
        let m = p.symlink_metadata().map_err(|_| INVALID)?;
        if !mode_ok(name, limit, m.mode()) {
            return Err(INVALID.into());
        }
        if limit == 0 {
            for entry in fs::read_dir(p).map_err(|_| INVALID)? {
                let child = entry.map_err(|_| INVALID)?.path();
                let relative = child.strip_prefix(app).map_err(|_| INVALID)?;
                if !LAYOUT
                    .iter()
                    .any(|(n, _)| relative.as_os_str() == n.trim_end_matches('/'))
                {
                    return Err(INVALID.into());
                }
                found += 1;
                if found > LAYOUT.len() {
                    return Err(INVALID.into());
                }
            }
        } else if m.nlink() != 1 || m.len() == 0 || m.len() > limit as u64 {
            return Err(INVALID.into());
        }
    }
    if found != LAYOUT.len() {
        return Err(INVALID.into());
    }
    Ok(())
}
pub fn verify(app: &Path, version: &str) -> Result<(), String> {
    layout(app)?;
    let app = app.canonicalize().map_err(|_| INVALID)?;
    let info = Command::new("/usr/bin/plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .output()
        .map_err(|_| INVALID)?;
    let plist: serde_json::Value = serde_json::from_slice(&info.stdout).map_err(|_| INVALID)?;
    if !info.status.success()
        || plist["CFBundleIdentifier"] != "io.github.vvv-prog.TokenTray"
        || plist["CFBundleExecutable"] != "TokenTray"
        || plist["CFBundleName"] != "TokenTray"
        || plist["CFBundleDisplayName"] != "TokenTray"
        || plist["LSUIElement"] != true
        || plist["CFBundlePackageType"] != "APPL"
        || plist["CFBundleShortVersionString"] != version
        || version.split('.').count() != 3
        || !version
            .split('.')
            .all(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("Wrong bundle identity or version".into());
    }
    let mut head = [0u8; 16];
    File::open(app.join(EXE))
        .and_then(|mut f| f.read_exact(&mut head))
        .map_err(|_| INVALID)?;
    let cpu = match std::env::consts::ARCH {
        "aarch64" => 0x100000c,
        "x86_64" => 0x1000007,
        _ => return Err("Unsupported architecture".into()),
    };
    if dword(&head, 0) != 0xfeedfacf || dword(&head, 4) != cpu || dword(&head, 12) != 2 {
        return Err("Wrong Mach-O architecture or type".into());
    }
    let err = "Invalid app signature";
    let status = Command::new("/usr/bin/codesign")
        .args([
            "--verify",
            "--strict",
            "--all-architectures",
            r#"-R=identifier "io.github.vvv-prog.TokenTray""#,
        ])
        .arg(&app)
        .output()
        .map_err(|_| err)?;
    if !status.status.success() {
        return Err(err.into());
    }
    let desc = Command::new("/usr/bin/codesign")
        .args(["-d", "-vv"])
        .arg(app)
        .output()
        .map_err(|_| err)?;
    if !desc.status.success()
        || !String::from_utf8_lossy(&desc.stderr)
            .lines()
            .any(|l| l == "Signature=adhoc")
    {
        return Err(err.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires CI-built signed app archive"]
    fn packaged_update() {
        let path = PathBuf::from(std::env::var_os("TOKENTRAY_TEST_ARCHIVE").unwrap());
        let stage = std::env::temp_dir().join(format!("tt-package-{}", std::process::id()));
        fs::create_dir(&stage).unwrap();
        fs::set_permissions(&stage, fs::Permissions::from_mode(0o700)).unwrap();
        let result = unpack(&path, &stage, env!("CARGO_PKG_VERSION"));
        fs::remove_dir_all(&stage).unwrap();
        result.unwrap();
    }

    #[test]
    fn rejects_unsafe_zip_and_layout() {
        let root = std::env::temp_dir().join(format!("tt-zip-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let app = root.join(APP);
        for (name, size) in LAYOUT {
            let p = app.join(name.trim_end_matches('/'));
            if size == 0 {
                fs::create_dir(&p).unwrap()
            } else {
                fs::write(&p, b"test").unwrap();
            }
            fs::set_permissions(
                &p,
                fs::Permissions::from_mode(if size == 0 || name == EXE {
                    0o755
                } else {
                    0o644
                }),
            )
            .unwrap();
        }
        layout(&app).unwrap();
        let result = Command::new("/usr/bin/zip")
            .env_remove("ZIPOPT")
            .current_dir(&root)
            .args(["-qXr", "fixture.zip", APP])
            .status()
            .unwrap();
        assert!(result.success());
        let archive = root.join("fixture.zip");
        let data = fs::read(&archive).unwrap();
        assert!(decode(&data).is_ok());
        let cd = dword(&data, data.len() - 6);
        for (start, offset) in [(0, 30), (cd, 46)] {
            let mut bytes = data.clone();
            bytes[start + offset..start + offset + 3].copy_from_slice(b"../");
            assert!(decode(&bytes).is_err());
        }
        let mut traversal = data.clone();
        traversal[30..33].copy_from_slice(b"../");
        traversal[cd + 46..cd + 49].copy_from_slice(b"../");
        assert!(decode(&traversal).is_err());
        let mut link = data.clone();
        link[cd + 40..cd + 42].copy_from_slice(&0o120777u16.to_le_bytes());
        assert!(decode(&link).is_err());
        let mut oversize = data.clone();
        for i in [22, cd + 24] {
            oversize[i..i + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        }
        assert!(decode(&oversize).is_err());
        let mut crc = data.clone();
        crc[14] ^= 1;
        crc[cd + 16] ^= 1;
        assert!(decode(&crc).is_err());
        for len in [0, 21, 22, 31, data.len() - 1] {
            assert!(decode(&data[..len]).is_err());
        }
        let stage = root.join("stage");
        fs::create_dir(&stage).unwrap();
        fs::set_permissions(&stage, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(unpack(&archive, &stage, "0.4.2").is_err());
        assert!(!stage.join(APP).exists());
        std::os::unix::fs::symlink("LICENSE", app.join("Contents/Resources/extra")).unwrap();
        assert!(layout(&app).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn deflate_requires_exact_size_and_stream_end() {
        // One uncompressed DEFLATE block.
        let data = [1, 2, 0, 0xfd, 0xff, b'o', b'k'];
        assert_eq!(inflate(&data, 2).unwrap(), b"ok");
        assert!(inflate(&data, 1).is_err());
        assert!(inflate(&data, 3).is_err());
        assert!(inflate(&data[..6], 2).is_err());
    }
}
