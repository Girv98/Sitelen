struct Camera {
    view_pos: vec4<f32>,
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    globe: vec4<f32>,
};
@group(0) @binding(0)
var<uniform> camera: Camera;

struct MarkerParams {
    viewport: vec2<f32>,
    radius_px: f32,
    _pad: f32,
};
@group(1) @binding(0)
var<uniform> params: MarkerParams;

struct Instance {
    @location(0) position: vec3<f32>,
    @location(1) color: vec3<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) color: vec3<f32>,
};

var<private> corners: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
);

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: Instance) -> VsOut {
    let corner = corners[vi];

    let to_eye = camera.view_pos.xyz - inst.position;
    let dist = length(to_eye);
    let lift = max(dist * 0.005, 0.0005);
    let lifted = inst.position + (to_eye / dist) * lift;

    var clip = camera.view_proj * vec4<f32>(lifted, 1.0);

    let offset_ndc = corner * params.radius_px * 2.0 / params.viewport;
    clip = vec4<f32>(clip.xy + offset_ndc * clip.w, clip.z, clip.w);

    var out: VsOut;
    out.clip = clip;
    out.local = corner;
    out.color = inst.color;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let d = length(in.local);
    let aa = fwidth(d);

    let alpha = 1.0 - smoothstep(1.0 - aa, 1.0, d);
    if alpha <= 0.0 {
        discard;
    }

    let ring = smoothstep(0.65 - aa, 0.65, d);
    let color = mix(in.color, vec3<f32>(0.05), ring);
    return vec4<f32>(color, alpha);
}