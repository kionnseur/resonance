use std::sync::Arc;

use glam::Mat4;

use crate::material::MaterialBinding;
use crate::transform::Transform;
use crate::uniform::TransformBinding;

pub(crate) struct RenderObject {
    pub transform: Transform,

    transform_binding: TransformBinding,
    material: Arc<MaterialBinding>,
}

impl RenderObject {
    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        transform: Transform,
        material: Arc<MaterialBinding>,
    ) -> Self {
        Self {
            transform,
            transform_binding: TransformBinding::new(device, layout),
            material,
        }
    }

    pub(crate) fn update_uniform(&self, queue: &wgpu::Queue, view_projection: Mat4) {
        let model = self.transform.matrix();

        let mvp = view_projection * model;

        let normal_matrix = Mat4::from_mat3(self.transform.normal_matrix());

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
