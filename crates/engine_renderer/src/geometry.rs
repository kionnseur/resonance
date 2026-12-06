use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

impl Vertex {
    const fn new(position: [f32; 3], color: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> Self {
        Self {
            position,
            color,
            normal,
            uv,
        }
    }

    pub(crate) const ATTRIBUTES: [wgpu::VertexAttribute; 4] = [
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
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x3,
            offset: std::mem::offset_of!(Vertex, normal) as wgpu::BufferAddress,
            shader_location: 2,
        },
        wgpu::VertexAttribute {
            offset: std::mem::offset_of!(Vertex, uv) as wgpu::BufferAddress,
            shader_location: 3,
            format: wgpu::VertexFormat::Float32x2,
        },
    ];

    pub(crate) const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,

        step_mode: wgpu::VertexStepMode::Vertex,

        attributes: &Self::ATTRIBUTES,
    };
}
const FRONT_COLOR: [f32; 3] = [1.0; 3];
const BACK_COLOR: [f32; 3] = [1.0; 3];

const RIGHT_COLOR: [f32; 3] = [1.0; 3];
const LEFT_COLOR: [f32; 3] = [1.0; 3];

const TOP_COLOR: [f32; 3] = [1.0; 3];
const BOTTOM_COLOR: [f32; 3] = [1.0; 3];

const FRONT_NORMAL: [f32; 3] = [0.0, 0.0, 1.0];
const BACK_NORMAL: [f32; 3] = [0.0, 0.0, -1.0];

const RIGHT_NORMAL: [f32; 3] = [1.0, 0.0, 0.0];
const LEFT_NORMAL: [f32; 3] = [-1.0, 0.0, 0.0];

const TOP_NORMAL: [f32; 3] = [0.0, 1.0, 0.0];
const BOTTOM_NORMAL: [f32; 3] = [0.0, -1.0, 0.0];

pub(crate) const CUBE_VERTICES: [Vertex; 24] = [
    // Front face (+Z).
    Vertex::new([-0.5, -0.5, 0.5], FRONT_COLOR, FRONT_NORMAL, [0.0, 1.0]),
    Vertex::new([0.5, -0.5, 0.5], FRONT_COLOR, FRONT_NORMAL, [1.0, 1.0]),
    Vertex::new([0.5, 0.5, 0.5], FRONT_COLOR, FRONT_NORMAL, [1.0, 0.0]),
    Vertex::new([-0.5, 0.5, 0.5], FRONT_COLOR, FRONT_NORMAL, [0.0, 0.0]),
    // Back face (-Z).
    Vertex::new([0.5, -0.5, -0.5], BACK_COLOR, BACK_NORMAL, [0.0, 1.0]),
    Vertex::new([-0.5, -0.5, -0.5], BACK_COLOR, BACK_NORMAL, [1.0, 1.0]),
    Vertex::new([-0.5, 0.5, -0.5], BACK_COLOR, BACK_NORMAL, [1.0, 0.0]),
    Vertex::new([0.5, 0.5, -0.5], BACK_COLOR, BACK_NORMAL, [0.0, 0.0]),
    // Right face (+X).
    Vertex::new([0.5, -0.5, 0.5], RIGHT_COLOR, RIGHT_NORMAL, [0.0, 1.0]),
    Vertex::new([0.5, -0.5, -0.5], RIGHT_COLOR, RIGHT_NORMAL, [1.0, 1.0]),
    Vertex::new([0.5, 0.5, -0.5], RIGHT_COLOR, RIGHT_NORMAL, [1.0, 0.0]),
    Vertex::new([0.5, 0.5, 0.5], RIGHT_COLOR, RIGHT_NORMAL, [0.0, 0.0]),
    // Left face (-X).
    Vertex::new([-0.5, -0.5, -0.5], LEFT_COLOR, LEFT_NORMAL, [0.0, 1.0]),
    Vertex::new([-0.5, -0.5, 0.5], LEFT_COLOR, LEFT_NORMAL, [1.0, 1.0]),
    Vertex::new([-0.5, 0.5, 0.5], LEFT_COLOR, LEFT_NORMAL, [1.0, 0.0]),
    Vertex::new([-0.5, 0.5, -0.5], LEFT_COLOR, LEFT_NORMAL, [0.0, 0.0]),
    // Top face (+Y).
    Vertex::new([-0.5, 0.5, 0.5], TOP_COLOR, TOP_NORMAL, [0.0, 1.0]),
    Vertex::new([0.5, 0.5, 0.5], TOP_COLOR, TOP_NORMAL, [1.0, 1.0]),
    Vertex::new([0.5, 0.5, -0.5], TOP_COLOR, TOP_NORMAL, [1.0, 0.0]),
    Vertex::new([-0.5, 0.5, -0.5], TOP_COLOR, TOP_NORMAL, [0.0, 0.0]),
    // Bottom face (-Y).
    Vertex::new([-0.5, -0.5, -0.5], BOTTOM_COLOR, BOTTOM_NORMAL, [0.0, 1.0]),
    Vertex::new([0.5, -0.5, -0.5], BOTTOM_COLOR, BOTTOM_NORMAL, [1.0, 1.0]),
    Vertex::new([0.5, -0.5, 0.5], BOTTOM_COLOR, BOTTOM_NORMAL, [1.0, 0.0]),
    Vertex::new([-0.5, -0.5, 0.5], BOTTOM_COLOR, BOTTOM_NORMAL, [0.0, 0.0]),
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
    Vertex::new([-0.5, -0.5, 0.0], [1.0, 0.0, 0.0], FRONT_NORMAL, [0.0, 1.0]),
    Vertex::new([0.5, -0.5, 0.0], [0.0, 1.0, 0.0], FRONT_NORMAL, [1.0, 1.0]),
    Vertex::new([0.0, 0.5, 0.0], [0.0, 0.0, 1.0], FRONT_NORMAL, [0.5, 0.0]),
];

