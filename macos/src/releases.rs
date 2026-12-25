//! Native macOS releases. The caller holds clim.lock throughout the transaction.
use crate::data::{capture, home};
use std::{
    fs::{self, DirBuilder, File},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const CODEX: &[&str] = &["codex-code-mode-host", "codex"]; // CLI is the commit point.
const GEMINI: &[&str] = &["gemini-api"];

fn files(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "codex" => Some(CODEX),
        "gemini-api" => Some(GEMINI),
        _ => None,
    }
}

pub fn supported(name: &str, path: &Path) -> bool {
    let dir = home().join(".local/bin");
    safe_bin(&dir)
        && path == dir.join(name)
        && files(name).is_some_and(|names| {
            names.iter().all(|n| {
                fs::symlink_metadata(dir.join(n))
                    .is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0)
            })
        })
}

fn version(s: &str) -> Option<[u64; 3]> {
    let mut parts = s.split('.');
    let mut result = [0; 3];
    for n in &mut result {
        let part = parts.next()?;
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *n = part.parse().ok()?;
    }
    parts.next().is_none().then_some(result)
}

fn current(path: &Path, name: &str) -> Option<[u64; 3]> {
    let arg = if name == "codex" {
        "--version"
    } else {
        "version"
    };
    let out = capture(Command::new(path).arg(arg), 15)?;
    let first = std::str::from_utf8(&out).ok()?.lines().next()?;
    let mut parts = first.split_whitespace();
    if parts.next()?
        != if name == "codex" {
            "codex-cli"
        } else {
            "gemini-api"
        }
    {
        return None;
    }
    version(parts.next()?.trim_start_matches('v'))
}

fn signed(path: &Path, name: &str) -> bool {
    let req = format!(
        r#"-R=anchor apple generic and certificate leaf[subject.OU] = "2DC432GLL2" and identifier "{name}""#
    );
    capture(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict", &req])
            .arg(path),
        30,
    )
    .is_some()
}

fn curl(url: &str) -> Command {
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args([
        "-q",
        "--fail",
        "--silent",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "15",
        "--max-redirs",
        "5",
        url,
    ]);
    cmd
}

fn checksum<'a>(text: &'a str, asset: &str) -> Option<&'a str> {
    let mut matches = text.lines().filter_map(|line| {
        let mut fields = line.split_whitespace();
        let sum = fields.next()?;
        (fields.next()?.trim_start_matches('*') == asset && fields.next().is_none()).then_some(sum)
    });
    let sum = matches.next()?;
    (matches.next().is_none() && sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some(sum)
}

fn download(name: &str, target: &str, archive: &Path) -> Option<()> {
    let arm = cfg!(target_arch = "aarch64");
    let (repo, tag, asset, sums) = match name {
        "codex" => (
            "openai/codex",
            format!("rust-v{target}"),
            format!(
                "codex-package-{}-apple-darwin.tar.gz",
                if arm { "aarch64" } else { "x86_64" }
            ),
            "codex-package_SHA256SUMS",
        ),
        "gemini-api" => (
            "google-gemini/gemini-api-cli",
            format!("v{target}"),
            format!(
                "gemini-api_Darwin_{}.tar.gz",
                if arm { "arm64" } else { "x86_64" }
            ),
            "checksums.txt",
        ),
        _ => return None,
    };
    let base = format!("https://github.com/{repo}/releases/download/{tag}");
    let list = capture(
        curl(&format!("{base}/{sums}")).args(["--max-filesize", "1048576"]),
        40,
    )?;
    let expected = checksum(std::str::from_utf8(&list).ok()?, &asset)?;
    capture(
        curl(&format!("{base}/{asset}"))
            .args(["--max-filesize", "536870912", "--output"])
            .arg(archive),
        600,
    )?;
    let out = capture(
        Command::new("/usr/bin/shasum")
            .args(["-a", "256"])
            .arg(archive),
        90,
    )?;
    let actual = std::str::from_utf8(&out).ok()?.split_whitespace().next()?;
    actual.eq_ignore_ascii_case(expected).then_some(())
}

// Never unpack arbitrary archive paths or links into the installation directory.
fn extract(archive: &Path, member: &str, dest: &Path) -> Option<()> {
    let out = File::create_new(dest).ok()?;
    let mut child = Command::new("/usr/bin/tar")
        .env_remove("TAR_OPTIONS")
        .args(["-xOf"])
        .arg(archive)
        .arg(member)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(out)
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None)
                if start.elapsed() < Duration::from_secs(120)
                    && fs::metadata(dest).is_ok_and(|m| m.len() < 1024 * 1024 * 1024) =>
            {
                std::thread::sleep(Duration::from_millis(100))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    if fs::metadata(dest).ok()?.len() == 0 {
        return None;
    }
    fs::set_permissions(dest, fs::Permissions::from_mode(0o755)).ok()
}

