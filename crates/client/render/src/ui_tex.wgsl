// Textured 2D UI shader for runtime-loaded Minecraft GUI sprites, logo, 9-slice buttons,
// crisp bitmap font (nearest), and smoothly rotated splash text (linear).

override IS_SRGB: f32 = 1.0;

@group(0) @binding(0)
var t_gui: texture_2d<f32>;

@group(0) @binding(1)
var s_gui: sampler;

struct UiTexIn {
    @location(0) pos_ndc: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct UiTexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

fn srgb_channel_to_linear(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        srgb_channel_to_linear(c.r),
        srgb_channel_to_linear(c.g),
        srgb_channel_to_linear(c.b),
    );
}

@vertex
fn vs_ui_tex(in: UiTexIn) -> UiTexOut {
    var out: UiTexOut;
    out.clip_pos = vec4<f32>(in.pos_ndc, 0.0, 1.0);
    out.uv = in.uv;
    let rgb = select(in.color.rgb, srgb_to_linear(in.color.rgb), IS_SRGB > 0.5);
    out.color = vec4<f32>(rgb, in.color.a);
    return out;
}

@fragment
fn fs_ui_tex(in: UiTexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(t_gui, s_gui, in.uv);
    let out_col = texel * in.color;
    if (out_col.a < 0.01) {
        discard;
    }
    return out_col;
}
