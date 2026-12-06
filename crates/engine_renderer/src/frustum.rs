//! World-space clipping planes for a zero-to-one depth projection.

use glam::Mat4;

/// An oriented plane with a unit-length normal.
/// Positive signed distances lie on the side pointed to by the normal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
    normal: [f64; 3],
    offset: f64,
}

impl Plane {
    /// Normalize all four coefficients of `ax + by + cz + d = 0`.
    /// Reject non-finite coefficients, zero normals and unrepresentable offsets.
    #[must_use]
    pub fn from_coefficients([a, b, c, d]: [f64; 4]) -> Option<Self> {
        if ![a, b, c, d].into_iter().all(f64::is_finite) {
            return None;
        }

        // Scale first to avoid overflow or underflow when measuring the normal.
        let scale = a.abs().max(b.abs()).max(c.abs());
        if scale == 0.0 {
            return None;
        }

        let scaled = [a / scale, b / scale, c / scale];
        let length = scaled[0].hypot(scaled[1]).hypot(scaled[2]);
        let normal = scaled.map(|value| value / length);
        let offset = if scale < 1.0 {
            (d / length) / scale
        } else {
            (d / scale) / length
        };

        if !offset.is_finite() {
            return None;
        }

        Some(Self { normal, offset })
    }

    #[must_use]
    pub fn normal(self) -> [f64; 3] {
        self.normal
    }

    #[must_use]
    pub fn offset(self) -> f64 {
        self.offset
    }

    /// Return the signed distance in world-space units for a finite point.
    #[must_use]
    pub fn signed_distance(self, point: [f64; 3]) -> f64 {
        self.normal[0] * point[0]
            + self.normal[1] * point[1]
            + self.normal[2] * point[2]
            + self.offset
    }
}

/// Six inward-facing world-space planes of a finite camera frustum.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frustum {
    planes: [Plane; 6],
}

impl Frustum {
    /// Extract planes from `projection * view` using wgpu's clip inequalities:
    /// `-w <= x <= w`, `-w <= y <= w`, `0 <= z <= w`.
    ///
    /// The caller must provide a valid finite camera view-projection matrix.
    /// Non-finite matrices and degenerate or unrepresentable planes return None.
    /// Infinite-far projections are not supported by this six-plane representation.
    #[must_use]
    pub fn from_view_projection(view_projection: Mat4) -> Option<Self> {
        let columns = view_projection
            .to_cols_array_2d()
            .map(|column| column.map(f64::from));
        if !columns.iter().flatten().all(|value| value.is_finite()) {
            return None;
        }

        // glam stores columns, but extraction combines mathematical rows.
        let row =
            |index: usize| -> [f64; 4] { std::array::from_fn(|column| columns[column][index]) };
        let [r0, r1, r2, r3] = [row(0), row(1), row(2), row(3)];
        let add = |a: [f64; 4], b: [f64; 4]| std::array::from_fn(|i| a[i] + b[i]);
        let sub = |a: [f64; 4], b: [f64; 4]| std::array::from_fn(|i| a[i] - b[i]);

        Some(Self {
            planes: [
                Plane::from_coefficients(add(r3, r0))?, // Left
                Plane::from_coefficients(sub(r3, r0))?, // Right
                Plane::from_coefficients(add(r3, r1))?, // Bottom
                Plane::from_coefficients(sub(r3, r1))?, // Top
                Plane::from_coefficients(r2)?,          // Near (zero-to-one depth)
                Plane::from_coefficients(sub(r3, r2))?, // Far
            ],
        })
    }

    /// Return the planes in left, right, bottom, top, near, far order.
    #[must_use]
    pub fn planes(&self) -> &[Plane; 6] {
        &self.planes
    }
}

/// Conservative classification against the view frustum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Inside,
    Intersecting,
    Outside,
}

