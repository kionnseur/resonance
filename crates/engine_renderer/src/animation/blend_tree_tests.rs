use std::sync::Arc;

use glam::{Quat, Vec3};

use super::{
    AnimationClip, AnimationError, AnimationTrack, BlendTree1D, BlendTreeNode, BlendTreeWeights,
    Interpolation, LocalPose, Skeleton, SkeletonNode, TrackValues,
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

fn node(skeleton: &Arc<Skeleton>, position: f32, duration: f32, name: &str) -> BlendTreeNode {
    let times = if duration == 0.0 {
        vec![0.0]
    } else {
        vec![0.0, duration]
    };
    let values = vec![Vec3::ZERO; times.len()];
    let track = AnimationTrack::new(
        0,
        times,
        TrackValues::Translation(values),
        Interpolation::Linear,
    )
    .unwrap();
    BlendTreeNode {
        position,
        clip: Arc::new(
            AnimationClip::new(Arc::clone(skeleton), Some(name.into()), vec![track]).unwrap(),
        ),
    }
}

fn tree(positions: &[f32]) -> BlendTree1D {
    let skeleton = skeleton();
    BlendTree1D::new(
        positions
            .iter()
            .map(|&position| node(&skeleton, position, 1.0, "Cycle"))
            .collect(),
    )
    .unwrap()
}

#[test]
fn empty_tree_is_rejected() {
    assert_eq!(
        BlendTree1D::new(vec![]).unwrap_err(),
        AnimationError::EmptyBlendTree
    );
}

#[test]
fn nonfinite_positions_are_rejected() {
    let skeleton = skeleton();
    for position in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            BlendTree1D::new(vec![
                node(&skeleton, 0.0, 1.0, "Idle"),
                node(&skeleton, position, 1.0, "Invalid"),
            ])
            .unwrap_err(),
            AnimationError::InvalidBlendTreePosition { node: 1 }
        );
    }
}

#[test]
fn duplicate_positions_include_signed_zero() {
    let skeleton = skeleton();
    for (a, b) in [(2.0, 2.0), (-0.0, 0.0), (0.0, -0.0)] {
        assert_eq!(
            BlendTree1D::new(vec![
                node(&skeleton, a, 1.0, "A"),
                node(&skeleton, 4.0, 1.0, "C"),
                node(&skeleton, b, 1.0, "B"),
            ])
            .unwrap_err(),
            AnimationError::DuplicateBlendTreePosition { node: 1 }
        );
    }
}

#[test]
fn clips_must_share_the_same_skeleton_allocation() {
    let a = skeleton();
    let b = skeleton();
    assert_eq!(a.nodes(), b.nodes());
    assert!(!Arc::ptr_eq(&a, &b));
    assert_eq!(
        BlendTree1D::new(vec![node(&a, 0.0, 1.0, "A"), node(&b, 1.0, 1.0, "B")]).unwrap_err(),
        AnimationError::SkeletonMismatch
    );
}

#[test]
fn zero_duration_clip_is_rejected_even_for_singleton() {
    let skeleton = skeleton();
    let still = node(&skeleton, 0.0, 0.0, "Still");
    assert_eq!(still.clip.duration(), 0.0);
    assert_eq!(
        BlendTree1D::new(vec![still.clone()]).unwrap_err(),
        AnimationError::InvalidBlendTreeDuration { node: 0 }
    );
    assert_eq!(
        BlendTree1D::new(vec![node(&skeleton, 1.0, 1.0, "Cycle"), still]).unwrap_err(),
        AnimationError::InvalidBlendTreeDuration { node: 1 }
    );
}

#[test]
fn sorting_preserves_clip_identity_and_duration() {
    let skeleton = skeleton();
    let idle = node(&skeleton, 0.0, 2.4, "Idle");
    let walk = node(&skeleton, 4.0, 1.2, "Walk");
    let other = node(&skeleton, -2.0, 3.0, "Other");
    let tree = BlendTree1D::new(vec![walk.clone(), idle.clone(), other.clone()]).unwrap();
    assert!(Arc::ptr_eq(tree.skeleton(), &skeleton));
    for (actual, expected) in tree.nodes().iter().zip([other, idle, walk]) {
        assert_eq!(actual.position, expected.position);
        assert!(Arc::ptr_eq(&actual.clip, &expected.clip));
        assert_eq!(actual.clip.duration(), expected.clip.duration());
    }
}

