use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use engine_core::ecs::{Entity, Schedule, World};
use engine_core::scene::document::SpawnDocument;
use engine_core::scene::identity::{AssetId, StableId};
use engine_core::scene::instantiate::{InstantiationError, LoadedDocument, replace_scene};
use engine_core::scene::validation::ValidatedScenePlan;
use engine_core::scene::{SceneId, SceneRegistry};

use crate::demo;
use engine_core::representation::{
    ModelAppearance, ModelAssetId, RenderItem, extract_render_items,
};
use engine_core::spatial::PropagationStats;
use engine_core::spatial::{
    GlobalTransform, HierarchyError, LocalTransform, Position, TransformPropagation, Velocity,
    despawn_preserving_children,
};
use glam::Vec3;

use engine_core::time::Tick;

use crate::SimulationConfig;
use crate::components::{MovementIntent, MovementSpeed};
use crate::systems::player_movement_system;

use crate::{
    Player, PlayerCommand, PlayerId, PlayerRenderItem, PlayerSnapshot, SimulationError,
    WorldSnapshot,
};

pub struct GameSimulation {
    tick: Tick,
    world: World,
    schedule: Schedule,
    propagation: TransformPropagation,
    scenes: SceneRegistry,
    loaded_document: Option<LoadedDocument>,
    propagation_stats: PropagationStats,

    players: HashMap<PlayerId, Entity>,
    config: SimulationConfig,
}

impl GameSimulation {
    pub fn new() -> Self {
        Self::with_config(SimulationConfig::default())
    }

    pub fn with_player_limit(player_limit: usize) -> Self {
        let config =
            SimulationConfig::new(player_limit, SimulationConfig::default().ticks_per_second());

        Self::with_config(config)
    }

    pub fn with_config(config: SimulationConfig) -> Self {
        let mut schedule = Schedule::new();

        schedule.add_system(player_movement_system);

        Self {
            tick: Tick::default(),
            world: World::new(),
            schedule,
            propagation: TransformPropagation::new(),
            scenes: SceneRegistry::new(),
            loaded_document: None,
            propagation_stats: PropagationStats::default(),
            players: HashMap::new(),
            config,
        }
    }
    pub fn config(&self) -> &SimulationConfig {
        &self.config
    }
    pub fn player_limit(&self) -> usize {
        self.config.player_limit()
    }
    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    pub fn spawn_player(
        &mut self,
        id: PlayerId,
        position: Position,
    ) -> Result<(), SimulationError> {
        if self.players.contains_key(&id) {
            return Err(SimulationError::PlayerAlreadyExists(id));
        }

        if self.players.len() >= self.config.player_limit() {
            return Err(SimulationError::PlayerLimitReached);
        }

        let local = LocalTransform::from_translation(Vec3::new(position.x, position.y, position.z))
            .map_err(HierarchyError::from)
            .map_err(SimulationError::Hierarchy)?;
        let entity = self.world.spawn((
            Player { id },
            local,
            GlobalTransform::from_root(local),
            ModelAppearance(crate::PLAYER_MODEL),
            Velocity::default(),
            MovementIntent::default(),
            MovementSpeed::default(),
        ));

        self.players.insert(id, entity);

        Ok(())
    }

    pub fn despawn_player(&mut self, id: PlayerId) -> Result<(), SimulationError> {
        let entity = self
            .players
            .get(&id)
            .copied()
            .ok_or(SimulationError::UnknownPlayer(id))?;

        despawn_preserving_children(&mut self.world, entity).map_err(SimulationError::Hierarchy)?;

        self.players.remove(&id);

        Ok(())
    }

    pub fn apply_command(
        &mut self,
        player_id: PlayerId,
        command: PlayerCommand,
    ) -> Result<(), SimulationError> {
        let entity = self
            .players
            .get(&player_id)
            .copied()
            .ok_or(SimulationError::UnknownPlayer(player_id))?;

        let intent = match command {
            PlayerCommand::Move { x, z } => {
                if !x.is_finite() || !z.is_finite() {
                    return Err(SimulationError::InvalidMovement);
                }

                let x = x.clamp(-1.0, 1.0);
                let z = z.clamp(-1.0, 1.0);

                let length = x.hypot(z).max(1.0);

                MovementIntent {
                    x: x / length,
                    z: z / length,
                }
            }

            PlayerCommand::Stop => MovementIntent::default(),
        };

        let mut component = self
            .world
            .get::<&mut MovementIntent>(entity)
            .map_err(|_| SimulationError::MissingPlayerComponents(player_id))?;

        *component = intent;

        Ok(())
    }
    pub fn snapshot(&self) -> Result<WorldSnapshot, SimulationError> {
        let mut players = Vec::with_capacity(self.players.len());

        for (&id, &entity) in &self.players {
            let translation = self
                .world
                .get::<&GlobalTransform>(entity)
                .map_err(|_| SimulationError::MissingPlayerComponents(id))?
                .translation();
            let position = Position {
                x: translation.x,
                y: translation.y,
                z: translation.z,
            };

            let velocity = *self
                .world
                .get::<&Velocity>(entity)
                .map_err(|_| SimulationError::MissingPlayerComponents(id))?;

            players.push(PlayerSnapshot {
                id,
                position,
                velocity,
            });
        }

        players.sort_unstable_by_key(|player| player.id);

        Ok(WorldSnapshot {
            tick: self.tick,
            players,
        })
    }

