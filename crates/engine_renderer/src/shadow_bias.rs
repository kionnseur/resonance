//! Validated depth-bias settings for standard-Z directional shadows.

use std::{error::Error, fmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShadowBiasError {
    ConstantOutOfRange,
    SlopeOutOfRange,
    ReceiverOutOfRange,
}

impl fmt::Display for ShadowBiasError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::ConstantOutOfRange => "Constant shadow bias must be in [0, 65536]",
            Self::SlopeOutOfRange => "Slope shadow bias must be finite and in [0, 16]",
            Self::ReceiverOutOfRange => "Receiver shadow bias must be finite and in [0, 0.05]",
        };
        f.write_str(message)
    }
}

impl Error for ShadowBiasError {}

/// Non-negative bias for the depth-only rasterizer and receiver comparison.
/// The bounds are engine policy, not hardware limits or quality guarantees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowBias {
    constant: i32,
    slope_scale: f32,
    receiver: f32,
}

impl ShadowBias {
    /// Reproduce the unbiased shadow comparison from chapter 11.F.
    pub const ZERO: Self = Self {
        constant: 0,
        slope_scale: 0.0,
        receiver: 0.0,
    };

    /// Constant is in format-dependent units; receiver is in normalized depth.
    pub fn new(constant: i32, slope_scale: f32, receiver: f32) -> Result<Self, ShadowBiasError> {
        if !(0..=65536).contains(&constant) {
            return Err(ShadowBiasError::ConstantOutOfRange);
        }
        if !(0.0..=16.0).contains(&slope_scale) {
            return Err(ShadowBiasError::SlopeOutOfRange);
        }
        if !(0.0..=0.05).contains(&receiver) {
            return Err(ShadowBiasError::ReceiverOutOfRange);
        }
        Ok(Self {
            constant,
            slope_scale,
            receiver,
        })
    }

    #[must_use]
    pub fn constant(self) -> i32 {
        self.constant
    }

    #[must_use]
    pub fn slope_scale(self) -> f32 {
        self.slope_scale
    }

    #[must_use]
    pub fn receiver(self) -> f32 {
        self.receiver
    }

    pub(crate) fn raster_state(self) -> wgpu::DepthBiasState {
        wgpu::DepthBiasState {
            constant: self.constant,
            slope_scale: self.slope_scale,
            // Avoid requiring optional depth-bias-clamp support.
            clamp: 0.0,
        }
    }
}

impl Default for ShadowBias {
    fn default() -> Self {
        // Initial tuning values, not measured on a particular GPU or scene.
        Self {
            constant: 2,
            slope_scale: 1.0,
            receiver: 0.0005,
        }
    }
}
