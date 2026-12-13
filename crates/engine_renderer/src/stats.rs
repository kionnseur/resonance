use std::time::Duration;

use crate::{RenderOutcome, animation::AnimationWork};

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
    /// Transformation uniform writes (individual transforms or shared camera).
    /// Excludes shared lighting and instance vertex buffer writes.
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

/// Effective submission path for a presented frame.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SubmissionPath {
    #[default]
    Empty,
    Reference,
    Instanced,
    Fallback,
}

/// CPU-side submission measurements. Bytes are write_buffer payloads,
/// not physical bus traffic or GPU execution timings.
#[derive(Debug, Default, Clone, Copy)]
pub struct SubmissionStats {
    pub path: SubmissionPath,
    pub batches: u64,
    pub draw_calls: u64,
    pub gpu_writes: u64,
    pub uploaded_bytes: u64,
    pub instance_upload_bytes: u64,
    pub buffer_allocations: u64,
    pub instance_capacity: u64,
    pub batch_build_time: Duration,
    pub upload_time: Duration,
    pub recording_time: Duration,
}

/// Additive counters for a reporting interval; capacity and path are
/// deliberately excluded because they describe a single frame.
#[derive(Debug, Default, Clone, Copy)]
pub struct SubmissionTotals {
    pub frames: u64,
    pub instanced_frames: u64,
    pub fallback_frames: u64,
    pub batches: u64,
    pub draw_calls: u64,
    pub gpu_writes: u64,
    pub uploaded_bytes: u64,
    pub instance_upload_bytes: u64,
    pub buffer_allocations: u64,
    pub batch_build_time: Duration,
    pub upload_time: Duration,
    pub recording_time: Duration,
}

impl SubmissionTotals {
    fn accumulate(&mut self, frame: SubmissionStats) {
        self.frames += 1;
        self.instanced_frames += u64::from(frame.path == SubmissionPath::Instanced);
        self.fallback_frames += u64::from(frame.path == SubmissionPath::Fallback);
        self.batches += frame.batches;
        self.draw_calls += frame.draw_calls;
        self.gpu_writes += frame.gpu_writes;
        self.uploaded_bytes += frame.uploaded_bytes;
        self.instance_upload_bytes += frame.instance_upload_bytes;
        self.buffer_allocations += frame.buffer_allocations;
        self.batch_build_time += frame.batch_build_time;
        self.upload_time += frame.upload_time;
        self.recording_time += frame.recording_time;
    }
}

/// Geometry selected for a presented frame, or accumulated over an interval.
/// Level counts include single-level primitives and forced reference geometry.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LodStats {
    pub frames: u64,
    pub levels: Vec<u64>,
    pub evaluated: u64,
    /// Changes from a previously evaluated level, excluding first selections.
    /// A jump across several levels counts once. Forced LOD 0 is not a transition.
    pub transitions: u64,
    pub reference_indices: u64,
    pub submitted_indices: u64,
    /// CPU time for resolving the render list, including geometry accounting.
    pub selection_time: Duration,
}

impl LodStats {
    pub(crate) fn record_primitive(
        &mut self,
        level: usize,
        reference_indices: u32,
        submitted_indices: u32,
    ) {
        if self.levels.len() <= level {
            self.levels.resize(level + 1, 0);
        }
        self.levels[level] += 1;
        self.reference_indices += u64::from(reference_indices);
        self.submitted_indices += u64::from(submitted_indices);
    }

    pub fn reference_triangles(&self) -> u64 {
        self.reference_indices / 3
    }

    pub fn submitted_triangles(&self) -> u64 {
        self.submitted_indices / 3
    }

    /// Signed reduction relative to LOD 0 for the same selected primitives.
    /// Negative values expose alternatives that actually increase geometry.
    pub fn reduction_ratio(&self) -> Option<f64> {
        (self.reference_indices != 0)
            .then(|| 1.0 - self.submitted_indices as f64 / self.reference_indices as f64)
    }

    fn accumulate(&mut self, frame: &Self) {
        self.frames += frame.frames;
        if self.levels.len() < frame.levels.len() {
            self.levels.resize(frame.levels.len(), 0);
        }
        for (total, count) in self.levels.iter_mut().zip(&frame.levels) {
            *total += count;
        }
        self.evaluated += frame.evaluated;
        self.transitions += frame.transitions;
        self.reference_indices += frame.reference_indices;
        self.submitted_indices += frame.submitted_indices;
        self.selection_time += frame.selection_time;
    }
}

/// Measurements for one presented frame, independent of the main pass.
#[derive(Debug, Default, Clone)]
pub struct ShadowStats {
    pub enabled: bool,
    pub resolution: u32,
    pub visibility: VisibilityStats,
    pub lod: LodStats,
    pub submission: SubmissionStats,
    pub camera_time: Duration,
    pub debug_draws: u64,
    pub debug_time: Duration,
}

