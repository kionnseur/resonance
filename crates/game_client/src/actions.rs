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
