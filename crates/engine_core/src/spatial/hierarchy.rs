use std::{
    collections::{HashMap, HashSet},
    error::Error,
    fmt,
};

use crate::ecs::{Entity, World};

use super::{GlobalTransform, LocalTransform, TransformError};

/// The authoritative spatial edge. Roots have no Parent component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parent(Entity);

impl Parent {
    /// Only for edges proven valid by the immutable scene compiler.
    pub(crate) fn from_validated_plan(entity: Entity) -> Self {
        Self(entity)
    }

    pub fn entity(self) -> Entity {
        self.0
    }
}

/// A snapshot of direct children, derived from Parent components.
/// Rebuild after structural changes; this is not stored as an ECS component.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Children(Vec<Entity>);

impl Children {
    pub fn as_slice(&self) -> &[Entity] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReparentMode {
    KeepLocal,
    KeepWorld,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HierarchyError {
    MissingEntity(Entity),
    MissingLocalTransform(Entity),
    Cycle(Entity),
    CrossSceneEdge { child: Entity, parent: Entity },
    Transform(TransformError),
}

impl fmt::Display for HierarchyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingEntity(entity) => write!(f, "Missing entity {entity:?}"),
            Self::MissingLocalTransform(entity) => {
                write!(f, "Missing local transform on {entity:?}")
            }
            Self::CrossSceneEdge { child, parent } => {
                write!(f, "Cross-scene edge {child:?} -> {parent:?}")
            }
            Self::Cycle(entity) => write!(f, "Hierarchy cycle involving {entity:?}"),
            Self::Transform(error) => write!(f, "Invalid hierarchy transform: {error}"),
        }
    }
}

impl Error for HierarchyError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Transform(error) => Some(error),
            _ => None,
        }
    }
}

impl From<TransformError> for HierarchyError {
    fn from(error: TransformError) -> Self {
        Self::Transform(error)
    }
}

fn local(world: &World, entity: Entity) -> Result<LocalTransform, HierarchyError> {
    if !world.contains(entity) {
        return Err(HierarchyError::MissingEntity(entity));
    }
    world
        .get::<&LocalTransform>(entity)
        .map(|value| *value)
        .map_err(|_| HierarchyError::MissingLocalTransform(entity))
}

/// Return the direct parent, if present. A missing referenced parent is an error.
pub fn parent_of(world: &World, entity: Entity) -> Result<Option<Entity>, HierarchyError> {
    if !world.contains(entity) {
        return Err(HierarchyError::MissingEntity(entity));
    }
    let parent = world
        .get::<&Parent>(entity)
        .ok()
        .map(|value| value.entity());
    if let Some(parent) = parent
        && !world.contains(parent)
    {
        return Err(HierarchyError::MissingEntity(parent));
    }
    if let Some(parent) = parent
        && crate::scene::scene_of(world, entity) != crate::scene::scene_of(world, parent)
    {
        return Err(HierarchyError::CrossSceneEdge {
            child: entity,
            parent,
        });
    }
    Ok(parent)
}

/// Collect direct children. The order is unspecified.
pub fn children_of(world: &World, entity: Entity) -> Result<Children, HierarchyError> {
    if !world.contains(entity) {
        return Err(HierarchyError::MissingEntity(entity));
    }
    Ok(Children(
        world
            .query::<(Entity, &Parent)>()
            .iter()
            .filter_map(|(child, parent)| (parent.entity() == entity).then_some(child))
            .collect(),
    ))
}

/// Spatial roots, excluding entities with dangling Parent components.
pub fn roots(world: &World) -> Vec<Entity> {
    world
        .query::<(Entity, &LocalTransform, Option<&Parent>)>()
        .iter()
        .filter_map(|(entity, _, parent)| parent.is_none().then_some(entity))
        .collect()
}

/// Resolve a transform from authoritative local data, never from a stale global cache.
/// The iterative walk is safe for deep hierarchies and rejects malformed chains.
pub fn resolve_global(world: &World, entity: Entity) -> Result<GlobalTransform, HierarchyError> {
    let mut chain = Vec::new();
    let mut visited = HashSet::new();
    let mut current = Some(entity);
    while let Some(node) = current {
        if !visited.insert(node) {
            return Err(HierarchyError::Cycle(node));
        }
        chain.push(local(world, node)?);
        current = parent_of(world, node)?;
    }
    let mut global = GlobalTransform::IDENTITY;
    for local in chain.into_iter().rev() {
        global = global.compose(local)?;
    }
    Ok(global)
}