/// Additive measurements for active shadow frames only.
#[derive(Debug, Default, Clone)]
pub struct ShadowTotals {
    pub active_frames: u64,
    pub visibility: VisibilityStats,
    pub lod: LodStats,
    pub submission: SubmissionTotals,
    pub camera_time: Duration,
    pub debug_draws: u64,
    pub debug_time: Duration,
}

/// Skinning measurements for presented frames. Palette payloads are already
/// included in main submission totals; these counters are a breakdown, not extra work.
#[derive(Debug, Default, Clone, Copy)]
pub struct SkinningStats {
    pub frames: u64,
    pub shadow_frames: u64,
    pub candidates: u64,
    pub bounded: u64,
    pub main_draws: u64,
    pub shadow_draws: u64,
    pub main_triangles: u64,
    pub shadow_triangles: u64,
    pub palette_writes: u64,
    pub palette_bytes: u64,
    pub palette_upload_time: Duration,
}

impl SkinningStats {
    fn accumulate(&mut self, frame: Self) {
        self.frames += frame.frames;
        self.shadow_frames += frame.shadow_frames;
        self.candidates += frame.candidates;
        self.bounded += frame.bounded;
        self.main_draws += frame.main_draws;
        self.shadow_draws += frame.shadow_draws;
        self.main_triangles += frame.main_triangles;
        self.shadow_triangles += frame.shadow_triangles;
        self.palette_writes += frame.palette_writes;
        self.palette_bytes += frame.palette_bytes;
        self.palette_upload_time += frame.palette_upload_time;
    }
}

/// Successful CPU bounds updates since reset, independently of presentation.
#[derive(Debug, Default, Clone, Copy)]
pub struct SkinningBoundsStats {
    pub model_rebuilds: u64,
    pub world_rebuilds: u64,
    pub joint_boxes: u64,
    pub cpu_time: Duration,
}

impl SkinningBoundsStats {
    pub(crate) fn accumulate(&mut self, work: Self) {
        self.model_rebuilds += work.model_rebuilds;
        self.world_rebuilds += work.world_rebuilds;
        self.joint_boxes += work.joint_boxes;
        self.cpu_time += work.cpu_time;
    }
}

/// Live counts at the time of inspection, independent of the report interval.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AnimationActivity {
    pub controllers: u64,
    pub crossfades: u64,
    pub snapshots: u64,
    /// Explicit pause or zero global speed (may still accept a state entry).
    pub frozen: u64,
}

/// Fixed-update work since reset. Work counts include only committed updates;
/// CPU time includes failed attempts. Attachment and legacy players are excluded.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AnimationStats {
    pub attempts: u64,
    pub committed: u64,
    pub rejected: u64,
    pub pose_applications: u64,
    pub pose_reuses: u64,
    pub samples: u64,
    /// Calls to the blend function, including rounded endpoint weights.
    pub blends: u64,
    /// Blends inside a tree, included in blends.
    pub tree_blends: u64,
    /// Tree advances that reuse the exact cached pose (including during fades).
    pub tree_cache_hits: u64,
    pub compatibility_checks: u64,
    pub transitions: u64,
    pub interruptions: u64,
    pub completed_fades: u64,
    pub cpu_time: Duration,
}

impl AnimationStats {
    fn record(&mut self, result: Option<(AnimationWork, bool)>, elapsed: Duration) {
        self.attempts += 1;
        self.cpu_time += elapsed;
        if let Some((work, changed)) = result {
            self.committed += 1;
            self.pose_applications += u64::from(changed);
            self.pose_reuses += u64::from(!changed);
            self.samples += work.samples;
            self.blends += work.blends;
            self.tree_blends += work.tree_blends;
            self.tree_cache_hits += work.tree_cache_hits;
            self.compatibility_checks += work.compatibility_checks;
            self.transitions += work.transitions;
            self.interruptions += work.interruptions;
            self.completed_fades += work.completed_fades;
        } else {
            self.rejected += 1;
        }
    }
}

#[derive(Debug, Default, Clone)]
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
    last_submission: Option<SubmissionStats>,
    submission_totals: SubmissionTotals,
    last_lod: Option<LodStats>,
    lod_totals: LodStats,
    last_shadow: Option<ShadowStats>,
    shadow_totals: ShadowTotals,
    last_skinning: Option<SkinningStats>,
    skinning_totals: SkinningStats,
    skinning_bounds: SkinningBoundsStats,
    animation: AnimationStats,
}

impl RenderStats {
    pub fn animation(&self) -> AnimationStats {
        self.animation
    }

    pub(crate) fn record_animation(
        &mut self,
        result: Option<(AnimationWork, bool)>,
        elapsed: Duration,
    ) {
        self.animation.record(result, elapsed);
    }

    pub(crate) fn record_skinning(&mut self, mut frame: SkinningStats) {
        frame.frames = 1;
        self.skinning_totals.accumulate(frame);
        self.last_skinning = Some(frame);
    }

    pub fn last_skinning(&self) -> Option<SkinningStats> {
        self.last_skinning
    }

    pub fn skinning_totals(&self) -> SkinningStats {
        self.skinning_totals
    }

