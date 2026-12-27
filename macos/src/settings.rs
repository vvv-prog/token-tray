//! Compatible local settings for the original macOS clim utility.
use crate::{
    data::{find, home, version_output},
    TOOLS,
};
use serde_json::{json, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
    process::Command,
};

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.to_owned())
}
// Explicit unlock releases the flock even if another thread is spawning a
// subprocess that temporarily shares this open file description until exec.
pub(crate) struct Guard(File);
impl Drop for Guard {
    fn drop(&mut self) {
        unsafe {
            libc::flock(self.0.as_raw_fd(), libc::LOCK_UN);
        }
    }
}
pub(crate) fn lock(path: &Path) -> io::Result<Guard> {
    let f = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    // Match the Python manager's flock protocol; do not hang if it is busy.
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "CLI Manager is busy. Retry later.",
        ));
    }
    Ok(Guard(f))
}
fn valid_policy(s: &Value) -> bool {
    matches!(s.as_str(), Some("auto" | "notify" | "manual"))
}
fn validate(cfg: &Value) -> io::Result<()> {
    if !cfg.is_object()
        || cfg.get("default_policy").is_some_and(|v| !valid_policy(v))
        || cfg.get("hide_uninstalled").is_some_and(|v| !v.is_boolean())
        || cfg.get("tools").is_some_and(|v| !v.is_object())
        || cfg.get("custom").is_some_and(|v| !v.is_array())
    {
        return Err(invalid(crate::lang::pair(
            "CLI 管理设置无效",
            "invalid CLI Manager settings",
        )));
    }
    for v in cfg["tools"]
        .as_object()
        .into_iter()
        .flat_map(|t| t.values())
    {
        if !v.is_object()
            || v.get("policy").is_some_and(|p| !valid_policy(p))
            || v.get("pin").is_some_and(|p| !p.is_string())
            || v.get("ignore").is_some_and(|p| !p.is_boolean())
        {
            return Err(invalid(crate::lang::pair(
                "工具设置无效",
                "invalid tool settings",
            )));
        }
    }
    let mut seen = std::collections::HashSet::new();
    for entry in cfg["custom"].as_array().into_iter().flatten() {
        let name = entry["name"]
            .as_str()
            .ok_or_else(|| invalid(crate::lang::pair("自定义工具无效", "invalid custom tool")))?;
        if name.is_empty()
            || name.chars().any(char::is_control)
            || !seen.insert(name)
            || ["version", "update"].iter().any(|key| {
                entry[*key]
                    .as_array()
                    .is_none_or(|a| a.is_empty() || !a.iter().all(Value::is_string))
            })
        {
            return Err(invalid(crate::lang::pair(
                "自定义工具定义无效",
                "invalid custom tool definition",
            )));
        }
    }
    Ok(())
}
fn load(path: &Path) -> io::Result<Value> {
    let cfg = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(e),
        Ok(m) if m.is_file() && m.len() <= 1048576 => serde_json::from_reader(File::open(path)?)?,
        _ => {
            return Err(invalid(crate::lang::pair(
                "CLI 管理配置文件异常",
                "unexpected CLI Manager config file",
            )))
        }
    };
    validate(&cfg)?;
    Ok(cfg)
}
fn save(path: &Path, cfg: &Value) -> io::Result<()> {
    validate(cfg)?;
    let mut bytes = serde_json::to_vec_pretty(cfg)?;
    bytes.push(b'\n');
    if bytes.len() > 1048576 {
        return Err(invalid(crate::lang::pair(
            "CLI 管理配置文件过大",
            "CLI Manager config too large",
        )));
    }
    let tmp = path.with_file_name(format!(".config.{}.tmp", std::process::id()));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| {
        f.write_all(&bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
fn parts(s: &str) -> Option<Vec<u64>> {
    let p = s
        .split('.')
        .map(|n| {
            if n.bytes().all(|b| b.is_ascii_digit()) {
                n.parse().ok()
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>()?;
    (2..=4).contains(&p.len()).then_some(p)
}
fn local_version(name: &str) -> Option<String> {
    if !TOOLS.iter().any(|t| t.0 == name) {
        return None;
    }
    let bytes = version_output(Command::new(find(name)?).arg(if name == "gemini-api" {
        "version"
    } else {
        "--version"
    }))?;
    String::from_utf8_lossy(&bytes)
        .lines()
        .next()?
        .split_whitespace()
        .map(|w| w.trim_start_matches('v'))
        .find(|v| parts(v).is_some())
        .map(String::from)
}
// Only regular, executable version files under the canonical Claude store qualify.
// lsof exit 1 with no diagnostics denotes no matching open file; fail closed otherwise.
fn prune_store(dir: &Path, exe: &Path) -> io::Result<()> {
    let active = exe.canonicalize()?;
    if dir.canonicalize()? != dir || active.parent() != Some(dir) || !active.is_file() {
        println!(
            "{}",
            crate::lang::pair(
                "非托管 Claude 安装，已跳过清理",
                "Unmanaged Claude installation. Prune skipped."
            )
        );
        return Ok(());
    }
    let Some(current) = active.file_name().and_then(|v| v.to_str()).and_then(parts) else {
        return Ok(());
    };
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let Some(version) = path.file_name().and_then(|v| v.to_str()).and_then(parts) else {
            continue;
        };
        let m = path.symlink_metadata()?;
        if version >= current || !m.is_file() || m.mode() & 0o111 == 0 || m.nlink() != 1 {
            continue;
        }
        let Ok(out) = Command::new("/usr/sbin/lsof")
            .args(["-nP", "-t", "--"])
            .arg(&path)
            .output()
        else {
            continue;
        };
        if out.status.code() != Some(1) || !out.stdout.is_empty() || !out.stderr.is_empty() {
            continue;
        }
        let again = path.symlink_metadata()?;
        if exe.canonicalize()? != active
            || !again.is_file()
            || again.ino() != m.ino()
            || again.dev() != m.dev()
        {
            continue;
        }
        fs::remove_file(&path)?;
        println!(
            "{} {}",
            crate::lang::pair("已移除旧版 Claude", "Removed old Claude version"),
            path.display()
        );
    }
    Ok(())
}
fn run(dir: &Path, args: &[String]) -> io::Result<()> {
    let cmd = args[0].as_str();
    let file = dir.join("config.json");
    let _guard = if cmd == "config" {
        None
    } else {
        fs::create_dir_all(dir)?;
        Some(lock(&dir.join(if cmd == "prune" {
            "clim.lock"
        } else {
            "config.json.lock"
        }))?)
    };
    let mut cfg = load(&file)?;
    let custom = |name: &str| {
        cfg["custom"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|e| e["name"] == name)
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["config"] => {
            println!(
                "{}: {}",
                crate::lang::pair("配置文件", "Config file"),
                file.display()
            );
            println!(
                "hide_uninstalled: {}",
                if cfg["hide_uninstalled"].as_bool().unwrap_or(true) {
                    "on"
                } else {
                    "off"
                }
            );
            let mut names = TOOLS.iter().map(|t| t.0).collect::<Vec<_>>();
            for e in cfg["custom"].as_array().into_iter().flatten() {
                if let Some(n) = e["name"].as_str() {
                    if !names.contains(&n) {
                        names.push(n)
                    }
                }
            }
            for n in names {
                let s = &cfg["tools"][n];
                let policy = s["policy"]
                    .as_str()
                    .or(cfg["default_policy"].as_str())
                    .unwrap_or("auto");
                let mut flags = Vec::new();
                if let Some(v) = s["pin"].as_str() {
                    flags.push(format!("{} {v}", crate::lang::pair("锁定", "Pinned")))
                }
                if s["ignore"] == true {
                    flags.push(crate::lang::pair("已忽略", "Ignored by policy").into())
                }
                if custom(n) {
                    flags.push(crate::lang::pair("自定义", "Custom").into())
                }
                println!("  {n:<14} policy={policy:<7} {}", flags.join(", "));
            }
            return Ok(());
        }
        ["prune"] => {
            if cfg["tools"]["claude"]["ignore"] == true
                || custom("claude")
                || cfg["tools"]["claude"]["pin"].is_string()
            {
                return Ok(());
            }
            let store = home().join(".local/share/claude/versions");
            if let Some(exe) = find("claude").filter(|_| store.is_dir()) {
                prune_store(&store, &exe)?
            }
            return Ok(());
        }
        ["hide-uninstalled", v] => {
            cfg["hide_uninstalled"] = json!(match v.to_ascii_lowercase().as_str() {
                "on" | "true" | "1" => true,
                "off" | "false" | "0" => false,
                _ =>
                    return Err(invalid(&format!(
                        "{}: clim hide-uninstalled on|off",
                        crate::lang::pair("用法", "Usage")
                    ))),
            })
        }
        [_, name, ..] => {
            if !TOOLS.iter().any(|t| t.0 == *name) && !custom(name) {
                return Err(invalid(crate::lang::pair("未知工具", "unknown tool")));
            }
            let (key,value)=match args.as_slice(){
                ["policy",_,v] if valid_policy(&json!(v))=>("policy",Some(json!(v))),
                ["pin",_,v] if parts(v).is_some()=>("pin",Some(json!(v))),
                ["pin",_] if !custom(name)=>("pin",Some(json!(local_version(name).ok_or_else(||invalid(crate::lang::pair("无法读取版本，请指定版本", "cannot read version; supply an explicit version")))?))),
                ["unpin",_]=>("pin",None),
                ["ignore",_]=>("ignore",Some(json!(true))),
                ["unignore",_]=>("ignore",None),
                _=>return Err(invalid(&format!("{}: policy NAME auto|notify|manual, pin NAME [VERSION], unpin/ignore/unignore NAME", crate::lang::pair("用法", "Usage"))))
            };
            if let Some(value) = value {
                cfg["tools"][*name][key] = value
            } else if let Some(s) = cfg["tools"][*name].as_object_mut() {
                s.remove(key);
                if s.is_empty() {
                    cfg["tools"].as_object_mut().unwrap().remove(*name);
                }
            } else {
                return Ok(());
            }
        }
        _ => {
            return Err(invalid(crate::lang::pair(
                "设置命令无效",
                "invalid settings command",
            )))
        }
    }
    save(&file, &cfg)
}
pub fn command(args: &[String]) -> Option<i32> {
    if !matches!(
        args.first()?.as_str(),
        "config"
            | "policy"
            | "pin"
            | "unpin"
            | "ignore"
            | "unignore"
            | "hide-uninstalled"
            | "prune"
    ) {
        return None;
    }
    Some(
        match run(&home().join("Library/Application Support/CLIManager"), args) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("clim: {}", e);
                match e.kind() {
                    io::ErrorKind::InvalidInput => 2,
                    io::ErrorKind::WouldBlock => 3,
                    _ => 1,
                }
            }
        },
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    fn isolated(tag: &str, f: impl FnOnce(&Path)) {
        let temp = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("tt-settings-{tag}-{}", std::process::id()));
        fs::create_dir(&temp).unwrap();
        f(&temp);
        fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn writes_atomic_and_preserves_unknown() {
        isolated("config", |d| {
            let file = d.join("config.json");
            fs::write(
                &file,
                r#"{"tools":{"gemini-api":{"policy":"notify"}},"extra":{"x":4}}"#,
            )
            .unwrap();
            let exec = |line: &str| {
                run(
                    d,
                    &line
                        .split_whitespace()
                        .map(String::from)
                        .collect::<Vec<_>>(),
                )
            };
            for line in [
                "policy agy manual",
                "pin grok 2.1.0",
                "ignore claude",
                "hide-uninstalled off",
            ] {
                exec(line).unwrap()
            }
            let saved = load(&file).unwrap();
            assert_eq!(saved["extra"]["x"], 4);
            assert_eq!(saved["tools"]["gemini-api"]["policy"], "notify");
            assert_eq!(saved["tools"]["agy"]["policy"], "manual");
            assert_eq!(saved["tools"]["grok"]["pin"], "2.1.0");
            assert_eq!(saved["hide_uninstalled"], false);
            assert_eq!(file.metadata().unwrap().mode() & 0o777, 0o600);
            assert!(exec("policy grok wrong").is_err());
            assert!(exec("pin grok invalid").is_err());
            let guard = lock(&d.join("config.json.lock")).unwrap();
            assert!(exec("unpin grok").is_err());
            let inherited = guard.0.try_clone().unwrap();
            drop(guard);
            assert_eq!(load(&file).unwrap(), saved);
            exec("unpin grok").unwrap();
            drop(inherited);
            exec("unignore claude").unwrap();
            assert!(load(&file).unwrap()["tools"]["grok"].is_null());
            fs::write(&file, b"{broken").unwrap();
            assert!(exec("ignore grok").is_err());
            assert_eq!(fs::read(&file).unwrap(), b"{broken");
        })
    }
    #[test]
    fn prune_preserves_running_and_unknown() {
        isolated("prune", |d| {
            use std::os::unix::fs::{symlink, PermissionsExt};
            for n in ["1.0.0", "1.0.1", "2.0.0", "3.0.0", "unknown"] {
                fs::write(d.join(n), b"dummy").unwrap();
                fs::set_permissions(d.join(n), fs::Permissions::from_mode(0o700)).unwrap()
            }
            symlink(d.join("2.0.0"), d.join("active")).unwrap();
            symlink(d.join("unknown"), d.join("1.0.2")).unwrap();
            fs::create_dir(d.join("1.0.3")).unwrap();
            let _opened = File::open(d.join("1.0.1")).unwrap();
            prune_store(d, &d.join("active")).unwrap();
            assert!(!d.join("1.0.0").exists());
            for name in [
                "active", "1.0.1", "1.0.2", "1.0.3", "2.0.0", "3.0.0", "unknown",
            ] {
                assert!(d.join(name).exists())
            }
        })
    }
}
