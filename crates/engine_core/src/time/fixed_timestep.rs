use std::num::NonZeroU32;
use std::time::Duration;

#[derive(Debug)]
pub struct FixedTimeStep {
    step: Duration,
    accumulator: Duration,
}

impl FixedTimeStep {
    pub fn new(tick_rate: NonZeroU32) -> Self {
        let step = Duration::from_secs_f64(1.0 / f64::from(tick_rate.get()));

        Self {
            step,
            accumulator: Duration::ZERO,
        }
    }

    pub fn accumulate(&mut self, delta: Duration) {
        self.accumulator += delta;
    }

    pub fn consume_step(&mut self) -> bool {
        if self.accumulator >= self.step {
            self.accumulator -= self.step;

            true
        } else {
            false
        }
    }

    pub fn step(&self) -> Duration {
        self.step
    }

    pub fn accumulator(&self) -> Duration {
        self.accumulator
    }

    pub fn alpha(&self) -> f64 {
        self.accumulator.as_secs_f64() / self.step.as_secs_f64()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_timestep() -> FixedTimeStep {
        FixedTimeStep::new(NonZeroU32::new(60).unwrap())
    }

    #[test]
    fn accumulator_starts_empty() {
        let mut timestep = create_timestep();

        assert_eq!(timestep.accumulator(), Duration::ZERO);

        assert!(!timestep.consume_step());
    }

    #[test]
    fn insufficient_time_does_not_produce_tick() {
        let mut timestep = create_timestep();

        timestep.accumulate(Duration::from_millis(5));

        assert!(!timestep.consume_step());
    }

    #[test]
    fn exact_step_produces_one_tick() {
        let mut timestep = create_timestep();

        timestep.accumulate(timestep.step());

        assert!(timestep.consume_step());
        assert!(!timestep.consume_step());

        assert_eq!(timestep.accumulator(), Duration::ZERO);
    }

    #[test]
    fn multiple_steps_are_consumed() {
        let mut timestep = create_timestep();

        timestep.accumulate(timestep.step() * 3);

        let mut ticks = 0;

        while timestep.consume_step() {
            ticks += 1;
        }

        assert_eq!(ticks, 3);
    }

    #[test]
    fn remaining_time_is_preserved() {
        let mut timestep = create_timestep();

        let remaining = Duration::from_millis(5);

        timestep.accumulate(timestep.step() * 2 + remaining);

        while timestep.consume_step() {}

        assert_eq!(timestep.accumulator(), remaining);
    }

    #[test]
    fn interpolation_alpha_is_correct() {
        let mut timestep = create_timestep();

        timestep.accumulate(timestep.step() / 2);

        assert!((timestep.alpha() - 0.5).abs() < 1e-6);
    }
}
