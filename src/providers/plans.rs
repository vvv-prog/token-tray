//! Read-only, fixed-origin APIs. No OAuth store access, region probes or key logging.
use super::appdata_dir;
use crate::{
    model::{earliest, now_ms, reset_ms, ProviderSnapshot, ProviderStatus, QuotaLine, Reading},
    winhttp,
};
use serde_json::Value;

const DS: &str = "https://api.deepseek.com/user/balance";
const CN: &str = "https://api.minimax.cn/backend/account/token_plan/remains_percent";
const GLOBAL: &str = "https://api.minimax.io/backend/account/token_plan/remains_percent";

struct Credential {
    url: &'static str,
    key: String,
}

fn credential(id: &str, key: &str, base: Option<&str>) -> Option<Credential> {
    let key = key.trim();
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    let host = match base {
        Some(url) => {
            let (true, host, 443, _) = winhttp::parse_url(url.trim()).ok()? else {
                return None;
            };
            host.to_ascii_lowercase()
        }
        None if id == "deepseek" => "api.deepseek.com".into(),
        _ => return None,
    };
    let url = match (id, host.as_str()) {
        ("deepseek", "api.deepseek.com") => DS,
        ("minimax", "api.minimax.cn") if !key.starts_with("sk-api-") => CN,
        ("minimax", "api.minimax.io") if !key.starts_with("sk-api-") => GLOBAL,
        _ => return None,
    };
    Some(Credential {
        url,
        key: key.into(),
    })
}

fn read(id: &str) -> Option<Credential> {
    let (key, url) = match id {
        "deepseek" => ("DEEPSEEK_API_KEY", "DEEPSEEK_BASE_URL"),
        "minimax" => ("MINIMAX_PLAN_KEY", "MINIMAX_BASE_URL"),
        _ => return None,
    };
    if let Some(key) = std::env::var_os(key).filter(|v| !v.to_string_lossy().trim().is_empty()) {
        let url = std::env::var_os(url);
        let base = match url.as_ref() {
            Some(s) => Some(s.to_str()?).filter(|s| !s.trim().is_empty()),
            None => None,
        };
        return credential(id, key.to_str()?, base);
    }
    let path = appdata_dir()
        .filter(|p| super::mmx::local(p))?
        .join("token-tray")
        .join(format!("{id}.json"));
    if !path.is_absolute() || std::fs::metadata(&path).ok()?.len() > 16384 {
        return None;
    }
    let v: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    from_json(id, &v)
}
fn from_json(id: &str, v: &Value) -> Option<Credential> {
    let base = match v.get("base_url") {
        Some(Value::Null) => None,
        Some(s) => Some(s.as_str()?),
        None => None,
    };
    credential(id, v["api_key"].as_str()?, base)
}
pub(super) fn present(id: &str) -> bool {
    crate::accounts::read(id).is_none_or(|s| s.source != 0)
        || explicit(id)
        || (id == "minimax" && super::mmx::supported())
}
pub(super) fn deepseek(prev: Option<ProviderSnapshot>) -> ProviderSnapshot {
    fetch("deepseek", prev)
}
pub(super) fn minimax(prev: Option<ProviderSnapshot>) -> ProviderSnapshot {
    fetch("minimax", prev)
}

