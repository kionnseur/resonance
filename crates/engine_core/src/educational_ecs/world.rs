use std::any::TypeId;
use std::collections::{HashMap, HashSet};
use std::fmt;

use super::erased_storage::ErasedStorage;
use super::{Component, ComponentStorage, Entity};

#[derive(Default)]
pub struct World {
    next_entity_id: u64,
    entities: HashSet<Entity>,
    storages: HashMap<TypeId, Box<dyn ErasedStorage>>,
}

impl fmt::Debug for World {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "World {{ entities: {}, component_types: {} }}",
            self.entities.len(),
            self.storages.len()
        )
    }
}

impl World {
    pub fn new() -> Self {
        Self::default()
    }

    fn storage<T: Component>(&self) -> Option<&ComponentStorage<T>> {
        self.storages
            .get(&TypeId::of::<T>())?
            .as_any()
            .downcast_ref::<ComponentStorage<T>>()
    }

    fn storage_mut<T: Component>(&mut self) -> Option<&mut ComponentStorage<T>> {
        self.storages
            .get_mut(&TypeId::of::<T>())?
            .as_any_mut()
            .downcast_mut::<ComponentStorage<T>>()
    }

    fn storage_or_insert<T: Component>(&mut self) -> &mut ComponentStorage<T> {
        self.storages
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(ComponentStorage::<T>::new()))
            .as_any_mut()
            .downcast_mut::<ComponentStorage<T>>()
            .expect("Component storage type mismatch")
    }

    pub fn insert<T: Component>(&mut self, entity: Entity, component: T) -> Option<T> {
        assert!(
            self.is_alive(entity),
            "Cannot insert a component into a dead entity"
        );

        self.storage_or_insert::<T>().insert(entity, component)
    }
    pub fn get<T: Component>(&self, entity: Entity) -> Option<&T> {
        self.storage::<T>()?.get(entity)
    }
    pub fn get_mut<T: Component>(&mut self, entity: Entity) -> Option<&mut T> {
        self.storage_mut::<T>()?.get_mut(entity)
    }
    pub fn remove<T: Component>(&mut self, entity: Entity) -> Option<T> {
        self.storage_mut::<T>()?.remove(entity)
    }
    pub fn has<T: Component>(&self, entity: Entity) -> bool {
        self.get::<T>(entity).is_some()
    }
    pub fn spawn(&mut self) -> Entity {
        let entity = Entity::new(self.next_entity_id);

        self.next_entity_id += 1;
        self.entities.insert(entity);

        entity
    }

    pub fn is_alive(&self, entity: Entity) -> bool {
        self.entities.contains(&entity)
    }

    pub fn despawn(&mut self, entity: Entity) -> bool {
        if !self.entities.remove(&entity) {
            return false;
        }

        for storage in self.storages.values_mut() {
            storage.remove_entity(entity);
        }

        true
    }

    pub fn entity_count(&self) -> usize {
        self.entities.len()
    }

    pub fn clear(&mut self) {
        self.entities.clear();

        for storage in self.storages.values_mut() {
            storage.clear();
        }
    }

    pub fn component_type_count(&self) -> usize {
        self.storages.len()
    }

    pub fn component_count<T: Component>(&self) -> usize {
        self.storage::<T>().map_or(0, |storage| storage.len())
    }
    pub fn entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.entities.iter().copied()
    }
    pub fn query<T: Component>(&self) -> impl Iterator<Item = (Entity, &T)> + '_ {
        self.storage::<T>()
            .into_iter()
            .flat_map(|storage| storage.iter())
    }
    pub fn query_mut<T: Component>(&mut self) -> impl Iterator<Item = (Entity, &mut T)> + '_ {
        self.storage_mut::<T>()
            .into_iter()
            .flat_map(|storage| storage.iter_mut())
    }

    fn storage_pair_mut<A: Component, B: Component>(
        &mut self,
    ) -> Option<(&mut ComponentStorage<A>, &mut ComponentStorage<B>)> {
        let id_a = TypeId::of::<A>();
        let id_b = TypeId::of::<B>();

        if id_a == id_b {
            return None;
        }

        let [Some(storage_a), Some(storage_b)] = self.storages.get_disjoint_mut([&id_a, &id_b])
        else {
            return None;
        };

        let a = storage_a
            .as_any_mut()
            .downcast_mut::<ComponentStorage<A>>()?;

        let b = storage_b
            .as_any_mut()
            .downcast_mut::<ComponentStorage<B>>()?;

        Some((a, b))
    }

    pub fn for_each_mut<A, B, F>(&mut self, mut f: F)
    where
        A: Component,
        B: Component,
        F: FnMut(Entity, &mut A, &B),
    {
        let Some((storage_a, storage_b)) = self.storage_pair_mut::<A, B>() else {
            return;
        };

        for (entity, component_a) in storage_a.iter_mut() {
            if let Some(component_b) = storage_b.get(entity) {
                f(entity, component_a, component_b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Clone, Copy)]
    struct Position {
        x: f32,
        y: f32,
        z: f32,
    }

    #[derive(Debug, PartialEq, Clone, Copy)]
    struct Velocity {
        x: f32,
        y: f32,
        z: f32,
    }

    #[derive(Debug, PartialEq)]
    struct Health {
        current: u32,
        maximum: u32,
    }

    #[test]
    fn entity_can_have_multiple_component_types() {
        // Arrange
        let mut world = World::new();
        let entity = world.spawn();

        let position = Position {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };

        let health = Health {
            current: 80,
            maximum: 100,
        };

        // Act
        world.insert(entity, position);
        world.insert(entity, health);

        // Assert
        assert_eq!(world.get::<Position>(entity), Some(&position));

        assert_eq!(
            world.get::<Health>(entity),
            Some(&Health {
                current: 80,
                maximum: 100,
            })
        );
    }

    #[test]
    fn despawn_removes_all_entity_components() {
        let mut world = World::new();
        let entity = world.spawn();

        world.insert(
            entity,
            Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        );

        world.insert(
            entity,
            Health {
                current: 100,
                maximum: 100,
            },
        );

        assert!(world.despawn(entity));

        assert!(!world.is_alive(entity));
        assert!(!world.has::<Position>(entity));
        assert!(!world.has::<Health>(entity));
    }

    #[test]
    fn empty_world_has_no_entities() {
        let world = World::new();

        assert_eq!(world.entity_count(), 0);
    }

    #[test]
    fn spawn_creates_alive_entity() {
        let mut world = World::new();
        let entity = world.spawn();

        assert!(world.is_alive(entity));
        assert_eq!(world.entity_count(), 1);
    }

    #[test]
    fn spawn_creates_unique_entities() {
        let mut world = World::new();
        let entity1 = world.spawn();
        let entity2 = world.spawn();

        assert!(world.is_alive(entity1));
        assert!(world.is_alive(entity2));
        assert_ne!(entity1, entity2);
    }

    #[test]
    fn despawn_removes_entity() {
        let mut world = World::new();
        let entity = world.spawn();

        assert!(world.is_alive(entity));
        assert_eq!(world.entity_count(), 1);

        let was_despawned = world.despawn(entity);
        assert!(was_despawned);
        assert!(!world.is_alive(entity));
        assert_eq!(world.entity_count(), 0);
    }

    #[test]
    fn despawn_twice_returns_false() {
        let mut world = World::new();
        let entity = world.spawn();
        let was_despawned = world.despawn(entity);
        assert!(was_despawned);
        let was_despawned_again = world.despawn(entity);
        assert!(!was_despawned_again);
    }

    #[test]
    fn entity_ids_are_not_reused() {
        let mut world = World::new();
        let entity1 = world.spawn();
        world.despawn(entity1);
        let entity2 = world.spawn();

        assert_ne!(entity1, entity2);
    }

    #[test]
    fn clear_removes_entities_without_reusing_ids() {
        let mut world = World::new();

        let entity1 = world.spawn();
        let entity2 = world.spawn();

        world.clear();

        assert_eq!(world.entity_count(), 0);
        assert!(!world.is_alive(entity1));
        assert!(!world.is_alive(entity2));

        let entity3 = world.spawn();

        assert_ne!(entity1, entity3);
        assert_ne!(entity2, entity3);
        assert!(world.is_alive(entity3));
        assert_eq!(world.entity_count(), 1);
    }

    #[test]
    #[should_panic(expected = "Cannot insert a component into a dead entity")]
    fn insert_into_dead_entity_panics() {
        let mut world = World::new();
        let entity = world.spawn();
        world.despawn(entity);
        world.insert(
            entity,
            Position {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        );
    }

    #[test]
    fn get_unregistered_component_returns_none() {
        let mut world = World::new();
        let entity = world.spawn();

        let component = world.get::<Position>(entity);

        assert_eq!(component, None);
    }

    #[test]
    fn insert_replaces_component() {
        let mut world = World::new();
        let entity = world.spawn();
        world.insert(
            entity,
            Position {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        );
        let component = world.get::<Position>(entity);
        assert_eq!(
            component,
            Some(&Position {
                x: 0.0,
                y: 0.0,
                z: 0.0
            })
        );
        world.insert(
            entity,
            Position {
                x: 1.0,
                y: 1.0,
                z: 1.0,
            },
        );
        let component = world.get::<Position>(entity);
        assert_eq!(
            component,
            Some(&Position {
                x: 1.0,
                y: 1.0,
                z: 1.0
            })
        );
    }

    #[test]
    fn get_mut_modifies_component() {
        let mut world = World::new();
        let entity = world.spawn();
        world.insert(
            entity,
            Health {
                current: 100,
                maximum: 100,
            },
        );
        let component = world.get_mut::<Health>(entity).unwrap();

        component.current = 50;

        assert_eq!(component.current, 50);
    }
    #[test]
    fn remove_preserves_entity() {
        let mut world = World::new();
        let entity = world.spawn();

        world.insert(
            entity,
            Health {
                current: 100,
                maximum: 100,
            },
        );

        let removed = world.remove::<Health>(entity);

        assert!(removed.is_some());
        assert!(world.is_alive(entity));
        assert!(world.get::<Health>(entity).is_none());
        assert_eq!(world.entity_count(), 1);
    }

    #[test]
    fn despawn_preserves_other_entities_components() {
        let mut world = World::new();
        let entity1 = world.spawn();
        let entity2 = world.spawn();
        world.insert(
            entity1,
            Health {
                current: 100,
                maximum: 100,
            },
        );
        world.insert(
            entity2,
            Health {
                current: 50,
                maximum: 100,
            },
        );
        world.despawn(entity1);
        let component = world.get::<Health>(entity2);
        assert_eq!(
            component,
            Some(&Health {
                current: 50,
                maximum: 100
            })
        );
    }

    #[test]
    fn clear_removes_all_components() {
        let mut world = World::new();
        let entity1 = world.spawn();
        let entity2 = world.spawn();
        world.insert(
            entity1,
            Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        );
        world.insert(
            entity2,
            Position {
                x: 4.0,
                y: 5.0,
                z: 6.0,
            },
        );
        world.clear();

        assert!(!world.is_alive(entity1));
        assert!(!world.is_alive(entity2));
        assert_eq!(world.component_count::<Position>(), 0);
        assert!(!world.has::<Position>(entity1));
        assert!(!world.has::<Position>(entity2));
    }

    #[test]
    fn world_can_be_reused_after_clear() {
        let mut world = World::new();
        let entity = world.spawn();
        world.insert(
            entity,
            Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        );
        world.clear();
        let new_entity = world.spawn();
        world.insert(
            new_entity,
            Position {
                x: 4.0,
                y: 5.0,
                z: 6.0,
            },
        );
        let component = world.get::<Position>(new_entity);
        assert_eq!(
            component,
            Some(&Position {
                x: 4.0,
                y: 5.0,
                z: 6.0
            })
        );
    }

    // region test query
    #[test]
    fn query_returns_all_components_of_type() {
        let mut world = World::new();
        let entity1 = world.spawn();
        let entity2 = world.spawn();
        let entity3 = world.spawn();
        world.insert(
            entity1,
            Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        );
        world.insert(
            entity2,
            Position {
                x: 4.0,
                y: 5.0,
                z: 6.0,
            },
        );
        world.insert(
            entity3,
            Health {
                current: 100,
                maximum: 100,
            },
        );
        let count = world.query::<Position>().count();
        assert_eq!(count, 2);
    }

    #[test]
    fn query_unknown_type_is_empty() {
        // Interroger un type non enregistré. count() doit retourner zéro.
        let mut world = World::new();
        let entity = world.spawn();
        world.insert(
            entity,
            Health {
                current: 100,
                maximum: 100,
            },
        );
        let count = world.query::<Position>().count();
        assert_eq!(count, 0);
    }

    #[test]
    fn query_mut_updates_components() {
        let mut world = World::new();
        let entity1 = world.spawn();
        let entity2 = world.spawn();
        world.insert(
            entity1,
            Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        );
        world.insert(
            entity2,
            Position {
                x: 4.0,
                y: 5.0,
                z: 6.0,
            },
        );
        for (_, position) in world.query_mut::<Position>() {
            position.x += 1.0;
            position.y += 1.0;
            position.z += 1.0;
        }
        assert_eq!(
            world.get::<Position>(entity1),
            Some(&Position {
                x: 2.0,
                y: 3.0,
                z: 4.0
            })
        );
        assert_eq!(
            world.get::<Position>(entity2),
            Some(&Position {
                x: 5.0,
                y: 6.0,
                z: 7.0
            })
        );
    }

    #[test]
    fn query_pair_requires_both_components() {
        let mut world = World::new();

        let entity1 = world.spawn();
        let entity2 = world.spawn();

        world.insert(
            entity1,
            Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        );

        world.insert(
            entity1,
            Velocity {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        );

        world.insert(
            entity2,
            Position {
                x: 4.0,
                y: 5.0,
                z: 6.0,
            },
        );

        let mut count = 0;

        world.for_each_mut::<Position, Velocity, _>(|entity, position, velocity| {
            count += 1;

            assert_eq!(entity, entity1);

            position.x += velocity.x;
        });

        assert_eq!(count, 1);

        assert_eq!(world.get::<Position>(entity1).unwrap().x, 2.0);

        assert_eq!(world.get::<Position>(entity2).unwrap().x, 4.0);
    }

    #[test]
    fn query_pair_same_type_is_ignored() {
        let mut world = World::new();
        let entity = world.spawn();

        world.insert(
            entity,
            Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        );

        world.for_each_mut::<Position, Position, _>(|_, _, _| {
            panic!("Closure should not be called");
        });
    }

    #[test]
    fn query_pair_missing_storage_is_ignored() {
        let mut world = World::new();
        let entity = world.spawn();

        world.insert(
            entity,
            Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        );

        world.for_each_mut::<Position, Velocity, _>(|_, _, _| {
            panic!("Closure should not be called");
        });

        assert!(!world.has::<Velocity>(entity));
    }

    // endregion

    // region Movement system tests
    #[test]
    fn movement_ignores_entities_without_velocity() {
        // Une entité immobile conserve sa position.
    }
    #[test]
    fn movement_ignores_entities_without_position() {
        // Le système ne panique pas.
    }
    #[test]
    fn zero_velocity_preserves_position() {
        // Une vitesse nulle ne déplace rien.
    }
    #[test]
    fn zero_delta_preserves_position() {
        // Une durée nulle ne déplace rien.
    }
    #[test]
    fn movement_accumulates_over_ticks() {
        // Les déplacements successifs s'accumulent.
    }
    // endregion
}
