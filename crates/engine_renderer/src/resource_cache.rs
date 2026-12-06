use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};

use wgpu::{Device, Queue, TextureFormat};

use crate::{
    error::TextureError,
    sampler::{SamplerConfig, TextureSampler},
    texture::GpuTexture,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum TextureKey {
    File {
        path: PathBuf,
        format: TextureFormat,
    },

    White,
    Checkerboard,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResourceCacheStats {
    pub(crate) texture_hits: u64,
    pub(crate) texture_misses: u64,

    pub(crate) sampler_hits: u64,
    pub(crate) sampler_misses: u64,
}

#[derive(Default)]
pub(crate) struct ResourceCache {
    textures: HashMap<TextureKey, Weak<GpuTexture>>,

    samplers: HashMap<SamplerConfig, Weak<TextureSampler>>,

    stats: ResourceCacheStats,
}

impl ResourceCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }
    fn get_or_create_texture(
        &mut self,
        key: TextureKey,
        create: impl FnOnce() -> Result<GpuTexture, TextureError>,
    ) -> Result<Arc<GpuTexture>, TextureError> {
        // Reuse an existing live texture.
        if let Some(texture) = self.textures.get(&key).and_then(Weak::upgrade) {
            self.stats.texture_hits += 1;

            return Ok(texture);
        }

        // The texture is missing or has expired.
        self.stats.texture_misses += 1;

        let texture = Arc::new(create()?);

        // Store a non-owning reference.
        self.textures.insert(key, Arc::downgrade(&texture));

        Ok(texture)
    }

    pub(crate) fn load_texture(
        &mut self,
        device: &Device,
        queue: &Queue,
        path: impl AsRef<Path>,
        format: TextureFormat,
    ) -> Result<Arc<GpuTexture>, TextureError> {
        let path = path.as_ref();

        // Resolve the canonical file path.
        let canonical_path =
            std::fs::canonicalize(path).map_err(|source| TextureError::ReadImage {
                path: path.to_path_buf(),
                source,
            })?;

        let key = TextureKey::File {
            path: canonical_path.clone(),
            format,
        };

        self.get_or_create_texture(key, || {
            GpuTexture::from_file(device, queue, &canonical_path, format)
        })
    }

    pub(crate) fn white_texture(&mut self, device: &Device, queue: &Queue) -> Arc<GpuTexture> {
        self.get_or_create_texture(TextureKey::White, || Ok(GpuTexture::white(device, queue)))
            .expect("Built-in white texture must be valid")
    }

    pub(crate) fn checkerboard_texture(
        &mut self,
        device: &Device,
        queue: &Queue,
    ) -> Arc<GpuTexture> {
        self.get_or_create_texture(TextureKey::Checkerboard, || {
            Ok(GpuTexture::checkerboard(device, queue))
        })
        .expect("Built-in checkerboard texture must be valid")
    }

    pub(crate) fn get_sampler(
        &mut self,
        device: &Device,
        config: SamplerConfig,
    ) -> Arc<TextureSampler> {
        // Reuse a sampler with an identical configuration.
        if let Some(sampler) = self.samplers.get(&config).and_then(Weak::upgrade) {
            self.stats.sampler_hits += 1;

            return sampler;
        }

        self.stats.sampler_misses += 1;

        let default_config = SamplerConfig {
            address_mode_u: config.address_mode_u,
            address_mode_v: config.address_mode_v,
            ..SamplerConfig::default()
        };

        let sampler = if config == default_config {
            TextureSampler::new(device, config.address_mode_u, config.address_mode_v)
        } else {
            TextureSampler::with_config(device, config)
        };

        let sampler = Arc::new(sampler);

        self.samplers.insert(config, Arc::downgrade(&sampler));

        sampler
    }
    pub(crate) fn collect_unused(&mut self) -> usize {
        let previous_count = self.textures.len() + self.samplers.len();

        self.textures
            .retain(|_, texture| texture.strong_count() > 0);

        self.samplers
            .retain(|_, sampler| sampler.strong_count() > 0);

        let remaining_count = self.textures.len() + self.samplers.len();

        previous_count - remaining_count
    }
    pub(crate) fn stats(&self) -> ResourceCacheStats {
        self.stats
    }

    pub(crate) fn live_texture_count(&self) -> usize {
        self.textures
            .values()
            .filter(|texture| texture.strong_count() > 0)
            .count()
    }

    pub(crate) fn live_sampler_count(&self) -> usize {
        self.samplers
            .values()
            .filter(|sampler| sampler.strong_count() > 0)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn identical_texture_keys_are_deduplicated() {
        let key = TextureKey::File {
            path: PathBuf::from("assets/textures/wall.png"),
            format: TextureFormat::Rgba8UnormSrgb,
        };

        let mut keys = HashSet::new();

        assert!(keys.insert(key.clone()));
        assert!(!keys.insert(key));

        assert_eq!(keys.len(), 1);
    }

    #[test]
    fn texture_format_affects_cache_identity() {
        let path = PathBuf::from("assets/textures/wall.png");

        let linear = TextureKey::File {
            path: path.clone(),
            format: TextureFormat::Rgba8Unorm,
        };

        let srgb = TextureKey::File {
            path,
            format: TextureFormat::Rgba8UnormSrgb,
        };

        assert_ne!(linear, srgb);

        let keys = HashSet::from([linear, srgb]);

        assert_eq!(keys.len(), 2);
    }

    #[test]
    fn different_texture_paths_have_distinct_keys() {
        let first = TextureKey::File {
            path: PathBuf::from("wall.png"),
            format: TextureFormat::Rgba8UnormSrgb,
        };

        let second = TextureKey::File {
            path: PathBuf::from("floor.png"),
            format: TextureFormat::Rgba8UnormSrgb,
        };

        assert_ne!(first, second);
    }

    #[test]
    fn built_in_textures_have_distinct_keys() {
        let file = TextureKey::File {
            path: PathBuf::from("white.png"),
            format: TextureFormat::Rgba8UnormSrgb,
        };

        let keys = HashSet::from([TextureKey::White, TextureKey::Checkerboard, file]);

        assert_eq!(keys.len(), 3);
    }

    #[test]
    fn new_cache_is_empty() {
        let mut cache = ResourceCache::new();

        assert_eq!(cache.live_texture_count(), 0);
        assert_eq!(cache.live_sampler_count(), 0);

        assert_eq!(cache.stats(), ResourceCacheStats::default(),);

        assert_eq!(cache.collect_unused(), 0);
    }
}
