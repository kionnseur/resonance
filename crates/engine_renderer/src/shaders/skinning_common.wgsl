// Shared vertex inputs and linear blend skinning for color and depth.
struct SkinInput {
    @location(12) joints: vec4<u32>,
    @location(13) weights: vec4<f32>,
}

fn skin_matrix(input: SkinInput) -> mat4x4<f32> {
    return skin_palette[input.joints.x] * input.weights.x
        + skin_palette[input.joints.y] * input.weights.y
        + skin_palette[input.joints.z] * input.weights.z
        + skin_palette[input.joints.w] * input.weights.w;
}

