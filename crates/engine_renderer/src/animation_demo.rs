//! Client-side animation laboratory. No simulation or network state is changed.

use std::{path::Path, sync::Arc, time::Duration};

use glam::{Mat4, Quat, Vec3};

use crate::{
    ModelId, ModelInstanceId, Renderer, RendererError,
    animation::{
        AnimationClip, AnimationController, AnimationSource, AnimationState, BlendTree1D,
        BlendTreeNode, Condition, ControllerInputs, ParameterDefinition, ParameterId,
        ParameterValue, PlaybackMode, StateId, StateMachine, StateTransition, TransitionConfig,
    },
};

struct Actor {
    id: ModelInstanceId,
    root: Mat4,
}

/// Owns the demo's renderer registrations and instance IDs. Explicitly despawn
/// before replacing a live scene; dropping the renderer also releases them.
pub struct AnimationDemo {
    actors: Vec<Actor>,
    floor: Option<ModelInstanceId>,
    marker_model: Option<ModelId>,
    markers: Vec<ModelInstanceId>,
    requested: usize,
    pending_action: bool,
    speed_index: usize,
    paused: bool,
    debug: bool,
}

const LOCOMOTION_SPEEDS: [f32; 3] = [0.0, 2.0, 4.0];
pub const HUMANOID_WALK_SPEED: f32 = 4.0;
const LOCOMOTION: StateId = StateId(0);
const WAVE: StateId = StateId(1);
const VELOCITY: ParameterId = ParameterId(0);

const SPEEDS: [f64; 4] = [1.0, 0.5, 2.0, 0.25];
pub(crate) const IDLE: StateId = StateId(0);
pub(crate) const WALK: StateId = StateId(1);
pub(crate) const ACTION: StateId = StateId(2);
pub(crate) const MOVING: ParameterId = ParameterId(0);
pub(crate) const ACTION_REQUESTED: ParameterId = ParameterId(1);

fn named_state(
    clips: &[Arc<AnimationClip>],
    name: &str,
    clip_name: &str,
    mode: PlaybackMode,
) -> Result<AnimationState, RendererError> {
    let mut matches = clips.iter().filter(|clip| clip.name() == Some(clip_name));
    let clip = matches
        .next()
        .ok_or_else(|| RendererError::SceneInstance(format!("Missing demo clip: {clip_name}")))?;
    if matches.next().is_some() {
        return Err(RendererError::SceneInstance(format!(
            "Ambiguous demo clip: {clip_name}"
        )));
    }
    Ok(AnimationState {
        name: name.into(),
        source: AnimationSource::Clip(Arc::clone(clip)),
        mode,
        speed: 1.0,
    })
}

/// The demo graph belongs to presentation, not to the generic controller.
/// Resolve authored clips by name, never by glTF array order.
pub fn humanoid_machine(clips: &[Arc<AnimationClip>]) -> Result<Arc<StateMachine>, RendererError> {
    let states = vec![
        named_state(clips, "Idle", "Idle", PlaybackMode::Loop)?,
        named_state(clips, "Walk", "Walk in place", PlaybackMode::Loop)?,
        named_state(clips, "Action", "Wave", PlaybackMode::Once)?,
    ];
    let parameters = vec![
        ParameterDefinition {
            name: "is_moving".into(),
            default: ParameterValue::Bool(false),
        },
        ParameterDefinition {
            name: "action_requested".into(),
            default: ParameterValue::Trigger(false),
        },
    ];
    let moving = |value| Condition::BoolEquals {
        parameter: MOVING,
        value,
    };
    let edge = |from, to, priority, millis, conditions| StateTransition {
        from,
        to,
        priority,
        conditions,
        config: TransitionConfig {
            duration: Duration::from_millis(millis),
            ..TransitionConfig::default()
        },
    };
    let transitions = vec![
        edge(IDLE, WALK, 5, 250, vec![moving(true)]),
        edge(WALK, IDLE, 5, 250, vec![moving(false)]),
        edge(
            IDLE,
            ACTION,
            100,
            150,
            vec![Condition::Trigger(ACTION_REQUESTED)],
        ),
        edge(
            WALK,
            ACTION,
            100,
            150,
            vec![Condition::Trigger(ACTION_REQUESTED)],
        ),
        edge(
            ACTION,
            WALK,
            20,
            250,
            vec![Condition::ClipFinished, moving(true)],
        ),
        edge(
            ACTION,
            IDLE,
            10,
            250,
            vec![Condition::ClipFinished, moving(false)],
        ),
    ];
    Ok(Arc::new(StateMachine::new(
        states,
        parameters,
        transitions,
        IDLE,
    )?))
}

