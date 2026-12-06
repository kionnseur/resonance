//! CPU-only generators for indexed triangle-list geometry.

use std::f64::consts::{PI, TAU};

use crate::geometry::{CUBE_INDICES, CUBE_VERTICES, Vertex};
use crate::mesh_data::{MeshData, MeshError};

// Keep procedural allocations bounded independently of the GPU limits.
const MAX_SUBDIVISIONS: u32 = 512;
const WHITE: [f32; 3] = [1.0; 3];

fn half_extent(value: f32) -> Result<f32, MeshError> {
    let half = value * 0.5;
    if !value.is_finite() || half <= 0.0 {
        return Err(MeshError::InvalidPrimitiveDimensions);
    }
    Ok(half)
}

fn positive_radius(radius: f32) -> Result<(), MeshError> {
    if !radius.is_finite() || radius <= 0.0 {
        return Err(MeshError::InvalidPrimitiveDimensions);
    }
    Ok(())
}

fn subdivisions(value: u32, minimum: u32) -> Result<(), MeshError> {
    if !(minimum..=MAX_SUBDIVISIONS).contains(&value) {
        return Err(MeshError::InvalidPrimitiveSubdivisions);
    }
    Ok(())
}

fn vertex(position: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> Vertex {
    Vertex {
        position,
        color: WHITE,
        normal,
        uv,
    }
}

// Return exactly the same direction at both sides of the UV seam.
fn circle(segment: u32, segments: u32) -> (f64, f64) {
    let angle = TAU * f64::from(segment % segments) / f64::from(segments);
    let (sin, cos) = angle.sin_cos();
    (cos, sin)
}

/// A centered XY quad with a +Z normal.
pub(crate) fn quad(width: f32, height: f32) -> Result<MeshData, MeshError> {
    let x = half_extent(width)?;
    let y = half_extent(height)?;
    let n = [0.0, 0.0, 1.0];
    MeshData::new(
        vec![
            vertex([-x, -y, 0.0], n, [0.0, 1.0]),
            vertex([x, -y, 0.0], n, [1.0, 1.0]),
            vertex([x, y, 0.0], n, [1.0, 0.0]),
            vertex([-x, y, 0.0], n, [0.0, 0.0]),
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
}

/// A centered XZ grid, facing +Y, with V increasing toward +Z.
pub(crate) fn plane(
    width: f32,
    depth: f32,
    columns: u32,
    rows: u32,
) -> Result<MeshData, MeshError> {
    half_extent(width)?;
    half_extent(depth)?;
    subdivisions(columns, 1)?;
    subdivisions(rows, 1)?;
    let stride = columns + 1;
    let mut vertices = Vec::with_capacity((stride * (rows + 1)) as usize);
    let mut indices = Vec::with_capacity((6 * columns * rows) as usize);
    for row in 0..=rows {
        let v = row as f32 / rows as f32;
        for column in 0..=columns {
            let u = column as f32 / columns as f32;
            vertices.push(vertex(
                [(u - 0.5) * width, 0.0, (v - 0.5) * depth],
                [0.0, 1.0, 0.0],
                [u, v],
            ));
        }
    }
    for row in 0..rows {
        for column in 0..columns {
            let a = row * stride + column;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    MeshData::new(vertices, indices)
}

/// Scale the existing unit cube without changing its hard normals or UVs.
pub(crate) fn cuboid(width: f32, height: f32, depth: f32) -> Result<MeshData, MeshError> {
    half_extent(width)?;
    half_extent(height)?;
    half_extent(depth)?;
    let vertices = CUBE_VERTICES
        .into_iter()
        .map(|mut vertex| {
            vertex.position[0] *= width;
            vertex.position[1] *= height;
            vertex.position[2] *= depth;
            vertex
        })
        .collect();
    MeshData::new(vertices, CUBE_INDICES.into_iter().map(u32::from).collect())
}

/// A Y-up UV sphere. Each pole has one vertex per wedge for local UVs.
pub(crate) fn uv_sphere(radius: f32, segments: u32, stacks: u32) -> Result<MeshData, MeshError> {
    positive_radius(radius)?;
    subdivisions(segments, 3)?;
    subdivisions(stacks, 2)?;
    let stride = segments + 1;
    let ring_count = stacks - 1;
    let mut vertices = Vec::with_capacity((ring_count * stride + 2 * segments) as usize);
    let mut indices = Vec::with_capacity((6 * segments * ring_count) as usize);
    for row in 1..stacks {
        let v = f64::from(row) / f64::from(stacks);
        let (sin_phi, cos_phi) = (PI * v).sin_cos();
        for segment in 0..=segments {
            let (cos_theta, sin_theta) = circle(segment, segments);
            let normal = [sin_phi * cos_theta, cos_phi, sin_phi * sin_theta];
            vertices.push(vertex(
                normal.map(|n| (n * f64::from(radius)) as f32),
                normal.map(|n| n as f32),
                [segment as f32 / segments as f32, v as f32],
            ));
        }
    }
    let top = ring_count * stride;
    let bottom = top + segments;
    for segment in 0..segments {
        let u = (segment as f32 + 0.5) / segments as f32;
        vertices.push(vertex([0.0, radius, 0.0], [0.0, 1.0, 0.0], [u, 0.0]));
    }
    for segment in 0..segments {
        let u = (segment as f32 + 0.5) / segments as f32;
        vertices.push(vertex([0.0, -radius, 0.0], [0.0, -1.0, 0.0], [u, 1.0]));
    }
    for segment in 0..segments {
        indices.extend_from_slice(&[top + segment, segment + 1, segment]);
        for row in 0..ring_count - 1 {
            let a = row * stride + segment;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
        let a = (ring_count - 1) * stride + segment;
        indices.extend_from_slice(&[a, a + 1, bottom + segment]);
    }
    MeshData::new(vertices, indices)
}

/// A centered Y-up cylinder, with independent side and cap normals/UVs.
pub(crate) fn cylinder(radius: f32, height: f32, segments: u32) -> Result<MeshData, MeshError> {
    positive_radius(radius)?;
    let half = half_extent(height)?;
    subdivisions(segments, 3)?;
    let stride = segments + 1;
    let mut vertices = Vec::with_capacity((2 * stride + 2 * (segments + 1)) as usize);
    let mut indices = Vec::with_capacity((12 * segments) as usize);
    for row in 0..2 {
        let y = if row == 0 { half } else { -half };
        for segment in 0..=segments {
            let (x, z) = circle(segment, segments);
            vertices.push(vertex(
                [
                    (x * f64::from(radius)) as f32,
                    y,
                    (z * f64::from(radius)) as f32,
                ],
                [x as f32, 0.0, z as f32],
                [segment as f32 / segments as f32, row as f32],
            ));
        }
    }
    for segment in 0..segments {
        let a = segment;
        let b = a + 1;
        let c = a + stride;
        let d = c + 1;
        indices.extend_from_slice(&[a, b, c, b, d, c]);
    }
    for (y, sign) in [(half, 1.0), (-half, -1.0)] {
        let center = vertices.len() as u32;
        let n = [0.0, sign, 0.0];
        vertices.push(vertex([0.0, y, 0.0], n, [0.5, 0.5]));
        for segment in 0..segments {
            let (x, z) = circle(segment, segments);
            vertices.push(vertex(
                [
                    (x * f64::from(radius)) as f32,
                    y,
                    (z * f64::from(radius)) as f32,
                ],
                n,
                [
                    (0.5 + 0.5 * x) as f32,
                    (0.5 + 0.5 * z * f64::from(sign)) as f32,
                ],
            ));
        }
        for segment in 0..segments {
            let a = center + 1 + segment;
            let b = center + 1 + (segment + 1) % segments;
            if sign > 0.0 {
                indices.extend_from_slice(&[center, b, a]);
            } else {
                indices.extend_from_slice(&[center, a, b]);
            }
        }
    }
    MeshData::new(vertices, indices)
}
