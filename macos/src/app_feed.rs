//! TokenTray's macOS release channel. No authentication or installation here.
use serde_json::Value;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    process::{Command, Stdio},
};

const REPO: &str = "vvv-prog/token-tray";
const SUMS: &str = "SHA256SUMS.txt";
const MAX_ZIP: u64 = 16 * 1024 * 1024;
const MAX_SUMS: u64 = 128 * 1024;
const PAGE_SIZE: usize = 30;
type Version = [u32; 3];

#[derive(Debug, Clone)]
struct Asset {
    url: String,
    size: u64,
    digest: String,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    pub preview: bool,
    pub size: u64,
    filename: String,
    zip: Asset,
    sums: Asset,
}

fn version(s: &str) -> Option<Version> {
    let mut fields = s.split('.');
    let mut result = [0; 3];
    for n in &mut result {
        let field = fields.next()?;
        if !field.bytes().all(|b| b.is_ascii_digit()) || field.len() > 1 && field.starts_with('0') {
            return None;
        }
        *n = field.parse().ok()?;
    }
    fields.next().is_none().then_some(result)
}

pub fn newer(candidate: &str, current: &str) -> bool {
    version(candidate)
        .zip(version(current))
        .is_some_and(|(a, b)| a > b)
}
fn allowed(url: &str) -> bool {
    if !url
        .bytes()
        .all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'"' | b'#'))
    {
        return false;
    }
    matches!(
        url.strip_prefix("https://").and_then(|s| s.split_once('/')),
        Some((
            "api.github.com"
                | "github.com"
                | "release-assets.githubusercontent.com"
                | "objects.githubusercontent.com"
                | "github-releases.githubusercontent.com",
            _
        ))
    )
}

// Do not use --location. Verify the destination *before* opening each hop.
// curl's terminal status line is separate from the binary body via the last LF.
fn get(url: &str, max: u64) -> Result<Vec<u8>, String> {
    let mut next = url.to_owned();
    for _ in 0..4 {
        if next.len() > 8192 || !allowed(&next) {
            return Err("Invalid update URL".into());
        }
        let mut child = Command::new("/usr/bin/curl")
            .args([
                "-q",
                "--silent",
                "--globoff",
                "--proto",
                "=https",
                "--connect-timeout",
                "8",
                "--max-time",
                "25",
                "--user-agent",
                "TokenTray-macOS",
                "--write-out",
                "\n%{http_code} %{redirect_url}",
                "--max-filesize",
            ])
            .arg(max.to_string())
            .arg("--url")
            .arg(&next)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Cannot start download")?;
        let mut data = Vec::new();
        let cap = max + 8192 + 8;
        let read = child
            .stdout
            .take()
            .unwrap()
            .take(cap)
            .read_to_end(&mut data);
        if read.is_err() || data.len() as u64 >= cap {
            let _ = child.kill();
        }
        let status = child.wait().map_err(|_| "Download failed")?;
        if read.is_err() || !status.success() || data.len() as u64 >= cap {
            return Err("Download failed".into());
        }
        let end = data
            .iter()
            .rposition(|&b| b == b'\n')
            .ok_or("Invalid HTTP response")?;
        if end as u64 > max {
            return Err("Download too large".into());
        }
        let (code, redirect) = std::str::from_utf8(&data[end + 1..])
            .ok()
            .and_then(|s| s.split_once(' '))
            .ok_or("Invalid HTTP response")?;
        match code {
            "200" if redirect.is_empty() => {
                data.truncate(end);
                return Ok(data);
            }
            "301" | "302" | "303" | "307" | "308" => next = redirect.to_owned(),
            "403" | "429" => return Err("GitHub denied or rate-limited the request".into()),
            _ => return Err("GitHub request failed".into()),
        }
    }
    Err("Too many redirects".into())
}

