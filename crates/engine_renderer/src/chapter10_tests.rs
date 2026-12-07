//! CPU contracts and opt-in GPU regression tests for discrete geometry LOD.
use std::{sync::Arc, time::Duration};

use glam::{Mat4, Vec3, camera};

use crate::{
    Frustum, LodStats, RenderOutcome, RenderStats, VisibilityStats,
    bounds::{Aabb, MeshBounds},
    camera::Camera,
    lod::{LodChain, LodState, valid_thresholds},
    mesh_data::{MeshData, MeshIndices},
    procedural::{cuboid, cylinder, uv_sphere},
    screen_size::projected_size,
};

const THRESHOLDS: [f64; 3] = [300.0, 100.0, 30.0];

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-4 * expected.abs().max(1.0),
        "Expected {expected}, got {actual}"
    );
}

fn projection(fov: f32) -> Mat4 {
    camera::rh::proj::directx::perspective(fov.to_radians(), 16.0 / 9.0, 0.1, 100.0)
}

#[test]
fn thresholds_reject_invalid_values_and_order() {
    assert!(valid_thresholds(&[]));
    assert!(valid_thresholds(&THRESHOLDS));
    for thresholds in [
        vec![0.0],
        vec![-1.0],
        vec![f64::NAN],
        vec![f64::INFINITY],
        vec![f64::MAX],
        vec![f64::from_bits(1)],
        vec![10.0, 20.0],
        vec![10.0, 10.0],
    ] {
        assert!(!valid_thresholds(&thresholds));
    }
}

#[test]
fn first_selection_uses_nominal_thresholds() {
    for (size, expected) in [
        (300.0, 0),
        (299.0, 1),
        (100.0, 1),
        (99.0, 2),
        (30.0, 2),
        (29.0, 3),
        (0.0, 3),
    ] {
        let mut state = LodState::default();
        assert_eq!(state.current(), None);
        assert_eq!(state.select(&THRESHOLDS, Some(size)), expected);
        assert_eq!(state.current(), Some(expected));
    }
}

#[test]
fn hysteresis_is_stable_and_supports_large_jumps() {
    let mut state = LodState::default();
    assert_eq!(state.select(&THRESHOLDS, Some(500.0)), 0);
    for size in [300.0, 290.0, 310.0, 270.0] {
        assert_eq!(state.select(&THRESHOLDS, Some(size)), 0);
    }
    assert_eq!(state.select(&THRESHOLDS, Some(269.0)), 1);
    for size in [299.0, 301.0, 329.0] {
        assert_eq!(state.select(&THRESHOLDS, Some(size)), 1);
    }
    assert_eq!(state.select(&THRESHOLDS, Some(331.0)), 0);
    assert_eq!(state.select(&THRESHOLDS, Some(0.0)), 3);
    assert_eq!(state.select(&THRESHOLDS, Some(500.0)), 0);
}

#[test]
fn invalid_projection_refines_and_single_level_is_always_zero() {
    let mut state = LodState::default();
    for invalid in [None, Some(-1.0), Some(f64::NAN), Some(f64::INFINITY)] {
        assert_eq!(state.select(&THRESHOLDS, Some(0.0)), 3);
        assert_eq!(state.select(&THRESHOLDS, invalid), 0);
        assert_eq!(state.current(), Some(0));
    }
    assert_eq!(state.select(&[], Some(0.0)), 0);
}

#[test]
fn histories_are_independent_even_inside_hysteresis_band() {
    let mut a = LodState::default();
    let mut b = LodState::default();
    a.select(&THRESHOLDS, Some(500.0));
    b.select(&THRESHOLDS, Some(200.0));
    assert_eq!(a.select(&THRESHOLDS, Some(300.0)), 0);
    assert_eq!(b.select(&THRESHOLDS, Some(300.0)), 1);
}

