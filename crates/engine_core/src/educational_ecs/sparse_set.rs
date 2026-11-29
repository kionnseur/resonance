use super::{Component, Entity};

#[derive(Debug)]
pub struct SparseSet<T: Component> {
    sparse: Vec<Option<usize>>,
    dense_entities: Vec<Entity>,
    dense_components: Vec<T>,
}

impl<T: Component> SparseSet<T> {
    pub fn new() -> Self {
        Self {
            sparse: Vec::new(),
            dense_entities: Vec::new(),
            dense_components: Vec::new(),
        }
    }
    fn dense_index(&self, entity: Entity) -> Option<usize> {
        let index = usize::try_from(entity.id()).ok()?;

        self.sparse.get(index).copied().flatten()
    }
    pub fn get(&self, entity: Entity) -> Option<&T> {
        let index = self.dense_index(entity)?;

        self.dense_components.get(index)
    }

    pub fn get_mut(&mut self, entity: Entity) -> Option<&mut T> {
        let index = self.dense_index(entity)?;

        self.dense_components.get_mut(index)
    }

    pub fn contains(&self, entity: Entity) -> bool {
        self.dense_index(entity).is_some()
    }

    pub fn insert(&mut self, entity: Entity, component: T) -> Option<T> {
        let sparse_index = usize::try_from(entity.id()).expect("Entity ID exceeds usize capacity");

        // Replace an existing component.
        if let Some(index) = self.dense_index(entity) {
            return Some(std::mem::replace(
                &mut self.dense_components[index],
                component,
            ));
        }

        // Extend the sparse array if necessary.
        if sparse_index >= self.sparse.len() {
            let new_len = sparse_index.checked_add(1).expect("Sparse index overflow");

            self.sparse.resize(new_len, None);
        }

        let dense_index = self.dense_components.len();

        self.dense_entities.push(entity);
        self.dense_components.push(component);

        self.sparse[sparse_index] = Some(dense_index);

        None
    }

    pub fn remove(&mut self, entity: Entity) -> Option<T> {
        let dense_index = self.dense_index(entity)?;
        let sparse_index = usize::try_from(entity.id()).ok()?;

        let removed_component = self.dense_components.swap_remove(dense_index);

        self.dense_entities.swap_remove(dense_index);

        self.sparse[sparse_index] = None;

        // Fix the sparse index of the moved entity.
        if dense_index < self.dense_entities.len() {
            let moved_entity = self.dense_entities[dense_index];

            let moved_sparse_index = usize::try_from(moved_entity.id()).expect("Invalid entity ID");

            self.sparse[moved_sparse_index] = Some(dense_index);
        }

        Some(removed_component)
    }
    pub fn iter(&self) -> impl Iterator<Item = (Entity, &T)> + '_ {
        self.dense_entities
            .iter()
            .copied()
            .zip(self.dense_components.iter())
    }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Entity, &mut T)> + '_ {
        self.dense_entities
            .iter()
            .copied()
            .zip(self.dense_components.iter_mut())
    }
    pub fn len(&self) -> usize {
        self.dense_components.len()
    }

    pub fn is_empty(&self) -> bool {
        self.dense_components.is_empty()
    }

    pub fn clear(&mut self) {
        self.sparse.clear();
        self.dense_entities.clear();
        self.dense_components.clear();
    }

    #[cfg(test)]
    fn assert_invariants(&self) {
        use std::collections::HashSet;

        assert_eq!(self.dense_entities.len(), self.dense_components.len());

        let mut entities = HashSet::new();
        for (index, entity) in self.dense_entities.iter().enumerate() {
            assert!(
                entities.insert(*entity),
                "entity {:?} appears more than once",
                entity
            );

            let sparse_index =
                usize::try_from(entity.id()).expect("dense entity ID exceeds usize capacity");
            assert_eq!(
                self.sparse.get(sparse_index),
                Some(&Some(index)),
                "dense entity {:?} has an invalid sparse index",
                entity
            );
        }

        for (sparse_index, dense_index) in self.sparse.iter().enumerate() {
            if let Some(dense_index) = dense_index {
                let entity = self
                    .dense_entities
                    .get(*dense_index)
                    .expect("sparse index points outside dense entities");
                let entity_index =
                    usize::try_from(entity.id()).expect("dense entity ID exceeds usize capacity");

                assert_eq!(
                    entity_index, sparse_index,
                    "sparse index does not point back to the matching entity"
                );
            }
        }
    }
}

