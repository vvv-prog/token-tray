use crate::model::{now_ms, ProviderSnapshot, ProviderStatus, QuotaLine};
use crate::providers::home_dir;
use crate::sqlite::SqliteConn;
use crate::winhttp;
use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
static BACKOFF_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

fn auth_path() -> Option<PathBuf> {
    Some(home_dir()?.join(".codex").join("auth.json"))
}

pub fn is_present() -> bool {
    auth_path().map(|p| p.is_file()).unwrap_or(false)
        || home_dir()
            .map(|h| h.join(".codex").join("sessions").is_dir())
            .unwrap_or(false)
}

pub fn fetch(prev: Option<ProviderSnapshot>) -> ProviderSnapshot {
    let mut throttled = now_ms() < BACKOFF_UNTIL_MS.load(Ordering::Relaxed);
    if let Some((token, account_id)) = (!throttled).then(read_credentials).flatten() {
        let mut hdrs = vec![
            ("Authorization", format!("Bearer {token}")),
            ("Accept", "application/json".to_string()),
            ("Cache-Control", "no-cache, no-store".to_string()),
            ("User-Agent", "token-tray/0.1 (Windows)".to_string()),
        ];
        if !account_id.is_empty() {
            hdrs.push(("ChatGPT-Account-Id", account_id));
        }
        let hdr_refs: Vec<(&str, &str)> = hdrs.iter().map(|(k, v)| (*k, v.as_str())).collect();

        if let Ok(resp) = winhttp::request("GET", USAGE_URL, &hdr_refs, None, 12_000, false) {
            if resp.status == 200 {
                if let Some(lines) = parse_wham_json(&resp.body) {
                    return ProviderSnapshot {
                        id: "codex",
                        name: "Codex",
                        status: ProviderStatus::Ok,
                        lines,
                        note: "实时".into(),
                        fetched_at_ms: now_ms(),
                    };
                }
            } else if resp.status == 429 {
                throttled = true;
                BACKOFF_UNTIL_MS.store(
                    retry_deadline(now_ms(), resp.retry_after_secs),
                    Ordering::Relaxed,
                );
            } else if resp.status == 401 || resp.status == 403 {
                // Fall through to local rollout logs before giving up
                if let Some(lines) = read_rollout_fallback() {
                    return ProviderSnapshot {
                        id: "codex",
                        name: "Codex",
                        status: ProviderStatus::Stale,
                        lines,
                        note: "本地日志 (需重新登录)".into(),
                        fetched_at_ms: now_ms(),
                    };
                }
                return ProviderSnapshot {
                    id: "codex",
                    name: "Codex",
                    status: ProviderStatus::NeedsAuth,
                    lines: vec![],
                    note: "请打开 Codex 刷新登录".into(),
                    fetched_at_ms: now_ms(),
                };
            }
        }
    }

    if throttled {
        if let Some(mut old) = prev.clone().filter(|s| !s.lines.is_empty()) {
            old.status = ProviderStatus::Stale;
            old.note = "限流等待中".into();
            return old;
        }
    }
    // 2. Fallback: read latest rollout-*.jsonl tail (zero network, instant)
    if let Some(lines) = read_rollout_fallback() {
        return ProviderSnapshot {
            id: "codex",
            name: "Codex",
            status: ProviderStatus::Stale,
            lines,
            note: "本地日志".into(),
            fetched_at_ms: now_ms(),
        };
    }

    if let Some(mut old) = prev.filter(|s| !s.lines.is_empty()) {
        old.status = ProviderStatus::Stale;
        old.note = "使用上次缓存".into();
        return old;
    }

    ProviderSnapshot {
        id: "codex",
        name: "Codex",
        status: ProviderStatus::Error,
        lines: vec![],
        note: if throttled {
            "限流等待中"
        } else {
            "未获取到额度"
        }
        .into(),
        fetched_at_ms: now_ms(),
    }
}

fn retry_deadline(now: u64, delay: Option<u64>) -> u64 {
    now.saturating_add(delay.unwrap_or(60).clamp(60, 86400) * 1000)
}

fn read_credentials() -> Option<(String, String)> {
    let raw = std::fs::read_to_string(auth_path()?).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let tokens = v.get("tokens")?;
    let access = tokens.get("access_token")?.as_str()?.trim().to_string();
    if access.is_empty() {
        return None;
    }
    let account_id = tokens
        .get("account_id")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    Some((access, account_id))
}

fn parse_window(w: &Value) -> Option<(f64, Option<u64>)> {
    let used = w.get("used_percent").and_then(|v| v.as_f64())?;
    let remaining = (100.0 - used).clamp(0.0, 100.0);
    let reset_ms = ["reset_at", "resets_at"]
        .iter()
        .find_map(|k| w.get(k).and_then(crate::model::reset_ms))
        .or_else(|| {
            ["reset_after_seconds", "resets_in_seconds"]
                .iter()
                .find_map(|k| {
                    let seconds = w.get(k)?.as_u64()?;
                    now_ms().checked_add(seconds.checked_mul(1000)?)
                })
        });
    Some((remaining, reset_ms))
}

fn format_credits(val: f64) -> String {
    let rounded = val.round() as i64;
    let s = rounded.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if rounded < 0 {
        out.push('-');
    }
    let formatted: String = out.chars().rev().collect();
    format!("{formatted} 积分")
}

