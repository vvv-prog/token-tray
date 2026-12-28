mod app_bundle;
mod app_feed;
mod app_icon;
mod app_menu;
mod app_notice;
mod clim;
mod codex;
mod data;
mod direct;
#[path = "../i18n/mod.rs"]
mod i18n;
mod jobs;
mod kimi;
mod lang;
mod manager;
mod marks;
mod palette;
mod quota_queue;
mod releases;
mod self_update;
mod settings;
mod star;
mod status;
mod tray;
use data::*;
use objc2::{
    define_class, msg_send,
    rc::{autoreleasepool, Retained},
    runtime::AnyObject,
    sel, MainThreadOnly,
};
use objc2_app_kit::*;
use objc2_foundation::{
    MainThreadMarker as Main, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
    NSUserDefaults,
};
use std::cell::OnceCell;
use std::cell::RefCell;

// Keep v0.1.0 preference names for users who already made a choice.
const TOOLS: &[(&str, &str)] = &[
    ("codex", "Codex"),
    ("grok", "Grok"),
    ("agy", "Antigravity"),
    ("claude", "claude"),
    ("cursor-agent", "cursor-agent"),
    ("gemini", "gemini"),
    ("gemini-api", "gemini-api"),
    ("opencode", "opencode"),
    ("kimi", "kimi"),
    ("aider", "aider"),
    ("qwen", "qwen"),
    ("copilot", "copilot"),
    ("cline", "cline"),
    ("goose", "goose"),
    ("ego-browser", "ego-browser"),
];
fn ns(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}
fn ui(s: &str) -> Retained<NSString> {
    ns(&lang::text(s))
}
fn used_mode() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(&ns("Used"))
}
fn display_name(i: usize) -> &'static str {
    if TOOLS[i].0 == "kimi" {
        "Kimi Code"
    } else {
        TOOLS[i].1
    }
}
fn visible(i: usize) -> bool {
    let prefs = NSUserDefaults::standardUserDefaults();
    let key = ns(TOOLS[i].1);
    prefs.objectForKey(&key).is_none() || prefs.boolForKey(&key)
}
fn scan() -> Vec<(usize, std::path::PathBuf)> {
    TOOLS
        .iter()
        .enumerate()
        .filter_map(|(i, (cmd, _))| {
            find(cmd)
                .or_else(|| (*cmd == "codex" && sessions().is_dir()).then(sessions))
                .map(|p| (i, p))
        })
        .collect()
}
// Quota support follows the command, independent of its position in TOOLS.
type QuotaReader = fn(Option<Report>) -> Report;
fn quota_reader(command: &str) -> Option<QuotaReader> {
    match command {
        "codex" => Some(codex::refresh),
        "kimi" => Some(kimi::refresh),
        "grok" => Some(|old| direct::service::refresh("grok", old)),
        "agy" => Some(|old| direct::service::refresh("agy", old)),
        _ => None,
    }
}
const TOOL_TAG: isize = 10;
struct State {
    item: Retained<NSStatusItem>,
    target: Retained<Handler>,
    found: Vec<(usize, std::path::PathBuf)>,
    reports: [Option<Report>; TOOLS.len()],
    last_quota: Option<status::Reading>,
    quota_deadline: Option<i64>,
    rotation_pending: bool,
    queries: quota_queue::Queue,
    manager: manager::Manager,
    app_status: Option<&'static str>,
    app_checks: app_notice::Checks,
    _notice_delegate: Option<Retained<app_notice::Delegate>>,
    tray: tray::Tray,
}
thread_local! {static APP:OnceCell<RefCell<State>>=const{OnceCell::new()};}
fn update(f: impl FnOnce(&mut State)) {
    APP.with(|a| {
        let mut s = a.get().unwrap().borrow_mut();
        f(&mut s);
        s.render(Main::new().unwrap())
    })
}
define_class!(
 #[unsafe(super=NSObject)]
 #[thread_kind=MainThreadOnly]
 struct Handler;
 unsafe impl NSObjectProtocol for Handler {}
 impl Handler {
    #[unsafe(method(click:))]
    fn clicked(&self, item:&NSMenuItem) {
        match item.tag() {
            0 => {
                NSUserDefaults::standardUserDefaults().setBool_forKey(!used_mode(),&ns("Used"));
                update(|_|{});
            }
            3 => refresh(),
            4 => NSApplication::sharedApplication(self.mtm()).terminate(None),
            6=>star::open_project(),
            7=>tray::toggle_auto(),
            9=>app_menu::check(),
            5=>app_notice::toggle(),
            8=>{let _=std::process::Command::new("/usr/bin/open").arg("-R").arg(home().join("Library/Application Support/CLIManager/tokentray-auto.json")).spawn();},
            200..=299=>tray::policy((item.tag()-200) as usize),
            tag if tag>=100=>reveal((tag-100) as usize),
            tag if tag>=TOOL_TAG => toggle((tag-TOOL_TAG) as usize),
            _ => ()
        }
    }
    #[unsafe(method(selectLanguage:))]
    fn select_language(&self,item:&NSMenuItem){
        lang::select(item.tag());
        update(|_|{});
    }
    #[unsafe(method(togglePanel:))]
    fn show(&self,_:&AnyObject){tray::show(self.mtm())}
    #[unsafe(method(press:))]
    fn press(&self,b:&NSButton){tray::press(b)}
    #[unsafe(method(tick:))]
    fn tick(&self,_:&AnyObject){refresh_quotas(false);app_menu::poll(false)}
 }
);
fn automatic() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(&ns("AutomaticCLIUpdates"))
}
// One timer per deadline. Periodic quota refreshes may observe the same
// receipt many times. A changed deadline invalidates earlier callbacks.
thread_local! {static WAKE: std::cell::Cell<i64> = const {std::cell::Cell::new(0)};}
fn wake_after(delay: u64) {
    let at = now().saturating_add(delay as i64);
    WAKE.with(|next| {
        if next.get() > 0 && next.get() <= at {
            return;
        }
        let Ok(when) = dispatch2::DispatchTime::try_from(std::time::Duration::from_secs(delay))
        else {
            return;
        };
        next.set(at);
        if dispatch2::DispatchQueue::main()
            .after(when, move || {
                WAKE.with(|next| {
                    if next.get() == at {
                        next.set(0);
                        schedule(false)
                    }
                });
            })
            .is_err()
        {
            next.set(0)
        }
    });
}
fn schedule(force: bool) {
    if !automatic() || std::env::args().any(|s| s == "--smoke") {
        return;
    }
    if force && clim::request().is_err() {
        update(|s| s.tray.message = "无法保存更新请求，请检查目录权限".into());
        return;
    }
    if !clim::due() {
        if let Some(wait) = clim::retry_delay() {
            wake_after(wait)
        }
        return;
    }
    let start = APP.with(|a| {
        let mut s = a.get().unwrap().borrow_mut();
        if s.manager.running || s.queries.busy() {
            return false;
        }
        s.manager.running = true;
        s.tray.message = "正在核对已安装工具…".into();
        if s.tray.pop.isShown() {
            s.paint(Main::new().unwrap())
        }
        true
    });
    if !start {
        wake_after(15);
        return;
    }
    std::thread::spawn(move || {
        // Never bypass the second check under clim.lock, even after a UI request.
        let code = autoreleasepool(|_| clim::scheduled(false));
        dispatch2::DispatchQueue::main().exec_async(move || {
            let mut need_scan = false;
            update(|s| {
                s.manager.running = false;
                s.tray.message = if code == 3 {
                    if releases::has_pending() {
                        "安装尚未恢复，已保留备份".into()
                    } else {
                        "更新暂不可用，已保留请求".into()
                    }
                } else {
                    clim::summary()
                };
                if code != 3 {
                    s.manager.checked = 0;
                    s.manager.rows.clear();
                    need_scan = s.tray.cli && s.tray.pop.isShown();
                }
            });
            if code == 3 {
                if !jobs::legacy() && !releases::has_pending() {
                    wake_after(30)
                }
            } else if let Some(wait) = clim::retry_delay() {
                wake_after(wait)
            }
            if need_scan {
                start_check(false)
            }
        });
    });
}
fn start_check(trigger_auto: bool) {
    let run = APP.with(|a| {
        let mut state = a.get().unwrap().borrow_mut();
        if state.manager.running {
            return false;
        }
        state.manager.running = true;
        state.tray.message = "正在检查工具版本…".into();
        state.tray.page = 0;
        if state.tray.pop.isShown() {
            state.paint(Main::new().unwrap());
        }
        true
    });
    if run {
        std::thread::spawn(move || {
            let result = manager::check(true);
            dispatch2::DispatchQueue::main().exec_async(move || {
                let pending = trigger_auto
                    && automatic()
                    && jobs::batch(&result)
                        .iter()
                        .any(|j| manager::allowed(j.name, true));
                update(|s| {
                    s.manager = result;
                    s.tray.message.clear()
                });
                if pending {
                    schedule(true)
                }
            });
        });
    }
}
fn reveal(idx: usize) {
    if let Some(path) = find(TOOLS[idx].0) {
        std::thread::spawn(move || {
            let _ = std::process::Command::new("/usr/bin/open")
                .arg("-R")
                .arg(path)
                .status();
        });
    }
}
fn toggle(i: usize) {
    let show = !visible(i);
    NSUserDefaults::standardUserDefaults().setBool_forKey(show, &ns(TOOLS[i].1));
    if quota_reader(TOOLS[i].0).is_none() {
        update(|_| {});
        return;
    }
    drive_queries(|s| {
        s.reports[i] = None;
        if show {
            s.queries.request(i, true);
        } else {
            s.queries.hide(i);
        }
    });
}

