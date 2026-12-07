//! Independent policies for directional shadow rendering.

/// Filtering of depth comparisons in the main fragment shader.
#[repr(u32)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ShadowFilter {
    Hard = 0,
    #[default]
    Pcf3x3 = 1,
}

/// CPU caster selection against the light volume, never the main camera.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ShadowCulling {
    Disabled,
    Individual,
    #[default]
    Hierarchical,
}
