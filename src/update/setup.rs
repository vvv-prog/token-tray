use super::{
    install,
    registration::Registration,
    release::{self, Release, SETUP},
    Error, Handoff, Result,
};
use std::{
    fs::{self, OpenOptions},
    io::Read,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    process::Command,
};
use windows_sys::Win32::{
    Foundation::WAIT_OBJECT_0,
    Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_SHARE_READ},
    System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    UI::WindowsAndMessaging::MB_ICONERROR,
};

const FILES: [&str; 3] = ["token-tray.exe", "unins000.exe", "unins000.dat"];
const HELPER: &str = "--tokentray-setup";
const CURRENT: &str = concat!("v", env!("CARGO_PKG_VERSION"));

impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self::Disk
    }
}
fn local() -> Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or(Error::Ownership)
}
fn directory() -> Result<PathBuf> {
    Ok(local()?.join(r"Programs\TokenTray-Installed"))
}

fn ordinary(p: &Path, dir: bool) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| {
        m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
            && if dir {
                m.is_dir()
            } else {
                m.is_file() && m.len() > 0
            }
    })
}
fn owned(dir: &Path, reg: &Registration) -> Result<String> {
    let location = PathBuf::from(reg.string("InstallLocation")?);
    let command = reg.string("UninstallString")?;
    let uninstaller = dir.join(FILES[1]);
    let version = reg.string("DisplayVersion")?;
    if !ordinary(dir, true)
        || !FILES.iter().all(|f| ordinary(&dir.join(f), false))
        || !location
            .to_string_lossy()
            .trim_end_matches('\\')
            .eq_ignore_ascii_case(&dir.to_string_lossy())
        || !command.split('"').nth(1).is_some_and(|p| {
            command.starts_with('"') && p.eq_ignore_ascii_case(&uninstaller.to_string_lossy())
        })
        || release::version(&version).is_none()
    {
        return Err(Error::Ownership);
    }
    Ok(version)
}

pub(super) fn detect() -> Result<Option<String>> {
    classify(
        &std::env::current_exe()?,
        &directory()?,
        Registration::read()?.as_ref(),
    )
}
fn classify(exe: &Path, dir: &Path, reg: Option<&Registration>) -> Result<Option<String>> {
    let parent = exe.parent().ok_or(Error::Ownership)?;
    if parent
        .to_string_lossy()
        .eq_ignore_ascii_case(&dir.to_string_lossy())
    {
        let v = owned(dir, reg.ok_or(Error::Ownership)?)?;
        if exe.file_name().and_then(|n| n.to_str()) != Some(FILES[0])
            || release::version(&v) > release::version(env!("CARGO_PKG_VERSION"))
        {
            return Err(Error::Ownership);
        }
        return Ok(Some(v));
    }
    if let Some(reg) = reg {
        let location = PathBuf::from(reg.string("InstallLocation")?);
        if !location
            .to_string_lossy()
            .trim_end_matches('\\')
            .eq_ignore_ascii_case(&dir.to_string_lossy())
        {
            return Err(Error::Ownership);
        }
    }
    if parent
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("TokenTray-Installed"))
        || parent.join(FILES[1]).try_exists()?
        || parent.join(FILES[2]).try_exists()?
        || (dir.try_exists()? && fs::canonicalize(dir)? == fs::canonicalize(parent)?)
    {
        return Err(Error::Ownership);
    }
    Ok(None)
}

fn locked(path: &Path) -> Result<fs::File> {
    Ok(OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)?)
}

