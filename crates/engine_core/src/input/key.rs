#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    W,
    A,
    S,
    D,
    E,
    F,
    P,
    C,
    V,
    B,
    L,
    H,
    M,
    J,
    K,
    N,
    G,

    Space,
    Escape,
    Enter,
    Tab,

    ShiftLeft,
    ControlLeft,

    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
}