/// Change the spatial parent. All fallible hierarchy and transform checks happen
/// before mutation. GlobalTransform caches are not propagated by this operation.
pub fn reparent(
    world: &mut World,
    entity: Entity,
    new_parent: Option<Entity>,
    mode: ReparentMode,
) -> Result<(), HierarchyError> {
    let old_local = local(world, entity)?;
    let old_parent = parent_of(world, entity)?;
    let mut current = new_parent;
    let mut visited = HashSet::new();
    while let Some(node) = current {
        if node == entity || !visited.insert(node) {
            return Err(HierarchyError::Cycle(node));
        }
        local(world, node)?;
        current = parent_of(world, node)?;
    }
    if let Some(parent) = new_parent
        && crate::scene::scene_of(world, entity) != crate::scene::scene_of(world, parent)
    {
        return Err(HierarchyError::CrossSceneEdge {
            child: entity,
            parent,
        });
    }
    if old_parent == new_parent {
        return Ok(());
    }
    let new_local = match mode {
        ReparentMode::KeepLocal => old_local,
        ReparentMode::KeepWorld => {
            let global = resolve_global(world, entity)?;
            match new_parent {
                Some(parent) => global.relative_to(resolve_global(world, parent)?)?,
                None => LocalTransform::from_matrix(global.matrix())?,
            }
        }
    };
    // Validate the new world transform of the moved node before changing the edge.
    if let Some(parent) = new_parent {
        resolve_global(world, parent)?.compose(new_local)?;
    }
    if let Some(parent) = new_parent {
        world
            .insert(entity, (Parent(parent), new_local))
            .map_err(|_| HierarchyError::MissingEntity(entity))?;
    } else {
        // Exclusive access and the preflight guarantee that these components exist.
        world
            .remove_one::<Parent>(entity)
            .expect("parent checked before detaching");
        *world
            .get::<&mut LocalTransform>(entity)
            .expect("local transform checked before detaching") = new_local;
    }
    Ok(())
}

pub fn attach(
    world: &mut World,
    child: Entity,
    parent: Entity,
    mode: ReparentMode,
) -> Result<(), HierarchyError> {
    reparent(world, child, Some(parent), mode)
}

pub fn detach(world: &mut World, child: Entity, mode: ReparentMode) -> Result<(), HierarchyError> {
    reparent(world, child, None, mode)
}

/// Delete a node and all its descendants, iteratively, in child-first order.
/// Unrelated entities are preserved. Returns the number of deleted entities.
pub fn despawn_subtree(world: &mut World, root: Entity) -> Result<usize, HierarchyError> {
    local(world, root)?;
    let mut children: HashMap<Entity, Vec<Entity>> = HashMap::new();
    for (entity, parent) in world.query_mut::<(Entity, &Parent)>() {
        children.entry(parent.entity()).or_default().push(entity);
    }
    let mut order = Vec::new();
    let mut stack = vec![root];
    let mut visited = HashSet::new();
    while let Some(entity) = stack.pop() {
        if !visited.insert(entity) {
            return Err(HierarchyError::Cycle(entity));
        }
        order.push(entity);
        if let Some(direct) = children.get(&entity) {
            stack.extend(direct.iter().copied());
        }
    }
    let count = order.len();
    for entity in order.into_iter().rev() {
        world
            .despawn(entity)
            .expect("subtree collected from the live world");
    }
    Ok(count)
}

/// Delete only the requested node. Its direct children become roots with their
/// previous world transforms, including shear. Descendants stay attached to them.
/// Preflight all children before changing the world.
pub fn despawn_preserving_children(
    world: &mut World,
    entity: Entity,
) -> Result<(), HierarchyError> {
    local(world, entity)?;
    let children = children_of(world, entity)?;
    let updates = children
        .as_slice()
        .iter()
        .map(|&child| {
            let global = resolve_global(world, child)?;
            Ok((child, LocalTransform::from_matrix(global.matrix())?))
        })
        .collect::<Result<Vec<_>, HierarchyError>>()?;
    for (child, transform) in updates {
        world
            .remove_one::<Parent>(child)
            .expect("child parent checked before deletion");
        *world
            .get::<&mut LocalTransform>(child)
            .expect("child local checked before deletion") = transform;
    }
    world
        .despawn(entity)
        .map_err(|_| HierarchyError::MissingEntity(entity))
}

/// Repair dangling edges left by direct World::despawn calls. Orphans keep their
/// local transforms; the destroyed parent's world transform cannot be recovered.
/// Returns the number of removed edges. Call before propagation.
pub fn cleanup_orphans(world: &mut World) -> usize {
    let orphans: Vec<_> = world
        .query::<(Entity, &Parent)>()
        .iter()
        .filter_map(|(entity, parent)| (!world.contains(parent.entity())).then_some(entity))
        .collect();
    for &entity in &orphans {
        world
            .remove_one::<Parent>(entity)
            .expect("orphan collected from the live world");
    }
    orphans.len()
}