#[cfg(test)]
pub(crate) const QUAD_VERTICES: [Vertex; 4] = [
    Vertex::new([-0.5, -0.5, 0.0], [1.0, 0.0, 0.0], FRONT_NORMAL, [0.0, 1.0]),
    Vertex::new([0.5, -0.5, 0.0], [0.0, 1.0, 0.0], FRONT_NORMAL, [1.0, 1.0]),
    Vertex::new([0.5, 0.5, 0.0], [0.0, 0.0, 1.0], FRONT_NORMAL, [1.0, 0.0]),
    Vertex::new([-0.5, 0.5, 0.0], [1.0, 1.0, 0.0], FRONT_NORMAL, [0.0, 0.0]),
];
#[cfg(test)]
pub(crate) const QUAD_INDICES: [u16; 6] = [0, 1, 2, 2, 3, 0];

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn vertex_has_expected_memory_size() {
        assert_eq!(std::mem::size_of::<Vertex>(), 44);
    }
    #[test]
    fn vertex_fields_have_expected_offsets() {
        assert_eq!(std::mem::offset_of!(Vertex, position), 0);
        assert_eq!(std::mem::offset_of!(Vertex, color), 12);
        assert_eq!(std::mem::offset_of!(Vertex, normal), 24);
        assert_eq!(std::mem::offset_of!(Vertex, uv), 36);
    }
    #[test]
    fn vertex_layout_has_expected_attributes() {
        let attributes = Vertex::LAYOUT.attributes;

        assert_eq!(attributes.len(), 4);

        assert_eq!(attributes[0].shader_location, 0);
        assert_eq!(attributes[0].offset, 0);
        assert_eq!(attributes[0].format, wgpu::VertexFormat::Float32x3,);

        assert_eq!(attributes[1].shader_location, 1);
        assert_eq!(attributes[1].offset, 12);
        assert_eq!(attributes[1].format, wgpu::VertexFormat::Float32x3,);

        assert_eq!(attributes[2].shader_location, 2);
        assert_eq!(attributes[2].offset, 24);
        assert_eq!(attributes[2].format, wgpu::VertexFormat::Float32x3,);

        assert_eq!(attributes[3].shader_location, 3);
        assert_eq!(attributes[3].offset, 36);
        assert_eq!(attributes[3].format, wgpu::VertexFormat::Float32x2,);
    }

    #[test]
    fn triangle_vertex_data_uses_132_bytes() {
        let bytes: &[u8] = bytemuck::cast_slice(&TRIANGLE_VERTICES);

        assert_eq!(bytes.len(), 132);
    }

    #[test]
    fn cube_vertex_normals_are_unit_vectors() {
        const EPSILON: f32 = 1e-5;

        for vertex in CUBE_VERTICES {
            let normal = Vec3::from_array(vertex.normal);

            assert!(normal.is_finite());

            assert!(
                (normal.length_squared() - 1.0).abs() < EPSILON,
                "Expected a unit normal, got {normal:?}"
            );
        }
    }
    #[test]
    fn cube_vertex_normals_face_outward() {
        for vertex in CUBE_VERTICES {
            let position = Vec3::from_array(vertex.position);
            let normal = Vec3::from_array(vertex.normal);

            assert!(
                normal.dot(position) > 0.0,
                "Vertex normal faces inward: {normal:?}"
            );
        }
    }
    #[test]
    fn cube_vertex_normals_match_face_normals() {
        const EPSILON: f32 = 1e-5;

        for &[a, b, c] in CUBE_INDICES.as_chunks::<3>().0 {
            let vertices = [
                CUBE_VERTICES[usize::from(a)],
                CUBE_VERTICES[usize::from(b)],
                CUBE_VERTICES[usize::from(c)],
            ];

            let [a, b, c] = vertices.map(|vertex| Vec3::from_array(vertex.position));

            let expected_normal = (b - a).cross(c - a).normalize();

            for vertex in vertices {
                let normal = Vec3::from_array(vertex.normal);

                assert!(
                    normal.abs_diff_eq(expected_normal, EPSILON),
                    "Expected {expected_normal:?}, got {normal:?}"
                );
            }
        }
    }
    #[test]
    fn cube_uv_coordinates_are_normalized() {
        for vertex in &CUBE_VERTICES {
            for coordinate in vertex.uv {
                assert!(coordinate.is_finite());
                assert!((0.0..=1.0).contains(&coordinate));
            }
        }
    }

    #[test]
    fn every_cube_face_contains_all_uv_corners() {
        let expected = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];

        for (face_index, face) in CUBE_VERTICES.as_chunks::<4>().0.iter().enumerate() {
            for uv in expected {
                assert!(
                    face.iter().any(|vertex| vertex.uv == uv),
                    "Face {face_index} is missing UV {uv:?}",
                );
            }
        }
    }
}
