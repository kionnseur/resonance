use wgpu::{AddressMode, Device, FilterMode, MipmapFilterMode, Sampler, SamplerDescriptor};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SamplerConfig {
    pub(crate) address_mode_u: AddressMode,
    pub(crate) address_mode_v: AddressMode,

    pub(crate) mag_filter: FilterMode,
    pub(crate) min_filter: FilterMode,
    pub(crate) mipmap_filter: MipmapFilterMode,

    pub(crate) lod_max_clamp: u32,
}

impl Default for SamplerConfig {
    fn default() -> Self {
        Self {
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,

            mag_filter: FilterMode::Nearest,
            min_filter: FilterMode::Nearest,

            mipmap_filter: MipmapFilterMode::Nearest,

            lod_max_clamp: 32,
        }
    }
}

pub(crate) struct TextureSampler {
    sampler: Sampler,
}

impl TextureSampler {
    pub(crate) fn new(
        device: &Device,
        address_mode_u: AddressMode,
        address_mode_v: AddressMode,
    ) -> Self {
        Self::with_config(
            device,
            SamplerConfig {
                address_mode_u,
                address_mode_v,
                ..SamplerConfig::default()
            },
        )
    }

    pub(crate) fn with_config(device: &Device, config: SamplerConfig) -> Self {
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("Resonance Texture Sampler"),

            address_mode_u: config.address_mode_u,
            address_mode_v: config.address_mode_v,

            address_mode_w: AddressMode::ClampToEdge,

            mag_filter: config.mag_filter,
            min_filter: config.min_filter,

            mipmap_filter: config.mipmap_filter,

            lod_min_clamp: 0.0,
            lod_max_clamp: config.lod_max_clamp as f32,
            ..Default::default()
        });

        Self { sampler }
    }

    pub(crate) fn sampler(&self) -> &Sampler {
        &self.sampler
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn default_sampler_uses_nearest_filtering() {
        let config = SamplerConfig::default();

        assert_eq!(config.address_mode_u, AddressMode::ClampToEdge,);

        assert_eq!(config.address_mode_v, AddressMode::ClampToEdge,);

        assert_eq!(config.mag_filter, FilterMode::Nearest,);

        assert_eq!(config.min_filter, FilterMode::Nearest,);

        assert_eq!(config.mipmap_filter, MipmapFilterMode::Nearest,);

        assert_eq!(config.lod_max_clamp, 32);
    }

    #[test]
    fn identical_sampler_configs_share_the_same_key() {
        let mut keys = HashSet::new();

        let config = SamplerConfig::default();

        assert!(keys.insert(config));
        assert!(!keys.insert(config));

        assert_eq!(keys.len(), 1);
    }

    #[test]
    fn every_sampler_parameter_affects_its_identity() {
        let base = SamplerConfig::default();

        let variants = [
            SamplerConfig {
                address_mode_u: AddressMode::Repeat,
                ..base
            },
            SamplerConfig {
                address_mode_v: AddressMode::Repeat,
                ..base
            },
            SamplerConfig {
                mag_filter: FilterMode::Linear,
                ..base
            },
            SamplerConfig {
                min_filter: FilterMode::Linear,
                ..base
            },
            SamplerConfig {
                mipmap_filter: MipmapFilterMode::Linear,
                ..base
            },
            SamplerConfig {
                lod_max_clamp: 0,
                ..base
            },
        ];

        let mut keys = HashSet::from([base]);

        for config in variants {
            assert_ne!(config, base);
            assert!(keys.insert(config));
        }

        assert_eq!(keys.len(), 7);
    }
}
