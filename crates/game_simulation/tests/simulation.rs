use std::time::Duration;

use engine_core::spatial::{Position, Velocity};

use game_simulation::{GameSimulation, PlayerCommand, PlayerId, PlayerSnapshot, SimulationError};

const DT: Duration = Duration::from_millis(250);
const EPSILON: f32 = 0.0001;
const MOVEMENT_SPEED: f32 = 4.0;

// ============================================================
// Helpers
// ============================================================

fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() <= EPSILON,
        "Expected {expected}, got {actual}"
    );
}

fn spawn(simulation: &mut GameSimulation, id: u64) -> PlayerId {
    let player_id = PlayerId::new(id);

    simulation
        .spawn_player(player_id, Position::default())
        .unwrap();

    player_id
}

fn player_snapshot(simulation: &GameSimulation, id: PlayerId) -> PlayerSnapshot {
    simulation
        .snapshot()
        .unwrap()
        .players
        .into_iter()
        .find(|player| player.id == id)
        .expect("Player missing from snapshot")
}

fn move_player(simulation: &mut GameSimulation, id: PlayerId, x: f32, z: f32) {
    simulation
        .apply_command(id, PlayerCommand::Move { x, z })
        .unwrap();
}

fn stop_player(simulation: &mut GameSimulation, id: PlayerId) {
    simulation.apply_command(id, PlayerCommand::Stop).unwrap();
}

fn advance(simulation: &mut GameSimulation, ticks: usize) {
    for _ in 0..ticks {
        simulation.update(DT).unwrap();
    }
}

// ============================================================
// Player lifecycle
// ============================================================

#[test]
fn simulation_defaults_to_single_player() {
    let simulation = GameSimulation::new();

    assert_eq!(simulation.player_limit(), 1);
    assert_eq!(simulation.player_count(), 0);
    assert_eq!(simulation.tick().value(), 0);
}

#[test]
fn spawn_player_preserves_initial_position() {
    let mut simulation = GameSimulation::new();
    let id = PlayerId::new(42);

    let position = Position {
        x: 10.0,
        y: 2.0,
        z: -5.0,
    };

    simulation.spawn_player(id, position).unwrap();

    let player = player_snapshot(&simulation, id);

    assert_eq!(simulation.player_count(), 1);
    assert_eq!(player.id, id);
    assert_eq!(player.position, position);
    assert_eq!(player.velocity, Velocity::default());
}

#[test]
fn despawn_player_removes_player_from_snapshot() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    simulation.despawn_player(id).unwrap();

    assert_eq!(simulation.player_count(), 0);
    assert!(simulation.snapshot().unwrap().players.is_empty());

    simulation.update(DT).unwrap();

    assert!(simulation.snapshot().unwrap().players.is_empty());
}

#[test]
fn duplicate_player_id_is_rejected() {
    let mut simulation = GameSimulation::with_player_limit(4);

    let id = spawn(&mut simulation, 1);

    let result = simulation.spawn_player(
        id,
        Position {
            x: 100.0,
            y: 0.0,
            z: 100.0,
        },
    );

    assert_eq!(result, Err(SimulationError::PlayerAlreadyExists(id)));

    assert_eq!(simulation.player_count(), 1);

    assert_eq!(
        player_snapshot(&simulation, id).position,
        Position::default()
    );
}

#[test]
fn player_limit_is_enforced() {
    let mut simulation = GameSimulation::with_player_limit(4);

    for id in 1..=4 {
        spawn(&mut simulation, id);
    }

    let result = simulation.spawn_player(PlayerId::new(5), Position::default());

    assert_eq!(result, Err(SimulationError::PlayerLimitReached));

    assert_eq!(simulation.player_count(), 4);
    assert_eq!(simulation.snapshot().unwrap().players.len(), 4);
}

#[test]
fn despawning_player_frees_a_slot() {
    let mut simulation = GameSimulation::with_player_limit(2);

    let first = spawn(&mut simulation, 1);
    let second = spawn(&mut simulation, 2);

    simulation.despawn_player(first).unwrap();

    let third = spawn(&mut simulation, 3);

    assert_eq!(simulation.player_count(), 2);

    let ids: Vec<_> = simulation
        .snapshot()
        .unwrap()
        .players
        .into_iter()
        .map(|player| player.id)
        .collect();

    assert_eq!(ids, vec![second, third]);
}

