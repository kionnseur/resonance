use std::{collections::HashSet, sync::Arc};

use super::{
    AnimationError, AnimationPlayer, AnimationSource, AnimationSourceRuntime, BlendTreeRuntime,
    PlaybackMode, TransitionConfig,
};

/// Index into the state list of a particular machine definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StateId(pub usize);

/// Index into the parameter list of a particular machine definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParameterId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParameterValue {
    Bool(bool),
    Float(f32),
    Trigger(bool),
}

impl ParameterValue {
    pub(super) fn validate(self, parameter: ParameterId) -> Result<(), AnimationError> {
        if matches!(self, Self::Float(value) if !value.is_finite()) {
            return Err(AnimationError::InvalidParameterValue {
                parameter: parameter.0,
            });
        }
        Ok(())
    }

    pub(super) fn same_kind(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

#[derive(Debug, Clone)]
pub struct ParameterDefinition {
    pub name: String,
    pub default: ParameterValue,
}

#[derive(Debug, Clone)]
pub struct AnimationState {
    pub name: String,
    pub source: AnimationSource,
    pub mode: PlaybackMode,
    /// Individual playback rate applied on entry, independent of fade speed.
    pub speed: f64,
}

impl AnimationState {
    /// Instantiate the authored source using the caller's current parameters.
    pub fn instantiate(
        &self,
        values: &[ParameterValue],
    ) -> Result<AnimationSourceRuntime, AnimationError> {
        self.source.instantiate(self.mode, self.speed, values)
    }

    // Clip entry is sampled by the transition at the selected phase, not twice.
    pub(super) fn instantiate_entry(
        &self,
        values: &[ParameterValue],
        phase: f64,
    ) -> Result<AnimationSourceRuntime, AnimationError> {
        match &self.source {
            AnimationSource::Clip(clip) => {
                let mut player = AnimationPlayer::new(Arc::clone(clip), self.mode);
                player.set_speed(self.speed)?;
                Ok(AnimationSourceRuntime::Clip(player))
            }
            AnimationSource::BlendTree1D { tree, parameter } => {
                let mut runtime = BlendTreeRuntime::new_at_phase(
                    Arc::clone(tree),
                    super::source::float_value(values, *parameter)?,
                    phase,
                )?;
                runtime.set_speed(self.speed)?;
                Ok(AnimationSourceRuntime::BlendTree1D {
                    runtime,
                    parameter: *parameter,
                })
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatComparison {
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl FloatComparison {
    fn evaluate(self, value: f32, threshold: f32) -> bool {
        match self {
            Self::Less => value < threshold,
            Self::LessEqual => value <= threshold,
            Self::Greater => value > threshold,
            Self::GreaterEqual => value >= threshold,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Condition {
    BoolEquals {
        parameter: ParameterId,
        value: bool,
    },
    FloatCompare {
        parameter: ParameterId,
        comparison: FloatComparison,
        threshold: f32,
    },
    Trigger(ParameterId),
    /// True only when the logical target is a finished Once player.
    ClipFinished,
}

impl Condition {
    fn validate(self, parameters: &[ParameterDefinition]) -> Result<(), AnimationError> {
        let (id, expected) = match self {
            Self::BoolEquals { parameter, .. } => (parameter, ParameterValue::Bool(false)),
            Self::FloatCompare {
                parameter,
                threshold,
                ..
            } => {
                let expected = ParameterValue::Float(threshold);
                expected.validate(parameter)?;
                (parameter, expected)
            }
            Self::Trigger(parameter) => (parameter, ParameterValue::Trigger(false)),
            Self::ClipFinished => return Ok(()),
        };
        let definition = parameters
            .get(id.0)
            .ok_or(AnimationError::UnknownParameter { parameter: id.0 })?;
        if !definition.default.same_kind(expected) {
            return Err(AnimationError::ParameterTypeMismatch { parameter: id.0 });
        }
        Ok(())
    }

    pub(super) fn evaluate(self, values: &[ParameterValue], finished: bool) -> bool {
        // Graph validation and typed setters guarantee every parameter index and kind.
        match self {
            Self::BoolEquals { parameter, value } => {
                values[parameter.0] == ParameterValue::Bool(value)
            }
            Self::FloatCompare {
                parameter,
                comparison,
                threshold,
            } => match values[parameter.0] {
                ParameterValue::Float(value) => comparison.evaluate(value, threshold),
                _ => unreachable!("Validated float condition"),
            },
            Self::Trigger(parameter) => values[parameter.0] == ParameterValue::Trigger(true),
            Self::ClipFinished => finished,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StateTransition {
    pub from: StateId,
    pub to: StateId,
    /// Larger values win. Equal values retain declaration order.
    pub priority: i32,
    pub config: TransitionConfig,
    /// All conditions must hold. An empty list is unconditional.
    pub conditions: Vec<Condition>,
}

/// Immutable, validated graph. Share with Arc; runtime parameters are not stored here.
#[derive(Debug)]
pub struct StateMachine {
    states: Vec<AnimationState>,
    parameters: Vec<ParameterDefinition>,
    transitions: Vec<StateTransition>,
    initial: StateId,
}

impl StateMachine {
    pub fn new(
        states: Vec<AnimationState>,
        parameters: Vec<ParameterDefinition>,
        transitions: Vec<StateTransition>,
        initial: StateId,
    ) -> Result<Self, AnimationError> {
        let first = states.first().ok_or(AnimationError::EmptyStateMachine)?;
        if initial.0 >= states.len() {
            return Err(AnimationError::UnknownAnimationState { state: initial.0 });
        }
        let mut names = HashSet::new();
        for (index, state) in states.iter().enumerate() {
            if state.name.trim().is_empty() || !names.insert(state.name.as_str()) {
                return Err(AnimationError::InvalidStateName { state: index });
            }
            if !Arc::ptr_eq(first.source.skeleton(), state.source.skeleton()) {
                return Err(AnimationError::SkeletonMismatch);
            }
            if !state.speed.is_finite() || state.speed < 0.0 {
                return Err(AnimationError::InvalidPlaybackSpeed);
            }
        }
        names.clear();
        for (index, parameter) in parameters.iter().enumerate() {
            if parameter.name.trim().is_empty() || !names.insert(parameter.name.as_str()) {
                return Err(AnimationError::InvalidParameterName { parameter: index });
            }
            parameter.default.validate(ParameterId(index))?;
        }
        drop(names);
        for state in &states {
            state.source.validate(state.mode, &parameters)?;
        }
        for (index, edge) in transitions.iter().enumerate() {
            for id in [edge.from, edge.to] {
                if id.0 >= states.len() {
                    return Err(AnimationError::UnknownAnimationState { state: id.0 });
                }
            }
            if edge.from == edge.to && !edge.config.restart {
                return Err(AnimationError::ImplicitSelfTransition { transition: index });
            }
            for condition in &edge.conditions {
                condition.validate(&parameters)?;
            }
        }
        Ok(Self {
            states,
            parameters,
            transitions,
            initial,
        })
    }

    pub fn states(&self) -> &[AnimationState] {
        &self.states
    }

    pub fn parameters(&self) -> &[ParameterDefinition] {
        &self.parameters
    }

    pub fn transitions(&self) -> &[StateTransition] {
        &self.transitions
    }

    pub fn initial(&self) -> StateId {
        self.initial
    }

    pub fn state_id(&self, name: &str) -> Option<StateId> {
        self.states
            .iter()
            .position(|state| state.name == name)
            .map(StateId)
    }

    pub fn parameter_id(&self, name: &str) -> Option<ParameterId> {
        self.parameters
            .iter()
            .position(|parameter| parameter.name == name)
            .map(ParameterId)
    }

    pub(super) fn select(
        &self,
        state: StateId,
        values: &[ParameterValue],
        finished: bool,
        active_priority: Option<i32>,
    ) -> Option<usize> {
        let mut best: Option<usize> = None;
        for (index, edge) in self.transitions.iter().enumerate() {
            if edge.from != state
                || active_priority.is_some_and(|priority| edge.priority <= priority)
                || best.is_some_and(|previous| edge.priority <= self.transitions[previous].priority)
                || !edge
                    .conditions
                    .iter()
                    .all(|condition| condition.evaluate(values, finished))
            {
                continue;
            }
            best = Some(index);
        }
        best
    }
}
