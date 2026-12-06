use std::path::Path;

use crate::error::TextureError;

pub(crate) struct ImageData {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl ImageData {
    pub(crate) fn load(
        path: impl AsRef<Path>,
        maximum_dimension: u32,
    ) -> Result<Self, TextureError> {
        let path = path.as_ref();

        // Open the image file.
        let reader = image::ImageReader::open(path).map_err(|source| TextureError::ReadImage {
            path: path.to_path_buf(),
            source,
        })?;

        // Detect the image format from its contents.
        let mut reader =
            reader
                .with_guessed_format()
                .map_err(|source| TextureError::ReadImage {
                    path: path.to_path_buf(),
                    source,
                })?;

        // Configure decoding limits.
        let mut limits = image::Limits::default();

        limits.max_image_width = Some(maximum_dimension);
        limits.max_image_height = Some(maximum_dimension);
        limits.max_alloc = Some(256 * 1024 * 1024);

        reader.limits(limits);

        // Decode compressed image data.
        let decoded = reader
            .decode()
            .map_err(|source| TextureError::DecodeImage {
                path: path.to_path_buf(),
                source,
            })?;

        // Convert the decoded image into RGBA8.
        let rgba = decoded.into_rgba8();

        let width = rgba.width();
        let height = rgba.height();

        if width == 0 || height == 0 || width > maximum_dimension || height > maximum_dimension {
            return Err(TextureError::InvalidDimensions {
                width,
                height,
                maximum: maximum_dimension,
            });
        }

        Ok(Self {
            width,
            height,
            pixels: rgba.into_raw(),
        })
    }

    pub(crate) fn width(&self) -> u32 {
        self.width
    }

    pub(crate) fn height(&self) -> u32 {
        self.height
    }

    pub(crate) fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}
