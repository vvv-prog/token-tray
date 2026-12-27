//! User-initiated app updates. CLI upgrade policy never enables this path.
use crate::{app_bundle, app_feed, lang::pair};
use std::{
    ffi::CString,
    fs::{self, DirBuilder, File},
    io::{Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, String>;
const RELAUNCH: &str = "--tokentray-relaunch";
pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION").split('+').next().unwrap()
}
fn bundle() -> Result<PathBuf> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let app = exe.ancestors().nth(3).ok_or("Invalid app location")?;
    if app.extension().is_none_or(|x| x != "app")
        || app.join("Contents/MacOS/TokenTray") != exe
        || app
            .components()
            .any(|c| c.as_os_str() == "AppTranslocation")
    {
        return Err(pair(
            "请先将 TokenTray.app 移到「应用程序」并从那里打开。",
            "Move TokenTray.app to Applications and open it there first.",
        )
        .into());
    }
    Ok(app.to_owned())
}
fn stamp(path: &Path) -> Result<(u64, u64)> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o022 != 0 {
        return Err(pair(
            "应用必须位于当前用户可写且可信的位置。",
            "The app must be owned by you in a trusted, writable location.",
        )
        .into());
    }
    Ok((meta.dev(), meta.ino()))
}
fn swap(a: &Path, b: &Path) -> Result<()> {
    let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(|e| e.to_string());
    let (a, b) = (c(a)?, c(b)?);
    // The old or new bundle is always present at the original path.
    if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}
