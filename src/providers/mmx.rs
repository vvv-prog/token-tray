//! Use the pinned, bundled official npm entry point directly. No shell, PATH
//! executable, login-store reads, automatic key probes or cached CLI balances.
use super::plans::{missing, result};
use crate::model::{ProviderSnapshot, ProviderStatus, QuotaLine, Reading};
use serde_json::Value;
use std::{
    env, fs,
    io::Read,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
const HASH: &str = "c1eb64b129bdca62bca6a6a03fdd93fbcd8163710ee57946bc4f3960b25673a3";
const CN: &str = "https://api.minimax.cn";
const GLOBAL: &str = "https://api.minimax.io";

pub(super) fn local(p: &Path) -> bool {
    use std::path::{Component, Prefix};
    p.is_absolute()
        && matches!(p.components().next(),Some(Component::Prefix(prefix)) if matches!(prefix.kind(),Prefix::Disk(_)))
}
pub fn supported() -> bool {
    node().is_some() && packages().next().and_then(|dir| verify(&dir)).is_some()
}
fn packages() -> impl Iterator<Item = PathBuf> {
    let npm = super::appdata_dir().map(|d| d.join("npm"));
    let dirs = node().and_then(|p| p.parent().map(Path::to_path_buf));
    npm.into_iter()
        .chain(dirs)
        .filter(|d| local(d))
        .map(|d| d.join("node_modules/mmx-cli"))
        .filter(|p| p.join("package.json").is_file())
}
pub fn installed() -> bool {
    packages().next().is_some()
}
fn verify(dir: &Path) -> Option<(PathBuf, fs::File)> {
    if !local(dir) {
        return None;
    }
    let manifest = dir.join("package.json");
    if fs::metadata(&manifest).ok()?.len() > 65536 {
        return None;
    }
    let v: Value = serde_json::from_slice(&fs::read(manifest).ok()?).ok()?;
    if v["name"] != "mmx-cli" || v["version"] != "1.0.31" || v["bin"]["mmx"] != "dist/mmx.mjs" {
        return None;
    }
    let path = dir.join("dist/mmx.mjs").canonicalize().ok()?;
    if path != dir.canonicalize().ok()?.join("dist/mmx.mjs") {
        return None;
    }
    let mut lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .ok()?;
    if lock.metadata().ok()?.len() != 387382 {
        return None;
    }
    let mut bytes = Vec::new();
    lock.read_to_end(&mut bytes).ok()?;
    (crate::update::digest(&bytes)? == HASH).then_some((path, lock))
}
fn node() -> Option<PathBuf> {
    env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .into_iter()
        .chain(super::local_appdata_dir().map(|p| p.join("Programs")))
        .map(|p| p.join("nodejs/node.exe"))
        .find(|p| local(p) && p.is_file())
}
fn site(region: &str, base: &str) -> Option<&'static str> {
    let region = match region.trim().to_ascii_lowercase().as_str() {
        "" => None,
        "global" => Some(GLOBAL),
        "cn" => Some(CN),
        _ => return None,
    };
    let base = match base.trim().to_ascii_lowercase().trim_end_matches('/') {
        "" => None,
        GLOBAL => Some(GLOBAL),
        CN => Some(CN),
        _ => return None,
    };
    if region.is_some() && base.is_some() && region != base {
        return None;
    }
    region.or(base)
}
fn command(node: &Path, script: &Path, base: &str) -> Command {
    let mut c = Command::new(node);
    c.env_clear();
    for var in [
        "SystemRoot",
        "USERPROFILE",
        "LOCALAPPDATA",
        "APPDATA",
        "TEMP",
        "TMP",
    ] {
        if let Some(value) = env::var_os(var) {
            c.env(var, value);
        }
    }
    if let Some(dir) = env::var_os("MMX_CONFIG_DIR") {
        c.env("MMX_CONFIG_DIR", dir);
    }
    c.env("CI", "1")
        .current_dir(node.parent().unwrap_or(node))
        .arg(script)
        .args([
            "quota",
            "show",
            "--output",
            "json",
            "--non-interactive",
            "--region",
            if base == CN { "cn" } else { "global" },
            "--base-url",
            base,
        ]);
    c
}
pub fn fetch(selected: Option<&str>) -> ProviderSnapshot {
    let fail = |note: &str| missing("minimax", note);
    let Some((script, _lock)) = packages().next().and_then(|dir| verify(&dir)) else {
        return fail(if installed() {
            "mmx 不兼容，请用套餐密钥"
        } else {
            "未安装"
        });
    };
    let Some(node) = node() else {
        return fail("未安装");
    };
    if env::var_os("USERPROFILE").is_none_or(|v| !local(Path::new(&v)))
        || env::var_os("MMX_CONFIG_DIR").is_some_and(|v| !v.is_empty() && !local(Path::new(&v)))
    {
        return fail("配置错误");
    }
    let region = env::var("MINIMAX_REGION").unwrap_or_default();
    let url = env::var("MINIMAX_BASE_URL").unwrap_or_default();
    let Some(base) = selected.or_else(|| site(&region, &url)) else {
        return fail("请选择站点");
    };
    let Some(out) = crate::cli::run_bounded(
        command(&node, &script, base),
        Duration::from_secs(12),
        256 * 1024,
    ) else {
        return parse(base, 5, "");
    };
    parse(base, out.code, &out.stdout)
}
fn parse(base: &str, code: i32, body: &str) -> ProviderSnapshot {
    let name = if base == CN {
        "MiniMax CN · mmx"
    } else {
        "MiniMax Global · mmx"
    };
    if code == 3 {
        let mut s = missing("minimax", "未登录");
        s.name = name;
        return s;
    }
    let mut snap = result("minimax", name, if code == 0 { 200 } else { 0 }, body, None);
    if code != 0 || snap.status != ProviderStatus::Error {
        return snap;
    }
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return snap;
    };
    if v["base_resp"]["status_code"] != 0 || v.get("model_remains").is_some() {
        return snap;
    }
    if let Some(amount) = v["available_amount"].as_str().filter(|s| decimal(s)) {
        // No implicit conversion or fabricated currency. Follow the account's own alert switch.
        let low = v["balance_alert_switch"] == true
            && v["balance_alert_threshold"]
                .as_str()
                .filter(|s| decimal(s))
                .is_some_and(|t| amount.parse::<f64>().unwrap() < t.parse::<f64>().unwrap());
        snap.lines.push(QuotaLine {
            label: "API 余额".into(),
            remaining_pct: 0.,
            secondary_label: None,
            secondary_remaining_pct: None,
            resets_at_ms: None,
            value_text: Some(Reading::Balance {
                currency: "mmx",
                display: amount.into(),
                low,
            }),
        });
        snap.status = ProviderStatus::Ok;
        snap.note = "实时".into();
    }
    snap
}
fn decimal(s: &str) -> bool {
    s.len() <= 24
        && s.strip_prefix('-')
            .unwrap_or(s)
            .split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        && s.parse::<f64>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn official_quota_and_balance() {
        let plan = |row: Value| {
            parse(
                CN,
                0,
                &json!({"base_resp":{"status_code":0},"model_remains":[row]}).to_string(),
            )
        };
        let legacy = plan(
            json!({"model_name":"MiniMax-M*","current_interval_total_count":1500,"current_interval_usage_count":228,"end_time":1776373200000u64}),
        );
        assert!((legacy.lines[0].remaining_pct - 15.2).abs() < 0.001);
        assert_eq!(legacy.lines[0].resets_at_ms, Some(1776373200000));
        let row = plan(
            json!({"model_name":"general","current_interval_remaining_percent":99,"current_interval_usage_count":1,"current_interval_total_count":100,"current_weekly_status":3}),
        );
        assert_eq!(row.lines[0].remaining_pct, 99.);
        assert_eq!(row.lines[1].value_text.as_deref(), Some("∞"));
        assert!(row.low_quota().is_none());
        let cash = parse(
            GLOBAL,
            0,
            r#"{"available_amount":"98.00","cash_balance":"0.00","voucher_balance":"98.00","credit_balance":"0.00","owed_amount":"0.00","balance_alert_switch":false,"balance_alert_threshold":"","base_resp":{"status_code":0,"status_msg":"success"}}"#,
        );
        assert_eq!(cash.lines[0].value_text.as_deref(), Some("98.00"));
        assert!(cash.low_quota().is_none() && !cash.low_balance());
        let low = parse(
            CN,
            0,
            r#"{"base_resp":{"status_code":0},"available_amount":"0.05","balance_alert_switch":true,"balance_alert_threshold":"1.00"}"#,
        );
        assert!(low.low_balance() && low.low_quota().is_none());
        assert!(parse(
            CN,
            0,
            r#"{"base_resp":{"status_code":0},"available_amount":"invalid"}"#
        )
        .lines
        .is_empty());
        for code in [3, 4, 5, 6] {
            let s = parse(CN, code, "synthetic-secret");
            assert!(s.lines.is_empty() && !s.note.contains("secret"));
            assert_eq!(s.status == ProviderStatus::NeedsAuth, code == 3)
        }
    }
    #[test]
    fn region_and_child_boundary() {
        assert_eq!(site("cn", ""), Some(CN));
        assert_eq!(site("global", CN), None);
        assert_eq!(site("", "https://evil.invalid"), None);
        assert_eq!(site("", GLOBAL), Some(GLOBAL));
        let c = command(Path::new("C:/node.exe"), Path::new("mmx.mjs"), CN);
        assert!(c
            .get_envs()
            .all(|(k, _)| !k.to_string_lossy().contains("MINIMAX") && k != "NODE_OPTIONS"));
        assert_eq!(
            c.get_args().collect::<Vec<_>>(),
            [
                "mmx.mjs",
                "quota",
                "show",
                "--output",
                "json",
                "--non-interactive",
                "--region",
                "cn",
                "--base-url",
                CN
            ]
        );
    }
    #[test]
    fn bounded_child() {
        let run = |script: &str, ms| {
            let mut c = Command::new(
                PathBuf::from(env::var_os("SystemRoot").unwrap())
                    .join("System32/WindowsPowerShell/v1.0/powershell.exe"),
            );
            c.args(["-NoProfile", "-NonInteractive", "-Command", script]);
            crate::cli::run_bounded(c, Duration::from_millis(ms), 1024)
        };
        assert_eq!(run("exit 3", 6000).unwrap().code, 3);
        assert!(run("'x' * 3000", 6000).is_none());
        assert!(run("Start-Sleep -Seconds 20", 200).is_none());
    }
    #[test]
    #[ignore = "requires isolated official npm fixture in target/research/package"]
    fn official_logged_out() {
        let (script, _lock) =
            verify(&env::current_dir().unwrap().join("target/research/package")).unwrap();
        let mut cmd = command(&node().unwrap(), &script, CN);
        let temp = env::temp_dir().join(format!("mmx-fixture-{}", std::process::id()));
        fs::create_dir(&temp).unwrap();
        for k in [
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "MMX_CONFIG_DIR",
            "HOME",
        ] {
            cmd.env(k, &temp);
        }
        let out = crate::cli::run_bounded(cmd, Duration::from_secs(6), 256 * 1024).unwrap();
        assert_eq!(out.code, 3);
        // Test-only interception in the child. No real account, proxy or network.
        let hook = temp.join("fixture.cjs");
        fs::write(&hook,r#"
let calls=0;
global.fetch=async (url,opts)=>{
 if (++calls!==1 || url!==process.env.EXPECTED+'/v1/token_plan/remains' ||
     opts.headers.Authorization!=='Bearer synthetic' || opts.method!=='GET') process.exit(55);
 return Response.json({base_resp:{status_code:0},model_remains:[{model_name:'general',current_interval_remaining_percent:42}]})
};
process.on('exit',()=>{if(calls!==1)process.exitCode=50});
"#).unwrap();
        for base in [CN, GLOBAL] {
            let cfg = serde_json::json!({"oauth":{"access_token":"synthetic","refresh_token":"fixture","expires_at":"2099-01-01T00:00:00Z","resource_url":base,"region":if base==CN{"cn"}else{"global"}}});
            fs::write(temp.join("config.json"), cfg.to_string()).unwrap();
            let mut cmd = command(&node().unwrap(), &script, base);
            for k in [
                "USERPROFILE",
                "LOCALAPPDATA",
                "APPDATA",
                "MMX_CONFIG_DIR",
                "HOME",
            ] {
                cmd.env(k, &temp);
            }
            cmd.env("EXPECTED", base).env(
                "NODE_OPTIONS",
                format!(
                    "--require=\"{}\"",
                    hook.to_string_lossy().replace('\\', "/")
                ),
            );
            let out = crate::cli::run_bounded(cmd, Duration::from_secs(6), 256 * 1024).unwrap();
            assert_eq!(out.code, 0);
            assert_eq!(
                parse(base, out.code, &out.stdout).lines[0].remaining_pct,
                42.
            );
        }
        fs::remove_dir_all(temp).unwrap();
    }
}

#[test]
fn local_paths_and_untrusted_packages() {
    for s in [
        r"\\server\share",
        "//server/share",
        r"\/server/share",
        r"\\?\C:\cfg",
        r"\\.\C:\cfg",
        "C:rel",
        "relative",
    ] {
        assert!(!local(Path::new(s)))
    }
    assert!(local(Path::new(r"C:\cfg")));
    assert_eq!(site(" CN ", " HTTPS://API.MINIMAX.CN/ "), Some(CN));
    let dir = env::temp_dir().join(format!(
        "mmx-negative-{}-{}",
        std::process::id(),
        crate::model::now_ms()
    ));
    fs::create_dir_all(dir.join("dist")).unwrap();
    for (version, len) in [("1.0.32", 387382), ("1.0.31", 3), ("1.0.31", 387382)] {
        fs::write(
            dir.join("package.json"),
            serde_json::json!({"name":"mmx-cli","version":version,"bin":{"mmx":"dist/mmx.mjs"}})
                .to_string(),
        )
        .unwrap();
        fs::write(dir.join("dist/mmx.mjs"), vec![0; len]).unwrap();
        assert!(verify(&dir).is_none());
    }
    fs::remove_dir_all(dir).unwrap();
}
