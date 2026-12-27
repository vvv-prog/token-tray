// Owned by the AppKit thread. A batch lasts until all its workers drain.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Waiting,
    Running,
    Discard,
    Restart,
    Done,
}

#[derive(Default, Clone, Copy)]
struct Slot {
    phase: Phase,
    failures: u8,
    skip_ticks: u8,
}

#[derive(Default)]
pub(crate) struct Queue([Slot; crate::TOOLS.len()]);

impl Queue {
    pub fn busy(&self) -> bool {
        self.0
            .iter()
            .any(|s| !matches!(s.phase, Phase::Idle | Phase::Done))
    }

    pub fn request(&mut self, i: usize, manual: bool) {
        let slot = &mut self.0[i];
        match slot.phase {
            Phase::Discard => slot.phase = Phase::Restart,
            Phase::Idle if !manual && slot.skip_ticks > 0 => slot.skip_ticks -= 1,
            Phase::Idle => slot.phase = Phase::Waiting,
            _ => {}
        }
    }

    pub fn hide(&mut self, i: usize) {
        let running = self.0[i].phase.in_flight();
        self.0[i] = Slot::default();
        if running {
            self.0[i].phase = Phase::Discard;
        }
    }

    pub fn take(&mut self) -> Option<usize> {
        if self.0.iter().filter(|s| s.phase.in_flight()).count() >= 2 {
            return None;
        }
        let i = self.0.iter().position(|s| s.phase == Phase::Waiting)?;
        self.0[i].phase = Phase::Running;
        Some(i)
    }

    pub fn finish(&mut self, i: usize, success: bool) -> bool {
        let slot = &mut self.0[i];
        let accept = slot.phase == Phase::Running;
        slot.phase = match slot.phase {
            Phase::Restart => Phase::Waiting,
            Phase::Discard => Phase::Idle,
            Phase::Running => {
                slot.failures = if success {
                    0
                } else {
                    slot.failures.saturating_add(1)
                };
                // Five-minute timer. Retry after 5, 10, 20, then 30 minutes.
                slot.skip_ticks = match slot.failures {
                    0 | 1 => 0,
                    2 => 1,
                    3 => 3,
                    _ => 5,
                };
                Phase::Done
            }
            _ => unreachable!("worker completed without a request"),
        };
        if !self.busy() {
            for s in &mut self.0 {
                s.phase = Phase::Idle;
            }
        }
        accept
    }
}

impl Phase {
    fn in_flight(self) -> bool {
        matches!(self, Self::Running | Self::Discard | Self::Restart)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_worker_does_not_block_peers_or_duplicate_completed_requests() {
        let mut q = Queue::default();
        for i in 0..4 {
            q.request(i, false);
        }
        assert_eq!(q.take(), Some(0));
        assert_eq!(q.take(), Some(1));
        assert_eq!(q.take(), None);
        for i in 1..4 {
            assert!(q.finish(i, true));
            for j in 0..4 {
                q.request(j, true);
            }
            assert_eq!(q.take(), (i < 3).then_some(i + 1));
        }
        assert!(q.busy());
        assert!(q.finish(0, false));
        assert!(!q.busy());
    }

    #[test]
    fn hide_and_reshow_waits_for_stale_worker() {
        let mut q = Queue::default();
        q.request(0, true);
        q.request(1, true);
        assert_eq!(q.take(), Some(0));
        q.hide(1);
        q.hide(0);
        q.request(0, true);
        assert_eq!(q.take(), None);
        assert!(!q.finish(0, true));
        assert_eq!(q.take(), Some(0));
        q.hide(0);
        assert!(!q.finish(0, false));
        assert!(!q.busy());
    }

    #[test]
    fn automatic_backoff_is_independent_capped_and_reset_by_manual_success() {
        let mut q = Queue::default();
        q.request(0, true);
        for skip in [0, 1, 3, 5, 5] {
            assert_eq!(q.take(), Some(0));
            assert!(q.finish(0, false));
            for _ in 0..skip {
                q.request(0, false);
                q.request(1, false);
                assert_eq!(q.take(), Some(1));
                assert_eq!(q.take(), None);
                q.finish(1, true);
            }
            q.request(0, false);
        }
        assert_eq!(q.take(), Some(0));
        q.finish(0, false);
        q.request(0, true);
        assert_eq!(q.take(), Some(0));
        q.finish(0, true);
        q.request(0, false);
        assert_eq!(q.take(), Some(0));
    }
}
