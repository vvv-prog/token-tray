use crate::model::{now_ms, ProviderSnapshot, ProviderStatus, QuotaLine};
use crate::providers::home_dir;
use crate::winhttp;
use serde_json::Value;
use std::path::PathBuf;

const ENDPOINT: &str = "https://api.anthropic.com/api/oauth/usage";

fn cred_path() -> Option<PathBuf> {
    let dir = home_dir()?.join(".claude");
    for name in [".credentials.json", "credentials.json"] {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn read_token() -> Option<String> {
    let raw = std::fs::read_to_string(cred_path()?).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let token = [
        v.pointer("/claudeAiOauth/accessToken"),
        v.get("accessToken"),
    ]
    .into_iter()
    .flatten()
    .filter_map(Value::as_str)
    .map(str::trim)
    .find(|t| !t.is_empty())
    .map(str::to_owned);
    token
}

pub fn is_present() -> bool {
    cred_path().is_some()
}

pub fn fetch(prev: Option<ProviderSnapshot>) -> ProviderSnapshot {
    let Some(token) = read_token() else {
        return ProviderSnapshot {
            id: "claude",
            name: "Claude Code",
            status: ProviderStatus::NeedsAuth,
            lines: vec![],
            note: "请在 Claude Code 中登录".into(),
            fetched_at_ms: now_ms(),
        };
    };

    let auth = format!("Bearer {token}");
    if let Ok(resp) = winhttp::request(
        "GET",
        ENDPOINT,
        &[
            ("Authorization", auth.as_str()),
            ("anthropic-beta", "oauth-2025-04-20"),
            ("Accept", "application/json"),
        ],
        None,
        12_000,
        false,
    ) {
        if resp.status == 200 {
            if let Some(lines) = parse_response(&resp.body) {
                return ProviderSnapshot {
                    id: "claude",
                    name: "Claude Code",
                    status: ProviderStatus::Ok,
                    lines,
                    note: "实时".into(),
                    fetched_at_ms: now_ms(),
                };
            }
        } else if resp.status == 401 || resp.status == 403 {
            return ProviderSnapshot {
                id: "claude",
                name: "Claude Code",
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
        id: "claude",
        name: "Claude Code",
        status: ProviderStatus::Error,
        lines: vec![],
        note: "未获取到额度".into(),
        fetched_at_ms: now_ms(),
    }
}

fn parse_reset(v: Option<&Value>) -> Option<u64> {
    v.and_then(crate::model::reset_ms)
}

fn parse_response(body: &str) -> Option<Vec<QuotaLine>> {
    let v: Value = serde_json::from_str(body).ok()?;
    let mut five_h: Option<(f64, Option<u64>)> = None;
    let mut weekly: Option<(f64, Option<u64>)> = None;

    if let Some(arr) = v.get("limits").and_then(|x| x.as_array()) {
        for l in arr {
            let Some(kind) = l.get("kind").and_then(|x| x.as_str()) else {
                continue;
            };
            let Some(pct) = l.get("percent").and_then(|x| x.as_f64()) else {
                continue;
            };
            let rem = (100.0 - pct).clamp(0.0, 100.0);
            let reset = parse_reset(l.get("resets_at"));
            if kind == "session" || kind == "five_hour" {
                five_h = Some((rem, reset));
            } else if kind.starts_with("weekly") || kind.starts_with("seven_day") {
                if weekly.is_none() || matches!(kind, "weekly" | "seven_day") {
                    weekly = Some((rem, reset));
                }
            }
        }
    }

    if five_h.is_none() {
        if let Some(w) = v.get("five_hour") {
            if let Some(u) = w.get("utilization").and_then(|x| x.as_f64()) {
                five_h = Some((
                    (100.0 - u).clamp(0.0, 100.0),
                    parse_reset(w.get("resets_at")),
                ));
            }
        }
    }
    if weekly.is_none() {
        if let Some(w) = v.get("seven_day") {
            if let Some(u) = w.get("utilization").and_then(|x| x.as_f64()) {
                weekly = Some((
                    (100.0 - u).clamp(0.0, 100.0),
                    parse_reset(w.get("resets_at")),
                ));
            }
        }
    }

    let line = match (five_h, weekly) {
        (Some((p5, r5)), Some((pw, rw))) => QuotaLine {
            label: "5h 额度".into(),
            remaining_pct: p5,
            secondary_label: Some("周".into()),
            secondary_remaining_pct: Some(pw),
            resets_at_ms: crate::model::earliest(r5, rw),
            value_text: None,
        },
        (Some((p5, r5)), None) => QuotaLine {
            label: "5h 额度".into(),
            remaining_pct: p5,
            secondary_label: None,
            secondary_remaining_pct: None,
            resets_at_ms: r5,
            value_text: None,
        },
        (None, Some((pw, rw))) => QuotaLine {
            label: "周额度".into(),
            remaining_pct: pw,
            secondary_label: None,
            secondary_remaining_pct: None,
            resets_at_ms: rw,
            value_text: None,
        },
        (None, None) => return None,
    };

    Some(vec![line])
}
#[test]
fn combined_limits() {
    let lines = parse_response(r#"{"five_hour":{"utilization":80,"resets_at":"1800000000"},"seven_day":{"utilization":55,"resets_at":1700000000000}}"#).unwrap();
    assert_eq!(lines[0].secondary_remaining_pct, Some(45.0));
    assert_eq!(lines[0].resets_at_ms, Some(1700000000000));
}
