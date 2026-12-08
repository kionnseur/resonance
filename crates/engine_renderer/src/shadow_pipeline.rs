use std::borrow::Cow;

use crate::{
    ShadowBias, ShadowMap, animation::SkinVertex, geometry::Vertex, instance_data::InstanceData,
};

pub(crate) const SHADOW_SHADER_SOURCE: &str = include_str!("shaders/shadow.wgsl");

pub(crate) fn create_shadow_shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Resonance Shadow Shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SHADOW_SHADER_SOURCE)),
    })
}

pub(crate) fn skinned_shadow_shader_source() -> String {
    [
        include_str!("shaders/skinning_common.wgsl"),
        include_str!("shaders/shadow_skinning.wgsl"),
    ]
    .join("\n")
}

pub(crate) fn create_skinned_shadow_shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Resonance Skinned Shadow Shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Owned(skinned_shadow_shader_source())),
    })
}

/// The reference path reads a model uniform; the instanced path reads a vertex stream.
/// Both read the same light matrix and write only depth.
pub(crate) fn create_shadow_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    depth_layout: &wgpu::BindGroupLayout,
    model_layout: Option<&wgpu::BindGroupLayout>,
    bias: ShadowBias,
) -> wgpu::RenderPipeline {
    let position_attributes = &Vertex::LAYOUT.attributes[..1];
    let position_layout = || wgpu::VertexBufferLayout {
        attributes: position_attributes,
        ..Vertex::LAYOUT
    };
    let instance = wgpu::VertexBufferLayout {
        attributes: &InstanceData::LAYOUT.attributes[..4],
        ..InstanceData::LAYOUT
    };
    let reference_buffers = [Some(position_layout())];
    let instanced_buffers = [Some(position_layout()), Some(instance)];
    let reference_layouts = [Some(depth_layout), model_layout];
    let instanced_layouts = [Some(depth_layout)];
    let (entry_point, buffers, layouts) = if model_layout.is_some() {
        (
            "vs_shadow",
            reference_buffers.as_slice(),
            reference_layouts.as_slice(),
        )
    } else {
        (
            "vs_shadow_instanced",
            instanced_buffers.as_slice(),
            instanced_layouts.as_slice(),
        )
    };
    build_pipeline(device, shader, entry_point, buffers, layouts, bias)
}

pub(crate) fn create_skinned_shadow_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    depth_layout: &wgpu::BindGroupLayout,
    skin_layout: &wgpu::BindGroupLayout,
    bias: ShadowBias,
) -> wgpu::RenderPipeline {
    let position_layout = wgpu::VertexBufferLayout {
        attributes: &Vertex::LAYOUT.attributes[..1],
        ..Vertex::LAYOUT
    };
    build_pipeline(
        device,
        shader,
        "vs_shadow_skinned",
        &[Some(position_layout), Some(SkinVertex::LAYOUT)],
        &[Some(depth_layout), Some(skin_layout)],
        bias,
    )
}

fn build_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    entry_point: &str,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    layouts: &[Option<&wgpu::BindGroupLayout>],
    bias: ShadowBias,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Resonance Shadow Pipeline Layout"),
        bind_group_layouts: layouts,
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(entry_point),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(entry_point),
            compilation_options: Default::default(),
            buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: ShadowMap::FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: bias.raster_state(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: None,
        multiview_mask: None,
        cache: None,
    })
}
