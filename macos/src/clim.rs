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
        eprintln!("{e}");
        return 1;
    }
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let doc = document(m, has("--all"));
    if has("--save") && write("status.json", &doc).is_err() {
        eprintln!("无法保存 status.json");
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
                text("policy"),
                text("detail"),
                r["active"]
                    .as_str()
                    .map(|v| format!("· 运行中 {v}"))
                    .unwrap_or_default()
            );
        }
    }
    0
}
pub fn receipt() -> Value {
    manager::read(&dir().join("tokentray-auto.json")).unwrap_or_default()
}
pub fn due() -> bool {
    let t = receipt()["next"].as_i64().unwrap_or_default();
    t <= now() || t > now() + 21660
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
        eprintln!("旧管理器仍在使用，已跳过");
        return 3;
    }
    let Some(_guard) = jobs::lock() else { return 3 };
    if !force && (!crate::automatic() || !due()) {
        return 0;
    }
    let mut actions = Vec::new();
    let (m, msg) = jobs::locked(None, |s| {
        println!("{s}");
        actions.push(s)
    });
    let retry = m.error.is_some()
        || m.rows.iter().any(|r| {
            state(r) == "failed"
                || (r.update
                    && manager::allowed(r.name, true)
                    && jobs::plan(r.name, Some(r)).is_some())
        })
        || msg.contains("未变")
        || msg.contains("暂停");
    let mut doc = document(&m, false);
    let t = now();
    let next = t + if retry { 1800 } else { 21600 };
    let current = m.rows.iter().filter(|r| r.status == "已是最新").count();
    let pending = m.rows.iter().filter(|r| r.update).count();
    let failed = m.rows.iter().filter(|r| state(r) == "failed").count();
    let message = if failed > 0 {
        format!("{failed} 项未确认版本 · 30 分钟后复查")
    } else if retry {
        format!("{} · 30 分钟后复查", m.error.unwrap_or(&msg))
    } else if pending > 0 {
        format!("{current} 项最新 · {pending} 项待处理")
    } else if msg.starts_with("已完成") {
        msg
    } else {
        format!("{current} 项已是最新")
    };
    doc["timestamp"] = json!(t);
    doc["message"] = json!(message);
    doc["next"] = json!(next);
    doc["actions"] = json!(actions);
    println!("{message}");
    if (m.error.is_none() && write("status.json", &doc).is_err())
        || write("tokentray-auto.json", &doc).is_err()
    {
        eprintln!("无法保存自动更新记录");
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
                r#"display notification (item 1 of args) with title "TokenTray · CLI 更新""#,
                "-e",
                "end run",
                &message,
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
        eprintln!("不支持此参数组合。不会绕过版本锁定。");
        return 2;
    }
    let m = manager::check(true);
    if let Some(e) = m.error {
        eprintln!("{e}");
        return 1;
    }
    let mut jobs = jobs::batch(&m);
    if !args.is_empty() && args != ["--all"] {
        jobs.retain(|j| args.iter().any(|v| v == j.name));
        for n in args {
            if !jobs.iter().any(|j| j.name == n)
                && !m.rows.iter().any(|r| r.name == n && r.status == "已是最新")
            {
                eprintln!("{n} 未确认新版或不能自动更新");
                return 2;
            }
        }
    }
    if jobs.is_empty() {
        println!("没有已确认的可更新项");
        return i32::from(m.rows.iter().any(|r| state(r) == "failed"));
    }
    let (_, msg) = jobs::run(Some(jobs), |s| println!("{s}"));
    println!("{msg}");
    i32::from(!msg.starts_with("已完成"))
}
pub fn entry() -> Option<i32> {
    let exe = std::env::args().next().unwrap_or_default();
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--scheduled-check"] {
        return Some(scheduled(false));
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
            println!("clim list|check [--all] [--json] [--save]\nclim update [NAME ...|--auto|--all]  (only verified updates)\nclim config | policy NAME auto|notify|manual | pin NAME [VERSION] | unpin NAME\nclim ignore|unignore NAME | hide-uninstalled on|off | prune | history");
            if matches!(cmd, "help" | "-h" | "--help") {
                0
            } else {
                2
            }
        }
    })
}
