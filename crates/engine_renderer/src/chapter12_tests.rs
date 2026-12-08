//! Consolidation of the original humanoid asset and the CPU/GPU contract.

use std::path::PathBuf;

use glam::{Mat4, Vec3};

fn humanoid_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/chapter12_humanoid.glb")
}

#[test]
fn humanoid_clips_are_loopable_and_bind_palette_is_identity() {
    let data = crate::load_gltf_animation(&humanoid_path()).unwrap();
    assert_eq!(data.skeleton().nodes().len(), 16);
    assert_eq!(data.skins().len(), 1);
    assert_eq!(data.skins()[0].skin.joints().len(), 15);
    assert_eq!(data.primitives().len(), 1);
    assert_eq!(data.clips().len(), 3);
    let geometry = &data.primitives()[0].skinning.as_ref().unwrap().geometry;
    assert_eq!(geometry.vertices().len(), 504);
    assert!(
        geometry
            .vertices()
            .iter()
            .any(|v| v.weights[0] == 0.5 && v.weights[1] == 0.5)
    );
    let skin = &data.skins()[0].skin;
    let bind = crate::animation::Pose::new(std::sync::Arc::clone(data.skeleton()));
    for matrix in skin.compute_palette(&bind).unwrap() {
        assert!(matrix.abs_diff_eq(Mat4::IDENTITY, 1e-5));
    }
    let bounds = crate::animated_bounds::JointBounds::new(geometry).unwrap();
    for (clip, name) in data.clips().iter().zip(["Idle", "Walk in place", "Wave"]) {
        assert_eq!(clip.name(), Some(name));
        let first = clip.sample(0.0).unwrap();
        let last = clip.sample(clip.duration()).unwrap();
        assert!(
            first
                .globals()
                .iter()
                .zip(last.globals())
                .all(|(a, b)| a.abs_diff_eq(*b, 1e-5))
        );
        let middle = clip.sample(clip.duration() * 0.25).unwrap();
        assert!(
            first
                .globals()
                .iter()
                .zip(middle.globals())
                .any(|(a, b)| !a.abs_diff_eq(*b, 1e-4))
        );
        for step in 0..=100 {
            let pose = clip
                .sample(clip.duration() * f64::from(step) / 100.0)
                .unwrap();
            let palette = skin.compute_palette(&pose).unwrap();
            let encoded = crate::skinning::encode_palette(&palette);
            let world = bounds
                .evaluate(&encoded)
                .unwrap()
                .to_world(Mat4::IDENTITY)
                .unwrap();
            for (p, influence) in geometry.positions().iter().zip(geometry.vertices()) {
                let mut skinned = Vec3::ZERO;
                for (j, w) in influence.joints.iter().zip(influence.weights) {
                    skinned += palette[usize::from(*j)].transform_point3(Vec3::from_array(*p)) * w;
                }
                for (axis, coordinate) in skinned.to_array().into_iter().enumerate() {
                    let coordinate = f64::from(coordinate);
                    assert!(
                        coordinate >= world.aabb.min[axis] && coordinate <= world.aabb.max[axis]
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn humanoid_gpu_clips_change_pixels_and_keep_independent_palettes() {
    use crate::{
        animation::{AnimationPlayer, PlaybackMode},
        gpu_resource_tests::{create_test_device, render_resolved_pixels},
        material::MaterialBinding,
        model::ModelInstance,
        resource_cache::ResourceCache,
        uniform::TransformBinding,
    };
    use std::{sync::Arc, time::Duration};

    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut cache = ResourceCache::new();
        let material_layout = MaterialBinding::create_layout(&device);
        let layout = TransformBinding::create_layout(&device);
        let skin_layout = crate::skinning::create_layout(&device);
        let model = Arc::new(
            crate::gltf_import::load(
                &device,
                &queue,
                &material_layout,
                &mut cache,
                &humanoid_path(),
            )
            .unwrap(),
        );
        let clips = model.imported_animation().unwrap().clips();
        let root = Mat4::from_scale_rotation_translation(
            Vec3::splat(0.55),
            glam::Quat::IDENTITY,
            Vec3::new(0.0, -0.65, 0.5),
        );
        let mut a = ModelInstance::with_skin_layout(
            &device,
            &layout,
            Some(&skin_layout),
            Arc::clone(&model),
            root,
        )
        .unwrap();
        let mut b = ModelInstance::with_skin_layout(
            &device,
            &layout,
            Some(&skin_layout),
            Arc::clone(&model),
            root,
        )
        .unwrap();
        let mut player_a = AnimationPlayer::new(Arc::clone(&clips[0]), PlaybackMode::Loop);
        let mut player_b = AnimationPlayer::new(Arc::clone(&clips[2]), PlaybackMode::Loop);
        a.update_animation(&mut player_a, |p| p.seek(0.0)).unwrap();
        b.update_animation(&mut player_b, |p| p.seek(0.0)).unwrap();
        assert_eq!(a.upload_palettes(&queue), (1, 960));
        assert_eq!(b.upload_palettes(&queue), (1, 960));
        assert!(a.world_aabb().is_some() && b.world_aabb().is_some());
        let lighting_layout = crate::lighting::LightingBinding::create_layout(&device);
        let lighting = crate::lighting::LightingBinding::new(
            &device,
            &lighting_layout,
            crate::lighting::SceneLighting::default(),
        );
        let shadows = crate::ShadowBinding::disabled(&device, &queue).unwrap();
        let shader = crate::shader::create_skin_shader(&device);
        let pipeline = crate::pipeline::create_skinned_pipeline(
            &device,
            &shader,
            wgpu::TextureFormat::Rgba8Unorm,
            [
                &skin_layout,
                &lighting_layout,
                &material_layout,
                shadows.sampling_layout(),
            ],
        );
        let idle = render_resolved_pixels(
            &device,
            &queue,
            &pipeline,
            &lighting,
            &shadows,
            &[a.objects()[0].selected(0)],
            None,
        )
        .await;
        let wave = render_resolved_pixels(
            &device,
            &queue,
            &pipeline,
            &lighting,
            &shadows,
            &[b.objects()[0].selected(0)],
            None,
        )
        .await;
        assert_ne!(idle, wave);
        assert!(
            idle.as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| **pixel != [255, 0, 255, 255])
                .count()
                > 100
        );
        let saved = b.pose().globals().to_vec();
        a.update_animation(&mut player_a, |p| p.advance(Duration::from_millis(600)))
            .unwrap();
        assert_eq!(a.upload_palettes(&queue), (1, 960));
        assert_eq!(b.upload_palettes(&queue), (0, 0));
        assert_eq!(b.pose().globals(), saved.as_slice());
        assert_eq!(player_b.time(), 0.0);
        queue.submit([]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        assert!(scope.pop().await.is_none());
    });
}
