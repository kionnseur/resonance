#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct MovementIntent {
    pub x: f32,
    pub z: f32,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovementSpeed(pub f32);

impl Default for MovementSpeed {
    fn default() -> Self {
        Self(4.0)
    }
}
