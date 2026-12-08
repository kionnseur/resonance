use std::sync::Arc;

use super::{
    AnimationError, LocalPose, Pose,
    track::{lerp_vec3, slerp_rotation},
};

/// Blend two validated poses in local space, then validate the resulting hierarchy.
///
/// Both poses must refer to the same skeleton allocation. Matrix locals must be
/// equal, and each pair of TRS scale components must have matching signs.
/// These compatibility checks also apply at weights zero and one, which return
/// exact clones of the corresponding input poses without re-normalization.
/// Intermediate poses can still fail affine validation (including global
/// overflow). Neither input is modified on success or failure.
pub fn blend_poses(source: &Pose, target: &Pose, weight: f32) -> Result<Pose, AnimationError> {
    if !weight.is_finite() || !(0.0..=1.0).contains(&weight) {
        return Err(AnimationError::InvalidBlendWeight);
    }
    validate_blend_pair(source, target)?;

    if weight == 0.0 {
        return Ok(source.clone());
    }
    if weight == 1.0 {
        return Ok(target.clone());
    }

    let alpha = f64::from(weight);
    let locals = source
        .locals()
        .iter()
        .zip(target.locals())
        .map(|(&a, &b)| match (a, b) {
            (
                LocalPose::Trs {
                    translation: ta,
                    rotation: ra,
                    scale: sa,
                },
                LocalPose::Trs {
                    translation: tb,
                    rotation: rb,
                    scale: sb,
                },
            ) => LocalPose::Trs {
                translation: lerp_vec3(ta, tb, alpha),
                rotation: slerp_rotation(ra, rb, alpha),
                scale: lerp_vec3(sa, sb, alpha),
            },
            // Compatibility was checked above; preserve the matrix as authored.
            (LocalPose::Matrix(_), LocalPose::Matrix(_)) => a,
            _ => unreachable!("Local representations were checked before blending"),
        })
        .collect();
    Pose::from_locals(Arc::clone(source.skeleton()), locals)
}

/// Check the pair without allocating an endpoint clone.
pub(super) fn validate_blend_pair(source: &Pose, target: &Pose) -> Result<(), AnimationError> {
    if !Arc::ptr_eq(source.skeleton(), target.skeleton()) {
        return Err(AnimationError::SkeletonMismatch);
    }

    // Pose validation and shared skeleton identity guarantee equal local counts.
    for (node, (a, b)) in source.locals().iter().zip(target.locals()).enumerate() {
        match (a, b) {
            (LocalPose::Matrix(a), LocalPose::Matrix(b)) if a == b => {}
            (LocalPose::Trs { scale: a, .. }, LocalPose::Trs { scale: b, .. }) => {
                if a.to_array()
                    .into_iter()
                    .zip(b.to_array())
                    .any(|(a, b)| a.is_sign_negative() != b.is_sign_negative())
                {
                    return Err(AnimationError::IncompatibleBlendScale { node });
                }
            }
            _ => return Err(AnimationError::IncompatibleBlendLocal { node }),
        }
    }

    Ok(())
}
