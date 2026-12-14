use engine_renderer::{
    AnimationDemo, ModelInstanceId, RenderOutcome, Renderer, ShadowCulling, ShadowFilter,
};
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
    demo_scene: Option<engine_core::scene::SceneId>,

    performance_scene: Option<engine_core::scene::SceneId>,
    shadow_demo: Option<ModelInstanceId>,
    animation_demo: Option<AnimationDemo>,
    renderer: Option<Renderer>,
    extraction: crate::render_extraction::RenderExtraction,
    player_presentation: Option<crate::player_presentation::PlayerPresentation>,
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

        let demo_scene = simulation
            .load_demo_scene()
            .expect("Failed to load demo environment");

        Self {
            simulation,
            local_player,
            demo_scene: Some(demo_scene),
            performance_scene: None,
            shadow_demo: None,
            animation_demo: None,
            renderer: None,
            extraction: Default::default(),
            player_presentation: None,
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

    fn update_demo(&mut self, input: &InputState) {
        if self.input_context != InputContext::Exploration {
            return;
        }
        if input.just_pressed(Key::Enter) {
            if let Some(scene) = self.demo_scene {
                let removed = self
                    .simulation
                    .unload_scene(scene)
                    .expect("Failed to unload demo");
                self.demo_scene = None;
                println!("[Scene] Unloaded {removed} entities");
            } else {
                self.demo_scene = Some(
                    self.simulation
                        .load_demo_scene()
                        .expect("Failed to load demo"),
                );
                println!("[Scene] Loaded dynamic demo");
            }
        }
        if let Some(scene) = self.demo_scene {
            if self.actions.just_pressed(&GameAction::Interact, input) {
                self.simulation
                    .toggle_demo_attachment(scene)
                    .expect("Failed to reparent demo child");
            }
            if input.just_pressed(Key::F) {
                self.simulation
                    .toggle_demo_satellite(scene)
                    .expect("Failed to toggle demo satellite");
            }
        }
    }

    fn update_document_room(&mut self, input: &InputState) {
        if self.input_context != InputContext::Exploration {
            return;
        }
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        if input.just_pressed(Key::F8) {
            let root = match std::env::current_dir() {
                Ok(root) => root,
                Err(error) => {
                    eprintln!("[Document room] Cannot resolve project root: {error}");
                    return;
                }
            };
            let result = crate::document_room::read_room(&root).and_then(|plan| {
                self.extraction.replace_document_room(
                    renderer,
                    &mut self.simulation,
                    &root,
                    &plan,
                )?;
                println!(
                    "[Document room] Loaded {} ({} objects)",
                    plan.name(),
                    plan.entities().len()
                );
                for (id, _, global) in self.simulation.document_spawns() {
                    println!("[Document room] Spawn {id}: {:?}", global.translation());
                }
                Ok(())
            });
            if let Err(error) = result {
                eprintln!("[Document room] {error}; previous room preserved");
            }
        } else if input.just_pressed(Key::F9)
            && let Some(scene) = self
                .simulation
                .loaded_document()
                .map(|loaded| loaded.scene())
        {
            match self.simulation.unload_scene(scene) {
                Ok(count) => {
                    self.extraction.clear_document_resources(renderer);
                    println!("[Document room] Unloaded {count} objects");
                }
                Err(error) => eprintln!("[Document room] {error}; room preserved"),
            }
        }
    }

    fn update_performance_demo(&mut self, input: &InputState) {
        if self.input_context != InputContext::Exploration {
            return;
        }

        let mut reset_report = false;
        if input.just_pressed(Key::C) {
            let result = if let Some(scene) = self.performance_scene {
                self.simulation.unload_scene(scene).map(|removed| {
                    self.performance_scene = None;
                    println!("[Culling demo] Unloaded {removed} entities");
                })
            } else {
                self.simulation.load_performance_scene().map(|scene| {
                    self.performance_scene = Some(scene);
                    println!("[Culling demo] Loaded 900 composite instances");
                })
            };
            match result {
                Ok(()) => reset_report = true,
                Err(error) => eprintln!("[Culling demo] {error}"),
            }
        }

        if let Some(renderer) = self.renderer.as_mut() {
            if input.just_pressed(Key::V) {
                let (enabled, hierarchical) = match (
                    renderer.frustum_culling_enabled(),
                    renderer.hierarchical_culling_enabled(),
                ) {
                    (false, _) => (true, false),
                    (true, false) => (true, true),
                    (true, true) => (false, false),
                };
                renderer.set_frustum_culling_enabled(enabled);
                renderer.set_hierarchical_culling_enabled(hierarchical);
                println!("[Culling demo] Mode: {}", Self::culling_mode(renderer));
                reset_report = true;
            }
            if input.just_pressed(Key::B) {
                let enabled = !renderer.instancing_enabled();
                renderer.set_instancing_enabled(enabled);
                println!("[Batching demo] Requested instancing: {enabled}");
                reset_report = true;
            }
            if input.just_pressed(Key::L) {
                let enabled = !renderer.lod_enabled();
                renderer.set_lod_enabled(enabled);
                println!("[LOD demo] Enabled: {enabled}");
                reset_report = true;
            }
            if reset_report {
                renderer.reset_stats();
                self.last_render_report = Instant::now();
            }
        }
    }

    fn update_shadow_demo(&mut self, input: &InputState) {
        if self.input_context != InputContext::Exploration {
            return;
        }
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let mut changed = false;
        if input.just_pressed(Key::G) {
            if let Some(id) = self.shadow_demo.take() {
                renderer.despawn_model_instance(id);
                changed = true;
            } else {
                match renderer.spawn_shadow_demo() {
                    Ok(id) => {
                        self.shadow_demo = Some(id);
                        renderer.reset_camera();
                        renderer.move_camera([0.0, 1.0, 0.0], 4.0);
                        renderer.move_camera([0.0, 0.0, -1.0], 5.0);
                        self.camera_yaw = 0.0;
                        self.camera_pitch = -20.0;
                        if let Err(error) = renderer.set_shadows_enabled(true) {
                            eprintln!("[Shadows] {error}");
                        }
                        changed = true;
                    }
                    Err(error) => eprintln!("[Shadow demo] {error}"),
                }
            }
        }
        if input.just_pressed(Key::H) {
            let enabled = !renderer.shadows_enabled();
            match renderer.set_shadows_enabled(enabled) {
                Ok(()) => changed = true,
                Err(error) => eprintln!("[Shadows] {error}"),
            }
        }
        if input.just_pressed(Key::M) {
            renderer.set_shadow_debug(!renderer.shadow_debug());
            changed = true;
        }
        if input.just_pressed(Key::J) {
            renderer.set_shadow_filter(match renderer.shadow_filter() {
                ShadowFilter::Hard => ShadowFilter::Pcf3x3,
                ShadowFilter::Pcf3x3 => ShadowFilter::Hard,
            });
            changed = true;
        }
        if input.just_pressed(Key::K) {
            renderer.set_shadow_culling(match renderer.shadow_culling() {
                ShadowCulling::Disabled => ShadowCulling::Individual,
                ShadowCulling::Individual => ShadowCulling::Hierarchical,
                ShadowCulling::Hierarchical => ShadowCulling::Disabled,
            });
            changed = true;
        }
        if input.just_pressed(Key::N) {
            renderer.set_shadow_lod_enabled(!renderer.shadow_lod_enabled());
            changed = true;
        }
        if changed {
            println!(
                "[Shadows] enabled={} debug={} filter={:?} culling={:?} LOD={}",
                renderer.shadows_enabled(),
                renderer.shadow_debug(),
                renderer.shadow_filter(),
                renderer.shadow_culling(),
                renderer.shadow_lod_enabled()
            );
            renderer.reset_stats();
            self.last_render_report = Instant::now();
        }
    }

    fn update_animation_demo(&mut self, dt: Duration, input: &InputState) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let mut changed = false;
        if self.input_context == InputContext::Exploration {
            let toggle = input.just_pressed(Key::I);
            let stress = input.just_pressed(Key::U);
            if toggle || stress {
                let was_active = self.animation_demo.is_some();
                let use_stress = stress
                    && self
                        .animation_demo
                        .as_ref()
                        .is_none_or(|demo| !demo.is_stress());
                if let Some(demo) = self.animation_demo.take() {
                    demo.despawn(renderer);
                }
                if stress || !was_active {
                    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../assets/models/chapter12_humanoid.glb");
                    match AnimationDemo::spawn(renderer, &path, use_stress) {
                        Ok(demo) => {
                            println!("[Animation] Loaded {} actors", demo.actor_count());
                            self.animation_demo = Some(demo);
                            renderer.reset_camera();
                            renderer.move_camera([0.0, 1.0, 0.0], 3.5);
                            renderer.move_camera([0.0, 0.0, -1.0], 5.0);
                            self.camera_yaw = 0.0;
                            self.camera_pitch = -15.0;
                        }
                        Err(error) => eprintln!("[Animation] {error}"),
                    }
                } else {
                    println!("[Animation] Demo unloaded");
                }
                changed = true;
            }
            if let Some(demo) = self.animation_demo.as_mut() {
                let result = if input.just_pressed(Key::O) {
                    demo.toggle_pause();
                    Some(Ok(()))
                } else if input.just_pressed(Key::R) {
                    demo.cycle_clip();
                    Some(Ok(()))
                } else if input.just_pressed(Key::T) {
                    demo.cycle_speed();
                    Some(Ok(()))
                } else if input.just_pressed(Key::Y) {
                    Some(demo.toggle_debug(renderer))
                } else {
                    None
                };
                if let Some(result) = result {
                    changed = true;
                    if let Err(error) = result {
                        eprintln!("[Animation] {error}");
                        if let Some(demo) = self.animation_demo.take() {
                            demo.despawn(renderer);
                        }
                    }
                }
            }
        }
        if self.input_context == InputContext::Exploration
            && input.just_pressed(Key::F6)
            && let Some(demo) = self.animation_demo.as_mut()
        {
            demo.request_action();
            changed = true;
        }
        // Start a new measurement interval before the first tick of a changed
        // demo, so the transition request itself is included in the report.
        if changed {
            renderer.reset_stats();
            self.last_render_report = Instant::now();
        }
        // Fixed-step client update, independent of the number of render passes.
        if let Some(demo) = self.animation_demo.as_mut()
            && let Err(error) = demo.update(renderer, dt)
        {
            eprintln!("[Animation] Update failed: {error}");
            if let Some(demo) = self.animation_demo.take() {
                demo.despawn(renderer);
            }
        }
        // Do not discard the rejection counters if the demo failed above.
        if self.input_context == InputContext::Exploration
            && input.just_pressed(Key::F7)
            && let Some(demo) = self.animation_demo.as_ref()
            && let Err(error) = demo.report_first_actor(renderer)
        {
            eprintln!("[Animation inspector] {error}");
        }
    }

    fn culling_mode(renderer: &Renderer) -> &'static str {
        match (
            renderer.frustum_culling_enabled(),
            renderer.hierarchical_culling_enabled(),
        ) {
            (false, _) => "disabled",
            (true, false) => "per-primitive",
            (true, true) => "hierarchical",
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

        if let Some(frame) = stats.last_visibility() {
            let totals = stats.visibility_totals();
            let average_selection_ms = stats
                .average_selection_time()
                .map_or(0.0, |duration| duration.as_secs_f64() * 1000.0);
            let ratio = totals.culling_ratio().map_or(0.0, |ratio| ratio * 100.0);
            println!(
                "[Visibility: {}] last: {}/{} selected | {} culled | {} draws | {} uploads | {} leaf tests | {} aggregate tests | {} accepted / {} rejected by aggregate | interval: {:.1}% culled, {:.3} ms selection/frame ({} frames)",
                Self::culling_mode(renderer),
                frame.selected,
                frame.candidates,
                frame.culled(),
                frame.draw_calls,
                frame.uniform_uploads,
                frame.primitive_tests,
                frame.aggregate_tests,
                frame.aggregate_accepted,
                frame.aggregate_rejected,
                ratio,
                average_selection_ms,
                stats.visibility_frames(),
            );
        }

        if let Some(frame) = stats.last_submission() {
            let totals = stats.submission_totals();
            let frames = totals.frames as f64;
            println!(
                "[Submission: {:?}] requested instancing: {} | last: {} batches | {} draws | {} writes | {} bytes ({} instance bytes) | capacity {} instances | interval: {} allocations, {} instanced / {} fallback / {} total frames",
                frame.path,
                renderer.instancing_enabled(),
                frame.batches,
                frame.draw_calls,
                frame.gpu_writes,
                frame.uploaded_bytes,
                frame.instance_upload_bytes,
                frame.instance_capacity,
                totals.buffer_allocations,
                totals.instanced_frames,
                totals.fallback_frames,
                totals.frames,
            );
            println!(
                "[Submission averages] {:.2} batches | {:.2} draws | {:.2} writes | {:.1} bytes | {:.3} ms batch build | {:.3} ms uploads | {:.3} ms recording per presented frame (CPU)",
                totals.batches as f64 / frames,
                totals.draw_calls as f64 / frames,
                totals.gpu_writes as f64 / frames,
                totals.uploaded_bytes as f64 / frames,
                totals.batch_build_time.as_secs_f64() * 1000.0 / frames,
                totals.upload_time.as_secs_f64() * 1000.0 / frames,
                totals.recording_time.as_secs_f64() * 1000.0 / frames,
            );
        }

        if let Some(frame) = stats.last_lod() {
            let totals = stats.lod_totals();
            let distribution = frame
                .levels
                .iter()
                .enumerate()
                .map(|(level, count)| format!("LOD {level}: {count}"))
                .collect::<Vec<_>>()
                .join(", ");
            println!(
                "[LOD: {}] last: [{}] | {} multi-LOD evaluations | {} history transitions | {} / {} reference triangles | {} / {} reference indices",
                renderer.lod_enabled(),
                distribution,
                frame.evaluated,
                frame.transitions,
                frame.submitted_triangles(),
                frame.reference_triangles(),
                frame.submitted_indices,
                frame.reference_indices,
            );
            let reduction = totals.reduction_ratio().map_or_else(
                || "n/a".to_owned(),
                |ratio| format!("{:.2}%", ratio * 100.0),
            );
            let frames = totals.frames as f64;
            let average_distribution = totals
                .levels
                .iter()
                .enumerate()
                .map(|(level, count)| format!("LOD {level}: {:.1}", *count as f64 / frames))
                .collect::<Vec<_>>()
                .join(", ");
            println!(
                "[LOD averages] [{}] | {:.1} triangles/frame | {} geometry reduction | {} history transitions in {} frames | {:.3} ms resolve + accounting/frame (CPU)",
                average_distribution,
                totals.submitted_triangles() as f64 / frames,
                reduction,
                totals.transitions,
                totals.frames,
                totals.selection_time.as_secs_f64() * 1000.0 / frames,
            );
        }

        if let Some(frame) = stats.last_shadow() {
            let totals = stats.shadow_totals();
            println!(
                "[Shadows] enabled={} resolution={} selected={}/{} culled={} path={:?} batches={} draws={} triangles={}/{} bytes={} levels={:?} debug_draws={}",
                frame.enabled,
                frame.resolution,
                frame.visibility.selected,
                frame.visibility.candidates,
                frame.visibility.culled(),
                frame.submission.path,
                frame.submission.batches,
                frame.submission.draw_calls,
                frame.lod.submitted_triangles(),
                frame.lod.reference_triangles(),
                frame.submission.uploaded_bytes,
                frame.lod.levels,
                frame.debug_draws
            );
            if totals.active_frames != 0 {
                let ms = |time: Duration| time.as_secs_f64() * 1000.0 / totals.active_frames as f64;
                println!(
                    "[Shadow CPU averages] {} active frames | {:.3} ms camera | {:.3} ms culling | {:.3} ms LOD | {:.3} ms batches | {:.3} ms uploads | {:.3} ms recording | {:.3} ms debug",
                    totals.active_frames,
                    ms(totals.camera_time),
                    ms(totals.visibility.selection_time),
                    ms(totals.lod.selection_time),
                    ms(totals.submission.batch_build_time),
                    ms(totals.submission.upload_time),
                    ms(totals.submission.recording_time),
                    ms(totals.debug_time)
                );
            }
        }
        if let Some(frame) = stats.last_skinning() {
            let totals = stats.skinning_totals();
            let bounds = stats.skinning_bounds();
            println!(
                "[Skinning] bounded={}/{} main_draws={} shadow_draws={} main_triangles={} shadow_triangles={} palette_writes={} palette_bytes={}",
                frame.bounded,
                frame.candidates,
                frame.main_draws,
                frame.shadow_draws,
                frame.main_triangles,
                frame.shadow_triangles,
                frame.palette_writes,
                frame.palette_bytes
            );
            println!(
                "[Skinning interval] {} frames | {} active shadow frames | {} palette writes | {} bytes | {:.3} ms palette upload CPU | {} model bounds rebuilds | {} world bounds rebuilds | {} joint boxes | {:.3} ms bounds CPU",
                totals.frames,
                totals.shadow_frames,
                totals.palette_writes,
                totals.palette_bytes,
                totals.palette_upload_time.as_secs_f64() * 1000.0,
                bounds.model_rebuilds,
                bounds.world_rebuilds,
                bounds.joint_boxes,
                bounds.cpu_time.as_secs_f64() * 1000.0
            );
        }
        let animation = stats.animation();
        let activity = renderer.animation_activity();
        println!(
            "[Animation live] controllers={} crossfades={} snapshots={} frozen={}",
            activity.controllers, activity.crossfades, activity.snapshots, activity.frozen
        );
        if animation.attempts != 0 {
            let ms = animation.cpu_time.as_secs_f64() * 1000.0;
            println!(
                "[Animation interval] attempts={} committed={} rejected={} pose_applications={} pose_reuses={} samples={} blends={} tree_blends={} crossfade_blends={} tree_cache_hits={} checks={} transitions={} interruptions={} completed_fades={} | {:.3} ms total CPU | {:.3} ms/attempt",
                animation.attempts,
                animation.committed,
                animation.rejected,
                animation.pose_applications,
                animation.pose_reuses,
                animation.samples,
                animation.blends,
                animation.tree_blends,
                animation.blends - animation.tree_blends,
                animation.tree_cache_hits,
                animation.compatibility_checks,
                animation.transitions,
                animation.interruptions,
                animation.completed_fades,
                ms,
                ms / animation.attempts as f64
            );
        }
        let spatial = self.simulation.propagation_stats();
        let (valid, total) = renderer.world_bounds_counts();
        println!(
            "[Scene] {} scenes | {} instances | bounds {valid}/{total} | last tick: {} visited, {} recomputed, {} reused, {} written",
            self.simulation.scenes().len(),
            renderer.model_instance_count(),
            spatial.visited,
            spatial.recomputed,
            spatial.reused,
            spatial.written
        );
        renderer.reset_stats();

        self.last_render_report = Instant::now();
    }
}