#[test]
fn projected_size_matches_planar_geometry_and_resolution() {
    let bounds = Aabb {
        min: [-1.0, -1.0, -10.0],
        max: [1.0, 1.0, -10.0],
    };
    let p = projection(60.0);
    let expected = 1080.0 / (10.0 * (std::f64::consts::PI / 6.0).tan());
    near(projected_size(bounds, p, 1920, 1080).unwrap(), expected);
    near(
        projected_size(bounds, p, 3840, 2160).unwrap(),
        expected * 2.0,
    );
    assert!(projected_size(bounds, projection(90.0), 1920, 1080).unwrap() < expected);
    let farther = Aabb {
        min: [-1.0, -1.0, -20.0],
        max: [1.0, 1.0, -20.0],
    };
    near(
        projected_size(farther, p, 1920, 1080).unwrap(),
        expected / 2.0,
    );
}

#[test]
fn projection_handles_off_axis_depth_and_camera_orientation() {
    let centered = Aabb {
        min: [-1.0, -1.0, -6.0],
        max: [1.0, 1.0, -4.0],
    };
    let off_axis = Aabb {
        min: [9.0, -1.0, -6.0],
        max: [11.0, 1.0, -4.0],
    };
    let p = projection(60.0);
    assert!(
        projected_size(off_axis, p, 1920, 1080).unwrap()
            > projected_size(centered, p, 1920, 1080).unwrap()
    );
    let mut camera = Camera::new();
    let front = Aabb {
        min: [-1.0, -1.0, -2.0],
        max: [1.0, 1.0, -2.0],
    };
    let first =
        projected_size(front, camera.view_projection_matrix(1920, 1080), 1920, 1080).unwrap();
    camera.set_orientation(std::f32::consts::FRAC_PI_2, 0.0);
    let right = Aabb {
        min: [5.0, -1.0, 2.0],
        max: [5.0, 1.0, 4.0],
    };
    near(
        projected_size(right, camera.view_projection_matrix(1920, 1080), 1920, 1080).unwrap(),
        first,
    );
}

#[test]
fn projection_rejects_near_and_invalid_inputs_but_accepts_points() {
    let p = projection(60.0);
    for bounds in [
        Aabb {
            min: [-1.0, -1.0, -1.0],
            max: [1.0, 1.0, -0.05],
        },
        Aabb {
            min: [-1.0, -1.0, -0.1],
            max: [1.0, 1.0, -0.1],
        },
        Aabb {
            min: [0.0; 3],
            max: [1.0; 3],
        },
        Aabb {
            min: [f64::NAN, 0.0, -5.0],
            max: [1.0, 1.0, -4.0],
        },
        Aabb {
            min: [0.0, 0.0, -5.0],
            max: [f64::INFINITY, 1.0, -4.0],
        },
        Aabb {
            min: [2.0, 0.0, -5.0],
            max: [1.0, 1.0, -4.0],
        },
    ] {
        assert!(projected_size(bounds, p, 1920, 1080).is_none());
    }
    let point = Aabb {
        min: [0.0, 0.0, -5.0],
        max: [0.0, 0.0, -5.0],
    };
    assert_eq!(projected_size(point, p, 1920, 1080), Some(0.0));
    assert!(projected_size(point, p, 0, 1080).is_none());
    assert!(projected_size(point, p, 1920, 0).is_none());
    assert!(projected_size(point, Mat4::from_cols_array(&[f32::NAN; 16]), 1920, 1080).is_none());
}

#[test]
fn common_bounds_contain_corners_after_affine_shear() {
    let a = Aabb {
        min: [-1.0; 3],
        max: [1.0; 3],
    };
    let b = Aabb {
        min: [0.0, -2.0, -0.5],
        max: [2.0, 0.0, 1.5],
    };
    let bounds = MeshBounds::from_aabb(a.union(b));
    let matrix = Mat4::from_cols_array_2d(&[
        [2.0, 0.0, 0.0, 0.0],
        [0.75, 0.5, 0.0, 0.0],
        [0.0, 0.25, 1.5, 0.0],
        [1.0, 2.0, -10.0, 1.0],
    ]);
    let world = bounds.transformed(matrix).unwrap();
    for x in [bounds.aabb.min[0], bounds.aabb.max[0]] {
        for y in [bounds.aabb.min[1], bounds.aabb.max[1]] {
            for z in [bounds.aabb.min[2], bounds.aabb.max[2]] {
                let p = matrix
                    .transform_point3(Vec3::new(x as f32, y as f32, z as f32))
                    .to_array()
                    .map(f64::from);
                for ((value, min), max) in p.into_iter().zip(world.aabb.min).zip(world.aabb.max) {
                    assert!(value >= min - 1e-6 && value <= max + 1e-6);
                }
                let distance = p
                    .into_iter()
                    .zip(world.sphere.center)
                    .map(|(a, b)| (a - b).powi(2))
                    .sum::<f64>()
                    .sqrt();
                assert!(distance <= world.sphere.radius + 1e-6);
            }
        }
    }
    assert!(projected_size(world.aabb, projection(60.0), 1920, 1080).unwrap() > 0.0);
}