    pub fn skinning_bounds(&self) -> SkinningBoundsStats {
        self.skinning_bounds
    }

    pub(crate) fn record_skinning_bounds(&mut self, work: SkinningBoundsStats) {
        self.skinning_bounds.accumulate(work);
    }

    pub(crate) fn record_shadow(&mut self, mut frame: ShadowStats) {
        if frame.enabled {
            frame.lod.frames = 1;
            let totals = &mut self.shadow_totals;
            totals.active_frames += 1;
            totals.visibility.accumulate(frame.visibility);
            totals.lod.accumulate(&frame.lod);
            totals.submission.accumulate(frame.submission);
            totals.camera_time += frame.camera_time;
            totals.debug_draws += frame.debug_draws;
            totals.debug_time += frame.debug_time;
        }
        self.last_shadow = Some(frame);
    }

    pub fn last_shadow(&self) -> Option<&ShadowStats> {
        self.last_shadow.as_ref()
    }

    pub fn shadow_totals(&self) -> &ShadowTotals {
        &self.shadow_totals
    }

    pub(crate) fn record_lod(&mut self, mut frame: LodStats) {
        frame.frames = 1;
        self.lod_totals.accumulate(&frame);
        self.last_lod = Some(frame);
    }

    pub fn last_lod(&self) -> Option<&LodStats> {
        self.last_lod.as_ref()
    }

    pub fn lod_totals(&self) -> &LodStats {
        &self.lod_totals
    }

    pub(crate) fn record_submission(&mut self, frame: SubmissionStats) {
        self.last_submission = Some(frame);
        self.submission_totals.accumulate(frame);
    }

    pub fn last_submission(&self) -> Option<SubmissionStats> {
        self.last_submission
    }

    pub fn submission_totals(&self) -> SubmissionTotals {
        self.submission_totals
    }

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
    fn animation_interval_records_commits_rejections_and_reuses_independently() {
        let mut stats = RenderStats::default();
        stats.record_animation(
            Some((
                AnimationWork {
                    samples: 3,
                    blends: 1,
                    tree_blends: 1,
                    tree_cache_hits: 2,
                    compatibility_checks: 2,
                    transitions: 1,
                    ..Default::default()
                },
                true,
            )),
            DT,
        );
        stats.record_animation(Some((AnimationWork::default(), false)), DT);
        stats.record_animation(None, DT);
        stats.record(RenderOutcome::Skipped, DT);
        let animation = stats.animation();
        assert_eq!(animation.attempts, 3);
        assert_eq!(animation.committed, 2);
        assert_eq!(animation.rejected, 1);
        assert_eq!(animation.pose_applications, 1);
        assert_eq!(animation.pose_reuses, 1);
        assert_eq!(animation.samples, 3);
        assert_eq!(animation.blends, 1);
        assert_eq!(animation.tree_blends, 1);
        assert_eq!(animation.tree_cache_hits, 2);
        assert_eq!(animation.compatibility_checks, 2);
        assert_eq!(animation.transitions, 1);
        assert_eq!(animation.cpu_time, DT * 3);
        assert_eq!(stats.attempts(), 1);
        stats.reset();
        assert_eq!(stats.animation(), AnimationStats::default());
    }

    #[test]
    fn skinning_frame_and_update_stats_are_independent() {
        let mut stats = RenderStats::default();
        stats.record_skinning_bounds(SkinningBoundsStats {
            model_rebuilds: 2,
            world_rebuilds: 2,
            joint_boxes: 4,
            cpu_time: DT,
        });
        stats.record(RenderOutcome::Skipped, DT);
        assert!(stats.last_skinning().is_none());
        assert_eq!(stats.skinning_bounds().model_rebuilds, 2);
        stats.record_skinning(SkinningStats {
            candidates: 3,
            bounded: 2,
            main_draws: 1,
            shadow_draws: 2,
            shadow_frames: 1,
            palette_writes: 1,
            palette_bytes: 128,
            ..Default::default()
        });
        stats.record(RenderOutcome::Presented, DT);
        stats.record(RenderOutcome::Skipped, DT);
        assert_eq!(stats.last_skinning().unwrap().palette_bytes, 128);
        stats.record_skinning(SkinningStats::default());
        stats.record(RenderOutcome::Presented, DT);
        assert_eq!(stats.last_skinning().unwrap().candidates, 0);
        assert_eq!(stats.skinning_totals().frames, 2);
        assert_eq!(stats.skinning_totals().shadow_frames, 1);
        assert_eq!(stats.skinning_totals().main_draws, 1);
        assert_eq!(stats.skinning_totals().shadow_draws, 2);
        assert_eq!(stats.skinning_totals().palette_bytes, 128);
        assert_eq!(stats.submission_totals().uploaded_bytes, 0);
        stats.reset();
        assert_eq!(stats.skinning_bounds().joint_boxes, 0);
        assert_eq!(stats.skinning_totals().frames, 0);
        assert!(stats.last_skinning().is_none());
    }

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
