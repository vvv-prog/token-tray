//! Headless command entry points and durable, lock-protected scheduled receipts.
use crate::{
    data::{home, now, stamp},
    jobs,
    manager::{self, Manager, Row},
    settings, TOOLS,
};
use serde_json::{json, Value};
use std::{fs, io::Write, os::unix::fs::OpenOptionsExt, path::PathBuf};
fn dir() -> PathBuf {
    home().join("Library/Application Support/CLIManager")
}
fn write(file: &str, doc: &Value) -> std::io::Result<()> {
    let target = dir().join(file);
    let tmp = dir().join(format!(".{file}.{}.tmp", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| {
        serde_json::to_writer_pretty(&mut f, doc)?;
        f.write_all(b"\n")?;
        f.sync_all()?;
        fs::rename(&tmp, target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
fn state(r: &Row) -> &'static str {
    if r.update {
        return "update";
    }
    if r.status.starts_with("已锁定") {
        return "held";
    }
    match r.status.as_str() {
        "已是最新" | "本机版本较新" => "ok",
        "检查失败" | "版本未知" | "未确认安装路径" => "failed",
        "未联网检查" => "local",
        "与 Grok 共用程序" => "alias",
        _ => "auto",
    }
}
fn iso(t: i64) -> String {
    let d =
        time::OffsetDateTime::from_unix_timestamp(t).unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    let d = d.to_offset(time::UtcOffset::local_offset_at(d).unwrap_or(time::UtcOffset::UTC));
    let off = d.offset().whole_minutes();
    format!(
        "{}-{:02}-{:02}T{:02}:{:02}:{:02}{}{:02}{:02}",
        d.year(),
        d.month() as u8,
        d.day(),
        d.hour(),
        d.minute(),
        d.second(),
        if off < 0 { '-' } else { '+' },
        off.abs() / 60,
        off.abs() % 60
    )
}
fn document(m: &Manager, all: bool) -> Value {
    let cfg = manager::read(&dir().join("config.json")).unwrap_or_default();
    let hide = cfg["hide_uninstalled"].as_bool().unwrap_or(true);
    let mut tools = vec![];
    let mut hidden = 0;
    for &(name, label) in TOOLS {
        let s = &cfg["tools"][name];
        if s["ignore"] == true {
            continue;
        }
        let row = m.rows.iter().find(|r| r.name == name);
        if row.is_none() && hide && !all {
            hidden += 1;
            continue;
        }
        let policy = s["policy"]
            .as_str()
            .or(cfg["default_policy"].as_str())
            .unwrap_or("auto");
        let mut item = json!({"name":name,"label":label,"kind":match name{"gemini-api"=>"api","ego-browser"=>"browser",_=>"ai-agent"},"policy":policy,"pinned":s["pin"],"state":"missing","detail":"未安装","local":null,"latest":null});
        if let Some(r) = row {
            item["state"] = json!(state(r));
            item["local"] = json!((!r.local.is_empty()).then_some(&r.local));
            item["latest"] = json!(r.latest);
            item["active"] = json!(r.active);
            item["detail"] = json!(r.status);
            item["path"] = json!(r.path);
        }
        tools.push(item)
    }
    tools.sort_by_key(|r| r["state"] != "update");
    json!({"checked_at":iso(m.checked),"timestamp":m.checked,"updates":m.rows.iter().filter(|r|r.update).count(),"hide_uninstalled":hide,"hidden_uninstalled":hidden,"tools":tools})
}
fn output(m: &Manager, args: &[String]) -> i32 {
    if let Some(e) = m.error {
        eprintln!("{}", crate::lang::text(e));
        return 1;
    }
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let doc = document(m, has("--all"));
    if has("--save") && write("status.json", &doc).is_err() {
        eprintln!("{}", crate::lang::text("无法保存 status.json"));
        return 1;
    }
    if has("--json") {
        println!("{}", serde_json::to_string_pretty(&doc).unwrap())
    } else {
        for r in doc["tools"].as_array().unwrap() {
            let text = |k: &str| r[k].as_str().unwrap_or("-");
            println!(
                "{:<15} {:<13} {:<13} {:<8} {} {}",
                text("name"),
                text("local"),
                text("latest"),
                match text("policy") {
                    "auto" => crate::lang::pair("自动", "Automatic"),
                    "notify" => crate::lang::pair("仅通知", "Notify only"),
                    "manual" => crate::lang::pair("手动", "Manual"),
                    other => other,
                },
                crate::lang::text(text("detail")),
                r["active"]
                    .as_str()
                    .map(|v| format!("· {} {v}", crate::lang::pair("运行中", "running")))
                    .unwrap_or_default()
            );
        }
    }
    0
}
pub fn receipt() -> Value {
    manager::read(&dir().join("tokentray-auto.json")).unwrap_or_default()
}
const RETRY: i64 = 1800;
const NORMAL: i64 = 21600;
const REQUEST: &str = "tokentray-request";
fn requested() -> bool {
    dir().join(REQUEST).is_file()
}
pub fn request() -> std::io::Result<()> {
    fs::create_dir_all(dir())?;
    match fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(dir().join(REQUEST))
    {
        Ok(file) => file.sync_all(),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && requested() => Ok(()),
        Err(e) => Err(e),
    }
}
pub fn cancel_request() {
    let _ = fs::remove_file(dir().join(REQUEST));
}

// A wake a few seconds before the deadline must not cost another 30 minutes.
// Use the recorded completion time, including receipts from 0.4.0.
fn retry_delay_at(d: &Value, at: i64) -> Option<u64> {
    let next = d["next"].as_i64()?;
    let finished = d["timestamp"].as_i64()?;
    (next.checked_sub(finished) == Some(RETRY) && next > at && at >= finished)
        .then(|| (next - at) as u64)
}
pub fn retry_delay() -> Option<u64> {
    retry_delay_at(&receipt(), now())
}
fn due_at(d: &Value, at: i64) -> bool {
    let next = d["next"].as_i64().unwrap_or_default();
    next <= at || next > at.saturating_add(NORMAL + 60)
}
pub fn due() -> bool {
    requested() || due_at(&receipt(), now())
}

// The optional LaunchAgent wakes twice per hour. Sleep only on a pending
// retry and never with the update lock held. Re-check after sleep/wake.
fn background() -> i32 {
    if !crate::automatic() {
        return 0;
    }
    if !requested() {
        if let Some(delay) = retry_delay() {
            std::thread::sleep(std::time::Duration::from_secs(delay));
        }
    }
    for pass in 0..=3 {
        let result = scheduled(false);
        if result != 3 || pass == 3 || jobs::legacy() || crate::releases::has_pending() {
            return result;
        }
        std::thread::sleep(std::time::Duration::from_secs(10));
    }
    3
}

fn report(m: &Manager, msg: &str) -> (bool, String) {
    let failed = m.rows.iter().filter(|r| state(r) == "failed").count();
    let pending = m.rows.iter().filter(|r| r.update).count();
    let current = m.rows.iter().filter(|r| r.status == "已是最新").count();
    if let Some(error) = m.error {
        return (true, format!("{error} · 30 分钟后复查"));
    }
    if let Some(outcome) = &m.outcome {
        if !outcome.complete() || outcome.unconfirmed > 0 || failed > 0 {
            let extra = if failed > outcome.unconfirmed {
                format!(" · {} 项版本未确认", failed - outcome.unconfirmed)
            } else {
                String::new()
            };
            return (true, format!("{msg}{extra} · 30 分钟后复查"));
        }
        // A release published during installation belongs to a new cycle.
        if outcome.superseded > 0 || pending == 0 {
            return (false, msg.into());
        }
        return (false, format!("{msg} · {pending} 项待处理"));
    }
    if failed > 0 {
        return (true, format!("{failed} 项未确认版本 · 30 分钟后复查"));
    }
    if msg.starts_with("已暂停") {
        return (true, format!("{msg} · 30 分钟后复查"));
    }
    if pending > 0 {
        return (false, format!("{current} 项最新 · {pending} 项待处理"));
    }
    (false, format!("{current} 项已是最新"))
}
pub fn summary() -> String {
    let d = receipt();
    match d["timestamp"].as_i64() {
        Some(t) => format!(
            "{}  ·  {}",
            stamp(t),
            d["message"].as_str().unwrap_or("未确认")
        ),
        None => "等待首次自动检查".into(),
    }
}
pub fn scheduled(force: bool) -> i32 {
    if !force && (!crate::automatic() || !due()) {
        return 0;
    }
    if jobs::legacy() {
        eprintln!("{}", crate::lang::text("旧管理器仍在使用，已跳过"));
        return 3;
    }
    let Some(_guard) = jobs::lock() else {
        if crate::releases::has_pending() {
            eprintln!(
                "{}",
                crate::lang::text(
                    "存在待恢复安装，无法取得锁或文件已被其他程序修改。保留原文件与备份。"
                )
            );
        } else {
            eprintln!("{}", crate::lang::text("更新锁正忙，本次未执行。"));
        }
        return 3;
    };
    if !force && (!crate::automatic() || !due()) {
        return 0;
    }
    cancel_request();
    let mut actions = Vec::new();
    let (m, msg) = jobs::locked(None, |s| {
        println!("{}", crate::lang::text(&s));
        actions.push(s)
    });
    let (retry, message) = report(&m, &msg);
    let mut doc = document(&m, false);
    if let Some(o) = &m.outcome {
        doc["verification"] = json!({"planned":o.attempted,"reached":o.reached,"newer_available":o.superseded,"upstream_unconfirmed":o.unconfirmed});
    }
    let t = now();
    let next = t + if retry { RETRY } else { NORMAL };
    doc["timestamp"] = json!(t);
    doc["message"] = json!(message);
    doc["next"] = json!(next);
    doc["actions"] = json!(actions);
    println!("{}", crate::lang::text(&message));
    if (m.error.is_none() && write("status.json", &doc).is_err())
        || write("tokentray-auto.json", &doc).is_err()
    {
        eprintln!("{}", crate::lang::text("无法保存自动更新记录"));
        return 1;
    }
    // Only local, fixed messages. No remote text is evaluated as AppleScript.
    #[cfg(not(test))]
    if !actions.is_empty() || m.rows.iter().any(|r| r.update && r.policy == "仅通知") {
        let _ = std::process::Command::new("/usr/bin/osascript")
            .args([
                "-e",
                "on run args",
                "-e",
                r#"display notification (item 1 of args) with title (item 2 of args)"#,
                "-e",
                "end run",
                &crate::lang::text(&message),
                &format!("TokenTray · {}", crate::lang::pair("CLI 更新", "Update")),
            ])
            .status();
    }
    i32::from(retry)
}
fn update(args: &[String]) -> i32 {
    if args == ["--auto"] {
        return scheduled(true);
    }
    if args.iter().any(|v| v.starts_with('-') && v != "--all")
        || (args.len() > 1 && args.iter().any(|v| v == "--all"))
    {
        eprintln!(
            "{}",
            crate::lang::text("不支持此参数组合。不会绕过版本锁定。")
        );
        return 2;
    }
    let m = manager::check(true);
    if let Some(e) = m.error {
        eprintln!("{}", crate::lang::text(e));
        return 1;
    }
    let mut jobs = jobs::batch(&m);
    if !args.is_empty() && args != ["--all"] {
        jobs.retain(|j| args.iter().any(|v| v == j.name));
        for n in args {
            if !jobs.iter().any(|j| j.name == n)
                && !m.rows.iter().any(|r| r.name == n && r.status == "已是最新")
            {
                eprintln!(
                    "{n} {}",
                    crate::lang::pair(
                        "未确认新版或不能自动更新",
                        "No verified update or unsupported channel"
                    )
                );
                return 2;
            }
        }
    }
    if jobs.is_empty() {
        println!("{}", crate::lang::text("没有已确认的可更新项"));
        return i32::from(m.rows.iter().any(|r| state(r) == "failed"));
    }
    let (_, msg) = jobs::run(Some(jobs), |s| println!("{}", crate::lang::text(&s)));
    println!("{}", crate::lang::text(&msg));
    i32::from(!msg.starts_with("已完成"))
}
pub fn entry() -> Option<i32> {
    let exe = std::env::args().next().unwrap_or_default();
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--scheduled-check"] {
        return Some(background());
    }
    if std::path::Path::new(&exe)
        .file_name()
        .is_none_or(|n| n != "clim")
        && args.first().is_none_or(|a| a.starts_with('-'))
    {
        return None;
    }
    if let Some(code) = settings::command(&args) {
        return Some(code);
    }
    let cmd = args.first().map(String::as_str).unwrap_or("check");
    let opts = args.get(1..).unwrap_or_default();
    Some(match cmd {
        "list" | "check"
            if opts
                .iter()
                .all(|s| s == "--all" || s == "--json" || (cmd == "check" && s == "--save")) =>
        {
            let _guard = if opts.iter().any(|s| s == "--save") {
                let Some(g) = jobs::lock() else {
                    return Some(3);
                };
                Some(g)
            } else {
                None
            };
            output(&manager::check(cmd == "check"), opts)
        }
        "update" => update(opts),
        "history" => {
            println!("{}", receipt());
            0
        }
        _ => {
            println!("clim list|check [--all] [--json] [--save]\nclim update [NAME ...|--auto|--all]  ({})\nclim config | policy NAME auto|notify|manual | pin NAME [VERSION] | unpin NAME\nclim ignore|unignore NAME | hide-uninstalled on|off | prune | history", crate::lang::pair("仅限已核实的更新","Verified updates only"));
            if matches!(cmd, "help" | "-h" | "--help") {
                0
            } else {
                2
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn early_wakes_use_remaining_delay_not_another_period() {
        let failure = json!({"timestamp":10_000,"next":11_800});
        for seconds in 1..=1800 {
            let at = 11_800 - seconds;
            assert!(!due_at(&failure, at));
            assert_eq!(retry_delay_at(&failure, at), Some(seconds as u64));
        }
        assert!(due_at(&failure, 11800));
        assert_eq!(retry_delay_at(&failure, 11800), None);
        assert_eq!(
            retry_delay_at(&json!({"timestamp":0,"next":21600}), 21599),
            None
        );
        assert!(due_at(&failure, 11801));
    }
    #[test]
    fn target_reached_and_upstream_moved_is_not_a_failed_install() {
        let mut m = Manager {
            outcome: Some(jobs::Outcome {
                attempted: 1,
                reached: 1,
                superseded: 1,
                unconfirmed: 0,
            }),
            ..Default::default()
        };
        assert_eq!(
            report(&m, "target reached, newer available"),
            (false, "target reached, newer available".into())
        );
        let o = m.outcome.as_mut().unwrap();
        o.superseded = 0;
        o.unconfirmed = 1;
        let (retry, text) = report(&m, "target reached, offline");
        assert!(retry && text.contains("target reached"));
        let o = m.outcome.as_mut().unwrap();
        o.unconfirmed = 0;
        o.reached = 0;
        assert!(report(&m, "skipped").0);
    }
}
