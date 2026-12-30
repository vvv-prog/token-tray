use crate::model::{now_ms, ProviderSnapshot, ProviderStatus, QuotaLine};
use crate::providers::{appdata_dir, home_dir};
use crate::winhttp;
use serde_json::Value;

struct GlmCred {
    token: String,
    base: &'static str,
}

fn trusted_base(url: &str) -> Option<&'static str> {
    let (https, host, port, _) = winhttp::parse_url(url.trim()).ok()?;
    if !https || port != 443 {
        return None;
    }
    let host = host.to_ascii_lowercase();
    if host == "bigmodel.cn" || host.ends_with(".bigmodel.cn") {
        Some("https://open.bigmodel.cn")
    } else if host == "z.ai" || host.ends_with(".z.ai") {
        Some("https://api.z.ai")
    } else {
        None
    }
}

// Never forward the key to a URL taken directly from a settings file.
fn config_base(v: &Value) -> Option<&'static str> {
    match v.get("base_url") {
        None => Some("https://api.z.ai"),
        Some(url) => trusted_base(url.as_str()?),
    }
}

fn read_credential() -> Option<GlmCred> {
    let settings = crate::accounts::read("glm")?;
    if settings.source == 1 {
        return Some(GlmCred {
            base: settings.base("glm")?,
            token: settings.key,
        });
    }

    for (key, base) in [
        ("GLM_API_KEY", None),
        ("ZHIPUAI_API_KEY", Some("https://open.bigmodel.cn")),
        ("ZAI_API_KEY", Some("https://api.z.ai")),
    ] {
        if let Ok(token) = std::env::var(key) {
            if token.trim().is_empty() {
                continue;
            }
            let base = match base {
                Some(base) => base,
                None => match std::env::var("GLM_BASE_URL") {
                    Ok(url) => trusted_base(&url)?,
                    Err(std::env::VarError::NotPresent) => "https://api.z.ai",
                    Err(_) => return None,
                },
            };
            return Some(GlmCred {
                token: token.trim().into(),
                base,
            });
        }
    }

    if let Some(ad) = appdata_dir() {
        for dir in ["token-tray", "codenotch"] {
            let p = ad.join(dir).join("glm.json");
            if !p.is_absolute() || std::fs::metadata(&p).is_ok_and(|m| m.len() > 16384) {
                continue;
            }
            if let Ok(raw) = std::fs::read_to_string(p) {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    if let Some(tok) = v.get("api_key").and_then(|x| x.as_str()) {
                        let t = tok.trim();
                        if !t.is_empty() {
                            let base = config_base(&v)?;
                            return Some(GlmCred {
                                token: t.to_string(),
                                base,
                            });
                        }
                    }
                }
            }
        }
    }

    // Check Claude settings.json pointing at z.ai / bigmodel.cn
    if let Some(h) = home_dir() {
        let p = h.join(".claude").join("settings.json");
        if let Ok(raw) = std::fs::read_to_string(p) {
            if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                if let Some(env) = v.get("env") {
                    let base_raw = env
                        .get("ANTHROPIC_BASE_URL")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    if let Some(base) = trusted_base(base_raw) {
                        if let Some(tok) = ["ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_API_KEY"]
                            .iter()
                            .find_map(|k| {
                                env.get(k)?
                                    .as_str()
                                    .map(str::trim)
                                    .filter(|t| !t.is_empty())
                            })
                        {
                            return Some(GlmCred {
                                token: tok.to_string(),
                                base,
                            });
                        }
                    }
                }
            }
        }
    }

    None
}

pub fn is_present() -> bool {
    crate::accounts::read("glm").is_none_or(|s| s.source != 0) || read_credential().is_some()
}

pub fn fetch(prev: Option<ProviderSnapshot>) -> ProviderSnapshot {
    let Some(cred) = read_credential().filter(|c| c.token.bytes().all(|b| b.is_ascii_graphic()))
    else {
        return ProviderSnapshot {
            id: "glm",
            name: "GLM / 智谱",
            status: ProviderStatus::NeedsAuth,
            lines: vec![],
            note: if crate::accounts::read("glm").is_none() {
                "配置错误"
            } else {
                "未配置 GLM 密钥"
            }
            .into(),
            fetched_at_ms: now_ms(),
        };
    };

    static SCOPE: std::sync::LazyLock<super::AccountScope> =
        std::sync::LazyLock::new(Default::default);
    let prev = SCOPE.previous(cred.base, &cred.token, prev);
    let name = if cred.base == "https://open.bigmodel.cn" {
        "GLM (BigModel)"
    } else {
        "GLM (Z.ai)"
    };
    let url = format!("{}/api/monitor/usage/quota/limit", cred.base);
    // Z.ai monitor expects raw token in Authorization header (no "Bearer " prefix)
    if let Ok(resp) = winhttp::request(
        "GET",
        &url,
        &[
            ("Authorization", cred.token.as_str()),
            ("Accept", "application/json"),
            ("User-Agent", "token-tray/0.1 (Windows)"),
        ],
        None,
        12_000,
        false,
    ) {
        if auth_error(resp.status, &resp.body) {
            return ProviderSnapshot {
                id: "glm",
                name,
                status: ProviderStatus::NeedsAuth,
                lines: vec![],
                note: "登录已过期".into(),
                fetched_at_ms: now_ms(),
            };
        }
        if resp.status == 200 {
            if let Some(lines) = parse_response(&resp.body) {
                return ProviderSnapshot {
                    id: "glm",
                    name,
                    status: ProviderStatus::Ok,
                    lines,
                    note: "实时".into(),
                    fetched_at_ms: now_ms(),
                };
            }
        }
    }

    if let Some(mut old) = prev.filter(|s| s.name == name && !s.lines.is_empty()) {
        old.status = ProviderStatus::Stale;
        old.note = "使用上次缓存".into();
        return old;
    }

    ProviderSnapshot {
        id: "glm",
        name,
        status: ProviderStatus::Error,
        lines: vec![],
        note: "未获取到额度".into(),
        fetched_at_ms: now_ms(),
    }
}

