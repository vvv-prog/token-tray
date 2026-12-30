use crate::model::{now_ms, parse_rfc3339_ms, ProviderSnapshot, ProviderStatus, QuotaLine};
use crate::providers::{home_dir, local_appdata_dir};
use crate::winhttp;
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

fn find_agy_exe() -> Option<PathBuf> {
    if let Some(local) = local_appdata_dir() {
        let p = local.join("agy").join("bin").join("agy.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(home) = home_dir() {
        let p = home.join(".gemini").join("bin").join("agy.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if !dir.is_absolute() {
                continue;
            }
            let p = dir.join("agy.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn state_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let Some(home) = home_dir() else { return roots };
    let gemini = home.join(".gemini");
    if let Ok(rd) = std::fs::read_dir(gemini) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("antigravity") && entry.path().is_dir() {
                roots.push(entry.path());
            }
        }
    }
    roots.sort();
    roots
}

pub fn is_present() -> bool {
    find_agy_exe().is_some() || !state_roots().is_empty()
}

pub fn fetch(prev: Option<ProviderSnapshot>) -> ProviderSnapshot {
    // 1. Fast path: local language-server hub JSON (zero child process, ~10ms)
    if let Some(lines) = fetch_via_hub() {
        return ProviderSnapshot {
            id: "antigravity",
            name: "Antigravity",
            status: ProviderStatus::Ok,
            lines,
            note: "本地桥接".into(),
            fetched_at_ms: now_ms(),
        };
    }

    // 2. Ask the CLI for usage. Older versions use `agy.exe --sandbox --print-timeout 30s --print /usage`
    if let Some(exe) = find_agy_exe() {
        match fetch_via_cli(&exe) {
            Ok(lines) if !lines.is_empty() => {
                return ProviderSnapshot {
                    id: "antigravity",
                    name: "Antigravity",
                    status: ProviderStatus::Ok,
                    lines,
                    note: "CLI".into(),
                    fetched_at_ms: now_ms(),
                };
            }
            Err(e) => {
                if let Some(mut old) = prev.clone().filter(|s| !s.lines.is_empty()) {
                    old.status = ProviderStatus::Stale;
                    old.note = format!("缓存 ({e})");
                    return old;
                }
                return ProviderSnapshot {
                    id: "antigravity",
                    name: "Antigravity",
                    status: ProviderStatus::Error,
                    lines: vec![],
                    note: e,
                    fetched_at_ms: now_ms(),
                };
            }
            _ => {}
        }
    }

    if let Some(mut old) = prev.filter(|s| !s.lines.is_empty()) {
        old.status = ProviderStatus::Stale;
        old.note = "使用上次缓存".into();
        return old;
    }

    ProviderSnapshot {
        id: "antigravity",
        name: "Antigravity",
        status: ProviderStatus::Error,
        lines: vec![],
        note: "未获取到额度".into(),
        fetched_at_ms: now_ms(),
    }
}

fn fetch_via_hub() -> Option<Vec<QuotaLine>> {
    let mut tried = std::collections::HashSet::new();
    let mut hub_files: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for root in state_roots() {
        let daemon = root.join("daemon");
        if let Ok(rd) = std::fs::read_dir(daemon) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("hub_") && name.ends_with(".json") {
                    if let Ok(meta) = entry.metadata() {
                        let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                        hub_files.push((mtime, entry.path()));
                    }
                }
            }
        }
    }
    hub_files.sort_by(|a, b| b.0.cmp(&a.0));

    for (_, path) in hub_files.into_iter().take(4) {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(port) = v.get("httpsPort").and_then(|x| x.as_u64()) else {
            continue;
        };
        let Some(csrf) = v.get("csrfToken").and_then(|x| x.as_str()) else {
            continue;
        };
        if !(1..=65535).contains(&port)
            || csrf.is_empty()
            || csrf.contains(['\r', '\n', '\0'])
            || !tried.insert((port, csrf.to_owned()))
        {
            continue;
        }
        let url = format!(
            "https://127.0.0.1:{port}/exa.language_server_pb.LanguageServerService/RetrieveUserQuotaSummary"
        );
        let resp = winhttp::request(
            "POST",
            &url,
            &[
                ("Content-Type", "application/json"),
                ("x-codeium-csrf-token", csrf),
            ],
            Some(br#"{"forceRefresh":true}"#),
            4000,
            true,
        );
        if let Ok(r) = resp {
            if r.status == 200 {
                if let Some(lines) = parse_bridge_json(&r.body) {
                    if !lines.is_empty() {
                        return Some(lines);
                    }
                }
            }
        }
    }
    None
}

#[derive(Default)]
struct GroupBucket {
    five_h: Option<(f64, Option<u64>)>,
    weekly: Option<(f64, Option<u64>)>,
}

