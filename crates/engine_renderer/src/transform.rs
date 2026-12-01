use glam::{Mat4, Quat, Vec3};

pub(crate) fn demo_transform(elapsed_seconds: f32, width: u32, height: u32) -> Mat4 {
    let width = width.max(1) as f32;
    let height = height.max(1) as f32;

    let aspect = width / height;

    let correction = Mat4::from_scale(Vec3::new((1.0 / aspect).min(1.0), aspect.min(1.0), 1.0));

    let scale = Vec3::new(0.75, 0.75, 1.0);

    let rotation = Quat::from_rotation_z(elapsed_seconds * 0.8);

    let translation = Vec3::new(elapsed_seconds.sin() * 0.25, 0.0, 0.0);

    let model = Mat4::from_scale_rotation_translation(scale, rotation, translation);

    correction * model
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPSILON: f32 = 0.00001;

    #[test]
    fn transformation_is_finite() {
        let matrix = demo_transform(1.0, 1280, 720);

        assert!(matrix.is_finite());
    }

    #[test]
    fn zero_dimensions_are_handled() {
        let matrix = demo_transform(0.0, 0, 0);

        assert!(matrix.is_finite());
    }

    #[test]
    fn animation_changes_transformation() {
        let first = demo_transform(0.0, 1280, 720);

        let second = demo_transform(1.0, 1280, 720);

        assert_ne!(first, second);
    }

    #[test]
    fn aspect_ratio_preserves_pixel_proportions() {
        for (width, height) in [(1280, 720), (800, 800), (720, 1280)] {
            let matrix = demo_transform(0.0, width, height);

            let x = matrix.transform_vector3(Vec3::X);

            let y = matrix.transform_vector3(Vec3::Y);

            let pixel_width = x.length() * width as f32 / 2.0;

            let pixel_height = y.length() * height as f32 / 2.0;

            let relative_error = (pixel_width - pixel_height).abs() / pixel_width.max(pixel_height);

            assert!(relative_error < EPSILON);
        }
    }

    #[test]
    fn translation_moves_origin() {
        let matrix = demo_transform(std::f32::consts::FRAC_PI_2, 800, 800);

        let origin = matrix.transform_point3(Vec3::ZERO);

        assert!((origin.x - 0.25).abs() < EPSILON);

        assert!(origin.y.abs() < EPSILON);
    }
}
