use std::sync::Arc;

use glam::{Mat3, Mat4};

use crate::{
    bounds::Aabb, error::RendererError, lod::LodChain, material::MaterialBinding,
    render_object::RenderObject,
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
    primitives: Vec<ModelPrimitive>,
}

impl Model {
    pub(crate) fn new(nodes: Vec<ModelNode>, primitives: Vec<ModelPrimitive>) -> Self {
        Self { nodes, primitives }
    }

    pub(crate) fn nodes(&self) -> &[ModelNode] {
        &self.nodes
    }
}

pub(crate) struct ModelInstance {
    model: Arc<Model>,
    root: Mat4,
    locals: Vec<Mat4>,
    objects: Vec<RenderObject>,
    world_aabb: Option<Aabb>,
}

impl ModelInstance {
    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        model: Arc<Model>,
        root: Mat4,
    ) -> Result<Self, RendererError> {
        let locals: Vec<_> = model.nodes.iter().map(|node| node.local).collect();
        let matrices = Self::primitive_matrices(&model, root, &locals)?;
        let objects: Vec<_> = model
            .primitives
            .iter()
            .zip(matrices)
            .map(|(primitive, affine)| {
                RenderObject::with_affine_matrix(
                    device,
                    layout,
                    Arc::clone(&primitive.lod),
                    Arc::clone(&primitive.material),
                    affine,
                )
            })
            .collect();
        let world_aabb = Self::aggregate_bounds(&objects);
        Ok(Self {
            model,
            root,
            locals,
            objects,
            world_aabb,
        })
    }

    fn primitive_matrices(
        model: &Model,
        root: Mat4,
        locals: &[Mat4],
    ) -> Result<Vec<(Mat4, Mat3)>, RendererError> {
        let normal = |matrix| {
            checked_normal_matrix(matrix).map_err(|_| {
                RendererError::SceneInstance("Invalid, singular or mirrored transform".into())
            })
        };
        normal(root)?;
        let mut globals: Vec<(Mat4, Mat3)> = Vec::with_capacity(model.nodes.len());
        for (node, &local) in model.nodes.iter().zip(locals) {
            normal(local)?;
            // Nodes are stored in parent-before-child order by the importer.
            let parent = node.parent.map_or(root, |index| globals[index].0);
            let global = parent * local;
            globals.push((global, normal(global)?));
        }
        Ok(model
            .primitives
            .iter()
            .map(|primitive| globals[primitive.node])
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
        let matrices = Self::primitive_matrices(&self.model, root, &self.locals)?;
        self.apply_matrices(matrices);
        self.root = root;
        Ok(())
    }

    pub(crate) fn set_node_local(&mut self, node: usize, local: Mat4) -> Result<(), RendererError> {
        let current = self
            .locals
            .get(node)
            .ok_or_else(|| RendererError::SceneInstance("Unknown model node".into()))?;
        if *current == local {
            return Ok(());
        }
        // Validate the entire candidate pose before changing any live draw object.
        let mut locals = self.locals.clone();
        locals[node] = local;
        let matrices = Self::primitive_matrices(&self.model, self.root, &locals)?;
        self.apply_matrices(matrices);
        self.locals = locals;
        Ok(())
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
    let columns = matrix.to_cols_array_2d();
    let invalid =
        || RendererError::ModelImport("Invalid, singular or mirrored model transform".into());
    if !columns.iter().flatten().all(|v| v.is_finite())
        || columns[0][3] != 0.0
        || columns[1][3] != 0.0
        || columns[2][3] != 0.0
        || columns[3][3] != 1.0
    {
        return Err(invalid());
    }
    let linear = Mat3::from_mat4(matrix);
    let determinant = linear.determinant();
    if !determinant.is_finite() || determinant <= 0.0 {
        return Err(invalid());
    }
    let normal = linear.inverse().transpose();
    if !normal.to_cols_array().iter().all(|v| v.is_finite()) {
        return Err(invalid());
    }
    Ok(normal)
}
