use std::fmt;

use engine_core::{scene::SceneError, spatial::HierarchyError};

use crate::PlayerId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationError {
    PlayerAlreadyExists(PlayerId),
    UnknownPlayer(PlayerId),
    InvalidMovement,
    Hierarchy(HierarchyError),
    Scene(SceneError),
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

            Self::Scene(error) => write!(f, "Scene operation failed: {error}"),
            Self::Hierarchy(error) => write!(f, "Spatial propagation failed: {error}"),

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

impl std::error::Error for SimulationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Hierarchy(error) => Some(error),
            Self::Scene(error) => Some(error),
            _ => None,
        }
    }
}
