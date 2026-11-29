use std::error::Error;
use std::fmt;

#[derive(Debug)]
pub enum RendererError {
    CreateSurface(wgpu::CreateSurfaceError),
    RequestAdapter(wgpu::RequestAdapterError),
    RequestDevice(wgpu::RequestDeviceError),

    UnsupportedSurface,
    SurfaceValidation,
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
        }
    }
}

impl Error for RendererError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::CreateSurface(error) => Some(error),
            Self::RequestAdapter(error) => Some(error),
            Self::RequestDevice(error) => Some(error),

            Self::UnsupportedSurface | Self::SurfaceValidation => None,
        }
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
