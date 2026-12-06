//! CPU-only demonstration of scene ownership and spatial hierarchies.
use std::time::Duration;

use engine_core::{
    ecs::{Entity, World},
    representation::ModelAppearance,
    scene::{SceneId, SceneRegistry, scene_of},
    spatial::{
        GlobalTransform, HierarchyError, LocalTransform, ReparentMode, attach, detach, parent_of,
    },
};
use glam::{Quat, Vec3};

use crate::{DEMO_MODEL, PERFORMANCE_MODEL, SimulationError};

#[derive(Clone, Copy)]
struct Orbit {
    phase: f32,
}

struct DemoChild;
struct DemoSatellite;

fn transform(position: Vec3, scale: f32) -> Result<LocalTransform, HierarchyError> {
    LocalTransform::from_trs(position, Quat::IDENTITY, Vec3::splat(scale))
        .map_err(HierarchyError::from)
}

pub(crate) fn load(
    world: &mut World,
    scenes: &mut SceneRegistry,
) -> Result<SceneId, SimulationError> {
    let root = transform(Vec3::new(-1.3, 0.0, -4.0), 0.8).map_err(SimulationError::Hierarchy)?;
    let child = transform(Vec3::new(1.7, 0.5, 0.0), 0.5).map_err(SimulationError::Hierarchy)?;
    let grandchild =
        transform(Vec3::new(0.0, 1.5, 0.0), 0.6).map_err(SimulationError::Hierarchy)?;
    let static_local =
        transform(Vec3::new(2.0, -0.5, -4.0), 0.7).map_err(SimulationError::Hierarchy)?;
    let child_global = GlobalTransform::from_root(root)
        .compose(child)
        .map_err(HierarchyError::from)
        .map_err(SimulationError::Hierarchy)?;
    let grandchild_global = child_global
        .compose(grandchild)
        .map_err(HierarchyError::from)
        .map_err(SimulationError::Hierarchy)?;
    let scene = scenes
        .create("Dynamic demo")
        .map_err(SimulationError::Scene)?;
    let root_entity = world.spawn((
        root,
        GlobalTransform::from_root(root),
        ModelAppearance(DEMO_MODEL),
        Orbit { phase: 0.0 },
    ));
    let child_entity = world.spawn((child, child_global, ModelAppearance(DEMO_MODEL), DemoChild));
    let grandchild_entity =
        world.spawn((grandchild, grandchild_global, ModelAppearance(DEMO_MODEL)));
    let static_entity = world.spawn((
        static_local,
        GlobalTransform::from_root(static_local),
        ModelAppearance(DEMO_MODEL),
    ));
    let entities = [root_entity, child_entity, grandchild_entity, static_entity];
    let result = (|| {
        scenes
            .assign(world, &entities, Some(scene))
            .map_err(SimulationError::Scene)?;
        attach(world, child_entity, root_entity, ReparentMode::KeepLocal)
            .map_err(SimulationError::Hierarchy)?;
        attach(
            world,
            grandchild_entity,
            child_entity,
            ReparentMode::KeepLocal,
        )
        .map_err(SimulationError::Hierarchy)?;
        Ok(scene)
    })();
    if result.is_err() {
        for entity in entities.into_iter().rev() {
            world.despawn(entity).expect("new demo entity");
        }
        scenes.unload(world, scene).expect("empty demo scene");
    }
    result
}

fn find_root(world: &World, scene: SceneId) -> Option<Entity> {
    world
        .query::<(Entity, &Orbit)>()
        .iter()
        .find_map(|(entity, _)| (scene_of(world, entity) == Some(scene)).then_some(entity))
}

pub(crate) fn toggle_attachment(
    world: &mut World,
    scenes: &SceneRegistry,
    scene: SceneId,
) -> Result<(), SimulationError> {
    let members = scenes
        .members(world, scene)
        .map_err(SimulationError::Scene)?;
    let Some(root) = find_root(world, scene) else {
        return Ok(());
    };
    let Some(child) = members
        .into_iter()
        .find(|&entity| world.get::<&DemoChild>(entity).is_ok())
    else {
        return Ok(());
    };
    if parent_of(world, child)
        .map_err(SimulationError::Hierarchy)?
        .is_some()
    {
        detach(world, child, ReparentMode::KeepWorld).map_err(SimulationError::Hierarchy)
    } else {
        attach(world, child, root, ReparentMode::KeepWorld).map_err(SimulationError::Hierarchy)
    }
}

