use super::https_get;
use super::models::{DetectedTool, ToolDefinition};
use super::registry::{load_all_tools, managed_package};
use semver::Version;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_READ, REG_EXPAND_SZ, REG_SZ,
};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct CmdOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a command hidden (no console flash) with a strict timeout and separate stdout/stderr.
pub fn run_hidden_command_timeout(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Option<CmdOutput> {
    let path = if Path::new(program).is_absolute() {
        PathBuf::from(program)
    } else {
        find_binary_in_path(program)?
    };
    // Resolve the binary first and pass only individual, bounded arguments.
    if !path.is_absolute()
        || path
            .to_string_lossy()
            .contains(['%', '!', '&', '|', '^', '<', '>'])
        || args.iter().any(|a| {
            if matches!(*a, "@minimax-ai:registry" | "@deepseek-ai:registry") {
                return false;
            }
            a.is_empty()
                || !a
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.@/=".contains(&b))
        })
    {
        return None;
    }
    let mut cmd = Command::new(&path);
    cmd.args(args);
    // Do not pass provider keys into version probes or package lifecycle scripts.
    for key in [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "OPENAI_API_KEY",
        "GLM_API_KEY",
        "ZHIPUAI_API_KEY",
        "ZAI_API_KEY",
        "DEEPSEEK_API_KEY",
        "MINIMAX_API_KEY",
        "MINIMAX_PLAN_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "ANTHROPIC_API_KEY",
    ] {
        cmd.env_remove(key);
    }
    run_with_timeout(cmd, timeout)
}

pub(crate) fn run_with_timeout(cmd: Command, timeout: Duration) -> Option<CmdOutput> {
    run_bounded(cmd, timeout, 4 * 1024 * 1024)
}
pub(crate) fn run_bounded(mut cmd: Command, timeout: Duration, limit: u64) -> Option<CmdOutput> {
    cmd.creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().ok()?;
    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();

    let out_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = out_pipe {
            let _ = p.take(limit + 1).read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });
    let err_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = err_pipe {
            let _ = p.take(limit + 1).read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => break None,
        }
    };

    let st = status?;
    while !out_handle.is_finished() || !err_handle.is_finished() {
        if start.elapsed() >= timeout {
            return None;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();

    if stdout.len() as u64 > limit || stderr.len() as u64 > limit {
        return None;
    }
    Some(CmdOutput {
        code: st.code().unwrap_or(1),
        stdout,
        stderr,
    })
}

/// Runs a short probe command (default 10s timeout).
pub fn run_hidden_command(program: &str, args: &[&str]) -> Option<CmdOutput> {
    run_hidden_command_timeout(program, args, Duration::from_secs(10))
}

fn read_reg_string(root: HKEY, subkey: &str, value_name: &str) -> Option<String> {
    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val_w: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut hkey = ptr::null_mut();
        if RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut reg_type: u32 = 0;
        let mut byte_len: u32 = 0;
        let query_len = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            ptr::null_mut(),
            &mut reg_type,
            ptr::null_mut(),
            &mut byte_len,
        );
        if query_len != 0 || byte_len == 0 || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ) {
            RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
        let rc = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            ptr::null_mut(),
            &mut reg_type,
            buf.as_mut_ptr() as *mut u8,
            &mut byte_len,
        );
        RegCloseKey(hkey);
        if rc != 0 {
            return None;
        }
        while buf.last() == Some(&0) {
            buf.pop();
        }
        Some(String::from_utf16_lossy(&buf))
    }
}

#[cfg(test)]
thread_local! {
    // Isolate command tests from both the real PATH and the registry.
    pub(super) static MOCK_PREFIX: std::cell::RefCell<Option<PathBuf>> = const {std::cell::RefCell::new(None)};
}

/// Collects PATH directories from both the current process environment and fresh Windows Registry
/// (User + Machine) so a long-running tray process sees newly installed/reinstalled CLIs.
fn collect_search_path_dirs() -> Vec<PathBuf> {
    #[cfg(test)]
    if let Some(root) = MOCK_PREFIX.with_borrow(Clone::clone) {
        return vec![root];
    }
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();
    let mut push_dir = |p: PathBuf| {
        let key = p
            .to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_ascii_lowercase();
        if p.is_absolute() && seen.insert(key) {
            dirs.push(p);
        }
    };

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            push_dir(dir);
        }
    }
    for (root, subkey) in [
        (HKEY_CURRENT_USER, r"Environment"),
        (
            HKEY_LOCAL_MACHINE,
            r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
        ),
    ] {
        if let Some(raw) = read_reg_string(root, subkey, "Path") {
            for part in raw.split(';') {
                let trimmed = part.trim().trim_matches('"');
                if !trimmed.is_empty() {
                    push_dir(expand_win_path(trimmed));
                }
            }
        }
    }
    dirs
}

