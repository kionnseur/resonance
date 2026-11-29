use std::time::Duration;

use crate::RenderOutcome;

#[derive(Debug, Default, Clone, Copy)]
pub struct RenderStats {
    attempts: u64,
    presented: u64,
    skipped: u64,
    reconfigured: u64,
    recreated: u64,
    failed: u64,

    cpu_time: Duration,
}

impl RenderStats {
    pub fn record(&mut self, outcome: RenderOutcome, elapsed: Duration) {
        self.attempts += 1;
        self.cpu_time += elapsed;

        if outcome.was_presented() {
            self.presented += 1;
        }

        if outcome.was_reconfigured() {
            self.reconfigured += 1;
        }

        match outcome {
            RenderOutcome::Skipped => {
                self.skipped += 1;
            }

            RenderOutcome::SurfaceRecreated => {
                self.recreated += 1;
            }

            _ => {}
        }
    }

    pub fn record_failure(&mut self, elapsed: Duration) {
        self.attempts += 1;
        self.failed += 1;
        self.cpu_time += elapsed;
    }

    pub fn attempts(&self) -> u64 {
        self.attempts
    }

    pub fn presented(&self) -> u64 {
        self.presented
    }

    pub fn skipped(&self) -> u64 {
        self.skipped
    }

    pub fn reconfigured(&self) -> u64 {
        self.reconfigured
    }

    pub fn recreated(&self) -> u64 {
        self.recreated
    }

    pub fn failed(&self) -> u64 {
        self.failed
    }

    pub fn cpu_time(&self) -> Duration {
        self.cpu_time
    }

    pub fn average_render_time(&self) -> Option<Duration> {
        if self.attempts == 0 {
            return None;
        }

        Some(Duration::from_secs_f64(
            self.cpu_time.as_secs_f64() / self.attempts as f64,
        ))
    }

    pub fn presentation_ratio(&self) -> Option<f64> {
        if self.attempts == 0 {
            return None;
        }

        Some(self.presented as f64 / self.attempts as f64)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: Duration = Duration::from_millis(2);

    #[test]
    fn empty_stats_have_no_measurements() {
        let stats = RenderStats::default();

        assert_eq!(stats.attempts(), 0);
        assert_eq!(stats.presented(), 0);
        assert_eq!(stats.skipped(), 0);
        assert_eq!(stats.reconfigured(), 0);
        assert_eq!(stats.recreated(), 0);
        assert_eq!(stats.failed(), 0);

        assert_eq!(stats.cpu_time(), Duration::ZERO);
        assert_eq!(stats.average_render_time(), None);
        assert_eq!(stats.presentation_ratio(), None);
    }

    #[test]
    fn presented_frame_is_counted() {
        let mut stats = RenderStats::default();

        stats.record(RenderOutcome::Presented, DT);

        assert_eq!(stats.attempts(), 1);
        assert_eq!(stats.presented(), 1);
        assert_eq!(stats.skipped(), 0);
    }

    #[test]
    fn skipped_frame_is_not_presented() {
        let mut stats = RenderStats::default();

        stats.record(RenderOutcome::Skipped, DT);

        assert_eq!(stats.attempts(), 1);
        assert_eq!(stats.presented(), 0);
        assert_eq!(stats.skipped(), 1);
    }

    #[test]
    fn reconfiguration_without_frame_is_counted() {
        let mut stats = RenderStats::default();

        stats.record(RenderOutcome::Reconfigured, DT);

        assert_eq!(stats.attempts(), 1);
        assert_eq!(stats.presented(), 0);
        assert_eq!(stats.reconfigured(), 1);
    }

    #[test]
    fn suboptimal_frame_counts_both_events() {
        let mut stats = RenderStats::default();

        stats.record(RenderOutcome::PresentedAndReconfigured, DT);

        assert_eq!(stats.attempts(), 1);
        assert_eq!(stats.presented(), 1);
        assert_eq!(stats.reconfigured(), 1);
    }

    #[test]
    fn recreated_surface_is_counted() {
        let mut stats = RenderStats::default();

        stats.record(RenderOutcome::SurfaceRecreated, DT);

        assert_eq!(stats.attempts(), 1);
        assert_eq!(stats.recreated(), 1);
        assert_eq!(stats.presented(), 0);
    }

    #[test]
    fn failure_is_counted() {
        let mut stats = RenderStats::default();

        stats.record_failure(DT);

        assert_eq!(stats.attempts(), 1);
        assert_eq!(stats.failed(), 1);
        assert_eq!(stats.presented(), 0);
    }

    #[test]
    fn average_render_time_is_correct() {
        let mut stats = RenderStats::default();

        stats.record(RenderOutcome::Presented, Duration::from_millis(2));

        stats.record(RenderOutcome::Skipped, Duration::from_millis(4));

        stats.record_failure(Duration::from_millis(6));

        assert_eq!(stats.cpu_time(), Duration::from_millis(12),);

        assert_eq!(stats.average_render_time(), Some(Duration::from_millis(4)),);
    }

    #[test]
    fn presentation_ratio_is_correct() {
        let mut stats = RenderStats::default();

        stats.record(RenderOutcome::Presented, DT);

        stats.record(RenderOutcome::PresentedAndReconfigured, DT);

        stats.record(RenderOutcome::Skipped, DT);
        stats.record_failure(DT);

        assert_eq!(stats.attempts(), 4);
        assert_eq!(stats.presented(), 2);
        assert_eq!(stats.presentation_ratio(), Some(0.5));
    }

    #[test]
    fn reset_clears_measurements() {
        let mut stats = RenderStats::default();

        stats.record(RenderOutcome::PresentedAndReconfigured, DT);

        stats.record(RenderOutcome::SurfaceRecreated, DT);
        stats.record(RenderOutcome::Skipped, DT);
        stats.record_failure(DT);

        stats.reset();

        assert_eq!(stats.attempts(), 0);
        assert_eq!(stats.presented(), 0);
        assert_eq!(stats.skipped(), 0);
        assert_eq!(stats.reconfigured(), 0);
        assert_eq!(stats.recreated(), 0);
        assert_eq!(stats.failed(), 0);

        assert_eq!(stats.cpu_time(), Duration::ZERO);
        assert_eq!(stats.average_render_time(), None);
        assert_eq!(stats.presentation_ratio(), None);
    }
}
