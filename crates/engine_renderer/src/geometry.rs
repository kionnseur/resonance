use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
}

impl Vertex {
    const fn new(position: [f32; 3], color: [f32; 3]) -> Self {
        Self { position, color }
    }

    pub(crate) const ATTRIBUTES: [wgpu::VertexAttribute; 2] = [
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x3,
            offset: std::mem::offset_of!(Vertex, position) as wgpu::BufferAddress,
            shader_location: 0,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x3,
            offset: std::mem::offset_of!(Vertex, color) as wgpu::BufferAddress,
            shader_location: 1,
        },
    ];

    pub(crate) const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,

        step_mode: wgpu::VertexStepMode::Vertex,

        attributes: &Self::ATTRIBUTES,
    };
}

const FRONT_COLOR: [f32; 3] = [0.2, 0.4, 1.0];
const BACK_COLOR: [f32; 3] = [0.6, 0.2, 0.9];

const RIGHT_COLOR: [f32; 3] = [1.0, 0.2, 0.2];
const LEFT_COLOR: [f32; 3] = [0.2, 0.8, 0.8];

const TOP_COLOR: [f32; 3] = [0.2, 0.9, 0.3];
const BOTTOM_COLOR: [f32; 3] = [1.0, 0.8, 0.2];
pub(crate) const CUBE_VERTICES: [Vertex; 24] = [
    // Front face (+Z).
    Vertex::new([-0.5, -0.5, 0.5], FRONT_COLOR),
    Vertex::new([0.5, -0.5, 0.5], FRONT_COLOR),
    Vertex::new([0.5, 0.5, 0.5], FRONT_COLOR),
    Vertex::new([-0.5, 0.5, 0.5], FRONT_COLOR),
    // Back face (-Z).
    Vertex::new([0.5, -0.5, -0.5], BACK_COLOR),
    Vertex::new([-0.5, -0.5, -0.5], BACK_COLOR),
    Vertex::new([-0.5, 0.5, -0.5], BACK_COLOR),
    Vertex::new([0.5, 0.5, -0.5], BACK_COLOR),
    // Right face (+X).
    Vertex::new([0.5, -0.5, 0.5], RIGHT_COLOR),
    Vertex::new([0.5, -0.5, -0.5], RIGHT_COLOR),
    Vertex::new([0.5, 0.5, -0.5], RIGHT_COLOR),
    Vertex::new([0.5, 0.5, 0.5], RIGHT_COLOR),
    // Left face (-X).
    Vertex::new([-0.5, -0.5, -0.5], LEFT_COLOR),
    Vertex::new([-0.5, -0.5, 0.5], LEFT_COLOR),
    Vertex::new([-0.5, 0.5, 0.5], LEFT_COLOR),
    Vertex::new([-0.5, 0.5, -0.5], LEFT_COLOR),
    // Top face (+Y).
    Vertex::new([-0.5, 0.5, 0.5], TOP_COLOR),
    Vertex::new([0.5, 0.5, 0.5], TOP_COLOR),
    Vertex::new([0.5, 0.5, -0.5], TOP_COLOR),
    Vertex::new([-0.5, 0.5, -0.5], TOP_COLOR),
    // Bottom face (-Y).
    Vertex::new([-0.5, -0.5, -0.5], BOTTOM_COLOR),
    Vertex::new([0.5, -0.5, -0.5], BOTTOM_COLOR),
    Vertex::new([0.5, -0.5, 0.5], BOTTOM_COLOR),
    Vertex::new([-0.5, -0.5, 0.5], BOTTOM_COLOR),
];

pub(crate) const CUBE_INDICES: [u16; 36] = [
    // Front.
    0, 1, 2, 0, 2, 3, // Back.
    4, 5, 6, 4, 6, 7, // Right.
    8, 9, 10, 8, 10, 11, // Left.
    12, 13, 14, 12, 14, 15, // Top.
    16, 17, 18, 16, 18, 19, // Bottom.
    20, 21, 22, 20, 22, 23,
];

#[cfg(test)]
pub(crate) const TRIANGLE_VERTICES: [Vertex; 3] = [
    Vertex {
        position: [-0.5, -0.5, 0.0],
        color: [1.0, 0.0, 0.0],
    },
    Vertex {
        position: [0.5, -0.5, 0.0],
        color: [0.0, 1.0, 0.0],
    },
    Vertex {
        position: [0.0, 0.5, 0.0],
        color: [0.0, 0.0, 1.0],
    },
];

