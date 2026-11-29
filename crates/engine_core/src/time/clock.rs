use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct Clock {
    started_at: Instant,
    last_update: Instant,
    delta: Duration,
}

impl Clock {
    pub fn new() -> Self {
        let now = Instant::now();

        Self {
            started_at: now,
            last_update: now,
            delta: Duration::ZERO,
        }
    }

    pub fn update(&mut self) -> Duration {
        let now = Instant::now();

        self.delta = now.duration_since(self.last_update);
        self.last_update = now;

        self.delta
    }

    pub fn delta(&self) -> Duration {
        self.delta
    }

    pub fn elapsed(&self) -> Duration {
        self.started_at.elapsed()
    }
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}
