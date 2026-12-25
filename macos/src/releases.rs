//! Native macOS releases. The caller holds clim.lock throughout the transaction.
use crate::data::{capture, home};
use std::{
    fs::{self, DirBuilder, File},
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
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
    dir.is_absolute()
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
        let dir = bin.join(format!(
            ".tokentray-stage-{}-{}",
            std::process::id(),
            crate::data::now()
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

fn commit(bin: &Path, stage: &mut Stage, names: &[&str], verify: impl FnOnce() -> bool) -> bool {
    let old = |n: &str| stage.dir.join(format!("previous-{n}"));
    for n in names {
        if fs::hard_link(bin.join(n), old(n)).is_err() {
            return false;
        }
    }
    let mut done = 0;
    for n in names {
        if fs::rename(stage.dir.join(n), bin.join(n)).is_err() {
            break;
        }
        done += 1;
    }
    if done == names.len() && verify() {
        return true;
    }
    for n in names[..done].iter().rev() {
        if fs::rename(old(n), bin.join(n)).is_err() {
            stage.preserve = true
        }
    }
    false
}

fn apply(name: &str, target: &str, path: &Path) -> Option<bool> {
    let wanted = version(target)?;
    let bin = path.parent()?;
    let names = files(name)?;
    let valid = |base: &Path| name != "codex" || names.iter().all(|n| signed(&base.join(n), n));
    if !supported(name, path) || !valid(bin) {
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
}