    /// Load a CPU-only demonstration scene. Players remain persistent roots.
    pub fn load_demo_scene(&mut self) -> Result<SceneId, SimulationError> {
        demo::load(&mut self.world, &mut self.scenes)
    }

    /// Load the optional CPU-only culling demonstration.
    pub fn load_performance_scene(&mut self) -> Result<SceneId, SimulationError> {
        demo::load_performance(&mut self.world, &mut self.scenes)
    }

    pub fn toggle_demo_attachment(&mut self, scene: SceneId) -> Result<(), SimulationError> {
        demo::toggle_attachment(&mut self.world, &self.scenes, scene)
    }

    pub fn toggle_demo_satellite(&mut self, scene: SceneId) -> Result<(), SimulationError> {
        demo::toggle_satellite(&mut self.world, &self.scenes, scene)
    }

    pub fn propagation_stats(&self) -> PropagationStats {
        self.propagation_stats
    }

    /// Replace the managed document scene without affecting players or demo scenes.
    pub fn load_document_scene(
        &mut self,
        plan: &ValidatedScenePlan,
        bindings: &BTreeMap<AssetId, ModelAssetId>,
    ) -> Result<SceneId, InstantiationError> {
        let previous = self.loaded_document.as_ref().map(LoadedDocument::scene);
        let loaded = replace_scene(&mut self.world, &mut self.scenes, previous, plan, bindings)?;
        let scene = loaded.scene();
        self.loaded_document = Some(loaded);
        Ok(scene)
    }

    pub fn loaded_document(&self) -> Option<&LoadedDocument> {
        self.loaded_document.as_ref()
    }

    pub fn document_spawns(&self) -> Vec<(StableId, SpawnDocument, GlobalTransform)> {
        self.loaded_document
            .as_ref()
            .map_or_else(Vec::new, |loaded| loaded.spawns(&self.world))
    }

    pub fn unload_scene(&mut self, scene: SceneId) -> Result<usize, SimulationError> {
        let count = self
            .scenes
            .unload(&mut self.world, scene)
            .map_err(SimulationError::Scene)?;
        if self
            .loaded_document
            .as_ref()
            .is_some_and(|loaded| loaded.scene() == scene)
        {
            self.loaded_document = None;
        }
        Ok(count)
    }

    pub fn scenes(&self) -> &SceneRegistry {
        &self.scenes
    }

    /// Read player appearance, world transform and velocity together after propagation.
    /// Sorting gives presentation a stable player order independent of HashMap order.
    pub fn player_render_items(&self) -> Result<Vec<PlayerRenderItem>, SimulationError> {
        let mut items = Vec::with_capacity(self.players.len());
        for (&id, &entity) in &self.players {
            let missing = |_| SimulationError::MissingPlayerComponents(id);
            let appearance = self
                .world
                .get::<&ModelAppearance>(entity)
                .map_err(missing)?;
            let transform = *self
                .world
                .get::<&GlobalTransform>(entity)
                .map_err(missing)?;
            let velocity = *self.world.get::<&Velocity>(entity).map_err(missing)?;
            items.push(PlayerRenderItem {
                id,
                item: RenderItem {
                    entity,
                    asset: appearance.0,
                    transform,
                },
                velocity,
            });
        }
        items.sort_unstable_by_key(|item| item.id);
        Ok(items)
    }

    pub fn render_items(&self) -> Vec<RenderItem> {
        extract_render_items(&self.world)
    }

    pub fn update(&mut self, dt: Duration) -> Result<(), SimulationError> {
        self.schedule.run(&mut self.world, dt);
        engine_core::systems::local_movement_system(&mut self.world, dt)
            .map_err(HierarchyError::from)
            .map_err(SimulationError::Hierarchy)?;
        demo::animate(&mut self.world, dt).map_err(SimulationError::Hierarchy)?;
        demo::animate_performance(&mut self.world, dt).map_err(SimulationError::Hierarchy)?;
        self.propagation_stats = self
            .propagation
            .propagate(&mut self.world)
            .map_err(SimulationError::Hierarchy)?;
        self.tick.advance();
        Ok(())
    }
}

impl Default for GameSimulation {
    fn default() -> Self {
        Self::new()
    }
}
