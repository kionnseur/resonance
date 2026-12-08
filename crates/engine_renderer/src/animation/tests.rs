use std::sync::Arc;

use glam::{Mat4, Quat, Vec3, Vec4};

use super::{AnimationError, LocalPose, Pose, Skeleton, SkeletonNode, Skin};

fn node(source_index: usize, parent: Option<usize>, local: Mat4) -> SkeletonNode {
    SkeletonNode {
        source_index,
        parent,
        local: LocalPose::Matrix(local),
    }
}

fn skeleton() -> Arc<Skeleton> {
    Arc::new(
        Skeleton::new(vec![
            node(12, None, Mat4::IDENTITY),
            node(30, Some(0), Mat4::from_translation(Vec3::X)),
            node(4, Some(1), Mat4::from_translation(Vec3::X)),
            node(99, None, Mat4::from_translation(Vec3::Y)),
        ])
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
fn hierarchy_uses_parent_order_and_source_mapping() {
    let skeleton = skeleton();
    let mut pose = Pose::new(Arc::clone(&skeleton));
    assert_eq!(skeleton.node_for_source(4), Some(2));
    assert_eq!(skeleton.node_for_source(0), None);
    pose.set_local(
        0,
        LocalPose::Matrix(Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2)),
    )
    .unwrap();
    assert_vec3(
        pose.globals()[2].transform_point3(Vec3::ZERO),
        Vec3::Y * 2.0,
    );
    assert_eq!(pose.globals()[3], Mat4::from_translation(Vec3::Y));
}

#[test]
fn invalid_hierarchy_is_rejected_before_indexing() {
    for parent in [0, 1, usize::MAX] {
        assert_eq!(
            Skeleton::new(vec![node(0, Some(parent), Mat4::IDENTITY)]).unwrap_err(),
            AnimationError::InvalidParent { node: 0, parent }
        );
    }
    assert_eq!(
        Skeleton::new(vec![
            node(7, None, Mat4::IDENTITY),
            node(7, Some(0), Mat4::IDENTITY)
        ])
        .unwrap_err(),
        AnimationError::DuplicateSourceIndex { source_index: 7 }
    );
}

#[test]
fn trs_is_validated_and_affine_shear_is_preserved() {
    let shear = Mat4::from_cols(Vec4::X, Vec4::new(0.5, 1.0, 0.0, 0.0), Vec4::Z, Vec4::W);
    let skeleton = Arc::new(
        Skeleton::new(vec![node(0, None, shear), node(1, Some(0), Mat4::IDENTITY)]).unwrap(),
    );
    let mut pose = Pose::new(skeleton);
    let local = LocalPose::Trs {
        translation: Vec3::X,
        rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        scale: Vec3::new(2.0, 1.0, 1.0),
    };
    pose.set_local(1, local).unwrap();
    assert_eq!(pose.local_matrices()[0], shear);
    assert_vec3(
        pose.globals()[1].transform_point3(Vec3::X),
        Vec3::new(2.0, 2.0, 0.0),
    );
    for rotation in [
        Quat::from_xyzw(0.0, 0.0, 0.0, 0.0),
        Quat::from_xyzw(0.0, 0.0, 0.0, 2.0),
        Quat::from_xyzw(f32::NAN, 0.0, 0.0, 1.0),
    ] {
        assert_eq!(
            pose.set_local(
                1,
                LocalPose::Trs {
                    translation: Vec3::ZERO,
                    rotation,
                    scale: Vec3::ONE
                }
            ),
            Err(AnimationError::InvalidLocal { node: 1 })
        );
    }
    pose.set_local(
        1,
        LocalPose::Trs {
            translation: Vec3::ZERO,
            rotation: Quat::from_xyzw(0.0, 0.0, 0.0, 1.00001),
            scale: Vec3::ONE,
        },
    )
    .unwrap();
    assert_eq!(pose.local_matrices()[1], Mat4::IDENTITY);
}

#[test]
fn invalid_local_or_global_does_not_commit_a_partial_pose() {
    let mut pose = Pose::new(skeleton());
    let before = pose.clone();
    for matrix in [
        Mat4::from_scale(Vec3::ZERO),
        Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)),
        Mat4::from_translation(Vec3::splat(f32::NAN)),
        Mat4::from_cols(Vec4::W, Vec4::Y, Vec4::Z, Vec4::W),
    ] {
        let mut candidate = pose.locals().to_vec();
        candidate[0] = LocalPose::Matrix(Mat4::from_translation(Vec3::Z));
        candidate[2] = LocalPose::Matrix(matrix);
        assert_eq!(
            pose.replace_locals(candidate),
            Err(AnimationError::InvalidLocal { node: 2 })
        );
        assert_eq!(pose.locals(), before.locals());
        assert_eq!(pose.globals(), before.globals());
    }
    let mut candidate = pose.locals().to_vec();
    let huge = LocalPose::Matrix(Mat4::from_translation(Vec3::X * (f32::MAX * 0.75)));
    candidate[0] = huge;
    candidate[1] = huge;
    assert_eq!(
        pose.replace_locals(candidate),
        Err(AnimationError::InvalidGlobal { node: 1 })
    );
    assert_eq!(pose.local_matrices(), before.local_matrices());
    assert_eq!(pose.globals(), before.globals());
    assert_eq!(
        pose.replace_locals(vec![]),
        Err(AnimationError::WrongLocalCount {
            expected: 4,
            actual: 0
        })
    );
    assert_eq!(
        pose.set_local(100, LocalPose::Matrix(Mat4::IDENTITY)),
        Err(AnimationError::UnknownNode { node: 100 })
    );
}

