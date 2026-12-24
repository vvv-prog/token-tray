mod install;
mod release;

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
    busy: Cell<bool>,
    installing: Cell<bool>,
    // Window messages never contain pointers or paths. Ignore notifications
    // unless our own worker has published a result.
    result: Arc<Mutex<Option<Result<Outcome>>>>,
}

fn tr<'a>(lang: Lang, zh: &'a str, en: &'a str) -> &'a str {
    if lang == Lang::Zh {
        zh
    } else {
        en
    }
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

    pub fn check(&self, hwnd: HWND, lang: Lang) {
        if self.busy.replace(true) {
            return;
        }
        self.task(hwnd, lang, || release::check().map(Outcome::Checked));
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
        match outcome {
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
                let text = format!("TokenTray v{} → {}\n\n{}",env!("CARGO_PKG_VERSION"),release.tag,
                    tr(lang,"立即下载、校验并重启？旧版将保留在原目录，若新版启动失败会尝试自动恢复。","Download, verify and restart now? The current executable will be kept alongside the new one for rollback if startup fails."));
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
                    install::run(&release, &bytes)?;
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
