use crate::depth::DepthBuffer;
use crate::geometry::Vertex;
use crate::instance_data::InstanceData;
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
    lighting_layout: &wgpu::BindGroupLayout,
    material_layout: &wgpu::BindGroupLayout,
    shadow_layout: &wgpu::BindGroupLayout,
) -> RenderPipeline {
    create_pipeline(
        device,
        shader,
        surface_format,
        [
            transform_layout,
            lighting_layout,
            material_layout,
            shadow_layout,
        ],
        "vs_main",
    )
}

pub(crate) fn create_instanced_pipeline(
    device: &Device,
    shader: &ShaderModule,
    surface_format: TextureFormat,
    camera_layout: &wgpu::BindGroupLayout,
    lighting_layout: &wgpu::BindGroupLayout,
    material_layout: &wgpu::BindGroupLayout,
    shadow_layout: &wgpu::BindGroupLayout,
) -> RenderPipeline {
    create_pipeline(
        device,
        shader,
        surface_format,
        [
            camera_layout,
            lighting_layout,
            material_layout,
            shadow_layout,
        ],
        "vs_instanced",
    )
}

pub(crate) fn create_skinned_pipeline(
    device: &Device,
    shader: &ShaderModule,
    surface_format: TextureFormat,
    layouts: [&wgpu::BindGroupLayout; 4],
) -> RenderPipeline {
    create_pipeline(device, shader, surface_format, layouts, "vs_skinned")
}

