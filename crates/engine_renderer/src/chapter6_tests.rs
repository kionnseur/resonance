//! CPU regression tests for the chapter 6 geometry contracts.
use glam::{Mat4, Vec3};

use crate::{
    geometry::QUAD_VERTICES,
    mesh_data::{MeshData, MeshError, MeshIndices},
    model::checked_normal_matrix,
    procedural,
};

#[test]
fn invalid_vertex_attributes_are_rejected() {
    for attribute in 0..4 {
        let mut vertices = QUAD_VERTICES;
        match attribute {
            0 => vertices[0].position[0] = f32::NAN,
            1 => vertices[0].color[0] = f32::INFINITY,
            2 => vertices[0].normal[0] = f32::NEG_INFINITY,
            _ => vertices[0].uv[0] = f32::NAN,
        }
        assert_eq!(
            MeshData::new(vertices.to_vec(), vec![0, 1, 2]).unwrap_err(),
            MeshError::NonFiniteVertex { vertex: 0 }
        );
    }
    let mut vertices = QUAD_VERTICES;
    vertices[0].normal = [0.0; 3];
    assert_eq!(
        MeshData::new(vertices.to_vec(), vec![0, 1, 2]).unwrap_err(),
        MeshError::ZeroNormal { vertex: 0 }
    );
}

#[test]
fn degenerate_triangles_are_rejected() {
    assert_eq!(
        MeshData::new(QUAD_VERTICES.to_vec(), vec![0, 0, 2]).unwrap_err(),
        MeshError::DegenerateTriangle { triangle: 0 }
    );
    let mut vertices = QUAD_VERTICES;
    vertices[2].position = [0.0, -0.5, 0.0];
    assert_eq!(
        MeshData::new(vertices.to_vec(), vec![0, 1, 2]).unwrap_err(),
        MeshError::DegenerateTriangle { triangle: 0 }
    );
}

#[test]
fn index_format_uses_maximum_referenced_index() {
    let mut vertices = vec![QUAD_VERTICES[0]; 65_537];
    vertices[1] = QUAD_VERTICES[1];
    vertices[65_535] = QUAD_VERTICES[2];
    vertices[65_536] = QUAD_VERTICES[2];
    let compact = MeshData::new(vertices.clone(), vec![0, 1, 65_535]).unwrap();
    assert!(matches!(compact.indices(), MeshIndices::U16(_)));
    let wide = MeshData::new(vertices, vec![0, 1, 65_536]).unwrap();
    assert!(matches!(wide.indices(), MeshIndices::U32(_)));
}

#[test]
fn small_triangles_and_repeating_uvs_are_valid() {
    let mut vertices = QUAD_VERTICES;
    for vertex in &mut vertices {
        vertex.position = vertex.position.map(|x| x * 1e-20);
        vertex.uv = [-2.0, 3.0];
    }
    assert!(MeshData::new(vertices.to_vec(), vec![0, 1, 2]).is_ok());
}

fn assert_geometry(data: MeshData, vertices: usize, triangles: usize) {
    assert_eq!(data.vertices().len(), vertices);
    let indices: Vec<u32> = match data.indices() {
        MeshIndices::U16(values) => values.iter().copied().map(u32::from).collect(),
        MeshIndices::U32(values) => values.clone(),
    };
    assert_eq!(indices.len(), triangles * 3);
    for vertex in data.vertices() {
        assert!((Vec3::from_array(vertex.normal).length() - 1.0).abs() < 1e-5);
        assert!(vertex.uv.iter().all(|v| (0.0..=1.0).contains(v)));
    }
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        let [a, b, c] = [a, b, c].map(|i| data.vertices()[i as usize]);
        let p = Vec3::from_array(a.position);
        let cross = (Vec3::from_array(b.position) - p).cross(Vec3::from_array(c.position) - p);
        let normal =
            Vec3::from_array(a.normal) + Vec3::from_array(b.normal) + Vec3::from_array(c.normal);
        assert!(cross.dot(normal) > 0.0, "Incorrect winding");
    }
}