/// Continuous presentation graph; the legacy graph remains available for regression tests.
pub fn humanoid_locomotion_machine(
    clips: &[Arc<AnimationClip>],
) -> Result<Arc<StateMachine>, RendererError> {
    let idle = named_state(clips, "Idle", "Idle", PlaybackMode::Loop)?;
    let walk = named_state(clips, "Walk", "Walk in place", PlaybackMode::Loop)?;
    let tree = Arc::new(BlendTree1D::new(vec![
        BlendTreeNode {
            position: 0.0,
            clip: Arc::clone(idle.source.clip().expect("Named clip")),
        },
        BlendTreeNode {
            position: HUMANOID_WALK_SPEED,
            clip: Arc::clone(walk.source.clip().expect("Named clip")),
        },
    ])?);
    let states = vec![
        AnimationState {
            name: "Locomotion".into(),
            source: AnimationSource::BlendTree1D {
                tree,
                parameter: VELOCITY,
            },
            mode: PlaybackMode::Loop,
            speed: 1.0,
        },
        named_state(clips, "Action", "Wave", PlaybackMode::Once)?,
    ];
    let parameters = vec![
        ParameterDefinition {
            name: "speed".into(),
            default: ParameterValue::Float(0.0),
        },
        ParameterDefinition {
            name: "action_requested".into(),
            default: ParameterValue::Trigger(false),
        },
    ];
    let transitions = vec![
        StateTransition {
            from: LOCOMOTION,
            to: WAVE,
            priority: 100,
            conditions: vec![Condition::Trigger(ACTION_REQUESTED)],
            config: TransitionConfig {
                duration: Duration::from_millis(150),
                ..TransitionConfig::default()
            },
        },
        StateTransition {
            from: WAVE,
            to: LOCOMOTION,
            priority: 20,
            conditions: vec![Condition::ClipFinished],
            config: TransitionConfig {
                duration: Duration::from_millis(250),
                ..TransitionConfig::default()
            },
        },
    ];
    Ok(Arc::new(StateMachine::new(
        states,
        parameters,
        transitions,
        LOCOMOTION,
    )?))
}

fn actor_root(index: usize, stress: bool) -> Mat4 {
    let (x, z) = if stress {
        (
            (index % 8) as f32 * 3.2 - 11.2,
            -4.0 - (index / 8) as f32 * 3.2,
        )
    } else {
        (if index == 0 { -1.5 } else { 1.5 }, -5.0)
    };
    Mat4::from_translation(Vec3::new(x, 0.0, z))
}

fn phase(index: usize, duration: f64) -> f64 {
    (index as f64 * 0.31) % duration.max(f64::EPSILON)
}

fn box_transform(center: Vec3, dimensions: Vec3) -> Mat4 {
    Mat4::from_scale_rotation_translation(dimensions, Quat::IDENTITY, center)
}

fn segment(a: Vec3, b: Vec3, thickness: f32) -> Option<Mat4> {
    let delta = b - a;
    let length = delta.length();
    if !length.is_finite() || length <= 1e-5 {
        return None;
    }
    Some(Mat4::from_scale_rotation_translation(
        Vec3::new(thickness, length, thickness),
        Quat::from_rotation_arc(Vec3::Y, delta / length),
        (a + b) * 0.5,
    ))
}

