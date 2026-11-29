use std::time::Duration;

pub trait Application {
    fn on_start(&mut self) {}

    fn on_fixed_update(&mut self, _dt: Duration) {}

    fn on_render(&mut self, _alpha: f64) {}

    fn on_resize(&mut self, _width: u32, _height: u32) {}

    fn on_shutdown(&mut self) {}
}