struct Stage {
    dir: PathBuf,
    preserve: bool,
}
impl Stage {
    fn new(bin: &Path) -> Option<Self> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = bin.join(format!(
            ".tokentray-stage-{}-{}-{}",
            std::process::id(),
            crate::data::now(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        DirBuilder::new().mode(0o700).create(&dir).ok()?;
        Some(Self {
            dir,
            preserve: false,
        })
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        if !self.preserve {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

// A complete stage becomes the journal with a single exclusive rename. Each
// live binary and its staged counterpart are swapped atomically. Until the
// directory is retired the only recovery direction is back to the old set.
const PENDING: &str = ".tokentray-pending-v1";

fn private_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_dir() && m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o022 == 0)
}
fn safe_bin(bin: &Path) -> bool {
    bin.is_absolute() && bin.parent().is_some_and(private_dir) && private_dir(bin)
}
fn rename(src: &Path, dst: &Path, flags: u32) -> bool {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let (Ok(a), Ok(b)) = (
        CString::new(src.as_os_str().as_bytes()),
        CString::new(dst.as_os_str().as_bytes()),
    ) else {
        return false;
    };
    // macOS RENAME_EXCL never replaces another journal. RENAME_SWAP cannot
    // leave a missing live pathname even if the process is killed mid-call.
    unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), flags) == 0 }
}
fn sync(path: &Path) -> bool {
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .and_then(|f| f.sync_all())
        .is_ok()
}
fn identity(path: &Path) -> Option<String> {
    let m = fs::symlink_metadata(path).ok()?;
    if !m.is_file() || m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o022 != 0 {
        return None;
    }
    Some(format!(
        "{}:{}:{}:{}:{}:{}",
        m.dev(),
        m.ino(),
        m.mode(),
        m.len(),
        m.mtime(),
        m.mtime_nsec()
    ))
}
// The two retained hard links prevent inode reuse. Recompute the complete
// receipt from fixed filenames; never interpret a path supplied by a journal.
fn receipt(stage: &Path, names: &[&str]) -> Option<String> {
    let mut text = format!("v1 {}\n", names.last()?);
    for name in names {
        let old = identity(&stage.join(format!("previous-{name}")))?;
        let new = identity(&stage.join(format!("next-{name}")))?;
        if old == new {
            return None;
        }
        text.push_str(&format!("{name} {old} {new}\n"));
    }
    Some(text)
}

fn journal(bin: &Path) -> Option<&'static [&'static str]> {
    let dir = bin.join(PENDING);
    if !safe_bin(bin) || !private_dir(&dir) || fs::symlink_metadata(&dir).ok()?.mode() & 0o077 != 0
    {
        return None;
    }
    let path = dir.join("receipt");
    identity(&path)?;
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if f.metadata().ok()?.len() > 2048 {
        return None;
    }
    let mut text = String::new();
    f.take(2049).read_to_string(&mut text).ok()?;
    let names = files(text.lines().next()?.strip_prefix("v1 ")?)?;
    (receipt(&dir, names)? == text).then_some(names)
}

// Unknown live or staged files could be an external upgrade. Leave both
// untouched and keep all backup links for manual reconciliation.
fn exchanged(bin: &Path, name: &str) -> Option<bool> {
    let dir = bin.join(PENDING);
    let old = identity(&dir.join(format!("previous-{name}")))?;
    let new = identity(&dir.join(format!("next-{name}")))?;
    let live = identity(&bin.join(name))?;
    let staged = identity(&dir.join(name))?;
    if live == old && staged == new {
        Some(false)
    } else if live == new && staged == old {
        Some(true)
    } else {
        None
    }
}
fn exchange(bin: &Path, name: &str, to_new: bool) -> bool {
    let dir = bin.join(PENDING);
    if exchanged(bin, name) != Some(!to_new)
        || !rename(&dir.join(name), &bin.join(name), libc::RENAME_SWAP)
    {
        return false;
    }
    #[cfg(test)]
    if std::env::var("TT_TRANSACTION_EXIT").ok().as_deref()
        == Some(if to_new { "replace" } else { "restore" })
    {
        std::process::exit(81)
    }
    exchanged(bin, name) == Some(to_new) && sync(&dir) && sync(bin)
}

