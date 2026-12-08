use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};

use crate::error::{RendererError, TextureError};
use crate::gltf_import;
use crate::lod::LodChain;
use crate::material::{Material, MaterialBinding};
use crate::model::{Model, ModelNode, ModelPrimitive};
use crate::render_object::RenderObject;
use crate::resource_cache::ResourceCache;
use crate::sampler::SamplerConfig;
use crate::texture::GpuTexture;
use crate::transform::Transform;

fn load_demo_texture(
    cache: &mut ResourceCache,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    path: Option<&str>,
) -> Result<Arc<GpuTexture>, TextureError> {
    match path {
        Some(path) => cache.load_texture(device, queue, path, wgpu::TextureFormat::Rgba8UnormSrgb),

        None => Ok(cache.checkerboard_texture(device, queue)),
    }
}

pub(crate) fn create_demo_scene(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    transform_layout: &wgpu::BindGroupLayout,
    material_layout: &wgpu::BindGroupLayout,
    cache: &mut ResourceCache,
    texture_path: Option<&str>,
    sampler_config: SamplerConfig,
) -> Result<(Vec<RenderObject>, Arc<Model>), RendererError> {
    // Resolve geometry once during scene creation, not during rendering.
    let cube_mesh = cache.legacy_cube_mesh(device).expect("Valid built-in cube");
    let quad_mesh = cache.quad_mesh(device, 1.0, 1.0).expect("Valid demo quad");
    let sphere_mesh = cache
        .sphere_mesh(device, 0.5, 32, 16)
        .expect("Valid demo sphere");
    let cylinder_mesh = cache
        .cylinder_mesh(device, 0.4, 1.0, 32)
        .expect("Valid demo cylinder");
    let platform_mesh = cache
        .cuboid_mesh(device, 5.0, 0.2, 5.0)
        .expect("Valid demo platform");
    let plane_mesh = cache
        .plane_mesh(device, 8.0, 8.0, 8, 8)
        .expect("Valid demo plane");
    // An independent request reuses the already live cube.
    let second_cube_mesh = cache.legacy_cube_mesh(device).expect("Valid built-in cube");

    // Matte material.
    let matte_texture = cache.white_texture(device, queue);

    let matte_sampler = cache.get_sampler(device, sampler_config);

    let matte = Arc::new(MaterialBinding::new(
        device,
        material_layout,
        Material::MATTE,
        &matte_texture,
        &matte_sampler,
    ));

    // Metallic material.
    let metallic_texture = cache.white_texture(device, queue);

    let metallic_sampler = cache.get_sampler(device, sampler_config);

    let metallic = Arc::new(MaterialBinding::new(
        device,
        material_layout,
        Material::METALLIC,
        &metallic_texture,
        &metallic_sampler,
    ));

    // Unlit textured material.
    let unlit_texture = load_demo_texture(cache, device, queue, texture_path)?;

    let unlit_sampler = cache.get_sampler(device, sampler_config);

    let unlit = Arc::new(MaterialBinding::new(
        device,
        material_layout,
        Material::UNLIT,
        &unlit_texture,
        &unlit_sampler,
    ));

    // Toon textured material.
    let toon_texture = load_demo_texture(cache, device, queue, texture_path)?;

    let toon_sampler = cache.get_sampler(device, sampler_config);

    let toon = Arc::new(MaterialBinding::new(
        device,
        material_layout,
        Material::TOON,
        &toon_texture,
        &toon_sampler,
    ));

    let objects = vec![
        // Central cube.
        RenderObject::new(
            device,
            transform_layout,
            Transform {
                translation: Vec3::ZERO,
                rotation: Quat::from_rotation_y(0.5),
                ..Transform::default()
            },
            cube_mesh,
            toon,
        ),
        // Left quad.
        RenderObject::new(
            device,
            transform_layout,
            Transform {
                translation: Vec3::new(-1.6, -0.15, -0.5),
                scale: Vec3::splat(0.7),
                ..Transform::default()
            },
            quad_mesh,
            unlit,
        ),
        // Right sphere.
        RenderObject::new(
            device,
            transform_layout,
            Transform {
                translation: Vec3::new(1.6, 0.1, -0.8),
                rotation: Quat::from_rotation_y(-0.4),
                scale: Vec3::splat(1.2),
            },
            sphere_mesh,
            metallic,
        ),
        // Rear cylinder.
        RenderObject::new(
            device,
            transform_layout,
            Transform {
                translation: Vec3::new(0.2, 0.0, -2.0),
                rotation: Quat::from_rotation_y(0.8),
                ..Transform::default()
            },
            cylinder_mesh,
            Arc::clone(&matte),
        ),
        // Ground platform.
        RenderObject::new(
            device,
            transform_layout,
            Transform {
                translation: Vec3::new(0.0, -0.6, -0.8),
                ..Transform::default()
            },
            platform_mesh,
            Arc::clone(&matte),
        ),
        // A second instance of the original cube shares its GPU buffers.
        RenderObject::new(
            device,
            transform_layout,
            Transform {
                translation: Vec3::new(-1.6, -0.25, -1.8),
                scale: Vec3::splat(0.5),
                ..Transform::default()
            },
            second_cube_mesh,
            Arc::clone(&matte),
        ),
        // Subdivided plane, separated from the platform to avoid z-fighting.
        RenderObject::new(
            device,
            transform_layout,
            Transform {
                translation: Vec3::new(0.0, -0.75, -0.8),
                ..Transform::default()
            },
            plane_mesh,
            matte,
        ),
    ];
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/models/demo_composite.glb");
    let model = Arc::new(gltf_import::load(
        device,
        queue,
        material_layout,
        cache,
        &path,
    )?);
    Ok((objects, model))
}

