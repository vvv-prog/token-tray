use serde_json::Value;
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime as Date, UtcOffset};

pub fn now() -> i64 {
    Date::now_utc().unix_timestamp()
}
pub fn stamp(t: i64) -> String {
    let Ok(d) = Date::from_unix_timestamp(t) else {
        return "—".into();
    };
    let d = d.to_offset(UtcOffset::local_offset_at(d).unwrap_or(UtcOffset::UTC));
    format!(
        "{:02}/{:02}  {:02}:{:02}",
        d.month() as u8,
        d.day(),
        d.hour(),
        d.minute()
    )
}
pub(crate) fn timestamp(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| Some(Date::parse(v.as_str()?, &Rfc3339).ok()?.unix_timestamp()))
}
#[derive(Clone, Debug)]
pub struct Line {
    pub label: String,
    pub left: f64,
    pub reset: Option<i64>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Source {
    #[default]
    Online,
    Local,
    Cached,
}
#[derive(Clone, Default)]
pub struct Report {
    pub source: Source,
    pub name: String,
    pub at: i64,
    pub lines: Vec<Line>,
    pub note: String,
}
// Keep the existing --snapshot and --all output stable.
impl std::fmt::Debug for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Report")
            .field("name", &self.name)
            .field("at", &self.at)
            .field("lines", &self.lines)
            .field("note", &self.note)
            .finish()
    }
}
impl Report {
    pub(crate) fn add(&mut self, label: &str, left: f64, reset: Option<i64>) {
        if (0.0..=100.).contains(&left) {
            self.lines.push(Line {
                label: label.into(),
                left,
                reset,
            })
        }
    }
    pub fn expires_at(&self, line: &Line) -> i64 {
        // A record exactly 15 minutes old is still current.
        let limit = self.at.saturating_add(15 * 60 + 1);
        line.reset.map_or(limit, |reset| reset.min(limit))
    }
    pub fn fresh(&self, line: &Line, t: i64) -> bool {
        self.source == Source::Online && self.at <= t && t < self.expires_at(line)
    }
}
fn parse_event(bytes: &[u8]) -> Option<Report> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let p = &v["payload"];
    let q = &p["rate_limits"];
    if v["type"] != "event_msg" || p["type"] != "token_count" {
        return None;
    }
    parse_limits(q, timestamp(&v["timestamp"])?, Source::Local)
}
pub(crate) fn parse_limits(q: &Value, at: i64, source: Source) -> Option<Report> {
    let key = |local, online| {
        if source == Source::Local {
            local
        } else {
            online
        }
    };
    let id = &q[key("limit_id", "limitId")];
    if !id.is_null() && id != "codex" {
        return None;
    }
    let mut r = Report {
        name: "Codex".into(),
        source,
        at,
        ..Default::default()
    };
    for w in [&q["primary"], &q["secondary"]] {
        if let Some(u) = w[key("used_percent", "usedPercent")].as_f64() {
            let label = match w[key("window_minutes", "windowDurationMins")].as_u64() {
                Some(10080) => "本周".into(),
                Some(300) => "5 小时".into(),
                Some(n) => format!("{n} 分钟"),
                None => "当前".into(),
            };
            r.add(
                &label,
                100. - u,
                timestamp(&w[key("resets_at", "resetsAt")]),
            );
        }
    }
    let c = &q["credits"];
    if c["unlimited"] == true {
        r.note = "积分不限".into()
    } else if let Some(n) = c["balance"]
        .as_f64()
        .or_else(|| c["balance"].as_str()?.parse::<f64>().ok())
        .filter(|v| v.is_finite())
    {
        r.note = format!("积分余额   {n:.2}")
    }
    (!r.lines.is_empty() || !r.note.is_empty()).then_some(r)
}
pub(crate) fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").expect("HOME"))
}
fn tail(path: PathBuf) -> Option<Report> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(512 * 1024)))
        .ok()?;
    let mut buf = Vec::new();
    f.take(512 * 1024).read_to_end(&mut buf).ok()?;
    buf.rsplit(|b| *b == b'\n')
        .filter(|b| b.windows(13).any(|s| s == br#""rate_limits""#))
        .find_map(parse_event)
}
pub fn sessions() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".codex"))
        .join("sessions")
}
pub fn local() -> Report {
    use std::sync::Mutex;
    type Entry = (std::time::SystemTime, PathBuf, Option<Report>);
    static CACHE: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
    let root = sessions();
    let mut files = Vec::new();
    let today = Date::now_utc().date();
    for day in -1..=7 {
        let d = today - time::Duration::days(day);
        let dir = root.join(format!(
            "{}/{:02}/{:02}",
            d.year(),
            d.month() as u8,
            d.day()
        ));
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name();
            let s = name.to_string_lossy();
            if s.starts_with("rollout-")
                && s.ends_with(".jsonl")
                && e.file_type().is_ok_and(|f| f.is_file())
            {
                if let Ok(t) = e.metadata().and_then(|m| m.modified()) {
                    files.push((t, e.path()))
                }
            }
        }
    }
    files.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
    // Only retain parsed quota fields, never raw session text.
    let mut cache = CACHE.lock().unwrap();
    *cache = files
        .into_iter()
        .take(8)
        .map(|(time, path)| {
            let report = match cache.iter().find(|(t, p, _)| *t == time && *p == path) {
                Some(entry) => entry.2.clone(),
                None => tail(path.clone()),
            };
            (time, path, report)
        })
        .collect();
    cache
        .iter()
        .filter_map(|e| e.2.clone())
        .max_by_key(|r| r.at)
        .unwrap_or_else(|| Report {
            name: "Codex".into(),
            note: "未找到近期额度记录".into(),
            ..Default::default()
        })
}
pub fn find(tool: &str) -> Option<PathBuf> {
    #[cfg(test)]
    let dirs = [home().join(".local/bin")];
    #[cfg(not(test))]
    let dirs = [
        home().join(".local/bin"),
        "/opt/homebrew/bin".into(),
        "/usr/local/bin".into(),
        home().join(".cargo/bin"),
    ];
    let kimi = (tool == "kimi").then(|| home().join(".kimi-code/bin"));
    kimi.into_iter()
        .chain(dirs)
        .map(|d| d.join(tool))
        .find(|p| {
            use std::os::unix::fs::PermissionsExt;
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}
pub(crate) fn parse_cli(tool: &str, v: &Value) -> Report {
    let mut r = Report {
        name: if tool == "agy" { "Antigravity" } else { "Grok" }.into(),
        at: now(),
        ..Default::default()
    };
    if tool == "agy" && v["status"] == "SUCCESS" && v["command"]["name"] == "usage" {
        for g in v["command"]["data"]["groups"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let name = match g["name"].as_str() {
                Some("Gemini Models") => "Gemini",
                Some("Claude and GPT models") => "Claude / GPT",
                Some(n) => n,
                None => continue,
            };
            for b in g["buckets"].as_array().into_iter().flatten() {
                let window = match b["window"].as_str() {
                    Some("weekly") => "周",
                    Some("5h") => "5h",
                    _ => continue,
                };
                if let Some(n) = b["remaining_fraction"].as_f64() {
                    r.add(
                        &format!("{name} · {window}"),
                        100. * n,
                        timestamp(&b["reset_time"]),
                    )
                }
            }
        }
    } else if tool == "grok" && v["status"] == "ok" && v["partialFailure"].is_null() {
        if let Some(n) = v["usedPercent"].as_f64() {
            r.add(
                if v["period"] == "weekly" {
                    "本周"
                } else {
                    "当前"
                },
                100. - n,
                timestamp(&v["resetsAt"]),
            )
        }
    }
    if r.lines.is_empty() {
        r.note = "额度不可用，请检查 CLI 登录".into()
    }
    r
}
fn usage(tool: &str) -> Option<Value> {
    serde_json::from_slice(&capture(
        Command::new(find(tool)?).args(["usage", "--json"]),
        20,
    )?)
    .ok()
}

// Bound time and output for both quota and version probes. No shell involved.
pub(crate) fn capture(cmd: &mut Command, seconds: u64) -> Option<Vec<u8>> {
    capture_inner(cmd, seconds, false)
}
pub(crate) fn version_output(cmd: &mut Command) -> Option<Vec<u8>> {
    capture_inner(cmd, 10, true)
}
fn reader(pipe: impl Read + Send + 'static) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if pipe.take(1048577).read_to_end(&mut bytes).is_ok() && bytes.len() <= 1048576 {
            let _ = tx.send(bytes);
        }
    });
    rx
}
fn capture_inner(cmd: &mut Command, seconds: u64, allow_stderr: bool) -> Option<Vec<u8>> {
    let mut child = cmd
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(if allow_stderr {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()
        .ok()?;
    let rx = reader(child.stdout.take()?);
    let err = child.stderr.take().map(reader);
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                let bytes = rx.recv_timeout(Duration::from_secs(1)).ok()?;
                if allow_stderr && bytes.iter().all(u8::is_ascii_whitespace) {
                    return err?.recv_timeout(Duration::from_secs(1)).ok();
                }
                return Some(bytes);
            }
            Ok(Some(_)) => return None,
            Ok(None) if start.elapsed() < Duration::from_secs(seconds) => {
                thread::sleep(Duration::from_millis(100))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}
pub fn query(tool: &str) -> Report {
    parse_cli(tool, &usage(tool).unwrap_or_default())
}
pub fn pct(left: f64, used: bool) -> String {
    let n = if used { 100. - left } else { left };
    if n > 0. && n < 0.1 {
        "<0.1%".into()
    } else if n < 100. && n > 99.9 {
        ">99.9%".into()
    } else {
        format!("{n:.1}%")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn timeout_then_recovery() {
        let mut stalled = Command::new("/bin/sleep");
        assert!(capture(stalled.arg("5"), 1).is_none());
        assert_eq!(
            capture(Command::new("/bin/echo").arg("ok"), 2).unwrap(),
            b"ok\n"
        );
    }
    #[test]
    fn weekly_can_be_primary() {
        let r=parse_event(br#"{"timestamp":"2026-12-25T17:00:00Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"window_minutes":10080,"used_percent":100},"credits":{"balance":"42.123"}}}}"#).unwrap();
        assert_eq!(r.lines[0].label, "本周");
        assert_eq!(r.lines[0].left, 0.);
        assert!(r.note.ends_with("42.12"));
    }
    #[test]
    fn skip_unrelated_events() {
        assert!(parse_event(
            br#"{"type":"event_msg","payload":{"type":"token_count","rate_limits":null}}"#
        )
        .is_none());
        assert!(parse_event(b"{").is_none());
    }
    #[test]
    fn expired_is_not_a_live_warning() {
        let mut r = Report {
            at: 123,
            ..Default::default()
        };
        r.add("week", 1., Some(130));
        r.add("5h", 2., None);
        assert!(r.fresh(&r.lines[0], 129));
        assert!(!r.fresh(&r.lines[0], 130));
        assert!(!r.fresh(&r.lines[1], 1024));
    }
    #[test]
    fn grok_requires_valid_usage() {
        for v in [
            json!({"status":"ok"}),
            json!({"status":"ok","usedPercent":120}),
            json!({"status":"ok","usedPercent":10,"partialFailure":"unknown"}),
        ] {
            assert!(parse_cli("grok", &v).lines.is_empty())
        }
        let r = parse_cli(
            "grok",
            &json!({"status":"ok","usedPercent":8,"period":"weekly","resetsAt":"2026-12-28T02:49:10Z"}),
        );
        assert_eq!(r.lines[0].left, 92.);
        assert_eq!(r.lines[0].reset, Some(1798426150));
    }
    #[test]
    fn agy_keeps_separate_windows() {
        let v = json!({"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini Models","buckets":[{"window":"weekly","remaining_fraction":0.25},{"window":"5h","remaining_fraction":1}]}]}}});
        let r = parse_cli("agy", &v);
        assert_eq!(r.lines.len(), 2);
        assert_eq!(r.lines[0].left, 25.);
        assert_eq!(r.lines[1].left, 100.);
    }
    #[test]
    fn percent_boundaries() {
        assert_eq!(pct(100., true), "0.0%");
        assert_eq!(pct(89., false), "89.0%");
        assert_eq!(pct(87.565, false), "87.6%");
        assert_eq!(pct(0., true), "100.0%");
        assert_eq!(pct(99.99, false), ">99.9%");
        assert_eq!(pct(99.99, true), "<0.1%");
    }
}
