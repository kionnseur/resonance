use bytemuck::{Pod, Zeroable};
use glam::Mat4;

use crate::geometry::Vertex;

/// Per-instance affine transformations, stored as column-major matrices.
#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct InstanceData {
    pub model: [[f32; 4]; 4],
    pub normal_matrix: [[f32; 4]; 4],
}

impl InstanceData {
    pub(crate) fn new(model: Mat4, normal_matrix: Mat4) -> Self {
        Self {
            model: model.to_cols_array_2d(),
            normal_matrix: normal_matrix.to_cols_array_2d(),
        }
    }

    const ATTRIBUTES: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
        4 => Float32x4,
        5 => Float32x4,
        6 => Float32x4,
        7 => Float32x4,
        8 => Float32x4,
        9 => Float32x4,
        10 => Float32x4,
        11 => Float32x4
    ];

    pub(crate) const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &Self::ATTRIBUTES,
    };

    /// Check the vertex input requirements of the planned instanced pipeline.
    /// Buffer capacity and pipeline creation must be validated separately.
    pub(crate) fn is_supported(limits: &wgpu::Limits) -> bool {
        let attributes = Vertex::LAYOUT.attributes.len() + Self::LAYOUT.attributes.len();
        let stride = Vertex::LAYOUT.array_stride.max(Self::LAYOUT.array_stride);

        limits.max_vertex_buffers >= 2
            && attributes <= limits.max_vertex_attributes as usize
            && stride <= u64::from(limits.max_vertex_buffer_array_stride)
            && Self::LAYOUT.array_stride <= limits.max_buffer_size
    }
}

// Keep the Rust representation in sync with the vertex attribute contract.
const _: () = {
    assert!(std::mem::size_of::<InstanceData>() == 128);
    assert!(std::mem::align_of::<InstanceData>() == 16);
    assert!(std::mem::offset_of!(InstanceData, model) == 0);
    assert!(std::mem::offset_of!(InstanceData, normal_matrix) == 64);
};
