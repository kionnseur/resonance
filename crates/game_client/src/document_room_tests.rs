use super::*;
use engine_core::{
    scene::{codec::decode_scene, codec::encode_scene, validation::compile_scene},
    spatial::Position,
};
use game_simulation::{GameSimulation, PlayerId};
use std::time::Duration;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[derive(Default)]
struct FakeBackend {
    models: BTreeSet<u64>,
    instances: BTreeMap<u64, u64>,
    next_model: u64,
    next_instance: u64,
    imports: usize,
    spawns: usize,
    fail_import: Option<usize>,
    fail_spawn: Option<usize>,
}

fn injected() -> RendererError {
    RendererError::SceneInstance("Injected document room failure".into())
}

impl RoomBackend for FakeBackend {
    type Model = u64;
    type Instance = u64;

    fn import(&mut self, _: &Path) -> Result<u64, RendererError> {
        self.imports += 1;
        if self.fail_import == Some(self.imports) {
            return Err(injected());
        }
        self.next_model += 1;
        self.models.insert(self.next_model);
        Ok(self.next_model)
    }
    fn spawn(&mut self, model: u64, _: GlobalTransform) -> Result<u64, RendererError> {
        self.spawns += 1;
        if self.fail_spawn == Some(self.spawns) {
            return Err(injected());
        }
        assert!(self.models.contains(&model));
        self.next_instance += 1;
        self.instances.insert(self.next_instance, model);
        Ok(self.next_instance)
    }
    fn despawn(&mut self, instance: u64) {
        assert!(self.instances.remove(&instance).is_some());
    }
    fn unload(&mut self, model: u64) {
        assert!(!self.instances.values().any(|&bound| bound == model));
        assert!(self.models.remove(&model));
    }
}

fn commit_room(
    backend: &mut FakeBackend,
    sim: &mut GameSimulation,
    plan: &ValidatedScenePlan,
    last: u64,
) -> Result<PreparedRoom<u64, u64>, RoomError> {
    prepare_and_commit(backend, &root(), plan, last, |bindings| {
        sim.load_document_scene(plan, bindings).map(|_| ())
    })
}

#[test]
fn real_room_compiles_and_round_trips() {
    inspect_room(&root()).unwrap();
    let (scene, manifest, plan) =
        load_scene(&root().join(ROOM_PATH), &root().join(MANIFEST_PATH)).unwrap();
    assert_eq!(plan.entities().len(), 16);
    assert_eq!(
        plan.entities()
            .iter()
            .filter(|object| object.model.is_some())
            .count(),
        12
    );
    assert_eq!(plan.assets().len(), 2);
    let decoded = decode_scene(&encode_scene(&scene, &manifest).unwrap()).unwrap();
    assert_eq!(compile_scene(&decoded, &manifest).unwrap(), plan);
    for path in plan.assets().values() {
        assert!(resolve_model_path(&root(), path).unwrap().is_file());
    }
}

#[test]
fn success_reloads_room_and_preserves_player_and_demo() {
    let plan = read_room(&root()).unwrap();
    let mut backend = FakeBackend::default();
    let mut sim = GameSimulation::new();
    sim.spawn_player(PlayerId::new(1), Position::default())
        .unwrap();
    sim.load_demo_scene().unwrap();
    let player_before = sim.player_render_items().unwrap()[0];
    let original_count = sim.render_items().len();
    let original_scenes = sim.scenes().len();
    let first = commit_room(&mut backend, &mut sim, &plan, 3).unwrap();
    assert_eq!(first.models.len(), 2);
    assert_eq!(first.instances.len(), 12);
    assert_eq!(first.last_asset, 5);
    let source_bytes: u64 = plan
        .assets()
        .values()
        .map(|path| fs::metadata(root().join(path)).unwrap().len())
        .sum();
    assert_eq!(first.source_bytes, source_bytes);
    assert_eq!(sim.render_items().len(), original_count + 12);
    assert_eq!(sim.scenes().len(), original_scenes + 1);
    let spawns = sim.document_spawns();
    assert_eq!(spawns.len(), 2);
    assert_eq!(spawns[0].2.translation(), glam::Vec3::new(1.0, 0.0, -5.0));
    assert_eq!(spawns[1].2.translation(), glam::Vec3::new(-2.6, 0.0, -5.0));
    let old = sim.loaded_document().unwrap().entities().clone();
    let second = commit_room(&mut backend, &mut sim, &plan, first.last_asset).unwrap();
    // The publication layer can retire old resources only after CPU commit.
    first.rollback(&mut backend);
    assert_eq!(second.last_asset, 7);
    assert_eq!(backend.models.len(), 2);
    assert_eq!(backend.instances.len(), 12);
    for (&id, &entity) in &old {
        assert_ne!(sim.loaded_document().unwrap().entity(id), Some(entity));
    }
    for instance in &second.instances {
        let entity = sim
            .loaded_document()
            .unwrap()
            .entity(instance.object)
            .unwrap();
        assert!(sim.render_items().iter().any(|item| item.entity == entity
            && item.asset == instance.asset
            && item.transform == instance.global));
    }
    assert_eq!(sim.player_render_items().unwrap()[0], player_before);
    assert_eq!(sim.document_spawns(), spawns);
    assert_eq!(sim.scenes().len(), original_scenes + 1);
    sim.update(Duration::ZERO).unwrap();
    assert_eq!(sim.document_spawns(), spawns);
    sim.unload_scene(sim.loaded_document().unwrap().scene())
        .unwrap();
    second.rollback(&mut backend);
    assert_eq!(sim.render_items().len(), original_count);
    assert_eq!(sim.scenes().len(), original_scenes);
    assert!(backend.instances.is_empty() && backend.models.is_empty());
}

