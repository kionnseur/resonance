use std::{sync::Arc, time::Duration};

use super::{
    AnimationClip, AnimationError, AnimationPlayer, BlendTree1D, BlendTreeRuntime,
    ParameterDefinition, ParameterId, ParameterValue, PlaybackMode, Pose, Skeleton,
};

/// Shared authored source. A tree is driven by a typed machine parameter.
#[derive(Debug, Clone)]
pub enum AnimationSource {
    Clip(Arc<AnimationClip>),
    BlendTree1D {
        tree: Arc<BlendTree1D>,
        parameter: ParameterId,
    },
}

impl AnimationSource {
    pub fn skeleton(&self) -> &Arc<Skeleton> {
        match self {
            Self::Clip(clip) => clip.skeleton(),
            Self::BlendTree1D { tree, .. } => tree.skeleton(),
        }
    }

    pub fn clip(&self) -> Option<&Arc<AnimationClip>> {
        match self {
            Self::Clip(clip) => Some(clip),
            Self::BlendTree1D { .. } => None,
        }
    }

    pub(super) fn validate(
        &self,
        mode: PlaybackMode,
        parameters: &[ParameterDefinition],
    ) -> Result<(), AnimationError> {
        if let Self::BlendTree1D { parameter, .. } = self {
            if mode != PlaybackMode::Loop {
                return Err(AnimationError::BlendTreeRequiresLoop);
            }
            let definition =
                parameters
                    .get(parameter.0)
                    .ok_or(AnimationError::UnknownParameter {
                        parameter: parameter.0,
                    })?;
            if !matches!(definition.default, ParameterValue::Float(_)) {
                return Err(AnimationError::ParameterTypeMismatch {
                    parameter: parameter.0,
                });
            }
        }
        Ok(())
    }

    /// Instantiate an independent runtime from current parameter values.
    pub fn instantiate(
        &self,
        mode: PlaybackMode,
        speed: f64,
        values: &[ParameterValue],
    ) -> Result<AnimationSourceRuntime, AnimationError> {
        match self {
            Self::Clip(clip) => {
                let mut player = AnimationPlayer::new(Arc::clone(clip), mode);
                player.set_speed(speed)?;
                player.sample()?;
                Ok(AnimationSourceRuntime::Clip(player))
            }
            Self::BlendTree1D { tree, parameter } => {
                if mode != PlaybackMode::Loop {
                    return Err(AnimationError::BlendTreeRequiresLoop);
                }
                let mut runtime =
                    BlendTreeRuntime::new(Arc::clone(tree), float_value(values, *parameter)?)?;
                runtime.set_speed(speed)?;
                Ok(AnimationSourceRuntime::BlendTree1D {
                    runtime,
                    parameter: *parameter,
                })
            }
        }
    }
}

pub(super) fn float_value(
    values: &[ParameterValue],
    id: ParameterId,
) -> Result<f32, AnimationError> {
    let value = values
        .get(id.0)
        .copied()
        .ok_or(AnimationError::UnknownParameter { parameter: id.0 })?;
    value.validate(id)?;
    match value {
        ParameterValue::Float(value) => Ok(value),
        _ => Err(AnimationError::ParameterTypeMismatch { parameter: id.0 }),
    }
}

/// Independent playback of an authored source.
#[derive(Debug, Clone)]
pub enum AnimationSourceRuntime {
    Clip(AnimationPlayer),
    BlendTree1D {
        runtime: BlendTreeRuntime,
        parameter: ParameterId,
    },
}

impl AnimationSourceRuntime {
    pub fn player(&self) -> Option<&AnimationPlayer> {
        match self {
            Self::Clip(player) => Some(player),
            Self::BlendTree1D { .. } => None,
        }
    }

    pub fn tree_runtime(&self) -> Option<&BlendTreeRuntime> {
        match self {
            Self::Clip(_) => None,
            Self::BlendTree1D { runtime, .. } => Some(runtime),
        }
    }

    pub fn speed(&self) -> f64 {
        match self {
            Self::Clip(player) => player.speed(),
            Self::BlendTree1D { runtime, .. } => runtime.speed(),
        }
    }

    pub fn set_speed(&mut self, speed: f64) -> Result<(), AnimationError> {
        match self {
            Self::Clip(player) => player.set_speed(speed),
            Self::BlendTree1D { runtime, .. } => runtime.set_speed(speed),
        }
    }

    pub fn normalized_phase(&self) -> Option<f64> {
        match self {
            Self::Clip(player)
                if player.mode() == PlaybackMode::Loop && player.clip().duration() > 0.0 =>
            {
                Some(player.time() / player.clip().duration())
            }
            Self::Clip(_) => None,
            Self::BlendTree1D { runtime, .. } => Some(runtime.phase()),
        }
    }

    pub(super) fn skeleton(&self) -> &Arc<Skeleton> {
        match self {
            Self::Clip(player) => player.clip().skeleton(),
            Self::BlendTree1D { runtime, .. } => runtime.tree().skeleton(),
        }
    }

    pub(super) fn seek_entry(&mut self, phase: f64) -> Result<Arc<Pose>, AnimationError> {
        match self {
            Self::Clip(player) => Ok(Arc::new(player.seek(phase * player.clip().duration())?)),
            Self::BlendTree1D { runtime, .. } => {
                runtime.seek_phase(phase)?;
                Ok(runtime.shared_pose())
            }
        }
    }

    pub(super) fn advance_transition(
        &mut self,
        seconds: f64,
        values: Option<&[ParameterValue]>,
        force_sample: bool,
        work: &mut super::AnimationWork,
    ) -> Result<Option<Arc<Pose>>, AnimationError> {
        match self {
            Self::Clip(player) => {
                let next = player.next_time(seconds)?;
                if !force_sample && next == player.time() {
                    return Ok(None);
                }
                let pose = player.seek(next)?;
                work.samples += 1;
                Ok(Some(Arc::new(pose)))
            }
            Self::BlendTree1D { runtime, parameter } => {
                let value = match values {
                    Some(values) => float_value(values, *parameter)?,
                    None => runtime.parameter(),
                };
                let previous = runtime.clone();
                runtime.advance_seconds(seconds, value)?;
                if !runtime.shares_pose(&previous) {
                    runtime.count_sample(work);
                } else {
                    work.tree_cache_hits += 1;
                    if !force_sample {
                        return Ok(None);
                    }
                }
                Ok(Some(runtime.shared_pose()))
            }
        }
    }

    pub fn is_finished(&self) -> bool {
        match self {
            Self::Clip(player) => player.is_finished(),
            Self::BlendTree1D { .. } => false,
        }
    }

    pub(super) fn sample_shared(&self) -> Result<Arc<Pose>, AnimationError> {
        match self {
            Self::Clip(player) => Ok(Arc::new(player.sample()?)),
            Self::BlendTree1D { runtime, .. } => Ok(runtime.shared_pose()),
        }
    }

    pub fn sample(&self) -> Result<Pose, AnimationError> {
        match self {
            Self::Clip(player) => player.sample(),
            Self::BlendTree1D { runtime, .. } => Ok(runtime.pose().clone()),
        }
    }

    pub fn advance(
        &mut self,
        delta: Duration,
        values: &[ParameterValue],
    ) -> Result<Pose, AnimationError> {
        match self {
            Self::Clip(player) => player.advance(delta),
            Self::BlendTree1D { runtime, parameter } => Ok(runtime
                .advance(delta, float_value(values, *parameter)?)?
                .clone()),
        }
    }
}
