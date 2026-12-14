use std::collections::BTreeMap;

use super::document::{EntityDocument, SceneDocument, SpawnDocument, TransformDocument};
use super::identity::{AssetId, StableId};
use super::instantiate::{InstantiationError, SceneObject, instantiate_scene, replace_scene};
use super::manifest::{AssetDocument, AssetKind, AssetManifest};
use super::validation::{ValidatedScenePlan, compile_scene};
use super::{SceneMembership, SceneRegistry, scene_of};
use crate::ecs::World;
use crate::representation::{ModelAssetId, extract_render_items};
use crate::spatial::{GlobalTransform, Parent, TransformPropagation};

fn id(n: u128) -> StableId {
    StableId::from_bits(n).unwrap()
}
fn asset() -> AssetId {
    AssetId::from_bits(1).unwrap()
}
fn plan() -> ValidatedScenePlan {
    let source = SceneDocument {
        schema_version: 1,
        scene_id: id(100),
        name: "Room".into(),
        entities: vec![
            EntityDocument {
                id: id(1),
                name: "Child".into(),
                parent: Some(id(2)),
                transform: TransformDocument::IDENTITY,
                model: Some(asset()),
                spawn: Some(SpawnDocument::Player {}),
            },
            EntityDocument {
                id: id(2),
                name: "Root".into(),
                parent: None,
                transform: TransformDocument::Trs {
                    translation: [3.0, 0.0, 0.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: [1.0; 3],
                },
                model: None,
                spawn: None,
            },
        ],
    };
    let manifest = AssetManifest {
        schema_version: 1,
        assets: vec![AssetDocument {
            id: asset(),
            kind: AssetKind::Model,
            path: "assets/room.glb".into(),
        }],
    };
    compile_scene(&source, &manifest).unwrap()
}
fn bindings() -> BTreeMap<AssetId, ModelAssetId> {
    BTreeMap::from([(asset(), ModelAssetId(4))])
}

#[test]
fn instantiation_preserves_plan_and_membership() {
    let mut world = World::new();
    let mut registry = SceneRegistry::new();
    let plan = plan();
    let loaded = instantiate_scene(&mut world, &mut registry, &plan, &bindings()).unwrap();
    let child = loaded.entity(id(1)).unwrap();
    let root = loaded.entity(id(2)).unwrap();
    assert_eq!(world.get::<&Parent>(child).unwrap().entity(), root);
    assert_eq!(scene_of(&world, child), Some(loaded.scene()));
    assert_eq!(registry.members(&world, loaded.scene()).unwrap().len(), 2);
    assert_eq!(
        world.get::<&SceneObject>(child).unwrap().key.scene_id,
        id(100)
    );
    assert_eq!(loaded.document(), id(100));
    assert_eq!(extract_render_items(&world)[0].asset, ModelAssetId(4));
    assert_eq!(loaded.spawns(&world)[0].2.translation().x, 3.0);
    TransformPropagation::new().propagate(&mut world).unwrap();
    for node in plan.entities() {
        assert_eq!(
            *world
                .get::<&GlobalTransform>(loaded.entity(node.id).unwrap())
                .unwrap(),
            node.global
        );
    }
}

#[test]
fn missing_binding_preserves_old_scene() {
    let mut world = World::new();
    let mut registry = SceneRegistry::new();
    let plan = plan();
    let old = instantiate_scene(&mut world, &mut registry, &plan, &bindings()).unwrap();
    let result = replace_scene(
        &mut world,
        &mut registry,
        Some(old.scene()),
        &plan,
        &BTreeMap::new(),
    );
    assert_eq!(
        result.unwrap_err(),
        InstantiationError::MissingBinding(asset())
    );
    assert_eq!(registry.len(), 1);
    assert_eq!(world.len(), 2);
    assert!(world.contains(old.entity(id(1)).unwrap()));
}

#[test]
fn replacement_preserves_persistent_entities_and_changes_handles() {
    let mut world = World::new();
    let mut registry = SceneRegistry::new();
    let persistent = world.spawn((42u32,));
    let plan = plan();
    let old = instantiate_scene(&mut world, &mut registry, &plan, &bindings()).unwrap();
    let next = replace_scene(
        &mut world,
        &mut registry,
        Some(old.scene()),
        &plan,
        &bindings(),
    )
    .unwrap();
    assert_ne!(old.scene(), next.scene());
    assert_eq!(old.document(), next.document());
    assert!(!world.contains(old.entity(id(1)).unwrap()));
    assert!(world.contains(next.entity(id(1)).unwrap()));
    assert_eq!(*world.get::<&u32>(persistent).unwrap(), 42);
    assert_eq!(registry.len(), 1);
    assert_eq!(world.len(), 3);
}

#[test]
fn failed_old_unload_rolls_back_candidate() {
    let mut world = World::new();
    let mut registry = SceneRegistry::new();
    let plan = plan();
    let old = instantiate_scene(&mut world, &mut registry, &plan, &bindings()).unwrap();
    // Deliberately corrupt ownership to exercise the real unload rejection.
    let child = old.entity(id(1)).unwrap();
    world.remove_one::<SceneMembership>(child).unwrap();
    let before = extract_render_items(&world);
    let result = replace_scene(
        &mut world,
        &mut registry,
        Some(old.scene()),
        &plan,
        &bindings(),
    );
    assert!(matches!(
        result,
        Err(InstantiationError::Registry(
            super::SceneError::CrossSceneEdge { .. }
        ))
    ));
    assert_eq!(registry.len(), 1);
    assert_eq!(world.len(), 2);
    assert_eq!(extract_render_items(&world), before);
    assert!(world.contains(child));
}

#[test]
fn unknown_previous_scene_does_not_create_candidate() {
    let mut world = World::new();
    let mut registry = SceneRegistry::new();
    let old = registry.create("Old").unwrap();
    registry.unload(&mut world, old).unwrap();
    assert!(matches!(
        replace_scene(&mut world, &mut registry, Some(old), &plan(), &bindings()),
        Err(InstantiationError::Registry(
            super::SceneError::UnknownScene(_)
        ))
    ));
    assert!(registry.is_empty());
    assert_eq!(world.len(), 0);
}
