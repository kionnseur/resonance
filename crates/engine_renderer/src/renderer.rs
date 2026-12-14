use crate::animation::{
    AnimationController, AnimationPlayer, ControllerInputs, ImportedAnimation, Pose, Skeleton,
};
use crate::bounds::Aabb;
use crate::camera::Camera;
use crate::demo_scene::create_demo_scene;
use crate::depth::DepthBuffer;
use crate::frustum::{Frustum, Visibility};
use crate::instance_buffer::InstanceBuffer;
use crate::instance_data::InstanceData;
use crate::lighting::{
    AmbientLight, DirectionalLight, LightingBinding, LightingUniform, SceneLighting,
};
use crate::material::MaterialBinding;
use crate::model::{Model, ModelId, ModelInstance, ModelInstanceId, ModelNode};
use crate::render_batch::RenderBatchBuilder;
use crate::render_object::RenderObject;
use crate::resource_cache::ResourceCache;
use crate::sampler::SamplerConfig;
use crate::shadow::{ShadowDrawOptions, ShadowPass};
use crate::uniform::{CameraBinding, CameraUniform, TransformBinding, TransformUniform};

use crate::pipeline::{create_instanced_pipeline, create_mesh_pipeline, create_skinned_pipeline};
use crate::shader::create_mesh_shader;
use glam::{Mat4, Quat, Vec3};
use std::{
    borrow::Borrow,
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};

use crate::RenderOutcome;
use crate::surface::{ResizeAction, resize_action};
use crate::{
    AnimationActivity, LodStats, RenderStats, ShadowBias, ShadowBinding, ShadowCamera,
    ShadowCulling, ShadowFilter, ShadowMap, ShadowStats, ShadowVolume, SkinningStats,
    SubmissionPath, SubmissionStats, VisibilityStats,
};
use std::sync::Arc;
use wgpu::CurrentSurfaceTexture;

use wgpu::{Adapter, Device, Queue, Surface};
use winit::window::Window;

use crate::RendererError;
use wgpu::{PresentMode, SurfaceConfiguration};
// const DEMO_TEXTURE_PATH: Option<&str> = None;
const DEMO_TEXTURE_PATH: Option<&str> = Some("assets/textures/uv_test.png");
const DEMO_ADDRESS_MODE_U: wgpu::AddressMode = wgpu::AddressMode::Repeat;

const DEMO_ADDRESS_MODE_V: wgpu::AddressMode = wgpu::AddressMode::Repeat;
const DEMO_MAG_FILTER: wgpu::FilterMode = wgpu::FilterMode::Linear;

const DEMO_MIN_FILTER: wgpu::FilterMode = wgpu::FilterMode::Linear;
const DEMO_MIPMAP_FILTER: wgpu::MipmapFilterMode = wgpu::MipmapFilterMode::Linear;

const DEMO_USE_MIPMAPS: bool = true;
pub struct Renderer {
    instance: wgpu::Instance,
    window: Arc<Window>,

    surface: Surface<'static>,
    adapter: Adapter,
    device: Device,
    queue: Queue,

    mesh_shader: wgpu::ShaderModule,
    mesh_pipeline: wgpu::RenderPipeline,
    instanced_pipeline: Option<wgpu::RenderPipeline>,
    skin_pipeline: Option<wgpu::RenderPipeline>,
    skin_shader: Option<wgpu::ShaderModule>,
    skin_layout: Option<wgpu::BindGroupLayout>,
    camera_layout: Option<wgpu::BindGroupLayout>,
    camera_binding: Option<CameraBinding>,
    instancing_enabled: bool,
    lod_enabled: bool,
    shadows_enabled: bool,
    shadow_bias: ShadowBias,
    shadow_filter: ShadowFilter,
    shadow_culling: ShadowCulling,
    shadow_lod_enabled: bool,
    shadow_pass: Option<ShadowPass>,
    disabled_shadows: ShadowBinding,
    shadow_debug: bool,
    shadow_debug_pipeline: wgpu::RenderPipeline,

    camera: Camera,
    depth_buffer: DepthBuffer,

    transform_layout: wgpu::BindGroupLayout,
    lighting_layout: wgpu::BindGroupLayout,
    lighting_binding: LightingBinding,
    scene_lighting: SceneLighting,
    material_layout: wgpu::BindGroupLayout,

    objects: Vec<RenderObject>,
    models: BTreeMap<ModelId, Arc<Model>>,
    instances: BTreeMap<ModelInstanceId, ModelInstance>,
    next_model_id: u64,
    next_instance_id: u64,

    config: SurfaceConfiguration,
    surface_ready: bool,
    frustum_culling_enabled: bool,
    hierarchical_culling_enabled: bool,
    stats: RenderStats,
    batch_builder: RenderBatchBuilder,
    instance_buffer: InstanceBuffer,
    resource_cache: ResourceCache,
}

impl Renderer {
    pub async fn new(window: Arc<Window>) -> Result<Self, RendererError> {
        Self::with_legacy_demo(window, true).await
    }

    /// Start with no built-in objects; the client supplies the extracted scene.
    pub async fn new_empty(window: Arc<Window>) -> Result<Self, RendererError> {
        Self::with_legacy_demo(window, false).await
    }

    async fn with_legacy_demo(
        window: Arc<Window>,
        legacy_demo: bool,
    ) -> Result<Self, RendererError> {
        // 1. Initialize graphics backends.
        let instance = wgpu::Instance::default();

        // 2. Create the presentation surface.
        let size = window.inner_size();
        let surface = instance.create_surface(Arc::clone(&window))?;

        // 3. Select a compatible graphics adapter.
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                apply_limit_buckets: false,
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await?;

        // 4. Request the logical device and queue.
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("Resonance Graphics Device"),

                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),

