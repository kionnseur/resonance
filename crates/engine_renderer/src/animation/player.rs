use std::{sync::Arc, time::Duration};

use super::{AnimationClip, AnimationError, Pose};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackMode {
    Once,
    Loop,
}

/// Client-owned clock. Cloning copies the clock, not the shared clip data.
/// Advance explicitly from a client update, never from a render pass.
#[derive(Debug, Clone)]
pub struct AnimationPlayer {
    clip: Arc<AnimationClip>,
    time: f64,
    speed: f64,
    mode: PlaybackMode,
}

impl AnimationPlayer {
    pub fn new(clip: Arc<AnimationClip>, mode: PlaybackMode) -> Self {
        Self {
            clip,
            time: 0.0,
            speed: 1.0,
            mode,
        }
    }

    pub fn clip(&self) -> &Arc<AnimationClip> {
        &self.clip
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn mode(&self) -> PlaybackMode {
        self.mode
    }

    pub fn is_finished(&self) -> bool {
        self.mode == PlaybackMode::Once && self.time >= self.clip.duration()
    }

    /// Zero pauses advancement; reverse playback is not supported yet.
    pub fn set_speed(&mut self, speed: f64) -> Result<(), AnimationError> {
        if !speed.is_finite() || speed < 0.0 {
            return Err(AnimationError::InvalidPlaybackSpeed);
        }
        self.speed = speed;
        Ok(())
    }

    pub fn sample(&self) -> Result<Pose, AnimationError> {
        self.clip.sample(self.time)
    }

    /// Seek using the playback mode; exact loop boundaries wrap to zero.
    /// The clock is committed only after successful pose validation.
    pub fn seek(&mut self, seconds: f64) -> Result<Pose, AnimationError> {
        let time = self.resolve_time(seconds, self.mode)?;
        self.commit_time(time)
    }

    /// Changing mode also resolves the current time and samples atomically.
    pub fn set_mode(&mut self, mode: PlaybackMode) -> Result<Pose, AnimationError> {
        let time = self.resolve_time(self.time, mode)?;
        let pose = self.commit_time(time)?;
        self.mode = mode;
        Ok(pose)
    }

    /// Advance by elapsed time, preserving the previous clock on failure.
    pub fn advance(&mut self, delta: Duration) -> Result<Pose, AnimationError> {
        self.advance_seconds(delta.as_secs_f64())
    }

    /// Internal fractional-second path for transition clocks.
    pub(super) fn advance_seconds(&mut self, seconds: f64) -> Result<Pose, AnimationError> {
        let time = self.next_time(seconds)?;
        self.commit_time(time)
    }

    /// Resolve without sampling; retain all clock overflow checks.
    pub(super) fn next_time(&self, seconds: f64) -> Result<f64, AnimationError> {
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(AnimationError::InvalidAnimationTime);
        }
        let step = seconds * self.speed;
        if !step.is_finite() {
            return Err(AnimationError::InvalidAnimationTime);
        }
        let duration = self.clip.duration();
        // Reduce a large loop delta before adding to preserve the local phase.
        let next = if self.mode == PlaybackMode::Loop && duration > 0.0 {
            self.time + step % duration
        } else {
            self.time + step
        };
        self.resolve_time(next, self.mode)
    }

    fn resolve_time(&self, time: f64, mode: PlaybackMode) -> Result<f64, AnimationError> {
        if !time.is_finite() || time < 0.0 {
            return Err(AnimationError::InvalidAnimationTime);
        }
        let duration = self.clip.duration();
        if duration == 0.0 {
            return Ok(0.0);
        }
        Ok(match mode {
            PlaybackMode::Once => time.min(duration),
            PlaybackMode::Loop => time % duration,
        })
    }

    fn commit_time(&mut self, time: f64) -> Result<Pose, AnimationError> {
        let pose = self.clip.sample(time)?;
        self.time = time;
        Ok(pose)
    }
}
