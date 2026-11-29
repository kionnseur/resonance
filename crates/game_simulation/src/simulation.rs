use std::collections::HashMap;
use std::time::Duration;

use engine_core::ecs::{Entity, Schedule, World};

use engine_core::spatial::{Position, Velocity};

use engine_core::systems::movement_system;
use engine_core::time::Tick;

use crate::SimulationConfig;
use crate::components::{MovementIntent, MovementSpeed};
use crate::systems::player_movement_system;

use crate::{Player, PlayerCommand, PlayerId, PlayerSnapshot, SimulationError, WorldSnapshot};

pub struct GameSimulation {
    tick: Tick,
    world: World,
    schedule: Schedule,

    players: HashMap<PlayerId, Entity>,
    config: SimulationConfig,
}

impl GameSimulation {
    pub fn new() -> Self {
        Self::with_config(SimulationConfig::default())
    }

    pub fn with_player_limit(player_limit: usize) -> Self {
        let config =
            SimulationConfig::new(player_limit, SimulationConfig::default().ticks_per_second());

        Self::with_config(config)
    }

    pub fn with_config(config: SimulationConfig) -> Self {
        let mut schedule = Schedule::new();

        schedule.add_system(player_movement_system);
        schedule.add_system(movement_system);

        Self {
            tick: Tick::default(),
            world: World::new(),
            schedule,
            players: HashMap::new(),
            config,
        }
    }
    pub fn config(&self) -> &SimulationConfig {
        &self.config
    }
    pub fn player_limit(&self) -> usize {
        self.config.player_limit()
    }
    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    pub fn spawn_player(
        &mut self,
        id: PlayerId,
        position: Position,
    ) -> Result<(), SimulationError> {
        if self.players.contains_key(&id) {
            return Err(SimulationError::PlayerAlreadyExists(id));
        }

        if self.players.len() >= self.config.player_limit() {
            return Err(SimulationError::PlayerLimitReached);
        }

        let entity = self.world.spawn((
            Player { id },
            position,
            Velocity::default(),
            MovementIntent::default(),
            MovementSpeed::default(),
        ));

        self.players.insert(id, entity);

        Ok(())
    }

    pub fn despawn_player(&mut self, id: PlayerId) -> Result<(), SimulationError> {
        let entity = self
            .players
            .get(&id)
            .copied()
            .ok_or(SimulationError::UnknownPlayer(id))?;

        self.world
            .despawn(entity)
            .map_err(|_| SimulationError::UnknownPlayer(id))?;

        self.players.remove(&id);

        Ok(())
    }

    pub fn apply_command(
        &mut self,
        player_id: PlayerId,
        command: PlayerCommand,
    ) -> Result<(), SimulationError> {
        let entity = self
            .players
            .get(&player_id)
            .copied()
            .ok_or(SimulationError::UnknownPlayer(player_id))?;

        let intent = match command {
            PlayerCommand::Move { x, z } => {
                if !x.is_finite() || !z.is_finite() {
                    return Err(SimulationError::InvalidMovement);
                }

                let x = x.clamp(-1.0, 1.0);
                let z = z.clamp(-1.0, 1.0);

                let length = x.hypot(z).max(1.0);

                MovementIntent {
                    x: x / length,
                    z: z / length,
                }
            }

            PlayerCommand::Stop => MovementIntent::default(),
        };

        let mut component = self
            .world
            .get::<&mut MovementIntent>(entity)
            .map_err(|_| SimulationError::MissingPlayerComponents(player_id))?;

        *component = intent;

        Ok(())
    }
    pub fn snapshot(&self) -> Result<WorldSnapshot, SimulationError> {
        let mut players = Vec::with_capacity(self.players.len());

        for (&id, &entity) in &self.players {
            let position = *self
                .world
                .get::<&Position>(entity)
                .map_err(|_| SimulationError::MissingPlayerComponents(id))?;

            let velocity = *self
                .world
                .get::<&Velocity>(entity)
                .map_err(|_| SimulationError::MissingPlayerComponents(id))?;

            players.push(PlayerSnapshot {
                id,
                position,
                velocity,
            });
        }

        players.sort_unstable_by_key(|player| player.id);

        Ok(WorldSnapshot {
            tick: self.tick,
            players,
        })
    }

    pub fn update(&mut self, dt: Duration) {
        self.schedule.run(&mut self.world, dt);
        self.tick.advance();
    }
}

impl Default for GameSimulation {
    fn default() -> Self {
        Self::new()
    }
}