#[test]
fn despawned_player_can_respawn_with_fresh_state() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 1.0, 0.0);
    advance(&mut simulation, 4);

    simulation.despawn_player(id).unwrap();

    let new_id = spawn(&mut simulation, 1);

    assert_eq!(id, new_id);

    simulation.update(DT).unwrap();

    let player = player_snapshot(&simulation, new_id);

    assert_eq!(player.position, Position::default());
    assert_eq!(player.velocity, Velocity::default());
}

#[test]
fn unknown_player_cannot_be_despawned() {
    let mut simulation = GameSimulation::new();
    let id = PlayerId::new(999);

    assert_eq!(
        simulation.despawn_player(id),
        Err(SimulationError::UnknownPlayer(id))
    );
}

#[test]
#[should_panic]
fn zero_player_limit_is_rejected() {
    GameSimulation::with_player_limit(0);
}

#[test]
#[should_panic]
fn player_limit_above_four_is_rejected() {
    GameSimulation::with_player_limit(5);
}

// ============================================================
// Movement
// ============================================================

#[test]
fn idle_player_remains_stationary() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    advance(&mut simulation, 10);

    let player = player_snapshot(&simulation, id);

    assert_eq!(player.position, Position::default());
    assert_eq!(player.velocity, Velocity::default());
}

#[test]
fn command_does_not_move_player_before_update() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 1.0, 0.0);

    let player = player_snapshot(&simulation, id);

    assert_eq!(player.position, Position::default());
    assert_eq!(player.velocity, Velocity::default());
    assert_eq!(simulation.tick().value(), 0);
}

#[test]
fn movement_uses_delta_time() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 1.0, 0.0);

    simulation.update(Duration::from_millis(500)).unwrap();

    let player = player_snapshot(&simulation, id);

    assert_close(player.position.x, 2.0);
    assert_close(player.position.y, 0.0);
    assert_close(player.position.z, 0.0);

    simulation.update(Duration::from_millis(250)).unwrap();

    let player = player_snapshot(&simulation, id);

    assert_close(player.position.x, 3.0);
    assert_close(player.velocity.x, MOVEMENT_SPEED);
}

#[test]
fn diagonal_movement_is_normalized() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 1.0, 1.0);

    simulation.update(Duration::from_secs(1)).unwrap();

    let player = player_snapshot(&simulation, id);

    let expected = MOVEMENT_SPEED / 2.0_f32.sqrt();

    assert_close(player.velocity.x, expected);
    assert_close(player.velocity.z, expected);

    assert_close(player.velocity.x.hypot(player.velocity.z), MOVEMENT_SPEED);

    assert_close(player.position.x.hypot(player.position.z), MOVEMENT_SPEED);
}

#[test]
fn analog_input_preserves_partial_speed() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 0.5, 0.0);

    simulation.update(Duration::from_secs(1)).unwrap();

    let player = player_snapshot(&simulation, id);

    assert_close(player.velocity.x, 2.0);
    assert_close(player.position.x, 2.0);
}

#[test]
fn analog_diagonal_input_preserves_magnitude() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 0.3, 0.4);

    simulation.update(Duration::from_secs(1)).unwrap();

    let player = player_snapshot(&simulation, id);

    assert_close(player.velocity.x, 1.2);
    assert_close(player.velocity.z, 1.6);

    assert_close(player.velocity.x.hypot(player.velocity.z), 2.0);
}

#[test]
fn movement_intent_persists_between_ticks() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 1.0, 0.0);

    advance(&mut simulation, 4);

    let player = player_snapshot(&simulation, id);

    assert_close(player.position.x, 4.0);
    assert_close(player.velocity.x, MOVEMENT_SPEED);

    advance(&mut simulation, 4);

    let player = player_snapshot(&simulation, id);

    assert_close(player.position.x, 8.0);
    assert_close(player.velocity.x, MOVEMENT_SPEED);
}

#[test]
fn stop_command_stops_further_movement() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 1.0, 0.0);
    advance(&mut simulation, 4);

    let previous = player_snapshot(&simulation, id);

    stop_player(&mut simulation, id);
    advance(&mut simulation, 4);

    let current = player_snapshot(&simulation, id);

    assert_eq!(current.position, previous.position);
    assert_eq!(current.velocity, Velocity::default());
}

#[test]
fn zero_direction_stops_movement() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 1.0, 0.0);
    advance(&mut simulation, 4);

    let previous = player_snapshot(&simulation, id);

    move_player(&mut simulation, id, 0.0, 0.0);
    advance(&mut simulation, 4);

    let current = player_snapshot(&simulation, id);

    assert_eq!(current.position, previous.position);
    assert_eq!(current.velocity, Velocity::default());
}