fn parse_response(body: &str) -> Option<Vec<QuotaLine>> {
    let v: Value = serde_json::from_str(body).ok()?;
    if v.get("success").is_some_and(|s| s != true)
        || v.get("code").is_some_and(|c| {
            !matches!(c.as_i64(), Some(0 | 200)) && !matches!(c.as_str(), Some("0" | "200"))
        })
    {
        return None;
    }
    let limits = v.pointer("/data/limits")?.as_array()?;
    let mut five_h: Option<(f64, Option<u64>)> = None;
    let mut weekly: Option<(f64, Option<u64>)> = None;

    let mut other = None;
    for l in limits {
        let Some(used_pct) = l.get("percentage").and_then(|x| x.as_f64()) else {
            continue;
        };
        if !(0.0..=100.).contains(&used_pct) {
            continue;
        }
        let rem = 100.0 - used_pct;
        let reset = l.get("nextResetTime").and_then(crate::model::reset_ms);
        let unit = l.get("unit").and_then(|x| x.as_i64());
        let number = l.get("number").and_then(|x| x.as_i64());
        match (unit, number) {
            (Some(3), Some(5)) => five_h = Some((rem, reset)),
            (Some(6), Some(1)) => weekly = Some((rem, reset)),
            _ if other.is_none() => other = Some((rem, reset)),
            _ => {}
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
        (None, None) => {
            let (remaining_pct, resets_at_ms) = other?;
            QuotaLine {
                label: "当前额度".into(),
                remaining_pct,
                resets_at_ms,
                secondary_label: None,
                secondary_remaining_pct: None,
                value_text: None,
            }
        }
    };

    Some(vec![line])
}
#[test]
fn check_origin_and_window() {
    assert!(trusted_base("https://z.ai.example.com/api").is_none());
    assert!(trusted_base("https://example.com/z.ai").is_none());
    assert!(trusted_base("https://API.Z.AI/api").is_some());
    let rows = parse_response(
        r#"{"data":{"limits":[{"percentage":10},{"unit":6,"number":1,"percentage":40}]}}"#,
    )
    .unwrap();
    assert_eq!(rows[0].label, "周额度");
}

#[test]
fn config_only_selects_fixed_https_endpoints() {
    use serde_json::json;
    assert_eq!(config_base(&json!({})), Some("https://api.z.ai"));
    assert_eq!(
        config_base(&json!({"base_url":"https://open.bigmodel.cn/api"})),
        Some("https://open.bigmodel.cn")
    );
    for bad in ["http://api.z.ai", "https://z.ai.example.org", ""] {
        assert!(config_base(&json!({"base_url":bad})).is_none());
    }
    assert!(config_base(&json!({"base_url":false})).is_none());
}

#[test]
fn plan_rejects_invalid_origins_and_failed_envelopes() {
    for url in [
        "https://open.bigmodel.cn:9443",
        "https://open.bigmodel.cn.evil",
        "https://evil@api.z.ai",
        "https://example.org/?url=https://api.z.ai",
    ] {
        assert!(trusted_base(url).is_none());
    }
    for bad in [
        r#"{"data":{"limits":[{"percentage":101}]}}"#,
        r#"{"success":false,"data":{"limits":[{"percentage":99}]}}"#,
        r#"{"code":401,"data":{"limits":[{"percentage":99}]}}"#,
    ] {
        assert!(parse_response(bad).is_none());
    }
}

fn auth_error(status: u16, body: &str) -> bool {
    matches!(status, 401 | 403)
        || (status == 200
            && serde_json::from_str::<Value>(body).ok().is_some_and(|v| {
                let code = &v["code"];
                matches!(code.as_i64(), Some(401 | 403))
                    || matches!(code.as_str(), Some("401" | "403"))
            }))
}
#[test]
fn business_auth_denial_precedes_cache() {
    for code in ["401", "403", r#""401""#, r#""403""#] {
        assert!(auth_error(200, &format!(r#"{{"code":{code}}}"#)));
    }
    assert!(!auth_error(503, ""));
}