fn asset(assets: &[Value], tag: &str, name: &str, max: u64) -> Result<Asset, String> {
    let mut hits = assets.iter().filter(|a| a["name"] == name);
    let a = hits.next().ok_or("Required release asset missing")?;
    let url = format!("https://github.com/{REPO}/releases/download/{tag}/{name}");
    if hits.next().is_some() || a["state"] != "uploaded" || a["browser_download_url"] != url {
        return Err("Invalid release asset".into());
    }
    let size = a["size"]
        .as_u64()
        .filter(|n| (1..=max).contains(n))
        .ok_or("Invalid asset size")?;
    let digest = a["digest"]
        .as_str()
        .and_then(|v| v.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("Missing or invalid SHA-256 digest")?
        .to_ascii_lowercase();
    Ok(Asset { url, size, digest })
}

fn select(
    current: Version,
    arch: &str,
    pages: impl Fn(usize) -> Result<Vec<Value>, String>,
) -> Result<Option<Release>, String> {
    let mut newest = None;
    let mut high = current;
    let mut found_mac = false;
    // GitHub's "latest" endpoint omits previews and may select Windows.
    for page in 1..=10 {
        let entries = pages(page)?;
        let count = entries.len();
        for r in entries {
            if r["draft"] != false {
                continue;
            }
            let Some(v) = r["tag_name"]
                .as_str()
                .and_then(|s| s.strip_prefix("macos-v"))
                .and_then(version)
            else {
                continue;
            };
            found_mac = true;
            if v > high {
                high = v;
                newest = Some(r)
            }
        }
        if count < PAGE_SIZE {
            break;
        }
        if page == 10 {
            return Err("Too many release pages".into());
        }
    }
    if !found_mac {
        return Err("No published macOS version was found".into());
    }
    let Some(r) = newest else { return Ok(None) };
    let version = format!("{}.{}.{}", high[0], high[1], high[2]);
    let tag = format!("macos-v{version}");
    let filename = format!("TokenTray-{version}-macos-{arch}.zip");
    let assets = r["assets"].as_array().ok_or("Missing assets")?;
    let zip = asset(assets, &tag, &filename, MAX_ZIP)?;
    let sums = asset(assets, &tag, SUMS, MAX_SUMS)?;
    let preview = r["prerelease"].as_bool().ok_or("Invalid preview flag")?;
    Ok(Some(Release {
        version,
        preview,
        size: zip.size,
        filename,
        zip,
        sums,
    }))
}

pub fn check(current: &str) -> Result<Option<Release>, String> {
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        _ => return Err("Unsupported architecture".into()),
    };
    select(
        version(current).ok_or("Invalid current version")?,
        arch,
        |page| {
            let url = format!(
                "https://api.github.com/repos/{REPO}/releases?per_page={PAGE_SIZE}&page={page}"
            );
            serde_json::from_slice(&get(&url, 4 * 1024 * 1024)?)
                .map_err(|_| "Invalid release list".into())
        },
    )
}

