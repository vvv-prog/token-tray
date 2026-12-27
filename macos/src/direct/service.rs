use super::*;
use crate::data::{parse_cli, query};
use std::ffi::CString;

fn grok_key(auth: &Value, at: i64) -> Option<&str> {
    let entries = auth.as_object()?;
    if entries.len() != 1 {
        return None;
    }
    let (name, item) = entries.iter().next()?;
    const ISSUER: &str = "https://auth.x.ai";
    if name.split("::").next() != Some(ISSUER)
        || item.get("oidc_issuer").is_some_and(|v| v != ISSUER)
        || item
            .get("expires_at")
            .is_some_and(|v| timestamp(v).is_none_or(|t| t <= at))
    {
        return None;
    }
    field(&item["key"])
}

fn grok_request() -> Option<(u32, Vec<u8>)> {
    find("grok")?;
    if [
        "GROK_HOME",
        "GROK_CONFIG_DIR",
        "GROK_CLI_CHAT_PROXY_BASE_URL",
        "GROK_API_KEY",
        "XAI_API_KEY",
        "GROK_BASE_URL",
        "XAI_BASE_URL",
    ]
    .iter()
    .any(|key| std::env::var_os(key).is_some())
    {
        return None;
    }
    let auth = serde_json::from_slice(&read(&home().join(".grok/auth.json"), true)?).ok()?;
    let token = grok_key(&auth, now())?;
    let mut headers = List::new();
    headers
        .append(&format!("Authorization: Bearer {token}"))
        .ok()?;
    headers.append("X-XAI-Token-Auth: xai-grok-cli").ok()?;
    headers.append("Accept: application/json").ok()?;
    let mut client = Easy::new();
    client
        .url("https://cli-chat-proxy.grok.com/v1/billing?format=credits")
        .ok()?;
    execute(client, headers, 6)
}

fn grok(body: &Value, at: i64) -> Option<Report> {
    let cfg = &body["config"];
    let used = cfg["creditUsagePercent"]
        .as_f64()
        .filter(|n| (0.0..=100.).contains(n))?;
    let period = &cfg["currentPeriod"];
    let reset =
        timestamp(period.get("end").unwrap_or(&cfg["billingPeriodEnd"])).filter(|t| *t > at)?;
    let label = if period["type"] == "USAGE_PERIOD_TYPE_WEEKLY" {
        "weekly"
    } else {
        "current"
    };
    Some(parse_cli(
        "grok",
        &json!({"status":"ok","period":label,"usedPercent":used,"resetsAt":reset}),
    ))
}

unsafe extern "C" {
    fn agy_listens(pid: i32, port: u16, expected: *const libc::c_char) -> i32;
}