#[test]
fn import_and_spawn_failures_leave_previous_room_and_resources() {
    let plan = read_room(&root()).unwrap();
    let mut backend = FakeBackend::default();
    let mut sim = GameSimulation::new();
    let old = commit_room(&mut backend, &mut sim, &plan, 3).unwrap();
    let old_scene = sim.loaded_document().unwrap().scene();
    let old_entities = sim.loaded_document().unwrap().entities().clone();
    let old_models = backend.models.clone();
    let old_instances = backend.instances.clone();
    backend.fail_import = Some(backend.imports + 2);
    assert!(matches!(
        commit_room(&mut backend, &mut sim, &plan, old.last_asset),
        Err(RoomError::Import { .. })
    ));
    assert_eq!(backend.models, old_models);
    assert_eq!(backend.instances, old_instances);
    backend.fail_import = None;
    backend.fail_spawn = Some(backend.spawns + 5);
    assert!(matches!(
        commit_room(&mut backend, &mut sim, &plan, old.last_asset),
        Err(RoomError::Spawn { .. })
    ));
    assert_eq!(backend.models, old_models);
    assert_eq!(backend.instances, old_instances);
    assert_eq!(sim.loaded_document().unwrap().scene(), old_scene);
    assert_eq!(sim.loaded_document().unwrap().entities(), &old_entities);
    old.rollback(&mut backend);
}

#[test]
fn cpu_commit_rejection_releases_all_candidates() {
    let plan = read_room(&root()).unwrap();
    let mut backend = FakeBackend::default();
    let mut sim = GameSimulation::new();
    let old = commit_room(&mut backend, &mut sim, &plan, 3).unwrap();
    let old_scene = sim.loaded_document().unwrap().scene();
    let old_models = backend.models.clone();
    let old_instances = backend.instances.clone();
    // Execute the real CPU API with deliberately incomplete bindings.
    let result = prepare_and_commit(&mut backend, &root(), &plan, old.last_asset, |_| {
        sim.load_document_scene(&plan, &BTreeMap::new()).map(|_| ())
    });
    assert!(matches!(
        result,
        Err(RoomError::Instantiate(InstantiationError::MissingBinding(
            _
        )))
    ));
    assert_eq!(backend.models, old_models);
    assert_eq!(backend.instances, old_instances);
    assert_eq!(sim.loaded_document().unwrap().scene(), old_scene);
    old.rollback(&mut backend);
}

#[test]
fn missing_model_and_id_overflow_fail_before_import_or_commit() {
    let (scene, mut manifest, plan) =
        load_scene(&root().join(ROOM_PATH), &root().join(MANIFEST_PATH)).unwrap();
    let mut backend = FakeBackend::default();
    manifest.assets[1].path = "assets/models/ch16_missing_fixture.glb".into();
    let missing = compile_scene(&scene, &manifest).unwrap();
    assert!(matches!(
        prepare_and_commit(&mut backend, &root(), &missing, 3, |_| panic!(
            "must not commit"
        )),
        Err(RoomError::Resolve { .. })
    ));
    assert!(matches!(
        prepare_and_commit(&mut backend, &root(), &plan, u64::MAX, |_| panic!(
            "must not commit"
        )),
        Err(RoomError::LogicalIdExhausted)
    ));
    assert_eq!(backend.imports, 0);
    assert_eq!(backend.spawns, 0);
}

