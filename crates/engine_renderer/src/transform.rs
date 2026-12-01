use glam::{Mat3, Mat4, Quat, Vec3};
#[derive(Debug, Clone, Copy)]
pub(crate) struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Transform {
    pub(crate) fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }

    pub(crate) fn normal_matrix(&self) -> Mat3 {
        assert!(
            self.scale.is_finite() && self.scale.min_element() > 1e-6,
            "Render object must have a positive, non-zero scale"
        );

        let inverse_scale = Vec3::ONE / self.scale;

        let normal_transform =
            Mat4::from_scale_rotation_translation(inverse_scale, self.rotation, Vec3::ZERO);

        Mat3::from_mat4(normal_transform)
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPSILON: f32 = 1e-5;

    #[test]
    fn default_transform_is_identity() {
        let transform = Transform::default();

        assert_eq!(transform.matrix(), Mat4::IDENTITY,);
    }

    #[test]
    fn translation_moves_origin() {
        let transform = Transform {
            translation: Vec3::new(2.0, 3.0, 4.0),
            ..Transform::default()
        };

        let result = transform.matrix().transform_point3(Vec3::ZERO);

        assert!(result.abs_diff_eq(transform.translation, EPSILON,));
    }

    #[test]
    fn scale_changes_dimensions() {
        let transform = Transform {
            scale: Vec3::new(2.0, 3.0, 4.0),
            ..Transform::default()
        };

        let result = transform.matrix().transform_point3(Vec3::ONE);

        assert!(result.abs_diff_eq(Vec3::new(2.0, 3.0, 4.0), EPSILON,));
    }

    #[test]
    fn rotation_uses_right_handed_coordinates() {
        let transform = Transform {
            rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            ..Transform::default()
        };

        let result = transform.matrix().transform_point3(Vec3::X);

        assert!(result.abs_diff_eq(Vec3::NEG_Z, EPSILON,));
    }

    #[test]
    fn transform_applies_scale_rotation_translation() {
        let transform = Transform {
            translation: Vec3::new(10.0, 0.0, 0.0),

            rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),

            scale: Vec3::new(2.0, 3.0, 4.0),
        };

        let result = transform.matrix().transform_point3(Vec3::X);

        assert!(result.abs_diff_eq(Vec3::new(10.0, 0.0, -2.0), EPSILON,));
    }
    #[test]
    fn default_normal_matrix_is_identity() {
        let transform = Transform::default();

        assert!(
            transform
                .normal_matrix()
                .abs_diff_eq(Mat3::IDENTITY, EPSILON)
        );
    }
    #[test]
    fn translation_does_not_change_normal_matrix() {
        let transform = Transform {
            translation: Vec3::new(10.0, -5.0, 2.0),
            ..Transform::default()
        };

        assert!(
            transform
                .normal_matrix()
                .abs_diff_eq(Mat3::IDENTITY, EPSILON)
        );
    }
    #[test]
    fn normal_matrix_applies_rotation() {
        let transform = Transform {
            rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            ..Transform::default()
        };

        let normal = transform.normal_matrix() * Vec3::Z;

        assert!(normal.abs_diff_eq(Vec3::X, EPSILON));
    }
    #[test]
    fn normal_matrix_preserves_perpendicularity() {
        let transform = Transform {
            scale: Vec3::new(3.0, 1.0, 2.0),
            rotation: Quat::from_rotation_y(0.7),
            ..Transform::default()
        };

        let tangent = Vec3::new(1.0, 1.0, 0.0).normalize();

        let normal = Vec3::new(-1.0, 1.0, 0.0).normalize();

        let world_tangent = transform.matrix().transform_vector3(tangent).normalize();

        let world_normal = (transform.normal_matrix() * normal).normalize();

        assert!(
            world_tangent.dot(world_normal).abs() < EPSILON,
            "Transformed normal must remain perpendicular"
        );
    }
    #[test]
    fn optimized_normal_matrix_matches_inverse_transpose() {
        let transform = Transform {
            translation: Vec3::new(3.0, 2.0, -1.0),
            rotation: Quat::from_rotation_y(0.8),
            scale: Vec3::new(5.0, 0.2, 2.0),
        };

        let expected = Mat3::from_mat4(transform.matrix()).inverse().transpose();

        let actual = transform.normal_matrix();

        assert!(actual.abs_diff_eq(expected, EPSILON));
    }
    #[test]
    #[should_panic(expected = "positive, non-zero scale")]
    fn normal_matrix_rejects_zero_scale() {
        let transform = Transform {
            scale: Vec3::new(1.0, 0.0, 1.0),
            ..Transform::default()
        };

        let _ = transform.normal_matrix();
    }
}