fn explicit(id: &str) -> bool {
    let var = if id == "minimax" {
        "MINIMAX_PLAN_KEY"
    } else {
        "DEEPSEEK_API_KEY"
    };
    std::env::var_os(var).is_some_and(|v| !v.to_string_lossy().trim().is_empty())
        || appdata_dir()
            .filter(|p| super::mmx::local(p))
            .is_some_and(|p| {
                p.join("token-tray")
                    .join(format!("{id}.json"))
                    .try_exists()
                    .unwrap_or(true)
            })
}
pub(super) fn missing(id: &'static str, note: &str) -> ProviderSnapshot {
    ProviderSnapshot {
        id,
        name: if id == "minimax" {
            "MiniMax"
        } else {
            "DeepSeek"
        },
        status: ProviderStatus::NeedsAuth,
        lines: vec![],
        note: note.into(),
        fetched_at_ms: now_ms(),
    }
}
fn fetch(id: &'static str, prev: Option<ProviderSnapshot>) -> ProviderSnapshot {
    let Some(settings) = crate::accounts::read(id) else {
        return missing(id, "配置错误");
    };
    let cred = match settings.source {
        1 => credential(id, &settings.key, settings.base(id)),
        3 if id == "deepseek" => return super::harness::fetch(),
        3 => return super::mmx::fetch(settings.base(id)),
        0 if id == "minimax" && !explicit(id) => return super::mmx::fetch(None),
        _ => read(id),
    };
    if cred.is_none() {
        return missing(
            id,
            if explicit(id) {
                "配置错误"
            } else {
                "未配置"
            },
        );
    }

    let name = match cred.as_ref().map(|c| c.url) {
        Some(CN) => "MiniMax CN",
        Some(GLOBAL) => "MiniMax Global",
        _ if id == "deepseek" => "DeepSeek API",
        _ => "MiniMax",
    };
    use std::sync::LazyLock;
    static DEEPSEEK: LazyLock<super::AccountScope> = LazyLock::new(Default::default);
    static MINIMAX: LazyLock<super::AccountScope> = LazyLock::new(Default::default);
    let scope = if id == "deepseek" {
        &DEEPSEEK
    } else {
        &MINIMAX
    };
    let prev = cred
        .as_ref()
        .and_then(|c| scope.previous(c.url, &c.key, prev));
    let response = cred.map(|c| {
        winhttp::request(
            "GET",
            c.url,
            &[
                ("Authorization", &format!("Bearer {}", c.key)),
                ("Accept", "application/json"),
            ],
            None,
            12000,
            false,
        )
        .ok()
    });
    let (status, body) = match response.as_ref() {
        Some(Some(r)) => (r.status, r.body.as_str()),
        Some(None) => (0, ""),
        None => (401, ""),
    };
    result(id, name, status, body, prev)
}

pub(super) fn result(
    id: &'static str,
    name: &'static str,
    status: u16,
    body: &str,
    prev: Option<ProviderSnapshot>,
) -> ProviderSnapshot {
    let mut snap = ProviderSnapshot {
        id,
        name,
        status: ProviderStatus::Error,
        lines: vec![],
        note: "未获取到额度".into(),
        fetched_at_ms: now_ms(),
    };
    if matches!(status, 401 | 403) {
        snap.status = ProviderStatus::NeedsAuth;
        snap.note = "登录已过期".into();
        return snap;
    }
    if status == 200 && body.len() <= 256 * 1024 {
        if let Ok(v) = serde_json::from_str::<Value>(body) {
            if id == "minimax"
                && matches!(
                    v["base_resp"]["status_code"].as_i64(),
                    Some(1003 | 1004 | 1016)
                )
            {
                snap.status = ProviderStatus::NeedsAuth;
                snap.note = "登录已过期".into();
                return snap;
            }
            if id == "deepseek"
                && v["is_available"] == false
                && v["balance_infos"].as_array().is_some_and(Vec::is_empty)
            {
                return snap; // No currency or amount to report. Discard older balances.
            }
            let lines = if id == "deepseek" {
                balance(&v, false)
            } else {
                quota(&v)
            };
            if let Some(lines) = lines {
                snap.status = ProviderStatus::Ok;
                snap.lines = lines;
                snap.note = "实时".into();
                return snap;
            }
        }
    }
    if let Some(mut old) = prev.filter(|s| s.id == id && s.name == name && !s.lines.is_empty()) {
        old.status = ProviderStatus::Stale;
        old.note = "使用上次缓存".into();
        return old;
    }
    snap
}

pub(super) fn balance(v: &Value, harness: bool) -> Option<Vec<QuotaLine>> {
    let available = v["is_available"].as_bool()?;
    let list = v["balance_infos"].as_array()?;
    if !(1..=2).contains(&list.len()) {
        return None;
    }
    let mut seen = Vec::new();
    let mut lines = Vec::new();
    for row in list {
        let (currency, threshold) = match row["currency"].as_str()? {
            "CNY" => ("CNY", 10.),
            "USD" => ("USD", 1.),
            _ => return None,
        };
        if seen.contains(&currency) {
            return None;
        }
        seen.push(currency);
        let raw = row["total_balance"].as_str()?;
        if !harness
            && !raw
                .strip_prefix('-')
                .unwrap_or(raw)
                .split('.')
                .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        {
            return None;
        }
        if raw.len() > 24
            || raw.starts_with('+')
            || !raw.bytes().all(|b| b"0123456789+-.eE".contains(&b))
        {
            return None;
        }
        if let Some((_, exp)) = raw.split_once(['e', 'E']) {
            if exp.parse::<i32>().ok()?.unsigned_abs() > 100 {
                return None;
            }
        }
        let amount = raw.parse::<f64>().ok().filter(|n| n.is_finite())?;
        let low = !available || amount < threshold;
        lines.push(QuotaLine {
            label: "API 余额".into(),
            remaining_pct: 0.,
            secondary_label: None,
            secondary_remaining_pct: None,
            resets_at_ms: None,
            value_text: Some(Reading::Balance {
                currency,
                display: format!("{currency} {raw}"),
                low,
            }),
        });
    }
    Some(lines)
}

