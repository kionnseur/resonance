use glam::{Mat4, Quat, Vec3};

use super::{TransformError, transform_error::checked_inverse};

/// Authoritative spatial transform relative to the parent (or world for a root).
/// An affine matrix preserves shear introduced by composition and reparenting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalTransform {
    matrix: Mat4,
}

impl LocalTransform {
    pub const IDENTITY: Self = Self {
        matrix: Mat4::IDENTITY,
    };

    pub fn from_matrix(matrix: Mat4) -> Result<Self, TransformError> {
        checked_inverse(matrix)?;
        Ok(Self { matrix })
    }

    pub fn from_trs(
        translation: Vec3,
        rotation: Quat,
        scale: Vec3,
    ) -> Result<Self, TransformError> {
        if !translation.is_finite()
            || !scale.is_finite()
            || !rotation.to_array().iter().all(|value| value.is_finite())
        {
            return Err(TransformError::NonFinite);
        }
        if !rotation.is_normalized() {
            return Err(TransformError::InvalidRotation);
        }
        Self::from_matrix(Mat4::from_scale_rotation_translation(
            scale,
            rotation,
            translation,
        ))
    }

    pub fn from_translation(translation: Vec3) -> Result<Self, TransformError> {
        Self::from_trs(translation, Quat::IDENTITY, Vec3::ONE)
    }

    pub fn matrix(self) -> Mat4 {
        self.matrix
    }

    pub fn translation(self) -> Vec3 {
        self.matrix.w_axis.truncate()
    }

    /// Change the origin without decomposing or altering the linear part.
    /// A failed update leaves the original transform unchanged.
    pub fn set_translation(&mut self, translation: Vec3) -> Result<(), TransformError> {
        let mut matrix = self.matrix;
        matrix.w_axis = translation.extend(1.0);
        *self = Self::from_matrix(matrix)?;
        Ok(())
    }

    pub fn inverse_matrix(self) -> Result<Mat4, TransformError> {
        checked_inverse(self.matrix)
    }
}

impl Default for LocalTransform {
    fn default() -> Self {
        Self::IDENTITY
    }
}
