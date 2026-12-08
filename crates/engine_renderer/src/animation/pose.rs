use std::sync::Arc;

use glam::Mat4;

use super::{AnimationError, LocalPose, Skeleton, skeleton::compute_matrices};

/// Independent local and model-space global transforms for one instance.
/// There is no dirty state: every successful mutation updates both arrays.
#[derive(Debug, Clone)]
pub struct Pose {
    skeleton: Arc<Skeleton>,
    locals: Vec<LocalPose>,
    matrices: Vec<Mat4>,
    globals: Vec<Mat4>,
}

impl Pose {
    pub fn new(skeleton: Arc<Skeleton>) -> Self {
        Self {
            locals: skeleton.nodes().iter().map(|node| node.local).collect(),
            matrices: skeleton.default_local_matrices().to_vec(),
            globals: skeleton.default_globals().to_vec(),
            skeleton,
        }
    }

    pub fn from_locals(
        skeleton: Arc<Skeleton>,
        mut locals: Vec<LocalPose>,
    ) -> Result<Self, AnimationError> {
        let (matrices, globals) = compute_matrices(skeleton.nodes(), &mut locals)?;
        Ok(Self {
            skeleton,
            locals,
            matrices,
            globals,
        })
    }

    pub fn skeleton(&self) -> &Arc<Skeleton> {
        &self.skeleton
    }

    pub fn locals(&self) -> &[LocalPose] {
        &self.locals
    }

    pub fn local_matrices(&self) -> &[Mat4] {
        &self.matrices
    }

    /// Model-space matrices, excluding the instance's world transform.
    pub fn globals(&self) -> &[Mat4] {
        &self.globals
    }

    pub fn set_local(&mut self, node: usize, local: LocalPose) -> Result<(), AnimationError> {
        let current = self
            .locals
            .get(node)
            .ok_or(AnimationError::UnknownNode { node })?;
        if *current == local {
            return Ok(());
        }
        let mut locals = self.locals.clone();
        locals[node] = local;
        self.replace_locals(locals)
    }

    /// Validate the complete candidate before committing any changes.
    pub fn replace_locals(&mut self, locals: Vec<LocalPose>) -> Result<(), AnimationError> {
        *self = Self::from_locals(Arc::clone(&self.skeleton), locals)?;
        Ok(())
    }

    pub fn reset(&mut self) {
        *self = Self::new(Arc::clone(&self.skeleton));
    }
}
