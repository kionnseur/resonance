mod actions;
mod game;
mod input_context;

use engine_platform::{Runner, WindowConfig};

use game::ResonanceGame;

fn main() {
    let config = WindowConfig {
        title: String::from("Resonance | Development"),
        width: 1280,
        height: 720,
        resizable: true,
    };

    let game = ResonanceGame::new();

    let runner = Runner::new(game, config);

    runner.run();
}
