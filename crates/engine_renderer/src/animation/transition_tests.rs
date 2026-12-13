use std::{sync::Arc, time::Duration};

use glam::{Quat, Vec3};

use super::{
    AnimationClip, AnimationError, AnimationPlayer, AnimationTrack, AnimationTransition,
    Interpolation, LocalPose, PhasePolicy, PlaybackMode, Pose, Skeleton, SkeletonNode, TrackValues,
    TransitionConfig, TransitionCurve,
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

fn player(
    skeleton: &Arc<Skeleton>,
    duration: f32,
    from: f32,
    to: f32,
    mode: PlaybackMode,
) -> AnimationPlayer {
    let (times, values) = if duration == 0.0 {
        (vec![0.0], vec![Vec3::X * from])
    } else {
        (vec![0.0, duration], vec![Vec3::X * from, Vec3::X * to])
    };
    let track = AnimationTrack::new(
        0,
        times,
        TrackValues::Translation(values),
        Interpolation::Linear,
    )
    .unwrap();
    let clip = Arc::new(AnimationClip::new(Arc::clone(skeleton), None, vec![track]).unwrap());
    AnimationPlayer::new(clip, mode)
}

fn scale_player(skeleton: &Arc<Skeleton>, from: Vec3, to: Vec3) -> AnimationPlayer {
    let track = AnimationTrack::new(
        0,
        vec![0.0, 2.0],
        TrackValues::Scale(vec![from, to]),
        Interpolation::Linear,
    )
    .unwrap();
    let clip = Arc::new(AnimationClip::new(Arc::clone(skeleton), None, vec![track]).unwrap());
    AnimationPlayer::new(clip, PlaybackMode::Once)
}

fn linear(duration: Duration) -> TransitionConfig {
    TransitionConfig {
        duration,
        curve: TransitionCurve::Linear,
        ..TransitionConfig::default()
    }
}

fn assert_x(pose: &Pose, expected: f32) {
    let actual = pose.globals()[0].transform_point3(Vec3::ZERO).x;
    assert!((actual - expected).abs() < 1e-5, "{actual} != {expected}");
}

fn assert_pose(actual: &Pose, expected: &Pose) {
    assert!(Arc::ptr_eq(actual.skeleton(), expected.skeleton()));
    assert_eq!(actual.locals(), expected.locals());
    assert_eq!(actual.local_matrices(), expected.local_matrices());
    assert_eq!(actual.globals(), expected.globals());
}

fn assert_state(actual: &AnimationTransition, expected: &AnimationTransition) {
    assert_pose(actual.pose(), expected.pose());
    assert!(Arc::ptr_eq(
        actual.target().player().unwrap().clip(),
        expected.target().player().unwrap().clip()
    ));
    assert_eq!(
        actual.target().player().unwrap().time(),
        expected.target().player().unwrap().time()
    );
    assert_eq!(
        actual.target().player().unwrap().mode(),
        expected.target().player().unwrap().mode()
    );
    assert_eq!(actual.target().speed(), expected.target().speed());
    assert_eq!(actual.elapsed(), expected.elapsed());
    assert_eq!(actual.progress(), expected.progress());
    assert_eq!(actual.uses_snapshot(), expected.uses_snapshot());
    assert_eq!(actual.speed(), expected.speed());
    assert_eq!(actual.is_paused(), expected.is_paused());
    match (actual.source_player(), expected.source_player()) {
        (Some(a), Some(b)) => {
            assert!(Arc::ptr_eq(a.clip(), b.clip()));
            assert_eq!(a.time(), b.time());
            assert_eq!(a.mode(), b.mode());
            assert_eq!(a.speed(), b.speed());
        }
        (None, None) => {}
        _ => panic!("Source kind changed"),
    }
}

#[test]
fn curves_preserve_endpoints_and_reject_invalid_progress() {
    for curve in [TransitionCurve::Linear, TransitionCurve::Smoothstep] {
        assert_eq!(curve.weight(0.0).unwrap(), 0.0);
        assert_eq!(curve.weight(1.0).unwrap(), 1.0);
        assert_eq!(curve.weight(0.5).unwrap(), 0.5);
        for invalid in [-0.1, 1.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                curve.weight(invalid),
                Err(AnimationError::InvalidBlendWeight)
            );
        }
    }
    assert_eq!(TransitionCurve::Linear.weight(0.25).unwrap(), 0.25);
    assert_eq!(TransitionCurve::Smoothstep.weight(0.25).unwrap(), 0.15625);
    assert_eq!(
        TransitionConfig::default().curve,
        TransitionCurve::Smoothstep
    );
}

