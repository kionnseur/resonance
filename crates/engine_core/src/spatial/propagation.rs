use std::collections::{HashMap, HashSet};

use crate::ecs::{Entity, World};

use super::{GlobalTransform, HierarchyError, LocalTransform, Parent};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PropagationStats {
    pub visited: usize,
    pub recomputed: usize,
    pub reused: usize,
    pub written: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, Copy)]
struct CachedTransform {
    local: LocalTransform,
    parent: Option<Entity>,
    global: GlobalTransform,
}

/// Retain one instance per world. Clear before switching worlds.
#[derive(Debug, Default)]
pub struct TransformPropagation {
    cache: HashMap<Entity, CachedTransform>,
}

impl TransformPropagation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// Validate and compute the entire forest before publishing any global changes.
    /// A failed pass leaves the global components and previous cache unchanged.
    pub fn propagate(&mut self, world: &mut World) -> Result<PropagationStats, HierarchyError> {
        let locals: HashMap<_, _> = world
            .query::<(Entity, &LocalTransform, Option<&Parent>)>()
            .iter()
            .map(|(entity, local, parent)| (entity, (*local, parent.map(|p| p.entity()))))
            .collect();
        let mut children: HashMap<Entity, Vec<Entity>> = HashMap::new();
        let mut stack = Vec::new();
        // Validate even edges on entities that no longer have a local transform.
        for (entity, parent) in world.query::<(Entity, &Parent)>().iter() {
            if !locals.contains_key(&entity) {
                return Err(HierarchyError::MissingLocalTransform(entity));
            }
            let parent = parent.entity();
            if !locals.contains_key(&parent) {
                return Err(if world.contains(parent) {
                    HierarchyError::MissingLocalTransform(parent)
                } else {
                    HierarchyError::MissingEntity(parent)
                });
            }
            if crate::scene::scene_of(world, entity) != crate::scene::scene_of(world, parent) {
                return Err(HierarchyError::CrossSceneEdge {
                    child: entity,
                    parent,
                });
            }
            children.entry(parent).or_default().push(entity);
        }
        for (&entity, &(_, parent)) in &locals {
            if parent.is_none() {
                stack.push((entity, GlobalTransform::IDENTITY, false));
            }
        }
        let mut next = HashMap::with_capacity(locals.len());
        let mut stats = PropagationStats::default();
        while let Some((entity, parent_global, parent_dirty)) = stack.pop() {
            let (local, parent) = locals[&entity];
            let cached = self.cache.get(&entity);
            let dirty =
                parent_dirty || cached.is_none_or(|old| old.local != local || old.parent != parent);
            let global = if dirty {
                stats.recomputed += 1;
                if parent.is_none() {
                    GlobalTransform::from_root(local)
                } else {
                    parent_global.compose(local)?
                }
            } else {
                stats.reused += 1;
                cached.expect("clean node has a cache entry").global
            };
            next.insert(
                entity,
                CachedTransform {
                    local,
                    parent,
                    global,
                },
            );
            stats.visited += 1;
            if let Some(direct) = children.get(&entity) {
                stack.extend(direct.iter().map(|&child| (child, global, dirty)));
            }
        }
        if next.len() != locals.len() {
            let mut entity = *locals
                .keys()
                .find(|entity| !next.contains_key(*entity))
                .expect("unreachable node exists");
            let mut seen = HashSet::new();
            while seen.insert(entity) {
                entity = locals[&entity].1.expect("unreachable node has a parent");
            }
            return Err(HierarchyError::Cycle(entity));
        }

        // The global component is derived. Repair missing or externally changed values.
        let obsolete: Vec<_> = world
            .query::<(Entity, &GlobalTransform)>()
            .iter()
            .filter_map(|(entity, _)| (!locals.contains_key(&entity)).then_some(entity))
            .collect();
        for entity in obsolete {
            world
                .remove_one::<GlobalTransform>(entity)
                .expect("obsolete global collected from world");
            stats.removed += 1;
        }
        for (&entity, entry) in &next {
            let needs_write = !world
                .get::<&GlobalTransform>(entity)
                .is_ok_and(|current| *current == entry.global);
            if needs_write {
                world
                    .insert_one(entity, entry.global)
                    .expect("entity collected from world");
                stats.written += 1;
            }
        }
        self.cache = next;
        Ok(stats)
    }
}
