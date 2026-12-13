use std::{sync::Arc, time::Duration};

use glam::{Quat, Vec3};

use super::{
    AnimationClip, AnimationError, AnimationTrack, BlendTree1D, BlendTreeNode, BlendTreeRuntime,
    BlendTreeWeights, Interpolation, LocalPose, Pose, Skeleton, SkeletonNode, TrackValues,
    blend_poses,
};

fn skeleton() -> Arc<Skeleton> {
    Arc::new(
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
    )
}

fn node(
    skeleton: &Arc<Skeleton>,
    position: f32,
    duration: f32,
    values: TrackValues,
) -> BlendTreeNode {
    let track = AnimationTrack::new(0, vec![0.0, duration], values, Interpolation::Linear).unwrap();
    BlendTreeNode {
        position,
        clip: Arc::new(AnimationClip::new(Arc::clone(skeleton), None, vec![track]).unwrap()),
    }
}

fn tree() -> Arc<BlendTree1D> {
    let skeleton = skeleton();
    Arc::new(
        BlendTree1D::new(vec![
            node(
                &skeleton,
                0.0,
                4.0,
                TrackValues::Translation(vec![Vec3::ZERO, Vec3::X * 4.0]),
            ),
            node(
                &skeleton,
                4.0,
                2.0,
                TrackValues::Translation(vec![Vec3::X * 10.0, Vec3::X * 18.0]),
            ),
        ])
        .unwrap(),
    )
}

fn runtime(parameter: f32) -> BlendTreeRuntime {
    BlendTreeRuntime::new(tree(), parameter).unwrap()
}

fn x(pose: &Pose) -> f32 {
    pose.globals()[0].transform_point3(Vec3::ZERO).x
}

fn assert_pose(actual: &Pose, expected: &Pose) {
    assert!(Arc::ptr_eq(actual.skeleton(), expected.skeleton()));
    assert_eq!(actual.locals(), expected.locals());
    assert_eq!(actual.local_matrices(), expected.local_matrices());
    assert_eq!(actual.globals(), expected.globals());
}

fn assert_state(actual: &BlendTreeRuntime, expected: &BlendTreeRuntime) {
    assert!(Arc::ptr_eq(actual.tree(), expected.tree()));
    assert_eq!(actual.parameter(), expected.parameter());
    assert_eq!(actual.weights(), expected.weights());
    assert_eq!(actual.phase(), expected.phase());
    assert_eq!(actual.speed(), expected.speed());
    assert_eq!(actual.is_paused(), expected.is_paused());
    assert_eq!(actual.effective_period(), expected.effective_period());
    assert!(std::ptr::eq(actual.pose(), expected.pose()));
    assert_pose(actual.pose(), expected.pose());
}

#[test]
fn initial_pose_is_sampled_with_resolved_weights() {
    let runtime = runtime(2.0);
    assert_eq!(runtime.phase(), 0.0);
    assert_eq!(runtime.speed(), 1.0);
    assert!(!runtime.is_paused());
    assert_eq!(runtime.parameter(), 2.0);
    assert_eq!(runtime.effective_period(), 3.0);
    assert_eq!(
        runtime.weights(),
        BlendTreeWeights::Pair {
            left: 0,
            right: 1,
            alpha: 0.5,
        }
    );
    assert_eq!(x(runtime.pose()), 5.0);
    assert_eq!(
        BlendTreeRuntime::new(tree(), f32::NAN).unwrap_err(),
        AnimationError::InvalidBlendTreeParameter
    );
}

#[test]
fn unequal_durations_are_sampled_at_the_same_normalized_phase() {
    let mut runtime = runtime(2.0);
    runtime.advance(Duration::from_millis(750), 2.0).unwrap();
    assert_eq!(runtime.phase(), 0.25);
    // Left at 1s: x=1; right at 0.5s: x=12; midpoint: x=6.5.
    assert_eq!(x(runtime.pose()), 6.5);
    let nodes = runtime.tree().nodes();
    let a = nodes[0].clip.sample(1.0).unwrap();
    let b = nodes[1].clip.sample(0.5).unwrap();
    assert_pose(runtime.pose(), &blend_poses(&a, &b, 0.5).unwrap());
}

