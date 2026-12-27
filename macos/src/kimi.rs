//! Kimi Code v2 owns login renewal. Its fallback JSON web mode issues an
//! ephemeral, loopback-only token. Never persist it or put it on a command line.
use crate::data::{find, now, timestamp, Report, Source};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    process::{Child, Command, Stdio},
    sync::{mpsc, Mutex},
    thread,
    time::Duration,
};

fn parse(body: &Value, at: i64) -> Option<Report> {
    let data = &body["data"];
    if body["code"] != 0 || data["kind"] != "ok" {
        return None;
    }
    let mut report = Report {
        name: "Kimi Code".into(),
        at,
        ..Default::default()
    };
    // monthCode is a breakdown of monthTotal, not a separate quota.
    for (key, label) in [
        ("limit5h", "5 小时"),
        ("limit7d", "本周"),
        ("monthTotal", "本月"),
    ] {
        let entry = &data["quota"]["usages"][key];
        let Some(used) = entry["usedRatio"]
            .as_f64()
            .filter(|n| (0.0..=1.0).contains(n))
        else {
            continue;
        };
        let reset = timestamp(&entry["resetAt"]);
        if !entry["resetAt"].is_null() && reset.is_none() {
            continue;
        }
        report.add(label, 100. - 100. * used, reset);
    }
    (!report.lines.is_empty()).then_some(report)
}

fn port(origin: &str) -> Option<u16> {
    let raw = origin.strip_prefix("http://127.0.0.1:")?;
    raw.strip_suffix('/')
        .unwrap_or(raw)
        .parse()
        .ok()
        .filter(|p| *p != 0)
}

fn read_usage(stdout: impl Read) -> Option<Report> {
    let mut line = String::new();
    BufReader::new(stdout.take(16384))
        .read_line(&mut line)
        .ok()?;
    let ready: Value = serde_json::from_str(&line).ok()?;
    let port = port(ready["origin"].as_str()?)?;
    let token = ready["token"].as_str()?;
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    // Direct TCP avoids proxy settings, redirects and any external HTTP client.
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(12)))
        .ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .ok()?;
    write!(stream,"GET /api/v1/oauth/usage HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nAccept: application/json\r\nConnection: close\r\n\r\n").ok()?;
    let mut response = BufReader::new(stream.take(65536));
    let mut headers = (&mut response).lines();
    let status = headers.next()?.ok()?;
    if status.split_whitespace().nth(1) != Some("200") {
        return None;
    }
    let mut length = None;
    for header in headers {
        let h = header.ok()?;
        if h.is_empty() {
            break;
        }
        let (key, value) = h.split_once(':')?;
        if key.eq_ignore_ascii_case("content-length") {
            length = Some(value.trim().parse::<usize>().ok()?);
        }
    }
    let mut bytes = vec![0; length.filter(|n| *n <= 65536)?];
    response.read_exact(&mut bytes).ok()?;
    parse(&serde_json::from_slice(&bytes).ok()?, now())
}

// The app serializes Kimi queries. Keep a handle so quitting during a
// request also terminates the temporary server, never an existing Kimi CLI.
static SERVER: Mutex<Option<Child>> = Mutex::new(None);
extern "C" fn stop() {
    if let Ok(mut slot) = SERVER.lock() {
        if let Some(mut child) = slot.take() {
            unsafe {
                libc::kill(child.id() as i32, libc::SIGTERM);
            }
            for _ in 0..25 {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    return;
                }
                thread::sleep(Duration::from_millis(20));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
fn online() -> Option<Report> {
    static REGISTER: std::sync::Once = std::sync::Once::new();
    REGISTER.call_once(|| unsafe {
        libc::atexit(stop);
    });
    let stdout = {
        let mut slot = SERVER.lock().ok()?;
        if slot.is_some() {
            return None;
        }
        let mut child = Command::new(find("kimi")?)
            .args([
                "web",
                "--json",
                "--no-open",
                "--port",
                "0",
                "--host",
                "127.0.0.1",
            ])
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdout = child.stdout.take().unwrap();
        *slot = Some(child);
        stdout
    };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(read_usage(stdout));
    });
    let result = rx.recv_timeout(Duration::from_secs(16));
    stop();
    result.ok().flatten()
}

fn fallback(previous: Option<Report>) -> Report {
    if let Some(mut saved) = previous.filter(|p| !p.lines.is_empty()) {
        saved.source = Source::Cached;
        return saved;
    }
    Report {
        name: "Kimi Code".into(),
        note: "额度不可用，请检查 CLI 登录".into(),
        ..Default::default()
    }
}
pub fn refresh(previous: Option<Report>) -> Report {
    use crate::direct::{self, Outcome, Provider};
    match direct::query(Provider::Kimi) {
        Outcome::Live(r) => Some(r),
        Outcome::Cli => online(),
        Outcome::Limited => None,
    }
    .unwrap_or_else(|| fallback(previous))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn report(usages: Value) -> Option<Report> {
        parse(
            &json!({"code":0,"data":{"kind":"ok","quota":{"usages":usages}}}),
            100,
        )
    }

    #[test]
    fn windows_exclude_monthly_breakdown() {
        let r = report(json!({
            "limit5h":{"usedRatio":0.125, "resetAt":"2030-01-01T00:00:00Z"},
            "limit7d":{"usedRatio":0.0},
            "monthTotal":{"usedRatio":1.0},
            "monthCode":{"usedRatio":0.9}
        }))
        .unwrap();
        assert_eq!(r.lines.len(), 3);
        assert_eq!(r.lines[0].reset, Some(1893456000));
        assert_eq!(r.lines[0].left, 87.5);
        assert_eq!(r.lines[1].left, 100.);
        assert_eq!(r.lines[2].left, 0.);
        assert_eq!(r.lines[2].label, "本月");
    }
    #[test]
    fn no_fabricated_limits() {
        assert!(report(
            json!({"monthCode":{"usedRatio":0.5},"limit7d":{"usedRatio":1.3},
            "limit5h":{"usedRatio":-1},"monthTotal":{"usedRatio":0.2,"resetAt":"invalid"}})
        )
        .is_none());
        assert!(parse(&json!({"code":0,"data":{"kind":"error"}}), 100).is_none());
        assert!(fallback(None).lines.is_empty());
    }
    #[test]
    fn failure_keeps_timestamp_and_yields_to_live_sources() {
        let r = report(json!({"limit5h":{"usedRatio":0.99}})).unwrap();
        let cached = fallback(Some(r.clone()));
        assert_eq!(cached.at, 100);
        assert!(!cached.fresh(&cached.lines[0], 101));
        let mut last = None;
        assert_eq!(
            crate::status::select(&[Some(cached.clone())], &mut last, 101, false),
            (None, false)
        );
        assert_eq!(last.as_ref().unwrap().line.left, 1.);
        let mut other = r.clone();
        other.lines[0].left = 95.;
        assert!(
            !crate::status::select(&[Some(cached), Some(other.clone())], &mut last, 101, true).1
        );
        assert_eq!(last.as_ref().unwrap().provider, 1);
        assert!(crate::status::select(&[Some(r), Some(other)], &mut last, 102, true).1);
        assert_eq!(last.unwrap().provider, 0);
    }
    #[test]
    fn ready_endpoint_is_strictly_loopback() {
        assert_eq!(port("http://127.0.0.1:34567"), Some(34567));
        for origin in [
            "http://127.0.0.1:0",
            "http://example.com:80",
            "http://127.0.0.1:80@elsewhere",
            "http://127.0.0.1:80000",
        ] {
            assert_eq!(port(origin), None);
        }
    }
}
