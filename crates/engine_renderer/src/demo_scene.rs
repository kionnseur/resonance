use std::sync::Arc;

use glam::{Quat, Vec3};

use crate::material::{Material, MaterialBinding};
use crate::render_object::RenderObject;
use crate::transform::Transform;

pub(crate) fn create_demo_scene(
    device: &wgpu::Device,
    transform_layout: &wgpu::BindGroupLayout,
    material_layout: &wgpu::BindGroupLayout,
) -> Vec<RenderObject> {
    let matte = Arc::new(MaterialBinding::new(
        device,
        material_layout,
        Material::MATTE,
    ));

    let metallic = Arc::new(MaterialBinding::new(
        device,
        material_layout,
        Material::METALLIC,
    ));

    let unlit = Arc::new(MaterialBinding::new(
        device,
        material_layout,
        Material::UNLIT,
    ));

    let toon = Arc::new(MaterialBinding::new(
        device,
        material_layout,
        Material::TOON,
    ));

    vec![
        // Central cube: Toon shading.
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
        // Left cube: Unlit.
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
        // Right cube: Classic Blinn-Phong.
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
        // Rear cube: Matte.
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
        // Ground platform: Matte.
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
    ]
}
