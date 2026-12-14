//! Source data only. Deserialization is not semantic scene validation.
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

use super::identity::{AssetId, StableId};
use crate::spatial::{LocalTransform, TransformError};

pub const SCENE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneDocument {
    pub schema_version: u32,
    pub scene_id: StableId,
    pub name: String,
    pub entities: Vec<EntityDocument>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntityDocument {
    pub id: StableId,
    pub name: String,
    pub parent: Option<StableId>,
    pub transform: TransformDocument,
    pub model: Option<AssetId>,
    pub spawn: Option<SpawnDocument>,
}

/// A marker for later simulation placement, not an instruction to create a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SpawnDocument {
    Player {},
}

/// Local transform in a right-handed, Y-up coordinate system; units are meters.
/// Affine matrices are column-major and retain shear.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransformDocument {
    Trs {
        translation: [f32; 3],
        rotation: [f32; 4],
        scale: [f32; 3],
    },
    Affine {
        columns: [f32; 16],
    },
}

impl TransformDocument {
    pub const IDENTITY: Self = Self::Trs {
        translation: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
    };

    /// Use the same numerical invariants as the existing spatial system.
    pub fn to_local(self) -> Result<LocalTransform, TransformError> {
        match self {
            Self::Trs {
                translation,
                rotation,
                scale,
            } => LocalTransform::from_trs(
                Vec3::from_array(translation),
                Quat::from_array(rotation),
                Vec3::from_array(scale),
            ),
            Self::Affine { columns } => {
                LocalTransform::from_matrix(Mat4::from_cols_array(&columns))
            }
        }
    }

    /// Capture an affine local transform without attempting TRS decomposition.
    pub fn from_local(local: LocalTransform) -> Self {
        Self::Affine {
            columns: local.matrix().to_cols_array(),
        }
    }
}
