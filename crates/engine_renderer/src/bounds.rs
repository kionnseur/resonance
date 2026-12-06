use glam::Mat4;

use crate::geometry::Vertex;

/// Axis-aligned bounding box, expressed in meters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Aabb {
    pub(crate) min: [f64; 3],
    pub(crate) max: [f64; 3],
}

impl Aabb {
    /// Smallest axis-aligned box containing both input boxes.
    pub(crate) fn union(self, other: Self) -> Self {
        Self {
            min: std::array::from_fn(|axis| self.min[axis].min(other.min[axis])),
            max: std::array::from_fn(|axis| self.max[axis].max(other.max[axis])),
        }
    }

    fn center(self) -> [f64; 3] {
        std::array::from_fn(|axis| (self.min[axis] + self.max[axis]) * 0.5)
    }

    fn half_extents(self) -> [f64; 3] {
        std::array::from_fn(|axis| (self.max[axis] - self.min[axis]) * 0.5)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BoundingSphere {
    pub(crate) center: [f64; 3],
    pub(crate) radius: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MeshBounds {
    pub(crate) aabb: Aabb,
    pub(crate) sphere: BoundingSphere,
}

impl MeshBounds {
    /// Construct a conservative sphere enclosing the entire input box.
    pub(crate) fn from_aabb(aabb: Aabb) -> Self {
        let radius = aabb
            .half_extents()
            .into_iter()
            .map(|value| value * value)
            .sum::<f64>()
            .sqrt();
        Self {
            aabb,
            sphere: BoundingSphere {
                center: aabb.center(),
                radius,
            },
        }
    }

    /// Call only after validating that vertices are nonempty and finite.
    pub(crate) fn from_vertices(vertices: &[Vertex]) -> Self {
        let first = vertices[0].position.map(f64::from);
        let mut min = first;
        let mut max = first;
        for vertex in vertices {
            for (axis, coordinate) in vertex.position.into_iter().enumerate() {
                let coordinate = f64::from(coordinate);
                min[axis] = min[axis].min(coordinate);
                max[axis] = max[axis].max(coordinate);
            }
        }
        let aabb = Aabb { min, max };
        let center = aabb.center();
        let mut radius_squared = 0.0_f64;
        for vertex in vertices {
            let distance_squared: f64 = vertex
                .position
                .into_iter()
                .zip(center)
                .map(|(coordinate, origin)| (f64::from(coordinate) - origin).powi(2))
                .sum();
            radius_squared = radius_squared.max(distance_squared);
        }
        Self {
            aabb,
            sphere: BoundingSphere {
                center,
                radius: radius_squared.sqrt(),
            },
        }
    }

    /// Transform local bounds using an affine model matrix, never a projection matrix.
    /// Return None for non-finite or non-affine matrices.
    pub(crate) fn transformed(self, model: Mat4) -> Option<Self> {
        let columns = model.to_cols_array_2d().map(|column| column.map(f64::from));
        if !columns.iter().flatten().all(|value| value.is_finite())
            || columns[0][3] != 0.0
            || columns[1][3] != 0.0
            || columns[2][3] != 0.0
            || columns[3][3] != 1.0
        {
            return None;
        }
        let transform_point = |point: [f64; 3]| -> [f64; 3] {
            std::array::from_fn(|row| {
                columns[3][row]
                    + (0..3)
                        .map(|col| columns[col][row] * point[col])
                        .sum::<f64>()
            })
        };
        // Transform the box center and multiply its half-extents by |linear part|.
        let center = transform_point(self.aabb.center());
        let local_extents = self.aabb.half_extents();
        let extents: [f64; 3] = std::array::from_fn(|row| {
            (0..3)
                .map(|col| columns[col][row].abs() * local_extents[col])
                .sum()
        });
        let aabb = Aabb {
            min: std::array::from_fn(|axis| center[axis] - extents[axis]),
            max: std::array::from_fn(|axis| center[axis] + extents[axis]),
        };

        // The largest absolute row sum of A^T A bounds its largest eigenvalue.
        // For orthogonal TRS axes this reduces to the largest squared scale.
        // Unlike a maximum column length, it remains conservative under shear.
        let mut max_row_sum = 0.0_f64;
        for i in 0..3 {
            let row_sum: f64 = (0..3)
                .map(|j| {
                    (0..3)
                        .map(|row| columns[i][row] * columns[j][row])
                        .sum::<f64>()
                        .abs()
                })
                .sum();
            max_row_sum = max_row_sum.max(row_sum);
        }
        Some(Self {
            aabb,
            sphere: BoundingSphere {
                center: transform_point(self.sphere.center),
                radius: self.sphere.radius * max_row_sum.sqrt(),
            },
        })
    }
}
