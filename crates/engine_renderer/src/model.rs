use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use glam::{Mat3, Mat4};

use crate::{
    animated_bounds::{JointBounds, ModelSpaceBounds},
    animation::{
        AnimationController, AnimationError, AnimationPlayer, AnimationWork, ControllerInputs,
        ImportedAnimation, LocalPose, Pose, Skeleton, SkeletonNode, affine_normal,
    },
    bounds::Aabb,
    error::RendererError,
    lod::LodChain,
    material::MaterialBinding,
    render_object::RenderObject,
    skinning::{self, JointPaletteBuffer, PaletteMatrices},
    stats::SkinningBoundsStats,
};

/// Renderer-local model resource identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModelId(pub(crate) u64);

/// A renderer-local instance identifier. IDs are not reused within a renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModelInstanceId(pub(crate) u64);

/// Imported node metadata in parent-before-child order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelNode {
    /// Index in the original glTF document.
    pub source_index: usize,
    /// Index in this model's node array, not the original glTF index.
    pub parent: Option<usize>,
    /// Default local matrix. Instances may override it independently.
    pub local: Mat4,
}

pub(crate) struct ModelPrimitive {
    pub(crate) lod: Arc<LodChain>,
    pub(crate) material: Arc<MaterialBinding>,
    pub(crate) node: usize,
}

pub(crate) struct Model {
    nodes: Vec<ModelNode>,
    skeleton: Arc<Skeleton>,
    primitives: Vec<ModelPrimitive>,
    imported_animation: Option<Arc<ImportedAnimation>>,
    skin_streams: Vec<Option<Arc<wgpu::Buffer>>>,
    skin_bounds: Vec<Option<Arc<JointBounds>>>,
}

impl Model {
    pub(crate) fn new(
        nodes: Vec<ModelNode>,
        primitives: Vec<ModelPrimitive>,
    ) -> Result<Self, RendererError> {
        let skeleton = Arc::new(Skeleton::new(
            nodes
                .iter()
                .map(|node| SkeletonNode {
                    source_index: node.source_index,
                    parent: node.parent,
                    local: LocalPose::Matrix(node.local),
                })
                .collect(),
        )?);
        Self::with_skeleton(skeleton, primitives)
    }

    /// Keep authored TRS locals when a model is built with a validated skeleton.
    /// The public node metadata continues to expose the equivalent matrices.
    pub(crate) fn with_skeleton(
        skeleton: Arc<Skeleton>,
        primitives: Vec<ModelPrimitive>,
    ) -> Result<Self, RendererError> {
        let nodes: Vec<_> = skeleton
            .nodes()
            .iter()
            .zip(skeleton.default_local_matrices())
            .map(|(node, &local)| ModelNode {
                source_index: node.source_index,
                parent: node.parent,
                local,
            })
            .collect();
        if primitives
            .iter()
            .any(|primitive| primitive.node >= nodes.len())
        {
            return Err(RendererError::ModelImport("Unknown primitive node".into()));
        }
        Ok(Self {
            nodes,
            skeleton,
            primitives,
            imported_animation: None,
            skin_streams: Vec::new(),
            skin_bounds: Vec::new(),
        })
    }

    pub(crate) fn with_imported_animation(
        device: &wgpu::Device,
        animation: Arc<ImportedAnimation>,
        primitives: Vec<ModelPrimitive>,
    ) -> Result<Self, RendererError> {
        if animation.primitives().len() != primitives.len()
            || animation
                .primitives()
                .iter()
                .zip(&primitives)
                .any(|(source, primitive)| source.node != primitive.node)
        {
            return Err(RendererError::ModelImport(
                "Imported primitive order mismatch".into(),
            ));
        }
        let mut model = Self::with_skeleton(Arc::clone(animation.skeleton()), primitives)?;
        let mut streams = HashMap::new();
        let mut joint_bounds = HashMap::new();
        for (source, primitive) in animation.primitives().iter().zip(&model.primitives) {
            let stream = if let Some(skin) = &source.skinning {
                if skin.geometry.vertices().len() != primitive.lod.mesh(0).vertex_count() as usize {
                    return Err(RendererError::ModelImport(
                        "Skin stream vertex count mismatch".into(),
                    ));
                }
                let key = Arc::as_ptr(&skin.geometry);
                let buffer = match streams.entry(key) {
                    std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        entry.insert(skinning::create_stream(device, &skin.geometry)?)
                    }
                };
                Some(Arc::clone(buffer))
            } else {
                None
            };
            model.skin_streams.push(stream);
            let bounds = source.skinning.as_ref().and_then(|skin| {
                joint_bounds
                    .entry(Arc::as_ptr(&skin.geometry))
                    .or_insert_with(|| JointBounds::new(&skin.geometry).map(Arc::new))
                    .clone()
            });
            model.skin_bounds.push(bounds);
        }
        model.imported_animation = Some(animation);
        Ok(model)
    }

    pub(crate) fn imported_animation(&self) -> Option<&Arc<ImportedAnimation>> {
        self.imported_animation.as_ref()
    }

    pub(crate) fn skeleton(&self) -> &Arc<Skeleton> {
        &self.skeleton
    }

    pub(crate) fn nodes(&self) -> &[ModelNode] {
        &self.nodes
    }
}

