use std::collections::HashMap;

use super::{Component, Entity};

#[derive(Debug)]
pub struct ComponentStorage<T: Component> {
    components: HashMap<Entity, T>,
}

impl<T: Component> ComponentStorage<T> {
    pub fn new() -> Self {
        Self {
            components: HashMap::new(),
        }
    }

    pub fn insert(&mut self, entity: Entity, component: T) -> Option<T> {
        self.components.insert(entity, component)
    }

    pub fn get(&self, entity: Entity) -> Option<&T> {
        self.components.get(&entity)
    }

    pub fn get_mut(&mut self, entity: Entity) -> Option<&mut T> {
        self.components.get_mut(&entity)
    }

    pub fn remove(&mut self, entity: Entity) -> Option<T> {
        self.components.remove(&entity)
    }

    pub fn contains(&self, entity: Entity) -> bool {
        self.components.contains_key(&entity)
    }

    pub fn len(&self) -> usize {
        self.components.len()
    }

    pub fn is_empty(&self) -> bool {
        self.components.is_empty()
    }

    pub fn clear(&mut self) {
        self.components.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = (Entity, &T)> + '_ {
        self.components
            .iter()
            .map(|(&entity, component)| (entity, component))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Entity, &mut T)> + '_ {
        self.components
            .iter_mut()
            .map(|(&entity, component)| (entity, component))
    }
}

impl<T: Component> Default for ComponentStorage<T> {
    fn default() -> Self {
        Self::new()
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

    #[test]
    fn empty_storage_has_no_components() {
        let storage = ComponentStorage::<Position>::new();
        assert!(storage.is_empty());
    }

    #[test]
    fn insert_stores_component() {
        let mut storage = ComponentStorage::<Position>::new();
        let entity = Entity::new(0);
        let position = Position {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };

        storage.insert(entity, position);

        assert!(!storage.is_empty());
        assert!(storage.contains(entity));
        assert_eq!(storage.get(entity), Some(&position));
        assert_eq!(storage.len(), 1);
    }

    #[test]
    fn insert_replaces_existing_component() {
        let mut storage = ComponentStorage::<Position>::new();
        let entity = Entity::new(0);

        let position1 = Position {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };

        let position2 = Position {
            x: 4.0,
            y: 5.0,
            z: 6.0,
        };

        assert_eq!(storage.insert(entity, position1), None);

        assert_eq!(storage.insert(entity, position2), Some(position1));

        assert_eq!(storage.get(entity), Some(&position2));
        assert_eq!(storage.len(), 1);
    }

    #[test]
    fn get_unknown_entity_returns_none() {
        let storage = ComponentStorage::<Position>::new();
        let entity = Entity::new(0);

        assert_eq!(storage.get(entity), None);
    }

    #[test]
    fn get_mut_allows_modification() {
        let mut storage = ComponentStorage::<Position>::new();
        let entity = Entity::new(0);
        let position = Position {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };
        storage.insert(entity, position);
        let position_ref = storage.get_mut(entity).unwrap();

        position_ref.x = 4.0;
        position_ref.y = 5.0;
        position_ref.z = 6.0;

        assert_eq!(
            storage.get(entity),
            Some(&Position {
                x: 4.0,
                y: 5.0,
                z: 6.0
            })
        );
    }

    #[test]
    fn remove_returns_component() {
        let mut storage = ComponentStorage::<Position>::new();
        let entity = Entity::new(0);
        storage.insert(
            entity,
            Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        );

        let removed = storage.remove(entity);

        assert_eq!(
            removed,
            Some(Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            })
        );
        assert!(!storage.contains(entity));
    }

    #[test]
    fn components_are_independent() {
        let mut storage = ComponentStorage::<Position>::new();
        let entity1 = Entity::new(0);
        let entity2 = Entity::new(1);
        let position1 = Position {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };
        let position2 = Position {
            x: 4.0,
            y: 5.0,
            z: 6.0,
        };

        storage.insert(entity1, position1);
        storage.insert(entity2, position2);

        let position1_ref = storage.get_mut(entity1).unwrap();
        position1_ref.x = 7.0;
        position1_ref.y = 8.0;
        position1_ref.z = 9.0;

        assert_eq!(
            storage.get(entity1),
            Some(&Position {
                x: 7.0,
                y: 8.0,
                z: 9.0
            })
        );
        assert_eq!(
            storage.get(entity2),
            Some(&Position {
                x: 4.0,
                y: 5.0,
                z: 6.0
            })
        );
    }

    #[test]
    fn clear_removes_all_components() {
        let mut storage = ComponentStorage::<Position>::new();
        let entity1 = Entity::new(0);
        let entity2 = Entity::new(1);
        storage.insert(
            entity1,
            Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        );
        storage.insert(
            entity2,
            Position {
                x: 4.0,
                y: 5.0,
                z: 6.0,
            },
        );
        storage.clear();

        assert!(storage.is_empty());
        assert_eq!(storage.len(), 0);
        assert_eq!(storage.get(entity1), None);
        assert_eq!(storage.get(entity2), None);
    }

    #[test]
    fn remove_unknown_component_returns_none() {
        let mut storage = ComponentStorage::<Position>::new();
        let entity = Entity::new(0);

        assert_eq!(storage.remove(entity), None);
    }

    #[test]
    fn storage_can_be_reused_after_clear() {
        let mut storage = ComponentStorage::<Position>::new();
        let entity1 = Entity::new(0);
        let entity2 = Entity::new(1);
        storage.insert(
            entity1,
            Position {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        );
        storage.clear();
        storage.insert(
            entity2,
            Position {
                x: 4.0,
                y: 5.0,
                z: 6.0,
            },
        );

        assert!(!storage.is_empty());
        assert_eq!(storage.len(), 1);
        assert_eq!(
            storage.get(entity2),
            Some(&Position {
                x: 4.0,
                y: 5.0,
                z: 6.0
            })
        );
    }
}
