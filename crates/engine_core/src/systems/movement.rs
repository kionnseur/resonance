use std::time::Duration;

use crate::ecs::World;
use crate::spatial::{Position, Velocity};

pub fn movement_system(world: &mut World, dt: Duration) {
    let dt = dt.as_secs_f32();

    for (position, velocity) in world.query_mut::<(&mut Position, &Velocity)>() {
        position.x += velocity.x * dt;
        position.y += velocity.y * dt;
        position.z += velocity.z * dt;
    }
}
/// Integrate velocity in parent space, preserving the affine linear part.
/// Validate all candidate transforms before publishing any translation.
pub fn local_movement_system(
    world: &mut World,
    dt: Duration,
) -> Result<(), crate::spatial::TransformError> {
    use crate::spatial::LocalTransform;
    use glam::Vec3;

    let dt = dt.as_secs_f32();
    let mut updates = Vec::new();
    for (entity, local, velocity) in world
        .query::<(crate::ecs::Entity, &LocalTransform, &Velocity)>()
        .iter()
    {
        let mut next = *local;
        let delta = Vec3::new(velocity.x, velocity.y, velocity.z) * dt;
        if delta != Vec3::ZERO {
            next.set_translation(local.translation() + delta)?;
            updates.push((entity, next));
        }
    }
    for (entity, next) in updates {
        *world
            .get::<&mut LocalTransform>(entity)
            .expect("collected local transform") = next;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_ignores_entities_without_velocity() {
        let mut world = World::new();

        let position = Position {
            x: 5.0,
            y: 2.0,
            z: 3.0,
        };
        let entity = world.spawn((position,));

        movement_system(&mut world, Duration::from_secs(1));

        assert_eq!(*world.get::<&Position>(entity).unwrap(), position);
    }

    #[test]
    fn movement_ignores_entities_without_position() {
        let mut world = World::new();
        let entity = world.spawn((Velocity {
            x: 4.0,
            y: 0.0,
            z: 0.0,
        },));

        movement_system(&mut world, Duration::from_secs(1));

        assert!(world.contains(entity));
        assert!(!world.satisfies::<&Position>(entity));
        assert!(world.satisfies::<&Velocity>(entity));
    }

    #[test]
    fn zero_velocity_preserves_position() {
        let mut world = World::new();
        let position = Position {
            x: 5.0,
            y: 2.0,
            z: 3.0,
        };
        let entity = world.spawn((position, Velocity::default()));

        movement_system(&mut world, Duration::from_secs(1));

        assert_eq!(*world.get::<&Position>(entity).unwrap(), position);
    }

    #[test]
    fn zero_delta_preserves_position() {
        let mut world = World::new();

        let position = Position {
            x: 5.0,
            y: 2.0,
            z: 3.0,
        };
        let velocity = Velocity {
            x: 4.0,
            y: 2.0,
            z: 1.0,
        };
        let entity = world.spawn((position, velocity));
        movement_system(&mut world, Duration::ZERO);

        assert_eq!(*world.get::<&Position>(entity).unwrap(), position);
    }

    #[test]
    fn movement_accumulates_over_ticks() {
        let mut world = World::new();
        let entity = world.spawn((
            Position::default(),
            Velocity {
                x: 4.0,
                y: 0.0,
                z: 0.0,
            },
        ));

        for _ in 0..4 {
            movement_system(&mut world, Duration::from_millis(250));
        }

        assert_eq!(
            *world.get::<&Position>(entity).unwrap(),
            Position {
                x: 4.0,
                y: 0.0,
                z: 0.0,
            }
        );
    }
}