pub(crate) fn toggle_satellite(
    world: &mut World,
    scenes: &SceneRegistry,
    scene: SceneId,
) -> Result<(), SimulationError> {
    let members = scenes
        .members(world, scene)
        .map_err(SimulationError::Scene)?;
    if let Some(entity) = members
        .into_iter()
        .find(|&entity| world.get::<&DemoSatellite>(entity).is_ok())
    {
        world
            .despawn(entity)
            .map_err(|_| SimulationError::Hierarchy(HierarchyError::MissingEntity(entity)))?;
        return Ok(());
    }
    let Some(root) = find_root(world, scene) else {
        return Ok(());
    };
    let local = transform(Vec3::new(-1.6, 0.5, 0.0), 0.45).map_err(SimulationError::Hierarchy)?;
    let global = engine_core::spatial::resolve_global(world, root)
        .and_then(|parent| parent.compose(local).map_err(HierarchyError::from))
        .map_err(SimulationError::Hierarchy)?;
    let entity = world.spawn((local, global, ModelAppearance(DEMO_MODEL), DemoSatellite));
    let result = (|| {
        scenes
            .assign(world, &[entity], Some(scene))
            .map_err(SimulationError::Scene)?;
        attach(world, entity, root, ReparentMode::KeepLocal).map_err(SimulationError::Hierarchy)
    })();
    if result.is_err() {
        world.despawn(entity).expect("new satellite");
    }
    result
}

/// Advance only the moving roots, in simulation time, never in render time.
pub(crate) fn animate(world: &mut World, dt: Duration) -> Result<(), HierarchyError> {
    let mut updates = Vec::new();
    for (entity, orbit, local) in world.query::<(Entity, &Orbit, &LocalTransform)>().iter() {
        let phase = (orbit.phase + dt.as_secs_f32() * 0.7).rem_euclid(std::f32::consts::TAU);
        if phase == orbit.phase {
            continue;
        }
        let next = LocalTransform::from_trs(
            Vec3::new(-1.3, 0.25 * phase.sin(), -4.0),
            Quat::from_rotation_y(phase),
            Vec3::splat(0.8),
        )?;
        if next != *local {
            updates.push((entity, Orbit { phase }, next));
        }
    }
    for (entity, orbit, local) in updates {
        world
            .insert(entity, (orbit, local))
            .map_err(|_| HierarchyError::MissingEntity(entity))?;
    }
    Ok(())
}

/// A moving root in the optional performance scene.
#[derive(Clone, Copy)]
struct PerformanceMotion {
    origin: Vec3,
    phase: f32,
}

/// Populate a separate scene using the dedicated performance asset.
pub(crate) fn load_performance(
    world: &mut World,
    scenes: &mut SceneRegistry,
) -> Result<SceneId, SimulationError> {
    let mut prepared = Vec::with_capacity(900);
    for z in -15..15 {
        for x in -15..15 {
            let origin = Vec3::new(x as f32 * 4.0, -0.5, z as f32 * 4.0 - 8.0);
            let local = transform(origin, 0.7).map_err(SimulationError::Hierarchy)?;
            prepared.push((origin, local));
        }
    }
    let scene = scenes
        .create("Culling performance demo")
        .map_err(SimulationError::Scene)?;
    let mut entities = Vec::with_capacity(prepared.len());
    for (index, (origin, local)) in prepared.into_iter().enumerate() {
        let entity = world.spawn((
            local,
            GlobalTransform::from_root(local),
            ModelAppearance(PERFORMANCE_MODEL),
        ));
        if index % 20 == 0 {
            world
                .insert_one(entity, PerformanceMotion { origin, phase: 0.0 })
                .expect("new performance entity");
        }
        entities.push(entity);
    }
    if let Err(error) = scenes.assign(world, &entities, Some(scene)) {
        for entity in entities {
            world.despawn(entity).expect("new performance entity");
        }
        scenes
            .unload(world, scene)
            .expect("empty performance scene");
        return Err(SimulationError::Scene(error));
    }
    Ok(scene)
}

/// Animate a small fraction of the scene independently of camera visibility.
pub(crate) fn animate_performance(world: &mut World, dt: Duration) -> Result<(), HierarchyError> {
    let mut updates = Vec::new();
    for (entity, motion) in world.query::<(Entity, &PerformanceMotion)>().iter() {
        let phase = (motion.phase + dt.as_secs_f32() * 0.7).rem_euclid(std::f32::consts::TAU);
        if phase == motion.phase {
            continue;
        }
        let local = LocalTransform::from_trs(
            motion.origin + Vec3::new(0.7 * phase.sin(), 0.4 * (1.0 - phase.cos()), 0.0),
            Quat::from_rotation_y(phase),
            Vec3::splat(0.7),
        )?;
        updates.push((entity, PerformanceMotion { phase, ..*motion }, local));
    }
    for (entity, motion, local) in updates {
        world
            .insert(entity, (motion, local))
            .map_err(|_| HierarchyError::MissingEntity(entity))?;
    }
    Ok(())
}
