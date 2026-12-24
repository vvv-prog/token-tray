use crate::model::{now_ms, parse_rfc3339_ms, ProviderSnapshot, ProviderStatus, QuotaLine};
use crate::providers::{appdata_dir, home_dir, local_appdata_dir};
use crate::winhttp;
use serde_json::Value;
use std::path::PathBuf;

const ENDPOINT: &str = "https://api.github.com/copilot_internal/user";

fn read_token() -> Option<String> {
    for var in ["GH_TOKEN", "GITHUB_TOKEN"] {
        if let Ok(v) = std::env::var(var) {
            let t = v.trim().to_string();
            if !t.is_empty() {
                return Some(t);
            }
        }
    }

    // Check GitHub CLI hosts.yml
    let mut yml_paths = Vec::new();
    if let Some(ad) = appdata_dir() {
        yml_paths.push(ad.join("GitHub CLI").join("hosts.yml"));
    }
    if let Some(h) = home_dir() {
        yml_paths.push(h.join(".config").join("gh").join("hosts.yml"));
    }
    for p in yml_paths {
        if let Ok(raw) = std::fs::read_to_string(p) {
            if let Some(tok) = parse_hosts_yml(&raw) {
                return Some(tok);
            }
        }
    }

    // Check Copilot hosts.json / apps.json
    let mut json_paths = Vec::new();
    if let Some(la) = local_appdata_dir() {
        json_paths.push(la.join("github-copilot").join("hosts.json"));
        json_paths.push(la.join("github-copilot").join("apps.json"));
    }
    if let Some(h) = home_dir() {
        json_paths.push(h.join(".config").join("github-copilot").join("hosts.json"));
        json_paths.push(h.join(".config").join("github-copilot").join("apps.json"));
    }
    for p in json_paths {
        if let Ok(raw) = std::fs::read_to_string(p) {
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) {
                for (key, entry) in map {
                    if key != "github.com" && !key.starts_with("github.com:") {
                        continue;
                    }
                    if let Some(tok) = entry.get("oauth_token").and_then(|x| x.as_str()) {
                        let t = tok.trim();
                        if !t.is_empty() {
                            return Some(t.to_string());
                        }
                    }
                }
            }
        }
    }

    None
}

fn parse_hosts_yml(text: &str) -> Option<String> {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    lines.find(|l| l.split('#').next().unwrap_or_default().trim_end() == "github.com:")?;
    let mut indent = None;
    let mut active = None;
    let mut user = None;
    let mut users_indent = None;
    let mut entries = Vec::new();
    for raw in lines {
        let line = raw.split('#').next().unwrap_or_default().trim_end();
        if line.is_empty() {
            continue;
        }
        let depth = line.len() - line.trim_start().len();
        if depth == 0 {
            break;
        }
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches(['"', '\'']).trim();
        if depth == *indent.get_or_insert(depth) {
            user = None;
            users_indent = None;
            match key {
                "oauth_token" if !value.is_empty() => return Some(value.to_owned()),
                "user" => active = Some(value),
                "users" => users_indent = Some(depth),
                _ => {}
            }
        } else if users_indent.is_some() {
            if value.is_empty() && key != "oauth_token" {
                user = Some(key.trim_matches(['"', '\'']));
            } else if key == "oauth_token" && !value.is_empty() {
                entries.push((user?, value));
            }
        }
    }
    entries
        .iter()
        .find(|(name, _)| Some(*name) == active || (active.is_none() && entries.len() == 1))
        .map(|(_, token)| token.to_string())
}

pub fn is_present() -> bool {
    if read_token().is_some() {
        return true;
    }
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Some(la) = local_appdata_dir() {
        paths.push(la.join("github-copilot").join("hosts.json"));
        paths.push(la.join("github-copilot").join("apps.json"));
    }
    if let Some(h) = home_dir() {
        paths.push(h.join(".config").join("github-copilot").join("hosts.json"));
        paths.push(h.join(".config").join("github-copilot").join("apps.json"));
    }
    paths.iter().any(|p| p.is_file())
}