// https://platform.minimax.io/docs/m-plan/usage-rules
// The published API reports used percentages, unlike the legacy CLI counts.
fn percent(v: &Value) -> Option<f64> {
    let n = if let Some(s) = v.as_str() {
        let s = s.strip_suffix('%').unwrap_or(s);
        if !s.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return None;
        }
        s.parse().ok()?
    } else {
        v.as_f64()?
    };
    (0.0..=100.).contains(&n).then_some(n)
}
fn window(row: &Value, kind: &str) -> Option<(f64, Option<u64>)> {
    let field = |key: &str| row.get(format!("current_{kind}_{key}"));
    let pct = match field("status").map(Value::as_u64) {
        Some(Some(2)) => 0.,
        None | Some(Some(1)) => {
            if let Some(v) = field("remaining_percent").filter(|v| !v.is_null()) {
                percent(v)?
            } else if let Some(v) = field("used_percent").filter(|v| !v.is_null()) {
                100. - percent(v)?
            } else {
                let total = field("total_count")?.as_u64()?;
                let remaining = field("usage_count")?.as_u64()?;
                if total == 0 || remaining > total {
                    return None;
                }
                100. * remaining as f64 / total as f64
            }
        }
        _ => return None,
    };
    let end = if kind == "interval" {
        "end_time"
    } else {
        "weekly_end_time"
    };
    Some((pct, reset_ms(&row[end])))
}

