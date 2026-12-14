//! Instantiate a validated document without replacing the ECS world.
use std::{collections::BTreeMap, error::Error, fmt};

use super::document::SpawnDocument;
use super::identity::{AssetId, ObjectKey, StableId};
use super::validation::ValidatedScenePlan;
use super::{SceneError, SceneId, SceneMembership, SceneRegistry};
use crate::ecs::{Entity, World};
use crate::representation::{ModelAppearance, ModelAssetId};
use crate::spatial::{GlobalTransform, Parent};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneObject {
    pub key: ObjectKey,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneSpawn(pub SpawnDocument);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstantiationError {
    MissingBinding(AssetId),
    Registry(SceneError),
}

impl fmt::Display for InstantiationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Scene instantiation failed: {self:?}")
    }
}
impl Error for InstantiationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Registry(error) => Some(error),
            Self::MissingBinding(_) => None,
        }
    }
}
impl From<SceneError> for InstantiationError {
    fn from(error: SceneError) -> Self {
        Self::Registry(error)
    }
}

/// Mapping scoped to one loaded instance, not a persistent ECS address.
#[derive(Debug)]
pub struct LoadedDocument {
    scene: SceneId,
    document: StableId,
    entities: BTreeMap<StableId, Entity>,
}

impl LoadedDocument {
    pub fn scene(&self) -> SceneId {
        self.scene
    }
    pub fn document(&self) -> StableId {
        self.document
    }
    pub fn entities(&self) -> &BTreeMap<StableId, Entity> {
        &self.entities
    }
    pub fn entity(&self, id: StableId) -> Option<Entity> {
        self.entities.get(&id).copied()
    }

    /// Read live marker transforms in stable ID order.
    pub fn spawns(&self, world: &World) -> Vec<(StableId, SpawnDocument, GlobalTransform)> {
        self.entities
            .iter()
            .filter_map(|(&id, &entity)| {
                let spawn = world.get::<&SceneSpawn>(entity).ok()?.0;
                let global = *world.get::<&GlobalTransform>(entity).ok()?;
                Some((id, spawn, global))
            })
            .collect()
    }
}

/// Bind only referenced models. The caller owns logical model registration.
/// All recoverable binding errors occur before any world mutation.
pub fn instantiate_scene(
    world: &mut World,
    registry: &mut SceneRegistry,
    plan: &ValidatedScenePlan,
    bindings: &BTreeMap<AssetId, ModelAssetId>,
) -> Result<LoadedDocument, InstantiationError> {
    for object in plan.entities() {
        if let Some(asset) = object.model
            && !bindings.contains_key(&asset)
        {
            return Err(InstantiationError::MissingBinding(asset));
        }
    }
    let scene = registry.create(plan.name())?;
    let mut entities = BTreeMap::new();
    for object in plan.entities() {
        let entity = world.spawn((
            SceneMembership(scene),
            SceneObject {
                key: ObjectKey {
                    scene_id: plan.scene_id(),
                    object_id: object.id,
                },
                name: object.name.clone(),
            },
            object.local,
            object.global,
        ));
        // The immutable plan proves parent order, membership and affine validity.
        if let Some(parent) = object.parent {
            world
                .insert_one(entity, Parent::from_validated_plan(entities[&parent]))
                .expect("new scene entity is live");
        }
        if let Some(asset) = object.model {
            world
                .insert_one(entity, ModelAppearance(bindings[&asset]))
                .expect("new scene entity is live");
        }
        if let Some(spawn) = object.spawn {
            world
                .insert_one(entity, SceneSpawn(spawn))
                .expect("new scene entity is live");
        }
        entities.insert(object.id, entity);
    }
    Ok(LoadedDocument {
        scene,
        document: plan.scene_id(),
        entities,
    })
}

/// Synchronous CPU transaction. No systems run between preparation and commit.
/// Old scene unloading checks all ownership boundaries before deleting anything.
pub fn replace_scene(
    world: &mut World,
    registry: &mut SceneRegistry,
    previous: Option<SceneId>,
    plan: &ValidatedScenePlan,
    bindings: &BTreeMap<AssetId, ModelAssetId>,
) -> Result<LoadedDocument, InstantiationError> {
    if let Some(old) = previous {
        registry.require(old)?;
    }
    let candidate = instantiate_scene(world, registry, plan, bindings)?;
    if let Some(old) = previous
        && let Err(error) = registry.unload(world, old)
    {
        // No external edges can target the candidate during this exclusive call.
        registry
            .unload(world, candidate.scene)
            .expect("isolated candidate has valid ownership boundaries");
        return Err(error.into());
    }
    Ok(candidate)
}