#[test]
fn native_duration_and_exact_pose_are_preserved_at_single_nodes() {
    for (parameter, index, period) in [(-10.0, 0, 4.0), (0.0, 0, 4.0), (4.0, 1, 2.0), (9.0, 1, 2.0)]
    {
        let mut runtime = runtime(parameter);
        runtime
            .advance(Duration::from_secs_f64(period * 0.5), parameter)
            .unwrap();
        assert_eq!(runtime.phase(), 0.5);
        assert_eq!(runtime.effective_period(), period);
        assert_eq!(runtime.weights(), BlendTreeWeights::Single { index });
        assert_pose(
            runtime.pose(),
            &runtime.tree().nodes()[index]
                .clip
                .sample(period * 0.5)
                .unwrap(),
        );
    }
}

#[test]
fn phase_continues_when_parameter_changes() {
    let mut runtime = runtime(0.0);
    runtime.seek_phase(0.25).unwrap();
    runtime.advance(Duration::from_millis(750), 2.0).unwrap();
    assert_eq!(runtime.phase(), 0.5);
    runtime.advance(Duration::from_millis(500), 4.0).unwrap();
    assert_eq!(runtime.phase(), 0.75);
    assert_eq!(x(runtime.pose()), 16.0);
}

#[test]
fn phase_wraps_and_large_whole_cycles_preserve_pose_identity() {
    let mut runtime = runtime(2.0);
    runtime.seek_phase(0.75).unwrap();
    runtime.advance(Duration::from_millis(750), 2.0).unwrap();
    assert_eq!(runtime.phase(), 0.0);
    runtime.seek_phase(3.25).unwrap();
    let before = runtime.clone();
    runtime
        .advance(Duration::from_secs(3_000_000_000), 2.0)
        .unwrap();
    assert_state(&runtime, &before);
    runtime.seek_phase(1.0).unwrap();
    assert_eq!(runtime.phase(), 0.0);
}

#[test]
fn playback_rate_scales_phase_once() {
    let mut runtime = runtime(2.0);
    runtime.set_speed(2.0).unwrap();
    runtime.advance(Duration::from_millis(375), 2.0).unwrap();
    assert_eq!(runtime.phase(), 0.25);
    runtime.set_speed(0.5).unwrap();
    runtime.advance(Duration::from_millis(750), 2.0).unwrap();
    assert_eq!(runtime.phase(), 0.375);
}

#[test]
fn zero_source_rate_allows_weight_changes_at_fixed_phase() {
    let mut runtime = runtime(0.0);
    runtime.seek_phase(0.5).unwrap();
    runtime.set_speed(0.0).unwrap();
    let before = runtime.clone();
    runtime.advance(Duration::from_secs(1), 2.0).unwrap();
    assert_eq!(runtime.phase(), before.phase());
    assert_eq!(runtime.parameter(), 2.0);
    assert_eq!(x(runtime.pose()), 8.0);
    assert!(!std::ptr::eq(runtime.pose(), before.pose()));
    let before = runtime.clone();
    runtime.advance(Duration::from_secs(1), 2.0).unwrap();
    assert_state(&runtime, &before);
}

#[test]
fn pause_and_zero_delta_freeze_committed_state_but_validate_input() {
    let mut runtime = runtime(0.0);
    runtime.seek_phase(0.25).unwrap();
    runtime.set_paused(true);
    let before = runtime.clone();
    runtime.advance(Duration::from_secs(1), 4.0).unwrap();
    assert_state(&runtime, &before);
    assert_eq!(
        runtime.advance(Duration::ZERO, f32::INFINITY).unwrap_err(),
        AnimationError::InvalidBlendTreeParameter
    );
    assert_state(&runtime, &before);
    runtime.set_paused(false);
    let before = runtime.clone();
    runtime.advance(Duration::ZERO, 4.0).unwrap();
    assert_state(&runtime, &before);
    runtime.advance(Duration::from_millis(500), 4.0).unwrap();
    assert_eq!(runtime.phase(), 0.5);
    assert_eq!(runtime.parameter(), 4.0);
}

#[test]
fn explicit_seek_works_while_paused() {
    let mut runtime = runtime(2.0);
    runtime.set_paused(true);
    runtime.seek_phase(0.5).unwrap();
    assert_eq!(runtime.phase(), 0.5);
    assert_eq!(x(runtime.pose()), 8.0);
    assert!(runtime.is_paused());
}

#[test]
fn clones_share_definition_and_pose_until_independent_updates() {
    let mut a = runtime(0.0);
    let mut b = a.clone();
    assert_state(&a, &b);
    a.advance(Duration::from_secs(1), 0.0).unwrap();
    b.advance(Duration::from_secs(1), 4.0).unwrap();
    assert!(Arc::ptr_eq(a.tree(), b.tree()));
    assert_eq!(a.phase(), 0.25);
    assert_eq!(b.phase(), 0.5);
    assert_eq!(x(a.pose()), 1.0);
    assert_eq!(x(b.pose()), 14.0);
    a.set_paused(true);
    assert!(!b.is_paused());
}

