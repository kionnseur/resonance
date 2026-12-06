use wgpu::util::DeviceExt;

use crate::bounds::MeshBounds;
use crate::geometry::Vertex;
use crate::mesh_data::{MeshData, MeshError, MeshIndices};

pub(crate) struct Mesh {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_format: wgpu::IndexFormat,
    vertex_count: u32,
    index_count: u32,
    bounds: MeshBounds,
}

impl Mesh {
    // Compatibility entry point for existing built-in meshes and tests.
    pub(crate) fn new(
        device: &wgpu::Device,
        vertices: &[Vertex],
        indices: &[u16],
    ) -> Result<Self, MeshError> {
        let data = MeshData::new(
            vertices.to_vec(),
            indices.iter().copied().map(u32::from).collect(),
        )?;
        Self::from_data(device, &data)
    }

    /// Upload validated CPU geometry without retaining a CPU copy.
    pub(crate) fn from_data(device: &wgpu::Device, data: &MeshData) -> Result<Self, MeshError> {
        let vertices = data.vertices();
        let vertex_bytes: &[u8] = bytemuck::cast_slice(vertices);
        let (index_bytes, index_format, index_count) = match data.indices() {
            MeshIndices::U16(indices) => (
                bytemuck::cast_slice::<u16, u8>(indices),
                wgpu::IndexFormat::Uint16,
                indices.len() as u32,
            ),
            MeshIndices::U32(indices) => (
                bytemuck::cast_slice::<u32, u8>(indices),
                wgpu::IndexFormat::Uint32,
                indices.len() as u32,
            ),
        };

        // Validate both padded buffer sizes before allocating either GPU buffer.
        let maximum = device.limits().max_buffer_size;
        Self::validate_buffer_size("Vertex", vertex_bytes.len(), maximum)?;
        Self::validate_buffer_size("Index", index_bytes.len(), maximum)?;

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Resonance Mesh Vertex Buffer"),
            contents: vertex_bytes,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Resonance Mesh Index Buffer"),
            contents: index_bytes,
            usage: wgpu::BufferUsages::INDEX,
        });

        Ok(Self {
            vertex_buffer,
            index_buffer,
            index_format,
            // MeshData has already checked that both counts fit in u32.
            vertex_count: vertices.len() as u32,
            index_count,
            bounds: data.bounds(),
        })
    }

    fn validate_buffer_size(
        buffer: &'static str,
        size: usize,
        maximum: u64,
    ) -> Result<(), MeshError> {
        let alignment = wgpu::COPY_BUFFER_ALIGNMENT;
        let required = (size as u64).next_multiple_of(alignment);
        if required > maximum {
            return Err(MeshError::BufferTooLarge {
                buffer,
                required,
                maximum,
            });
        }
        Ok(())
    }

    pub(crate) fn bounds(&self) -> MeshBounds {
        self.bounds
    }

    pub(crate) fn vertex_count(&self) -> u32 {
        self.vertex_count
    }

    pub(crate) fn index_count(&self) -> u32 {
        self.index_count
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_instanced(pass, 0..1);
    }

    /// Draw a range from the instance stream already bound by the caller.
    pub(crate) fn draw_instanced(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        instances: std::ops::Range<u32>,
    ) {
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.set_index_buffer(self.index_buffer.slice(..), self.index_format);
        pass.draw_indexed(0..self.index_count(), 0, instances);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{QUAD_INDICES, QUAD_VERTICES};

    fn validate(vertices: &[Vertex], indices: &[u16]) -> Result<(), MeshError> {
        MeshData::new(
            vertices.to_vec(),
            indices.iter().copied().map(u32::from).collect(),
        )
        .map(|_| ())
    }

    #[test]
    fn valid_quad_is_accepted() {
        assert_eq!(validate(&QUAD_VERTICES, &QUAD_INDICES,), Ok(()),);
    }

    #[test]
    fn empty_vertices_are_rejected() {
        assert_eq!(validate(&[], &QUAD_INDICES), Err(MeshError::EmptyVertices),);
    }

    #[test]
    fn empty_indices_are_rejected() {
        assert_eq!(validate(&QUAD_VERTICES, &[]), Err(MeshError::EmptyIndices),);
    }

    #[test]
    fn incomplete_triangle_is_rejected() {
        let indices = [0, 1];

        assert_eq!(
            validate(&QUAD_VERTICES, &indices,),
            Err(MeshError::InvalidTriangleIndexCount),
        );
    }

    #[test]
    fn invalid_vertex_index_is_rejected() {
        let indices = [0, 1, 4];

        assert_eq!(
            validate(&QUAD_VERTICES, &indices,),
            Err(MeshError::IndexOutOfBounds {
                index: 4,
                vertex_count: 4,
            }),
        );
    }

    #[test]
    fn last_valid_vertex_index_is_accepted() {
        let indices = [0, 2, 3];

        assert_eq!(validate(&QUAD_VERTICES, &indices,), Ok(()),);
    }

    #[test]
    fn quad_contains_two_triangles() {
        assert_eq!(QUAD_VERTICES.len(), 4);
        assert_eq!(QUAD_INDICES.len(), 6);

        assert_eq!(QUAD_INDICES.len() / 3, 2);
    }

    #[test]
    fn quad_triangles_are_counter_clockwise() {
        let (triangles, remainder) = QUAD_INDICES.as_chunks::<3>();

        assert!(remainder.is_empty());

        for &[i0, i1, i2] in triangles {
            let a = QUAD_VERTICES[usize::from(i0)].position;
            let b = QUAD_VERTICES[usize::from(i1)].position;
            let c = QUAD_VERTICES[usize::from(i2)].position;

            let determinant = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);

            assert!(determinant > f32::EPSILON);
        }
    }

    #[test]
    fn indexed_quad_uses_188_bytes() {
        let vertices: &[u8] = bytemuck::cast_slice(&QUAD_VERTICES);

        let indices: &[u8] = bytemuck::cast_slice(&QUAD_INDICES);

        assert_eq!(vertices.len(), 176);
        assert_eq!(indices.len(), 12);

        assert_eq!(vertices.len() + indices.len(), 188,);
    }
}

#[cfg(test)]
#[test]
fn buffer_limit_accounts_for_padding() {
    assert!(Mesh::validate_buffer_size("Index", 6, 8).is_ok());
    assert_eq!(
        Mesh::validate_buffer_size("Index", 6, 6),
        Err(MeshError::BufferTooLarge {
            buffer: "Index",
            required: 8,
            maximum: 6
        })
    );
}