#[cfg(test)]
pub(crate) const QUAD_VERTICES: [Vertex; 4] = [
    Vertex {
        position: [-0.5, -0.5, 0.0],
        color: [1.0, 0.0, 0.0],
    },
    Vertex {
        position: [0.5, -0.5, 0.0],
        color: [0.0, 1.0, 0.0],
    },
    Vertex {
        position: [0.5, 0.5, 0.0],
        color: [0.0, 0.0, 1.0],
    },
    Vertex {
        position: [-0.5, 0.5, 0.0],
        color: [1.0, 1.0, 0.0],
    },
];
#[cfg(test)]
pub(crate) const QUAD_INDICES: [u16; 6] = [0, 1, 2, 0, 2, 3];
#[cfg(test)]
pub(crate) const TRIANGLE_VERTEX_COUNT: u32 = TRIANGLE_VERTICES.len() as u32;

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn vertex_has_expected_memory_size() {
        assert_eq!(std::mem::size_of::<Vertex>(), 24);
    }

    #[test]
    fn vertex_has_expected_alignment() {
        assert_eq!(std::mem::align_of::<Vertex>(), 4);
    }

    #[test]
    fn vertex_fields_have_expected_offsets() {
        assert_eq!(std::mem::offset_of!(Vertex, position), 0,);

        assert_eq!(std::mem::offset_of!(Vertex, color), 12,);
    }

    #[test]
    fn vertex_layout_matches_memory_size() {
        assert_eq!(
            Vertex::LAYOUT.array_stride,
            std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        );

        assert_eq!(Vertex::LAYOUT.step_mode, wgpu::VertexStepMode::Vertex,);
    }

    #[test]
    fn vertex_layout_has_expected_attributes() {
        let attributes = Vertex::LAYOUT.attributes;

        assert_eq!(attributes.len(), 2);

        assert_eq!(attributes[0].shader_location, 0);
        assert_eq!(attributes[0].offset, 0);
        assert_eq!(attributes[0].format, wgpu::VertexFormat::Float32x3,);

        assert_eq!(attributes[1].shader_location, 1);
        assert_eq!(attributes[1].offset, 12);
        assert_eq!(attributes[1].format, wgpu::VertexFormat::Float32x3,);
    }

    #[test]
    fn triangle_contains_three_vertices() {
        assert_eq!(TRIANGLE_VERTICES.len(), 3);
        assert_eq!(TRIANGLE_VERTEX_COUNT, 3);
    }

    #[test]
    fn triangle_coordinates_are_finite() {
        for vertex in TRIANGLE_VERTICES {
            for coordinate in vertex.position {
                assert!(coordinate.is_finite());
            }
        }
    }

    #[test]
    fn triangle_colors_are_valid() {
        for vertex in TRIANGLE_VERTICES {
            for channel in vertex.color {
                assert!((0.0..=1.0).contains(&channel));
            }
        }
    }

    #[test]
    fn triangle_is_inside_ndc_bounds() {
        for vertex in TRIANGLE_VERTICES {
            let [x, y, z] = vertex.position;

            assert!((-1.0..=1.0).contains(&x));
            assert!((-1.0..=1.0).contains(&y));
            assert!((0.0..=1.0).contains(&z));
        }
    }

    #[test]
    fn triangle_vertices_are_counter_clockwise() {
        let a = TRIANGLE_VERTICES[0].position;
        let b = TRIANGLE_VERTICES[1].position;
        let c = TRIANGLE_VERTICES[2].position;

        let determinant = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);

        assert!(determinant > f32::EPSILON);
    }

    #[test]
    fn triangle_vertex_data_uses_72_bytes() {
        let bytes: &[u8] = bytemuck::cast_slice(&TRIANGLE_VERTICES);

        assert_eq!(bytes.len(), 72);
    }

    #[test]
    fn vertex_binary_representation_can_roundtrip() {
        let original = TRIANGLE_VERTICES[0];

        let bytes = bytemuck::bytes_of(&original);

        let reconstructed = bytemuck::pod_read_unaligned::<Vertex>(bytes);

        assert_eq!(original, reconstructed);
    }

    #[test]
    fn cube_has_expected_geometry_counts() {
        assert_eq!(CUBE_VERTICES.len(), 24);
        assert_eq!(CUBE_INDICES.len(), 36);
        assert_eq!(CUBE_INDICES.len() / 3, 12);
    }

    #[test]
    fn cube_indices_reference_valid_vertices() {
        for &index in &CUBE_INDICES {
            assert!(usize::from(index) < CUBE_VERTICES.len());
        }
    }

    #[test]
    fn cube_is_centered_and_has_unit_dimensions() {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);

        for vertex in CUBE_VERTICES {
            let position = Vec3::from_array(vertex.position);

            min = min.min(position);
            max = max.max(position);
        }

        assert_eq!(min, Vec3::splat(-0.5));
        assert_eq!(max, Vec3::splat(0.5));

        assert_eq!(max - min, Vec3::ONE);
        assert_eq!((min + max) * 0.5, Vec3::ZERO);
    }

    #[test]
    fn cube_triangles_are_not_degenerate() {
        for &[a, b, c] in CUBE_INDICES.as_chunks::<3>().0 {
            let a = Vec3::from_array(CUBE_VERTICES[usize::from(a)].position);

            let b = Vec3::from_array(CUBE_VERTICES[usize::from(b)].position);

            let c = Vec3::from_array(CUBE_VERTICES[usize::from(c)].position);

            let normal = (b - a).cross(c - a);

            assert!(normal.length_squared() > 0.0);
        }
    }

    #[test]
    fn cube_triangles_face_outward() {
        for &[a, b, c] in CUBE_INDICES.as_chunks::<3>().0 {
            let a = Vec3::from_array(CUBE_VERTICES[usize::from(a)].position);

            let b = Vec3::from_array(CUBE_VERTICES[usize::from(b)].position);

            let c = Vec3::from_array(CUBE_VERTICES[usize::from(c)].position);

            let normal = (b - a).cross(c - a);

            let center = (a + b + c) / 3.0;

            assert!(normal.dot(center) > 0.0, "Triangle faces inward");
        }
    }
}
