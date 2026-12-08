use std::{collections::HashMap, ops::Range};

use bytemuck::Zeroable;

use crate::{instance_data::InstanceData, render_object::SelectedRenderObject};

/// Resource identities are valid only while the selected objects are alive.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct BatchKey {
    mesh: usize,
    material: usize,
}

impl BatchKey {
    fn new(object: SelectedRenderObject<'_>, depth_only: bool) -> Self {
        let (mesh, material) = object.resource_identity();
        Self {
            mesh,
            material: if depth_only { 0 } else { material },
        }
    }
}

/// A compatible group within the current render list.
pub(crate) struct RenderBatch {
    pub(crate) representative: usize,
    pub(crate) instances: Range<u32>,
}

/// CPU scratch storage. Rebuild before using it with a different render list.
#[derive(Default)]
pub(crate) struct RenderBatchBuilder {
    batches: Vec<RenderBatch>,
    instances: Vec<InstanceData>,
    assignments: Vec<usize>,
    lookup: HashMap<BatchKey, usize>,
}

impl RenderBatchBuilder {
    /// Group opaque objects by shared resources, preserving first-seen batch order
    /// and relative instance order inside each batch. False means the draw range
    /// cannot represent the selected count; the caller can use the reference path.
    pub(crate) fn rebuild(&mut self, selected: &[SelectedRenderObject<'_>]) -> bool {
        self.rebuild_with_policy(selected, false)
    }

    /// Opaque depth-only draws do not read material resources.
    pub(crate) fn rebuild_shadows(&mut self, selected: &[SelectedRenderObject<'_>]) -> bool {
        self.rebuild_with_policy(selected, true)
    }

    fn rebuild_with_policy(
        &mut self,
        selected: &[SelectedRenderObject<'_>],
        depth_only: bool,
    ) -> bool {
        self.batches.clear();
        self.instances.clear();
        self.assignments.clear();
        self.lookup.clear();

        if u32::try_from(selected.len()).is_err()
            || selected.iter().any(|object| object.object.is_skinned())
        {
            return false;
        }

        // First pass: assign each object to a batch and count its instances.
        for (index, &object) in selected.iter().enumerate() {
            let key = BatchKey::new(object, depth_only);
            let batch_index = *self.lookup.entry(key).or_insert_with(|| {
                let batch_index = self.batches.len();
                self.batches.push(RenderBatch {
                    representative: index,
                    instances: 0..0,
                });
                batch_index
            });
            self.batches[batch_index].instances.end += 1;
            self.assignments.push(batch_index);
        }
        // Never retain resource addresses beyond preparation of this list.
        self.lookup.clear();

        // Prefix sum: turn counts into disjoint ranges. Temporarily use each
        // range's end as a write cursor, starting at its first instance.
        let mut offset = 0;
        for batch in &mut self.batches {
            let count = batch.instances.end;
            batch.instances = offset..offset;
            offset += count;
        }

        // Every slot is overwritten below. Zeroes only initialize scratch memory.
        self.instances
            .resize(selected.len(), InstanceData::zeroed());
        for (&object, &batch_index) in selected.iter().zip(&self.assignments) {
            let batch = &mut self.batches[batch_index];
            debug_assert!(
                BatchKey::new(selected[batch.representative], depth_only)
                    == BatchKey::new(object, depth_only)
            );
            let (model, normal) = object.object.render_matrices();
            self.instances[batch.instances.end as usize] = InstanceData::new(model, normal);
            batch.instances.end += 1;
        }
        debug_assert_eq!(offset as usize, self.instances.len());
        true
    }

    pub(crate) fn batches(&self) -> &[RenderBatch] {
        &self.batches
    }

    pub(crate) fn instances(&self) -> &[InstanceData] {
        &self.instances
    }
}
