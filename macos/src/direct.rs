// Read-only usage requests. Never pass login material to a shell, redirect,
// customized endpoint or diagnostic. Leave login renewal to the vendor CLI.
pub mod service;
use crate::data::{find, home, now, parse_limits, timestamp, Report, Source};
use curl::easy::{Easy, List};
use serde_json::{json, Value};
use std::{
    fs::OpenOptions,
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::Duration,
};

#[derive(Clone, Copy)]
pub enum Provider {
    Codex,
    Kimi,
}
pub enum Outcome {
    Live(Report),
    Cli,
    Limited,
}

fn read(path: &Path, private: bool) -> Option<Vec<u8>> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let m = file.metadata().ok()?;
    if !m.is_file()
        || m.len() > 262144
        || (private && (m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o077 != 0))
    {
        return None;
    }
    let mut buf = Vec::new();
    file.take(262145).read_to_end(&mut buf).ok()?;
    (buf.len() <= 262144).then_some(buf)
}

fn standard(p: Provider, config: &toml::Table) -> bool {
    match p {
        Provider::Codex => {
            !config.contains_key("profile")
                && [
                    ("chatgpt_base_url", "https://chatgpt.com/backend-api"),
                    ("cli_auth_credentials_store", "file"),
                    ("model_provider", "openai"),
                ]
                .iter()
                .all(|(k, v)| {
                    config
                        .get(*k)
                        .is_none_or(|x| x.as_str().is_some_and(|s| s.trim_end_matches('/') == *v))
                })
        }
        Provider::Kimi => {
            let Some(provider) = config
                .get("providers")
                .and_then(|v| v.get("managed:kimi-code"))
            else {
                return false;
            };
            let Some(auth) = provider.get("oauth") else {
                return false;
            };
            provider
                .get("base_url")
                .and_then(|v| v.as_str())
                .is_some_and(|v| v.trim_end_matches('/') == "https://api.kimi.com/coding/v1")
                && provider
                    .get("api_key")
                    .is_none_or(|v| v.as_str() == Some(""))
                && auth.get("storage").and_then(|v| v.as_str()) == Some("file")
                && auth
                    .get("key")
                    .and_then(|v| v.as_str())
                    .is_some_and(|v| matches!(v, "oauth/kimi-code" | "kimi-code"))
                && auth
                    .get("oauth_host")
                    .is_none_or(|v| v.as_str() == Some("https://auth.kimi.com"))
        }
    }
}

fn credentials(p: Provider) -> Option<Value> {
    let (dir, file, overrides): (_, _, &[&str]) = match p {
        Provider::Codex => {
            find("codex")?;
            if ["/etc/codex/config.toml", "/etc/codex/requirements.toml"]
                .iter()
                .any(|s| !matches!(Path::new(s).try_exists(), Ok(false)))
            {
                return None;
            }
            (
                crate::data::sessions().parent()?.to_owned(),
                "auth.json",
                &[
                    "CHATGPT_BASE_URL",
                    "OPENAI_BASE_URL",
                    "OPENAI_API_KEY",
                    "CODEX_API_KEY",
                    "CODEX_PROFILE",
                ],
            )
        }
        Provider::Kimi => {
            if find("kimi")? != home().join(".kimi-code/bin/kimi") {
                return None;
            }
            (
                home().join(".kimi-code"),
                "credentials/kimi-code.json",
                &[
                    "KIMI_CODE_HOME",
                    "KIMI_HOME",
                    "KIMI_CODE_BASE_URL",
                    "KIMI_CODE_OAUTH_HOST",
                    "KIMI_OAUTH_HOST",
                    "KIMI_BASE_URL",
                    "KIMI_API_KEY",
                ],
            )
        }
    };
    if overrides
        .iter()
        .any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty()))
    {
        return None;
    }
    let config = dir.join("config.toml");
    let parsed = if config.try_exists().ok()? {
        std::str::from_utf8(&read(&config, false)?)
            .ok()?
            .parse::<toml::Table>()
            .ok()?
    } else {
        toml::Table::new()
    };
    if !standard(p, &parsed) {
        return None;
    }
    serde_json::from_slice(&read(&dir.join(file), true)?).ok()
}

fn field(v: &Value) -> Option<&str> {
    v.as_str()
        .filter(|s| !s.is_empty() && s.len() <= 16384 && s.bytes().all(|b| b.is_ascii_graphic()))
}

