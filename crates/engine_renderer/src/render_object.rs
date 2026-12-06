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
    local: Option<(Mat4, Mat3)>,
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
            local: None,
        }
    }
    pub(crate) fn with_local_matrix(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        transform: Transform,
        mesh: Arc<Mesh>,
        material: Arc<MaterialBinding>,
        local: (Mat4, Mat3),
    ) -> Self {
        let mut object = Self::new(device, layout, transform, mesh, material);
        object.local = Some(local);
        object
    }

    fn model_matrix(&self) -> Mat4 {
        let root = self.transform.matrix();
        self.local.map_or(root, |(local, _)| root * local)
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

        let root_normal = self.transform.normal_matrix();
        let normal_matrix = Mat4::from_mat3(
            self.local
                .map_or(root_normal, |(_, normal)| root_normal * normal),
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
