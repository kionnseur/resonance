// Depth-only rendering from the directional light.
struct ShadowUniform {
    view_projection: mat4x4<f32>,
    enabled: u32,
    receiver_bias: f32,
    filter_mode: u32,
    padding: u32,
}

struct ShadowModelUniform {
    model: mat4x4<f32>,
}

@group(0) @binding(0)
var<uniform> shadow: ShadowUniform;

@group(1) @binding(0)
var<uniform> shadow_model: ShadowModelUniform;

struct InstanceInput {
    @location(4) model_0: vec4<f32>,
    @location(5) model_1: vec4<f32>,
    @location(6) model_2: vec4<f32>,
    @location(7) model_3: vec4<f32>,
}

@vertex
fn vs_shadow(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    let world_position = shadow_model.model * vec4<f32>(position, 1.0);
    return shadow.view_projection * world_position;
}

@vertex
fn vs_shadow_instanced(
    @location(0) position: vec3<f32>,
    instance: InstanceInput,
) -> @builtin(position) vec4<f32> {
    let model = mat4x4<f32>(instance.model_0, instance.model_1, instance.model_2, instance.model_3);
    let world_position = model * vec4<f32>(position, 1.0);
    return shadow.view_projection * world_position;
}
