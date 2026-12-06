use std::collections::{HashMap, HashSet};
use std::path::Path;

use engine_core::ecs::Entity;
use engine_core::representation::{ModelAssetId, RenderItem};
use engine_core::spatial::GlobalTransform;
use engine_renderer::{ModelId, ModelInstanceId, Renderer, RendererError};

struct Binding {
    asset: ModelAssetId,
    instance: ModelInstanceId,
    transform: GlobalTransform,
}

/// Client-only mapping. Recreate this together with its renderer.
#[derive(Default)]
pub(crate) struct RenderExtraction {
    models: HashMap<ModelAssetId, ModelId>,
    instances: HashMap<Entity, Binding>,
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
