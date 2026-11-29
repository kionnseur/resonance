use std::collections::HashSet;

use super::Entity;

#[derive(Debug, Default)]
pub struct World {
    next_entity_id: u64,
    entities: HashSet<Entity>,
}

impl World {
    pub fn new() -> Self {
        Self::default()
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
        self.entities.remove(&entity)
    }

    pub fn entity_count(&self) -> usize {
        self.entities.len()
    }

    pub fn clear(&mut self) {
        self.entities.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
