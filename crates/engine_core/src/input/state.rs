use std::collections::HashSet;

use super::key::Key;
use super::mouse::MouseState;

#[derive(Debug, Default)]
pub struct InputState {
    pressed: HashSet<Key>,
    just_pressed: HashSet<Key>,
    just_released: HashSet<Key>,
    mouse: MouseState,
}

impl InputState {
    pub fn press(&mut self, key: Key) {
        if self.pressed.insert(key) {
            self.just_pressed.insert(key);
        }
    }

    pub fn release(&mut self, key: Key) {
        if self.pressed.remove(&key) {
            self.just_released.insert(key);
        }
    }

    pub fn pressed(&self, key: Key) -> bool {
        self.pressed.contains(&key)
    }

    pub fn just_pressed(&self, key: Key) -> bool {
        self.just_pressed.contains(&key)
    }

    pub fn just_released(&self, key: Key) -> bool {
        self.just_released.contains(&key)
    }

    pub fn clear_transitions(&mut self) {
        self.just_pressed.clear();
        self.just_released.clear();
        self.mouse.clear_transitions();
    }

    pub fn clear_all(&mut self) {
        self.pressed.clear();
        self.clear_transitions();
        self.mouse.clear_all();
    }

    pub fn mouse(&self) -> &MouseState {
        &self.mouse
    }

    pub fn mouse_mut(&mut self) -> &mut MouseState {
        &mut self.mouse
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_not_pressed_initially() {
        let input = InputState::default();

        assert!(!input.pressed(Key::W));
        assert!(!input.just_pressed(Key::W));
        assert!(!input.just_released(Key::W));
    }

    #[test]
    fn pressing_key_updates_state() {
        let mut input = InputState::default();

        input.press(Key::W);

        assert!(input.pressed(Key::W));
        assert!(input.just_pressed(Key::W));
        assert!(!input.just_released(Key::W));
    }

    #[test]
    fn clearing_transitions_preserves_pressed_keys() {
        let mut input = InputState::default();

        input.press(Key::W);
        input.clear_transitions();

        assert!(input.pressed(Key::W));
        assert!(!input.just_pressed(Key::W));
        assert!(!input.just_released(Key::W));
    }

    #[test]
    fn releasing_key_updates_state() {
        let mut input = InputState::default();

        input.press(Key::W);
        input.clear_transitions();
        input.release(Key::W);

        assert!(!input.pressed(Key::W));
        assert!(!input.just_pressed(Key::W));
        assert!(input.just_released(Key::W));
    }

    #[test]
    fn repeated_press_does_not_create_transition() {
        let mut input = InputState::default();

        input.press(Key::W);
        input.clear_transitions();
        input.press(Key::W);

        assert!(input.pressed(Key::W));
        assert!(!input.just_pressed(Key::W));
        assert!(!input.just_released(Key::W));
    }

    #[test]
    fn releasing_unknown_key_is_ignored() {
        let mut input = InputState::default();

        input.release(Key::W);

        assert!(!input.pressed(Key::W));
        assert!(!input.just_pressed(Key::W));
        assert!(!input.just_released(Key::W));
    }

    #[test]
    fn quick_press_and_release_is_preserved() {
        let mut input = InputState::default();

        input.press(Key::W);
        input.release(Key::W);

        assert!(!input.pressed(Key::W));
        assert!(input.just_pressed(Key::W));
        assert!(input.just_released(Key::W));
    }

    #[test]
    fn multiple_keys_are_independent() {
        let mut input = InputState::default();

        input.press(Key::W);
        input.press(Key::A);
        input.release(Key::W);

        assert!(!input.pressed(Key::W));
        assert!(input.pressed(Key::A));
    }

    #[test]
    fn clear_all_removes_every_state() {
        let mut input = InputState::default();

        input.press(Key::W);
        input.clear_transitions();
        input.release(Key::W);

        input.clear_all();

        assert!(!input.pressed(Key::W));
        assert!(!input.just_pressed(Key::W));
        assert!(!input.just_released(Key::W));
    }
}
