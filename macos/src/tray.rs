use super::*;
use objc2_foundation::{NSArray, NSRectEdge};
// The popover root receives page gestures not handled by a child control.
define_class!(
    #[unsafe(super=NSView)]
    #[thread_kind=MainThreadOnly]
    struct PanelRoot;
    impl PanelRoot {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts(&self)->bool{true}
        #[unsafe(method(keyDown:))]
        fn key(&self,e:&NSEvent){
            match e.keyCode(){
                48=>switch(!state(|s|s.tray.cli)),
                123=>turn(false),
                124=>turn(true),
                96 if state(|s|s.tray.cli)=>start_check(true),
                53=>state(|s|s.tray.pop.clone()).close(),
                _=>unsafe{let _:()=msg_send![super(self),keyDown:e];}
            }
        }
        #[unsafe(method(scrollWheel:))]
        fn scroll(&self,e:&NSEvent){
            let delta=e.scrollingDeltaY();
            if delta.abs()<0.4||e.momentumPhase().0!=0{return}
            thread_local!{static LAST:std::cell::Cell<f64>=const{std::cell::Cell::new(0.)};}
            LAST.with(|last|{
                if e.timestamp()-last.get()>0.32{
                    last.set(e.timestamp());turn(delta<0.);
                }
            });
        }
    }
);
fn switch(cli: bool) {
    update(|s| s.tray.cli = cli);
    if cli
        && state(|s| {
            (s.manager.checked == 0
                || clim::receipt()["timestamp"].as_i64().unwrap_or(0) > s.manager.checked)
                && !s.manager.running
        })
    {
        start_check(true)
    }
}
fn turn(next: bool) {
    if !state(|s| s.tray.cli) {
        return;
    }
    update(|s| {
        let count = if s.tray.catalog {
            jobs::catalog().len()
        } else {
            s.manager.rows.len()
        };
        let max = count.saturating_sub(1) / PAGE;
        s.tray.page = if next {
            (s.tray.page + 1).min(max)
        } else {
            s.tray.page.min(max).saturating_sub(1)
        };
    });
}

const PAGE: usize = 5;
const HEIGHT: f64 = 432.;
pub struct Tray {
    opening: std::cell::Cell<u64>,
    invitation: star::Invitation,
    meters: palette::Meters,
    scroll: RefCell<Option<Retained<NSScrollView>>>,
    pub pop: Retained<NSPopover>,
    root: Retained<NSView>,
    pub cli: bool,
    catalog: bool,
    pub page: usize,
    pub message: String,
}
fn state<R>(f: impl FnOnce(&State) -> R) -> R {
    APP.with(|a| f(&a.get().unwrap().borrow()))
}
fn name(i: usize) -> &'static str {
    match TOOLS[i].0 {
        "codex" => "OpenAI Codex CLI",
        "agy" => "Antigravity CLI",
        "grok" => "Grok Build CLI",
        "cursor-agent" => "Cursor Agent CLI",
        "gemini-api" => "Gemini API CLI",
        "claude" => "Claude Code",
        "gemini" => "Gemini CLI",
        "qwen" => "Qwen Code",
        "copilot" => "GitHub Copilot CLI",
        "opencode" => "OpenCode",
        "kimi" => "Kimi Code CLI",
        "aider" => "Aider",
        "cline" => "Cline CLI",
        "goose" => "Goose CLI",
        _ => "ego-browser",
    }
}
fn line(v: &NSView, y: f64) {
    let b = NSBox::initWithFrame(NSBox::alloc(v.mtm()), rect(15., y, WIDTH - 30., 1.));
    b.setBoxType(NSBoxType::Separator);
    v.addSubview(&b);
}
impl Tray {
    pub fn new(m: Main) -> Self {
        let pop = NSPopover::new(m);
        pop.setBehavior(NSPopoverBehavior::Transient);
        pop.setAnimates(false);
        let root: Retained<PanelRoot> =
            unsafe { msg_send![PanelRoot::alloc(m),initWithFrame:rect(0.,0.,WIDTH,HEIGHT)] };
        let root: Retained<NSView> = root.into_super();
        let controller = NSViewController::new(m);
        controller.setView(&root);
        pop.setContentViewController(Some(&controller));
        Self {
            opening: Default::default(),
            invitation: Default::default(),
            meters: Default::default(),
            scroll: Default::default(),
            pop,
            root,
            cli: false,
            catalog: false,
            page: 0,
            message: String::new(),
        }
    }
}
fn fit_button(b: &NSButton, mut points: f64, bold: bool) {
    loop {
        let font = if bold {
            NSFont::boldSystemFontOfSize(points)
        } else {
            NSFont::systemFontOfSize(points)
        };
        b.setFont(Some(&font));
        if b.cell().unwrap().cellSize().width <= b.frame().size.width || points <= 11. {
            break;
        }
        points -= 1.;
    }
}

