//! CPU-only descriptions of visible entities. No renderer handles are stored here.
use crate::ecs::{Entity, World};
use crate::spatial::GlobalTransform;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelAssetId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelAppearance(pub ModelAssetId);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderItem {
    pub entity: Entity,
    pub asset: ModelAssetId,
    pub transform: GlobalTransform,
}

/// Extract after successful transform propagation, from a single ECS world.
pub fn extract_render_items(world: &World) -> Vec<RenderItem> {
    world
        .query::<(Entity, &ModelAppearance, &GlobalTransform)>()
        .iter()
        .map(|(entity, appearance, transform)| RenderItem {
            entity,
            asset: appearance.0,
            transform: *transform,
        })
        .collect()
}