/// Pure-Rust PATH binary lookup (spawns ZERO child processes!).
/// Prefer native executables, then cmd and bat wrappers.
pub fn find_binary_in_path(binary: &str) -> Option<PathBuf> {
    find_matching_binary(binary, |_| true)
}
fn find_matching_binary(binary: &str, accept: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let exts = [".exe", ".cmd", ".bat"];
    let mut best: Option<(usize, PathBuf)> = None;

    for dir in collect_search_path_dirs() {
        if !dir.is_absolute() || !dir.is_dir() {
            continue;
        }
        for (rank, ext) in exts.iter().enumerate() {
            if let Some((best_rank, _)) = &best {
                if rank >= *best_rank {
                    continue;
                }
            }
            let candidate = dir.join(format!("{binary}{ext}"));
            if candidate.is_file() && accept(&candidate) {
                best = Some((rank, candidate));
                if rank == 0 {
                    return best.map(|(_, p)| p);
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

// Desktop installers and the CLI do not share a release channel.
fn desktop_zcode(path: &Path) -> bool {
    path.parent().is_some_and(|dir| {
        dir.join("resources/app.asar").is_file()
            || dir.join("resources/app").is_dir()
            || dir.join("Uninstall ZCode.exe").is_file()
            || dir.join("Update.exe").is_file()
            || std::fs::read_dir(dir).is_ok_and(|entries| {
                entries.flatten().any(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .starts_with("app-")
                        && e.path().join("resources/app.asar").is_file()
                })
            })
    })
}

// Desktop Codex ships a private executable on its child processes' PATH.
fn desktop_codex(path: &Path) -> bool {
    let p = path
        .to_string_lossy()
        .to_ascii_lowercase()
        .replace(char::from(92), "/");
    p.contains("/windowsapps/openai.codex_")
        || p.ends_with("/app/resources/codex.exe")
        || p.ends_with("/codex/resources/codex.exe")
}
fn npm_prefix() -> Option<PathBuf> {
    let out = run_hidden_command("npm", &["prefix", "-g"])?;
    let path = PathBuf::from(out.stdout.trim());
    (out.code == 0 && path.is_absolute()).then_some(path)
}

fn small_regular_file(path: &Path, limit: u64) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() <= limit)
}

fn safe_entry(s: &str) -> bool {
    s.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    })
}

// Require the shim, package name and entry point to agree in the same global prefix.
fn npm_shim(def: &ToolDefinition, prefix: &Path) -> Option<(String, PathBuf)> {
    let package = def.packages.npm.as_deref()?;
    for bin in &def.binaries {
        let shim = prefix.join(format!("{bin}.cmd"));
        if managed_package(def) && (!prefix.is_absolute() || !small_regular_file(&shim, 64 * 1024))
        {
            continue;
        }
        let Ok(script) = std::fs::read_to_string(&shim) else {
            continue;
        };
        let script = script.replace('\\', "/").to_ascii_lowercase();
        let names = if !def.custom && def.id == "opencode" {
            vec!["@opencode/cli", "opencode-ai"]
        } else {
            vec![package]
        };
        for name in names {
            let base = format!("node_modules/{name}");
            if !script.contains(&format!("{base}/").to_ascii_lowercase()) {
                continue;
            }
            let dir = prefix.join(&base);
            if managed_package(def)
                && (!small_regular_file(&dir.join("package.json"), 1024 * 1024)
                    || !dir
                        .canonicalize()
                        .ok()
                        .zip(prefix.canonicalize().ok())
                        .is_some_and(|(path, root)| path.starts_with(root.join("node_modules"))))
            {
                continue;
            }
            let Some(pkg) = std::fs::read(dir.join("package.json"))
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            else {
                continue;
            };
            let Some(entry) = pkg["bin"][bin].as_str().or_else(|| pkg["bin"].as_str()) else {
                continue;
            };
            let entry = entry.trim_start_matches("./");
            if managed_package(def)
                && (!safe_entry(entry)
                    || pkg["bin"][bin].as_str().is_none()
                    || pkg["version"]
                        .as_str()
                        .and_then(|v| Version::parse(v).ok())
                        .is_none()
                    || !dir
                        .join(entry)
                        .canonicalize()
                        .ok()
                        .zip(dir.canonicalize().ok())
                        .is_some_and(|(path, root)| path.starts_with(root))
                    || !script
                        .lines()
                        .filter(|line| {
                            let line = line.trim_start().trim_start_matches('@');
                            !line.starts_with("rem ")
                                && !line.starts_with("::")
                                && !line.starts_with("echo ")
                        })
                        .flat_map(|line| line.split(['"', ' ', '\t', '\r', '\n']))
                        .any(|word| {
                            let tail = format!("{base}/{entry}").to_ascii_lowercase();
                            word == tail
                                || word.strip_suffix(&tail).is_some_and(|p| {
                                    matches!(p, "%dp0%/" | "%~dp0/" | "%~dp0" | "%dp0%")
                                })
                        }))
            {
                continue;
            }
            if pkg["name"] == name
                && dir.join(entry).is_file()
                && script.contains(&format!("{base}/{entry}").to_ascii_lowercase())
            {
                return Some((name.into(), shim));
            }
        }
    }
    None
}

