use game_simulation::GameSimulation;

fn main() {
    println!("[Server] Starting simulation");

    let mut simulation = GameSimulation::new();

    for _ in 0..60 {
        simulation.update();
    }

    println!("[Server] Current tick: {}", simulation.tick().value());

    println!("[Server] Shutdown");
}
