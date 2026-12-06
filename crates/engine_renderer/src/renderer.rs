use crate::camera::Camera;
use crate::demo_scene::create_demo_scene;
use crate::depth::DepthBuffer;
use crate::lighting::{AmbientLight, DirectionalLight, LightingBinding, SceneLighting};
use crate::material::MaterialBinding;
use crate::render_object::RenderObject;
use crate::resource_cache::ResourceCache;
use crate::sampler::SamplerConfig;
use crate::uniform::TransformBinding;

use crate::pipeline::create_mesh_pipeline;
use crate::shader::create_mesh_shader;
use std::time::Instant;

use crate::RenderOutcome;
use crate::RenderStats;
use crate::surface::{ResizeAction, resize_action};
use std::sync::Arc;
use wgpu::CurrentSurfaceTexture;

use wgpu::{Adapter, Device, Queue, Surface};
use winit::window::Window;

use crate::RendererError;
use wgpu::{PresentMode, SurfaceConfiguration};
// const DEMO_TEXTURE_PATH: Option<&str> = None;
const DEMO_TEXTURE_PATH: Option<&str> = Some("assets/textures/uv_test.png");
const DEMO_ADDRESS_MODE_U: wgpu::AddressMode = wgpu::AddressMode::Repeat;

const DEMO_ADDRESS_MODE_V: wgpu::AddressMode = wgpu::AddressMode::Repeat;
const DEMO_MAG_FILTER: wgpu::FilterMode = wgpu::FilterMode::Linear;

const DEMO_MIN_FILTER: wgpu::FilterMode = wgpu::FilterMode::Linear;
const DEMO_MIPMAP_FILTER: wgpu::MipmapFilterMode = wgpu::MipmapFilterMode::Linear;

const DEMO_USE_MIPMAPS: bool = true;
pub struct Renderer {
    instance: wgpu::Instance,
    window: Arc<Window>,

    surface: Surface<'static>,
    adapter: Adapter,
    device: Device,
    queue: Queue,

    mesh_shader: wgpu::ShaderModule,
    mesh_pipeline: wgpu::RenderPipeline,

    camera: Camera,
    depth_buffer: DepthBuffer,

    transform_layout: wgpu::BindGroupLayout,
    lighting_layout: wgpu::BindGroupLayout,
    lighting_binding: LightingBinding,
    scene_lighting: SceneLighting,
    material_layout: wgpu::BindGroupLayout,

    objects: Vec<RenderObject>,
    animation_start: Instant,

    config: SurfaceConfiguration,
    surface_ready: bool,
    stats: RenderStats,
    resource_cache: ResourceCache,
}

impl Renderer {
    pub async fn new(window: Arc<Window>) -> Result<Self, RendererError> {
        // 1. Initialize graphics backends.
        let instance = wgpu::Instance::default();

        // 2. Create the presentation surface.
        let size = window.inner_size();
        let surface = instance.create_surface(Arc::clone(&window))?;

        // 3. Select a compatible graphics adapter.
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                apply_limit_buckets: false,
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await?;

        // 4. Request the logical device and queue.
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("Resonance Graphics Device"),

                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),

