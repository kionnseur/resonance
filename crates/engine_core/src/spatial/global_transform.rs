use glam::{Mat4, Vec3};

use super::{LocalTransform, TransformError, transform_error::checked_inverse};

/// Derived world-space transform. Hierarchy propagation owns updates to this component.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlobalTransform {
    matrix: Mat4,
}

impl GlobalTransform {
    pub const IDENTITY: Self = Self {
        matrix: Mat4::IDENTITY,
    };

    pub fn from_root(local: LocalTransform) -> Self {
        Self {
            matrix: local.matrix(),
        }
    }

    /// Compose parent world and child local transforms without TRS decomposition.
    pub fn compose(self, local: LocalTransform) -> Result<Self, TransformError> {
        let matrix = self.matrix * local.matrix();
        checked_inverse(matrix)?;
        Ok(Self { matrix })
    }

    pub fn matrix(self) -> Mat4 {
        self.matrix
    }

    pub fn translation(self) -> Vec3 {
        self.matrix.w_axis.truncate()
    }

    pub fn inverse_matrix(self) -> Result<Mat4, TransformError> {
        checked_inverse(self.matrix)
    }

    /// Compute the local transform that preserves this world transform under a parent.
    pub fn relative_to(self, parent: Self) -> Result<LocalTransform, TransformError> {
        LocalTransform::from_matrix(parent.inverse_matrix()? * self.matrix)
    }
}

impl Default for GlobalTransform {
    fn default() -> Self {
        Self::IDENTITY
    }
}