fn get(p: Provider, auth: &Value) -> Option<(u32, Vec<u8>)> {
    let (url, token, account) = match p {
        Provider::Codex => {
            if auth["auth_mode"] != "chatgpt" || !auth["OPENAI_API_KEY"].is_null() {
                return None;
            }
            let t = &auth["tokens"];
            (
                "https://chatgpt.com/backend-api/wham/usage",
                field(&t["access_token"])?,
                Some(field(&t["account_id"])?),
            )
        }
        Provider::Kimi => {
            if auth["expires_at"].as_i64()? <= now() + 10 {
                return None;
            }
            (
                "https://api.kimi.com/coding/v1/usages",
                field(&auth["access_token"])?,
                None,
            )
        }
    };
    let mut headers = List::new();
    headers.append("Accept: application/json").ok()?;
    headers.append("Cache-Control: no-store").ok()?;
    headers
        .append(&format!("Authorization: Bearer {token}"))
        .ok()?;
    if let Some(id) = account {
        headers.append(&format!("ChatGPT-Account-Id: {id}")).ok()?;
    }
    let mut client = Easy::new();
    client.url(url).ok()?;
    execute(client, headers, 6)
}

fn execute(mut client: Easy, headers: List, seconds: u64) -> Option<(u32, Vec<u8>)> {
    client.follow_location(false).ok()?;
    client
        .useragent(concat!("TokenTray/", env!("CARGO_PKG_VERSION")))
        .ok()?;
    client.http_headers(headers).ok()?;
    client.connect_timeout(Duration::from_secs(3)).ok()?;
    client.timeout(Duration::from_secs(seconds)).ok()?;
    let mut bytes = Vec::new();
    {
        let mut transfer = client.transfer();
        transfer
            .write_function(|chunk| {
                if bytes.len() + chunk.len() > 262144 {
                    return Ok(0);
                }
                bytes.extend_from_slice(chunk);
                Ok(chunk.len())
            })
            .ok()?;
        transfer.perform().ok()?;
    }
    Some((client.response_code().ok()?, bytes))
}

fn codex(body: &Value, at: i64) -> Option<Report> {
    let limits = &body["rate_limit"];
    let mut normalized = json!({"credits":body["credits"]});
    for (raw, key) in [
        ("primary_window", "primary"),
        ("secondary_window", "secondary"),
    ] {
        let w = &limits[raw];
        if w.is_null() {
            continue;
        }
        let used = w["used_percent"]
            .as_f64()
            .filter(|v| (0.0..=100.).contains(v))?;
        let secs = w["limit_window_seconds"]
            .as_u64()
            .filter(|n| *n > 0 && n % 60 == 0)?;
        let reset = timestamp(&w["reset_at"]).filter(|t| *t > at)?;
        normalized[key] = json!({"usedPercent":used,"windowDurationMins":secs/60,"resetsAt":reset});
    }
    parse_limits(&normalized, at, Source::Online).filter(|r| !r.lines.is_empty())
}

fn kimi(body: &Value, at: i64) -> Option<Report> {
    let mut report = Report {
        name: "Kimi Code".into(),
        at,
        ..Default::default()
    };
    for (key, label) in [
        ("limit_5h", "5 小时"),
        ("limit_7d", "本周"),
        ("limit_month_total", "本月"),
    ] {
        let w = &body["usages"][key];
        if w.is_null() {
            continue;
        }
        let used = w["used_ratio"]
            .as_f64()
            .or_else(|| w["used_ratio"].as_str()?.parse().ok())
            .filter(|n| (0.0..=1.).contains(n))?;
        let reset = timestamp(&w["reset_time"]).filter(|t| *t > at)?;
        report.add(label, 100. - 100. * used, Some(reset));
    }
    (!report.lines.is_empty()).then_some(report)
}

fn decode(p: Provider, status: u32, bytes: &[u8], at: i64) -> Outcome {
    parse_response(status, bytes, |body| match p {
        Provider::Codex => codex(body, at),
        Provider::Kimi => kimi(body, at),
    })
}

fn parse_response(
    status: u32,
    bytes: &[u8],
    parse: impl FnOnce(&Value) -> Option<Report>,
) -> Outcome {
    if status == 429 {
        return Outcome::Limited;
    }
    if status != 200 {
        return Outcome::Cli;
    }
    let Ok(body) = serde_json::from_slice::<Value>(bytes) else {
        return Outcome::Cli;
    };
    parse(&body).map_or(Outcome::Cli, Outcome::Live)
}