pub fn locate_tool_binary(def: &ToolDefinition) -> Option<(String, PathBuf)> {
    let prefix = def.packages.npm.as_ref().and_then(|_| npm_prefix());
    locate_with_prefix(def, prefix.as_deref())
}
fn locate_with_prefix(def: &ToolDefinition, prefix: Option<&Path>) -> Option<(String, PathBuf)> {
    if let Some(found) = prefix.and_then(|dir| npm_shim(def, dir)) {
        return Some(found);
    }
    if managed_package(def) {
        // Private npm prefixes (e.g. the mcode installer) are read-only.
        let bin = &def.binaries[0];
        let path = find_matching_binary(bin, |p| {
            p.parent()
                .and_then(|dir| npm_shim(def, dir))
                .is_some_and(|(_, shim)| shim == p)
        })
        .or_else(|| {
            (bin == "mcode")
                .then(|| npm_shim(def, &expand_win_path("~/.minimax-code")))
                .flatten()
                .map(|x| x.1)
        })?;
        return Some((bin.clone(), path));
    }
    if !def.custom && def.id == "zcode" {
        return ["zcode", "zcode-windows-x64", "zcode-windows-arm64"]
            .into_iter()
            .find_map(|bin| {
                find_matching_binary(bin, |p| zcode_launcher(p)).map(|p| (bin.into(), p))
            });
    }
    if !def.custom && def.id == "codex" {
        return find_matching_binary("codex", |p| !desktop_codex(p)).map(|p| ("codex".into(), p));
    }
    for bin in &def.binaries {
        if let Some(p) = find_matching_binary(bin, |p| {
            let path = p
                .to_string_lossy()
                .to_ascii_lowercase()
                .replace(char::from(92), "/");
            def.custom
                || !(path.contains("/app/resources/")
                    || path.contains("/.vscode/extensions/")
                    || path.contains("/.cursor/extensions/"))
        }) {
            return Some((bin.clone(), p));
        }
    }
    for tpl in &def.extra_win_paths {
        let p = expand_win_path(tpl);
        if p.is_absolute()
            && p.is_file()
            && p.extension().is_some_and(|e| {
                ["exe", "cmd", "bat"]
                    .iter()
                    .any(|ext| e.eq_ignore_ascii_case(ext))
            })
        {
            let bin_name = def
                .binaries
                .first()
                .cloned()
                .unwrap_or_else(|| def.id.clone());
            return Some((bin_name, p));
        }
    }
    None
}

pub fn expand_win_path(template: &str) -> PathBuf {
    let mut s = template.to_string();
    if let Some(rest) = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        if let Ok(home) = std::env::var("USERPROFILE") {
            s = format!("{home}\\{rest}");
        }
    }
    for _ in 0..12 {
        let Some(start) = s.find('%') else { break };
        if let Some(end_rel) = s[start + 1..].find('%') {
            let end = start + 1 + end_rel;
            let key = &s[start + 1..end];
            if let Ok(val) = std::env::var(key) {
                s.replace_range(start..=end, &val);
                continue;
            }
        }
        break;
    }
    PathBuf::from(s)
}

/// Extracts a semver-like version string (e.g. "0.172.0", "2.1.332", "2026.11.22-e9042b2").
pub fn parse_version_string(output: &str) -> Option<String> {
    for token in output.split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == ',') {
        let t = token
            .trim_start_matches('v')
            .trim_matches(|c: char| c == ';' || c == ':');
        let mut parts = t.split('.');
        let major = parts.next();
        let minor = parts.next();
        let patch = parts.next();
        if let (Some(maj), Some(min), Some(pat)) = (major, minor, patch) {
            let pat_digits = pat.split(['-', '+']).next().unwrap_or("");
            if !maj.is_empty()
                && !min.is_empty()
                && !pat_digits.is_empty()
                && maj.chars().all(|c| c.is_ascii_digit())
                && min.chars().all(|c| c.is_ascii_digit())
                && pat_digits.chars().all(|c| c.is_ascii_digit())
            {
                return Some(t.to_string());
            }
        }
    }
    None
}

fn parse_numeric_semver(v: &str) -> Option<(u64, u64, u64)> {
    let clean = v.trim().trim_start_matches('v');
    let mut it = clean.split('.');
    let a = it.next()?.parse::<u64>().ok()?;
    let b = it.next()?.parse::<u64>().ok()?;
    let c_raw = it
        .next()
        .unwrap_or("0")
        .split(['-', '+'])
        .next()
        .unwrap_or("0");
    let c = c_raw.parse::<u64>().ok()?;
    Some((a, b, c))
}