// The renderer transforms f32 vertices and matrices on the GPU. Use a
// world-space floor and a scale-dependent guard for floating-point error.
const ABSOLUTE_TOLERANCE: f64 = 1.0e-5;
const RELATIVE_TOLERANCE: f64 = 32.0 * f32::EPSILON as f64;

impl Plane {
    /// Classify a signed-distance interval, keeping uncertain cases visible.
    fn classify_interval(self, min: f64, max: f64, scale: f64) -> Visibility {
        let tolerance = ABSOLUTE_TOLERANCE + RELATIVE_TOLERANCE * scale;
        if !min.is_finite() || !max.is_finite() || !tolerance.is_finite() {
            return Visibility::Intersecting;
        }
        if max < -tolerance {
            Visibility::Outside
        } else if min > tolerance {
            Visibility::Inside
        } else {
            Visibility::Intersecting
        }
    }

    fn point_scale(self, point: [f64; 3]) -> f64 {
        self.offset.abs() + point.into_iter().map(f64::abs).sum::<f64>()
    }

    fn classify_point(self, point: [f64; 3]) -> Visibility {
        let distance = self.signed_distance(point);
        self.classify_interval(distance, distance, self.point_scale(point))
    }

    fn classify_sphere(self, center: [f64; 3], radius: f64) -> Visibility {
        let distance = self.signed_distance(center);
        self.classify_interval(
            distance - radius,
            distance + radius,
            self.point_scale(center) + radius,
        )
    }

    fn classify_aabb(self, min: [f64; 3], max: [f64; 3]) -> Visibility {
        // Select the corners with minimum and maximum signed distance.
        let negative = std::array::from_fn(|axis| {
            if self.normal[axis] >= 0.0 {
                min[axis]
            } else {
                max[axis]
            }
        });
        let positive = std::array::from_fn(|axis| {
            if self.normal[axis] >= 0.0 {
                max[axis]
            } else {
                min[axis]
            }
        });
        // Use a scale that cannot decrease when an AABB grows. This makes
        // aggregate rejection conservative relative to contained leaf tests.
        let scale = self.offset.abs()
            + min
                .into_iter()
                .zip(max)
                .map(|(lo, hi)| lo.abs().max(hi.abs()))
                .sum::<f64>();
        self.classify_interval(
            self.signed_distance(negative),
            self.signed_distance(positive),
            scale,
        )
    }
}

impl Frustum {
    fn classify(&self, mut test: impl FnMut(Plane) -> Visibility) -> Visibility {
        let mut result = Visibility::Inside;
        for &plane in &self.planes {
            match test(plane) {
                Visibility::Outside => return Visibility::Outside,
                Visibility::Intersecting => result = Visibility::Intersecting,
                Visibility::Inside => {}
            }
        }
        result
    }

    /// Classify a world-space point. Non-finite inputs remain potentially visible.
    #[must_use]
    pub fn classify_point(&self, point: [f64; 3]) -> Visibility {
        if !point.into_iter().all(f64::is_finite) {
            return Visibility::Intersecting;
        }
        self.classify(|plane| plane.classify_point(point))
    }

    /// Classify a world-space sphere. Invalid bounds remain potentially visible.
    #[must_use]
    pub fn classify_sphere(&self, center: [f64; 3], radius: f64) -> Visibility {
        if !center.into_iter().all(f64::is_finite) || !radius.is_finite() || radius < 0.0 {
            return Visibility::Intersecting;
        }
        self.classify(|plane| plane.classify_sphere(center, radius))
    }

    /// Classify a world-space AABB using its extreme corners.
    /// Invalid or inverted bounds remain potentially visible.
    #[must_use]
    pub fn classify_aabb(&self, min: [f64; 3], max: [f64; 3]) -> Visibility {
        if !min.into_iter().chain(max).all(f64::is_finite)
            || min.into_iter().zip(max).any(|(lo, hi)| lo > hi)
        {
            return Visibility::Intersecting;
        }
        self.classify(|plane| plane.classify_aabb(min, max))
    }
}