#[test]
fn poses_share_only_the_skeleton_and_can_reset() {
    let skeleton = skeleton();
    let mut a = Pose::new(Arc::clone(&skeleton));
    let b = a.clone();
    let mut candidate = a.locals().to_vec();
    candidate[0] = LocalPose::Matrix(Mat4::from_translation(Vec3::Y));
    candidate[1] = LocalPose::Matrix(Mat4::from_translation(Vec3::Z));
    a.replace_locals(candidate).unwrap();
    assert!(Arc::ptr_eq(a.skeleton(), b.skeleton()));
    assert_ne!(a.globals(), b.globals());
    assert_eq!(b.globals(), skeleton.default_globals());
    a.reset();
    assert_eq!(a.globals(), b.globals());
    assert_eq!(a.locals(), b.locals());
}

#[test]
fn palette_uses_skin_order_and_inverse_bind_pivot() {
    let skeleton = skeleton();
    let skin = Skin::new(
        Arc::clone(&skeleton),
        vec![2, 0],
        Some(vec![Mat4::from_translation(Vec3::X * -2.0), Mat4::IDENTITY]),
    )
    .unwrap();
    let mut pose = Pose::new(skeleton);
    assert_eq!(
        skin.compute_palette(&pose).unwrap(),
        vec![Mat4::IDENTITY; 2]
    );
    pose.set_local(
        2,
        LocalPose::Trs {
            translation: Vec3::X,
            rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            scale: Vec3::ONE,
        },
    )
    .unwrap();
    let palette = skin.compute_palette(&pose).unwrap();
    assert_eq!(skin.joints()[0].node, 2);
    assert_vec3(
        palette[0].transform_point3(Vec3::X * 3.0),
        Vec3::new(2.0, 1.0, 0.0),
    );
    assert_eq!(palette[1], Mat4::IDENTITY);
}

#[test]
fn missing_inverse_bind_is_identity_not_inverse_of_default_pose() {
    let skeleton = skeleton();
    let skin = Skin::new(Arc::clone(&skeleton), vec![2], None).unwrap();
    let pose = Pose::new(skeleton);
    assert_eq!(skin.joints()[0].inverse_bind, Mat4::IDENTITY);
    assert_eq!(
        skin.compute_palette(&pose).unwrap()[0],
        Mat4::from_translation(Vec3::X * 2.0)
    );
    let unrelated = Pose::new(Arc::new(
        Skeleton::new(pose.skeleton().nodes().to_vec()).unwrap(),
    ));
    assert_eq!(
        skin.compute_palette(&unrelated),
        Err(AnimationError::SkeletonMismatch)
    );
}

#[test]
fn invalid_skins_and_unrepresentable_palettes_are_rejected() {
    let skeleton = skeleton();
    assert_eq!(
        Skin::new(Arc::clone(&skeleton), vec![], None).unwrap_err(),
        AnimationError::EmptySkin
    );
    assert_eq!(
        Skin::new(Arc::clone(&skeleton), vec![4], None).unwrap_err(),
        AnimationError::InvalidJointNode { joint: 0, node: 4 }
    );
    assert_eq!(
        Skin::new(Arc::clone(&skeleton), vec![1, 1], None).unwrap_err(),
        AnimationError::DuplicateJointNode { node: 1 }
    );
    assert_eq!(
        Skin::new(Arc::clone(&skeleton), vec![0], Some(vec![])).unwrap_err(),
        AnimationError::WrongInverseBindCount {
            expected: 1,
            actual: 0
        }
    );
    assert_eq!(
        Skin::new(
            Arc::clone(&skeleton),
            vec![0],
            Some(vec![Mat4::from_scale(Vec3::ZERO)])
        )
        .unwrap_err(),
        AnimationError::InvalidInverseBind { joint: 0 }
    );
    let huge = Mat4::from_translation(Vec3::X * (f32::MAX * 0.75));
    let skin = Skin::new(Arc::clone(&skeleton), vec![0], Some(vec![huge])).unwrap();
    let mut pose = Pose::new(skeleton);
    pose.set_local(0, LocalPose::Matrix(huge)).unwrap();
    assert_eq!(
        skin.compute_palette(&pose),
        Err(AnimationError::InvalidPaletteMatrix { joint: 0 })
    );
}
