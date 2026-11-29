use std::time::Duration;

use engine_core::ecs::{Schedule, World};
use engine_core::spatial::{Acceleration, Position, Velocity};
use engine_core::systems::{acceleration_system, movement_system};

struct Name(&'static str);

fn main() {
    let mut world = World::new();

    let mut schedule = Schedule::new();

    schedule.add_system(acceleration_system);
    schedule.add_system(movement_system);

    world.spawn((
        Name("Player"),
        Position::default(),
        Velocity {
            x: 2.0,
            y: 0.0,
            z: 0.0,
        },
        Acceleration {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        },
    ));

    world.spawn((
        Name("NPC"),
        Position {
            x: 10.0,
            y: 0.0,
            z: 0.0,
        },
        Velocity {
            x: -1.0,
            y: 0.0,
            z: 0.0,
        },
    ));

    world.spawn((
        Name("Door"),
        Position {
            x: 15.0,
            y: 0.0,
            z: 0.0,
        },
    ));

    let dt = Duration::from_secs(1);

    for tick in 1..=5 {
        schedule.run(&mut world, dt);

        println!("\n=== Tick {tick} ===");

        for (name, position, velocity) in world.query_mut::<(&Name, &Position, Option<&Velocity>)>()
        {
            println!(
                "{} | Position: {:.2} | Velocity: {:?}",
                name.0,
                position.x,
                velocity.map(|v| v.x),
            );
        }
    }
}
