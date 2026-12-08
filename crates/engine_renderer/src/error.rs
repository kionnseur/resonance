use std::error::Error;
use std::fmt;
use std::path::PathBuf;
use wgpu::TextureFormat;

#[derive(Debug)]
pub enum TextureError {
    ReadImage {
        path: PathBuf,
        source: std::io::Error,
    },

    DecodeImage {
        path: PathBuf,
        source: image::ImageError,
    },

    InvalidDimensions {
        width: u32,
        height: u32,
        maximum: u32,
    },

    UnsupportedFormat(TextureFormat),

    SizeOverflow,

    InvalidDataLength {
        expected: usize,
        actual: usize,
    },
}

impl fmt::Display for TextureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadImage { path, source } => {
                write!(f, "Failed to read image '{}': {source}", path.display(),)
            }

            Self::DecodeImage { path, source } => {
                write!(f, "Failed to decode image '{}': {source}", path.display(),)
            }

            Self::InvalidDimensions {
                width,
                height,
                maximum,
            } => {
                write!(
                    f,
                    "Invalid texture dimensions: {width}x{height}, \
                    maximum supported dimension is {maximum}",
                )
            }

            Self::UnsupportedFormat(format) => {
                write!(f, "Unsupported texture format: {format:?}",)
            }

            Self::SizeOverflow => {
                write!(f, "Texture data size overflow")
            }

            Self::InvalidDataLength { expected, actual } => {
                write!(
                    f,
                    "Invalid texture data length: \
                    expected {expected} bytes, got {actual}",
                )
            }
        }
    }
}

impl Error for TextureError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::ReadImage { source, .. } => Some(source),

            Self::DecodeImage { source, .. } => Some(source),

            _ => None,
        }
    }
}

#[derive(Debug)]
pub enum RendererError {
    CreateSurface(wgpu::CreateSurfaceError),
    RequestAdapter(wgpu::RequestAdapterError),
    RequestDevice(wgpu::RequestDeviceError),

    UnsupportedSurface,
    SurfaceValidation,
    Texture(TextureError),
    ShadowCamera(crate::ShadowCameraError),
    ModelImport(String),
    SceneInstance(String),
    Animation(crate::animation::AnimationError),
}

impl fmt::Display for RendererError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CreateSurface(error) => {
                write!(f, "Failed to create surface: {error}")
            }

            Self::RequestAdapter(error) => {
                write!(f, "Failed to request adapter: {error}")
            }

            Self::RequestDevice(error) => {
                write!(f, "Failed to request device: {error}")
            }

            Self::UnsupportedSurface => {
                write!(f, "No supported surface configuration found")
            }

            Self::SurfaceValidation => {
                write!(f, "Surface acquisition validation failed")
            }
            Self::ModelImport(error) => write!(f, "Model import error: {error}"),
            Self::SceneInstance(error) => write!(f, "Scene instance error: {error}"),
            Self::Animation(error) => write!(f, "Animation error: {error}"),
            Self::Texture(error) => {
                write!(f, "Texture error: {error}")
            }
            Self::ShadowCamera(error) => write!(f, "Shadow camera error: {error}"),
        }
    }
}

impl Error for RendererError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::CreateSurface(error) => Some(error),
            Self::RequestAdapter(error) => Some(error),
            Self::RequestDevice(error) => Some(error),
            Self::Texture(error) => Some(error),
            Self::ShadowCamera(error) => Some(error),
            Self::Animation(error) => Some(error),
            Self::UnsupportedSurface
            | Self::SurfaceValidation
            | Self::ModelImport(_)
            | Self::SceneInstance(_) => None,
        }
    }
}
impl From<TextureError> for RendererError {
    fn from(error: TextureError) -> Self {
        Self::Texture(error)
    }
}
impl From<wgpu::CreateSurfaceError> for RendererError {
    fn from(error: wgpu::CreateSurfaceError) -> Self {
        Self::CreateSurface(error)
    }
}

impl From<wgpu::RequestAdapterError> for RendererError {
    fn from(error: wgpu::RequestAdapterError) -> Self {
        Self::RequestAdapter(error)
    }
}

impl From<wgpu::RequestDeviceError> for RendererError {
    fn from(error: wgpu::RequestDeviceError) -> Self {
        Self::RequestDevice(error)
    }
}

impl From<crate::ShadowCameraError> for RendererError {
    fn from(error: crate::ShadowCameraError) -> Self {
        Self::ShadowCamera(error)
    }
}

impl From<crate::animation::AnimationError> for RendererError {
    fn from(error: crate::animation::AnimationError) -> Self {
        Self::Animation(error)
    }
}