#[test]
fn procedural_counts_and_winding() {
    assert_geometry(procedural::quad(2.0, 3.0).unwrap(), 4, 2);
    assert_geometry(procedural::plane(2.0, 3.0, 4, 5).unwrap(), 30, 40);
    assert_geometry(procedural::cuboid(2.0, 3.0, 4.0).unwrap(), 24, 12);
    for (s, t) in [(3, 2), (32, 16), (256, 256)] {
        assert_geometry(
            procedural::uv_sphere(1.0, s, t).unwrap(),
            ((t - 1) * (s + 1) + 2 * s) as usize,
            (2 * s * (t - 1)) as usize,
        );
    }
    for s in [3, 32, 512] {
        assert_geometry(
            procedural::cylinder(1.0, 2.0, s).unwrap(),
            (4 * s + 4) as usize,
            (4 * s) as usize,
        );
    }
}

#[test]
fn procedural_invalid_parameters() {
    for width in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(
            procedural::quad(width, 1.0).unwrap_err(),
            MeshError::InvalidPrimitiveDimensions
        );
    }
    assert_eq!(
        procedural::plane(1.0, 1.0, 0, 1).unwrap_err(),
        MeshError::InvalidPrimitiveSubdivisions
    );
    assert_eq!(
        procedural::uv_sphere(1.0, 513, 2).unwrap_err(),
        MeshError::InvalidPrimitiveSubdivisions
    );
    assert_eq!(
        procedural::cylinder(1.0, 1.0, 2).unwrap_err(),
        MeshError::InvalidPrimitiveSubdivisions
    );
}

#[test]
fn uv_seams_preserve_position_and_normal() {
    let sphere = procedural::uv_sphere(1.0, 8, 4).unwrap();
    let cylinder = procedural::cylinder(1.0, 2.0, 8).unwrap();
    for (data, rings) in [(&sphere, 3), (&cylinder, 2)] {
        for row in 0..rings {
            let a = data.vertices()[row * 9];
            let b = data.vertices()[row * 9 + 8];
            assert_eq!(a.position, b.position);
            assert_eq!(a.normal, b.normal);
            assert_eq!([a.uv[0], b.uv[0]], [0.0, 1.0]);
        }
    }
}

#[test]
fn bounds_are_correct_and_survive_affine_shear() {
    let data = procedural::cuboid(2.0, 4.0, 6.0).unwrap();
    let local = data.bounds();
    assert_eq!(local.aabb.min, [-1.0, -2.0, -3.0]);
    assert_eq!(local.aabb.max, [1.0, 2.0, 3.0]);
    assert!((local.sphere.radius - 14.0_f64.sqrt()).abs() < 1e-12);
    let matrix = Mat4::from_cols_array_2d(&[
        [2.0, 0.0, 0.0, 0.0],
        [1.0, 1.0, 0.0, 0.0],
        [0.0, 0.5, 1.0, 0.0],
        [5.0, -2.0, 3.0, 1.0],
    ]);
    let world = local.transformed(matrix).unwrap();
    assert_eq!(world.aabb.min, [1.0, -5.5, 0.0]);
    assert_eq!(world.aabb.max, [9.0, 1.5, 6.0]);
    for vertex in data.vertices() {
        let p = matrix
            .transform_point3(Vec3::from_array(vertex.position))
            .to_array()
            .map(f64::from);
        for (axis, coordinate) in p.into_iter().enumerate() {
            assert!(coordinate >= world.aabb.min[axis] - 1e-9);
            assert!(coordinate <= world.aabb.max[axis] + 1e-9);
        }
        let distance = p
            .into_iter()
            .zip(world.sphere.center)
            .map(|(x, c)| (x - c).powi(2))
            .sum::<f64>()
            .sqrt();
        assert!(distance <= world.sphere.radius + 1e-9);
    }
    let mut invalid = matrix.to_cols_array_2d();
    invalid[0][3] = 1.0;
    assert!(
        local
            .transformed(Mat4::from_cols_array_2d(&invalid))
            .is_none()
    );
}

#[test]
fn normal_matrices_compose_and_reject_invalid_transforms() {
    let parent = Mat4::from_scale(Vec3::new(2.0, 3.0, 4.0));
    let child = Mat4::from_rotation_z(0.7);
    let combined = checked_normal_matrix(parent * child).unwrap();
    let composed = checked_normal_matrix(parent).unwrap() * checked_normal_matrix(child).unwrap();
    for (a, b) in combined
        .to_cols_array()
        .into_iter()
        .zip(composed.to_cols_array())
    {
        assert!((a - b).abs() < 1e-5);
    }
    for scale in [
        Vec3::new(-1.0, 1.0, 1.0),
        Vec3::new(0.0, 1.0, 1.0),
        Vec3::splat(f32::NAN),
    ] {
        assert!(checked_normal_matrix(Mat4::from_scale(scale)).is_err());
    }
}
