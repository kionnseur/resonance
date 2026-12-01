use glam::{Quat, Vec3};

use crate::render_object::RenderObject;
use crate::transform::Transform;

pub(crate) fn create_demo_scene(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
) -> Vec<RenderObject> {
    let transforms = [
        // Central cube.
        Transform {
            translation: Vec3::ZERO,

            rotation: Quat::from_rotation_y(0.5),

            ..Transform::default()
        },
        // Left cube.
        Transform {
            translation: Vec3::new(-1.6, -0.15, -0.5),

            scale: Vec3::splat(0.7),

            ..Transform::default()
        },
        // Right cube.
        Transform {
            translation: Vec3::new(1.6, 0.1, -0.8),

            rotation: Quat::from_rotation_y(-0.4),

            scale: Vec3::splat(1.2),
        },
        // Rear cube.
        Transform {
            translation: Vec3::new(0.2, 0.0, -2.0),

            rotation: Quat::from_rotation_y(0.8),

            ..Transform::default()
        },
        // Ground platform.
        Transform {
            translation: Vec3::new(0.0, -0.6, -0.8),

            scale: Vec3::new(5.0, 0.2, 5.0),

            ..Transform::default()
        },
    ];

    transforms
        .into_iter()
        .map(|transform| RenderObject::new(device, layout, transform))
        .collect()
}
