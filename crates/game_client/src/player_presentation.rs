//! Fixed-step player presentation. Gameplay owns translation and velocity.
use std::{collections::HashMap, path::Path, time::Duration};

use engine_core::{
    ecs::Entity,
    spatial::{GlobalTransform, LocalTransform, Velocity},
};
use engine_renderer::{
    HUMANOID_WALK_SPEED, Renderer, RendererError,
    animation::{ControllerInputs, ParameterId, ParameterValue},
};
use game_simulation::{PLAYER_MODEL, PlayerRenderItem};
use glam::Mat4;

use crate::render_extraction::RenderExtraction;

const ENTER_SPEED: f32 = 0.15;
const EXIT_SPEED: f32 = 0.05;
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Locomotion {
    moving: bool,
    yaw: f32,
}

impl Locomotion {
    fn evaluate(self, velocity: Velocity) -> Result<(Self, f32), RendererError> {
        if !velocity.x.is_finite() || !velocity.z.is_finite() {
            return Err(RendererError::SceneInstance(
                "Non-finite horizontal player velocity".into(),
            ));
        }
        let x = f64::from(velocity.x);
        let z = f64::from(velocity.z);
        let speed = x.hypot(z);
        let moving = if self.moving {
            speed > f64::from(EXIT_SPEED)
        } else {
            speed >= f64::from(ENTER_SPEED)
        };
        // The authored humanoid faces +Z. Retain its last heading at rest.
        let yaw = if moving { x.atan2(z) as f32 } else { self.yaw };
        // Hysteresis controls heading only; blend weights follow actual speed.
        let parameter = speed.min(f64::from(HUMANOID_WALK_SPEED)) as f32;
        Ok((Self { moving, yaw }, parameter))
    }

    fn transform(self, world: GlobalTransform) -> Result<GlobalTransform, RendererError> {
        // Player roots currently have translation only. Preserve the authoritative
        // origin and compose a local visual rotation without changing the ECS.
        let local = LocalTransform::from_matrix(world.matrix() * Mat4::from_rotation_y(self.yaw))
            .map_err(|error| {
            RendererError::SceneInstance(format!("Invalid player presentation transform: {error}"))
        })?;
        Ok(GlobalTransform::from_root(local))
    }
}

#[derive(Clone, Copy)]
struct LocomotionParameters {
    speed: ParameterId,
}

/// Separate complete-snapshot scope: static scene reconciliation cannot despawn
/// these actors, and rendering never advances their controllers.
pub(crate) struct PlayerPresentation {
    extraction: RenderExtraction,
    motion: HashMap<Entity, Locomotion>,
    parameters: Option<LocomotionParameters>,
}

