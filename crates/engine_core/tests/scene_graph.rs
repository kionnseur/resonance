use engine_core::{
    ecs::{Entity, World},
    representation::{ModelAppearance, ModelAssetId, extract_render_items},
    scene::{SceneError, SceneRegistry, scene_of},
    spatial::{
        GlobalTransform, HierarchyError, LocalTransform, Parent, ReparentMode, TransformError,
        TransformPropagation, attach, children_of, cleanup_orphans, despawn_preserving_children,
        despawn_subtree, detach, parent_of, resolve_global, roots,
    },
};
use glam::{Mat4, Quat, Vec3, Vec4};

fn near(a: Mat4, b: Mat4) {
    for (x, y) in a.to_cols_array().into_iter().zip(b.to_cols_array()) {
        assert!((x - y).abs() < 1e-4, "{x} != {y}");
    }
}

fn spawn(world: &mut World, x: f32) -> Entity {
    world.spawn((LocalTransform::from_translation(Vec3::new(x, 0.0, 0.0)).unwrap(),))
}

fn global(world: &World, entity: Entity) -> GlobalTransform {
    *world.get::<&GlobalTransform>(entity).unwrap()
}

#[test]
fn affine_validation_and_inverse() {
    let matrix = Mat4::from_cols(Vec4::X, Vec4::new(0.5, 2.0, 0.0, 0.0), Vec4::Z, Vec4::W);
    let mut local = LocalTransform::from_matrix(matrix).unwrap();
    local.set_translation(Vec3::new(3.0, 4.0, 5.0)).unwrap();
    assert_eq!(local.matrix().y_axis, matrix.y_axis);
    near(
        local.matrix() * local.inverse_matrix().unwrap(),
        Mat4::IDENTITY,
    );
    let old = local;
    assert_eq!(
        local.set_translation(Vec3::splat(f32::NAN)),
        Err(TransformError::NonFinite)
    );
    assert_eq!(local, old);
    assert_eq!(
        LocalTransform::from_matrix(Mat4::ZERO),
        Err(TransformError::NonAffine)
    );
    assert_eq!(
        LocalTransform::from_matrix(Mat4::from_scale(Vec3::ZERO)),
        Err(TransformError::NonInvertible)
    );
    assert!(LocalTransform::from_matrix(Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))).is_ok());
    assert_eq!(
        LocalTransform::from_trs(Vec3::ZERO, Quat::from_xyzw(0.0, 0.0, 0.0, 2.0), Vec3::ONE),
        Err(TransformError::InvalidRotation)
    );
}

#[test]
fn reparent_preserves_current_world_matrix_with_shear() {
    let mut world = World::new();
    let a = world.spawn((LocalTransform::from_trs(
        Vec3::X,
        Quat::from_rotation_y(0.7),
        Vec3::new(2.0, 1.0, 0.5),
    )
    .unwrap(),));
    let b =
        world.spawn((
            LocalTransform::from_trs(Vec3::Z, Quat::from_rotation_y(-0.4), Vec3::ONE).unwrap(),
        ));
    let child = spawn(&mut world, 2.0);
    attach(&mut world, child, a, ReparentMode::KeepLocal).unwrap();
    let mut propagation = TransformPropagation::new();
    propagation.propagate(&mut world).unwrap();
    world
        .get::<&mut LocalTransform>(a)
        .unwrap()
        .set_translation(Vec3::new(8.0, 0.0, 0.0))
        .unwrap();
    let expected = resolve_global(&world, child).unwrap().matrix();
    assert_ne!(global(&world, child).matrix(), expected);
    attach(&mut world, child, b, ReparentMode::KeepWorld).unwrap();
    near(resolve_global(&world, child).unwrap().matrix(), expected);
    detach(&mut world, child, ReparentMode::KeepWorld).unwrap();
    near(resolve_global(&world, child).unwrap().matrix(), expected);
}

