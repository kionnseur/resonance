use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use std::time::Instant;

use crate::instance_buffer::InstanceBuffer;
use crate::instance_data::InstanceData;
use crate::render_batch::RenderBatchBuilder;
use crate::render_object::SelectedRenderObject;
use crate::shadow_pipeline::{
    create_shadow_pipeline, create_shadow_shader, create_skinned_shadow_pipeline,
    create_skinned_shadow_shader,
};
use crate::uniform::TransformUniform;
use crate::{
    ShadowBias, ShadowBinding, ShadowCamera, ShadowFilter, ShadowUniform, ShadowVolume,
    SubmissionPath, SubmissionStats, TextureError,
};

pub(crate) struct ShadowDrawOptions {
    pub(crate) instancing_enabled: bool,
    pub(crate) filter: ShadowFilter,
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShadowModelUniform {
    model: [[f32; 4]; 4],
}

const _: () = {
    assert!(std::mem::size_of::<ShadowModelUniform>() == 64);
    assert!(std::mem::align_of::<ShadowModelUniform>() == 16);
};

/// A reusable reference draw slot. Never overwrite another draw's model in a frame.
struct ShadowModelBinding {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl ShadowModelBinding {
    fn create_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Resonance Shadow Model Layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<ShadowModelUniform>() as u64,
                    ),
                },
                count: None,
            }],
        })
    }

    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Resonance Shadow Model Buffer"),
            size: std::mem::size_of::<ShadowModelUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Resonance Shadow Model Group"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        Self { buffer, group }
    }

    fn update(&self, queue: &wgpu::Queue, model: Mat4) {
        let uniform = ShadowModelUniform {
            model: model.to_cols_array_2d(),
        };
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&uniform));
    }
}

struct SkinnedShadowPipeline {
    shader: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
}

impl SkinnedShadowPipeline {
    fn new(
        device: &wgpu::Device,
        depth_layout: &wgpu::BindGroupLayout,
        layout: &wgpu::BindGroupLayout,
        bias: ShadowBias,
    ) -> Self {
        let shader = create_skinned_shadow_shader(device);
        let pipeline = create_skinned_shadow_pipeline(device, &shader, depth_layout, layout, bias);
        Self {
            shader,
            layout: layout.clone(),
            pipeline,
        }
    }

    fn set_bias(
        &mut self,
        device: &wgpu::Device,
        depth_layout: &wgpu::BindGroupLayout,
        bias: ShadowBias,
    ) {
        self.pipeline =
            create_skinned_shadow_pipeline(device, &self.shader, depth_layout, &self.layout, bias);
    }
}

/// Owns the depth-only pipelines and all pass-specific mutable GPU data.
/// Nothing here writes into main-camera uniforms or the main instance stream.
pub(crate) struct ShadowPass {
    pub(crate) binding: ShadowBinding,
    pub(crate) volume: ShadowVolume,
    shader: wgpu::ShaderModule,
    bias: ShadowBias,
    reference_pipeline: wgpu::RenderPipeline,
    instanced_pipeline: Option<wgpu::RenderPipeline>,
    skinned_pipeline: Option<SkinnedShadowPipeline>,
    model_layout: wgpu::BindGroupLayout,
    model_bindings: Vec<ShadowModelBinding>,
    batch_builder: RenderBatchBuilder,
    instance_buffer: InstanceBuffer,
}

impl ShadowPass {
    pub(crate) fn new(
        device: &wgpu::Device,
        camera: &ShadowCamera,
        resolution: u32,
        sampling_layout: &wgpu::BindGroupLayout,
        skin_layout: Option<&wgpu::BindGroupLayout>,
        bias: ShadowBias,
    ) -> Result<Self, TextureError> {
        let binding =
            ShadowBinding::new_with_layout(device, resolution, camera, sampling_layout, bias)?;
        let shader = create_shadow_shader(device);
        let model_layout = ShadowModelBinding::create_layout(device);
        let reference_pipeline = create_shadow_pipeline(
            device,
            &shader,
            binding.depth_layout(),
            Some(&model_layout),
            bias,
        );
        let instanced_pipeline = InstanceData::is_supported(&device.limits())
            .then(|| create_shadow_pipeline(device, &shader, binding.depth_layout(), None, bias));
        let skinned_pipeline = skin_layout
            .map(|layout| SkinnedShadowPipeline::new(device, binding.depth_layout(), layout, bias));
        Ok(Self {
            binding,
            volume: camera.volume(),
            shader,
            bias,
            reference_pipeline,
            instanced_pipeline,
            skinned_pipeline,
            model_layout,
            model_bindings: Vec::new(),
            batch_builder: RenderBatchBuilder::default(),
            instance_buffer: InstanceBuffer::default(),
        })
    }