pub fn compare_versions(current: Option<&str>, latest: Option<&str>) -> &'static str {
    match (current, latest) {
        (Some(c), Some(l)) => match (parse_numeric_semver(c), parse_numeric_semver(l)) {
            (Some(cv), Some(lv)) => {
                if cv < lv {
                    "outdated"
                } else {
                    "up-to-date"
                }
            }
            _ => {
                if c.trim() == l.trim() {
                    "up-to-date"
                } else {
                    "unknown"
                }
            }
        },
        _ => "unknown",
    }
}

pub(super) fn tool_versions(
    def: &ToolDefinition,
    current: Option<&str>,
    latest: Option<&str>,
) -> &'static str {
    if !managed_package(def) {
        return compare_versions(current, latest);
    }
    let parse = |s: &str| Version::parse(s).ok();
    match (current.and_then(parse), latest.and_then(parse)) {
        (Some(a), Some(b)) if a.cmp_precedence(&b).is_lt() => "outdated",
        (Some(_), Some(_)) => "up-to-date",
        _ => "unknown",
    }
}

fn scan_npm_global() -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(out) = run_hidden_command("npm", &["list", "-g", "--depth=0", "--json"]) {
        // Parse stdout ONLY so npm warnings on stderr never break JSON parsing
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&out.stdout) {
            if let Some(deps) = val.get("dependencies").and_then(|d| d.as_object()) {
                for (k, v) in deps {
                    let ver = v
                        .get("version")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    map.insert(k.to_ascii_lowercase(), ver);
                }
            }
        }
    }
    map
}

pub(super) fn python_source(path: &Path, pkg: &str) -> Option<&'static str> {
    let target = path.canonicalize().ok()?;
    for (manager, args, bin_args) in [
        ("uv", &["tool", "dir"][..], &["tool", "dir", "--bin"][..]),
        (
            "pipx",
            &["environment", "--value", "PIPX_LOCAL_VENVS"][..],
            &["environment", "--value", "PIPX_BIN_DIR"][..],
        ),
    ] {
        let Some(out) = run_hidden_command(manager, args) else {
            continue;
        };
        let root = Path::new(out.stdout.trim());
        if out.code != 0 || !root.is_absolute() {
            continue;
        }
        let Ok(env) = root.join(pkg).canonicalize() else {
            continue;
        };
        if target.starts_with(&env) {
            return Some(manager);
        }
        // Windows launchers may be copied rather than symlinked.
        let launcher = env.join("Scripts").join(path.file_name()?);
        if !launcher.is_file() {
            continue;
        }
        let Some(bin) = run_hidden_command(manager, bin_args) else {
            continue;
        };
        let bin_dir = Path::new(bin.stdout.trim());
        if bin.code != 0
            || !bin_dir.is_absolute()
            || bin_dir.canonicalize().ok().as_deref() != target.parent()
        {
            continue;
        }
        if std::fs::metadata(&launcher).is_ok_and(|m| {
            m.len() < 4 * 1024 * 1024
                && m.len() == std::fs::metadata(&target).map_or(0, |x| x.len())
        }) && std::fs::read(&launcher).ok()? == std::fs::read(&target).ok()?
        {
            return Some(manager);
        }
    }
    let pip = find_binary_in_path("pip")?.canonicalize().ok()?;
    if target.parent() != pip.parent() {
        return None;
    }
    let info = run_hidden_command("pip", &["show", "-f", pkg])?;
    let file = target.file_name()?.to_str()?;
    (info.code == 0
        && info.stdout.lines().any(|l| {
            l.trim()
                .rsplit(['/', '\\'])
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case(file))
        }))
    .then_some("pip")
}
fn scan_pip_list() -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(out) = run_hidden_command("pip", &["list", "--format=json"]) {
        if out.code == 0 {
            // Parse stdout ONLY so pip [notice] lines on stderr never break JSON parsing
            if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(&out.stdout) {
                for item in arr {
                    if let (Some(n), Some(v)) = (
                        item.get("name").and_then(|x| x.as_str()),
                        item.get("version").and_then(|x| x.as_str()),
                    ) {
                        map.insert(n.to_ascii_lowercase(), v.to_string());
                    }
                }
            }
        }
    }
    map
}

fn fetch_npm_latest(pkg: &str) -> Option<String> {
    let encoded = pkg.replace('/', "%2F");
    let path = format!("/{encoded}/latest");
    let body = https_get("registry.npmjs.org", &path)?;
    let val: serde_json::Value = serde_json::from_str(&body).ok()?;
    npm_release(pkg, &val)
}

fn npm_release(pkg: &str, val: &serde_json::Value) -> Option<String> {
    let version = val["version"].as_str()?;
    let expected = match pkg {
        "mmx-cli" => Some("mmx"),
        "@minimax-ai/code" => Some("mcode"),
        "@deepseek-ai/dsh" => Some("dsh"),
        _ => None,
    };
    if let Some(bin) = expected {
        if val["name"] != pkg
            || val["bin"][bin].as_str()?.is_empty()
            || Version::parse(version).is_err()
        {
            return None;
        }
    }
    Some(version.into())
}

