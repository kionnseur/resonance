//! GPU resources for a single directional shadow map.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::{ShadowBias, ShadowCamera, ShadowFilter, TextureError};

/// A square depth texture, independent of the window's depth attachment.
pub struct ShadowMap {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    resolution: u32,
}

impl ShadowMap {
    pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
    pub const DEFAULT_RESOLUTION: u32 = 2048;

    /// Allocate a depth attachment that can be sampled in a later render pass.
    /// A valid size does not guarantee that the GPU has sufficient memory.
    pub fn new(device: &wgpu::Device, resolution: u32) -> Result<Self, TextureError> {
        let maximum = device.limits().max_texture_dimension_2d;
        if resolution == 0 || resolution > maximum {
            return Err(TextureError::InvalidDimensions {
                width: resolution,
                height: resolution,
                maximum,
            });
        }

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Resonance Shadow Map"),
            size: wgpu::Extent3d {
                width: resolution,
                height: resolution,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Resonance Shadow Comparison Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            lod_min_clamp: 0.0,
            lod_max_clamp: 0.0,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        Ok(Self {
            texture,
            view,
            sampler,
            resolution,
        })
    }

    #[must_use]
    pub fn resolution(&self) -> u32 {
        self.resolution
    }

    #[must_use]
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// Use as a depth attachment OR as a sampled texture in separate passes.
    #[must_use]
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    #[must_use]
    pub fn sampler(&self) -> &wgpu::Sampler {
        &self.sampler
    }
}

/// Shared light matrix, activation flag, receiver bias and filtering mode.
#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ShadowUniform {
    pub view_projection: [[f32; 4]; 4],
    pub enabled: u32,
    pub receiver_bias: f32,
    pub filter: u32,
    pub padding: u32,
}

const _: () = {
    assert!(std::mem::size_of::<ShadowUniform>() == 80);
    assert!(std::mem::align_of::<ShadowUniform>() == 16);
    assert!(std::mem::offset_of!(ShadowUniform, enabled) == 64);
    assert!(std::mem::offset_of!(ShadowUniform, receiver_bias) == 68);
    assert!(std::mem::offset_of!(ShadowUniform, filter) == 72);
    assert!(std::mem::offset_of!(ShadowUniform, padding) == 76);
};

impl ShadowUniform {
    #[must_use]
    pub fn new(camera: &ShadowCamera) -> Self {
        Self::with_bias(camera, ShadowBias::default())
    }

    #[must_use]
    pub fn with_bias(camera: &ShadowCamera, bias: ShadowBias) -> Self {
        Self::with_settings(camera, bias, ShadowFilter::default())
    }

    #[must_use]
    pub fn with_settings(camera: &ShadowCamera, bias: ShadowBias, filter: ShadowFilter) -> Self {
        Self {
            view_projection: camera.view_projection_matrix().to_cols_array_2d(),
            enabled: 1,
            receiver_bias: bias.receiver(),
            filter: filter as u32,
            padding: 0,
        }
    }
}

/// Owns the map, matrix buffer and two deliberately separate bind groups.
/// The depth pass must never bind the sampling group while writing the map.
/// All device/queue arguments must belong to the same device as these resources.
pub struct ShadowBinding {
    map: ShadowMap,
    buffer: wgpu::Buffer,
    depth_layout: wgpu::BindGroupLayout,
    depth_bind_group: wgpu::BindGroup,
    sampling_layout: wgpu::BindGroupLayout,
    sampling_bind_group: wgpu::BindGroup,
}

impl ShadowBinding {
    /// Allocate resources without changing any existing renderer pipeline.
    /// The map must be rendered or explicitly cleared before being sampled.
    pub fn new(
        device: &wgpu::Device,
        resolution: u32,
        camera: &ShadowCamera,
    ) -> Result<Self, TextureError> {
        let layout = Self::create_sampling_layout(device);
        Self::new_with_layout(device, resolution, camera, &layout, ShadowBias::default())
    }

    pub(crate) fn new_with_layout(
        device: &wgpu::Device,
        resolution: u32,
        camera: &ShadowCamera,
        layout: &wgpu::BindGroupLayout,
        bias: ShadowBias,
    ) -> Result<Self, TextureError> {
        Self::from_uniform(
            device,
            resolution,
            ShadowUniform::with_bias(camera, bias),
            layout,
        )
    }