#[test]
fn new_command_replaces_previous_intent() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 1.0, 0.0);
    move_player(&mut simulation, id, 0.0, -1.0);

    simulation.update(Duration::from_secs(1)).unwrap();

    let player = player_snapshot(&simulation, id);

    assert_close(player.position.x, 0.0);
    assert_close(player.position.z, -4.0);

    assert_close(player.velocity.x, 0.0);
    assert_close(player.velocity.z, -4.0);
}

#[test]
fn horizontal_movement_preserves_height() {
    let mut simulation = GameSimulation::new();
    let id = PlayerId::new(1);

    simulation
        .spawn_player(
            id,
            Position {
                x: 0.0,
                y: 10.0,
                z: 0.0,
            },
        )
        .unwrap();

    move_player(&mut simulation, id, 1.0, 1.0);

    advance(&mut simulation, 4);

    let player = player_snapshot(&simulation, id);

    assert_close(player.position.y, 10.0);
    assert_close(player.velocity.y, 0.0);
}

// ============================================================
// Command validation
// ============================================================

#[test]
fn unknown_player_commands_are_rejected() {
    let mut simulation = GameSimulation::new();
    let unknown = PlayerId::new(999);

    for command in [PlayerCommand::Move { x: 1.0, z: 0.0 }, PlayerCommand::Stop] {
        assert_eq!(
            simulation.apply_command(unknown, command),
            Err(SimulationError::UnknownPlayer(unknown))
        );
    }
}

#[test]
fn excessive_direction_is_clamped() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 100.0, 0.0);

    simulation.update(Duration::from_secs(1)).unwrap();

    let player = player_snapshot(&simulation, id);

    assert_close(player.velocity.x, MOVEMENT_SPEED);
    assert_close(player.position.x, MOVEMENT_SPEED);
}

#[test]
fn excessive_negative_direction_is_clamped() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, -100.0, 0.0);

    simulation.update(Duration::from_secs(1)).unwrap();

    let player = player_snapshot(&simulation, id);

    assert_close(player.velocity.x, -MOVEMENT_SPEED);
    assert_close(player.position.x, -MOVEMENT_SPEED);
}

#[test]
fn excessive_diagonal_direction_is_normalized() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 100.0, -100.0);

    simulation.update(Duration::from_secs(1)).unwrap();

    let player = player_snapshot(&simulation, id);

    let expected = MOVEMENT_SPEED / 2.0_f32.sqrt();

    assert_close(player.velocity.x, expected);
    assert_close(player.velocity.z, -expected);

    assert_close(player.velocity.x.hypot(player.velocity.z), MOVEMENT_SPEED);
}

#[test]
fn non_finite_movement_values_are_rejected() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    let invalid_values = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];

    for value in invalid_values {
        for (x, z) in [(value, 0.0), (0.0, value)] {
            let result = simulation.apply_command(id, PlayerCommand::Move { x, z });

            assert_eq!(result, Err(SimulationError::InvalidMovement));
        }
    }

    simulation.update(DT).unwrap();

    let player = player_snapshot(&simulation, id);

    assert_eq!(player.position, Position::default());
    assert_eq!(player.velocity, Velocity::default());
}

#[test]
fn invalid_command_preserves_previous_valid_intent() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 1.0, 0.0);

    simulation.update(DT).unwrap();

    assert_eq!(
        simulation.apply_command(
            id,
            PlayerCommand::Move {
                x: f32::NAN,
                z: 1.0,
            },
        ),
        Err(SimulationError::InvalidMovement)
    );

    simulation.update(DT).unwrap();

    let player = player_snapshot(&simulation, id);

    assert_close(player.position.x, 2.0);
    assert_close(player.position.z, 0.0);

    assert_close(player.velocity.x, MOVEMENT_SPEED);
    assert_close(player.velocity.z, 0.0);
}

// ============================================================
// Multiplayer independence
// ============================================================

#[test]
fn players_have_independent_movement() {
    let mut simulation = GameSimulation::with_player_limit(4);

    let first = spawn(&mut simulation, 1);
    let second = spawn(&mut simulation, 2);
    let third = spawn(&mut simulation, 3);
    let fourth = spawn(&mut simulation, 4);

    move_player(&mut simulation, first, 1.0, 0.0);
    move_player(&mut simulation, second, -1.0, 0.0);
    move_player(&mut simulation, third, 0.0, -1.0);

    advance(&mut simulation, 4);

    let first = player_snapshot(&simulation, first);
    let second = player_snapshot(&simulation, second);
    let third = player_snapshot(&simulation, third);
    let fourth = player_snapshot(&simulation, fourth);

    assert_close(first.position.x, 4.0);
    assert_close(first.position.z, 0.0);

    assert_close(second.position.x, -4.0);
    assert_close(second.position.z, 0.0);

    assert_close(third.position.x, 0.0);
    assert_close(third.position.z, -4.0);

    assert_eq!(fourth.position, Position::default());
    assert_eq!(fourth.velocity, Velocity::default());
}

