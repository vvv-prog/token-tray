// Runtime icons live in the executable to preserve the exact 0.4.10 ZIP layout.
use super::*;
use objc2::AnyThread;
use objc2_foundation::{NSArray, NSData};
use std::{fs, io, os::unix::fs::PermissionsExt, path::Path};

struct Variant {
    image: &'static [u8],
    executable: &'static [u8],
    seal: &'static [u8],
}

macro_rules! variant {
    ($name:literal) => {
        Variant {
            image: include_bytes!(concat!("../icons/", $name, ".icns")),
            executable: include_bytes!(concat!(
                env!("OUT_DIR"),
                "/",
                $name,
                ".app/Contents/MacOS/Launch"
            )),
            seal: include_bytes!(concat!(
                env!("OUT_DIR"),
                "/",
                $name,
                ".app/Contents/_CodeSignature/CodeResources"
            )),
        }
    };
}
static GLASS: Variant = variant!("Glass");
static GRAPHITE: Variant = variant!("Graphite");

impl Variant {
    fn files(&self) -> [(&'static str, &'static [u8]); 4] {
        [
            ("Info.plist", include_bytes!("../icons/Info.plist")),
            ("Resources/AppIcon.icns", self.image),
            ("MacOS/Launch", self.executable),
            ("_CodeSignature/CodeResources", self.seal),
        ]
    }

    fn create(&self, path: &Path) -> io::Result<()> {
        fs::create_dir(path)?;
        let root = path.join("Contents");
        fs::create_dir(&root)?;
        for dir in ["Resources", "MacOS", "_CodeSignature"] {
            fs::create_dir(root.join(dir))?;
        }
        for (file, bytes) in self.files() {
            fs::write(root.join(file), bytes)?;
        }
        fs::set_permissions(root.join("MacOS/Launch"), fs::Permissions::from_mode(0o755))
    }

    fn matches(&self, path: &Path) -> bool {
        // Never replace a different app, a symlink or a modified launcher.
        for (part, expected) in [
            ("", 1),
            ("Contents", 4),
            ("Contents/MacOS", 1),
            ("Contents/Resources", 1),
            ("Contents/_CodeSignature", 1),
        ] {
            let dir = if part.is_empty() {
                path.to_owned()
            } else {
                path.join(part)
            };
            if !dir.symlink_metadata().is_ok_and(|m| m.is_dir())
                || !dir
                    .read_dir()
                    .is_ok_and(|entries| entries.count() == expected)
            {
                return false;
            }
        }
        self.files().iter().all(|(file, bytes)| {
            let p = path.join("Contents").join(file);
            p.symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64)
                && fs::read(p).is_ok_and(|v| v == *bytes)
        })
    }
}

fn variants(dark: bool) -> (&'static Variant, &'static Variant) {
    if dark {
        (&GRAPHITE, &GLASS)
    } else {
        (&GLASS, &GRAPHITE)
    }
}

fn paths(home: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    (
        home.join("Desktop/TokenTray.app"),
        home.join("Library/Application Support/TokenTray/Alternate.app"),
    )
}

pub fn install(home: &Path, dark: bool) -> io::Result<()> {
    let (desktop, other) = paths(home);
    let (active, spare) = variants(dark);
    if desktop.try_exists()? || other.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::create_dir_all(other.parent().unwrap())?;
    spare.create(&other)?;
    active.create(&desktop)
}

pub fn switch(home: &Path, dark: bool) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let (desktop, other) = paths(home);
    let (active, spare) = variants(dark);
    // Check app support first. Users without the opt-in shortcut need no Desktop access.
    if !active.matches(&other) || !spare.matches(&desktop) {
        return Ok(());
    }
    let a = CString::new(desktop.as_os_str().as_bytes())?;
    let b = CString::new(other.as_os_str().as_bytes())?;
    // SAFETY: both strings are live, NUL-terminated paths. Swap or leave both intact.
    if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn dark(m: Main) -> bool {
    let appearance = NSApplication::sharedApplication(m).effectiveAppearance();
    // SAFETY: AppKit exports these immutable appearance names.
    let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    appearance
        .bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[light, dark]))
        .as_deref()
        == Some(dark)
}

// Appearance callbacks can repeat while AppKit snapshots the menu bar. Keep
// only the latest request and never hold this lock during a filesystem call.
#[derive(Default)]
struct IconQueue(std::sync::Mutex<Option<bool>>);

impl IconQueue {
    fn request(&self, dark: bool) -> bool {
        self.0.lock().unwrap().replace(dark).is_none()
    }

