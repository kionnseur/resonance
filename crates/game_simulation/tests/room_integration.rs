//! End-to-end document regression tests with no graphical dependency.
use std::{collections::BTreeMap, path::PathBuf, time::Duration};

use engine_core::{
    representation::ModelAssetId,
    scene::{
        codec::{decode_manifest, decode_scene, encode_manifest, encode_scene, load_scene},
        identity::{AssetId, StableId},
        instantiate::InstantiationError,
        validation::{ValidatedScenePlan, ValidationError, compile_scene},
    },
    spatial::Position,
};
use game_simulation::{GameSimulation, PlayerCommand, PlayerId};

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn bindings(plan: &ValidatedScenePlan) -> BTreeMap<AssetId, ModelAssetId> {
    plan.assets()
        .keys()
        .zip(4_u64..)
        .map(|(&id, logical)| (id, ModelAssetId(logical)))
        .collect()
}

#[test]
fn real_room_round_trip_reaches_cpu_extraction() {
    let root = fixture_root();
    let (scene, manifest, original) = load_scene(
        &root.join("content/scenes/prototype_room.json"),
        &root.join("content/assets.json"),
    )
    .unwrap();
    let scene_bytes = encode_scene(&scene, &manifest).unwrap();
    let manifest_bytes = encode_manifest(&manifest).unwrap();
    let decoded = decode_scene(&scene_bytes).unwrap();
    let decoded_manifest = decode_manifest(&manifest_bytes).unwrap();
    let plan = compile_scene(&decoded, &decoded_manifest).unwrap();
    assert_eq!(original, plan);
    assert_eq!(
        encode_scene(&decoded, &decoded_manifest).unwrap(),
        scene_bytes
    );
    assert_eq!(encode_manifest(&decoded_manifest).unwrap(), manifest_bytes);

    let bindings = bindings(&plan);
    let mut simulation = GameSimulation::new();
    let runtime = simulation.load_document_scene(&plan, &bindings).unwrap();
    simulation.update(Duration::ZERO).unwrap();
    let loaded = simulation.loaded_document().unwrap();
    assert_eq!(loaded.document(), scene.scene_id);
    assert_eq!(loaded.entities().len(), 16);
    let items = simulation.render_items();
    assert_eq!(items.len(), 12);
    for object in plan.entities() {
        let entity = loaded.entity(object.id).unwrap();
        let item = items.iter().find(|item| item.entity == entity);
        if let Some(asset) = object.model {
            let item = item.unwrap();
            assert_eq!(item.asset, bindings[&asset]);
            assert_eq!(item.transform, object.global);
        } else {
            assert!(item.is_none());
        }
    }
    let expected_spawns: BTreeMap<_, _> = plan
        .entities()
        .iter()
        .filter_map(|object| {
            object
                .spawn
                .map(|spawn| (object.id, (spawn, object.global)))
        })
        .collect();
    let actual_spawns: BTreeMap<_, _> = simulation
        .document_spawns()
        .into_iter()
        .map(|(id, spawn, transform)| (id, (spawn, transform)))
        .collect();
    assert_eq!(actual_spawns.len(), 2);
    assert_eq!(actual_spawns, expected_spawns);
    assert_eq!(simulation.unload_scene(runtime).unwrap(), 16);
    assert!(simulation.render_items().is_empty());
    assert!(simulation.document_spawns().is_empty());
}

#[test]
fn invalid_document_and_missing_binding_preserve_active_room() {
    let root = fixture_root();
    let (mut scene, manifest, plan) = load_scene(
        &root.join("content/scenes/prototype_room.json"),
        &root.join("content/assets.json"),
    )
    .unwrap();
    let mut sim = GameSimulation::new();
    let active = sim.load_document_scene(&plan, &bindings(&plan)).unwrap();
    let mapping = sim.loaded_document().unwrap().entities().clone();
    let spawns = sim.document_spawns();
    let items = sim.render_items();
    let missing = StableId::from_bits(u128::MAX).unwrap();
    scene.entities[0].parent = Some(missing);
    assert!(
        matches!(compile_scene(&scene, &manifest), Err(ValidationError::MissingParent { parent, .. }) if parent == missing)
    );
    assert!(matches!(
        sim.load_document_scene(&plan, &BTreeMap::new()),
        Err(InstantiationError::MissingBinding(_))
    ));
    assert_eq!(sim.loaded_document().unwrap().scene(), active);
    assert_eq!(sim.loaded_document().unwrap().entities(), &mapping);
    assert_eq!(sim.document_spawns(), spawns);
    let after = sim.render_items();
    assert_eq!(after.len(), items.len());
    assert!(items.iter().all(|item| after.contains(item)));
    assert_eq!(sim.scenes().len(), 1);
}

#[test]
fn four_player_simulation_matches_control_across_room_lifecycle() {
    let root = fixture_root();
    let (_, _, plan) = load_scene(
        &root.join("content/scenes/prototype_room.json"),
        &root.join("content/assets.json"),
    )
    .unwrap();
    let bindings = bindings(&plan);
    let mut control = GameSimulation::with_player_limit(4);
    let mut subject = GameSimulation::with_player_limit(4);
    for sim in [&mut control, &mut subject] {
        for n in 1..=4 {
            let player = PlayerId::new(n);
            sim.spawn_player(player, Position::default()).unwrap();
            sim.apply_command(player, PlayerCommand::Move { x: 1.0, z: 0.0 })
                .unwrap();
        }
    }
    let handles = subject.player_render_items().unwrap();
    let dt = subject.config().fixed_delta_time();
    for tick in 0..32 {
        match tick {
            4 | 12 => {
                subject.load_document_scene(&plan, &bindings).unwrap();
            }
            20 => {
                let active = subject.loaded_document().unwrap().scene();
                subject.unload_scene(active).unwrap();
            }
            _ => {}
        }
        control.update(dt).unwrap();
        subject.update(dt).unwrap();
        assert_eq!(subject.snapshot().unwrap(), control.snapshot().unwrap());
        for item in subject.player_render_items().unwrap() {
            let original = handles.iter().find(|old| old.id == item.id).unwrap();
            assert_eq!(item.item.entity, original.item.entity);
        }
    }
    assert_eq!(subject.player_count(), 4);
    assert!(subject.loaded_document().is_none());
}
