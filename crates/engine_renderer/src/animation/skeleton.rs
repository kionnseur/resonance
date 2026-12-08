use std::collections::HashMap;

use glam::{Mat4, Quat, Vec3};

use super::{AnimationError, affine_normal};

/// Preserve matrix-authored nodes without a lossy TRS decomposition.
/// Values are checked and canonicalized when accepted by a skeleton or pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LocalPose {
    Matrix(Mat4),
    Trs {
        translation: Vec3,
        rotation: Quat,
        scale: Vec3,
    },
}

impl LocalPose {
    /// Accept only near-unit input rotations; normalize small rounding errors.
    /// A valid matrix must also satisfy the renderer's affine normal contract.
    pub(crate) fn validated(self) -> Option<(Self, Mat4)> {
        let (local, matrix) = match self {
            Self::Matrix(matrix) => (self, matrix),
            Self::Trs {
                translation,
                rotation,
                scale,
            } => {
                let length_squared = rotation.length_squared();
                if !translation.is_finite()
                    || !scale.is_finite()
                    || !length_squared.is_finite()
                    || (length_squared - 1.0).abs() > 1e-4
                {
                    return None;
                }
                let rotation = rotation.normalize();
                (
                    Self::Trs {
                        translation,
                        rotation,
                        scale,
                    },
                    Mat4::from_scale_rotation_translation(scale, rotation, translation),
                )
            }
        };
        affine_normal(matrix)?;
        Some((local, matrix))
    }
}

/// A node in parent-before-child order. Not every node is a skin joint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkeletonNode {
    pub source_index: usize,
    pub parent: Option<usize>,
    pub local: LocalPose,
}

/// Immutable hierarchy and validated default pose in model space.
#[derive(Debug)]
pub struct Skeleton {
    nodes: Vec<SkeletonNode>,
    source_to_node: HashMap<usize, usize>,
    default_matrices: Vec<Mat4>,
    default_globals: Vec<Mat4>,
}

impl Skeleton {
    /// Roots form a forest. Parents must precede their children.
    /// Source indices must be unique but need not be consecutive.
    pub fn new(mut nodes: Vec<SkeletonNode>) -> Result<Self, AnimationError> {
        let mut source_to_node = HashMap::with_capacity(nodes.len());
        for (index, node) in nodes.iter().enumerate() {
            if let Some(parent) = node.parent
                && parent >= index
            {
                return Err(AnimationError::InvalidParent {
                    node: index,
                    parent,
                });
            }
            if source_to_node.insert(node.source_index, index).is_some() {
                return Err(AnimationError::DuplicateSourceIndex {
                    source_index: node.source_index,
                });
            }
        }
        let mut locals: Vec<_> = nodes.iter().map(|node| node.local).collect();
        let (default_matrices, default_globals) = compute_matrices(&nodes, &mut locals)?;
        for (node, local) in nodes.iter_mut().zip(locals) {
            node.local = local;
        }
        Ok(Self {
            nodes,
            source_to_node,
            default_matrices,
            default_globals,
        })
    }

    pub fn nodes(&self) -> &[SkeletonNode] {
        &self.nodes
    }

    pub fn node_for_source(&self, source_index: usize) -> Option<usize> {
        self.source_to_node.get(&source_index).copied()
    }

    pub fn default_local_matrices(&self) -> &[Mat4] {
        &self.default_matrices
    }

    pub fn default_globals(&self) -> &[Mat4] {
        &self.default_globals
    }
}

/// Shared validation and forward kinematics for both the default and live pose.
pub(super) fn compute_matrices(
    nodes: &[SkeletonNode],
    locals: &mut [LocalPose],
) -> Result<(Vec<Mat4>, Vec<Mat4>), AnimationError> {
    if locals.len() != nodes.len() {
        return Err(AnimationError::WrongLocalCount {
            expected: nodes.len(),
            actual: locals.len(),
        });
    }
    let mut matrices = Vec::with_capacity(nodes.len());
    let mut globals: Vec<Mat4> = Vec::with_capacity(nodes.len());
    for (index, (node, local)) in nodes.iter().zip(locals).enumerate() {
        let (validated, matrix) = local
            .validated()
            .ok_or(AnimationError::InvalidLocal { node: index })?;
        let global = node
            .parent
            .map_or(matrix, |parent| globals[parent] * matrix);
        affine_normal(global).ok_or(AnimationError::InvalidGlobal { node: index })?;
        *local = validated;
        matrices.push(matrix);
        globals.push(global);
    }
    Ok((matrices, globals))
}
