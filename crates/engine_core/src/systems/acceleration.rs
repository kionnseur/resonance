use std::time::Duration;

use crate::{
    ecs::World,
    spatial::{Acceleration, Velocity},
};

pub fn acceleration_system(world: &mut World, dt: Duration) {
    let dt = dt.as_secs_f32();

    world.for_each_mut::<Velocity, Acceleration, _>(|_, velocity, acceleration| {
        velocity.x += acceleration.x * dt;
        velocity.y += acceleration.y * dt;
        velocity.z += acceleration.z * dt;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acceleration_updates_velocity() {
        let mut world = World::new();
        let entity = world.spawn();
        world.insert(
            entity,
            Velocity {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        );
        world.insert(
            entity,
            Acceleration {
                x: 5.0,
                y: 0.0,
                z: 0.0,
            },
        );

        acceleration_system(&mut world, Duration::from_secs(2));

        assert_eq!(
            world.get::<Velocity>(entity),
            Some(&Velocity {
                x: 10.0,
                y: 0.0,
                z: 0.0,
            })
        );
    }

    #[test]
    fn acceleration_ignores_entities_without_velocity() {
        let mut world = World::new();
        let entity = world.spawn();

        world.insert(
            entity,
            Acceleration {
                x: 4.0,
                y: 0.0,
                z: 0.0,
            },
        );

        acceleration_system(&mut world, Duration::from_secs(1));

        assert!(world.is_alive(entity));
        assert!(!world.has::<Velocity>(entity));
        assert!(world.has::<Acceleration>(entity));
    }

    #[test]
    fn acceleration_ignores_entities_without_acceleration() {
        let mut world = World::new();
        let entity = world.spawn();

        let velocity = Velocity {
            x: 5.0,
            y: 2.0,
            z: 3.0,
        };

        world.insert(entity, velocity);

        acceleration_system(&mut world, Duration::from_secs(2));

        assert_eq!(world.get::<Velocity>(entity), Some(&velocity));
    }
}
