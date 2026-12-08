use std::{collections::HashSet, sync::Arc};

use glam::Mat4;

use super::{AnimationError, Pose, Skeleton, affine_normal};

/// One entry of a skin's ordered joint palette.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinJoint {
    pub node: usize,
    pub inverse_bind: Mat4,
}

/// Immutable joint mapping. Vertex joint indices refer to this ordered list,
/// not to skeleton indices or glTF source indices.
#[derive(Debug)]
pub struct Skin {
    skeleton: Arc<Skeleton>,
    joints: Vec<SkinJoint>,
}

impl Skin {
    /// Missing inverse bind data defaults to identity (glTF convention).
    /// A supplied array must contain exactly one matrix per joint.
    pub fn new(
        skeleton: Arc<Skeleton>,
        joint_nodes: Vec<usize>,
        inverse_binds: Option<Vec<Mat4>>,
    ) -> Result<Self, AnimationError> {
        if joint_nodes.is_empty() {
            return Err(AnimationError::EmptySkin);
        }
        let inverse_binds =
            inverse_binds.unwrap_or_else(|| vec![Mat4::IDENTITY; joint_nodes.len()]);
        if inverse_binds.len() != joint_nodes.len() {
            return Err(AnimationError::WrongInverseBindCount {
                expected: joint_nodes.len(),
                actual: inverse_binds.len(),
            });
        }
        let mut seen = HashSet::with_capacity(joint_nodes.len());
        let mut joints = Vec::with_capacity(joint_nodes.len());
        for (joint, (node, inverse_bind)) in joint_nodes.into_iter().zip(inverse_binds).enumerate()
        {
            if node >= skeleton.nodes().len() {
                return Err(AnimationError::InvalidJointNode { joint, node });
            }
            if !seen.insert(node) {
                return Err(AnimationError::DuplicateJointNode { node });
            }
            affine_normal(inverse_bind).ok_or(AnimationError::InvalidInverseBind { joint })?;
            joints.push(SkinJoint { node, inverse_bind });
        }
        Ok(Self { skeleton, joints })
    }

    pub fn skeleton(&self) -> &Arc<Skeleton> {
        &self.skeleton
    }

    pub fn joints(&self) -> &[SkinJoint] {
        &self.joints
    }

    /// P[j] = G[j] * inverse_bind[j], in model space. The instance root and
    /// mesh node matrix must not be baked into this palette.
    pub fn compute_palette(&self, pose: &Pose) -> Result<Vec<Mat4>, AnimationError> {
        if !Arc::ptr_eq(&self.skeleton, pose.skeleton()) {
            return Err(AnimationError::SkeletonMismatch);
        }
        self.joints
            .iter()
            .enumerate()
            .map(|(index, joint)| {
                let matrix = pose.globals()[joint.node] * joint.inverse_bind;
                affine_normal(matrix)
                    .ok_or(AnimationError::InvalidPaletteMatrix { joint: index })?;
                Ok(matrix)
            })
            .collect()
    }
}
