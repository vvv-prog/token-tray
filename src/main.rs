#![windows_subsystem = "windows"]

mod accounts;
mod cli;
mod config;
mod dpi;
mod i18n;
mod model;
mod popup;
mod providers;
mod sqlite;
mod star;
mod tray;
mod update;
mod winhttp;

use crate::config::{AppConfig, Lang, QuotaMode, Theme};
use crate::model::{build_tooltip, overall_min_remaining, ProviderSnapshot};
use crate::popup::PopupWindow;
use crate::providers::ALL_PROVIDERS;
use crate::tray::{
    to_wide, toggle_autostart, TrayIcon, ID_MENU_AUTOSTART, ID_MENU_EXIT, ID_MENU_LANG_BASE,
    ID_MENU_LANG_END, ID_MENU_PROVIDER_BASE, ID_MENU_REFRESH, ID_MENU_REMAINING,
    ID_MENU_THEME_GLASS, ID_MENU_THEME_PHANTOM_COMIC, ID_MENU_USED, WM_DATA_UPDATED, WM_TRAYICON,
};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use std::{
    cell::RefCell,
    os::windows::io::{FromRawHandle, OwnedHandle},
    rc::Rc,
};
use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostMessageW, PostQuitMessage,
    RegisterClassW, TranslateMessage, MSG, WM_COMMAND, WM_DESTROY, WM_LBUTTONUP, WM_RBUTTONUP,
    WNDCLASSW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, RegisterWindowMessageW};

struct AppContext {
    state: Arc<Mutex<Vec<ProviderSnapshot>>>,
    config: Arc<Mutex<AppConfig>>,
    wake: Arc<(Mutex<Signal>, Condvar)>,
    taskbar_created: u32,
    tray: TrayIcon,
    popup: PopupWindow,
    cli: cli::Manager,
    updater: update::Updater,
}

