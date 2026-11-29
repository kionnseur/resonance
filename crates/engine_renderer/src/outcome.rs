#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderOutcome {
    Presented,
    PresentedAndReconfigured,

    Skipped,
    Reconfigured,
    SurfaceRecreated,
}

impl RenderOutcome {
    pub const fn was_presented(self) -> bool {
        matches!(self, Self::Presented | Self::PresentedAndReconfigured)
    }

    pub const fn was_reconfigured(self) -> bool {
        matches!(self, Self::Reconfigured | Self::PresentedAndReconfigured)
    }
}