impl<T: Component> Default for SparseSet<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Health(u32);

    #[test]
    fn insert_stores_component() {
        let mut storage = SparseSet::<Health>::new();
        let entity = Entity::new(5);

        assert_eq!(storage.insert(entity, Health(100)), None);

        assert_eq!(storage.get(entity), Some(&Health(100)));
        assert_eq!(storage.len(), 1);
        assert!(storage.contains(entity));
        storage.assert_invariants();
    }

    #[test]
    fn remove_updates_moved_entity_index() {
        let mut storage = SparseSet::<Health>::new();

        let first = Entity::new(2);
        let middle = Entity::new(5);
        let last = Entity::new(8);

        storage.insert(first, Health(100));
        storage.insert(middle, Health(50));
        storage.insert(last, Health(80));

        assert_eq!(storage.remove(middle), Some(Health(50)));

        assert_eq!(storage.len(), 2);
        assert_eq!(storage.get(first), Some(&Health(100)));
        assert_eq!(storage.get(middle), None);
        assert_eq!(storage.get(last), Some(&Health(80)));
        storage.assert_invariants();
    }

    #[test]
    fn empty_sparse_set() {
        let storage = SparseSet::<Health>::new();
        let entity = Entity::new(0);

        assert_eq!(storage.len(), 0);
        assert!(storage.is_empty());
        assert_eq!(storage.get(entity), None);
        assert!(!storage.contains(entity));
        storage.assert_invariants();
    }

    #[test]
    fn insert_replaces_component() {
        let mut storage = SparseSet::<Health>::new();
        let entity = Entity::new(3);

        assert_eq!(storage.insert(entity, Health(100)), None);
        assert_eq!(storage.insert(entity, Health(50)), Some(Health(100)));
        assert_eq!(storage.get(entity), Some(&Health(50)));
        assert_eq!(storage.len(), 1);
        storage.assert_invariants();
    }

    #[test]
    fn sparse_gaps_are_supported() {
        let mut storage = SparseSet::<Health>::new();
        let first = Entity::new(2);
        let second = Entity::new(100);

        storage.insert(first, Health(20));
        storage.insert(second, Health(1000));

        assert_eq!(storage.get(first), Some(&Health(20)));
        assert_eq!(storage.get(second), Some(&Health(1000)));
        assert_eq!(storage.get(Entity::new(50)), None);
        assert_eq!(storage.len(), 2);
        storage.assert_invariants();
    }

    #[test]
    fn remove_unknown_entity() {
        let mut storage = SparseSet::<Health>::new();
        let existing = Entity::new(4);
        storage.insert(existing, Health(40));

        assert_eq!(storage.remove(Entity::new(99)), None);
        assert_eq!(storage.len(), 1);
        assert_eq!(storage.get(existing), Some(&Health(40)));
        storage.assert_invariants();
    }

    #[test]
    fn remove_last_component() {
        let mut storage = SparseSet::<Health>::new();
        let first = Entity::new(1);
        let last = Entity::new(2);
        storage.insert(first, Health(10));
        storage.insert(last, Health(20));

        assert_eq!(storage.remove(last), Some(Health(20)));
        assert_eq!(storage.len(), 1);
        assert_eq!(storage.get(first), Some(&Health(10)));
        assert_eq!(storage.get(last), None);
        storage.assert_invariants();
    }

    #[test]
    fn removed_entity_can_be_reinserted() {
        let mut storage = SparseSet::<Health>::new();
        let entity = Entity::new(7);
        storage.insert(entity, Health(70));
        assert_eq!(storage.remove(entity), Some(Health(70)));

        assert_eq!(storage.insert(entity, Health(700)), None);
        assert_eq!(storage.get(entity), Some(&Health(700)));
        assert_eq!(storage.len(), 1);
        storage.assert_invariants();
    }

    #[test]
    fn iter_returns_correct_pairs() {
        let mut storage = SparseSet::<Health>::new();
        storage.insert(Entity::new(4), Health(40));
        storage.insert(Entity::new(1), Health(10));
        storage.insert(Entity::new(9), Health(90));

        let pairs: Vec<_> = storage
            .iter()
            .map(|(entity, health)| (entity.id(), health.0))
            .collect();

        assert_eq!(pairs, vec![(4, 40), (1, 10), (9, 90)]);
        storage.assert_invariants();
    }

    #[test]
    fn iter_mut_updates_all_components() {
        let mut storage = SparseSet::<Health>::new();
        let entities = [Entity::new(2), Entity::new(5), Entity::new(8)];
        for (entity, health) in entities.into_iter().zip([10, 20, 30]) {
            storage.insert(entity, Health(health));
        }

        for (_, health) in storage.iter_mut() {
            health.0 += 10;
        }

        assert_eq!(storage.get(entities[0]), Some(&Health(20)));
        assert_eq!(storage.get(entities[1]), Some(&Health(30)));
        assert_eq!(storage.get(entities[2]), Some(&Health(40)));
        storage.assert_invariants();
    }

    #[test]
    fn clear_resets_all_storage() {
        let mut storage = SparseSet::<Health>::new();
        let entities = [Entity::new(3), Entity::new(20)];
        storage.insert(entities[0], Health(30));
        storage.insert(entities[1], Health(200));

        storage.clear();

        assert_eq!(storage.len(), 0);
        assert!(storage.is_empty());
        assert_eq!(storage.get(entities[0]), None);
        assert_eq!(storage.get(entities[1]), None);
        assert_eq!(storage.iter().count(), 0);
        storage.assert_invariants();
    }
}
