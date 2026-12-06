use std::sync::Arc;

use glam::{Mat3, Mat4};

use crate::{
    error::RendererError, material::MaterialBinding, mesh::Mesh, render_object::RenderObject,
    transform::Transform,
};

pub(crate) struct ModelPrimitive {
    pub(crate) mesh: Arc<Mesh>,
    pub(crate) material: Arc<MaterialBinding>,
    pub(crate) local: Mat4,
    pub(crate) normal: Mat3,
}

pub(crate) struct Model {
    primitives: Vec<ModelPrimitive>,
}

impl Model {
    pub(crate) fn new(primitives: Vec<ModelPrimitive>) -> Self {
        Self { primitives }
    }
}

pub(crate) struct ModelInstance {
    model: Arc<Model>,
    transform: Transform,
}

impl ModelInstance {
    pub(crate) fn new(model: Arc<Model>, transform: Transform) -> Self {
        Self { model, transform }
    }

    // Expand a static placement into the renderer's existing draw objects.
    pub(crate) fn render_objects(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
    ) -> Result<Vec<RenderObject>, RendererError> {
        let root = self.transform.matrix();
        if !self.transform.scale.is_finite() || self.transform.scale.min_element() <= 1e-6 {
            return Err(RendererError::ModelImport("Invalid instance scale".into()));
        }
        self.model
            .primitives
            .iter()
            .map(|primitive| {
                checked_normal_matrix(root * primitive.local)?;
                Ok(RenderObject::with_local_matrix(
                    device,
                    layout,
                    self.transform,
                    Arc::clone(&primitive.mesh),
                    Arc::clone(&primitive.material),
                    (primitive.local, primitive.normal),
                ))
            })
            .collect()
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
