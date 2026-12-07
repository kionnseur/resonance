
const SHADING_UNLIT: u32 = 0u;
const SHADING_TOON: u32 = 2u;
const DEBUG_UV_MODE: u32 = 0u;
const DEBUG_UV_SCALE: f32 = 1.0;
const DEBUG_MIP_LEVEL: u32 = 3u;

struct TransformUniform {
    transform: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
    model: mat4x4<f32>,
}

struct CameraUniform {
    view_projection: mat4x4<f32>,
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

struct ShadowUniform {
    view_projection: mat4x4<f32>,
    enabled: u32,
    receiver_bias: f32,
    filter_mode: u32,
    padding: u32,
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

@group(0) @binding(1)
var<uniform> camera: CameraUniform;

@group(1) @binding(0)
var<uniform> lighting: LightingUniform;

@group(2) @binding(0)
var<uniform> material: MaterialUniform;

@group(2) @binding(1)
var base_color_texture: texture_2d<f32>;

@group(2) @binding(2)
var base_color_sampler: sampler;

@group(3) @binding(0)
var<uniform> shadow: ShadowUniform;

@group(3) @binding(1)
var shadow_map: texture_depth_2d;

@group(3) @binding(2)
var shadow_sampler: sampler_comparison;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) uv: vec2<f32>,
}

struct InstanceInput {
    @location(4) model_0: vec4<f32>,
    @location(5) model_1: vec4<f32>,
    @location(6) model_2: vec4<f32>,
    @location(7) model_3: vec4<f32>,
    @location(8) normal_0: vec4<f32>,
    @location(9) normal_1: vec4<f32>,
    @location(10) normal_2: vec4<f32>,
    @location(11) normal_3: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) world_position: vec3<f32>,
    @location(3) uv: vec2<f32>,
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
        input.uv,
    );
}