                ..Default::default()
            })
            .await?;

        let mesh_shader = create_mesh_shader(&device);

        let config = Self::create_surface_config(&surface, &adapter, size.width, size.height)?;

        let depth_buffer = DepthBuffer::new(&device, config.width, config.height);

        let surface_ready = size.width > 0 && size.height > 0;

        let transform_layout = TransformBinding::create_layout(&device);

        let lighting_layout = LightingBinding::create_layout(&device);

        let scene_lighting = SceneLighting {
            ambient: AmbientLight {
                color: [1.0, 1.0, 1.0],
                intensity: 0.3,
            },

            directional: DirectionalLight::new([-1.0, -2.0, -1.0], [1.0, 1.0, 1.0], 0.7),
        };

        let material_layout = MaterialBinding::create_layout(&device);

        // Initialize the renderer resource cache.
        let mut resource_cache = ResourceCache::new();

        // Configure material texture sampling.
        let sampler_config = SamplerConfig {
            address_mode_u: DEMO_ADDRESS_MODE_U,
            address_mode_v: DEMO_ADDRESS_MODE_V,

            mag_filter: DEMO_MAG_FILTER,
            min_filter: DEMO_MIN_FILTER,

            mipmap_filter: DEMO_MIPMAP_FILTER,

            lod_max_clamp: if DEMO_USE_MIPMAPS { 32 } else { 0 },
        };

        // Create the scene using shared resources.
        let (objects, demo_model) = if legacy_demo {
            let (objects, model) = create_demo_scene(
                &device,
                &queue,
                &transform_layout,
                &material_layout,
                &mut resource_cache,
                DEMO_TEXTURE_PATH,
                sampler_config,
            )?;
            (objects, Some(model))
        } else {
            (Vec::new(), None)
        };

        let disabled_shadows = ShadowBinding::disabled(&device, &queue)?;

        let shadow_debug_pipeline = crate::shadow_debug::create_pipeline(
            &device,
            config.format,
            disabled_shadows.sampling_layout(),
        );
        // Create the mesh pipeline.
        let mesh_pipeline = create_mesh_pipeline(
            &device,
            &mesh_shader,
            config.format,
            &transform_layout,
            &lighting_layout,
            &material_layout,
            disabled_shadows.sampling_layout(),
        );

        let skin_layout = (crate::skinning::supported(&device.limits())
            && adapter
                .get_downlevel_capabilities()
                .flags
                .contains(wgpu::DownlevelFlags::VERTEX_STORAGE))
        .then(|| crate::skinning::create_layout(&device));
        let skin_shader = skin_layout
            .as_ref()
            .map(|_| crate::shader::create_skin_shader(&device));
        let skin_pipeline =
            skin_layout
                .as_ref()
                .zip(skin_shader.as_ref())
                .map(|(layout, shader)| {
                    create_skinned_pipeline(
                        &device,
                        shader,
                        config.format,
                        [
                            layout,
                            &lighting_layout,
                            &material_layout,
                            disabled_shadows.sampling_layout(),
                        ],
                    )
                });

        let camera_layout = InstanceData::is_supported(&device.limits())
            .then(|| CameraUniform::create_layout(&device));
        let instanced_pipeline = camera_layout.as_ref().map(|layout| {
            create_instanced_pipeline(
                &device,
                &mesh_shader,
                config.format,
                layout,
                &lighting_layout,
                &material_layout,
                disabled_shadows.sampling_layout(),
            )
        });

        let camera_binding = camera_layout
            .as_ref()
            .map(|layout| CameraBinding::new(&device, layout));

        if surface_ready {
            surface.configure(&device, &config);
        }
        let lighting_binding = LightingBinding::new(&device, &lighting_layout, scene_lighting);

        // 5. Build the renderer.
        let mut renderer = Self {
            camera: Camera::new(),
            instance,
            window,
            surface,
            adapter,
            device,
            queue,
            mesh_shader,
            mesh_pipeline,
            instanced_pipeline,
            skin_pipeline,
            skin_shader,
            skin_layout,
            camera_layout,
            camera_binding,
            instancing_enabled: true,
            lod_enabled: true,
            shadows_enabled: false,
            shadow_bias: ShadowBias::default(),
            shadow_filter: ShadowFilter::default(),
            shadow_culling: ShadowCulling::default(),
            shadow_lod_enabled: true,
            shadow_pass: None,
            disabled_shadows,
            shadow_debug: false,
            shadow_debug_pipeline,
            transform_layout,
            lighting_layout,
            lighting_binding,
            scene_lighting,
            material_layout,
            objects,
            models: BTreeMap::new(),
            instances: BTreeMap::new(),
            next_model_id: 0,
            next_instance_id: 0,
            config,
            surface_ready,
            frustum_culling_enabled: true,
            hierarchical_culling_enabled: true,
            stats: RenderStats::default(),
            batch_builder: RenderBatchBuilder::default(),
            instance_buffer: InstanceBuffer::default(),
            depth_buffer,
            resource_cache,
        };
        if let Some(demo_model) = demo_model {
            let model = renderer.register_model(demo_model)?;
            for translation in [Vec3::new(0.0, 0.9, 0.0), Vec3::new(-1.6, 0.5, -1.8)] {
                let root = Mat4::from_scale_rotation_translation(
                    Vec3::splat(0.65),
                    Quat::IDENTITY,
                    translation,
                );
                renderer.spawn_model_instance(model, root)?;
            }
        }
        Ok(renderer)
    }

    fn register_model(&mut self, model: Arc<Model>) -> Result<ModelId, RendererError> {
        let id = ModelId(self.next_model_id);
        self.next_model_id = self
            .next_model_id
            .checked_add(1)
            .ok_or_else(|| RendererError::SceneInstance("Model ID space exhausted".into()))?;
        self.models.insert(id, model);
        Ok(id)
    }

    /// Load a model on this renderer's device. Reuse its ID for subsequent instances.
    pub fn load_model(&mut self, path: &Path) -> Result<ModelId, RendererError> {
        let model = crate::gltf_import::load(
            &self.device,
            &self.queue,
            &self.material_layout,
            &mut self.resource_cache,
            path,
        )?;
        self.register_model(Arc::new(model))
    }

    /// Load a self-contained document GLB without resolving external URIs or
    /// reusing path-keyed resources from another revision.
    pub fn load_document_model(&mut self, path: &Path) -> Result<ModelId, RendererError> {
        let model = crate::gltf_import::load_document(
            &self.device,
            &self.queue,
            &self.material_layout,
            path,
        )?;
        self.register_model(Arc::new(model))
    }

    /// Register the built-in procedural composite used by the performance demo.
    pub fn load_performance_model(&mut self) -> Result<ModelId, RendererError> {
        let model = crate::demo_scene::create_performance_model(
            &self.device,
            &self.queue,
            &self.material_layout,
            &mut self.resource_cache,
        );
        self.register_model(Arc::new(model))
    }

    /// Internal box resource for the client-only animation demonstration.
    pub(crate) fn load_animation_demo_box(
        &mut self,
        marker: bool,
    ) -> Result<ModelId, RendererError> {
        let model = crate::demo_scene::create_animation_demo_box(
            &self.device,
            &self.queue,
            &self.material_layout,
            &mut self.resource_cache,
            marker,
        );
        self.register_model(Arc::new(model))
    }

    pub(crate) fn set_demo_marker(&mut self, id: ModelInstanceId) {
        if let Some(instance) = self.instances.get_mut(&id) {
            instance.casts_shadows = false;
        }
    }

    pub(crate) fn animation_demo_bounds(&self, id: ModelInstanceId) -> Option<Aabb> {
        self.instances.get(&id)?.world_aabb()
    }

    /// Spawn a client-side shadow demonstration without changing simulation state.
    pub fn spawn_shadow_demo(&mut self) -> Result<ModelInstanceId, RendererError> {
        let model = crate::demo_scene::create_shadow_demo(
            &self.device,
            &self.queue,
            &self.material_layout,
            &mut self.resource_cache,
        );
        let id = self.register_model(Arc::new(model))?;
        let result = self.spawn_model_instance(id, Mat4::IDENTITY);
        self.unload_model(id);
        result
    }

    pub fn model_nodes(&self, model: ModelId) -> Option<&[ModelNode]> {
        self.models.get(&model).map(|model| model.nodes())
    }

    /// Share the immutable hierarchy with an independent CPU pose or skin.
    pub fn model_skeleton(&self, model: ModelId) -> Option<Arc<Skeleton>> {
        self.models
            .get(&model)
            .map(|model| Arc::clone(model.skeleton()))
    }

    /// Imported clips, skin mappings and CPU influence streams, if this is a glTF model.
    pub fn model_animation(&self, model: ModelId) -> Option<Arc<ImportedAnimation>> {
        self.models.get(&model)?.imported_animation().cloned()
    }

    /// Borrow the current model-space pose of a live instance.
    pub fn instance_pose(&self, id: ModelInstanceId) -> Option<&Pose> {
        self.instances.get(&id).map(ModelInstance::pose)
    }

    /// Read the controller owned by a live instance, if one is attached.
    pub fn instance_controller(&self, id: ModelInstanceId) -> Option<&AnimationController> {
        self.instances.get(&id)?.controller()
    }

    /// Transfer one controller to one instance, applying its initial pose.
    /// Manual pose and legacy player writes are rejected until explicit detach.
    /// The passed controller is consumed, including on failure.
    pub fn attach_instance_controller(
        &mut self,
        id: ModelInstanceId,
        controller: AnimationController,
    ) -> Result<(), RendererError> {
        let instance = self
            .instances
            .get_mut(&id)
            .ok_or_else(|| RendererError::SceneInstance("Unknown instance ID".into()))?;
        instance.attach_controller(controller)?;
        self.stats
            .record_skinning_bounds(instance.take_bounds_work());
        Ok(())
    }

    /// Relinquish controller authority without resetting the current pose.
    /// An existing instance without a controller returns None.
    pub fn detach_instance_controller(
        &mut self,
        id: ModelInstanceId,
    ) -> Result<Option<AnimationController>, RendererError> {
        let instance = self
            .instances
            .get_mut(&id)
            .ok_or_else(|| RendererError::SceneInstance("Unknown instance ID".into()))?;
        Ok(instance.detach_controller())
    }

    /// Apply a batch of inputs and evaluate exactly one controller update.
    /// Call from the fixed client update. The renderer never advances a
    /// controller from a render pass. Failure leaves the previous instance and
    /// controller untouched, including input values and pending triggers.
    /// Inputs supplied only in a failed batch must be submitted again by the caller.
    pub fn advance_instance_controller(
        &mut self,
        id: ModelInstanceId,
        delta: Duration,
        inputs: ControllerInputs<'_>,
    ) -> Result<(), RendererError> {
        let start = Instant::now();
        let result = if let Some(instance) = self.instances.get_mut(&id) {
            let result = instance.advance_controller(delta, inputs);
            if result.is_ok() {
                self.stats
                    .record_skinning_bounds(instance.take_bounds_work());
            }
            result
        } else {
            Err(RendererError::SceneInstance("Unknown instance ID".into()))
        };
        self.stats
            .record_animation(result.as_ref().ok().copied(), start.elapsed());
        result.map(|_| ())
    }

    /// Apply a complete pose atomically, retaining meshes, bindings and LOD history.
    /// A pose must belong to this model's exact shared skeleton. An attached
    /// controller is the sole pose authority until explicitly detached.
    pub fn set_instance_pose(
        &mut self,
        id: ModelInstanceId,
        pose: Pose,
    ) -> Result<(), RendererError> {
        let instance = self
            .instances
            .get_mut(&id)
            .ok_or_else(|| RendererError::SceneInstance("Unknown instance ID".into()))?;
        instance.set_pose(pose)?;
        self.stats
            .record_skinning_bounds(instance.take_bounds_work());
        Ok(())
    }

    /// Advance a caller-owned animation clock and apply its pose together.
    /// Call once per client update, not once per render pass.
    pub fn advance_instance_animation(
        &mut self,
        id: ModelInstanceId,
        player: &mut AnimationPlayer,
        delta: Duration,
    ) -> Result<(), RendererError> {
        let instance = self
            .instances
            .get_mut(&id)
            .ok_or_else(|| RendererError::SceneInstance("Unknown instance ID".into()))?;
        instance.update_animation(player, |candidate| candidate.advance(delta))?;
        self.stats
            .record_skinning_bounds(instance.take_bounds_work());
        Ok(())
    }

    /// Seek and apply the pose without committing a failed clock update.
    pub fn seek_instance_animation(
        &mut self,
        id: ModelInstanceId,
        player: &mut AnimationPlayer,
        seconds: f64,
    ) -> Result<(), RendererError> {
        let instance = self
            .instances
            .get_mut(&id)
            .ok_or_else(|| RendererError::SceneInstance("Unknown instance ID".into()))?;
        instance.update_animation(player, |candidate| candidate.seek(seconds))?;
        self.stats
            .record_skinning_bounds(instance.take_bounds_work());
        Ok(())
    }

    /// Remove the resource registration. Existing instances keep their Arc alive.
    pub fn unload_model(&mut self, model: ModelId) -> bool {
        self.models.remove(&model).is_some()
    }

    pub fn spawn_model_instance(
        &mut self,
        model: ModelId,
        root: Mat4,
    ) -> Result<ModelInstanceId, RendererError> {
        let model = self
            .models
            .get(&model)
            .ok_or_else(|| RendererError::SceneInstance("Unknown model ID".into()))?;
        let next = self
            .next_instance_id
            .checked_add(1)
            .ok_or_else(|| RendererError::SceneInstance("Instance ID space exhausted".into()))?;
        let mut instance = if model
            .imported_animation()
            .is_some_and(|data| data.has_skinning())
        {
            ModelInstance::with_skin_layout(
                &self.device,
                &self.transform_layout,
                self.skin_layout.as_ref(),
                Arc::clone(model),
                root,
            )?
        } else {
            ModelInstance::new(
                &self.device,
                &self.transform_layout,
                Arc::clone(model),
                root,
            )?
        };
        let id = ModelInstanceId(self.next_instance_id);
        self.stats
            .record_skinning_bounds(instance.take_bounds_work());
        self.instances.insert(id, instance);
        self.next_instance_id = next;
        Ok(id)
    }

    /// Whether this device can render skinned models with the main pipeline.
    pub fn supports_gpu_skinning(&self) -> bool {
        self.skin_pipeline.is_some()
    }

    /// Update the affine world matrix without recreating GPU resources.
    pub fn set_instance_transform(
        &mut self,
        id: ModelInstanceId,
        root: Mat4,
    ) -> Result<(), RendererError> {
        let instance = self
            .instances
            .get_mut(&id)
            .ok_or_else(|| RendererError::SceneInstance("Unknown instance ID".into()))?;
        instance.set_root(root)?;
        self.stats
            .record_skinning_bounds(instance.take_bounds_work());
        Ok(())
    }

    /// Replace the local pose of a node in just this instance.
    pub fn set_instance_node_transform(
        &mut self,
        id: ModelInstanceId,
        node: usize,
        local: Mat4,
    ) -> Result<(), RendererError> {
        let instance = self
            .instances
            .get_mut(&id)
            .ok_or_else(|| RendererError::SceneInstance("Unknown instance ID".into()))?;
        instance.set_node_local(node, local)?;
        self.stats
            .record_skinning_bounds(instance.take_bounds_work());
        Ok(())
    }

    pub fn despawn_model_instance(&mut self, id: ModelInstanceId) -> bool {
        self.instances.remove(&id).is_some()
    }

    /// Inspect live controllers without advancing or sampling any animation.
    pub fn animation_activity(&self) -> AnimationActivity {
        let mut activity = AnimationActivity::default();
        for controller in self
            .instances
            .values()
            .filter_map(ModelInstance::controller)
        {
            let animation = controller.animation();
            activity.controllers += 1;
            activity.crossfades += u64::from(animation.is_transitioning());
            activity.snapshots += u64::from(animation.uses_snapshot());
            activity.frozen += u64::from(animation.is_paused() || animation.speed() == 0.0);
        }
        activity
    }

    pub fn model_instance_count(&self) -> usize {
        self.instances.len()
    }

    /// Number of primitives with valid world bounds, and total primitives.
    pub fn world_bounds_counts(&self) -> (usize, usize) {
        self.render_objects()
            .fold((0, 0), |(valid, total), object| {
                (
                    valid + usize::from(object.world_bounds().is_some()),
                    total + 1,
                )
            })
    }

    /// Number of model instances with complete world AABBs, and total instances.
    /// Empty instances or instances with unavailable primitive bounds are excluded
    /// from the valid count.
    pub fn model_bounds_counts(&self) -> (usize, usize) {
        let valid = self
            .instances
            .values()
            .filter(|instance| instance.world_aabb().is_some())
            .count();
        (valid, self.instances.len())
    }

    /// Inspect the projected size of one persistent model primitive in pixels.
    /// Returns None for an unknown instance, invalid primitive index, missing
    /// bounds, unavailable surface, or unreliable projection. No GPU work or
    /// LOD state changes are performed; the primitive need not be visible.
    pub fn preview_primitive_projected_size(
        &self,
        id: ModelInstanceId,
        primitive_index: usize,
    ) -> Option<f64> {
        if !self.surface_ready {
            return None;
        }
        let bounds = self
            .instances
            .get(&id)?
            .objects()
            .get(primitive_index)?
            .world_bounds()?;
        crate::screen_size::projected_size(
            bounds.aabb,
            self.camera
                .view_projection_matrix(self.config.width, self.config.height),
            self.config.width,
            self.config.height,
        )
    }

    /// Explicitly advance the selection history of a persistent primitive.
    /// Returns None for an unavailable surface or an unknown primitive.
    /// Unlike preview_primitive_projected_size, this method changes LOD history.
    /// This explicit diagnostic evaluation is independent of the frame LOD switch.
    pub fn evaluate_primitive_lod(
        &mut self,
        id: ModelInstanceId,
        primitive_index: usize,
    ) -> Option<usize> {
        if !self.surface_ready {
            return None;
        }
        let width = self.config.width;
        let height = self.config.height;
        let view_projection = self.camera.view_projection_matrix(width, height);
        let object = self
            .instances
            .get_mut(&id)?
            .objects_mut()
            .get_mut(primitive_index)?;
        Some(object.evaluate_lod(view_projection, width, height))
    }

    fn render_objects(&self) -> impl Iterator<Item = &RenderObject> {
        self.objects
            .iter()
            .chain(self.instances.values().flat_map(ModelInstance::objects))
    }

    /// Enable or disable camera frustum culling for subsequent frames.
    /// This does not change the lifetime of scene objects or their resources.
    pub fn set_frustum_culling_enabled(&mut self, enabled: bool) {
        self.frustum_culling_enabled = enabled;
    }

    /// Whether camera frustum culling is enabled.
    #[must_use]
    pub fn frustum_culling_enabled(&self) -> bool {
        self.frustum_culling_enabled
    }

    /// Enable aggregate model tests when frustum culling is active.
    /// Disabling this option retains per-primitive culling for comparisons.
    pub fn set_hierarchical_culling_enabled(&mut self, enabled: bool) {
        self.hierarchical_culling_enabled = enabled;
    }

    /// Whether aggregate model tests are enabled.
    #[must_use]
    pub fn hierarchical_culling_enabled(&self) -> bool {
        self.hierarchical_culling_enabled
    }

    /// Request instancing when available; otherwise use the reference path.
    pub fn set_instancing_enabled(&mut self, enabled: bool) {
        self.instancing_enabled = enabled;
    }

    /// Return the requested mode, not the effective path of the last frame.
    pub fn instancing_enabled(&self) -> bool {
        self.instancing_enabled
    }

    /// Enable LOD selection for subsequent frames. Disabling draws reference
    /// geometry and preserves selection history until LOD is enabled again.
    pub fn set_lod_enabled(&mut self, enabled: bool) {
        self.lod_enabled = enabled;
    }

    /// Whether automatic LOD selection is requested.
    pub fn lod_enabled(&self) -> bool {
        self.lod_enabled
    }

    /// Prepare a CPU-only static batch preview using the current camera and culling mode.
    /// Skinned primitives use individual draws and are excluded.
    /// Predict LOD choices without advancing persistent selection history.
    /// Returns (batch count, instance count), or None if draw ranges overflow.
    /// Does not submit GPU work or change the recorded frame statistics.
    pub fn preview_render_batches(&mut self) -> Option<(usize, usize)> {
        let view_projection = self
            .camera
            .view_projection_matrix(self.config.width, self.config.height);
        let frustum = if self.frustum_culling_enabled {
            Frustum::from_view_projection(view_projection)
        } else {
            None
        };
        let mut stats = VisibilityStats::default();
        let selected: Vec<_> = select_render_objects(
            self.objects.iter(),
            self.instances
                .values()
                .map(|instance| (instance.world_aabb(), instance.objects().iter())),
            self.hierarchical_culling_enabled,
            frustum.as_ref(),
            &mut stats,
        )
        .into_iter()
        .filter(|object| !object.is_skinned())
        .map(|object| {
            let level = if self.lod_enabled {
                object.preview_lod(view_projection, self.config.width, self.config.height)
            } else {
                0
            };
            object.selected(level)
        })
        .collect();
        if !self.batch_builder.rebuild(&selected) {
            return None;
        }
        Some((
            self.batch_builder.batches().len(),
            self.batch_builder.instances().len(),
        ))
    }

    /// Prepare and schedule an instance upload without drawing or submitting.
    /// Returns (batch count, instance count, capacity in instances, uploaded bytes).
    /// A later queue submission flushes the scheduled write. Frame statistics
    /// and persistent LOD history are unchanged.
    pub fn preview_instance_upload(&mut self) -> Option<(usize, usize, u64, u64)> {
        let (batches, instances) = self.preview_render_batches()?;
        let bytes = self.instance_buffer.upload(
            &self.device,
            &self.queue,
            self.batch_builder.instances(),
        )?;
        Some((batches, instances, self.instance_buffer.capacity(), bytes))
    }

    pub fn surface(&self) -> &Surface<'static> {
        &self.surface
    }
    pub fn set_ambient_light(&mut self, color: [f32; 3], intensity: f32) {
        assert!(
            color
                .iter()
                .all(|component| { component.is_finite() && (0.0..=1.0).contains(component) }),
            "Ambient color components must be finite and in [0, 1]"
        );

        assert!(
            intensity.is_finite() && intensity >= 0.0,
            "Ambient intensity must be finite and non-negative"
        );

        self.scene_lighting.ambient = AmbientLight { color, intensity };
    }

    pub fn set_directional_light(&mut self, direction: [f32; 3], color: [f32; 3], intensity: f32) {
        self.scene_lighting.directional = DirectionalLight::new(direction, color, intensity);
    }
    /// Configure and enable directional depth rendering. Invalid CPU settings
    /// leave the previous configuration untouched. No main pipeline is rebuilt.
    pub fn configure_shadows(
        &mut self,
        volume: ShadowVolume,
        resolution: u32,
    ) -> Result<(), RendererError> {
        let direction = Vec3::from_array(self.scene_lighting.directional.direction);
        let camera = ShadowCamera::new(direction, volume)?;
        if let Some(shadows) = &mut self.shadow_pass {
            shadows.binding.resize(&self.device, resolution)?;
            shadows.volume = volume;
        } else {
            self.shadow_pass = Some(ShadowPass::new(
                &self.device,
                &camera,
                resolution,
                self.disabled_shadows.sampling_layout(),
                self.skin_layout.as_ref(),
                self.shadow_bias,
            )?);
        }
        self.shadows_enabled = true;
        Ok(())
    }

    /// Allocate lazily on first enable. Disabling retains reusable resources.
    pub fn set_shadows_enabled(&mut self, enabled: bool) -> Result<(), RendererError> {
        if enabled && self.shadow_pass.is_none() {
            let volume = ShadowVolume::new(Vec3::ZERO, 40.0, 40.0, 1.0, 60.0)?;
            return self.configure_shadows(volume, ShadowMap::DEFAULT_RESOLUTION);
        }
        self.shadows_enabled = enabled;
        Ok(())
    }

    pub fn shadows_enabled(&self) -> bool {
        self.shadows_enabled
    }

    /// Set validated bias values without enabling shadows or resizing their map.
    /// Rasterizer changes rebuild only the already allocated shadow pipelines.
    pub fn set_shadow_bias(&mut self, bias: ShadowBias) {
        if let Some(shadows) = &mut self.shadow_pass {
            shadows.set_bias(&self.device, bias);
        }
        self.shadow_bias = bias;
    }

    #[must_use]
    pub fn shadow_bias(&self) -> ShadowBias {
        self.shadow_bias
    }

    /// Select hard shadows or PCF without recreating GPU resources.
    pub fn set_shadow_filter(&mut self, filter: ShadowFilter) {
        self.shadow_filter = filter;
    }

    #[must_use]
    pub fn shadow_filter(&self) -> ShadowFilter {
        self.shadow_filter
    }

    /// Select caster culling independently of the main camera's settings.
    pub fn set_shadow_culling(&mut self, culling: ShadowCulling) {
        self.shadow_culling = culling;
    }

    #[must_use]
    pub fn shadow_culling(&self) -> ShadowCulling {
        self.shadow_culling
    }

    /// Disabled forces reference geometry for every shadow caster.
    pub fn set_shadow_lod_enabled(&mut self, enabled: bool) {
        self.shadow_lod_enabled = enabled;
    }

    #[must_use]
    pub fn shadow_lod_enabled(&self) -> bool {
        self.shadow_lod_enabled
    }

    /// Display the real depth map after the main pass when shadows are active.
    pub fn set_shadow_debug(&mut self, enabled: bool) {
        self.shadow_debug = enabled;
    }

    pub fn shadow_debug(&self) -> bool {
        self.shadow_debug
    }

    /// Contents may be stale until a successful enabled frame is submitted.
    pub fn shadow_map(&self) -> Option<&ShadowMap> {
        self.shadow_pass.as_ref().map(|pass| pass.binding.map())
    }

    fn reconfigure_surface(&mut self) {
        let size = self.window.inner_size();

        if size.width == 0 || size.height == 0 {
            self.surface_ready = false;
            return;
        }

        self.config.width = size.width;
        self.config.height = size.height;

        self.surface.configure(&self.device, &self.config);

        self.depth_buffer
            .resize(&self.device, self.config.width, self.config.height);

        self.surface_ready = true;
    }
    fn recreate_surface(&mut self) -> Result<(), RendererError> {
        self.surface_ready = false;

        let size = self.window.inner_size();

        let surface = self.instance.create_surface(Arc::clone(&self.window))?;

        let config = Self::create_surface_config(&surface, &self.adapter, size.width, size.height)?;

        let surface_ready = size.width > 0 && size.height > 0;

        // Rebuild the pipeline only if the target format changes.
        let new_pipeline = if config.format != self.config.format {
            Some(create_mesh_pipeline(
                &self.device,
                &self.mesh_shader,
                config.format,
                &self.transform_layout,
                &self.lighting_layout,
                &self.material_layout,
                self.disabled_shadows.sampling_layout(),
            ))
        } else {
            None
        };

        if surface_ready {
            surface.configure(&self.device, &config);
        }

        self.surface = surface;
        self.config = config;
        self.depth_buffer
            .resize(&self.device, self.config.width, self.config.height);
        if let Some(pipeline) = new_pipeline {
            self.mesh_pipeline = pipeline;
            self.skin_pipeline = self
                .skin_layout
                .as_ref()
                .zip(self.skin_shader.as_ref())
                .map(|(layout, shader)| {
                    create_skinned_pipeline(
                        &self.device,
                        shader,
                        self.config.format,
                        [
                            layout,
                            &self.lighting_layout,
                            &self.material_layout,
                            self.disabled_shadows.sampling_layout(),
                        ],
                    )
                });
            self.shadow_debug_pipeline = crate::shadow_debug::create_pipeline(
                &self.device,
                self.config.format,
                self.disabled_shadows.sampling_layout(),
            );
            self.instanced_pipeline = self.camera_layout.as_ref().map(|layout| {
                create_instanced_pipeline(
                    &self.device,
                    &self.mesh_shader,
                    self.config.format,
                    layout,
                    &self.lighting_layout,
                    &self.material_layout,
                    self.disabled_shadows.sampling_layout(),
                )
            });
        }

        self.surface_ready = surface_ready;

        Ok(())
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        let action = resize_action(
            self.config.width,
            self.config.height,
            width,
            height,
            self.surface_ready,
        );

        match action {
            ResizeAction::Suspend => {
                self.surface_ready = false;
            }

            ResizeAction::Unchanged => {}

            ResizeAction::Reconfigure => {
                self.config.width = width;
                self.config.height = height;

                self.surface.configure(&self.device, &self.config);

                self.depth_buffer.resize(&self.device, width, height);

                self.surface_ready = true;
            }
        }
    }
    pub fn adapter(&self) -> &Adapter {
        &self.adapter
    }

    /// Whether the device limits support the instanced vertex layout.
    /// This does not imply that the instanced pipeline has been created.
    pub fn supports_instancing_layout(&self) -> bool {
        InstanceData::is_supported(&self.device.limits())
    }

    /// Whether an instanced pipeline is stored for the current surface format.
    /// GPU validation is independent of this diagnostic.
    pub fn has_instanced_pipeline(&self) -> bool {
        self.instanced_pipeline.is_some()
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    pub fn queue(&self) -> &Queue {
        &self.queue
    }
    fn create_surface_config(
        surface: &Surface<'static>,
        adapter: &Adapter,
        width: u32,
        height: u32,
    ) -> Result<SurfaceConfiguration, RendererError> {
        let capabilities = surface.get_capabilities(adapter);

        let mut config = surface
            .get_default_config(adapter, width.max(1), height.max(1))
            .ok_or(RendererError::UnsupportedSurface)?;

        if let Some(format) = capabilities
            .formats
            .iter()
            .copied()
            .find(|format| format.has_srgb_suffix())
        {
            config.format = format;
        }

        config.present_mode = PresentMode::Fifo;
        config.desired_maximum_frame_latency = 2;

        Ok(config)
    }
    pub fn print_info(&self) {
        let info = self.adapter.get_info();
        let limits = self.device.limits();

        println!();
        println!("========== GPU INFORMATION ==========");

        println!("Name: {}", info.name);
        println!("Backend: {:?}", info.backend);
        println!("Device type: {:?}", info.device_type);

        println!("Driver: {}", info.driver);
        println!("Driver info: {}", info.driver_info);

        println!("Vendor ID: {:#06x}", info.vendor);
        println!("Device ID: {:#06x}", info.device);

        println!(
            "Max texture dimension 2D: {}",
            limits.max_texture_dimension_2d,
        );

        println!("Max buffer size: {} bytes", limits.max_buffer_size,);
        println!("Max vertex attributes: {}", limits.max_vertex_attributes);
        println!("Max vertex buffers: {}", limits.max_vertex_buffers);
        println!(
            "Max vertex buffer stride: {} bytes",
            limits.max_vertex_buffer_array_stride,
        );
        println!(
            "Instancing vertex layout supported: {}",
            self.supports_instancing_layout(),
        );

        println!(
            "Instanced pipeline present: {}",
            self.has_instanced_pipeline(),
        );

        println!("Enabled features: {:?}", self.device.features(),);
        println!("Render objects: {}", self.render_objects().count());

        for (index, object) in self.render_objects().enumerate() {
            let mesh = object.mesh();
            println!(
                "Object {}: {} vertices, {} indices",
                index + 1,
                mesh.vertex_count(),
                mesh.index_count(),
            );
            let local = mesh.bounds();
            println!(
                "  Local AABB: {:?} .. {:?}; sphere: {:?}, radius {:.3}",
                local.aabb.min, local.aabb.max, local.sphere.center, local.sphere.radius,
            );
            if let Some(world) = object.world_bounds() {
                println!(
                    "  World AABB: {:?} .. {:?}; sphere: {:?}, radius {:.3}",
                    world.aabb.min, world.aabb.max, world.sphere.center, world.sphere.radius,
                );
            } else {
                println!("  World bounds unavailable: invalid model matrix");
            }
        }
        self.print_resource_cache_info();
        println!("=====================================");
        println!();
    }
    pub fn print_resource_cache_info(&self) {
        let stats = self.resource_cache.stats();

        println!(
            "Texture cache: {} live, {} hits, {} misses",
            self.resource_cache.live_texture_count(),
            stats.texture_hits,
            stats.texture_misses,
        );

        println!(
            "Sampler cache: {} live, {} hits, {} misses",
            self.resource_cache.live_sampler_count(),
            stats.sampler_hits,
            stats.sampler_misses,
        );
        println!(
            "Mesh cache: {} live, {} hits, {} misses",
            self.resource_cache.live_mesh_count(),
            stats.mesh_hits,
            stats.mesh_misses,
        );
    }
    pub fn render(&mut self, clear_color: [f64; 4]) -> Result<RenderOutcome, RendererError> {
        let start = Instant::now();

        let result = self.render_internal(clear_color);

        let elapsed = start.elapsed();

        match &result {
            Ok(outcome) => {
                self.stats.record(*outcome, elapsed);
            }

            Err(_) => {
                self.stats.record_failure(elapsed);
            }
        }

        result
    }
    pub fn collect_unused_resources(&mut self) -> usize {
        self.resource_cache.collect_unused()
    }

    fn render_internal(&mut self, clear_color: [f64; 4]) -> Result<RenderOutcome, RendererError> {
        if !self.surface_ready {
            return Ok(RenderOutcome::Skipped);
        }

        // 1. Acquire the current surface texture.

        let (frame, suboptimal) = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) => (frame, false),

            CurrentSurfaceTexture::Suboptimal(frame) => (frame, true),

            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => {
                return Ok(RenderOutcome::Skipped);
            }

            CurrentSurfaceTexture::Outdated => {
                self.reconfigure_surface();

                return Ok(RenderOutcome::Reconfigured);
            }

            CurrentSurfaceTexture::Lost => {
                self.recreate_surface()?;

                return Ok(RenderOutcome::SurfaceRecreated);
            }

            CurrentSurfaceTexture::Validation => {
                return Err(RendererError::SurfaceValidation);
            }
        };

        // 2. Create the texture view.

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        // 3. Create the command encoder.

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Frame Command Encoder"),
            });
        // Upload each changed palette once, before either render pass.
        let palette_start = Instant::now();
        let (mut palette_writes, mut palette_bytes) = (0, 0);
        for instance in self.instances.values_mut() {
            let (writes, bytes) = instance.upload_palettes(&self.queue);
            palette_writes += writes;
            palette_bytes += bytes;
        }
        let palette_time = palette_start.elapsed();
        let mut skinning_stats = SkinningStats {
            palette_writes,
            palette_bytes,
            palette_upload_time: palette_time,
            ..Default::default()
        };
        for object in self
            .instances
            .values()
            .flat_map(|instance| instance.objects())
        {
            if object.is_skinned() {
                skinning_stats.candidates += 1;
                skinning_stats.bounded += u64::from(object.world_bounds().is_some());
            }
        }
        // Record light-space depth before borrowing the scene mutably for main LOD.
        // Every persistent primitive is a candidate, even outside the camera frustum.
        let mut shadow_stats = ShadowStats::default();
        if self.shadows_enabled
            && let Some(shadows) = &mut self.shadow_pass
        {
            let camera_start = Instant::now();
            let camera = ShadowCamera::new(
                Vec3::from_array(self.scene_lighting.directional.direction),
                shadows.volume,
            )?;
            shadow_stats.enabled = true;
            shadow_stats.camera_time = camera_start.elapsed();
            let selection_start = Instant::now();
            let mut shadow_visibility = VisibilityStats::default();
            let frustum =
                (self.shadow_culling != ShadowCulling::Disabled).then_some(camera.frustum());
            let resolution = shadows.binding.map().resolution();
            let visible = select_render_objects(
                self.objects.iter(),
                self.instances
                    .values()
                    .filter(|instance| instance.casts_shadows)
                    .map(|instance| (instance.world_aabb(), instance.objects().iter())),
                self.shadow_culling == ShadowCulling::Hierarchical,
                frustum,
                &mut shadow_visibility,
            );
            // Missing animated bounds remain conservative candidates.
            shadow_visibility.selected = visible.len() as u64;
            shadow_visibility.selection_time = selection_start.elapsed();
            let lod_start = Instant::now();
            let selected: Vec<_> = visible
                .into_iter()
                .map(|object| {
                    let level = if self.shadow_lod_enabled && object.has_lod_alternatives() {
                        shadow_stats.lod.evaluated += 1;
                        object.shadow_lod(camera.view_projection_matrix(), resolution)
                    } else {
                        0
                    };
                    let selected = object.selected(level);
                    shadow_stats.lod.record_primitive(
                        level,
                        object.mesh().index_count(),
                        selected.mesh().index_count(),
                    );
                    selected
                })
                .collect();
            skinning_stats.shadow_frames = 1;
            for object in &selected {
                if object.object.is_skinned() {
                    skinning_stats.shadow_draws += 1;
                    skinning_stats.shadow_triangles += u64::from(object.mesh().index_count()) / 3;
                }
            }
            shadow_stats.lod.selection_time = lod_start.elapsed();
            shadow_stats.resolution = resolution;
            shadow_stats.submission = shadows.record(
                &self.device,
                &self.queue,
                &mut encoder,
                &camera,
                &selected,
                ShadowDrawOptions {
                    instancing_enabled: self.instancing_enabled,
                    filter: self.shadow_filter,
                },
            );
            shadow_visibility.draw_calls = shadow_stats.submission.draw_calls;
            // Light matrix plus individual model uniforms, if any.
            shadow_visibility.uniform_uploads = shadow_stats.submission.gpu_writes
                - u64::from(shadow_stats.submission.instance_upload_bytes != 0);
            shadow_stats.visibility = shadow_visibility;
        }

        let shadow_group = if self.shadows_enabled
            && let Some(shadows) = &self.shadow_pass
        {
            shadows.binding.sampling_bind_group()
        } else {
            self.disabled_shadows.sampling_bind_group()
        };

        // 4. Compute the shared camera matrix.
        let view_projection = self
            .camera
            .view_projection_matrix(self.config.width, self.config.height);

        // 5. Build one render list for both uniform uploads and draw calls.
        // A disabled or unavailable frustum keeps every candidate.
        let selection_start = Instant::now();
        let mut visibility = VisibilityStats::default();
        let frustum = if self.frustum_culling_enabled {
            Frustum::from_view_projection(view_projection)
        } else {
            None
        };
        let lod_enabled = self.lod_enabled;
        let (width, height) = (self.config.width, self.config.height);
        let visible = select_render_objects(
            self.objects.iter_mut(),
            self.instances.values_mut().map(|instance| {
                let bounds = instance.world_aabb();
                (bounds, instance.objects_mut().iter_mut())
            }),
            self.hierarchical_culling_enabled,
            frustum.as_ref(),
            &mut visibility,
        );
        visibility.selected = visible.len() as u64;
        visibility.selection_time = selection_start.elapsed();

        // Resolve geometry once, after culling and before either submission path.
        let lod_start = Instant::now();
        let mut lod_stats = LodStats::default();
        let visible_objects = resolve_lod_objects(
            visible,
            lod_enabled,
            view_projection,
            width,
            height,
            &mut lod_stats,
        );
        lod_stats.selection_time = lod_start.elapsed();
        let (skinned_objects, visible_objects): (Vec<_>, Vec<_>) = visible_objects
            .into_iter()
            .partition(|object| object.object.is_skinned());

        skinning_stats.main_draws = skinned_objects.len() as u64;
        skinning_stats.main_triangles = skinned_objects
            .iter()
            .map(|object| u64::from(object.mesh().index_count()) / 3)
            .sum();

        // 6. Count and time the writes scheduled for this frame only.
        let mut submission = SubmissionStats::default();
        submission.gpu_writes += palette_writes;
        submission.uploaded_bytes += palette_bytes;
        submission.upload_time += palette_time;
        let lighting_start = Instant::now();
        self.lighting_binding.update(
            &self.queue,
            self.scene_lighting,
            self.camera.position().to_array(),
        );
        submission.upload_time += lighting_start.elapsed();
        submission.gpu_writes += 1;
        submission.uploaded_bytes += std::mem::size_of::<LightingUniform>() as u64;

        // 7. Prepare the instanced path before recording any draws.
        let previous_capacity = self.instance_buffer.capacity();
        let mut prepared = false;
        if self.instancing_enabled
            && !visible_objects.is_empty()
            && self.instanced_pipeline.is_some()
            && self.camera_binding.is_some()
        {
            let build_start = Instant::now();
            let rebuilt = self.batch_builder.rebuild(&visible_objects);
            submission.batch_build_time = build_start.elapsed();
            if rebuilt {
                let upload_start = Instant::now();
                let uploaded = self.instance_buffer.upload(
                    &self.device,
                    &self.queue,
                    self.batch_builder.instances(),
                );
                submission.upload_time += upload_start.elapsed();
                if let Some(bytes) = uploaded {
                    submission.instance_upload_bytes = bytes;
                    submission.uploaded_bytes += bytes;
                    submission.gpu_writes += u64::from(bytes != 0);
                    prepared = true;
                }
            }
        }
        submission.instance_capacity = self.instance_buffer.capacity();
        submission.buffer_allocations = u64::from(submission.instance_capacity > previous_capacity);
        let instanced = if prepared {
            self.instanced_pipeline
                .as_ref()
                .zip(self.camera_binding.as_ref())
                .zip(self.instance_buffer.buffer())
                .map(|((pipeline, camera), buffer)| (pipeline, camera, buffer))
        } else {
            None
        };

        submission.path = if visible_objects.is_empty() && skinned_objects.is_empty() {
            SubmissionPath::Empty
        } else if instanced.is_some() {
            SubmissionPath::Instanced
        } else if self.instancing_enabled && !visible_objects.is_empty() {
            SubmissionPath::Fallback
        } else {
            SubmissionPath::Reference
        };
        let transform_start = Instant::now();
        if let Some((_, camera, _)) = instanced {
            submission.batches = self.batch_builder.batches().len() as u64;
            submission.uploaded_bytes += std::mem::size_of::<CameraUniform>() as u64;
            camera.update(&self.queue, view_projection);
            // One camera uniform write; the instance stream is not a uniform.
            visibility.uniform_uploads += 1;
        } else {
            for &object in &visible_objects {
                object.object.update_uniform(&self.queue, view_projection);
                visibility.uniform_uploads += 1;
                submission.uploaded_bytes += std::mem::size_of::<TransformUniform>() as u64;
            }
        }
        for object in &skinned_objects {
            object.object.update_uniform(&self.queue, view_projection);
            visibility.uniform_uploads += 1;
            submission.uploaded_bytes += std::mem::size_of::<TransformUniform>() as u64;
        }
        submission.gpu_writes += visibility.uniform_uploads;
        submission.upload_time += transform_start.elapsed();
        let recording_start = Instant::now();
        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Main Render Pass"),

                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,

                    depth_slice: None,
                    resolve_target: None,

                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear_color[0],
                            g: clear_color[1],
                            b: clear_color[2],
                            a: clear_color[3],
                        }),

                        store: wgpu::StoreOp::Store,
                    },
                })],

                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: self.depth_buffer.view(),

                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),

                        store: wgpu::StoreOp::Discard,
                    }),

                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some((pipeline, camera, buffer)) = instanced {
                render_pass.set_pipeline(pipeline);
                render_pass.set_bind_group(3, shadow_group, &[]);
                render_pass.set_bind_group(0, camera.bind_group(), &[]);
                render_pass.set_bind_group(1, self.lighting_binding.bind_group(), &[]);
                render_pass.set_vertex_buffer(1, buffer.slice(..));

                for batch in self.batch_builder.batches() {
                    let object = visible_objects[batch.representative];
                    render_pass.set_bind_group(2, object.object.material_bind_group(), &[]);
                    object
                        .mesh()
                        .draw_instanced(&mut render_pass, batch.instances.clone());
                    visibility.draw_calls += 1;
                }
            } else {
                render_pass.set_pipeline(&self.mesh_pipeline);
                render_pass.set_bind_group(3, shadow_group, &[]);
                render_pass.set_bind_group(1, self.lighting_binding.bind_group(), &[]);

                for &object in &visible_objects {
                    render_pass.set_bind_group(0, object.object.bind_group(), &[]);
                    render_pass.set_bind_group(2, object.object.material_bind_group(), &[]);
                    object.mesh().draw(&mut render_pass);
                    visibility.draw_calls += 1;
                }
            }
            if !skinned_objects.is_empty() {
                let pipeline = self
                    .skin_pipeline
                    .as_ref()
                    .expect("skinned instances require a pipeline");
                render_pass.set_pipeline(pipeline);
                render_pass.set_bind_group(1, self.lighting_binding.bind_group(), &[]);
                render_pass.set_bind_group(3, shadow_group, &[]);
                for object in &skinned_objects {
                    render_pass.set_bind_group(0, object.object.bind_group(), &[]);
                    render_pass.set_bind_group(2, object.object.material_bind_group(), &[]);
                    object.object.bind_skin_stream(&mut render_pass);
                    object.mesh().draw(&mut render_pass);
                    visibility.draw_calls += 1;
                }
            }
        }

        submission.recording_time = recording_start.elapsed();
        submission.draw_calls = visibility.draw_calls;

        // Release scene references before any surface reconfiguration.
        drop(visible_objects);
        drop(skinned_objects);

        if self.shadow_debug && shadow_stats.enabled {
            let start = Instant::now();
            crate::shadow_debug::record(
                &mut encoder,
                &view,
                &self.shadow_debug_pipeline,
                shadow_group,
            );
            shadow_stats.debug_draws = 1;
            shadow_stats.debug_time = start.elapsed();
        }

        // 8. Submit the recorded commands.

        self.queue.submit([encoder.finish()]);

        drop(view);

        // 9. Present the rendered frame.

        self.queue.present(frame);
        self.stats.record_visibility(visibility);
        self.stats.record_submission(submission);
        self.stats.record_lod(lod_stats);
        self.stats.record_shadow(shadow_stats);
        self.stats.record_skinning(skinning_stats);

        // 10. Handle a suboptimal surface.

        if suboptimal {
            self.reconfigure_surface();

            if self.surface_ready {
                return Ok(RenderOutcome::PresentedAndReconfigured);
            }
        }

        Ok(RenderOutcome::Presented)
    }

    pub fn stats(&self) -> &RenderStats {
        &self.stats
    }

    pub fn reset_stats(&mut self) {
        self.stats.reset();
    }

    pub fn set_camera_orientation(&mut self, yaw: f32, pitch: f32) {
        self.camera.set_orientation(yaw, pitch);
    }

    pub fn move_camera(&mut self, movement: [f32; 3], distance: f32) {
        self.camera.move_local(movement, distance);
    }

    pub fn reset_camera(&mut self) {
        self.camera = Camera::new();
    }
}