    /// Only rasterizer changes require new depth pipelines. Receiver-only
    /// changes are uploaded with the light matrix when recording the next frame.
    pub(crate) fn set_bias(&mut self, device: &wgpu::Device, bias: ShadowBias) {
        if self.bias.constant() != bias.constant() || self.bias.slope_scale() != bias.slope_scale()
        {
            self.reference_pipeline = create_shadow_pipeline(
                device,
                &self.shader,
                self.binding.depth_layout(),
                Some(&self.model_layout),
                bias,
            );
            if self.instanced_pipeline.is_some() {
                self.instanced_pipeline = Some(create_shadow_pipeline(
                    device,
                    &self.shader,
                    self.binding.depth_layout(),
                    None,
                    bias,
                ));
            }
            if let Some(skinned) = &mut self.skinned_pipeline {
                skinned.set_bias(device, self.binding.depth_layout(), bias);
            }
        }
        self.bias = bias;
    }

    /// Record even an empty pass so the map never retains the preceding frame's depth.
    pub(crate) fn record(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        camera: &ShadowCamera,
        selected: &[SelectedRenderObject<'_>],
        options: ShadowDrawOptions,
    ) -> SubmissionStats {
        let upload_start = Instant::now();
        self.binding
            .update_camera_with_settings(queue, camera, self.bias, options.filter);
        let mut stats = SubmissionStats {
            gpu_writes: 1,
            uploaded_bytes: std::mem::size_of::<ShadowUniform>() as u64,
            upload_time: upload_start.elapsed(),
            ..Default::default()
        };
        let batch_start = Instant::now();
        let (skinned, rigid): (Vec<_>, Vec<_>) = selected
            .iter()
            .copied()
            .partition(|object| object.object.is_skinned());
        let built = options.instancing_enabled
            && !rigid.is_empty()
            && self.instanced_pipeline.is_some()
            && self.batch_builder.rebuild_shadows(&rigid);
        stats.batch_build_time = batch_start.elapsed();
        let upload_start = Instant::now();
        let old_capacity = self.instance_buffer.capacity();
        let bytes = if built {
            self.instance_buffer
                .upload(device, queue, self.batch_builder.instances())
        } else {
            None
        };
        let prepared = bytes.is_some();
        if let Some(bytes) = bytes {
            stats.gpu_writes += 1;
            stats.uploaded_bytes += bytes;
            stats.instance_upload_bytes = bytes;
        }
        stats.instance_capacity = self.instance_buffer.capacity();
        stats.buffer_allocations = u64::from(stats.instance_capacity > old_capacity);
        let instanced = if prepared {
            self.instanced_pipeline
                .as_ref()
                .zip(self.instance_buffer.buffer())
        } else {
            None
        };

        if instanced.is_none() {
            stats.path = if selected.is_empty() {
                SubmissionPath::Empty
            } else if options.instancing_enabled && !rigid.is_empty() {
                SubmissionPath::Fallback
            } else {
                SubmissionPath::Reference
            };
            stats.buffer_allocations +=
                rigid.len().saturating_sub(self.model_bindings.len()) as u64;
            stats.gpu_writes += rigid.len() as u64;
            stats.uploaded_bytes +=
                rigid.len() as u64 * std::mem::size_of::<ShadowModelUniform>() as u64;
            while self.model_bindings.len() < rigid.len() {
                self.model_bindings
                    .push(ShadowModelBinding::new(device, &self.model_layout));
            }
            for (object, binding) in rigid.iter().zip(&self.model_bindings) {
                binding.update(queue, object.object.render_matrices().0);
            }
        }

        if instanced.is_some() {
            stats.path = SubmissionPath::Instanced;
            stats.batches = self.batch_builder.batches().len() as u64;
            stats.draw_calls = stats.batches;
        } else {
            stats.draw_calls = rigid.len() as u64;
        }
        // Palettes are uploaded by the renderer before either pass, never here.
        for object in &skinned {
            object.object.update_shadow_skin_uniform(queue);
        }
        stats.draw_calls += skinned.len() as u64;
        stats.gpu_writes += skinned.len() as u64;
        stats.uploaded_bytes +=
            skinned.len() as u64 * std::mem::size_of::<TransformUniform>() as u64;
        stats.upload_time += upload_start.elapsed();
        let recording_start = Instant::now();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Resonance Shadow Render Pass"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: self.binding.map().view(),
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
        if let Some((pipeline, buffer)) = instanced {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, self.binding.depth_bind_group(), &[]);
            pass.set_vertex_buffer(1, buffer.slice(..));
            for batch in self.batch_builder.batches() {
                rigid[batch.representative]
                    .mesh()
                    .draw_instanced(&mut pass, batch.instances.clone());
            }
        } else {
            pass.set_pipeline(&self.reference_pipeline);
            pass.set_bind_group(0, self.binding.depth_bind_group(), &[]);
            for (object, binding) in rigid.iter().zip(&self.model_bindings) {
                pass.set_bind_group(1, &binding.group, &[]);
                object.mesh().draw(&mut pass);
            }
        }
        if !skinned.is_empty() {
            let pipeline = &self
                .skinned_pipeline
                .as_ref()
                .expect("skinned instances require a shadow skin pipeline")
                .pipeline;
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, self.binding.depth_bind_group(), &[]);
            for object in &skinned {
                pass.set_bind_group(1, object.object.shadow_skin_group(), &[]);
                object.object.bind_skin_stream(&mut pass);
                object.mesh().draw(&mut pass);
            }
        }
        drop(pass);
        stats.recording_time = recording_start.elapsed();
        stats
    }
}
