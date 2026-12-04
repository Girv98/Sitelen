use glam::{Mat4, Vec3};

use crate::geo::{GLOBE_RADIUS, Ray};
use super::Camera;

/// An [OrbitCamera] only permits rotation of the eye on a spherical shell around a target.
#[derive(Debug, Clone, Copy)]
pub struct OrbitCamera {
    /// The distance of the eye from the target.
    pub distance: f32,
    /// The pitch angle in radians.
    pub pitch: f32,
    /// The yaw angle in radians.
    pub yaw: f32,
    /// The eye of the camera in cartesian coordinates.
    pub(crate) eye: Vec3,
    /// The target of the orbit camera.
    pub target: Vec3,
    /// The cameras' up vector.
    pub up: Vec3,
    /// The bounds within which the camera can be moved.
    pub bounds: OrbitCameraBounds,
    /// The aspect ratio of the camera.
    pub aspect: f32,
    /// The field of view of the camera.
    pub fovy: f32,
    /// The near clipping plane of the camera.
    pub znear: f32,
    /// The far clipping plane of the camera.
    pub zfar: f32,
}

impl Camera for OrbitCamera {
    fn build_view_projection_matrix(&self) -> Mat4 {
        let view = glam::camera::rh::view::look_at_mat4(self.eye, self.target, self.up);
        let proj = glam::camera::rh::proj::directx::perspective(self.fovy, self.aspect, self.znear, self.zfar);
        proj * view
    }
}

// Constants
const FOVY: f32 = std::f32::consts::PI / 2.0;
const ZNEAR: f32 = 0.01;
const ZFAR: f32 = 100.0;
pub const MIN_ALTITUDE: f32 = 0.002;
pub const MAX_ALTITUDE: f32 = 10.0;

impl OrbitCamera {
    /// Creates a new [OrbitCamera].
    ///
    /// Arguments:
    ///
    /// * `distance`: The distance of the eye to the `target`.
    /// * `pitch`: The pitch angle in radians.
    /// * `yaw`: The yaw angle in radians.
    /// * `target`: The point around which the camera rotates.
    /// * `aspect`: The aspect ratio of the camera.
    pub fn new(distance: f32, pitch: f32, yaw: f32, target: Vec3, aspect: f32) -> Self {
        let mut camera = Self {
            distance,
            pitch,
            yaw,
            eye: Vec3::ZERO, // Will be auto-calculted in `update()`
            target,
            up: Vec3::Y,
            bounds: OrbitCameraBounds::default(),
            aspect,
            fovy: FOVY,
            znear: ZNEAR,
            zfar: ZFAR,
        };
        camera.update();
        camera
    }

    /// Height of the eye above the globe surface.
    pub fn altitude(&self) -> f32 {
        self.distance - GLOBE_RADIUS
    }

    /// zoom_factor < 1 zooms in, > 1 zooms out.
    pub fn zoom(&mut self, zoom_factor: f32) {
        self.set_distance(GLOBE_RADIUS + self.altitude() * zoom_factor);
    }

    /// For scaling rotation speed with altitude
    fn rotate_scale(&self) -> f32 {
        self.altitude() / GLOBE_RADIUS
    }

    /// Sets the distance of the [OrbitCamera] from the target.
    ///
    /// Arguments:
    ///
    /// * `distance`: The euclidean distance between the cameras' eye and the target.
    pub fn set_distance(&mut self, distance: f32) {
        self.distance = distance.clamp(
            self.bounds.min_distance.unwrap_or(GLOBE_RADIUS + MIN_ALTITUDE),
            self.bounds.max_distance.unwrap_or(GLOBE_RADIUS + MAX_ALTITUDE),
        );
        self.update();
    }


    /// Sets the pitch of the [OrbitCamera].
    ///
    /// Arguments:
    ///
    /// * `pitch`: The new pitch angle in radians.
    pub fn set_pitch(&mut self, pitch: f32) {
        self.pitch = pitch.clamp(self.bounds.min_pitch, self.bounds.max_pitch);
        self.update();
    }