/// Select borrowed scene objects without requiring a window or surface.
/// The same traversal accepts immutable preview and mutable frame borrows.
/// Each model group carries its cached aggregate bounds and primitive iterator.
pub(crate) fn select_render_objects<R, I>(
    objects: I,
    instances: impl Iterator<Item = (Option<Aabb>, I)>,
    hierarchical: bool,
    frustum: Option<&Frustum>,
    stats: &mut VisibilityStats,
) -> Vec<R>
where
    R: Borrow<RenderObject>,
    I: ExactSizeIterator<Item = R>,
{
    stats.candidates = objects.len() as u64;
    let mut primitive_tests = 0;
    let mut visible = |object: &R| {
        frustum.is_none_or(|frustum| {
            let object: &RenderObject = object.borrow();
            object.world_bounds().is_none_or(|bounds| {
                primitive_tests += 1;
                frustum.classify_aabb(bounds.aabb.min, bounds.aabb.max) != Visibility::Outside
            })
        })
    };
    let mut selected: Vec<_> = objects.filter(&mut visible).collect();
    for (bounds, objects) in instances {
        let count = objects.len() as u64;
        stats.candidates += count;
        let classification = match (hierarchical, frustum, bounds) {
            (true, Some(frustum), Some(bounds)) if count > 1 => {
                stats.aggregate_tests += 1;
                frustum.classify_aabb(bounds.min, bounds.max)
            }
            _ => Visibility::Intersecting,
        };
        match classification {
            Visibility::Outside => {
                stats.aggregate_rejected += count;
            }
            Visibility::Inside => {
                stats.aggregate_accepted += count;
                selected.extend(objects);
            }
            Visibility::Intersecting => {
                selected.extend(objects.filter(&mut visible));
            }
        }
    }
    stats.primitive_tests = primitive_tests;
    selected
}

/// Resolve the retained objects once, independently of the submission path.
pub(crate) fn resolve_lod_objects<'a>(
    visible: Vec<&'a mut RenderObject>,
    lod_enabled: bool,
    view_projection: Mat4,
    width: u32,
    height: u32,
    lod_stats: &mut LodStats,
) -> Vec<crate::render_object::SelectedRenderObject<'a>> {
    visible
        .into_iter()
        .map(|object| {
            let level = if lod_enabled && object.has_lod_alternatives() {
                lod_stats.evaluated += 1;
                let previous = object.current_lod();
                let level = object.evaluate_lod(view_projection, width, height);
                if previous.is_some_and(|previous| previous != level) {
                    lod_stats.transitions += 1;
                }
                level
            } else {
                0
            };
            let selected = object.selected(level);
            lod_stats.record_primitive(
                level,
                object.mesh().index_count(),
                selected.mesh().index_count(),
            );
            selected
        })
        .collect()
}
