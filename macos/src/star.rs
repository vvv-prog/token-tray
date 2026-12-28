//! Local-only invitation cadence. Never consult GitHub or infer Star status.
use crate::{lang, ns};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::NSURL;
use std::cell::Cell;

const KEY: &str = "TokenTrayStarInvitation";
const PROJECT: &str = "https://github.com/vvv-prog/token-tray";
const DAY: u64 = 86_400;

pub fn open_project() {
    if let Some(url) = NSURL::URLWithString(&ns(PROJECT)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Record {
    first: u64,
    opens: u64,
    last: u64,
    shown: u64,
    dismissed: bool,
}

impl Record {
    fn parse(s: &str) -> Option<Self> {
        let (first, opens, last, shown, dismissed): (u64, u64, u64, u64, bool) =
            serde_json::from_str(s).ok()?;
        if first == 0
            || !(1..=20).contains(&opens)
            || shown > 2
            || (shown == 0 && last != 0)
            || (shown > 0
                && (opens < 20 || last.checked_sub(first)? < (7 + 60 * (shown - 1)) * DAY))
        {
            return None;
        }
        Some(Self {
            first,
            opens,
            last,
            shown,
            dismissed,
        })
    }

    fn encode(self) -> String {
        serde_json::json!([
            self.first,
            self.opens,
            self.last,
            self.shown,
            self.dismissed
        ])
        .to_string()
    }

    fn visit(&mut self, at: u64, quota: bool) -> bool {
        if self.dismissed || self.shown >= 2 || at < self.first || at < self.last {
            return false;
        }
        self.opens = (self.opens + 1).min(20);
        if !quota
            || self.opens < 20
            || at - self.first < 7 * DAY
            || (self.shown > 0 && at - self.last < 60 * DAY)
        {
            return false;
        }
        self.shown += 1;
        self.last = at;
        true
    }
}

// A single defaults value keeps the five fields together. An invalid record is
// never treated as a new install. Persist a display before revealing the link.
fn record(at: u64, quota: bool, previous: Option<&str>, save: impl FnOnce(&str) -> bool) -> bool {
    if at == 0 {
        return false;
    }
    let mut state = match previous {
        Some(s) => match Record::parse(s) {
            Some(v) => v,
            None => return false,
        },
        None => Record {
            first: at,
            opens: 0,
            last: 0,
            shown: 0,
            dismissed: false,
        },
    };
    let old = state;
    let display = state.visit(at, quota);
    if state == old {
        return false;
    }
    save(&state.encode()) && display
}

#[derive(Default)]
pub struct Invitation {
    visible: Cell<bool>,
    stopped: Cell<bool>,
}

impl Invitation {
    pub fn visible(&self) -> bool {
        self.visible.get()
    }
    pub fn hide(&self) {
        self.visible.set(false);
    }
    pub fn opened(&self, quota: bool) {
        self.hide();
        if self.stopped.get() {
            return;
        }
        let prefs = lang::preferences();
        let key = ns(KEY);
        let old = prefs.objectForKey(&key);
        let previous = prefs.stringForKey(&key).map(|v| v.to_string());
        if old.is_some() && previous.is_none() {
            return;
        }
        let display = record(
            crate::data::now().max(0) as u64,
            quota,
            previous.as_deref(),
            |value| {
                // SAFETY: NSString is a valid property-list value.
                unsafe {
                    prefs.setObject_forKey(Some(&ns(value)), &key);
                }
                let ok =
                    prefs.synchronize() && prefs.stringForKey(&key).as_deref() == Some(&ns(value));
                if !ok {
                    self.stopped.set(true);
                }
                ok
            },
        );
        self.visible.set(display);
    }
    pub fn dismiss(&self) {
        self.hide();
        self.stopped.set(true);
        let prefs = lang::preferences();
        let key = ns(KEY);
        let value = prefs
            .stringForKey(&key)
            .and_then(|s| Record::parse(&s.to_string()))
            .map(|mut state| {
                state.dismissed = true;
                state.encode()
            })
            .unwrap_or_else(|| "null".to_owned());
        // SAFETY: NSString is a valid property-list value.
        unsafe {
            prefs.setObject_forKey(Some(&ns(&value)), &key);
        }
        prefs.synchronize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIRST: u64 = 1_700_000_000;
    const READY: u64 = FIRST + 7 * DAY;

    fn visit(s: &mut Option<String>, at: u64, quota: bool) -> bool {
        let previous = s.clone();
        record(at, quota, previous.as_deref(), |v| {
            *s = Some(v.into());
            true
        })
    }

    #[test]
    fn requires_both_thresholds_on_a_real_opening() {
        let mut s = None;
        for i in 1..=19 {
            assert!(!visit(&mut s, FIRST, true));
            let r = Record::parse(s.as_deref().unwrap()).unwrap();
            assert_eq!((r.first, r.opens, r.shown), (FIRST, i, 0));
        }
        assert!(!visit(&mut s.clone(), READY - 1, true));
        let mut nineteen = Some(format!("[{FIRST},18,0,0,false]"));
        assert!(!visit(&mut nineteen, READY, true));
        let mut cli = s.clone();
        assert!(!visit(&mut cli, READY, false));
        assert_eq!(Record::parse(cli.as_deref().unwrap()).unwrap().opens, 20);
        assert!(visit(&mut cli, READY, true));
        assert!(visit(&mut s, READY, true));
        assert_eq!(cli, s);
    }

    #[test]
    fn wait_from_actual_display_and_stop_after_two() {
        let mut s = Some(format!("[{FIRST},20,0,0,false]"));
        let start = READY + 12345;
        assert!(visit(&mut s, start, true));
        let mut dismissed = Record::parse(s.as_deref().unwrap()).unwrap();
        dismissed.dismissed = true;
        assert!(!visit(
            &mut Some(dismissed.encode()),
            start + 365 * DAY,
            true
        ));
        assert!(!visit(&mut s, start - 1, true));
        assert!(!visit(&mut s, start + 60 * DAY - 1, true));
        assert!(visit(&mut s, start + 60 * DAY, true));
        assert!(!visit(&mut s, start + 365 * DAY, true));
    }

    #[test]
    fn invalid_state_clock_and_failed_save_suppress_display() {
        for raw in [
            "",
            "null",
            "[1,0,0,0,false]",
            "[1,19,604801,1,false]",
            "[1,20,0,1,false]",
            "[1,20,2,0,false]",
            "[1,20,604801,2,false]",
            "[1,20,604801,3,false]",
        ] {
            assert!(!record(READY, true, Some(raw), |_| panic!(
                "invalid state overwritten"
            )));
        }
        let old = format!("[{FIRST},19,0,0,false]");
        assert!(!record(FIRST - 1, true, Some(&old), |_| panic!()));
        assert!(!record(READY, true, Some(&old), |_| false));
    }
}