fn create_pipeline(
    device: &Device,
    shader: &ShaderModule,
    surface_format: TextureFormat,
    layouts: [&wgpu::BindGroupLayout; 4],
    entry_point: &str,
) -> RenderPipeline {
    let reference_buffers = [Some(Vertex::LAYOUT)];
    let instanced_buffers = [Some(Vertex::LAYOUT), Some(InstanceData::LAYOUT)];
    let skin_buffers = [
        Some(Vertex::LAYOUT),
        Some(crate::animation::SkinVertex::LAYOUT),
    ];
    let (label, buffers) = match entry_point {
        "vs_instanced" => ("Resonance Instanced Pipeline", instanced_buffers.as_slice()),
        "vs_skinned" => ("Resonance Skinned Pipeline", skin_buffers.as_slice()),
        _ => ("Resonance Mesh Pipeline", reference_buffers.as_slice()),
    };
    let color_targets = [Some(ColorTargetState {
        format: surface_format,
        blend: None,
        write_mask: ColorWrites::ALL,
    })];
    let bind_group_layouts = layouts.map(Some);
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Resonance Pipeline Layout"),

        bind_group_layouts: &bind_group_layouts,

        immediate_size: 0,
    });
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(label),

        layout: Some(&pipeline_layout),

        vertex: VertexState {
            module: shader,
            entry_point: Some(entry_point),
            compilation_options: Default::default(),
            buffers,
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
    use crate::lighting::{AmbientLight, DirectionalLight, LightingBinding, SceneLighting};
    use crate::material::{Material, MaterialBinding};
    use crate::mesh::Mesh;
    use crate::sampler::TextureSampler;
    use crate::shader::create_mesh_shader;
    use crate::texture::GpuTexture;
    use crate::uniform::TransformBinding;
    use std::sync::Arc;

    async fn render_lighting_pixel(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        lighting: SceneLighting,
        material: Material,
        texture: &Arc<GpuTexture>,
    ) -> [u8; 4] {
        const WIDTH: u32 = 64;
        const HEIGHT: u32 = 64;
        const BYTES_PER_ROW: u32 = WIDTH * 4;

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);

        let format = wgpu::TextureFormat::Rgba8Unorm;

        let shader = create_mesh_shader(device);

        // Create resource layouts.
        let transform_layout = TransformBinding::create_layout(device);

        let lighting_layout = LightingBinding::create_layout(device);

        let material_layout = MaterialBinding::create_layout(device);

        // Create resource bindings.
        let transform_binding = TransformBinding::new(device, &transform_layout);

        let lighting_binding = LightingBinding::new(device, &lighting_layout, lighting);

        let sampler = Arc::new(TextureSampler::new(
            device,
            wgpu::AddressMode::ClampToEdge,
            wgpu::AddressMode::ClampToEdge,
        ));

        let material_binding =
            MaterialBinding::new(device, &material_layout, material, texture, &sampler);

        let shadows = crate::ShadowBinding::disabled(device, queue).unwrap();
        let pipeline = create_mesh_pipeline(
            device,
            &shader,
            format,
            &transform_layout,
            &lighting_layout,
            &material_layout,
            shadows.sampling_layout(),
        );

        // Identity transformation and frontal camera.
        transform_binding.update(
            queue,
            glam::Mat4::IDENTITY,
            glam::Mat4::IDENTITY,
            glam::Mat4::IDENTITY,
        );

        lighting_binding.update(queue, lighting, [0.0, 0.0, 5.0]);

        // White quad facing +Z.
        let mut vertices = QUAD_VERTICES;

        for vertex in &mut vertices {
            vertex.color = [1.0; 3];
            vertex.normal = [0.0, 0.0, 1.0];
        }

        let mesh = Mesh::new(device, &vertices, &QUAD_INDICES).expect("Invalid lighting test mesh");

        let extent = wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        };

        // Offscreen linear render target.
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Lighting Test Texture"),

            size: extent,

            mip_level_count: 1,
            texture_binding_view_dimension: None,
            sample_count: 1,

            dimension: wgpu::TextureDimension::D2,

            format,

            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,

            view_formats: &[],
        });

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let depth_buffer = DepthBuffer::new(device, WIDTH, HEIGHT);

        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Lighting Test Readback"),

            size: u64::from(BYTES_PER_ROW) * u64::from(HEIGHT),

            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,

            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Lighting Test Encoder"),
        });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Lighting Test Pass"),

                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,

                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 1.0,
                            g: 0.0,
                            b: 1.0,
                            a: 1.0,
                        }),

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
            pass.set_bind_group(3, shadows.sampling_bind_group(), &[]);

            pass.set_bind_group(0, transform_binding.bind_group(), &[]);

            pass.set_bind_group(1, lighting_binding.bind_group(), &[]);

            pass.set_bind_group(2, material_binding.bind_group(), &[]);

            mesh.draw(&mut pass);
        }

        // Copy the GPU texture into a readable buffer.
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
                    bytes_per_row: Some(BYTES_PER_ROW),
                    rows_per_image: Some(HEIGHT),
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

        // Read the center pixel.
        let offset = ((HEIGHT / 2) * BYTES_PER_ROW + (WIDTH / 2) * 4) as usize;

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

        pixel
    }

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

            let lighting_layout = LightingBinding::create_layout(&device);

            let lighting_binding =
                LightingBinding::new(&device, &lighting_layout, SceneLighting::default());
            let material_layout = MaterialBinding::create_layout(&device);

            let white_texture = Arc::new(GpuTexture::white(&device, &queue));

            let sampler = Arc::new(TextureSampler::new(
                &device,
                wgpu::AddressMode::ClampToEdge,
                wgpu::AddressMode::ClampToEdge,
            ));

            let material_binding = MaterialBinding::new(
                &device,
                &material_layout,
                Material::default(),
                &white_texture,
                &sampler,
            );

            let shadows = crate::ShadowBinding::disabled(&device, &queue).unwrap();
            let pipeline = create_mesh_pipeline(
                &device,
                &shader,
                format,
                &transform_layout,
                &lighting_layout,
                &material_layout,
                shadows.sampling_layout(),
            );

            let rotation = glam::Mat4::from_rotation_z(0.3);

            transform_binding.update(&queue, rotation, rotation, rotation);
            let mesh = Mesh::new(&device, &QUAD_VERTICES, &QUAD_INDICES)
                .expect("Failed to create test mesh");

            assert_eq!(mesh.vertex_count(), 4);
            assert_eq!(mesh.index_count(), 6);

            // Force a real Uint32 index buffer with a referenced high index.
            let mut vertices = vec![QUAD_VERTICES[0]; 65_537];
            vertices[65_534..].copy_from_slice(&QUAD_VERTICES[1..]);
            let data = crate::mesh_data::MeshData::new(
                vertices,
                vec![0, 65_534, 65_535, 65_535, 65_536, 0],
            )
            .unwrap();
            let wide_mesh = Mesh::from_data(&device, &data).unwrap();
            assert_eq!(wide_mesh.index_count(), 6);

            // Exercise imported resources with the same production pipeline.
            let mut cache = crate::resource_cache::ResourceCache::new();
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/models/demo_composite.glb");
            let model =
                crate::gltf_import::load(&device, &queue, &material_layout, &mut cache, &path)
                    .unwrap();
            let instance = crate::model::ModelInstance::new(
                &device,
                &transform_layout,
                Arc::new(model),
                glam::Mat4::IDENTITY,
            )
            .unwrap();
            let imported = instance.objects();
            assert_eq!(imported.len(), 3);
            for object in imported {
                object.update_uniform(&queue, glam::Mat4::IDENTITY);
            }

            // Create an offscreen render target.

            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Headless Color Texture"),

                size: wgpu::Extent3d {
                    width: 64,
                    height: 64,
                    depth_or_array_layers: 1,
                },
                texture_binding_view_dimension: None,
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
                pass.set_bind_group(3, shadows.sampling_bind_group(), &[]);
                pass.set_bind_group(0, transform_binding.bind_group(), &[]);
                pass.set_bind_group(1, lighting_binding.bind_group(), &[]);
                pass.set_bind_group(2, material_binding.bind_group(), &[]);
                wide_mesh.draw(&mut pass);
                mesh.draw(&mut pass);
                for object in imported {
                    pass.set_bind_group(0, object.bind_group(), &[]);
                    pass.set_bind_group(2, object.material_bind_group(), &[]);
                    object.mesh().draw(&mut pass);
                }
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

            let lighting_layout = LightingBinding::create_layout(&device);

            let lighting_binding =
                LightingBinding::new(&device, &lighting_layout, SceneLighting::default());

            let material_layout = MaterialBinding::create_layout(&device);

            let white_texture = Arc::new(GpuTexture::white(&device, &queue));

            let sampler = Arc::new(TextureSampler::new(
                &device,
                wgpu::AddressMode::ClampToEdge,
                wgpu::AddressMode::ClampToEdge,
            ));

            let material_binding = MaterialBinding::new(
                &device,
                &material_layout,
                Material::default(),
                &white_texture,
                &sampler,
            );

            let shadows = crate::ShadowBinding::disabled(&device, &queue).unwrap();
            let pipeline = create_mesh_pipeline(
                &device,
                &shader,
                format,
                &layout,
                &lighting_layout,
                &material_layout,
                shadows.sampling_layout(),
            );

            // Two independent uniform buffers.
            let near_binding = TransformBinding::new(&device, &layout);

            let far_binding = TransformBinding::new(&device, &layout);

            let near_model = glam::Mat4::from_translation(glam::Vec3::new(0.0, 0.0, 0.2));

            let far_model = glam::Mat4::from_translation(glam::Vec3::new(0.0, 0.0, 0.8));

            near_binding.update(&queue, near_model, glam::Mat4::IDENTITY, near_model);

            far_binding.update(&queue, far_model, glam::Mat4::IDENTITY, far_model);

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
                texture_binding_view_dimension: None,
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
                pass.set_bind_group(3, shadows.sampling_bind_group(), &[]);

                // Shared lighting and material.
                pass.set_bind_group(1, lighting_binding.bind_group(), &[]);

                pass.set_bind_group(2, material_binding.bind_group(), &[]);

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

    fn assert_pixel_near(actual: [u8; 4], expected: [u8; 4], tolerance: u8, scenario: &str) {
        for channel in 0..3 {
            assert!(
                actual[channel].abs_diff(expected[channel]) <= tolerance,
                "{scenario}: channel {channel}, \
             expected {expected:?}, got {actual:?}"
            );
        }

        assert_eq!(actual[3], expected[3], "{scenario}: incorrect alpha");
    }

    #[test]
    #[ignore = "Requires a compatible GPU adapter"]
    fn lighting_models_render_expected_pixels() {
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
                    label: Some("Lighting Test Device"),
                    ..Default::default()
                })
                .await
                .expect("Failed to create device");

            let dark_ambient = AmbientLight {
                color: [1.0; 3],
                intensity: 0.0,
            };

            let dark_scene = SceneLighting {
                ambient: dark_ambient,

                directional: DirectionalLight::default(),
            };

            let ambient_scene = SceneLighting {
                ambient: AmbientLight {
                    color: [1.0; 3],
                    intensity: 0.25,
                },

                ..dark_scene
            };

            let frontal_scene = SceneLighting {
                directional: DirectionalLight::new([0.0, 0.0, -1.0], [1.0; 3], 0.5),

                ..dark_scene
            };

            let opposite_scene = SceneLighting {
                directional: DirectionalLight::new([0.0, 0.0, 1.0], [1.0; 3], 1.0),

                ..dark_scene
            };

            let angled_scene = SceneLighting {
                directional: DirectionalLight::new([-0.916_515_1, 0.0, -0.4], [1.0; 3], 1.0),

                ..dark_scene
            };

            let toon_material = Material {
                specular_strength: 0.0,
                rim_strength: 0.0,

                ..Material::TOON
            };

            let specular_material = Material {
                specular_strength: 0.5,
                shininess: 16.0,

                ..Material::MATTE
            };

            let tinted_material = Material {
                base_color: [0.25, 0.5, 1.0],

                ..Material::UNLIT
            };

            let cases = [
                ("Ambient", ambient_scene, Material::MATTE, [64, 64, 64, 255]),
                (
                    "Lambert frontal",
                    frontal_scene,
                    Material::MATTE,
                    [128, 128, 128, 255],
                ),
                (
                    "Lambert opposite",
                    opposite_scene,
                    Material::MATTE,
                    [0, 0, 0, 255],
                ),
                (
                    "Unlit in darkness",
                    dark_scene,
                    Material::UNLIT,
                    [255, 255, 255, 255],
                ),
                (
                    "Lambert angled",
                    angled_scene,
                    Material::MATTE,
                    [102, 102, 102, 255],
                ),
                (
                    "Toon quantization",
                    angled_scene,
                    toon_material,
                    [128, 128, 128, 255],
                ),
                (
                    "Blinn-Phong specular",
                    frontal_scene,
                    specular_material,
                    [191, 191, 191, 255],
                ),
                (
                    "Tinted material",
                    dark_scene,
                    tinted_material,
                    [64, 128, 255, 255],
                ),
            ];

            let white_texture = Arc::new(GpuTexture::white(&device, &queue));

            for (name, lighting, material, expected) in cases {
                let pixel =
                    render_lighting_pixel(&device, &queue, lighting, material, &white_texture)
                        .await;

                assert_pixel_near(pixel, expected, 1, name);
            }

            // Test linear texture sampling and material modulation.
            let linear_texture = Arc::new(
                GpuTexture::from_rgba8(
                    &device,
                    &queue,
                    1,
                    1,
                    &[255, 128, 64, 255],
                    wgpu::TextureFormat::Rgba8Unorm,
                )
                .expect("Failed to create linear test texture"),
            );

            let textured_material = Material {
                base_color: [0.5, 1.0, 0.25],
                ..Material::UNLIT
            };

            let pixel = render_lighting_pixel(
                &device,
                &queue,
                dark_scene,
                textured_material,
                &linear_texture,
            )
            .await;

            assert_pixel_near(pixel, [128, 128, 16, 255], 1, "Linear texture modulation");

            // Test automatic sRGB decoding.
            let srgb_texture = Arc::new(
                GpuTexture::from_rgba8(
                    &device,
                    &queue,
                    1,
                    1,
                    &[128, 128, 128, 255],
                    wgpu::TextureFormat::Rgba8UnormSrgb,
                )
                .expect("Failed to create sRGB test texture"),
            );

            let pixel =
                render_lighting_pixel(&device, &queue, dark_scene, Material::UNLIT, &srgb_texture)
                    .await;

            assert_pixel_near(pixel, [55, 55, 55, 255], 1, "sRGB texture decoding");

            // Test texture contribution under ambient lighting.
            let pixel = render_lighting_pixel(
                &device,
                &queue,
                ambient_scene,
                Material::MATTE,
                &linear_texture,
            )
            .await;

            assert_pixel_near(pixel, [64, 32, 16, 255], 1, "Textured ambient lighting");
            let mut pixels = Vec::with_capacity(1024 * 1024 * 4);

            for y in 0_u32..1024 {
                for x in 0_u32..1024 {
                    let value = if (x + y).is_multiple_of(2) { 0 } else { 255 };

                    pixels.extend_from_slice(&[value, value, value, 255]);
                }
            }

            let mipmapped_texture = Arc::new(
                GpuTexture::from_rgba8(
                    &device,
                    &queue,
                    1024,
                    1024,
                    &pixels,
                    wgpu::TextureFormat::Rgba8Unorm,
                )
                .expect("Failed to create mipmapped texture"),
            );

            let pixel = render_lighting_pixel(
                &device,
                &queue,
                dark_scene,
                Material::UNLIT,
                &mipmapped_texture,
            )
            .await;

            assert_pixel_near(
                pixel,
                [128, 128, 128, 255],
                1,
                "Mipmapped checkerboard minification",
            );
        });
    }
}