#[test]
fn stopping_one_player_does_not_stop_others() {
    let mut simulation = GameSimulation::with_player_limit(2);

    let first = spawn(&mut simulation, 1);
    let second = spawn(&mut simulation, 2);

    move_player(&mut simulation, first, 1.0, 0.0);
    move_player(&mut simulation, second, 0.0, 1.0);

    advance(&mut simulation, 4);

    stop_player(&mut simulation, first);

    advance(&mut simulation, 4);

    let first = player_snapshot(&simulation, first);
    let second = player_snapshot(&simulation, second);

    assert_close(first.position.x, 4.0);
    assert_eq!(first.velocity, Velocity::default());

    assert_close(second.position.z, 8.0);
    assert_close(second.velocity.z, MOVEMENT_SPEED);

    assert_eq!(simulation.tick().value(), 8);
}

#[test]
fn despawning_one_player_does_not_affect_others() {
    let mut simulation = GameSimulation::with_player_limit(2);

    let first = spawn(&mut simulation, 1);
    let second = spawn(&mut simulation, 2);

    move_player(&mut simulation, first, 1.0, 0.0);
    move_player(&mut simulation, second, 0.0, 1.0);

    advance(&mut simulation, 4);

    simulation.despawn_player(first).unwrap();

    advance(&mut simulation, 4);

    assert_eq!(simulation.player_count(), 1);

    let second = player_snapshot(&simulation, second);

    assert_close(second.position.z, 8.0);
    assert_close(second.velocity.z, MOVEMENT_SPEED);
}

#[test]
fn invalid_command_does_not_affect_other_players() {
    let mut simulation = GameSimulation::with_player_limit(2);

    let first = spawn(&mut simulation, 1);
    let second = spawn(&mut simulation, 2);

    move_player(&mut simulation, first, 1.0, 0.0);
    move_player(&mut simulation, second, 0.0, 1.0);

    assert_eq!(
        simulation.apply_command(
            first,
            PlayerCommand::Move {
                x: f32::INFINITY,
                z: 0.0,
            },
        ),
        Err(SimulationError::InvalidMovement)
    );

    advance(&mut simulation, 4);

    let first = player_snapshot(&simulation, first);
    let second = player_snapshot(&simulation, second);

    assert_close(first.position.x, 4.0);
    assert_close(second.position.z, 4.0);
}

// ============================================================
// Snapshots and ticks
// ============================================================

#[test]
fn snapshot_contains_every_registered_player() {
    let mut simulation = GameSimulation::with_player_limit(4);

    for id in 1..=4 {
        spawn(&mut simulation, id);
    }

    let snapshot = simulation.snapshot().unwrap();

    assert_eq!(snapshot.players.len(), 4);
    assert_eq!(snapshot.players.len(), simulation.player_count());
    assert_eq!(snapshot.tick, simulation.tick());
}

#[test]
fn snapshots_are_sorted_by_player_id() {
    let mut simulation = GameSimulation::with_player_limit(4);

    for id in [42, 7, 100, 2] {
        spawn(&mut simulation, id);
    }

    let ids: Vec<_> = simulation
        .snapshot()
        .unwrap()
        .players
        .into_iter()
        .map(|player| player.id.id())
        .collect();

    assert_eq!(ids, vec![2, 7, 42, 100]);
}

#[test]
fn snapshot_is_independent_from_future_updates() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    let previous = simulation.snapshot().unwrap();

    move_player(&mut simulation, id, 1.0, 0.0);

    advance(&mut simulation, 4);

    let current = simulation.snapshot().unwrap();

    assert_eq!(previous.tick.value(), 0);
    assert_eq!(current.tick.value(), 4);

    assert_eq!(previous.players[0].position, Position::default());

    assert_eq!(previous.players[0].velocity, Velocity::default());

    assert_close(current.players[0].position.x, 4.0);
    assert_close(current.players[0].velocity.x, 4.0);
}

#[test]
fn snapshot_does_not_advance_simulation() {
    let mut simulation = GameSimulation::new();

    spawn(&mut simulation, 1);
    advance(&mut simulation, 4);

    let first = simulation.snapshot().unwrap();
    let second = simulation.snapshot().unwrap();

    assert_eq!(first, second);
    assert_eq!(simulation.tick().value(), 4);
}

