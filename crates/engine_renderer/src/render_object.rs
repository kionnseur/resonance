use crate::transform::Transform;
use crate::uniform::TransformBinding;

use glam::Mat4;

pub(crate) struct RenderObject {
    pub transform: Transform,

    transform_binding: TransformBinding,
}

impl RenderObject {
    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        transform: Transform,
    ) -> Self {
        Self {
            transform,

            transform_binding: TransformBinding::new(device, layout),
        }
    }

    pub(crate) fn update_uniform(&self, queue: &wgpu::Queue, view_projection: Mat4) {
        let model = self.transform.matrix();

        let mvp = view_projection * model;

        self.transform_binding.update(queue, mvp);
    }

    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        self.transform_binding.bind_group()
    }
}