impl Application for ResonanceGame {
    fn on_start(&mut self) {
        println!("[Game] Resonance started");
        println!("[Player] WASD: simulated movement and visual locomotion; arrows: free camera");
        println!(
            "[Animation] I: demo | U: 2/64 actors | O: pause | R: locomotion 0/2/4 | T: playback rate | Y: skeleton/AABB"
        );
        println!("[Animation] F6: Wave without changing locomotion | F7: inspect first actor");
        println!("[Shadows] G: demo | H: toggle | M: depth map | J: filter | K: culling | N: LOD");
        println!("[Culling demo] C: load/unload stress scene | V: cycle culling mode");
        println!("[Batching demo] B: toggle reference/instanced rendering");
        println!("[Demo] Enter: load/unload | E: detach/attach | F: spawn/despawn satellite");
        println!("[Document room] F8: load/reload from project directory | F9: unload");
    }

    fn on_fixed_update(&mut self, dt: Duration, input: &InputState) {
        self.update_input_context(input);
        self.update_demo(input);
        self.update_document_room(input);
        self.update_performance_demo(input);
        self.update_shadow_demo(input);
        self.update_animation_demo(dt, input);

        let command = self.movement_command(input);

        self.simulation
            .apply_command(self.local_player, command)
            .expect("Failed to apply local player command");

        self.update_camera(dt, input);
        self.simulation
            .update(dt)
            .expect("Spatial propagation failed");

        // The authoritative velocity and transform now belong to this completed tick.
        if let (Some(renderer), Some(presentation)) =
            (self.renderer.as_mut(), self.player_presentation.as_mut())
        {
            let result = self
                .simulation
                .player_render_items()
                .map_err(|error| engine_renderer::RendererError::SceneInstance(error.to_string()))
                .and_then(|players| presentation.update(renderer, &players, dt));
            if let Err(error) = result {
                eprintln!("[Player presentation] {error}; rendering disabled");
                self.animation_demo = None;
                self.renderer = None;
                self.player_presentation = None;
                self.extraction = Default::default();
                self.shadow_demo = None;
            }
        }
        self.log_simulation_state();
    }