#[test]
fn live_players_advance_and_target_keeps_overshoot() {
    let skeleton = skeleton();
    let mut source = player(&skeleton, 4.0, 0.0, 4.0, PlaybackMode::Loop);
    source.seek(1.0).unwrap();
    let target = player(&skeleton, 4.0, 10.0, 18.0, PlaybackMode::Loop);
    let mut transition = AnimationTransition::new(source).unwrap();
    let before = transition.pose().clone();
    assert!(
        transition
            .transition_to(target, linear(Duration::from_secs(1)))
            .unwrap()
    );
    assert_pose(transition.pose(), &before);
    assert_eq!(transition.progress(), 0.0);
    assert_x(
        transition.advance(Duration::from_millis(250)).unwrap(),
        3.5625,
    );
    assert_eq!(transition.source_player().unwrap().time(), 1.25);
    assert_eq!(transition.target().player().unwrap().time(), 0.25);
    assert_eq!(transition.elapsed(), Some(0.25));
    assert_x(transition.advance(Duration::from_secs(1)).unwrap(), 12.5);
    assert!(!transition.is_transitioning());
    assert_eq!(transition.elapsed(), None);
    assert_eq!(transition.progress(), 1.0);
    assert_eq!(transition.target().player().unwrap().time(), 1.25);
    assert!(transition.source_player().is_none());
    assert_pose(transition.pose(), &transition.target().sample().unwrap());
    assert_x(
        transition.advance(Duration::from_millis(250)).unwrap(),
        13.0,
    );
}

#[test]
fn smoothstep_changes_the_pose_not_the_clock() {
    let skeleton = skeleton();
    let source = player(&skeleton, 2.0, 0.0, 0.0, PlaybackMode::Loop);
    let target = player(&skeleton, 2.0, 16.0, 16.0, PlaybackMode::Loop);
    let mut transition = AnimationTransition::new(source).unwrap();
    transition
        .transition_to(
            target,
            TransitionConfig {
                duration: Duration::from_secs(1),
                ..TransitionConfig::default()
            },
        )
        .unwrap();
    assert_x(transition.advance(Duration::from_millis(250)).unwrap(), 2.5);
    assert_eq!(transition.progress(), 0.25);
    assert_eq!(transition.target().player().unwrap().time(), 0.25);
}

#[test]
fn phase_matching_uses_previous_target_and_falls_back_to_restart() {
    let skeleton = skeleton();
    let mut source = player(&skeleton, 4.0, 0.0, 4.0, PlaybackMode::Loop);
    source.seek(3.0).unwrap();
    let target = player(&skeleton, 2.0, 0.0, 2.0, PlaybackMode::Loop);
    let config = TransitionConfig {
        phase: PhasePolicy::MatchNormalizedPhase,
        duration: Duration::from_secs(1),
        ..TransitionConfig::default()
    };
    let mut transition = AnimationTransition::new(source).unwrap();
    transition.transition_to(target, config).unwrap();
    assert_eq!(transition.target().player().unwrap().time(), 1.5);
    transition.advance(Duration::from_millis(250)).unwrap();
    let next = player(&skeleton, 8.0, 0.0, 8.0, PlaybackMode::Loop);
    transition.transition_to(next, config).unwrap();
    assert!(transition.uses_snapshot());
    assert_eq!(transition.target().player().unwrap().time(), 7.0);
    for (duration, mode) in [(2.0, PlaybackMode::Once), (0.0, PlaybackMode::Loop)] {
        let next = player(&skeleton, duration, 1.0, 1.0, mode);
        let mut candidate = transition.clone();
        candidate.transition_to(next, config).unwrap();
        assert_eq!(candidate.target().player().unwrap().time(), 0.0);
        let next = player(&skeleton, 4.0, 0.0, 4.0, PlaybackMode::Loop);
        candidate.transition_to(next, config).unwrap();
        assert_eq!(candidate.target().player().unwrap().time(), 0.0);
    }
}

