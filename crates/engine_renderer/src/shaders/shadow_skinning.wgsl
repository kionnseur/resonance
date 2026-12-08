// Light-space skinning. The common blend function is shared with the main pass.
struct ShadowUniform {
    view_projection: mat4x4<f32>,
    enabled: u32,
    receiver_bias: f32,
    filter_mode: u32,
    padding: u32,
}

// Same layout as the main transform binding, but a separate uniform buffer.
struct ShadowSkinTransform {
    transform: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
    model: mat4x4<f32>,
}

@group(0) @binding(0)
var<uniform> shadow: ShadowUniform;

@group(1) @binding(0)
var<uniform> shadow_skin_transform: ShadowSkinTransform;

@group(1) @binding(2)
var<storage, read> skin_palette: array<mat4x4<f32>>;

@vertex
fn vs_shadow_skinned(
    @location(0) position: vec3<f32>,
    skin: SkinInput,
) -> @builtin(position) vec4<f32> {
    let skinned_position = skin_matrix(skin) * vec4<f32>(position, 1.0);
    let world_position = shadow_skin_transform.model * skinned_position;
    return shadow.view_projection * world_position;
}
