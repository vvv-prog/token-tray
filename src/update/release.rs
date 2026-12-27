use super::{Error, Result};
use crate::winhttp;
use serde_json::Value;
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

const EXE: &str = "token-tray.exe";
const SUMS: &str = "SHA256SUMS.txt";

#[derive(Debug)]
pub(super) struct Release {
    pub tag: String,
    base: String,
    size: usize,
    digest: String,
}

fn version(text: &str) -> Option<[u32; 3]> {
    let mut fields = text.split('.');
    let mut numbers = [0; 3];
    for n in &mut numbers {
        let field = fields.next()?;
        if !field.bytes().all(|c| c.is_ascii_digit()) || (field.starts_with('0') && field.len() > 1)
        {
            return None;
        }
        *n = field.parse().ok()?;
    }
    fields.next().is_none().then_some(numbers)
}

fn repository(url: &str) -> Result<&str> {
    let path = url
        .trim_end_matches('/')
        .strip_prefix("https://github.com/")
        .ok_or(Error::Config)?;
    let parts = path.split('/');
    if path.eq_ignore_ascii_case("OWNER/REPO")
        || path.ends_with(".git")
        || parts.clone().count() != 2
        || !parts.into_iter().all(|v| {
            !v.is_empty()
                && v != "."
                && v != ".."
                && v.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
        })
    {
        return Err(Error::Config);
    }
    Ok(path)
}

fn allowed(url: &str) -> bool {
    matches!(winhttp::parse_url(url),Ok((true,host,443,_)) if matches!(host.as_str(),
      "api.github.com"|"github.com"|"release-assets.githubusercontent.com"|"objects.githubusercontent.com"|"github-releases.githubusercontent.com"))
}

fn get(url: &str) -> Result<Vec<u8>> {
    let mut url = url.to_owned();
    for _ in 0..4 {
        if !allowed(&url) {
            return Err(Error::Invalid);
        }
        let response = winhttp::raw_request("GET", &url, &[], None, 15000, false)
            .map_err(|_| Error::Network)?;
        match response.status {
            200 => return Ok(response.body),
            301 | 302 | 303 | 307 | 308 => url = response.location.ok_or(Error::Invalid)?,
            404 => return Err(Error::Missing),
            _ => return Err(Error::Network),
        }
    }
    Err(Error::Invalid)
}

// Only compile-time configuration can select the publisher. Never read it
// from runtime environment variables, local JSON or a release response.
const SOURCE: &str = match option_env!("TOKENTRAY_RELEASE_REPOSITORY") {
    Some(url) => url,
    None => env!("CARGO_PKG_REPOSITORY"),
};

pub(super) fn check() -> Result<Option<Release>> {
    let repo = repository(SOURCE)?;
    let data = get(&format!(
        "https://api.github.com/repos/{repo}/releases/latest"
    ))?;
    parse(repo, env!("CARGO_PKG_VERSION"), &data)
}

fn parse(repo: &str, current: &str, bytes: &[u8]) -> Result<Option<Release>> {
    let v: Value = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
    if v["draft"] != false || v["prerelease"] != false {
        return Err(Error::Invalid);
    }
    let tag = v["tag_name"].as_str().ok_or(Error::Invalid)?;
    let next = tag
        .strip_prefix('v')
        .and_then(version)
        .ok_or(Error::Invalid)?;
    if next <= version(current).ok_or(Error::Config)? {
        return Ok(None);
    }
    let base = format!("https://github.com/{repo}/releases/download/{tag}");
    let assets = v["assets"].as_array().ok_or(Error::Invalid)?;
    let asset = |name: &str| {
        let mut hits = assets
            .iter()
            .filter(|a| a["name"] == name && a["state"] == "uploaded");
        let first = hits.next()?;
        let url = first["browser_download_url"].as_str()?;
        // GitHub canonicalizes owner/repository casing, but tags and files
        // must still match exactly.
        let origin = url.strip_suffix(&format!("/releases/download/{tag}/{name}"))?;
        (hits.next().is_none()
            && origin.eq_ignore_ascii_case(&format!("https://github.com/{repo}")))
        .then_some(first)
    };
    let exe = asset(EXE).ok_or(Error::Invalid)?;
    asset(SUMS).ok_or(Error::Invalid)?;
    let size = exe["size"]
        .as_u64()
        .filter(|s| (1..=4 * 1024 * 1024).contains(s))
        .ok_or(Error::Invalid)? as usize;
    let digest = exe["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|d| d.len() == 64 && d.bytes().all(|x| x.is_ascii_hexdigit()))
        .ok_or(Error::Invalid)?;
    Ok(Some(Release {
        tag: tag.to_owned(),
        base,
        size,
        digest: digest.to_ascii_lowercase(),
    }))
}

pub(super) fn sha256(bytes: &[u8]) -> Result<String> {
    use std::fmt::Write;
    let mut out = [0u8; 32];
    let len = bytes.len().try_into().map_err(|_| Error::Hash)?;
    if unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            bytes.as_ptr(),
            len,
            out.as_mut_ptr(),
            32,
        )
    } < 0
    {
        return Err(Error::Hash);
    }
    let mut hex = String::with_capacity(64);
    for b in out {
        write!(hex, "{b:02x}").unwrap();
    }
    Ok(hex)
}