impl AnimationDemo {
    pub fn spawn(
        renderer: &mut Renderer,
        path: &Path,
        stress: bool,
    ) -> Result<Self, RendererError> {
        if !renderer.supports_gpu_skinning() {
            return Err(RendererError::SceneInstance(
                "GPU skinning unavailable for animation demo".into(),
            ));
        }
        let model = renderer.load_model(path)?;
        let mut demo = Self {
            actors: Vec::new(),
            floor: None,
            marker_model: None,
            markers: Vec::new(),
            requested: 0,
            pending_action: false,
            speed_index: 0,
            paused: false,
            debug: false,
        };
        let result = demo.populate(renderer, model, stress);
        renderer.unload_model(model);
        if let Err(error) = result {
            demo.despawn(renderer);
            return Err(error);
        }
        Ok(demo)
    }

    fn populate(
        &mut self,
        renderer: &mut Renderer,
        model: ModelId,
        stress: bool,
    ) -> Result<(), RendererError> {
        let animation = renderer.model_animation(model).ok_or_else(|| {
            RendererError::SceneInstance("Animation demo requires imported clips".into())
        })?;
        if !animation.has_skinning() || animation.clips().is_empty() {
            return Err(RendererError::SceneInstance(
                "Animation demo requires a skinned model and clips".into(),
            ));
        }
        let machine = humanoid_locomotion_machine(animation.clips())?;
        for index in 0..(if stress { 64 } else { 2 }) {
            let root = actor_root(index, stress);
            let mut controller = AnimationController::new(Arc::clone(&machine))?;
            let duration = controller
                .animation()
                .target()
                .tree_runtime()
                .ok_or_else(|| RendererError::SceneInstance("Expected a locomotion tree".into()))?
                .effective_period();
            let time = phase(index, duration);
            controller.advance(Duration::from_secs_f64(time))?;
            let id = renderer.spawn_model_instance(model, root)?;
            // Record the ID before any fallible operation so spawn rollback
            // removes it even when the initial controller pose is rejected.
            self.actors.push(Actor { id, root });
            renderer.attach_instance_controller(id, controller)?;
        }
        let floor_model = renderer.load_animation_demo_box(false)?;
        let floor = if stress {
            box_transform(Vec3::new(0.0, -0.15, -15.0), Vec3::new(30.0, 0.3, 29.0))
        } else {
            box_transform(Vec3::new(0.0, -0.15, -5.0), Vec3::new(9.0, 0.3, 7.0))
        };
        let result = renderer.spawn_model_instance(floor_model, floor);
        renderer.unload_model(floor_model);
        self.floor = Some(result?);
        renderer.set_shadows_enabled(true)?;
        Ok(())
    }

    pub fn despawn(mut self, renderer: &mut Renderer) {
        self.clear_markers(renderer);
        for actor in self.actors {
            renderer.despawn_model_instance(actor.id);
        }
        if let Some(id) = self.floor {
            renderer.despawn_model_instance(id);
        }
        if let Some(model) = self.marker_model {
            renderer.unload_model(model);
        }
    }

    pub fn is_stress(&self) -> bool {
        self.actors.len() > 2
    }