                ..Default::default()
            })
            .await?;

        let mesh_shader = create_mesh_shader(&device);

        let config = Self::create_surface_config(&surface, &adapter, size.width, size.height)?;

        let depth_buffer = DepthBuffer::new(&device, config.width, config.height);

        let surface_ready = size.width > 0 && size.height > 0;

        let transform_layout = TransformBinding::create_layout(&device);

        let lighting_layout = LightingBinding::create_layout(&device);

        let scene_lighting = SceneLighting {
            ambient: AmbientLight {
                color: [1.0, 1.0, 1.0],
                intensity: 0.3,
            },

            directional: DirectionalLight::new([-1.0, -2.0, -1.0], [1.0, 1.0, 1.0], 0.7),
        };

        let material_layout = MaterialBinding::create_layout(&device);

        // Initialize the renderer resource cache.
        let mut resource_cache = ResourceCache::new();

        // Configure material texture sampling.
        let sampler_config = SamplerConfig {
            address_mode_u: DEMO_ADDRESS_MODE_U,
            address_mode_v: DEMO_ADDRESS_MODE_V,

            mag_filter: DEMO_MAG_FILTER,
            min_filter: DEMO_MIN_FILTER,

            mipmap_filter: DEMO_MIPMAP_FILTER,

            lod_max_clamp: if DEMO_USE_MIPMAPS { 32 } else { 0 },
        };

        // Create the scene using shared resources.
        let objects = create_demo_scene(
            &device,
            &queue,
            &transform_layout,
            &material_layout,
            &mut resource_cache,
            DEMO_TEXTURE_PATH,
            sampler_config,
        )?;

        // Create the mesh pipeline.
        let mesh_pipeline = create_mesh_pipeline(
            &device,
            &mesh_shader,
            config.format,
            &transform_layout,
            &lighting_layout,
            &material_layout,
        );

        if surface_ready {
            surface.configure(&device, &config);
        }
        let lighting_binding = LightingBinding::new(&device, &lighting_layout, scene_lighting);

        // 5. Build the renderer.
        Ok(Self {
            camera: Camera::new(),
            instance,
            window,
            surface,
            adapter,
            device,
            queue,
            mesh_shader,
            mesh_pipeline,
            transform_layout,
            lighting_layout,
            lighting_binding,
            scene_lighting,
            material_layout,
            objects,
            animation_start: Instant::now(),
            config,
            surface_ready,
            stats: RenderStats::default(),
            depth_buffer,
            resource_cache,
        })
    }

    pub fn surface(&self) -> &Surface<'static> {
        &self.surface
    }
    pub fn set_ambient_light(&mut self, color: [f32; 3], intensity: f32) {
        assert!(
            color
                .iter()
                .all(|component| { component.is_finite() && (0.0..=1.0).contains(component) }),
            "Ambient color components must be finite and in [0, 1]"
        );

        assert!(
            intensity.is_finite() && intensity >= 0.0,
            "Ambient intensity must be finite and non-negative"
        );

        self.scene_lighting.ambient = AmbientLight { color, intensity };
    }

    pub fn set_directional_light(&mut self, direction: [f32; 3], color: [f32; 3], intensity: f32) {
        self.scene_lighting.directional = DirectionalLight::new(direction, color, intensity);
    }
    fn reconfigure_surface(&mut self) {
        let size = self.window.inner_size();

        if size.width == 0 || size.height == 0 {
            self.surface_ready = false;
            return;
        }

        self.config.width = size.width;
        self.config.height = size.height;

        self.surface.configure(&self.device, &self.config);

        self.depth_buffer
            .resize(&self.device, self.config.width, self.config.height);

        self.surface_ready = true;
    }
    fn recreate_surface(&mut self) -> Result<(), RendererError> {
        self.surface_ready = false;

        let size = self.window.inner_size();

        let surface = self.instance.create_surface(Arc::clone(&self.window))?;

        let config = Self::create_surface_config(&surface, &self.adapter, size.width, size.height)?;

        let surface_ready = size.width > 0 && size.height > 0;

        // Rebuild the pipeline only if the target format changes.
        let new_pipeline = if config.format != self.config.format {
            Some(create_mesh_pipeline(
                &self.device,
                &self.mesh_shader,
                config.format,
                &self.transform_layout,
                &self.lighting_layout,
                &self.material_layout,
            ))
        } else {
            None
        };

        if surface_ready {
            surface.configure(&self.device, &config);
        }

        self.surface = surface;
        self.config = config;
        self.depth_buffer
            .resize(&self.device, self.config.width, self.config.height);
        if let Some(pipeline) = new_pipeline {
            self.mesh_pipeline = pipeline;
        }

        self.surface_ready = surface_ready;

        Ok(())
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        let action = resize_action(
            self.config.width,
            self.config.height,
            width,
            height,
            self.surface_ready,
        );

        match action {
            ResizeAction::Suspend => {
                self.surface_ready = false;
            }

            ResizeAction::Unchanged => {}

            ResizeAction::Reconfigure => {
                self.config.width = width;
                self.config.height = height;

                self.surface.configure(&self.device, &self.config);

                self.depth_buffer.resize(&self.device, width, height);

                self.surface_ready = true;
            }
        }
    }
    pub fn adapter(&self) -> &Adapter {
        &self.adapter
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    pub fn queue(&self) -> &Queue {
        &self.queue
    }
    fn create_surface_config(
        surface: &Surface<'static>,
        adapter: &Adapter,
        width: u32,
        height: u32,
    ) -> Result<SurfaceConfiguration, RendererError> {
        let capabilities = surface.get_capabilities(adapter);

        let mut config = surface
            .get_default_config(adapter, width.max(1), height.max(1))
            .ok_or(RendererError::UnsupportedSurface)?;

        if let Some(format) = capabilities
            .formats
            .iter()
            .copied()
            .find(|format| format.has_srgb_suffix())
        {
            config.format = format;
        }

        config.present_mode = PresentMode::Fifo;
        config.desired_maximum_frame_latency = 2;

        Ok(config)
    }
    pub fn print_info(&self) {
        let info = self.adapter.get_info();
        let limits = self.device.limits();

        println!();
        println!("========== GPU INFORMATION ==========");

        println!("Name: {}", info.name);
        println!("Backend: {:?}", info.backend);
        println!("Device type: {:?}", info.device_type);

        println!("Driver: {}", info.driver);
        println!("Driver info: {}", info.driver_info);

        println!("Vendor ID: {:#06x}", info.vendor);
        println!("Device ID: {:#06x}", info.device);

        println!(
            "Max texture dimension 2D: {}",
            limits.max_texture_dimension_2d,
        );

        println!("Max buffer size: {} bytes", limits.max_buffer_size,);

        println!("Enabled features: {:?}", self.device.features(),);
        println!("Render objects: {}", self.objects.len());

        for (index, object) in self.objects.iter().enumerate() {
            let mesh = object.mesh();
            println!(
                "Object {}: {} vertices, {} indices",
                index + 1,
                mesh.vertex_count(),
                mesh.index_count(),
            );
            let local = mesh.bounds();
            println!(
                "  Local AABB: {:?} .. {:?}; sphere: {:?}, radius {:.3}",
                local.aabb.min, local.aabb.max, local.sphere.center, local.sphere.radius,
            );
            if let Some(world) = object.world_bounds() {
                println!(
                    "  World AABB: {:?} .. {:?}; sphere: {:?}, radius {:.3}",
                    world.aabb.min, world.aabb.max, world.sphere.center, world.sphere.radius,
                );
            } else {
                println!("  World bounds unavailable: invalid model matrix");
            }
        }
        self.print_resource_cache_info();
        println!("=====================================");
        println!();
    }
    pub fn print_resource_cache_info(&self) {
        let stats = self.resource_cache.stats();

        println!(
            "Texture cache: {} live, {} hits, {} misses",
            self.resource_cache.live_texture_count(),
            stats.texture_hits,
            stats.texture_misses,
        );

        println!(
            "Sampler cache: {} live, {} hits, {} misses",
            self.resource_cache.live_sampler_count(),
            stats.sampler_hits,
            stats.sampler_misses,
        );
        println!(
            "Mesh cache: {} live, {} hits, {} misses",
            self.resource_cache.live_mesh_count(),
            stats.mesh_hits,
            stats.mesh_misses,
        );
    }
    pub fn render(&mut self, clear_color: [f64; 4]) -> Result<RenderOutcome, RendererError> {
        let start = Instant::now();

        let result = self.render_internal(clear_color);

        let elapsed = start.elapsed();

        match &result {
            Ok(outcome) => {
                self.stats.record(*outcome, elapsed);
            }

            Err(_) => {
                self.stats.record_failure(elapsed);
            }
        }

        result
    }
    pub fn collect_unused_resources(&mut self) -> usize {
        self.resource_cache.collect_unused()
    }

    fn render_internal(&mut self, clear_color: [f64; 4]) -> Result<RenderOutcome, RendererError> {
        if !self.surface_ready {
            return Ok(RenderOutcome::Skipped);
        }

        // 1. Acquire the current surface texture.

        let (frame, suboptimal) = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) => (frame, false),

            CurrentSurfaceTexture::Suboptimal(frame) => (frame, true),

            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => {
                return Ok(RenderOutcome::Skipped);
            }

            CurrentSurfaceTexture::Outdated => {
                self.reconfigure_surface();

                return Ok(RenderOutcome::Reconfigured);
            }

            CurrentSurfaceTexture::Lost => {
                self.recreate_surface()?;

                return Ok(RenderOutcome::SurfaceRecreated);
            }

            CurrentSurfaceTexture::Validation => {
                return Err(RendererError::SurfaceValidation);
            }
        };

        // 2. Create the texture view.

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        // 3. Create the command encoder.

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Main Command Encoder"),
            });
        // 1. Update the demo animation.
        let elapsed_seconds = self.animation_start.elapsed().as_secs_f32();

        if let Some(object) = self.objects.first_mut() {
            object.transform.rotation = glam::Quat::from_rotation_y(0.5 + elapsed_seconds * 0.7);
        }

        // 2. Compute the shared camera matrix.
        let view_projection = self
            .camera
            .view_projection_matrix(self.config.width, self.config.height);

        // 3. Upload shared lighting and camera data.
        self.lighting_binding.update(
            &self.queue,
            self.scene_lighting,
            self.camera.position().to_array(),
        );
        // 4. Upload each object's transformation.
        for object in &self.objects {
            object.update_uniform(&self.queue, view_projection);
        }
        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Main Render Pass"),

                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,

                    depth_slice: None,
                    resolve_target: None,

                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear_color[0],
                            g: clear_color[1],
                            b: clear_color[2],
                            a: clear_color[3],
                        }),

                        store: wgpu::StoreOp::Store,
                    },
                })],

                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: self.depth_buffer.view(),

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
            // Select the graphics pipeline.

            render_pass.set_pipeline(&self.mesh_pipeline);

            render_pass.set_bind_group(1, self.lighting_binding.bind_group(), &[]);

            for object in &self.objects {
                let mesh = object.mesh();
                render_pass.set_bind_group(0, object.bind_group(), &[]);

                render_pass.set_bind_group(2, object.material_bind_group(), &[]);

                mesh.draw(&mut render_pass);
            }
        }

        // 5. Submit the recorded commands.

        self.queue.submit([encoder.finish()]);

        drop(view);

        // 6. Present the rendered frame.

        self.queue.present(frame);

        // 7. Handle a suboptimal surface.

        if suboptimal {
            self.reconfigure_surface();

            if self.surface_ready {
                return Ok(RenderOutcome::PresentedAndReconfigured);
            }
        }

        Ok(RenderOutcome::Presented)
    }

    pub fn stats(&self) -> &RenderStats {
        &self.stats
    }

    pub fn reset_stats(&mut self) {
        self.stats.reset();
    }

    pub fn set_camera_orientation(&mut self, yaw: f32, pitch: f32) {
        self.camera.set_orientation(yaw, pitch);
    }

    pub fn move_camera(&mut self, movement: [f32; 3], distance: f32) {
        self.camera.move_local(movement, distance);
    }

    pub fn reset_camera(&mut self) {
        self.camera = Camera::new();
    }
}
