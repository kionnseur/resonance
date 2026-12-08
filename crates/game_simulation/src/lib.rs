mod command;
mod components;
mod config;
mod demo;
mod error;
mod player;
mod simulation;
mod snapshot;
mod systems;

pub use command::PlayerCommand;

pub use config::{DEFAULT_TICKS_PER_SECOND, MAX_PLAYERS, MIN_PLAYERS, SimulationConfig};

pub use error::SimulationError;
pub use player::{Player, PlayerId};
pub use simulation::GameSimulation;
pub use snapshot::{PlayerRenderItem, PlayerSnapshot, WorldSnapshot};

/// Logical asset key shared by simulation and client.
pub const PLAYER_MODEL: engine_core::representation::ModelAssetId =
    engine_core::representation::ModelAssetId(1);

/// Logical asset used by the dynamic demonstration scene.
pub const DEMO_MODEL: engine_core::representation::ModelAssetId =
    engine_core::representation::ModelAssetId(2);

/// Logical asset used exclusively by the optional performance scene.
pub const PERFORMANCE_MODEL: engine_core::representation::ModelAssetId =
    engine_core::representation::ModelAssetId(3);
