//! Keep the app updater separate from automatic CLI management.
use super::*;
use lang::pair;

pub fn label() -> String {
    if let Some(v) = app_notice::available() {
        return format!("{} v{v}…", pair("发现新版本", "Update available:"));
    }
    format!(
        "{} · v{}",
        pair("检查 TokenTray 更新…", "Check for TokenTray Updates…"),
        self_update::current()
    )
}
fn message(title: &str, body: &str, version: Option<&str>) -> bool {
    let m = Main::new().unwrap();
    // The status popover can float above an app-modal alert. Close it here,
    // after the asynchronous check, even if it was reopened during the wait.
    tray::close();
    let alert = NSAlert::new(m);
    alert.setMessageText(&ns(title));
    alert.setInformativeText(&ns(body));
    if version.is_some() {
        alert.addButtonWithTitle(&ns(pair("稍后", "Later")));
        alert.addButtonWithTitle(&ns(pair("下载并重启", "Download and Restart")));
        alert.addButtonWithTitle(&ns(pair("查看发布说明", "Release notes")));
    } else {
        alert.addButtonWithTitle(&ns(pair("好", "OK")));
    }
    #[allow(deprecated)]
    NSApplication::sharedApplication(m).activateIgnoringOtherApps(true);
    match alert.runModal() {
        1001 => true,
        1002 => {
            let Some(v) = version else { return false };
            let _ = std::process::Command::new("/usr/bin/open")
                .arg(format!(
                    "https://github.com/vvv-prog/token-tray/releases/tag/macos-v{v}"
                ))
                .status();
            false
        }
        _ => false,
    }
}
fn reset() {
    update(|s| {
        s.app_status = None;
        s.manager.running = false;
    });
}
fn info(locale_title: &str, body: &str) {
    reset();
    if std::env::args().any(|arg| arg == "--smoke") {
        println!("{locale_title} {body}");
        return;
    }
    message(locale_title, body, None);
}
fn progress(text: &'static str) {
    dispatch2::DispatchQueue::main().exec_async(move || update(|s| s.app_status = Some(text)));
}
fn offer(result: Result<Option<app_feed::Release>, String>) {
    let release = match result {
        Err(err) => {
            if std::env::args().any(|a| a == "--smoke") {
                eprintln!("{err}");
                std::process::exit(1)
            }
            info(
                pair("无法检查 TokenTray 更新", "Could not check for updates"),
                &format!(
                    "{}\n{err}",
                    pair(
                        "请检查网络连接，稍后重试。",
                        "Check your connection and try again."
                    )
                ),
            );
            return;
        }
        Ok(None) => {
            info(
                pair("TokenTray 已是最新版本", "TokenTray is up to date"),
                &format!(
                    "{} v{} · macOS",
                    pair("当前版本", "Installed"),
                    self_update::current()
                ),
            );
            return;
        }
        Ok(Some(release)) => release,
    };
    let channel = if release.preview {
        pair("预览版", "Preview")
    } else {
        pair("正式版", "Stable")
    };
    let title = format!("TokenTray {} · {channel}", release.version);
    let detail=format!("v{} → v{}  ·  {} KiB\n\n{}",self_update::current(),release.version,release.size.div_ceil(1024),
        pair("从 GitHub 的 vvv-prog/token-tray 下载，验证后替换当前应用并重启。保留旧版和设置。此渠道使用临时签名，未经 Apple 公证。请仅在信任该仓库时继续。",
        "Download from vvv-prog/token-tray on GitHub, verify, replace this app and restart. Your settings and previous app are retained. This channel uses ad hoc signing without Apple notarization. Continue only if you trust the repository."));
    if std::env::args().any(|arg| arg == "--smoke") {
        info(&title, &detail);
        return;
    }
    if !message(&title, &detail, Some(&release.version)) {
        reset();
        return;
    }
    update(|s| s.app_status = Some("正在下载 TokenTray…"));
    std::thread::spawn(move || {
        let result = self_update::install(&release, progress);
        dispatch2::DispatchQueue::main().exec_async(move || match result {
            Ok(()) => NSApplication::sharedApplication(Main::new().unwrap()).terminate(None),
            Err(err) => info(
                pair("TokenTray 更新失败", "TokenTray update failed"),
                &format!(
                    "{}\n{err}",
                    pair(
                        "请查看以下详情，或从 GitHub 手动安装。",
                        "See details below or install manually from GitHub."
                    )
                ),
            ),
        });
    });
}
pub fn check() {
    begin(true, false)
}
pub fn poll(force: bool) {
    if app_notice::enabled() && !std::env::args().any(|a| a == "--smoke") {
        begin(false, force)
    }
}
fn begin(manual: bool, force: bool) {
    let start = APP.with(|a| {
        let mut s = a.get().unwrap().borrow_mut();
        if s.app_status.is_some() || manual && s.manager.running {
            return false;
        }
        if manual {
            s.manager.running = true;
            s.app_status = Some("正在检查 TokenTray 更新…");
            if s.tray.pop.isShown() {
                s.paint(Main::new().unwrap())
            }
        }
        s.app_checks.begin(now(), manual, force)
    });
    if start {
        std::thread::spawn(|| {
            let result = app_feed::check(self_update::current());
            dispatch2::DispatchQueue::main().exec_async(move || {
                let manual = APP.with(|a| a.get().unwrap().borrow_mut().app_checks.finish());
                if !std::env::args().any(|a| a == "--smoke") {
                    app_notice::observe(&result, manual)
                }
                if manual {
                    offer(result)
                }
            });
        });
    }
}

// Exercise both dialog layouts without contacting GitHub or starting an install.
pub fn smoke_dialogs(m: Main) {
    for version in [None, Some("test")] {
        let pop = APP.with(|a| a.get().unwrap().borrow().tray.pop.clone());
        assert!(pop.isShown());
        let check = block2::RcBlock::new(move || {
            let app = NSApplication::sharedApplication(m);
            assert!(app.modalWindow().is_some_and(|w| w.isVisible()));
            assert!(!pop.isShown());
            tray::show(m);
            assert!(!pop.isShown());
            app.stopModalWithCode(NSAlertFirstButtonReturn);
        });
        // Run inside NSAlert's nested modal loop on the main thread.
        unsafe {
            let modes = objc2_foundation::NSArray::from_slice(&[NSModalPanelRunLoopMode]);
            let run_loop: *mut AnyObject = msg_send![objc2::class!(NSRunLoop), currentRunLoop];
            let _: () = msg_send![run_loop, performInModes:&*modes, block:&*check];
        }
        assert!(!message("TokenTray", "AppKit test", version));
        tray::show(m);
        assert!(APP.with(|a| a.get().unwrap().borrow().tray.pop.isShown()));
    }
    println!("Update dialogs OK");
}
