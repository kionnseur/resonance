use std::num::NonZeroU32;
use std::time::Duration;

pub const MIN_PLAYERS: usize = 1;
pub const MAX_PLAYERS: usize = 4;

pub const DEFAULT_TICKS_PER_SECOND: NonZeroU32 = NonZeroU32::new(60).unwrap();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimulationConfig {
    player_limit: usize,
    ticks_per_second: NonZeroU32,
}

impl SimulationConfig {
    pub fn new(player_limit: usize, ticks_per_second: NonZeroU32) -> Self {
        assert!(
            (MIN_PLAYERS..=MAX_PLAYERS).contains(&player_limit),
            "Player limit must be between 1 and 4"
        );

        Self {
            player_limit,
            ticks_per_second,
        }
    }

    pub fn player_limit(&self) -> usize {
        self.player_limit
    }

    pub fn ticks_per_second(&self) -> NonZeroU32 {
        self.ticks_per_second
    }

    pub fn fixed_delta_time(&self) -> Duration {
        Duration::from_secs_f64(1.0 / f64::from(self.ticks_per_second.get()))
    }
}

impl Default for SimulationConfig {
    fn default() -> Self {
        Self::new(1, DEFAULT_TICKS_PER_SECOND)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_single_player_at_60_hz() {
        let config = SimulationConfig::default();

        assert_eq!(config.player_limit(), 1);
        assert_eq!(config.ticks_per_second().get(), 60);
    }

    #[test]
    fn custom_config_preserves_values() {
        let config = SimulationConfig::new(4, NonZeroU32::new(30).unwrap());

        assert_eq!(config.player_limit(), 4);
        assert_eq!(config.ticks_per_second().get(), 30);
    }

    #[test]
    fn delta_time_matches_tick_rate() {
        for frequency in [30, 60, 120] {
            let config = SimulationConfig::new(4, NonZeroU32::new(frequency).unwrap());

            let dt = config.fixed_delta_time();

            let expected = 1.0 / f64::from(frequency);

            assert!((dt.as_secs_f64() - expected).abs() < 0.000_000_001);
        }
    }

    #[test]
    #[should_panic(expected = "Player limit")]
    fn zero_player_limit_is_invalid() {
        SimulationConfig::new(0, DEFAULT_TICKS_PER_SECOND);
    }

    #[test]
    #[should_panic(expected = "Player limit")]
    fn excessive_player_limit_is_invalid() {
        SimulationConfig::new(5, DEFAULT_TICKS_PER_SECOND);
    }
}
