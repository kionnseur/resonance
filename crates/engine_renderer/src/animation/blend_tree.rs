use std::sync::Arc;

use super::{AnimationClip, AnimationError, Skeleton};

/// An authored parameter position and its shared looping clip.
#[derive(Debug, Clone)]
pub struct BlendTreeNode {
    pub position: f32,
    pub clip: Arc<AnimationClip>,
}

/// Compact resolution in the tree's sorted node order.
/// A pair has weights `1.0 - alpha` and `alpha`, both strictly positive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BlendTreeWeights {
    Single {
        index: usize,
    },
    Pair {
        left: usize,
        right: usize,
        alpha: f32,
    },
}

/// Immutable one-dimensional definition shared by independent runtimes.
/// This type owns no playback clock, pose, or GPU resource.
#[derive(Debug)]
pub struct BlendTree1D {
    nodes: Vec<BlendTreeNode>,
}

impl BlendTree1D {
    /// Validate input nodes, then sort by increasing parameter position.
    /// All clips must share the same skeleton allocation and have positive
    /// finite durations. Duplicate positions (including signed zero) fail.
    /// Position/duration errors use input indices; duplicates use sorted indices.
    pub fn new(mut nodes: Vec<BlendTreeNode>) -> Result<Self, AnimationError> {
        let first = nodes.first().ok_or(AnimationError::EmptyBlendTree)?;
        let skeleton = first.clip.skeleton();
        for (index, node) in nodes.iter().enumerate() {
            if !node.position.is_finite() {
                return Err(AnimationError::InvalidBlendTreePosition { node: index });
            }
            if !Arc::ptr_eq(skeleton, node.clip.skeleton()) {
                return Err(AnimationError::SkeletonMismatch);
            }
            let duration = node.clip.duration();
            if !duration.is_finite() || duration <= 0.0 {
                return Err(AnimationError::InvalidBlendTreeDuration { node: index });
            }
        }
        nodes.sort_by(|a, b| a.position.total_cmp(&b.position));
        for (index, pair) in nodes.windows(2).enumerate() {
            if pair[0].position == pair[1].position {
                return Err(AnimationError::DuplicateBlendTreePosition { node: index + 1 });
            }
        }
        Ok(Self { nodes })
    }

    /// Nodes in ascending position order. Indices returned by resolve refer here.
    pub fn nodes(&self) -> &[BlendTreeNode] {
        &self.nodes
    }

    pub fn skeleton(&self) -> &Arc<Skeleton> {
        self.nodes[0].clip.skeleton()
    }

    /// Resolve a finite parameter without allocation in O(log N) time.
    /// Clamp outside the domain; exact nodes produce a single contribution.
    /// Differences use f64 to avoid overflow for extreme f32 positions.
    pub fn resolve(&self, parameter: f32) -> Result<BlendTreeWeights, AnimationError> {
        if !parameter.is_finite() {
            return Err(AnimationError::InvalidBlendTreeParameter);
        }

        let nodes = &self.nodes;
        let right = nodes.partition_point(|node| node.position < parameter);
        if right == 0 {
            return Ok(BlendTreeWeights::Single { index: 0 });
        }
        if right == nodes.len() {
            return Ok(BlendTreeWeights::Single { index: right - 1 });
        }
        if nodes[right].position == parameter {
            return Ok(BlendTreeWeights::Single { index: right });
        }

        let left = right - 1;
        let start = f64::from(nodes[left].position);
        let end = f64::from(nodes[right].position);
        let alpha = ((f64::from(parameter) - start) / (end - start)) as f32;

        // An interior parameter can round to an endpoint in f32. Do not
        // sample a zero-weight clip; keep the compact result canonical.
        if alpha == 0.0 {
            Ok(BlendTreeWeights::Single { index: left })
        } else if alpha == 1.0 {
            Ok(BlendTreeWeights::Single { index: right })
        } else {
            Ok(BlendTreeWeights::Pair { left, right, alpha })
        }
    }
}
