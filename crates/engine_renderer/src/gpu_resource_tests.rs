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
    use crate::{
        animation::{LocalPose, Pose, Skeleton},
        gltf_import,
        model::ModelInstance,
        uniform::TransformBinding,
    };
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
        // A whole-pose update changes all nodes together without reallocating bindings.
        let mut locals = a.pose().locals().to_vec();
        locals[root] = LocalPose::Matrix(Mat4::from_translation(Vec3::Y * 3.0));
        let child = model
            .nodes()
            .iter()
            .position(|node| node.parent.is_some())
            .unwrap();
        locals[child] = LocalPose::Matrix(Mat4::from_translation(Vec3::Z));
        let candidate = Pose::from_locals(Arc::clone(model.skeleton()), locals).unwrap();
        a.set_pose(candidate).unwrap();
        assert_eq!(
            a.pose().local_matrices()[child],
            Mat4::from_translation(Vec3::Z)
        );
        assert_eq!(binding, std::ptr::from_ref(a.objects()[0].bind_group()));
        assert_eq!(b.objects()[0].world_bounds().unwrap(), original);
        let bounds = a.world_aabb();
        let globals = a.pose().globals().to_vec();
        let foreign = Arc::new(Skeleton::new(model.skeleton().nodes().to_vec()).unwrap());
        assert!(a.set_pose(Pose::new(foreign)).is_err());
        assert_eq!(a.pose().globals(), globals.as_slice());
        assert_eq!(a.world_aabb(), bounds);
        // A valid model-space pose can still overflow in world space.
        a.set_root(Mat4::from_scale(Vec3::splat(2.0))).unwrap();
        let bounds = a.world_aabb();
        let mut huge = a.pose().clone();
        huge.set_local(
            root,
            LocalPose::Matrix(Mat4::from_translation(Vec3::X * (f32::MAX * 0.75))),
        )
        .unwrap();
        assert!(a.set_pose(huge).is_err());
        assert_eq!(a.pose().globals(), globals.as_slice());
        assert_eq!(a.world_aabb(), bounds);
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
                object.object.bind_skin_stream(&mut pass);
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

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn animation_clock_and_instance_pose_commit_together() {
    use crate::{
        animation::{
            AnimationClip, AnimationPlayer, AnimationTrack, Interpolation, LocalPose, PlaybackMode,
            Skeleton, SkeletonNode, TrackValues,
        },
        lod::LodChain,
        model::{Model, ModelInstance, ModelPrimitive},
        uniform::TransformBinding,
    };
    use glam::{Mat4, Quat, Vec3};
    use std::time::Duration;

    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let layout = TransformBinding::create_layout(&device);
        let material_layout = MaterialBinding::create_layout(&device);
        let mut cache = ResourceCache::new();
        let mesh = cache.legacy_cube_mesh(&device).unwrap();
        let texture = cache.white_texture(&device, &queue);
        let sampler = cache.get_sampler(&device, SamplerConfig::default());
        let material = Arc::new(MaterialBinding::new(
            &device,
            &material_layout,
            Material::MATTE,
            &texture,
            &sampler,
        ));
        let skeleton = Arc::new(
            Skeleton::new(vec![SkeletonNode {
                source_index: 17,
                parent: None,
                local: LocalPose::Trs {
                    translation: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                },
            }])
            .unwrap(),
        );
        let model = Arc::new(
            Model::with_skeleton(
                Arc::clone(&skeleton),
                vec![ModelPrimitive {
                    lod: Arc::new(LodChain::single(mesh)),
                    material,
                    node: 0,
                }],
            )
            .unwrap(),
        );
        assert_eq!(model.nodes()[0].source_index, 17);
        assert_eq!(model.nodes()[0].local, Mat4::IDENTITY);
        let make_clip = |skeleton, end| {
            Arc::new(
                AnimationClip::new(
                    skeleton,
                    None,
                    vec![
                        AnimationTrack::new(
                            0,
                            vec![0.0, 2.0],
                            TrackValues::Translation(vec![Vec3::ZERO, end]),
                            Interpolation::Linear,
                        )
                        .unwrap(),
                    ],
                )
                .unwrap(),
            )
        };
        let clip = make_clip(Arc::clone(&skeleton), Vec3::X * 4.0);
        let mut a =
            ModelInstance::new(&device, &layout, Arc::clone(&model), Mat4::IDENTITY).unwrap();
        let mut b = ModelInstance::new(&device, &layout, model, Mat4::IDENTITY).unwrap();
        let mut player_a = AnimationPlayer::new(Arc::clone(&clip), PlaybackMode::Once);
        let mut player_b = AnimationPlayer::new(clip, PlaybackMode::Once);
        let binding = std::ptr::from_ref(a.objects()[0].bind_group());
        let original = a.objects()[0].world_bounds().unwrap();
        a.update_animation(&mut player_a, |p| p.advance(Duration::from_secs(1)))
            .unwrap();
        b.update_animation(&mut player_b, |p| p.seek(0.5)).unwrap();
        assert_eq!(player_a.time(), 1.0);
        assert_eq!(player_b.time(), 0.5);
        assert_eq!(a.pose().globals()[0], Mat4::from_translation(Vec3::X * 2.0));
        assert_eq!(b.pose().globals()[0], Mat4::from_translation(Vec3::X));
        assert!(std::ptr::eq(a.objects()[0].mesh(), b.objects()[0].mesh()));
        let moved = a.objects()[0].world_bounds().unwrap();
        assert!((moved.aabb.min[0] - original.aabb.min[0] - 2.0).abs() < 1e-5);
        assert_eq!(binding, std::ptr::from_ref(a.objects()[0].bind_group()));

        // The new pose is valid in model space, but not with this world root.
        a.set_root(Mat4::from_scale(Vec3::splat(2.0))).unwrap();
        let before = a.pose().globals().to_vec();
        let bounds = a.world_aabb();
        let huge = make_clip(Arc::clone(&skeleton), Vec3::X * (f32::MAX * 0.75));
        assert!(huge.sample(2.0).is_ok());
        let mut player = AnimationPlayer::new(huge, PlaybackMode::Once);
        assert!(a.update_animation(&mut player, |p| p.seek(2.0)).is_err());
        assert_eq!(player.time(), 0.0);
        assert_eq!(a.pose().globals(), before.as_slice());
        assert_eq!(a.world_aabb(), bounds);
        assert_eq!(binding, std::ptr::from_ref(a.objects()[0].bind_group()));
        let foreign = Arc::new(Skeleton::new(skeleton.nodes().to_vec()).unwrap());
        let mut unrelated = AnimationPlayer::new(make_clip(foreign, Vec3::Y), PlaybackMode::Once);
        assert!(matches!(
            a.update_animation(&mut unrelated, |p| p.seek(1.0)),
            Err(crate::RendererError::Animation(
                crate::animation::AnimationError::SkeletonMismatch
            ))
        ));
        assert_eq!(unrelated.time(), 0.0);
        assert_eq!(a.pose().globals(), before.as_slice());
        for object in a.objects().iter().chain(b.objects()) {
            object.update_uniform(&queue, Mat4::IDENTITY);
        }
        queue.submit([]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        assert!(scope.pop().await.is_none());
    });
}

