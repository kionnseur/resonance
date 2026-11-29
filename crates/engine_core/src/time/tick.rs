#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Tick(u64);

impl Tick {
    pub const fn new() -> Self {
        Self(0)
    }

    pub const fn value(&self) -> u64 {
        self.0
    }

    pub fn advance(&mut self) {
        self.0 += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_starts_at_zero() {
        let tick = Tick::new();

        assert_eq!(tick.value(), 0);
    }

    #[test]
    fn tick_advances() {
        let mut tick = Tick::new();

        tick.advance();
        tick.advance();

        assert_eq!(tick.value(), 2);
    }
}