impl State {
    fn button(
        &self,
        v: &NSView,
        title: &str,
        tag: isize,
        frame: NSRect,
        bordered: bool,
        enabled: bool,
    ) -> Retained<NSButton> {
        let b = unsafe {
            NSButton::buttonWithTitle_target_action(
                &ui(title),
                Some(&self.target),
                Some(sel!(press:)),
                v.mtm(),
            )
        };
        b.setTag(tag);
        b.setBordered(bordered);
        if bordered && enabled && matches!(tag, 4 | 9 | 10) {
            b.setBezelColor(Some(&palette::accent()));
        }
        b.setFrame(frame);
        b.setToolTip(Some(&ui(title)));
        b.setEnabled(enabled);
        b.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        fit_button(&b, 13., false);
        v.addSubview(&b);
        b
    }
    fn tab(&self, v: &NSView, title: &str, tag: isize, x: f64, y: f64, selected: bool) {
        let b = self.button(v, title, tag, rect(x, y, 103., 30.), false, true);
        if selected {
            fit_button(&b, 14., true);
            palette::surface(v, rect(x + 16., y, 71., 3.), 1.5, &palette::accent());
        } else {
            b.setContentTintColor(Some(&palette::muted()))
        }
    }
    fn invitation_row(&self, v: &NSView) {
        label(
            v,
            "TokenTray 对你有帮助吗？",
            18.,
            9.,
            208.,
            12.,
            false,
            &palette::muted(),
        );
        let title = format!("☆ {} ↗", lang::text("在 GitHub 点个 Star"));
        let link = self.button(v, &title, 11, rect(230., 5., 182., 28.), false, true);
        link.setContentTintColor(Some(&NSColor::linkColor()));
        link.setAlignment(NSTextAlignment::Right);
        fit_button(&link, 12., false);
        let dismiss = self.button(v, "×", 12, rect(420., 5., 30., 28.), false, true);
        dismiss.setContentTintColor(Some(&palette::muted()));
        fit_button(&dismiss, 17., false);
        for (button, description, key) in [
            (&link, "打开 GitHub 项目主页，手动点 Star", "g"),
            (&dismiss, "永久关闭 Star 邀请", "x"),
        ] {
            let name = ui(description);
            button.setAccessibilityLabel(Some(&name));
            button.setToolTip(Some(&ns(&format!("{} (⌥⌘{})", name, key.to_uppercase()))));
            button.setKeyEquivalent(&ns(key));
            button.setKeyEquivalentModifierMask(
                NSEventModifierFlags::Option | NSEventModifierFlags::Command,
            );
        }
    }
    pub fn paint(&self, m: Main) {
        let t = &self.tray;
        let mut quota = vec![];
        if !t.cli {
            // Group by capability, not the latest response, so loading and
            // failed checks keep their place. Leave CLI Manager order intact.
            let mut rows: Vec<_> = self.found.iter().filter(|(i, _)| visible(*i)).collect();
            rows.sort_by_key(|(i, _)| quota_reader(TOOLS[*i].0).is_none());
            for (i, path) in rows {
                let view = match self.reports.get(*i).and_then(Option::as_ref) {
                    Some(r) => panel(m, *i, r, now(), used_mode(), &t.meters),
                    None => compact(
                        m,
                        *i,
                        if quota_reader(TOOLS[*i].0).is_none() {
                            "已安装"
                        } else {
                            "正在读取…"
                        },
                    ),
                };
                view.setToolTip(Some(&ns(&path.to_string_lossy())));
                quota.push(view);
            }
        }
        let invite = !t.cli && t.invitation.visible();
        let footer = if invite { 32. } else { 0. };
        let full_height = if t.cli {
            HEIGHT
        } else {
            (98. + quota
                .iter()
                .map(|v| v.frame().size.height + 4.)
                .sum::<f64>())
            .max(168.)
                + footer
        };
        // Leave the tabs and refresh action in reach on small displays.
        let limit = self
            .item
            .button(m)
            .and_then(|b| b.window())
            .and_then(|w| w.screen())
            .map_or(660., |screen| {
                (screen.visibleFrame().size.height - 60.).clamp(HEIGHT, 660.)
            });
        let h = full_height.min(limit);
        let previous = t.scroll.take();
        let view = NSView::initWithFrame(NSView::alloc(m), rect(0., 0., WIDTH, h));
        let v = &*view;
        palette::surface(v, v.bounds(), 0., &palette::background());
        self.tab(
            v,
            if used_mode() {
                "已用额度"
            } else {
                "剩余额度"
            },
            1,
            6.,
            h - 38.,
            !t.cli,
        );
        self.tab(v, "CLI 管理", 2, 114., h - 38., t.cli);
        self.button(
            v,
            "•••",
            3,
            rect(WIDTH - 45., h - 38., 35., 30.),
            false,
            true,
        )
        .setToolTip(Some(&ui("显示设置、自动更新与退出")));
        line(v, h - 44.);
        if t.cli {
            self.tools_page(v)
        } else {
            let mut y = full_height - 50.;
            if quota.is_empty() {
                label(
                    v,
                    "暂无可显示的工具，请检查显示设置",
                    24.,
                    72. + footer,
                    WIDTH - 50.,
                    13.,
                    false,
                    &NSColor::secondaryLabelColor(),
                );
            }
            let document = if full_height > h {
                let scroll = NSScrollView::initWithFrame(
                    NSScrollView::alloc(m),
                    rect(0., 48. + footer, WIDTH, h - 98. - footer),
                );
                scroll.setDrawsBackground(false);
                scroll.setHasVerticalScroller(true);
                scroll.setScrollerStyle(NSScrollerStyle::Overlay);
                let doc = NSView::initWithFrame(
                    NSView::alloc(m),
                    rect(0., 0., WIDTH, full_height - 98. - footer),
                );
                scroll.setDocumentView(Some(&doc));
                v.addSubview(&scroll);
                let offset = previous
                    .filter(|_| t.pop.isShown())
                    .and_then(|old| {
                        let top = old.documentVisibleRect().max().y;
                        old.documentView()
                            .map(|content| content.bounds().size.height - top)
                    })
                    .unwrap_or(0.);
                doc.scrollPoint(NSPoint::new(0., (full_height - h - offset).max(0.)));
                t.scroll.replace(Some(scroll));
                y -= 48. + footer;
                doc
            } else {
                view.clone()
            };
            for sub in quota {
                y -= sub.frame().size.height;
                sub.setFrameOrigin(NSPoint::new(0., y));
                document.addSubview(&sub);
                y -= 4.;
            }
            self.button(
                v,
                self.app_status.unwrap_or(if self.queries.busy() {
                    "正在刷新…"
                } else {
                    "刷新额度"
                }),
                4,
                rect(12., 10. + footer, WIDTH - 24., 30.),
                true,
                !self.queries.busy() && self.app_status.is_none(),
            );
            if invite {
                self.invitation_row(v);
            }
        }
        let size = NSSize::new(WIDTH, h);
        t.root.setFrameSize(size);
        t.root.setSubviews(&NSArray::from_slice(&[v]));
        t.pop.setContentSize(size);
        if t.pop.isShown() {
            t.meters.animate();
        }
    }
    fn tools_page(&self, v: &NSView) {
        let mgr = &self.manager;
        let t = &self.tray;
        let catalog = jobs::catalog();
        let installed = if mgr.checked == 0 {
            TOOLS.len() - catalog.len()
        } else {
            mgr.rows.len()
        };
        let total = if t.catalog { catalog.len() } else { installed };
        let pages = total.div_ceil(PAGE).max(1);
        let page = t.page.min(pages - 1);
        let ready = !mgr.running && mgr.error.is_none() && mgr.checked > 0;
        let count = mgr.rows.iter().filter(|r| r.update).count();
        let muted = palette::muted();
        label(
            v,
            &if mgr.running {
                "正在检查…".into()
            } else if mgr.error.is_some() {
                "检查失败".into()
            } else {
                format!("{count} 项可更新")
            },
            226.,
            HEIGHT - 36.,
            WIDTH - 274.,
            11.,
            false,
            &muted,
        );
        self.tab(
            v,
            &format!("已安装 {installed}"),
            5,
            6.,
            HEIGHT - 82.,
            !t.catalog,
        );
        self.tab(
            v,
            &format!("工具库 {}", catalog.len()),
            6,
            114.,
            HEIGHT - 82.,
            t.catalog,
        );
        self.button(
            v,
            "‹",
            7,
            rect(WIDTH - 138., HEIGHT - 81., 30., 30.),
            false,
            page > 0,
        );
        self.button(
            v,
            "›",
            8,
            rect(WIDTH - 42., HEIGHT - 81., 30., 30.),
            false,
            page + 1 < pages,
        );
        label(
            v,
            &format!("{} / {pages}", page + 1),
            WIDTH - 89.,
            HEIGHT - 79.,
            50.,
            12.,
            false,
            &muted,
        );
        let ids: Vec<_> = if t.catalog {
            catalog
        } else if mgr.checked == 0 {
            TOOLS
                .iter()
                .map(|t| t.0)
                .filter(|n| find(n).is_some())
                .collect()
        } else {
            mgr.rows.iter().map(|r| r.name).collect()
        };
        if ids.is_empty() {
            label(
                v,
                if t.catalog {
                    "已安装全部工具"
                } else {
                    "暂无已安装工具"
                },
                22.,
                225.,
                WIDTH - 50.,
                13.,
                false,
                &muted,
            );
        }
        for (pos, id) in ids.iter().skip(page * PAGE).take(PAGE).enumerate() {
            let idx = TOOLS.iter().position(|t| &t.0 == id).unwrap();
            let y = HEIGHT - 143. - pos as f64 * 56.;
            let row = mgr.rows.iter().find(|r| &r.name == id);
            let job = if ready { jobs::plan(id, row) } else { None };
            let (subtitle, action, enabled) = if let Some(r) = row {
                let status = if let Some(active) = &r.active {
                    if !lang::simplified_chinese() {
                        format!("{} · {}", r.local, lang::current().t("Restart to apply"))
                    } else {
                        format!("{} · 运行 {} · 待重启", r.local, active)
                    }
                } else if r.status == "已是最新" {
                    format!(
                        "{}  ·  {}",
                        r.local,
                        if automatic() && r.policy == "自动" {
                            "自动更新"
                        } else if r.policy == "自动" {
                            "自动更新已关"
                        } else {
                            &r.policy
                        }
                    )
                } else {
                    format!("{}   {}", r.local, lang::text(&r.status))
                };
                let action = if job.is_some() {
                    if r.update {
                        "更新"
                    } else {
                        "运行更新器"
                    }
                } else if r.status == "检查失败" {
                    "重试"
                } else if r.status == "已是最新" {
                    "已是最新"
                } else if r.update {
                    "更新说明"
                } else {
                    "详情"
                };
                (status, action, ready && action != "已是最新")
            } else if t.catalog {
                (
                    format!(
                        "{}   ·   未安装",
                        if matches!(*id, "kimi" | "aider") {
                            "uv"
                        } else if job.is_some() {
                            "npm"
                        } else {
                            "官方渠道"
                        }
                    ),
                    if job.is_some() {
                        "安装"
                    } else {
                        "安装说明"
                    },
                    ready,
                )
            } else {
                ("正在读取版本…".into(), "检查中", false)
            };
            palette::card(v, rect(10., y, WIDTH - 20., 52.));
            marks::add(v, idx, 22., y + 27.);
            let title = self.button(
                v,
                name(idx),
                500 + idx as isize,
                rect(46., y + 24., WIDTH - 199., 24.),
                false,
                true,
            );
            title.setAlignment(NSTextAlignment::Left);
            title.setFont(Some(&NSFont::boldSystemFontOfSize(14.)));
            if let Some(r) = row {
                title.setToolTip(Some(&ns(&format!(
                    "{}  {}",
                    r.path.display(),
                    lang::text(&r.policy)
                ))))
            }
            label(v, &subtitle, 47., y + 1., WIDTH - 199., 12., false, &muted);
            self.button(
                v,
                action,
                100 + idx as isize,
                rect(WIDTH - 147., y + 12., 133., 30.),
                enabled,
                enabled,
            );
        }
        let info = mgr.error.map(String::from).unwrap_or_else(|| {
            if let Some(status) = self.app_status {
                status.into()
            } else if !t.message.is_empty() {
                t.message.clone()
            } else if mgr.checked > 0 {
                format!("上次检查  {}", stamp(mgr.checked))
            } else {
                "正在检查工具版本…".into()
            }
        });
        label(v, &info, 17., 43., WIDTH - 30., 11., false, &muted);
        let bulk = if ready && !t.catalog {
            jobs::batch(mgr).len()
        } else {
            0
        };
        self.button(
            v,
            if t.catalog {
                "重新扫描"
            } else {
                "检查更新"
            },
            9,
            rect(
                12.,
                10.,
                if bulk >= 2 {
                    WIDTH / 2. - 16.
                } else {
                    WIDTH - 24.
                },
                30.,
            ),
            true,
            !mgr.running,
        );
        if bulk >= 2 {
            self.button(
                v,
                &format!("全部更新 ({bulk})"),
                10,
                rect(WIDTH / 2. + 4., 10., WIDTH / 2. - 16., 30.),
                true,
                true,
            );
        }
    }
}
// System menu tracking can consume a click without deactivating the popover.
// Sample only mouse-down counts while shown, so even a short click is detected.
fn mouse_downs() -> [u32; 3] {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceCounterForEventType(state: i32, event: u32) -> u32;
    }
    // Combined session state, left / right / other mouse down.
    [1, 3, 25].map(|event| unsafe { CGEventSourceCounterForEventType(0, event) })
}