fn fetch_pypi_latest(pkg: &str) -> Option<String> {
    let path = format!("/pypi/{pkg}/json");
    let body = https_get("pypi.org", &path)?;
    let val: serde_json::Value = serde_json::from_str(&body).ok()?;
    val.get("info")?
        .get("version")?
        .as_str()
        .map(|s| s.to_string())
}

fn fetch_github_latest(repo: &str) -> Option<String> {
    let path = format!("/repos/{repo}/releases/latest");
    let body = https_get("api.github.com", &path)?;
    let val: serde_json::Value = serde_json::from_str(&body).ok()?;
    val.get("tag_name")?.as_str().map(|s| {
        s.trim_start_matches('v')
            .trim_start_matches('V')
            .to_string()
    })
}

fn fetch_grok_latest(bin_path: &str) -> Option<String> {
    let out = run_hidden_command(bin_path, &["update", "--check", "--json"])?;
    if out.code != 0 {
        return None;
    }
    let val: serde_json::Value = serde_json::from_str(out.stdout.trim()).ok()?;
    val.get("latestVersion")?
        .as_str()
        .map(|s| s.trim_start_matches('v').to_string())
}

// The official Windows installer publishes a per-architecture manifest.
// Read only its version. Downloads and verification stay with agy update.
fn agy_version(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let version = value["version"].as_str()?.trim().trim_start_matches('v');
    let mut parts = version.split('.');
    for _ in 0..3 {
        let n = parts.next()?;
        if !n.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        n.parse::<u64>().ok()?;
    }
    parts.next().is_none().then(|| version.to_owned())
}
fn fetch_agy_latest() -> Option<String> {
    let arch = std::env::var("PROCESSOR_ARCHITEW6432")
        .or_else(|_| std::env::var("PROCESSOR_ARCHITECTURE"))
        .ok()?;
    let path = match arch.to_ascii_uppercase().as_str() {
        "AMD64" => "/manifests/windows_amd64.json",
        "ARM64" => "/manifests/windows_arm64.json",
        _ => return None,
    };
    agy_version(&https_get(
        "antigravity-cli-auto-updater-974169037036.us-central1.run.app",
        path,
    )?)
}

fn cursor_release(script: &str) -> Option<String> {
    // Read a version literal only. Never save or execute the installer.
    let v = script
        .lines()
        .find_map(|line| line.trim().strip_prefix("$version = '")?.strip_suffix('\''))?;
    let (date, hash) = v.split_once('-')?;
    if date.len() != 10
        || parse_numeric_semver(date).is_none()
        || !(6..=40).contains(&hash.len())
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some(v.to_owned())
}
fn fetch_latest_version(
    def: &ToolDefinition,
    source: &str,
    bin_path: Option<&str>,
) -> Option<String> {
    if def.id == "antigravity" && !def.custom {
        return fetch_agy_latest();
    }
    if def.id == "cursor-agent" && !def.custom {
        return cursor_release(&https_get("cursor.com", "/install?win32=true")?);
    }
    if def.id == "grok" && !def.custom {
        if let Some(p) = bin_path {
            if let Some(v) = fetch_grok_latest(p) {
                return Some(v);
            }
        }
    }
    match source {
        "npm" => def.packages.npm.as_deref().and_then(fetch_npm_latest),
        "pip" | "uv" | "pipx" => def.packages.pypi.as_deref().and_then(fetch_pypi_latest),
        _ => def
            .packages
            .npm
            .as_deref()
            .and_then(fetch_npm_latest)
            .or_else(|| def.packages.pypi.as_deref().and_then(fetch_pypi_latest))
            .or_else(|| {
                def.packages
                    .github_repo
                    .as_deref()
                    .and_then(fetch_github_latest)
            }),
    }
}

pub(super) fn pinned_update(
    def: &ToolDefinition,
    source: &str,
    latest: Option<&str>,
) -> Option<Vec<String>> {
    if source != "npm" || !managed_package(def) {
        return None;
    }
    let version = Version::parse(latest?).ok()?;
    if !version.build.is_empty() {
        return None;
    }
    Some(vec![
        "npm".into(),
        "install".into(),
        "-g".into(),
        format!("{}@{version}", def.packages.npm.as_ref()?),
    ])
}

