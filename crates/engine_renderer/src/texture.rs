use std::path::Path;
use wgpu::{Device, Queue, TextureFormat, TextureView};

use crate::error::TextureError;
use crate::image_data::ImageData;
use std::borrow::Cow;

use crate::mipmap::{downsample_rgba8, mip_level_count, next_mip_dimensions};
pub(crate) struct GpuTexture {
    view: TextureView,
}

impl GpuTexture {
    pub(crate) fn from_rgba8(
        device: &Device,
        queue: &Queue,
        width: u32,
        height: u32,
        data: &[u8],
        format: TextureFormat,
    ) -> Result<Self, TextureError> {
        let maximum = device.limits().max_texture_dimension_2d;

        // Validate the texture dimensions.
        if width == 0 || height == 0 || width > maximum || height > maximum {
            return Err(TextureError::InvalidDimensions {
                width,
                height,
                maximum,
            });
        }

        // Only RGBA8 formats are currently supported.
        if !matches!(
            format,
            TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
        ) {
            return Err(TextureError::UnsupportedFormat(format));
        }

        // Validate the original image size.
        let bytes_per_row = width.checked_mul(4).ok_or(TextureError::SizeOverflow)?;

        let expected_size = u64::from(bytes_per_row)
            .checked_mul(u64::from(height))
            .ok_or(TextureError::SizeOverflow)?;

        let expected_size =
            usize::try_from(expected_size).map_err(|_| TextureError::SizeOverflow)?;

        if data.len() != expected_size {
            return Err(TextureError::InvalidDataLength {
                expected: expected_size,
                actual: data.len(),
            });
        }

        // Compute the complete mip chain length.
        let mip_count = mip_level_count(width, height);

        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };

        // Allocate all mip levels in a single GPU texture.
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Resonance Color Texture"),

            size,
            mip_level_count: mip_count,
            sample_count: 1,

            dimension: wgpu::TextureDimension::D2,

            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2),

            format,

            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,

            view_formats: &[],
        });

        let srgb = format == TextureFormat::Rgba8UnormSrgb;

        let mut mip_width = width;
        let mut mip_height = height;

        let mut pixels: Cow<'_, [u8]> = Cow::Borrowed(data);

        // Generate and upload every mip level.
        for level in 0..mip_count {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                pixels.as_ref(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(mip_width * 4),
                    rows_per_image: Some(mip_height),
                },
                wgpu::Extent3d {
                    width: mip_width,
                    height: mip_height,
                    depth_or_array_layers: 1,
                },
            );

            // No additional level is needed after the last mip.
            if level + 1 == mip_count {
                break;
            }

            let next_pixels = downsample_rgba8(pixels.as_ref(), mip_width, mip_height, srgb);

            let (next_width, next_height) = next_mip_dimensions(mip_width, mip_height);

            pixels = Cow::Owned(next_pixels);

            mip_width = next_width;
            mip_height = next_height;
        }

        // The default view exposes the complete mip chain.
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        Ok(Self { view })
    }

    pub(crate) fn from_file(
        device: &Device,
        queue: &Queue,
        path: impl AsRef<Path>,
        format: TextureFormat,
    ) -> Result<Self, TextureError> {
        let maximum_dimension = device.limits().max_texture_dimension_2d;

        let image = ImageData::load(path, maximum_dimension)?;

        Self::from_rgba8(
            device,
            queue,
            image.width(),
            image.height(),
            image.pixels(),
            format,
        )
    }

    pub(crate) fn view(&self) -> &TextureView {
        &self.view
    }

    pub(crate) fn checkerboard(device: &Device, queue: &Queue) -> Self {
        const SIZE: u32 = 60;
        const CELL_SIZE: u32 = 10;

        let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);

        for y in 0..SIZE {
            for x in 0..SIZE {
                let cell_x = x / CELL_SIZE;
                let cell_y = y / CELL_SIZE;

                let color = if (cell_x + cell_y).is_multiple_of(2) {
                    [32, 48, 96, 255]
                } else {
                    [240, 200, 80, 255]
                };

                data.extend_from_slice(&color);
            }
        }

        Self::from_rgba8(
            device,
            queue,
            SIZE,
            SIZE,
            &data,
            TextureFormat::Rgba8UnormSrgb,
        )
        .expect("Built-in checkerboard texture must be valid")
    }
    pub(crate) fn white(device: &Device, queue: &Queue) -> Self {
        Self::from_rgba8(
            device,
            queue,
            1,
            1,
            &[255, 255, 255, 255],
            TextureFormat::Rgba8UnormSrgb,
        )
        .expect("Built-in white texture must be valid")
    }
}