// Start a separate copy before quitting. Its ready event is only signalled
// once it holds the parent process handle and the verified installer lock.
pub(super) fn launch(release: &Release, bytes: &[u8]) -> Result<()> {
    release.verify(bytes)?;
    let stage = local()?.join(format!("TokenTray-update-{}", install::nonce()?));
    fs::create_dir(&stage)?;
    let helper = stage.join("supervisor.exe");
    let setup = stage.join(SETUP);
    let attempt = (|| {
        fs::write(&setup, bytes)?;
        let exe = std::env::current_exe()?;
        fs::copy(&exe, &helper)?;
        let _lock = locked(&helper)?;
        if fs::read(&helper)? != fs::read(exe)? {
            return Err(Error::Hash);
        }
        let mut cmd = Command::new(&helper);
        cmd.current_dir(&stage)
            .arg(HELPER)
            .arg(std::process::id().to_string())
            .arg(&release.tag);
        install::start(cmd, CURRENT, 90000).map_err(|_| Error::Disk)
    })();
    if attempt.is_err() {
        let _ = fs::remove_file(helper);
        let _ = fs::remove_file(setup);
        let _ = fs::remove_dir(stage);
    }
    attempt
}

pub(crate) fn supervise(handoff: Option<&Handoff>) -> bool {
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new(HELPER)) {
        return false;
    }
    if let Some(event) = handoff {
        let _ = wait_and_install(event);
    }
    true
}

fn wait_and_install(event: &Handoff) -> Result<()> {
    let mut args = std::env::args_os().skip(2);
    let pid = args
        .next()
        .and_then(|s| s.to_str()?.parse().ok())
        .ok_or(Error::Invalid)?;
    let tag = args.next().ok_or(Error::Invalid)?;
    let parent = unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if h.is_null() {
            return Err(Error::Disk);
        }
        OwnedHandle::from_raw_handle(h)
    };
    let dir = directory()?;
    let stage = std::env::current_exe()?
        .parent()
        .ok_or(Error::Disk)?
        .to_owned();
    let id = stage
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix("TokenTray-update-"))
        .ok_or(Error::Invalid)?;
    if stage.parent() != Some(local()?.as_path())
        || id.len() != 32
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || !ordinary(&stage, true)
    {
        return Err(Error::Invalid);
    }
    let setup = stage.join(SETUP);
    let old = Registration::read()?.ok_or(Error::Ownership)?;
    let version = owned(&dir, &old)?;
    let release =
        release::check(true, version != env!("CARGO_PKG_VERSION"))?.ok_or(Error::Invalid)?;
    if tag != release.tag.as_str()
        || release::version(&version) >= release::version(&release.tag[1..])
    {
        return Err(Error::Invalid);
    }
    if fs::read(dir.join(FILES[0]))? != fs::read(std::env::current_exe()?)?
        || !ordinary(&setup, false)
    {
        return Err(Error::Ownership);
    }
    for name in &FILES[1..] {
        OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(dir.join(name))?;
    }
    let lock = locked(&setup)?;
    let mut data = Vec::new();
    (&lock).take(4 * 1024 * 1024 + 1).read_to_end(&mut data)?;
    release.verify(&data)?;
    if !event.ready()
        || unsafe { WaitForSingleObject(parent.as_raw_handle(), 30000) } != WAIT_OBJECT_0
    {
        return Err(Error::Start);
    }
    let outcome = upgrade(&dir, &stage, &old, &release, |exe| {
        install::start(Command::new(exe), &release.tag, 12000)
    });
    drop(lock);
    if outcome.is_err() {
        let lang = crate::config::AppConfig::load_or_default().lang;
        let text = super::tr(
            lang,
            "升级失败。请退出程序，保留以下目录并重新运行官方完整安装包。",
            "Upgrade failed. Quit the app, keep this folder and rerun the official installer.",
        );
        super::message(
            std::ptr::null_mut(),
            &format!("{text}\n{}", stage.display()),
            MB_ICONERROR,
        );
    } else {
        let _ = fs::remove_file(setup);
    }
    outcome
}

