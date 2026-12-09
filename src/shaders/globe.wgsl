struct Camera {
    view_pos: vec4<f32>,
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    globe: vec4<f32>, // [radius, altitude, ..padding]
};
@group(1) @binding(0)
var<uniform> camera: Camera;

struct Light {
    position: vec4<f32>,
    color: vec4<f32>,
};
@group(2) @binding(0)
var<uniform> light: Light;

@group(0) @binding(0)
var t_diffuse: texture_2d<f32>;
@group(0) @binding(1)
var s_diffuse: sampler;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    let x = f32(i32(vi & 1u) * 4 - 1);
    let y = f32(i32(vi >> 1u) * 4 - 1);
    var out: VsOut;
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    out.ndc = vec2<f32>(x, y);
    return out;
}

struct FsOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

const PI: f32 = 3.14159265358979;

@fragment
fn fs_main(in: VsOut) -> FsOut {
    let r = camera.globe.x;
    let alt = camera.globe.y;

    // Ray from eye
    let origin = camera.view_pos.xyz;
    let far4 = camera.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let dir = normalize(far4.xyz / far4.w - origin);

    // Ray-sphere from altitude
    let b = dot(origin, dir);
    let c = alt * (alt + 2.0 * r);
    let disc = b * b - c;
    if disc < 0.0 || b > 0.0 { discard; }

    let t = c / (-b + sqrt(disc));

    let point = origin + dir * t;   // surface intersection point
    let normal = normalize(point);  // surface normal

    // Equirectangular UV mapping
    let lon = atan2(normal.z, -normal.x);
    let lat = asin(clamp(normal.y, -1.0, 1.0));
    let uv = vec2<f32>(lon / (2.0 * PI) + 0.5, 0.5 - lat / PI);

    let object_color = textureSampleLevel(t_diffuse, s_diffuse, uv, 0.0);

    // Blinn-Phong Lighting TODO: probably gonna change to a different lighting system
    let light_dir = normalize(light.position.xyz - point);
    let view_dir = normalize(origin - point);
    let half_dir = normalize(view_dir + light_dir);

    let ambient_color = light.color.xyz * light.color.a;
    let diffuse_color = light.color.xyz * max(dot(normal, light_dir), 0.0);
    let specular_color = light.color.xyz * pow(max(dot(normal, half_dir), 0.0), 32.0);

    let result = (ambient_color + diffuse_color + specular_color) * object_color.xyz;

    let clip = camera.view_proj * vec4<f32>(point, 1.0);

    var out: FsOut;
    out.color = vec4<f32>(result, object_color.a);
    out.depth = clamp(clip.z / clip.w, 0.0, 1.0);
    return out;
}