fn quota(v: &Value) -> Option<Vec<QuotaLine>> {
    if v["base_resp"]["status_code"].as_i64() != Some(0) {
        return None;
    }
    let items = v["model_remains"].as_array()?;
    // Avoid summing shared pools or mistaking a video/speech quota for coding.
    let row = items
        .iter()
        .find(|r| r["model_name"] == "general")
        .or_else(|| items.iter().find(|r| r["model_name"] == "MiniMax-M*"))?;
    if row["current_interval_status"] == 3
        && row["current_weekly_status"] == 3
        && row["current_interval_total_count"] == 0
        && row["current_weekly_total_count"] == 0
    {
        return None;
    }
    let current = window(row, "interval");
    let week = window(row, "weekly");
    let unlimited = |kind: &str, label: &str| {
        (row[format!("current_{kind}_status")] == 3).then(|| QuotaLine {
            label: label.into(),
            remaining_pct: 0.,
            secondary_label: None,
            secondary_remaining_pct: None,
            resets_at_ms: None,
            value_text: Some(Reading::Text("∞".into())),
        })
    };
    let extra = unlimited("interval", "5h 额度")
        .into_iter()
        .chain(unlimited("weekly", "周额度"));
    let Some((remaining_pct, reset)) = current.or(week) else {
        let lines: Vec<_> = extra.collect();
        return (!lines.is_empty()).then_some(lines);
    };
    let secondary = current.and(week);
    let mut lines = vec![QuotaLine {
        label: if current.is_some() {
            "5h 额度"
        } else {
            "周额度"
        }
        .into(),
        remaining_pct,
        secondary_label: secondary.map(|_| "周".into()),
        secondary_remaining_pct: secondary.map(|w| w.0),
        resets_at_ms: earliest(reset, secondary.and_then(|w| w.1)),
        value_text: None,
    }];
    lines.extend(extra);
    Some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::{Lang, QuotaMode},
        model::{build_tooltip, overall_min_remaining, LowAlerts},
    };
    use serde_json::json;
    const CASH: &str = r#"{"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"9.99"},{"currency":"USD","total_balance":"1.00"}]}"#;
    const PLAN: &str = r#"{"base_resp":{"status_code":0},"model_remains":[{"model_name":"speech","current_interval_status":1,"current_interval_used_percent":"1%"},{"model_name":"general","current_interval_status":1,"current_interval_used_percent":"17%","current_weekly_status":1,"current_weekly_used_percent":"97%","end_time":1900000000000,"weekly_end_time":1890000000000}]}"#;
    #[test]
    fn credential_boundaries() {
        for (base, url) in [
            ("https://api.minimax.cn/v1", CN),
            ("https://API.minimax.io/", GLOBAL),
        ] {
            assert_eq!(credential("minimax", "test", Some(base)).unwrap().url, url);
            assert!(credential("minimax", "sk-api-dummy", Some(base)).is_none());
            assert!(credential("deepseek", "test", Some(base)).is_none());
        }
        assert_eq!(credential("deepseek", "test", None).unwrap().url, DS);
        assert!(credential("minimax", "test", None).is_none());
        for base in [
            "http://api.minimax.io",
            "https://api.minimax.io.attacker.example",
            "https://evil@api.minimax.cn",
            "https://api.minimax.io:8443",
            "https://api.deepseek.com.evil",
            "https://invalid/#api.deepseek.com",
        ] {
            for id in ["deepseek", "minimax"] {
                assert!(credential(id, "test", Some(base)).is_none());
            }
        }
        assert!(credential("deepseek", "test\r\nInjected: value", None).is_none());
    }
    #[test]
    fn currency_alerts_are_independent_and_never_percentages() {
        let live = |body: &str| result("deepseek", "DeepSeek API", 200, body, None);
        let first = live(CASH);
        assert!(first.low_balance() && first.low_quota().is_none());
        assert_eq!(overall_min_remaining(std::slice::from_ref(&first)), None);
        for lang in crate::i18n::LANGS {
            for mode in [QuotaMode::Used, QuotaMode::Remaining] {
                let tip = build_tooltip(std::slice::from_ref(&first), lang, mode);
                assert!(tip.contains("CNY 9.99") && tip.contains("USD 1.00") && !tip.contains('%'));
            }
        }
        let mut alerts = LowAlerts::default();
        let mut poll = |s| alerts.update(&[s], Lang::En, QuotaMode::Used);
        let notice = poll(first.clone()).unwrap();
        assert!(notice.contains("CNY") && !notice.contains("USD") && !notice.contains('%'));
        for (status, body) in [
            (429, ""),
            (500, ""),
            (0, ""),
            (200, "not json"),
            (200, "{}"),
        ] {
            let old = result(
                "deepseek",
                "DeepSeek API",
                status,
                body,
                Some(first.clone()),
            );
            assert_eq!(old.status, ProviderStatus::Stale);
            assert_eq!(old.fetched_at_ms, first.fetched_at_ms);
            assert!(!old.low_balance() && poll(old).is_none());
            assert!(poll(first.clone()).is_none());
        }
        let both = live(&CASH.replace("1.00", "0.01"));
        let notice = poll(both).unwrap();
        assert!(notice.contains("USD") && !notice.contains("CNY"));
        assert!(poll(live(&CASH.replace("9.99", "10.00"))).is_none());
        assert!(poll(first.clone()).is_some());
        assert!(live(&CASH.replace("true", "false").replace("9.99", "100.00")).low_balance());
        for code in [401, 403] {
            let expired = result("deepseek", "DeepSeek API", code, "", Some(first.clone()));
            assert!(expired.lines.is_empty() && expired.status == ProviderStatus::NeedsAuth);
        }
        for bad in ["NaN", "-inf", "1e3", "1.1.1", "", "0.1 USD"] {
            assert_eq!(
                live(&CASH.replace("9.99", bad)).status,
                ProviderStatus::Error
            );
        }
        for currency in ["USD", "EUR"] {
            assert!(live(&CASH.replace("CNY", currency)).lines.is_empty());
        }
    }
    #[test]
    fn plan_windows_are_not_speech_credits_or_spent_counts() {
        let live = result("minimax", "MiniMax CN", 200, PLAN, None);
        let l = &live.lines[0];
        assert_eq!(
            (l.remaining_pct, l.secondary_remaining_pct, l.resets_at_ms),
            (83., Some(3.), Some(1890000000000))
        );
        assert!(live.low_quota().unwrap().1);
        for code in [1003, 1004, 1016] {
            let body = json!({"base_resp":{"status_code":code}}).to_string();
            let expired = result("minimax", "MiniMax CN", 200, &body, Some(live.clone()));
            assert!(expired.lines.is_empty() && expired.status == ProviderStatus::NeedsAuth);
        }
        let mut scale: Value = serde_json::from_str(PLAN).unwrap();
        scale["model_remains"][1]["current_interval_status"] = json!(3);
        let weekly = quota(&scale).unwrap();
        assert_eq!(weekly[0].label, "周额度");
        assert_eq!(weekly[0].remaining_pct, 3.);
        let other = result("minimax", "MiniMax Global", 500, "", Some(live));
        assert!(other.lines.is_empty());
        for row in [
            json!({"model_name":"video","current_interval_remaining_percent":4}),
            json!({"model_name":"general","current_interval_total_count":0,"current_interval_usage_count":0}),
            json!({"model_name":"general","current_interval_status":1,"current_interval_used_percent":"101%"}),
            json!({"model_name":"general","current_interval_status":3,"current_weekly_status":3,"current_interval_total_count":0,"current_weekly_total_count":0}),
            json!({"model_name":"general","current_weekly_total_count":5,"current_weekly_usage_count":6}),
        ] {
            assert!(quota(&json!({"base_resp":{"status_code":0},"model_remains":[row]})).is_none());
        }
        let mut v: Value = serde_json::from_str(PLAN).unwrap();
        v["base_resp"]["status_code"] = json!(1004);
        assert!(quota(&v).is_none());
        assert_eq!(
            window(&json!({"current_weekly_status":2}), "weekly")
                .unwrap()
                .0,
            0.
        );
    }
    #[test]
    fn fixture_cost() {
        let start = std::time::Instant::now();
        for _ in 0..10000 {
            for (id, body) in [("deepseek", CASH), ("minimax", PLAN)] {
                let s = result(id, id, 200, std::hint::black_box(body), None);
                assert_eq!(s.status, ProviderStatus::Ok);
            }
        }
        println!(
            "20,000 local fixture parses in {:?}; excludes network, UI and child processes",
            start.elapsed()
        );
    }
}