pub(crate) struct ModelInstance {
    model: Arc<Model>,
    root: Mat4,
    pose: Pose,
    controller: Option<AnimationController>,
    objects: Vec<RenderObject>,
    palettes: Vec<Option<JointPaletteBuffer>>,
    skin_model_bounds: Vec<Option<ModelSpaceBounds>>,
    bounds_work: SkinningBoundsStats,
    pub(crate) casts_shadows: bool,
    world_aabb: Option<Aabb>,
}

impl ModelInstance {
    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        model: Arc<Model>,
        root: Mat4,
    ) -> Result<Self, RendererError> {
        Self::with_skin_layout(device, layout, None, model, root)
    }

    pub(crate) fn with_skin_layout(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        skin_layout: Option<&wgpu::BindGroupLayout>,
        model: Arc<Model>,
        root: Mat4,
    ) -> Result<Self, RendererError> {
        if model
            .imported_animation()
            .is_some_and(|data| data.has_skinning())
            && skin_layout.is_none()
        {
            return Err(RendererError::SceneInstance(
                "GPU skinning is unavailable on this device".into(),
            ));
        }
        let pose = Pose::new(Arc::clone(model.skeleton()));
        let matrices = Self::primitive_matrices(&model, root, &pose)?;
        let palettes = Self::compute_palettes(&model, &pose)?
            .into_iter()
            .map(|palette| {
                palette
                    .map(|matrices| JointPaletteBuffer::new(device, matrices))
                    .transpose()
            })
            .collect::<Result<Vec<_>, _>>()?;
        let objects = model
            .primitives
            .iter()
            .zip(matrices)
            .enumerate()
            .map(|(index, (primitive, affine))| {
                let skin = model
                    .imported_animation()
                    .and_then(|data| data.primitives()[index].skinning.as_ref());
                if let Some(skin) = skin {
                    RenderObject::with_skin(
                        device,
                        skin_layout.expect("validated skin layout"),
                        Arc::clone(&primitive.lod),
                        Arc::clone(&primitive.material),
                        affine,
                        Arc::clone(
                            model.skin_streams[index]
                                .as_ref()
                                .expect("validated stream"),
                        ),
                        &palettes[skin.skin]
                            .as_ref()
                            .expect("validated palette")
                            .buffer,
                    )
                } else {
                    RenderObject::with_affine_matrix(
                        device,
                        layout,
                        Arc::clone(&primitive.lod),
                        Arc::clone(&primitive.material),
                        affine,
                    )
                }
            })
            .collect::<Vec<_>>();
        let world_aabb = Self::aggregate_bounds(&objects);
        let skin_model_bounds = vec![None; model.skin_bounds.len()];
        let mut instance = Self {
            model,
            root,
            pose,
            controller: None,
            objects,
            palettes,
            skin_model_bounds,
            bounds_work: SkinningBoundsStats::default(),
            casts_shadows: true,
            world_aabb,
        };
        instance.refresh_skin_model_bounds(None);
        instance.refresh_skin_world_bounds(None);
        Ok(instance)
    }

    fn compute_palettes(
        model: &Model,
        pose: &Pose,
    ) -> Result<Vec<Option<PaletteMatrices>>, RendererError> {
        let Some(data) = model.imported_animation() else {
            return Ok(Vec::new());
        };
        let mut palettes = Vec::with_capacity(data.skins().len());
        palettes.resize_with(data.skins().len(), || None);
        for primitive in data.primitives() {
            if let Some(skin) = &primitive.skinning
                && palettes[skin.skin].is_none()
            {
                let matrices = data.skins()[skin.skin].skin.compute_palette(pose)?;
                palettes[skin.skin] = Some(skinning::encode_palette(&matrices));
            }
        }
        Ok(palettes)
    }

    pub(crate) fn upload_palettes(&mut self, queue: &wgpu::Queue) -> (u64, u64) {
        let mut writes = 0;
        let mut bytes = 0;
        for palette in self.palettes.iter_mut().flatten() {
            let uploaded = palette.upload(queue);
            writes += u64::from(uploaded != 0);
            bytes += uploaded;
        }
        (writes, bytes)
    }

    fn primitive_matrices(
        model: &Model,
        root: Mat4,
        pose: &Pose,
    ) -> Result<Vec<(Mat4, Mat3)>, RendererError> {
        let normal = |matrix| {
            checked_normal_matrix(matrix).map_err(|_| {
                RendererError::SceneInstance("Invalid, singular or mirrored transform".into())
            })
        };
        let root_normal = normal(root)?;
        if !Arc::ptr_eq(model.skeleton(), pose.skeleton()) {
            return Err(AnimationError::SkeletonMismatch.into());
        }
        // Preserve the model-space pose for future skinning. The instance
        // root is applied exactly once, including for intermediate nodes.
        let worlds = pose
            .globals()
            .iter()
            .map(|&global| {
                let world = root * global;
                Ok((world, normal(world)?))
            })
            .collect::<Result<Vec<_>, RendererError>>()?;
        Ok(model
            .primitives
            .iter()
            .enumerate()
            .map(|(index, primitive)| {
                if model.skin_streams.get(index).is_some_and(Option::is_some) {
                    (root, root_normal)
                } else {
                    worlds[primitive.node]
                }
            })
            .collect())
    }

    pub(crate) fn objects(&self) -> &[RenderObject] {
        &self.objects
    }

    pub(crate) fn objects_mut(&mut self) -> &mut [RenderObject] {
        &mut self.objects
    }

    pub(crate) fn set_root(&mut self, root: Mat4) -> Result<(), RendererError> {
        if self.root == root {
            return Ok(());
        }
        let matrices = Self::primitive_matrices(&self.model, root, &self.pose)?;
        self.apply_matrices(matrices);
        self.root = root;
        self.refresh_skin_world_bounds(None);
        Ok(())
    }

    pub(crate) fn pose(&self) -> &Pose {
        &self.pose
    }

    fn require_manual_pose_authority(&self) -> Result<(), RendererError> {
        if self.controller.is_some() {
            return Err(RendererError::SceneInstance(
                "Detach the animation controller before writing a manual pose".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn controller(&self) -> Option<&AnimationController> {
        self.controller.as_ref()
    }

    /// Attach only after the initial pose, world transforms and palettes validate.
    /// Replacing an attached controller requires an explicit detach.
    pub(crate) fn attach_controller(
        &mut self,
        controller: AnimationController,
    ) -> Result<(), RendererError> {
        self.require_manual_pose_authority()?;
        self.apply_pose(controller.pose().clone())?;
        self.controller = Some(controller);
        Ok(())
    }

    /// Keep the last pose and its derived data; return ownership to the caller.
    pub(crate) fn detach_controller(&mut self) -> Option<AnimationController> {
        self.controller.take()
    }

    /// Commit inputs, clocks, transitions and derived instance data together.
    /// No queue writes or resource allocations take place here on the GPU.
    pub(crate) fn advance_controller(
        &mut self,
        delta: Duration,
        inputs: ControllerInputs<'_>,
    ) -> Result<(AnimationWork, bool), RendererError> {
        let previous = self.controller.as_ref().ok_or_else(|| {
            RendererError::SceneInstance("Instance has no animation controller".into())
        })?;
        let mut candidate = previous.clone();
        inputs.apply(&mut candidate)?;
        let work = candidate.advance_candidate(delta, inputs.state_speed)?;
        let changed = !previous.animation().shares_pose(candidate.animation());
        if changed {
            self.apply_pose(candidate.pose().clone())?;
        }
        self.controller = Some(candidate);
        Ok((work, changed))
    }

    pub(crate) fn set_pose(&mut self, pose: Pose) -> Result<(), RendererError> {
        self.require_manual_pose_authority()?;
        self.apply_pose(pose)
    }

    fn apply_pose(&mut self, pose: Pose) -> Result<(), RendererError> {
        // World transforms and normals must also be valid before committing.
        let matrices = Self::primitive_matrices(&self.model, self.root, &pose)?;
        let palettes = Self::compute_palettes(&self.model, &pose)?;
        let changed: Vec<_> = self
            .palettes
            .iter_mut()
            .zip(palettes)
            .map(|(target, candidate)| match (target, candidate) {
                (Some(target), Some(candidate)) => target.replace(candidate),
                _ => false,
            })
            .collect();
        self.apply_matrices(matrices);
        self.refresh_skin_model_bounds(Some(&changed));
        self.refresh_skin_world_bounds(Some(&changed));
        self.pose = pose;
        Ok(())
    }

    /// Rebuild only primitives whose palette changed. A root-only update reuses
    /// these model-space boxes without inspecting the joints or vertices.
    fn refresh_skin_model_bounds(&mut self, changed: Option<&[bool]>) {
        let Some(animation) = self.model.imported_animation() else {
            return;
        };
        let start = Instant::now();
        let mut work = SkinningBoundsStats::default();
        for (index, primitive) in animation.primitives().iter().enumerate() {
            let Some(skin) = &primitive.skinning else {
                continue;
            };
            if changed.is_some_and(|changed| !changed[skin.skin]) {
                continue;
            }
            work.model_rebuilds += 1;
            self.skin_model_bounds[index] =
                self.model.skin_bounds[index].as_ref().and_then(|boxes| {
                    work.joint_boxes += boxes.len() as u64;
                    boxes.evaluate(self.palettes[skin.skin].as_ref()?.matrices())
                });
        }
        if work.model_rebuilds != 0 {
            work.cpu_time = start.elapsed();
            self.bounds_work.accumulate(work);
        }
    }

    fn refresh_skin_world_bounds(&mut self, changed: Option<&[bool]>) {
        let Some(animation) = self.model.imported_animation() else {
            return;
        };
        let start = Instant::now();
        let mut work = SkinningBoundsStats::default();
        for (index, primitive) in animation.primitives().iter().enumerate() {
            let Some(skin) = &primitive.skinning else {
                continue;
            };
            if changed.is_some_and(|changed| !changed[skin.skin]) {
                continue;
            }
            self.objects[index].set_skin_bounds(
                self.skin_model_bounds[index].and_then(|bounds| bounds.to_world(self.root)),
            );
            work.world_rebuilds += 1;
        }
        if work.world_rebuilds != 0 {
            self.world_aabb = Self::aggregate_bounds(&self.objects);
            work.cpu_time = start.elapsed();
            self.bounds_work.accumulate(work);
        }
    }

    pub(crate) fn take_bounds_work(&mut self) -> SkinningBoundsStats {
        std::mem::take(&mut self.bounds_work)
    }

    /// Commit the player's clock only after model- and world-space validation.
    pub(crate) fn update_animation(
        &mut self,
        player: &mut AnimationPlayer,
        update: impl FnOnce(&mut AnimationPlayer) -> Result<Pose, AnimationError>,
    ) -> Result<(), RendererError> {
        self.require_manual_pose_authority()?;
        if !Arc::ptr_eq(self.model.skeleton(), player.clip().skeleton()) {
            return Err(AnimationError::SkeletonMismatch.into());
        }
        let mut candidate = player.clone();
        let pose = update(&mut candidate)?;
        self.set_pose(pose)?;
        *player = candidate;
        Ok(())
    }

    pub(crate) fn set_node_local(&mut self, node: usize, local: Mat4) -> Result<(), RendererError> {
        self.require_manual_pose_authority()?;
        let current = self
            .pose
            .local_matrices()
            .get(node)
            .ok_or_else(|| RendererError::SceneInstance("Unknown model node".into()))?;
        if *current == local {
            return Ok(());
        }
        let mut pose = self.pose.clone();
        pose.set_local(node, LocalPose::Matrix(local))?;
        self.set_pose(pose)
    }

    /// Aggregate only complete bounds; missing geometry must never be culled.
    fn aggregate_bounds(objects: &[RenderObject]) -> Option<Aabb> {
        let mut objects = objects.iter();
        let first = objects.next()?.world_bounds()?.aabb;
        objects.try_fold(first, |aggregate, object| {
            Some(aggregate.union(object.world_bounds()?.aabb))
        })
    }

    pub(crate) fn world_aabb(&self) -> Option<Aabb> {
        self.world_aabb
    }

    fn apply_matrices(&mut self, matrices: Vec<(Mat4, Mat3)>) {
        let mut changed = false;
        for (object, affine) in self.objects.iter_mut().zip(matrices) {
            changed |= object.set_affine_matrix(affine);
        }
        if changed {
            self.world_aabb = Self::aggregate_bounds(&self.objects);
        }
    }
}

// Keep affine matrices intact: composed TRS can contain shear.
pub(crate) fn checked_normal_matrix(matrix: Mat4) -> Result<Mat3, RendererError> {
    affine_normal(matrix).ok_or_else(|| {
        RendererError::ModelImport("Invalid, singular or mirrored model transform".into())
    })
}
