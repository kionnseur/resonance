//! Prepare document resources before committing the CPU scene. The renderer is
//! borrowed exclusively, so no frame can see the temporary instances.
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt, fs, io,
    path::{Path, PathBuf},
};

use engine_core::{
    representation::ModelAssetId,
    scene::{
        codec::{CodecError, load_scene},
        identity::{AssetId, StableId},
        instantiate::InstantiationError,
        validation::{ValidatedScenePlan, resolve_model_path},
    },
    spatial::GlobalTransform,
};
use engine_renderer::{MAX_DOCUMENT_GLB_BYTES, ModelId, ModelInstanceId, Renderer, RendererError};
use game_simulation::GameSimulation;

pub(crate) const ROOM_PATH: &str = "content/scenes/prototype_room.json";
pub(crate) const MANIFEST_PATH: &str = "content/assets.json";
// Source-file budget, not a decoded memory or GPU budget.
const MAX_ROOM_SOURCE_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug)]
pub(crate) enum RoomError {
    Codec(CodecError),
    Resolve {
        asset: AssetId,
        path: String,
        cause: io::Error,
    },
    LogicalIdExhausted,
    AssetTooLarge {
        asset: AssetId,
        bytes: u64,
    },
    SourceBudgetExceeded {
        asset: AssetId,
        bytes: u64,
    },
    Import {
        asset: AssetId,
        path: PathBuf,
        cause: Box<RendererError>,
    },
    Spawn {
        object: StableId,
        cause: Box<RendererError>,
    },
    Instantiate(InstantiationError),
}

impl fmt::Display for RoomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Codec(error) => write!(f, "{error}"),
            Self::Resolve { asset, path, cause } => write!(f, "Asset {asset} ({path}): {cause}"),
            Self::LogicalIdExhausted => f.write_str("Document logical model ID space exhausted"),
            Self::AssetTooLarge { asset, bytes } => write!(
                f,
                "Asset {asset} is {bytes} bytes; per-file limit is {MAX_DOCUMENT_GLB_BYTES}"
            ),
            Self::SourceBudgetExceeded { asset, bytes } => write!(
                f,
                "Asset {asset} raises room source size to {bytes} bytes; limit is {MAX_ROOM_SOURCE_BYTES}"
            ),
            Self::Import { asset, path, cause } => {
                write!(f, "Asset {asset} ({}): {cause}", path.display())
            }
            Self::Spawn { object, cause } => write!(f, "Object {object}: {cause}"),
            Self::Instantiate(error) => write!(f, "{error}"),
        }
    }
}
impl Error for RoomError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Codec(error) => Some(error),
            Self::Resolve { cause, .. } => Some(cause),
            Self::Import { cause, .. } | Self::Spawn { cause, .. } => Some(cause.as_ref()),
            Self::Instantiate(error) => Some(error),
            Self::LogicalIdExhausted
            | Self::AssetTooLarge { .. }
            | Self::SourceBudgetExceeded { .. } => None,
        }
    }
}

pub(crate) fn read_room(root: &Path) -> Result<ValidatedScenePlan, RoomError> {
    let (_, _, plan) =
        load_scene(&root.join(ROOM_PATH), &root.join(MANIFEST_PATH)).map_err(RoomError::Codec)?;
    Ok(plan)
}

/// The small backend boundary allows failure injection without a GPU device.
pub(crate) trait RoomBackend {
    type Model: Copy;
    type Instance: Copy;

    fn import(&mut self, path: &Path) -> Result<Self::Model, RendererError>;
    fn spawn(
        &mut self,
        model: Self::Model,
        global: GlobalTransform,
    ) -> Result<Self::Instance, RendererError>;
    fn despawn(&mut self, instance: Self::Instance);
    fn unload(&mut self, model: Self::Model);
}

impl RoomBackend for Renderer {
    type Model = ModelId;
    type Instance = ModelInstanceId;

    fn import(&mut self, path: &Path) -> Result<ModelId, RendererError> {
        self.load_document_model(path)
    }
    fn spawn(
        &mut self,
        model: ModelId,
        global: GlobalTransform,
    ) -> Result<ModelInstanceId, RendererError> {
        self.spawn_model_instance(model, global.matrix())
    }
    fn despawn(&mut self, instance: ModelInstanceId) {
        self.despawn_model_instance(instance);
    }
    fn unload(&mut self, model: ModelId) {
        self.unload_model(model);
    }
}

pub(crate) struct PreparedInstance<I> {
    pub(crate) object: StableId,
    pub(crate) asset: ModelAssetId,
    pub(crate) global: GlobalTransform,
    pub(crate) instance: I,
}

/// Owns the newly allocated handles until commit or explicit rollback.
pub(crate) struct PreparedRoom<M, I> {
    pub(crate) models: BTreeMap<AssetId, (ModelAssetId, M)>,
    pub(crate) instances: Vec<PreparedInstance<I>>,
    pub(crate) last_asset: u64,
    pub(crate) source_bytes: u64,
}

impl<M: Copy, I: Copy> PreparedRoom<M, I> {
    fn rollback(self, backend: &mut impl RoomBackend<Model = M, Instance = I>) {
        for binding in self.instances.into_iter().rev() {
            backend.despawn(binding.instance);
        }
        for (_, model) in self.models.into_values() {
            backend.unload(model);
        }
    }
}