pub(super) fn build_update_plan(
    def: &ToolDefinition,
    source: &str,
    path: &str,
) -> Option<Vec<String>> {
    if !def.custom && def.id == "zcode" {
        return None;
    }
    let package = &def.packages;
    let args = match source {
        "npm" => vec![
            "npm".into(),
            "install".into(),
            "-g".into(),
            format!("{}@latest", package.npm.as_ref()?),
        ],
        "pip" => vec![
            "pip".into(),
            "install".into(),
            "--upgrade".into(),
            package.pypi.clone()?,
        ],
        "uv" => vec![
            "uv".into(),
            "tool".into(),
            "upgrade".into(),
            package.pypi.clone()?,
        ],
        "pipx" => vec!["pipx".into(), "upgrade".into(), package.pypi.clone()?],
        _ => {
            if def.id == "antigravity"
                && !def.custom
                && !Path::new(path)
                    .file_name()?
                    .to_str()?
                    .eq_ignore_ascii_case("agy.exe")
            {
                return None;
            }
            let mut cmd = def.self_update_cmd.clone()?;
            if !def.custom {
                let file = Path::new(path).file_name()?.to_str()?;
                if !file.eq_ignore_ascii_case(&format!("{}.exe", cmd[0]))
                    && !(def.id == "cursor-agent" && file.eq_ignore_ascii_case("cursor-agent.cmd"))
                {
                    return None;
                }
            }
            cmd[0] = path.into();
            cmd
        }
    };
    Some(args)
}

fn missing(def: ToolDefinition) -> DetectedTool {
    DetectedTool {
        definition: def,
        installed: false,
        binary_path: None,
        source: "unknown".into(),
        current_version: None,
        latest_version: None,
        status: "not-installed".into(),
        update_command: None,
    }
}

pub(super) fn package_version(def: &ToolDefinition, shim: &Path) -> Option<String> {
    let path = shim
        .parent()?
        .join("node_modules")
        .join(def.packages.npm.as_ref()?)
        .join("package.json");
    let pkg: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    npm_release(def.packages.npm.as_ref()?, &pkg)
}

fn zcode_launcher(path: &Path) -> bool {
    if desktop_zcode(path) {
        return false;
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some("exe") => true,
        Some("cmd" | "bat") if small_regular_file(path, 64 * 1024) => {
            std::fs::read_to_string(path).ok().is_some_and(|s| {
                let s = s.to_ascii_lowercase().replace('\\', "/");
                s.contains("bin/zcode.mjs") || s.contains("dist/zcode.cjs")
            })
        }
        _ => false,
    }
}

fn zcode_identity(path: &str, version: Option<&str>) -> bool {
    if version.and_then(|v| Version::parse(v).ok()).is_none() {
        return false;
    }
    run_hidden_command(path, &["--help"])
        .is_some_and(|out| out.code == 0 && zcode_help(&format!("{} {}", out.stdout, out.stderr)))
}
fn zcode_help(help: &str) -> bool {
    let help = help.to_ascii_lowercase();
    help.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| w == "zcode")
        && (help.contains("doctor") || help.contains("--web") || help.contains("agent"))
}

