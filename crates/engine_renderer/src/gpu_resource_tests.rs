use std::sync::Arc;

use crate::material::{Material, MaterialBinding};
use crate::resource_cache::ResourceCache;
use crate::sampler::SamplerConfig;
use crate::texture::GpuTexture;

pub(crate) async fn create_test_device() -> (wgpu::Device, wgpu::Queue) {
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

    adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("Resource Test Device"),
            ..Default::default()
        })
        .await
        .expect("Failed to create test device")
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn texture_creation_rejects_invalid_input() {
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;

        let format = wgpu::TextureFormat::Rgba8Unorm;

        // Zero width.
        assert!(GpuTexture::from_rgba8(&device, &queue, 0, 1, &[], format,).is_err());

        // Zero height.
        assert!(GpuTexture::from_rgba8(&device, &queue, 1, 0, &[], format,).is_err());

        // Missing alpha component.
        assert!(GpuTexture::from_rgba8(&device, &queue, 1, 1, &[255, 255, 255], format,).is_err());

        // Too many bytes.
        assert!(GpuTexture::from_rgba8(&device, &queue, 1, 1, &[255; 8], format,).is_err());

        // Unsupported texture format.
        assert!(
            GpuTexture::from_rgba8(
                &device,
                &queue,
                1,
                1,
                &[255; 4],
                wgpu::TextureFormat::Depth32Float,
            )
            .is_err()
        );

        // Dimensions exceeding device limits.
        let maximum = device.limits().max_texture_dimension_2d;

        assert!(GpuTexture::from_rgba8(&device, &queue, maximum + 1, 1, &[], format,).is_err());
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn valid_non_power_of_two_textures_can_be_uploaded() {
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);

        for (width, height) in [(1, 1), (5, 3), (1, 7), (7, 1), (60, 60)] {
            let pixels = [255_u8; 4].repeat((width * height) as usize);

            let texture = GpuTexture::from_rgba8(
                &device,
                &queue,
                width,
                height,
                &pixels,
                wgpu::TextureFormat::Rgba8UnormSrgb,
            )
            .expect("Valid texture must be accepted");

            // Flush pending texture writes.
            queue.submit([]);

            device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("GPU polling failed");

            drop(texture);
        }

        let error = scope.pop().await;

        assert!(error.is_none(), "GPU texture validation failed: {error:?}",);
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn texture_cache_reuses_live_textures() {
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;

        let mut cache = ResourceCache::new();

        let first = cache.white_texture(&device, &queue);

        let second = cache.white_texture(&device, &queue);

        assert!(Arc::ptr_eq(&first, &second));

        assert_eq!(cache.live_texture_count(), 1);

        let stats = cache.stats();

        assert_eq!(stats.texture_hits, 1);
        assert_eq!(stats.texture_misses, 1);

        let checkerboard = cache.checkerboard_texture(&device, &queue);

        assert!(!Arc::ptr_eq(&first, &checkerboard));

        assert_eq!(cache.live_texture_count(), 2);

        let stats = cache.stats();

        assert_eq!(stats.texture_hits, 1);
        assert_eq!(stats.texture_misses, 2);
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn texture_cache_reloads_expired_resources() {
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;

        let mut cache = ResourceCache::new();

        let texture = cache.white_texture(&device, &queue);

        let weak = Arc::downgrade(&texture);

        assert!(weak.upgrade().is_some());

        drop(texture);

        assert!(weak.upgrade().is_none());

        assert_eq!(cache.live_texture_count(), 0);

        // The expired entry still exists in the cache.
        let reloaded = cache.white_texture(&device, &queue);

        assert_eq!(cache.live_texture_count(), 1);

        let stats = cache.stats();

        assert_eq!(stats.texture_hits, 0);
        assert_eq!(stats.texture_misses, 2);

        // A live entry must not be collected.
        assert_eq!(cache.collect_unused(), 0);

        drop(reloaded);

        // The expired entry must now be removed.
        assert_eq!(cache.collect_unused(), 1);

        assert_eq!(cache.collect_unused(), 0);
        assert_eq!(cache.live_texture_count(), 0);
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn sampler_cache_reuses_identical_configs() {
    pollster::block_on(async {
        let (device, _queue) = create_test_device().await;

        let mut cache = ResourceCache::new();

        let config = SamplerConfig::default();

        let first = cache.get_sampler(&device, config);

        let second = cache.get_sampler(&device, config);

        assert!(Arc::ptr_eq(&first, &second));

        let linear_config = SamplerConfig {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..config
        };

        let linear = cache.get_sampler(&device, linear_config);

        assert!(!Arc::ptr_eq(&first, &linear));

        assert_eq!(cache.live_sampler_count(), 2);

        let stats = cache.stats();

        assert_eq!(stats.sampler_hits, 1);
        assert_eq!(stats.sampler_misses, 2);

        drop(first);
        drop(second);
        drop(linear);

        assert_eq!(cache.live_sampler_count(), 0);
        assert_eq!(cache.collect_unused(), 2);
    });
}

struct TestDirectory {
    path: std::path::PathBuf,
}

impl TestDirectory {
    fn new() -> Self {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("Invalid system time")
            .as_nanos();

        let path = std::env::temp_dir().join(format!(
            "resonance-textures-{}-{timestamp}",
            std::process::id(),
        ));

        std::fs::create_dir(&path).expect("Failed to create test directory");

        Self { path }
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn texture_loader_supports_png_and_jpeg() {
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;

        let directory = TestDirectory::new();

        let png_path = directory.path.join("test.png");
        let jpeg_path = directory.path.join("test.jpg");

        // Create a small non-power-of-two image.
        let rgba = image::RgbaImage::from_pixel(5, 3, image::Rgba([64, 128, 192, 255]));

        rgba.save(&png_path).expect("Failed to create PNG fixture");

        let rgb = image::RgbImage::from_pixel(5, 3, image::Rgb([64, 128, 192]));

        rgb.save(&jpeg_path).expect("Failed to create JPEG fixture");

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);

        let format = wgpu::TextureFormat::Rgba8UnormSrgb;

        let png_texture =
            GpuTexture::from_file(&device, &queue, &png_path, format).expect("PNG loading failed");

        let jpeg_texture = GpuTexture::from_file(&device, &queue, &jpeg_path, format)
            .expect("JPEG loading failed");

        queue.submit([]);

        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("GPU polling failed");

        drop(png_texture);
        drop(jpeg_texture);

        let error = scope.pop().await;

        assert!(error.is_none(), "Image upload validation failed: {error:?}",);
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn texture_loader_rejects_missing_and_invalid_files() {
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;

        let directory = TestDirectory::new();

        let missing_path = directory.path.join("missing.png");

        let invalid_path = directory.path.join("invalid.png");

        std::fs::write(&invalid_path, b"This is not a valid PNG image")
            .expect("Failed to create invalid image fixture");

        let format = wgpu::TextureFormat::Rgba8UnormSrgb;

        assert!(GpuTexture::from_file(&device, &queue, &missing_path, format,).is_err());

        assert!(GpuTexture::from_file(&device, &queue, &invalid_path, format,).is_err());
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn texture_cache_normalizes_paths_and_preserves_formats() {
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;

        let directory = TestDirectory::new();

        let path = directory.path.join("shared.png");

        image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 255, 255, 255]))
            .save(&path)
            .expect("Failed to create texture fixture");

        let subdirectory = directory.path.join("sub");

        std::fs::create_dir(&subdirectory).expect("Failed to create subdirectory");

        let alternative_path = subdirectory.join("..").join("shared.png");

        let mut cache = ResourceCache::new();

        let first = cache
            .load_texture(&device, &queue, &path, wgpu::TextureFormat::Rgba8UnormSrgb)
            .expect("Initial texture loading failed");

        let second = cache
            .load_texture(
                &device,
                &queue,
                &alternative_path,
                wgpu::TextureFormat::Rgba8UnormSrgb,
            )
            .expect("Alternative path loading failed");

        // Both paths refer to the same texture.
        assert!(Arc::ptr_eq(&first, &second));

        let linear = cache
            .load_texture(&device, &queue, &path, wgpu::TextureFormat::Rgba8Unorm)
            .expect("Linear texture loading failed");

        // Different GPU formats must remain distinct.
        assert!(!Arc::ptr_eq(&first, &linear));

        assert_eq!(cache.live_texture_count(), 2);

        let stats = cache.stats();

        assert_eq!(stats.texture_hits, 1);
        assert_eq!(stats.texture_misses, 2);
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn material_keeps_cached_resources_alive() {
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut cache = ResourceCache::new();
        let texture = cache.white_texture(&device, &queue);
        let sampler = cache.get_sampler(&device, SamplerConfig::default());
        let weak_texture = Arc::downgrade(&texture);
        let weak_sampler = Arc::downgrade(&sampler);
        let layout = MaterialBinding::create_layout(&device);
        let material = MaterialBinding::new(&device, &layout, Material::MATTE, &texture, &sampler);

        drop(texture);
        drop(sampler);
        assert!(weak_texture.upgrade().is_some());
        assert!(weak_sampler.upgrade().is_some());
        assert_eq!(cache.live_texture_count(), 1);
        assert_eq!(cache.live_sampler_count(), 1);
        assert_eq!(cache.collect_unused(), 0);

        drop(material);
        assert!(weak_texture.upgrade().is_none());
        assert!(weak_sampler.upgrade().is_none());
        assert_eq!(cache.live_texture_count(), 0);
        assert_eq!(cache.live_sampler_count(), 0);
        assert_eq!(cache.collect_unused(), 2);

        let error = scope.pop().await;
        assert!(error.is_none(), "Material validation failed: {error:?}");
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn mesh_cache_shares_and_recreates_resources() {
    pollster::block_on(async {
        let (device, _) = create_test_device().await;
        let mut cache = ResourceCache::new();
        let a = cache.sphere_mesh(&device, 1.0, 8, 4).unwrap();
        let b = cache.sphere_mesh(&device, 1.0, 8, 4).unwrap();
        let c = cache.sphere_mesh(&device, 2.0, 8, 4).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        assert!(!Arc::ptr_eq(&a, &c));
        assert_eq!(cache.live_mesh_count(), 2);
        assert_eq!(cache.stats().mesh_hits, 1);
        assert_eq!(cache.stats().mesh_misses, 2);
        let weak = Arc::downgrade(&a);
        drop(a);
        drop(b);
        assert!(weak.upgrade().is_none());
        assert_eq!(cache.collect_unused(), 1);
        let d = cache.sphere_mesh(&device, 1.0, 8, 4).unwrap();
        assert_eq!(cache.stats().mesh_misses, 3);
        drop(c);
        drop(d);
        assert_eq!(cache.collect_unused(), 2);
        assert!(cache.sphere_mesh(&device, 0.0, 8, 4).is_err());
        assert_eq!(cache.live_mesh_count(), 0);
        assert_eq!(cache.collect_unused(), 0);
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn imported_model_instances_share_meshes_and_keep_world_bounds() {
    use crate::{gltf_import, model::ModelInstance, uniform::TransformBinding};
    use glam::Vec3;
    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut cache = ResourceCache::new();
        let material_layout = MaterialBinding::create_layout(&device);
        let transform_layout = TransformBinding::create_layout(&device);
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/models/demo_composite.glb");
        let model = Arc::new(
            gltf_import::load(&device, &queue, &material_layout, &mut cache, &path).unwrap(),
        );
        let a = ModelInstance::new(
            &device,
            &transform_layout,
            Arc::clone(&model),
            glam::Mat4::IDENTITY,
        )
        .unwrap();
        let b = ModelInstance::new(
            &device,
            &transform_layout,
            model,
            glam::Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0)),
        )
        .unwrap();
        let first = a.objects();
        let second = b.objects();
        assert_eq!(first.len(), 3);
        assert_eq!(second.len(), 3);
        assert_eq!(cache.live_mesh_count(), 2);
        assert!(std::ptr::eq(first[0].mesh(), first[2].mesh()));
        for (x, y) in first.iter().zip(second) {
            assert!(std::ptr::eq(x.mesh(), y.mesh()));
            let local = x.world_bounds().unwrap();
            let moved = y.world_bounds().unwrap();
            assert!((moved.aabb.min[0] - local.aabb.min[0] - 10.0).abs() < 1e-5);
            x.update_uniform(&queue, glam::Mat4::IDENTITY);
            y.update_uniform(&queue, glam::Mat4::IDENTITY);
        }
        queue.submit([]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        assert!(scope.pop().await.is_none());
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn dynamic_model_pose_preserves_bindings_and_shared_resources() {
    use crate::{gltf_import, model::ModelInstance, uniform::TransformBinding};
    use glam::{Mat4, Vec3};

    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut cache = ResourceCache::new();
        let material_layout = MaterialBinding::create_layout(&device);
        let layout = TransformBinding::create_layout(&device);
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/models/demo_composite.glb");
        let model = Arc::new(
            gltf_import::load(&device, &queue, &material_layout, &mut cache, &path).unwrap(),
        );
        assert_eq!(model.nodes().len(), 4);
        let mut a =
            ModelInstance::new(&device, &layout, Arc::clone(&model), Mat4::IDENTITY).unwrap();
        let b = ModelInstance::new(&device, &layout, Arc::clone(&model), Mat4::IDENTITY).unwrap();
        let original = a.objects()[0].world_bounds().unwrap();
        let binding = std::ptr::from_ref(a.objects()[0].bind_group());
        a.set_root(Mat4::from_translation(Vec3::X * 5.0)).unwrap();
        assert_eq!(binding, std::ptr::from_ref(a.objects()[0].bind_group()));
        assert!(std::ptr::eq(a.objects()[0].mesh(), b.objects()[0].mesh()));
        let moved = a.objects()[0].world_bounds().unwrap();
        assert!((moved.aabb.min[0] - original.aabb.min[0] - 5.0).abs() < 1e-5);
        assert_eq!(b.objects()[0].world_bounds().unwrap(), original);
        assert!(a.set_root(Mat4::from_scale(Vec3::ZERO)).is_err());
        assert_eq!(a.objects()[0].world_bounds().unwrap(), moved);
        let root = model
            .nodes()
            .iter()
            .position(|node| node.parent.is_none())
            .unwrap();
        a.set_node_local(root, Mat4::from_translation(Vec3::Y * 2.0))
            .unwrap();
        assert_ne!(a.objects()[0].world_bounds().unwrap(), moved);
        assert_eq!(b.objects()[0].world_bounds().unwrap(), original);
        assert_eq!(binding, std::ptr::from_ref(a.objects()[0].bind_group()));
        for object in a.objects() {
            object.update_uniform(&queue, Mat4::IDENTITY);
        }
        queue.submit([]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        assert!(scope.pop().await.is_none());
        let weak = Arc::downgrade(&model);
        drop(model);
        drop(a);
        assert!(weak.upgrade().is_some());
        drop(b);
        assert!(weak.upgrade().is_none());
        assert_eq!(cache.live_mesh_count(), 0);
    });
}

// Read the entire offscreen target, using the production mesh pipeline.
async fn render_selected_pixels(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipeline: &wgpu::RenderPipeline,
    lighting_binding: &crate::lighting::LightingBinding,
    shadows: &crate::ShadowBinding,
    selected: &[&crate::render_object::RenderObject],
    camera: Option<&crate::uniform::CameraBinding>,
) -> Vec<u8> {
    let resolved: Vec<_> = selected.iter().map(|object| object.selected(0)).collect();
    render_resolved_pixels(
        device,
        queue,
        pipeline,
        lighting_binding,
        shadows,
        &resolved,
        camera,
    )
    .await
}

pub(crate) async fn render_resolved_pixels(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipeline: &wgpu::RenderPipeline,
    lighting_binding: &crate::lighting::LightingBinding,
    shadows: &crate::ShadowBinding,
    selected: &[crate::render_object::SelectedRenderObject<'_>],
    camera: Option<&crate::uniform::CameraBinding>,
) -> Vec<u8> {
    let encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Culling Test Encoder"),
    });
    render_resolved_pixels_in_encoder(
        (device, queue, encoder),
        pipeline,
        lighting_binding,
        shadows,
        selected,
        camera,
    )
    .await
}

/// Allow a shadow pass to be recorded before the main pass in the same submission.
pub(crate) async fn render_resolved_pixels_in_encoder(
    gpu: (&wgpu::Device, &wgpu::Queue, wgpu::CommandEncoder),
    pipeline: &wgpu::RenderPipeline,
    lighting_binding: &crate::lighting::LightingBinding,
    shadows: &crate::ShadowBinding,
    selected: &[crate::render_object::SelectedRenderObject<'_>],
    camera: Option<&crate::uniform::CameraBinding>,
) -> Vec<u8> {
    let (device, queue, mut encoder) = gpu;
    use crate::depth::DepthBuffer;
    const WIDTH: u32 = 64;
    const HEIGHT: u32 = 64;
    const BYTES_PER_ROW: u32 = WIDTH * 4;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut batches = crate::render_batch::RenderBatchBuilder::default();
    let mut instances = crate::instance_buffer::InstanceBuffer::default();
    if let Some(camera) = camera {
        assert!(batches.rebuild(selected));
        assert_eq!(
            instances.upload(device, queue, batches.instances()),
            Some(selected.len() as u64 * 128)
        );
        camera.update(queue, glam::Mat4::IDENTITY);
    } else {
        for object in selected {
            object.object.update_uniform(queue, glam::Mat4::IDENTITY);
        }
    }
    let extent = wgpu::Extent3d {
        width: WIDTH,
        height: HEIGHT,
        depth_or_array_layers: 1,
    };

    // Offscreen linear render target.
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Culling Test Texture"),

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
        label: Some("Culling Test Readback"),

        size: u64::from(BYTES_PER_ROW) * u64::from(HEIGHT),

        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,

        mapped_at_creation: false,
    });

    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Culling Test Pass"),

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

        pass.set_pipeline(pipeline);
        pass.set_bind_group(3, shadows.sampling_bind_group(), &[]);

        pass.set_bind_group(1, lighting_binding.bind_group(), &[]);
        if let Some(camera) = camera {
            pass.set_bind_group(0, camera.bind_group(), &[]);
            if let Some(buffer) = instances.buffer() {
                pass.set_vertex_buffer(1, buffer.slice(..));
                for batch in batches.batches() {
                    let object = selected[batch.representative];
                    pass.set_bind_group(2, object.object.material_bind_group(), &[]);
                    object
                        .mesh()
                        .draw_instanced(&mut pass, batch.instances.clone());
                }
            }
        } else {
            for object in selected {
                pass.set_bind_group(0, object.object.bind_group(), &[]);
                pass.set_bind_group(2, object.object.material_bind_group(), &[]);
                object.mesh().draw(&mut pass);
            }
        }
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

    let pixels = data.to_vec();
    drop(data);
    readback.unmap();
    assert!(scope.pop().await.is_none());
    pixels
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn culling_modes_preserve_offscreen_pixels_and_dynamic_bounds() {
    use crate::{
        Frustum, Visibility, VisibilityStats,
        geometry::{QUAD_INDICES, QUAD_VERTICES},
        gltf_import,
        lighting::{LightingBinding, SceneLighting},
        mesh::Mesh,
        model::{ModelInstance, ModelInstanceId},
        pipeline::create_mesh_pipeline,
        render_object::RenderObject,
        renderer::select_render_objects,
        sampler::TextureSampler,
        shader::create_mesh_shader,
        transform::Transform,
        uniform::TransformBinding,
    };
    use glam::{Mat4, Vec3};
    use std::collections::BTreeMap;

    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut cache = ResourceCache::new();
        let material_layout = MaterialBinding::create_layout(&device);
        let transform_layout = TransformBinding::create_layout(&device);
        let lighting_layout = LightingBinding::create_layout(&device);
        let lighting = SceneLighting::default();
        let lighting_binding = LightingBinding::new(&device, &lighting_layout, lighting);
        lighting_binding.update(&queue, lighting, [0.0, 0.0, 5.0]);
        let shadows = crate::ShadowBinding::disabled(&device, &queue).unwrap();
        let pipeline = create_mesh_pipeline(
            &device,
            &create_mesh_shader(&device),
            wgpu::TextureFormat::Rgba8Unorm,
            &transform_layout,
            &lighting_layout,
            &material_layout,
            shadows.sampling_layout(),
        );
        let mesh = Arc::new(Mesh::new(&device, &QUAD_VERTICES, &QUAD_INDICES).unwrap());
        let texture = cache.white_texture(&device, &queue);
        let sampler = Arc::new(TextureSampler::new(
            &device,
            wgpu::AddressMode::ClampToEdge,
            wgpu::AddressMode::ClampToEdge,
        ));
        let material = Arc::new(MaterialBinding::new(
            &device,
            &material_layout,
            Material::UNLIT,
            &texture,
            &sampler,
        ));
        let objects: Vec<_> = [
            Vec3::new(0.0, 0.0, 0.5),
            Vec3::new(0.9, 0.0, 0.5),
            Vec3::new(10.0, 0.0, 0.5),
            Vec3::new(0.0, 0.0, -0.5),
        ]
        .into_iter()
        .map(|translation| {
            RenderObject::new(
                &device,
                &transform_layout,
                Transform {
                    translation,
                    ..Default::default()
                },
                Arc::clone(&mesh),
                Arc::clone(&material),
            )
        })
        .collect();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/models/demo_composite.glb");
        let model = Arc::new(
            gltf_import::load(&device, &queue, &material_layout, &mut cache, &path).unwrap(),
        );
        let root =
            Mat4::from_translation(Vec3::new(100.0, 0.0, 0.5)) * Mat4::from_scale(Vec3::splat(0.1));
        let mut model_instance =
            ModelInstance::new(&device, &transform_layout, model, root).unwrap();
        let original = model_instance.world_aabb().unwrap();
        let frustum = Frustum::from_view_projection(Mat4::IDENTITY).unwrap();
        assert_eq!(
            frustum.classify_aabb(original.min, original.max),
            Visibility::Outside
        );
        assert!(
            model_instance
                .set_root(Mat4::from_scale(Vec3::ZERO))
                .is_err()
        );
        assert_eq!(model_instance.world_aabb(), Some(original));
        let mut instances = BTreeMap::new();
        instances.insert(ModelInstanceId(0), model_instance);
        // Compare both the original offscreen pose and the new visible pose.
        for pose in [
            root,
            Mat4::from_translation(Vec3::new(0.0, 0.0, 0.5)) * Mat4::from_scale(Vec3::splat(0.1)),
        ] {
            let instance = instances.get_mut(&ModelInstanceId(0)).unwrap();
            instance.set_root(pose).unwrap();
            let expected = instance
                .objects()
                .iter()
                .map(|object| object.world_bounds().unwrap().aabb)
                .reduce(|a, b| a.union(b));
            assert_eq!(instance.world_aabb(), expected);
            let mut off = VisibilityStats::default();
            let mut flat = VisibilityStats::default();
            let mut hier = VisibilityStats::default();
            let all = select_render_objects(
                objects.iter(),
                instances
                    .values()
                    .map(|instance| (instance.world_aabb(), instance.objects().iter())),
                false,
                None,
                &mut off,
            );
            let individual = select_render_objects(
                objects.iter(),
                instances
                    .values()
                    .map(|instance| (instance.world_aabb(), instance.objects().iter())),
                false,
                Some(&frustum),
                &mut flat,
            );
            let hierarchical = select_render_objects(
                objects.iter(),
                instances
                    .values()
                    .map(|instance| (instance.world_aabb(), instance.objects().iter())),
                true,
                Some(&frustum),
                &mut hier,
            );
            assert_eq!(off.candidates, 7);
            assert_eq!(flat.primitive_tests, 7);
            assert_eq!(hier.aggregate_tests, 1);
            assert_eq!(all.len(), 7);
            assert!(individual.len() < all.len());
            assert_eq!(individual.len(), hierarchical.len());
            assert!(
                individual
                    .iter()
                    .zip(&hierarchical)
                    .all(|(a, b)| std::ptr::eq(*a, *b))
            );
            assert!(hier.primitive_tests < flat.primitive_tests);
            let reference = render_selected_pixels(
                &device,
                &queue,
                &pipeline,
                &lighting_binding,
                &shadows,
                &all,
                None,
            )
            .await;
            assert!(
                reference
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| *pixel != [255, 0, 255, 255])
            );
            assert_eq!(
                reference,
                render_selected_pixels(
                    &device,
                    &queue,
                    &pipeline,
                    &lighting_binding,
                    &shadows,
                    &individual,
                    None
                )
                .await
            );
            assert_eq!(
                reference,
                render_selected_pixels(
                    &device,
                    &queue,
                    &pipeline,
                    &lighting_binding,
                    &shadows,
                    &hierarchical,
                    None,
                )
                .await
            );
        }
        assert!(scope.pop().await.is_none());
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn instanced_batches_preserve_resources_and_offscreen_pixels() {
    use crate::{
        geometry::{QUAD_INDICES, QUAD_VERTICES},
        instance_buffer::InstanceBuffer,
        lighting::{LightingBinding, SceneLighting},
        mesh::Mesh,
        model::checked_normal_matrix,
        pipeline::{create_instanced_pipeline, create_mesh_pipeline},
        render_batch::RenderBatchBuilder,
        render_object::RenderObject,
        sampler::TextureSampler,
        shader::create_mesh_shader,
        uniform::{CameraBinding, CameraUniform, TransformBinding},
    };
    use glam::Mat4;

    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let transform_layout = TransformBinding::create_layout(&device);
        let camera_layout = CameraUniform::create_layout(&device);
        let material_layout = MaterialBinding::create_layout(&device);
        let lighting_layout = LightingBinding::create_layout(&device);
        let lighting = SceneLighting::default();
        let light = LightingBinding::new(&device, &lighting_layout, lighting);
        light.update(&queue, lighting, [0.0, 0.0, 5.0]);
        let camera = CameraBinding::new(&device, &camera_layout);
        let shader = create_mesh_shader(&device);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let shadows = crate::ShadowBinding::disabled(&device, &queue).unwrap();
        let reference = create_mesh_pipeline(
            &device,
            &shader,
            format,
            &transform_layout,
            &lighting_layout,
            &material_layout,
            shadows.sampling_layout(),
        );
        let instanced = create_instanced_pipeline(
            &device,
            &shader,
            format,
            &camera_layout,
            &lighting_layout,
            &material_layout,
            shadows.sampling_layout(),
        );
        let mesh = Arc::new(Mesh::new(&device, &QUAD_VERTICES, &QUAD_INDICES).unwrap());
        let other_mesh = Arc::new(Mesh::new(&device, &QUAD_VERTICES, &QUAD_INDICES).unwrap());
        let texture = Arc::new(GpuTexture::white(&device, &queue));
        let sampler = Arc::new(TextureSampler::new(
            &device,
            wgpu::AddressMode::ClampToEdge,
            wgpu::AddressMode::ClampToEdge,
        ));
        let a = Arc::new(MaterialBinding::new(
            &device,
            &material_layout,
            Material::TOON,
            &texture,
            &sampler,
        ));
        let b = Arc::new(MaterialBinding::new(
            &device,
            &material_layout,
            Material::MATTE,
            &texture,
            &sampler,
        ));
        let objects: Vec<_> = [
            (-0.5, 0.5, &mesh, &a),
            (0.5, 0.5, &mesh, &b),
            (-0.5, -0.5, &mesh, &a),
            (0.5, -0.5, &other_mesh, &a),
        ]
        .into_iter()
        .map(|(x, y, mesh, material)| {
            let model = Mat4::from_cols_array_2d(&[
                [0.5, 0.0, 0.125, 0.0],
                [0.125, 0.5, 0.0, 0.0],
                [0.25, 0.0, 1.0, 0.0],
                [x, y, 0.5, 1.0],
            ]);
            RenderObject::with_affine_matrix(
                &device,
                &transform_layout,
                Arc::new(crate::lod::LodChain::single(Arc::clone(mesh))),
                Arc::clone(material),
                (model, checked_normal_matrix(model).unwrap()),
            )
        })
        .collect();
        let selected: Vec<_> = objects.iter().collect();
        let counts = (Arc::strong_count(&mesh), Arc::strong_count(&a));
        let mut builder = RenderBatchBuilder::default();
        let resolved: Vec<_> = selected.iter().map(|object| object.selected(0)).collect();
        assert!(builder.rebuild(&resolved));
        let ranges: Vec<_> = builder
            .batches()
            .iter()
            .map(|b| (b.representative, b.instances.clone()))
            .collect();
        assert_eq!(ranges, [(0, 0..2), (1, 2..3), (3, 3..4)]);
        for (data, index) in builder.instances().iter().zip([0, 2, 1, 3]) {
            let (model, normal) = objects[index].render_matrices();
            assert_eq!(data.model, model.to_cols_array_2d());
            assert_eq!(data.normal_matrix, normal.to_cols_array_2d());
        }
        assert_eq!(counts, (Arc::strong_count(&mesh), Arc::strong_count(&a)));
        let mut buffer = InstanceBuffer::default();
        assert_eq!(buffer.upload(&device, &queue, &[]), Some(0));
        assert!(buffer.buffer().is_none());
        assert_eq!(
            buffer.upload(&device, &queue, &builder.instances()[..1]),
            Some(128)
        );
        assert_eq!(buffer.capacity(), 1);
        assert_eq!(
            buffer.upload(&device, &queue, builder.instances()),
            Some(512)
        );
        assert_eq!(buffer.capacity(), 4);
        let previous_size = buffer.buffer().unwrap().size();
        assert_eq!(
            buffer.upload(&device, &queue, &builder.instances()[..2]),
            Some(256)
        );
        assert_eq!(buffer.capacity(), 4);
        assert_eq!(buffer.buffer().unwrap().size(), previous_size);
        assert_eq!(buffer.upload(&device, &queue, &[]), Some(0));
        assert_eq!(buffer.capacity(), 4);
        let expected = render_selected_pixels(
            &device, &queue, &reference, &light, &shadows, &selected, None,
        )
        .await;
        let actual = render_selected_pixels(
            &device,
            &queue,
            &instanced,
            &light,
            &shadows,
            &selected,
            Some(&camera),
        )
        .await;
        assert_eq!(expected.len(), actual.len());
        for (x, y) in [(16, 16), (48, 16), (16, 48), (48, 48)] {
            let offset = (y * 64 + x) * 4;
            assert_ne!(&expected[offset..offset + 4], &[255, 0, 255, 255]);
        }
        for (left, right) in expected.iter().zip(&actual) {
            assert!(left.abs_diff(*right) <= 1, "Offscreen pixel mismatch");
        }
        assert!(builder.rebuild(&[objects[1].selected(0), objects[0].selected(0)]));
        assert_eq!(builder.batches().len(), 2);
        assert_eq!(builder.batches()[0].representative, 0);
        assert_eq!(builder.instances().len(), 2);
        assert!(builder.rebuild(&[]));
        assert!(builder.batches().is_empty());
        assert!(builder.instances().is_empty());
        assert_eq!(counts, (Arc::strong_count(&mesh), Arc::strong_count(&a)));
        assert!(scope.pop().await.is_none());
    });
}
