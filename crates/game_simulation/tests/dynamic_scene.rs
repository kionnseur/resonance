use std::time::Duration;

use engine_core::spatial::Position;
use game_simulation::{DEMO_MODEL, GameSimulation, PlayerId};

#[test]
fn dynamic_scene_lifecycle_keeps_player() {
    let mut sim = GameSimulation::new();
    sim.spawn_player(PlayerId::new(1), Position::default())
        .unwrap();
    let scene = sim.load_demo_scene().unwrap();
    assert_eq!(sim.render_items().len(), 5);
    let dt = Duration::from_millis(16);
    sim.update(dt).unwrap();
    sim.update(dt).unwrap();
    assert_eq!(sim.propagation_stats().recomputed, 3);
    sim.toggle_demo_attachment(scene).unwrap();
    sim.update(dt).unwrap();
    sim.update(dt).unwrap();
    assert_eq!(sim.propagation_stats().recomputed, 1);
    sim.toggle_demo_satellite(scene).unwrap();
    sim.update(dt).unwrap();
    assert_eq!(sim.render_items().len(), 6);
    sim.toggle_demo_satellite(scene).unwrap();
    assert_eq!(sim.render_items().len(), 5);
    assert_eq!(sim.unload_scene(scene).unwrap(), 4);
    sim.update(dt).unwrap();
    assert_eq!(sim.render_items().len(), 1);
    assert_eq!(sim.player_count(), 1);
    assert_eq!(
        sim.snapshot().unwrap().players[0].position,
        Position::default()
    );
    assert_ne!(sim.load_demo_scene().unwrap(), scene);
}

#[test]
fn scene_animation_changes_only_the_moving_subtree() {
    let mut sim = GameSimulation::new();
    sim.load_demo_scene().unwrap();
    let before = sim.render_items();
    sim.update(Duration::from_millis(100)).unwrap();
    let after = sim.render_items();
    let changed = before
        .iter()
        .filter(|item| {
            item.asset == DEMO_MODEL
                && after
                    .iter()
                    .any(|next| next.entity == item.entity && next.transform != item.transform)
        })
        .count();
    assert_eq!(changed, 3);
}