pub fn query(p: Provider) -> Outcome {
    let result = credentials(p)
        .and_then(|auth| get(p, &auth))
        .map_or(Outcome::Cli, |(status, bytes)| {
            decode(p, status, &bytes, now())
        });
    if std::env::args().any(|s| s == "--smoke") {
        let provider = match p {
            Provider::Codex => "Codex",
            Provider::Kimi => "Kimi",
        };
        trace(provider, &result);
    }
    result
}

fn trace(provider: &str, result: &Outcome) {
    let route = match result {
        Outcome::Live(_) => "direct",
        Outcome::Cli => "cli",
        Outcome::Limited => "limited",
    };
    println!("quota {provider} {route}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_or_ambiguous_configs_delegate_to_cli() {
        let codex = |s: &str| standard(Provider::Codex, &s.parse().unwrap());
        assert!(codex(""));
        for s in [
            "profile='work'",
            "chatgpt_base_url='https://example.org'",
            "cli_auth_credentials_store='keyring'",
            "model_provider='other'",
        ] {
            assert!(!codex(s));
        }
        let config = r#"[providers."managed:kimi-code"]
base_url="https://api.kimi.com/coding/v1"
oauth={storage="file",key="oauth/kimi-code"}
"#;
        let kimi = |s: &str| standard(Provider::Kimi, &s.parse().unwrap());
        assert!(kimi(config));
        assert!(!kimi(&config.replace("api.kimi.com", "example.org")));
        assert!(!kimi(&config.replace("oauth/kimi-code", "oauth/custom")));
        assert!(!kimi(&config.replace(
            "storage=",
            "oauth_host='https://example.org', storage="
        )));
        assert!(!kimi(""));
    }

    #[test]
    fn reject_bad_headers_expired_login_and_untrusted_files() {
        assert!(field(&json!("a\r\nX: b")).is_none());
        assert!(get(
            Provider::Kimi,
            &json!({"access_token":"expired","expires_at":1})
        )
        .is_none());
        assert!(get(Provider::Codex, &json!({"auth_mode":"apikey"})).is_none());
        let path = std::env::temp_dir().join(format!("tt-private-file-{}", std::process::id()));
        std::os::unix::fs::symlink("/dev/null", &path).unwrap();
        assert!(read(&path, true).is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn codex_direct_keeps_windows_credits_and_zero() {
        let mut v = json!({"rate_limit":{"primary_window":{"used_percent":100,"limit_window_seconds":18000,"reset_at":200},"secondary_window":{"used_percent":1.5,"limit_window_seconds":604800,"reset_at":400}},"credits":{"balance":"2.40"}});
        let report = codex(&v, 100).unwrap();
        assert_eq!(report.lines[0].left, 0.);
        assert_eq!(report.lines[0].label, "5 小时");
        assert_eq!(report.lines[1].label, "本周");
        assert_eq!(report.lines[1].left, 98.5);
        assert!(report.note.ends_with("2.40"));
        v["rate_limit"]["primary_window"]["used_percent"] = json!(101);
        assert!(codex(&v, 100).is_none());
    }

    #[test]
    fn kimi_uses_enforced_windows_only() {
        let v = json!({"usage":{"limit":100,"used":1},"usages":{"limit_5h":{"used_ratio":"0.125","reset_time":"2030-01-01T00:00:00Z"},"limit_month_code":{"used_ratio":1},"limit_month_total":{"used_ratio":0.5,"reset_time":300}}});
        let report = kimi(&v, 100).unwrap();
        assert_eq!(report.lines.len(), 2);
        assert_eq!(report.lines[0].left, 87.5);
        assert_eq!(report.lines[1].label, "本月");
        assert!(kimi(&v, 300).is_none());
    }

    #[test]
    fn no_immediate_retry_on_throttle() {
        for provider in [Provider::Kimi, Provider::Codex] {
            assert!(matches!(decode(provider, 429, b"", 1), Outcome::Limited));
            for code in [200, 301, 401, 403, 500] {
                assert!(matches!(decode(provider, code, b"{}", 1), Outcome::Cli));
            }
        }
    }
}
