mod install;
mod registration;
mod setup;
pub(crate) use setup::supervise;

pub(crate) fn is_installed_copy() -> bool {
    matches!(setup::detect(), Ok(Some(_)))
}
pub const TIMER: usize = 0x5454;

mod release;
pub(crate) fn digest(data: &[u8]) -> Option<String> {
    release::sha256(data).ok()
}

use crate::{config::Lang, tray::to_wide};
pub(crate) use install::Handoff;
use std::{
    cell::Cell,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        MessageBoxW, PostMessageW, PostQuitMessage, IDYES, MB_DEFBUTTON2, MB_ICONERROR,
        MB_ICONINFORMATION, MB_YESNO,
    },
};

pub const DONE: u32 = 0x8000 + 3;

#[derive(Debug)]
pub(crate) enum Error {
    Ownership,
    Config,
    Network,
    Missing,
    Invalid,
    Hash,
    Disk,
    Start,
    Restore(PathBuf),
}
type Result<T> = std::result::Result<T, Error>;

enum Outcome {
    Checked(Option<release::Release>),
    Downloaded(release::Release, Vec<u8>),
    Started,
}

#[derive(Default)]
pub struct Updater {
    last_check: Cell<Option<std::time::Instant>>,
    background: Cell<bool>,
    notified: std::cell::RefCell<Option<String>>,
    busy: Cell<bool>,
    installing: Cell<bool>,
    // Window messages never contain pointers or paths. Ignore notifications
    // unless our own worker has published a result.
    result: Arc<Mutex<Option<Result<Outcome>>>>,
}

fn tr<'a>(lang: Lang, zh: &'a str, en: &'a str) -> &'a str {
    lang.pair(zh, en)
}

fn message(hwnd: HWND, text: &str, style: u32) -> i32 {
    unsafe {
        MessageBoxW(
            hwnd,
            to_wide(text).as_ptr(),
            to_wide("TokenTray").as_ptr(),
            style,
        )
    }
}

impl Updater {
    pub fn busy(&self) -> bool {
        self.busy.get()
    }
    pub fn installing(&self) -> bool {
        self.installing.get()
    }

    pub fn check(&self, hwnd: HWND, lang: Lang, background: bool) {
        if self.busy.replace(true) {
            return;
        }
        if background && !self.due(std::time::Instant::now()) {
            self.busy.set(false);
            return;
        }
        self.background.set(background);
        self.task(hwnd, lang, || {
            let mode = setup::detect()?;
            release::check(
                mode.is_some(),
                mode.is_some_and(|v| v != env!("CARGO_PKG_VERSION")),
            )
            .map(Outcome::Checked)
        });
    }

    fn due(&self, now: std::time::Instant) -> bool {
        if self
            .last_check
            .get()
            .is_some_and(|t| now.duration_since(t).as_secs() < 86400)
        {
            return false;
        }
        self.last_check.set(Some(now));
        true
    }

    // Never let a dismissed portable copy suppress a different installation.
    fn offer(&self, tag: &str, background: bool) -> bool {
        let marker = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .and_then(|root| {
                let exe = std::env::current_exe().ok()?;
                let key = release::sha256(exe.as_os_str().as_encoded_bytes()).ok()?;
                Some(root.join("TokenTray").join(format!("notice-{key}")))
            });
        self.record(marker, tag, background)
    }

    fn record(&self, marker: Option<PathBuf>, tag: &str, background: bool) -> bool {
        if background
            && (self.notified.borrow().as_deref() == Some(tag)
                || marker
                    .as_ref()
                    .and_then(|p| std::fs::read_to_string(p).ok())
                    .as_deref()
                    == Some(tag))
        {
            return false;
        }
        self.notified.replace(Some(tag.to_owned()));
        if let Some(p) = marker {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(nonce) = install::nonce() {
                let tmp = p.with_extension(nonce);
                if std::fs::write(&tmp, tag).is_ok() && std::fs::rename(&tmp, p).is_err() {
                    let _ = std::fs::remove_file(tmp);
                }
            }
        }
        true
    }

    fn task(&self, hwnd: HWND, lang: Lang, job: impl FnOnce() -> Result<Outcome> + Send + 'static) {
        let slot = self.result.clone();
        let window = hwnd as usize;
        if std::thread::Builder::new()
            .spawn(move || {
                let outcome = job();
                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(outcome);
                unsafe {
                    PostMessageW(window as HWND, DONE, 0, 0);
                }
            })
            .is_err()
        {
            self.busy.set(false);
            self.installing.set(false);
            if self.background.get() {
                return;
            }
            message(
                hwnd,
                tr(
                    lang,
                    "无法启动更新任务。",
                    "Could not start the update task.",
                ),
                MB_ICONERROR,
            );
        }
    }

