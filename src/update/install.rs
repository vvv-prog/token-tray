use super::{Error, Result};
use crate::tray::to_wide;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    process::Command,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0},
    Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG},
    Storage::FileSystem::{MoveFileW, FILE_SHARE_READ},
    System::Threading::{
        CreateEventW, OpenEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
        EVENT_MODIFY_STATE,
    },
};

const PREFIX: &str = "--tokentray-handoff=";

fn event_name(nonce: &str, tag: &str) -> Vec<u16> {
    to_wide(&format!("Local\\TokenTray-{nonce}-{tag}"))
}

pub(crate) struct Handoff(OwnedHandle);

impl Handoff {
    pub(crate) fn receive() -> Result<Option<Self>> {
        let Some(arg) =
            std::env::args_os().find_map(|a| a.to_str()?.strip_prefix(PREFIX).map(str::to_owned))
        else {
            return Ok(None);
        };
        if arg.len() != 32 || !arg.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::Start);
        }
        let name = event_name(&arg, concat!("v", env!("CARGO_PKG_VERSION")));
        unsafe {
            let handle = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
            if handle.is_null() {
                return Err(Error::Start);
            }
            Ok(Some(Self(OwnedHandle::from_raw_handle(handle))))
        }
    }
    pub(crate) fn ready(&self) -> bool {
        unsafe { SetEvent(self.0.as_raw_handle()) != 0 }
    }
}

pub(super) fn nonce() -> Result<String> {
    let mut bytes = [0u8; 16];
    if unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            16,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    } < 0
    {
        return Err(Error::Disk);
    }
    Ok(format!("{:032x}", u128::from_le_bytes(bytes)))
}

// Unlike std::fs::rename on Windows, MoveFileW never replaces an existing destination.
fn move_new(from: &Path, to: &Path) -> Result<()> {
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    if unsafe { MoveFileW(wide(from).as_ptr(), wide(to).as_ptr()) } == 0 {
        return Err(Error::Disk);
    }
    Ok(())
}

pub(super) fn run(release: &super::release::Release, bytes: &[u8]) -> Result<()> {
    let path = std::env::current_exe().map_err(|_| Error::Disk)?;
    replace(
        &path,
        bytes,
        |data| release.verify(data),
        |exe| start(Command::new(exe), &release.tag, 12000),
    )
}

