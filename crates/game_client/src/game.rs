use engine_renderer::{RenderOutcome, Renderer};
use std::sync::Arc;
use std::time::Instant;

use engine_platform::Window;
use std::time::Duration;

use engine_core::spatial::Position;

use engine_platform::{Application, CursorMode};

use engine_core::input::{ActionMap, InputState, Key};
use game_simulation::{GameSimulation, PlayerCommand, PlayerId, PlayerSnapshot};

use crate::{
    actions::{GameAction, default_bindings},
    input_context::InputContext,
};

pub struct ResonanceGame {
    simulation: GameSimulation,
    local_player: PlayerId,

    renderer: Option<Renderer>,
    actions: ActionMap<GameAction>,
    input_context: InputContext,

    camera_yaw: f64,
    camera_pitch: f64,
    last_render_report: Instant,
}

impl ResonanceGame {
    pub fn new() -> Self {
        let mut simulation = GameSimulation::new();
        let local_player = PlayerId::new(1);

        simulation
            .spawn_player(local_player, Position::default())
            .expect("Failed to spawn local player");

        Self {
            simulation,
            local_player,
            renderer: None,
            actions: default_bindings(),
            input_context: InputContext::default(),

            camera_yaw: 0.0,
            camera_pitch: 0.0,
            last_render_report: Instant::now(),
        }
    }

    fn update_input_context(&mut self, input: &InputState) {
        if self.actions.just_pressed(&GameAction::OpenPhone, input) {
            self.input_context = match self.input_context {
                InputContext::Exploration => InputContext::Phone,
                InputContext::Phone => InputContext::Exploration,
            };

            println!("Input context changed to: {:?}", self.input_context);
        }
    }

    fn movement_command(&self, input: &InputState) -> PlayerCommand {
        if self.input_context == InputContext::Phone {
            return PlayerCommand::Stop;
        }

        let pressed = |action| {
            if self.actions.pressed(&action, input) {
                1.0
            } else {
                0.0
            }
        };

        let x = pressed(GameAction::MoveRight) - pressed(GameAction::MoveLeft);

        let z = pressed(GameAction::MoveBackward) - pressed(GameAction::MoveForward);

        if x == 0.0 && z == 0.0 {
            PlayerCommand::Stop
        } else {
            PlayerCommand::Move { x, z }
        }
    }

