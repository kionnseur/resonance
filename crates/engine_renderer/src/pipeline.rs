use crate::geometry::Vertex;
use wgpu::{
    ColorTargetState, ColorWrites, Device, Face, FragmentState, FrontFace, MultisampleState,
    PolygonMode, PrimitiveState, PrimitiveTopology, RenderPipeline, RenderPipelineDescriptor,
    ShaderModule, TextureFormat, VertexState,
};

pub(crate) fn create_triangle_pipeline(
    device: &Device,
    shader: &ShaderModule,
    surface_format: TextureFormat,
    transform_layout: &wgpu::BindGroupLayout,
) -> RenderPipeline {
    let color_targets = [Some(ColorTargetState {
        format: surface_format,
        blend: None,
        write_mask: ColorWrites::ALL,
    })];
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Resonance Pipeline Layout"),

        bind_group_layouts: &[Some(transform_layout)],

        immediate_size: 0,
    });
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("Resonance Triangle Pipeline"),

        layout: Some(&pipeline_layout),

        vertex: VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(Vertex::LAYOUT)],
        },

        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            strip_index_format: None,

            front_face: FrontFace::Ccw,
            cull_mode: Some(Face::Back),

            polygon_mode: PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },

        depth_stencil: None,

        multisample: MultisampleState {
            count: 1,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },

        fragment: Some(FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),

            targets: &color_targets,
        }),

        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{QUAD_INDICES, QUAD_VERTICES};
    use crate::mesh::Mesh;
    use crate::shader::create_triangle_shader;
    use crate::uniform::TransformBinding;
    #[test]
    #[ignore = "Requires a compatible GPU adapter"]
    fn indexed_mesh_renders_headless() {
        pollster::block_on(async {
            let instance = wgpu::Instance::default();

            // Request an adapter without a window surface.

            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    apply_limit_buckets: false,

                    power_preference: wgpu::PowerPreference::LowPower,

                    compatible_surface: None,
                    force_fallback_adapter: false,
                })
                .await
                .expect("No compatible GPU adapter");

            let (device, queue) = adapter
                .request_device(&wgpu::DeviceDescriptor {
                    label: Some("Headless Test Device"),

                    required_features: wgpu::Features::empty(),

                    required_limits: wgpu::Limits::default(),

                    ..Default::default()
                })
                .await
                .expect("Failed to create test device");

            // Capture graphics validation errors.

            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);

            let format = wgpu::TextureFormat::Rgba8UnormSrgb;

            // Create the actual engine shader and pipeline.

            let shader = create_triangle_shader(&device);

            let transform_binding = TransformBinding::new(&device);

            let pipeline =
                create_triangle_pipeline(&device, &shader, format, transform_binding.layout());

            transform_binding.update(&queue, glam::Mat4::from_rotation_z(0.3));
            let mesh = Mesh::new(&device, &QUAD_VERTICES, &QUAD_INDICES)
                .expect("Failed to create test mesh");

            assert_eq!(mesh.vertex_count(), 4);
            assert_eq!(mesh.index_count(), 6);

            // Create an offscreen render target.

            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Headless Color Texture"),

                size: wgpu::Extent3d {
                    width: 64,
                    height: 64,
                    depth_or_array_layers: 1,
                },

                mip_level_count: 1,
                sample_count: 1,

                dimension: wgpu::TextureDimension::D2,

                format,

                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,

                view_formats: &[],
            });

            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Headless Test Encoder"),
            });

            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Headless Render Pass"),

                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,

                        depth_slice: None,
                        resolve_target: None,

                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),

                            store: wgpu::StoreOp::Store,
                        },
                    })],

                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });

                pass.set_pipeline(&pipeline);

                pass.set_bind_group(0, transform_binding.bind_group(), &[]);

                mesh.draw(&mut pass);
            }

            queue.submit([encoder.finish()]);

            // Wait for submitted GPU work.

            device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("GPU polling failed");

            let error = scope.pop().await;

            assert!(error.is_none(), "GPU validation failed: {error:?}",);
        });
    }
}