#[test]
fn cycle_rejection_preserves_edges() {
    let mut world = World::new();
    let a = spawn(&mut world, 1.0);
    let b = spawn(&mut world, 2.0);
    let c = spawn(&mut world, 3.0);
    attach(&mut world, b, a, ReparentMode::KeepLocal).unwrap();
    attach(&mut world, c, b, ReparentMode::KeepLocal).unwrap();
    assert!(matches!(
        attach(&mut world, a, c, ReparentMode::KeepLocal),
        Err(HierarchyError::Cycle(_))
    ));
    assert_eq!(parent_of(&world, a).unwrap(), None);
    assert_eq!(children_of(&world, a).unwrap().as_slice(), &[b]);
    assert_eq!(roots(&world), vec![a]);
    assert_eq!(resolve_global(&world, c).unwrap().translation().x, 6.0);
}

#[test]
fn propagation_reuses_clean_nodes_and_repairs_globals() {
    let mut world = World::new();
    let a = spawn(&mut world, 1.0);
    let b = spawn(&mut world, 2.0);
    let c = spawn(&mut world, 3.0);
    attach(&mut world, b, a, ReparentMode::KeepLocal).unwrap();
    let mut p = TransformPropagation::new();
    let stats = p.propagate(&mut world).unwrap();
    assert_eq!((stats.visited, stats.recomputed, stats.written), (3, 3, 3));
    let stats = p.propagate(&mut world).unwrap();
    assert_eq!((stats.recomputed, stats.reused, stats.written), (0, 3, 0));
    world
        .get::<&mut LocalTransform>(a)
        .unwrap()
        .set_translation(Vec3::splat(4.0))
        .unwrap();
    let stats = p.propagate(&mut world).unwrap();
    assert_eq!((stats.recomputed, stats.reused), (2, 1));
    assert_eq!(global(&world, b).translation(), Vec3::new(6.0, 4.0, 4.0));
    world.remove_one::<GlobalTransform>(b).unwrap();
    world.insert_one(a, GlobalTransform::IDENTITY).unwrap();
    world.remove_one::<LocalTransform>(c).unwrap();
    let stats = p.propagate(&mut world).unwrap();
    assert_eq!((stats.recomputed, stats.written, stats.removed), (0, 2, 1));
    assert_eq!(global(&world, a).translation(), Vec3::splat(4.0));
    assert!(world.get::<&GlobalTransform>(c).is_err());
}

#[test]
fn corrupted_cycle_does_not_publish_partial_results() {
    let mut world = World::new();
    let a = spawn(&mut world, 1.0);
    let b = spawn(&mut world, 2.0);
    let independent = spawn(&mut world, 3.0);
    attach(&mut world, b, a, ReparentMode::KeepLocal).unwrap();
    let mut p = TransformPropagation::new();
    p.propagate(&mut world).unwrap();
    let edge = *world.get::<&Parent>(b).unwrap();
    world.insert_one(a, edge).unwrap();
    world
        .get::<&mut LocalTransform>(independent)
        .unwrap()
        .set_translation(Vec3::ZERO)
        .unwrap();
    assert!(matches!(
        p.propagate(&mut world),
        Err(HierarchyError::Cycle(_))
    ));
    assert_eq!(global(&world, independent).translation().x, 3.0);
    world.remove_one::<Parent>(a).unwrap();
    assert_eq!(p.propagate(&mut world).unwrap().recomputed, 1);
}

#[test]
fn deep_hierarchy_propagates_and_despawns_iteratively() {
    let mut world = World::new();
    let mut child = spawn(&mut world, 1.0);
    let leaf = child;
    // Build upwards to keep each attachment validation cheap.
    for _ in 1..4096 {
        let parent = spawn(&mut world, 1.0);
        attach(&mut world, child, parent, ReparentMode::KeepLocal).unwrap();
        child = parent;
    }
    let mut p = TransformPropagation::new();
    assert_eq!(p.propagate(&mut world).unwrap().visited, 4096);
    assert_eq!(global(&world, leaf).translation().x, 4096.0);
    assert_eq!(despawn_subtree(&mut world, child).unwrap(), 4096);
    assert_eq!(p.propagate(&mut world).unwrap().visited, 0);
}

