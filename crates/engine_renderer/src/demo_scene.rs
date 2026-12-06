use std::sync::Arc;

use glam::{Quat, Vec3};

use crate::error::TextureError;
use crate::material::{Material, MaterialBinding};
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
) -> Result<Vec<RenderObject>, TextureError> {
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

    Ok(vec![
        // Central cube.
        RenderObject::new(
            device,
            transform_layout,
            Transform {
                translation: Vec3::ZERO,
                rotation: Quat::from_rotation_y(0.5),
                ..Transform::default()
            },
            toon,
        ),
        // Left cube.
        RenderObject::new(
            device,
            transform_layout,
            Transform {
                translation: Vec3::new(-1.6, -0.15, -0.5),
                scale: Vec3::splat(0.7),
                ..Transform::default()
            },
            unlit,
        ),
        // Right cube.
        RenderObject::new(
            device,
            transform_layout,
            Transform {
                translation: Vec3::new(1.6, 0.1, -0.8),
                rotation: Quat::from_rotation_y(-0.4),
                scale: Vec3::splat(1.2),
            },
            metallic,
        ),
        // Rear cube.
        RenderObject::new(
            device,
            transform_layout,
            Transform {
                translation: Vec3::new(0.2, 0.0, -2.0),
                rotation: Quat::from_rotation_y(0.8),
                ..Transform::default()
            },
            Arc::clone(&matte),
        ),
        // Ground platform.
        RenderObject::new(
            device,
            transform_layout,
            Transform {
                translation: Vec3::new(0.0, -0.6, -0.8),
                scale: Vec3::new(5.0, 0.2, 5.0),
                ..Transform::default()
            },
            matte,
        ),
    ])
}
