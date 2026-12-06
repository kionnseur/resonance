use crate::instance_data::InstanceData;

/// Reusable GPU storage for the current frame's contiguous instance data.
/// The allocation is lazy and never shrinks during normal uploads.
#[derive(Default)]
pub(crate) struct InstanceBuffer {
    buffer: Option<wgpu::Buffer>,
    capacity: u64,
}

/// Choose a capacity in instances, not bytes. Clamp geometric growth to
/// the device limit and the range representable by draw_indexed.
fn growth_capacity(current: u64, required: u64, max_bytes: u64) -> Option<u64> {
    let stride = InstanceData::LAYOUT.array_stride;
    let maximum = (max_bytes / stride).min(u64::from(u32::MAX));
    if required > maximum || current > maximum {
        return None;
    }
    if required <= current {
        return Some(current);
    }
    Some(required.next_power_of_two().min(maximum))
}

impl InstanceBuffer {
    /// Upload the used prefix only. None indicates an unsupported size or
    /// layout, not a guarantee against driver allocation failures.
    /// Returns the number of bytes scheduled for transfer.
    pub(crate) fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        instances: &[InstanceData],
    ) -> Option<u64> {
        if instances.is_empty() {
            return Some(0);
        }
        let limits = device.limits();
        if !InstanceData::is_supported(&limits) {
            return None;
        }
        let required = u64::try_from(instances.len()).ok()?;
        let capacity = growth_capacity(self.capacity, required, limits.max_buffer_size)?;
        let stride = InstanceData::LAYOUT.array_stride;
        let bytes = required.checked_mul(stride)?;
        if capacity > self.capacity {
            self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Dynamic Instance Buffer"),
                size: capacity.checked_mul(stride)?,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.capacity = capacity;
        }
        queue.write_buffer(self.buffer.as_ref()?, 0, bytemuck::cast_slice(instances));
        Some(bytes)
    }

    pub(crate) fn buffer(&self) -> Option<&wgpu::Buffer> {
        self.buffer.as_ref()
    }

    pub(crate) fn capacity(&self) -> u64 {
        self.capacity
    }
}

#[cfg(test)]
mod tests {
    use super::growth_capacity;

    #[test]
    fn growth_reuses_capacity_and_handles_empty_requests() {
        assert_eq!(growth_capacity(0, 0, 4096), Some(0));
        assert_eq!(growth_capacity(0, 3, 4096), Some(4));
        assert_eq!(growth_capacity(4, 4, 4096), Some(4));
        assert_eq!(growth_capacity(4, 0, 4096), Some(4));
        assert_eq!(growth_capacity(4, 5, 4096), Some(8));
    }

    #[test]
    fn growth_clamps_to_device_and_draw_range_limits() {
        assert_eq!(growth_capacity(0, 7, 1000), Some(7));
        assert_eq!(growth_capacity(0, 8, 1000), None);
        assert_eq!(growth_capacity(8, 0, 1000), None);
        assert_eq!(growth_capacity(0, 1, 127), None);
        let max = u64::from(u32::MAX);
        assert_eq!(growth_capacity(0, max, u64::MAX), Some(max));
        assert_eq!(growth_capacity(0, max + 1, u64::MAX), None);
    }
}
