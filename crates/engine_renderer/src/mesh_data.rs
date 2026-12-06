use std::fmt;

use crate::bounds::MeshBounds;
use crate::geometry::Vertex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MeshError {
    InvalidPrimitiveDimensions,
    InvalidPrimitiveSubdivisions,
    EmptyVertices,
    EmptyIndices,
    InvalidTriangleIndexCount,
    IndexOutOfBounds {
        index: u32,
        vertex_count: usize,
    },
    TooManyVertices,
    TooManyIndices,
    NonFiniteVertex {
        vertex: usize,
    },
    ZeroNormal {
        vertex: usize,
    },
    DegenerateTriangle {
        triangle: usize,
    },
    BufferTooLarge {
        buffer: &'static str,
        required: u64,
        maximum: u64,
    },
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPrimitiveDimensions => {
                write!(f, "Primitive dimensions must be finite and positive")
            }
            Self::InvalidPrimitiveSubdivisions => write!(
                f,
                "Primitive subdivision count is outside the supported range"
            ),
            Self::EmptyVertices => write!(f, "Mesh contains no vertices"),
            Self::EmptyIndices => write!(f, "Mesh contains no indices"),
            Self::InvalidTriangleIndexCount => {
                write!(f, "Triangle index count must be divisible by 3")
            }
            Self::IndexOutOfBounds {
                index,
                vertex_count,
            } => {
                write!(f, "Index {index} exceeds vertex count {vertex_count}")
            }
            Self::TooManyVertices => write!(f, "Mesh contains too many vertices"),
            Self::TooManyIndices => write!(f, "Mesh contains too many indices"),
            Self::NonFiniteVertex { vertex } => {
                write!(f, "Vertex {vertex} contains a non-finite attribute")
            }
            Self::ZeroNormal { vertex } => write!(f, "Vertex {vertex} has a zero normal"),
            Self::DegenerateTriangle { triangle } => {
                write!(f, "Triangle {triangle} has zero area")
            }
            Self::BufferTooLarge {
                buffer,
                required,
                maximum,
            } => {
                write!(
                    f,
                    "{buffer} buffer requires {required} bytes, limit is {maximum}",
                )
            }
        }
    }
}

impl std::error::Error for MeshError {}

#[derive(Debug)]
pub(crate) enum MeshIndices {
    U16(Vec<u16>),
    U32(Vec<u32>),
}

/// Validated, owned CPU geometry. No GPU device is required.
#[derive(Debug)]
pub(crate) struct MeshData {
    vertices: Vec<Vertex>,
    indices: MeshIndices,
    bounds: MeshBounds,
}

impl MeshData {
    pub(crate) fn new(vertices: Vec<Vertex>, indices: Vec<u32>) -> Result<Self, MeshError> {
        Self::validate(&vertices, &indices)?;

        // The largest referenced index, not the number of indices, selects the format.
        let indices = if indices.iter().all(|&index| u16::try_from(index).is_ok()) {
            MeshIndices::U16(indices.into_iter().map(|index| index as u16).collect())
        } else {
            MeshIndices::U32(indices)
        };

        let bounds = MeshBounds::from_vertices(&vertices);
        Ok(Self {
            vertices,
            indices,
            bounds,
        })
    }

    pub(crate) fn bounds(&self) -> MeshBounds {
        self.bounds
    }

    pub(crate) fn vertices(&self) -> &[Vertex] {
        &self.vertices
    }

    pub(crate) fn indices(&self) -> &MeshIndices {
        &self.indices
    }

    fn validate(vertices: &[Vertex], indices: &[u32]) -> Result<(), MeshError> {
        if vertices.is_empty() {
            return Err(MeshError::EmptyVertices);
        }
        if indices.is_empty() {
            return Err(MeshError::EmptyIndices);
        }
        if !indices.len().is_multiple_of(3) {
            return Err(MeshError::InvalidTriangleIndexCount);
        }
        u32::try_from(vertices.len()).map_err(|_| MeshError::TooManyVertices)?;
        u32::try_from(indices.len()).map_err(|_| MeshError::TooManyIndices)?;

        for &index in indices {
            if index as usize >= vertices.len() {
                return Err(MeshError::IndexOutOfBounds {
                    index,
                    vertex_count: vertices.len(),
                });
            }
        }

        for (index, vertex) in vertices.iter().enumerate() {
            if !vertex
                .position
                .iter()
                .chain(&vertex.color)
                .chain(&vertex.normal)
                .chain(&vertex.uv)
                .all(|value| value.is_finite())
            {
                return Err(MeshError::NonFiniteVertex { vertex: index });
            }
            if vertex.normal == [0.0; 3] {
                return Err(MeshError::ZeroNormal { vertex: index });
            }
        }

        // Use f64 intermediates to avoid f32 overflow and underflow in the area check.
        for (triangle, &[i0, i1, i2]) in indices.as_chunks::<3>().0.iter().enumerate() {
            let a = vertices[i0 as usize].position.map(f64::from);
            let b = vertices[i1 as usize].position.map(f64::from);
            let c = vertices[i2 as usize].position.map(f64::from);
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let cross = [
                ab[1] * ac[2] - ab[2] * ac[1],
                ab[2] * ac[0] - ab[0] * ac[2],
                ab[0] * ac[1] - ab[1] * ac[0],
            ];
            // No fixed area epsilon: small but valid triangles are allowed.
            if cross == [0.0; 3] {
                return Err(MeshError::DegenerateTriangle { triangle });
            }
        }

        Ok(())
    }
}
