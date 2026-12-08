//! Controller-to-instance transaction and ownership regressions.

use std::{path::PathBuf, sync::Arc, time::Duration};

use glam::{Mat4, Quat, Vec3};

use crate::{
    RendererError,
    animation::{
        AnimationClip, AnimationController, AnimationError, AnimationPlayer, AnimationState,
        AnimationTrack, Condition, ControllerInputs, ImportedAnimation, ImportedPrimitive,
        ImportedSkin, Interpolation, LocalPose, ParameterDefinition, ParameterValue, PlaybackMode,
        Pose, PrimitiveSkin, Skeleton, SkeletonNode, Skin, SkinGeometry, SkinVertex, StateMachine,
        StateTransition, TrackValues, TransitionConfig,
    },
    animation_demo::{ACTION, ACTION_REQUESTED, IDLE, MOVING, WALK, humanoid_machine},
    geometry::CUBE_VERTICES,
    gpu_resource_tests::create_test_device,
    lod::LodChain,
    material::{Material, MaterialBinding},
    model::{Model, ModelInstance, ModelPrimitive},
    resource_cache::ResourceCache,
    sampler::SamplerConfig,
    uniform::TransformBinding,
};

fn humanoid_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/chapter12_humanoid.glb")
}

#[test]
fn humanoid_graph_resolves_named_clips_and_plays_interruptible_action() {
    let data = crate::load_gltf_animation(&humanoid_path()).unwrap();
    let mut reversed = data.clips().to_vec();
    reversed.reverse();
    let machine = humanoid_machine(&reversed).unwrap();
    assert_eq!(machine.state_id("Walk"), Some(WALK));
    assert_eq!(machine.state_id("Action"), Some(ACTION));
    assert!(humanoid_machine(&reversed[..2]).is_err());
    reversed.push(Arc::clone(&data.clips()[0]));
    assert!(humanoid_machine(&reversed).is_err());
    let mut controller = AnimationController::new(machine).unwrap();
    assert_eq!(controller.state(), IDLE);
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    controller.advance(Duration::from_millis(100)).unwrap();
    assert_eq!(controller.state(), WALK);
    assert!(controller.animation().is_transitioning());
    assert_eq!(
        controller.animation().target().clip().name(),
        Some("Walk in place")
    );
    let before = controller.pose().globals().to_vec();
    controller.set_trigger(ACTION_REQUESTED).unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), ACTION);
    assert!(controller.animation().uses_snapshot());
    assert_eq!(controller.pose().globals(), before.as_slice());
    assert_eq!(
        controller.parameter(ACTION_REQUESTED).unwrap(),
        ParameterValue::Trigger(false)
    );
    assert_eq!(controller.animation().target().mode(), PlaybackMode::Once);
    controller
        .set_parameter(MOVING, ParameterValue::Bool(false))
        .unwrap();
    controller.advance(Duration::from_secs(2)).unwrap();
    assert!(controller.animation().target().is_finished());
    assert_eq!(controller.state(), ACTION);
    controller.advance(Duration::from_millis(16)).unwrap();
    assert_eq!(controller.state(), IDLE);
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn attached_controllers_keep_independent_palettes_and_exclusive_pose_authority() {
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
        let machine = humanoid_machine(model.imported_animation().unwrap().clips()).unwrap();
        let mut a = ModelInstance::with_skin_layout(
            &device,
            &layout,
            Some(&skin_layout),
            Arc::clone(&model),
            Mat4::IDENTITY,
        )
        .unwrap();
        let mut b = ModelInstance::with_skin_layout(
            &device,
            &layout,
            Some(&skin_layout),
            Arc::clone(&model),
            Mat4::IDENTITY,
        )
        .unwrap();
        assert!(
            a.advance_controller(Duration::ZERO, ControllerInputs::default())
                .is_err()
        );
        a.attach_controller(AnimationController::new(Arc::clone(&machine)).unwrap())
            .unwrap();
        b.attach_controller(AnimationController::new(Arc::clone(&machine)).unwrap())
            .unwrap();
        assert!(Arc::ptr_eq(
            a.controller().unwrap().machine(),
            b.controller().unwrap().machine()
        ));
        assert!(
            a.attach_controller(AnimationController::new(Arc::clone(&machine)).unwrap())
                .is_err()
        );
        a.upload_palettes(&queue);
        b.upload_palettes(&queue);
        a.take_bounds_work();
        b.take_bounds_work();
        let saved_b = b.pose().globals().to_vec();
        let bounds_b = b.world_aabb();
        let binding = std::ptr::from_ref(a.objects()[0].bind_group());
        assert!(a.set_pose(Pose::new(Arc::clone(model.skeleton()))).is_err());
        assert!(a.set_node_local(0, Mat4::IDENTITY).is_err());
        let mut legacy =
            AnimationPlayer::new(Arc::clone(&machine.states()[0].clip), PlaybackMode::Loop);
        assert!(
            a.update_animation(&mut legacy, |player| player.seek(0.1))
                .is_err()
        );
        assert_eq!(legacy.time(), 0.0);

        a.advance_controller(
            Duration::from_millis(125),
            ControllerInputs {
                parameters: &[(MOVING, ParameterValue::Bool(true))],
                state_speed: Some((WALK, 2.0)),
                ..ControllerInputs::default()
            },
        )
        .unwrap();
        assert_eq!(a.controller().unwrap().state(), WALK);
        assert_eq!(a.controller().unwrap().animation().target().speed(), 2.0);
        assert_eq!(a.controller().unwrap().animation().target().time(), 0.25);
        assert_eq!(a.controller().unwrap().animation().progress(), 0.5);
        assert!(a.controller().unwrap().animation().is_transitioning());
        assert_eq!(a.pose().globals(), a.controller().unwrap().pose().globals());
        assert_eq!(a.upload_palettes(&queue), (1, 960));
        assert_eq!(a.upload_palettes(&queue), (0, 0));
        assert!(a.take_bounds_work().model_rebuilds > 0);
        assert!(a.world_aabb().is_some());
        assert_eq!(b.controller().unwrap().state(), IDLE);
        assert_eq!(b.controller().unwrap().animation().target().time(), 0.0);
        assert_eq!(b.pose().globals(), saved_b.as_slice());
        assert_eq!(b.world_aabb(), bounds_b);
        assert_eq!(b.upload_palettes(&queue), (0, 0));
        assert_eq!(b.take_bounds_work().model_rebuilds, 0);
        assert_eq!(binding, std::ptr::from_ref(a.objects()[0].bind_group()));
        assert!(std::ptr::eq(a.objects()[0].mesh(), b.objects()[0].mesh()));
        assert_eq!(a.objects()[0].preview_lod(Mat4::IDENTITY, 64, 64), 0);
        assert_eq!(a.objects()[0].shadow_lod(Mat4::IDENTITY, 64), 0);

        // A frozen controller still accepts inputs, but reuses the exact pose.
        let saved_pose = a.pose().globals().to_vec();
        let saved_bounds = a.world_aabb();
        let (work, changed) = a
            .advance_controller(
                Duration::from_secs(1),
                ControllerInputs {
                    paused: Some(true),
                    ..ControllerInputs::default()
                },
            )
            .unwrap();
        assert!(!changed);
        assert_eq!(work.samples, 0);
        assert_eq!(work.blends, 0);
        assert!(a.controller().unwrap().animation().is_paused());
        assert_eq!(a.pose().globals(), saved_pose.as_slice());
        assert_eq!(a.world_aabb(), saved_bounds);
        assert_eq!(a.upload_palettes(&queue), (0, 0));
        assert_eq!(a.take_bounds_work().model_rebuilds, 0);

        // A paused higher-priority entry changes the logical state, not the pose.
        let (work, changed) = a
            .advance_controller(
                Duration::ZERO,
                ControllerInputs {
                    parameters: &[(ACTION_REQUESTED, ParameterValue::Trigger(true))],
                    ..ControllerInputs::default()
                },
            )
            .unwrap();
        assert!(!changed);
        assert_eq!(work.transitions, 1);
        assert_eq!(work.interruptions, 1);
        assert_eq!(work.samples, 1);
        assert_eq!(a.controller().unwrap().state(), ACTION);
        assert!(a.controller().unwrap().animation().uses_snapshot());
        assert_eq!(a.pose().globals(), saved_pose.as_slice());
        assert_eq!(a.world_aabb(), saved_bounds);
        assert_eq!(a.upload_palettes(&queue), (0, 0));
        assert_eq!(a.take_bounds_work().world_rebuilds, 0);

        // A root-only update is legal while attached and does not change model-space palettes.
        let old_bounds = a.world_aabb();
        a.set_root(Mat4::from_translation(Vec3::X * 3.0)).unwrap();
        assert_ne!(a.world_aabb(), old_bounds);
        assert_eq!(a.upload_palettes(&queue), (0, 0));
        assert_eq!(a.take_bounds_work().model_rebuilds, 0);
        let pose_before_detach = a.pose().globals().to_vec();
        let controller = a.detach_controller().unwrap();
        assert_eq!(controller.pose().globals(), pose_before_detach.as_slice());
        assert_eq!(a.pose().globals(), pose_before_detach.as_slice());
        assert!(a.detach_controller().is_none());
        assert_eq!(a.upload_palettes(&queue), (0, 0));

        // A separately imported skeleton must be rejected even with the same asset.
        let foreign = crate::load_gltf_animation(&humanoid_path()).unwrap();
        let unrelated =
            AnimationController::new(humanoid_machine(foreign.clips()).unwrap()).unwrap();
        assert!(matches!(
            a.attach_controller(unrelated),
            Err(RendererError::Animation(AnimationError::SkeletonMismatch))
        ));
        assert!(a.controller().is_none());
        assert_eq!(a.pose().globals(), pose_before_detach.as_slice());
        a.update_animation(&mut legacy, |player| player.seek(0.1))
            .unwrap();
        assert_eq!(legacy.time(), 0.1);
        queue.submit([]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        assert!(scope.pop().await.is_none());
    });
}