#[test]
fn source_budget_boundaries_are_inclusive() {
    let asset = AssetId::from_bits(1).unwrap();
    assert_eq!(
        account_source_bytes(0, asset, MAX_DOCUMENT_GLB_BYTES).unwrap(),
        MAX_DOCUMENT_GLB_BYTES
    );
    assert!(matches!(
        account_source_bytes(0, asset, MAX_DOCUMENT_GLB_BYTES + 1),
        Err(RoomError::AssetTooLarge { .. })
    ));
    assert_eq!(
        account_source_bytes(MAX_ROOM_SOURCE_BYTES - 1, asset, 1).unwrap(),
        MAX_ROOM_SOURCE_BYTES
    );
    assert!(matches!(
        account_source_bytes(MAX_ROOM_SOURCE_BYTES, asset, 1),
        Err(RoomError::SourceBudgetExceeded { .. })
    ));
    assert!(matches!(
        account_source_bytes(u64::MAX, asset, 1),
        Err(RoomError::SourceBudgetExceeded { .. })
    ));
}

#[test]
fn every_preparation_failure_preserves_active_handles() {
    let plan = read_room(&root()).unwrap();
    let mut backend = FakeBackend::default();
    let mut sim = GameSimulation::new();
    let old = commit_room(&mut backend, &mut sim, &plan, 3).unwrap();
    let models = backend.models.clone();
    let instances = backend.instances.clone();
    let entities = sim.loaded_document().unwrap().entities().clone();
    let scene = sim.loaded_document().unwrap().scene();
    for index in 1..=old.models.len() {
        backend.fail_import = Some(backend.imports + index);
        assert!(matches!(
            commit_room(&mut backend, &mut sim, &plan, old.last_asset),
            Err(RoomError::Import { .. })
        ));
        assert_eq!(backend.models, models);
        assert_eq!(backend.instances, instances);
        assert_eq!(sim.loaded_document().unwrap().scene(), scene);
        assert_eq!(sim.loaded_document().unwrap().entities(), &entities);
    }
    backend.fail_import = None;
    for index in 1..=old.instances.len() {
        backend.fail_spawn = Some(backend.spawns + index);
        assert!(matches!(
            commit_room(&mut backend, &mut sim, &plan, old.last_asset),
            Err(RoomError::Spawn { .. })
        ));
        assert_eq!(backend.models, models);
        assert_eq!(backend.instances, instances);
        assert_eq!(sim.loaded_document().unwrap().scene(), scene);
        assert_eq!(sim.loaded_document().unwrap().entities(), &entities);
    }
    sim.unload_scene(scene).unwrap();
    old.rollback(&mut backend);
    assert!(backend.models.is_empty() && backend.instances.is_empty());
}

#[test]
fn repeated_room_reload_and_unload_keeps_resource_counts_bounded() {
    let plan = read_room(&root()).unwrap();
    let mut backend = FakeBackend::default();
    let mut sim = GameSimulation::new();
    sim.spawn_player(PlayerId::new(1), Position::default())
        .unwrap();
    sim.load_demo_scene().unwrap();
    let player = sim.player_render_items().unwrap()[0];
    let baseline_items = sim.render_items().len();
    let baseline_scenes = sim.scenes().len();
    let mut last = 3;
    let mut active: Option<PreparedRoom<u64, u64>> = None;
    for cycle in 0..64 {
        let next = commit_room(&mut backend, &mut sim, &plan, last).unwrap();
        last = next.last_asset;
        if let Some(old) = active.replace(next) {
            old.rollback(&mut backend);
        }
        assert_eq!(backend.models.len(), 2);
        assert_eq!(backend.instances.len(), 12);
        assert_eq!(sim.render_items().len(), baseline_items + 12);
        assert_eq!(sim.scenes().len(), baseline_scenes + 1);
        sim.update(Duration::ZERO).unwrap();
        assert_eq!(sim.player_render_items().unwrap()[0], player);
        assert_eq!(sim.document_spawns().len(), 2);
        if cycle % 8 == 7 {
            sim.unload_scene(sim.loaded_document().unwrap().scene())
                .unwrap();
            active.take().unwrap().rollback(&mut backend);
            assert!(backend.models.is_empty() && backend.instances.is_empty());
            assert_eq!(sim.render_items().len(), baseline_items);
            assert_eq!(sim.scenes().len(), baseline_scenes);
            assert!(sim.loaded_document().is_none());
        }
    }
    assert_eq!(last, 131);
    assert_eq!(backend.imports, 128);
    assert_eq!(backend.spawns, 768);
}
