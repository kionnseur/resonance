//! Scene ownership is independent of spatial parenting and GPU resources.
pub mod codec;
#[cfg(test)]
mod codec_tests;
pub mod document;
pub mod identity;
pub mod instantiate;

#[cfg(test)]
mod instantiate_tests;
pub mod manifest;
pub mod validation;

#[cfg(test)]
mod validation_tests;

#[cfg(test)]
mod document_tests;

use std::{
    collections::{BTreeMap, HashSet},
    error::Error,
    fmt,
};

use crate::{
    ecs::{Entity, World},
    spatial::Parent,
};

/// Runtime identifier, scoped to one scene registry and world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SceneId(u64);

/// Entities without this component are persistent across scene unloading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneMembership(SceneId);

impl SceneMembership {
    pub fn scene(self) -> SceneId {
        self.0
    }
}

pub fn scene_of(world: &World, entity: Entity) -> Option<SceneId> {
    world
        .get::<&SceneMembership>(entity)
        .ok()
        .map(|member| member.scene())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneError {
    UnknownScene(SceneId),
    MissingEntity(Entity),
    CrossSceneEdge { child: Entity, parent: Entity },
    IdExhausted,
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownScene(id) => write!(f, "Unknown scene {id:?}"),
            Self::MissingEntity(entity) => write!(f, "Missing entity {entity:?}"),
            Self::CrossSceneEdge { child, parent } => {
                write!(f, "Cross-scene edge {child:?} -> {parent:?}")
            }
            Self::IdExhausted => write!(f, "Scene identifier space exhausted"),
        }
    }
}
impl Error for SceneError {}

/// Keep one registry per ECS world. Membership components are authoritative;
/// the registry stores metadata, not a second list of entities.
#[derive(Debug, Default)]
pub struct SceneRegistry {
    scenes: BTreeMap<SceneId, String>,
    next_id: u64,
}

impl SceneRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create(&mut self, name: impl Into<String>) -> Result<SceneId, SceneError> {
        let id = SceneId(self.next_id);
        self.next_id = self.next_id.checked_add(1).ok_or(SceneError::IdExhausted)?;
        self.scenes.insert(id, name.into());
        Ok(id)
    }

    pub fn name(&self, scene: SceneId) -> Option<&str> {
        self.scenes.get(&scene).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.scenes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.scenes.is_empty()
    }

    pub fn members(&self, world: &World, scene: SceneId) -> Result<Vec<Entity>, SceneError> {
        self.require(scene)?;
        Ok(world
            .query::<(Entity, &SceneMembership)>()
            .iter()
            .filter_map(|(entity, membership)| (membership.scene() == scene).then_some(entity))
            .collect())
    }

    fn require(&self, scene: SceneId) -> Result<(), SceneError> {
        if self.scenes.contains_key(&scene) {
            Ok(())
        } else {
            Err(SceneError::UnknownScene(scene))
        }
    }

    /// Transfer an entire connected group together, or make it persistent with None.
    /// Reject changes that would leave a spatial edge crossing an ownership boundary.
    pub fn assign(
        &self,
        world: &mut World,
        entities: &[Entity],
        target: Option<SceneId>,
    ) -> Result<(), SceneError> {
        if let Some(scene) = target {
            self.require(scene)?;
        }
        let moving: HashSet<_> = entities.iter().copied().collect();
        for &entity in &moving {
            if !world.contains(entity) {
                return Err(SceneError::MissingEntity(entity));
            }
        }
        let projected = |entity| {
            if moving.contains(&entity) {
                target
            } else {
                scene_of(world, entity)
            }
        };
        for (child, parent) in world.query::<(Entity, &Parent)>().iter() {
            let parent = parent.entity();
            if moving.contains(&child) || moving.contains(&parent) {
                if !world.contains(parent) {
                    return Err(SceneError::MissingEntity(parent));
                }
                if projected(child) != projected(parent) {
                    return Err(SceneError::CrossSceneEdge { child, parent });
                }
            }
        }
        for entity in moving {
            if let Some(scene) = target {
                world
                    .insert_one(entity, SceneMembership(scene))
                    .expect("entity checked before assignment");
            } else if world.get::<&SceneMembership>(entity).is_ok() {
                world
                    .remove_one::<SceneMembership>(entity)
                    .expect("membership checked before removal");
            }
        }
        Ok(())
    }

    /// Remove exactly the scene's entities, including non-spatial entities.
    /// Validate boundaries before deleting anything. No external entity is cascaded.
    pub fn unload(&mut self, world: &mut World, scene: SceneId) -> Result<usize, SceneError> {
        let members = self.members(world, scene)?;
        let deleting: HashSet<_> = members.iter().copied().collect();
        for (child, parent) in world.query::<(Entity, &Parent)>().iter() {
            let parent = parent.entity();
            if deleting.contains(&child) != deleting.contains(&parent) {
                return Err(SceneError::CrossSceneEdge { child, parent });
            }
        }
        for entity in members {
            world
                .despawn(entity)
                .expect("scene member collected from live world");
        }
        self.scenes.remove(&scene);
        Ok(deleting.len())
    }
}
