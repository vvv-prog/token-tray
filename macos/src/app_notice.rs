//! The app update channel runs on the menu bar process only.
use crate::{app_feed, app_menu, home, lang::pair, ns, self_update, settings};
use block2::{DynBlock, RcBlock};
use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{Bool, ProtocolObject},
    AnyThread,
};
use objc2_foundation::{NSBundle, NSError, NSObject, NSObjectProtocol, NSUserDefaults};
use objc2_user_notifications::*;
use std::fs;

const INTERVAL: i64 = 12 * 3600;
const OFF: &str = "DisableAppUpdateChecks";
const KNOWN: &str = "AvailableAppVersion";
const ID: &str = "TokenTray.version";
pub fn enabled() -> bool {
    !NSUserDefaults::standardUserDefaults().boolForKey(&ns(OFF))
}
pub fn toggle() {
    let old = enabled();
    NSUserDefaults::standardUserDefaults().setBool_forKey(old, &ns(OFF));
    if old {
        forget();
    } else {
        app_menu::poll(true)
    }
}
fn forget() {
    NSUserDefaults::standardUserDefaults().removeObjectForKey(&ns(KNOWN))
}
pub fn available() -> Option<String> {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&ns(KNOWN))
        .map(|v| v.to_string())
        .filter(|v| app_feed::newer(v, self_update::current()))
}

#[derive(Default)]
pub struct Checks {
    next: Option<i64>,
    in_flight: bool,
    manual: bool,
}
impl Checks {
    pub fn begin(&mut self, at: i64, manual: bool, force: bool) -> bool {
        if manual {
            self.manual = true
        }
        if self.in_flight {
            return false;
        }
        if !manual {
            if !force
                && self
                    .next
                    .is_some_and(|d| at < d && d.saturating_sub(at) <= INTERVAL)
            {
                return false;
            }
            self.next = Some(at.saturating_add(INTERVAL));
        }
        self.in_flight = true;
        true
    }
    pub fn finish(&mut self) -> bool {
        self.in_flight = false;
        std::mem::take(&mut self.manual)
    }
}

define_class!(
    #[unsafe(super=NSObject)]
    pub struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn present(
            &self,
            _: &UNUserNotificationCenter,
            _: &UNNotification,
            done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            done.call((
                UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,
            ));
        }
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn response(
            &self,
            _: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            // Re-check the feed before displaying a confirmation. Never install from a notification.
            if *response.actionIdentifier() == *unsafe { UNNotificationDefaultActionIdentifier }
                && response
                    .notification()
                    .request()
                    .identifier()
                    .to_string()
                    .starts_with(ID)
            {
                dispatch2::DispatchQueue::main().exec_async(app_menu::check);
            }
            done.call(());
        }
    }
);
fn bundled() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}
pub fn register() -> Option<Retained<Delegate>> {
    if !bundled() {
        return None;
    }
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(), init] };
    UNUserNotificationCenter::currentNotificationCenter()
        .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    Some(delegate)
}
fn seen(version: &str) -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(&ns(&format!("NotifiedAppVersion.{version}")))
}
fn remember(version: &str) {
    let prefs = NSUserDefaults::standardUserDefaults();
    prefs.setBool_forKey(true, &ns(&format!("NotifiedAppVersion.{version}")));
    prefs.synchronize();
}
pub fn observe(result: &Result<Option<app_feed::Release>, String>, manual: bool) {
    if !manual && !enabled() {
        return;
    }
    let release = match result {
        Err(_) => return, // retain the last reliable hint while offline
        Ok(None) => {
            forget();
            return;
        }
        Ok(Some(r)) => r,
    };
    let v = &release.version;
    if !app_feed::newer(v, self_update::current()) {
        return;
    }
    let prefs = NSUserDefaults::standardUserDefaults();
    // The defaults value is a property-list string, never release-supplied URLs.
    unsafe { prefs.setObject_forKey(Some(&ns(v)), &ns(KNOWN)) }
    if manual {
        remember(v);
        return;
    }
    if !bundled() || seen(v) {
        return;
    }
    let version = v.clone();
    let preview = release.preview;
    let callback = RcBlock::new(move |granted: Bool, error: *mut NSError| {
        if granted.as_bool() && error.is_null() {
            let version = version.clone();
            dispatch2::DispatchQueue::main().exec_async(move || post(version, preview));
        }
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert,
            &callback,
        );
}
fn post(version: String, preview: bool) {
    let dir = home().join("Library/Application Support/CLIManager");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Ok(guard) = settings::lock(&dir.join("app-notification.lock")) else {
        return;
    };
    NSUserDefaults::standardUserDefaults().synchronize();
    if !enabled() || seen(&version) || available().as_ref() != Some(&version) {
        return;
    }
    let content = UNMutableNotificationContent::new();
    let suffix = if preview {
        pair("预览版", "Preview")
    } else {
        ""
    };
    content.setTitle(&ns(format!("TokenTray v{version} {suffix}").trim_end()));
    content.setBody(&ns(pair(
        "发现新版本。点击查看更新，确认后才会下载并重启。",
        "An update is available. Click to review it before downloading and restarting.",
    )));
    let id = ns(&format!("{ID}.{version}"));
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None);
    let completion = RcBlock::new(move |error: *mut NSError| {
        // Keep the lock through submission to avoid duplicate alerts across instances.
        let _lock = &guard;
        if error.is_null() {
            remember(&version)
        } else {
            eprintln!(
                "{}",
                pair(
                    "macOS 未接受 TokenTray 更新通知。",
                    "macOS did not accept the TokenTray update notification."
                )
            )
        }
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .addNotificationRequest_withCompletionHandler(&request, Some(&completion));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installed_or_invalid_versions_cannot_reappear() {
        for v in ["0.4.3", "0.4.4", "v0.4.5", "0.4.5-beta", ""] {
            assert!(!app_feed::newer(v, "0.4.4"));
        }
        assert!(app_feed::newer("0.4.10", "0.4.9"));
    }
    #[test]
    fn startup_interval_and_wake() {
        let mut s = Checks::default();
        assert!(s.begin(100, false, false));
        assert!(!s.finish());
        assert!(!s.begin(100 + 43199, false, false));
        assert!(s.begin(100 + 43200, false, false));
        s.finish();
        assert!(s.begin(100 + 10 * 43200, false, false));
        s.finish();
        assert!(!s.begin(101 + 10 * 43200, false, false));
        assert!(s.begin(30, false, false)); // clock was set back
    }
    #[test]
    fn manual_during_poll_uses_one_result() {
        let mut s = Checks::default();
        assert!(s.begin(0, false, false));
        assert!(!s.begin(1, true, false));
        assert!(s.finish());
        assert!(!s.begin(2, false, false));
        assert!(s.begin(2, true, false));
        assert!(s.finish());
        assert!(s.begin(43200, false, false));
        s.finish();
        assert!(s.begin(43201, false, true));
    }
}