    /// A valid group for pipelines that must also support disabled shadows.
    /// Clear the one-texel map once; the shader bypasses sampling entirely.
    pub(crate) fn disabled(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Self, TextureError> {
        let layout = Self::create_sampling_layout(device);
        let uniform = ShadowUniform {
            view_projection: glam::Mat4::IDENTITY.to_cols_array_2d(),
            enabled: 0,
            receiver_bias: 0.0,
            filter: ShadowFilter::Hard as u32,
            padding: 0,
        };
        let binding = Self::from_uniform(device, 1, uniform, &layout)?;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Resonance Disabled Shadow Clear"),
        });
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Resonance Disabled Shadow Pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: binding.map().view(),
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }
        queue.submit([encoder.finish()]);
        Ok(binding)
    }

    fn from_uniform(
        device: &wgpu::Device,
        resolution: u32,
        uniform: ShadowUniform,
        layout: &wgpu::BindGroupLayout,
    ) -> Result<Self, TextureError> {
        let map = ShadowMap::new(device, resolution)?;
        let sampling_layout = layout.clone();
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Resonance Shadow Uniform Buffer"),
            contents: bytemuck::bytes_of(&uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let depth_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Resonance Shadow Depth Layout"),
            entries: &[Self::uniform_entry(wgpu::ShaderStages::VERTEX)],
        });
        let depth_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Resonance Shadow Depth Bind Group"),
            layout: &depth_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });

        let sampling_bind_group =
            Self::create_sampling_group(device, &sampling_layout, &buffer, &map);

        Ok(Self {
            map,
            buffer,
            depth_layout,
            depth_bind_group,
            sampling_layout,
            sampling_bind_group,
        })
    }

    fn create_sampling_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Resonance Shadow Sampling Layout"),
            entries: &[
                Self::uniform_entry(wgpu::ShaderStages::FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        })
    }

    fn uniform_entry(visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
        wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<ShadowUniform>() as u64),
            },
            count: None,
        }
    }

    fn create_sampling_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        buffer: &wgpu::Buffer,
        map: &ShadowMap,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Resonance Shadow Sampling Bind Group"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(map.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(map.sampler()),
                },
            ],
        })
    }

    /// Upload the light matrix with the default receiver bias and filtering mode.
    pub fn update_camera(&self, queue: &wgpu::Queue, camera: &ShadowCamera) {
        self.update_camera_with_bias(queue, camera, ShadowBias::default());
    }

    /// Upload the light matrix and receiver bias with the default filtering mode.
    pub fn update_camera_with_bias(
        &self,
        queue: &wgpu::Queue,
        camera: &ShadowCamera,
        bias: ShadowBias,
    ) {
        self.update_camera_with_settings(queue, camera, bias, ShadowFilter::default());
    }

    /// Upload the light matrix, receiver bias and filtering mode together.
    pub fn update_camera_with_settings(
        &self,
        queue: &wgpu::Queue,
        camera: &ShadowCamera,
        bias: ShadowBias,
        filter: ShadowFilter,
    ) {
        let uniform = ShadowUniform::with_settings(camera, bias, filter);
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&uniform));
    }

    /// Replace the map and its sampling group together, preserving both layouts
    /// and the uniform buffer. Invalid dimensions leave the old map untouched.
    /// Call between frames; render or clear the new map before sampling it.
    pub fn resize(&mut self, device: &wgpu::Device, resolution: u32) -> Result<bool, TextureError> {
        if self.map.resolution() == resolution {
            return Ok(false);
        }
        let map = ShadowMap::new(device, resolution)?;
        let sampling_bind_group =
            Self::create_sampling_group(device, &self.sampling_layout, &self.buffer, &map);
        self.sampling_bind_group = sampling_bind_group;
        self.map = map;
        Ok(true)
    }

    #[must_use]
    pub fn map(&self) -> &ShadowMap {
        &self.map
    }

    #[must_use]
    pub fn depth_layout(&self) -> &wgpu::BindGroupLayout {
        &self.depth_layout
    }

    #[must_use]
    pub fn depth_bind_group(&self) -> &wgpu::BindGroup {
        &self.depth_bind_group
    }

    #[must_use]
    pub fn sampling_layout(&self) -> &wgpu::BindGroupLayout {
        &self.sampling_layout
    }

    #[must_use]
    pub fn sampling_bind_group(&self) -> &wgpu::BindGroup {
        &self.sampling_bind_group
    }
}