impl Release {
    pub(super) fn download(&self) -> Result<Vec<u8>> {
        self.fetch(get)
    }

    fn fetch(&self, mut read: impl FnMut(&str) -> Result<Vec<u8>>) -> Result<Vec<u8>> {
        let sums = read(&format!("{}/{SUMS}", self.base))?;
        let text = std::str::from_utf8(&sums).map_err(|_| Error::Hash)?;
        let mut fields = text.split_ascii_whitespace();
        if !fields
            .next()
            .is_some_and(|h| h.eq_ignore_ascii_case(&self.digest))
            || fields.next() != Some(EXE)
            || fields.next().is_some()
        {
            return Err(Error::Hash);
        }
        let data = read(&format!("{}/{EXE}", self.base))?;
        self.verify(&data)?;
        Ok(data)
    }

    pub(super) fn verify(&self, bytes: &[u8]) -> Result<()> {
        if bytes.len() != self.size || sha256(bytes)? != self.digest {
            return Err(Error::Hash);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_origins_and_versions() {
        assert!(repository("").is_err());
        assert!(repository("https://github.com/OWNER/REPO").is_err());
        if SOURCE.is_empty() {
            assert!(matches!(check(), Err(Error::Config)));
        }
        assert!(repository("https://github.com/a/b/../c").is_err());
        assert_eq!(repository("https://github.com/a/b/").unwrap(), "a/b");
        for url in [
            "http://github.com/a",
            "https://github.com.example.org/x",
            "https://github.com:8443/a",
            "https://user@github.com/a",
        ] {
            assert!(!allowed(url));
        }
        assert!(allowed(
            "https://release-assets.githubusercontent.com/a?token=sample"
        ));
        for bad in ["1.2", "1.2.3-rc1", "1.2.03", "1.2.3/other"] {
            assert_eq!(version(bad), None);
        }
        assert!(version("1.10.0") > version("1.9.9"));
    }
    #[test]
    fn stable_assets_and_verification() {
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256(b"abc").unwrap(), hash);
        let mut v = serde_json::json!({"tag_name":"v1.2.3","draft":false,"prerelease":false,"assets":[
          {"name":EXE,"state":"uploaded","size":3,"digest":format!("sha256:{hash}")},
          {"name":SUMS,"state":"uploaded"}]});
        let base = "https://github.com/demo/app/releases/download/v1.2.3";
        v["assets"][0]["browser_download_url"] = format!("{base}/{EXE}").into();
        v["assets"][1]["browser_download_url"] = format!("{base}/{SUMS}").into();
        // The setup asset can precede the portable executable and must never be run.
        let mut setup = v["assets"][0].clone();
        setup["name"] = "token-tray-setup-x64.exe".into();
        setup["browser_download_url"] = format!("{base}/token-tray-setup-x64.exe").into();
        let mut both = v.clone();
        both["assets"].as_array_mut().unwrap().insert(0, setup);
        let check = |v: &Value, cur: &str| parse("demo/app", cur, v.to_string().as_bytes());
        for cur in ["1.2.3", "2.0.0"] {
            assert!(check(&v, cur).unwrap().is_none());
        }
        assert!(parse("Demo/App", "1.2.2", v.to_string().as_bytes())
            .unwrap()
            .is_some());
        let r = check(&both, "1.2.2").unwrap().unwrap();
        both["assets"].as_array_mut().unwrap().remove(1);
        assert!(check(&both, "1.2.2").is_err());
        let fetch = |manifest: String, bin: &[u8]| {
            r.fetch(|url| {
                assert!(url.starts_with("https://github.com/demo/app/releases/download/v1.2.3/"));
                Ok(if url.ends_with(SUMS) {
                    manifest.as_bytes().to_vec()
                } else {
                    assert_eq!(url, format!("{base}/{EXE}"));
                    bin.to_vec()
                })
            })
        };
        let sums = format!("{hash}  {EXE}\r\n");
        assert_eq!(fetch(sums.clone(), b"abc").unwrap(), b"abc");
        for bad in [b"abd".as_slice(), b"ab"] {
            assert!(fetch(sums.clone(), bad).is_err());
        }
        for bad in [
            format!("{hash} other.exe"),
            sums.repeat(2),
            format!("{}  {EXE}", "0".repeat(64)),
        ] {
            assert!(fetch(bad, b"abc").is_err());
        }
        let mut foreign = v.clone();
        foreign["assets"][0]["browser_download_url"] =
            "https://github.com/other/app/releases/download/v1.2.3/token-tray.exe".into();
        assert!(check(&foreign, "1.2.2").is_err());
        v["draft"] = true.into();
        assert!(check(&v, "1.2.2").is_err());
        v["draft"] = false.into();
        v["prerelease"] = true.into();
        assert!(check(&v, "1.2.2").is_err());
        v["prerelease"] = false.into();
        v["assets"][0]["digest"] = Value::Null;
        assert!(check(&v, "1.2.2").is_err());
    }
}