struct Stage {
    dir: PathBuf,
    id: String,
    keep: bool,
}
impl Stage {
    fn create(app: &Path) -> Result<Self> {
        let mut nonce = [0u8; 16];
        File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut nonce))
            .map_err(|e| e.to_string())?;
        let id = format!("{:032x}", u128::from_be_bytes(nonce));
        let dir = app.with_file_name(format!(".tokentray-update-{id}"));
        DirBuilder::new().mode(0o700).create(&dir).map_err(|e| {
            format!(
                "{} ({e})",
                pair(
                    "无法写入应用所在目录，请移到用户的应用程序目录。",
                    "Cannot write beside the app. Move it to ~/Applications."
                )
            )
        })?;
        Ok(Self {
            dir,
            id,
            keep: false,
        })
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}
fn activate(
    app: &Path,
    staged: &Path,
    stage: &mut Stage,
    launch: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let before = stamp(app)?;
    let incoming = stamp(staged)?;
    if before == incoming {
        return Err("Invalid update paths".into());
    }
    swap(app, staged)?;
    stage.keep = true;
    let result = launch();
    if let Err(reason) = result {
        if stamp(app).ok() != Some(incoming)
            || stamp(staged).ok() != Some(before)
            || swap(app, staged).is_err()
        {
            return Err(format!(
                "{} {}\n{reason}",
                pair(
                    "自动回退受阻，旧版保留在",
                    "Automatic rollback blocked. Previous version saved at"
                ),
                staged.display()
            ));
        }
        stage.keep = false;
        return Err(format!(
            "{}\n{reason}",
            pair(
                "新版未能启动，已恢复旧版。",
                "The new app did not start. The old version was restored."
            )
        ));
    }
    Ok(())
}
// Resolve the same private per-user temporary directory in the app and in
// LaunchServices. A newly launched app may lack access to the old app's folder.
fn temp_root() -> Result<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut bytes = vec![0u8; libc::PATH_MAX as usize];
    let len = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_TEMP_DIR,
            bytes.as_mut_ptr().cast(),
            bytes.len(),
        )
    };
    if len < 2 || len > bytes.len() {
        return Err("Cannot locate macOS temporary directory".into());
    }
    bytes.truncate(len - 1);
    let dir = PathBuf::from(std::ffi::OsString::from_vec(bytes));
    stamp(&dir)?;
    Ok(dir)
}
fn start(app: &Path, id: &str, dir: &Path, version: &str) -> Result<()> {
    app_bundle::verify(app, version)?;
    let mut launch = Command::new("/usr/bin/open")
        .arg("-n")
        .arg(app)
        .args(["--args", RELAUNCH, id])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let until = Instant::now() + Duration::from_secs(30);
    let mut opened = false;
    while Instant::now() < until {
        if !opened {
            if let Some(status) = launch.try_wait().map_err(|e| e.to_string())? {
                if !status.success() {
                    return Err("macOS could not open the new application.".into());
                }
                opened = true
            }
        }
        if opened && fs::read_to_string(dir.join("ready")).is_ok_and(|s| s == version) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !opened {
        let _ = launch.kill();
        let _ = launch.wait();
    }
    Err(pair(
        "未收到新版启动确认。",
        "No startup confirmation from the new application.",
    )
    .into())
}
// A launched TokenTray acknowledges only after AppKit can dispatch its first
// event. No path is supplied on the command line or read from a release.
pub fn acknowledge() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(RELAUNCH) {
        return true;
    }
    let Some(id) = args
        .next()
        .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    else {
        return false;
    };
    let Ok(root) = temp_root() else { return false };
    let dir = root.join(format!(".tokentray-update-{id}"));
    if stamp(&dir).is_err()
        || fs::read_to_string(dir.join("expected")).ok().as_deref() != Some(current())
    {
        return false;
    }
    File::create_new(dir.join("ready"))
        .and_then(|mut f| f.write_all(current().as_bytes()))
        .is_ok()
}
pub fn install(r: &app_feed::Release, progress: impl Fn(&'static str)) -> Result<()> {
    let app = bundle()?;
    let original = stamp(&app)?;
    let mut stage = Stage::create(&app)?;
    let zip = stage.dir.join("update.zip");
    app_feed::download(r, &zip)?;
    progress(pair("正在验证 TokenTray…", "Verifying TokenTray…"));
    let dest = stage.dir.join("previous");
    DirBuilder::new()
        .mode(0o700)
        .create(&dest)
        .map_err(|e| e.to_string())?;
    let incoming = app_bundle::unpack(&zip, &dest, &r.version)?;
    fs::remove_file(zip).map_err(|e| e.to_string())?;
    let _guard = crate::jobs::lock().ok_or_else(|| {
        pair(
            "CLI 更新正忙，请稍后重试。",
            "CLI updater busy. Try again later.",
        )
        .to_string()
    })?;
    if stamp(&app)? != original {
        return Err("The installed app changed while downloading.".into());
    }
    app_bundle::verify(&app, current())?;
    let channel = Stage::create(&temp_root()?.join("TokenTray"))?;
    fs::write(channel.dir.join("expected"), &r.version).map_err(|e| e.to_string())?;
    progress(pair("正在重启 TokenTray…", "Restarting TokenTray…"));
    activate(&app, &incoming, &mut stage, || {
        start(&app, &channel.id, &channel.dir, &r.version)
    })?;

    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handoff_uses_a_private_directory_outside_the_install_location() {
        let dir = temp_root().unwrap();
        let channel = Stage::create(&dir.join("TokenTray")).unwrap();
        assert_eq!(channel.dir.parent(), Some(dir.as_path()));
        assert_eq!(channel.id.len(), 32);
        assert_eq!(channel.dir.metadata().unwrap().mode() & 0o077, 0);
    }
    #[test]
    fn bundle_switch_and_failed_start() {
        let mut stage = Stage::create(&std::env::temp_dir().join("TokenTray.app")).unwrap();
        let a = stage.dir.join("live.app");
        let b = stage.dir.join("next.app");
        for (p, s) in [(&a, "old"), (&b, "new")] {
            DirBuilder::new().mode(0o700).create(p).unwrap();
            fs::write(p.join("v"), s).unwrap()
        }
        let value = |p: &Path| fs::read_to_string(p.join("v")).unwrap();
        assert!(activate(&a, &b, &mut stage, || {
            assert_eq!(value(&a), "new");
            Err("startup failed".into())
        })
        .is_err());
        assert_eq!(value(&a), "old");
        assert_eq!(value(&b), "new");
        activate(&a, &b, &mut stage, || Ok(())).unwrap();
        assert_eq!(value(&a), "new");
        assert_eq!(value(&b), "old");
        stage.keep = false;
    }
}