/// Scans all cataloged AI CLIs with minimal memory footprint (zero `where.exe` spawns,
/// lazy package manager queries, sequential/low-peak version checks).
pub fn scan_and_check_all(manual: bool) -> Vec<DetectedTool> {
    scan_definitions(load_all_tools(manual), fetch_latest_version)
}
pub(super) fn scan_definitions(
    definitions: Vec<ToolDefinition>,
    latest: impl Fn(&ToolDefinition, &str, Option<&str>) -> Option<String>,
) -> Vec<DetectedTool> {
    let prefix = definitions
        .iter()
        .any(|d| d.packages.npm.is_some())
        .then(npm_prefix)
        .flatten();
    let mut located: Vec<(ToolDefinition, Option<String>, Option<PathBuf>)> = Vec::new();
    let mut need_npm = false;
    let mut need_pip = false;

    for mut def in definitions {
        let (matched_bin, found_path) = match locate_with_prefix(&def, prefix.as_deref()) {
            Some((bin, p)) => (Some(bin), Some(p)),
            None => (None, None),
        };
        if !def.custom && def.id == "opencode" && matched_bin.as_deref() == Some("@opencode/cli") {
            def.packages.npm = matched_bin.clone();
        }
        if found_path.is_some() {
            if def.packages.npm.is_some() {
                need_npm = true;
            }
            if def.packages.pypi.is_some() {
                need_pip = true;
            }
        }
        located.push((def, matched_bin, found_path));
    }

    // Phase 2: Lazily query ONLY needed package managers
    let npm_pkgs = if need_npm && find_binary_in_path("npm").is_some() {
        scan_npm_global()
    } else {
        HashMap::new()
    };
    let pip_pkgs = if need_pip && find_binary_in_path("pip").is_some() {
        scan_pip_list()
    } else {
        HashMap::new()
    };

    // Phase 3: Infer source, extract versions, optionally check upstream
    let mut registries = HashMap::new();
    let mut results = Vec::with_capacity(located.len());
    let mut seen_ids = HashSet::new();

    for (mut def, matched_bin, found_path) in located {
        if !seen_ids.insert(def.id.clone()) {
            continue;
        }
        let allowed = !managed_package(&def)
            || def
                .packages
                .npm
                .as_deref()
                .is_some_and(|pkg| super::registry_allowed(pkg, &mut registries));
        let Some(bin_path) = found_path else {
            if !allowed {
                def.packages.npm = None;
            }
            results.push(missing(def));
            continue;
        };

        let path_str = bin_path.to_string_lossy().into_owned();

        let mut source = "native".to_string();

        let mut pkg_ver: Option<String> = None;

        if let Some(npm_pkg) = &def.packages.npm {
            if let Some(v) = npm_pkgs
                .get(&npm_pkg.to_ascii_lowercase())
                .filter(|_| matched_bin.as_ref() == Some(npm_pkg))
            {
                source = "npm".into();

                if !v.is_empty() {
                    pkg_ver = Some(v.clone());
                }
            }
        }
        if source == "native" {
            if let Some(pypi_pkg) = &def.packages.pypi {
                if let Some(manager) = python_source(&bin_path, pypi_pkg) {
                    source = manager.into();
                    if manager == "pip" {
                        pkg_ver = pip_pkgs.get(&pypi_pkg.to_ascii_lowercase()).cloned();
                    }
                }
            }
        }

        let current_version = if managed_package(&def) {
            // Never run an unverified homonym, even if npm list failed.
            let local = package_version(&def, &bin_path);
            if pkg_ver.is_none() || pkg_ver != local {
                source = "native".into();
            }
            local
        } else {
            pkg_ver.or_else(|| {
                let arg_refs: Vec<&str> = def.version_args.iter().map(|s| s.as_str()).collect();
                let out = run_hidden_command(&path_str, &arg_refs)?;
                if !def.custom && out.code != 0 {
                    return None;
                }
                parse_version_string(&out.stdout).or_else(|| parse_version_string(&out.stderr))
            })
        };
        if !def.custom
            && def.id == "zcode"
            && !zcode_identity(&path_str, current_version.as_deref())
        {
            results.push(missing(def));
            continue;
        }

        if !def.custom
            && def.id == "opencode"
            && source == "native"
            && current_version
                .as_deref()
                .is_some_and(|x| x.starts_with("2."))
        {
            def.packages.npm = Some("@opencode/cli".into());
        }
        let latest_version = latest(&def, &source, Some(&path_str));
        let status = if !def.custom
            && def.id == "cursor-agent"
            && current_version != latest_version
            && current_version.as_deref().and_then(parse_numeric_semver)
                == latest_version.as_deref().and_then(parse_numeric_semver)
        {
            "unknown".to_owned()
        } else {
            tool_versions(&def, current_version.as_deref(), latest_version.as_deref()).to_string()
        };
        let mut update_command = build_update_plan(&def, &source, &path_str);
        if managed_package(&def) {
            update_command =
                pinned_update(&def, &source, latest_version.as_deref()).filter(|_| allowed);
        }
        if source == "native" && !def.custom && !matches!(def.id.as_str(), "antigravity" | "grok") {
            if let Some(cmd) = &update_command {
                let supported = run_hidden_command(&path_str, &["--help"]).is_some_and(|o| {
                    o.stdout.lines().chain(o.stderr.lines()).any(|l| {
                        l.split_whitespace()
                            .next()
                            .and_then(|word| word.split('|').next())
                            == Some(&cmd[1])
                    })
                });
                if !supported {
                    update_command = None;
                }
            }
        }

        results.push(DetectedTool {
            definition: def,
            installed: true,
            binary_path: Some(path_str),
            source,
            current_version,
            latest_version,
            status,
            update_command,
        });
    }

    // Installed tools first, then alphabetical
    results.sort_by(|a, b| {
        b.installed
            .cmp(&a.installed)
            .then_with(|| a.definition.name.cmp(&b.definition.name))
    });

    results
}

#[test]
fn probe_windows_wrapper_without_installing() {
    let file = std::env::temp_dir().join(format!("token-tray probe {}.cmd", std::process::id()));
    std::fs::write(&file, b"@echo 1.2.3\r\n").unwrap();
    let path = file.to_str().unwrap();
    let result = run_hidden_command(path, &["--version"]);
    assert!(run_hidden_command(path, &["--version&echo"]).is_none());
    std::fs::remove_file(file).unwrap();
    let out = result.unwrap();
    assert_eq!(out.code, 0);
    assert_eq!(out.stdout.trim(), "1.2.3");
}