#[test]
fn clamped_parameter_changes_can_reuse_the_same_pose() {
    let mut runtime = runtime(4.0);
    runtime.set_speed(0.0).unwrap();
    let before = runtime.clone();
    runtime.advance(Duration::from_secs(1), f32::MAX).unwrap();
    assert_eq!(runtime.parameter(), f32::MAX);
    assert_eq!(runtime.weights(), before.weights());
    assert!(std::ptr::eq(runtime.pose(), before.pose()));
}

#[test]
fn invalid_inputs_and_clock_overflow_do_not_commit() {
    let mut runtime = runtime(2.0);
    runtime.seek_phase(0.25).unwrap();
    let before = runtime.clone();
    for invalid in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            runtime.set_speed(invalid),
            Err(AnimationError::InvalidPlaybackSpeed)
        );
        assert_eq!(
            runtime.seek_phase(invalid).unwrap_err(),
            AnimationError::InvalidAnimationTime
        );
        assert_eq!(
            runtime.advance_seconds(invalid, 4.0).unwrap_err(),
            AnimationError::InvalidAnimationTime
        );
        assert_state(&runtime, &before);
    }
    for parameter in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            runtime
                .advance(Duration::from_secs(1), parameter)
                .unwrap_err(),
            AnimationError::InvalidBlendTreeParameter
        );
        assert_state(&runtime, &before);
    }
    runtime.set_speed(f64::MAX).unwrap();
    let before = runtime.clone();
    assert_eq!(
        runtime.advance(Duration::from_secs(2), 4.0).unwrap_err(),
        AnimationError::InvalidAnimationTime
    );
    assert_state(&runtime, &before);
}

#[test]
fn huge_finite_step_and_tiny_period_do_not_overflow_phase() {
    let skeleton = skeleton();
    let tree = Arc::new(
        BlendTree1D::new(vec![node(
            &skeleton,
            0.0,
            f32::from_bits(1),
            TrackValues::Translation(vec![Vec3::ZERO, Vec3::ZERO]),
        )])
        .unwrap(),
    );
    let mut runtime = BlendTreeRuntime::new(tree, 0.0).unwrap();
    runtime.seek_phase(0.25).unwrap();
    runtime.set_speed(f64::MAX).unwrap();
    runtime.advance(Duration::from_secs(1), 0.0).unwrap();
    assert_eq!(runtime.phase(), 0.25);
    assert!(runtime.effective_period() > 0.0);
}

#[test]
fn failed_clip_sample_rolls_back_parameter_weights_phase_and_pose() {
    let skeleton = skeleton();
    let tree = Arc::new(
        BlendTree1D::new(vec![
            node(
                &skeleton,
                0.0,
                2.0,
                TrackValues::Translation(vec![Vec3::ZERO, Vec3::X]),
            ),
            node(
                &skeleton,
                4.0,
                2.0,
                TrackValues::Scale(vec![Vec3::ONE, Vec3::new(-1.0, -1.0, 1.0)]),
            ),
        ])
        .unwrap(),
    );
    let mut runtime = BlendTreeRuntime::new(tree, 0.0).unwrap();
    let before = runtime.clone();
    assert_eq!(
        runtime.advance(Duration::from_secs(1), 2.0).unwrap_err(),
        AnimationError::InvalidLocal { node: 0 }
    );
    assert_state(&runtime, &before);
    runtime.advance(Duration::from_secs(1), 0.0).unwrap();
    assert_eq!(runtime.phase(), 0.5);
    // Explicit seek of a single invalid-at-midpoint clip is transactional too.
    let mut invalid = BlendTreeRuntime::new(Arc::clone(runtime.tree()), 4.0).unwrap();
    let before = invalid.clone();
    assert_eq!(
        invalid.seek_phase(0.5).unwrap_err(),
        AnimationError::InvalidLocal { node: 0 }
    );
    assert_state(&invalid, &before);
}

