use engine_core::spatial::Position;

use game_simulation::{
    DEFAULT_TICKS_PER_SECOND, GameSimulation, PlayerCommand, PlayerId, SimulationConfig,
    SimulationError, WorldSnapshot,
};

fn main() -> Result<(), SimulationError> {
    println!("[Server] Starting simulation");

    let config = SimulationConfig::new(4, DEFAULT_TICKS_PER_SECOND);

    let mut simulation = GameSimulation::with_config(config);

    let dt = config.fixed_delta_time();

    let ticks_per_second = u64::from(config.ticks_per_second().get());
    let player_1 = PlayerId::new(1);
    let player_2 = PlayerId::new(2);
    let player_3 = PlayerId::new(3);
    let player_4 = PlayerId::new(4);

    // Create players.

    simulation.spawn_player(
        player_1,
        Position {
            x: -4.0,
            y: 0.0,
            z: -4.0,
        },
    )?;

    simulation.spawn_player(
        player_2,
        Position {
            x: 4.0,
            y: 0.0,
            z: -4.0,
        },
    )?;

    simulation.spawn_player(
        player_3,
        Position {
            x: 4.0,
            y: 0.0,
            z: 4.0,
        },
    )?;

    simulation.spawn_player(
        player_4,
        Position {
            x: -4.0,
            y: 0.0,
            z: 4.0,
        },
    )?;

    println!(
        "[Server] Players: {}/{}",
        simulation.player_count(),
        simulation.player_limit(),
    );

    print_snapshot(&simulation.snapshot()?);

    // Initial movement commands.

    simulation.apply_command(player_1, PlayerCommand::Move { x: 1.0, z: 0.0 })?;

    simulation.apply_command(player_2, PlayerCommand::Move { x: 0.0, z: 1.0 })?;

    simulation.apply_command(player_3, PlayerCommand::Move { x: -1.0, z: 0.0 })?;

    simulation.apply_command(player_4, PlayerCommand::Move { x: 1.0, z: -1.0 })?;

    // Simulate three seconds.

    for _ in 0..ticks_per_second * 3 {
        let tick = simulation.tick().value();

        if tick == ticks_per_second {
            println!("[Server] Player 1 stops");

            simulation.apply_command(player_1, PlayerCommand::Stop)?;
        } else if tick == ticks_per_second * 2 {
            println!("[Server] Player 3 changes direction");

            simulation.apply_command(player_3, PlayerCommand::Move { x: 0.0, z: -1.0 })?;
        }

        simulation.update(dt)?;

        if simulation.tick().value().is_multiple_of(ticks_per_second) {
            print_snapshot(&simulation.snapshot()?);
        }
    }

    println!("[Server] Shutdown");

    Ok(())
}

fn print_snapshot(snapshot: &WorldSnapshot) {
    println!("\n[Snapshot] Tick {}", snapshot.tick.value(),);

    for player in &snapshot.players {
        println!(
            "Player {} | \
             Position: ({:>6.2}, {:>6.2}, {:>6.2}) | \
             Velocity: ({:>6.2}, {:>6.2}, {:>6.2})",
            player.id.id(),
            player.position.x,
            player.position.y,
            player.position.z,
            player.velocity.x,
            player.velocity.y,
            player.velocity.z,
        );
    }

    println!();
}
