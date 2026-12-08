use engine_core::representation::RenderItem;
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

/// Local presentation data from the same world and completed simulation tick.
/// Entity handles are process-local; this is not a network snapshot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerRenderItem {
    pub id: PlayerId,
    pub item: RenderItem,
    pub velocity: Velocity,
}