    fn update_camera(&mut self, dt: Duration, input: &InputState) {
        if self.input_context != InputContext::Exploration {
            return;
        }

        // Reset the development camera.
        if input.just_pressed(Key::Tab) {
            self.camera_yaw = 0.0;
            self.camera_pitch = 0.0;

            if let Some(renderer) = self.renderer.as_mut() {
                renderer.reset_camera();
            }

            return;
        }

        // Mouse orientation.
        let (dx, dy) = input.mouse().motion_delta();

        let sensitivity = 0.15;

        self.camera_yaw += dx * sensitivity;
        self.camera_pitch -= dy * sensitivity;

        self.camera_yaw = self.camera_yaw.rem_euclid(360.0);

        self.camera_pitch = self.camera_pitch.clamp(-89.0, 89.0);

        // Keyboard movement.
        let axis = |positive, negative| {
            let positive = if input.pressed(positive) { 1.0 } else { 0.0 };

            let negative = if input.pressed(negative) { 1.0 } else { 0.0 };

            positive - negative
        };

        let right = axis(Key::ArrowRight, Key::ArrowLeft);

        let up = axis(Key::Space, Key::ControlLeft);

        let forward = axis(Key::ArrowUp, Key::ArrowDown);

        // Movement speed in units per second.
        let speed = if input.pressed(Key::ShiftLeft) {
            6.0
        } else {
            2.0
        };

        let distance = speed * dt.as_secs_f32();

        // Send the local camera commands.
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.set_camera_orientation(
                self.camera_yaw.to_radians() as f32,
                self.camera_pitch.to_radians() as f32,
            );

            renderer.move_camera([right, up, forward], distance);
        }
    }

    fn local_player_snapshot(&self) -> PlayerSnapshot {
        self.simulation
            .snapshot()
            .expect("Failed to create world snapshot")
            .players
            .into_iter()
            .find(|player| player.id == self.local_player)
            .expect("Local player is missing from snapshot")
    }

    fn log_simulation_state(&self) {
        let tick = self.simulation.tick().value();

        let ticks_per_second = u64::from(self.simulation.config().ticks_per_second().get());

        if !tick.is_multiple_of(ticks_per_second) {
            return;
        }

        let player = self.local_player_snapshot();

        println!(
            "[Tick {}] Player {} | \
             Position: ({:.2}, {:.2}, {:.2}) | \
             Velocity: ({:.2}, {:.2}, {:.2})",
            tick,
            player.id.id(),
            player.position.x,
            player.position.y,
            player.position.z,
            player.velocity.x,
            player.velocity.y,
            player.velocity.z,
        );
    }
    pub fn simulation_config(&self) -> &game_simulation::SimulationConfig {
        self.simulation.config()
    }
    fn report_render_stats(&mut self) {
        let elapsed = self.last_render_report.elapsed();

        if elapsed < Duration::from_secs(5) {
            return;
        }

        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };

        let stats = renderer.stats();

        let presentation_fps = stats.presented() as f64 / elapsed.as_secs_f64();

        let average_ms = stats
            .average_render_time()
            .map(|duration| duration.as_secs_f64() * 1000.0)
            .unwrap_or(0.0);

        println!(
            "[Renderer] {:.1} submitted FPS | \
         {:.3} ms/call | \
         {} attempts | \
         {} skipped | \
         {} reconfigured | \
         {} recreated | \
         {} failed",
            presentation_fps,
            average_ms,
            stats.attempts(),
            stats.skipped(),
            stats.reconfigured(),
            stats.recreated(),
            stats.failed(),
        );

        renderer.reset_stats();

        self.last_render_report = Instant::now();
    }
}

impl Application for ResonanceGame {
    fn on_start(&mut self) {
        println!("[Game] Resonance started");
    }

    fn on_fixed_update(&mut self, dt: Duration, input: &InputState) {
        self.update_input_context(input);

        let command = self.movement_command(input);

        self.simulation
            .apply_command(self.local_player, command)
            .expect("Failed to apply local player command");

        self.update_camera(dt, input);
        self.simulation.update(dt);

        self.log_simulation_state();
    }

