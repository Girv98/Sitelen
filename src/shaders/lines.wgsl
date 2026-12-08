struct Camera {
    view_pos: vec4<f32>,
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    globe: vec4<f32>,
};
@group(0) @binding(0)
var<uniform> camera: Camera;

struct LineParams {
    viewport: vec2<f32>,
    width_px: f32,
    _pad: f32,
};
@group(1) @binding(0)
var<uniform> params: LineParams;

struct Instance {
    @location(0) a: vec3<f32>,
    @location(1) b: vec3<f32>,
    @location(2) color: vec3<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) across: f32, // -1..1 across the line width
    @location(1) color: vec3<f32>,
};

var<private> quad: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(0.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
);

fn lifted_clip(p: vec3<f32>) -> vec4<f32> {
    let to_eye = camera.view_pos.xyz - p;
    let dist = length(to_eye);
    let lift = max(dist * 0.003, 0.0003);
    return camera.view_proj * vec4<f32>(p + (to_eye / dist) * lift, 1.0);
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: Instance) -> VsOut {
    let quad_vert = quad[vi];
    let clip_a = lifted_clip(inst.a);
    let clip_b = lifted_clip(inst.b);

    let screen_a = (clip_a.xy / clip_a.w) * 0.5 * params.viewport;
    let screen_b = (clip_b.xy / clip_b.w) * 0.5 * params.viewport;
    let delta = screen_b - screen_a;
    let len = length(delta);
    var dir = vec2<f32>(1.0, 0.0);
    if len > 1e-6 { dir = delta / len; }
    
    let normal = vec2<f32>(-dir.y, dir.x);
    let offset_px = (normal * quad_vert.y + dir * (quad_vert.x * 2.0 - 1.0)) * (params.width_px * 0.5);
    let offset_ndc = offset_px * 2.0 / params.viewport;

    var clip = select(clip_a, clip_b, quad_vert.x > 0.5);
    clip = vec4<f32>(clip.xy + offset_ndc * clip.w, clip.z, clip.w);

    var out: VsOut;
    out.clip = clip;
    out.across = quad_vert.y;
    out.color = inst.color;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let d = abs(in.across);
    let aa = fwidth(d);
    let alpha = 1.0 - smoothstep(1.0 - aa, 1.0, d);
    return vec4<f32>(in.color, alpha);
}