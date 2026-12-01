use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

#[derive(Debug, Clone, Copy)]
pub(crate) struct AmbientLight {
    pub color: [f32; 3],
    pub intensity: f32,
}

impl Default for AmbientLight {
    fn default() -> Self {
        Self {
            color: [1.0, 1.0, 1.0],
            intensity: 1.0,
        }
    }
}
#[derive(Debug, Clone, Copy)]
pub(crate) struct DirectionalLight {
    pub direction: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self {
            direction: [0.0, -1.0, 0.0],
            color: [1.0, 1.0, 1.0],
            intensity: 0.0,
        }
    }
}

impl DirectionalLight {
    pub(crate) fn new(direction: [f32; 3], color: [f32; 3], intensity: f32) -> Self {
        let direction = glam::Vec3::from_array(direction);

        let length_squared = direction.length_squared();

        assert!(
            direction.is_finite() && length_squared.is_finite() && length_squared > 1e-12,
            "Directional light must have a valid direction"
        );

        assert!(
            color
                .iter()
                .all(|component| { component.is_finite() && (0.0..=1.0).contains(component) }),
            "Light color components must be finite and in [0, 1]"
        );

        assert!(
            intensity.is_finite() && intensity >= 0.0,
            "Light intensity must be finite and non-negative"
        );

        Self {
            direction: direction.normalize().to_array(),
            color,
            intensity,
        }
    }
}

#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct LightingUniform {
    pub ambient_color: [f32; 3],
    pub ambient_intensity: f32,

    pub directional_color: [f32; 3],
    pub directional_intensity: f32,

    pub directional_direction: [f32; 3],
    pub direction_padding: f32,

    pub camera_position: [f32; 3],
    pub camera_padding: f32,
}

impl LightingUniform {
    pub(crate) fn new(lighting: SceneLighting, camera_position: [f32; 3]) -> Self {
        Self {
            ambient_color: lighting.ambient.color,
            ambient_intensity: lighting.ambient.intensity,

            directional_color: lighting.directional.color,
            directional_intensity: lighting.directional.intensity,

            directional_direction: lighting.directional.direction,
            direction_padding: 0.0,

            camera_position,
            camera_padding: 0.0,
        }
    }
}
pub(crate) struct LightingBinding {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl LightingBinding {
    pub(crate) fn create_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Lighting Bind Group Layout"),

            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,

                visibility: wgpu::ShaderStages::FRAGMENT,

                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,

                    has_dynamic_offset: false,

                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<LightingUniform>() as u64
                    ),
                },

                count: None,
            }],
        })
    }

    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        lighting: SceneLighting,
    ) -> Self {
        let uniform = LightingUniform::new(lighting, [0.0, 0.0, 0.0]);
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Lighting Uniform Buffer"),

            contents: bytemuck::bytes_of(&uniform),

            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Lighting Bind Group"),

            layout,

            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });

        Self { buffer, bind_group }
    }
    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }

    pub(crate) fn update(
        &self,
        queue: &wgpu::Queue,
        lighting: SceneLighting,
        camera_position: [f32; 3],
    ) {
        let uniform = LightingUniform::new(lighting, camera_position);

        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&uniform));
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SceneLighting {
    pub ambient: AmbientLight,
    pub directional: DirectionalLight,
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    const EPSILON: f32 = 1e-5;

    #[test]
    fn default_ambient_light_is_neutral() {
        let ambient = AmbientLight::default();

        assert_eq!(ambient.color, [1.0; 3]);
        assert_eq!(ambient.intensity.to_bits(), 1.0_f32.to_bits());
    }

    #[test]
    fn default_directional_light_is_disabled() {
        let directional = DirectionalLight::default();

        assert_eq!(directional.intensity.to_bits(), 0.0_f32.to_bits());

        let direction = Vec3::from_array(directional.direction);

        assert!((direction.length_squared() - 1.0).abs() < EPSILON);
    }

    #[test]
    fn directional_light_normalizes_direction() {
        let light = DirectionalLight::new([-1.0, -2.0, -1.0], [1.0; 3], 0.7);

        let direction = Vec3::from_array(light.direction);

        assert!((direction.length_squared() - 1.0).abs() < EPSILON);
    }

    #[test]
    fn directional_light_preserves_orientation() {
        let light = DirectionalLight::new([0.0, -5.0, 0.0], [1.0; 3], 1.0);

        let direction = Vec3::from_array(light.direction);

        assert!(direction.abs_diff_eq(Vec3::NEG_Y, EPSILON,));
    }

    #[test]
    #[should_panic(expected = "valid direction")]
    fn directional_light_rejects_zero_direction() {
        let _ = DirectionalLight::new([0.0; 3], [1.0; 3], 1.0);
    }

    #[test]
    #[should_panic(expected = "valid direction")]
    fn directional_light_rejects_nan_direction() {
        let _ = DirectionalLight::new([f32::NAN, -1.0, 0.0], [1.0; 3], 1.0);
    }

    #[test]
    #[should_panic(expected = "non-negative")]
    fn directional_light_rejects_negative_intensity() {
        let _ = DirectionalLight::new([0.0, -1.0, 0.0], [1.0; 3], -1.0);
    }

    #[test]
    #[should_panic(expected = "color components")]
    fn directional_light_rejects_invalid_color() {
        let _ = DirectionalLight::new([0.0, -1.0, 0.0], [1.5, 0.0, 0.0], 1.0);
    }
    #[test]
    fn lighting_uniform_has_expected_size_and_alignment() {
        use std::mem::{align_of, size_of};

        assert_eq!(size_of::<LightingUniform>(), 64);
        assert_eq!(align_of::<LightingUniform>(), 16);
    }

    #[test]
    fn lighting_uniform_has_expected_offsets() {
        use std::mem::offset_of;

        assert_eq!(offset_of!(LightingUniform, ambient_color), 0,);

        assert_eq!(offset_of!(LightingUniform, ambient_intensity), 12,);

        assert_eq!(offset_of!(LightingUniform, directional_color), 16,);

        assert_eq!(offset_of!(LightingUniform, directional_intensity), 28,);

        assert_eq!(offset_of!(LightingUniform, directional_direction), 32,);

        assert_eq!(offset_of!(LightingUniform, direction_padding), 44,);

        assert_eq!(offset_of!(LightingUniform, camera_position), 48,);

        assert_eq!(offset_of!(LightingUniform, camera_padding), 60,);
    }

    #[test]
    fn lighting_uniform_preserves_camera_position() {
        let position = [1.0, 2.0, 3.0];

        let uniform = LightingUniform::new(SceneLighting::default(), position);

        assert_eq!(uniform.camera_position, position);

        assert_eq!(uniform.camera_padding.to_bits(), 0.0_f32.to_bits(),);

        assert_eq!(uniform.direction_padding.to_bits(), 0.0_f32.to_bits(),);
    }
}
