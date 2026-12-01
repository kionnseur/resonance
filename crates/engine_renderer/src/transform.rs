use glam::{Mat4, Quat, Vec3};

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
}