#[test]
fn ticks_advance_without_players() {
    let mut simulation = GameSimulation::new();

    advance(&mut simulation, 10);

    assert_eq!(simulation.tick().value(), 10);
    assert!(simulation.snapshot().unwrap().players.is_empty());
}

#[test]
fn commands_do_not_advance_ticks() {
    let mut simulation = GameSimulation::new();
    let id = spawn(&mut simulation, 1);

    move_player(&mut simulation, id, 1.0, 0.0);
    move_player(&mut simulation, id, 0.0, 1.0);
    stop_player(&mut simulation, id);

    assert_eq!(simulation.tick().value(), 0);

    simulation.update(DT).unwrap();

    assert_eq!(simulation.tick().value(), 1);
}

#[test]
fn tick_counts_updates_instead_of_elapsed_seconds() {
    let mut simulation = GameSimulation::new();

    simulation.update(Duration::from_millis(10)).unwrap();
    simulation.update(Duration::from_millis(100)).unwrap();
    simulation.update(Duration::from_secs(2)).unwrap();

    assert_eq!(simulation.tick().value(), 3);
}

#[test]
fn simulation_preserves_custom_config() {
    use game_simulation::SimulationConfig;
    use std::num::NonZeroU32;

    let config = SimulationConfig::new(4, NonZeroU32::new(30).unwrap());

    let simulation = GameSimulation::with_config(config);

    assert_eq!(simulation.config(), &config);
    assert_eq!(simulation.player_limit(), 4);
}

#[test]
fn movement_is_consistent_across_tick_rates() {
    use game_simulation::SimulationConfig;
    use std::num::NonZeroU32;

    for frequency in [30, 60, 120] {
        let config = SimulationConfig::new(1, NonZeroU32::new(frequency).unwrap());

        let mut simulation = GameSimulation::with_config(config);

        let id = spawn(&mut simulation, 1);

        move_player(&mut simulation, id, 1.0, 0.0);

        for _ in 0..frequency {
            simulation.update(config.fixed_delta_time()).unwrap();
        }

        let player = player_snapshot(&simulation, id);

        assert_close(player.position.x, 4.0);

        assert_eq!(simulation.tick().value(), u64::from(frequency));
    }
}

#[test]
fn player_presentation_extraction_matches_completed_tick_and_is_sorted() {
    let mut simulation = GameSimulation::with_player_limit(2);
    let second = spawn(&mut simulation, 20);
    let first = spawn(&mut simulation, 10);
    simulation.load_demo_scene().unwrap();
    move_player(&mut simulation, first, 1.0, -1.0);
    advance(&mut simulation, 1);
    let before = simulation.snapshot().unwrap();
    let items = simulation.player_render_items().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].id, first);
    assert_eq!(items[1].id, second);
    let general = simulation.render_items();
    assert!(general.len() > items.len());
    for (item, snapshot) in items.iter().zip(&before.players) {
        assert_eq!(item.id, snapshot.id);
        assert_eq!(item.velocity, snapshot.velocity);
        assert_eq!(item.item.asset, game_simulation::PLAYER_MODEL);
        let position = item.item.transform.translation();
        assert_eq!(
            (position.x, position.y, position.z),
            (
                snapshot.position.x,
                snapshot.position.y,
                snapshot.position.z
            )
        );
        assert!(general.contains(&item.item));
    }
    assert_close(
        items[0].velocity.x.hypot(items[0].velocity.z),
        MOVEMENT_SPEED,
    );
    assert_eq!(items[1].velocity, Velocity::default());
    assert_eq!(simulation.snapshot().unwrap(), before);
}

#[test]
fn player_presentation_extraction_drops_stale_entity_on_respawn() {
    let mut simulation = GameSimulation::with_player_limit(2);
    let id = spawn(&mut simulation, 7);
    let other = spawn(&mut simulation, 8);
    let initial = simulation.player_render_items().unwrap();
    move_player(&mut simulation, id, 1.0, 0.0);
    advance(&mut simulation, 1);
    simulation.despawn_player(id).unwrap();
    let remaining = simulation.player_render_items().unwrap();
    assert_eq!(remaining, vec![initial[1]]);
    assert_eq!(remaining[0].id, other);
    spawn(&mut simulation, id.id());
    let respawned = simulation.player_render_items().unwrap();
    assert_ne!(respawned[0].item.entity, initial[0].item.entity);
    assert_eq!(respawned[0].velocity, Velocity::default());
    assert_eq!(respawned[1], initial[1]);
}
