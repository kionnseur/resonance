use std::time::Duration;

use crate::RenderOutcome;

/// Work recorded for one presented frame, or accumulated across frames.
/// Counts refer to render objects, not triangles or visible pixels.
#[derive(Debug, Default, Clone, Copy)]
pub struct VisibilityStats {
    pub candidates: u64,
    pub selected: u64,
    pub primitive_tests: u64,
    pub aggregate_tests: u64,
    pub aggregate_accepted: u64,
    pub aggregate_rejected: u64,
    pub draw_calls: u64,
    pub uniform_uploads: u64,
    pub selection_time: Duration,
}

impl VisibilityStats {
    /// Number of candidates omitted from the render list.
    pub fn culled(&self) -> u64 {
        self.candidates.saturating_sub(self.selected)
    }

    pub fn culling_ratio(&self) -> Option<f64> {
        (self.candidates != 0).then(|| self.culled() as f64 / self.candidates as f64)
    }

    fn accumulate(&mut self, frame: Self) {
        self.candidates += frame.candidates;
        self.selected += frame.selected;
        self.primitive_tests += frame.primitive_tests;
        self.aggregate_tests += frame.aggregate_tests;
        self.aggregate_accepted += frame.aggregate_accepted;
        self.aggregate_rejected += frame.aggregate_rejected;
        self.draw_calls += frame.draw_calls;
        self.uniform_uploads += frame.uniform_uploads;
        self.selection_time += frame.selection_time;
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct RenderStats {
    attempts: u64,
    presented: u64,
    skipped: u64,
    reconfigured: u64,
    recreated: u64,
    failed: u64,

    cpu_time: Duration,
    last_visibility: Option<VisibilityStats>,
    visibility_totals: VisibilityStats,
    visibility_frames: u64,
}

impl RenderStats {
    pub(crate) fn record_visibility(&mut self, frame: VisibilityStats) {
        self.last_visibility = Some(frame);
        self.visibility_totals.accumulate(frame);
        self.visibility_frames += 1;
    }

    /// Most recent presented frame since reset; skipped attempts do not replace it.
    pub fn last_visibility(&self) -> Option<VisibilityStats> {
        self.last_visibility
    }

    pub fn visibility_totals(&self) -> VisibilityStats {
        self.visibility_totals
    }

    pub fn visibility_frames(&self) -> u64 {
        self.visibility_frames
    }

    pub fn average_selection_time(&self) -> Option<Duration> {
        (self.visibility_frames != 0).then(|| {
            Duration::from_secs_f64(
                self.visibility_totals.selection_time.as_secs_f64() / self.visibility_frames as f64,
            )
        })
    }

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
