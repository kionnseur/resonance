use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::document_room::{RoomError, prepare_and_commit};
use engine_core::ecs::Entity;
use engine_core::representation::{ModelAssetId, RenderItem};
use engine_core::scene::validation::ValidatedScenePlan;
use engine_core::spatial::GlobalTransform;
use engine_renderer::animation::{AnimationController, StateMachine};
use engine_renderer::{
    ModelId, ModelInstanceId, Renderer, RendererError, humanoid_locomotion_machine,
};
use game_simulation::GameSimulation;

struct Binding {
    asset: ModelAssetId,
    instance: ModelInstanceId,
    transform: GlobalTransform,
}

/// Client-only mapping. Recreate this together with its renderer.
#[derive(Default)]
pub(crate) struct RenderExtraction {
    models: HashMap<ModelAssetId, ModelId>,
    machines: HashMap<ModelAssetId, Arc<StateMachine>>,
    instances: HashMap<Entity, Binding>,
    document_models: Vec<ModelAssetId>,
    last_document_asset: u64,
}

impl RenderExtraction {
    pub(crate) fn register(
        &mut self,
        renderer: &mut Renderer,
        asset: ModelAssetId,
        path: &Path,
    ) -> Result<(), RendererError> {
        if let std::collections::hash_map::Entry::Vacant(entry) = self.models.entry(asset) {
            let model = renderer.load_model(path)?;
            entry.insert(model);
        }
        Ok(())
    }

    /// Register the authored humanoid and one shared graph before any spawn.
    pub(crate) fn register_humanoid(
        &mut self,
        renderer: &mut Renderer,
        asset: ModelAssetId,
        path: &Path,
    ) -> Result<Arc<StateMachine>, RendererError> {
        if let Some(machine) = self.machines.get(&asset) {
            return Ok(Arc::clone(machine));
        }
        if self.models.contains_key(&asset) {
            return Err(RendererError::SceneInstance(
                "Asset already registered without a graph".into(),
            ));
        }
        let model = renderer.load_model(path)?;
        let result = renderer
            .model_animation(model)
            .filter(|data| data.has_skinning())
            .ok_or_else(|| RendererError::SceneInstance("Expected a skinned humanoid".into()))
            .and_then(|data| humanoid_locomotion_machine(data.clips()));
        match result {
            Ok(machine) => {
                self.models.insert(asset, model);
                self.machines.insert(asset, Arc::clone(&machine));
                Ok(machine)
            }
            Err(error) => {
                renderer.unload_model(model);
                Err(error)
            }
        }
    }

    pub(crate) fn instance(&self, entity: Entity) -> Option<ModelInstanceId> {
        self.instances.get(&entity).map(|binding| binding.instance)
    }

    /// Register the built-in composite without changing the file-based asset path.
    pub(crate) fn register_performance_model(
        &mut self,
        renderer: &mut Renderer,
        asset: ModelAssetId,
    ) -> Result<(), RendererError> {
        if let std::collections::hash_map::Entry::Vacant(entry) = self.models.entry(asset) {
            entry.insert(renderer.load_performance_model()?);
        }
        Ok(())
    }

    /// Replace the managed room at a frame boundary. Only after all candidate
    /// GPU allocations and the CPU transaction succeed do we change extraction.
    pub(crate) fn replace_document_room(
        &mut self,
        renderer: &mut Renderer,
        simulation: &mut GameSimulation,
        root: &Path,
        plan: &ValidatedScenePlan,
    ) -> Result<(), RoomError> {
        let started = std::time::Instant::now();
        let last = self
            .models
            .keys()
            .map(|asset| asset.0)
            .max()
            .unwrap_or(3)
            .max(self.last_document_asset);
        let prepared = prepare_and_commit(renderer, root, plan, last, |bindings| {
            simulation.load_document_scene(plan, bindings).map(|_| ())
        })?;
        let model_count = prepared.models.len();
        let instance_count = prepared.instances.len();
        let source_bytes = prepared.source_bytes;
        // CPU commit succeeded. No recoverable operation follows it here.
        self.clear_document_resources(renderer);
        self.last_document_asset = prepared.last_asset;
        for (asset, model) in prepared.models.into_values() {
            self.document_models.push(asset);
            self.models.insert(asset, model);
        }
        let loaded = simulation
            .loaded_document()
            .expect("successful CPU commit publishes the mapping");
        for binding in prepared.instances {
            let entity = loaded
                .entity(binding.object)
                .expect("validated plan object was instantiated");
            self.instances.insert(
                entity,
                Binding {
                    asset: binding.asset,
                    instance: binding.instance,
                    transform: binding.global,
                },
            );
        }
        println!(
            "[Document room] Committed {model_count} models, {instance_count} instances, {source_bytes} source bytes in {:?}",
            started.elapsed()
        );
        Ok(())
    }

    /// Release only document-owned instances, then their model registrations.
    /// Call after successful CPU replacement or unload, never before.
    pub(crate) fn clear_document_resources(&mut self, renderer: &mut Renderer) {
        let old: HashSet<_> = self.document_models.drain(..).collect();
        self.instances.retain(|_, binding| {
            if old.contains(&binding.asset) {
                renderer.despawn_model_instance(binding.instance);
                false
            } else {
                true
            }
        });
        for asset in old {
            if let Some(model) = self.models.remove(&asset) {
                renderer.unload_model(model);
            }
        }
    }

    /// Reconcile a complete snapshot from the same world, not a delta.
    /// Successful operations remain recorded if a later operation fails.
    pub(crate) fn sync(
        &mut self,
        renderer: &mut Renderer,
        items: &[RenderItem],
    ) -> Result<(), RendererError> {
        let mut live = HashSet::with_capacity(items.len());
        for item in items {
            if !live.insert(item.entity) {
                return Err(RendererError::SceneInstance(
                    "Duplicate render entity".into(),
                ));
            }
            if !self.models.contains_key(&item.asset) {
                return Err(RendererError::SceneInstance(
                    "Unregistered logical model asset".into(),
                ));
            }
        }

        for item in items {
            if let Some(binding) = self.instances.get_mut(&item.entity)
                && binding.asset == item.asset
            {
                if binding.transform != item.transform {
                    renderer.set_instance_transform(binding.instance, item.transform.matrix())?;
                    binding.transform = item.transform;
                }
                continue;
            }

            // Allocate the replacement before dropping the old instance.
            let instance =
                renderer.spawn_model_instance(self.models[&item.asset], item.transform.matrix())?;
            if let Some(machine) = self.machines.get(&item.asset) {
                let result = AnimationController::new(Arc::clone(machine))
                    .map_err(RendererError::from)
                    .and_then(|controller| {
                        renderer.attach_instance_controller(instance, controller)
                    });
                if let Err(error) = result {
                    renderer.despawn_model_instance(instance);
                    return Err(error);
                }
            }
            let old = self.instances.insert(
                item.entity,
                Binding {
                    asset: item.asset,
                    instance,
                    transform: item.transform,
                },
            );
            if let Some(old) = old {
                renderer.despawn_model_instance(old.instance);
            }
        }

        self.instances.retain(|entity, binding| {
            if live.contains(entity) {
                true
            } else {
                renderer.despawn_model_instance(binding.instance);
                false
            }
        });
        Ok(())
    }
}
