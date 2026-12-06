use std::sync::Arc;

use glam::{Mat3, Mat4};

use crate::bounds::MeshBounds;
use crate::material::MaterialBinding;
use crate::mesh::Mesh;
use crate::transform::Transform;
use crate::uniform::TransformBinding;

pub(crate) struct RenderObject {
    pub transform: Transform,

    transform_binding: TransformBinding,
    material: Arc<MaterialBinding>,
    mesh: Arc<Mesh>,
    affine: Option<(Mat4, Mat3)>,
}

impl RenderObject {
    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        transform: Transform,
        mesh: Arc<Mesh>,
        material: Arc<MaterialBinding>,
    ) -> Self {
        Self {
            transform,
            transform_binding: TransformBinding::new(device, layout),
            material,
            mesh,
            affine: None,
        }
    }
    pub(crate) fn with_affine_matrix(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        mesh: Arc<Mesh>,
        material: Arc<MaterialBinding>,
        affine: (Mat4, Mat3),
    ) -> Self {
        let mut object = Self::new(device, layout, Transform::default(), mesh, material);
        object.affine = Some(affine);
        object
    }

    pub(crate) fn set_affine_matrix(&mut self, affine: (Mat4, Mat3)) {
        self.affine = Some(affine);
    }

    fn model_matrix(&self) -> Mat4 {
        self.affine
            .map_or_else(|| self.transform.matrix(), |(model, _)| model)
    }

    pub(crate) fn mesh(&self) -> &Mesh {
        self.mesh.as_ref()
    }

    pub(crate) fn world_bounds(&self) -> Option<MeshBounds> {
        self.mesh.bounds().transformed(self.model_matrix())
    }

    pub(crate) fn update_uniform(&self, queue: &wgpu::Queue, view_projection: Mat4) {
        let model = self.model_matrix();

        let mvp = view_projection * model;

        let normal_matrix = Mat4::from_mat3(
            self.affine
                .map_or_else(|| self.transform.normal_matrix(), |(_, normal)| normal),
        );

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