#[test]
fn interruption_uses_exact_snapshot_and_never_nests_players() {
    let skeleton = skeleton();
    let source = player(&skeleton, 2.0, 0.0, 0.0, PlaybackMode::Loop);
    let target = player(&skeleton, 2.0, 10.0, 10.0, PlaybackMode::Loop);
    let mut transition = AnimationTransition::new(source).unwrap();
    let config = linear(Duration::from_secs(1));
    transition.transition_to(target, config).unwrap();
    transition.advance(Duration::from_millis(250)).unwrap();
    let before = transition.pose().clone();
    let next = player(&skeleton, 2.0, 20.0, 20.0, PlaybackMode::Loop);
    transition.transition_to(next, config).unwrap();
    assert!(transition.uses_snapshot());
    assert!(transition.source_player().is_none());
    assert_pose(transition.pose(), &before);
    assert_x(
        transition.advance(Duration::from_millis(500)).unwrap(),
        11.25,
    );
    for i in 0..8 {
        let before = transition.pose().clone();
        let next = player(&skeleton, 2.0, i as f32, i as f32, PlaybackMode::Loop);
        transition.transition_to(next, config).unwrap();
        assert_pose(transition.pose(), &before);
        assert!(transition.uses_snapshot());
        assert!(transition.source_player().is_none());
        transition.advance(Duration::from_millis(125)).unwrap();
    }
    transition.advance(Duration::from_secs(1)).unwrap();
    assert!(!transition.is_transitioning());
    assert!(!transition.uses_snapshot());
    assert_x(transition.pose(), 7.0);
}

#[test]
fn immediate_switch_and_explicit_restart_work_while_paused() {
    let skeleton = skeleton();
    let source = player(&skeleton, 4.0, 0.0, 4.0, PlaybackMode::Loop);
    let mut transition = AnimationTransition::new(source).unwrap();
    transition.advance(Duration::from_secs(1)).unwrap();
    transition.set_paused(true);
    let duplicate = transition.target().player().unwrap().clone();
    let before = transition.clone();
    assert!(
        !transition
            .transition_to(duplicate.clone(), linear(Duration::ZERO))
            .unwrap()
    );
    assert_state(&transition, &before);
    assert!(
        transition
            .transition_to(
                duplicate,
                TransitionConfig {
                    duration: Duration::ZERO,
                    restart: true,
                    ..TransitionConfig::default()
                }
            )
            .unwrap()
    );
    assert_eq!(transition.target().player().unwrap().time(), 0.0);
    let next = player(&skeleton, 2.0, 8.0, 8.0, PlaybackMode::Once);
    transition
        .transition_to(next, linear(Duration::ZERO))
        .unwrap();
    assert_x(transition.pose(), 8.0);
    assert!(!transition.is_transitioning());
    assert!(transition.is_paused());
    let next = player(&skeleton, 2.0, 12.0, 12.0, PlaybackMode::Loop);
    transition
        .transition_to(next, linear(Duration::from_secs(1)))
        .unwrap();
    assert_x(transition.pose(), 8.0);
    let before = transition.clone();
    transition.advance(Duration::from_secs(3)).unwrap();
    assert_state(&transition, &before);
}

