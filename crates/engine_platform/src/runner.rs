use crate::input_mapping::map_key;
use crate::input_mapping::map_mouse_button;
use engine_core::input::InputState;
use engine_core::time::{Clock, FixedTimeStep, FrameStats};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::event::{DeviceEvent, DeviceId, MouseScrollDelta};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::ElementState,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::PhysicalKey,
    window::{Window, WindowId},
};

use crate::CursorMode;
use crate::{application::Application, config::WindowConfig};
use winit::window::CursorGrabMode;

pub struct Runner<A: Application> {
    app: A,
    config: WindowConfig,

    window: Option<Arc<Window>>,
    clock: Clock,
    timestep: FixedTimeStep,

    frame_stats: FrameStats,
    next_redraw: Instant,

    input: InputState,
    focused: bool,
    applied_cursor_mode: Option<CursorMode>,
}

impl<A: Application> Runner<A> {
    pub fn new(app: A, config: WindowConfig) -> Self {
        Self::with_tick_rate(app, config, NonZeroU32::new(60).unwrap())
    }

    pub fn with_tick_rate(app: A, config: WindowConfig, ticks_per_second: NonZeroU32) -> Self {
        Self {
            app,
            config,

            window: None,

            clock: Clock::new(),
            timestep: FixedTimeStep::new(ticks_per_second),

            frame_stats: FrameStats::default(),
            next_redraw: Instant::now(),

            input: InputState::default(),
            focused: false,
            applied_cursor_mode: None,
        }
    }
    pub fn run(mut self) {
        let event_loop = EventLoop::new().expect("Failed to create event loop");

        event_loop.set_control_flow(ControlFlow::Wait);

        event_loop.run_app(&mut self).expect("Application error");
    }

    fn update_frame(&mut self) {
        let delta = self.clock.update();

        self.timestep
            .accumulate(delta.min(Duration::from_millis(250)));

        let mut steps = 0;

        while steps < 8 && self.timestep.consume_step() {
            self.app.on_fixed_update(self.timestep.step(), &self.input);

            self.input.clear_transitions();

            steps += 1;
        }
        self.update_cursor_mode();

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

    fn update_cursor_mode(&mut self) {
        let desired_mode = if self.focused {
            self.app.cursor_mode()
        } else {
            CursorMode::Free
        };

        if self.applied_cursor_mode == Some(desired_mode) {
            return;
        }

        let Some(window) = &self.window else {
            return;
        };

        let result = match desired_mode {
            CursorMode::Free => {
                window.set_cursor_visible(true);
                window.set_cursor_grab(CursorGrabMode::None)
            }

            CursorMode::Captured => {
                let result = window
                    .set_cursor_grab(CursorGrabMode::Confined)
                    .or_else(|_| window.set_cursor_grab(CursorGrabMode::Locked));

                window.set_cursor_visible(result.is_err());

                result
            }
        };

        match result {
            Ok(()) => {
                self.applied_cursor_mode = Some(desired_mode);
            }

            Err(error) => {
                eprintln!("[Engine] Cursor mode error: {error}");
            }
        }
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

        let window = Arc::new(window);

        let size = window.inner_size();

        self.window = Some(Arc::clone(&window));

        self.app.on_window_created(window);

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
        if self.window.as_deref().map(Window::id) != Some(window_id) {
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

            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                if is_synthetic {
                    return;
                }

                if let PhysicalKey::Code(code) = event.physical_key
                    && let Some(key) = map_key(code)
                {
                    match event.state {
                        ElementState::Pressed => {
                            self.input.press(key);
                        }

                        ElementState::Released => {
                            self.input.release(key);
                        }
                    }
                }
            }

            WindowEvent::CursorMoved { position, .. } => {
                self.input
                    .mouse_mut()
                    .set_cursor_position(position.x, position.y);
            }

            WindowEvent::CursorLeft { .. } => {
                self.input.mouse_mut().clear_cursor_position();
            }

            WindowEvent::MouseInput { state, button, .. } => {
                let button = map_mouse_button(button);

                match state {
                    ElementState::Pressed => {
                        self.input.mouse_mut().press(button);
                    }
                    ElementState::Released => {
                        self.input.mouse_mut().release(button);
                    }
                }
            }

            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(x, y) => {
                    self.input
                        .mouse_mut()
                        .add_scroll_lines(f64::from(x), f64::from(y));
                }
                MouseScrollDelta::PixelDelta(position) => {
                    self.input
                        .mouse_mut()
                        .add_scroll_pixels(position.x, position.y);
                }
            },
            WindowEvent::Focused(focused) => {
                self.focused = focused;

                if !focused {
                    self.input.clear_all();
                }

                self.applied_cursor_mode = None;
                self.update_cursor_mode();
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

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if !self.focused {
            return;
        }

        if let DeviceEvent::MouseMotion { delta } = event {
            self.input.mouse_mut().add_motion(delta.0, delta.1);
        }
    }
}