fn dismiss_at(m: Main, point: NSPoint) {
    use objc2_foundation::NSPointInRect;
    let (pop, button) = state(|s| (s.tray.pop.clone(), s.item.button(m).unwrap()));
    let Some(window) = button.window() else {
        return;
    };
    // Let the status button toggle on mouse-up without reopening the panel.
    let item = window.frame();
    if NSPointInRect(point, item) {
        return;
    }
    let screens = NSScreen::screens(m);
    for i in 0..screens.count() {
        let screen = screens.objectAtIndex(i);
        let frame = screen.frame();
        let top = frame.max().y;
        let height = (top - screen.visibleFrame().max().y).max(item.size.height);
        if NSPointInRect(
            point,
            rect(frame.origin.x, top - height, frame.size.width, height),
        ) {
            pop.close();
            return;
        }
    }
}

fn watch_menu_bar(opening: u64, previous: [u32; 3]) {
    let Ok(when) = dispatch2::DispatchTime::try_from(std::time::Duration::from_millis(40)) else {
        return;
    };
    let _ = dispatch2::DispatchQueue::main().after(when, move || {
        if !state(|s| s.tray.opening.get() == opening && s.tray.pop.isShown()) {
            return;
        }
        let current = mouse_downs();
        if current != previous {
            dismiss_at(Main::new().unwrap(), NSEvent::mouseLocation());
        }
        watch_menu_bar(opening, current);
    });
}

