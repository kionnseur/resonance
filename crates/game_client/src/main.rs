mod actions;
mod document_room;
mod game;
mod input_context;
mod player_presentation;
mod render_extraction;

use engine_platform::{Runner, WindowConfig};

use game::ResonanceGame;

fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == "--inspect-room")
    {
        let result = std::env::current_dir()
            .map_err(|error| error.to_string())
            .and_then(|root| document_room::inspect_room(&root).map_err(|error| error.to_string()));
        if let Err(error) = result {
            eprintln!("[Document room] {error}");
            std::process::exit(1);
        }
        return;
    }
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
