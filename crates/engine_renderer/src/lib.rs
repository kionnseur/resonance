mod bounds;
mod camera;
mod demo_scene;
mod depth;
mod error;
mod frustum;
mod geometry;
mod gltf_import;
#[cfg(test)]
mod gpu_resource_tests;
mod image_data;
mod instance_buffer;
mod instance_data;
mod lighting;
mod lod;
mod material;
mod mesh;
mod mesh_data;
mod mipmap;
mod model;
mod outcome;
mod pipeline;
mod procedural;
mod render_batch;
mod render_object;
mod renderer;
mod resource_cache;
mod sampler;
mod screen_size;
mod shader;
mod shadow;
mod shadow_bias;
mod shadow_camera;
mod shadow_debug;
mod shadow_map;
mod shadow_options;
mod shadow_pipeline;
mod stats;
mod surface;
mod texture;
mod transform;
mod uniform;

pub use error::{RendererError, TextureError};
pub use frustum::{Frustum, Plane, Visibility};
pub use model::{ModelId, ModelInstanceId, ModelNode};
pub use outcome::RenderOutcome;
pub use renderer::Renderer;
pub use shadow_bias::{ShadowBias, ShadowBiasError};
pub use shadow_camera::{ShadowCamera, ShadowCameraError, ShadowVolume};
pub use shadow_map::{ShadowBinding, ShadowMap, ShadowUniform};
pub use shadow_options::{ShadowCulling, ShadowFilter};
pub use stats::{
    LodStats, RenderStats, ShadowStats, ShadowTotals, SubmissionPath, SubmissionStats,
    SubmissionTotals, VisibilityStats,
};

#[cfg(test)]
mod chapter6_tests;

#[cfg(test)]
mod chapter8_tests;

#[cfg(test)]
mod chapter9_tests;

#[cfg(test)]
mod chapter10_tests;

#[cfg(test)]
mod chapter11_tests;
