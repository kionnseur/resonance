//! CPU-side camera for a single directional shadow map.

use std::{error::Error, fmt};

use glam::{DVec3, Mat4, Vec3};

use crate::Frustum;

/// Invalid input or an unrepresentable directional shadow camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShadowCameraError {
    InvalidCenter,
    InvalidDimensions,
    InvalidDepthRange,
    InvalidDirection,
    InvalidMatrix,
}

impl fmt::Display for ShadowCameraError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidCenter => "Shadow volume center must be finite",
            Self::InvalidDimensions => "Shadow volume width and height must be finite and positive",
            Self::InvalidDepthRange => "Shadow depth range must satisfy 0 < near < far",
            Self::InvalidDirection => "Shadow light direction must be finite and nonzero",
            Self::InvalidMatrix => "Shadow camera cannot represent the volume reliably in f32",
        })
    }
}

impl Error for ShadowCameraError {}

/// Symmetric orthographic volume centered on a world-space point.
/// Near and far are positive distances measured along light propagation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowVolume {
    center: Vec3,
    width: f32,
    height: f32,
    near: f32,
    far: f32,
}

impl ShadowVolume {
    pub fn new(
        center: Vec3,
        width: f32,
        height: f32,
        near: f32,
        far: f32,
    ) -> Result<Self, ShadowCameraError> {
        if !center.is_finite() {
            return Err(ShadowCameraError::InvalidCenter);
        }
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return Err(ShadowCameraError::InvalidDimensions);
        }
        if !near.is_finite() || !far.is_finite() || near <= 0.0 || far <= near {
            return Err(ShadowCameraError::InvalidDepthRange);
        }

        Ok(Self {
            center,
            width,
            height,
            near,
            far,
        })
    }

    #[must_use]
    pub fn center(&self) -> Vec3 {
        self.center
    }

    #[must_use]
    pub fn width(&self) -> f32 {
        self.width
    }

    #[must_use]
    pub fn height(&self) -> f32 {
        self.height
    }

    #[must_use]
    pub fn near(&self) -> f32 {
        self.near
    }

    #[must_use]
    pub fn far(&self) -> f32 {
        self.far
    }
}

/// Right-handed orthographic camera with wgpu's zero-to-one clip depth.
/// Its forward direction is the direction in which light travels.
#[derive(Debug, Clone, Copy)]
pub struct ShadowCamera {
    volume: ShadowVolume,
    direction: Vec3,
    position: Vec3,
    view: Mat4,
    projection: Mat4,
    view_projection: Mat4,
    frustum: Frustum,
}

impl ShadowCamera {
    /// Construct a light camera without touching GPU or main-camera state.
    /// Reject volumes whose projection is not reliable in f32 world space.
    pub fn new(direction: Vec3, volume: ShadowVolume) -> Result<Self, ShadowCameraError> {
        if !direction.is_finite() || direction == Vec3::ZERO {
            return Err(ShadowCameraError::InvalidDirection);
        }

        // All finite, nonzero f32 directions can be normalized safely in f64.
        let forward = widen(direction).normalize();
        let up_hint = if forward.dot(DVec3::Y).abs() > 0.99 {
            DVec3::Z
        } else {
            DVec3::Y
        };
        let right = forward.cross(up_hint).normalize();
        let up = right.cross(forward);
        let center = widen(volume.center);
        let near = f64::from(volume.near);
        let far = f64::from(volume.far);
        let half_depth = (far - near) * 0.5;
        let distance = near + half_depth;
        let position = narrow(center - forward * distance);

        // Mathematical view rows are right, up and -forward. glam stores columns.
        // Compute translation from the center directly to avoid subtracting two
        // nearly equal world-space positions to recover the light direction.
        let view = Mat4::from_cols_array_2d(&[
            [right.x as f32, up.x as f32, -forward.x as f32, 0.0],
            [right.y as f32, up.y as f32, -forward.y as f32, 0.0],
            [right.z as f32, up.z as f32, -forward.z as f32, 0.0],
            [
                -right.dot(center) as f32,
                -up.dot(center) as f32,
                (forward.dot(center) - distance) as f32,
                1.0,
            ],
        ]);

        let scale_x = (2.0 / f64::from(volume.width)) as f32;
        let scale_y = (2.0 / f64::from(volume.height)) as f32;
        let scale_z = (-1.0 / (far - near)) as f32;
        // Subnormal scale factors are not reliable on all GPU backends.
        if !scale_x.is_normal() || !scale_y.is_normal() || !scale_z.is_normal() {
            return Err(ShadowCameraError::InvalidMatrix);
        }
        let projection = Mat4::from_cols_array_2d(&[
            [scale_x, 0.0, 0.0, 0.0],
            [0.0, scale_y, 0.0, 0.0],
            [0.0, 0.0, scale_z, 0.0],
            [0.0, 0.0, (-near / (far - near)) as f32, 1.0],
        ]);
        let view_projection = projection * view;
        if !position.is_finite()
            || !view.is_finite()
            || !projection.is_finite()
            || !view_projection.is_finite()
        {
            return Err(ShadowCameraError::InvalidMatrix);
        }

        // A finite matrix alone is insufficient: a very narrow volume at a
        // large world coordinate can collapse when converted to f32. Check the
        // actual f32 projection of all eight intended world-space corners.
        // This is a coarse sanity guard, not a guarantee of texel accuracy.
        const NDC_TOLERANCE: f32 = 0.01;
        let half_width = f64::from(volume.width) * 0.5;
        let half_height = f64::from(volume.height) * 0.5;
        for x in [-1.0, 1.0] {
            for y in [-1.0, 1.0] {
                for z in [-1.0, 1.0] {
                    let corner = narrow(
                        center
                            + right * (x * half_width)
                            + up * (y * half_height)
                            + forward * (z * half_depth),
                    );
                    let expected = Vec3::new(x as f32, y as f32, ((z + 1.0) * 0.5) as f32);
                    if !corner.is_finite() {
                        return Err(ShadowCameraError::InvalidMatrix);
                    }
                    let projected = view_projection.project_point3(corner);
                    if !projected.is_finite() || !projected.abs_diff_eq(expected, NDC_TOLERANCE) {
                        return Err(ShadowCameraError::InvalidMatrix);
                    }
                }
            }
        }

        let frustum = Frustum::from_view_projection(view_projection)
            .ok_or(ShadowCameraError::InvalidMatrix)?;

        Ok(Self {
            volume,
            direction: narrow(forward),
            position,
            view,
            projection,
            view_projection,
            frustum,
        })
    }

    #[must_use]
    pub fn volume(&self) -> ShadowVolume {
        self.volume
    }

    #[must_use]
    pub fn direction(&self) -> Vec3 {
        self.direction
    }

    /// Virtual eye position, rounded to the renderer's world-space precision.
    #[must_use]
    pub fn position(&self) -> Vec3 {
        self.position
    }

    #[must_use]
    pub fn view_matrix(&self) -> Mat4 {
        self.view
    }

    #[must_use]
    pub fn projection_matrix(&self) -> Mat4 {
        self.projection
    }

    #[must_use]
    pub fn view_projection_matrix(&self) -> Mat4 {
        self.view_projection
    }

    /// The same light-space clipping volume used by the projection matrix.
    #[must_use]
    pub fn frustum(&self) -> &Frustum {
        &self.frustum
    }
}

fn widen(value: Vec3) -> DVec3 {
    DVec3::from_array(value.to_array().map(f64::from))
}

fn narrow(value: DVec3) -> Vec3 {
    Vec3::from_array(value.to_array().map(|component| component as f32))
}
