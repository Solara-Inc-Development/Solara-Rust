// Solara valley and optional local cubemap. All sampling is in linear color.
override IS_SRGB: f32 = 1.0;

struct MenuBgUniform {
    resolution_time_mode: vec4<f32>, // x=width, y=height, z=anim_time, w=mode
    extra: vec4<f32>,                // x=gui_scale, y=header_h_px, z=footer_y_px, w=reserved
};

@group(0) @binding(0)
var<uniform> u_bg: MenuBgUniform;

@group(0) @binding(1)
var t_pano: texture_cube<f32>;

@group(0) @binding(2)
var s_pano: sampler;

@group(0) @binding(3)
var valley: texture_2d<f32>;

@group(0) @binding(4)
var valley_sampler: sampler;

struct BgOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_bg(@builtin(vertex_index) vid: u32) -> BgOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = pos[vid];
    var out: BgOut;
    out.clip_pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn dir_for_uv(uv: vec2<f32>, aspect: f32, yaw: f32, pitch: f32, focal: f32) -> vec3<f32> {
    let ndc = vec2<f32>((uv.x * 2.0 - 1.0) * aspect, 1.0 - uv.y * 2.0);
    let local_d = normalize(vec3<f32>(ndc.x, ndc.y, focal));
    let cp = cos(pitch);
    let sp = sin(pitch);
    let cy = cos(yaw);
    let sy = sin(yaw);
    let ry = local_d.y * cp + local_d.z * sp;
    let rz = -local_d.y * sp + local_d.z * cp;
    return normalize(vec3<f32>(local_d.x * cy + rz * sy, ry, -local_d.x * sy + rz * cy));
}

fn sample_cubemap_pano(uv: vec2<f32>, aspect: f32, time: f32) -> vec3<f32> {
    let yaw = time * 0.075;
    let pitch = -0.04 + sin(time * 0.12) * 0.03;
    let dir = dir_for_uv(uv, aspect, yaw, pitch, 1.25);

    // Authentic Minecraft Java panorama soft 9-tap blur (t_pano is Rgba8UnormSrgb -> already linear).
    let e = 0.011;
    let d = e * 0.707;
    var c = textureSample(t_pano, s_pano, dir).rgb * 0.28;
    c += textureSample(t_pano, s_pano, normalize(dir + vec3<f32>(e, 0.0, 0.0))).rgb * 0.10;
    c += textureSample(t_pano, s_pano, normalize(dir - vec3<f32>(e, 0.0, 0.0))).rgb * 0.10;
    c += textureSample(t_pano, s_pano, normalize(dir + vec3<f32>(0.0, e, 0.0))).rgb * 0.10;
    c += textureSample(t_pano, s_pano, normalize(dir - vec3<f32>(0.0, e, 0.0))).rgb * 0.10;
    c += textureSample(t_pano, s_pano, normalize(dir + vec3<f32>(d, d, 0.0))).rgb * 0.08;
    c += textureSample(t_pano, s_pano, normalize(dir + vec3<f32>(-d, d, 0.0))).rgb * 0.08;
    c += textureSample(t_pano, s_pano, normalize(dir + vec3<f32>(d, -d, 0.0))).rgb * 0.08;
    c += textureSample(t_pano, s_pano, normalize(dir + vec3<f32>(-d, -d, 0.0))).rgb * 0.08;
    return c;
}

@fragment
fn fs_bg(in: BgOut) -> @location(0) vec4<f32> {
    let sw = max(u_bg.resolution_time_mode.x, 1.0);
    let sh = max(u_bg.resolution_time_mode.y, 1.0);
    let time = u_bg.resolution_time_mode.z;
    let mode = i32(round(u_bg.resolution_time_mode.w));
    let aspect = sw / sh;

    let dims = vec2<f32>(textureDimensions(valley));
    let scale = aspect * dims.y / dims.x;
    let window = min(vec2<f32>(1.0), vec2<f32>(scale, 1.0 / scale));
    let uv = (in.uv - 0.5) * window + 0.5;
    var col = textureSample(valley, valley_sampler, uv).rgb;
    if (mode == 0) {
        col = sample_cubemap_pano(in.uv, aspect, time);
    }
    if (mode == 2) {
        col = mix(col, vec3<f32>(0.004,0.013,0.025),0.86);
    } else {
        col *= 0.30 + 0.70 * smoothstep(0.04,0.57,in.uv.x);
        col *= 1.0 - smoothstep(0.84,1.0,in.uv.y)*0.65;
    }
    if IS_SRGB < 0.5 {
        col = max(1.055 * pow(col, vec3<f32>(1.0 / 2.4)) - 0.055, vec3<f32>(0.0));
    }
    return vec4<f32>(col, 1.0);
}
