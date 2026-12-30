//! AI CLI Manager integration. Nothing here runs during quota polling unless
//! the user has explicitly opted into daily updates.
mod discovery;
pub(crate) use discovery::run_with_timeout;
mod models;
mod registry;

use crate::{config::Lang, providers::appdata_dir, tray::to_wide};
pub(crate) use discovery::run_bounded;
use discovery::{
    find_binary_in_path, locate_tool_binary, run_hidden_command_timeout, scan_and_check_all,
};
use models::DetectedTool;
use std::{
    cell::{Cell, RefCell},
    sync::{Arc, Mutex},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND},
    System::Threading::OpenMutexW,
    UI::WindowsAndMessaging::{
        MessageBoxW, PostMessageW, IDYES, MB_DEFBUTTON2, MB_ICONINFORMATION, MB_OK, MB_YESNO,
    },
};
pub const DONE: u32 = 0x8000 + 4;
pub const OPEN: usize = 1020;
pub const CHECK: usize = 1021;
pub const DAILY: usize = 1022;
pub const ALL: usize = 1023;
const DAY: u64 = 86_400_000;
fn https_get(host: &str, path: &str) -> Option<String> {
    let r = crate::winhttp::request(
        "GET",
        &format!("https://{host}{path}"),
        &[],
        None,
        8000,
        false,
    )
    .ok()?;
    (r.status == 200).then_some(r.body)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Quota,
    Tools,
    Check,
    All,
    One(usize),
    Daily,
    Tick,
    Finish,
}
#[derive(Default, Clone)]
pub enum Progress {
    #[default]
    Scan,
    Tool {
        index: usize,
        total: usize,
        name: String,
        install: bool,
    },
    Verify,
}
type LiveProgress = Arc<Mutex<Progress>>;
#[derive(Clone, Default)]
pub struct Panel {
    pub progress: LiveProgress,
    pub tools: Arc<Vec<DetectedTool>>,
    pub busy: bool,
    pub checked: bool,
    pub report: Option<(usize, usize)>,
    pub failed: bool,
    pub daily: bool,
}
impl Panel {
    pub fn installed(&self) -> usize {
        self.tools.iter().filter(|t| t.installed).count()
    }
    pub fn updates(&self) -> usize {
        self.tools
            .iter()
            .filter(|t| t.installed && t.status == "outdated")
            .count()
    }
    pub fn bulk_count(&self) -> usize {
        self.tools.iter().filter(|t| eligible(t)).count()
    }
    pub fn actionable(&self) -> bool {
        self.tools.iter().any(eligible)
    }
    pub fn row(&self, i: usize) -> Option<(&str, &str, Option<&str>, Option<&str>, &str, bool)> {
        let t = self.tools.get(i)?;
        Some((
            &t.definition.name,
            &t.source,
            t.current_version.as_deref(),
            t.latest_version.as_deref(),
            &t.status,
            eligible(t) || manual_native(t),
        ))
    }
}
fn eligible(t: &DetectedTool) -> bool {
    t.installed
        && t.status == "outdated"
        && t.update_command.as_ref().is_some_and(|cmd| !cmd.is_empty())
}
pub(crate) fn builtin_agy(t: &DetectedTool) -> bool {
    !t.definition.custom && t.definition.id == "antigravity"
}
pub(crate) fn npm_codex(t: &DetectedTool) -> bool {
    !t.definition.custom && t.definition.id == "codex" && t.source == "npm" && t.installed
}
fn manual_native(t: &DetectedTool) -> bool {
    !builtin_agy(t)
        && t.installed
        && t.status == "unknown"
        && t.source == "native"
        && t.update_command.as_ref().is_some_and(|c| !c.is_empty())
}
fn plan(t: &DetectedTool) -> Option<Vec<String>> {
    if t.installed {
        return (eligible(t) || manual_native(t))
            .then(|| t.update_command.clone())
            .flatten();
    }
    let p = &t.definition.packages;
    if let Some(n) = &p.npm {
        if find_binary_in_path("npm").is_some() {
            return Some(vec![
                "npm".into(),
                "install".into(),
                "-g".into(),
                format!("{n}@latest"),
            ]);
        }
    }
    if let Some(n) = &p.pypi {
        if find_binary_in_path("uv").is_some() {
            return Some(vec![
                "uv".into(),
                "tool".into(),
                "install".into(),
                n.clone(),
            ]);
        }
        if find_binary_in_path("pip").is_some() {
            return Some(vec!["pip".into(), "install".into(), n.clone()]);
        }
    }
    None
}
type Job = (DetectedTool, Vec<String>);
fn breaks_quota(t: &DetectedTool) -> bool {
    !t.definition.custom
        && t.definition.id == "minimax-cli"
        && t.current_version.as_deref() == Some("1.0.31")
}
fn jobs(tools: &[DetectedTool], daily: bool) -> Vec<Job> {
    tools
        .iter()
        .filter(|t| eligible(t) && (!daily || !t.definition.custom))
        .filter_map(|t| Some((t.clone(), plan(t)?)))
        .filter(|(t, cmd)| !daily || (!breaks_quota(t) && trusted_update(t, cmd)))
        .collect()
}
fn trusted_update(tool: &DetectedTool, cmd: &[String]) -> bool {
    if tool.definition.custom
        || !eligible(tool)
        || discovery::tool_versions(
            &tool.definition,
            tool.current_version.as_deref(),
            tool.latest_version.as_deref(),
        ) != "outdated"
    {
        return false;
    }
    let Some(path) = tool.binary_path.as_deref() else {
        return false;
    };
    if !std::path::Path::new(path).is_absolute() {
        return false;
    }
    let Some(mut builtin) = registry::builtin_tools()
        .into_iter()
        .find(|d| d.id == tool.definition.id)
    else {
        return false;
    };
    if builtin.id == "opencode" && tool.definition.packages.npm.as_deref() == Some("@opencode/cli")
    {
        builtin.packages.npm = Some("@opencode/cli".into());
    }
    if registry::managed_package(&builtin) {
        return tool.definition.packages.npm == builtin.packages.npm
            && tool.definition.binaries == builtin.binaries
            && discovery::pinned_update(&builtin, &tool.source, tool.latest_version.as_deref())
                .as_deref()
                == Some(cmd);
    }
    discovery::build_update_plan(&builtin, &tool.source, path).as_deref() == Some(cmd)
}
fn silent_update(action: Action, batch: &[Job]) -> bool {
    !batch.is_empty()
        && matches!(action, Action::One(_) | Action::All | Action::Tick)
        && batch
            .iter()
            .all(|(t, cmd)| !breaks_quota(t) && trusted_update(t, cmd))
}
fn update_verified(before: &DetectedTool, tools: &[DetectedTool]) -> bool {
    tools.iter().any(|t| {
        !t.definition.custom
            && t.definition.id == before.definition.id
            && t.source == before.source
            && t.installed
            && t.binary_path == before.binary_path
            && t.definition.packages.npm == before.definition.packages.npm
            && before.latest_version.is_some()
            && (before.definition.id != "cursor-agent"
                || t.current_version == before.latest_version
                || discovery::compare_versions(
                    before.latest_version.as_deref(),
                    t.current_version.as_deref(),
                ) == "outdated")
            && discovery::tool_versions(
                &t.definition,
                t.current_version.as_deref(),
                before.latest_version.as_deref(),
            ) == "up-to-date"
    })
}
fn public_registry(package: &str) -> bool {
    registry_allowed(package, &mut Default::default())
}
fn registry_allowed(
    package: &str,
    cache: &mut std::collections::HashMap<String, Option<String>>,
) -> bool {
    let mut get = |key: &str| {
        cache
            .entry(key.into())
            .or_insert_with(|| {
                run_hidden_command_timeout(
                    "npm",
                    &["config", "get", key, "--global"],
                    Duration::from_secs(6),
                )
                .filter(|o| o.code == 0)
                .map(|o| o.stdout.trim().to_owned())
            })
            .clone()
    };
    if let Some((scope, _)) = package.split_once('/') {
        let Some(url) = get(&format!("{scope}:registry")) else {
            return false;
        };
        if url != "undefined" {
            return public_url(&url);
        }
    }
    get("registry").is_some_and(|url| public_url(&url))
}
fn public_url(url: &str) -> bool {
    matches!(
        url,
        "https://registry.npmjs.org" | "https://registry.npmjs.org/"
    )
}

