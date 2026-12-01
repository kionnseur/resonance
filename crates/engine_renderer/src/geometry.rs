use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
}

impl Vertex {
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

pub(crate) const QUAD_INDICES: [u16; 6] = [0, 1, 2, 0, 2, 3];
#[cfg(test)]
pub(crate) const TRIANGLE_VERTEX_COUNT: u32 = TRIANGLE_VERTICES.len() as u32;

#[cfg(test)]
mod tests {
    use super::*;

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
}