    pub fn actor_count(&self) -> usize {
        self.actors.len()
    }

    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        println!("[Animation] paused={}", self.paused);
    }

    pub fn cycle_speed(&mut self) {
        self.speed_index = (self.speed_index + 1) % SPEEDS.len();
        println!("[Animation] speed={}", SPEEDS[self.speed_index]);
    }

    /// Cycle the three demonstration speeds without changing gameplay.
    pub fn cycle_clip(&mut self) {
        self.requested = (self.requested + 1) % LOCOMOTION_SPEEDS.len();
        println!(
            "[Animation] requested locomotion={} units/s",
            LOCOMOTION_SPEEDS[self.requested]
        );
    }

    /// Queue a one-shot action independently of the current locomotion intent.
    pub fn request_action(&mut self) {
        self.pending_action = true;
        println!("[Animation] Wave requested (locomotion intent unchanged)");
    }

    /// Inspect committed state only; this does not evaluate clips or reset counters.
    pub fn report_first_actor(&self, renderer: &Renderer) -> Result<(), RendererError> {
        let Some(actor) = self.actors.first() else {
            return Ok(());
        };
        let controller = renderer.instance_controller(actor.id).ok_or_else(|| {
            RendererError::SceneInstance("Animation demo controller disappeared".into())
        })?;
        let animation = controller.animation();
        let target = animation.target();
        let source = if animation.uses_snapshot() {
            "Snapshot"
        } else if let Some(runtime) = animation.source_runtime() {
            if runtime.tree_runtime().is_some() {
                "Blend Tree"
            } else {
                "Clip"
            }
        } else {
            "None"
        };
        println!(
            "[Animation actor 0] state={} source={} fade_progress={:.1}% priority={:?} paused={} global_rate={:.2} target_rate={:.2} requested_speed={:?} trigger={:?}",
            controller.machine().states()[controller.state().0].name,
            source,
            animation.progress() * 100.0,
            controller.active_priority(),
            animation.is_paused(),
            animation.speed(),
            target.speed(),
            controller.parameter(VELOCITY)?,
            controller.parameter(ACTION_REQUESTED)?,
        );
        if let Some(tree) = target.tree_runtime() {
            println!(
                "[Animation] evaluated_speed={} weights={:?} phase={:.3} period={:.3}s",
                tree.parameter(),
                tree.weights(),
                tree.phase(),
                tree.effective_period()
            );
        } else if let Some(player) = target.player() {
            println!(
                "[Animation] clip={} time={:.3}/{:.3}s mode={:?}",
                player.clip().name().unwrap_or("Unnamed clip"),
                player.time(),
                player.clip().duration(),
                player.mode()
            );
        }
        Ok(())
    }

    pub fn update(
        &mut self,
        renderer: &mut Renderer,
        delta: Duration,
    ) -> Result<(), RendererError> {
        let mut parameters = vec![(
            VELOCITY,
            ParameterValue::Float(LOCOMOTION_SPEEDS[self.requested]),
        )];
        if self.pending_action {
            parameters.push((ACTION_REQUESTED, ParameterValue::Trigger(true)));
        }
        let inputs = ControllerInputs {
            parameters: &parameters,
            speed: Some(SPEEDS[self.speed_index]),
            paused: Some(self.paused),
            ..ControllerInputs::default()
        };
        for actor in &self.actors {
            renderer.advance_instance_controller(actor.id, delta, inputs)?;
        }
        self.pending_action = false;
        self.refresh_markers(renderer)
    }

    pub fn toggle_debug(&mut self, renderer: &mut Renderer) -> Result<(), RendererError> {
        if self.debug {
            self.debug = false;
            self.clear_markers(renderer);
        } else {
            if self.marker_model.is_none() {
                self.marker_model = Some(renderer.load_animation_demo_box(true)?);
            }
            self.debug = true;
            if let Err(error) = self.refresh_markers(renderer) {
                self.debug = false;
                self.clear_markers(renderer);
                return Err(error);
            }
        }
        println!("[Animation] skeleton and AABB markers={}", self.debug);
        Ok(())
    }

    fn clear_markers(&mut self, renderer: &mut Renderer) {
        for id in self.markers.drain(..) {
            renderer.despawn_model_instance(id);
        }
    }

    fn refresh_markers(&mut self, renderer: &mut Renderer) -> Result<(), RendererError> {
        if !self.debug {
            return Ok(());
        }
        let Some(actor) = self.actors.first() else {
            return Ok(());
        };
        let pose = renderer.instance_pose(actor.id).ok_or_else(|| {
            RendererError::SceneInstance("Animation demo actor disappeared".into())
        })?;
        let points: Vec<_> = pose
            .globals()
            .iter()
            .map(|m| (actor.root * *m).transform_point3(Vec3::ZERO))
            .collect();
        let mut transforms = Vec::new();
        // Draw the skeleton beside the first actor, not inside its opaque mesh.
        let offset = Vec3::new(-1.35, 0.0, 0.0);
        // Joint nodes only: omit the separate mesh root.
        for (joint, node) in pose.skeleton().nodes().iter().enumerate() {
            if let Some(parent) = node.parent {
                if let Some(rod) = segment(points[parent] + offset, points[joint] + offset, 0.025) {
                    transforms.push(rod);
                }
                transforms.push(box_transform(points[joint] + offset, Vec3::splat(0.055)));
            } else if pose
                .skeleton()
                .nodes()
                .iter()
                .any(|child| child.parent == Some(joint))
            {
                transforms.push(box_transform(points[joint] + offset, Vec3::splat(0.055)));
            }
        }
        if let Some(bounds) = renderer.animation_demo_bounds(actor.id) {
            let min = Vec3::from_array(bounds.min.map(|v| v as f32));
            let max = Vec3::from_array(bounds.max.map(|v| v as f32));
            let corners: [Vec3; 8] = std::array::from_fn(|i| {
                Vec3::new(
                    if i & 1 == 0 { min.x } else { max.x },
                    if i & 2 == 0 { min.y } else { max.y },
                    if i & 4 == 0 { min.z } else { max.z },
                )
            });
            for (i, &corner) in corners.iter().enumerate() {
                for bit in [1, 2, 4] {
                    if i & bit == 0
                        && let Some(rod) = segment(corner, corners[i | bit], 0.018)
                    {
                        transforms.push(rod);
                    }
                }
            }
        }
        let model = self.marker_model.expect("Debug markers require a model");
        while self.markers.len() > transforms.len() {
            renderer.despawn_model_instance(self.markers.pop().expect("Nonempty marker list"));
        }
        for (index, transform) in transforms.into_iter().enumerate() {
            if let Some(&id) = self.markers.get(index) {
                renderer.set_instance_transform(id, transform)?;
            } else {
                let id = renderer.spawn_model_instance(model, transform)?;
                renderer.set_demo_marker(id);
                self.markers.push(id);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_action_request_preserves_locomotion_intent() {
        let mut demo = AnimationDemo {
            actors: Vec::new(),
            floor: None,
            marker_model: None,
            markers: Vec::new(),
            requested: 0,
            pending_action: false,
            speed_index: 0,
            paused: false,
            debug: false,
        };
        demo.request_action();
        assert_eq!(demo.requested, 0);
        assert!(demo.pending_action);
        demo.pending_action = false;
        demo.cycle_clip();
        assert_eq!(demo.requested, 1);
        demo.request_action();
        assert_eq!(demo.requested, 1);
        assert!(demo.pending_action);
        demo.request_action();
        assert!(demo.pending_action);
    }

    #[test]
    fn grid_and_debug_segments_are_valid() {
        let positions: Vec<_> = (0..64)
            .map(|i| actor_root(i, true).transform_point3(Vec3::ZERO))
            .collect();
        for (index, point) in positions.iter().enumerate() {
            assert!(
                positions[..index]
                    .iter()
                    .all(|other| other.distance(*point) > 3.0)
            );
        }
        let a = Vec3::new(1.0, 2.0, 3.0);
        let b = Vec3::new(1.0, -2.0, 3.0);
        let matrix = segment(a, b, 0.025).unwrap();
        assert!(
            matrix
                .transform_point3(Vec3::NEG_Y * 0.5)
                .abs_diff_eq(a, 1e-5)
        );
        assert!(matrix.transform_point3(Vec3::Y * 0.5).abs_diff_eq(b, 1e-5));
        assert!(segment(a, a, 0.025).is_none());
        assert!(phase(2, 1.0) > phase(1, 1.0));
    }
}