#[test]
fn deletion_and_orphan_repair_preserve_expected_transforms() {
    let mut world = World::new();
    let a = spawn(&mut world, 10.0);
    let b = spawn(&mut world, 2.0);
    let c = spawn(&mut world, 3.0);
    attach(&mut world, b, a, ReparentMode::KeepLocal).unwrap();
    attach(&mut world, c, b, ReparentMode::KeepLocal).unwrap();
    despawn_preserving_children(&mut world, a).unwrap();
    assert_eq!(resolve_global(&world, c).unwrap().translation().x, 15.0);
    world.despawn(b).unwrap();
    let mut p = TransformPropagation::new();
    assert_eq!(
        p.propagate(&mut world),
        Err(HierarchyError::MissingEntity(b))
    );
    assert_eq!(cleanup_orphans(&mut world), 1);
    p.propagate(&mut world).unwrap();
    assert_eq!(global(&world, c).translation().x, 3.0);
}

#[test]
fn scene_transfer_and_unload_respect_boundaries() {
    let mut world = World::new();
    let mut registry = SceneRegistry::new();
    let scene = registry.create("Level").unwrap();
    let a = spawn(&mut world, 1.0);
    let b = spawn(&mut world, 2.0);
    let independent = spawn(&mut world, 3.0);
    let non_spatial = world.spawn(());
    registry
        .assign(&mut world, &[a, b, non_spatial], Some(scene))
        .unwrap();
    attach(&mut world, b, a, ReparentMode::KeepLocal).unwrap();
    assert!(matches!(
        attach(&mut world, independent, a, ReparentMode::KeepLocal),
        Err(HierarchyError::CrossSceneEdge { .. })
    ));
    assert!(matches!(
        registry.assign(&mut world, &[b], None),
        Err(SceneError::CrossSceneEdge { .. })
    ));
    assert_eq!(scene_of(&world, b), Some(scene));
    registry.assign(&mut world, &[a, b], None).unwrap();
    assert_eq!(registry.unload(&mut world, scene).unwrap(), 1);
    assert!(world.contains(a) && world.contains(b) && world.contains(independent));
    assert!(!world.contains(non_spatial));
    assert_ne!(registry.create("Next").unwrap(), scene);
}

#[test]
fn extraction_requires_appearance_and_published_global() {
    let mut world = World::new();
    let visible = spawn(&mut world, 2.0);
    spawn(&mut world, 3.0);
    world
        .insert_one(visible, ModelAppearance(ModelAssetId(7)))
        .unwrap();
    assert!(extract_render_items(&world).is_empty());
    TransformPropagation::new().propagate(&mut world).unwrap();
    let items = extract_render_items(&world);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].entity, visible);
    assert_eq!(items[0].asset, ModelAssetId(7));
    world.despawn(visible).unwrap();
    assert!(extract_render_items(&world).is_empty());
}

#[test]
fn invalid_composition_does_not_publish_global_changes() {
    let mut world = World::new();
    let parent = spawn(&mut world, 0.0);
    let child = spawn(&mut world, 1.0);
    attach(&mut world, child, parent, ReparentMode::KeepLocal).unwrap();
    let mut propagation = TransformPropagation::new();
    propagation.propagate(&mut world).unwrap();
    let before = global(&world, child);
    // Each matrix is invertible, but their composed translation overflows f32.
    let large = LocalTransform::from_translation(Vec3::X * f32::MAX).unwrap();
    world.insert_one(parent, large).unwrap();
    world.insert_one(child, large).unwrap();
    assert!(matches!(
        propagation.propagate(&mut world),
        Err(HierarchyError::Transform(TransformError::NonFinite))
    ));
    assert_eq!(global(&world, child), before);
    assert_eq!(global(&world, parent), GlobalTransform::IDENTITY);
}

#[test]
fn movement_keeps_affine_linear_part() {
    use engine_core::{spatial::Velocity, systems::local_movement_system};
    use std::time::Duration;

    let mut world = World::new();
    let matrix = Mat4::from_cols(Vec4::X, Vec4::new(0.5, 2.0, 0.0, 0.0), Vec4::Z, Vec4::W);
    let entity = world.spawn((
        LocalTransform::from_matrix(matrix).unwrap(),
        Velocity {
            x: 2.0,
            y: 0.0,
            z: 0.0,
        },
    ));
    local_movement_system(&mut world, Duration::from_millis(500)).unwrap();
    let actual = world.get::<&LocalTransform>(entity).unwrap();
    assert_eq!(actual.matrix().y_axis, matrix.y_axis);
    assert_eq!(actual.translation(), Vec3::X);
}