thread_local! {
    // Clone the Rc and release the borrow before dispatching any nested messages.
    static APP_CTX: RefCell<Option<Rc<AppContext>>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct Signal {
    refresh: bool,
    full_poll: bool,
    idle: bool,
    reschedule: bool,
    stop: bool,
}

impl Signal {
    fn request(&mut self, force: bool) {
        // A re-enabled provider can be absent from the active round.
        if force || !self.full_poll {
            self.refresh = true;
        }
    }

    fn should_wait(&mut self) -> bool {
        !self.refresh && !self.stop && !self.reschedule
    }
}

impl AppContext {
    fn refresh(&self, force: bool) {
        let (lock, cv) = &*self.wake;
        let mut signal = lock.lock().unwrap_or_else(|e| e.into_inner());
        signal.request(force);
        cv.notify_one();
    }
}

fn poll_once(
    state: &Mutex<Vec<ProviderSnapshot>>,
    config: &Mutex<AppConfig>,
    fetch: impl FnOnce(&[ProviderSnapshot], AppConfig) -> Vec<ProviderSnapshot>,
) {
    let generation = accounts::generation();
    let prev = state.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let cfg = *config.lock().unwrap_or_else(|e| e.into_inner());
    let mut next = fetch(&prev, cfg);
    // Serialize publication with provider changes (config before state).
    let current = config.lock().unwrap_or_else(|e| e.into_inner());
    next.retain(|s| {
        current.is_provider_enabled(s.id)
            && (generation == accounts::generation() || !accounts::IDS.contains(&s.id))
    });
    *state.lock().unwrap_or_else(|e| e.into_inner()) = next;
}

fn cli_action(action: cli::Action) {
    let Some(ctx) = APP_CTX.with(|slot| slot.borrow().clone()) else {
        return;
    };
    let lang = ctx.config.lock().unwrap_or_else(|e| e.into_inner()).lang;
    if ctx.updater.installing() && action != cli::Action::Finish {
        return;
    }
    let changed = ctx.cli.handle(action, lang);
    if changed || !matches!(action, cli::Action::Tick | cli::Action::Finish) {
        ctx.popup.cli_view(action, ctx.cli.panel());
    }
}

fn refresh_popup() {
    if let Some(ctx) = APP_CTX.with(|slot| slot.borrow().clone()) {
        ctx.popup.refresh_if_visible()
    }
}
fn main() {
    std::hint::black_box(include_bytes!("github-license.txt"));
    dpi::enable_dpi_awareness();
    // Keep the full license in standalone executables, including self-updates.
    std::hint::black_box(include_bytes!("../LICENSE"));
    std::hint::black_box(include_bytes!("../THIRD-PARTY-NOTICES.txt"));
    let Ok(handoff) = update::Handoff::receive() else {
        return;
    };
    if update::supervise(handoff.as_ref()) {
        return;
    }
    let cfg_init = AppConfig::load_or_default();

    // Single-instance guard
    let _instance = unsafe {
        let name = to_wide("Local\\TokenTraySingleInstanceV1");
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if h.is_null() {
            return;
        }
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        let handle = OwnedHandle::from_raw_handle(h);
        if exists && handoff.is_none() {
            return;
        }
        handle
    };

    let state = Arc::new(Mutex::new(Vec::<ProviderSnapshot>::new()));
    let config = Arc::new(Mutex::new(cfg_init));
    let wake = Arc::new((Mutex::new(Signal::default()), Condvar::new()));

    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class_name = to_wide("TokenTrayMainHiddenClass");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(main_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: crate::tray::app_icon(hinst),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            to_wide("TokenTray").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );

        if hwnd.is_null() {
            return;
        }
        let popup = PopupWindow::new(Arc::clone(&state), Arc::clone(&config));
        let init_tip = match cfg_init.lang {
            Lang::Zh => "Token 额度监控 — 正在读取…",
            _ => cfg_init.lang.t("Token Quota — Loading…"),
        };
        let tray = TrayIcon::new(hwnd, init_tip, None);

        let ctx = Rc::new(AppContext {
            state: Arc::clone(&state),
            config: Arc::clone(&config),
            wake: Arc::clone(&wake),
            tray,
            taskbar_created: RegisterWindowMessageW(to_wide("TaskbarCreated").as_ptr()),
            popup,
            cli: cli::Manager::new(hwnd),
            updater: update::Updater::default(),
        });
        APP_CTX.with(|slot| slot.replace(Some(ctx)));

        if let Some(handoff) = handoff {
            let ready = APP_CTX.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .is_some_and(|ctx| ctx.popup.ready() && ctx.tray.ready())
            });
            if !ready || !handoff.ready() {
                return;
            }
        }

        windows_sys::Win32::UI::WindowsAndMessaging::SetTimer(hwnd, update::TIMER, 60000, None);
        PostMessageW(
            hwnd,
            windows_sys::Win32::UI::WindowsAndMessaging::WM_TIMER,
            update::TIMER,
            0,
        );
        // Background poller thread: 0% CPU while sleeping on Condvar
        let hwnd_raw = hwnd as usize;
        let state_bg = Arc::clone(&state);
        let config_bg = Arc::clone(&config);
        let wake_bg = Arc::clone(&wake);
        let worker = std::thread::spawn(move || {
            let (lock, cv) = &*wake_bg;
            let mut retry = 0;
            let mut last_full = std::time::Instant::now();
            let mut signal = lock.lock().unwrap_or_else(|e| e.into_inner());
            while !signal.stop {
                signal.idle = false;
                signal.full_poll = retry == 0;
                signal.refresh = false;
                drop(signal);
                poll_once(&state_bg, &config_bg, |prev, cfg| {
                    providers::poll_all(prev, cfg, retry)
                });
                let finished = std::time::Instant::now();
                if retry == 0 {
                    last_full = finished;
                }
                let failed = state_bg
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .filter(|s| {
                        matches!(
                            s.status,
                            model::ProviderStatus::Error | model::ProviderStatus::Stale
                        )
                    })
                    .fold(0, |mask, s| mask | providers::provider_bit(s.id));
                signal = lock.lock().unwrap_or_else(|e| e.into_inner());
                signal.idle = true;
                signal.full_poll = false;
                if signal.stop {
                    break;
                }
                PostMessageW(hwnd_raw as HWND, WM_DATA_UPDATED, 0, 0);
                retry = 0;
                while !signal.stop && !signal.refresh {
                    signal.reschedule = false;
                    let minutes = config_bg
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .refresh_minutes;
                    let full = last_full + Duration::from_secs(60 * minutes);
                    let deadline = if failed != 0 {
                        full.min(finished + Duration::from_secs(300))
                    } else {
                        full
                    };
                    let now = std::time::Instant::now();
                    if now >= deadline {
                        if now < full {
                            retry = failed;
                        }
                        break;
                    }
                    signal = cv
                        .wait_timeout_while(signal, deadline - now, Signal::should_wait)
                        .unwrap_or_else(|e| e.into_inner())
                        .0;
                }
            }
        });

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        wake.0.lock().unwrap_or_else(|e| e.into_inner()).stop = true;
        wake.1.notify_one();
        let ctx = APP_CTX.with(|slot| slot.take());
        let replaced = ctx.as_ref().is_some_and(|c| c.updater.installing());
        drop(ctx);
        DestroyWindow(hwnd);
        // A completed handoff must not keep the old process and mutex alive
        // while a quota request or an external CLI is still pending.
        if !replaced {
            let _ = worker.join();
        }
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_DESTROY {
        if let Some(ctx) = APP_CTX.with(|slot| slot.borrow().clone()) {
            ctx.wake.0.lock().unwrap_or_else(|e| e.into_inner()).stop = true;
            ctx.wake.1.notify_one();
        }
        PostQuitMessage(0);
        return 0;
    }
    let Some(ctx) = APP_CTX.with(|slot| slot.borrow().clone()) else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    let restore = msg != 0 && msg == ctx.taskbar_created;
    match msg {
        cli::DONE => {
            cli_action(cli::Action::Finish);
            0
        }
        WM_TRAYICON => {
            let ev = (lparam & 0xFFFF) as u32;
            if ev == windows_sys::Win32::UI::Shell::NIN_BALLOONUSERCLICK {
                cli_action(cli::Action::Quota);
            } else if ev == WM_LBUTTONUP {
                ctx.popup.toggle();
            } else if ev == WM_RBUTTONUP {
                let cfg = *ctx.config.lock().unwrap_or_else(|e| e.into_inner());
                ctx.tray.show_context_menu(
                    cfg,
                    ctx.updater.busy(),
                    ctx.updater.installing(),
                    &ctx.cli.panel(),
                );
            }
            0
        }
        _ if restore || msg == WM_DATA_UPDATED => {
            let snaps = ctx.state.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let cfg = *ctx.config.lock().unwrap_or_else(|e| e.into_inner());
            let tip = build_tooltip(&snaps, cfg.lang, cfg.quota_mode);
            let pct = overall_min_remaining(&snaps);
            let low = snaps
                .iter()
                .any(|s| s.low_quota().is_some() || s.low_balance());
            ctx.tray.update(&tip, pct, restore, low, cfg.quota_mode);
            ctx.tray.warn_if_needed(&snaps, cfg);
            ctx.popup.refresh_if_visible();
            cli_action(cli::Action::Tick);
            0
        }
        windows_sys::Win32::UI::WindowsAndMessaging::WM_TIMER if wparam == update::TIMER => {
            let lang = ctx.config.lock().unwrap_or_else(|e| e.into_inner()).lang;
            ctx.updater.check(hwnd, lang, true);
            // Long quota intervals must not defer opted-in daily maintenance.
            // The initial timer message precedes the first quota result.
            if ctx.wake.0.lock().unwrap_or_else(|e| e.into_inner()).idle {
                cli_action(cli::Action::Tick);
            }
            0
        }
        update::DONE => {
            let lang = ctx.config.lock().unwrap_or_else(|e| e.into_inner()).lang;
            ctx.updater.finish(hwnd, lang);
            0
        }
        windows_sys::Win32::UI::WindowsAndMessaging::WM_CLOSE if ctx.updater.installing() => 0,
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            match id {
                crate::tray::ID_MENU_UPDATE => {
                    let lang = ctx.config.lock().unwrap_or_else(|e| e.into_inner()).lang;
                    ctx.updater.check(hwnd, lang, false);
                }
                tray::ACCOUNTS if !ctx.updater.installing() => {
                    let lang = ctx.config.lock().unwrap_or_else(|e| e.into_inner()).lang;
                    accounts::show(hwnd, lang);
                }
                ID_MENU_REFRESH => ctx.refresh(false),
                id if (tray::INTERVAL_BASE..tray::INTERVAL_BASE + config::INTERVALS.len())
                    .contains(&id) =>
                {
                    let cfg = {
                        let mut cfg = ctx.config.lock().unwrap_or_else(|e| e.into_inner());
                        cfg.refresh_minutes = config::INTERVALS[id - tray::INTERVAL_BASE];
                        *cfg
                    };
                    cfg.save();
                    ctx.wake
                        .0
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .reschedule = true;
                    ctx.wake.1.notify_one();
                }
                cli::OPEN => cli_action(cli::Action::Tools),
                cli::CHECK => cli_action(cli::Action::Check),
                cli::ALL => cli_action(cli::Action::All),
                cli::DAILY => cli_action(cli::Action::Daily),
                ID_MENU_THEME_GLASS
                | tray::ID_MENU_THEME_LIGHT
                | ID_MENU_THEME_PHANTOM_COMIC
                | ID_MENU_USED
                | ID_MENU_REMAINING
                | ID_MENU_LANG_BASE..=ID_MENU_LANG_END => {
                    let cfg = {
                        let mut cfg = ctx.config.lock().unwrap_or_else(|e| e.into_inner());
                        match id {
                            ID_MENU_THEME_PHANTOM_COMIC => cfg.theme = Theme::PhantomComic,
                            tray::ID_MENU_THEME_LIGHT => cfg.theme = Theme::GlassLight,
                            ID_MENU_THEME_GLASS => cfg.theme = Theme::Glass,
                            ID_MENU_USED => cfg.quota_mode = QuotaMode::Used,
                            ID_MENU_REMAINING => cfg.quota_mode = QuotaMode::Remaining,
                            _ => cfg.select_language(id - ID_MENU_LANG_BASE),
                        }
                        *cfg
                    };
                    cfg.save();
                    ctx.popup.apply_config();
                    if matches!(
                        id,
                        ID_MENU_LANG_BASE..=ID_MENU_LANG_END | ID_MENU_REMAINING | ID_MENU_USED
                    ) {
                        PostMessageW(hwnd, WM_DATA_UPDATED, 0, 0);
                    }
                }
                tray::ID_MENU_PROJECT => star::open_project(),
                ID_MENU_AUTOSTART => {
                    let lang = ctx.config.lock().unwrap_or_else(|e| e.into_inner()).lang;
                    toggle_autostart(lang);
                }
                ID_MENU_EXIT if !ctx.updater.installing() => {
                    PostQuitMessage(0);
                }
                id if id >= ID_MENU_PROVIDER_BASE
                    && id < ID_MENU_PROVIDER_BASE + ALL_PROVIDERS.len() =>
                {
                    let meta = &ALL_PROVIDERS[id - ID_MENU_PROVIDER_BASE];
                    let cfg_now = {
                        let mut cfg = ctx.config.lock().unwrap_or_else(|e| e.into_inner());
                        cfg.toggle_provider(meta.id);
                        *cfg
                    };
                    cfg_now.save();
                    // Immediately hide disabled provider from UI without waiting for next poll
                    {
                        let mut st = ctx.state.lock().unwrap_or_else(|e| e.into_inner());
                        st.retain(|s| cfg_now.is_provider_enabled(s.id));
                    }
                    PostMessageW(hwnd, WM_DATA_UPDATED, 0, 0);
                    // Wake poller if a provider was just re-enabled
                    if cfg_now.is_provider_enabled(meta.id) {
                        ctx.refresh(true);
                    }
                }
                _ => {}
            }
            0
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
#[test]
fn pending_refresh_and_shutdown_skip_poll_delay() {
    let mut signal = Signal::default();
    assert!(signal.should_wait());
    signal.refresh = true;
    assert!(!signal.should_wait());
    signal.refresh = false;
    signal.stop = true;
    assert!(!signal.should_wait());
}

#[test]
fn disabling_during_fetch_prevents_republication() {
    let config = Mutex::new(AppConfig {
        lang: Lang::En,
        follow_system: false,
        theme: Theme::Glass,
        quota_mode: QuotaMode::Remaining,
        disabled_mask: 0,
        refresh_minutes: 5,
    });
    let state = Mutex::new(vec![]);
    let snap = ProviderSnapshot {
        id: "claude",
        name: "Claude",
        status: model::ProviderStatus::Error,
        lines: vec![],
        note: String::new(),
        fetched_at_ms: 0,
    };
    poll_once(&state, &config, |_, cfg| {
        assert!(cfg.is_provider_enabled("claude"));
        config.lock().unwrap().toggle_provider("claude");
        vec![snap.clone()]
    });
    assert!(state.lock().unwrap().is_empty());
    config.lock().unwrap().toggle_provider("claude");
    poll_once(&state, &config, |_, _| vec![snap]);
    assert_eq!(state.lock().unwrap().len(), 1);
}

#[test]
fn overlapping_manual_refresh_shares_a_full_round_only() {
    let mut signal = Signal {
        full_poll: true,
        ..Signal::default()
    };
    signal.request(false);
    assert!(!signal.refresh);
    signal.request(true);
    signal.request(false);
    assert!(signal.refresh);
    let mut retry = Signal::default();
    retry.request(false);
    assert!(retry.refresh);
    let mut changed = Signal {
        reschedule: true,
        ..Signal::default()
    };
    assert!(!changed.should_wait());
}
