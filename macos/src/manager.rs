//! On-demand checks. No writes to CLI Manager, no execution of imported commands.
use crate::data::{capture, find, home, now};
use crate::TOOLS;
use serde_json::Value;
use std::{
    cmp::Ordering,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Default)]
pub struct Manager {
    pub running: bool,
    pub checked: i64,
    pub rows: Vec<Row>,
    pub online: bool,
    pub error: Option<&'static str>,
    pub outcome: Option<crate::jobs::Outcome>,
}
pub struct Row {
    pub name: &'static str,
    pub path: PathBuf,
    pub local: String,
    pub status: String,
    pub policy: String,
    pub update: bool,
    pub latest: Option<String>,
    pub active: Option<String>,
    pub pin: Option<String>,
}

pub(crate) fn read(path: &Path) -> Option<Value> {
    if fs::metadata(path).ok()?.len() > 1024 * 1024 {
        return None;
    }
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}
fn numeric(s: &str) -> Option<Vec<u64>> {
    if s.len() > 48 {
        return None;
    }
    let parts = s
        .split('.')
        .map(|v| {
            if v.bytes().all(|b| b.is_ascii_digit()) {
                v.parse::<u64>().ok()
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>()?;
    (2..=4).contains(&parts.len()).then_some(parts)
}
fn installed(text: &str) -> Option<String> {
    let v = text
        .lines()
        .next()?
        .split_whitespace()
        .take(6)
        .map(|s| s.trim_start_matches('v'))
        .find(|s| s.as_bytes().first().is_some_and(u8::is_ascii_digit) && s.contains('.'))?;
    numeric(v)?;
    Some(v.into())
}
fn fetch(url: &str) -> Option<Value> {
    let buf = capture(
        Command::new("/usr/bin/curl").args([
            "-q",
            "--fail",
            "--silent",
            "--max-time",
            "10",
            "--max-filesize",
            "1048576",
            "--proto",
            "=https",
            "-A",
            "TokenTray/0.2",
            url,
        ]),
        12,
    )?;
    serde_json::from_slice(&buf).ok()
}
// Only use the version field. The signed CLI handles the download and install.
fn agy_version(manifest: &Value) -> Option<String> {
    let text = manifest["version"].as_str()?.trim();
    let text = text.strip_prefix('v').unwrap_or(text);
    (numeric(text)?.len() == 3).then(|| text.to_owned())
}
fn latest(name: &str, path: &Path) -> Option<String> {
    #[cfg(test)]
    if std::env::var_os("TT_TEST_ONLY").is_some() {
        return fs::read_to_string(home().join(format!("{name}.release"))).ok();
    }
    let value = match name {
        "ego-browser" => {
            let arch = match std::env::consts::ARCH {
                "aarch64" => "arm64",
                "x86_64" => "x64",
                _ => return None,
            };
            let url = format!("https://cdn.ego.app/setup/macos/{arch}/egolite-fHoqgZ74bOEM.dmg");
            let buf = capture(
                Command::new("/usr/bin/curl").args(["-q", "-fsSI", "--max-time", "10", &url]),
                12,
            )?;
            let raw = std::str::from_utf8(&buf).ok()?;
            let version = raw
                .lines()
                .filter_map(|l| l.split_once(':'))
                .find(|(h, _)| h.eq_ignore_ascii_case("x-amz-meta-omaha-version"))?
                .1
                .trim();
            return (numeric(version)?.len() == 4).then(|| version.into());
        }
        "goose" => fetch("https://api.github.com/repos/aaif-goose/goose/releases/latest")?
            ["tag_name"]
            .clone(),
        "agy" => {
            let arch = match std::env::consts::ARCH {
                "aarch64" => "arm64",
                "x86_64" => "amd64",
                _ => return None,
            };
            let url=format!("https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/darwin_{arch}.json");
            return agy_version(&fetch(&url)?);
        }
        "grok" => {
            let bytes = capture(Command::new(path).args(["update", "--check", "--json"]), 15)?;
            serde_json::from_slice::<Value>(&bytes).ok()?["latestVersion"].clone()
        }
        "gemini-api" => {
            fetch("https://api.github.com/repos/google-gemini/gemini-api-cli/releases/latest")?
                ["tag_name"]
                .clone()
        }
        "aider" | "kimi" => {
            let pkg = if name == "kimi" {
                "kimi-cli"
            } else {
                "aider-chat"
            };
            fetch(&format!("https://pypi.org/pypi/{pkg}/json"))?["info"]["version"].clone()
        }
        _ => {
            let pkg = match name {
                "codex" => "@openai/codex",
                "claude" => "@anthropic-ai/claude-code",
                "gemini" => "@google/gemini-cli",
                "qwen" => "@qwen-code/qwen-code",
                "copilot" => "@github/copilot",
                "cline" => "cline",
                "opencode" => "opencode-ai",
                _ => return None,
            };
            let tag = if name == "claude"
                && read(&home().join(".claude/settings.json"))
                    .is_some_and(|v| v["autoUpdatesChannel"] == "stable")
            {
                "stable"
            } else {
                "latest"
            };
            fetch(&format!(
                "https://registry.npmjs.org/-/package/{pkg}/dist-tags"
            ))?[tag]
                .clone()
        }
    };
    let v = value.as_str()?.trim_start_matches('v');
    numeric(v)?;
    Some(v.to_string())
}
fn compare(local: &str, remote: Option<&str>, pin: Option<&str>) -> (String, bool) {
    let Some((new, old)) = remote.and_then(numeric).zip(numeric(local)) else {
        return ("检查失败".into(), false);
    };
    match new.cmp(&old) {
        Ordering::Equal => ("已是最新".into(), false),
        Ordering::Less => ("本机版本较新".into(), false),
        Ordering::Greater if pin.is_some_and(|v| numeric(v).is_none_or(|limit| new > limit)) => {
            (format!("已锁定 · 上游 {}", remote.unwrap()), false)
        }
        Ordering::Greater => (format!("→ {}", remote.unwrap()), true),
    }
}
fn inspect(name: &'static str, path: PathBuf, cfg: &Value, online: bool) -> Row {
    let settings = &cfg["tools"][name];
    let custom = cfg["custom"]
        .as_array()
        .is_some_and(|arr| arr.iter().any(|t| t["name"] == name));
    let pin = settings["pin"].as_str().filter(|s| !s.is_empty());
    let mut row = Row {
        name,
        path,
        local: String::new(),
        policy: String::new(),
        status: String::new(),
        update: false,
        latest: None,
        active: None,
        pin: pin.map(str::to_owned),
    };
    if settings["ignore"] == true || custom {
        row.status = if custom {
            "自定义配置 · 跳过"
        } else {
            "旧配置已忽略"
        }
        .into();
        return row;
    }
    if name == "cursor-agent"
        && find("grok")
            .and_then(|p| p.canonicalize().ok())
            .is_some_and(|g| row.path.canonicalize().ok() == Some(g))
    {
        row.status = "与 Grok 共用程序".into();
        return row;
    }
    {
        row.policy = match settings["policy"]
            .as_str()
            .or(cfg["default_policy"].as_str())
            .unwrap_or("auto")
        {
            "notify" => "仅通知",
            "manual" => "手动",
            "auto" => "自动",
            _ => "未知",
        }
        .into();
    }
    if let Some(pin) = pin {
        row.policy.push_str(&format!(
            " · 锁定 {}",
            if numeric(pin).is_some() {
                pin
            } else {
                "未知"
            }
        ))
    }
    let arg = if name == "gemini-api" {
        "version"
    } else {
        "--version"
    };
    let Some(v) = crate::data::version_output(Command::new(&row.path).arg(arg))
        .and_then(|b| installed(&String::from_utf8_lossy(&b)))
    else {
        row.status = "版本未知".into();
        return row;
    };
    row.local = v;
    if name == "ego-browser" {
        let real = row.path.canonicalize().ok();
        let app = [
            PathBuf::from("/Applications/ego lite.app"),
            home().join("Applications/ego lite.app"),
        ]
        .into_iter()
        .find(|app| real.as_ref().is_some_and(|p| p.starts_with(app)));
        let disk = app
            .and_then(|app| {
                capture(
                    Command::new("/usr/bin/plutil")
                        .args(["-extract", "CFBundleShortVersionString", "raw"])
                        .arg(app.join("Contents/Info.plist")),
                    5,
                )
            })
            .and_then(|b| installed(&String::from_utf8_lossy(&b)));
        if let Some(disk) = disk {
            if disk != row.local {
                row.active = Some(std::mem::replace(&mut row.local, disk));
            }
        } else {
            row.status = "未确认安装路径".into();
            return row;
        }
    }
    if name == "agy" && numeric(&row.local).is_none_or(|v| v.len() != 3) {
        row.status = "版本未知".into()
    } else if (name == "kimi"
        && (row.local.starts_with("2.") || row.path == home().join(".kimi-code/bin/kimi")))
        || name == "cursor-agent"
        || (name == "opencode" && !row.local.starts_with("1."))
    {
        row.status = "仅本机版本".into()
    } else if online {
        row.latest = latest(name, &row.path);
        (row.status, row.update) = compare(&row.local, row.latest.as_deref(), pin);
    } else {
        row.status = "未联网检查".into()
    }
    row
}
pub fn check(online: bool) -> Manager {
    if crate::releases::has_pending() && crate::jobs::lock().is_none() {
        return Manager {
            error: Some("安装进行中或待恢复，请稍后再试"),
            ..Default::default()
        };
    }
    let path = home().join("Library/Application Support/CLIManager/config.json");
    let cfg = match path.try_exists() {
        Ok(false) => Some(Value::Null),
        Ok(true) => read(&path).filter(|v| v.is_object()),
        Err(_) => None,
    };
    let Some(cfg) = cfg else {
        return Manager {
            error: Some("无法读取 CLI Manager 配置，已暂停检查"),
            ..Default::default()
        };
    };
    let mut rows: Vec<_> = TOOLS
        .iter()
        .filter_map(|&(name, _)| Some(inspect(name, find(name)?, &cfg, online)))
        .collect();
    rows.sort_by_key(|r| !r.update);
    Manager {
        rows,
        online,
        checked: now(),
        ..Default::default()
    }
}
pub fn newer(version: &str, old: &str) -> bool {
    numeric(version)
        .zip(numeric(old))
        .is_some_and(|(a, b)| a > b)
}
pub fn allowed(name: &str, daily: bool) -> bool {
    let p = home().join("Library/Application Support/CLIManager/config.json");
    if matches!(p.try_exists(), Ok(false)) {
        return true;
    }
    let Some(cfg) = read(&p).filter(Value::is_object) else {
        return false;
    };
    let s = &cfg["tools"][name];
    if !(cfg["tools"].is_null() || cfg["tools"].is_object())
        || !(cfg["custom"].is_null() || cfg["custom"].is_array())
        || !(s.is_null() || s.is_object())
        || !(s["ignore"].is_null() || s["ignore"].is_boolean())
        || !(s["policy"].is_null() || s["policy"].is_string())
        || !(cfg["default_policy"].is_null() || cfg["default_policy"].is_string())
    {
        return false;
    }
    let policy = s["policy"]
        .as_str()
        .or(cfg["default_policy"].as_str())
        .unwrap_or("auto");
    (!daily || policy == "auto")
        && s["ignore"] != true
        && s["pin"].is_null()
        && !cfg["custom"]
            .as_array()
            .is_some_and(|a| a.iter().any(|t| t["name"] == name))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stderr_version_only_on_success() {
        let output = |script: &str| {
            crate::data::version_output(Command::new("/bin/sh").args(["-c", script]))
        };
        let bytes = output("echo 'ego-browser 0.6.5.39' >&2").unwrap();
        assert_eq!(
            installed(&String::from_utf8_lossy(&bytes)).unwrap(),
            "0.6.5.39"
        );
        assert!(output("echo 'ego-browser 0.6.5.39' >&2; exit 1").is_none());
        assert_eq!(output("echo 1.2.3; echo 4.5.6 >&2").unwrap(), b"1.2.3\n");
    }
    #[test]
    fn agy_manifest() {
        use serde_json::json;
        assert_eq!(
            agy_version(&json!({"version":"v1.6.4","url":"ignored"})).as_deref(),
            Some("1.6.4")
        );
        for v in [
            "1.6",
            "1.6.4.1",
            "vv1.6.4",
            "1.6.4-beta",
            "1..4",
            "1.6.4;cmd",
        ] {
            assert_eq!(agy_version(&json!({"version":v})), None);
        }
    }
    #[test]
    fn versions() {
        assert_eq!(
            installed("grok 2.0.25 (123, public 1.0.116)").unwrap(),
            "2.0.25"
        );
        assert_eq!(
            installed("ego-browser 0.6.5.39\nchromium 158.0.1").unwrap(),
            "0.6.5.39"
        );
        assert_eq!(installed("tool 2.0.3-beta"), None);
    }
    #[test]
    fn update_states() {
        assert!(compare("1.9.0", Some("1.10.0"), None).1);
        assert!(!compare("1.9.0", Some("1.10.0"), Some("1.9.1")).1);
        assert!(!compare("1.9.0", None, None).1);
        assert_eq!(compare("1.9.0", Some("1.9.0"), None).0, "已是最新");
        assert_eq!(compare("2.9.0", Some("1.9.0"), None).0, "本机版本较新");
    }
    #[test]
    fn ignored_skips_probe() {
        let row = inspect(
            "grok",
            "/nonexistent".into(),
            &serde_json::json!({"tools":{"grok":{"ignore":true}}}),
            true,
        );
        assert_eq!(row.status, "旧配置已忽略");
    }
}
