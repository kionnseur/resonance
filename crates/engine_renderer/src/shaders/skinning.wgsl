// Appended to mesh.wgsl only for the skinned pipeline.
@group(0) @binding(2)
var<storage, read> skin_palette: array<mat4x4<f32>>;

fn max_component(v: vec3<f32>) -> f32 {
    let a = abs(v);
    return max(a.x, max(a.y, a.z));
}

// Normalize after scaling to avoid squaring extreme magnitudes.
fn skin_safe_normal(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let scale = max_component(v);
    if scale > 0.0 && scale <= 3.402823e38 {
        let scaled = v / scale;
        let length_squared = dot(scaled, scaled);
        if length_squared > 0.0 && length_squared <= 3.000001 {
            return scaled * inverseSqrt(length_squared);
        }
    }
    return fallback;
}

// Cofactor matrix = determinant(A) * inverse-transpose(A).
// Scale A first; the omitted positive scale does not affect the direction.
fn skin_normal(matrix: mat4x4<f32>, normal: vec3<f32>) -> vec3<f32> {
    let scale = max(max_component(matrix[0].xyz),
        max(max_component(matrix[1].xyz), max_component(matrix[2].xyz)));
    let fallback = skin_safe_normal(normal, vec3<f32>(0.0, 1.0, 0.0));
    if !(scale > 0.0 && scale <= 3.402823e38) { return fallback; }
    let a = matrix[0].xyz / scale;
    let b = matrix[1].xyz / scale;
    let c = matrix[2].xyz / scale;
    let cof = mat3x3<f32>(cross(b, c), cross(c, a), cross(a, b));
    let det = dot(a, cof[0]);
    if !(abs(det) > 1e-8) { return fallback; }
    return skin_safe_normal((cof * normal) * sign(det), fallback);
}

@vertex
fn vs_skinned(input: VertexInput, skin: SkinInput) -> VertexOutput {
    let matrix = skin_matrix(skin);
    let position = matrix * vec4<f32>(input.position, 1.0);
    let normal = skin_normal(matrix, input.normal);
    let world_normal = skin_safe_normal(
        (uniforms.normal_matrix * vec4<f32>(normal, 0.0)).xyz,
        vec3<f32>(0.0, 1.0, 0.0),
    );
    return VertexOutput(
        uniforms.transform * position,
        input.color,
        world_normal,
        (uniforms.model * position).xyz,
        input.uv,
    );
}
