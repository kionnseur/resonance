#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerCommand {
    Move { x: f32, z: f32 },

    Stop,
}
