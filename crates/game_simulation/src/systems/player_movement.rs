use std::time::Duration;

use engine_core::ecs::World;
use engine_core::spatial::Velocity;

use crate::components::{MovementIntent, MovementSpeed};

pub fn player_movement_system(world: &mut World, _dt: Duration) {
    for (intent, speed, velocity) in
        world.query_mut::<(&MovementIntent, &MovementSpeed, &mut Velocity)>()
    {
        velocity.x = intent.x * speed.0;
        velocity.z = intent.z * speed.0;
    }
}