fn triangles(mesh: &MeshData) -> usize {
    match mesh.indices() {
        MeshIndices::U16(indices) => indices.len() / 3,
        MeshIndices::U32(indices) => indices.len() / 3,
    }
}

#[test]
fn procedural_demo_triangle_counts_match_the_documentation() {
    for (segments, stacks, expected) in [(32, 16, 960), (16, 8, 224), (8, 4, 48)] {
        assert_eq!(
            triangles(&uv_sphere(0.5, segments, stacks).unwrap()),
            expected
        );
        assert_eq!(
            triangles(&cylinder(0.25, 0.8, segments).unwrap()),
            segments as usize * 4
        );
    }
    assert_eq!(triangles(&cuboid(0.8, 0.2, 0.8).unwrap()), 12);
}

#[test]
fn lod_stats_accumulate_weighted_geometry_and_reset() {
    let mut stats = RenderStats::default();
    let mut a = LodStats {
        evaluated: 1,
        transitions: 1,
        selection_time: Duration::from_millis(2),
        ..Default::default()
    };
    a.record_primitive(2, 300, 60);
    let mut b = LodStats::default();
    b.record_primitive(0, 30, 30);
    stats.record_lod(a);
    stats.record_lod(b);
    stats.record(RenderOutcome::Skipped, Duration::ZERO);
    let totals = stats.lod_totals();
    assert_eq!(totals.frames, 2);
    assert_eq!(totals.levels, [1, 0, 1]);
    assert_eq!((totals.evaluated, totals.transitions), (1, 1));
    assert_eq!(
        (totals.reference_triangles(), totals.submitted_triangles()),
        (110, 30)
    );
    near(totals.reduction_ratio().unwrap(), 80.0 / 110.0);
    assert_eq!(totals.selection_time, Duration::from_millis(2));
    assert_eq!(stats.last_lod().unwrap().levels, [1]);
    stats.reset();
    assert!(stats.last_lod().is_none());
    assert_eq!(stats.lod_totals(), &LodStats::default());
    assert!(stats.lod_totals().reduction_ratio().is_none());
    let mut more = LodStats::default();
    more.record_primitive(1, 30, 60);
    assert_eq!(more.reduction_ratio(), Some(-1.0));
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn composite_lod_resolution_preserves_bounds_history_and_batches() {
    use crate::{
        demo_scene::create_performance_model,
        gpu_resource_tests::create_test_device,
        material::MaterialBinding,
        model::ModelInstance,
        render_batch::RenderBatchBuilder,
        renderer::{resolve_lod_objects, select_render_objects},
        resource_cache::ResourceCache,
        uniform::TransformBinding,
    };
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let layout = TransformBinding::create_layout(&device);
        let material = MaterialBinding::create_layout(&device);
        let mut cache = ResourceCache::new();
        let model = Arc::new(create_performance_model(
            &device, &queue, &material, &mut cache,
        ));
        assert_eq!(cache.live_mesh_count(), 7);
        let root = Mat4::from_translation(Vec3::new(0.0, -0.5, -30.0));
        let mut instance = ModelInstance::new(&device, &layout, Arc::clone(&model), root).unwrap();
        let mut other = ModelInstance::new(&device, &layout, Arc::clone(&model), root).unwrap();
        let bounds = instance.world_aabb();
        let p = projection(60.0);
        let mut stats = LodStats::default();
        let selected = resolve_lod_objects(
            instance.objects_mut().iter_mut().collect(),
            true,
            p,
            1920,
            1080,
            &mut stats,
        );
        assert_eq!(stats.evaluated, 2);
        assert_eq!(stats.transitions, 0);
        assert_eq!(stats.levels.iter().sum::<u64>(), 3);
        assert_eq!(stats.reference_triangles(), 1100);
        assert!(stats.submitted_triangles() < 1100);
        let mut builder = RenderBatchBuilder::default();
        let other_selected: Vec<_> = other
            .objects()
            .iter()
            .map(|object| object.selected(object.preview_lod(p, 1920, 1080)))
            .collect();
        let combined: Vec<_> = selected.iter().chain(&other_selected).copied().collect();
        assert!(builder.rebuild(&combined));
        assert_eq!(builder.batches().len(), 3);
        assert_eq!(builder.instances().len(), 6);
        for (a, b) in selected.iter().zip(&other_selected) {
            assert_eq!(a.resource_identity(), b.resource_identity());
        }
        assert_eq!(instance.world_aabb(), bounds);
        assert!(
            other
                .objects()
                .iter()
                .all(|object| object.current_lod().is_none())
        );
        let previous = instance.objects()[2].current_lod();
        instance
            .set_root(Mat4::from_translation(Vec3::new(0.0, -0.5, -3.0)))
            .unwrap();
        assert_eq!(instance.objects()[2].current_lod(), previous);
        let mut forced = LodStats::default();
        let selected = resolve_lod_objects(
            instance.objects_mut().iter_mut().collect(),
            false,
            p,
            1920,
            1080,
            &mut forced,
        );
        assert_eq!(selected.len(), 3);
        assert_eq!(forced.levels, [3]);
        assert_eq!(forced.evaluated, 0);
        assert_eq!(forced.transitions, 0);
        assert_eq!(forced.submitted_triangles(), 1100);
        assert_eq!(instance.objects()[2].current_lod(), previous);
        let mut refined = LodStats::default();
        let selected = resolve_lod_objects(
            instance.objects_mut().iter_mut().collect(),
            true,
            p,
            1920,
            1080,
            &mut refined,
        );
        assert_eq!(selected.len(), 3);
        assert_eq!(refined.levels, [3]);
        assert_eq!(refined.transitions, 2);
        assert_eq!(refined.submitted_triangles(), 1100);
        other
            .set_root(Mat4::from_translation(Vec3::new(1000.0, 0.0, -30.0)))
            .unwrap();
        let frustum = Frustum::from_view_projection(p).unwrap();
        let mut visibility = VisibilityStats::default();
        let mut empty = [];
        let aggregate = other.world_aabb();
        let retained = select_render_objects(
            empty.iter_mut(),
            std::iter::once((aggregate, other.objects_mut().iter_mut())),
            true,
            Some(&frustum),
            &mut visibility,
        );
        assert!(retained.is_empty());
        assert_eq!(visibility.aggregate_rejected, 3);
        let mut rejected = LodStats::default();
        assert!(resolve_lod_objects(retained, true, p, 1920, 1080, &mut rejected).is_empty());
        assert_eq!(rejected.evaluated, 0);
        assert!(
            other
                .objects()
                .iter()
                .all(|object| object.current_lod().is_none())
        );
        drop(model);
        assert_eq!(cache.live_mesh_count(), 7);
        drop(instance);
        drop(other);
        assert_eq!(cache.live_mesh_count(), 0);
        assert!(scope.pop().await.is_none());
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn alternative_mesh_identity_and_pixels_match_both_submission_paths() {
    use crate::{
        gpu_resource_tests::{create_test_device, render_resolved_pixels},
        lighting::{LightingBinding, SceneLighting},
        material::{Material, MaterialBinding},
        model::checked_normal_matrix,
        pipeline::{create_instanced_pipeline, create_mesh_pipeline},
        render_batch::RenderBatchBuilder,
        render_object::RenderObject,
        resource_cache::ResourceCache,
        sampler::SamplerConfig,
        shader::create_mesh_shader,
        uniform::{CameraBinding, CameraUniform, TransformBinding},
    };
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let transform = TransformBinding::create_layout(&device);
        let camera_layout = CameraUniform::create_layout(&device);
        let material_layout = MaterialBinding::create_layout(&device);
        let lighting_layout = LightingBinding::create_layout(&device);
        let mut cache = ResourceCache::new();
        let fine = cache.sphere_mesh(&device, 0.5, 32, 16).unwrap();
        let coarse = cache.sphere_mesh(&device, 0.6, 8, 4).unwrap();
        assert!(LodChain::new(Arc::clone(&fine), vec![(Arc::clone(&coarse), 0.0)]).is_none());
        let chain =
            Arc::new(LodChain::new(Arc::clone(&fine), vec![(Arc::clone(&coarse), 100.0)]).unwrap());
        assert_eq!(
            chain.bounds().aabb,
            fine.bounds().aabb.union(coarse.bounds().aabb)
        );
        assert_eq!(LodChain::single(Arc::clone(&fine)).bounds(), fine.bounds());
        let texture = cache.white_texture(&device, &queue);
        let sampler = cache.get_sampler(&device, SamplerConfig::default());
        let material = Arc::new(MaterialBinding::new(
            &device,
            &material_layout,
            Material::MATTE,
            &texture,
            &sampler,
        ));
        let objects: Vec<_> = [-0.5, 0.0, 0.5]
            .into_iter()
            .map(|x| {
                let matrix = Mat4::from_scale_rotation_translation(
                    Vec3::splat(0.35),
                    glam::Quat::IDENTITY,
                    Vec3::new(x, 0.0, 0.5),
                );
                RenderObject::with_affine_matrix(
                    &device,
                    &transform,
                    Arc::clone(&chain),
                    Arc::clone(&material),
                    (matrix, checked_normal_matrix(matrix).unwrap()),
                )
            })
            .collect();
        let selected = [
            objects[0].selected(1),
            objects[1].selected(0),
            objects[2].selected(1),
        ];
        assert_eq!(selected[0].mesh().index_count(), 144);
        assert_eq!(selected[1].mesh().index_count(), 2880);
        let mut builder = RenderBatchBuilder::default();
        assert!(builder.rebuild(&selected));
        assert_eq!(builder.batches().len(), 2);
        assert_eq!(builder.batches()[0].instances, 0..2);
        assert_eq!(builder.batches()[1].instances, 2..3);
        let lighting = SceneLighting::default();
        let light = LightingBinding::new(&device, &lighting_layout, lighting);
        light.update(&queue, lighting, [0.0, 0.0, 5.0]);
        let camera = CameraBinding::new(&device, &camera_layout);
        let shader = create_mesh_shader(&device);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let shadows = crate::ShadowBinding::disabled(&device, &queue).unwrap();
        let reference = create_mesh_pipeline(
            &device,
            &shader,
            format,
            &transform,
            &lighting_layout,
            &material_layout,
            shadows.sampling_layout(),
        );
        let instanced = create_instanced_pipeline(
            &device,
            &shader,
            format,
            &camera_layout,
            &lighting_layout,
            &material_layout,
            shadows.sampling_layout(),
        );
        let expected = render_resolved_pixels(
            &device, &queue, &reference, &light, &shadows, &selected, None,
        )
        .await;
        let actual = render_resolved_pixels(
            &device,
            &queue,
            &instanced,
            &light,
            &shadows,
            &selected,
            Some(&camera),
        )
        .await;
        assert_eq!(expected.len(), actual.len());
        assert!(
            expected
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| *pixel != [255, 0, 255, 255])
        );
        for (a, b) in expected.iter().zip(actual) {
            assert!(a.abs_diff(b) <= 1, "Offscreen LOD pixel mismatch");
        }
        let all_reference: Vec<_> = objects.iter().map(|object| object.selected(0)).collect();
        let detailed = render_resolved_pixels(
            &device,
            &queue,
            &reference,
            &light,
            &shadows,
            &all_reference,
            None,
        )
        .await;
        assert_ne!(
            detailed, expected,
            "Alternative geometry must affect rendered pixels"
        );
        assert!(scope.pop().await.is_none());
    });
}
