use std::{error::Error, fmt};

use super::TrackProperty;

/// Invalid skeletal data or an unrepresentable pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationError {
    InvalidParent {
        node: usize,
        parent: usize,
    },
    DuplicateSourceIndex {
        source_index: usize,
    },
    InvalidLocal {
        node: usize,
    },
    InvalidGlobal {
        node: usize,
    },
    WrongLocalCount {
        expected: usize,
        actual: usize,
    },
    UnknownNode {
        node: usize,
    },
    SkeletonMismatch,
    InvalidBlendWeight,
    EmptyBlendTree,
    InvalidBlendTreePosition {
        node: usize,
    },
    DuplicateBlendTreePosition {
        node: usize,
    },
    InvalidBlendTreeDuration {
        node: usize,
    },
    InvalidBlendTreeParameter,
    BlendTreeRequiresLoop,
    IncompatibleBlendLocal {
        node: usize,
    },
    IncompatibleBlendScale {
        node: usize,
    },
    EmptySkin,
    WrongInverseBindCount {
        expected: usize,
        actual: usize,
    },
    InvalidJointNode {
        joint: usize,
        node: usize,
    },
    DuplicateJointNode {
        node: usize,
    },
    InvalidInverseBind {
        joint: usize,
    },
    InvalidPaletteMatrix {
        joint: usize,
    },
    EmptyClip,
    EmptyTrack {
        node: usize,
    },
    WrongKeyCount {
        node: usize,
        expected: usize,
        actual: usize,
    },
    InvalidKeyTime {
        node: usize,
        key: usize,
    },
    InvalidKeyValue {
        node: usize,
        key: usize,
    },
    MatrixTrackTarget {
        node: usize,
    },
    DuplicateTrack {
        node: usize,
        property: TrackProperty,
    },
    InvalidAnimationTime,
    InvalidPlaybackSpeed,
    EmptyStateMachine,
    UnknownAnimationState {
        state: usize,
    },
    InvalidStateName {
        state: usize,
    },
    UnknownParameter {
        parameter: usize,
    },
    InvalidParameterName {
        parameter: usize,
    },
    InvalidParameterValue {
        parameter: usize,
    },
    ParameterTypeMismatch {
        parameter: usize,
    },
    ImplicitSelfTransition {
        transition: usize,
    },
}

impl fmt::Display for AnimationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::InvalidParent { node, parent } => {
                write!(f, "Parent {parent} must precede node {node}")
            }
            Self::DuplicateSourceIndex { source_index } => {
                write!(f, "Duplicate source node index {source_index}")
            }
            Self::InvalidLocal { node } => write!(f, "Invalid local transform at node {node}"),
            Self::InvalidGlobal { node } => write!(f, "Invalid global transform at node {node}"),
            Self::WrongLocalCount { expected, actual } => {
                write!(f, "Expected {expected} local transforms, got {actual}")
            }
            Self::UnknownNode { node } => write!(f, "Unknown skeleton node {node}"),
            Self::SkeletonMismatch => f.write_str("Pose belongs to a different skeleton"),
            Self::InvalidBlendWeight => f.write_str("Blend weight must be finite and in [0, 1]"),
            Self::EmptyBlendTree => f.write_str("A blend tree must contain at least one node"),
            Self::InvalidBlendTreePosition { node } => {
                write!(f, "Nonfinite position for input blend tree node {node}")
            }
            Self::DuplicateBlendTreePosition { node } => {
                write!(f, "Duplicate position at sorted blend tree node {node}")
            }
            Self::InvalidBlendTreeDuration { node } => {
                write!(
                    f,
                    "Invalid looping clip duration for input blend tree node {node}"
                )
            }
            Self::BlendTreeRequiresLoop => f.write_str("Blend tree sources require Loop playback"),
            Self::InvalidBlendTreeParameter => f.write_str("Blend tree parameter must be finite"),
            Self::IncompatibleBlendLocal { node } => {
                write!(
                    f,
                    "Incompatible local transforms for blending at node {node}"
                )
            }
            Self::IncompatibleBlendScale { node } => {
                write!(f, "Incompatible scale signs for blending at node {node}")
            }
            Self::EmptySkin => f.write_str("A skin must contain at least one joint"),
            Self::WrongInverseBindCount { expected, actual } => {
                write!(f, "Expected {expected} inverse bind matrices, got {actual}")
            }
            Self::InvalidJointNode { joint, node } => {
                write!(f, "Joint {joint} references unknown node {node}")
            }
            Self::DuplicateJointNode { node } => write!(f, "Duplicate joint node {node}"),
            Self::InvalidInverseBind { joint } => {
                write!(f, "Invalid inverse bind matrix for joint {joint}")
            }
            Self::InvalidPaletteMatrix { joint } => {
                write!(f, "Invalid skin palette matrix for joint {joint}")
            }
            Self::EmptyClip => f.write_str("An animation clip must contain at least one track"),
            Self::EmptyTrack { node } => write!(f, "Empty animation track at node {node}"),
            Self::WrongKeyCount {
                node,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "Node {node}: expected {expected} key values, got {actual}"
                )
            }
            Self::InvalidKeyTime { node, key } => {
                write!(f, "Invalid time at node {node}, key {key}")
            }
            Self::InvalidKeyValue { node, key } => {
                write!(f, "Invalid value at node {node}, key {key}")
            }
            Self::MatrixTrackTarget { node } => {
                write!(f, "Animation track targets matrix-authored node {node}")
            }
            Self::DuplicateTrack { node, property } => {
                write!(f, "Duplicate {property:?} track at node {node}")
            }
            Self::InvalidAnimationTime => f.write_str("Invalid animation time"),
            Self::InvalidPlaybackSpeed => {
                f.write_str("Playback speed must be finite and nonnegative")
            }
            Self::EmptyStateMachine => {
                f.write_str("A state machine must contain at least one state")
            }
            Self::UnknownAnimationState { state } => write!(f, "Unknown animation state {state}"),
            Self::InvalidStateName { state } => {
                write!(f, "Empty or duplicate name for state {state}")
            }
            Self::UnknownParameter { parameter } => {
                write!(f, "Unknown animation parameter {parameter}")
            }
            Self::InvalidParameterName { parameter } => {
                write!(f, "Empty or duplicate name for parameter {parameter}")
            }
            Self::InvalidParameterValue { parameter } => {
                write!(f, "Nonfinite value for parameter {parameter}")
            }
            Self::ParameterTypeMismatch { parameter } => {
                write!(f, "Wrong value type for parameter {parameter}")
            }
            Self::ImplicitSelfTransition { transition } => {
                write!(f, "Self transition {transition} requires explicit restart")
            }
        }
    }
}

impl Error for AnimationError {}