    fn on_render(&mut self, _alpha: f64) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };

        let mut items = self.simulation.render_items();
        // Player instances are reconciled exclusively in the fixed update.
        items.retain(|item| item.asset != game_simulation::PLAYER_MODEL);
        if let Err(error) = self.extraction.sync(renderer, &items) {
            eprintln!("[Render extraction] {error}");
            self.animation_demo = None;
            self.renderer = None;
            self.player_presentation = None;
            self.shadow_demo = None;
            self.extraction = Default::default();
            return;
        }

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

                self.animation_demo = None;
                self.renderer = None;
                self.player_presentation = None;
                self.shadow_demo = None;
                self.extraction = Default::default();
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
        self.animation_demo = None;
        self.renderer = None;
        self.player_presentation = None;
        self.shadow_demo = None;
        self.extraction = Default::default();
    }

    fn cursor_mode(&self) -> CursorMode {
        match self.input_context {
            InputContext::Exploration => CursorMode::Captured,
            InputContext::Phone => CursorMode::Free,
        }
    }
    fn on_window_created(&mut self, window: Arc<Window>) {
        println!("[Client] Initializing renderer");

        let mut renderer =
            pollster::block_on(Renderer::new_empty(window)).expect("Failed to initialize renderer");

        renderer.print_info();

        let mut extraction = crate::render_extraction::RenderExtraction::default();
        let models = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models");
        let mut player_presentation =
            crate::player_presentation::PlayerPresentation::new(&mut renderer, &models)
                .expect("Failed to register player presentation");
        player_presentation
            .update(
                &mut renderer,
                &self
                    .simulation
                    .player_render_items()
                    .expect("Failed to extract initial players"),
                Duration::ZERO,
            )
            .expect("Failed to create initial player instances");
        // Frame the taller humanoid initially; the camera remains free-moving.
        renderer.move_camera([0.0, 1.0, 0.0], 1.1);
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/models/demo_composite.glb");
        extraction
            .register(&mut renderer, game_simulation::DEMO_MODEL, &path)
            .expect("Failed to register demo model");
        extraction
            .register_performance_model(&mut renderer, game_simulation::PERFORMANCE_MODEL)
            .expect("Failed to register performance model");
        self.extraction = extraction;
        self.player_presentation = Some(player_presentation);
        self.shadow_demo = None;
        self.animation_demo = None;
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

    #[test]
    fn demo_commands_use_key_transitions_and_preserve_player() {
        let mut game = ResonanceGame::new();
        let mut input = InputState::default();
        assert_eq!(game.simulation.render_items().len(), 5);
        input.press(Key::F);
        game.on_fixed_update(DT, &input);
        assert_eq!(game.simulation.render_items().len(), 6);
        input.clear_transitions();
        game.on_fixed_update(DT, &input);
        assert_eq!(game.simulation.render_items().len(), 6);
        input.release(Key::F);
        input.press(Key::Enter);
        game.on_fixed_update(DT, &input);
        assert_eq!(game.simulation.render_items().len(), 1);
        assert!(game.demo_scene.is_none());
        assert_eq!(game.simulation.player_count(), 1);
    }
}
