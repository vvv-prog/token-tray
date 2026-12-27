//! The menu bar remembers only its last displayed quota. Provider reports
//! remain untouched so the panel can still show refresh failures.
use crate::data::{Line, Report};

pub struct Reading {
    pub provider: usize,
    pub name: String,
    pub at: i64,
    pub line: Line,
}

impl Reading {
    fn new(provider: usize, report: &Report, line: &Line) -> Self {
        Self {
            provider,
            name: report.name.clone(),
            at: report.at,
            line: line.clone(),
        }
    }
}

// A deadline exists only for a live reading. Once stale, it must never
// compete with a live quota or trigger a low-quota warning.
pub fn select(reports: &[Option<Report>], last: &mut Option<Reading>, now: i64) -> Option<i64> {
    // Hidden or removed sources are cleared by toggle/refresh.
    if last.as_ref().is_some_and(|r| reports[r.provider].is_none()) {
        *last = None;
    }
    let mut live: Option<(usize, &Report, &Line)> = None;
    let mut fallback: Option<(usize, &Report, &Line)> = None;
    for (i, report) in reports.iter().enumerate() {
        let Some(r) = report else { continue };
        if r.at <= 0 || r.at > now {
            continue;
        }
        for line in &r.lines {
            if r.fresh(line, now) {
                if live.is_none_or(|(_, _, l)| line.left < l.left) {
                    live = Some((i, r, line));
                }
            } else if fallback
                .is_none_or(|(_, old, l)| r.at > old.at || (r.at == old.at && line.left < l.left))
            {
                fallback = Some((i, r, line));
            }
        }
    }
    if let Some((i, r, line)) = live {
        *last = Some(Reading::new(i, r, line));
        return Some(r.expires_at(line));
    }
    if let Some((i, r, line)) = fallback {
        if last
            .as_ref()
            .is_none_or(|old| old.provider == i && old.at < r.at)
        {
            *last = Some(Reading::new(i, r, line));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn quota(at: i64, left: f64, reset: Option<i64>) -> Option<Report> {
        Some(Report {
            at,
            lines: vec![Line {
                left,
                reset,
                label: "5h".into(),
            }],
            ..Default::default()
        })
    }

    #[test]
    fn expired_value_survives_failed_refresh_but_not_hiding() {
        let mut last = None;
        assert_eq!(select(&[None], &mut last, 100), None);
        assert!(last.is_none());
        let reports = [quota(100, 8., None)];
        assert_eq!(select(&reports, &mut last, 1000), Some(1001));
        assert_eq!(select(&reports, &mut last, 1001), None);
        assert_eq!(select(&[Some(Report::default())], &mut last, 1010), None);
        let saved = last.as_ref().unwrap();
        assert_eq!((saved.at, saved.line.left), (100, 8.));
        select(&[None], &mut last, 1011);
        assert!(last.is_none());
    }

    #[test]
    fn live_beats_stale_and_reset_switches_to_next_live() {
        let mut last = None;
        let reports = [
            quota(10, 1., None),
            quota(950, 8., Some(1010)),
            quota(990, 78., None),
        ];
        assert_eq!(select(&reports, &mut last, 1000), Some(1010));
        assert_eq!(last.as_ref().unwrap().provider, 1);
        assert_eq!(select(&reports, &mut last, 1010), Some(1891));
        assert_eq!(last.as_ref().unwrap().provider, 2);
    }

    #[test]
    fn stale_start_uses_latest_timestamp_then_lowest_remaining() {
        let mut last = None;
        let reports = [
            quota(10, 1., None),
            quota(20, 90., None),
            quota(20, 70., None),
        ];
        assert_eq!(select(&reports, &mut last, 2000), None);
        assert_eq!(last.unwrap().line.left, 70.);
    }
}