fn overflow_machine(skeleton: &Arc<Skeleton>) -> Arc<StateMachine> {
    let state = |name: &str, end: Vec3| AnimationState {
        name: name.into(),
        clip: Arc::new(
            AnimationClip::new(
                Arc::clone(skeleton),
                None,
                vec![
                    AnimationTrack::new(
                        0,
                        vec![0.0, 1.0],
                        TrackValues::Translation(vec![Vec3::ZERO, end]),
                        Interpolation::Linear,
                    )
                    .unwrap(),
                ],
            )
            .unwrap(),
        ),
        mode: PlaybackMode::Once,
        speed: 1.0,
    };
    Arc::new(
        StateMachine::new(
            vec![
                state("Idle", Vec3::ZERO),
                state("Unused", Vec3::ZERO),
                state("Action", Vec3::X * (f32::MAX * 0.75)),
            ],
            vec![
                ParameterDefinition {
                    name: "moving".into(),
                    default: ParameterValue::Bool(false),
                },
                ParameterDefinition {
                    name: "request".into(),
                    default: ParameterValue::Trigger(false),
                },
            ],
            vec![StateTransition {
                from: IDLE,
                to: ACTION,
                priority: 100,
                config: TransitionConfig {
                    duration: Duration::ZERO,
                    ..TransitionConfig::default()
                },
                conditions: vec![Condition::Trigger(ACTION_REQUESTED)],
            }],
            IDLE,
        )
        .unwrap(),
    )
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn controller_transaction_rolls_back_world_palette_and_input_failures() {
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut cache = ResourceCache::new();
        let layout = TransformBinding::create_layout(&device);
        let material_layout = MaterialBinding::create_layout(&device);
        let skin_layout = crate::skinning::create_layout(&device);
        let mesh = cache.legacy_cube_mesh(&device).unwrap();
        let texture = cache.white_texture(&device, &queue);
        let sampler = cache.get_sampler(&device, SamplerConfig::default());
        let material = Arc::new(MaterialBinding::new(
            &device,
            &material_layout,
            Material::MATTE,
            &texture,
            &sampler,
        ));
        let skeleton = Arc::new(
            Skeleton::new(vec![SkeletonNode {
                source_index: 0,
                parent: None,
                local: LocalPose::Trs {
                    translation: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                },
            }])
            .unwrap(),
        );
        let machine = overflow_machine(&skeleton);
        let target = machine.states()[ACTION.0].clip.sample(1.0).unwrap();
        // Both the inverse bind and sampled global are individually finite.
        // Their product overflows only at the instance's palette stage.
        let skin = Arc::new(
            Skin::new(
                Arc::clone(&skeleton),
                vec![0],
                Some(vec![Mat4::from_translation(Vec3::X * (f32::MAX * 0.75))]),
            )
            .unwrap(),
        );
        assert!(matches!(
            skin.compute_palette(&target),
            Err(AnimationError::InvalidPaletteMatrix { joint: 0 })
        ));
        let geometry = Arc::new(SkinGeometry {
            positions: CUBE_VERTICES.iter().map(|vertex| vertex.position).collect(),
            vertices: vec![
                SkinVertex {
                    joints: [0; 4],
                    weights: [1.0, 0.0, 0.0, 0.0]
                };
                CUBE_VERTICES.len()
            ],
            max_joint_slot: 0,
        });
        let imported = Arc::new(ImportedAnimation {
            skeleton,
            skins: vec![ImportedSkin {
                source_index: 0,
                skin,
            }],
            clips: machine
                .states()
                .iter()
                .map(|state| Arc::clone(&state.clip))
                .collect(),
            primitives: vec![ImportedPrimitive {
                node: 0,
                source_mesh: 0,
                source_primitive: 0,
                skinning: Some(PrimitiveSkin { skin: 0, geometry }),
            }],
        });
        let model = Arc::new(
            Model::with_imported_animation(
                &device,
                imported,
                vec![ModelPrimitive {
                    lod: Arc::new(LodChain::single(mesh)),
                    material,
                    node: 0,
                }],
            )
            .unwrap(),
        );
        for (root, palette_failure) in [
            (Mat4::IDENTITY, true),
            (Mat4::from_scale(Vec3::splat(2.0)), false),
        ] {
            let mut instance = ModelInstance::with_skin_layout(
                &device,
                &layout,
                Some(&skin_layout),
                Arc::clone(&model),
                root,
            )
            .unwrap();
            let initial = instance.pose().globals().to_vec();
            let mut invalid_initial = AnimationController::new(Arc::clone(&machine)).unwrap();
            invalid_initial.set_trigger(ACTION_REQUESTED).unwrap();
            invalid_initial.advance(Duration::from_secs(1)).unwrap();
            assert!(instance.attach_controller(invalid_initial).is_err());
            assert!(instance.controller().is_none());
            assert_eq!(instance.pose().globals(), initial.as_slice());
            let mut controller = AnimationController::new(Arc::clone(&machine)).unwrap();
            controller.set_trigger(ACTION_REQUESTED).unwrap();
            instance.attach_controller(controller).unwrap();
            instance.upload_palettes(&queue);
            instance.take_bounds_work();
            let before = instance.pose().globals().to_vec();
            let bounds = instance.world_aabb();
            let binding = std::ptr::from_ref(instance.objects()[0].bind_group());
            let err = instance
                .advance_controller(
                    Duration::from_secs(1),
                    ControllerInputs {
                        parameters: &[(MOVING, ParameterValue::Bool(true))],
                        ..ControllerInputs::default()
                    },
                )
                .unwrap_err();
            if palette_failure {
                assert!(matches!(
                    err,
                    RendererError::Animation(AnimationError::InvalidPaletteMatrix { joint: 0 })
                ));
            } else {
                assert!(matches!(err, RendererError::SceneInstance(_)));
            }
            // A batch whose last write is invalid also rolls back its first write.
            assert!(
                instance
                    .advance_controller(
                        Duration::ZERO,
                        ControllerInputs {
                            parameters: &[
                                (MOVING, ParameterValue::Bool(true)),
                                (MOVING, ParameterValue::Float(1.0))
                            ],
                            ..ControllerInputs::default()
                        }
                    )
                    .is_err()
            );
            let controller = instance.controller().unwrap();
            assert_eq!(controller.state(), IDLE);
            assert_eq!(
                controller.parameter(MOVING).unwrap(),
                ParameterValue::Bool(false)
            );
            assert_eq!(
                controller.parameter(ACTION_REQUESTED).unwrap(),
                ParameterValue::Trigger(true)
            );
            assert_eq!(controller.animation().target().time(), 0.0);
            assert_eq!(controller.active_priority(), None);
            assert!(!controller.animation().is_transitioning());
            assert_eq!(controller.pose().globals(), before.as_slice());
            assert_eq!(instance.pose().globals(), before.as_slice());
            assert_eq!(instance.world_aabb(), bounds);
            assert_eq!(instance.upload_palettes(&queue), (0, 0));
            assert_eq!(instance.take_bounds_work().model_rebuilds, 0);
            assert_eq!(
                binding,
                std::ptr::from_ref(instance.objects()[0].bind_group())
            );
        }
        queue.submit([]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        assert!(scope.pop().await.is_none());
    });
}

