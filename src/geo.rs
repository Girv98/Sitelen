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
}

pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3, // normalized
}

/// Intersect a ray with a sphere centred at the origin.
/// Returns the nearest hit in front of the ray origin.
pub fn ray_sphere(ray: &Ray, radius: f32) -> Option<DVec3> {
    let ray_origin = ray.origin.as_dvec3();
    let ray_dir = ray.dir.as_dvec3();
    let radius = radius as f64;

    let b = ray_origin.dot(ray_dir);
    let c = ray_origin.length_squared() - radius * radius; // L^2 - R^2
    let disc = b * b - c;
    if disc < 0.0 { return None } // missed
    let t = -b - disc.sqrt();
    if t < 0.0 { return None } // sphere is behind the ray (or origin is inside it)
    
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