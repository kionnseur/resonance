//! Validated CPU skeletal animation data. No GPU resources are owned here.

mod blend;
mod blend_tree;
mod blend_tree_runtime;
mod clip;
mod controller;
mod error;
mod imported;
mod player;
mod pose;
mod skeleton;
mod skin;
mod source;
mod state_machine;
mod track;
mod transition;

pub use blend::blend_poses;
pub use blend_tree::{BlendTree1D, BlendTreeNode, BlendTreeWeights};
pub use blend_tree_runtime::BlendTreeRuntime;
pub use clip::AnimationClip;
pub use controller::{AnimationController, ControllerInputs};
pub use error::AnimationError;
pub use imported::{
    ImportedAnimation, ImportedPrimitive, ImportedSkin, PrimitiveSkin, SkinGeometry, SkinVertex,
};
pub use player::{AnimationPlayer, PlaybackMode};
pub use pose::Pose;
pub use skeleton::{LocalPose, Skeleton, SkeletonNode};
pub use skin::{Skin, SkinJoint};
pub use source::{AnimationSource, AnimationSourceRuntime};
pub use state_machine::{
    AnimationState, Condition, FloatComparison, ParameterDefinition, ParameterId, ParameterValue,
    StateId, StateMachine, StateTransition,
};
pub use track::{AnimationTrack, Interpolation, TrackProperty, TrackValues};
pub(crate) use transition::AnimationWork;
pub use transition::{AnimationTransition, PhasePolicy, TransitionConfig, TransitionCurve};

use glam::{Mat3, Mat4};

/// The renderer currently accepts only finite, orientation-preserving affine
/// transforms with a representable inverse-transpose normal matrix.
pub(crate) fn affine_normal(matrix: Mat4) -> Option<Mat3> {
    let columns = matrix.to_cols_array_2d();
    if !columns.iter().flatten().all(|v| v.is_finite())
        || columns[0][3] != 0.0
        || columns[1][3] != 0.0
        || columns[2][3] != 0.0
        || columns[3][3] != 1.0
    {
        return None;
    }
    let linear = Mat3::from_mat4(matrix);
    let determinant = linear.determinant();
    if !determinant.is_finite() || determinant <= 0.0 {
        return None;
    }
    let normal = linear.inverse().transpose();
    normal
        .to_cols_array()
        .iter()
        .all(|v| v.is_finite())
        .then_some(normal)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod clip_tests;

#[cfg(test)]
mod blend_tests;

#[cfg(test)]
mod blend_tree_tests;

#[cfg(test)]
mod blend_tree_runtime_tests;

#[cfg(test)]
mod transition_tests;

#[cfg(test)]
mod controller_tests;

#[cfg(test)]
mod source_tests;
