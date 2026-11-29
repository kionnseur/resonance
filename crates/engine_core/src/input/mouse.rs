use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    Other(u16),
}

#[derive(Debug, Default)]
pub struct MouseState {
    pressed: HashSet<MouseButton>,
    just_pressed: HashSet<MouseButton>,
    just_released: HashSet<MouseButton>,

    cursor_position: Option<(f64, f64)>,
    motion_delta: (f64, f64),

    scroll_lines: (f64, f64),
    scroll_pixels: (f64, f64),
}

impl MouseState {
    pub fn press(&mut self, button: MouseButton) {
        if self.pressed.insert(button) {
            self.just_pressed.insert(button);
        }
    }

    pub fn release(&mut self, button: MouseButton) {
        if self.pressed.remove(&button) {
            self.just_released.insert(button);
        }
    }

    pub fn pressed(&self, button: MouseButton) -> bool {
        self.pressed.contains(&button)
    }

    pub fn just_pressed(&self, button: MouseButton) -> bool {
        self.just_pressed.contains(&button)
    }

    pub fn just_released(&self, button: MouseButton) -> bool {
        self.just_released.contains(&button)
    }

    pub fn set_cursor_position(&mut self, x: f64, y: f64) {
        self.cursor_position = Some((x, y));
    }

    pub fn clear_cursor_position(&mut self) {
        self.cursor_position = None;
    }

    pub fn cursor_position(&self) -> Option<(f64, f64)> {
        self.cursor_position
    }

    pub fn add_motion(&mut self, dx: f64, dy: f64) {
        self.motion_delta.0 += dx;
        self.motion_delta.1 += dy;
    }

    pub fn motion_delta(&self) -> (f64, f64) {
        self.motion_delta
    }

    pub fn add_scroll_lines(&mut self, x: f64, y: f64) {
        self.scroll_lines.0 += x;
        self.scroll_lines.1 += y;
    }

    pub fn add_scroll_pixels(&mut self, x: f64, y: f64) {
        self.scroll_pixels.0 += x;
        self.scroll_pixels.1 += y;
    }

    pub fn scroll_lines(&self) -> (f64, f64) {
        self.scroll_lines
    }

    pub fn scroll_pixels(&self) -> (f64, f64) {
        self.scroll_pixels
    }

    pub fn clear_transitions(&mut self) {
        self.just_pressed.clear();
        self.just_released.clear();

        self.motion_delta = (0.0, 0.0);
        self.scroll_lines = (0.0, 0.0);
        self.scroll_pixels = (0.0, 0.0);
    }

    pub fn clear_all(&mut self) {
        self.pressed.clear();
        self.cursor_position = None;
        self.clear_transitions();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_buttons_are_released_initially() {
        let mouse = MouseState::default();

        assert!(!mouse.pressed(MouseButton::Left));
        assert!(!mouse.just_pressed(MouseButton::Left));
        assert!(!mouse.just_released(MouseButton::Left));
    }

    #[test]
    fn pressing_mouse_button_updates_state() {
        let mut mouse = MouseState::default();

        mouse.press(MouseButton::Left);

        assert!(mouse.pressed(MouseButton::Left));
        assert!(mouse.just_pressed(MouseButton::Left));
    }

    #[test]
    fn mouse_motion_is_accumulated() {
        let mut mouse = MouseState::default();
        mouse.add_motion(10.0, 5.0);
        mouse.add_motion(-3.0, 2.0);

        assert_eq!(mouse.motion_delta(), (7.0, 7.0));
    }

    #[test]
    fn cursor_position_replaces_previous_position() {
        let mut mouse = MouseState::default();

        mouse.set_cursor_position(10.0, 20.0);
        mouse.set_cursor_position(30.0, 40.0);

        assert_eq!(mouse.cursor_position(), Some((30.0, 40.0)));
    }

    #[test]
    fn scroll_units_are_independent() {
        let mut mouse = MouseState::default();

        mouse.add_scroll_lines(1.0, 2.0);
        mouse.add_scroll_pixels(3.0, 4.0);

        assert_eq!(mouse.scroll_lines(), (1.0, 2.0));
        assert_eq!(mouse.scroll_pixels(), (3.0, 4.0));
    }

    #[test]
    fn clearing_transitions_preserves_cursor_and_buttons() {
        let mut mouse = MouseState::default();

        mouse.set_cursor_position(10.0, 20.0);
        mouse.press(MouseButton::Left);
        mouse.clear_transitions();

        assert_eq!(mouse.cursor_position(), Some((10.0, 20.0)));
        assert!(mouse.pressed(MouseButton::Left));
        assert!(!mouse.just_pressed(MouseButton::Left));
        assert!(!mouse.just_released(MouseButton::Left));
    }

    #[test]
    fn clear_all_resets_mouse() {
        let mut mouse = MouseState::default();

        mouse.set_cursor_position(10.0, 20.0);
        mouse.press(MouseButton::Left);
        mouse.add_motion(5.0, 5.0);
        mouse.add_scroll_lines(1.0, 1.0);
        mouse.add_scroll_pixels(2.0, 2.0);

        mouse.clear_all();

        assert_eq!(mouse.cursor_position(), None);
        assert!(!mouse.pressed(MouseButton::Left));
        assert!(!mouse.just_pressed(MouseButton::Left));
        assert!(!mouse.just_released(MouseButton::Left));
        assert_eq!(mouse.motion_delta(), (0.0, 0.0));
        assert_eq!(mouse.scroll_lines(), (0.0, 0.0));
        assert_eq!(mouse.scroll_pixels(), (0.0, 0.0));
    }
}