struct ResolvedAssets {
    sources: BTreeMap<AssetId, PathBuf>,
    bindings: BTreeMap<AssetId, ModelAssetId>,
    last_asset: u64,
    source_bytes: u64,
}

fn account_source_bytes(total: u64, asset: AssetId, bytes: u64) -> Result<u64, RoomError> {
    if bytes > MAX_DOCUMENT_GLB_BYTES {
        return Err(RoomError::AssetTooLarge { asset, bytes });
    }
    let bytes = total.saturating_add(bytes);
    if bytes > MAX_ROOM_SOURCE_BYTES {
        return Err(RoomError::SourceBudgetExceeded { asset, bytes });
    }
    Ok(bytes)
}

fn resolve_assets(
    root: &Path,
    plan: &ValidatedScenePlan,
    last_asset: u64,
) -> Result<ResolvedAssets, RoomError> {
    let referenced: BTreeSet<_> = plan
        .entities()
        .iter()
        .filter_map(|object| object.model)
        .collect();
    let mut last_asset = last_asset.max(3);
    let mut sources = BTreeMap::new();
    let mut bindings = BTreeMap::new();
    let mut source_bytes = 0;
    for asset in referenced {
        let path = &plan.assets()[&asset];
        let resolved = resolve_model_path(root, path).map_err(|cause| RoomError::Resolve {
            asset,
            path: path.clone(),
            cause,
        })?;
        let bytes = fs::metadata(&resolved)
            .map_err(|cause| RoomError::Resolve {
                asset,
                path: path.clone(),
                cause,
            })?
            .len();
        source_bytes = account_source_bytes(source_bytes, asset, bytes)?;
        last_asset = last_asset
            .checked_add(1)
            .ok_or(RoomError::LogicalIdExhausted)?;
        bindings.insert(asset, ModelAssetId(last_asset));
        sources.insert(asset, resolved);
    }
    Ok(ResolvedAssets {
        sources,
        bindings,
        last_asset,
        source_bytes,
    })
}

/// Inspect the real fixture through the same CPU loader, without a window or device.
/// File existence is checked here; GLB decoding belongs to the graphics preparation.
pub(crate) fn inspect_room(root: &Path) -> Result<(), RoomError> {
    let plan = read_room(root)?;
    let resolved = resolve_assets(root, &plan, 3)?;
    let mut simulation = GameSimulation::new();
    simulation
        .load_document_scene(&plan, &resolved.bindings)
        .map_err(RoomError::Instantiate)?;
    let loaded = simulation
        .loaded_document()
        .expect("successful CPU commit publishes the mapping");
    println!("[Document room] {} ({})", plan.name(), plan.scene_id());
    for object in plan.entities() {
        let entity = loaded
            .entity(object.id)
            .expect("validated plan object was instantiated");
        println!(
            "{} | {} | {:?} | parent {:?} | model {:?} | global {:?}",
            object.id,
            object.name,
            entity,
            object.parent,
            object.model,
            object.global.translation()
        );
    }
    for (id, _, global) in simulation.document_spawns() {
        println!("Spawn {id}: {:?}", global.translation());
    }
    println!(
        "{} objects, {} model instances described by ECS, {} referenced assets, {} source bytes; no GPU initialized",
        loaded.entities().len(),
        simulation.render_items().len(),
        resolved.sources.len(),
        resolved.source_bytes
    );
    Ok(())
}

/// Prepare all referenced assets/instances before the caller's CPU commit.
/// If any controlled operation fails, only candidate handles are destroyed.
/// The commit closure must itself preserve the old world on error.
pub(crate) fn prepare_and_commit<B: RoomBackend>(
    backend: &mut B,
    root: &Path,
    plan: &ValidatedScenePlan,
    last_asset: u64,
    commit: impl FnOnce(&BTreeMap<AssetId, ModelAssetId>) -> Result<(), InstantiationError>,
) -> Result<PreparedRoom<B::Model, B::Instance>, RoomError> {
    // Complete path resolution and logical ID assignment before touching GPU state.
    let ResolvedAssets {
        sources,
        bindings,
        last_asset,
        source_bytes,
    } = resolve_assets(root, plan, last_asset)?;
    let mut candidate = PreparedRoom {
        models: BTreeMap::new(),
        instances: Vec::new(),
        last_asset,
        source_bytes,
    };
    let result = (|| {
        for (asset, path) in sources {
            let model = backend.import(&path).map_err(|cause| RoomError::Import {
                asset,
                path,
                cause: Box::new(cause),
            })?;
            candidate.models.insert(asset, (bindings[&asset], model));
        }
        for object in plan.entities() {
            if let Some(asset) = object.model {
                let (logical, model) = candidate.models[&asset];
                let instance =
                    backend
                        .spawn(model, object.global)
                        .map_err(|cause| RoomError::Spawn {
                            object: object.id,
                            cause: Box::new(cause),
                        })?;
                candidate.instances.push(PreparedInstance {
                    object: object.id,
                    asset: logical,
                    global: object.global,
                    instance,
                });
            }
        }
        commit(&bindings).map_err(RoomError::Instantiate)
    })();
    match result {
        Ok(()) => Ok(candidate),
        Err(error) => {
            candidate.rollback(backend);
            Err(error)
        }
    }
}

#[cfg(test)]
#[path = "document_room_tests.rs"]
mod tests;