/// Build a composite asset with shared, explicitly prepared geometry levels.
/// Geometry and material bindings are created once, before spawning instances.
pub(crate) fn create_performance_model(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    material_layout: &wgpu::BindGroupLayout,
    cache: &mut ResourceCache,
) -> Model {
    let sphere = Arc::new(
        LodChain::new(
            cache
                .sphere_mesh(device, 0.5, 32, 16)
                .expect("Valid detailed sphere"),
            vec![
                (
                    cache
                        .sphere_mesh(device, 0.5, 16, 8)
                        .expect("Valid medium sphere"),
                    120.0,
                ),
                (
                    cache
                        .sphere_mesh(device, 0.5, 8, 4)
                        .expect("Valid coarse sphere"),
                    40.0,
                ),
            ],
        )
        .expect("Valid sphere LOD thresholds"),
    );
    let cylinder = Arc::new(
        LodChain::new(
            cache
                .cylinder_mesh(device, 0.25, 0.8, 32)
                .expect("Valid detailed cylinder"),
            vec![
                (
                    cache
                        .cylinder_mesh(device, 0.25, 0.8, 16)
                        .expect("Valid medium cylinder"),
                    100.0,
                ),
                (
                    cache
                        .cylinder_mesh(device, 0.25, 0.8, 8)
                        .expect("Valid coarse cylinder"),
                    35.0,
                ),
            ],
        )
        .expect("Valid cylinder LOD thresholds"),
    );
    let base = Arc::new(LodChain::single(
        cache
            .cuboid_mesh(device, 0.8, 0.2, 0.8)
            .expect("Valid beacon base"),
    ));

    let texture = cache.white_texture(device, queue);
    let sampler = cache.get_sampler(device, SamplerConfig::default());
    let toon = Arc::new(MaterialBinding::new(
        device,
        material_layout,
        Material {
            base_color: [0.25, 0.65, 0.95],
            ..Material::TOON
        },
        &texture,
        &sampler,
    ));
    let matte = Arc::new(MaterialBinding::new(
        device,
        material_layout,
        Material {
            base_color: [0.38, 0.42, 0.48],
            ..Material::MATTE
        },
        &texture,
        &sampler,
    ));

    // Keep the pivot at the bottom of the base. Child nodes are stored
    // parent-before-child, just like imported model nodes.
    let nodes = vec![
        ModelNode {
            source_index: 0,
            parent: None,
            local: Mat4::IDENTITY,
        },
        ModelNode {
            source_index: 1,
            parent: Some(0),
            local: Mat4::from_translation(Vec3::new(0.0, 0.1, 0.0)),
        },
        ModelNode {
            source_index: 2,
            parent: Some(0),
            local: Mat4::from_translation(Vec3::new(0.0, 0.6, 0.0)),
        },
        ModelNode {
            source_index: 3,
            parent: Some(2),
            local: Mat4::from_translation(Vec3::new(0.0, 0.85, 0.0)),
        },
    ];
    let primitives = vec![
        ModelPrimitive {
            lod: base,
            material: Arc::clone(&matte),
            node: 1,
        },
        ModelPrimitive {
            lod: cylinder,
            material: matte,
            node: 2,
        },
        ModelPrimitive {
            lod: sphere,
            material: toon,
            node: 3,
        },
    ];
    Model::new(nodes, primitives).expect("Valid procedural model hierarchy")
}