fn upgrade(
    dir: &Path,
    stage: &Path,
    old: &Registration,
    release: &Release,
    restart: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    if Registration::read()?.as_ref() != Some(old) {
        return Err(Error::Ownership);
    }
    owned(dir, old)?;
    let backup = stage.join("backup");
    fs::create_dir(&backup)?;
    fs::write(
        backup.join("registration.json"),
        serde_json::to_vec(&old.0).map_err(|_| Error::Disk)?,
    )?;
    let mut originals = Vec::new();
    for name in FILES {
        let path = dir.join(name);
        // Reject locks before Inno can make partial changes.
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&path)?;
        let mut data = Vec::new();
        (&file).read_to_end(&mut data)?;
        fs::write(backup.join(name), &data)?;
        if fs::read(backup.join(name))? != data {
            return Err(Error::Disk);
        }
        originals.push(data);
    }
    let attempt = (|| {
        let status = Command::new(stage.join(SETUP))
            .args([
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/NOCANCEL",
                "/TTUPDATE=1",
            ])
            .status()?;
        if !status.success() {
            return Err(Error::Disk);
        }
        let new = Registration::read()?.ok_or(Error::Ownership)?;
        let exe = dir.join(FILES[0]);
        let _lock = locked(&exe)?;
        if owned(dir, &new)? != release.tag[1..]
            || release::sha256(&fs::read(&exe)?)? != release.payload
            || fs::read(dir.join(FILES[2]))? == originals[2]
            || ["MenuLink", "DesktopLink"]
                .iter()
                .any(|k| new.0.get(*k) != old.0.get(*k))
        {
            return Err(Error::Invalid);
        }
        restart(&exe)
    })();
    if attempt.is_err() {
        // Restore all three files and the exact registry values. Keep the
        // snapshot and verified setup for manual repair even after rollback.
        let mut restored = true;
        for (name, bytes) in FILES.iter().zip(originals) {
            let path = dir.join(name);
            if fs::read(&path).ok().as_ref() != Some(&bytes) {
                let tmp = stage.join(name);
                restored &= fs::write(&tmp, &bytes)
                    .and_then(|_| fs::rename(tmp, &path))
                    .is_ok()
                    && fs::read(&path).ok().as_ref() == Some(&bytes);
            }
        }
        if old.restore().is_err() || !restored {
            return Err(Error::Restore(backup));
        }
    }
    attempt
}

#[test]
fn installation_requires_consistent_evidence_and_leaves_second_copy_portable() {
    use windows_sys::Win32::System::Registry::REG_SZ;
    let root = std::env::temp_dir().join(install::nonce().unwrap());
    let dir = root.join("TokenTray-Installed");
    fs::create_dir_all(&dir).unwrap();
    for name in FILES {
        fs::write(dir.join(name), b"test").unwrap();
    }
    let exe = dir.join(FILES[0]);
    let portable = root.join(FILES[0]);
    fs::write(&portable, b"other").unwrap();
    let sz = |s: &str| {
        (
            REG_SZ,
            s.encode_utf16()
                .chain(Some(0))
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        )
    };
    let mut reg = Registration(std::collections::BTreeMap::from([
        (
            "InstallLocation".to_string(),
            sz(&format!("{}\\", dir.display())),
        ),
        (
            "UninstallString".to_string(),
            sz(&format!("\"{}\" /TTCONFIRM", dir.join(FILES[1]).display())),
        ),
        ("DisplayVersion".to_string(), sz("0.2.3")),
    ]));
    assert_eq!(
        classify(&exe, &dir, Some(&reg)).unwrap().as_deref(),
        Some("0.2.3")
    );
    assert_eq!(classify(&portable, &dir, Some(&reg)).unwrap(), None);
    assert!(classify(&exe, &dir, None).is_err());
    assert!(classify(&dir.join("copy.exe"), &dir, Some(&reg)).is_err());
    fs::remove_file(dir.join(FILES[2])).unwrap();
    assert!(classify(&exe, &dir, Some(&reg)).is_err());
    fs::write(dir.join(FILES[2]), b"test").unwrap();
    reg.0
        .insert("UninstallString".to_string(), sz("\"other.exe\""));
    assert!(classify(&exe, &dir, Some(&reg)).is_err());
    reg.0
        .insert("InstallLocation".to_string(), sz(&root.to_string_lossy()));
    assert!(classify(&portable, &dir, Some(&reg)).is_err());
    fs::remove_dir_all(root).unwrap();
}