#[test]
fn humanoid_controller_sequence_keeps_blended_vertices_inside_bounds() {
    let data = crate::load_gltf_animation(&humanoid_path()).unwrap();
    let machine = humanoid_machine(data.clips()).unwrap();
    let mut a = AnimationController::new(Arc::clone(&machine)).unwrap();
    let mut b = AnimationController::new(Arc::clone(&machine)).unwrap();
    let mut untouched = AnimationController::new(machine).unwrap();
    untouched.advance(Duration::from_millis(310)).unwrap();
    let untouched_pose = untouched.pose().globals().to_vec();
    let primitive = data.primitives()[0].skinning.as_ref().unwrap();
    let geometry = &primitive.geometry;
    let skin = &data.skins()[primitive.skin].skin;
    let bounds = crate::animated_bounds::JointBounds::new(geometry).unwrap();
    let mut saw_snapshot = false;
    let mut saw_action = false;
    let mut saw_return = false;
    for tick in 0..200 {
        for controller in [&mut a, &mut b] {
            controller
                .set_parameter(MOVING, ParameterValue::Bool((5..90).contains(&tick)))
                .unwrap();
            if tick == 9 {
                controller.set_trigger(ACTION_REQUESTED).unwrap();
            }
            // Pause during the interrupted fade and resume later.
            controller.set_paused((10..15).contains(&tick));
            controller.advance(Duration::from_millis(16)).unwrap();
        }
        assert_eq!(a.state(), b.state());
        assert_eq!(a.animation().target().time(), b.animation().target().time());
        assert_eq!(a.pose().globals(), b.pose().globals());
        saw_snapshot |= a.animation().uses_snapshot();
        saw_action |= a.state() == ACTION;
        saw_return |= saw_action && a.state() == IDLE;
        let palette = skin.compute_palette(a.pose()).unwrap();
        let encoded = crate::skinning::encode_palette(&palette);
        let world = bounds
            .evaluate(&encoded)
            .unwrap()
            .to_world(Mat4::IDENTITY)
            .unwrap();
        for (position, influence) in geometry.positions().iter().zip(geometry.vertices()) {
            let mut skinned = Vec3::ZERO;
            for (&joint, &weight) in influence.joints.iter().zip(&influence.weights) {
                skinned += palette[usize::from(joint)]
                    .transform_point3(Vec3::from_array(*position))
                    * weight;
            }
            for (axis, coordinate) in skinned.to_array().into_iter().enumerate() {
                let coordinate = f64::from(coordinate);
                assert!(
                    coordinate >= world.aabb.min[axis] && coordinate <= world.aabb.max[axis],
                    "Blended vertex outside bounds at tick {tick}, axis {axis}"
                );
            }
        }
    }
    assert!(saw_snapshot && saw_action && saw_return);
    assert_eq!(a.state(), IDLE);
    assert_eq!(untouched.pose().globals(), untouched_pose.as_slice());
    assert_eq!(untouched.animation().target().time(), 0.31);
}
