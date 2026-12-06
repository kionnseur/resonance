use std::fmt;

use wgpu::util::DeviceExt;

use crate::geometry::Vertex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MeshError {
    EmptyVertices,
    EmptyIndices,
    InvalidTriangleIndexCount,
    IndexOutOfBounds { index: u16, vertex_count: usize },
    TooManyVertices,
    TooManyIndices,
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyVertices => {
                write!(f, "Mesh contains no vertices")
            }

            Self::EmptyIndices => {
                write!(f, "Mesh contains no indices")
            }

            Self::InvalidTriangleIndexCount => {
                write!(f, "Triangle index count must be divisible by 3")
            }

            Self::IndexOutOfBounds {
                index,
                vertex_count,
            } => {
                write!(
                    f,
                    "Index {index} exceeds vertex count \
                     {vertex_count}"
                )
            }

            Self::TooManyVertices => {
                write!(f, "Mesh contains too many vertices")
            }

            Self::TooManyIndices => {
                write!(f, "Mesh contains too many indices")
            }
        }
    }
}

impl std::error::Error for MeshError {}

pub(crate) struct Mesh {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,

    vertex_count: u32,
    index_count: u32,
}

impl Mesh {
    pub(crate) fn new(
        device: &wgpu::Device,
        vertices: &[Vertex],
        indices: &[u16],
    ) -> Result<Self, MeshError> {
        Self::validate(vertices, indices)?;

        let vertex_count = u32::try_from(vertices.len()).map_err(|_| MeshError::TooManyVertices)?;

        let index_count = u32::try_from(indices.len()).map_err(|_| MeshError::TooManyIndices)?;

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Resonance Mesh Vertex Buffer"),

            contents: bytemuck::cast_slice(vertices),

            usage: wgpu::BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Resonance Mesh Index Buffer"),

            contents: bytemuck::cast_slice(indices),

            usage: wgpu::BufferUsages::INDEX,
        });

        Ok(Self {
            vertex_buffer,
            index_buffer,

            vertex_count,
            index_count,
        })
    }

    fn validate(vertices: &[Vertex], indices: &[u16]) -> Result<(), MeshError> {
        if vertices.is_empty() {
            return Err(MeshError::EmptyVertices);
        }

        if indices.is_empty() {
            return Err(MeshError::EmptyIndices);
        }

        if !indices.len().is_multiple_of(3) {
            return Err(MeshError::InvalidTriangleIndexCount);
        }

        if vertices.len() > usize::from(u16::MAX) + 1 {
            return Err(MeshError::TooManyVertices);
        }

        for &index in indices {
            if usize::from(index) >= vertices.len() {
                return Err(MeshError::IndexOutOfBounds {
                    index,
                    vertex_count: vertices.len(),
                });
            }
        }

        Ok(())
    }

    pub(crate) fn vertex_count(&self) -> u32 {
        self.vertex_count
    }

    pub(crate) fn index_count(&self) -> u32 {
        self.index_count
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));

        pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);

        pass.draw_indexed(0..self.index_count(), 0, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{QUAD_INDICES, QUAD_VERTICES};

    #[test]
    fn valid_quad_is_accepted() {
        assert_eq!(Mesh::validate(&QUAD_VERTICES, &QUAD_INDICES,), Ok(()),);
    }

    #[test]
    fn empty_vertices_are_rejected() {
        assert_eq!(
            Mesh::validate(&[], &QUAD_INDICES),
            Err(MeshError::EmptyVertices),
        );
    }

    #[test]
    fn empty_indices_are_rejected() {
        assert_eq!(
            Mesh::validate(&QUAD_VERTICES, &[]),
            Err(MeshError::EmptyIndices),
        );
    }

    #[test]
    fn incomplete_triangle_is_rejected() {
        let indices = [0, 1];

        assert_eq!(
            Mesh::validate(&QUAD_VERTICES, &indices,),
            Err(MeshError::InvalidTriangleIndexCount),
        );
    }

    #[test]
    fn invalid_vertex_index_is_rejected() {
        let indices = [0, 1, 4];

        assert_eq!(
            Mesh::validate(&QUAD_VERTICES, &indices,),
            Err(MeshError::IndexOutOfBounds {
                index: 4,
                vertex_count: 4,
            }),
        );
    }

    #[test]
    fn last_valid_vertex_index_is_accepted() {
        let indices = [0, 2, 3];

        assert_eq!(Mesh::validate(&QUAD_VERTICES, &indices,), Ok(()),);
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
