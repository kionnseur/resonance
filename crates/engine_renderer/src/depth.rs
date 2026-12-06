use wgpu::{
    Device, Extent3d, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
    TextureView, TextureViewDescriptor,
};

pub(crate) struct DepthBuffer {
    view: TextureView,
    width: u32,
    height: u32,
}

impl DepthBuffer {
    pub(crate) const FORMAT: TextureFormat = TextureFormat::Depth32Float;

    pub(crate) fn new(device: &Device, width: u32, height: u32) -> Self {
        let width = width.max(1);
        let height = height.max(1);

        let texture = device.create_texture(&TextureDescriptor {
            label: Some("Resonance Depth Texture"),

            size: Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },

            mip_level_count: 1,
            texture_binding_view_dimension: None,
            sample_count: 1,

            dimension: TextureDimension::D2,

            format: Self::FORMAT,

            usage: TextureUsages::RENDER_ATTACHMENT,

            view_formats: &[],
        });

        let view = texture.create_view(&TextureViewDescriptor::default());

        Self {
            view,
            width,
            height,
        }
    }

    pub(crate) fn view(&self) -> &TextureView {
        &self.view
    }

    pub(crate) fn resize(&mut self, device: &Device, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }

        if self.width == width && self.height == height {
            return;
        }

        *self = Self::new(device, width, height);
    }
}
