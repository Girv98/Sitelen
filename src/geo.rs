use glam::{DVec3, Vec3};

pub const GLOBE_RADIUS: f32 = 10.0;

const TOLERANCE: f64 = 1e-12; // TODO: Smaller?
const TOLERANCE_SQ: f64 = TOLERANCE * TOLERANCE;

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

    /// Angle between two vectors in radians
    pub fn angle(a: DVec3, b: DVec3) -> f64 {
        a.cross(b).length().atan2(a.dot(b))
    }

    /// Slerp between two vectors
    pub fn slerp(a: DVec3, b: DVec3, t: f64) -> DVec3 {
        let theta = Self::angle(a, b);
        let theta_sin = theta.sin();
        if theta_sin.abs() < TOLERANCE { return a }
        (a * ((1.0 - t) * theta).sin() + b * (t * theta).sin()) / theta_sin
    }

    /// de Casteljau Cubic Bezier
    pub fn cubic_point(p: [DVec3; 4], t: f64) -> DVec3 {
        let q0 = Self::slerp(p[0], p[1], t);
        let q1 = Self::slerp(p[1], p[2], t);
        let q2 = Self::slerp(p[2], p[3], t);
        let r0 = Self::slerp(q0, q1, t);
        let r1 = Self::slerp(q1, q2, t);
        Self::slerp(r0, r1, t)
    }

    /// Exponential Map. Walk `tangent` from `anchor` along great circle. 
    pub fn exp_map(anchor: DVec3, tangent: DVec3) -> DVec3 {
        debug_assert!(anchor.is_normalized(), "anchor must be normalised");
        debug_assert!(anchor.dot(tangent).abs() < TOLERANCE, "tangent must be perpendicular");
        let len = tangent.length();
        if len < TOLERANCE { return anchor }
        anchor * len.cos() + (tangent / len) * len.sin()
    }

    /// Inverse of exponential map
    /// 
    /// Gets the tangent at `anchor` that is pointing to `point`
    pub fn log_map(anchor: DVec3, point: DVec3) -> DVec3 {
        debug_assert!(anchor.is_normalized(), "anchor must be normalised");
        debug_assert!(point.is_normalized(), "point must be normalised");
        
        let cos_angle = anchor.dot(point);
        let tangent = point - anchor * cos_angle;
        let len = tangent.length();
        if len < TOLERANCE { 
            DVec3::ZERO 
        } else { 
            (tangent / len) * len.atan2(cos_angle) 
        }
    }

    /// Angle between `self` and `other` in radians
    pub fn angle_to(&self, other: &Self) -> f64 {
        Self::angle(self.0, other.0)
    }

    /// Simple slerp from `self` to `other` along the great circle
    pub fn slerp_to(&self, other: &Self, t: f64) -> DVec3 {
        Self::slerp(self.0, other.0, t)
    }

    /// Slerp from `self` to `other` using the precalculated angle between them
    pub fn slerp_with_angle(&self, other: &Self, theta: f64, theta_sin: f64, t: f64) -> DVec3 {
        if theta_sin.abs() < TOLERANCE { return self.0 }
        (self.0 * ((1.0 - t) * theta).sin() + other.0 * (t * theta).sin()) / theta_sin
    }

    /// Points along the arc from `self` to `other` including endpoints
    pub fn arc(&self, other: &Self, max_step: f64) -> Vec<DVec3> {
        let angle_to = self.angle_to(other);
        let angle_sin = angle_to.sin();
        let num_steps = ((angle_to / max_step).ceil() as usize).max(1);
        (0..=num_steps).map(|i| self.slerp_with_angle(other, angle_to, angle_sin, i as f64 / num_steps as f64)).collect()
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
    let ray_dir = ray.dir.as_dvec3().normalize();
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Corner, // TODO: Corners should have handles actually
    Smooth,
    Symmetric,
}

#[derive(Debug, Clone, Copy)]
pub struct Node {
    pub kind: NodeKind,
    pub anchor: GeoPoint,
    pub in_handle: DVec3,
    pub out_handle: DVec3,
}

impl Node {
    pub fn corner(anchor: GeoPoint) -> Self {
        Self { anchor, in_handle: DVec3::ZERO, out_handle: DVec3::ZERO, kind: NodeKind::Corner }
    }

    fn to_tangent(&self, vector: DVec3) -> DVec3 {
        vector - self.anchor.0 * self.anchor.0.dot(vector)
    }

    pub fn control_in(&self)  -> DVec3 { GeoPoint::exp_map(self.anchor.0, self.in_handle ) }
    pub fn control_out(&self) -> DVec3 { GeoPoint::exp_map(self.anchor.0, self.out_handle) }

    pub fn set_in_handle(&mut self, vector: DVec3) {
        self.in_handle = self.to_tangent(vector);
        match self.kind {
            NodeKind::Corner => {}
            NodeKind::Symmetric => self.out_handle = -self.in_handle,
            NodeKind::Smooth => {
                if self.in_handle.length_squared() > TOLERANCE_SQ {
                    self.out_handle = -self.in_handle.normalize() * self.out_handle.length();
                }
            }
        }
    }

