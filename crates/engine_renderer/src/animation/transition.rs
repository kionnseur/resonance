use std::{sync::Arc, time::Duration};

use super::{
    AnimationError, AnimationPlayer, PlaybackMode, Pose, blend::validate_blend_pair, blend_poses,
};

/// Work performed by a successful candidate evaluation, excluding initial attachment.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AnimationWork {
    pub samples: u64,
    pub blends: u64,
    pub compatibility_checks: u64,
    pub transitions: u64,
    pub interruptions: u64,
    pub completed_fades: u64,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum TransitionCurve {
    Linear,
    #[default]
    Smoothstep,
}

impl TransitionCurve {
    /// Map normalized progress to a blend weight without hiding invalid input.
    pub fn weight(self, progress: f64) -> Result<f32, AnimationError> {
        if !progress.is_finite() || !(0.0..=1.0).contains(&progress) {
            return Err(AnimationError::InvalidBlendWeight);
        }
        Ok(match self {
            Self::Linear => progress,
            Self::Smoothstep => progress * progress * (3.0 - 2.0 * progress),
        } as f32)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum PhasePolicy {
    #[default]
    Restart,
    /// Match the previous target's normalized phase for nonempty loop clips.
    /// Once and zero-duration clips fall back to Restart.
    MatchNormalizedPhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransitionConfig {
    pub duration: Duration,
    pub curve: TransitionCurve,
    pub phase: PhasePolicy,
    /// Permit a new transition to the same clip and playback mode.
    pub restart: bool,
}

impl Default for TransitionConfig {
    fn default() -> Self {
        Self {
            duration: Duration::from_millis(250),
            curve: TransitionCurve::Smoothstep,
            phase: PhasePolicy::Restart,
            restart: false,
        }
    }
}

#[derive(Debug, Clone)]
enum TransitionSource {
    Player(AnimationPlayer),
    Snapshot(Arc<Pose>),
}

#[derive(Debug, Clone)]
struct Fade {
    source: TransitionSource,
    elapsed: f64,
    duration: f64,
    curve: TransitionCurve,
}

/// CPU-only playback and crossfade state for one instance.
/// The cached pose is the last successfully evaluated output. Clone before
/// integrating with a fallible external consumer such as ModelInstance.
#[derive(Debug, Clone)]
pub struct AnimationTransition {
    target: AnimationPlayer,
    fade: Option<Fade>,
    pose: Arc<Pose>,
    speed: f64,
    paused: bool,
}

impl AnimationTransition {
    pub fn new(player: AnimationPlayer) -> Result<Self, AnimationError> {
        let pose = player.sample()?;
        Ok(Self {
            target: player,
            fade: None,
            pose: Arc::new(pose),
            speed: 1.0,
            paused: false,
        })
    }

    /// The logical target, including during a crossfade.
    pub fn target(&self) -> &AnimationPlayer {
        &self.target
    }

    pub fn pose(&self) -> &Pose {
        &self.pose
    }

    /// Exact output identity, not an approximate matrix comparison.
    pub(crate) fn shares_pose(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.pose, &other.pose)
    }

    pub fn is_transitioning(&self) -> bool {
        self.fade.is_some()
    }

    pub fn uses_snapshot(&self) -> bool {
        self.fade
            .as_ref()
            .is_some_and(|fade| matches!(&fade.source, TransitionSource::Snapshot(_)))
    }

    /// Source clock is unavailable for snapshots or completed transitions.
    pub fn source_player(&self) -> Option<&AnimationPlayer> {
        match &self.fade.as_ref()?.source {
            TransitionSource::Player(player) => Some(player),
            TransitionSource::Snapshot(_) => None,
        }
    }

    pub fn elapsed(&self) -> Option<f64> {
        self.fade.as_ref().map(|fade| fade.elapsed)
    }

    pub fn progress(&self) -> f64 {
        self.fade
            .as_ref()
            .map_or(1.0, |fade| (fade.elapsed / fade.duration).min(1.0))
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: f64) -> Result<(), AnimationError> {
        if !speed.is_finite() || speed < 0.0 {
            return Err(AnimationError::InvalidPlaybackSpeed);
        }
        self.speed = speed;
        Ok(())
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Change the target's individual rate without changing the fade clock.
    /// An existing source retains its own rate.
    pub fn set_target_speed(&mut self, speed: f64) -> Result<(), AnimationError> {
        self.target.set_speed(speed)
    }

    /// Begin a crossfade or perform an immediate switch. The supplied player's
    /// clock is reset according to the phase policy; its mode and rate are kept.
    /// Returns false for a redundant request unless restart is explicit.
    /// Requests are allowed while paused. A nonzero fade preserves the exact
    /// current pose, including when interrupted. No state is committed on error.
    pub fn transition_to(
        &mut self,
        target: AnimationPlayer,
        config: TransitionConfig,
    ) -> Result<bool, AnimationError> {
        self.transition_to_tracked(target, config, &mut AnimationWork::default())
    }

    pub(super) fn transition_to_tracked(
        &mut self,
        mut target: AnimationPlayer,
        config: TransitionConfig,
        work: &mut AnimationWork,
    ) -> Result<bool, AnimationError> {
        if !Arc::ptr_eq(self.pose.skeleton(), target.clip().skeleton()) {
            return Err(AnimationError::SkeletonMismatch);
        }
        if !config.restart
            && Arc::ptr_eq(self.target.clip(), target.clip())
            && self.target.mode() == target.mode()
        {
            return Ok(false);
        }
        let start = match config.phase {
            PhasePolicy::MatchNormalizedPhase
                if self.target.mode() == PlaybackMode::Loop
                    && target.mode() == PlaybackMode::Loop
                    && self.target.clip().duration() > 0.0
                    && target.clip().duration() > 0.0 =>
            {
                self.target.time() / self.target.clip().duration() * target.clip().duration()
            }
            _ => 0.0,
        };
        let target_pose = target.seek(start)?;
        work.samples += 1;
        let interrupted = self.fade.is_some();
        if config.duration.is_zero() {
            // No interpolation: only skeleton identity and target validity matter.
            self.target = target;
            self.fade = None;
            self.pose = Arc::new(target_pose);
            work.transitions += 1;
            work.interruptions += u64::from(interrupted);
            return Ok(true);
        }
        // Validate even at weight zero. Preserve the exact committed pose.
        validate_blend_pair(&self.pose, &target_pose)?;
        work.compatibility_checks += 1;
        let source = if interrupted {
            TransitionSource::Snapshot(Arc::clone(&self.pose))
        } else {
            TransitionSource::Player(self.target.clone())
        };
        self.target = target;
        self.fade = Some(Fade {
            source,
            elapsed: 0.0,
            duration: config.duration.as_secs_f64(),
            curve: config.curve,
        });
        work.transitions += 1;
        work.interruptions += u64::from(interrupted);
        Ok(true)
    }

    /// Advance the target for the entire tick. At completion only the target
    /// contributes: the obsolete source is not sampled. During an active fade
    /// both sampled poses and the blend must validate before clocks are committed.
    pub fn advance(&mut self, delta: Duration) -> Result<&Pose, AnimationError> {
        self.advance_tracked(delta, &mut AnimationWork::default())
    }

    pub(super) fn advance_tracked(
        &mut self,
        delta: Duration,
        work: &mut AnimationWork,
    ) -> Result<&Pose, AnimationError> {
        if self.paused || self.speed == 0.0 || delta.is_zero() {
            return Ok(&self.pose);
        }
        let step = delta.as_secs_f64() * self.speed;
        if !step.is_finite() {
            return Err(AnimationError::InvalidAnimationTime);
        }
        if step == 0.0 {
            return Ok(&self.pose);
        }

        let next = self.target.next_time(step)?;
        // Without a fade, the cached pose is exactly the sample of this clock.
        // This covers frozen individual clocks, finished Once and empty cycles.
        if self.fade.is_none() && next == self.target.time() {
            return Ok(&self.pose);
        }
        let mut target = self.target.clone();
        let target_pose = target.seek(next)?;
        work.samples += 1;
        let mut fade = self.fade.clone();
        let pose = if let Some(active) = &mut fade {
            active.elapsed = (active.elapsed + step).min(active.duration);
            if active.elapsed >= active.duration {
                fade = None;
                work.completed_fades += 1;
                target_pose
            } else {
                let weight = active.curve.weight(active.elapsed / active.duration)?;
                work.blends += 1;
                work.compatibility_checks += 1;
                match &mut active.source {
                    TransitionSource::Player(player) => {
                        let source_pose = player.advance_seconds(step)?;
                        work.samples += 1;
                        blend_poses(&source_pose, &target_pose, weight)?
                    }
                    TransitionSource::Snapshot(snapshot) => {
                        blend_poses(snapshot, &target_pose, weight)?
                    }
                }
            }
        } else {
            target_pose
        };
        self.target = target;
        self.fade = fade;
        self.pose = Arc::new(pose);
        Ok(&self.pose)
    }
}
