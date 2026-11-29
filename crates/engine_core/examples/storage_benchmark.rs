use std::hint::black_box;
use std::time::Instant;

use engine_core::educational_ecs::{ComponentStorage, SparseSet, World};
use engine_core::spatial::Position;

const ENTITY_COUNT: usize = 100_000;
const ITERATIONS: usize = 100;

fn main() {
    let mut world = World::new();

    let mut hashmap = ComponentStorage::<Position>::new();
    let mut sparse = SparseSet::<Position>::new();

    for _ in 0..ENTITY_COUNT {
        let entity = world.spawn();

        hashmap.insert(entity, Position::default());
        sparse.insert(entity, Position::default());
    }

    // Warm-up.
    for (_, position) in hashmap.iter_mut() {
        position.x += 1.0;
    }

    for (_, position) in sparse.iter_mut() {
        position.x += 1.0;
    }

    let start = Instant::now();

    for _ in 0..ITERATIONS {
        for (_, position) in hashmap.iter_mut() {
            position.x += 1.0;
        }

        black_box(&hashmap);
    }

    let hashmap_elapsed = start.elapsed();

    let start = Instant::now();

    for _ in 0..ITERATIONS {
        for (_, position) in sparse.iter_mut() {
            position.x += 1.0;
        }

        black_box(&sparse);
    }

    let sparse_elapsed = start.elapsed();

    println!("Entities: {ENTITY_COUNT}");
    println!("Iterations: {ITERATIONS}");

    println!("HashMap: {hashmap_elapsed:?}");
    println!("SparseSet: {sparse_elapsed:?}");

    println!(
        "Ratio: {:.2}x",
        hashmap_elapsed.as_secs_f64() / sparse_elapsed.as_secs_f64()
    );
}