pub fn close() {
    let pop = state(|s| s.tray.pop.clone());
    if pop.isShown() {
        pop.close();
    }
}

pub fn show(m: Main) {
    if NSApplication::sharedApplication(m).modalWindow().is_some() {
        return;
    }
    let (pop, button) = state(|s| (s.tray.pop.clone(), s.item.button(m).unwrap()));
    if pop.isShown() {
        pop.close();
        return;
    }
    state(|s| {
        s.tray.invitation.hide();
        s.tray.meters.reset();
        s.paint(m)
    });
    pop.showRelativeToRect_ofView_preferredEdge(button.bounds(), &button, NSRectEdge::MinY);
    if !pop.isShown() {
        return;
    }
    let opening = state(|s| {
        s.tray.meters.animate();
        // Count only a successful user opening. Repaints and tab changes keep
        // the current opening's invitation without consuming another view.
        s.tray.invitation.opened(!s.tray.cli);
        if s.tray.invitation.visible() {
            s.paint(m);
        }
        let n = s.tray.opening.get().wrapping_add(1);
        s.tray.opening.set(n);
        n
    });
    watch_menu_bar(opening, mouse_downs());
    let root = state(|s| s.tray.root.clone());
    if let Some(w) = root.window() {
        w.makeFirstResponder(Some(&root));
    }
}
fn ask(title: &str, body: &str, confirm: bool) -> bool {
    let m = Main::new().unwrap();
    let a = NSAlert::new(m);
    a.setMessageText(&ui(title));
    if body.contains('/') || body.contains('\n') {
        a.setInformativeText(&ns(body));
    } else {
        a.setInformativeText(&ui(body));
    }
    a.addButtonWithTitle(&ui(if confirm { "取消" } else { "好" }));
    if confirm {
        a.addButtonWithTitle(&ui("继续"));
    }
    a.runModal() == 1001
}
fn open_site(id: &str) {
    let url = jobs::homepage(id);
    if id == "ego-browser" {
        ask("ego-browser", "由 ego lite 应用管理。", false);
        return;
    }
    let _ = std::process::Command::new("/usr/bin/open")
        .arg(url)
        .status();
}
pub fn press(b: &NSButton) {
    let tag = b.tag();
    match tag {
        1 | 2 => switch(tag == 2),
        3 => {
            let m = b.mtm();
            // The button belongs to a transient popover and can disappear on
            // the next quota repaint. Track the menu independently on screen.
            let Some(window) = b.window() else { return };
            let anchor = window
                .convertRectToScreen(b.convertRect_toView(b.bounds(), None))
                .origin;
            close();
            let menu = NSMenu::new(m);
            state(|s| s.populate(m, &menu));
            if std::env::args().any(|a| a == "--smoke") {
                let tracked = menu.clone();
                let check = block2::RcBlock::new(move || {
                    assert!(!state(|s| s.tray.pop.isShown()));
                    tracked.cancelTrackingWithoutAnimation();
                    println!("Settings menu tracked without popover");
                });
                unsafe {
                    let modes = NSArray::from_slice(&[NSEventTrackingRunLoopMode]);
                    let run_loop: *mut AnyObject =
                        msg_send![objc2::class!(NSRunLoop), currentRunLoop];
                    let _: () = msg_send![run_loop, performInModes:&*modes, block:&*check];
                }
            }
            menu.popUpMenuPositioningItem_atLocation_inView(None, anchor, None);
        }
        4 => refresh(),
        5 | 6 => update(|s| {
            s.tray.catalog = tag == 6;
            s.tray.page = 0
        }),
        7 | 8 => turn(tag == 8),
        9 => start_check(true),
        10 => launch(Some(state(|s| jobs::batch(&s.manager)))),
        11 | 12 => {
            if !state(|s| s.tray.pop.isShown() && !s.tray.cli && s.tray.invitation.visible()) {
                return;
            }
            state(|s| {
                s.tray.invitation.dismiss();
                s.paint(b.mtm());
            });
            if tag == 11 {
                close();
                star::open_project();
            }
        }
        500.. => {
            let i = (tag - 500) as usize;
            if find(TOOLS[i].0).is_some() {
                reveal(i)
            } else {
                open_site(TOOLS[i].0)
            }
        }
        100.. => {
            let i = (tag - 100) as usize;
            let id = TOOLS[i].0;
            let (job, retry, details) = state(|s| {
                let r = s.manager.rows.iter().find(|r| r.name == id);
                (
                    jobs::plan(id, r),
                    r.is_some_and(|r| r.status == "检查失败"),
                    r.filter(|r| !r.update).map(|r| {
                        format!(
                            "{} {}\n{}\n{}",
                            r.local,
                            lang::text(&r.status),
                            r.path.display(),
                            lang::text(&r.policy)
                        )
                    }),
                )
            });
            if let Some(j) = job {
                launch(Some(vec![j]))
            } else if retry {
                start_check(true)
            } else if let Some(d) = details {
                ask(name(i), &d, false);
            } else {
                open_site(id)
            }
        }
        _ => (),
    }
}
fn launch(batch: Option<Vec<jobs::Job>>) {
    if state(|s| s.manager.running) {
        return;
    }
    if let Some(jobs) = &batch {
        if jobs.is_empty() {
            return;
        }
        let detail = jobs
            .iter()
            .map(|j| j.description())
            .collect::<Vec<_>>()
            .join("\n");
        if !ask("确认执行以下 CLI 操作？", &detail, true) {
            return;
        }
    }
    update(|s| {
        s.manager.running = true;
        s.tray.message = "正在核对版本和安装路径…".into()
    });
    std::thread::spawn(move || {
        let (report, msg) = jobs::run(batch, |text| {
            dispatch2::DispatchQueue::main().exec_async(move || update(|s| s.tray.message = text))
        });
        dispatch2::DispatchQueue::main().exec_async(move || {
            update(|s| {
                s.manager = report;
                s.tray.message = msg;
                s.tray.catalog = false;
                s.tray.page = 0;
            });
            refresh();
        });
    });
}
pub fn toggle_auto() {
    let on = !automatic();
    if on && jobs::legacy() {
        ask(
            "原 CLI Manager 仍在使用",
            "请先退出旧应用并停用它的启动项。",
            false,
        );
        return;
    }
    if on
        && !ask(
            "开启自动更新？",
            "每 6 小时检查一次，仅升级已安装且已确认有新版本的工具。",
            true,
        )
    {
        return;
    }
    NSUserDefaults::standardUserDefaults().setBool_forKey(on, &ns("AutomaticCLIUpdates"));
    if on {
        schedule(true)
    } else {
        clim::cancel_request();
        update(|_| {})
    }
}
pub fn policy(tag: usize) {
    let id = TOOLS[tag / 5].0;
    let action = tag % 5;
    let mut args = vec![
        match action {
            3 => "pin",
            4 => "unpin",
            _ => "policy",
        }
        .to_string(),
        id.into(),
    ];
    if action < 3 {
        args.push(["auto", "notify", "manual"][action].into())
    }
    update(|s| {
        s.manager.running = true;
        s.tray.message = "保存更新策略…".into()
    });
    std::thread::spawn(move || {
        let ok = settings::command(&args) == Some(0);
        dispatch2::DispatchQueue::main().exec_async(move || {
            update(|s| {
                s.manager.running = false;
                s.tray.message = if ok {
                    "更新策略已保存"
                } else {
                    "无法保存，请检查配置"
                }
                .into()
            });
            if ok {
                start_check(true)
            }
        });
    });
}
pub fn smoke(m: Main, online: bool) {
    // Exercise the actual AppKit font metrics of the fixture, including
    // nested quota timestamps and CLI catalog subtitles.
    fn check_labels(view: &NSView) {
        let children = view.subviews();
        for i in 0..children.count() {
            let child = children.objectAtIndex(i);
            if let Ok(label) = child.clone().downcast::<NSTextField>() {
                let width = label.cell().unwrap().cellSize().width;
                assert!(
                    width <= label.frame().size.width + 1.,
                    "{} needs {width} pt, available {}",
                    label.stringValue(),
                    label.frame().size.width
                );
            } else if child.clone().downcast::<NSButton>().is_err() {
                check_labels(&child);
            }
        }
    }
    fn pump() {
        unsafe {
            let loop_: *mut AnyObject = msg_send![objc2::class!(NSRunLoop), currentRunLoop];
            let until: *mut AnyObject =
                msg_send![objc2::class!(NSDate),dateWithTimeIntervalSinceNow:0.05f64];
            let _: () = msg_send![loop_,runUntilDate:until];
        }
    }
    for _ in 0..5 {
        pump()
    }
    let button = state(|s| s.item.button(m).unwrap());
    eprintln!(
        "status {:?} window {}",
        button.bounds(),
        button.window().is_some()
    );
    let switching = std::env::args().any(|s| s == "--test-language-switch");
    if switching {
        // Age a real status button without waiting a full quota interval.
        let at = now() - 899;
        update(|s| {
            s.reports[0] = Some(Report {
                source: Source::Online,
                name: "Codex".into(),
                at,
                lines: vec![Line {
                    label: "本周".into(),
                    left: 8.,
                    reset: None,
                }],
                note: String::new(),
            });
        });
        let title = button.title();
        assert_eq!(
            title.to_string().trim(),
            format!("{}!", pct(8., used_mode()))
        );
        assert!(!button.appearsDisabled());
        let start = std::time::Instant::now();
        while !button.appearsDisabled() {
            assert!(start.elapsed().as_secs() < 6, "quota did not expire");
            pump();
        }
        assert!(button.isEnabled());
        let title = button.title();
        assert_eq!(title.to_string().trim(), pct(8., used_mode()));
        let tip = button.toolTip().unwrap().to_string();
        assert!(tip.contains(&stamp(at)) && tip.contains(lang::text("记录已过期").as_ref()));
        update(|s| s.reports[0] = Some(Report::default()));
        assert_eq!(button.title(), title);
        assert_eq!(button.toolTip().unwrap().to_string(), tip);
        println!("Stale quota retained, dimmed and timestamped");
    }
    unsafe { button.performClick(None) };
    for _ in 0..5 {
        pump()
    }

    let click = |tag: isize| {
        let b = state(|s| {
            let content = s.tray.root.subviews().objectAtIndex(0);
            let views = content.subviews();
            (0..views.count())
                .filter_map(|idx| views.objectAtIndex(idx).downcast::<NSButton>().ok())
                .find(|b| b.tag() == tag)
                .unwrap()
        });
        assert!(b.isEnabled());
        unsafe { b.performClick(None) };
    };
    assert!(state(|s| s.tray.pop.isShown()));
    if !online {
        let window = button.window().unwrap();
        let item = window.frame();
        let pop = state(|s| s.tray.pop.clone());
        let panel = state(|s| s.tray.root.window().unwrap().frame());
        dismiss_at(m, panel.mid());
        dismiss_at(m, item.mid());
        dismiss_at(m, NSPoint::new(item.mid().x, item.max().y - 1.));
        assert!(pop.isShown());
        unsafe { button.performClick(None) };
        assert!(!pop.isShown());
        unsafe { button.performClick(None) };
        assert!(pop.isShown());
        let screen = window.screen().unwrap().frame();
        dismiss_at(m, NSPoint::new(screen.origin.x + 5., screen.max().y - 5.));
        assert!(!pop.isShown());
        unsafe { button.performClick(None) };
        pump();
        assert!(pop.isShown());
        println!("Menu bar dismissal and status item toggle OK");
    }
    if std::env::args().any(|a| a == "--test-settings") {
        for cli in [false, true] {
            update(|s| s.tray.cli = cli);
            click(3);
            pump();
            assert!(!state(|s| s.tray.pop.isShown()));
            unsafe { button.performClick(None) };
            pump();
            assert!(state(|s| s.tray.pop.isShown()));
        }
        update(|s| s.tray.cli = false);
        println!("Settings dismissal and reopen OK");
    }
    if std::env::args().any(|a| a == "--test-quota-cycle") {
        let started = std::time::Instant::now();
        click(4);
        refresh();
        let mut count = 0;
        loop {
            pump();
            let ready = state(|s| {
                s.reports
                    .iter()
                    .flatten()
                    .filter(|r| r.lines.iter().any(|l| r.fresh(l, now())))
                    .count()
            });
            if ready > count {
                count = ready;
                println!(
                    "cycle {count} ready after {} ms",
                    started.elapsed().as_millis()
                );
            }
            if !state(|s| s.queries.busy()) {
                break;
            }
            assert!(started.elapsed().as_secs() < 60);
        }
        assert!(count >= 2);
        return;
    }
    let kimi_index = TOOLS.iter().position(|t| t.0 == "kimi").unwrap();
    let live_test = std::env::args().find_map(|arg| match arg.as_str() {
        "--test-codex-refresh" => Some(0),
        "--test-kimi-refresh" => Some(kimi_index),
        _ => None,
    });
    if let Some(index) = live_test {
        assert!(visible(index));
        assert!(TOOLS
            .iter()
            .enumerate()
            .all(|(i, tool)| i == index || quota_reader(tool.0).is_none() || !visible(i)));
        for manual in [true, false] {
            let started = now();
            if manual {
                click(4);
            } else {
                let target = state(|s| s.target.clone());
                unsafe {
                    let _: () = msg_send![&*target, tick:&*button];
                }
            }
            assert!(state(|s| s.queries.busy()));
            while state(|s| s.queries.busy()) {
                assert!(now() - started < 25);
                pump();
            }
            state(|s| {
                let report = s.reports[index].as_ref().unwrap();
                assert_eq!(report.source, Source::Online);
                assert!(
                    report.at >= started && report.lines.iter().any(|l| report.fresh(l, now()))
                );
                assert!(!button.appearsDisabled());
            });
            println!(
                "{} online refresh OK (manual={manual})",
                display_name(index)
            );
        }
        if index == kimi_index {
            // Pair the real result with a synthetic peer, without querying any other service.
            update(|s| {
                let mut peer = s.reports[index].clone().unwrap();
                peer.name = "Fixture".into();
                s.reports[0] = Some(peer);
            });
            for expected in [0, index] {
                let started = std::time::Instant::now();
                while state(|s| s.last_quota.as_ref().unwrap().provider) != expected {
                    assert!(started.elapsed().as_secs() < 8);
                    pump();
                }
                assert_eq!(button.image(), marks::status_icon(expected, m));
            }
            state(|s| {
                let r = s.reports[index].as_ref().unwrap();
                let lowest = r
                    .lines
                    .iter()
                    .filter(|l| r.fresh(l, now()))
                    .map(|l| l.left)
                    .reduce(f64::min)
                    .unwrap();
                assert_eq!(s.last_quota.as_ref().unwrap().line.left, lowest);
                assert!(button.toolTip().unwrap().to_string().contains("Kimi Code"));
                println!("Kimi Code rotation OK, {} quota windows", r.lines.len());
            });
        }
    }
    if online {
        click(2);
        let start = std::time::Instant::now();
        while state(|s| s.manager.running) {
            assert!(start.elapsed().as_secs() < 120);
            pump();
        }
        state(|s| {
            assert!(s.manager.online && !s.manager.rows.is_empty());
            for r in &s.manager.rows {
                println!("{} {} {}", r.name, r.local, r.status)
            }
        });
        assert!(state(|s| s.tray.pop.isShown()));
        if state(|s| s.manager.rows.len() > PAGE) {
            click(8);
            click(7);
        }
        click(6);
        assert!(state(|s| s.tray.catalog));
        if jobs::catalog().len() > PAGE {
            click(8);
            click(7);
        }
        click(5);
        click(1);
        assert!(!state(|s| s.tray.cli));
    }
    let menu = NSMenu::new(m);
    state(|s| s.populate(m, &menu));
    assert_eq!(menu.itemAtIndex(0).unwrap().tag(), 7);
    let languages = menu
        .itemWithTitle(&ns(lang::pair("语言 / Language", "Language / 语言")))
        .unwrap()
        .submenu()
        .unwrap();
    assert_eq!(languages.numberOfItems(), 11);
    assert_eq!(languages.itemAtIndex(lang::choice()).unwrap().state(), 1);
    if switching {
        let original = lang::choice();
        // Include Kimi after a gap of tools with no numeric readings.
        let fixtures = [
            (0, "5 小时", 89.),
            (1, "本周", 87.565),
            (2, "Claude / GPT · 周", 100.),
            (kimi_index, "本月", 61.),
        ];
        update(|s| {
            s.found = [0, 1, 2, 4, 6, kimi_index]
                .into_iter()
                .map(|i| (i, format!("fixture/{}", TOOLS[i].0).into()))
                .collect();
        });
        let check_order = || {
            let views = state(|s| s.tray.root.subviews().objectAtIndex(0).subviews());
            let mut rows = Vec::new();
            for idx in 0..views.count() {
                let view = views.objectAtIndex(idx);
                if let Some(tip) = view.toolTip() {
                    if let Some(id) = tip.to_string().strip_prefix("fixture/") {
                        rows.push((view.frame().origin.y, id.to_owned()));
                    }
                }
            }
            rows.sort_by(|a, b| b.0.total_cmp(&a.0));
            let ids: Vec<_> = rows.iter().map(|(_, id)| id.as_str()).collect();
            assert_eq!(
                ids,
                ["codex", "grok", "agy", "kimi", "cursor-agent", "gemini-api"]
            );
        };
        check_order();
        update(|s| {
            for (i, label, left) in fixtures {
                s.reports[i] = Some(Report {
                    source: Source::Online,
                    name: display_name(i).into(),
                    at: now(),
                    lines: vec![Line {
                        label: label.into(),
                        left,
                        reset: Some(now() + 600),
                    }],
                    note: String::new(),
                });
            }
        });
        // Force overflow with multiple windows, then restore the rotation fixture.
        let original_lines = state(|s| s.reports[2].as_ref().unwrap().lines.clone());
        update(|s| {
            let lines = &mut s.reports[2].as_mut().unwrap().lines;
            for i in 0..16 {
                lines.push(Line {
                    label: format!("Test {i}"),
                    left: if i % 2 == 0 { 3. } else { 8. },
                    reset: None,
                });
            }
        });
        let scroll = state(|s| s.tray.scroll.borrow().clone().unwrap());
        let doc = scroll.documentView().unwrap();
        assert!((scroll.documentVisibleRect().max().y - doc.bounds().size.height).abs() < 1.);
        doc.scrollPoint(NSPoint::new(0., 0.));
        update(|_| {});
        assert!(
            state(|s| s
                .tray
                .scroll
                .borrow()
                .as_ref()
                .unwrap()
                .documentVisibleRect()
                .origin
                .y)
                < 1.
        );
        update(|s| s.reports[2].as_mut().unwrap().lines = original_lines);
        assert!(state(|s| s.tray.scroll.borrow().is_none()));
        println!("Quota panel overflow and position OK");
        let width = button.bounds().size.width;
        let cell_width = button.cell().unwrap().cellSize().width;
        let first = state(|s| s.tray.root.subviews().objectAtIndex(0));
        for (provider, _, left) in fixtures {
            let start = std::time::Instant::now();
            while state(|s| s.last_quota.as_ref().unwrap().provider) != provider {
                assert!(start.elapsed().as_secs() < 8, "status did not rotate");
                pump();
            }
            assert!(button
                .toolTip()
                .unwrap()
                .to_string()
                .contains(display_name(provider)));
            assert_eq!(button.image(), marks::status_icon(provider, m));
            assert_eq!(button.image().unwrap().size(), NSSize::new(17., 17.));
            assert_eq!(button.title().to_string().trim(), pct(left, used_mode()));
            assert!(button.cell().unwrap().cellSize().width <= width);
            assert!((button.cell().unwrap().cellSize().width - cell_width).abs() <= 1.);
            for _ in 0..6 {
                pump();
            }
            assert_eq!(button.alphaValue(), 1.);
            assert_eq!(button.bounds().size.width, width);
            assert!(state(
                |s| s.tray.pop.isShown() && s.tray.root.subviews().objectAtIndex(0) == first
            ));
        }
        check_order();
        println!("Quota rows precede installation status OK");
        println!("Menu bar quota rotation OK");
        for choice in (1..=10).chain([0, original]) {
            languages.performActionForItemAtIndex(choice);
            assert_eq!(lang::choice(), choice);
            if choice > 0 {
                assert_eq!(lang::current(), crate::i18n::LANGS[choice as usize - 1]);
            } else {
                assert_eq!(
                    lang::preferences().integerForKey(&ns("TokenTrayLanguage")),
                    0
                );
            }
            assert!(!button.appearsDisabled());
            assert!(button
                .toolTip()
                .unwrap()
                .to_string()
                .contains(lang::pair("上次更新", "Last updated")));
            let mut cached = state(|s| s.reports[0].clone().unwrap());
            cached.source = Source::Cached;
            check_labels(&panel(
                m,
                0,
                &cached,
                now(),
                false,
                &palette::Meters::default(),
            ));
            let check = NSMenu::new(m);
            state(|s| s.populate(m, &check));
            let expected = match choice {
                1 => "Automatically update installed CLIs",
                2 => "自动更新已安装的 CLI",
                _ => lang::pair(
                    "自动更新已安装的 CLI",
                    "Automatically update installed CLIs",
                ),
            };
            assert_eq!(check.itemAtIndex(0).unwrap().title().to_string(), expected);
            assert!(choice <= 2 || expected != "Automatically update installed CLIs");
            for (title, width) in [
                ("检查更新", WIDTH / 2. - 16.),
                ("全部更新 (15)", WIDTH / 2. - 16.),
                ("更新说明", 133.),
                ("安装说明", 133.),
            ] {
                state(|s| {
                    let view = NSView::new(m);
                    let b = s.button(&view, title, 0, rect(0., 0., width, 30.), true, true);
                    assert!(
                        b.cell().unwrap().cellSize().width <= width + 1.,
                        "{}",
                        b.title()
                    );
                });
            }
            // Render both CLI pages without launching checks or installing tools.
            for (cli, catalog) in [(true, false), (true, true), (false, false)] {
                update(|s| {
                    s.tray.cli = cli;
                    s.tray.catalog = catalog;
                });
                state(|s| {
                    let content = s.tray.root.subviews().objectAtIndex(0);
                    check_labels(&content);
                    let views = content.subviews();
                    for i in 0..views.count() {
                        if let Ok(b) = views.objectAtIndex(i).downcast::<NSButton>() {
                            let width = b.cell().unwrap().cellSize().width;
                            assert!(
                                width <= b.frame().size.width + 1.,
                                "{} needs {width} pt, available {}",
                                b.title(),
                                b.frame().size.width
                            );
                        }
                    }
                });
            }
            println!("Language {choice}: {expected}");
        }
    }
    let policies = menu.itemAtIndex(1).unwrap().submenu().unwrap();
    println!("auto={} policies={}", automatic(), policies.numberOfItems());
    for idx in 0..policies.numberOfItems() {
        let sub = policies.itemAtIndex(idx).unwrap().submenu().unwrap();
        assert_eq!(sub.numberOfItems(), 4);
        assert_eq!(
            (0..3)
                .filter(|i| sub.itemAtIndex(*i).unwrap().state() != 0)
                .count(),
            1
        );
    }
    assert!(menu.itemAtIndex(1).unwrap().submenu().is_some());
    assert_eq!(menu.itemAtIndex(0).unwrap().state() != 0, automatic());
    let project = menu.itemWithTag(6).expect("GitHub project");
    assert!(project.isEnabled());
    assert!(project.image().expect("GitHub mark").isTemplate());
    assert_eq!(menu.indexOfItemWithTag(5) + 1, menu.indexOfItemWithTag(6));
    assert_eq!(menu.indexOfItemWithTag(6) + 1, menu.indexOfItemWithTag(4));
    let auto_check = menu.itemWithTag(5).expect("automatic app checks");
    assert_eq!(auto_check.state() != 0, app_notice::enabled());
    println!("automatic app checks: {}", app_notice::enabled());
    let app_check = menu.itemWithTag(9).expect("self-update menu item");
    assert!(app_check.isEnabled());
    assert_eq!(app_check.title().to_string(), app_menu::label());
    if std::env::args().any(|a| a == "--test-update-dialog") {
        app_menu::smoke_dialogs(m);
    }
    if std::env::args().any(|a| a == "--check-app") {
        menu.performActionForItemAtIndex(menu.indexOfItemWithTag(9));
        assert!(state(|s| s.app_status.is_some()));
        let start = std::time::Instant::now();
        while state(|s| s.manager.running) {
            assert!(start.elapsed().as_secs() < 120);
            pump();
        }
    }
    state(|s| s.tray.pop.close());
}
