use std::sync::Arc;

use glam::{Mat3, Mat4};

use crate::bounds::MeshBounds;
use crate::lod::{LodChain, LodState};
use crate::material::MaterialBinding;
use crate::mesh::Mesh;
use crate::transform::Transform;
use crate::uniform::TransformBinding;

pub(crate) struct RenderObject {
    transform: Transform,

    transform_binding: TransformBinding,
    material: Arc<MaterialBinding>,
    lod: Arc<LodChain>,
    lod_state: LodState,
    affine: Option<(Mat4, Mat3)>,
    world_bounds: Option<MeshBounds>,
}

impl RenderObject {
    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        transform: Transform,
        mesh: Arc<Mesh>,
        material: Arc<MaterialBinding>,
    ) -> Self {
        let lod = Arc::new(LodChain::single(mesh));
        let world_bounds = lod.bounds().transformed(transform.matrix());
        Self {
            transform,
            transform_binding: TransformBinding::new(device, layout),
            material,
            lod,
            lod_state: LodState::default(),
            affine: None,
            world_bounds,
        }
    }
    pub(crate) fn with_affine_matrix(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        lod: Arc<LodChain>,
        material: Arc<MaterialBinding>,
        affine: (Mat4, Mat3),
    ) -> Self {
        let world_bounds = lod.bounds().transformed(affine.0);
        Self {
            transform: Transform::default(),
            transform_binding: TransformBinding::new(device, layout),
            material,
            lod,
            lod_state: LodState::default(),
            affine: Some(affine),
            world_bounds,
        }
    }

    /// Update cached bounds only when the effective model matrix changes.
    /// Return whether the world matrix changed, even if the bounds are equal.
    pub(crate) fn set_affine_matrix(&mut self, affine: (Mat4, Mat3)) -> bool {
        let changed = self.model_matrix() != affine.0;
        if changed {
            self.world_bounds = self.lod.bounds().transformed(affine.0);
        }
        self.affine = Some(affine);
        changed
    }

    fn model_matrix(&self) -> Mat4 {
        self.affine
            .map_or_else(|| self.transform.matrix(), |(model, _)| model)
    }

    /// Advance this object's LOD history without modifying its geometry or bounds.
    pub(crate) fn evaluate_lod(&mut self, view_projection: Mat4, width: u32, height: u32) -> usize {
        let size = self.lod_size(view_projection, width, height);
        self.lod.select(&mut self.lod_state, size)
    }

    pub(crate) fn has_lod_alternatives(&self) -> bool {
        self.lod.has_alternatives()
    }

    pub(crate) fn current_lod(&self) -> Option<usize> {
        self.lod_state.current()
    }

    /// Predict the next selection without changing persistent history.
    pub(crate) fn preview_lod(&self, view_projection: Mat4, width: u32, height: u32) -> usize {
        let mut state = self.lod_state;
        self.lod
            .select(&mut state, self.lod_size(view_projection, width, height))
    }

    /// Resolve shadow geometry from light-space texels, not camera history.
    pub(crate) fn shadow_lod(&self, view_projection: Mat4, resolution: u32) -> usize {
        self.lod
            .select_shadow(self.lod_size(view_projection, resolution, resolution))
    }

    fn lod_size(&self, view_projection: Mat4, width: u32, height: u32) -> Option<f64> {
        if self.lod.has_alternatives() {
            self.world_bounds.and_then(|bounds| {
                crate::screen_size::projected_size(bounds.aabb, view_projection, width, height)
            })
        } else {
            Some(0.0)
        }
    }

    /// Reference geometry for diagnostics and existing single-level users.
    pub(crate) fn mesh(&self) -> &Mesh {
        self.lod.mesh(0).as_ref()
    }

    pub(crate) fn selected(&self, level: usize) -> SelectedRenderObject<'_> {
        SelectedRenderObject {
            object: self,
            level,
        }
    }

    pub(crate) fn world_bounds(&self) -> Option<MeshBounds> {
        self.world_bounds
    }

    /// Return the effective model and normal matrices without decomposing affine data.
    pub(crate) fn render_matrices(&self) -> (Mat4, Mat4) {
        let (model, normal) = self
            .affine
            .unwrap_or_else(|| (self.transform.matrix(), self.transform.normal_matrix()));
        (model, Mat4::from_mat3(normal))
    }

    pub(crate) fn update_uniform(&self, queue: &wgpu::Queue, view_projection: Mat4) {
        let (model, normal_matrix) = self.render_matrices();
        let mvp = view_projection * model;

        self.transform_binding
            .update(queue, mvp, normal_matrix, model);
    }

    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        self.transform_binding.bind_group()
    }

    pub(crate) fn material_bind_group(&self) -> &wgpu::BindGroup {
        self.material.bind_group()
    }
}

/// Immutable, frame-local geometry selection. No resource ownership is added.
#[derive(Clone, Copy)]
pub(crate) struct SelectedRenderObject<'a> {
    pub(crate) object: &'a RenderObject,
    level: usize,
}

impl SelectedRenderObject<'_> {
    pub(crate) fn mesh(&self) -> &Mesh {
        self.object.lod.mesh(self.level).as_ref()
    }

    /// Resource identities are valid only while these borrows are alive.
    pub(crate) fn resource_identity(&self) -> (usize, usize) {
        (
            std::ptr::from_ref(self.mesh()) as usize,
            Arc::as_ptr(&self.object.material) as usize,
        )
    }
}
