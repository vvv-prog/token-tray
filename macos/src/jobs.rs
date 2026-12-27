//! Only fixed, channel-matched commands. Never execute imported config strings.
use crate::{
    data::{find, home},
    manager::{self, Manager, Row},
    TOOLS,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub name: &'static str,
    pub install: bool,
    pub manual: bool,
    program: PathBuf,
    args: Vec<String>,
    original: Option<PathBuf>,
    before: String,
    target: Option<String>,
    release: bool,
}
impl Job {
    pub fn description(&self) -> String {
        if self.release {
            return format!(
                "{}  {} → {} · {}",
                self.name,
                self.before,
                self.target.as_deref().unwrap_or_default(),
                crate::lang::pair("官方发布包校验安装", "Verify and install official release")
            );
        }
        format!("{} {}", self.program.display(), self.args.join(" "))
    }
}
pub fn legacy() -> bool {
    #[cfg(test)]
    if std::env::var_os("TT_TEST_ONLY").is_some() {
        return home()
            .join("Library/LaunchAgents/local.climanager.check.plist")
            .exists();
    }
    home()
        .join("Library/LaunchAgents/local.climanager.check.plist")
        .exists()
        || home()
            .join("Library/LaunchAgents/local.climanager.app.plist")
            .exists()
        || Command::new("/usr/bin/pgrep")
            .stdout(Stdio::null())
            .args(["-x", "CLIManager"])
            .status()
            .is_ok_and(|s| s.success())
}
fn npm(name: &str) -> Option<&'static str> {
    Some(match name {
        "codex" => "@openai/codex",
        "claude" => "@anthropic-ai/claude-code",
        "gemini" => "@google/gemini-cli",
        "qwen" => "@qwen-code/qwen-code",
        "cline" => "cline",
        "copilot" => "@github/copilot",
        "opencode" => "opencode-ai",
        _ => return None,
    })
}
fn npm_matches(bin: &Path, tool: &Path, pkg: &str) -> bool {
    let Some(prefix) = bin.parent().and_then(Path::parent) else {
        return false;
    };
    let dir = prefix.join("lib/node_modules").join(pkg);
    let Some(meta) = manager::read(&dir.join("package.json")) else {
        return false;
    };
    meta["name"] == pkg
        && tool
            .canonicalize()
            .is_ok_and(|p| dir.canonicalize().is_ok_and(|root| p.starts_with(root)))
}
pub fn plan(name: &'static str, row: Option<&Row>) -> Option<Job> {
    if !manager::allowed(name, false) {
        return None;
    }
    let manual = row.is_some_and(|r| {
        r.status == "仅本机版本" && matches!(name, "cursor-agent" | "opencode" | "goose")
    });
    if let Some(r) = row {
        if r.name != name || r.local.is_empty() || (!r.update && !manual) || r.pin.is_some() {
            return None;
        }
    }
    let current = find(name);
    if current.as_deref() != row.map(|r| r.path.as_path()) {
        return None;
    }
    let before = row.map_or_else(String::new, |r| r.local.clone());
    let original = match current.as_ref() {
        Some(p) => Some(p.canonicalize().ok()?),
        None => None,
    };
    let make = |program: PathBuf, args: Vec<&str>| {
        Some(Job {
            name,
            install: row.is_none(),
            manual,
            program,
            args: args.into_iter().map(String::from).collect(),
            original: original.clone(),
            before: before.clone(),
            target: row.and_then(|r| r.latest.clone()),
            release: false,
        })
    };
    if let Some(path) = current.as_ref() {
        if matches!(name, "codex" | "gemini-api")
            && crate::releases::supported(name, path)
            && row?.latest.is_some()
        {
            let mut job = make(path.clone(), vec![])?;
            job.release = true;
            return Some(job);
        }
        if name == "ego-browser" && row?.update && path == &home().join(".local/bin/ego-browser") {
            let updater=home().join("Library/Application Support/Citro Labs/EgoUpdater/Current/EgoUpdater.app/Contents/MacOS/EgoUpdater");
            if !updater.is_file() {
                return None;
            }
            return make(updater, vec!["--wake-all"]);
        }
    }
    if let Some(pkg) = npm(name) {
        if let Some(bin) = find("npm") {
            if current.is_none() || current.as_ref().is_some_and(|p| npm_matches(&bin, p, pkg)) {
                if name == "opencode" && row.is_some_and(|r| !r.local.starts_with("1.")) {
                    return None;
                }
                let target = match row {
                    Some(r) => format!("{pkg}@{}", r.latest.as_deref()?),
                    None => pkg.to_string(),
                };
                return make(bin, vec!["install", "-g", &target]);
            }
        }
    }
    if matches!(name, "kimi" | "aider") {
        let pkg = if name == "kimi" {
            "kimi-cli"
        } else {
            "aider-chat"
        };
        let bin = find("uv")?;
        if let Some(p) = &original {
            let root = home()
                .join(".local/share/uv/tools")
                .join(pkg)
                .canonicalize()
                .ok()?;
            if !p.starts_with(root) {
                return None;
            }
            return make(bin, vec!["tool", "upgrade", pkg]);
        }
        return make(bin, vec!["tool", "install", pkg]);
    }
    let path = current?;
    if path.parent() != Some(home().join(".local/bin").as_path()) {
        return None;
    }
    let arg = match name {
        "grok" | "agy" | "claude" | "copilot" | "cursor-agent" => "update",
        "opencode" => "upgrade",
        _ => return None,
    };
    if name == "cursor-agent" && find("grok").and_then(|p| p.canonicalize().ok()) == original {
        return None;
    }
    make(path, vec![arg])
}
pub fn batch(m: &Manager) -> Vec<Job> {
    m.rows
        .iter()
        .filter(|r| r.update)
        .filter_map(|r| plan(r.name, Some(r)))
        .collect()
}
pub fn catalog() -> Vec<&'static str> {
    TOOLS
        .iter()
        .map(|t| t.0)
        .filter(|name| find(name).is_none())
        .collect()
}
pub fn homepage(name: &str) -> &'static str {
    match name {
        "agy" => "https://antigravity.google",
        "grok" => "https://docs.grok.com/build/overview#install",
        "codex" => "https://github.com/openai/codex",
        "gemini" => "https://github.com/google-gemini/gemini-cli",
        "gemini-api" => "https://github.com/google-gemini/gemini-api-cli",
        "claude" => "https://claude.com/product/claude-code",
        "opencode" => "https://opencode.ai",
        "qwen" => "https://github.com/QwenLM/qwen-code",
        "aider" => "https://aider.chat",
        "copilot" => "https://github.com/features/copilot/cli",
        "kimi" => "https://github.com/MoonshotAI/kimi-cli",
        "cline" => "https://cline.bot",
        "cursor-agent" => "https://cursor.com",
        "goose" => "https://block.github.io/goose",
        _ => "https://github.com/vvv-prog/token-tray",
    }
}
pub(crate) fn lock() -> Option<crate::settings::Guard> {
    let dir = home().join("Library/Application Support/CLIManager");
    fs::create_dir_all(&dir).ok()?;
    let guard = crate::settings::lock(&dir.join("clim.lock")).ok()?;
    crate::releases::recover_pending().then_some(guard)
}
fn signed_agy(path: &Path) -> bool {
    if path != home().join(".local/bin/agy") || path.is_symlink() {
        return false;
    }
    #[cfg(test)]
    if std::env::var_os("TT_TEST_ONLY").is_some() {
        return path.is_file();
    }
    crate::data::capture(Command::new("/usr/bin/codesign")
        .args(["--verify","--strict",r#"-R=anchor apple generic and certificate leaf[subject.OU] = "EQHXZ8M8AV" and identifier "cli""#])
        .arg(path),15).is_some()
}
fn execute(job: &Job) -> bool {
    if matches!(job.name, "ego-browser" | "grok") {
        let requirement = if job.name == "grok" {
            r#"-R=anchor apple generic and certificate leaf[subject.OU] = "5Y6N3AJ54S""#
        } else {
            r#"-R=anchor apple generic and certificate leaf[subject.OU] = "JGQLC6YQYJ" and identifier "com.citrolabs.EgoUpdater""#
        };
        let verify = || {
            crate::data::capture(
                Command::new("/usr/bin/codesign")
                    .args(["--verify", "--strict", requirement])
                    .arg(&job.program),
                20,
            )
            .is_some()
        };
        #[cfg(not(test))]
        if !verify() {
            return false;
        }
        #[cfg(test)]
        if std::env::var_os("TT_TEST_ONLY").is_none() && !verify() {
            return false;
        }
    }
    if job.release {
        return job
            .target
            .as_ref()
            .is_some_and(|v| crate::releases::install(job.name, v, &job.program));
    }
    if job.name == "agy" && !signed_agy(&job.program) {
        return false;
    }
    let mut command = Command::new(&job.program);
    let Ok(mut child) = command
        .args(&job.args)
        .current_dir(std::env::temp_dir())
        .env(
            "PATH",
            format!(
                "{}/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
                home().display()
            ),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if start.elapsed() < Duration::from_secs(900) => {
                std::thread::sleep(Duration::from_millis(350))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}
// The release feed is mutable. Verify the target captured before execution
// independently of whether the *next* check already sees another release.
#[derive(Debug, Eq, PartialEq)]
enum Verified {
    Complete,
    NewRelease,
    FeedUnavailable,
}

fn verify(job: &Job, row: &Row) -> Option<Verified> {
    if row.name != job.name
        || row.local.is_empty()
        || (!job.install && !manager::newer(&row.local, &job.before))
        || (job.name == "agy" && !signed_agy(&row.path))
    {
        return None;
    }
    if job.install || job.manual {
        return Some(Verified::Complete);
    }
    let target = job.target.as_deref()?;
    if row.local != target && !manager::newer(&row.local, target) {
        return None;
    }
    Some(match row.latest.as_deref() {
        Some(latest) if manager::newer(latest, &row.local) => Verified::NewRelease,
        Some(latest) if latest == row.local || manager::newer(&row.local, latest) => {
            Verified::Complete
        }
        _ if row.status == "检查失败" => Verified::FeedUnavailable,
        _ => return None, // e.g. unverified ego-browser install path
    })
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub attempted: usize,
    pub reached: usize,
    pub superseded: usize,
    pub unconfirmed: usize,
}
impl Outcome {
    pub fn complete(&self) -> bool {
        self.reached == self.attempted
    }
}
pub fn run(request: Option<Vec<Job>>, progress: impl Fn(String)) -> (Manager, String) {
    let Some(_guard) = lock() else {
        return (
            Manager {
                error: Some("更新正在进行或恢复未完成"),
                ..Default::default()
            },
            "更新锁或恢复检查未通过，未执行".into(),
        );
    };
    locked(request, progress)
}
pub(crate) fn locked(
    request: Option<Vec<Job>>,
    mut progress: impl FnMut(String),
) -> (Manager, String) {
    let daily = request.is_none();
    let snapshot = manager::check(true);
    if snapshot.error.is_some() || (daily && legacy()) {
        return (snapshot, "已暂停，请检查配置或旧管理器".into());
    }
    let jobs = request.unwrap_or_else(|| {
        batch(&snapshot)
            .into_iter()
            .filter(|j| manager::allowed(j.name, true))
            .collect()
    });
    if jobs.is_empty() {
        return (snapshot, "没有可自动更新的项目".into());
    }
    let mut completed = Vec::new();
    for (idx, job) in jobs.iter().enumerate() {
        let row = snapshot.rows.iter().find(|r| r.name == job.name);
        if plan(job.name, row).as_ref() != Some(job)
            || !manager::allowed(job.name, daily)
            || (daily && (job.install || job.manual || legacy()))
        {
            continue;
        }
        progress(format!(
            "{}/{}  正在{} {}",
            idx + 1,
            jobs.len(),
            if job.install { "安装" } else { "更新" },
            job.name
        ));
        if execute(job) {
            completed.push(job)
        }
    }
    progress("正在复查安装结果…".into());
    let mut result = manager::check(true);
    let mut count = 0;
    let mut newer = 0;
    let mut unavailable = 0;
    for job in completed {
        let Some(verified) = result.rows.iter().find_map(|r| verify(job, r)) else {
            continue;
        };
        count += 1;
        match verified {
            Verified::Complete => (),
            Verified::NewRelease => newer += 1,
            Verified::FeedUnavailable => unavailable += 1,
        }
    }
    let mut msg = if count == jobs.len() {
        format!("已完成并核验 {count} 项")
    } else {
        format!(
            "已核验 {count}/{} 项 · 其余未达目标、失败或跳过",
            jobs.len()
        )
    };
    if newer > 0 {
        msg.push_str(&format!(" · {newer} 项上游又有新版"));
    }
    if unavailable > 0 {
        msg.push_str(&format!(" · {unavailable} 项上游未确认"));
    }
    result.outcome = Some(Outcome {
        attempted: jobs.len(),
        reached: count,
        superseded: newer,
        unconfirmed: unavailable,
    });
    (result, msg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    fn fake(dir: &Path, name: &str, body: &str) {
        let p = dir.join(name);
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[test]
    fn isolated_jobs() {
        if std::env::var_os("TT_TEST_ONLY").is_none() {
            let tmp = std::env::temp_dir().join(format!(
                "tt-check-{}-{}",
                std::process::id(),
                crate::data::now()
            ));
            fs::create_dir(&tmp).unwrap();
            let status = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "jobs::tests::isolated_jobs"])
                .env("HOME", &tmp)
                .env("TT_TEST_ONLY", &tmp)
                .status()
                .unwrap();
            fs::remove_dir_all(tmp).unwrap();
            assert!(status.success());
            return;
        }
        let root = home();
        assert_eq!(
            root,
            PathBuf::from(std::env::var_os("TT_TEST_ONLY").unwrap())
        );
        assert!(root.starts_with(std::env::temp_dir()));
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        let bin = root.join(".local/bin");
        fs::create_dir_all(&bin).unwrap();
        for id in ["claude", "grok"] {
            fs::write(root.join(format!("{id}.release")), "2.0.0").unwrap();
            fs::write(root.join(id), "1.0.0").unwrap();
            fake(
                &bin,
                id,
                r#"name=${0##*/}
 if [ "$1" = "--version" ]; then cat "$HOME/$name"; exit; fi
 [ "$1" = update ] || exit 23
 echo 2.0.0 > "$HOME/$name""#,
            );
        }
        let report = manager::check(true);
        let list = batch(&report);
        assert_eq!(list.len(), 2);
        let lockfile = lock().unwrap();
        assert!(lock().is_none());
        crate::clim::request().unwrap();
        crate::clim::request().unwrap();
        assert_eq!(crate::clim::scheduled(true), 3);
        assert!(root
            .join("Library/Application Support/CLIManager/tokentray-request")
            .is_file());
        drop(lockfile);
        let config = root.join("Library/Application Support/CLIManager/config.json");
        fs::write(
            &config,
            r#"{"tools":{"grok":{"pin":"1.0.0"},"claude":{"policy":"notify"}}}"#,
        )
        .unwrap();
        assert_eq!(batch(&manager::check(true)).len(), 1);
        assert!(!manager::allowed("claude", true));
        let (_, msg) = run(Some(list), |_| {});
        assert!(msg.contains("1/2"));
        assert_eq!(fs::read_to_string(root.join("grok")).unwrap(), "1.0.0");
        fs::write(&config, "{}").unwrap();
        fs::write(root.join("claude"), "1.0.0").unwrap();
        let (_, msg) = run(Some(batch(&manager::check(true))), |_| {});
        assert!(msg.contains("核验 2 项"));
        fake(
            &bin,
            "uv",
            r#"[ "$1 $2 $3" = "tool install kimi-cli" ] || exit 1
 printf '#!/bin/sh\necho 1.0.0\n' > "$HOME/.local/bin/kimi"
 chmod +x "$HOME/.local/bin/kimi""#,
        );
        let (_, msg) = run(Some(vec![plan("kimi", None).unwrap()]), |_| {});
        assert!(msg.contains("核验 1 项"));
        let (_, msg) = run(Some(vec![plan("aider", None).unwrap()]), |_| {});
        assert!(msg.contains("0/1"));
        assert!(plan("gemini-api", None).is_none());
        // A release race during the updater, not before plan validation.
        fake(
            &bin,
            "grok",
            r#"if [ "$1" = "--version" ]; then cat "$HOME/grok"; exit; fi
[ "$1" = update ] || exit 23
cp "$HOME/grok.installed" "$HOME/grok"
if [ -f "$HOME/grok.next" ]; then
    cp "$HOME/grok.next" "$HOME/grok.release"
else
    rm "$HOME/grok.release"
fi"#,
        );
        let race = |installed: &str, remote: Option<&str>| {
            fs::write(root.join("grok"), "1.0.0").unwrap();
            fs::write(root.join("grok.release"), "2.0.0").unwrap();
            fs::write(root.join("grok.installed"), installed).unwrap();
            let next = root.join("grok.next");
            if let Some(v) = remote {
                fs::write(next, v).unwrap()
            } else if next.exists() {
                fs::remove_file(next).unwrap()
            }
            let jobs = batch(&manager::check(true));
            assert_eq!(jobs.len(), 1);
            assert_eq!(jobs[0].name, "grok");
            let (m, msg) = run(Some(jobs), |_| {});
            (m.rows.into_iter().find(|r| r.name == "grok").unwrap(), msg)
        };
        let (row, msg) = race("2.0.0", Some("2.1.0"));
        assert_eq!(msg, "已完成并核验 1 项 · 1 项上游又有新版");
        assert!(row.update);
        assert_eq!(row.latest.as_deref(), Some("2.1.0"));
        let (row, msg) = race("2.0.0", None);
        assert_eq!(msg, "已完成并核验 1 项 · 1 项上游未确认");
        assert_eq!(row.status, "检查失败");
        let (_, msg) = race("1.9.0", Some("1.9.0"));
        assert!(msg.contains("0/1") && msg.contains("未达目标"));
        let (_, msg) = race("1.9.0", None);
        assert!(msg.contains("0/1"));
        fs::write(root.join("grok.release"), "1.9.0").unwrap();
        let agents = root.join("Library/LaunchAgents");
        fs::create_dir_all(&agents).unwrap();
        fs::write(agents.join("local.climanager.check.plist"), "fixture").unwrap();
        assert!(legacy());
        let (_, msg) = run(None, |_| panic!("legacy scheduler must block daily jobs"));
        assert!(msg.contains("暂停"));
        let dir = root.join(".local/lib/node_modules/@openai/codex");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("package.json"), r#"{"name":"@openai/codex"}"#).unwrap();
        fake(&dir, "codex", "echo 'codex-cli 1.0.0'");
        fake(&bin, "npm", "exit 0");
        std::os::unix::fs::symlink(dir.join("codex"), bin.join("codex")).unwrap();
        assert!(npm_matches(
            &bin.join("npm"),
            &bin.join("codex"),
            "@openai/codex"
        ));
        assert!(!npm_matches(
            &bin.join("npm"),
            &bin.join("grok"),
            "@openai/codex"
        ));
        fs::write(root.join("codex.release"), "2.0.0").unwrap();
        let jobs = batch(&manager::check(true));
        assert_eq!(jobs.len(), 1);
        let (_, msg) = run(Some(jobs), |_| {});
        assert!(msg.contains("0/1"), "unchanged version is not success");
        fake(
            &bin,
            "agy",
            r#"if [ "$1" = "--version" ]; then cat "$HOME/agy"; exit; fi
[ "$1" = update ] || exit 23
echo invoked >> "$HOME/updates"
cp "$HOME/target-version" "$HOME/agy""#,
        );
        fs::write(root.join("agy"), "1.6.3").unwrap();
        fs::remove_file(agents.join("local.climanager.check.plist")).unwrap();
        fs::write(root.join("codex.release"), "1.0.0").unwrap();
        fs::write(root.join("kimi.release"), "1.0.0").unwrap();
        assert_eq!(crate::clim::scheduled(true), 1);
        assert_eq!(
            crate::clim::receipt()["next"].as_i64().unwrap()
                - crate::clim::receipt()["timestamp"].as_i64().unwrap(),
            1800
        );
        assert!(!root
            .join("Library/Application Support/CLIManager/tokentray-request")
            .exists());
        assert!(!root.join("updates").exists());
        fs::write(root.join("agy.release"), "1.6.5").unwrap();
        fs::write(root.join("target-version"), "1.6.4").unwrap();
        assert_eq!(
            crate::clim::scheduled(true),
            1,
            "a newer but outdated version is not latest"
        );
        fs::write(root.join("target-version"), "1.6.5").unwrap();
        assert_eq!(crate::clim::scheduled(true), 0);
        assert!(crate::clim::summary().contains("核验 1 项"));
        assert_eq!(crate::clim::scheduled(true), 0);
        assert_eq!(
            crate::clim::receipt()["next"].as_i64().unwrap()
                - crate::clim::receipt()["timestamp"].as_i64().unwrap(),
            21600
        );
        assert_eq!(
            fs::read_to_string(root.join("updates"))
                .unwrap()
                .lines()
                .count(),
            2
        );
        fs::write(&config, r#"{"tools":{"agy":{"pin":"1.6.5"}}}"#).unwrap();
        fs::write(root.join("agy.release"), "1.6.6").unwrap();
        assert_eq!(crate::clim::scheduled(true), 0);
        assert_eq!(fs::read_to_string(root.join("agy")).unwrap(), "1.6.5");
    }
}
