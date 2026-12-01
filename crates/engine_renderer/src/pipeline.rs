use crate::depth::DepthBuffer;
use crate::geometry::Vertex;
use wgpu::{
    ColorTargetState, ColorWrites, Device, Face, FragmentState, FrontFace, MultisampleState,
    PolygonMode, PrimitiveState, PrimitiveTopology, RenderPipeline, RenderPipelineDescriptor,
    ShaderModule, TextureFormat, VertexState,
};

pub(crate) fn create_mesh_pipeline(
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
        label: Some("Resonance Mesh Pipeline"),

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

        depth_stencil: Some(wgpu::DepthStencilState {
            format: DepthBuffer::FORMAT,

            depth_write_enabled: Some(true),

            depth_compare: Some(wgpu::CompareFunction::Less),

            stencil: wgpu::StencilState::default(),

            bias: wgpu::DepthBiasState::default(),
        }),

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
    use crate::shader::create_mesh_shader;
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

            let shader = create_mesh_shader(&device);

            let transform_layout = TransformBinding::create_layout(&device);

            let transform_binding = TransformBinding::new(&device, &transform_layout);

            let pipeline = create_mesh_pipeline(&device, &shader, format, &transform_layout);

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
            let depth_buffer = DepthBuffer::new(&device, 64, 64);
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

                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth_buffer.view(),

                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Discard,
                        }),

                        stencil_ops: None,
                    }),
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
    #[test]
    #[ignore = "Requires a compatible GPU adapter"]
    fn depth_test_preserves_nearest_surface() {
        pollster::block_on(async {
            let instance = wgpu::Instance::default();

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
                    label: Some("Depth Test Device"),
                    ..Default::default()
                })
                .await
                .expect("Failed to create device");

            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);

            let format = wgpu::TextureFormat::Rgba8Unorm;

            let shader = create_mesh_shader(&device);

            let layout = TransformBinding::create_layout(&device);

            let pipeline = create_mesh_pipeline(&device, &shader, format, &layout);

            // Two independent uniform buffers.
            let near_binding = TransformBinding::new(&device, &layout);

            let far_binding = TransformBinding::new(&device, &layout);

            near_binding.update(
                &queue,
                glam::Mat4::from_translation(glam::Vec3::new(0.0, 0.0, 0.2)),
            );

            far_binding.update(
                &queue,
                glam::Mat4::from_translation(glam::Vec3::new(0.0, 0.0, 0.8)),
            );

            // Identical geometry, different colors.
            let mut near_vertices = QUAD_VERTICES;
            let mut far_vertices = QUAD_VERTICES;

            for vertex in &mut near_vertices {
                vertex.color = [0.0, 1.0, 0.0];
            }

            for vertex in &mut far_vertices {
                vertex.color = [1.0, 0.0, 0.0];
            }

            let near_mesh =
                Mesh::new(&device, &near_vertices, &QUAD_INDICES).expect("Invalid near mesh");

            let far_mesh =
                Mesh::new(&device, &far_vertices, &QUAD_INDICES).expect("Invalid far mesh");

            let extent = wgpu::Extent3d {
                width: 64,
                height: 64,
                depth_or_array_layers: 1,
            };

            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Depth Test Color Texture"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,

                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,

                view_formats: &[],
            });

            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

            let depth_buffer = DepthBuffer::new(&device, 64, 64);

            let readback = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Depth Test Readback Buffer"),
                size: 64 * 64 * 4,

                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,

                mapped_at_creation: false,
            });

            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Depth Test Encoder"),
            });

            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Depth Test Pass"),

                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,

                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],

                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth_buffer.view(),

                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Discard,
                        }),

                        stencil_ops: None,
                    }),

                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });

                pass.set_pipeline(&pipeline);

                // Draw the nearest surface first.
                pass.set_bind_group(0, near_binding.bind_group(), &[]);

                near_mesh.draw(&mut pass);

                // Draw the farthest surface last.
                pass.set_bind_group(0, far_binding.bind_group(), &[]);

                far_mesh.draw(&mut pass);
            }

            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,

                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(256),
                        rows_per_image: Some(64),
                    },
                },
                extent,
            );

            queue.submit([encoder.finish()]);

            let slice = readback.slice(..);

            let (sender, receiver) = std::sync::mpsc::channel();

            slice.map_async(wgpu::MapMode::Read, move |result| {
                sender.send(result).expect("Readback receiver disconnected");
            });

            device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("GPU polling failed");

            receiver
                .recv()
                .expect("Readback callback failed")
                .expect("Buffer mapping failed");

            let data = slice
                .get_mapped_range()
                .expect("Failed to access mapped buffer range");

            // Pixel at coordinates (32, 32).
            let offset = (32 * 256) + (32 * 4);

            let pixel = [
                data[offset],
                data[offset + 1],
                data[offset + 2],
                data[offset + 3],
            ];

            drop(data);

            readback.unmap();

            let error = scope.pop().await;

            assert!(error.is_none(), "GPU validation failed: {error:?}");

            assert_eq!(
                pixel,
                [0, 255, 0, 255],
                "The nearest surface must remain visible"
            );
        });
    }
}
