//! CPU regression tests for visibility and its numerical contracts.
use std::time::Duration;

use glam::{Mat4, Vec3};

use crate::{
    Frustum, Plane, RenderOutcome, RenderStats, Visibility, VisibilityStats, bounds::Aabb,
    camera::Camera,
};

fn canonical() -> Frustum {
    Frustum::from_view_projection(Mat4::IDENTITY).unwrap()
}

#[test]
fn plane_normalizes_all_coefficients() {
    for scale in [1e-200, 1.0, 1e200] {
        let plane =
            Plane::from_coefficients([3.0 * scale, 4.0 * scale, 0.0, -10.0 * scale]).unwrap();
        assert!((plane.normal()[0] - 0.6).abs() < 1e-12);
        assert!((plane.normal()[1] - 0.8).abs() < 1e-12);
        assert!((plane.offset() + 2.0).abs() < 1e-12);
        assert!((plane.signed_distance([0.0, 5.0, 0.0]) - 2.0).abs() < 1e-12);
    }
}

#[test]
fn invalid_planes_and_matrices_are_rejected() {
    assert!(Plane::from_coefficients([0.0, 0.0, 0.0, 1.0]).is_none());
    assert!(Plane::from_coefficients([f64::NAN, 1.0, 0.0, 0.0]).is_none());
    assert!(Plane::from_coefficients([1e-300, 0.0, 0.0, 1e300]).is_none());
    assert!(Frustum::from_view_projection(Mat4::from_cols_array_2d(&[[0.0; 4]; 4])).is_none());
    assert!(Frustum::from_view_projection(Mat4::from_cols_array_2d(&[[f32::NAN; 4]; 4])).is_none());
}

#[test]
fn canonical_planes_and_boundaries() {
    let frustum = canonical();
    let normals = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    for (plane, normal) in frustum.planes().iter().zip(normals) {
        assert_eq!(plane.normal(), normal);
    }
    assert_eq!(frustum.classify_point([0.0, 0.0, 0.5]), Visibility::Inside);
    for point in [
        [-1.0, 0.0, 0.5],
        [1.0, 0.0, 0.5],
        [0.0, -1.0, 0.5],
        [0.0, 1.0, 0.5],
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    ] {
        assert_eq!(frustum.classify_point(point), Visibility::Intersecting);
    }
    for point in [
        [-2.0, 0.0, 0.5],
        [2.0, 0.0, 0.5],
        [0.0, -2.0, 0.5],
        [0.0, 2.0, 0.5],
        [0.0, 0.0, -0.5],
        [0.0, 0.0, 2.0],
    ] {
        assert_eq!(frustum.classify_point(point), Visibility::Outside);
    }
}

#[test]
fn sphere_and_box_tangency_and_invalid_inputs() {
    let f = canonical();
    assert_eq!(f.classify_sphere([0.0, 0.0, 0.5], 0.2), Visibility::Inside);
    assert_eq!(
        f.classify_sphere([1.25, 0.0, 0.5], 0.25),
        Visibility::Intersecting
    );
    assert_eq!(
        f.classify_sphere([1.5, 0.0, 0.5], 0.25),
        Visibility::Outside
    );
    assert_eq!(
        f.classify_aabb([-0.2, -0.2, 0.2], [0.2, 0.2, 0.8]),
        Visibility::Inside
    );
    assert_eq!(
        f.classify_aabb([1.0, -0.2, 0.2], [1.5, 0.2, 0.8]),
        Visibility::Intersecting
    );
    assert_eq!(
        f.classify_aabb([1.1, -0.2, 0.2], [1.5, 0.2, 0.8]),
        Visibility::Outside
    );
    assert_eq!(f.classify_point([f64::NAN; 3]), Visibility::Intersecting);
    assert_eq!(f.classify_sphere([0.0; 3], -1.0), Visibility::Intersecting);
    assert_eq!(
        f.classify_sphere([0.0; 3], f64::INFINITY),
        Visibility::Intersecting
    );
    assert_eq!(
        f.classify_aabb([2.0; 3], [1.0; 3]),
        Visibility::Intersecting
    );
    assert_eq!(
        f.classify_aabb([0.0; 3], [f64::INFINITY; 3]),
        Visibility::Intersecting
    );
    assert_eq!(
        f.classify_point([1.0 + 1e-7, 0.0, 0.5]),
        Visibility::Intersecting
    );
}