    fn on_render(&mut self, _alpha: f64) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };

        let clear_color = match self.input_context {
            InputContext::Exploration => [0.015, 0.04, 0.08, 1.0],

            InputContext::Phone => [0.09, 0.015, 0.045, 1.0],
        };

        match renderer.render(clear_color) {
            Ok(RenderOutcome::Presented)
            | Ok(RenderOutcome::PresentedAndReconfigured)
            | Ok(RenderOutcome::Skipped)
            | Ok(RenderOutcome::Reconfigured) => {}

            Ok(RenderOutcome::SurfaceRecreated) => {
                println!("[Renderer] Surface recreated");
            }

            Err(error) => {
                eprintln!("[Renderer] {error}");
                eprintln!("[Renderer] Rendering disabled");

                self.renderer = None;
                return;
            }
        }

        self.report_render_stats();
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.resize(width, height);
        }
    }
    fn on_shutdown(&mut self) {
        println!("[Game] Resonance stopped");
        self.renderer = None;
    }

    fn cursor_mode(&self) -> CursorMode {
        match self.input_context {
            InputContext::Exploration => CursorMode::Captured,
            InputContext::Phone => CursorMode::Free,
        }
    }
    fn on_window_created(&mut self, window: Arc<Window>) {
        println!("[Client] Initializing renderer");

        let renderer =
            pollster::block_on(Renderer::new(window)).expect("Failed to initialize renderer");

        renderer.print_info();

        self.renderer = Some(renderer);
        self.last_render_report = Instant::now();
        println!("[Client] Renderer initialized");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use engine_core::input::Key;
    use engine_core::spatial::Velocity;

    const DT: Duration = Duration::from_millis(250);

    #[test]
    fn local_player_exists_at_startup() {
        let game = ResonanceGame::new();
        let player = game.local_player_snapshot();

        assert_eq!(player.id, game.local_player);
        assert_eq!(player.position, Position::default());
        assert_eq!(player.velocity, Velocity::default());
        assert_eq!(game.simulation.player_count(), 1);
    }

    #[test]
    fn forward_input_moves_local_player() {
        let mut game = ResonanceGame::new();
        let mut input = InputState::default();

        input.press(Key::W);

        game.on_fixed_update(DT, &input);

        let player = game.local_player_snapshot();

        assert_eq!(player.position.x, 0.0);
        assert_eq!(player.position.z, -1.0);
        assert_eq!(player.velocity.z, -4.0);
    }

    #[test]
    fn releasing_movement_key_stops_player() {
        let mut game = ResonanceGame::new();
        let mut input = InputState::default();

        input.press(Key::W);
        game.on_fixed_update(DT, &input);

        input.clear_transitions();
        input.release(Key::W);

        game.on_fixed_update(DT, &input);

        let player = game.local_player_snapshot();

        assert_eq!(player.position.z, -1.0);
        assert_eq!(player.velocity, Velocity::default());
    }

    #[test]
    fn opposite_directions_cancel_each_other() {
        let mut game = ResonanceGame::new();
        let mut input = InputState::default();

        input.press(Key::W);
        input.press(Key::S);
        input.press(Key::A);
        input.press(Key::D);

        game.on_fixed_update(DT, &input);

        let player = game.local_player_snapshot();

        assert_eq!(player.position, Position::default());
        assert_eq!(player.velocity, Velocity::default());
    }

    #[test]
    fn opening_phone_stops_player_without_pausing_simulation() {
        let mut game = ResonanceGame::new();
        let mut input = InputState::default();

        input.press(Key::W);
        game.on_fixed_update(DT, &input);

        let previous_position = game.local_player_snapshot().position;

        input.clear_transitions();
        input.press(Key::P);

        game.on_fixed_update(DT, &input);

        input.clear_transitions();

        for _ in 0..5 {
            game.on_fixed_update(DT, &input);
        }

        let player = game.local_player_snapshot();

        assert_eq!(game.input_context, InputContext::Phone);
        assert_eq!(game.cursor_mode(), CursorMode::Free);

        assert_eq!(player.position, previous_position);
        assert_eq!(player.velocity, Velocity::default());

        assert_eq!(game.simulation.tick().value(), 7);
    }

    #[test]
    fn closing_phone_restores_movement() {
        let mut game = ResonanceGame::new();
        let mut input = InputState::default();

        input.press(Key::P);
        game.on_fixed_update(DT, &input);

        input.clear_transitions();
        input.release(Key::P);
        input.press(Key::W);

        game.on_fixed_update(DT, &input);

        assert_eq!(game.local_player_snapshot().position, Position::default());

        input.clear_transitions();
        input.press(Key::P);

        game.on_fixed_update(DT, &input);

        assert_eq!(game.input_context, InputContext::Exploration);

        assert_eq!(game.cursor_mode(), CursorMode::Captured);

        assert_eq!(game.local_player_snapshot().position.z, -1.0);
    }

    #[test]
    fn phone_disables_camera_rotation() {
        let mut game = ResonanceGame::new();
        let mut input = InputState::default();

        input.mouse_mut().add_motion(100.0, 20.0);

        game.on_fixed_update(DT, &input);

        assert_eq!(game.camera_yaw, 15.0);
        assert_eq!(game.camera_pitch, -3.0);

        input.clear_transitions();

        input.press(Key::P);
        input.mouse_mut().add_motion(100.0, 20.0);

        game.on_fixed_update(DT, &input);

        assert_eq!(game.camera_yaw, 15.0);
        assert_eq!(game.camera_pitch, -3.0);
    }

    #[test]
    fn clearing_input_stops_movement() {
        let mut game = ResonanceGame::new();
        let mut input = InputState::default();

        input.press(Key::D);
        game.on_fixed_update(DT, &input);

        input.clear_all();
        game.on_fixed_update(DT, &input);

        let player = game.local_player_snapshot();

        assert_eq!(player.position.x, 1.0);
        assert_eq!(player.velocity, Velocity::default());
    }
}