#[test]
fn pause_and_global_rate_are_independent_of_individual_rates() {
    let skeleton = skeleton();
    let mut source = player(&skeleton, 8.0, 0.0, 8.0, PlaybackMode::Loop);
    source.set_speed(0.5).unwrap();
    let target = player(&skeleton, 8.0, 0.0, 8.0, PlaybackMode::Loop);
    let mut transition = AnimationTransition::new(source).unwrap();
    transition
        .transition_to(target, linear(Duration::from_secs(2)))
        .unwrap();
    transition.set_target_speed(3.0).unwrap();
    transition.set_speed(2.0).unwrap();
    transition.advance(Duration::from_millis(250)).unwrap();
    assert_eq!(transition.elapsed(), Some(0.5));
    assert_eq!(transition.source_player().unwrap().time(), 0.25);
    assert_eq!(transition.target().player().unwrap().time(), 1.5);
    transition.set_paused(true);
    let before = transition.clone();
    transition.advance(Duration::from_secs(100)).unwrap();
    assert_state(&transition, &before);
    transition.set_paused(false);
    transition.set_speed(0.0).unwrap();
    let before = transition.clone();
    transition.advance(Duration::from_secs(100)).unwrap();
    assert_state(&transition, &before);
    for invalid in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            transition.set_speed(invalid),
            Err(AnimationError::InvalidPlaybackSpeed)
        );
        assert_eq!(
            transition.set_target_speed(invalid),
            Err(AnimationError::InvalidPlaybackSpeed)
        );
        assert_state(&transition, &before);
    }
    transition.set_speed(2.0).unwrap();
    transition.set_target_speed(0.0).unwrap();
    transition.advance(Duration::from_millis(250)).unwrap();
    assert_eq!(transition.elapsed(), Some(1.0));
    assert_eq!(transition.target().player().unwrap().time(), 1.5);
    assert_eq!(transition.source_player().unwrap().time(), 0.5);
}

#[test]
fn once_holds_end_and_zero_duration_clip_is_supported() {
    let skeleton = skeleton();
    let source = player(&skeleton, 0.0, 0.0, 0.0, PlaybackMode::Loop);
    let target = player(&skeleton, 0.5, 0.0, 5.0, PlaybackMode::Once);
    let mut transition = AnimationTransition::new(source).unwrap();
    transition
        .transition_to(target, linear(Duration::from_secs(2)))
        .unwrap();
    assert_x(transition.advance(Duration::from_secs(1)).unwrap(), 2.5);
    assert!(transition.target().is_finished());
    assert!(transition.is_transitioning());
    assert_eq!(transition.source_player().unwrap().time(), 0.0);
    assert_x(transition.advance(Duration::from_secs(1)).unwrap(), 5.0);
    assert_x(transition.advance(Duration::from_secs(10)).unwrap(), 5.0);
    assert_eq!(transition.target().player().unwrap().time(), 0.5);
    let next = player(&skeleton, 0.0, 9.0, 9.0, PlaybackMode::Once);
    transition
        .transition_to(next, linear(Duration::ZERO))
        .unwrap();
    assert!(transition.target().is_finished());
    assert_x(transition.advance(Duration::from_secs(1)).unwrap(), 9.0);
}

#[test]
fn failed_requests_preserve_active_fade_and_pose() {
    let skeleton = skeleton();
    let source = player(&skeleton, 4.0, 0.0, 4.0, PlaybackMode::Loop);
    let target = player(&skeleton, 4.0, 8.0, 8.0, PlaybackMode::Loop);
    let mut transition = AnimationTransition::new(source).unwrap();
    let config = linear(Duration::from_secs(1));
    transition.transition_to(target, config).unwrap();
    transition.advance(Duration::from_millis(250)).unwrap();
    let before = transition.clone();
    let other = Arc::new(Skeleton::new(skeleton.nodes().to_vec()).unwrap());
    let wrong = player(&other, 2.0, 0.0, 0.0, PlaybackMode::Loop);
    assert_eq!(
        transition.transition_to(wrong.clone(), config),
        Err(AnimationError::SkeletonMismatch)
    );
    assert_eq!(
        transition.transition_to(wrong, linear(Duration::ZERO)),
        Err(AnimationError::SkeletonMismatch)
    );
    let signed = Vec3::new(-1.0, -1.0, 1.0);
    let incompatible = scale_player(&skeleton, signed, signed);
    assert_eq!(
        transition.transition_to(incompatible.clone(), config),
        Err(AnimationError::IncompatibleBlendScale { node: 0 })
    );
    assert_state(&transition, &before);
    // An immediate switch does not interpolate, so different scale signs are OK.
    transition
        .transition_to(incompatible, linear(Duration::ZERO))
        .unwrap();
    assert!(!transition.is_transitioning());
    assert_pose(transition.pose(), &transition.target().sample().unwrap());
}

