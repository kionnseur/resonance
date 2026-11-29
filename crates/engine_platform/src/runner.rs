use std::num::NonZeroU32;
use std::time::{Duration, Instant};

use engine_core::time::{Clock, FixedTimeStep, FrameStats};

use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

use crate::{application::Application, config::WindowConfig};

pub struct Runner<A: Application> {
    app: A,
    config: WindowConfig,

    window: Option<Window>,

    clock: Clock,
    timestep: FixedTimeStep,

    frame_stats: FrameStats,
    next_redraw: Instant,
}

impl<A: Application> Runner<A> {
    pub fn new(app: A, config: WindowConfig) -> Self {
        Self {
            app,
            config,

            window: None,

            clock: Clock::new(),
            timestep: FixedTimeStep::new(NonZeroU32::new(60).unwrap()),

            frame_stats: FrameStats::default(),
            next_redraw: Instant::now(),
        }
    }

    pub fn run(mut self) {
        let event_loop = EventLoop::new().expect("Failed to create event loop");

        event_loop.set_control_flow(ControlFlow::Wait);

        event_loop.run_app(&mut self).expect("Application error");
    }
}

impl<A: Application> ApplicationHandler for Runner<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let attributes = Window::default_attributes()
            .with_title(&self.config.title)
            .with_inner_size(LogicalSize::new(self.config.width, self.config.height))
            .with_resizable(self.config.resizable);

        let window = event_loop
            .create_window(attributes)
            .expect("Failed to create window");

        let size = window.inner_size();

        self.window = Some(window);

        self.app.on_start();
        self.app.on_resize(size.width, size.height);

        self.clock = Clock::new();
        self.next_redraw = Instant::now();

        println!("[Engine] Window created");
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self.window.as_ref().map(Window::id) != Some(window_id) {
            return;
        }

        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }

            WindowEvent::Resized(size) => {
                self.app.on_resize(size.width, size.height);
            }

            WindowEvent::RedrawRequested => {
                self.update_frame();
            }

            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            let now = Instant::now();

            if now >= self.next_redraw {
                window.request_redraw();

                self.next_redraw = now + Duration::from_millis(16);
            }

            event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_redraw));
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.app.on_shutdown();
    }
}

impl<A: Application> Runner<A> {
    fn update_frame(&mut self) {
        let delta = self.clock.update();

        self.timestep
            .accumulate(delta.min(Duration::from_millis(250)));

        let mut steps = 0;

        while steps < 8 && self.timestep.consume_step() {
            self.app.on_fixed_update(self.timestep.step());

            steps += 1;
        }

        let alpha = self.timestep.alpha().clamp(0.0, 1.0);

        self.app.on_render(alpha);

        self.update_fps(delta);
    }

    fn update_fps(&mut self, delta: Duration) {
        self.frame_stats.update(delta);

        if self.frame_stats.elapsed() >= Duration::from_secs(1) {
            if let Some(fps) = self.frame_stats.fps()
                && let Some(window) = &self.window
            {
                window.set_title(&format!("{} | {:.0} FPS", self.config.title, fps,));
            }

            self.frame_stats.reset();
        }
    }
}
