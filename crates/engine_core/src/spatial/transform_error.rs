use std::{error::Error, fmt};

use glam::{Mat3, Mat4};

/// A spatial transform could not be represented safely as an invertible affine matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformError {
    NonFinite,
    NonAffine,
    InvalidRotation,
    NonInvertible,
}

impl fmt::Display for TransformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NonFinite => "Transform contains non-finite values",
            Self::NonAffine => "Transform is not affine",
            Self::InvalidRotation => "Rotation must be a normalized quaternion",
            Self::NonInvertible => "Transform has no representable finite inverse",
        })
    }
}

impl Error for TransformError {}

pub(super) fn checked_inverse(matrix: Mat4) -> Result<Mat4, TransformError> {
    let columns = matrix.to_cols_array_2d();
    if !columns.iter().flatten().all(|value| value.is_finite()) {
        return Err(TransformError::NonFinite);
    }
    if columns[0][3] != 0.0 || columns[1][3] != 0.0 || columns[2][3] != 0.0 || columns[3][3] != 1.0
    {
        return Err(TransformError::NonAffine);
    }

    let linear = Mat3::from_mat4(matrix);
    let determinant = linear.determinant();
    if !determinant.is_finite() || determinant == 0.0 {
        return Err(TransformError::NonInvertible);
    }

    // Invert the linear part separately to preserve the exact affine last row.
    let inverse = linear.inverse();
    let translation = -(inverse * matrix.w_axis.truncate());
    let result = Mat4::from_cols(
        inverse.x_axis.extend(0.0),
        inverse.y_axis.extend(0.0),
        inverse.z_axis.extend(0.0),
        translation.extend(1.0),
    );
    if !result.to_cols_array().iter().all(|value| value.is_finite()) {
        return Err(TransformError::NonInvertible);
    }
    // Reject inverses that are themselves numerically singular in f32.
    let inverse_determinant = inverse.determinant();
    if !inverse_determinant.is_finite() || inverse_determinant == 0.0 {
        return Err(TransformError::NonInvertible);
    }
    Ok(result)
}