fn refresh() {
    refresh_quotas(true);
}

fn refresh_quotas(manual: bool) {
    drive_queries(|s| {
        if !s.queries.busy() {
            s.found = scan();
        }
        for (i, &(command, _)) in TOOLS.iter().enumerate() {
            if quota_reader(command).is_some()
                && s.found.iter().any(|(id, _)| *id == i)
                && visible(i)
            {
                s.queries.request(i, manual);
            } else {
                s.queries.hide(i);
                s.reports[i] = None;
            }
        }
    });
}

fn drive_queries(change: impl FnOnce(&mut State)) {
    let mut idle = false;
    update(|s| {
        change(s);
        while let Some(i) = s.queries.take() {
            let read = quota_reader(TOOLS[i].0).expect("only quota readers enter the queue");
            let previous = s.reports[i].clone();
            std::thread::spawn(move || {
                let report = read(previous);
                dispatch2::DispatchQueue::main().exec_async(move || {
                    complete_query(i, report);
                });
            });
        }
        idle = !s.queries.busy();
    });
    if idle {
        schedule(false);
    }
}

fn complete_query(i: usize, report: Report) {
    drive_queries(|s| {
        let at = now();
        let success = report.lines.iter().any(|l| report.fresh(l, at));
        if s.queries.finish(i, success) && visible(i) {
            s.reports[i] = Some(report);
        }
    });
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
#[allow(clippy::too_many_arguments)]
fn label(
    view: &NSView,
    s: &str,
    x: f64,
    y: f64,
    w: f64,
    size: f64,
    bold: bool,
    color: &NSColor,
) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&ui(s), view.mtm());
    l.setFrame(rect(x, y, w, 20.));
    l.setToolTip(Some(&ui(s)));
    let font = if bold {
        NSFont::boldSystemFontOfSize(size)
    } else {
        NSFont::systemFontOfSize(size)
    };
    l.setUsesSingleLineMode(true);
    l.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    l.setFont(Some(&font));
    let mut points = size;
    while points > 11. && l.cell().unwrap().cellSize().width > w {
        points -= 1.;
        let smaller = if bold {
            NSFont::boldSystemFontOfSize(points)
        } else {
            NSFont::systemFontOfSize(points)
        };
        l.setFont(Some(&smaller));
    }
    l.setTextColor(Some(color));
    view.addSubview(&l);
    l
}
const WIDTH: f64 = 464.;
const META: f64 = 302.;
const TRACK: f64 = 82.;
fn heading(view: &NSView, index: usize, top: f64, primary: bool) {
    let name = display_name(index);
    marks::add(view, index, 22., top - 18.);
    label(
        view,
        name,
        48.,
        top - 20.,
        156.,
        if primary { 15. } else { 13. },
        primary,
        &NSColor::labelColor(),
    );
}
fn compact(m: Main, index: usize, status: &str) -> Retained<NSView> {
    let view = NSView::initWithFrame(NSView::alloc(m), rect(0., 0., WIDTH, 30.));
    heading(&view, index, 24., false);
    label(
        &view,
        status,
        META,
        2.,
        WIDTH - META - 18.,
        11.,
        false,
        &NSColor::secondaryLabelColor(),
    );
    view
}
fn panel(
    m: Main,
    index: usize,
    r: &Report,
    t: i64,
    used: bool,
    meters: &palette::Meters,
) -> Retained<NSView> {
    let h = 39. + r.lines.len() as f64 * 28. + if r.note.is_empty() { 0. } else { 24. };
    let view = NSView::initWithFrame(NSView::alloc(m), rect(0., 0., WIDTH, h));
    palette::card(&view, rect(10., 0., WIDTH - 20., h));
    let main = NSColor::labelColor();
    let muted = palette::muted();
    heading(&view, index, h - 8., true);
    if r.at > 0 {
        let src = match r.source {
            Source::Online => "查询",
            Source::Local => "本地",
            Source::Cached => "上次更新",
        };
        label(
            &view,
            &format!("{}  {}", lang::text(src), stamp(r.at)),
            210.,
            h - 30.,
            WIDTH - 232.,
            11.,
            false,
            &muted,
        )
        .setAlignment(NSTextAlignment::Right);
    }
    let mut y = h - 56.;
    for l in &r.lines {
        let fresh = r.fresh(l, t);
        let color = palette::meter(l.left, fresh);
        label(&view, &l.label, 22., y, 122., 12., false, &main);
        let number = NSTextField::labelWithString(&ns(&pct(l.left, used)), m);
        number.setFrame(rect(231., y, 61., 20.));
        number.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
            13., 0.3,
        )));
        number.setAlignment(NSTextAlignment::Right);
        number.setTextColor(Some(if !fresh {
            &muted
        } else if l.left < 10. {
            &color
        } else {
            &main
        }));
        view.addSubview(&number);
        let reset = if r.source != Source::Online {
            "查询失败".into()
        } else if !fresh {
            "记录已过期".into()
        } else {
            l.reset
                .map(|v| format!("重置   {}", stamp(v)))
                .unwrap_or_else(|| "重置时间未知".into())
        };
        label(
            &view,
            &reset,
            META,
            y - 1.,
            WIDTH - META - 22.,
            11.,
            false,
            &muted,
        )
        .setAlignment(NSTextAlignment::Right);
        palette::surface(&view, rect(146., y + 9., TRACK, 6.), 3., &palette::track());
        let fraction = if used { 100. - l.left } else { l.left };
        meters.add(
            &view,
            (index, l.label.clone()),
            y + 9.,
            TRACK * fraction.clamp(0., 100.) / 100.,
            &color,
        );
        y -= 28.;
    }
    if !r.note.is_empty() {
        label(&view, &r.note, 22., 5., WIDTH - 44., 12., false, &muted);
    }
    view
}
// Animate only the status item. Keep the panel, click target and polling schedule intact.
fn rotate_status() {
    let m = Main::new().unwrap();
    let (button, multiple) = APP.with(|app| {
        let s = app.get().unwrap().borrow();
        let t = now();
        let mut live = s
            .reports
            .iter()
            .flatten()
            .filter(|r| r.lines.iter().any(|l| r.fresh(l, t)));
        (s.item.button(m).unwrap(), live.nth(1).is_some())
    });
    let advance = move || {
        APP.with(|app| {
            let mut s = app.get().unwrap().borrow_mut();
            s.rotation_pending = false;
            s.render_status(m, true);
        })
    };
    if !multiple || NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
        advance();
        return;
    }
    let incoming = button.clone();
    let swap = block2::RcBlock::new(move || {
        advance();
        NSAnimationContext::beginGrouping();
        NSAnimationContext::currentContext().setDuration(0.16);
        incoming.animator().setAlphaValue(1.);
        NSAnimationContext::endGrouping();
    });
    NSAnimationContext::beginGrouping();
    let context = NSAnimationContext::currentContext();
    context.setDuration(0.12);
    context.setCompletionHandler(Some(&swap));
    button.animator().setAlphaValue(0.16);
    NSAnimationContext::endGrouping();
}
impl State {
    // Change the appearance at expiry without polling the providers again.
    fn watch_expiry(&mut self, at: i64, t: i64) {
        if self.quota_deadline.is_some_and(|pending| pending <= at) {
            return;
        }
        let delay = std::time::Duration::from_secs((at - t) as u64);
        let Ok(when) = dispatch2::DispatchTime::try_from(delay) else {
            return;
        };
        if dispatch2::DispatchQueue::main()
            .after(when, move || {
                update(|s| {
                    if s.quota_deadline == Some(at) {
                        s.quota_deadline = None;
                    }
                });
            })
            .is_ok()
        {
            self.quota_deadline = Some(at);
        }
    }
    fn render(&mut self, m: Main) {
        self.render_status(m, false);
        if self.tray.pop.isShown() {
            self.paint(m)
        }
    }
    fn render_status(&mut self, m: Main, advance: bool) {
        let t = now();
        let (deadline, multiple) = status::select(&self.reports, &mut self.last_quota, t, advance);
        if multiple && !self.rotation_pending {
            let delay = std::time::Duration::from_secs(5);
            if let Ok(when) = dispatch2::DispatchTime::try_from(delay) {
                self.rotation_pending = dispatch2::DispatchQueue::main()
                    .after(when, rotate_status)
                    .is_ok();
            }
        }
        if let Some(at) = deadline {
            self.watch_expiry(at, t);
        }
        let stale = self.last_quota.is_some() && deadline.is_none();
        let button = self.item.button(m).unwrap();
        let (text, tip, icon) = if let Some(r) = &self.last_quota {
            let used = used_mode();
            let mode = if used {
                lang::pair("已用", "used")
            } else {
                lang::pair("剩余", "remaining")
            };
            let value = pct(r.line.left, used);
            let mut tip = format!("{} · {}  {mode} {value}", r.name, lang::text(&r.line.label));
            if stale {
                tip.push_str(&format!(" · {}", lang::text("记录已过期")));
            }
            tip.push_str(&format!(
                "\n{}  {}",
                lang::pair("上次更新", "Last updated"),
                stamp(r.at)
            ));
            // Figure spaces align the decimal point. A punctuation space reserves the alert slot.
            let padding = "\u{2007}".repeat(6usize.saturating_sub(value.len()));
            let warning = if !stale && r.line.left < 10. {
                "!"
            } else {
                "\u{2008}"
            };
            (
                format!(" {padding}{value}{warning}"),
                tip,
                marks::status_icon(r.provider, m),
            )
        } else {
            (
                "".into(),
                lang::text("TokenTray · 暂无近期额度").into_owned(),
                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &ns("chart.pie"),
                    Some(&ns("TokenTray")),
                ),
            )
        };
        // Avoid shifting adjacent menu extras as the percentage changes width.
        let width = if self.last_quota.is_some() { 84. } else { -1. };
        if self.item.length() != width {
            self.item.setLength(width);
        }
        button.setAlignment(NSTextAlignment::Left);
        button.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
            13., 0.,
        )));
        button.setTitle(&ns(&text));
        button.setAppearsDisabled(stale);
        button.setToolTip(Some(&ns(&tip)));
        button.setImage(icon.as_deref());
        button.setImagePosition(NSCellImagePosition::ImageLeft);
    }
    fn populate(&self, m: Main, menu: &NSMenu) {
        menu.removeAllItems();
        let used = used_mode();
        menu.setAutoenablesItems(false);
        let sep = || menu.addItem(&NSMenuItem::separatorItem(m));
        let add = |menu: &NSMenu, title: &str, tag: isize, enabled: bool| {
            let it = NSMenuItem::new(m);
            it.setTitle(&ui(title));
            it.setEnabled(enabled);
            it.setTag(tag);
            // Handler lives as long as the app. click: only receives NSMenuItems.
            if tag >= 0 {
                unsafe {
                    it.setTarget(Some(&self.target));
                    it.setAction(Some(sel!(click:)));
                }
            }
            menu.addItem(&it);
            it
        };
        add(menu, "自动更新已安装的 CLI", 7, !self.manager.running).setState(automatic() as isize);
        let policies = NSMenu::new(m);
        policies.setAutoenablesItems(false);
        let cfg = manager::read(&home().join("Library/Application Support/CLIManager/config.json"))
            .unwrap_or_default();
        for (i, _) in &self.found {
            let (id, name) = TOOLS[*i];
            if id == "cursor-agent"
                && find(id)
                    .and_then(|p| p.canonicalize().ok())
                    .is_some_and(|p| Some(p) == find("grok").and_then(|p| p.canonicalize().ok()))
            {
                continue;
            }
            let tool = NSMenu::new(m);
            tool.setAutoenablesItems(false);
            let settings = &cfg["tools"][id];
            let policy = settings["policy"]
                .as_str()
                .or(cfg["default_policy"].as_str())
                .unwrap_or("auto");
            for (j, (value, title)) in [
                ("auto", "自动更新"),
                ("notify", "仅通知"),
                ("manual", "手动"),
            ]
            .iter()
            .enumerate()
            {
                add(
                    &tool,
                    title,
                    200 + (*i * 5 + j) as isize,
                    !self.manager.running,
                )
                .setState((*value == policy) as isize);
            }
            let pinned = settings["pin"].is_string();
            add(
                &tool,
                if pinned {
                    "解除锁定"
                } else {
                    "锁定当前版本"
                },
                200 + (*i * 5 + if pinned { 4 } else { 3 }) as isize,
                !self.manager.running,
            );
            add(&policies, name, -1, true).setSubmenu(Some(&tool));
        }
        add(menu, "更新策略", -1, true).setSubmenu(Some(&policies));
        add(
            menu,
            &clim::summary(),
            8,
            clim::receipt()["timestamp"].is_i64(),
        );
        sep();
        let languages = NSMenu::new(m);
        languages.setAutoenablesItems(false);
        for (id, title) in std::iter::once("跟随系统").chain(i18n::NAMES).enumerate() {
            let item = add(&languages, title, -1, true);
            item.setTag(id as isize);
            item.setState((lang::choice() == id as isize) as isize);
            // This submenu has its own action. Its indices are not tray commands.
            unsafe {
                item.setTarget(Some(&self.target));
                item.setAction(Some(sel!(selectLanguage:)));
            }
        }
        add(
            menu,
            lang::pair("语言 / Language", "Language / 语言"),
            -1,
            true,
        )
        .setSubmenu(Some(&languages));
        add(menu, "显示已用额度", 0, true).setState(used as isize);
        let sources = NSMenu::new(m);
        sources.setAutoenablesItems(false);
        for (i, path) in &self.found {
            let i = *i;
            let kind = match quota_reader(TOOLS[i].0) {
                Some(_) if path.is_dir() => "本地记录",
                Some(_) => "联网查询",
                _ => "仅显示安装状态",
            };
            let it = add(
                &sources,
                &format!("{} · {kind}", display_name(i)),
                TOOL_TAG + i as isize,
                true,
            );
            it.setState(visible(i) as isize);
            it.setToolTip(Some(&ns(&path.to_string_lossy())));
        }
        add(&sources, "每 5 分钟重新扫描，隐藏后停止刷新", -1, false);
        add(menu, "显示 CLI", -1, !self.found.is_empty()).setSubmenu(Some(&sources));
        sep();
        add(
            menu,
            self.app_status.unwrap_or(&app_menu::label()),
            9,
            !self.manager.running,
        );
        add(
            menu,
            lang::pair(
                "自动检查 TokenTray 更新",
                "Automatically check for TokenTray updates",
            ),
            5,
            true,
        )
        .setState(app_notice::enabled() as isize);
        add(menu, "GitHub 项目主页", 6, true).setImage(marks::github().as_deref());
        add(menu, "退出 TokenTray", 4, self.app_status.is_none());
    }
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--sync-desktop-shortcut") {
        let dark = match std::env::args().nth(2).as_deref() {
            Some("dark") => true,
            Some("light") => false,
            _ => std::process::exit(2),
        };
        if app_icon::switch(&home(), dark).is_err() {
            std::process::exit(1);
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--install-desktop-shortcut") {
        autoreleasepool(|_| {
            if let Err(e) = app_icon::install(&home(), app_icon::dark(Main::new().unwrap())) {
                eprintln!("TokenTray: {e}");
                std::process::exit(1);
            }
        });
        return;
    }
    autoreleasepool(|_| lang::init());
    // Recovery also runs for read-only invocations, before spawning CLIs.
    if releases::has_pending() && jobs::lock().is_none() {
        eprintln!(
            "TokenTray: {} ~/.local/bin/.tokentray-pending-v1",
            lang::pair(
                "存在待恢复安装，无法取得锁或文件已被其他程序修改。保留原文件与备份。",
                "Pending recovery blocked by a lock or changed files. Backups retained."
            )
        );
        std::process::exit(3);
    }
    if let Some(code) = autoreleasepool(|_| clim::entry()) {
        std::process::exit(code)
    }
    if let Some(flag) = std::env::args()
        .nth(1)
        .filter(|s| s == "--snapshot" || s == "--all")
    {
        println!("{:?}", local());
        if flag == "--all" {
            for tool in ["grok", "agy"] {
                println!("{:?}", query(tool))
            }
        }
        return;
    }
    if let Some(flag) = std::env::args()
        .nth(1)
        .filter(|s| s == "--list" || s == "--check")
    {
        let result = manager::check(flag == "--check");
        if let Some(e) = result.error {
            eprintln!("{}", lang::text(e));
            std::process::exit(1)
        }
        for row in result.rows {
            println!(
                "{}\t{}\t{}\t{}\t{}",
                row.name,
                row.local,
                row.status,
                row.policy,
                row.path.display()
            );
        }
        return;
    }
    let m = Main::new().unwrap();
    let app = autoreleasepool(|_| {
        let app = NSApplication::sharedApplication(m);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(-1.);
        let target: Retained<Handler> = unsafe { msg_send![Handler::alloc(m), init] };
        let status = item.button(m).unwrap();
        unsafe {
            status.setTarget(Some(&target));
            status.setAction(Some(sel!(togglePanel:)));
        }
        // NSTimer retains the target and calls tick: on the main run loop.
        unsafe {
            let timer: *mut AnyObject = msg_send![objc2::class!(NSTimer),scheduledTimerWithTimeInterval:300.0f64,target:&*target,selector:sel!(tick:),userInfo:std::ptr::null::<AnyObject>(),repeats:true];
            let _: () = msg_send![timer,setTolerance:15.0f64];
        }
        APP.with(|a| {
            a.set(RefCell::new(State {
                item,
                target,
                found: vec![],
                reports: Default::default(),
                last_quota: None,
                quota_deadline: None,
                rotation_pending: false,
                queries: Default::default(),
                manager: Default::default(),
                app_status: None,
                app_checks: Default::default(),
                _notice_delegate: if std::env::args().any(|a| a == "--smoke") {
                    None
                } else {
                    app_notice::register()
                },
                tray: tray::Tray::new(m),
            }))
            .ok()
            .unwrap()
        });
        if std::env::args().any(|s| s == "--smoke") {
            app.finishLaunching();
            println!("locale {} / {}", lang::choice(), lang::text("剩余额度"));
            for (i, (id, _)) in TOOLS.iter().enumerate() {
                let image = marks::icon(i, m).expect(id);
                assert!(image.isTemplate() && image.isValid(), "{id}");
            }
            println!("{} brand marks OK", TOOLS.len());
            update(|s| {
                s.found = scan();
                if visible(0) {
                    s.reports[0] = Some(local())
                }
            });
            tray::smoke(m, std::env::args().any(|s| s == "--check-manager"));
            lang::preferences().synchronize();
            println!("AppKit menu OK");
            std::process::exit(0);
        }
        app_icon::watch(m, &status);
        if std::env::args().nth(1).as_deref() == Some("--tokentray-relaunch") {
            dispatch2::DispatchQueue::main().exec_async(|| {
                if !self_update::acknowledge() {
                    std::process::exit(1)
                }
                refresh();
                app_menu::poll(false);
            });
        } else {
            refresh();
            app_menu::poll(false);
        }
        app
    });
    app.run();
}
