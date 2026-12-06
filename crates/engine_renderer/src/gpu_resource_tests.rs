use std::sync::Arc;

use crate::material::{Material, MaterialBinding};
use crate::resource_cache::ResourceCache;
use crate::sampler::SamplerConfig;
use crate::texture::GpuTexture;

async fn create_test_device() -> (wgpu::Device, wgpu::Queue) {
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
