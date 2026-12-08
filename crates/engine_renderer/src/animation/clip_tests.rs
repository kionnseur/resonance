use std::{sync::Arc, time::Duration};

use glam::{Mat4, Quat, Vec3, Vec4};

use super::{
    AnimationClip, AnimationError, AnimationPlayer, AnimationTrack, Interpolation, LocalPose,
    PlaybackMode, Skeleton, SkeletonNode, TrackProperty, TrackValues,
};

fn skeleton() -> Arc<Skeleton> {
    Arc::new(
        Skeleton::new(vec![
            SkeletonNode {
                source_index: 10,
                parent: None,
                local: LocalPose::Trs {
                    translation: Vec3::X,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                },
            },
            SkeletonNode {
                source_index: 20,
                parent: Some(0),
                local: LocalPose::Trs {
                    translation: Vec3::Y,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::splat(2.0),
                },
            },
            SkeletonNode {
                source_index: 30,
                parent: Some(1),
                local: LocalPose::Matrix(Mat4::from_cols(
                    Vec4::X,
                    Vec4::new(0.5, 1.0, 0.0, 0.0),
                    Vec4::Z,
                    Vec4::W,
                )),
            },
        ])
        .unwrap(),
    )
}

fn translation(
    node: usize,
    times: Vec<f32>,
    values: Vec<Vec3>,
    mode: Interpolation,
) -> AnimationTrack {
    AnimationTrack::new(node, times, TrackValues::Translation(values), mode).unwrap()
}

fn clip(skeleton: Arc<Skeleton>) -> Arc<AnimationClip> {
    Arc::new(
        AnimationClip::new(
            skeleton,
            Some("Walk".into()),
            vec![translation(
                0,
                vec![0.0, 2.0],
                vec![Vec3::ZERO, Vec3::X * 4.0],
                Interpolation::Linear,
            )],
        )
        .unwrap(),
    )
}

