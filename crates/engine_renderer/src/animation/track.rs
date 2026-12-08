use glam::{Quat, Vec3};

use super::{AnimationError, LocalPose};

/// Supported glTF sampler interpolation modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interpolation {
    Step,
    Linear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrackProperty {
    Translation,
    Rotation,
    Scale,
}

/// A typed output array; a track animates exactly one property.
#[derive(Debug, Clone)]
pub enum TrackValues {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
}

impl TrackValues {
    pub fn property(&self) -> TrackProperty {
        match self {
            Self::Translation(_) => TrackProperty::Translation,
            Self::Rotation(_) => TrackProperty::Rotation,
            Self::Scale(_) => TrackProperty::Scale,
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Translation(values) | Self::Scale(values) => values.len(),
            Self::Rotation(values) => values.len(),
        }
    }

    fn validate(&mut self, node: usize) -> Result<(), AnimationError> {
        let invalid = |key| AnimationError::InvalidKeyValue { node, key };
        match self {
            Self::Translation(values) => {
                for (key, value) in values.iter().enumerate() {
                    if !value.is_finite() {
                        return Err(invalid(key));
                    }
                }
            }
            Self::Rotation(values) => {
                for (key, value) in values.iter_mut().enumerate() {
                    let length = value.length_squared();
                    if !length.is_finite() || (length - 1.0).abs() > 1e-4 {
                        return Err(invalid(key));
                    }
                    *value = value.normalize();
                }
            }
            Self::Scale(values) => {
                for (key, &value) in values.iter().enumerate() {
                    let local = LocalPose::Trs {
                        translation: Vec3::ZERO,
                        rotation: Quat::IDENTITY,
                        scale: value,
                    };
                    if local.validated().is_none() {
                        return Err(invalid(key));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Immutable, validated keys targeting one internal skeleton node.
#[derive(Debug)]
pub struct AnimationTrack {
    node: usize,
    times: Vec<f32>,
    values: TrackValues,
    interpolation: Interpolation,
}

impl AnimationTrack {
    pub fn new(
        node: usize,
        times: Vec<f32>,
        mut values: TrackValues,
        interpolation: Interpolation,
    ) -> Result<Self, AnimationError> {
        if times.is_empty() {
            return Err(AnimationError::EmptyTrack { node });
        }
        if times.len() != values.len() {
            return Err(AnimationError::WrongKeyCount {
                node,
                expected: times.len(),
                actual: values.len(),
            });
        }
        for (key, &time) in times.iter().enumerate() {
            if !time.is_finite() || time < 0.0 || (key > 0 && time <= times[key - 1]) {
                return Err(AnimationError::InvalidKeyTime { node, key });
            }
        }
        values.validate(node)?;
        Ok(Self {
            node,
            times,
            values,
            interpolation,
        })
    }

    pub fn node(&self) -> usize {
        self.node
    }

    pub fn times(&self) -> &[f32] {
        &self.times
    }

    pub fn values(&self) -> &TrackValues {
        &self.values
    }

    pub fn property(&self) -> TrackProperty {
        self.values.property()
    }

    pub fn interpolation(&self) -> Interpolation {
        self.interpolation
    }

    pub(super) fn end_time(&self) -> f64 {
        f64::from(self.times[self.times.len() - 1])
    }

    /// Hold the first/last key outside this track's own time range.
    fn interval(&self, time: f64) -> (usize, usize, f64) {
        let upper = self.times.partition_point(|&key| f64::from(key) <= time);
        if upper == 0 {
            return (0, 0, 0.0);
        }
        let lower = upper - 1;
        if upper == self.times.len() || self.interpolation == Interpolation::Step {
            return (lower, lower, 0.0);
        }
        let start = f64::from(self.times[lower]);
        let end = f64::from(self.times[upper]);
        (lower, upper, (time - start) / (end - start))
    }

    /// Clip validation guarantees that the target has a TRS default local.
    pub(super) fn apply(&self, time: f64, local: &mut LocalPose) -> Result<(), AnimationError> {
        let LocalPose::Trs {
            translation,
            rotation,
            scale,
        } = local
        else {
            return Err(AnimationError::MatrixTrackTarget { node: self.node });
        };
        let (a, b, alpha) = self.interval(time);
        match &self.values {
            TrackValues::Translation(values) => {
                *translation = lerp_vec3(values[a], values[b], alpha);
            }
            TrackValues::Rotation(values) => {
                *rotation = slerp_rotation(values[a], values[b], alpha);
            }
            TrackValues::Scale(values) => {
                *scale = lerp_vec3(values[a], values[b], alpha);
            }
        }
        Ok(())
    }
}

// A wider intermediate avoids overflowing (b - a) for finite f32 endpoints.
pub(super) fn lerp_vec3(a: Vec3, b: Vec3, alpha: f64) -> Vec3 {
    if alpha == 0.0 {
        return a;
    }
    let a = a.to_array();
    let b = b.to_array();
    Vec3::from_array(std::array::from_fn(|i| {
        ((1.0 - alpha) * f64::from(a[i]) + alpha * f64::from(b[i])) as f32
    }))
}

pub(super) fn slerp_rotation(a: Quat, mut b: Quat, alpha: f64) -> Quat {
    if alpha == 0.0 {
        return a;
    }
    // q and -q represent the same orientation. Select the shorter arc.
    if a.dot(b) < 0.0 {
        b = -b;
    }
    a.slerp(b, alpha as f32).normalize()
}
