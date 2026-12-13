use std::{sync::Arc, time::Duration};

use super::{
    AnimationError, AnimationTransition, AnimationWork, Condition, ParameterId, ParameterValue,
    PhasePolicy, Pose, StateId, StateMachine,
};

/// Input batch for one instance update. All writes are evaluated on a candidate
/// controller before its single advance. Repeated parameter IDs use the last
/// value, provided every write is valid. Omitted values retain their settings.
#[derive(Debug, Clone, Copy, Default)]
pub struct ControllerInputs<'a> {
    pub parameters: &'a [(ParameterId, ParameterValue)],
    pub speed: Option<f64>,
    pub paused: Option<bool>,
    /// Rate of the target at the start of this tick. A state entry still uses
    /// its authored rate, just as with AnimationController::set_target_speed.
    pub target_speed: Option<f64>,
    /// Override this state's target rate after edge selection, before advancing.
    /// Unlike target_speed this also applies on the tick of state entry.
    /// Does not modify a source player or the transition clock.
    pub state_speed: Option<(StateId, f64)>,
}

impl ControllerInputs<'_> {
    pub(crate) fn apply(self, controller: &mut AnimationController) -> Result<(), AnimationError> {
        for &(id, value) in self.parameters {
            controller.set_parameter(id, value)?;
        }
        if let Some(speed) = self.speed {
            controller.set_speed(speed)?;
        }
        if let Some(paused) = self.paused {
            controller.set_paused(paused);
        }
        if let Some(speed) = self.target_speed {
            controller.set_target_speed(speed)?;
        }
        Ok(())
    }
}

/// Independent runtime state for a shared animation graph. No GPU resources.
/// Clone before passing the candidate pose to a fallible external consumer.
#[derive(Debug, Clone)]
pub struct AnimationController {
    machine: Arc<StateMachine>,
    parameters: Vec<ParameterValue>,
    state: StateId,
    animation: AnimationTransition,
    active_priority: Option<i32>,
}

impl AnimationController {
    pub fn new(machine: Arc<StateMachine>) -> Result<Self, AnimationError> {
        let state = machine.initial();
        let parameters: Vec<_> = machine
            .parameters()
            .iter()
            .map(|parameter| parameter.default)
            .collect();
        let animation = AnimationTransition::from_source(
            machine.states()[state.0].instantiate_entry(&parameters, 0.0)?,
        )?;
        Ok(Self {
            machine,
            parameters,
            state,
            animation,
            active_priority: None,
        })
    }

    pub fn machine(&self) -> &Arc<StateMachine> {
        &self.machine
    }

    /// Logical destination, including while its crossfade is active.
    pub fn state(&self) -> StateId {
        self.state
    }

    pub fn animation(&self) -> &AnimationTransition {
        &self.animation
    }

    pub fn pose(&self) -> &Pose {
        self.animation.pose()
    }

    pub fn active_priority(&self) -> Option<i32> {
        self.active_priority
    }

    pub fn parameter(&self, id: ParameterId) -> Result<ParameterValue, AnimationError> {
        self.parameters
            .get(id.0)
            .copied()
            .ok_or(AnimationError::UnknownParameter { parameter: id.0 })
    }

    /// Explicit input writes are validated independently of evaluation.
    /// A failed advance preserves the values supplied before that call.
    pub fn set_parameter(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), AnimationError> {
        let previous = self.parameter(id)?;
        if !previous.same_kind(value) {
            return Err(AnimationError::ParameterTypeMismatch { parameter: id.0 });
        }
        value.validate(id)?;
        self.parameters[id.0] = value;
        Ok(())
    }

    pub fn set_trigger(&mut self, id: ParameterId) -> Result<(), AnimationError> {
        self.set_parameter(id, ParameterValue::Trigger(true))
    }

    pub fn reset_trigger(&mut self, id: ParameterId) -> Result<(), AnimationError> {
        self.set_parameter(id, ParameterValue::Trigger(false))
    }

    pub fn set_speed(&mut self, speed: f64) -> Result<(), AnimationError> {
        self.animation.set_speed(speed)
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.animation.set_paused(paused);
    }

    /// Override the current target's rate. A new state uses its authored rate.
    pub fn set_target_speed(&mut self, speed: f64) -> Result<(), AnimationError> {
        self.animation.set_target_speed(speed)
    }

    /// Evaluate conditions once, before advancing clocks. Clip completion is
    /// observable on the next call. Even while paused, a request may change the
    /// logical state (or switch immediately with a zero-duration transition).
    /// At most one edge is selected; failure never falls back to another edge.
    /// All runtime state, including trigger consumption, commits together.
    pub fn advance(&mut self, delta: Duration) -> Result<&Pose, AnimationError> {
        self.advance_with_state_speed(delta, None)
    }

    pub(crate) fn advance_with_state_speed(
        &mut self,
        delta: Duration,
        state_speed: Option<(StateId, f64)>,
    ) -> Result<&Pose, AnimationError> {
        let mut candidate = self.clone();
        candidate.advance_candidate(delta, state_speed)?;
        *self = candidate;
        Ok(self.pose())
    }

    /// Only call on a disposable candidate; failure may mutate that candidate.
    /// The external consumer owns the final transaction boundary.
    pub(crate) fn advance_candidate(
        &mut self,
        delta: Duration,
        state_speed: Option<(StateId, f64)>,
    ) -> Result<AnimationWork, AnimationError> {
        if let Some((state, speed)) = state_speed {
            if self.machine.states().get(state.0).is_none() {
                return Err(AnimationError::UnknownAnimationState { state: state.0 });
            }
            if !speed.is_finite() || speed < 0.0 {
                return Err(AnimationError::InvalidPlaybackSpeed);
            }
        }
        let mut work = AnimationWork::default();
        if let Some(index) = self.machine.select(
            self.state,
            &self.parameters,
            self.animation.target().is_finished(),
            self.active_priority,
        ) {
            let edge = &self.machine.transitions()[index];
            let phase = if edge.config.phase == PhasePolicy::MatchNormalizedPhase {
                self.animation.target().normalized_phase().unwrap_or(0.0)
            } else {
                0.0
            };
            let target =
                self.machine.states()[edge.to.0].instantiate_entry(&self.parameters, phase)?;
            // Count the initial tree evaluation performed by instantiate_entry.
            if let Some(runtime) = target.tree_runtime() {
                runtime.count_sample(&mut work);
            }
            let mut config = edge.config;
            // Different logical states may intentionally share a clip/mode.
            // Every validated edge is an explicit state entry, so it must not
            // be ignored by the lower-level redundant-player check.
            config.restart = true;
            self.animation
                .transition_to_tracked(target, config, &mut work)?;
            self.state = edge.to;
            self.active_priority = self.animation.is_transitioning().then_some(edge.priority);
            for condition in &edge.conditions {
                if let Condition::Trigger(id) = *condition {
                    self.parameters[id.0] = ParameterValue::Trigger(false);
                }
            }
        }
        if let Some((state, speed)) = state_speed
            && state == self.state
        {
            self.animation.set_target_speed(speed)?;
        }
        self.animation
            .advance_tracked(delta, Some(&self.parameters), &mut work)?;
        if !self.animation.is_transitioning() {
            self.active_priority = None;
        }
        Ok(work)
    }
}
