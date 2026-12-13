use std::{sync::Arc, time::Duration};

use super::{AnimationError, BlendTree1D, BlendTreeWeights, Pose, blend_poses};

/// Independent looping playback of a shared one-dimensional definition.
/// The committed parameter, weights, phase and pose always describe the
/// same evaluation. Clones share immutable data and the last validated pose.
#[derive(Debug, Clone)]
pub struct BlendTreeRuntime {
    tree: Arc<BlendTree1D>,
    parameter: f32,
    weights: BlendTreeWeights,
    phase: f64,
    speed: f64,
    paused: bool,
    pose: Arc<Pose>,
}

impl BlendTreeRuntime {
    /// Resolve and validate the initial pose at phase zero.
    pub fn new(tree: Arc<BlendTree1D>, parameter: f32) -> Result<Self, AnimationError> {
        Self::new_at_phase(tree, parameter, 0.0)
    }

    pub(super) fn new_at_phase(
        tree: Arc<BlendTree1D>,
        parameter: f32,
        phase: f64,
    ) -> Result<Self, AnimationError> {
        if !phase.is_finite() || phase < 0.0 {
            return Err(AnimationError::InvalidAnimationTime);
        }
        let phase = phase % 1.0;
        let weights = tree.resolve(parameter)?;
        let pose = sample(&tree, weights, phase)?;
        Ok(Self {
            tree,
            parameter,
            weights,
            phase,
            speed: 1.0,
            paused: false,
            pose: Arc::new(pose),
        })
    }

    pub fn tree(&self) -> &Arc<BlendTree1D> {
        &self.tree
    }

    /// Last successfully evaluated input, before clamping to the tree domain.
    pub fn parameter(&self) -> f32 {
        self.parameter
    }

    pub fn weights(&self) -> BlendTreeWeights {
        self.weights
    }

    /// Normalized loop phase in [0, 1).
    pub fn phase(&self) -> f64 {
        self.phase
    }

    /// Weighted native cycle duration, before applying the playback rate.
    pub fn effective_period(&self) -> f64 {
        period(&self.tree, self.weights)
    }

    pub fn pose(&self) -> &Pose {
        &self.pose
    }

    pub(super) fn shared_pose(&self) -> Arc<Pose> {
        Arc::clone(&self.pose)
    }

    pub(super) fn shares_pose(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.pose, &other.pose)
    }

    pub(super) fn count_sample(&self, work: &mut super::AnimationWork) {
        match self.weights {
            BlendTreeWeights::Single { .. } => work.samples += 1,
            BlendTreeWeights::Pair { .. } => {
                work.samples += 2;
                work.blends += 1;
                work.tree_blends += 1;
                work.compatibility_checks += 1;
            }
        }
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Zero freezes the phase, but positive unpaused updates can change weights.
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

    /// Explicit seek with the committed weights, including while paused.
    /// Nonnegative finite phases wrap at integer boundaries.
    pub fn seek_phase(&mut self, phase: f64) -> Result<&Pose, AnimationError> {
        if !phase.is_finite() || phase < 0.0 {
            return Err(AnimationError::InvalidAnimationTime);
        }
        self.commit(self.parameter, self.weights, phase % 1.0)
    }

    /// Evaluate the supplied parameter for this entire time step.
    /// A pause or zero delta preserves the committed state, but still rejects
    /// invalid input. No pending parameter is stored by this standalone runtime.
    pub fn advance(&mut self, delta: Duration, parameter: f32) -> Result<&Pose, AnimationError> {
        self.advance_seconds(delta.as_secs_f64(), parameter)
    }

    /// Fractional-second path for future composite transition clocks.
    pub(super) fn advance_seconds(
        &mut self,
        seconds: f64,
        parameter: f32,
    ) -> Result<&Pose, AnimationError> {
        let weights = self.tree.resolve(parameter)?;
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(AnimationError::InvalidAnimationTime);
        }
        if self.paused || seconds == 0.0 {
            return Ok(&self.pose);
        }
        let step = seconds * self.speed;
        if !step.is_finite() {
            return Err(AnimationError::InvalidAnimationTime);
        }
        let duration = period(&self.tree, weights);
        // Reduce seconds before dividing. This avoids overflow for tiny
        // periods and preserves the local phase for large whole-cycle steps.
        let fraction = (step % duration) / duration;
        let phase = (self.phase + fraction) % 1.0;
        self.commit(parameter, weights, phase)
    }

    /// The immutable definition and equal phase/weights identify the same pose.
    /// All fallible sampling and blending precede any mutation of the state.
    fn commit(
        &mut self,
        parameter: f32,
        weights: BlendTreeWeights,
        phase: f64,
    ) -> Result<&Pose, AnimationError> {
        if phase != self.phase || weights != self.weights {
            let pose = sample(&self.tree, weights, phase)?;
            self.pose = Arc::new(pose);
        }
        self.parameter = parameter;
        self.weights = weights;
        self.phase = phase;
        Ok(&self.pose)
    }
}

// Only resolved weights enter these helpers. Clip durations are positive f32
// key times promoted to f64, so the weighted period is finite and positive.
fn period(tree: &BlendTree1D, weights: BlendTreeWeights) -> f64 {
    let nodes = tree.nodes();
    match weights {
        BlendTreeWeights::Single { index } => nodes[index].clip.duration(),
        BlendTreeWeights::Pair { left, right, alpha } => {
            let alpha = f64::from(alpha);
            (1.0 - alpha) * nodes[left].clip.duration() + alpha * nodes[right].clip.duration()
        }
    }
}

fn sample(
    tree: &BlendTree1D,
    weights: BlendTreeWeights,
    phase: f64,
) -> Result<Pose, AnimationError> {
    let nodes = tree.nodes();
    let sample_node = |index: usize| {
        let clip = &nodes[index].clip;
        clip.sample(phase * clip.duration())
    };
    match weights {
        BlendTreeWeights::Single { index } => sample_node(index),
        BlendTreeWeights::Pair { left, right, alpha } => {
            let a = sample_node(left)?;
            let b = sample_node(right)?;
            blend_poses(&a, &b, alpha)
        }
    }
}
