use engine_core::time::Tick;

#[derive(Debug, Default)]
pub struct GameSimulation {
    tick: Tick,
}

impl GameSimulation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self) {
        self.tick.advance();
    }

    pub fn tick(&self) -> Tick {
        self.tick
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulation_advances() {
        let mut simulation = GameSimulation::new();

        for _ in 0..60 {
            simulation.update();
        }

        assert_eq!(simulation.tick().value(), 60);
    }
}
