use std::time::Duration;

use crate::ecs::World;
use crate::spatial::{Position, Velocity};

pub fn movement_system(world: &mut World, dt: Duration) {
    let dt = dt.as_secs_f32();

    world.for_each_mut::<Position, Velocity, _>(|_, position, velocity| {
        position.x += velocity.x * dt;
        position.y += velocity.y * dt;
        position.z += velocity.z * dt;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_ignores_entities_without_velocity() {
        let mut world = World::new();
        let entity = world.spawn();

        let position = Position {
            x: 5.0,
            y: 2.0,
            z: 3.0,
        };

        world.insert(entity, position);

        movement_system(&mut world, Duration::from_secs(1));

        assert_eq!(world.get::<Position>(entity), Some(&position));
    }

    #[test]
    fn movement_ignores_entities_without_position() {
        let mut world = World::new();
        let entity = world.spawn();

        world.insert(
            entity,
            Velocity {
                x: 4.0,
                y: 0.0,
                z: 0.0,
            },
        );

        movement_system(&mut world, Duration::from_secs(1));

        assert!(world.is_alive(entity));
        assert!(!world.has::<Position>(entity));
        assert!(world.has::<Velocity>(entity));
    }

    #[test]
    fn zero_velocity_preserves_position() {
        let mut world = World::new();
        let entity = world.spawn();

        let position = Position {
            x: 5.0,
            y: 2.0,
            z: 3.0,
        };

        world.insert(entity, position);
        world.insert(entity, Velocity::default());

        movement_system(&mut world, Duration::from_secs(1));

        assert_eq!(world.get::<Position>(entity), Some(&position));
    }

    #[test]
    fn zero_delta_preserves_position() {
        let mut world = World::new();
        let entity = world.spawn();

        let position = Position {
            x: 5.0,
            y: 2.0,
            z: 3.0,
        };

        world.insert(entity, position);

        world.insert(
            entity,
            Velocity {
                x: 4.0,
                y: 2.0,
                z: 1.0,
            },
        );

        movement_system(&mut world, Duration::ZERO);

        assert_eq!(world.get::<Position>(entity), Some(&position));
    }

    #[test]
    fn movement_accumulates_over_ticks() {
        let mut world = World::new();
        let entity = world.spawn();

        world.insert(entity, Position::default());

        world.insert(
            entity,
            Velocity {
                x: 4.0,
                y: 0.0,
                z: 0.0,
            },
        );

        for _ in 0..4 {
            movement_system(&mut world, Duration::from_millis(250));
        }

        assert_eq!(
            world.get::<Position>(entity),
            Some(&Position {
                x: 4.0,
                y: 0.0,
                z: 0.0,
            })
        );
    }
}
