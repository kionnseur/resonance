use std::time::Duration;

use engine_platform::Application;
use game_simulation::GameSimulation;

pub struct ResonanceGame {
    simulation: GameSimulation,
}

impl ResonanceGame {
    pub fn new() -> Self {
        Self {
            simulation: GameSimulation::new(),
        }
    }
}

impl Application for ResonanceGame {
    fn on_start(&mut self) {
        println!("[Game] Resonance started");
    }

    fn on_fixed_update(&mut self, _dt: Duration) {
        self.simulation.update();

        let tick = self.simulation.tick().value();

        if tick.is_multiple_of(60) {
            println!("[Game] Simulation tick: {}", tick);
        }
    }

    fn on_render(&mut self, _alpha: f64) {
        // Future renderer
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        println!("[Game] Window resized: {}x{}", width, height);
    }

    fn on_shutdown(&mut self) {
        println!("[Game] Resonance stopped");
    }
}
