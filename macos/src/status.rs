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
pub fn select(
    reports: &[Option<Report>],
    last: &mut Option<Reading>,
    now: i64,
    advance: bool,
) -> (Option<i64>, bool) {
    // Hidden or removed sources are cleared by toggle/refresh.
    if last.as_ref().is_some_and(|r| reports[r.provider].is_none()) {
        *last = None;
    }
    let mut live = Vec::new();
    let mut fallback: Option<(usize, &Report, &Line)> = None;
    for (i, report) in reports.iter().enumerate() {
        let Some(r) = report else { continue };
        if r.at <= 0 || r.at > now {
            continue;
        }
        // Each provider gets one slot even if it has several quota windows.
        let mut lowest: Option<&Line> = None;
        for line in &r.lines {
            if !(0.0..=100.).contains(&line.left) {
                continue;
            }
            if r.fresh(line, now) {
                if lowest.is_none_or(|l| line.left < l.left) {
                    lowest = Some(line);
                }
            } else if fallback
                .is_none_or(|(_, old, l)| r.at > old.at || (r.at == old.at && line.left < l.left))
            {
                fallback = Some((i, r, line));
            }
        }
        if let Some(line) = lowest {
            live.push((i, r, line));
        }
    }
    if !live.is_empty() {
        // Refreshes and UI redraws must not restart the cycle.
        let start = last
            .as_ref()
            .map_or(0, |r| r.provider + usize::from(advance));
        let &(i, r, line) = live
            .iter()
            .find(|(i, _, _)| *i >= start)
            .unwrap_or(&live[0]);
        *last = Some(Reading::new(i, r, line));
        return (Some(r.expires_at(line)), live.len() > 1);
    }
    if let Some((i, r, line)) = fallback {
        if last
            .as_ref()
            .is_none_or(|old| old.provider == i && old.at < r.at)
        {
            *last = Some(Reading::new(i, r, line));
        }
    }
    (None, false)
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
        assert_eq!(select(&[None], &mut last, 100, false).0, None);
        assert!(last.is_none());
        let reports = [quota(100, 8., None)];
        assert_eq!(select(&reports, &mut last, 1000, false).0, Some(1001));
        assert_eq!(select(&reports, &mut last, 1001, false).0, None);
        assert_eq!(
            select(&[Some(Report::default())], &mut last, 1010, false).0,
            None
        );
        let saved = last.as_ref().unwrap();
        assert_eq!((saved.at, saved.line.left), (100, 8.));
        select(&[None], &mut last, 1011, false);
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
        assert_eq!(select(&reports, &mut last, 1000, false).0, Some(1010));
        assert_eq!(last.as_ref().unwrap().provider, 1);
        assert_eq!(select(&reports, &mut last, 1010, false).0, Some(1891));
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
        assert_eq!(select(&reports, &mut last, 2000, false).0, None);
        assert_eq!(last.unwrap().line.left, 70.);
    }

    #[test]
    fn rotate_only_numeric_live_providers_once_per_cycle() {
        let mut last = None;
        let mut reports = [
            quota(100, 70., None),
            Some(Report::default()),
            quota(100, 99., None),
            quota(100, 0., Some(104)),
        ];
        let third = reports[2].as_mut().unwrap();
        third.lines.push(Line {
            label: "week".into(),
            left: 42.,
            reset: None,
        });
        third.lines.push(Line {
            label: "expired".into(),
            left: 1.,
            reset: Some(100),
        });
        for (advance, provider, value) in [
            (false, 0, 70.),
            (true, 2, 42.),
            (false, 2, 42.),
            (true, 3, 0.),
            (true, 0, 70.),
        ] {
            assert!(select(&reports, &mut last, 101, advance).1);
            let r = last.as_ref().unwrap();
            assert_eq!((r.provider, r.line.left), (provider, value));
        }
        reports[0] = None;
        assert!(!select(&reports, &mut last, 105, true).1);
        assert_eq!(last.as_ref().unwrap().provider, 2);
        reports[2] = Some(Report::default());
        assert_eq!(select(&reports, &mut last, 106, true), (None, false));
        assert_eq!(last.unwrap().line.left, 42.);
    }
}
