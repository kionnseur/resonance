// Display the actual depth map without a CPU readback or a comparison sampler.
@group(0) @binding(1) var shadow_map: texture_depth_2d;

struct DebugVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_debug(@builtin(vertex_index) index: u32) -> DebugVertex {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return DebugVertex(vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

@fragment
fn fs_debug(input: DebugVertex) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(shadow_map));
    let pixel = clamp(vec2<i32>(input.uv * vec2<f32>(size)), vec2<i32>(0), size - vec2<i32>(1));
    let depth = textureLoad(shadow_map, pixel, 0);
    return vec4<f32>(vec3<f32>(depth), 1.0);
}