fn agy_request() -> Option<(u32, Vec<u8>)> {
    let exe = find("agy")?.canonicalize().ok()?;
    let path = CString::new(exe.as_os_str().as_encoded_bytes()).ok()?;
    let dir = home().join(".gemini/antigravity-cli/daemon");
    let mut files = dir.read_dir().ok()?.filter_map(Result::ok).filter(|e| {
        let name = e.file_name();
        let name = name.to_string_lossy();
        name.starts_with("cli_") && name.ends_with(".json")
    });
    let file = files.next()?;
    if files.next().is_some() {
        return None;
    }
    let info: Value = serde_json::from_slice(&read(&file.path(), true)?).ok()?;
    let pid = i32::try_from(info["pid"].as_u64()?)
        .ok()
        .filter(|p| *p > 1)?;
    let port = u16::try_from(info["httpPort"].as_u64()?)
        .ok()
        .filter(|p| *p > 1023)?;
    let token = field(&info["csrfToken"])?;
    let mut client = Easy::new();
    client.proxy("").ok()?;
    client.url(&format!("http://127.0.0.1:{port}/exa.language_server_pb.LanguageServerService/RetrieveUserQuotaSummary")).ok()?;
    client.post_fields_copy(br#"{"forceRefresh":true}"#).ok()?;
    let mut headers = List::new();
    headers.append("Content-Type: application/json").ok()?;
    headers
        .append(&format!("x-codeium-csrf-token: {token}"))
        .ok()?;
    // SAFETY: path is NUL terminated and remains alive for this synchronous call.
    if unsafe { agy_listens(pid, port, path.as_ptr()) } != 1 {
        return None;
    }
    execute(client, headers, 4)
}

fn agy(body: &Value, at: i64) -> Option<Report> {
    let mut groups = Vec::new();
    for group in body["response"]["groups"].as_array()? {
        let name = group["displayName"].as_str()?.trim();
        if name.is_empty() {
            return None;
        }
        let mut buckets = Vec::new();
        for b in group["buckets"].as_array()? {
            let window = b["window"]
                .as_str()
                .filter(|w| matches!(*w, "weekly" | "5h"))?;
            let left = b["remainingFraction"]
                .as_f64()
                .filter(|n| (0.0..=1.).contains(n))?;
            let reset = match b.get("resetTime") {
                Some(t) => Some(timestamp(t).filter(|t| *t > at)?),
                None => None,
            };
            buckets.push(json!({"window":window,"remaining_fraction":left,"reset_time":reset}));
        }
        groups.push(json!({"name":name,"buckets":buckets}));
    }
    let r = parse_cli(
        "agy",
        &json!({"status":"SUCCESS","command":{"name":"usage","data":{"groups":groups}}}),
    );
    (!r.lines.is_empty()).then_some(r)
}

pub fn refresh(tool: &str, previous: Option<Report>) -> Report {
    let response = match tool {
        "agy" => agy_request(),
        "grok" => grok_request(),
        _ => None,
    };
    let outcome = response.map_or(Outcome::Cli, |(status, bytes)| {
        parse_response(status, &bytes, |body| {
            if tool == "agy" {
                agy(body, now())
            } else {
                grok(body, now())
            }
        })
    });
    if std::env::args().any(|s| s == "--smoke") {
        trace(tool, &outcome);
    }
    match outcome {
        Outcome::Live(report) => report,
        Outcome::Cli => query(tool),
        Outcome::Limited => {
            let mut stale = previous.unwrap_or_else(|| parse_cli(tool, &Value::Null));
            stale.source = Source::Cached;
            stale
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grok_only_accepts_unambiguous_standard_login() {
        let valid =
            json!({"https://auth.x.ai::test":{"key":"demo","expires_at":"2030-01-01T00:00:00Z"}});
        assert_eq!(grok_key(&valid, 1), Some("demo"));
        assert!(grok_key(&valid, 2_000_000_000).is_none());
        for bad in [
            json!({"https://auth.x.ai.invalid":{"key":"demo"}}),
            json!({"https://auth.x.ai":{"key":"demo","oidc_issuer":"other"}}),
            json!({"https://auth.x.ai":{"key":"demo"},"cursor::session":{"key":"another"}}),
            json!({"https://auth.x.ai":{"key":"bad\r\nheader"}}),
            json!({"https://auth.x.ai":{"key":"demo","expires_at":"invalid"}}),
        ] {
            assert!(grok_key(&bad, 1).is_none());
        }
    }
    #[test]
    fn grok_requires_explicit_credit_usage_and_valid_period() {
        let mut b =
            json!({"config":{"currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","end":100}}});
        assert!(grok(&b, 1).is_none());
        for n in [0., 27.5, 100.] {
            b["config"]["creditUsagePercent"] = json!(n);
            let r = grok(&b, 1).unwrap();
            assert_eq!(r.lines[0].label, "本周");
            assert_eq!(r.lines[0].left, 100. - n);
            assert_eq!(r.lines[0].reset, Some(100));
            assert!(grok(&b, 100).is_none());
        }
        b["config"]["creditUsagePercent"] = json!(101);
        assert!(grok(&b, 1).is_none());
    }
    #[test]
    fn local_service_preserves_groups_and_rejects_partial_data() {
        let buckets = json!([{"window":"weekly","remainingFraction":0.5,"resetTime":100},{"window":"5h","remainingFraction":0.0}]);
        let mut b = json!({"response":{"groups":[{"displayName":"Gemini Models","buckets":buckets},{"displayName":"Claude and GPT models","buckets":buckets}]}});
        let r = agy(&b, 1).unwrap();
        assert_eq!(r.lines.len(), 4);
        assert_eq!(r.lines[0].left, 50.);
        assert_eq!(r.lines[3].label, "Claude / GPT · 5h");
        assert_eq!(r.lines[3].reset, None);
        assert!(agy(&b, 100).is_none());
        for v in [json!(null), json!(1.1), json!(-0.1)] {
            b["response"]["groups"][1]["buckets"][1]["remainingFraction"] = v;
            assert!(agy(&b, 1).is_none());
        }
    }
    #[test]
    fn loopback_port_must_belong_to_expected_executable() {
        let sock = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = sock.local_addr().unwrap().port();
        let pid = std::process::id() as i32;
        let path = CString::new(
            std::env::current_exe()
                .unwrap()
                .canonicalize()
                .unwrap()
                .as_os_str()
                .as_encoded_bytes(),
        )
        .unwrap();
        unsafe {
            assert_eq!(agy_listens(pid, port, path.as_ptr()), 1);
            assert_eq!(agy_listens(pid, port, c"/not/agy".as_ptr()), 0);
            assert_eq!(agy_listens(pid, 0, path.as_ptr()), 0);
        }
    }
}