#[test]
fn agy_manifest_reads_only_a_release_version() {
    assert_eq!(
        agy_version(r#"{"version":"v1.6.4","url":"ignored"}"#).as_deref(),
        Some("1.6.4")
    );
    for bad in [
        "{}",
        r#"{"version":"1.7.0-rc"}"#,
        r#"{"version":"1.7.0.2"}"#,
        r#"{"version":"1..3"}"#,
    ] {
        assert_eq!(agy_version(bad), None);
    }
}

#[test]
fn codex_desktop_is_not_an_independent_cli() {
    assert!(desktop_codex(Path::new(
        "C:/Program Files/WindowsApps/OpenAI.Codex_1.0/app/resources/codex.exe"
    )));
    assert!(!desktop_codex(Path::new("C:/tools/codex.exe")));
}

#[test]
fn npm_shims_match_the_actual_package_and_major_line() {
    let dir = std::env::temp_dir().join(format!("tt-npm-{}", std::process::id()));
    let mut n = 0;
    for def in super::registry::builtin_tools() {
        let Some(pkg) = def.packages.npm.as_deref() else {
            continue;
        };
        n += 1;
        let bin = &def.binaries[0];
        let shim = dir.join(format!("{bin}.cmd"));
        for name in std::iter::once(pkg).chain((def.id == "opencode").then_some("@opencode/cli")) {
            let folder = dir.join("node_modules").join(name);
            std::fs::create_dir_all(&folder).unwrap();
            let pkg_json =
                serde_json::json!({"name":name,"version":"1.2.3","bin":{(bin):"bin.js"}});
            std::fs::write(folder.join("package.json"), pkg_json.to_string()).unwrap();
            std::fs::write(folder.join("bin.js"), "").unwrap();
            std::fs::write(&shim, "node_modules/unrelated/bin.js").unwrap();
            assert!(npm_shim(&def, &dir).is_none());
            std::fs::write(&shim, format!("node_modules/{name}/bin.js")).unwrap();
            assert_eq!(npm_shim(&def, &dir).unwrap().0, name);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(n, 10);
}
#[test]
fn cursor_version_is_data_only() {
    assert_eq!(
        cursor_release("$version = '2026.12.23-045d656'").as_deref(),
        Some("2026.12.23-045d656")
    );
    assert!(cursor_release("$version = 'invalid'").is_none());
}

#[test]
fn npm_release_and_shim_reject_homonyms() {
    let def = super::registry::builtin_tools()
        .into_iter()
        .find(|d| d.id == "deepseek-harness")
        .unwrap();
    let root = std::env::temp_dir().join(format!("tt-dsh-{}", std::process::id()));
    let dir = root.join("node_modules/@deepseek-ai/dsh");
    std::fs::create_dir_all(&dir).unwrap();
    let shim = root.join("dsh.cmd");
    std::fs::write(dir.join("bin.js"), "").unwrap();
    let pkg = "@deepseek-ai/dsh";
    let mut val = serde_json::json!({"name":pkg,"version":"0.4.0-rc.2","bin":{"dsh":"bin.js"}});
    std::fs::write(dir.join("package.json"), val.to_string()).unwrap();
    for bad in [
        "echo unrelated",
        "node_modules/@deepseek-ai/dsh/bin.js.bak",
        "REM node_modules/@deepseek-ai/dsh/bin.js",
        "node_modules/dsh/bin.js",
    ] {
        std::fs::write(&shim, bad).unwrap();
        assert!(npm_shim(&def, &root).is_none());
    }
    std::fs::write(
        &shim,
        r#""%_prog%" "%dp0%\node_modules\@deepseek-ai\dsh\bin.js" %*"#,
    )
    .unwrap();
    assert!(npm_shim(&def, &root).is_some());
    assert_eq!(package_version(&def, &shim).unwrap(), "0.4.0-rc.2");
    val["name"] = serde_json::json!("dsh");
    std::fs::write(dir.join("package.json"), val.to_string()).unwrap();
    assert!(npm_shim(&def, &root).is_none() && npm_release(pkg, &val).is_none());
    assert!(!safe_entry("../other.js") && !safe_entry("C:/other.js"));
    std::fs::remove_dir_all(root).unwrap();
    let z = super::registry::builtin_tools()
        .into_iter()
        .find(|d| d.id == "zcode")
        .unwrap();
    assert!(build_update_plan(&z, "npm", "C:/zcode.exe").is_none());
    assert!(build_update_plan(&z, "native", "C:/zcode.exe").is_none());
}

#[test]
fn zcode_requires_cli_evidence() {
    assert!(!zcode_help("agent doctor"));
    assert!(!zcode_help("zcode editor 4.0"));
    assert!(zcode_help("Usage: zcode --web"));
    let root = std::env::temp_dir().join(format!("tt-zcode-{}", std::process::id()));
    std::fs::create_dir_all(root.join("resources")).unwrap();
    let path = root.join("zcode.cmd");
    std::fs::write(&path, "other.cmd").unwrap();
    assert!(!zcode_launcher(&path));
    std::fs::write(&path, "node bin/zcode.mjs").unwrap();
    assert!(zcode_launcher(&path));
    std::fs::create_dir_all(root.join("app-1/resources")).unwrap();
    std::fs::write(root.join("app-1/resources/app.asar"), "").unwrap();
    assert!(desktop_zcode(&root.join("ZCode.exe")));
    std::fs::write(root.join("resources/app.asar"), "").unwrap();
    assert!(!zcode_launcher(&root.join("ZCode.exe")));
    std::fs::remove_dir_all(root).unwrap();
}
