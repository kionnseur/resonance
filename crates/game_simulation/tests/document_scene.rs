use engine_core::scene::document::{
    EntityDocument, SceneDocument, SpawnDocument, TransformDocument,
};
use engine_core::scene::identity::StableId;
use engine_core::scene::manifest::AssetManifest;
use engine_core::scene::validation::{ValidatedScenePlan, compile_scene};
use engine_core::spatial::Position;
use game_simulation::{GameSimulation, PlayerId};
use std::{collections::BTreeMap, time::Duration};

fn plan() -> ValidatedScenePlan {
    compile_scene(
        &SceneDocument {
            schema_version: 1,
            scene_id: StableId::from_bits(100).unwrap(),
            name: "Room".into(),
            entities: vec![EntityDocument {
                id: StableId::from_bits(1).unwrap(),
                name: "Spawn".into(),
                parent: None,
                transform: TransformDocument::IDENTITY,
                model: None,
                spawn: Some(SpawnDocument::Player {}),
            }],
        },
        &AssetManifest {
            schema_version: 1,
            assets: vec![],
        },
    )
    .unwrap()
}

#[test]
fn document_lifecycle_preserves_player_and_demo() {
    let mut sim = GameSimulation::new();
    sim.spawn_player(PlayerId::new(1), Position::default())
        .unwrap();
    let demo = sim.load_demo_scene().unwrap();
    let before = sim.player_render_items().unwrap()[0].item.entity;
    let first = sim.load_document_scene(&plan(), &BTreeMap::new()).unwrap();
    assert_eq!(sim.document_spawns().len(), 1);
    let second = sim.load_document_scene(&plan(), &BTreeMap::new()).unwrap();
    assert_ne!(first, second);
    assert!(sim.scenes().name(first).is_none());
    assert!(sim.scenes().name(demo).is_some());
    sim.update(Duration::from_millis(16)).unwrap();
    assert_eq!(sim.player_render_items().unwrap()[0].item.entity, before);
    assert_eq!(sim.unload_scene(second).unwrap(), 1);
    assert!(sim.loaded_document().is_none());
    assert!(sim.document_spawns().is_empty());
    assert_eq!(sim.player_count(), 1);
}

#[test]
fn rejected_document_replacement_preserves_active_mapping() {
    use engine_core::scene::identity::AssetId;
    use engine_core::scene::instantiate::InstantiationError;
    use engine_core::scene::manifest::{AssetDocument, AssetKind};
    let mut sim = GameSimulation::new();
    let old = sim.load_document_scene(&plan(), &BTreeMap::new()).unwrap();
    let id = StableId::from_bits(1).unwrap();
    let entity = sim.loaded_document().unwrap().entity(id).unwrap();
    let asset = AssetId::from_bits(1).unwrap();
    let candidate = compile_scene(
        &SceneDocument {
            schema_version: 1,
            scene_id: StableId::from_bits(101).unwrap(),
            name: "Other".into(),
            entities: vec![EntityDocument {
                id,
                name: "Model".into(),
                parent: None,
                transform: TransformDocument::IDENTITY,
                model: Some(asset),
                spawn: None,
            }],
        },
        &AssetManifest {
            schema_version: 1,
            assets: vec![AssetDocument {
                id: asset,
                kind: AssetKind::Model,
                path: "assets/room.glb".into(),
            }],
        },
    )
    .unwrap();
    assert_eq!(
        sim.load_document_scene(&candidate, &BTreeMap::new()),
        Err(InstantiationError::MissingBinding(asset))
    );
    assert_eq!(sim.loaded_document().unwrap().scene(), old);
    assert_eq!(sim.loaded_document().unwrap().entity(id), Some(entity));
    assert_eq!(sim.document_spawns().len(), 1);
    assert_eq!(sim.scenes().len(), 1);
}
