use engine_core::input::{ActionMap, Key};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameAction {
    MoveForward,
    MoveBackward,
    MoveLeft,
    MoveRight,

    Interact,
    OpenPhone,
}

pub fn default_bindings() -> ActionMap<GameAction> {
    let mut map = ActionMap::new();

    map.bind(GameAction::MoveForward, Key::W);
    map.bind(GameAction::MoveBackward, Key::S);
    map.bind(GameAction::MoveLeft, Key::A);
    map.bind(GameAction::MoveRight, Key::D);

    map.bind(GameAction::Interact, Key::E);
    map.bind(GameAction::OpenPhone, Key::P);

    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::input::InputState;

    #[test]
    fn animation_inspector_keys_do_not_trigger_gameplay_actions() {
        let map = default_bindings();
        let mut input = InputState::default();
        for key in [
            Key::I,
            Key::U,
            Key::O,
            Key::R,
            Key::T,
            Key::Y,
            Key::F6,
            Key::F7,
            Key::F8,
            Key::F9,
        ] {
            input.press(key);
        }
        for action in [
            GameAction::MoveForward,
            GameAction::MoveBackward,
            GameAction::MoveLeft,
            GameAction::MoveRight,
            GameAction::Interact,
            GameAction::OpenPhone,
        ] {
            assert!(!map.pressed(&action, &input));
            assert!(!map.just_pressed(&action, &input));
        }
    }
}
