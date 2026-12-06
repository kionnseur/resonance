use std::{collections::HashMap, time::Duration};

use engine_core::spatial::Position;
use game_simulation::{GameSimulation, PERFORMANCE_MODEL, PlayerId};

#[test]
fn performance_scene_moves_only_45_roots_and_unloads_independently() {
    let mut sim = GameSimulation::new();
    sim.spawn_player(PlayerId::new(1), Position::default())
        .unwrap();
    let scene = sim.load_performance_scene().unwrap();
    let before: HashMap<_, _> = sim
        .render_items()
        .into_iter()
        .filter(|item| item.asset == PERFORMANCE_MODEL)
        .map(|item| (item.entity, item.transform))
        .collect();
    assert_eq!(before.len(), 900);
    sim.update(Duration::from_millis(100)).unwrap();
    let after = sim.render_items();
    assert_eq!(after.len(), 901);
    assert_eq!(
        after
            .iter()
            .filter(|item| before
                .get(&item.entity)
                .is_some_and(|matrix| *matrix != item.transform))
            .count(),
        45
    );
    assert_eq!(sim.unload_scene(scene).unwrap(), 900);
    sim.update(Duration::from_millis(100)).unwrap();
    assert_eq!(sim.render_items().len(), 1);
    assert_eq!(sim.player_count(), 1);
    assert_ne!(sim.load_performance_scene().unwrap(), scene);
}