#[test]
fn singleton_resolves_every_finite_parameter() {
    let tree = tree(&[3.0]);
    for parameter in [-f32::MAX, -1.0, 3.0, 9.0, f32::MAX] {
        assert_eq!(
            tree.resolve(parameter),
            Ok(BlendTreeWeights::Single { index: 0 })
        );
    }
}

#[test]
fn nonfinite_parameters_are_rejected_even_for_singleton() {
    for positions in [&[0.0][..], &[0.0, 4.0][..]] {
        let tree = tree(positions);
        for parameter in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                tree.resolve(parameter),
                Err(AnimationError::InvalidBlendTreeParameter)
            );
        }
    }
}

#[test]
fn clamps_and_exact_nodes_resolve_single_contributions() {
    let tree = tree(&[8.0, -2.0, -0.0, 4.0]);
    for (parameter, index) in [
        (-f32::MAX, 0),
        (-2.0, 0),
        (-0.0, 1),
        (0.0, 1),
        (4.0, 2),
        (8.0, 3),
        (f32::MAX, 3),
    ] {
        assert_eq!(
            tree.resolve(parameter),
            Ok(BlendTreeWeights::Single { index })
        );
    }
}

#[test]
fn interpolation_uses_adjacent_nodes_and_local_span() {
    let tree = tree(&[9.0, 0.0, 3.0]);
    for (parameter, left, right, alpha) in [
        (0.75, 0, 1, 0.25),
        (1.5, 0, 1, 0.5),
        (4.5, 1, 2, 0.25),
        (7.5, 1, 2, 0.75),
    ] {
        assert_eq!(
            tree.resolve(parameter),
            Ok(BlendTreeWeights::Pair { left, right, alpha })
        );
    }
}

#[test]
fn extreme_f32_positions_do_not_overflow_the_span() {
    let tree = tree(&[-f32::MAX, f32::MAX]);
    for (parameter, alpha) in [(-f32::MAX / 2.0, 0.25), (0.0, 0.5), (f32::MAX / 2.0, 0.75)] {
        assert_eq!(
            tree.resolve(parameter),
            Ok(BlendTreeWeights::Pair {
                left: 0,
                right: 1,
                alpha,
            })
        );
    }
}

#[test]
fn distinct_subnormal_positions_are_not_treated_as_duplicates() {
    let tiny = f32::from_bits(1);
    let tree = tree(&[0.0, 2.0 * tiny]);
    assert_eq!(
        tree.resolve(tiny),
        Ok(BlendTreeWeights::Pair {
            left: 0,
            right: 1,
            alpha: 0.5,
        })
    );
}

#[test]
fn rounded_zero_weight_contributions_are_canonicalized() {
    let positive = tree(&[0.0, f32::MAX]);
    assert_eq!(
        positive.resolve(f32::from_bits(1)),
        Ok(BlendTreeWeights::Single { index: 0 })
    );
    let wide = tree(&[-f32::MAX, 0.0]);
    assert_eq!(
        wide.resolve(-f32::from_bits(1)),
        Ok(BlendTreeWeights::Single { index: 1 })
    );
}

#[test]
fn dense_grid_keeps_weights_normalized_and_reconstructs_parameter() {
    let tree = tree(&[-5.0, -2.0, 0.0, 3.0, 11.0]);
    for step in -100..=150 {
        let parameter = step as f32 * 0.1;
        let expected = parameter.clamp(-5.0, 11.0);
        let actual = match tree.resolve(parameter).unwrap() {
            BlendTreeWeights::Single { index } => tree.nodes()[index].position,
            BlendTreeWeights::Pair { left, right, alpha } => {
                assert_eq!(right, left + 1);
                assert!(alpha > 0.0 && alpha < 1.0);
                let other = 1.0 - alpha;
                assert!(other > 0.0);
                assert!((other + alpha - 1.0).abs() <= f32::EPSILON);
                let a = tree.nodes()[left].position;
                let b = tree.nodes()[right].position;
                assert!(a < parameter && parameter < b);
                other * a + alpha * b
            }
        };
        assert!((actual - expected).abs() < 2e-6);
    }
}
