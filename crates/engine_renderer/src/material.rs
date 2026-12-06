use crate::sampler::TextureSampler;
use crate::texture::GpuTexture;
use bytemuck::{Pod, Zeroable};
use std::sync::Arc;
use wgpu::util::DeviceExt;

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShadingModel {
    Unlit = 0,
    BlinnPhong = 1,
    Toon = 2,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Material {
    pub base_color: [f32; 3],
    pub specular_color: [f32; 3],
    pub specular_strength: f32,
    pub shininess: f32,

    pub shading_model: ShadingModel,
    pub toon_levels: u32,
    pub rim_strength: f32,
    pub rim_power: f32,
}

impl Material {
    pub(crate) const MATTE: Self = Self {
        base_color: [1.0, 1.0, 1.0],
        specular_color: [1.0, 1.0, 1.0],
        specular_strength: 0.0,
        shininess: 1.0,

        shading_model: ShadingModel::BlinnPhong,
        toon_levels: 3,
        rim_strength: 0.0,
        rim_power: 3.0,
    };

    pub(crate) const PLASTIC: Self = Self {
        specular_strength: 0.35,
        shininess: 16.0,
        ..Self::MATTE
    };

    pub(crate) const GLOSSY: Self = Self {
        specular_strength: 0.8,
        shininess: 64.0,
        ..Self::MATTE
    };

    pub(crate) const METALLIC: Self = Self {
        base_color: [0.65, 0.65, 0.65],
        specular_color: [1.0, 0.85, 0.65],
        specular_strength: 1.0,
        shininess: 128.0,
        ..Self::GLOSSY
    };

    pub(crate) const TOON: Self = Self {
        specular_strength: 0.4,

        shading_model: ShadingModel::Toon,
        toon_levels: 3,
        rim_strength: 0.15,
        rim_power: 3.0,

        ..Self::PLASTIC
    };

    pub(crate) const UNLIT: Self = Self {
        shading_model: ShadingModel::Unlit,
        ..Self::MATTE
    };

    fn validate(&self) {
        for color in [self.base_color, self.specular_color] {
            assert!(
                color
                    .iter()
                    .all(|component| { component.is_finite() && (0.0..=1.0).contains(component) }),
                "Material color components must be finite and in [0, 1]"
            );
        }

        assert!(
            self.specular_strength.is_finite() && self.specular_strength >= 0.0,
            "Specular strength must be finite and non-negative"
        );

        assert!(
            self.shininess.is_finite() && self.shininess > 0.0,
            "Shininess must be finite and positive"
        );

        assert!(
            self.rim_strength.is_finite() && self.rim_strength >= 0.0,
            "Rim strength must be finite and non-negative"
        );

        assert!(
            self.rim_power.is_finite() && self.rim_power > 0.0,
            "Rim power must be finite and positive"
        );
    }
}

impl Default for Material {
    fn default() -> Self {
        Self {
            specular_strength: 0.5,
            shininess: 32.0,
            ..Self::MATTE
        }
    }
}

#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct MaterialUniform {
    pub base_color: [f32; 3],
    pub specular_strength: f32,

    pub specular_color: [f32; 3],
    pub shininess: f32,

    pub shading_model: u32,
    pub toon_levels: u32,
    pub rim_strength: f32,
    pub rim_power: f32,
}

impl MaterialUniform {
    pub(crate) fn new(material: Material) -> Self {
        material.validate();

        Self {
            base_color: material.base_color,
            specular_strength: material.specular_strength,

            specular_color: material.specular_color,
            shininess: material.shininess,

            shading_model: material.shading_model as u32,
            toon_levels: material.toon_levels.clamp(2, 16),
            rim_strength: material.rim_strength,
            rim_power: material.rim_power,
        }
    }
}

pub(crate) struct MaterialBinding {
    bind_group: wgpu::BindGroup,

    // Keep cached resources alive with this material.
    _texture: Arc<GpuTexture>,
    _sampler: Arc<TextureSampler>,
}

impl MaterialBinding {
    pub(crate) fn create_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Material Bind Group Layout"),

            entries: &[
                // Material uniform.
                wgpu::BindGroupLayoutEntry {
                    binding: 0,

                    visibility: wgpu::ShaderStages::FRAGMENT,

                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,

                        has_dynamic_offset: false,

                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<MaterialUniform>() as u64,
                        ),
                    },

