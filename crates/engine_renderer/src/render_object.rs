use std::sync::Arc;

use glam::{Mat3, Mat4};

use crate::bounds::MeshBounds;
use crate::material::MaterialBinding;
use crate::mesh::Mesh;
use crate::transform::Transform;
use crate::uniform::TransformBinding;

pub(crate) struct RenderObject {
    transform: Transform,

    transform_binding: TransformBinding,
    material: Arc<MaterialBinding>,
    mesh: Arc<Mesh>,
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
        let world_bounds = mesh.bounds().transformed(transform.matrix());
        Self {
            transform,
            transform_binding: TransformBinding::new(device, layout),
            material,
            mesh,
            affine: None,
            world_bounds,
        }
    }
    pub(crate) fn with_affine_matrix(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        mesh: Arc<Mesh>,
        material: Arc<MaterialBinding>,
        affine: (Mat4, Mat3),
    ) -> Self {
        let world_bounds = mesh.bounds().transformed(affine.0);
        Self {
            transform: Transform::default(),
            transform_binding: TransformBinding::new(device, layout),
            material,
            mesh,
            affine: Some(affine),
            world_bounds,
        }
    }

    /// Update cached bounds only when the effective model matrix changes.
    /// Return whether the world matrix changed, even if the bounds are equal.
    pub(crate) fn set_affine_matrix(&mut self, affine: (Mat4, Mat3)) -> bool {
        let changed = self.model_matrix() != affine.0;
        if changed {
            self.world_bounds = self.mesh.bounds().transformed(affine.0);
        }
        self.affine = Some(affine);
        changed
    }

    fn model_matrix(&self) -> Mat4 {
        self.affine
            .map_or_else(|| self.transform.matrix(), |(model, _)| model)
    }

    pub(crate) fn mesh(&self) -> &Mesh {
        self.mesh.as_ref()
    }

    /// Temporary identities of the shared mesh and material allocations.
    pub(crate) fn resource_identity(&self) -> (usize, usize) {
        (
            Arc::as_ptr(&self.mesh) as usize,
            Arc::as_ptr(&self.material) as usize,
        )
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
