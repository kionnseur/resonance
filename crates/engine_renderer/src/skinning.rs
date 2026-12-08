//! GPU resources for the reference (non-instanced) skinning path.
use std::sync::Arc;

use glam::Mat4;
use wgpu::util::DeviceExt;

use crate::{
    RendererError,
    animation::{SkinGeometry, SkinVertex},
    uniform::TransformBinding,
};

impl SkinVertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![12 => Uint16x4, 13 => Float32x4];

    pub(crate) const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: 24,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &Self::ATTRIBUTES,
    };
}

const _: () = {
    assert!(std::mem::size_of::<SkinVertex>() == 24);
    assert!(std::mem::offset_of!(SkinVertex, weights) == 8);
};

pub(crate) fn supported(limits: &wgpu::Limits) -> bool {
    limits.max_bind_groups >= 4
        && limits.max_vertex_attributes >= 14
        && limits.max_vertex_buffers >= 2
        && limits.max_vertex_buffer_array_stride >= 44
        && limits.max_storage_buffers_per_shader_stage >= 1
        && limits.max_storage_buffers_in_vertex_stage >= 1
        && limits.max_storage_buffer_binding_size >= 64
        && limits.max_buffer_size >= 64
}

pub(crate) fn create_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Skin Transform Layout"),
        entries: &[
            TransformBinding::layout_entry(),
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(64),
                },
                count: None,
            },
        ],
    })
}

pub(crate) fn create_stream(
    device: &wgpu::Device,
    geometry: &SkinGeometry,
) -> Result<Arc<wgpu::Buffer>, RendererError> {
    let bytes = bytemuck::cast_slice(geometry.vertices());
    if bytes.is_empty() || bytes.len() as u64 > device.limits().max_buffer_size {
        return Err(RendererError::ModelImport(
            "Skin vertex buffer exceeds device limits".into(),
        ));
    }
    Ok(Arc::new(device.create_buffer_init(
        &wgpu::util::BufferInitDescriptor {
            label: Some("Skin Vertex Stream"),
            contents: bytes,
            usage: wgpu::BufferUsages::VERTEX,
        },
    )))
}

pub(crate) type PaletteMatrices = Vec<[[f32; 4]; 4]>;

pub(crate) fn encode_palette(matrices: &[Mat4]) -> PaletteMatrices {
    matrices.iter().map(Mat4::to_cols_array_2d).collect()
}

/// One palette per instance and skin; all its primitives read the same buffer.
pub(crate) struct JointPaletteBuffer {
    pub(crate) buffer: wgpu::Buffer,
    matrices: PaletteMatrices,
    dirty: bool,
}

impl JointPaletteBuffer {
    pub(crate) fn new(
        device: &wgpu::Device,
        matrices: PaletteMatrices,
    ) -> Result<Self, RendererError> {
        let bytes = bytemuck::cast_slice(&matrices);
        let limits = device.limits();
        if bytes.is_empty()
            || bytes.len() as u64 > limits.max_buffer_size
            || bytes.len() as u64 > limits.max_storage_buffer_binding_size
        {
            return Err(RendererError::SceneInstance(
                "Joint palette exceeds device limits".into(),
            ));
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Instance Joint Palette"),
            contents: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        Ok(Self {
            buffer,
            matrices,
            dirty: false,
        })
    }

    pub(crate) fn replace(&mut self, matrices: PaletteMatrices) -> bool {
        debug_assert_eq!(matrices.len(), self.matrices.len());
        if self.matrices != matrices {
            self.matrices = matrices;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub(crate) fn matrices(&self) -> &[[[f32; 4]; 4]] {
        &self.matrices
    }

    /// Upload at most once before the frame's passes. Return actual payload bytes.
    pub(crate) fn upload(&mut self, queue: &wgpu::Queue) -> u64 {
        if !self.dirty {
            return 0;
        }
        let bytes = bytemuck::cast_slice(&self.matrices);
        queue.write_buffer(&self.buffer, 0, bytes);
        self.dirty = false;
        bytes.len() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_shader_and_vertex_layout_are_valid() {
        let module = naga::front::wgsl::parse_str(&crate::shader::skin_shader_source()).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .unwrap();
        assert!(
            module
                .entry_points
                .iter()
                .any(|entry| entry.name == "vs_skinned")
        );
        assert_eq!(SkinVertex::LAYOUT.array_stride, 24);
        assert_eq!(SkinVertex::LAYOUT.attributes[0].shader_location, 12);
        assert_eq!(SkinVertex::LAYOUT.attributes[1].offset, 8);
        assert_eq!(std::mem::size_of::<[[f32; 4]; 4]>(), 64);
    }

    #[test]
    fn palette_encoding_is_column_major() {
        let matrix = Mat4::from_translation(glam::Vec3::new(2.0, 3.0, 4.0));
        assert_eq!(encode_palette(&[matrix])[0][3], [2.0, 3.0, 4.0, 1.0]);
    }

    #[test]
    fn device_limits_reject_missing_skin_resources() {
        assert!(supported(&wgpu::Limits::default()));
        let limits = wgpu::Limits {
            max_storage_buffers_per_shader_stage: 0,
            ..Default::default()
        };
        assert!(!supported(&limits));
        let limits = wgpu::Limits {
            max_vertex_attributes: 8,
            ..Default::default()
        };
        assert!(!supported(&limits));
    }
}
