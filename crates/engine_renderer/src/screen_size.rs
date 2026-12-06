use glam::Mat4;

use crate::bounds::Aabb;

// Match the scale-dependent guard used by the frustum tests. Near-plane
// decisions should be conservative when f32 camera coefficients are involved.
const RELATIVE_TOLERANCE: f64 = 32.0 * f32::EPSILON as f64;
const ABSOLUTE_TOLERANCE: f64 = 1.0e-5;

/// Estimate the largest pixel dimension of a world-space bounding box.
/// The matrix must be the renderer's finite wgpu view-projection matrix.
/// The rectangle is not clipped to the viewport or the far plane.
/// None means the projection is unreliable; callers should keep full detail.
/// This is projected size, not geometric screen-space error.
pub(crate) fn projected_size(
    bounds: Aabb,
    view_projection: Mat4,
    width: u32,
    height: u32,
) -> Option<f64> {
    if width == 0
        || height == 0
        || !bounds
            .min
            .into_iter()
            .zip(bounds.max)
            .all(|(min, max)| min.is_finite() && max.is_finite() && min <= max)
    {
        return None;
    }

    // Preserve the precision of world bounds instead of narrowing to f32.
    let columns = view_projection
        .to_cols_array_2d()
        .map(|column| column.map(f64::from));
    if !columns.iter().flatten().all(|value| value.is_finite()) {
        return None;
    }

    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for x in [bounds.min[0], bounds.max[0]] {
        for y in [bounds.min[1], bounds.max[1]] {
            for z in [bounds.min[2], bounds.max[2]] {
                let point = [x, y, z, 1.0];
                let clip: [f64; 4] = std::array::from_fn(|row| {
                    (0..4).map(|col| columns[col][row] * point[col]).sum()
                });
                if !clip.iter().all(|value| value.is_finite()) {
                    return None;
                }

                // wgpu uses 0 <= clip.z <= clip.w. Do not divide points
                // behind the eye, on the near plane, or in its guard band.
                let guard = |row: usize| {
                    ABSOLUTE_TOLERANCE
                        + RELATIVE_TOLERANCE
                            * (0..4)
                                .map(|col| (columns[col][row] * point[col]).abs())
                                .sum::<f64>()
                };
                if clip[3] <= guard(3) || clip[2] <= guard(2) {
                    return None;
                }

                let ndc_x = clip[0] / clip[3];
                let ndc_y = clip[1] / clip[3];
                if !ndc_x.is_finite() || !ndc_y.is_finite() {
                    return None;
                }
                min_x = min_x.min(ndc_x);
                max_x = max_x.max(ndc_x);
                min_y = min_y.min(ndc_y);
                max_y = max_y.max(ndc_y);
            }
        }
    }

    // Translation to pixel coordinates cancels when computing dimensions.
    let pixel_width = (max_x - min_x) * (f64::from(width) * 0.5);
    let pixel_height = (max_y - min_y) * (f64::from(height) * 0.5);
    if !pixel_width.is_finite() || !pixel_height.is_finite() {
        return None;
    }
    Some(pixel_width.max(pixel_height))
}
