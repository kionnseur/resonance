//! Directional shadow contracts and opt-in GPU regressions.
use std::time::Duration;

use glam::{Mat4, Vec3};

use crate::{
    Frustum, RenderOutcome, RenderStats, ShadowBias, ShadowCamera, ShadowCameraError, ShadowFilter,
    ShadowStats, ShadowUniform, ShadowVolume, Visibility,
};

fn volume() -> ShadowVolume {
    ShadowVolume::new(Vec3::new(1.0, 2.0, -3.0), 20.0, 12.0, 1.0, 41.0).unwrap()
}

fn near(actual: Vec3, expected: Vec3) {
    assert!(
        (actual - expected).abs().max_element() < 1e-4,
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn light_center_and_depth_planes_use_zero_to_one() {
    let v = volume();
    let camera = ShadowCamera::new(Vec3::new(-1.0, -2.0, -1.0), v).unwrap();
    let vp = camera.view_projection_matrix();
    near(vp.transform_point3(v.center()), Vec3::new(0.0, 0.0, 0.5));
    near(
        vp.transform_point3(camera.position() + camera.direction() * v.near()),
        Vec3::ZERO,
    );
    near(
        vp.transform_point3(camera.position() + camera.direction() * v.far()),
        Vec3::Z,
    );
    assert_eq!(camera.projection_matrix() * camera.view_matrix(), vp);
}

#[test]
fn vertical_and_extreme_finite_light_directions_are_supported() {
    for direction in [
        Vec3::Y,
        -Vec3::Y,
        Vec3::new(0.00001, -1.0, 0.0),
        Vec3::splat(f32::MAX),
        Vec3::new(f32::from_bits(1), 0.0, 0.0),
    ] {
        let camera = ShadowCamera::new(direction, volume()).unwrap();
        assert!(camera.view_projection_matrix().is_finite());
        assert!((camera.direction().length() - 1.0).abs() < 1e-5);
        near(
            camera
                .view_projection_matrix()
                .transform_point3(volume().center()),
            Vec3::new(0.0, 0.0, 0.5),
        );
    }
}

#[test]
fn invalid_camera_inputs_and_collapsed_volumes_are_rejected() {
    assert_eq!(
        ShadowVolume::new(Vec3::splat(f32::NAN), 1.0, 1.0, 1.0, 2.0),
        Err(ShadowCameraError::InvalidCenter)
    );
    assert_eq!(
        ShadowVolume::new(Vec3::ZERO, 0.0, 1.0, 1.0, 2.0),
        Err(ShadowCameraError::InvalidDimensions)
    );
    assert_eq!(
        ShadowVolume::new(Vec3::ZERO, 1.0, 1.0, 2.0, 2.0),
        Err(ShadowCameraError::InvalidDepthRange)
    );
    for direction in [
        Vec3::ZERO,
        Vec3::splat(f32::NAN),
        Vec3::splat(f32::INFINITY),
    ] {
        assert_eq!(
            ShadowCamera::new(direction, volume()).unwrap_err(),
            ShadowCameraError::InvalidDirection
        );
    }
    let tiny = ShadowVolume::new(Vec3::splat(1e9), 1.0, 1.0, 1.0, 2.0).unwrap();
    assert_eq!(
        ShadowCamera::new(-Vec3::Z, tiny).unwrap_err(),
        ShadowCameraError::InvalidMatrix
    );
}

#[test]
fn light_frustum_keeps_caster_outside_main_camera() {
    let light = ShadowCamera::new(
        -Vec3::Z,
        ShadowVolume::new(Vec3::ZERO, 20.0, 20.0, 1.0, 40.0).unwrap(),
    )
    .unwrap();
    let main = Frustum::from_view_projection(
        crate::camera::Camera::new().view_projection_matrix(800, 600),
    )
    .unwrap();
    let min = [7.0, -0.5, -0.5];
    let max = [8.0, 0.5, 0.5];
    assert_eq!(main.classify_aabb(min, max), Visibility::Outside);
    assert_eq!(light.frustum().classify_aabb(min, max), Visibility::Inside);
    assert_eq!(
        light
            .frustum()
            .classify_aabb([30.0, 0.0, 0.0], [31.0, 1.0, 1.0]),
        Visibility::Outside
    );
}

#[test]
fn orthographic_projected_size_scales_with_resolution_not_depth() {
    use crate::{bounds::Aabb, screen_size::projected_size};
    let camera = ShadowCamera::new(
        -Vec3::Z,
        ShadowVolume::new(Vec3::ZERO, 20.0, 20.0, 1.0, 41.0).unwrap(),
    )
    .unwrap();
    let vp = camera.view_projection_matrix();
    for z in [-5.0, 5.0] {
        let bounds = Aabb {
            min: [-1.0, -1.0, z],
            max: [1.0, 1.0, z],
        };
        assert!((projected_size(bounds, vp, 1000, 1000).unwrap() - 100.0).abs() < 1e-4);
        assert!((projected_size(bounds, vp, 2000, 2000).unwrap() - 200.0).abs() < 1e-4);
    }
}

#[test]
fn bias_and_filter_uniform_contract() {
    assert!(ShadowBias::new(-1, 0.0, 0.0).is_err());
    assert!(ShadowBias::new(0, f32::NAN, 0.0).is_err());
    assert!(ShadowBias::new(0, 0.0, f32::INFINITY).is_err());
    assert!(ShadowBias::new(0, 0.0, 0.051).is_err());
    let camera = ShadowCamera::new(-Vec3::Y, volume()).unwrap();
    let uniform = ShadowUniform::with_settings(&camera, ShadowBias::ZERO, ShadowFilter::Hard);
    assert_eq!(
        uniform.view_projection,
        camera.view_projection_matrix().to_cols_array_2d()
    );
    assert_eq!(uniform.enabled, 1);
    assert_eq!(uniform.receiver_bias, 0.0);
    assert_eq!(uniform.filter, 0);
    assert_eq!(ShadowUniform::new(&camera).filter, 1);
    assert_eq!(std::mem::size_of::<ShadowUniform>(), 80);
}

#[test]
fn shadow_stats_are_independent_and_reset_correctly() {
    let mut stats = RenderStats::default();
    let mut frame = ShadowStats {
        enabled: true,
        resolution: 2048,
        ..Default::default()
    };
    frame.visibility.candidates = 5;
    frame.visibility.selected = 2;
    frame.lod.record_primitive(1, 60, 30);
    frame.submission.draw_calls = 2;
    frame.submission.uploaded_bytes = 208;
    frame.camera_time = Duration::from_millis(1);
    frame.debug_draws = 1;
    stats.record_shadow(frame.clone());
    stats.record_shadow(frame);
    stats.record(RenderOutcome::Skipped, Duration::ZERO);
    assert!(stats.last_shadow().unwrap().enabled);
    assert_eq!(stats.shadow_totals().active_frames, 2);
    assert_eq!(stats.shadow_totals().visibility.culled(), 6);
    assert_eq!(stats.shadow_totals().lod.submitted_triangles(), 20);
    assert_eq!(stats.shadow_totals().submission.uploaded_bytes, 416);
    assert_eq!(stats.shadow_totals().camera_time, Duration::from_millis(2));
    assert_eq!(stats.shadow_totals().debug_draws, 2);
    assert!(stats.last_visibility().is_none());
    stats.record_shadow(ShadowStats::default());
    assert!(!stats.last_shadow().unwrap().enabled);
    assert_eq!(stats.shadow_totals().active_frames, 2);
    stats.reset();
    assert!(stats.last_shadow().is_none());
    assert_eq!(stats.shadow_totals().active_frames, 0);
}

#[test]
fn debug_shader_validates_with_naga() {
    let module = naga::front::wgsl::parse_str(crate::shadow_debug::SOURCE).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::default(),
    )
    .validate(&module)
    .unwrap();
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn shadow_lod_history_and_mesh_only_batches_are_independent() {
    use crate::{
        gpu_resource_tests::create_test_device,
        lod::{LodChain, LodState},
        material::{Material, MaterialBinding},
        model::checked_normal_matrix,
        render_batch::RenderBatchBuilder,
        render_object::RenderObject,
        resource_cache::ResourceCache,
        sampler::SamplerConfig,
        uniform::TransformBinding,
    };
    use std::sync::Arc;
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut cache = ResourceCache::new();
        let chain = Arc::new(
            LodChain::new(
                cache.sphere_mesh(&device, 0.5, 32, 16).unwrap(),
                vec![
                    (cache.sphere_mesh(&device, 0.5, 16, 8).unwrap(), 120.0),
                    (cache.sphere_mesh(&device, 0.5, 8, 4).unwrap(), 40.0),
                ],
            )
            .unwrap(),
        );
        let mut history = LodState::default();
        chain.select(&mut history, Some(10.0));
        for (size, level) in [
            (Some(60.0), 0),
            (Some(59.0), 1),
            (Some(20.0), 1),
            (Some(19.0), 2),
            (None, 0),
            (Some(f64::NAN), 0),
        ] {
            assert_eq!(chain.select_shadow(size), level);
            assert_eq!(history.current(), Some(2));
        }
        let texture = cache.white_texture(&device, &queue);
        let sampler = cache.get_sampler(&device, SamplerConfig::default());
        let transform = TransformBinding::create_layout(&device);
        let material = MaterialBinding::create_layout(&device);
        let mut objects: Vec<_> = [Material::MATTE, Material::TOON]
            .into_iter()
            .map(|value| {
                RenderObject::with_affine_matrix(
                    &device,
                    &transform,
                    Arc::clone(&chain),
                    Arc::new(MaterialBinding::new(
                        &device, &material, value, &texture, &sampler,
                    )),
                    (
                        Mat4::IDENTITY,
                        checked_normal_matrix(Mat4::IDENTITY).unwrap(),
                    ),
                )
            })
            .collect();
        let light = ShadowCamera::new(-Vec3::Z, volume()).unwrap();
        for object in &mut objects {
            object.evaluate_lod(Mat4::IDENTITY, 1000, 1000);
            let before = object.current_lod();
            object.shadow_lod(light.view_projection_matrix(), 128);
            assert_eq!(object.current_lod(), before);
        }
        let selected: Vec<_> = objects.iter().map(|object| object.selected(0)).collect();
        let mut builder = RenderBatchBuilder::default();
        assert!(builder.rebuild(&selected));
        assert_eq!(builder.batches().len(), 2);
        assert!(builder.rebuild_shadows(&selected));
        assert_eq!(builder.batches().len(), 1);
        assert_eq!(builder.instances().len(), 2);
        assert!(scope.pop().await.is_none());
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn shadow_pixels_offscreen_caster_pcf_and_empty_pass() {
    use crate::{
        ShadowBinding, ShadowMap, SubmissionPath,
        gpu_resource_tests::{
            create_test_device, render_resolved_pixels, render_resolved_pixels_in_encoder,
        },
        lighting::{AmbientLight, DirectionalLight, LightingBinding, SceneLighting},
        material::{Material, MaterialBinding},
        model::checked_normal_matrix,
        pipeline::{create_instanced_pipeline, create_mesh_pipeline},
        render_object::RenderObject,
        resource_cache::ResourceCache,
        sampler::SamplerConfig,
        shader::create_mesh_shader,
        shadow::{ShadowDrawOptions, ShadowPass},
        uniform::{CameraBinding, CameraUniform, TransformBinding},
    };
    use std::sync::Arc;
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        assert!(ShadowMap::new(&device, 0).is_err());
        assert!(ShadowMap::new(&device, device.limits().max_texture_dimension_2d + 1).is_err());
        let disabled = ShadowBinding::disabled(&device, &queue).unwrap();
        let light = ShadowCamera::new(
            Vec3::new(-1.0, 0.0, -1.0),
            ShadowVolume::new(Vec3::ZERO, 4.0, 4.0, 1.0, 7.0).unwrap(),
        )
        .unwrap();
        let mut shadows = ShadowPass::new(
            &device,
            &light,
            64,
            disabled.sampling_layout(),
            None,
            ShadowBias::ZERO,
        )
        .unwrap();
        assert!(!shadows.binding.resize(&device, 64).unwrap());
        assert!(shadows.binding.resize(&device, 32).unwrap());
        assert!(shadows.binding.resize(&device, 0).is_err());
        assert_eq!(shadows.binding.map().resolution(), 32);
        let transform = TransformBinding::create_layout(&device);
        let material_layout = MaterialBinding::create_layout(&device);
        let lighting_layout = LightingBinding::create_layout(&device);
        let camera_layout = CameraUniform::create_layout(&device);
        let camera = CameraBinding::new(&device, &camera_layout);
        let mut cache = ResourceCache::new();
        let white = cache.white_texture(&device, &queue);
        let sampler = cache.get_sampler(&device, SamplerConfig::default());
        let material = Arc::new(MaterialBinding::new(
            &device,
            &material_layout,
            Material::MATTE,
            &white,
            &sampler,
        ));
        let quad = Arc::new(crate::lod::LodChain::single(
            cache.quad_mesh(&device, 1.0, 1.0).unwrap(),
        ));
        let make = |matrix| {
            RenderObject::with_affine_matrix(
                &device,
                &transform,
                Arc::clone(&quad),
                Arc::clone(&material),
                (matrix, checked_normal_matrix(matrix).unwrap()),
            )
        };
        let receiver = make(Mat4::from_scale_rotation_translation(
            Vec3::new(1.8, 1.8, 1.0),
            glam::Quat::IDENTITY,
            Vec3::new(0.0, 0.0, 0.2),
        ));
        // Entire caster lies to the right of identity clip space; its shadow reaches x = 0.7.
        let caster = make(Mat4::from_cols_array_2d(&[
            [0.4, 0.0, 0.0, 0.0],
            [0.08, 0.6, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [1.3, 0.0, 0.8, 1.0],
        ]));
        let main_frustum = Frustum::from_view_projection(Mat4::IDENTITY).unwrap();
        let bounds = caster.world_bounds().unwrap().aabb;
        assert_eq!(
            main_frustum.classify_aabb(bounds.min, bounds.max),
            Visibility::Outside
        );
        assert_ne!(
            light.frustum().classify_aabb(bounds.min, bounds.max),
            Visibility::Outside
        );
        let lighting = SceneLighting {
            ambient: AmbientLight {
                color: [1.0; 3],
                intensity: 0.2,
            },
            directional: DirectionalLight::new([-1.0, 0.0, -1.0], [1.0; 3], 0.8),
        };
        let lighting_binding = LightingBinding::new(&device, &lighting_layout, lighting);
        lighting_binding.update(&queue, lighting, [0.0, 0.0, 5.0]);
        let shader = create_mesh_shader(&device);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let reference = create_mesh_pipeline(
            &device,
            &shader,
            format,
            &transform,
            &lighting_layout,
            &material_layout,
            disabled.sampling_layout(),
        );
        let instanced = create_instanced_pipeline(
            &device,
            &shader,
            format,
            &camera_layout,
            &lighting_layout,
            &material_layout,
            disabled.sampling_layout(),
        );
        let debug_pipeline =
            crate::shadow_debug::create_pipeline(&device, format, disabled.sampling_layout());
        let selected = [receiver.selected(0)];
        let caster_list = [caster.selected(0)];
        let baseline = render_resolved_pixels(
            &device,
            &queue,
            &reference,
            &lighting_binding,
            &disabled,
            &selected,
            None,
        )
        .await;
        let pixel = |data: &[u8], x: usize, y: usize| data[(y * 64 + x) * 4];
        assert!(pixel(&baseline, 54, 32) > 160);
        let mut hard: Vec<u8> = Vec::new();
        for (use_instances, filter, casters) in [
            (false, ShadowFilter::Hard, caster_list.as_slice()),
            (true, ShadowFilter::Hard, caster_list.as_slice()),
            (true, ShadowFilter::Pcf3x3, caster_list.as_slice()),
            (false, ShadowFilter::Hard, &[][..]),
        ] {
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Chapter 11 shared encoder"),
            });
            let stats = shadows.record(
                &device,
                &queue,
                &mut encoder,
                &light,
                casters,
                ShadowDrawOptions {
                    instancing_enabled: use_instances,
                    filter,
                },
            );
            if casters.is_empty() {
                assert_eq!(stats.path, SubmissionPath::Empty);
                assert_eq!(stats.draw_calls, 0);
            } else {
                assert_eq!(stats.draw_calls, 1);
                assert_eq!(stats.uploaded_bytes, if use_instances { 208 } else { 144 });
            }
            // Exercise the real map viewer on an offscreen color attachment as well.
            let debug = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Shadow debug test"),
                size: wgpu::Extent3d {
                    width: 32,
                    height: 32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            crate::shadow_debug::record(
                &mut encoder,
                &debug.create_view(&Default::default()),
                &debug_pipeline,
                shadows.binding.sampling_bind_group(),
            );
            let pixels = render_resolved_pixels_in_encoder(
                (&device, &queue, encoder),
                if use_instances {
                    &instanced
                } else {
                    &reference
                },
                &lighting_binding,
                &shadows.binding,
                &selected,
                use_instances.then_some(&camera),
            )
            .await;
            if casters.is_empty() {
                assert_eq!(pixels, baseline, "Empty pass must clear previous shadows");
            } else if filter == ShadowFilter::Pcf3x3 {
                assert!(
                    pixels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(baseline.as_chunks::<4>().0)
                        .any(|(a, b)| a[0] > 55 && a[0].saturating_add(5) < b[0] && a[3] == 255),
                    "PCF should produce intermediate visibility"
                );
            } else if use_instances {
                assert!(hard.iter().zip(&pixels).all(|(a, b)| a.abs_diff(*b) <= 1));
            } else {
                assert!(pixel(&pixels, 54, 32).saturating_add(60) < pixel(&baseline, 54, 32));
                assert_eq!(pixel(&pixels, 32, 32), pixel(&baseline, 32, 32));
                hard = pixels;
            }
        }
        assert!(scope.pop().await.is_none());
    });
}