#[test]
fn incompatible_pair_fails_but_single_nodes_remain_usable() {
    let skeleton = skeleton();
    let negative = Vec3::new(-1.0, -1.0, 1.0);
    let tree = Arc::new(
        BlendTree1D::new(vec![
            node(&skeleton, 0.0, 2.0, TrackValues::Scale(vec![Vec3::ONE; 2])),
            node(&skeleton, 4.0, 2.0, TrackValues::Scale(vec![negative; 2])),
        ])
        .unwrap(),
    );
    assert_eq!(
        BlendTreeRuntime::new(Arc::clone(&tree), 2.0).unwrap_err(),
        AnimationError::IncompatibleBlendScale { node: 0 }
    );
    let mut runtime = BlendTreeRuntime::new(tree, 0.0).unwrap();
    let before = runtime.clone();
    assert_eq!(
        runtime
            .advance(Duration::from_millis(500), 2.0)
            .unwrap_err(),
        AnimationError::IncompatibleBlendScale { node: 0 }
    );
    assert_state(&runtime, &before);
    runtime.advance(Duration::from_millis(500), 4.0).unwrap();
    assert_eq!(runtime.phase(), 0.25);
    assert_eq!(runtime.weights(), BlendTreeWeights::Single { index: 1 });
    let mut separate = runtime.clone();
    separate.set_speed(0.0).unwrap();
    let before = separate.clone();
    assert_eq!(
        separate.advance(Duration::from_secs(1), 2.0).unwrap_err(),
        AnimationError::IncompatibleBlendScale { node: 0 }
    );
    assert_state(&separate, &before);
}

#[test]
fn crossing_three_nodes_uses_new_period_without_resetting_phase() {
    let skeleton = skeleton();
    let tree = Arc::new(
        BlendTree1D::new(vec![
            node(
                &skeleton,
                0.0,
                4.0,
                TrackValues::Translation(vec![Vec3::ZERO; 2]),
            ),
            node(
                &skeleton,
                4.0,
                2.0,
                TrackValues::Translation(vec![Vec3::X * 4.0; 2]),
            ),
            node(
                &skeleton,
                8.0,
                1.0,
                TrackValues::Translation(vec![Vec3::X * 8.0; 2]),
            ),
        ])
        .unwrap(),
    );
    let mut runtime = BlendTreeRuntime::new(tree, 2.0).unwrap();
    runtime.advance(Duration::from_millis(750), 2.0).unwrap();
    assert_eq!(runtime.phase(), 0.25);
    runtime.advance(Duration::from_millis(375), 6.0).unwrap();
    assert_eq!(runtime.phase(), 0.5);
    assert_eq!(runtime.effective_period(), 1.5);
    assert_eq!(
        runtime.weights(),
        BlendTreeWeights::Pair {
            left: 1,
            right: 2,
            alpha: 0.5,
        }
    );
    assert_eq!(x(runtime.pose()), 6.0);
}

#[test]
fn invalid_intermediate_global_pose_rolls_back_even_when_both_clips_sample() {
    let local = LocalPose::Trs {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };
    let skeleton = Arc::new(
        Skeleton::new(vec![
            SkeletonNode {
                source_index: 0,
                parent: None,
                local,
            },
            SkeletonNode {
                source_index: 1,
                parent: Some(0),
                local,
            },
        ])
        .unwrap(),
    );
    let track = |node, values| {
        AnimationTrack::new(node, vec![0.0, 2.0], values, Interpolation::Linear).unwrap()
    };
    let a = Arc::new(
        AnimationClip::new(
            Arc::clone(&skeleton),
            None,
            vec![track(
                1,
                TrackValues::Translation(vec![Vec3::X * (f32::MAX * 0.9); 2]),
            )],
        )
        .unwrap(),
    );
    let b = Arc::new(
        AnimationClip::new(
            skeleton,
            None,
            vec![
                track(0, TrackValues::Scale(vec![Vec3::splat(4.0); 2])),
                track(
                    1,
                    TrackValues::Translation(vec![Vec3::X * (f32::MAX * 0.2); 2]),
                ),
            ],
        )
        .unwrap(),
    );
    assert!(a.sample(0.5).is_ok());
    assert!(b.sample(0.5).is_ok());
    let tree = Arc::new(
        BlendTree1D::new(vec![
            BlendTreeNode {
                position: 0.0,
                clip: a,
            },
            BlendTreeNode {
                position: 4.0,
                clip: b,
            },
        ])
        .unwrap(),
    );
    let mut runtime = BlendTreeRuntime::new(tree, 0.0).unwrap();
    let before = runtime.clone();
    assert_eq!(
        runtime
            .advance(Duration::from_millis(500), 2.0)
            .unwrap_err(),
        AnimationError::InvalidGlobal { node: 1 }
    );
    assert_state(&runtime, &before);
}
