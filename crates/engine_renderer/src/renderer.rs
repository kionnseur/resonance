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

pub struct Renderer {
    instance: wgpu::Instance,
    window: Arc<Window>,

    surface: Surface<'static>,
    adapter: Adapter,
    device: Device,
    queue: Queue,

    config: SurfaceConfiguration,
    surface_ready: bool,
    stats: RenderStats,
}

impl Renderer {
    pub async fn new(window: Arc<Window>) -> Result<Self, RendererError> {
        // 1. Initialize graphics backends.
        let instance = wgpu::Instance::default();
        // 2. Create the presentation surface.
        let size = window.inner_size();
        let surface = instance.create_surface(Arc::clone(&window))?; // 3. Select a compatible graphics adapter.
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

        let config = Self::create_surface_config(&surface, &adapter, size.width, size.height)?;
        let surface_ready = size.width > 0 && size.height > 0;

        if surface_ready {
            surface.configure(&device, &config);
        }
        // 5. Build the renderer.
        Ok(Self {
            instance,
            window,
            surface,
            adapter,
            device,
            queue,
            config,
            surface_ready,
            stats: RenderStats::default(),
        })
    }

    pub fn surface(&self) -> &Surface<'static> {
        &self.surface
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

        self.surface_ready = true;
    }
    fn recreate_surface(&mut self) -> Result<(), RendererError> {
        self.surface_ready = false;

        let size = self.window.inner_size();

        let surface = self.instance.create_surface(Arc::clone(&self.window))?;

        let config = Self::create_surface_config(&surface, &self.adapter, size.width, size.height)?;

        let surface_ready = size.width > 0 && size.height > 0;

        if surface_ready {
            surface.configure(&self.device, &config);
        }

        self.surface = surface;
        self.config = config;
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
            .find(|format| format.is_srgb())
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

        println!("=====================================");
        println!();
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

    fn render_internal(&mut self, clear_color: [f64; 4]) -> Result<RenderOutcome, RendererError> {
        if !self.surface_ready {
            return Ok(RenderOutcome::Skipped);
        }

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

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Main Command Encoder"),
            });

        {
            let _render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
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

                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }

        self.queue.submit([encoder.finish()]);

        drop(view);

        self.queue.present(frame);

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
}