    pub fn set_out_handle(&mut self, vector: DVec3) {
        self.out_handle = self.to_tangent(vector);
        match self.kind {
            NodeKind::Corner => {}
            NodeKind::Symmetric => self.in_handle = -self.out_handle,
            NodeKind::Smooth => {
                if self.out_handle.length_squared() > TOLERANCE_SQ {
                    self.in_handle = -self.out_handle.normalize() * self.in_handle.length();
                }
            }
        }
    }
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PathId(pub u64);

/// NOTE: sRGB format colours, need converting to linear before rendering
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub fill: Option<[f32; 4]>,
    pub stroke: [f32; 4],
    // Stroke width?
}

impl Default for Style {
    fn default() -> Self {
        Self { fill: None, stroke: [0.48, 0.91, 1.0, 1.0] }
    }
}

pub fn srgb_to_linear(colour: [f32; 3]) -> [f32; 3] {
    colour.map(|val| if val <= 0.04045 { val / 12.92 } else { ((val + 0.055) / 1.055).powf(2.4) })
}

#[derive(Debug, Default)]
pub struct Path {
    pub id: PathId,
    pub name: String,
    pub nodes: Vec<Node>,
    pub closed: bool,
    pub style: Style,
}

impl Path {
    fn segment_count(&self) -> usize {
        if self.closed && self.nodes.len() > 1 {
            self.nodes.len()
        } else { 
            self.nodes.len().saturating_sub(1) 
        }
    }

    /// Control points of given segment.
    /// Wraps if path is closed
    fn segment(&self, segment: usize) -> [DVec3; 4] {
        let a = &self.nodes[segment];
        let b = &self.nodes[(segment + 1) % self.nodes.len()];
        [a.anchor.0, a.control_out(), b.control_in(), b.anchor.0]
    }

    // Samples one cubic segment including endpoints without allocating
    fn append_cubic(out: &mut Vec<DVec3>, points: [DVec3; 4], max_step: f64, skip_first: bool) {
        debug_assert!(max_step > 0.0);
        let chord_len = GeoPoint::angle(points[0], points[1]) + GeoPoint::angle(points[1], points[2]) + GeoPoint::angle(points[2], points[3]);
        let sub_count = ((chord_len / max_step).ceil() as usize).max(1);

        let start = usize::from(skip_first);
        out.extend((start..=sub_count).map(|step| GeoPoint::cubic_point(points, step as f64 / sub_count as f64)));
    }

    /// Samples one cubic segment including endpoints
    pub fn sample_cubic(points: [DVec3; 4], max_step: f64) -> Vec<DVec3> {
        let mut out = Vec::new();
        Self::append_cubic(&mut out, points, max_step, false);
        out
    }

    /// Sample points along the path of cubic bezier
    pub fn sample(&self, max_step: f64) -> Vec<DVec3> {
        let mut out = Vec::with_capacity(1);

        for segment in 0..self.segment_count() {
            Self::append_cubic(&mut out, self.segment(segment), max_step, segment > 0);
        }
        if out.is_empty() && let Some(first_node) = self.nodes.first() {
            out.push(first_node.anchor.0);
        }
        out
    }
}


#[derive(Debug, Default)]
pub struct Document {
    // Probably want to be in layers
    pub paths: Vec<Path>,
    next_id: u64,
}

impl Document {
    fn new_path(&mut self) -> Path {
        let id = PathId(self.next_id);
        self.next_id += 1;
        Path {
            id,
            name: format!("Path {}", id.0 + 1),
            nodes: Vec::new(),
            closed: false,
            style: Style::default(),
        }
    }
    
    pub fn add_point(&mut self, point: GeoPoint) {
        if self.paths.is_empty() {
            let path = self.new_path();
            self.paths.push(path);
        }
        self.paths.last_mut().unwrap().nodes.push(Node::corner(point));
    }

    pub fn finish_path(&mut self) {
        if self.paths.last().is_some_and(|p| !p.nodes.is_empty()) {
            let path = self.new_path();
            self.paths.push(path);
        }
    }

    pub fn last_anchor(&self) -> Option<GeoPoint> {
        self.last_node().map(|node| node.anchor)
    }

    pub fn last_node(&self) -> Option<&Node> {
        self.paths.last().and_then(|p| p.nodes.last())
    }

    pub fn last_node_mut(&mut self) -> Option<&mut Node> {
        self.paths.last_mut().and_then(|p| p.nodes.last_mut())
    }

    pub fn path(&self, id: PathId) -> Option<&Path> {
        self.paths.iter().find(|p| p.id == id)
    }

    pub fn path_mut(&mut self, id: PathId) -> Option<&mut Path> {
        self.paths.iter_mut().find(|p| p.id == id)
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_with_no_handles_stay_on_the_great_circle() {
        let a = GeoPoint::from_lat_lon(0.2, 0.3);
        let b = GeoPoint::from_lat_lon(-0.4, 1.9);
        let mid = GeoPoint::cubic_point([a.0, a.0, b.0, b.0], 0.5);
        assert!(mid.distance(GeoPoint::slerp(a.0, b.0, 0.5)) < TOLERANCE);
    }
}