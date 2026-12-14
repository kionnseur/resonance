use engine_core::input::Key;
use engine_core::input::MouseButton;
use winit::event::MouseButton as WinitMouseButton;
use winit::keyboard::KeyCode;

pub fn map_key(code: KeyCode) -> Option<Key> {
    Some(match code {
        KeyCode::KeyW => Key::W,
        KeyCode::KeyA => Key::A,
        KeyCode::KeyS => Key::S,
        KeyCode::KeyD => Key::D,
        KeyCode::KeyC => Key::C,
        KeyCode::KeyV => Key::V,
        KeyCode::KeyB => Key::B,
        KeyCode::KeyL => Key::L,
        KeyCode::KeyH => Key::H,
        KeyCode::KeyM => Key::M,
        KeyCode::KeyJ => Key::J,
        KeyCode::KeyK => Key::K,
        KeyCode::KeyN => Key::N,
        KeyCode::KeyG => Key::G,
        KeyCode::KeyI => Key::I,
        KeyCode::KeyO => Key::O,
        KeyCode::KeyR => Key::R,
        KeyCode::KeyT => Key::T,
        KeyCode::KeyU => Key::U,
        KeyCode::KeyY => Key::Y,
        KeyCode::F6 => Key::F6,
        KeyCode::F7 => Key::F7,
        KeyCode::F8 => Key::F8,
        KeyCode::F9 => Key::F9,
        KeyCode::KeyE => Key::E,
        KeyCode::KeyF => Key::F,
        KeyCode::KeyP => Key::P,

        KeyCode::Space => Key::Space,
        KeyCode::Escape => Key::Escape,
        KeyCode::Enter => Key::Enter,
        KeyCode::Tab => Key::Tab,

        KeyCode::ShiftLeft => Key::ShiftLeft,
        KeyCode::ControlLeft => Key::ControlLeft,

        KeyCode::ArrowUp => Key::ArrowUp,
        KeyCode::ArrowDown => Key::ArrowDown,
        KeyCode::ArrowLeft => Key::ArrowLeft,
        KeyCode::ArrowRight => Key::ArrowRight,

        _ => return None,
    })
}

pub fn map_mouse_button(button: WinitMouseButton) -> MouseButton {
    match button {
        WinitMouseButton::Left => MouseButton::Left,
        WinitMouseButton::Right => MouseButton::Right,
        WinitMouseButton::Middle => MouseButton::Middle,
        WinitMouseButton::Back => MouseButton::Back,
        WinitMouseButton::Forward => MouseButton::Forward,
        WinitMouseButton::Other(id) => MouseButton::Other(id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_demo_keys_are_mapped() {
        for (physical, logical) in [
            (KeyCode::KeyI, Key::I),
            (KeyCode::KeyO, Key::O),
            (KeyCode::KeyR, Key::R),
            (KeyCode::KeyT, Key::T),
            (KeyCode::KeyU, Key::U),
            (KeyCode::KeyY, Key::Y),
            (KeyCode::F6, Key::F6),
            (KeyCode::F7, Key::F7),
            (KeyCode::F8, Key::F8),
            (KeyCode::F9, Key::F9),
        ] {
            assert_eq!(map_key(physical), Some(logical));
        }
    }
}
