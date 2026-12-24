use crate::model::{now_ms, ProviderSnapshot, ProviderStatus, QuotaLine};
use crate::providers::home_dir;
use crate::winhttp;
use serde_json::Value;
use std::path::PathBuf;

const BILLING_URL: &str = "https://cli-chat-proxy.grok.com/v1/billing?format=credits";

fn auth_path() -> Option<PathBuf> {
    Some(home_dir()?.join(".grok").join("auth.json"))
}

fn read_trusted_token() -> Option<String> {
    let raw = std::fs::read_to_string(auth_path()?).ok()?;
    let map = serde_json::from_str::<Value>(&raw)
        .ok()?
        .as_object()?
        .clone();
    for (k, entry) in map {
        let trusted = k.split("::").next() == Some("https://auth.x.ai")
            || entry.get("oidc_issuer").and_then(|v| v.as_str()) == Some("https://auth.x.ai");
        if !trusted {
            continue;
        }
        if let Some(tok) = entry.get("key").and_then(|v| v.as_str()) {
            if !tok.trim().is_empty() {
                return Some(tok.trim().to_string());
            }
        }
    }
    None
}

pub fn is_present() -> bool {
    read_trusted_token().is_some()
}

pub fn fetch(prev: Option<ProviderSnapshot>) -> ProviderSnapshot {
    let Some(tok) = read_trusted_token() else {
        return ProviderSnapshot {
            id: "grok",
            name: "Grok",
            status: ProviderStatus::NeedsAuth,
            lines: vec![],
            note: "请运行 grok login".into(),
            fetched_at_ms: now_ms(),
        };
    };

    let auth = format!("Bearer {tok}");
    if let Ok(resp) = winhttp::request(
        "GET",
        BILLING_URL,
        &[
            ("Authorization", auth.as_str()),
            ("X-XAI-Token-Auth", "xai-grok-cli"),
            ("Accept", "application/json"),
        ],
        None,
        12_000,
        false,
    ) {
        if resp.status == 200 {
            if let Some((used, reset_ms)) = usage(&resp.body) {
                return ProviderSnapshot {
                    id: "grok",
                    name: "Grok",
                    status: ProviderStatus::Ok,
                    lines: vec![QuotaLine {
                        label: "当前额度".into(),
                        remaining_pct: (100.0 - used).clamp(0.0, 100.0),
                        secondary_label: None,
                        secondary_remaining_pct: None,
                        resets_at_ms: reset_ms,
                        value_text: None,
                    }],
                    note: "实时".into(),
                    fetched_at_ms: now_ms(),
                };
            }
        } else if resp.status == 401 || resp.status == 403 {
            return ProviderSnapshot {
                id: "grok",
                name: "Grok",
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
        id: "grok",
        name: "Grok",
        status: ProviderStatus::Error,
        lines: vec![],
        note: "未获取到额度".into(),
        fetched_at_ms: now_ms(),
    }
}
fn usage(body: &str) -> Option<(f64, Option<u64>)> {
    let v: Value = serde_json::from_str(body).ok()?;
    let cfg = v.get("config")?;
    let reset = cfg
        .pointer("/currentPeriod/end")
        .and_then(crate::model::reset_ms)
        .or_else(|| cfg.get("billingPeriodEnd").and_then(crate::model::reset_ms));
    let used = cfg
        .get("creditUsagePercent")
        .and_then(Value::as_f64)
        .or_else(|| {
            cfg.get("productUsage")?
                .as_array()?
                .iter()
                .find_map(|p| p.get("usagePercent")?.as_f64())
        })?;
    Some((used, reset))
}

#[test]
fn missing_usage_is_not_full_quota() {
    assert_eq!(usage(r#"{"config":{}}"#), None);
    assert_eq!(
        usage(r#"{"config":{"productUsage":[{},{"usagePercent":25}]}}"#),
        Some((25.0, None))
    );
}