    fn drain(&self, mut apply: impl FnMut(bool)) {
        loop {
            let dark = self.0.lock().unwrap().expect("queued appearance");
            apply(dark);
            let mut pending = self.0.lock().unwrap();
            if *pending == Some(dark) {
                *pending = None;
                break;
            }
        }
    }
}

static ICON_QUEUE: IconQueue = IconQueue(std::sync::Mutex::new(None));

fn apply(m: Main) {
    thread_local! {static LAST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };}

    let dark = dark(m);
    if LAST.with(|last| last.replace(Some(dark)) == Some(dark)) {
        return;
    }
    let data = NSData::with_bytes(variants(dark).0.image);
    if let Some(icon) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: a valid NSImage is passed on the AppKit thread.
        unsafe { NSApplication::sharedApplication(m).setApplicationIconImage(Some(&icon)) };
    }
    if ICON_QUEUE.request(dark) {
        std::thread::spawn(|| {
            ICON_QUEUE.drain(|desired| {
                // A stalled Finder swap can hold filesystem locks even off the
                // main thread. Bound its lifetime to a single short-lived call.
                let (active, _) = variants(desired);
                if !active.matches(&paths(&home()).1) {
                    return;
                }
                let Some(exe) = std::env::current_exe().ok() else {
                    return;
                };
                let mode = if desired { "dark" } else { "light" };
                if capture(
                    std::process::Command::new(exe).args(["--sync-desktop-shortcut", mode]),
                    3,
                )
                .is_none()
                {
                    eprintln!("TokenTray: desktop icon unavailable");
                }
            })
        });
    }
}

define_class!(
    #[unsafe(super=NSView)]
    #[thread_kind=MainThreadOnly]
    struct AppearanceObserver;
    impl AppearanceObserver {
        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn changed(&self) {
            unsafe {let _:()=msg_send![super(self),viewDidChangeEffectiveAppearance];}
            apply(self.mtm());
        }
    }
);

pub fn watch(m: Main, button: &NSStatusBarButton) {
    let observer: Retained<AppearanceObserver> =
        unsafe { msg_send![AppearanceObserver::alloc(m),initWithFrame:rect(0.,0.,0.,0.)] };
    button.addSubview(&observer);
    apply(m);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_icon_io_coalesces_appearance_changes_without_blocking_ui() {
        let queue = IconQueue::default();
        assert!(queue.request(false));
        std::thread::scope(|scope| {
            let (tx, rx) = std::sync::mpsc::channel();
            let (resume, wait) = std::sync::mpsc::channel();
            let queue = &queue;
            let worker = scope.spawn(move || {
                let mut applied = Vec::new();
                queue.drain(|dark| {
                    applied.push(dark);
                    if applied.len() == 1 {
                        tx.send(()).unwrap();
                        wait.recv_timeout(std::time::Duration::from_secs(2))
                            .unwrap();
                    }
                });
                applied
            });
            rx.recv().unwrap();
            for desired in [true, false, true, true] {
                assert!(!queue.request(desired));
            }
            resume.send(()).unwrap();
            assert_eq!(worker.join().unwrap(), [false, true]);
        });
        assert!(queue.request(false));
    }

    #[test]
    fn switches_only_the_signed_pair() {
        let root = std::env::temp_dir().join(format!("tokentray-icons-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("Desktop")).unwrap();
        let (desktop, other) = paths(&root);
        install(&root, false).unwrap();
        assert!(install(&root, true).is_err());
        for dark in [false, true, true, false] {
            switch(&root, dark).unwrap();
            let (active, spare) = variants(dark);
            assert!(active.matches(&desktop) && spare.matches(&other));
            assert!(std::process::Command::new("/usr/bin/codesign")
                .args(["--verify", "--strict"])
                .arg(&desktop)
                .status()
                .unwrap()
                .success());
        }
        let extra = desktop.join("private.txt");
        fs::write(&extra, b"preserve").unwrap();
        switch(&root, true).unwrap();
        assert_eq!(fs::read(&extra).unwrap(), b"preserve");
        fs::remove_file(extra).unwrap();
        assert!(GLASS.matches(&desktop));
        let keep = root.join("Keep.app");
        fs::rename(&desktop, &keep).unwrap();
        std::os::unix::fs::symlink(&keep, &desktop).unwrap();
        switch(&root, true).unwrap();
        assert!(desktop.is_symlink());
        fs::remove_file(&desktop).unwrap();
        fs::rename(keep, &desktop).unwrap();
        fs::write(desktop.join("Contents/Info.plist"), b"changed").unwrap();
        switch(&root, true).unwrap();
        assert!(GRAPHITE.matches(&other));
        fs::remove_dir_all(root).unwrap();
    }
}
