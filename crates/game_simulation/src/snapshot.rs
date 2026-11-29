use engine_core::spatial::{Position, Velocity};
use engine_core::time::Tick;

use crate::PlayerId;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerSnapshot {
    pub id: PlayerId,
    pub position: Position,
    pub velocity: Velocity,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorldSnapshot {
    pub tick: Tick,
    pub players: Vec<PlayerSnapshot>,
}
