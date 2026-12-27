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
        for part in [
            "",
            "Contents",
            "Contents/MacOS",
            "Contents/Resources",
            "Contents/_CodeSignature",
        ] {
            let dir = if part.is_empty() {
                path.to_owned()
            } else {
                path.join(part)
            };
            if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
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

fn switch(home: &Path, dark: bool) -> io::Result<()> {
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

fn apply(m: Main) {
    let dark = dark(m);
    let data = NSData::with_bytes(variants(dark).0.image);
    if let Some(icon) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: a valid NSImage is passed on the AppKit thread.
        unsafe { NSApplication::sharedApplication(m).setApplicationIconImage(Some(&icon)) };
    }
    if switch(&home(), dark).is_err() {
        eprintln!("TokenTray: desktop icon unavailable");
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