    /// Incrementally changes the pitch of the [OrbitCamera].
    ///
    /// Arguments:
    ///
    /// `delta`: The amount by which the pitch will be changed.
    pub fn add_pitch(&mut self, delta: f32) {
        self.set_pitch(self.pitch + delta * self.rotate_scale());
    }

    /// Sets the yaw of the [OrbitCamera].
    ///
    /// Arguments:
    ///
    /// * `yaw`: The new yaw angle in radians.
    pub fn set_yaw(&mut self, yaw: f32) {
        self.yaw = yaw;
        self.update();
    }

    /// Incrementally changes the yaw of the [OrbitCamera].
    ///
    /// Arguments:
    ///
    /// * `delta`: The amount by which the yaw will be changed.
    pub fn add_yaw(&mut self, delta: f32) {
        let perc_pitch = 1.0 + (self.pitch.abs() / self.bounds.max_pitch);
        self.set_yaw(self.yaw + delta * self.rotate_scale() * perc_pitch);
    }

    // function easeInOutCubic(x: number): number {
    // return x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2;
    // }

    /// Updates the camera after changing `distance`, `pitch` or `yaw`.
    fn update(&mut self) {
        self.eye = calculate_cartesian_eye_position(self.pitch, self.yaw, self.distance);
        self.znear = self.altitude().max(MIN_ALTITUDE) * 0.5;
        self.zfar = self.distance + GLOBE_RADIUS;
    }

    /// Creates a world-space ray from a given pixel. 
    ///
    /// Arguments:
    ///
    /// * `px`/`py`: physical pixel coords (top-left = 0,0)
    /// * `sw`/`sh`: the surface width and height.
    pub fn ray_from_pixel(&self, px: f32, py: f32, sw: f32, sh: f32) -> Ray {
        // Normalised Device Coords
        let ndc_x = (px / sw) * 2.0 - 1.0;
        let ndc_y = 1.0 - (py / sh) * 2.0;

        let cam_forward = (self.target - self.eye).normalize();
        let cam_right = cam_forward.cross(self.up).normalize();
        let cam_up = cam_right.cross(cam_forward);

        let tan_half_fov = (self.fovy * 0.5).tan();
        let dir = (
            cam_forward
            + cam_right * (ndc_x * tan_half_fov * self.aspect)
            + cam_up * (ndc_y * tan_half_fov)
        ).normalize();

        Ray { origin: self.eye, dir }
    }
}

/// The boundaries for how an [OrbitCamera] can be rotated.
#[derive(Debug, Clone, Copy)]
#[allow(unused)]
pub struct OrbitCameraBounds {
    /// The minimum distance between the eye and the target.
    /// This should not be negative. In order to ensure this the minimum distance
    /// should never be smaller than [f32::EPSILON].
    pub min_distance: Option<f32>,

    /// If set it is not possible to move the camera further from the target
    /// than the specified amount.
    pub max_distance: Option<f32>,

    /// The `min_pitch` can only be between `(-PI / 2, 0]`
    pub min_pitch: f32,

    /// The `min_pitch` can only be between `(0, PI / 2]`
    pub max_pitch: f32,

    /// If set the yaw angle will be constrained. The constrain should be between `[-PI, 0]`.
    pub min_yaw: Option<f32>,

    /// If set the yaw angle will be constrained. The constrain should be between `[0, PI]`.
    pub max_yaw: Option<f32>,
}

impl Default for OrbitCameraBounds {
    fn default() -> Self {
        Self {
            min_distance: None,
            max_distance: None,
            min_pitch: -std::f32::consts::PI / 2.0 + f32::EPSILON,
            max_pitch: std::f32::consts::PI / 2.0 - f32::EPSILON,
            min_yaw: None,
            max_yaw: None,
        }
    }
}

/// Calculates the eye position in cartesian coordinates from spherical coordinates.
///
/// Arguments:
///
/// * `pitch`: The pitch angle in radians.
/// * `yaw`: The yaw angle in radians.
/// * `distance`: The euclidean distance to the target.
fn calculate_cartesian_eye_position(pitch: f32, yaw: f32, distance: f32) -> Vec3 {
    Vec3::new(
        distance * yaw.sin() * pitch.cos(),
        distance * pitch.sin(),
        distance * yaw.cos() * pitch.cos(),
    )
}