// Keep the old process alive as the rollback supervisor. Everything stays on
// the same volume. Only files created by this attempt are removed or replaced.
fn replace(
    path: &Path,
    bytes: &[u8],
    verify: impl Fn(&[u8]) -> Result<()>,
    launch: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    verify(bytes)?;
    let id = nonce()?;
    let backup = path.with_extension(format!(
        "previous-{}-{}.exe",
        env!("CARGO_PKG_VERSION"),
        &id[..8]
    ));
    let stage = path.with_extension(format!("{id}.tmp"));
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .share_mode(0)
        .open(&stage)
        .map_err(|_| Error::Disk)?;
    let written = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    let result = (|| {
        written.map_err(|_| Error::Disk)?;
        move_new(path, &backup)?;
        if let Err(e) = move_new(&stage, path) {
            move_new(&backup, path).map_err(|_| Error::Restore(backup.clone()))?;
            return Err(e);
        }
        let attempt = (|| {
            // Recheck disk contents and hold a read-only sharing lock through launch.
            let file = OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(path)
                .map_err(|_| Error::Disk)?;
            let mut data = Vec::new();
            (&file)
                .take(bytes.len() as u64 + 1)
                .read_to_end(&mut data)
                .map_err(|_| Error::Disk)?;
            verify(&data)?;
            launch(path)
        })();
        if attempt.is_err() {
            // File mappings may outlive process termination for a short time.
            for _ in 0..30 {
                if fs::rename(&backup, path).is_ok() {
                    return attempt;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            return Err(Error::Restore(backup));
        }
        Ok(())
    })();
    if stage.exists() {
        let _ = fs::remove_file(stage);
    }
    result
}

pub(super) fn start(mut cmd: Command, tag: &str, timeout: u32) -> Result<()> {
    let id = nonce()?;
    let name = event_name(&id, tag);
    let event = unsafe {
        let raw = CreateEventW(std::ptr::null(), 1, 0, name.as_ptr());
        if raw.is_null() {
            return Err(Error::Start);
        }
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        let handle = OwnedHandle::from_raw_handle(raw);
        if exists {
            return Err(Error::Start);
        }
        handle
    };
    let mut child = cmd
        .arg(format!("{PREFIX}{id}"))
        .spawn()
        .map_err(|_| Error::Start)?;
    let handles = [child.as_raw_handle(), event.as_raw_handle()];
    let status = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, timeout) };
    if status == WAIT_OBJECT_0 + 1
        && unsafe { WaitForSingleObject(handles[0], 600) }
            == windows_sys::Win32::Foundation::WAIT_TIMEOUT
    {
        return Ok(());
    }
    if !matches!(child.try_wait(), Ok(Some(_))) {
        if child.kill().is_ok() {
            let _ = child.wait();
        }
    }
    Err(Error::Start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn handoff_fixture() {
        let Ok(mode) = std::env::var("TOKENTRAY_TEST_CHILD") else {
            return;
        };
        if mode == "timeout" {
            std::thread::sleep(Duration::from_secs(8));
            return;
        }
        let Ok(Some(event)) = Handoff::receive() else {
            return;
        };
        assert!(event.ready());
        if mode == "ready" {
            std::thread::sleep(Duration::from_millis(1000));
        }
    }

    fn fixture(exe: &Path, mode: &str, tag: &str) -> Result<()> {
        let mut cmd = Command::new(exe);
        cmd.args([
            "--exact",
            "update::install::tests::running_executable_restart_and_recovery",
            "--",
        ])
        .env("TOKENTRAY_TEST_CHILD", mode);
        start(cmd, tag, if mode == "timeout" { 100 } else { 5000 })
    }

    fn live_swap_fixture() {
        let path = std::env::current_exe().unwrap();
        let bytes = fs::read(&path).unwrap();
        let tag = concat!("v", env!("CARGO_PKG_VERSION"));
        // A verified file that Windows cannot launch must not strand the installation.
        let result = replace(
            &path,
            b"invalid executable",
            |_| Ok(()),
            |p| start(Command::new(p), tag, 100),
        );
        assert!(matches!(result, Err(Error::Start)));
        assert_eq!(fs::read(&path).unwrap(), bytes);
        // The old binary remains mapped in this process during every attempt.
        for (mode, version) in [
            ("early-exit", tag),
            ("timeout", tag),
            ("wrong-version", "v0.0.0"),
        ] {
            let outcome = replace(&path, &bytes, |_| Ok(()), |p| fixture(p, mode, version));
            assert!(matches!(outcome, Err(Error::Start)), "{outcome:?}");
            assert_eq!(fs::read(&path).unwrap(), bytes);
            assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        }
        replace(&path, &bytes, |_| Ok(()), |p| fixture(p, "ready", tag)).unwrap();
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 2);
    }

    #[test]
    fn running_executable_restart_and_recovery() {
        if std::env::var_os("TOKENTRAY_TEST_CHILD").is_some() {
            return handoff_fixture();
        }
        if let Some(copy) = std::env::var_os("TOKENTRAY_TEST_SWAP") {
            assert_eq!(Path::new(&copy), std::env::current_exe().unwrap());
            return live_swap_fixture();
        }
        let dir = std::env::temp_dir().join(format!("TokenTray test {}", nonce().unwrap()));
        fs::create_dir(&dir).unwrap();
        let exe = dir.join("token-tray.exe");
        fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let result = Command::new(&exe)
            .args([
                "--exact",
                "update::install::tests::running_executable_restart_and_recovery",
                "--nocapture",
            ])
            .env("TOKENTRAY_TEST_SWAP", &exe)
            .output()
            .unwrap();
        for _ in 0..40 {
            if fs::remove_dir_all(&dir).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            result.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(!dir.exists());
    }

    #[test]
    fn blocked_restore_preserves_backup_and_reports_path() {
        let dir = std::env::temp_dir().join(format!("TokenTray-{}", nonce().unwrap()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("tray.exe");
        fs::write(&path, b"original").unwrap();
        let mut lock = None;
        let result = replace(
            &path,
            b"new",
            |_| Ok(()),
            |exe| {
                lock = Some(
                    OpenOptions::new()
                        .read(true)
                        .share_mode(FILE_SHARE_READ)
                        .open(exe)
                        .unwrap(),
                );
                Err(Error::Start)
            },
        );
        drop(lock);
        let Err(Error::Restore(backup)) = result else {
            panic!("unexpected result: {result:?}")
        };
        assert_eq!(fs::read(backup).unwrap(), b"original");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reject_bad_disk_copy_and_preserve_previous() {
        let dir = std::env::temp_dir().join(format!("TokenTray-{}", nonce().unwrap()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("tray.exe");
        fs::write(&path, b"original").unwrap();
        let count = std::cell::Cell::new(0);
        let r = replace(
            &path,
            b"download",
            |_| {
                count.set(count.get() + 1);
                if count.get() == 1 {
                    Ok(())
                } else {
                    Err(Error::Hash)
                }
            },
            |_| panic!("must not launch"),
        );
        assert!(matches!(r, Err(Error::Hash)));
        assert_eq!(fs::read(&path).unwrap(), b"original");
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path)
            .unwrap();
        assert!(matches!(
            replace(&path, b"download", |_| Ok(()), |_| panic!("locked")),
            Err(Error::Disk)
        ));
        drop(lock);
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
