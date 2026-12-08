use std::{collections::HashSet, sync::Arc};

use super::{AnimationError, AnimationTrack, LocalPose, Pose, Skeleton};

/// Immutable animation shared by independently timed players.
#[derive(Debug)]
pub struct AnimationClip {
    skeleton: Arc<Skeleton>,
    name: Option<String>,
    tracks: Vec<AnimationTrack>,
    duration: f64,
}

impl AnimationClip {
    pub fn new(
        skeleton: Arc<Skeleton>,
        name: Option<String>,
        tracks: Vec<AnimationTrack>,
    ) -> Result<Self, AnimationError> {
        if tracks.is_empty() {
            return Err(AnimationError::EmptyClip);
        }
        let mut targets = HashSet::with_capacity(tracks.len());
        let mut duration = 0.0_f64;
        for track in &tracks {
            let node = track.node();
            let target = skeleton
                .nodes()
                .get(node)
                .ok_or(AnimationError::UnknownNode { node })?;
            if !matches!(target.local, LocalPose::Trs { .. }) {
                return Err(AnimationError::MatrixTrackTarget { node });
            }
            let property = track.property();
            if !targets.insert((node, property)) {
                return Err(AnimationError::DuplicateTrack { node, property });
            }
            duration = duration.max(track.end_time());
        }
        Ok(Self {
            skeleton,
            name,
            tracks,
            duration,
        })
    }

    pub fn skeleton(&self) -> &Arc<Skeleton> {
        &self.skeleton
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn tracks(&self) -> &[AnimationTrack] {
        &self.tracks
    }

    /// Timeline starts at zero; duration is the largest final key time.
    pub fn duration(&self) -> f64 {
        self.duration
    }

    /// Sample against the default pose, not the previously sampled pose.
    /// A finite nonnegative time beyond the duration holds all final keys.
    pub fn sample(&self, time: f64) -> Result<Pose, AnimationError> {
        if !time.is_finite() || time < 0.0 {
            return Err(AnimationError::InvalidAnimationTime);
        }
        let mut locals: Vec<_> = self
            .skeleton
            .nodes()
            .iter()
            .map(|node| node.local)
            .collect();
        for track in &self.tracks {
            track.apply(time, &mut locals[track.node()])?;
        }
        // Propagate and validate once, after all properties have been sampled.
        Pose::from_locals(Arc::clone(&self.skeleton), locals)
    }
}