#[test]
#[ignore = "Requires a compatible GPU adapter"]
fn imported_skin_uses_independent_gpu_palettes() {
    use crate::{gltf_import, model::ModelInstance, uniform::TransformBinding};
    use glam::{Mat4, Vec3};

    pollster::block_on(async {
        let (device, queue) = create_test_device().await;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut cache = ResourceCache::new();
        let material_layout = MaterialBinding::create_layout(&device);
        let layout = TransformBinding::create_layout(&device);
        let skin_layout = crate::skinning::create_layout(&device);
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/models/chapter12_skin_fixture.glb");
        let model = Arc::new(
            gltf_import::load(&device, &queue, &material_layout, &mut cache, &path).unwrap(),
        );
        let animation = model.imported_animation().unwrap();
        assert!(animation.has_skinning());
        assert!(ModelInstance::new(&device, &layout, Arc::clone(&model), Mat4::IDENTITY).is_err());
        let root = Mat4::from_scale_rotation_translation(
            Vec3::splat(0.35),
            glam::Quat::IDENTITY,
            Vec3::new(-0.75, -0.5, 0.5),
        );
        let mut a = ModelInstance::with_skin_layout(
            &device,
            &layout,
            Some(&skin_layout),
            Arc::clone(&model),
            root,
        )
        .unwrap();
        let mut b = ModelInstance::with_skin_layout(
            &device,
            &layout,
            Some(&skin_layout),
            Arc::clone(&model),
            root,
        )
        .unwrap();
        let index = animation
            .primitives()
            .iter()
            .position(|p| p.skinning.is_some())
            .unwrap();
        let original = b.pose().globals().to_vec();
        let original_bounds = b.objects()[index].world_bounds().unwrap();
        assert!(a.world_aabb().is_some());
        assert!(a.take_bounds_work().model_rebuilds > 0);
        assert!(b.take_bounds_work().model_rebuilds > 0);
        let pose = animation.clips()[0].sample(1.0).unwrap();
        a.set_pose(pose.clone()).unwrap();
        assert_eq!(a.objects()[index].render_matrices().0, root);
        assert_ne!(a.objects()[index].world_bounds().unwrap(), original_bounds);
        assert!(a.world_aabb().is_some());
        assert_eq!(b.objects()[index].world_bounds().unwrap(), original_bounds);
        assert_eq!(b.pose().globals(), original.as_slice());
        let work = a.take_bounds_work();
        assert!(work.model_rebuilds > 0 && work.joint_boxes > 0);
        a.set_pose(pose).unwrap();
        assert_eq!(a.take_bounds_work().model_rebuilds, 0);
        assert_eq!(a.objects()[index].preview_lod(Mat4::IDENTITY, 64, 64), 0);
        assert_eq!(a.objects()[index].shadow_lod(Mat4::IDENTITY, 64), 0);
        assert!(!a.objects()[index].has_lod_alternatives());
        let (writes, bytes) = a.upload_palettes(&queue);
        assert!(writes > 0 && bytes >= 128);
        assert_eq!(a.upload_palettes(&queue), (0, 0));
        let lighting_layout = crate::lighting::LightingBinding::create_layout(&device);
        let lighting = crate::lighting::LightingBinding::new(
            &device,
            &lighting_layout,
            crate::lighting::SceneLighting::default(),
        );
        let shadows = crate::ShadowBinding::disabled(&device, &queue).unwrap();
        let shader = crate::shader::create_skin_shader(&device);
        let pipeline = crate::pipeline::create_skinned_pipeline(
            &device,
            &shader,
            wgpu::TextureFormat::Rgba8Unorm,
            [
                &skin_layout,
                &lighting_layout,
                &material_layout,
                shadows.sampling_layout(),
            ],
        );
        let pa = render_resolved_pixels(
            &device,
            &queue,
            &pipeline,
            &lighting,
            &shadows,
            &[a.objects()[index].selected(0)],
            None,
        )
        .await;
        let pb = render_resolved_pixels(
            &device,
            &queue,
            &pipeline,
            &lighting,
            &shadows,
            &[b.objects()[index].selected(0)],
            None,
        )
        .await;
        assert_ne!(pa, pb, "Different poses must produce different pixels");
        let root_b = Mat4::from_scale_rotation_translation(
            Vec3::splat(0.35),
            glam::Quat::IDENTITY,
            Vec3::new(0.15, -0.5, 0.5),
        );
        b.set_root(root_b).unwrap();
        assert_eq!(b.upload_palettes(&queue), (0, 0));
        assert_ne!(b.objects()[index].world_bounds().unwrap(), original_bounds);
        let work = b.take_bounds_work();
        assert_eq!(work.model_rebuilds, 0);
        assert_eq!(work.joint_boxes, 0);
        assert!(work.world_rebuilds > 0);

        // CPU reference from the same imported geometry, independent of the GPU shader.
        let (document, buffers, _) = gltf::import(&path).unwrap();
        let decoded = crate::gltf_animation::decode_scene(&document, &buffers).unwrap();
        let source = &animation.primitives()[index];
        let source_skin = source.skinning.as_ref().unwrap();
        let data = &decoded.meshes[&(source.source_mesh, source.source_primitive)];
        let reference = |instance: &ModelInstance, root: Mat4| {
            let palette = animation.skins()[source_skin.skin]
                .skin
                .compute_palette(instance.pose())
                .unwrap();
            let vertices = data
                .vertices()
                .iter()
                .zip(source_skin.geometry.vertices())
                .map(|(vertex, influence)| {
                    let mut vertex = *vertex;
                    let mut matrix = Mat4::ZERO;
                    for (&joint, &weight) in influence.joints.iter().zip(&influence.weights) {
                        matrix += palette[usize::from(joint)] * weight;
                    }
                    vertex.position = (matrix * Vec3::from_array(vertex.position).extend(1.0))
                        .truncate()
                        .to_array();
                    vertex.normal = (glam::Mat3::from_mat4(matrix).inverse().transpose()
                        * Vec3::from_array(vertex.normal))
                    .normalize()
                    .to_array();
                    vertex
                })
                .collect();
            let indices = match data.indices() {
                crate::mesh_data::MeshIndices::U16(indices) => {
                    indices.iter().copied().map(u32::from).collect()
                }
                crate::mesh_data::MeshIndices::U32(indices) => indices.clone(),
            };
            let mesh_data = crate::mesh_data::MeshData::new(vertices, indices).unwrap();
            let mesh = Arc::new(crate::mesh::Mesh::from_data(&device, &mesh_data).unwrap());
            crate::render_object::RenderObject::with_affine_matrix(
                &device,
                &layout,
                Arc::new(crate::lod::LodChain::single(mesh)),
                instance.objects()[index].shared_material(),
                (root, crate::model::checked_normal_matrix(root).unwrap()),
            )
        };
        let cpu_a = reference(&a, root);
        let cpu_b = reference(&b, root_b);
        let static_shader = crate::shader::create_mesh_shader(&device);
        let static_pipeline = crate::pipeline::create_mesh_pipeline(
            &device,
            &static_shader,
            wgpu::TextureFormat::Rgba8Unorm,
            &layout,
            &lighting_layout,
            &material_layout,
            shadows.sampling_layout(),
        );
        let gpu_pixels = render_resolved_pixels(
            &device,
            &queue,
            &pipeline,
            &lighting,
            &shadows,
            &[
                a.objects()[index].selected(0),
                b.objects()[index].selected(0),
            ],
            None,
        )
        .await;
        let cpu_pixels = render_resolved_pixels(
            &device,
            &queue,
            &static_pipeline,
            &lighting,
            &shadows,
            &[cpu_a.selected(0), cpu_b.selected(0)],
            None,
        )
        .await;
        // Ignore small color roundoff and allow a few raster-edge differences.
        let differing = gpu_pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(cpu_pixels.as_chunks::<4>().0.iter())
            .filter(|(a, b)| a.iter().zip(*b).any(|(&x, &y)| x.abs_diff(y) > 2))
            .count();
        let covered = cpu_pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| **pixel != [255, 0, 255, 255])
            .count();
        assert!(covered > 100, "CPU reference must cover visible pixels");
        assert!(
            differing <= 12,
            "GPU and CPU reference differ at {differing} pixels"
        );

        // Record the real depth pass, followed by a receiver in the same submission.
        // Two animated instances use different palettes, two rigid casters share a mesh.
        use crate::{
            ShadowBias, ShadowCamera, ShadowFilter, ShadowVolume, SubmissionPath,
            lighting::{AmbientLight, DirectionalLight, SceneLighting},
            shadow::{ShadowDrawOptions, ShadowPass},
        };
        let light = ShadowCamera::new(
            -Vec3::Z,
            ShadowVolume::new(Vec3::ZERO, 2.0, 2.0, 1.0, 7.0).unwrap(),
        )
        .unwrap();
        let mut depth = ShadowPass::new(
            &device,
            &light,
            64,
            shadows.sampling_layout(),
            Some(&skin_layout),
            ShadowBias::ZERO,
        )
        .unwrap();
        // Exercise rebuilding all depth pipelines without reallocating instance palettes.
        depth.set_bias(&device, ShadowBias::default());
        depth.set_bias(&device, ShadowBias::ZERO);
        let scene = SceneLighting {
            ambient: AmbientLight {
                color: [1.0; 3],
                intensity: 0.2,
            },
            directional: DirectionalLight::new([0.0, 0.0, -1.0], [1.0; 3], 0.8),
        };
        lighting.update(&queue, scene, [0.0, 0.0, 5.0]);
        let white = cache.white_texture(&device, &queue);
        let sampler = cache.get_sampler(&device, SamplerConfig::default());
        let material = Arc::new(MaterialBinding::new(
            &device,
            &material_layout,
            Material::MATTE,
            &white,
            &sampler,
        ));
        let quad = Arc::new(crate::lod::LodChain::single(
            cache.quad_mesh(&device, 1.0, 1.0).unwrap(),
        ));
        let make_quad = |scale, position| {
            let matrix =
                Mat4::from_scale_rotation_translation(scale, glam::Quat::IDENTITY, position);
            crate::render_object::RenderObject::with_affine_matrix(
                &device,
                &layout,
                Arc::clone(&quad),
                Arc::clone(&material),
                (matrix, crate::model::checked_normal_matrix(matrix).unwrap()),
            )
        };
        let receiver = make_quad(Vec3::new(1.9, 1.9, 1.0), Vec3::new(0.0, 0.0, 0.2));
        let rigid_a = make_quad(Vec3::new(0.2, 0.2, 1.0), Vec3::new(-0.5, 0.65, 0.6));
        let rigid_b = make_quad(Vec3::new(0.2, 0.2, 1.0), Vec3::new(0.5, 0.65, 0.6));
        let receivers = [receiver.selected(0)];
        let baseline = render_resolved_pixels(
            &device,
            &queue,
            &static_pipeline,
            &lighting,
            &shadows,
            &receivers,
            None,
        )
        .await;
        let gpu_casters = [
            a.objects()[index].selected(0),
            rigid_a.selected(0),
            b.objects()[index].selected(0),
            rigid_b.selected(0),
        ];
        let cpu_casters = [
            cpu_a.selected(0),
            rigid_a.selected(0),
            cpu_b.selected(0),
            rigid_b.selected(0),
        ];
        let skin_only = [
            a.objects()[index].selected(0),
            b.objects()[index].selected(0),
        ];
        let mut expected = Vec::new();
        for (casters, use_instances, cpu_reference) in [
            (cpu_casters.as_slice(), false, true),
            (gpu_casters.as_slice(), false, false),
            (gpu_casters.as_slice(), true, false),
        ] {
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Chapter 12.G mixed shadows"),
            });
            let stats = depth.record(
                &device,
                &queue,
                &mut encoder,
                &light,
                casters,
                ShadowDrawOptions {
                    instancing_enabled: use_instances,
                    filter: ShadowFilter::Hard,
                },
            );
            assert_eq!(stats.draw_calls, if use_instances { 3 } else { 4 });
            assert_eq!(stats.batches, u64::from(use_instances));
            assert_eq!(
                stats.path,
                if use_instances {
                    SubmissionPath::Instanced
                } else {
                    SubmissionPath::Reference
                }
            );
            assert_eq!(stats.gpu_writes, if use_instances { 4 } else { 5 });
            assert_eq!(
                stats.uploaded_bytes,
                if cpu_reference {
                    336
                } else if use_instances {
                    720
                } else {
                    592
                }
            );
            let pixels = render_resolved_pixels_in_encoder(
                (&device, &queue, encoder),
                &static_pipeline,
                &lighting,
                &depth.binding,
                &receivers,
                None,
            )
            .await;
            if cpu_reference {
                let darkened = pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(baseline.as_chunks::<4>().0.iter())
                    .filter(|(shadowed, lit)| shadowed[0].saturating_add(40) < lit[0])
                    .count();
                assert!(darkened > 70, "The CPU reference must cast visible shadows");
                expected = pixels;
            } else {
                let differences = pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(expected.as_chunks::<4>().0.iter())
                    .filter(|(a, b)| a.iter().zip(*b).any(|(&x, &y)| x.abs_diff(y) > 2))
                    .count();
                assert!(
                    differences <= 12,
                    "Skinned shadow reference differs at {differences} pixels"
                );
            }
        }
        // A frame containing only skinned draws is not an instancing failure.
        // Both actual skinned passes read the same palette in one submission.
        let mut encoder = device.create_command_encoder(&Default::default());
        let stats = depth.record(
            &device,
            &queue,
            &mut encoder,
            &light,
            &skin_only,
            ShadowDrawOptions {
                instancing_enabled: true,
                filter: ShadowFilter::Hard,
            },
        );
        assert_eq!(stats.path, SubmissionPath::Reference);
        assert_eq!(stats.draw_calls, 2);
        assert_eq!(stats.uploaded_bytes, 464);
        let same_frame = render_resolved_pixels_in_encoder(
            (&device, &queue, encoder),
            &pipeline,
            &lighting,
            &depth.binding,
            &skin_only,
            None,
        )
        .await;
        assert!(
            same_frame
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| **pixel != [255, 0, 255, 255])
                .count()
                > 100
        );
        assert_eq!(a.upload_palettes(&queue), (0, 0));
        assert_eq!(b.upload_palettes(&queue), (0, 0));

        // Update only A to the bind pose. B and the rigid casters stay unchanged.
        a.set_pose(animation.clips()[0].sample(0.0).unwrap())
            .unwrap();
        assert!(a.upload_palettes(&queue).0 > 0);
        assert_eq!(b.upload_palettes(&queue), (0, 0));
        let moved = [
            a.objects()[index].selected(0),
            rigid_a.selected(0),
            b.objects()[index].selected(0),
            rigid_b.selected(0),
        ];
        let mut encoder = device.create_command_encoder(&Default::default());
        depth.record(
            &device,
            &queue,
            &mut encoder,
            &light,
            &moved,
            ShadowDrawOptions {
                instancing_enabled: true,
                filter: ShadowFilter::Hard,
            },
        );
        let moved_pixels = render_resolved_pixels_in_encoder(
            (&device, &queue, encoder),
            &static_pipeline,
            &lighting,
            &depth.binding,
            &receivers,
            None,
        )
        .await;
        let changed = moved_pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(expected.as_chunks::<4>().0.iter())
            .filter(|(a, b)| a[0].abs_diff(b[0]) > 40)
            .count();
        assert!(
            changed > 20,
            "Changing only the animated pose must move its shadow"
        );
        assert_eq!(a.upload_palettes(&queue), (0, 0));
        let mut encoder = device.create_command_encoder(&Default::default());
        let stats = depth.record(
            &device,
            &queue,
            &mut encoder,
            &light,
            &[],
            ShadowDrawOptions {
                instancing_enabled: true,
                filter: ShadowFilter::Hard,
            },
        );
        assert_eq!(stats.path, SubmissionPath::Empty);
        assert_eq!(stats.draw_calls, 0);
        let cleared = render_resolved_pixels_in_encoder(
            (&device, &queue, encoder),
            &static_pipeline,
            &lighting,
            &depth.binding,
            &receivers,
            None,
        )
        .await;
        assert_eq!(
            cleared, baseline,
            "An empty pass must clear animated shadows"
        );

        // Preserve the historical clip crossfade and exercise the same pixel
        // references with a genuine two-clip tree as the crossfade target.
        use crate::animation::{
            AnimationClip, AnimationController, AnimationSource, AnimationState, AnimationTrack,
            BlendTree1D, BlendTreeNode, BlendTreeWeights, Condition, ControllerInputs,
            Interpolation, ParameterDefinition, ParameterId, ParameterValue, PlaybackMode, StateId,
            StateMachine, StateTransition, TrackValues, TransitionConfig,
        };
        let clip = &animation.clips()[0];
        let trigger = ParameterId(0);
        let blend_parameter = ParameterId(1);
        // The fixture contains one authored clip. Derive a constant clip from
        // its first keys without adding an asset or changing its skeleton.
        let rest_tracks = clip
            .tracks()
            .iter()
            .map(|track| {
                let values = match track.values() {
                    TrackValues::Translation(v) => TrackValues::Translation(vec![v[0]; 2]),
                    TrackValues::Rotation(v) => TrackValues::Rotation(vec![v[0]; 2]),
                    TrackValues::Scale(v) => TrackValues::Scale(vec![v[0]; 2]),
                };
                AnimationTrack::new(track.node(), vec![0.0, 2.0], values, Interpolation::Step)
                    .unwrap()
            })
            .collect();
        let rest = Arc::new(
            AnimationClip::new(
                Arc::clone(clip.skeleton()),
                Some("Fixture rest".into()),
                rest_tracks,
            )
            .unwrap(),
        );
        for composite in [false, true] {
            let (target_source, target_mode, expected_target) = if composite {
                let tree = Arc::new(
                    BlendTree1D::new(vec![
                        BlendTreeNode {
                            position: 0.0,
                            clip: Arc::clone(&rest),
                        },
                        BlendTreeNode {
                            position: 1.0,
                            clip: Arc::clone(clip),
                        },
                    ])
                    .unwrap(),
                );
                let expected_target = crate::animation::blend_poses(
                    &rest.sample(1.0).unwrap(),
                    &clip.sample(1.0).unwrap(),
                    0.5,
                )
                .unwrap();
                (
                    AnimationSource::BlendTree1D {
                        tree,
                        parameter: blend_parameter,
                    },
                    PlaybackMode::Loop,
                    expected_target,
                )
            } else {
                (
                    AnimationSource::Clip(Arc::clone(clip)),
                    PlaybackMode::Once,
                    clip.sample(1.0).unwrap(),
                )
            };
            let machine = Arc::new(
                StateMachine::new(
                    vec![
                        AnimationState {
                            name: "Rest".into(),
                            source: AnimationSource::Clip(Arc::clone(clip)),
                            mode: PlaybackMode::Once,
                            speed: 0.0,
                        },
                        AnimationState {
                            name: "Move".into(),
                            source: target_source,
                            mode: target_mode,
                            speed: 1.0,
                        },
                    ],
                    vec![
                        ParameterDefinition {
                            name: "move".into(),
                            default: ParameterValue::Trigger(false),
                        },
                        ParameterDefinition {
                            name: "blend".into(),
                            default: ParameterValue::Float(0.5),
                        },
                    ],
                    vec![StateTransition {
                        from: StateId(0),
                        to: StateId(1),
                        priority: 1,
                        conditions: vec![Condition::Trigger(trigger)],
                        config: TransitionConfig {
                            duration: std::time::Duration::from_secs(2),
                            ..TransitionConfig::default()
                        },
                    }],
                    StateId(0),
                )
                .unwrap(),
            );
            a.attach_controller(AnimationController::new(machine).unwrap())
                .unwrap();
            let (work, changed) = a
                .advance_controller(
                    std::time::Duration::from_secs(1),
                    ControllerInputs {
                        parameters: &[(trigger, ParameterValue::Trigger(true))],
                        ..ControllerInputs::default()
                    },
                )
                .unwrap();
            assert!(changed);
            assert_eq!(work.tree_blends, if composite { 2 } else { 0 });
            assert_eq!(work.blends - work.tree_blends, 1);
            assert_eq!(a.controller().unwrap().animation().progress(), 0.5);
            assert_eq!(a.pose().globals(), a.controller().unwrap().pose().globals());
            let expected_pose =
                crate::animation::blend_poses(&clip.sample(0.0).unwrap(), &expected_target, 0.5)
                    .unwrap();
            assert!(
                a.pose()
                    .globals()
                    .iter()
                    .zip(expected_pose.globals())
                    .all(|(a, b)| a.abs_diff_eq(*b, 1e-5))
            );
            assert!(a.upload_palettes(&queue).0 > 0);
            assert_eq!(b.upload_palettes(&queue), (0, 0));
            let cpu_blend = reference(&a, root);
            let actual_main = render_resolved_pixels(
                &device,
                &queue,
                &pipeline,
                &lighting,
                &shadows,
                &[a.objects()[index].selected(0)],
                None,
            )
            .await;
            let expected_main = render_resolved_pixels(
                &device,
                &queue,
                &static_pipeline,
                &lighting,
                &shadows,
                &[cpu_blend.selected(0)],
                None,
            )
            .await;
            assert!(
                expected_main
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| *pixel != [255, 0, 255, 255])
            );
            let differences = actual_main
                .as_chunks::<4>()
                .0
                .iter()
                .zip(expected_main.as_chunks::<4>().0.iter())
                .filter(|(a, b)| a.iter().zip(*b).any(|(&x, &y)| x.abs_diff(y) > 2))
                .count();
            assert!(
                differences <= 12,
                "Blended main pass differs at {differences} pixels"
            );
            let mut reference_encoder = device.create_command_encoder(&Default::default());
            depth.record(
                &device,
                &queue,
                &mut reference_encoder,
                &light,
                &[cpu_blend.selected(0)],
                ShadowDrawOptions {
                    instancing_enabled: false,
                    filter: ShadowFilter::Hard,
                },
            );
            let expected_shadow = render_resolved_pixels_in_encoder(
                (&device, &queue, reference_encoder),
                &static_pipeline,
                &lighting,
                &depth.binding,
                &receivers,
                None,
            )
            .await;
            assert_ne!(
                expected_shadow, baseline,
                "Blended CPU reference must cast a visible shadow"
            );
            let mut actual_encoder = device.create_command_encoder(&Default::default());
            depth.record(
                &device,
                &queue,
                &mut actual_encoder,
                &light,
                &[a.objects()[index].selected(0)],
                ShadowDrawOptions {
                    instancing_enabled: true,
                    filter: ShadowFilter::Hard,
                },
            );
            let actual_shadow = render_resolved_pixels_in_encoder(
                (&device, &queue, actual_encoder),
                &static_pipeline,
                &lighting,
                &depth.binding,
                &receivers,
                None,
            )
            .await;
            let differences = actual_shadow
                .as_chunks::<4>()
                .0
                .iter()
                .zip(expected_shadow.as_chunks::<4>().0.iter())
                .filter(|(a, b)| a.iter().zip(*b).any(|(&x, &y)| x.abs_diff(y) > 2))
                .count();
            assert!(
                differences <= 12,
                "Blended shadow pass differs at {differences} pixels"
            );
            let mut encoder = device.create_command_encoder(&Default::default());
            let selected = [a.objects()[index].selected(0)];
            depth.record(
                &device,
                &queue,
                &mut encoder,
                &light,
                &selected,
                ShadowDrawOptions {
                    instancing_enabled: true,
                    filter: ShadowFilter::Hard,
                },
            );
            let both_passes = render_resolved_pixels_in_encoder(
                (&device, &queue, encoder),
                &pipeline,
                &lighting,
                &depth.binding,
                &selected,
                None,
            )
            .await;
            assert!(
                both_passes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| *pixel != [255, 0, 255, 255])
            );
            assert_eq!(a.upload_palettes(&queue), (0, 0));
            let target = a.controller().unwrap().animation().target();
            if composite {
                let runtime = target.tree_runtime().unwrap();
                assert_eq!(runtime.phase(), 0.5);
                assert_eq!(
                    runtime.weights(),
                    BlendTreeWeights::Pair {
                        left: 0,
                        right: 1,
                        alpha: 0.5
                    }
                );
            } else {
                assert_eq!(target.player().unwrap().time(), 1.0);
            }
            assert!(a.detach_controller().is_some());
        }

        // The real selector must keep camera and light visibility independent.
        // Move the entire model out of the camera's identity clip volume.
        let far_root = Mat4::from_translation(Vec3::new(100.0, 0.0, 0.0)) * root;
        a.set_root(far_root).unwrap();
        assert_eq!(a.upload_palettes(&queue), (0, 0));
        let camera_frustum = crate::Frustum::from_view_projection(Mat4::IDENTITY).unwrap();
        let light_frustum = crate::Frustum::from_view_projection(Mat4::from_translation(
            Vec3::new(-100.0, 0.0, 0.0),
        ))
        .unwrap();
        let no_objects: &[crate::render_object::RenderObject] = &[];
        for hierarchical in [false, true] {
            let mut stats = crate::VisibilityStats::default();
            let selected = crate::renderer::select_render_objects(
                no_objects.iter(),
                std::iter::once((a.world_aabb(), a.objects().iter())),
                hierarchical,
                Some(&camera_frustum),
                &mut stats,
            );
            assert!(selected.is_empty());
            let selected = crate::renderer::select_render_objects(
                no_objects.iter(),
                std::iter::once((a.world_aabb(), a.objects().iter())),
                hierarchical,
                Some(&light_frustum),
                &mut stats,
            );
            assert!(selected.iter().any(|object| object.is_skinned()));
        }
        // Uncertain bounds must not become stale or cull the animated geometry.
        a.set_root(Mat4::from_translation(Vec3::new(1.0e36, 0.0, 0.0)))
            .unwrap();
        assert!(a.objects()[index].world_bounds().is_none());
        assert!(a.world_aabb().is_none());
        let selected = crate::renderer::select_render_objects(
            no_objects.iter(),
            std::iter::once((a.world_aabb(), a.objects().iter())),
            true,
            Some(&camera_frustum),
            &mut crate::VisibilityStats::default(),
        );
        assert!(selected.iter().any(|object| object.is_skinned()));
        a.set_root(root).unwrap();
        assert!(a.objects()[index].world_bounds().is_some());
        assert!(a.world_aabb().is_some());
        queue.submit([]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        assert!(scope.pop().await.is_none());
    });
}