pub fn fetch(prev: Option<ProviderSnapshot>) -> ProviderSnapshot {
    let Some(token) = read_token() else {
        return ProviderSnapshot {
            id: "copilot",
            name: "GitHub Copilot",
            status: ProviderStatus::NeedsAuth,
            lines: vec![],
            note: "请登录 GitHub Copilot".into(),
            fetched_at_ms: now_ms(),
        };
    };

    let auth = format!("Bearer {token}");
    if let Ok(resp) = winhttp::request(
        "GET",
        ENDPOINT,
        &[
            ("Authorization", auth.as_str()),
            ("Accept", "application/json"),
            ("X-GitHub-Api-Version", "2022-11-28"),
            ("User-Agent", "token-tray/0.1"),
        ],
        None,
        12_000,
        false,
    ) {
        if resp.status == 200 {
            if let Some(lines) = parse_response(&resp.body) {
                return ProviderSnapshot {
                    id: "copilot",
                    name: "GitHub Copilot",
                    status: ProviderStatus::Ok,
                    lines,
                    note: "实时".into(),
                    fetched_at_ms: now_ms(),
                };
            }
        } else if resp.status == 401 || resp.status == 403 {
            return ProviderSnapshot {
                id: "copilot",
                name: "GitHub Copilot",
                status: ProviderStatus::NeedsAuth,
                lines: vec![],
                note: "登录已过期".into(),
                fetched_at_ms: now_ms(),
            };
        }
    }

    if let Some(mut old) = prev.filter(|s| !s.lines.is_empty()) {
        old.status = ProviderStatus::Stale;
        old.note = "使用上次缓存".into();
        return old;
    }

    ProviderSnapshot {
        id: "copilot",
        name: "GitHub Copilot",
        status: ProviderStatus::Error,
        lines: vec![],
        note: "未获取到额度".into(),
        fetched_at_ms: now_ms(),
    }
}

fn parse_reset(v: Option<&Value>) -> Option<u64> {
    let s = v?.as_str()?.trim();
    if let Some(ms) = parse_rfc3339_ms(s) {
        return Some(ms);
    }
    // Date-only "YYYY-MM-DD"
    if s.len() == 10 {
        let iso = format!("{s}T00:00:00Z");
        return parse_rfc3339_ms(&iso);
    }
    None
}

fn parse_response(body: &str) -> Option<Vec<QuotaLine>> {
    let v: Value = serde_json::from_str(body).ok()?;
    let quotas = v.get("quota_snapshots")?.as_object()?;
    let root_reset = parse_reset(v.get("quota_reset_date"));

    let mut lines = Vec::new();
    for (key, label) in [
        ("premium_interactions", "高级请求"),
        ("chat", "聊天额度"),
        ("completions", "补全额度"),
    ] {
        let Some(q) = quotas.get(key) else { continue };
        if q.get("unlimited").and_then(|x| x.as_bool()) == Some(true) {
            continue;
        }
        let Some(rem_pct) = q
            .get("percent_remaining")
            .and_then(Value::as_f64)
            .or_else(|| {
                let ent = q.get("entitlement")?.as_f64().filter(|n| *n > 0.0)?;
                let count = q
                    .get("remaining")
                    .and_then(Value::as_f64)
                    .or_else(|| Some(ent - q.get("used")?.as_f64()?))?;
                Some(count / ent * 100.0)
            })
        else {
            continue;
        };
        let rem_pct = rem_pct.clamp(0.0, 100.0);
        let reset = parse_reset(q.get("reset_date"))
            .or_else(|| parse_reset(q.get("reset_at")))
            .or(root_reset);
        lines.push(QuotaLine {
            label: label.into(),
            remaining_pct: rem_pct,
            secondary_label: None,
            secondary_remaining_pct: None,
            resets_at_ms: reset,
            value_text: None,
        });
    }

    if lines.is_empty() {
        None
    } else {
        Some(lines)
    }
}
#[test]
fn active_account_and_missing_counters() {
    assert_eq!(parse_hosts_yml("github.com:\n  users:\n    ann:\n      oauth_token: old\n\n    bob:\n      oauth_token: 'current' # comment\n  user: bob\n"),Some("current".into()));
    assert!(parse_hosts_yml("github.com:\n  user: ann\nother:\n  oauth_token: secret").is_none());
    assert!(parse_response(r#"{"quota_snapshots":{"chat":{"entitlement":100}}}"#).is_none());
    assert_eq!(
        parse_response(r#"{"quota_snapshots":{"chat":{"percent_remaining":33}}}"#).unwrap()[0]
            .remaining_pct,
        33.0
    );
}