#[test]
fn failed_source_target_or_blend_roll_back_both_clocks() {
    let skeleton = skeleton();
    let signed = Vec3::new(-1.0, -1.0, 1.0);
    let regular = player(&skeleton, 4.0, 0.0, 4.0, PlaybackMode::Once);
    let singular = scale_player(&skeleton, Vec3::ONE, signed);
    for (source, target) in [
        (regular.clone(), singular.clone()),
        (singular.clone(), regular.clone()),
    ] {
        let mut transition = AnimationTransition::new(source).unwrap();
        transition
            .transition_to(target, linear(Duration::from_secs(3)))
            .unwrap();
        transition.advance(Duration::from_millis(500)).unwrap();
        let before = transition.clone();
        assert_eq!(
            transition.advance(Duration::from_millis(500)).unwrap_err(),
            AnimationError::InvalidLocal { node: 0 }
        );
        assert_state(&transition, &before);
    }
    let mut transition = AnimationTransition::new(regular).unwrap();
    transition
        .transition_to(singular, linear(Duration::from_secs(3)))
        .unwrap();
    let before = transition.clone();
    // The target sample is valid at 1.5s, but its scale signs differ.
    assert_eq!(
        transition.advance(Duration::from_millis(1500)).unwrap_err(),
        AnimationError::IncompatibleBlendScale { node: 0 }
    );
    assert_state(&transition, &before);
    transition.set_speed(f64::MAX).unwrap();
    let before = transition.clone();
    assert_eq!(
        transition.advance(Duration::from_secs(2)).unwrap_err(),
        AnimationError::InvalidAnimationTime
    );
    assert_state(&transition, &before);
}

#[test]
fn completion_does_not_evaluate_obsolete_source_and_clones_are_independent() {
    let skeleton = skeleton();
    let source = scale_player(&skeleton, Vec3::ONE, Vec3::new(-1.0, -1.0, 1.0));
    let target = player(&skeleton, 4.0, 0.0, 4.0, PlaybackMode::Loop);
    let mut a = AnimationTransition::new(source).unwrap();
    a.transition_to(target, linear(Duration::from_secs(1)))
        .unwrap();
    let mut b = a.clone();
    assert!(Arc::ptr_eq(
        a.target().player().unwrap().clip(),
        b.target().player().unwrap().clip()
    ));
    let before_b = b.clone();
    // Source would be singular at 1s, but its contribution is now zero.
    assert_x(a.advance(Duration::from_secs(1)).unwrap(), 1.0);
    assert!(!a.is_transitioning());
    assert_state(&b, &before_b);
    b.advance(Duration::from_millis(250)).unwrap();
    assert!(b.is_transitioning());
    assert_eq!(b.target().player().unwrap().time(), 0.25);
    assert_eq!(a.target().player().unwrap().time(), 1.0);
}

#[test]
fn invalid_initial_target_and_global_blend_leave_state_unchanged() {
    let skeleton = Arc::new(
        Skeleton::new(vec![
            SkeletonNode {
                source_index: 0,
                parent: None,
                local: LocalPose::Trs {
                    translation: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                },
            },
            SkeletonNode {
                source_index: 1,
                parent: Some(0),
                local: LocalPose::Trs {
                    translation: Vec3::X * (0.9 * f32::MAX),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                },
            },
        ])
        .unwrap(),
    );
    let source = player(&skeleton, 0.0, 0.0, 0.0, PlaybackMode::Loop);
    let mut transition = AnimationTransition::new(source).unwrap();
    let before = transition.clone();
    let scale = || {
        AnimationTrack::new(
            0,
            vec![0.0],
            TrackValues::Scale(vec![Vec3::splat(4.0)]),
            Interpolation::Step,
        )
        .unwrap()
    };
    let invalid = Arc::new(AnimationClip::new(Arc::clone(&skeleton), None, vec![scale()]).unwrap());
    let invalid = AnimationPlayer::new(invalid, PlaybackMode::Loop);
    let config = linear(Duration::from_secs(1));
    assert_eq!(
        transition.transition_to(invalid.clone(), config),
        Err(AnimationError::InvalidGlobal { node: 1 })
    );
    assert_eq!(
        transition.transition_to(invalid, linear(Duration::ZERO)),
        Err(AnimationError::InvalidGlobal { node: 1 })
    );
    assert_state(&transition, &before);

    let child = AnimationTrack::new(
        1,
        vec![0.0],
        TrackValues::Translation(vec![Vec3::X * (0.2 * f32::MAX)]),
        Interpolation::Step,
    )
    .unwrap();
    let clip =
        Arc::new(AnimationClip::new(Arc::clone(&skeleton), None, vec![scale(), child]).unwrap());
    let target = AnimationPlayer::new(clip, PlaybackMode::Loop);
    transition.transition_to(target, config).unwrap();
    let before = transition.clone();
    assert_eq!(
        transition.advance(Duration::from_millis(500)).unwrap_err(),
        AnimationError::InvalidGlobal { node: 1 }
    );
    assert_state(&transition, &before);
    // Duplicate request does not replace or reset the active fade.
    assert!(
        !transition
            .transition_to(transition.target().player().unwrap().clone(), config)
            .unwrap()
    );
    assert_state(&transition, &before);
}

