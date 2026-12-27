//! CLI fallback uses one short-lived stdio session. Only Codex renews logins.
use crate::data::{find, home, local, now, parse_limits, Report, Source};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

fn response(input: &mut impl BufRead, id: u64) -> Option<Value> {
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let mut msg: Value = serde_json::from_str(&line).ok()?;
        if msg["id"] == id && msg.get("method").is_none() {
            return msg
                .get_mut("result")
                .filter(|v| v.is_object())
                .map(Value::take);
        }
    }
}

fn exchange(input: impl Read, mut out: impl Write) -> Option<Report> {
    let mut input = BufReader::new(input.take(1024 * 1024));
    let init = json!({"id":1,"method":"initialize","params":{"clientInfo":{
        "name":"tokentray","version":env!("CARGO_PKG_VERSION")}}});
    writeln!(out, "{init}").ok()?;
    response(&mut input, 1)?;
    writeln!(out, "{}", json!({"method":"initialized","params":{}})).ok()?;
    writeln!(
        out,
        "{}",
        json!({"id":2,"method":"account/rateLimits/read","params":{}})
    )
    .ok()?;
    let result = response(&mut input, 2)?;
    let limits = result["rateLimitsByLimitId"]
        .get("codex")
        .unwrap_or(&result["rateLimits"]);
    let report = parse_limits(limits, now(), Source::Online)?;
    (!report.lines.is_empty()).then_some(report)
}

fn probe(cmd: &mut Command, timeout: Duration) -> Option<Report> {
    let mut child = cmd
        .current_dir(std::env::temp_dir())
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let input = child.stdout.take().unwrap();
    let output = child.stdin.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(exchange(input, output));
    });
    let report = rx.recv_timeout(timeout);
    // Closing stdin normally stops app-server. Bound shutdown of npm wrappers too.
    if report.is_ok() {
        for _ in 0..25 {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return report.ok().flatten();
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
    // Only the isolated process group started above, never the user's Codex session.
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    let _ = child.wait();
    report.ok().flatten()
}

fn online() -> Option<Report> {
    let mut cmd = Command::new(find("codex")?);
    // Finder's PATH commonly lacks the node interpreter used by npm installs.
    cmd.env(
        "PATH",
        format!(
            "{}/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
            home().display()
        ),
    )
    .args(["app-server", "--listen", "stdio://"]);
    probe(&mut cmd, Duration::from_secs(15))
}

fn fallback(previous: Option<Report>, disk: impl FnOnce() -> Report) -> Report {
    let mut r = previous
        .filter(|p| p.source != Source::Local && !p.lines.is_empty())
        .unwrap_or_else(disk);
    if r.source == Source::Online {
        r.source = Source::Cached;
    }
    if r.lines.is_empty() && r.note == "未找到近期额度记录" {
        r.note = "额度不可用，请检查 CLI 登录".into();
    }
    r
}

pub fn refresh(previous: Option<Report>) -> Report {
    use crate::direct::{self, Outcome, Provider};
    match direct::query(Provider::Codex) {
        Outcome::Live(r) => Some(r),
        Outcome::Cli => online(),
        Outcome::Limited => None,
    }
    .unwrap_or_else(|| fallback(previous, local))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read(result: Value) -> Option<Report> {
        let stream = format!(
            "{}\n{}\n{}\n",
            json!({"id":1,"result":{}}),
            json!({"method":"notice"}),
            json!({"id":2,"result":result})
        );
        let mut out = Vec::new();
        let r = exchange(stream.as_bytes(), &mut out);
        let methods: Vec<_> = out
            .lines()
            .map(|l| serde_json::from_str::<Value>(&l.unwrap()).unwrap()["method"].clone())
            .collect();
        assert_eq!(
            methods,
            ["initialize", "initialized", "account/rateLimits/read"]
        );
        r
    }

    #[test]
    fn selects_codex_and_preserves_windows_and_credits() {
        let r = read(json!({"rateLimits":{"limitId":"other","primary":{"usedPercent":99}},
            "rateLimitsByLimitId":{"codex":{"primary":{"usedPercent":12.5,"windowDurationMins":300,"resetsAt":2000000000},
                "secondary":{"usedPercent":100,"windowDurationMins":10080},"credits":{"balance":"20.30"}}}})).unwrap();
        assert_eq!(r.lines[0].left, 87.5);
        assert_eq!(r.lines[0].reset, Some(2000000000));
        assert_eq!(r.lines[1].label, "本周");
        assert_eq!(r.lines[1].left, 0.);
        assert!(r.note.ends_with("20.30"));
    }
    #[test]
    fn invalid_or_unrelated_results_are_not_live() {
        for q in [
            json!({"limitId":"other","primary":{"usedPercent":13}}),
            json!({"primary":{"usedPercent":101}}),
            json!({"credits":{"unlimited":true}}),
            Value::Null,
        ] {
            assert!(read(json!({"rateLimits":q})).is_none());
        }
        assert!(exchange(&b"{\"id\":1,\"error\":{}}\n"[..], Vec::new()).is_none());
    }
    #[test]
    fn failure_dims_recent_quota_immediately_and_recovery_restores_it() {
        let live =
            read(json!({"rateLimits":{"primary":{"usedPercent":95,"windowDurationMins":10080}}}))
                .unwrap();
        let mut last = None;
        let t = live.at;
        let cached = fallback(Some(live.clone()), || {
            panic!("must not replace with another account's local data")
        });
        assert_eq!(cached.at, t);
        assert_eq!(cached.lines[0].left, 5.);
        assert_eq!(
            crate::status::select(&[Some(cached)], &mut last, t, false).0,
            None
        );
        assert_eq!(last.unwrap().at, t);
        assert!(crate::status::select(&[Some(live)], &mut None, t, false)
            .0
            .is_some());
        let disk = fallback(None, || {
            parse_limits(&json!({"primary":{"used_percent":12}}), t, Source::Local).unwrap()
        });
        assert!(!disk.fresh(&disk.lines[0], t));
    }
    #[test]
    fn stalled_app_server_is_bounded() {
        let mut cmd = Command::new("/bin/sleep");
        assert!(probe(cmd.arg("10"), Duration::from_millis(100)).is_none());
    }
}