fn execute((tool, cmd): &Job) -> bool {
    if registry::managed_package(&tool.definition) {
        let Some(package) = tool.definition.packages.npm.as_deref() else {
            return false;
        };
        if !public_registry(package) || (tool.installed && !trusted_update(tool, cmd)) {
            return false;
        }
    }
    let located = locate_tool_binary(&tool.definition);
    if tool.installed
        && tool.source == "npm"
        && !matches!(&located,Some((name,_)) if Some(name)==tool.definition.packages.npm.as_ref())
    {
        return false;
    }
    let path = located.map(|(_, p)| p.to_string_lossy().into_owned());
    if tool.installed
        && registry::managed_package(&tool.definition)
        && path
            .as_deref()
            .and_then(|p| discovery::package_version(&tool.definition, std::path::Path::new(p)))
            != tool.current_version
    {
        return false;
    }
    if path != tool.binary_path {
        return false;
    }
    if tool.installed && matches!(tool.source.as_str(), "pip" | "pipx" | "uv") {
        let (Some(path), Some(pkg)) = (path, tool.definition.packages.pypi.as_deref()) else {
            return false;
        };
        if discovery::python_source(std::path::Path::new(&path), pkg) != Some(tool.source.as_str())
        {
            return false;
        }
    }
    let args: Vec<_> = cmd[1..].iter().map(String::as_str).collect();
    run_hidden_command_timeout(&cmd[0], &args, Duration::from_secs(300))
        .is_some_and(|o| o.code == 0)
}
fn standalone() -> bool {
    unsafe {
        let h = OpenMutexW(
            0x00100000,
            0,
            to_wide(r"Local\AiCliRustWidgetMutex").as_ptr(),
        );
        if h.is_null() {
            return false;
        }
        CloseHandle(h);
        true
    }
}
fn prefs() -> (bool, u64) {
    let Some(dir) = appdata_dir() else {
        return (false, 0);
    };
    let val = std::fs::read(dir.join("token-tray/cli.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .unwrap_or_default();
    (
        val["daily"].as_bool().unwrap_or(false),
        val["last"].as_u64().unwrap_or(0),
    )
}
fn save(daily: bool, last: u64) -> bool {
    let Some(dir) = appdata_dir().map(|d| d.join("token-tray")) else {
        return false;
    };
    let tmp = dir.join(format!("cli-{}.tmp", std::process::id()));
    std::fs::create_dir_all(&dir)
        .and_then(|_| std::fs::write(&tmp, format!(r#"{{"daily":{daily},"last":{last}}}"#)))
        .and_then(|_| std::fs::rename(&tmp, dir.join("cli.json")))
        .is_ok()
}
struct ResultSet {
    tools: Vec<DetectedTool>,
    report: Option<(usize, usize)>,
}
fn run(mut batch: Vec<Job>, daily: bool, progress: LiveProgress) -> ResultSet {
    let mut tools = Vec::new();
    if daily {
        tools = scan_and_check_all(!daily);
        if !standalone() {
            batch = jobs(&tools, true);
        }
    }
    let mut verify = Vec::new();
    let mut report = if batch.is_empty() {
        None
    } else {
        let mut ok = 0;
        for (i, job) in batch.iter().enumerate() {
            *progress.lock().unwrap_or_else(|e| e.into_inner()) = Progress::Tool {
                index: i + 1,
                total: batch.len(),
                name: job.0.definition.name.clone(),
                install: !job.0.installed,
            };
            if execute(job) {
                if !job.0.definition.custom && job.0.installed && job.0.status == "outdated" {
                    verify.push(&job.0);
                }
                ok += 1;
            }
        }
        *progress.lock().unwrap_or_else(|e| e.into_inner()) = Progress::Verify;
        Some((ok, batch.len() - ok))
    };
    if !daily || report.is_some() {
        tools = scan_and_check_all(!daily)
    }
    if let Some((ok, failed)) = report.as_mut() {
        for before in verify {
            if !update_verified(before, &tools) {
                *ok -= 1;
                *failed += 1;
            }
        }
    }
    tools.sort_by_key(|t| (!t.installed, t.status != "outdated"));
    ResultSet { tools, report }
}
pub struct Manager {
    hwnd: HWND,
    last: Cell<u64>,
    panel: RefCell<Panel>,
    pending: Arc<Mutex<Option<Option<ResultSet>>>>,
    confirming: Cell<bool>,
}
impl Manager {
    pub fn new(hwnd: HWND) -> Self {
        let (daily, last) = prefs();
        Self {
            hwnd,
            last: Cell::new(last),
            panel: RefCell::new(Panel {
                daily,
                ..Default::default()
            }),
            pending: Default::default(),
            confirming: Cell::new(false),
        }
    }
    pub fn panel(&self) -> Panel {
        self.panel.borrow().clone()
    }
    fn prompt(&self, text: &str, confirm: bool) -> bool {
        self.confirming.set(true);
        let result = unsafe {
            MessageBoxW(
                self.hwnd,
                to_wide(text).as_ptr(),
                to_wide("TokenTray · CLI").as_ptr(),
                MB_ICONINFORMATION
                    | if confirm {
                        MB_YESNO | MB_DEFBUTTON2
                    } else {
                        MB_OK
                    },
            )
        };
        self.confirming.set(false);
        result == IDYES
    }
    fn start(&self, batch: Vec<Job>, daily: bool) {
        let hwnd = self.hwnd as usize;
        let pending = self.pending.clone();
        let mut p = self.panel.borrow_mut();
        p.busy = true;
        p.progress = Default::default();
        let progress = p.progress.clone();
        p.failed = false;
        p.report = None;
        if std::thread::Builder::new()
            .spawn(move || {
                let result = std::panic::catch_unwind(|| run(batch, daily, progress)).ok();
                *pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
                unsafe {
                    PostMessageW(hwnd as HWND, DONE, 0, 0);
                }
            })
            .is_err()
        {
            p.busy = false;
            p.failed = true;
        }
    }
    pub fn handle(&self, action: Action, lang: Lang) -> bool {
        if action == Action::Finish {
            let Some(result) = self
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
            else {
                return false;
            };
            let mut p = self.panel.borrow_mut();
            p.busy = false;
            if let Some(result) = result {
                p.tools = Arc::new(result.tools);
                p.report = result.report;
                p.checked = true;
            } else {
                p.failed = true
            }
            return true;
        }
        let p = self.panel();
        if p.busy || self.confirming.get() {
            return false;
        }
        let mut batch = Vec::new();
        match action {
            Action::Check => {}
            Action::Tools if !p.checked && !p.failed => {}
            Action::Daily => {
                if !p.daily {
                    if standalone() {
                        self.prompt(
                            lang.pair(
                                "请先退出独立的 AI CLI Manager，避免重复更新。",
                                "Quit AI CLI Manager first to avoid duplicate updates.",
                            ),
                            false,
                        );
                        return false;
                    }
                    if !self.prompt(lang.pair("每天检查并自动更新已安装的内置 CLI？不会安装新工具。","Check and update installed built-in CLIs daily? No new tools will be installed."),true){return false}
                }
                if save(!p.daily, self.last.get()) {
                    self.panel.borrow_mut().daily = !p.daily;
                } else {
                    self.panel.borrow_mut().failed = true
                }
                return true;
            }
            Action::Tick => {
                let now = crate::model::now_ms();
                if !p.daily || now.saturating_sub(self.last.get()) < DAY || standalone() {
                    return false;
                }
                if !save(true, now) {
                    return false;
                }
                self.last.set(now);
            }
            Action::One(i) => {
                let Some(t) = p.tools.get(i) else {
                    return false;
                };
                if let Some(cmd) = plan(t) {
                    batch.push((t.clone(), cmd));
                } else {
                    let head =
                        lang.pair("请通过原安装渠道管理", "Manage via the original installer");
                    self.prompt(
                        &format!("{head}\n\n{}\n{}", t.definition.name, t.definition.homepage),
                        false,
                    );
                    return false;
                }
            }
            Action::All => {
                batch = jobs(&p.tools, false);
                if batch.is_empty() {
                    self.prompt(
                        lang.pair(
                            "请先检查版本。当前没有可自动更新的工具。",
                            "No automatic updates available. Check versions first.",
                        ),
                        false,
                    );
                    return false;
                }
            }
            _ => return false,
        }
        if !batch.is_empty() && !silent_update(action, &batch) {
            let title = if batch.iter().any(|(t, _)| breaks_quota(t)) {
                lang.pair(
                    "更新后 mmx 额度查询将停用，需改用套餐密钥。继续？",
                    "Updating disables mmx quota access. Use a plan key instead. Continue?",
                )
            } else if batch.len() == 1 && manual_native(&batch[0].0) {
                lang.pair(
                    "无法查询最新版本。要运行此工具自带的更新命令吗？",
                    "Latest version unknown. Run the tool’s own updater?",
                )
            } else {
                lang.pair(
                    "确认执行以下 CLI 安装或更新命令？",
                    "Run these CLI installation or update commands?",
                )
            };
            let cmds = batch
                .iter()
                .map(|(t, cmd)| format!("{}  ·  {}", t.definition.name, cmd.join(" ")))
                .collect::<Vec<_>>()
                .join("\n");
            if !self.prompt(&format!("{title}\n\n{cmds}"), true) {
                return false;
            }
        }
        self.start(batch, action == Action::Tick);
        true
    }
}

#[cfg(test)]
pub(crate) fn sample_panel() -> Panel {
    let defs = registry::builtin_tools();
    let tools = [
        "claude-code",
        "codex",
        "gemini-cli",
        "antigravity",
        "opencode",
        "aider",
        "grok",
        "goose",
        "kimi-cli",
        "cursor-agent",
        "copilot-cli",
        "cline",
    ]
    .iter()
    .enumerate()
    .map(|(i, id)| {
        let definition = defs.iter().find(|t| t.id == *id).unwrap().clone();
        let installed = i < 7;
        let source = match i {
            3 | 6 => "native",
            5 => "pip",
            _ => "npm",
        };
        let current = [
            "2.1.0", "0.120.0", "0.30.0", "1.20.0", "1.9.4", "0.86.2", "0.9.1",
        ];
        let latest = ["2.1.2", "0.121.0"];
        DetectedTool {
            installed,
            source: source.into(),
            binary_path: installed.then(|| format!("C:/example/{}.cmd", definition.binaries[0])),
            current_version: current.get(i).map(|s| s.to_string()),
            latest_version: latest
                .get(i)
                .or_else(|| current.get(i))
                .filter(|_| i != 3)
                .map(|s| s.to_string()),
            status: if i < 2 {
                "outdated"
            } else if i == 3 {
                "unknown"
            } else if installed {
                "up-to-date"
            } else {
                "not-installed"
            }
            .into(),
            update_command: if i < 2 {
                Some(vec![
                    "npm".into(),
                    "install".into(),
                    "-g".into(),
                    format!("{}@latest", definition.packages.npm.as_deref().unwrap()),
                ])
            } else if i == 3 {
                definition.self_update_cmd.clone()
            } else {
                None
            },
            definition,
        }
    })
    .collect();
    Panel {
        tools: Arc::new(tools),
        checked: true,
        ..Panel::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_installed_actionable_tools_in_batch() {
        let p = sample_panel();
        assert_eq!((p.installed(), p.updates()), (7, 2));
        let mut items = (*p.tools).clone();
        items[0].definition.custom = true;
        assert_eq!(jobs(&items, false).len(), 2);
        assert_eq!(jobs(&items, true).len(), 1);
        items[1].installed = false;
        assert!(jobs(&items, true).is_empty());
    }
    #[test]
    fn native_update_needs_explicit_selection_and_matching_path() {
        let mut t = sample_panel().tools[3].clone();
        assert!(plan(&t).is_none());
        t.definition.custom = true;
        assert!(plan(&t).is_some());
        assert!(jobs(&[t.clone()], false).is_empty());
        let file = std::env::temp_dir().join(format!("token-tray mock {}.cmd", std::process::id()));
        std::fs::write(
            &file,
            b"@if not \"%~1\"==\"update\" exit /b 1\r\n@exit /b 0\r\n",
        )
        .unwrap();
        let path = file.to_str().unwrap().to_owned();
        t.definition.binaries.clear();
        t.definition.extra_win_paths = vec![path.clone()];
        let cmd = vec![path.clone(), "update".to_owned()];
        assert!(!execute(&(t.clone(), cmd.clone())));
        t.binary_path = Some(path);
        let ok = execute(&(t, cmd));
        std::fs::remove_file(file).unwrap();
        assert!(ok);
    }
    #[test]
    fn unknown_versions_never_prompt_downgrades() {
        use discovery::compare_versions as compare;
        assert_eq!(compare(None, Some("1.0.0")), "unknown");
        assert_eq!(compare(Some("nightly"), Some("stable")), "unknown");
        assert_eq!(compare(Some("1.10.0"), Some("1.9.0")), "up-to-date");
        assert_eq!(compare(Some("1.9.0"), Some("1.10.0")), "outdated");
    }
}

#[test]
fn agy_silent_update_only_for_confirmed_builtin_and_verify_result() {
    let mut t = sample_panel().tools[3].clone();
    assert!(!manual_native(&t));
    assert!(jobs(&[t.clone()], true).is_empty());
    let path = r"C:\example\agy.exe".to_owned();
    t.binary_path = Some(path.clone());
    t.update_command = Some(vec![path, "update".into()]);
    t.status = "outdated".into();
    t.latest_version = Some("1.21.0".into());
    let batch = jobs(&[t.clone()], true);
    assert_eq!(batch.len(), 1);
    assert!(silent_update(Action::One(0), &batch));
    assert!(silent_update(Action::All, &batch));
    assert!(!update_verified(&t, &[t.clone()]));
    let mut after = t.clone();
    after.current_version = t.latest_version.clone();
    assert!(update_verified(&t, &[after]));
    t.definition.custom = true;
    assert!(!silent_update(Action::One(0), &jobs(&[t], false)));
}

#[test]
fn codex_job_requires_verified_global_source_and_new_version() {
    let mut t = sample_panel().tools[1].clone();
    t.update_command = Some(vec![
        "npm".into(),
        "install".into(),
        "-g".into(),
        "@openai/codex@latest".into(),
    ]);
    let batch = jobs(&[t.clone()], true);
    assert!(silent_update(Action::One(1), &batch));
    assert!(silent_update(Action::All, &batch));
    assert!(!update_verified(&t, &[t.clone()]));
    let mut after = t.clone();
    after.current_version = t.latest_version.clone();
    assert!(update_verified(&t, &[after.clone()]));
    after.source = "native".into();
    assert!(!update_verified(&t, &[after.clone()]));
    assert!(!silent_update(Action::One(1), &jobs(&[after], false)));
    t.definition.custom = true;
    assert!(!silent_update(Action::One(1), &jobs(&[t], false)));
}

#[test]
fn background_updates_use_builtin_commands_only() {
    let mut jobs_to_run = Vec::new();
    for def in registry::builtin_tools() {
        if matches!(def.id.as_str(), "gemini-api-cli" | "zcode") {
            continue;
        }
        let source = if def.packages.npm.is_some() {
            "npm"
        } else if def.packages.pypi.is_some() {
            "pip"
        } else {
            "native"
        };
        let ext = if source == "npm" { "cmd" } else { "exe" };
        let path = format!("C:/tools/{}.{ext}", def.binaries[0]);
        let mut t = sample_panel().tools[0].clone();
        let cmd = if registry::managed_package(&def) {
            discovery::pinned_update(&def, source, t.latest_version.as_deref())
        } else {
            discovery::build_update_plan(&def, source, &path)
        }
        .unwrap();
        t.definition = def;
        t.source = source.into();
        t.binary_path = Some(path);
        t.update_command = Some(cmd.clone());
        assert!(trusted_update(&t, &cmd));
        jobs_to_run.push(t);
    }
    let mut batch = jobs(&jobs_to_run, true);
    assert_eq!(batch.len(), 16);
    assert!(silent_update(Action::All, &batch));
    batch[0].1.push("extra".into());
    assert!(!silent_update(Action::All, &batch));
    assert!(!silent_update(Action::One(0), &[]));
    let mut custom = jobs_to_run[0].clone();
    custom.definition.custom = true;
    assert!(jobs(&[custom.clone()], true).is_empty());
    assert!(!silent_update(Action::All, &jobs(&[custom], false)));
}

#[test]
fn agent_jobs_pin_prereleases_and_verify_replacement() {
    for def in registry::builtin_tools()
        .into_iter()
        .filter(registry::managed_package)
    {
        let mut before = sample_panel().tools[0].clone();
        before.definition = def;
        before.binary_path = Some(format!("C:/tools/{}.cmd", before.definition.binaries[0]));
        before.current_version = Some("0.4.0-rc.2".into());
        before.latest_version = Some("0.4.0-rc.10".into());
        before.update_command =
            discovery::pinned_update(&before.definition, "npm", before.latest_version.as_deref());
        let cmd = before.update_command.clone().unwrap();
        assert!(cmd[3].ends_with("@0.4.0-rc.10"));
        assert!(trusted_update(&before, &cmd));
        assert_eq!(jobs(&[before.clone()], true).len(), 1);
        if before.definition.id == "minimax-cli" {
            let mut t = before.clone();
            t.current_version = Some("1.0.31".into());
            t.latest_version = Some("1.0.32".into());
            t.update_command =
                discovery::pinned_update(&t.definition, "npm", t.latest_version.as_deref());
            assert!(jobs(&[t.clone()], true).is_empty());
            let batch = jobs(&[t], false);
            assert_eq!(batch.len(), 1);
            assert!(!silent_update(Action::All, &batch));
        }
        assert!(!update_verified(&before, &[before.clone()]));
        let mut after = before.clone();
        after.current_version = before.latest_version.clone();
        assert!(update_verified(&before, &[after.clone()]));
        after.source = "native".into();
        assert!(!update_verified(&before, &[after.clone()]));
        assert!(!trusted_update(&after, &cmd));
        after = before.clone();
        after.definition.packages.npm = Some("other".into());
        assert!(!trusted_update(&after, &cmd));
        after = before.clone();
        after.latest_version = Some("0.4.0-rc.1".into());
        assert!(jobs(&[after], true).is_empty());
        assert!(discovery::pinned_update(&before.definition, "npm", Some("1.0.0&&bad")).is_none());
    }
    assert!(public_url("https://registry.npmjs.org/"));
    for url in [
        "http://registry.npmjs.org",
        "https://registry.npmjs.org.evil",
        "https://registry.npmjs.org/@other",
    ] {
        assert!(!public_url(url));
    }
}

#[test]
fn isolated_npm_exec_stops_on_wrong_registry_changed_shim_or_nonzero_exit() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("tt-fake-npm-{}", std::process::id()));
    let folder = root.join("node_modules/@deepseek-ai/dsh/lib");
    fs::create_dir_all(&folder).unwrap();
    discovery::MOCK_PREFIX.with_borrow_mut(|p| *p = Some(root.clone()));
    let npm = root.join("npm.cmd");
    let shim = root.join("dsh.cmd");
    let receipt = root.join("receipt");
    let manifest = folder.parent().unwrap().join("package.json");
    let initial =
        r#"{"name":"@deepseek-ai/dsh","bin":{"dsh":"lib/bin.js"},"version":"0.4.0-rc.1"}"#;
    fs::write(&manifest, initial).unwrap();
    fs::write(folder.join("bin.js"), "").unwrap();
    fs::write(
        &shim,
        r#""%_prog%" "%dp0%\node_modules\@deepseek-ai\dsh\lib\bin.js" %*"#,
    )
    .unwrap();
    let fake = |registry: &str, code: i32| {
        fs::write(
            &npm,
            format!(
                r#"@echo off
if "%~1"=="config" (
 if "%~3"=="@deepseek-ai:registry" (echo {registry}) else (echo https://registry.npmjs.org/)
 exit /b 0
)
if "%~1"=="list" (
 echo {{"dependencies":{{"@deepseek-ai/dsh":{{"version":"0.4.0-rc.1"}}}}}}
 exit /b 0
)
if "%~1"=="prefix" (
 echo %~dp0
 exit /b 0
)
if not "%~1 %~2 %~3"=="install -g @deepseek-ai/dsh@0.4.0-rc.2" exit /b 8
echo requested > "%~dp0receipt"
exit /b {code}
"#
            )
            .replace('\n', "\r\n"),
        )
        .unwrap();
    };
    fake("https://example.org/", 0);
    assert_eq!(find_binary_in_path("npm"), Some(npm.clone()));
    let mut tool = sample_panel().tools[0].clone();
    tool.definition = registry::builtin_tools()
        .into_iter()
        .find(|t| t.id == "deepseek-harness")
        .unwrap();
    tool.binary_path = Some(shim.to_string_lossy().into_owned());
    tool.current_version = Some("0.4.0-rc.1".into());
    tool.latest_version = Some("0.4.0-rc.2".into());
    let cmd =
        discovery::pinned_update(&tool.definition, "npm", tool.latest_version.as_deref()).unwrap();
    tool.update_command = Some(cmd.clone());
    let scan = |def: models::ToolDefinition| {
        discovery::scan_definitions(vec![def], |_, _, _| Some("0.4.0-rc.2".into()))
    };
    let blocked = scan(tool.definition.clone());
    assert_eq!(blocked[0].status, "outdated");
    assert!(plan(&blocked[0]).is_none() && jobs(&blocked, true).is_empty());
    let job = (tool, cmd);
    assert!(!execute(&job) && !receipt.exists());
    fake("undefined", 9);
    let allowed = scan(job.0.definition.clone());
    assert_eq!(jobs(&allowed, true).len(), 1);
    assert!(!execute(&job) && receipt.exists());
    fs::remove_file(&receipt).unwrap();
    fake("undefined", 0);
    fs::write(&manifest, initial.replace("rc.1", "rc.3")).unwrap();
    assert!(!execute(&job) && !receipt.exists());
    fs::write(&manifest, initial).unwrap();
    assert!(execute(&job) && receipt.exists());
    assert!(!update_verified(&job.0, &[job.0.clone()]));
    fs::remove_file(&receipt).unwrap();
    fs::write(&shim, "echo unrelated").unwrap();
    fake("https://example.org/", 0);
    let absent = scan(job.0.definition.clone());
    assert!(!absent[0].installed && plan(&absent[0]).is_none());
    fake("undefined", 0);
    assert!(!execute(&job) && !receipt.exists());
    discovery::MOCK_PREFIX.with_borrow_mut(|p| *p = None);
    fs::remove_dir_all(root).unwrap();
}