fn retire(bin: &Path, names: &[&str], committed: bool) -> bool {
    let dir = bin.join(PENDING);
    if journal(bin) != Some(names)
        || !names.iter().all(|n| exchanged(bin, n) == Some(committed))
        || !sync(bin)
    {
        return false;
    }
    let done = bin.join(format!(
        ".tokentray-done-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    if !rename(&dir, &done, libc::RENAME_EXCL) {
        return false;
    }
    // Do not destroy recovery information until the retirement is durable.
    if sync(bin) {
        for n in names {
            for prefix in ["", "previous-", "next-"] {
                let _ = fs::remove_file(done.join(format!("{prefix}{n}")));
            }
        }
        let _ = fs::remove_file(done.join("receipt"));
        let _ = fs::remove_file(done.join("release.tar.gz"));
        let _ = fs::remove_dir(done);
    }
    true
}

fn rollback(bin: &Path) -> bool {
    let Some(names) = journal(bin) else {
        return false;
    };
    if names.iter().any(|n| exchanged(bin, n).is_none()) {
        return false;
    }
    for n in names.iter().rev() {
        match exchanged(bin, n) {
            Some(false) => continue,
            Some(true) if exchange(bin, n, false) => (),
            _ => return false,
        }
    }
    retire(bin, names, false)
}

pub(crate) fn has_pending() -> bool {
    let bin = home().join(".local/bin");
    !matches!(fs::symlink_metadata(bin.join(PENDING)),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}
/// Caller holds clim.lock. Corrupt or conflicting transactions fail closed.
pub(crate) fn recover_pending() -> bool {
    !has_pending() || rollback(&home().join(".local/bin"))
}

fn commit(bin: &Path, stage: &mut Stage, names: &[&str], verify: impl FnOnce() -> bool) -> bool {
    if !safe_bin(bin) || !private_dir(&stage.dir) {
        return false;
    }
    for n in names {
        let live = bin.join(n);
        let next = stage.dir.join(n);
        if identity(&live).is_none()
            || identity(&next).is_none()
            || fs::hard_link(&live, stage.dir.join(format!("previous-{n}"))).is_err()
            || fs::hard_link(&next, stage.dir.join(format!("next-{n}"))).is_err()
            || !sync(&live)
            || !sync(&next)
        {
            return false;
        }
    }
    let Some(text) = receipt(&stage.dir, names) else {
        return false;
    };
    let written = File::create_new(stage.dir.join("receipt")).and_then(|mut f| {
        f.write_all(text.as_bytes())?;
        f.sync_all()
    });
    if written.is_err()
        || !sync(&stage.dir)
        || !rename(&stage.dir, &bin.join(PENDING), libc::RENAME_EXCL)
    {
        return false;
    }
    stage.preserve = true;
    if sync(bin)
        && journal(bin) == Some(names)
        && names.iter().all(|n| exchange(bin, n, true))
        && verify()
        && retire(bin, names, true)
    {
        return true;
    }
    rollback(bin);
    false
}
fn apply(name: &str, target: &str, path: &Path) -> Option<bool> {
    let wanted = version(target)?;
    let bin = path.parent()?;
    let names = files(name)?;
    let valid = |base: &Path| name != "codex" || names.iter().all(|n| signed(&base.join(n), n));
    if !recover_pending() || !safe_bin(bin) || !supported(name, path) || !valid(bin) {
        return None;
    }
    let before = current(path, name)?;
    if before >= wanted {
        return None;
    }
    let mut stage = Stage::new(bin)?;
    let archive = stage.dir.join("release.tar.gz");
    download(name, target, &archive)?;
    for n in names {
        let member = if name == "codex" {
            format!("bin/{n}")
        } else {
            n.to_string()
        };
        extract(&archive, &member, &stage.dir.join(n))?;
    }
    if !valid(&stage.dir)
        || current(&stage.dir.join(name), name) != Some(wanted)
        || !supported(name, path)
        || !valid(bin)
        || current(path, name) != Some(before)
    {
        return None;
    }
    Some(commit(bin, &mut stage, names, || {
        valid(bin) && current(path, name) == Some(wanted)
    }))
}

pub fn install(name: &str, version: &str, path: &Path) -> bool {
    apply(name, version, path).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_asset_and_numeric_tag() {
        let hash = "a".repeat(64);
        let line = format!("{hash}  package.tar.gz\n");
        assert_eq!(checksum(&line, "package.tar.gz"), Some(hash.as_str()));
        assert_eq!(checksum(&line, "age.tar.gz"), None);
        assert_eq!(checksum(&line.repeat(2), "package.tar.gz"), None);
        assert_eq!(checksum("abcd  package.tar.gz", "package.tar.gz"), None);
        assert_eq!(version("1.2.3"), Some([1, 2, 3]));
        for bad in ["1.2", "1.2.3/x", "1.2.3-beta", "1.2.3.4"] {
            assert_eq!(version(bad), None);
        }
    }
    #[test]
    fn rollback_dual_install() {
        let tmp = Stage::new(&std::env::temp_dir()).unwrap();
        let bin = &tmp.dir;
        for n in CODEX {
            fs::write(bin.join(n), "old").unwrap()
        }
        for count in [1, 2] {
            let mut stage = Stage::new(bin).unwrap();
            for n in &CODEX[..count] {
                fs::write(stage.dir.join(n), "new").unwrap()
            }
            assert!(!commit(bin, &mut stage, CODEX, || false));
            for n in CODEX {
                assert_eq!(fs::read_to_string(bin.join(n)).unwrap(), "old")
            }
        }
    }

    #[test]
    fn interrupted_install() {
        use std::os::unix::fs::symlink;
        if let Ok(action) = std::env::var("TT_TRANSACTION_CASE") {
            let root = home();
            assert!(root.starts_with(std::env::temp_dir()));
            assert!(root
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".tokentray-stage-"));
            let bin = root.join(".local/bin");
            if action == "replace" {
                let mut stage = Stage::new(&bin).unwrap();
                for n in CODEX {
                    fs::write(stage.dir.join(n), format!("new-{n}")).unwrap()
                }
                assert!(commit(&bin, &mut stage, CODEX, || true));
            } else {
                assert!(has_pending());
                assert!(recover_pending());
            }
            panic!("process did not exit at injected interruption")
        }
        let tmp = Stage::new(&std::env::temp_dir()).unwrap();
        let bin = tmp.dir.join(".local/bin");
        fs::create_dir_all(&bin).unwrap();
        for n in CODEX {
            fs::write(bin.join(n), format!("old-{n}")).unwrap()
        }
        let child = |action: &str| {
            let status = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "releases::tests::interrupted_install"])
                .env("HOME", &tmp.dir)
                .env("TT_TRANSACTION_CASE", action)
                .env("TT_TRANSACTION_EXIT", action)
                .status()
                .unwrap();
            assert_eq!(status.code(), Some(81));
        };
        child("replace");
        let host = bin.join(CODEX[0]);
        let cli = bin.join(CODEX[1]);
        assert_eq!(
            fs::read_to_string(&host).unwrap(),
            "new-codex-code-mode-host"
        );
        assert_eq!(fs::read_to_string(&cli).unwrap(), "old-codex");
        child("restore"); // exit after the first undo but before journal retirement
        assert!(rollback(&bin));
        for n in CODEX {
            assert_eq!(fs::read_to_string(bin.join(n)).unwrap(), format!("old-{n}"))
        }
        assert!(!bin.join(PENDING).exists());

        child("replace");
        // A different inode indicates an external update. Check every file
        // before rollback, so even the unaffected companion remains intact.
        fs::rename(&cli, bin.join("saved")).unwrap();
        fs::write(&cli, "external").unwrap();
        assert!(!rollback(&bin));
        assert_eq!(fs::read_to_string(&cli).unwrap(), "external");
        assert_eq!(
            fs::read_to_string(&host).unwrap(),
            "new-codex-code-mode-host"
        );
        fs::remove_file(&cli).unwrap();
        symlink(bin.join("saved"), &cli).unwrap();
        assert!(!rollback(&bin));
        assert!(cli.is_symlink());
        fs::rename(bin.join("saved"), &cli).unwrap();
        let old = bin.join(PENDING).join("previous-codex-code-mode-host");
        fs::rename(&old, bin.join("old")).unwrap();
        symlink(bin.join("old"), &old).unwrap();
        assert!(!rollback(&bin));
        fs::rename(bin.join("old"), &old).unwrap();
        assert!(rollback(&bin));
        let mut stage = Stage::new(&bin).unwrap();
        for n in CODEX {
            fs::write(stage.dir.join(n), "final").unwrap()
        }
        assert!(commit(&bin, &mut stage, CODEX, || true));
        assert!(!bin.join(PENDING).exists());
        for n in CODEX {
            assert_eq!(fs::read_to_string(bin.join(n)).unwrap(), "final")
        }
    }
}
