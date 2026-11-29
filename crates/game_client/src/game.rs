use engine_core::input::InputState;
use std::time::Duration;

use engine_platform::{Application, CursorMode};
use game_simulation::GameSimulation;

use crate::{
    actions::{GameAction, default_bindings},
    input_context::InputContext,
};
use engine_core::input::ActionMap;
pub struct ResonanceGame {
    simulation: GameSimulation,
    actions: ActionMap<GameAction>,
    input_context: InputContext,
    camera_yaw: f64,
    camera_pitch: f64,
}

impl ResonanceGame {
    pub fn new() -> Self {
        Self {
            simulation: GameSimulation::new(),
            actions: default_bindings(),
            input_context: InputContext::default(),
            camera_yaw: 0.0,
            camera_pitch: 0.0,
        }
    }
}

impl Application for ResonanceGame {
    fn on_start(&mut self) {
        println!("[Game] Resonance started");
    }

    fn on_fixed_update(&mut self, _dt: Duration, input: &InputState) {
        self.simulation.update();

        if self.actions.just_pressed(&GameAction::OpenPhone, input) {
            self.input_context = match self.input_context {
                InputContext::Exploration => InputContext::Phone,
                InputContext::Phone => InputContext::Exploration,
            };

            println!("Input context changed to: {:?}", self.input_context);
        }

        match self.input_context {
            InputContext::Exploration => {
                if self.actions.pressed(&GameAction::MoveForward, input) {
                    println!("Moving forward");
                }

                let (dx, dy) = input.mouse().motion_delta();
                let sensitivity = 0.15;

                self.camera_yaw += dx * sensitivity;
                self.camera_pitch -= dy * sensitivity;

                self.camera_yaw = self.camera_yaw.rem_euclid(360.0);
                self.camera_pitch = self.camera_pitch.clamp(-89.0, 89.0);

                if dx != 0.0 || dy != 0.0 {
                    println!(
                        "Camera | yaw: {:.2} | pitch: {:.2}",
                        self.camera_yaw, self.camera_pitch,
                    );
                }
            }

            InputContext::Phone => {}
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
    fn cursor_mode(&self) -> CursorMode {
        match self.input_context {
            InputContext::Exploration => CursorMode::Captured,
            InputContext::Phone => CursorMode::Free,
        }
    }
}