impl PlayerPresentation {
    pub(crate) fn new(renderer: &mut Renderer, models: &Path) -> Result<Self, RendererError> {
        let mut extraction = RenderExtraction::default();
        let parameters = if renderer.supports_gpu_skinning() {
            let machine = extraction.register_humanoid(
                renderer,
                PLAYER_MODEL,
                &models.join("chapter12_humanoid.glb"),
            )?;
            let speed = machine.parameter_id("speed").ok_or_else(|| {
                RendererError::SceneInstance("Humanoid graph has no speed parameter".into())
            })?;
            Some(LocomotionParameters { speed })
        } else {
            extraction.register(renderer, PLAYER_MODEL, &models.join("demo_pyramid.glb"))?;
            println!("[Player] GPU skinning unavailable; using rigid player model");
            None
        };
        Ok(Self {
            extraction,
            motion: HashMap::new(),
            parameters,
        })
    }

    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        players: &[PlayerRenderItem],
        delta: Duration,
    ) -> Result<(), RendererError> {
        let mut items = Vec::with_capacity(players.len());
        let mut next = Vec::with_capacity(players.len());
        for player in players {
            let entity = player.item.entity;
            let previous = self.motion.get(&entity).copied().unwrap_or_default();
            let (motion, speed) = previous.evaluate(player.velocity)?;
            let mut item = player.item;
            item.transform = motion.transform(item.transform)?;
            items.push(item);
            next.push((entity, motion, speed));
        }
        self.extraction.sync(renderer, &items)?;
        // A full snapshot removes stale generational entity handles, including
        // a player despawned and respawned with the same logical PlayerId.
        self.motion
            .retain(|entity, _| self.extraction.instance(*entity).is_some());
        for (entity, motion, speed) in next {
            if let Some(parameters) = self.parameters {
                let instance = self.extraction.instance(entity).ok_or_else(|| {
                    RendererError::SceneInstance("Missing extracted player instance".into())
                })?;
                renderer.advance_instance_controller(
                    instance,
                    delta,
                    ControllerInputs {
                        parameters: &[(parameters.speed, ParameterValue::Float(speed))],
                        ..ControllerInputs::default()
                    },
                )?;
            }
            self.motion.insert(entity, motion);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn velocity(x: f32, z: f32) -> Velocity {
        Velocity { x, y: 0.0, z }
    }

    #[test]
    fn hysteresis_retains_heading_until_motion_resumes() {
        let initial = Locomotion::default();
        let (idle, _) = initial.evaluate(velocity(0.1, 0.0)).unwrap();
        assert!(!idle.moving);
        let (walk, _) = idle.evaluate(velocity(ENTER_SPEED, 0.0)).unwrap();
        assert!(walk.moving);
        let (held, _) = walk.evaluate(velocity(0.1, 0.0)).unwrap();
        assert!(held.moving);
        let (stopped, _) = held.evaluate(velocity(EXIT_SPEED, 0.0)).unwrap();
        assert!(!stopped.moving);
        assert_eq!(stopped.yaw, held.yaw);
        assert!(!stopped.evaluate(velocity(0.1, 0.0)).unwrap().0.moving);
    }

    #[test]
    fn facing_positive_z_matches_cardinal_and_diagonal_velocity() {
        let world = GlobalTransform::from_root(
            LocalTransform::from_translation(Vec3::new(1.0, 2.0, 3.0)).unwrap(),
        );
        for (x, z) in [
            (0.0, 4.0),
            (0.0, -4.0),
            (4.0, 0.0),
            (-4.0, 0.0),
            (2.0, -2.0),
        ] {
            let (motion, _) = Locomotion::default().evaluate(velocity(x, z)).unwrap();
            let transformed = motion.transform(world).unwrap();
            assert_eq!(transformed.translation(), world.translation());
            let facing = transformed.matrix().transform_vector3(Vec3::Z);
            assert!(facing.abs_diff_eq(Vec3::new(x, 0.0, z).normalize(), 1e-5));
        }
    }

    #[test]
    fn blend_parameter_uses_horizontal_magnitude_and_rejects_nonfinite_inputs() {
        let idle = Locomotion::default();
        let (_, speed) = idle.evaluate(velocity(4.0, 0.0)).unwrap();
        assert_eq!(speed, 4.0);
        let (_, diagonal) = idle
            .evaluate(velocity(4.0 / 2.0_f32.sqrt(), 4.0 / 2.0_f32.sqrt()))
            .unwrap();
        assert!((diagonal - speed).abs() < 1e-6);
        let (vertical, speed) = idle
            .evaluate(Velocity {
                x: 0.0,
                y: 99.0,
                z: 0.0,
            })
            .unwrap();
        assert!(!vertical.moving);
        assert_eq!(speed, 0.0);
        assert_eq!(
            idle.evaluate(velocity(f32::MAX, f32::MAX)).unwrap().1,
            HUMANOID_WALK_SPEED
        );
        assert!(idle.evaluate(velocity(f32::NAN, 0.0)).is_err());
        assert!(idle.evaluate(velocity(0.0, f32::INFINITY)).is_err());
    }

    #[test]
    fn blend_speed_is_continuous_across_heading_hysteresis() {
        let initial = Locomotion::default();
        let (idle, speed) = initial.evaluate(velocity(0.1, 0.0)).unwrap();
        assert!(!idle.moving);
        assert_eq!(speed, 0.1);
        let (walking, speed) = idle.evaluate(velocity(2.0, 0.0)).unwrap();
        assert!(walking.moving);
        assert_eq!(speed, 2.0);
        let (stopped, speed) = walking.evaluate(velocity(0.0, 0.0)).unwrap();
        assert!(!stopped.moving);
        assert_eq!(speed, 0.0);
        assert_eq!(stopped.yaw, walking.yaw);
    }

    #[test]
    fn identical_velocity_sequences_are_deterministic_and_independent() {
        let mut a = Locomotion::default();
        let mut b = Locomotion::default();
        let untouched = Locomotion::default();
        for v in [
            velocity(4.0, 0.0),
            velocity(0.1, 0.0),
            velocity(0.0, 0.0),
            velocity(0.0, -4.0),
        ] {
            let next_a = a.evaluate(v).unwrap();
            let next_b = b.evaluate(v).unwrap();
            assert_eq!(next_a, next_b);
            a = next_a.0;
            b = next_b.0;
        }
        assert_eq!(untouched, Locomotion::default());
        assert_ne!(a, untouched);
    }
}
