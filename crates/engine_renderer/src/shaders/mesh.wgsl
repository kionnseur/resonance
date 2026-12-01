const SHADING_UNLIT: u32 = 0u;
const SHADING_TOON: u32 = 2u;

struct TransformUniform {
    transform: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
    model: mat4x4<f32>,
}

struct LightingUniform {
    ambient_color: vec3<f32>,
    ambient_intensity: f32,

    directional_color: vec3<f32>,
    directional_intensity: f32,

    directional_direction: vec3<f32>,
    direction_padding: f32,

    camera_position: vec3<f32>,
    camera_padding: f32,
}

struct MaterialUniform {
    base_color: vec3<f32>,
    specular_strength: f32,

    specular_color: vec3<f32>,
    shininess: f32,

    shading_model: u32,
    toon_levels: u32,
    rim_strength: f32,
    rim_power: f32,
}

@group(0) @binding(0)
var<uniform> uniforms: TransformUniform;

@group(1) @binding(0)
var<uniform> lighting: LightingUniform;

@group(2) @binding(0)
var<uniform> material: MaterialUniform;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) normal: vec3<f32>,
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) world_position: vec3<f32>,
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    let local_position = vec4<f32>(
        input.position,
        1.0,
    );

    let clip_position =
        uniforms.transform * local_position;

    let world_position = (
        uniforms.model * local_position
    ).xyz;

    let world_normal = (
        uniforms.normal_matrix
        * vec4<f32>(input.normal, 0.0)
    ).xyz;

    return VertexOutput(
        clip_position,
        input.color,
        world_normal,
        world_position,
    );
}

// Quantize a continuous diffuse factor.
fn quantize_diffuse(
    value: f32,
    levels: u32,
) -> f32 {
    let count = f32(max(levels, 2u));

    let index = min(
        floor(clamp(value, 0.0, 1.0) * count),
        count - 1.0,
    );

    return index / (count - 1.0);
}

// Compute Blinn-Phong or stylized specular.
fn compute_specular(
    n: vec3<f32>,
    l: vec3<f32>,
    v: vec3<f32>,
    n_dot_l: f32,
) -> vec3<f32> {
    if n_dot_l <= 0.0
        || dot(n, v) <= 0.0
        || lighting.directional_intensity <= 0.0
        || material.specular_strength <= 0.0
    {
        return vec3<f32>(0.0);
    }

    let half_sum = l + v;

    if dot(half_sum, half_sum) <= 1e-12 {
        return vec3<f32>(0.0);
    }

    let h = normalize(half_sum);

    var factor = pow(
        clamp(dot(n, h), 0.0, 1.0),
        material.shininess,
    );

    if material.shading_model == SHADING_TOON {
        factor = smoothstep(
            0.45,
            0.55,
            factor,
        );
    }

    return lighting.directional_color
        * lighting.directional_intensity
        * material.specular_color
        * material.specular_strength
        * factor;
}

// Compute a stylized rim contribution.
fn compute_rim(
    n: vec3<f32>,
    v: vec3<f32>,
) -> vec3<f32> {
    if material.rim_strength <= 0.0 {
        return vec3<f32>(0.0);
    }

    let facing = clamp(
        dot(n, v),
        0.0,
        1.0,
    );

    let factor = pow(
        1.0 - facing,
        material.rim_power,
    );

    return vec3<f32>(
        factor * material.rim_strength,
    );
}

@fragment
fn fs_main(
    @location(0) color: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) world_position: vec3<f32>,
) -> @location(0) vec4<f32> {
    let surface_color =
        color * material.base_color;

    // Unlit materials ignore lighting.
    if material.shading_model == SHADING_UNLIT {
        return vec4<f32>(surface_color, 1.0);
    }

    let n = normalize(normal);

    let l = -lighting.directional_direction;

    let n_dot_l = clamp(
        dot(n, l),
        0.0,
        1.0,
    );

    // Select the diffuse shading model.
    var diffuse_factor = n_dot_l;

    if material.shading_model == SHADING_TOON {
        diffuse_factor = quantize_diffuse(
            n_dot_l,
            material.toon_levels,
        );
    }

    let ambient = lighting.ambient_color
        * lighting.ambient_intensity;

    let diffuse = lighting.directional_color
        * lighting.directional_intensity
        * diffuse_factor;

    var specular = vec3<f32>(0.0);
    var rim = vec3<f32>(0.0);

    let view_offset =
        lighting.camera_position - world_position;

    if dot(view_offset, view_offset) > 1e-12 {
        let v = normalize(view_offset);

        specular = compute_specular(
            n,
            l,
            v,
            n_dot_l,
        );

        if material.shading_model == SHADING_TOON {
            rim = compute_rim(n, v);
        }
    }

    let final_color =
        surface_color * (ambient + diffuse)
        + specular
        + rim;

    return vec4<f32>(final_color, 1.0);
}