#[test]
fn documented_success_contracts_and_empty_wallet() {
    use serde_json::json;
    // https://api-docs.deepseek.com/api/get-user-balance/
    let ds = json!({"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"110.00","granted_balance":"10.00","topped_up_balance":"100.00"}]});
    let live = result("deepseek", "DeepSeek API", 200, &ds.to_string(), None);
    assert_eq!(live.lines[0].value_text.as_deref(), Some("CNY 110.00"));
    let empty = result(
        "deepseek",
        "DeepSeek API",
        200,
        r#"{"is_available":false,"balance_infos":[]}"#,
        Some(live),
    );
    assert!(empty.lines.is_empty() && empty.status == ProviderStatus::Error);
    // https://platform.minimax.cn/docs/m-plan/usage-rules and .io have identical examples.
    let mut plan = json!({"model_remains":[{"model_name":"general","current_interval_used_percent":"8%","current_interval_total_percent":"100%","current_interval_status":1,"end_time":1796731215319u64,"remains_time":1553506,"current_weekly_used_percent":"19%","current_weekly_total_percent":"100%","current_weekly_status":1,"weekly_end_time":1797274352477u64,"weekly_remains_time":544690664}],"base_resp":{"status_code":0,"status_msg":"success"}});
    for used in [json!("8%"), json!(8), json!("8")] {
        plan["model_remains"][0]["current_interval_used_percent"] = used;
        let live = result("minimax", "MiniMax CN", 200, &plan.to_string(), None);
        let row = &live.lines[0];
        assert_eq!(
            (
                row.remaining_pct,
                row.secondary_remaining_pct,
                row.resets_at_ms
            ),
            (92., Some(81.), Some(1796731215319))
        );
    }
    let cfg = json!({"api_key":"test","base_url":null});
    assert_eq!(from_json("deepseek", &cfg).unwrap().url, DS);
    assert!(from_json("minimax", &cfg).is_none());
}

#[test]
fn decimal_and_null_percentage_boundaries() {
    use serde_json::json;
    for (s, low) in [
        ("0E-16", true),
        (".5", true),
        ("-0.00", true),
        ("10.", false),
        ("1e+3", false),
        ("1e999", false),
        ("NaN", false),
    ] {
        let rows = balance(
            &json!({"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":s}]}),
            true,
        );
        if matches!(s, "1e999" | "NaN") {
            assert!(rows.is_none())
        } else {
            assert_eq!(rows.unwrap()[0].low_balance(), low)
        }
    }
    assert_eq!(
        window(
            &json!({"current_interval_remaining_percent":null,"current_interval_used_percent":null,"current_interval_usage_count":2,"current_interval_total_count":10}),
            "interval"
        ),
        Some((20., None))
    );
}
