use std::time::Duration;

/// Accumulates frame timing statistics.
///
/// Measurements are grouped into periods.
/// The lifetime frame count is preserved across resets.
#[derive(Debug, Default)]
pub struct FrameStats {
    frame_count: u32,
    elapsed: Duration,

    total_frames: u64,
    min_frame_time: Option<Duration>,
    max_frame_time: Option<Duration>,
}

impl FrameStats {
    pub fn update(&mut self, delta: Duration) {
        self.frame_count += 1;
        self.total_frames += 1;
        self.elapsed += delta;
        self.min_frame_time = match self.min_frame_time {
            None => Some(delta),
            Some(previous) => Some(previous.min(delta)),
        };
        self.max_frame_time = match self.max_frame_time {
            None => Some(delta),
            Some(previous) => Some(previous.max(delta)),
        };
    }

    pub fn fps(&self) -> Option<f64> {
        if self.elapsed.is_zero() {
            return None;
        }
        Some(f64::from(self.frame_count) / self.elapsed.as_secs_f64())
    }

    /// Resets the current measurement period.
    ///
    /// The total number of recorded frames is preserved.
    pub fn reset(&mut self) {
        self.elapsed = Duration::ZERO;
        self.frame_count = 0;
        self.min_frame_time = None;
        self.max_frame_time = None;
    }

    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }

    pub fn average_frame_time(&self) -> Option<Duration> {
        if self.frame_count == 0 {
            return None;
        }
        Some(self.elapsed / self.frame_count)
    }

    pub fn min_frame_time(&self) -> Option<Duration> {
        self.min_frame_time
    }

    pub fn max_frame_time(&self) -> Option<Duration> {
        self.max_frame_time
    }

    pub fn total_frames(&self) -> u64 {
        self.total_frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_stats_have_no_measurements() {
        // Arrange
        let stats = FrameStats::default();

        // Assert
        assert_eq!(stats.fps(), None);
        assert_eq!(stats.average_frame_time(), None);
        assert_eq!(stats.min_frame_time(), None);
        assert_eq!(stats.max_frame_time(), None);
        assert_eq!(stats.total_frames(), 0);
        assert_eq!(stats.elapsed(), Duration::ZERO);
    }

    #[test]
    fn average_frame_time_is_correct() {
        // Arrange
        let mut stats = FrameStats::default();

        // Act
        stats.update(Duration::from_millis(10));
        stats.update(Duration::from_millis(20));
        stats.update(Duration::from_millis(30));

        // Assert
        assert_eq!(stats.average_frame_time(), Some(Duration::from_millis(20)));
    }

    #[test]
    fn min_frame_time_is_correct() {
        // Arrange
        let mut stats = FrameStats::default();

        // Act
        stats.update(Duration::from_millis(30));
        stats.update(Duration::from_millis(10));
        stats.update(Duration::from_millis(20));

        // Assert
        assert_eq!(stats.min_frame_time(), Some(Duration::from_millis(10)));
    }

    #[test]
    fn max_frame_time_is_correct() {
        // Arrange
        let mut stats = FrameStats::default();

        // Act
        stats.update(Duration::from_millis(10));
        stats.update(Duration::from_millis(30));
        stats.update(Duration::from_millis(20));

        // Assert
        assert_eq!(stats.max_frame_time(), Some(Duration::from_millis(30)));
    }

    #[test]
    fn fps_is_correct() {
        // Arrange
        let mut stats = FrameStats::default();

        // Act
        stats.update(Duration::from_millis(10));
        stats.update(Duration::from_millis(20));
        stats.update(Duration::from_millis(30));
        stats.update(Duration::from_millis(40));
        let fps = stats.fps().unwrap();

        // Assert
        assert!((fps - 40.0).abs() < 1e-6);
    }

    #[test]
    fn total_frames_is_correct() {
        // Arrange
        let mut stats = FrameStats::default();

        // Act
        stats.update(Duration::from_millis(10));
        stats.update(Duration::from_millis(20));
        stats.update(Duration::from_millis(30));
        stats.update(Duration::from_millis(40));

        // Assert
        assert_eq!(stats.total_frames(), 4);
    }

    #[test]
    fn reset_clears_measurements() {
        // Arrange
        let mut stats = FrameStats::default();

        // Act
        stats.update(Duration::from_millis(10));
        stats.update(Duration::from_millis(20));
        stats.update(Duration::from_millis(30));
        stats.reset();

        // Assert
        assert_eq!(stats.fps(), None);
        assert_eq!(stats.average_frame_time(), None);
        assert_eq!(stats.min_frame_time(), None);
        assert_eq!(stats.max_frame_time(), None);
        assert_eq!(stats.total_frames(), 3);
        assert_eq!(stats.elapsed(), Duration::ZERO);
    }

    #[test]
    fn reset_preserves_total_frames() {
        // Arrange
        let mut stats = FrameStats::default();

        // Act
        stats.update(Duration::from_millis(10));
        stats.update(Duration::from_millis(20));
        stats.update(Duration::from_millis(30));
        stats.reset();
        stats.update(Duration::from_millis(30));
        stats.update(Duration::from_millis(30));

        // Assert
        assert_eq!(stats.total_frames(), 5);
    }

    #[test]
    fn sub_milisecon_frame_is_valid() {
        // Arrange
        let mut stats = FrameStats::default();

        // Act
        stats.update(Duration::from_micros(500));
        let fps = stats.fps().unwrap();

        // Assert
        assert!((fps - 2000.0).abs() < 1e-6);
    }

    #[test]
    fn sub_millisecond_average_is_preserved() {
        let mut stats = FrameStats::default();

        stats.update(Duration::from_micros(200));
        stats.update(Duration::from_micros(800));

        // Assert
        assert_eq!(stats.average_frame_time(), Some(Duration::from_micros(500)));
    }
}
