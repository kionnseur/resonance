use std::fmt;

use crate::PlayerId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationError {
    PlayerAlreadyExists(PlayerId),
    UnknownPlayer(PlayerId),
    InvalidMovement,
    PlayerLimitReached,
    MissingPlayerComponents(PlayerId),
}

impl fmt::Display for SimulationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlayerAlreadyExists(id) => {
                write!(f, "Player {} already exists", id.id())
            }

            Self::UnknownPlayer(id) => {
                write!(f, "Unknown player {}", id.id())
            }

            Self::InvalidMovement => {
                write!(f, "Invalid movement command")
            }

            Self::PlayerLimitReached => {
                write!(f, "Player limit reached")
            }

            Self::MissingPlayerComponents(id) => {
                write!(f, "Missing components for player {}", id.id())
            }
        }
    }
}

impl std::error::Error for SimulationError {}
