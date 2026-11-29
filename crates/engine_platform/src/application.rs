use crate::CursorMode;
use engine_core::input::InputState;
use std::sync::Arc;
use std::time::Duration;
use winit::window::Window;

pub trait Application {
    fn on_start(&mut self) {}

    fn on_fixed_update(&mut self, _dt: Duration, _input: &InputState) {}

    fn on_render(&mut self, _alpha: f64) {}

    fn on_resize(&mut self, _width: u32, _height: u32) {}

    fn on_shutdown(&mut self) {}

    fn cursor_mode(&self) -> CursorMode {
        CursorMode::Free
    }
    fn on_window_created(&mut self, _window: Arc<Window>) {}
}
