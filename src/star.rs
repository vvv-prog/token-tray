use std::time::{SystemTime, UNIX_EPOCH};
const DAY: u64 = 86400;
fn visit(state: &mut [u64; 4], now: u64, quota: bool) -> bool {
    let [first, opens, last, shown] = state;
    if *shown >= 2 {
        return false;
    }
    *opens = opens.saturating_add(1).min(20);
    if !quota
        || *opens < 20
        || now.saturating_sub(*first) < 7 * DAY
        || (*shown != 0 && now.saturating_sub(*last) < 60 * DAY)
    {
        return false;
    }
    *shown += 1;
    *last = now;
    true
}

// None records a permanent opt-out. Keep this separate from settings and updates.
fn record(visit_quota: Option<bool>) -> Option<bool> {
    let path = crate::providers::appdata_dir()?
        .join("token-tray")
        .join("star.json");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let mut state: [u64; 4] = match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).ok()?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => [now, 0, 0, 0],
        _ => return None,
    };
    let old = state;
    let display = match visit_quota {
        Some(quota) => visit(&mut state, now, quota),
        None => {
            state[3] = 2;
            false
        }
    };
    if state != old {
        std::fs::create_dir_all(path.parent()?).ok()?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&tmp, serde_json::to_vec(&state).ok()?).ok()?;
        std::fs::rename(tmp, path).ok()?;
    }
    Some(display)
}
pub fn on_open(quota: bool) -> bool {
    record(Some(quota)).unwrap_or(false)
}
pub fn dismiss(open: bool) {
    let _ = record(None);
    if open {
        open_project();
    }
}
pub fn open_project() {
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            crate::tray::to_wide("https://github.com/vvv-prog/token-tray").as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        );
    }
}
#[test]
fn cadence() {
    let mut h = [1, 0, 0, 0];
    for _ in 0..19 {
        assert!(!visit(&mut h, 1, true));
    }
    let mut late = [1, 18, 0, 0];
    assert!(!visit(&mut late, 8 * DAY, true));
    assert!(!visit(&mut h, 7 * DAY, true));
    assert!(!visit(&mut h, 8 * DAY, false));
    assert!(visit(&mut h, 8 * DAY, true));
    assert!(!visit(&mut h, 68 * DAY - 1, true));
    assert!(visit(&mut h, 68 * DAY, true));
    assert!(!visit(&mut h, 200 * DAY, true));
}