#[test]
fn camera_planes_agree_with_homogeneous_clip_coordinates() {
    let mut camera = Camera::new();
    camera.set_orientation(0.7, -0.3);
    camera.move_local([1.0, 0.0, 1.0], 5.0);
    for (width, height) in [(640, 480), (480, 640), (1920, 1080)] {
        let vp = camera.view_projection_matrix(width, height);
        let f = Frustum::from_view_projection(vp).unwrap();
        for x in -12..=12 {
            for z in -12..=12 {
                let p = Vec3::new(x as f32 * 2.1, 0.7, z as f32 * 2.3);
                let q = (vp * p.extend(1.0)).to_array();
                let [x, y, z, w] = q;
                let margins = [w + x, w - x, w + y, w - y, z, w - z];
                let actual = f.classify_point(p.to_array().map(f64::from));
                if margins.iter().all(|&m| m > 0.01) {
                    assert_ne!(actual, Visibility::Outside);
                } else if margins.iter().any(|&m| m < -0.01) {
                    assert_ne!(actual, Visibility::Inside);
                }
            }
        }
    }
}

#[test]
fn aggregate_classification_is_consistent_with_contained_leaves() {
    let f = canonical();
    for x in -25..=25 {
        for y in -25..=25 {
            let center = [f64::from(x) * 0.11, f64::from(y) * 0.13, 0.5];
            let a = Aabb {
                min: center.map(|v| v - 0.1),
                max: center.map(|v| v + 0.1),
            };
            let b = Aabb {
                min: [center[0] + 0.15, center[1] - 0.2, 0.3],
                max: [center[0] + 0.4, center[1] + 0.3, 0.7],
            };
            let parent = a.union(b);
            let result = f.classify_aabb(parent.min, parent.max);
            for child in [a, b] {
                let leaf = f.classify_aabb(child.min, child.max);
                if result != Visibility::Intersecting {
                    assert_eq!(leaf, result);
                }
            }
        }
    }
}

#[test]
fn visibility_stats_exclude_skipped_attempts_and_reset() {
    let mut stats = RenderStats::default();
    assert!(stats.last_visibility().is_none());
    assert_eq!(stats.average_selection_time(), None);
    assert_eq!(stats.visibility_totals().culling_ratio(), None);
    for (candidates, selected, ms) in [(100, 25, 2), (200, 125, 4)] {
        stats.record_visibility(VisibilityStats {
            candidates,
            selected,
            draw_calls: selected,
            uniform_uploads: selected,
            selection_time: Duration::from_millis(ms),
            ..Default::default()
        });
        stats.record(RenderOutcome::Presented, Duration::from_millis(8));
    }
    stats.record(RenderOutcome::Skipped, Duration::from_millis(1));
    assert_eq!(stats.visibility_frames(), 2);
    assert_eq!(stats.attempts(), 3);
    assert_eq!(stats.last_visibility().unwrap().selected, 125);
    assert_eq!(stats.visibility_totals().culled(), 150);
    assert_eq!(stats.visibility_totals().culling_ratio(), Some(0.5));
    assert_eq!(
        stats.average_selection_time(),
        Some(Duration::from_millis(3))
    );
    stats.reset();
    assert_eq!(stats.visibility_frames(), 0);
    assert!(stats.last_visibility().is_none());
}

#[test]
fn affine_bounds_preserve_visible_vertices_under_shear() {
    let data = crate::procedural::cuboid(1.0, 1.0, 1.0).unwrap();
    let f = canonical();
    for i in -20..=20 {
        let matrix = Mat4::from_cols_array_2d(&[
            [0.6, 0.0, 0.0, 0.0],
            [0.4, 0.5, 0.0, 0.0],
            [0.1, 0.2, 0.4, 0.0],
            [i as f32 * 0.1, 0.0, 0.5, 1.0],
        ]);
        let bounds = data.bounds().transformed(matrix).unwrap();
        for vertex in data.vertices() {
            let point = matrix
                .transform_point3(Vec3::from_array(vertex.position))
                .to_array()
                .map(f64::from);
            if f.classify_point(point) == Visibility::Inside {
                assert_ne!(
                    f.classify_aabb(bounds.aabb.min, bounds.aabb.max),
                    Visibility::Outside
                );
                assert_ne!(
                    f.classify_sphere(bounds.sphere.center, bounds.sphere.radius),
                    Visibility::Outside
                );
            }
        }
    }
}
