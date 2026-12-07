use std::sync::Arc;

use crate::{bounds::MeshBounds, mesh::Mesh};

const HYSTERESIS: f64 = 0.10;

/// Shared, immutable geometry levels in finest-to-coarsest order.
/// All levels must use the same local coordinate system and material layout.
pub(crate) struct LodChain {
    levels: Box<[Arc<Mesh>]>,
    thresholds: Box<[f64]>,
    bounds: MeshBounds,
}

impl LodChain {
    /// A single-level chain preserves the original mesh bounds.
    pub(crate) fn single(reference: Arc<Mesh>) -> Self {
        Self::new(reference, Vec::new()).expect("An empty transition list is valid")
    }

    /// Each alternative is paired with its incoming projected-size threshold.
    /// Thresholds must be finite, positive and strictly decreasing.
    pub(crate) fn new(reference: Arc<Mesh>, alternatives: Vec<(Arc<Mesh>, f64)>) -> Option<Self> {
        let thresholds: Vec<_> = alternatives
            .iter()
            .map(|(_, threshold)| *threshold)
            .collect();
        if !valid_thresholds(&thresholds) {
            return None;
        }
        let bounds = if alternatives.is_empty() {
            reference.bounds()
        } else {
            let aabb = alternatives
                .iter()
                .fold(reference.bounds().aabb, |bounds, (mesh, _)| {
                    bounds.union(mesh.bounds().aabb)
                });
            MeshBounds::from_aabb(aabb)
        };
        let mut levels = Vec::with_capacity(1 + alternatives.len());
        levels.push(reference);
        levels.extend(alternatives.into_iter().map(|(mesh, _)| mesh));
        Some(Self {
            levels: levels.into_boxed_slice(),
            thresholds: thresholds.into_boxed_slice(),
            bounds,
        })
    }

    /// Return the mesh at a level resolved by this chain's selector.
    pub(crate) fn mesh(&self, level: usize) -> &Arc<Mesh> {
        &self.levels[level]
    }

    /// Bounds must not depend on the selected level.
    pub(crate) fn bounds(&self) -> MeshBounds {
        self.bounds
    }

    pub(crate) fn has_alternatives(&self) -> bool {
        !self.thresholds.is_empty()
    }

    /// Choose from nominal thresholds without consulting or updating any history.
    /// Half the nominal camera thresholds favors finer shadow silhouettes.
    pub(crate) fn select_shadow(&self, size_texels: Option<f64>) -> usize {
        let Some(size) = size_texels.filter(|size| size.is_finite() && *size >= 0.0) else {
            return 0;
        };
        self.thresholds
            .iter()
            .take_while(|&&threshold| size < threshold * 0.5)
            .count()
    }

    pub(crate) fn select(&self, state: &mut LodState, size: Option<f64>) -> usize {
        state.select(&self.thresholds, size)
    }
}

pub(crate) fn valid_thresholds(thresholds: &[f64]) -> bool {
    thresholds.iter().all(|&threshold| {
        let lower = threshold * (1.0 - HYSTERESIS);
        let upper = threshold * (1.0 + HYSTERESIS);
        threshold.is_finite()
            && lower > 0.0
            && lower < threshold
            && upper > threshold
            && upper.is_finite()
    }) && thresholds.windows(2).all(|pair| pair[0] > pair[1])
}

/// Per-object history. None means the object has not been evaluated yet.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LodState {
    current: Option<usize>,
}

impl LodState {
    pub(crate) fn current(&self) -> Option<usize> {
        self.current
    }

    /// Select using validated thresholds. Invalid projection forces full detail.
    /// An evaluation without history uses nominal thresholds. A fallback
    /// records level zero as the current level.
    pub(crate) fn select(&mut self, thresholds: &[f64], size: Option<f64>) -> usize {
        let Some(size) = size.filter(|size| size.is_finite() && *size >= 0.0) else {
            self.current = Some(0);
            return 0;
        };
        let mut level = match self.current {
            Some(level) if level <= thresholds.len() => level,
            _ => thresholds
                .iter()
                .take_while(|&&threshold| size < threshold)
                .count(),
        };

        // A camera teleport may cross several thresholds in one evaluation.
        while level < thresholds.len() && size < thresholds[level] * (1.0 - HYSTERESIS) {
            level += 1;
        }
        while level > 0 && size > thresholds[level - 1] * (1.0 + HYSTERESIS) {
            level -= 1;
        }
        self.current = Some(level);
        level
    }
}
