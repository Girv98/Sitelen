use glam::{DVec3, Vec3};

pub const GLOBE_RADIUS: f32 = 10.0;

/// A point on the globe canvas
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeoPoint(pub DVec3);

impl GeoPoint {
    /// Build from a point on the rendered sphere surface
    pub fn from_surface_point(p: DVec3) -> Self {
        Self(p.normalize())
    }

    /// Latitude in radians, range `[-Pi/2, Pi/2]`
    pub fn lat(&self) -> f64 {
        self.0.y.clamp(-1.0, 1.0).asin()
    }

    /// Longitude in radians, range `(-Pi, Pi]`
    pub fn lon(&self) -> f64 {
        self.0.z.atan2(-self.0.x)
    }

    /// Latitude and Longitude in degrees
    pub fn lat_lon_degrees(&self) -> (f64, f64) {
        (self.lat().to_degrees(), self.lon().to_degrees())
    }

    pub fn from_lat_lon(lat: f64, lon: f64) -> Self {
        let (sin_lat, cos_lat) = lat.sin_cos();
        let (sin_lon, cos_lon) = lon.sin_cos();
        Self(DVec3::new(-cos_lat * cos_lon, sin_lat, cos_lat * sin_lon))
    }

    /// Position on the rendered sphere
    pub fn as_world(&self, radius: f32) -> Vec3 {
        self.0.as_vec3() * radius
    }

    /// Angle between `self` and `other` in radians
    pub fn angle_to(&self, other: &GeoPoint) -> f64 {
        self.0.cross(other.0).length().atan2(self.0.dot(other.0))
    }

    /// Simple slerp algo from `self` to `other` along the great circle
    pub fn slerp(&self, other: &GeoPoint, t: f64) -> DVec3 {
        let theta = self.angle_to(other);
        let theta_sin = theta.sin();
        if theta_sin.abs() < 1e-12 { return self.0 }
        (self.0 * ((1.0 - t) * theta).sin() + other.0 * (t * theta).sin()) / theta_sin
    }

    /// Slerp from `self` to `other` using the precalculated angle between them
    pub fn slerp_with_angle(&self, theta: f64, other: &GeoPoint, t: f64) -> DVec3 {
        let theta_sin = theta.sin();
        if theta_sin.abs() < 1e-12 { return self.0 }
        (self.0 * ((1.0 - t) * theta).sin() + other.0 * (t * theta).sin()) / theta_sin
    }

    /// Points along the arc from `self` to `other` including endpoints
    pub fn arc(&self, other: &GeoPoint, max_step: f64) -> Vec<DVec3> {
        let angle_to = self.angle_to(other);
        let num_steps = ((angle_to / max_step).ceil() as usize).max(1);
        (0..=num_steps).map(|i| self.slerp_with_angle(angle_to, other, i as f64 / num_steps as f64)).collect()
    }
}

pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3, // normalized
}

/// Intersect a ray with a sphere centred at the origin.
/// Returns nearest hit in front of the ray origin.
pub fn ray_sphere(ray: &Ray, radius: f32) -> Option<DVec3> {
    let ray_origin = ray.origin.as_dvec3();
    let ray_dir = ray.dir.as_dvec3();
    let radius = radius as f64;

    let b = ray_origin.dot(ray_dir);
    let c = ray_origin.length_squared() - radius * radius; // L^2 - R^2
    let disc = b * b - c;
    if disc < 0.0 { return None } // missed
    let t = -b - disc.sqrt();
    // sphere is behind the ray or origin is inside 
    // NOTE: this should never happen as ray origin is from camera eye 
    // and camera is always above the globe
    if t < 0.0 { return None } 
    
    Some(ray_origin + ray_dir * t)
}

#[derive(Debug, Default)]
pub struct Path {
    pub points: Vec<GeoPoint>,
    // Fill colour?
}

#[derive(Debug, Default)]
pub struct Document {
    // Probably want to be in layers
    pub paths: Vec<Path>,
}

impl Document {
    pub fn add_point(&mut self, p: GeoPoint) {
        if self.paths.is_empty() {
            self.paths.push(Path::default());
        }
        self.paths.last_mut().unwrap().points.push(p);
    }

    pub fn finish_path(&mut self) {
        if self.paths.last().is_some_and(|p| !p.points.is_empty()) {
            self.paths.push(Path::default());
        }
    }
}