fn build_split_lines(builtin: GroupBucket, third_party: GroupBucket) -> Vec<QuotaLine> {
    let mut lines = Vec::new();
    let make = |label: &str, g: GroupBucket| -> Option<QuotaLine> {
        match (g.five_h, g.weekly) {
            (Some((p5, r5)), Some((pw, rw))) => Some(QuotaLine {
                label: format!("{label} · 5h"),
                remaining_pct: p5,
                secondary_label: Some("周".to_string()),
                secondary_remaining_pct: Some(pw),
                resets_at_ms: crate::model::earliest(r5, rw),
                value_text: None,
            }),
            (Some((p5, r5)), None) => Some(QuotaLine {
                label: format!("{label} · 5h"),
                remaining_pct: p5,
                secondary_label: None,
                secondary_remaining_pct: None,
                resets_at_ms: r5,
                value_text: None,
            }),
            (None, Some((pw, rw))) => Some(QuotaLine {
                label: format!("{label} · 周"),
                remaining_pct: pw,
                secondary_label: None,
                secondary_remaining_pct: None,
                resets_at_ms: rw,
                value_text: None,
            }),
            (None, None) => None,
        }
    };
    if let Some(l) = make("自带模型", builtin) {
        lines.push(l);
    }
    if let Some(l) = make("第三方模型", third_party) {
        lines.push(l);
    }
    lines
}

fn parse_bridge_json(body: &str) -> Option<Vec<QuotaLine>> {
    let root: Value = serde_json::from_str(body).ok()?;
    let groups = root
        .get("response")
        .and_then(|r| r.get("groups"))
        .and_then(|g| g.as_array())?;

    let mut builtin = GroupBucket::default();
    let mut third_party = GroupBucket::default();

    for grp in groups {
        let gname = grp
            .get("displayName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        let Some(buckets) = grp.get("buckets").and_then(|v| v.as_array()) else {
            continue;
        };
        for b in buckets {
            let Some(frac) = b.get("remainingFraction").and_then(|v| v.as_f64()) else {
                continue;
            };
            if !(0.0..=1.0).contains(&frac) {
                continue;
            }
            let pct = (frac * 100.0).clamp(0.0, 100.0);
            let bid = b
                .get("bucketId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            let bname = b
                .get("displayName")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            let reset_ms = b
                .get("resetTime")
                .and_then(|v| v.as_str())
                .and_then(parse_rfc3339_ms);

            let is_3p = gname.contains("claude")
                || gname.contains("gpt")
                || gname.contains("third")
                || bid.starts_with("3p")
                || bid.contains("argon")
                || gname.contains("argon");
            let is_weekly = bid.contains("weekly") || bname.contains("weekly");
            let target = if is_3p {
                &mut third_party
            } else {
                &mut builtin
            };
            if is_weekly {
                target.weekly = Some((pct, reset_ms));
            } else {
                target.five_h = Some((pct, reset_ms));
            }
        }
    }

    let lines = build_split_lines(builtin, third_party);
    if lines.is_empty() {
        None
    } else {
        Some(lines)
    }
}

fn usage_command(exe: &std::path::Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.current_dir(std::env::temp_dir().join("token-tray-agy"))
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        // The usage fallback does not need other providers' credentials.
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .env_remove("GLM_API_KEY")
        .env_remove("ZAI_API_KEY")
        .env_remove("ZHIPUAI_API_KEY")
        .env_remove("MINIMAX_API_KEY")
        .env_remove("MINIMAX_PLAN_KEY")
        .env_remove("DEEPSEEK_API_KEY")
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("ANTHROPIC_AUTH_TOKEN")
        .env_remove("OPENAI_API_KEY");
    cmd
}

fn advertises_usage(help: &str) -> bool {
    help.lines()
        .any(|line| line.split_whitespace().next() == Some("usage"))
}

// A positional argument may be a prompt on older versions. Check the
// advertised subcommands once per executable revision before using it.
fn supports_usage(exe: &std::path::Path) -> bool {
    use std::sync::Mutex;
    type Revision = (PathBuf, u64, std::time::SystemTime);
    static CACHE: Mutex<Option<(Revision, bool)>> = Mutex::new(None);
    let Ok(meta) = exe.metadata() else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    let key = (exe.to_owned(), meta.len(), modified);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((old, value)) = &*cache {
        if old == &key {
            return *value;
        }
    }
    let mut cmd = usage_command(exe);
    cmd.arg("--help");
    let Some(out) = crate::cli::run_with_timeout(cmd, Duration::from_secs(5)) else {
        return false;
    };
    let yes = advertises_usage(&out.stdout) || advertises_usage(&out.stderr);
    *cache = Some((key, yes));
    yes
}

fn fetch_via_cli(exe: &std::path::Path) -> Result<Vec<QuotaLine>, String> {
    std::fs::create_dir_all(std::env::temp_dir().join("token-tray-agy"))
        .map_err(|e| format!("启动 agy 失败: {e}"))?;
    if supports_usage(exe) {
        let mut cmd = usage_command(exe);
        cmd.arg("usage");
        // A failed account or network request would just be repeated by
        // /usage. Retry on schedule. Only fall back for incompatible output.
        let out =
            crate::cli::run_with_timeout(cmd, Duration::from_secs(30)).ok_or("启动 agy 失败")?;
        if out.code != 0 {
            return Err(format!("agy: {}", out.code));
        }
        if let Ok(lines) = usage_lines(&out.stdout, &out.stderr) {
            return Ok(lines);
        }
    }
    let mut cmd = usage_command(exe);
    cmd.args(["--sandbox", "--print-timeout", "30s", "--print", "/usage"]);
    let out = crate::cli::run_with_timeout(cmd, Duration::from_secs(35)).ok_or("启动 agy 失败")?;
    if out.code != 0 {
        return Err(format!("agy: {}", out.code));
    }
    usage_lines(&out.stdout, &out.stderr)
}

fn usage_lines(stdout: &str, stderr: &str) -> Result<Vec<QuotaLine>, String> {
    let text = if stdout.trim().is_empty() {
        stderr
    } else {
        stdout
    };
    let clean = strip_ansi(text);
    let lines = parse_cli_output(&clean);
    if lines.is_empty() {
        Err("解析 agy 输出失败".into())
    } else {
        Ok(lines)
    }
}

fn strip_ansi(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1B && i + 1 < bytes.len() {
            if bytes[i + 1] == b'[' {
                i += 2;
                while i < bytes.len() && !(0x40..=0x7E).contains(&bytes[i]) {
                    i += 1;
                }
                i += 1;
                continue;
            } else if bytes[i + 1] == b']' {
                i += 2;
                while i < bytes.len() && bytes[i] != 0x07 {
                    if bytes[i] == 0x1B && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                i += 1;
                continue;
            }
        }
        if let Some(ch) = s[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            i += 1;
        }
    }
    out
}

fn parse_cli_output(text: &str) -> Vec<QuotaLine> {
    let mut builtin = GroupBucket::default();
    let mut third_party = GroupBucket::default();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if !line.contains('%') {
            continue;
        }
        let lower = line.to_lowercase();
        if !lower.contains("limit") {
            continue;
        }
        let Some((left, right)) = line.rsplit_once('%') else {
            continue;
        };
        let Some((label_part, pct_str)) = left.trim().rsplit_once(char::is_whitespace) else {
            continue;
        };
        let Ok(pct) = pct_str.trim().parse::<f64>() else {
            continue;
        };
        if !(0.0..=100.0).contains(&pct) {
            continue;
        }
        let reset_ms = right
            .split_whitespace()
            .find_map(|s| parse_rfc3339_ms(s.trim_matches(['(', ')', ','])));

        let ll = label_part.to_lowercase();
        let is_3p = ll.contains("claude")
            || ll.contains("gpt")
            || ll.contains("argon")
            || ll.contains("third")
            || ll.contains("3p");
        let is_weekly = ll.contains("weekly");
        let target = if is_3p {
            &mut third_party
        } else {
            &mut builtin
        };
        if is_weekly {
            target.weekly = Some((pct.clamp(0.0, 100.0), reset_ms));
        } else {
            target.five_h = Some((pct.clamp(0.0, 100.0), reset_ms));
        }
    }

    build_split_lines(builtin, third_party)
}
#[test]
fn cli_ansi_and_invalid_values() {
    let rows = parse_cli_output(&strip_ansi("\x1b[31m第三方 Third-party Weekly limit 20% (resets 2030-01-01T00:00:00Z)\x1b[0m\nLimit NaN%\nLimit 140%"));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].label, "第三方模型 · 周");
    assert!(rows[0].resets_at_ms.is_some());
}

