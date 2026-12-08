//! CPU data retained from a glTF scene, independent of GPU skinning.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};

use super::{AnimationClip, Skeleton, Skin};

/// Four palette slots and four normalized weights, aligned with the final mesh.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct SkinVertex {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

/// Shared per-primitive data; positions are retained for construction of animated joint bounds.
#[derive(Debug)]
pub struct SkinGeometry {
    pub(crate) vertices: Vec<SkinVertex>,
    pub(crate) positions: Vec<[f32; 3]>,
    pub(crate) max_joint_slot: u16,
}

impl SkinGeometry {
    pub fn vertices(&self) -> &[SkinVertex] {
        &self.vertices
    }

    pub fn positions(&self) -> &[[f32; 3]] {
        &self.positions
    }
}

#[derive(Debug)]
pub struct ImportedSkin {
    pub source_index: usize,
    pub skin: Arc<Skin>,
}

#[derive(Debug)]
pub struct PrimitiveSkin {
    /// Index into ImportedAnimation::skins(), not the glTF document.
    pub skin: usize,
    pub geometry: Arc<SkinGeometry>,
}

#[derive(Debug)]
pub struct ImportedPrimitive {
    pub node: usize,
    pub source_mesh: usize,
    pub source_primitive: usize,
    pub skinning: Option<PrimitiveSkin>,
}

/// One entry per model primitive, in the same order as the renderer's model.
/// Influence streams are shared even when a mesh is used with different skins.
#[derive(Debug)]
pub struct ImportedAnimation {
    pub(crate) skeleton: Arc<Skeleton>,
    pub(crate) skins: Vec<ImportedSkin>,
    pub(crate) clips: Vec<Arc<AnimationClip>>,
    pub(crate) primitives: Vec<ImportedPrimitive>,
}

impl ImportedAnimation {
    pub fn skeleton(&self) -> &Arc<Skeleton> {
        &self.skeleton
    }

    pub fn skins(&self) -> &[ImportedSkin] {
        &self.skins
    }

    pub fn clips(&self) -> &[Arc<AnimationClip>] {
        &self.clips
    }

    pub fn primitives(&self) -> &[ImportedPrimitive] {
        &self.primitives
    }

    pub fn has_skinning(&self) -> bool {
        self.primitives
            .iter()
            .any(|primitive| primitive.skinning.is_some())
    }
}
