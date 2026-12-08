use std::{f32::consts::FRAC_PI_2, sync::Arc};

use glam::{Mat4, Quat, Vec3, Vec4};

use super::{
    AnimationClip, AnimationError, AnimationTrack, Interpolation, LocalPose, Pose, Skeleton,
    SkeletonNode, TrackValues, blend_poses,
};

fn trs(translation: Vec3, rotation: Quat, scale: Vec3) -> LocalPose {
    LocalPose::Trs {
        translation,
        rotation,
        scale,
    }
}

fn skeleton() -> Arc<Skeleton> {
    let shear = Mat4::from_cols(Vec4::X, Vec4::new(0.25, 1.0, 0.0, 0.0), Vec4::Z, Vec4::W);
    Arc::new(
        Skeleton::new(vec![
            SkeletonNode {
                source_index: 0,
                parent: None,
                local: trs(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE),
            },
            SkeletonNode {
                source_index: 1,
                parent: Some(0),
                local: trs(Vec3::X, Quat::IDENTITY, Vec3::ONE),
            },
            SkeletonNode {
                source_index: 2,
                parent: None,
                local: LocalPose::Matrix(shear),
            },
        ])
        .unwrap(),
    )
}

fn assert_vec3(actual: Vec3, expected: Vec3) {
    assert!(
        (actual - expected).abs().max_element() < 1e-5,
        "{actual:?} != {expected:?}"
    );
}

fn assert_exact_pose(actual: &Pose, expected: &Pose) {
    assert!(Arc::ptr_eq(actual.skeleton(), expected.skeleton()));
    assert_eq!(actual.locals(), expected.locals());
    assert_eq!(actual.local_matrices(), expected.local_matrices());
    assert_eq!(actual.globals(), expected.globals());
}

#[test]
fn endpoints_preserve_exact_poses_and_inputs() {
    let skeleton = skeleton();
    let a = Pose::new(Arc::clone(&skeleton));
    let mut b = a.clone();
    b.set_local(
        0,
        trs(Vec3::Z, -Quat::from_rotation_z(0.7), Vec3::splat(2.0)),
    )
    .unwrap();
    let before_a = a.clone();
    let before_b = b.clone();
    for weight in [0.0, -0.0] {
        assert_exact_pose(&blend_poses(&a, &b, weight).unwrap(), &a);
    }
    assert_exact_pose(&blend_poses(&a, &b, 1.0).unwrap(), &b);
    assert_exact_pose(&a, &before_a);
    assert_exact_pose(&b, &before_b);
}

#[test]
fn blend_trs_in_local_space_and_propagate_hierarchy() {
    let a = Pose::new(skeleton());
    let mut b = a.clone();
    b.set_local(
        0,
        trs(
            Vec3::new(2.0, 4.0, 6.0),
            Quat::from_rotation_z(FRAC_PI_2),
            Vec3::splat(3.0),
        ),
    )
    .unwrap();
    let mixed = blend_poses(&a, &b, 0.5).unwrap();
    let LocalPose::Trs {
        translation,
        rotation,
        scale,
    } = mixed.locals()[0]
    else {
        panic!("Expected TRS");
    };
    assert_vec3(translation, Vec3::new(1.0, 2.0, 3.0));
    assert_vec3(scale, Vec3::splat(2.0));
    assert_vec3(
        rotation * Vec3::X,
        Vec3::new(0.5_f32.sqrt(), 0.5_f32.sqrt(), 0.0),
    );
    assert!((rotation.length_squared() - 1.0).abs() < 1e-5);
    assert_vec3(
        mixed.globals()[1].transform_point3(Vec3::ZERO),
        translation + Vec3::new(2.0_f32.sqrt(), 2.0_f32.sqrt(), 0.0),
    );
    assert_eq!(mixed.locals()[2], a.locals()[2]);
    assert_eq!(mixed.local_matrices()[2], a.local_matrices()[2]);
}

#[test]
fn rotations_use_short_arc_and_preserve_equivalent_orientations() {
    let a = Pose::new(skeleton());
    let mut b = a.clone();
    b.set_local(
        0,
        trs(Vec3::ZERO, -Quat::from_rotation_z(FRAC_PI_2), Vec3::ONE),
    )
    .unwrap();
    let mixed = blend_poses(&a, &b, 0.5).unwrap();
    assert_vec3(
        mixed.globals()[0].transform_vector3(Vec3::X),
        Vec3::new(0.5_f32.sqrt(), 0.5_f32.sqrt(), 0.0),
    );
    let mut opposite = a.clone();
    opposite
        .set_local(0, trs(Vec3::ZERO, -Quat::IDENTITY, Vec3::ONE))
        .unwrap();
    for weight in [0.1, 0.5, 0.9] {
        let same = blend_poses(&a, &opposite, weight).unwrap();
        assert_vec3(same.globals()[0].transform_vector3(Vec3::X), Vec3::X);
        assert_vec3(same.globals()[0].transform_vector3(Vec3::Y), Vec3::Y);
        let same = blend_poses(&b, &b, weight).unwrap();
        assert_vec3(
            same.globals()[0].transform_vector3(Vec3::X),
            b.globals()[0].transform_vector3(Vec3::X),
        );
    }
}

