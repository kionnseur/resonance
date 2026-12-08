use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use wgpu::util::DeviceExt;

use crate::instance_data::InstanceData;

#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct TransformUniform {
    pub transform: [[f32; 4]; 4],
    pub normal_matrix: [[f32; 4]; 4],
    pub model: [[f32; 4]; 4],
}

impl TransformUniform {
    pub(crate) fn new(matrix: Mat4, normal_matrix: Mat4, model: Mat4) -> Self {
        let instance = InstanceData::new(model, normal_matrix);
        Self {
            transform: matrix.to_cols_array_2d(),
            normal_matrix: instance.normal_matrix,
            model: instance.model,
        }
    }
}
pub(crate) struct TransformBinding {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl TransformBinding {
    pub(crate) fn create_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Transform Bind Group Layout"),

            entries: &[Self::layout_entry()],
        })
    }

    pub(crate) fn layout_entry() -> wgpu::BindGroupLayoutEntry {
        wgpu::BindGroupLayoutEntry {
            binding: 0,

            visibility: wgpu::ShaderStages::VERTEX,

            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,

                has_dynamic_offset: false,

                min_binding_size: wgpu::BufferSize::new(
                    std::mem::size_of::<TransformUniform>() as u64
                ),
            },

            count: None,
        }
    }

    pub(crate) fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        Self::with_palette(device, layout, None)
    }

    pub(crate) fn with_palette(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        palette: Option<&wgpu::Buffer>,
    ) -> Self {
        let uniform = TransformUniform::new(Mat4::IDENTITY, Mat4::IDENTITY, Mat4::IDENTITY);
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Transform Uniform Buffer"),

            contents: bytemuck::bytes_of(&uniform),

            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }];
        if let Some(palette) = palette {
            entries.push(wgpu::BindGroupEntry {
                binding: 2,
                resource: palette.as_entire_binding(),
            });
        }
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Transform Bind Group"),
            layout,
            entries: &entries,
        });

        Self { buffer, bind_group }
    }

    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }

    pub(crate) fn update(
        &self,
        queue: &wgpu::Queue,
        matrix: Mat4,
        normal_matrix: Mat4,
        model: Mat4,
    ) {
        let uniform = TransformUniform::new(matrix, normal_matrix, model);

        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&uniform));
    }
}

/// Shared view-projection matrix for the instanced vertex shader.
#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct CameraUniform {
    pub view_projection: [[f32; 4]; 4],
}

const _: () = {
    assert!(std::mem::size_of::<CameraUniform>() == 64);
    assert!(std::mem::align_of::<CameraUniform>() == 16);
};

impl CameraUniform {
    pub(crate) fn create_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Instanced Camera Layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<Self>() as u64),
                },
                count: None,
            }],
        })
    }
}

/// Persistent camera uniform shared by all instanced draws in a frame.
pub(crate) struct CameraBinding {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl CameraBinding {
    pub(crate) fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        let uniform = CameraUniform {
            view_projection: Mat4::IDENTITY.to_cols_array_2d(),
        };
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Instanced Camera Uniform Buffer"),
            contents: bytemuck::bytes_of(&uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Instanced Camera Bind Group"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 1,
                resource: buffer.as_entire_binding(),
            }],
        });
        Self { buffer, bind_group }
    }

    pub(crate) fn update(&self, queue: &wgpu::Queue, view_projection: Mat4) {
        let uniform = CameraUniform {
            view_projection: view_projection.to_cols_array_2d(),
        };
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&uniform));
    }

    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_uniform_has_expected_size() {
        assert_eq!(std::mem::size_of::<TransformUniform>(), 192,);
    }
    #[test]
    fn transform_uniform_has_expected_alignment() {
        assert_eq!(std::mem::align_of::<TransformUniform>(), 16,);
    }

    #[test]
    fn identity_matrix_is_preserved() {
        let uniform = TransformUniform::new(Mat4::IDENTITY, Mat4::IDENTITY, Mat4::IDENTITY);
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

        let uniform = TransformUniform::new(matrix, Mat4::IDENTITY, matrix);
        assert_eq!(uniform.transform[3], [2.0, 3.0, 4.0, 1.0],);
    }
    #[test]
    fn transform_uniform_has_expected_offsets() {
        use std::mem::offset_of;

        assert_eq!(offset_of!(TransformUniform, transform), 0,);

        assert_eq!(offset_of!(TransformUniform, normal_matrix), 64,);

        assert_eq!(offset_of!(TransformUniform, model), 128,);
    }
    #[test]
    fn transform_uniform_preserves_all_matrices() {
        let mvp = Mat4::IDENTITY;

        let model = Mat4::from_translation(glam::Vec3::new(1.0, 2.0, 3.0));

        let normal_matrix = Mat4::from_rotation_y(0.5);

        let uniform = TransformUniform::new(mvp, normal_matrix, model);

        assert_eq!(uniform.transform, mvp.to_cols_array_2d(),);

        assert_eq!(uniform.normal_matrix, normal_matrix.to_cols_array_2d(),);

        assert_eq!(uniform.model, model.to_cols_array_2d(),);
    }
}