fn sha256(bytes: &[u8]) -> String {
    use std::fmt::Write;
    extern "C" {
        fn CC_SHA256(data: *const u8, len: u32, md: *mut u8) -> *mut u8;
    }
    let mut out = [0u8; 32];
    // Apple's CommonCrypto one-shot function; both buffers live through the call.
    // Only size-checked assets are passed in, well below u32::MAX.
    unsafe { CC_SHA256(bytes.as_ptr(), bytes.len() as u32, out.as_mut_ptr()) };
    out.iter().fold(String::with_capacity(64), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn verify(asset: &Asset, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 != asset.size || sha256(bytes) != asset.digest {
        return Err("Release integrity check failed".into());
    }
    Ok(())
}

fn validate_sums(release: &Release, bytes: &[u8]) -> Result<(), String> {
    verify(&release.sums, bytes)?;
    let text = std::str::from_utf8(bytes).map_err(|_| "Invalid checksum list")?;
    let mut found = false;
    for line in text.lines().filter(|s| !s.trim().is_empty()) {
        let mut fields = line.split_ascii_whitespace();
        let sum = fields.next().ok_or("Invalid checksum")?;
        let name = fields.next().ok_or("Missing checksum filename")?;
        if fields.next().is_some() || sum.len() != 64 || !sum.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("Invalid checksum list".into());
        }
        if name.strip_prefix('*').unwrap_or(name) == release.filename {
            if found || !sum.eq_ignore_ascii_case(&release.zip.digest) {
                return Err("Conflicting release checksums".into());
            }
            found = true;
        }
    }
    if !found {
        return Err("Checksum missing for this architecture".into());
    }
    Ok(())
}

// The caller supplies a new filename inside a private staging directory.
// No file is created until both GitHub asset digests and the checksum list agree.
pub fn download(release: &Release, path: &Path) -> Result<(), String> {
    let dir = path
        .parent()
        .and_then(|d| fs::symlink_metadata(d).ok())
        .ok_or("Missing download directory")?;
    if !dir.is_dir() || dir.mode() & 0o077 != 0 || dir.uid() != unsafe { libc::geteuid() } {
        return Err("Download directory must be private".into());
    }
    validate_sums(release, &get(&release.sums.url, release.sums.size)?)?;
    let bytes = get(&release.zip.url, release.zip.size)?;
    verify(&release.zip, &bytes)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(libc::O_NOFOLLOW)
        .mode(0o600)
        .open(path)
        .map_err(|_| "Cannot create update file")?;
    if file
        .write_all(&bytes)
        .and_then(|_| file.sync_all())
        .is_err()
    {
        let _ = fs::remove_file(path);
        return Err("Cannot save update file".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture(v: &str) -> Value {
        let make = |name: &str| {
            json!({
                "name":name,"state":"uploaded","size":3,
                "digest":format!("sha256:{}",sha256(b"abc")),
                "browser_download_url":format!("https://github.com/{REPO}/releases/download/macos-v{v}/{name}")
            })
        };
        json!({"draft":false,"prerelease":true,"tag_name":format!("macos-v{v}"),
            "assets":[make(&format!("TokenTray-{v}-macos-arm64.zip")),make(SUMS)]})
    }
    #[test]
    fn missing_mac_releases_do_not_mean_up_to_date() {
        assert!(select([0, 4, 2], "arm64", |_| Ok(vec![])).is_err());
        let mut win = fixture("1.0.0");
        win["tag_name"] = "v1.0.0".into();
        assert!(select([0, 4, 2], "arm64", |_| Ok(vec![win.clone()])).is_err());
        assert!(select([0, 4, 2], "arm64", |_| Ok(vec![fixture("0.4.1")]))
            .unwrap()
            .is_none());
    }
    #[test]
    fn preview_and_stable_share_mac_channel() {
        let mut draft = fixture("9.0.0");
        draft["draft"] = true.into();
        let mut windows = fixture("7.0.0");
        windows["tag_name"] = "v7.0.0".into();
        let mut first = vec![windows; PAGE_SIZE];
        first[0] = draft;
        first[1] = fixture("0.9.9");
        first[2] = fixture("0.11.0-beta.1");
        let pages = |page| {
            Ok(if page == 1 {
                first.clone()
            } else {
                vec![fixture("0.10.0")]
            })
        };
        let r = select([0, 9, 8], "arm64", pages).unwrap().unwrap();
        assert_eq!(r.version, "0.10.0");
        assert!(r.preview);
        assert!(select([0, 10, 0], "arm64", pages).unwrap().is_none());
        assert!(select([0, 9, 8], "x86_64", pages).is_err());
        let mut stable = fixture("1.0.0");
        stable["prerelease"] = false.into();
        assert!(
            !select([0, 10, 0], "arm64", |_| Ok(vec![stable.clone()]))
                .unwrap()
                .unwrap()
                .preview
        );
        for bad in ["0.04.3", "1..2", "1.2.3.4", "1.2.3/../", "1.2.-3"] {
            assert!(version(bad).is_none())
        }
    }
    #[test]
    fn rejects_untrusted_redirects_and_malformed_assets() {
        assert!(allowed(
            "https://release-assets.githubusercontent.com/asset?sig=a%20b"
        ));
        for url in [
            "http://github.com/",
            "https://github.com.foo.org/a",
            "https://github.com@evil.test/foo",
            "https://evil.test\\@github.com/a",
            "https://github.com:1234/x",
            "file:///foo",
            "https://github.com/a\n--config",
        ] {
            assert!(!allowed(url))
        }
        let reject =
            |r: Value| assert!(select([0, 0, 1], "arm64", |_| Ok(vec![r.clone()])).is_err());
        for (key,v) in [("browser_download_url",json!("https://github.com/other/repo/releases/download/macos-v0.4.2/TokenTray-0.4.2-macos-arm64.zip")),
        ("size",json!(MAX_ZIP+1)),("digest",json!("sha256:abcd")),("state",json!("new"))]{
            let mut r=fixture("0.4.2");
            r["assets"][0][key]=v;
            reject(r);
        }
        let mut r = fixture("0.4.2");
        let cloned = r["assets"][0].clone();
        r["assets"].as_array_mut().unwrap().push(cloned);
        reject(r);
    }
    #[test]
    fn checksum_list_and_both_github_digests_must_agree() {
        let mut r = select([0, 0, 1], "arm64", |_| Ok(vec![fixture("0.4.2")]))
            .unwrap()
            .unwrap();
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(verify(&r.zip, b"abc").is_ok());
        assert!(verify(&r.zip, b"acb").is_err());
        assert!(verify(&r.zip, b"abc\n").is_err());
        let valid = format!("{}  {}\n", r.zip.digest, r.filename);
        assert!(validate_sums(&r, valid.as_bytes()).is_err());
        for s in [
            valid.clone(),
            valid.repeat(2),
            valid.replace("arm64", "x86_64"),
            valid.replace(&r.zip.digest, &"0".repeat(64)),
        ] {
            r.sums.size = s.len() as u64;
            r.sums.digest = sha256(s.as_bytes());
            assert_eq!(validate_sums(&r, s.as_bytes()).is_ok(), s == valid)
        }
    }
}