#[test]
fn rejects_invalid_weights_and_distinct_skeleton_allocations() {
    let a = Pose::new(skeleton());
    let b = Pose::new(skeleton());
    for weight in [-0.01, 1.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            blend_poses(&a, &a, weight).unwrap_err(),
            AnimationError::InvalidBlendWeight
        );
    }
    for weight in [0.0, 0.5, 1.0] {
        assert_eq!(
            blend_poses(&a, &b, weight).unwrap_err(),
            AnimationError::SkeletonMismatch
        );
    }
}

#[test]
fn rejects_different_matrices_and_mixed_representations_even_at_endpoints() {
    let a = Pose::new(skeleton());
    let mut different = a.clone();
    different
        .set_local(2, LocalPose::Matrix(Mat4::IDENTITY))
        .unwrap();
    let mut mixed = a.clone();
    mixed
        .set_local(2, trs(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE))
        .unwrap();
    for weight in [0.0, 0.5, 1.0] {
        for (source, target) in [(&a, &different), (&a, &mixed), (&mixed, &a)] {
            assert_eq!(
                blend_poses(source, target, weight).unwrap_err(),
                AnimationError::IncompatibleBlendLocal { node: 2 }
            );
        }
    }
}

#[test]
fn rejects_opposite_scale_signs_but_accepts_matching_negative_components() {
    let a = Pose::new(skeleton());
    let mut b = a.clone();
    b.set_local(
        0,
        trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(-1.0, -1.0, 1.0)),
    )
    .unwrap();
    for weight in [0.0, 0.1, 0.5, 1.0] {
        assert_eq!(
            blend_poses(&a, &b, weight).unwrap_err(),
            AnimationError::IncompatibleBlendScale { node: 0 }
        );
    }
    let mut c = b.clone();
    c.set_local(
        0,
        trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(-3.0, -5.0, 3.0)),
    )
    .unwrap();
    let pose = blend_poses(&b, &c, 0.5).unwrap();
    let LocalPose::Trs { scale, .. } = pose.locals()[0] else {
        panic!("Expected TRS")
    };
    assert_vec3(scale, Vec3::new(-2.0, -3.0, 2.0));
}

#[test]
fn extreme_finite_translations_do_not_overflow_interpolation() {
    let mut a = Pose::new(skeleton());
    let mut b = a.clone();
    a.set_local(0, trs(Vec3::X * -f32::MAX, Quat::IDENTITY, Vec3::ONE))
        .unwrap();
    b.set_local(0, trs(Vec3::X * f32::MAX, Quat::IDENTITY, Vec3::ONE))
        .unwrap();
    assert_vec3(
        blend_poses(&a, &b, 0.5).unwrap().globals()[0].transform_point3(Vec3::ZERO),
        Vec3::ZERO,
    );
}

#[test]
fn invalid_intermediate_global_transform_does_not_mutate_inputs() {
    let mut a = Pose::new(skeleton());
    let mut b = a.clone();
    a.set_local(
        1,
        trs(Vec3::X * (f32::MAX * 0.9), Quat::IDENTITY, Vec3::ONE),
    )
    .unwrap();
    b.set_local(0, trs(Vec3::ZERO, Quat::IDENTITY, Vec3::splat(4.0)))
        .unwrap();
    b.set_local(
        1,
        trs(Vec3::X * (f32::MAX * 0.2), Quat::IDENTITY, Vec3::ONE),
    )
    .unwrap();
    let before_a = a.clone();
    let before_b = b.clone();
    assert_eq!(
        blend_poses(&a, &b, 0.5).unwrap_err(),
        AnimationError::InvalidGlobal { node: 1 }
    );
    assert_exact_pose(&a, &before_a);
    assert_exact_pose(&b, &before_b);
}

#[test]
fn sampled_clips_blend_unanimated_properties_from_default_pose() {
    let skeleton = skeleton();
    let translation = AnimationTrack::new(
        0,
        vec![0.0],
        TrackValues::Translation(vec![Vec3::X * 4.0]),
        Interpolation::Step,
    )
    .unwrap();
    let rotation = AnimationTrack::new(
        0,
        vec![0.0],
        TrackValues::Rotation(vec![Quat::from_rotation_z(FRAC_PI_2)]),
        Interpolation::Step,
    )
    .unwrap();
    let a = AnimationClip::new(Arc::clone(&skeleton), None, vec![translation])
        .unwrap()
        .sample(0.0)
        .unwrap();
    let b = AnimationClip::new(skeleton, None, vec![rotation])
        .unwrap()
        .sample(0.0)
        .unwrap();
    let pose = blend_poses(&a, &b, 0.5).unwrap();
    assert_vec3(
        pose.globals()[0].transform_point3(Vec3::ZERO),
        Vec3::X * 2.0,
    );
    assert_vec3(
        pose.globals()[0].transform_vector3(Vec3::X),
        Vec3::new(0.5_f32.sqrt(), 0.5_f32.sqrt(), 0.0),
    );
    assert_eq!(pose.local_matrices()[2], a.local_matrices()[2]);
}