fn assert_vec3(actual: Vec3, expected: Vec3) {
    assert!(
        (actual - expected).length() < 1e-5,
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn invalid_key_times_counts_and_values_are_rejected() {
    let track = |times, values| AnimationTrack::new(0, times, values, Interpolation::Linear);
    assert_eq!(
        track(vec![], TrackValues::Translation(vec![])).unwrap_err(),
        AnimationError::EmptyTrack { node: 0 }
    );
    assert_eq!(
        track(vec![0.0, 1.0], TrackValues::Translation(vec![Vec3::ZERO])).unwrap_err(),
        AnimationError::WrongKeyCount {
            node: 0,
            expected: 2,
            actual: 1
        }
    );
    for (times, key) in [
        (vec![-1.0, 0.0], 0),
        (vec![0.0, 0.0], 1),
        (vec![1.0, 0.0], 1),
        (vec![0.0, f32::NAN], 1),
        (vec![0.0, f32::INFINITY], 1),
    ] {
        assert_eq!(
            track(times, TrackValues::Translation(vec![Vec3::ZERO; 2])).unwrap_err(),
            AnimationError::InvalidKeyTime { node: 0, key }
        );
    }
    for values in [
        TrackValues::Translation(vec![Vec3::splat(f32::NAN)]),
        TrackValues::Rotation(vec![Quat::from_xyzw(0.0, 0.0, 0.0, 0.0)]),
        TrackValues::Rotation(vec![Quat::from_xyzw(0.0, 0.0, 0.0, 2.0)]),
        TrackValues::Scale(vec![Vec3::ZERO]),
        TrackValues::Scale(vec![Vec3::new(-1.0, 1.0, 1.0)]),
    ] {
        assert_eq!(
            track(vec![0.0], values).unwrap_err(),
            AnimationError::InvalidKeyValue { node: 0, key: 0 }
        );
    }
}

#[test]
fn clip_rejects_empty_unknown_matrix_and_duplicate_targets() {
    let skeleton = skeleton();
    let track = |node| translation(node, vec![0.0], vec![Vec3::ZERO], Interpolation::Step);
    let create = |tracks| AnimationClip::new(Arc::clone(&skeleton), None, tracks);
    assert_eq!(create(vec![]).unwrap_err(), AnimationError::EmptyClip);
    assert_eq!(
        create(vec![track(3)]).unwrap_err(),
        AnimationError::UnknownNode { node: 3 }
    );
    assert_eq!(
        create(vec![track(2)]).unwrap_err(),
        AnimationError::MatrixTrackTarget { node: 2 }
    );
    assert_eq!(
        create(vec![track(0), track(0)]).unwrap_err(),
        AnimationError::DuplicateTrack {
            node: 0,
            property: TrackProperty::Translation
        }
    );
}

#[test]
fn step_linear_and_single_keys_hold_track_endpoints() {
    for mode in [Interpolation::Step, Interpolation::Linear] {
        let clip = AnimationClip::new(
            skeleton(),
            None,
            vec![
                translation(
                    0,
                    vec![1.0, 2.0, 4.0],
                    vec![Vec3::X, Vec3::X * 3.0, Vec3::X * 7.0],
                    mode,
                ),
                translation(1, vec![0.5], vec![Vec3::Z], mode),
            ],
        )
        .unwrap();
        assert_eq!(clip.duration(), 4.0);
        for (time, expected) in [
            (0.0, 1.0),
            (1.0, 1.0),
            (
                1.5,
                if mode == Interpolation::Step {
                    1.0
                } else {
                    2.0
                },
            ),
            (2.0, 3.0),
            (4.0, 7.0),
            (20.0, 7.0),
        ] {
            let pose = clip.sample(time).unwrap();
            assert_vec3(
                pose.globals()[0].transform_point3(Vec3::ZERO),
                Vec3::X * expected,
            );
            assert_vec3(
                pose.local_matrices()[1].transform_point3(Vec3::ZERO),
                Vec3::Z,
            );
        }
        for time in [-1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                clip.sample(time).unwrap_err(),
                AnimationError::InvalidAnimationTime
            );
        }
    }
}

#[test]
fn tracks_compose_trs_and_preserve_unanimated_affine_nodes() {
    let skeleton = skeleton();
    let rotation = AnimationTrack::new(
        0,
        vec![0.0, 2.0],
        TrackValues::Rotation(vec![
            Quat::IDENTITY,
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        ]),
        Interpolation::Linear,
    )
    .unwrap();
    let scale = AnimationTrack::new(
        0,
        vec![0.0, 2.0],
        TrackValues::Scale(vec![Vec3::ONE, Vec3::splat(3.0)]),
        Interpolation::Linear,
    )
    .unwrap();
    let clip = AnimationClip::new(Arc::clone(&skeleton), None, vec![rotation, scale]).unwrap();
    let pose = clip.sample(1.0).unwrap();
    assert_vec3(pose.globals()[0].transform_point3(Vec3::ZERO), Vec3::X);
    assert_vec3(
        pose.globals()[1].transform_point3(Vec3::ZERO),
        Vec3::new(1.0 - 2.0_f32.sqrt(), 2.0_f32.sqrt(), 0.0),
    );
    assert_eq!(
        pose.local_matrices()[1],
        skeleton.default_local_matrices()[1]
    );
    assert_eq!(
        pose.local_matrices()[2],
        skeleton.default_local_matrices()[2]
    );
    assert_eq!(
        clip.sample(0.0).unwrap().local_matrices(),
        skeleton.default_local_matrices()
    );
}

#[test]
fn slerp_uses_short_arc_and_handles_opposite_signs() {
    let target = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let near = Quat::from_rotation_z(1e-5);
    for (a, b, expected) in [
        (
            Quat::IDENTITY,
            -target,
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_4),
        ),
        (target, -target, target),
        (Quat::IDENTITY, near, Quat::from_rotation_z(5e-6)),
    ] {
        let track = AnimationTrack::new(
            0,
            vec![0.0, 2.0],
            TrackValues::Rotation(vec![a, b]),
            Interpolation::Linear,
        )
        .unwrap();
        let clip = AnimationClip::new(skeleton(), None, vec![track]).unwrap();
        for (time, expected) in [(0.0, a), (1.0, expected), (2.0, b)] {
            let pose = clip.sample(time).unwrap();
            let LocalPose::Trs { rotation, .. } = pose.locals()[0] else {
                panic!("Expected TRS")
            };
            assert!((rotation.length_squared() - 1.0).abs() < 1e-5);
            assert_vec3(rotation * Vec3::X, expected * Vec3::X);
        }
    }
}

#[test]
fn linear_interpolation_handles_extreme_finite_translation_keys() {
    let skeleton = Arc::new(Skeleton::new(vec![skeleton().nodes()[0]]).unwrap());
    let clip = AnimationClip::new(
        skeleton,
        None,
        vec![translation(
            0,
            vec![0.0, 1.0],
            vec![Vec3::X * -f32::MAX, Vec3::X * f32::MAX],
            Interpolation::Linear,
        )],
    )
    .unwrap();
    assert_vec3(
        clip.sample(0.5).unwrap().globals()[0].transform_point3(Vec3::ZERO),
        Vec3::ZERO,
    );
}