/// Client-only demonstration; the root owns a floor and several opaque casters.
pub(crate) fn create_shadow_demo(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    cache: &mut ResourceCache,
) -> Model {
    let white = cache.white_texture(device, queue);
    let sampler = cache.get_sampler(device, SamplerConfig::default());
    let material = |value| {
        Arc::new(MaterialBinding::new(
            device, layout, value, &white, &sampler,
        ))
    };
    let matte = material(Material {
        base_color: [0.65, 0.65, 0.65],
        ..Material::MATTE
    });
    let toon = material(Material {
        base_color: [0.85, 0.45, 0.18],
        ..Material::TOON
    });
    let cube = Arc::new(LodChain::single(
        cache
            .cuboid_mesh(device, 1.0, 1.0, 1.0)
            .expect("Valid cube"),
    ));
    let sphere = Arc::new(LodChain::single(
        cache
            .sphere_mesh(device, 0.75, 32, 16)
            .expect("Valid sphere"),
    ));
    let cylinder = Arc::new(LodChain::single(
        cache
            .cylinder_mesh(device, 0.6, 2.0, 32)
            .expect("Valid cylinder"),
    ));
    let mut nodes = vec![ModelNode {
        source_index: 0,
        parent: None,
        local: Mat4::IDENTITY,
    }];
    let mut primitives = Vec::new();
    for (lod, material, position, scale) in [
        (
            Arc::clone(&cube),
            Arc::clone(&matte),
            Vec3::new(0.0, -0.65, -5.0),
            Vec3::new(30.0, 0.3, 20.0),
        ),
        (
            Arc::clone(&cube),
            Arc::clone(&toon),
            Vec3::new(-2.0, 0.5, -5.0),
            Vec3::splat(2.0),
        ),
        (
            sphere,
            Arc::clone(&toon),
            Vec3::new(1.0, 0.25, -5.0),
            Vec3::ONE,
        ),
        (
            cylinder,
            Arc::clone(&matte),
            Vec3::new(3.0, 0.5, -7.0),
            Vec3::ONE,
        ),
        (
            cube,
            matte,
            Vec3::new(13.0, 4.5, -2.0),
            Vec3::new(1.5, 10.0, 1.5),
        ),
    ] {
        let node = nodes.len();
        nodes.push(ModelNode {
            source_index: node,
            parent: Some(0),
            local: Mat4::from_scale_rotation_translation(scale, Quat::IDENTITY, position),
        });
        primitives.push(ModelPrimitive {
            lod,
            material,
            node,
        });
    }
    Model::new(nodes, primitives).expect("Valid procedural model hierarchy")
}

/// Shared unit cube for the animation stage or its world-space diagnostics.
pub(crate) fn create_animation_demo_box(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    cache: &mut ResourceCache,
    marker: bool,
) -> Model {
    let mesh = cache
        .cuboid_mesh(device, 1.0, 1.0, 1.0)
        .expect("Valid unit cube");
    let texture = cache.white_texture(device, queue);
    let sampler = cache.get_sampler(device, SamplerConfig::default());
    let material = if marker {
        Material {
            base_color: [1.0, 0.8, 0.08],
            ..Material::UNLIT
        }
    } else {
        Material {
            base_color: [0.35, 0.39, 0.45],
            ..Material::MATTE
        }
    };
    Model::new(
        vec![ModelNode {
            source_index: 0,
            parent: None,
            local: Mat4::IDENTITY,
        }],
        vec![ModelPrimitive {
            lod: Arc::new(LodChain::single(mesh)),
            material: Arc::new(MaterialBinding::new(
                device, layout, material, &texture, &sampler,
            )),
            node: 0,
        }],
    )
    .expect("Valid demo box")
}