#[test]
fn official_usage_preserves_hub_windows_and_resets() {
    assert!(advertises_usage(
        "Available subcommands:\n  usage    Show account quota usage"
    ));
    assert!(!advertises_usage("Usage of agy.exe:\n --usage Show usage"));
    let cli=usage_lines("", "Gemini 5h limit 70% (2030-01-01T00:00:00Z)\nGemini weekly limit 0%\nThird-party weekly limit 25%").unwrap();
    let hub=parse_bridge_json(r#"{"response":{"groups":[
 {"displayName":"Gemini","buckets":[{"bucketId":"5h","remainingFraction":0.7,"resetTime":"2030-01-01T00:00:00Z"},{"bucketId":"weekly","remainingFraction":0}]},
 {"displayName":"Third-party","buckets":[{"bucketId":"weekly","remainingFraction":0.25}]}]}}"#).unwrap();
    assert_eq!(cli.len(), 2);
    assert_eq!(cli[0].secondary_remaining_pct, Some(0.));
    assert_eq!(cli[0].resets_at_ms, Some(1893456000000));
    assert_eq!(format!("{cli:?}"), format!("{hub:?}"));
    assert!(usage_lines("Usage: 3 requests remaining", "").is_err());
    assert!(usage_lines("Authentication error", "").is_err());
}