#[test]
fn cached_pose_is_shared_only_until_a_new_output_is_evaluated() {
    let skeleton = skeleton();
    let source = player(&skeleton, 2.0, 0.0, 2.0, PlaybackMode::Loop);
    let mut transition = AnimationTransition::new(source).unwrap();
    let before = transition.clone();
    assert!(transition.shares_pose(&before));
    transition.advance(Duration::from_secs(2)).unwrap();
    assert!(transition.shares_pose(&before));
    transition.set_target_speed(0.0).unwrap();
    transition.advance(Duration::from_secs(1)).unwrap();
    assert!(transition.shares_pose(&before));
    transition.set_target_speed(1.0).unwrap();
    transition.advance(Duration::from_millis(250)).unwrap();
    assert!(!transition.shares_pose(&before));
    assert_x(before.pose(), 0.0);
    assert_x(transition.pose(), 0.25);

    let once = player(&skeleton, 0.5, 0.0, 5.0, PlaybackMode::Once);
    transition
        .transition_to(once, linear(Duration::ZERO))
        .unwrap();
    transition.advance(Duration::from_secs(1)).unwrap();
    let end = transition.clone();
    transition.advance(Duration::from_secs(1)).unwrap();
    assert!(transition.shares_pose(&end));
    // The reuse path must not bypass clock overflow validation.
    transition.set_target_speed(f64::MAX).unwrap();
    assert_eq!(
        transition.advance(Duration::from_secs(2)).unwrap_err(),
        AnimationError::InvalidAnimationTime
    );
    assert!(transition.shares_pose(&end));
    let constant = player(&skeleton, 0.0, 9.0, 9.0, PlaybackMode::Loop);
    transition
        .transition_to(constant, linear(Duration::ZERO))
        .unwrap();
    let constant = transition.clone();
    transition.advance(Duration::from_secs(1)).unwrap();
    assert!(transition.shares_pose(&constant));
}

#[test]
fn interrupted_snapshot_reuses_the_committed_output_without_aliasing_mutations() {
    let skeleton = skeleton();
    let mut transition =
        AnimationTransition::new(player(&skeleton, 2.0, 0.0, 2.0, PlaybackMode::Loop)).unwrap();
    let config = linear(Duration::from_secs(1));
    transition
        .transition_to(
            player(&skeleton, 2.0, 10.0, 12.0, PlaybackMode::Loop),
            config,
        )
        .unwrap();
    transition.advance(Duration::from_millis(250)).unwrap();
    let before = transition.clone();
    transition
        .transition_to(
            player(&skeleton, 2.0, 20.0, 22.0, PlaybackMode::Loop),
            config,
        )
        .unwrap();
    assert!(transition.uses_snapshot());
    assert!(transition.shares_pose(&before));
    transition.advance(Duration::from_millis(250)).unwrap();
    assert!(!transition.shares_pose(&before));
    assert_x(before.pose(), 2.75);
    assert_x(transition.pose(), 7.125);
}