@vertex
fn vs_instanced(input: VertexInput, instance: InstanceInput) -> VertexOutput {
    let model = mat4x4<f32>(
        instance.model_0,
        instance.model_1,
        instance.model_2,
        instance.model_3,
    );
    let normal_matrix = mat4x4<f32>(
        instance.normal_0,
        instance.normal_1,
        instance.normal_2,
        instance.normal_3,
    );
    let world_position = model * vec4<f32>(input.position, 1.0);
    let world_normal = (normal_matrix * vec4<f32>(input.normal, 0.0)).xyz;

    return VertexOutput(
        camera.view_projection * world_position,
        input.color,
        world_normal,
        world_position.xyz,
        input.uv,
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

// Visualize interpolated texture coordinates.
fn visualize_uv(
    uv: vec2<f32>,
) -> vec3<f32> {
    return vec3<f32>(uv.x, uv.y, 0.0);
}

// Generate a procedural checkerboard pattern.
fn visualize_checkerboard(
    uv: vec2<f32>,
    cells: f32,
) -> vec3<f32> {
    let grid = floor(uv * cells);

    let parity = fract(
        (grid.x + grid.y) * 0.5
    ) * 2.0;

    let dark = vec3<f32>(0.05);
    let light = vec3<f32>(0.85);

    return mix(dark, light, parity);
}

// Compare in the same light-space depth convention as the depth-only pass.
fn shadow_visibility(world_position: vec3<f32>) -> f32 {
    if shadow.enabled == 0u {
        return 1.0;
    }

    let clip = shadow.view_projection * vec4<f32>(world_position, 1.0);
    if clip.w <= 0.0 {
        return 1.0;
    }
    let ndc = clip.xyz / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);

    // Outside the finite light volume there is no reliable occlusion data.
    if !all(uv >= vec2<f32>(0.0)) || !all(uv <= vec2<f32>(1.0))
        || !(ndc.z >= 0.0 && ndc.z <= 1.0)
    {
        return 1.0;
    }

    // Test the original volume first, then bias the normalized reference depth.
    let reference_depth = max(ndc.z - shadow.receiver_bias, 0.0);
    if shadow.filter_mode == 0u {
        return textureSampleCompareLevel(shadow_map, shadow_sampler, uv, reference_depth);
    }

    // Average comparisons, not depths. The map has only mip level zero.
    // Taps outside the finite map contribute unoccluded light rather than
    // extending the edge texels beyond the light volume.
    let texel = vec2<f32>(1.0) / vec2<f32>(textureDimensions(shadow_map));
    var visibility = 0.0;
    for (var y = -1; y <= 1; y += 1) {
        for (var x = -1; x <= 1; x += 1) {
            let tap = uv + vec2<f32>(f32(x), f32(y)) * texel;
            if all(tap >= vec2<f32>(0.0)) && all(tap <= vec2<f32>(1.0)) {
                visibility += textureSampleCompareLevel(
                    shadow_map, shadow_sampler, tap, reference_depth,
                );
            } else {
                visibility += 1.0;
            }
        }
    }
    return visibility / 9.0;
}

@fragment
fn fs_main(
    @location(0) color: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) world_position: vec3<f32>,
    @location(3) uv: vec2<f32>,
) -> @location(0) vec4<f32> {
    // UV gradient debug mode.
    if DEBUG_UV_MODE == 1u {
        return vec4<f32>(
            visualize_uv(uv),
            1.0,
        );
    }

    // Procedural checkerboard debug mode.
    if DEBUG_UV_MODE == 2u {
        return vec4<f32>(
            visualize_checkerboard(uv, 8.0),
            1.0,
        );
    }

    if DEBUG_UV_MODE == 3u {
        return visualize_texture(uv * DEBUG_UV_SCALE);
    }
    // Display an explicit mip level.
    if DEBUG_UV_MODE == 4u {
        return visualize_mip_level(
            uv * DEBUG_UV_SCALE,
            DEBUG_MIP_LEVEL,
        );
    }

    // Display an approximate LOD heatmap.
    if DEBUG_UV_MODE == 5u {
        return visualize_lod(
            uv * DEBUG_UV_SCALE,
        );
    }

    // Sample the material base color texture.
    let sampled_color = textureSample(
        base_color_texture,
        base_color_sampler,
        uv,
    ).rgb;

    // Combine vertex color, material tint and texture.
    let surface_color =
        color
        * material.base_color
        * sampled_color;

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

    let visibility = shadow_visibility(world_position);
    let final_color =
        surface_color * (ambient + visibility * diffuse)
        + visibility * specular
        + rim;

    return vec4<f32>(final_color, 1.0);
}

// Display a specific mip level.
fn visualize_mip_level(
    uv: vec2<f32>,
    requested_level: u32,
) -> vec4<f32> {
    let level_count =
        textureNumLevels(base_color_texture);

    let level = min(
        requested_level,
        level_count - 1u,
    );

    return textureSampleLevel(
        base_color_texture,
        base_color_sampler,
        uv,
        f32(level),
    );
}
fn visualize_texture(
    uv: vec2<f32>,
) -> vec4<f32> {
    return textureSample(
        base_color_texture,
        base_color_sampler,
        uv,
    );
}

// Visualize the approximate texture sampling LOD.
fn visualize_lod(
    uv: vec2<f32>,
) -> vec4<f32> {
    let dimensions = vec2<f32>(
        textureDimensions(base_color_texture, 0)
    );

    let dx = dpdx(uv) * dimensions;
    let dy = dpdy(uv) * dimensions;

    let rho = max(
        length(dx),
        length(dy),
    );

    let max_level = f32(
        textureNumLevels(base_color_texture) - 1u
    );

    let lod = clamp(
        log2(max(rho, 0.000001)),
        0.0,
        max_level,
    );

    let normalized_lod =
        lod / max(max_level, 1.0);

    let low_color = vec3<f32>(
        0.0, 0.2, 1.0
    );

    let high_color = vec3<f32>(
        1.0, 0.1, 0.0
    );

    let color = mix(
        low_color,
        high_color,
        normalized_lod,
    );

    return vec4<f32>(color, 1.0);
}
