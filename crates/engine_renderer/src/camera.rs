use glam::{Mat4, Vec3, camera};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Camera {
    position: Vec3,
    yaw: f32,
    pitch: f32,

    fov_y: f32,
    near: f32,
    far: f32,
}

impl Camera {
    pub(crate) fn new() -> Self {
        Self {
            position: Vec3::new(0.0, 0.0, 3.0),
            yaw: 0.0,
            pitch: 0.0,

            fov_y: 60.0_f32.to_radians(),
            near: 0.1,
            far: 100.0,
        }
    }

    pub(crate) fn set_orientation(&mut self, yaw: f32, pitch: f32) {
        self.yaw = yaw.rem_euclid(std::f32::consts::TAU);

        let limit = 89.0_f32.to_radians();

        self.pitch = pitch.clamp(-limit, limit);
    }

    fn forward(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();

        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();

        Vec3::new(sin_yaw * cos_pitch, sin_pitch, -cos_yaw * cos_pitch).normalize()
    }

    fn right(&self) -> Vec3 {
        self.forward().cross(Vec3::Y).normalize()
    }

    pub(crate) fn move_local(&mut self, movement: [f32; 3], distance: f32) {
        let [right, up, forward] = movement;

        let direction = self.right() * right + Vec3::Y * up + self.forward() * forward;

        self.position += direction.normalize_or_zero() * distance;
    }
    pub(crate) fn position(&self) -> Vec3 {
        self.position
    }
    pub(crate) fn view_matrix(&self) -> Mat4 {
        camera::rh::view::look_at_mat4(self.position, self.position + self.forward(), Vec3::Y)
    }

    pub(crate) fn projection_matrix(&self, width: u32, height: u32) -> Mat4 {
        let aspect = width.max(1) as f32 / height.max(1) as f32;

        camera::rh::proj::directx::perspective(self.fov_y, aspect, self.near, self.far)
    }

    pub(crate) fn view_projection_matrix(&self, width: u32, height: u32) -> Mat4 {
        self.projection_matrix(width, height) * self.view_matrix()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, TAU};

    const EPSILON: f32 = 1e-5;

    #[test]
    fn default_camera_looks_toward_negative_z() {
        let camera = Camera::new();

        assert!(camera.forward().abs_diff_eq(Vec3::NEG_Z, EPSILON,));
    }

    #[test]
    fn positive_yaw_turns_camera_right() {
        let mut camera = Camera::new();

        camera.set_orientation(FRAC_PI_2, 0.0);

        assert!(camera.forward().abs_diff_eq(Vec3::X, EPSILON,));
    }

    #[test]
    fn yaw_is_wrapped() {
        let mut camera = Camera::new();

        camera.set_orientation(TAU + FRAC_PI_2, 0.0);

        assert!((camera.yaw - FRAC_PI_2).abs() < EPSILON);
    }

    #[test]
    fn pitch_is_clamped() {
        let mut camera = Camera::new();

        let limit = 89.0_f32.to_radians();

        camera.set_orientation(0.0, FRAC_PI_2);

        assert!((camera.pitch - limit).abs() < EPSILON);

        camera.set_orientation(0.0, -FRAC_PI_2);

        assert!((camera.pitch + limit).abs() < EPSILON);
    }

    #[test]
    fn forward_and_right_are_perpendicular() {
        let mut camera = Camera::new();

        camera.set_orientation(0.7, 0.4);

        let dot = camera.forward().dot(camera.right());

        assert!(dot.abs() < EPSILON);
    }

    #[test]
    fn moving_forward_follows_camera_orientation() {
        let mut camera = Camera::new();

        camera.set_orientation(FRAC_PI_2, 0.0);

        let initial_position = camera.position;

        camera.move_local([0.0, 0.0, 1.0], 2.0);

        let expected = initial_position + Vec3::X * 2.0;

        assert!(camera.position.abs_diff_eq(expected, EPSILON,));
    }

    #[test]
    fn diagonal_movement_preserves_speed() {
        let mut camera = Camera::new();

        let initial_position = camera.position;

        camera.move_local([1.0, 0.0, 1.0], 2.0);

        let distance = camera.position.distance(initial_position);

        assert!((distance - 2.0).abs() < EPSILON);
    }

    #[test]
    fn zero_movement_preserves_position() {
        let mut camera = Camera::new();

        let initial_position = camera.position;

        camera.move_local([0.0; 3], 2.0);

        assert_eq!(camera.position, initial_position);
    }

    #[test]
    fn view_matrix_places_camera_at_origin() {
        let mut camera = Camera::new();

        camera.position = Vec3::new(4.0, 2.0, 7.0);

        camera.set_orientation(0.7, 0.3);

        let result = camera.view_matrix().transform_point3(camera.position);

        assert!(result.abs_diff_eq(Vec3::ZERO, EPSILON));
    }

    #[test]
    fn view_matrix_places_forward_on_negative_z() {
        let mut camera = Camera::new();

        camera.set_orientation(1.0, 0.5);

        let target = camera.position + camera.forward() * 5.0;

        let result = camera.view_matrix().transform_point3(target);

        assert!(result.abs_diff_eq(Vec3::new(0.0, 0.0, -5.0), EPSILON,));
    }
    #[test]
    fn projection_maps_near_plane_to_zero() {
        let camera = Camera::new();

        let projection = camera.projection_matrix(1280, 720);

        let point = Vec3::new(0.0, 0.0, -camera.near);

        let ndc = projection.project_point3(point);

        assert!(ndc.z.abs() < EPSILON);
    }

    #[test]
    fn projection_maps_far_plane_to_one() {
        let camera = Camera::new();

        let projection = camera.projection_matrix(1280, 720);

        let point = Vec3::new(0.0, 0.0, -camera.far);

        let ndc = projection.project_point3(point);

        assert!((ndc.z - 1.0).abs() < EPSILON);
    }

    #[test]
    fn projection_depth_increases_with_distance() {
        let camera = Camera::new();

        let projection = camera.projection_matrix(1280, 720);

        let near = projection.project_point3(Vec3::new(0.0, 0.0, -1.0));

        let far = projection.project_point3(Vec3::new(0.0, 0.0, -10.0));

        assert!(near.z < far.z);
    }

    #[test]
    fn projection_handles_zero_dimensions() {
        let camera = Camera::new();

        let projection = camera.projection_matrix(0, 0);

        assert!(projection.is_finite());
    }
    #[test]
    fn projection_preserves_pixel_proportions() {
        let camera = Camera::new();

        for (width, height) in [(1920_u32, 1080_u32), (800, 800), (720, 1280)] {
            let projection = camera.projection_matrix(width, height);

            let horizontal = projection.project_point3(Vec3::new(1.0, 0.0, -5.0));

            let vertical = projection.project_point3(Vec3::new(0.0, 1.0, -5.0));

            let pixel_x = horizontal.x.abs() * width as f32 * 0.5;

            let pixel_y = vertical.y.abs() * height as f32 * 0.5;

            assert!(
                (pixel_x - pixel_y).abs() < 1e-3,
                "Incorrect aspect ratio: {width}x{height}"
            );
        }
    }
}
