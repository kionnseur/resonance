struct TransformUniform {
    transform: mat4x4<f32>,
}

@group(0) @binding(0)
var<uniform> uniforms: TransformUniform;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) color: vec3<f32>,
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    let position = uniforms.transform
        * vec4<f32>(input.position, 1.0);

    return VertexOutput(
        position,
        input.color,
    );
}

@fragment
fn fs_main(
    @location(0) color: vec3<f32>,
) -> @location(0) vec4<f32> {
    return vec4<f32>(color, 1.0);
}