#[test]
fn players_share_clip_but_advance_independently() {
    let clip = clip(skeleton());
    assert_eq!(clip.name(), Some("Walk"));
    let mut a = AnimationPlayer::new(Arc::clone(&clip), PlaybackMode::Loop);
    let mut b = a.clone();
    a.set_speed(2.0).unwrap();
    let pose_a = a.advance(Duration::from_millis(750)).unwrap();
    let pose_b = b.advance(Duration::from_millis(250)).unwrap();
    assert!(Arc::ptr_eq(a.clip(), b.clip()));
    assert_eq!(a.time(), 1.5);
    assert_eq!(b.time(), 0.25);
    assert_vec3(
        pose_a.globals()[0].transform_point3(Vec3::ZERO),
        Vec3::X * 3.0,
    );
    assert_vec3(
        pose_b.globals()[0].transform_point3(Vec3::ZERO),
        Vec3::X * 0.5,
    );
    a.set_speed(0.0).unwrap();
    assert_eq!(
        a.advance(Duration::from_secs(99)).unwrap().globals(),
        pose_a.globals()
    );
    assert_eq!(a.time(), 1.5);
}

#[test]
fn playback_wraps_clamps_and_supports_zero_duration() {
    let mut player = AnimationPlayer::new(clip(skeleton()), PlaybackMode::Loop);
    player.seek(2.0).unwrap();
    assert_eq!(player.time(), 0.0);
    player.seek(5.25).unwrap();
    assert_eq!(player.time(), 1.25);
    player.advance(Duration::from_secs(1_000_000)).unwrap();
    assert_eq!(player.time(), 1.25);
    player.set_mode(PlaybackMode::Once).unwrap();
    player.advance(Duration::from_secs(10)).unwrap();
    assert_eq!(player.time(), 2.0);
    assert!(player.is_finished());
    player.set_mode(PlaybackMode::Loop).unwrap();
    assert_eq!(player.time(), 0.0);
    assert!(!player.is_finished());
    let constant = Arc::new(
        AnimationClip::new(
            skeleton(),
            None,
            vec![translation(
                0,
                vec![0.0],
                vec![Vec3::Z],
                Interpolation::Step,
            )],
        )
        .unwrap(),
    );
    for mode in [PlaybackMode::Once, PlaybackMode::Loop] {
        let mut player = AnimationPlayer::new(Arc::clone(&constant), mode);
        let pose = player.advance(Duration::from_secs(8)).unwrap();
        assert_eq!(player.time(), 0.0);
        assert_eq!(player.is_finished(), mode == PlaybackMode::Once);
        assert_vec3(pose.globals()[0].transform_point3(Vec3::ZERO), Vec3::Z);
    }
}

#[test]
fn failed_sample_and_invalid_clock_inputs_do_not_commit_time() {
    let track = AnimationTrack::new(
        0,
        vec![0.0, 2.0],
        TrackValues::Scale(vec![Vec3::ONE, Vec3::new(-1.0, -1.0, 1.0)]),
        Interpolation::Linear,
    )
    .unwrap();
    let clip = Arc::new(AnimationClip::new(skeleton(), None, vec![track]).unwrap());
    let mut player = AnimationPlayer::new(clip, PlaybackMode::Once);
    player.seek(0.5).unwrap();
    let before = player.sample().unwrap();
    assert_eq!(
        player.advance(Duration::from_millis(500)).unwrap_err(),
        AnimationError::InvalidLocal { node: 0 }
    );
    assert_eq!(player.time(), 0.5);
    assert_eq!(player.sample().unwrap().globals(), before.globals());
    for speed in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            player.set_speed(speed),
            Err(AnimationError::InvalidPlaybackSpeed)
        );
        assert_eq!(player.speed(), 1.0);
    }
    for time in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            player.seek(time).unwrap_err(),
            AnimationError::InvalidAnimationTime
        );
        assert_eq!(player.time(), 0.5);
    }
    player.set_speed(f64::MAX).unwrap();
    assert_eq!(
        player.advance(Duration::from_secs(2)).unwrap_err(),
        AnimationError::InvalidAnimationTime
    );
    assert_eq!(player.time(), 0.5);
}

#[test]
fn sampling_a_new_clip_restores_default_properties_and_step_rotation() {
    let skeleton = skeleton();
    let first = clip(Arc::clone(&skeleton)).sample(2.0).unwrap();
    let target = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let rotation = AnimationTrack::new(
        0,
        vec![0.0, 1.0],
        TrackValues::Rotation(vec![Quat::IDENTITY, target]),
        Interpolation::Step,
    )
    .unwrap();
    let second = AnimationClip::new(Arc::clone(&skeleton), None, vec![rotation]).unwrap();
    assert_vec3(
        first.globals()[0].transform_point3(Vec3::ZERO),
        Vec3::X * 4.0,
    );
    let before = second.sample(0.999).unwrap();
    let after = second.sample(1.0).unwrap();
    assert_eq!(before.globals()[0], skeleton.default_globals()[0]);
    assert_vec3(after.globals()[0].transform_point3(Vec3::ZERO), Vec3::X);
    assert_vec3(after.globals()[0].transform_vector3(Vec3::X), Vec3::Y);
}