                    count: None,
                },
                // Base color texture.
                wgpu::BindGroupLayoutEntry {
                    binding: 1,

                    visibility: wgpu::ShaderStages::FRAGMENT,

                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },

                        view_dimension: wgpu::TextureViewDimension::D2,

                        multisampled: false,
                    },

                    count: None,
                },
                // Base color sampler.
                wgpu::BindGroupLayoutEntry {
                    binding: 2,

                    visibility: wgpu::ShaderStages::FRAGMENT,

                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),

                    count: None,
                },
            ],
        })
    }

    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        material: Material,
        texture: &Arc<GpuTexture>,
        sampler: &Arc<TextureSampler>,
    ) -> Self {
        let uniform = MaterialUniform::new(material);

        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Material Uniform Buffer"),

            contents: bytemuck::bytes_of(&uniform),

            usage: wgpu::BufferUsages::UNIFORM,
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Material Bind Group"),

            layout,

            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,

                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,

                    resource: wgpu::BindingResource::TextureView(texture.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,

                    resource: wgpu::BindingResource::Sampler(sampler.sampler()),
                },
            ],
        });

        Self {
            bind_group,

            _texture: Arc::clone(texture),
            _sampler: Arc::clone(sampler),
        }
    }

    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shading_model_ids_match_shader_contract() {
        assert_eq!(ShadingModel::Unlit as u32, 0);
        assert_eq!(ShadingModel::BlinnPhong as u32, 1);
        assert_eq!(ShadingModel::Toon as u32, 2);
    }

    #[test]
    fn default_material_uses_blinn_phong() {
        let material = Material::default();

        assert_eq!(material.shading_model, ShadingModel::BlinnPhong,);
    }

    #[test]
    fn matte_material_has_no_specular_contribution() {
        assert_eq!(
            Material::MATTE.specular_strength.to_bits(),
            0.0_f32.to_bits(),
        );
    }

    #[test]
    fn unlit_material_uses_unlit_shading() {
        assert_eq!(Material::UNLIT.shading_model, ShadingModel::Unlit,);
    }

    #[test]
    fn toon_material_uses_toon_shading() {
        let uniform = MaterialUniform::new(Material::TOON);

        assert_eq!(uniform.shading_model, ShadingModel::Toon as u32,);

        assert_eq!(uniform.toon_levels, 3);

        assert!(uniform.rim_strength > 0.0);
    }

    #[test]
    fn all_material_presets_are_valid() {
        let materials = [
            Material::default(),
            Material::MATTE,
            Material::PLASTIC,
            Material::GLOSSY,
            Material::METALLIC,
            Material::UNLIT,
            Material::TOON,
        ];

        for material in materials {
            let _ = MaterialUniform::new(material);
        }
    }

    #[test]
    fn material_uniform_clamps_minimum_toon_levels() {
        let material = Material {
            toon_levels: 0,
            ..Material::TOON
        };

        let uniform = MaterialUniform::new(material);

        assert_eq!(uniform.toon_levels, 2);
    }

    #[test]
    fn material_uniform_clamps_maximum_toon_levels() {
        let material = Material {
            toon_levels: 100,
            ..Material::TOON
        };

        let uniform = MaterialUniform::new(material);

        assert_eq!(uniform.toon_levels, 16);
    }

    #[test]
    fn material_uniform_preserves_valid_toon_levels() {
        let material = Material {
            toon_levels: 6,
            ..Material::TOON
        };

        let uniform = MaterialUniform::new(material);

        assert_eq!(uniform.toon_levels, 6);
    }

    #[test]
    #[should_panic(expected = "Shininess")]
    fn material_rejects_zero_shininess() {
        let material = Material {
            shininess: 0.0,
            ..Material::default()
        };

        let _ = MaterialUniform::new(material);
    }

    #[test]
    #[should_panic(expected = "Specular strength")]
    fn material_rejects_negative_specular_strength() {
        let material = Material {
            specular_strength: -0.5,
            ..Material::default()
        };

        let _ = MaterialUniform::new(material);
    }

    #[test]
    #[should_panic(expected = "Rim power")]
    fn material_rejects_invalid_rim_power() {
        let material = Material {
            rim_power: f32::NAN,
            ..Material::TOON
        };

        let _ = MaterialUniform::new(material);
    }
    #[test]
    fn material_uniform_has_expected_size_and_alignment() {
        use std::mem::{align_of, size_of};

        assert_eq!(size_of::<MaterialUniform>(), 48);
        assert_eq!(align_of::<MaterialUniform>(), 16);
    }

    #[test]
    fn material_uniform_has_expected_offsets() {
        use std::mem::offset_of;

        assert_eq!(offset_of!(MaterialUniform, base_color), 0,);

        assert_eq!(offset_of!(MaterialUniform, specular_strength), 12,);

        assert_eq!(offset_of!(MaterialUniform, specular_color), 16,);

        assert_eq!(offset_of!(MaterialUniform, shininess), 28,);

        assert_eq!(offset_of!(MaterialUniform, shading_model), 32,);

        assert_eq!(offset_of!(MaterialUniform, toon_levels), 36,);

        assert_eq!(offset_of!(MaterialUniform, rim_strength), 40,);

        assert_eq!(offset_of!(MaterialUniform, rim_power), 44,);
    }

    #[test]
    fn material_uniform_preserves_shading_model() {
        for material in [Material::UNLIT, Material::default(), Material::TOON] {
            let uniform = MaterialUniform::new(material);

            assert_eq!(uniform.shading_model, material.shading_model as u32,);
        }
    }
}
