//! Conservative bounds for linear blend skinning, using the uploaded palette.
use std::collections::BTreeMap;

use glam::Mat4;

use crate::{
    animation::SkinGeometry,
    bounds::{Aabb, MeshBounds},
};

// Deliberately generous guard for f32 weight normalization, matrix blending,
// matrix-vector products, and possible fused operations on the GPU.
const ROUNDING_GUARD: f64 = 128.0 * f32::EPSILON as f64;
const SAFE_MAGNITUDE: f64 = f32::MAX as f64 / 128.0;

/// Sparse boxes indexed by palette slot, in original mesh coordinates.
/// Independent of the actual skin mapping and shared across instances.
pub(crate) struct JointBounds {
    boxes: Vec<(usize, Aabb)>,
    max_position: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct ModelSpaceBounds {
    bounds: MeshBounds,
    magnitude: f64,
}

impl JointBounds {
    pub(crate) fn new(geometry: &SkinGeometry) -> Option<Self> {
        if geometry.positions().is_empty()
            || geometry.positions().len() != geometry.vertices().len()
        {
            return None;
        }
        let mut boxes = BTreeMap::<usize, Aabb>::new();
        let mut max_position = 1.0_f64;
        for (&position, influence) in geometry.positions().iter().zip(geometry.vertices()) {
            if !position.iter().all(|v| v.is_finite())
                || influence
                    .weights
                    .iter()
                    .any(|w| !w.is_finite() || !(0.0..=1.0).contains(w))
                || (influence
                    .weights
                    .iter()
                    .copied()
                    .map(f64::from)
                    .sum::<f64>()
                    - 1.0)
                    .abs()
                    > 8.0 * f32::EPSILON as f64
            {
                return None;
            }
            let position = position.map(f64::from);
            max_position = position.iter().fold(max_position, |m, v| m.max(v.abs()));
            let point = Aabb {
                min: position,
                max: position,
            };
            for (slot, weight) in influence.joints.into_iter().zip(influence.weights) {
                if weight > 0.0 {
                    boxes
                        .entry(usize::from(slot))
                        .and_modify(|bounds| *bounds = bounds.union(point))
                        .or_insert(point);
                }
            }
        }
        (!boxes.is_empty()).then(|| Self {
            boxes: boxes.into_iter().collect(),
            max_position,
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.boxes.len()
    }

    pub(crate) fn evaluate(&self, palette: &[[[f32; 4]; 4]]) -> Option<ModelSpaceBounds> {
        let mut aggregate: Option<Aabb> = None;
        let mut max_coefficient = 1.0_f64;
        for &(slot, bounds) in &self.boxes {
            let columns = palette.get(slot)?;
            max_coefficient = max_coefficient.max(max_abs(columns));
            let transformed = MeshBounds::from_aabb(bounds)
                .transformed(Mat4::from_cols_array_2d(columns))?
                .aabb;
            aggregate = Some(aggregate.map_or(transformed, |a| a.union(transformed)));
        }
        // Bound absolute intermediate products, not just final coordinates:
        // a small result can hide cancellation between very large terms.
        let magnitude = 16.0 * max_coefficient * self.max_position;
        if !magnitude.is_finite() || magnitude > SAFE_MAGNITUDE {
            return None;
        }
        Some(ModelSpaceBounds {
            bounds: padded(aggregate?, magnitude)?,
            magnitude,
        })
    }
}

impl ModelSpaceBounds {
    pub(crate) fn to_world(self, root: Mat4) -> Option<MeshBounds> {
        let columns = root.to_cols_array_2d();
        let linear = columns[..3]
            .iter()
            .flatten()
            .fold(1.0_f64, |m, &v| m.max(f64::from(v).abs()));
        let translation = columns[3]
            .iter()
            .fold(1.0_f64, |m, &v| m.max(f64::from(v).abs()));
        let magnitude = 8.0 * (self.magnitude * linear + translation);
        // Covers the root multiply, including the slightly non-unit homogeneous
        // coordinate after blending normalized f32 weights.
        padded(self.bounds.transformed(root)?.aabb, magnitude)
    }
}

fn max_abs(columns: &[[f32; 4]; 4]) -> f64 {
    columns
        .iter()
        .flatten()
        .fold(0.0_f64, |m, &v| m.max(f64::from(v).abs()))
}

fn padded(aabb: Aabb, magnitude: f64) -> Option<MeshBounds> {
    if !magnitude.is_finite() || magnitude > SAFE_MAGNITUDE {
        return None;
    }
    let margin = 1.0e-5 + ROUNDING_GUARD * magnitude;
    let aabb = Aabb {
        min: aabb.min.map(|v| v - margin),
        max: aabb.max.map(|v| v + margin),
    };
    aabb.min
        .iter()
        .chain(&aabb.max)
        .all(|v| v.is_finite())
        .then(|| MeshBounds::from_aabb(aabb))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::SkinVertex;
    use glam::{Vec3, Vec4};

    fn geometry() -> SkinGeometry {
        SkinGeometry {
            positions: vec![[0.0, -0.25, 0.0], [1.0, 0.25, 0.0], [2.0, 0.25, 0.0]],
            vertices: vec![
                SkinVertex {
                    joints: [0, 1, 0, 0],
                    weights: [1.0, 0.0, 0.0, 0.0],
                },
                SkinVertex {
                    joints: [0, 1, 0, 0],
                    weights: [0.37, 0.63, 0.0, 0.0],
                },
                SkinVertex {
                    joints: [0, 1, 0, 0],
                    weights: [0.0, 1.0, 0.0, 0.0],
                },
            ],
            max_joint_slot: 1,
        }
    }

    fn assert_contains(aabb: Aabb, world: Vec4) {
        for ((value, min), max) in world.to_array()[..3]
            .iter()
            .copied()
            .zip(aabb.min)
            .zip(aabb.max)
        {
            assert!(f64::from(value) >= min && f64::from(value) <= max);
        }
    }

    #[test]
    fn bounds_contain_cpu_skinning_with_shear_and_nonuniform_scale() {
        let geometry = geometry();
        let boxes = JointBounds::new(&geometry).unwrap();
        assert_eq!(boxes.len(), 2);
        let root = Mat4::from_cols(
            Vec4::new(1.0, 0.3, 0.0, 0.0),
            Vec4::new(0.5, 2.0, 0.0, 0.0),
            Vec4::Z,
            Vec4::new(-3.0, 1.0, 0.0, 1.0),
        );
        for i in 0..=180 {
            let p = Mat4::from_translation(Vec3::new(1.0, 0.25, 0.0))
                * Mat4::from_rotation_z((i as f32).to_radians())
                * Mat4::from_translation(-Vec3::X);
            let palette = crate::skinning::encode_palette(&[Mat4::IDENTITY, p]);
            let bounds = boxes.evaluate(&palette).unwrap().to_world(root).unwrap();
            for (&position, skin) in geometry.positions().iter().zip(geometry.vertices()) {
                let mut matrix = Mat4::ZERO;
                for (joint, weight) in skin.joints.into_iter().zip(skin.weights) {
                    matrix += Mat4::from_cols_array_2d(&palette[usize::from(joint)]) * weight;
                }
                let world = root * (matrix * Vec3::from_array(position).extend(1.0));
                assert_contains(bounds.aabb, world);
            }
        }
    }

    #[test]
    fn imported_fixture_bounds_cover_every_skinned_vertex_across_the_clip() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/models/chapter12_skin_fixture.glb");
        let animation = crate::load_gltf_animation(&path).unwrap();
        let root = Mat4::from_cols(
            Vec4::new(0.8, 0.1, 0.2, 0.0),
            Vec4::new(0.4, 1.2, 0.0, 0.0),
            Vec4::new(0.0, 0.0, 1.0, 0.0),
            Vec4::new(-4.0, 3.0, 2.0, 1.0),
        );
        for primitive in animation.primitives() {
            let Some(skin) = &primitive.skinning else {
                continue;
            };
            let boxes = JointBounds::new(&skin.geometry).unwrap();
            for i in 0..=200 {
                let pose = animation.clips()[0].sample(f64::from(i) / 100.0).unwrap();
                let palette = animation.skins()[skin.skin]
                    .skin
                    .compute_palette(&pose)
                    .unwrap();
                let bounds = boxes
                    .evaluate(&crate::skinning::encode_palette(&palette))
                    .unwrap()
                    .to_world(root)
                    .unwrap();
                for (&position, influence) in skin
                    .geometry
                    .positions()
                    .iter()
                    .zip(skin.geometry.vertices())
                {
                    let p = Vec3::from_array(position).extend(1.0);
                    // Independent position-first LBS reference in real arithmetic
                    // as approximated by f32, rather than matrix-first blending.
                    let mut skinned = Vec4::ZERO;
                    for (joint, weight) in influence.joints.into_iter().zip(influence.weights) {
                        skinned += (palette[usize::from(joint)] * p) * weight;
                    }
                    assert_contains(bounds.aabb, root * skinned);
                }
            }
        }
    }

    #[test]
    fn sparse_slots_ignore_zero_weights_and_uncertain_bounds_are_unavailable() {
        let mut geometry = geometry();
        geometry.vertices[0].joints[1] = 900;
        let boxes = JointBounds::new(&geometry).unwrap();
        assert_eq!(boxes.len(), 2);
        assert!(
            boxes
                .evaluate(&[Mat4::IDENTITY.to_cols_array_2d()])
                .is_none()
        );
        let huge = Mat4::from_translation(Vec3::new(f32::MAX / 2.0, 0.0, 0.0));
        assert!(
            boxes
                .evaluate(&crate::skinning::encode_palette(&[Mat4::IDENTITY, huge]))
                .is_none()
        );
        let model = boxes
            .evaluate(&crate::skinning::encode_palette(&[Mat4::IDENTITY; 2]))
            .unwrap();
        assert!(model.to_world(huge).is_none());
        geometry.vertices[0].weights = [0.0; 4];
        assert!(JointBounds::new(&geometry).is_none());
    }
}