    pub fn finish(&self, hwnd: HWND, lang: Lang) {
        let Some(outcome) = self.result.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        let background = self.background.replace(false);
        match outcome {
            Ok(Outcome::Checked(None)) | Err(_) if background => {}
            Ok(Outcome::Checked(None)) => {
                message(
                    hwnd,
                    tr(
                        lang,
                        "当前已是最新正式版。",
                        "You are running the latest stable version.",
                    ),
                    MB_ICONINFORMATION,
                );
            }
            Ok(Outcome::Checked(Some(release))) => {
                if !self.offer(&release.tag, background) {
                    self.busy.set(false);
                    return;
                }
                let prompt = if release.installed {
                    if release.tag == concat!("v", env!("CARGO_PKG_VERSION")) {
                        tr(lang,"主程序已更新。下载完整安装包，同步卸载程序和安装记录并重启？","App updated. Download setup to update the uninstaller and registration, then restart?")
                    } else {
                        tr(
                            lang,
                            "下载并校验完整安装包，退出、静默升级并重启？",
                            "Download and verify setup, quit, install silently and restart?",
                        )
                    }
                } else {
                    tr(lang,"立即下载、校验并重启？旧版将保留在原目录，若新版启动失败会尝试自动恢复。","Download, verify and restart now? The current executable will be kept alongside the new one for rollback if startup fails.")
                };
                let text = format!("TokenTray {}\n\n{prompt}", release.tag);
                if message(hwnd, &text, MB_YESNO | MB_ICONINFORMATION | MB_DEFBUTTON2) == IDYES {
                    self.task(hwnd, lang, move || {
                        let bytes = release.download()?;
                        Ok(Outcome::Downloaded(release, bytes))
                    });
                    return;
                }
            }
            Ok(Outcome::Downloaded(release, bytes)) => {
                self.installing.set(true);
                self.task(hwnd, lang, move || {
                    if setup::detect()?.is_some() != release.installed {
                        return Err(Error::Ownership);
                    }
                    if release.installed {
                        setup::launch(&release, &bytes)?;
                    } else {
                        install::run(&release, &bytes)?;
                    }
                    Ok(Outcome::Started)
                });
                return;
            }
            Ok(Outcome::Started) => {
                unsafe {
                    PostQuitMessage(0);
                }
                return;
            }
            Err(e) => {
                let text = match &e {
                    Error::Ownership=>tr(lang,"无法确认安装归属。请退出并手动检查安装目录。","Cannot identify this installation. Quit and check the installation folder."),
                    Error::Config => tr(
                        lang,
                        "未配置有效的 GitHub 仓库，无法检查更新。",
                        "No valid GitHub repository is configured for updates.",
                    ),
                    Error::Network => tr(
                        lang,
                        "无法连接 GitHub 或已达到请求限制，请稍后重试。",
                        "GitHub is unavailable or rate-limited. Try again later.",
                    ),
                    Error::Missing => tr(
                        lang,
                        "未找到公开正式版或发布附件。",
                        "No public stable release or asset was found.",
                    ),
                    Error::Invalid => tr(
                        lang,
                        "版本信息、下载地址或附件不符合要求，已停止更新。",
                        "Invalid release, asset or download address. Update stopped.",
                    ),
                    Error::Hash => tr(
                        lang,
                        "文件大小或 SHA-256 校验失败，未安装新版。",
                        "Size or SHA-256 verification failed. Update not installed.",
                    ),
                    Error::Disk => tr(
                        lang,
                        "无法替换文件，请检查目录写入权限、文件占用和磁盘空间。",
                        "Cannot replace the file. Check folder permissions, file locks and disk space.",
                    ),
                    Error::Start => tr(
                        lang,
                        "新版未能正常启动，已恢复原版。",
                        "The new version failed to start. The original was restored.",
                    ),
                    Error::Restore(_) => tr(
                        lang,
                        "自动恢复失败。请保留以下旧版备份，退出后手动恢复原文件名：",
                        "Automatic rollback failed. Keep this backup and restore its original filename after quitting:",
                    ),
                };
                self.installing.set(false);
                if let Error::Restore(path) = e {
                    message(hwnd, &format!("{text}\n{}", path.display()), MB_ICONERROR);
                } else {
                    message(hwnd, text, MB_ICONERROR);
                }
            }
        }
        self.installing.set(false);
        self.busy.set(false);
    }
}

#[test]
fn daily_schedule_and_declined_offer() {
    use std::time::{Duration, Instant};
    let u = Updater::default();
    let now = Instant::now();
    assert!(u.due(now));
    assert!(!u.due(now + Duration::from_secs(86399)));
    assert!(u.due(now + Duration::from_secs(86400)));
    let p = std::env::temp_dir().join(install::nonce().unwrap());
    assert!(u.record(Some(p.clone()), "v1", true));
    let u = Updater::default();
    assert!(!u.record(Some(p.clone()), "v1", true));
    assert!(u.record(Some(p.clone()), "v1", false));
    assert!(u.record(Some(p.clone()), "v2", true));
    std::fs::remove_file(p).unwrap();
}
