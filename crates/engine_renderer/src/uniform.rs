use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use wgpu::util::DeviceExt;

#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct TransformUniform {
    pub transform: [[f32; 4]; 4],
}

impl TransformUniform {
    pub(crate) fn new(matrix: Mat4) -> Self {
        Self {
            transform: matrix.to_cols_array_2d(),
        }
    }
}

pub(crate) struct TransformBinding {
    buffer: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
}

impl TransformBinding {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let uniform = TransformUniform::new(Mat4::IDENTITY);

        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Transform Uniform Buffer"),
            contents: bytemuck::bytes_of(&uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Transform Bind Group Layout"),

            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,

                visibility: wgpu::ShaderStages::VERTEX,

                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,

                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<TransformUniform>() as u64,
                    ),
                },

                count: None,
            }],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Transform Bind Group"),
            layout: &layout,

            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });

        Self {
            buffer,
            layout,
            bind_group,
        }
    }

    pub(crate) fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }

    pub(crate) fn update(&self, queue: &wgpu::Queue, matrix: Mat4) {
        let uniform = TransformUniform::new(matrix);

        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&uniform));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_uniform_has_expected_size() {
        assert_eq!(std::mem::size_of::<TransformUniform>(), 64,);
    }

    #[test]
    fn transform_uniform_has_expected_alignment() {
        assert_eq!(std::mem::align_of::<TransformUniform>(), 16,);
    }

    #[test]
    fn identity_matrix_is_preserved() {
        let uniform = TransformUniform::new(Mat4::IDENTITY);

        assert_eq!(
            uniform.transform,
            [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        );
    }

    #[test]
    fn translation_is_stored_in_fourth_column() {
        let matrix = Mat4::from_translation(glam::Vec3::new(2.0, 3.0, 4.0));

        let uniform = TransformUniform::new(matrix);

        assert_eq!(uniform.transform[3], [2.0, 3.0, 4.0, 1.0],);
    }
}
