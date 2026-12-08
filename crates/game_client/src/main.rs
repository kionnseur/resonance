mod actions;
mod game;
mod input_context;
mod player_presentation;
mod render_extraction;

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

    let ticks_per_second = game.simulation_config().ticks_per_second();

    let runner = Runner::with_tick_rate(game, config, ticks_per_second);

    runner.run();
}