fn parse_wham_json(body: &str) -> Option<Vec<QuotaLine>> {
    let v: Value = serde_json::from_str(body).ok()?;
    let mut lines = Vec::new();

    if let Some(rl) = v.get("rate_limit") {
        let primary = rl.get("primary_window").and_then(parse_window);
        let secondary = rl.get("secondary_window").and_then(parse_window);
        let primary_secs = rl
            .get("primary_window")
            .and_then(|w| w.get("limit_window_seconds"))
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let primary_label = if primary_secs >= 604_800 {
            "周额度"
        } else if primary_secs > 0 && primary_secs <= 21_600 {
            "5h 额度"
        } else {
            "当前额度"
        };

        let line = match (primary, secondary) {
            (Some((p, r)), Some((s, rs))) => Some(QuotaLine {
                label: primary_label.into(),
                remaining_pct: p,
                secondary_label: Some("周".into()),
                secondary_remaining_pct: Some(s),
                resets_at_ms: crate::model::earliest(r, rs),
                value_text: None,
            }),
            (Some((p, r)), None) => Some(QuotaLine {
                label: primary_label.into(),
                remaining_pct: p,
                secondary_label: None,
                secondary_remaining_pct: None,
                resets_at_ms: r,
                value_text: None,
            }),
            (None, Some((s, rs))) => Some(QuotaLine {
                label: "周额度".into(),
                remaining_pct: s,
                secondary_label: None,
                secondary_remaining_pct: None,
                resets_at_ms: rs,
                value_text: None,
            }),
            (None, None) => None,
        };
        if let Some(l) = line {
            lines.push(l);
        }
    }

    if let Some(credits) = v.get("credits") {
        let unlimited = credits
            .get("unlimited")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let has_credits = credits
            .get("has_credits")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        if unlimited {
            lines.push(QuotaLine {
                label: "剩余积分".into(),
                remaining_pct: 100.0,
                secondary_label: None,
                secondary_remaining_pct: None,
                resets_at_ms: None,
                value_text: Some("无限".into()),
            });
        } else if has_credits {
            let bal = credits.get("balance").and_then(|b| {
                b.as_f64()
                    .or_else(|| b.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
            });
            if let Some(val) = bal.filter(|v| v.is_finite()) {
                lines.push(QuotaLine {
                    label: "剩余积分".into(),
                    remaining_pct: if val > 0.0 { 100.0 } else { 0.0 },
                    secondary_label: None,
                    secondary_remaining_pct: None,
                    resets_at_ms: None,
                    value_text: Some(crate::model::Reading::Text(format_credits(val))),
                });
            }
        }
    }

    if lines.is_empty() {
        None
    } else {
        Some(lines)
    }
}

fn read_rollout_fallback() -> Option<Vec<QuotaLine>> {
    let db_path = home_dir()?.join(".codex").join("state_5.sqlite");
    let conn = SqliteConn::open_readonly(&db_path, "SELECT 1 FROM threads LIMIT 1").ok()?;
    let paths = conn.query_texts("SELECT rollout_path FROM threads WHERE archived = 0 ORDER BY updated_at_ms DESC LIMIT 8")
        .or_else(|_| conn.query_texts("SELECT rollout_path FROM threads WHERE archived = 0 ORDER BY updated_at DESC LIMIT 8")).ok()?;
    paths
        .into_iter()
        .find_map(|path| read_tail(File::open(path).ok()?))
}

fn read_tail(mut f: File) -> Option<Vec<QuotaLine>> {
    let len = f.metadata().ok()?.len();
    let tail_size = 256 * 1024u64;
    if len > tail_size {
        f.seek(SeekFrom::Start(len - tail_size)).ok()?;
    }
    let mut buf = Vec::new();
    f.take(tail_size).read_to_end(&mut buf).ok()?;
    parse_rollout(&buf)
}

fn parse_rollout(buf: &[u8]) -> Option<Vec<QuotaLine>> {
    for bytes in buf.rsplit(|&b| b == b'\n') {
        let Ok(line) = std::str::from_utf8(bytes) else {
            continue;
        };
        if !line.contains("rate_limits") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let rl = v
            .get("rate_limits")
            .or_else(|| v.get("payload").and_then(|p| p.get("rate_limits")));
        let Some(rl) = rl else { continue };
        let primary = rl.get("primary").and_then(parse_window);
        let secondary = rl.get("secondary").and_then(parse_window);
        if primary.is_some() || secondary.is_some() {
            let weekly = primary.is_none()
                || rl
                    .pointer("/primary/window_minutes")
                    .and_then(Value::as_u64)
                    .is_some_and(|m| m >= 10080);
            let (p, r, s) = match (primary, secondary) {
                (Some((p, r)), Some((s, rs))) => (p, crate::model::earliest(r, rs), Some(s)),
                (Some((p, r)), None) => (p, r, None),
                (None, Some((s, r))) => (s, r, None),
                _ => continue,
            };
            return Some(vec![QuotaLine {
                label: if weekly { "周额度" } else { "5h 额度" }.into(),
                remaining_pct: p,
                secondary_label: s.map(|_| "周".into()),
                secondary_remaining_pct: s,
                resets_at_ms: r,
                value_text: None,
            }]);
        }
    }
    None
}
#[test]
fn retry_and_reset_overflow() {
    assert_eq!(retry_deadline(100, Some(u64::MAX)), 86400100);
    let w = serde_json::json!({"used_percent":10,"reset_after_seconds":u64::MAX});
    assert_eq!(parse_window(&w), Some((90.0, None)));
    assert!(parse_wham_json(r#"{"credits":{"has_credits":true,"balance":"NaN"}}"#).is_none());
    let lines = parse_rollout(br#"{"payload":{"rate_limits":{"secondary":{"used_percent":10,"resets_at":1700000000000}}}}"#).unwrap();
    assert_eq!(lines[0].label, "周额度");
    assert_eq!(lines[0].resets_at_ms, Some(1700000000000));
}
