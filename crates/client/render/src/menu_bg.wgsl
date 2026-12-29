// Authentic Minecraft-style menu backdrop shader (linear-correct for sRGB swapchains):
//   mode == 0: Runtime-loaded player panorama_0..5.png cubemap (slow pan + classic soft blur)
//   mode == 1: Clean-room GPU raymarched 3D sunlit voxel panorama fallback (rich daylight sky,
//              broad plains & cliffs, lush oak forest, shimmering lake, drifting blocky clouds)
//   mode == 2: Classic darkened tiled 16x16 dirt/menu background with header/footer shadow bands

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
var t_dirt: texture_2d<f32>;

@group(0) @binding(4)
var s_dirt: sampler;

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

fn hash21(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    var v = 0.0;
    var amp = 0.5;
    var q = p;
    for (var i = 0; i < 4; i++) {
        v += amp * value_noise(q);
        q = q * 2.02 + vec2<f32>(17.1, 31.7);
        amp *= 0.5;
    }
    return v;
}

// Broad rolling Minecraft plains, cliffs, and a scenic calm lake near the camera.
fn terrain_height(bx: i32, bz: i32) -> i32 {
    let p = vec2<f32>(f32(bx), f32(bz));
    let dist_origin = length(p);
    let macro_n = fbm(p * 0.014 + vec2<f32>(8.7, -3.2));
    let detail = value_noise(p * 0.036 + vec2<f32>(-11.4, 5.1));
    // Smooth terraces prevent noisy 1-block checkerboard hillsides
    var h = 9.0 + pow(macro_n, 1.35) * 18.0 + detail * 2.5;
    // Dramatic distant mountain rim for skyline silhouette
    let rim = smoothstep(38.0, 82.0, dist_origin);
    h += rim * (fbm(p * 0.022 + vec2<f32>(21.0, 14.0)) * 16.0);
    // Open calm bay encircling the camera view
    let bay = 1.0 - smoothstep(14.0, 38.0, dist_origin);
    h -= bay * 9.0;
    return i32(floor(h));
}

fn block_grain(p: vec3<f32>) -> f32 {
    let q = floor(p * 8.0);
    return (hash21(q.xz + q.y * 19.3) - 0.5) * 0.08;
}

fn sample_tree(bx: i32, by: i32, bz: i32, th: i32) -> vec4<f32> {
    let water_lvl = 11;
    if (th <= water_lvl + 1 || th >= 23) {
        return vec4<f32>(0.0);
    }
    let cell_x = i32(floor(f32(bx) / 9.0));
    let cell_z = i32(floor(f32(bz) / 9.0));
    let hsh = hash21(vec2<f32>(f32(cell_x) * 3.1, f32(cell_z) * 5.7));
    if (hsh < 0.45) {
        return vec4<f32>(0.0);
    }
    let ox = cell_x * 9 + 3 + i32(floor(fract(hsh * 13.7) * 3.0));
    let oz = cell_z * 9 + 3 + i32(floor(fract(hsh * 29.3) * 3.0));
    let base_h = terrain_height(ox, oz);
    if (base_h <= water_lvl + 1 || base_h >= 23) {
        return vec4<f32>(0.0);
    }
    let trunk_h = 4 + i32(floor(fract(hsh * 7.1) * 2.0));
    let dx = abs(bx - ox);
    let dz = abs(bz - oz);
    let dy = by - base_h;
    if (dx == 0 && dz == 0 && dy >= 1 && dy <= trunk_h) {
        return vec4<f32>(0.36, 0.24, 0.13, 1.0);
    }
    if (dy >= trunk_h - 1 && dy <= trunk_h + 2) {
        let rad = select(1, 2, dy <= trunk_h);
        if (dx <= rad && dz <= rad && !(dy == trunk_h + 2 && dx == 1 && dz == 1) && !(dy <= trunk_h && dx == 2 && dz == 2 && (hsh > 0.68))) {
            let tint = 0.85 + 0.22 * hash21(vec2<f32>(f32(bx) * 2.3 + f32(by), f32(bz) * 1.9));
            return vec4<f32>(0.22 * tint, 0.49 * tint, 0.14 * tint, 1.0);
        }
    }
    return vec4<f32>(0.0);
}

// Sky palette tuned in sRGB space (converted to linear before output) matching classic Minecraft daylight.
fn sky_color_srgb(dir: vec3<f32>, sun_dir: vec3<f32>, time: f32) -> vec3<f32> {
    let elev = clamp(dir.y, -0.2, 1.0);
    let horizon = vec3<f32>(0.75, 0.85, 1.00);
    let zenith = vec3<f32>(0.42, 0.62, 0.99);
    let warm = vec3<f32>(1.00, 0.90, 0.72);
    var col = mix(horizon, zenith, pow(max(elev, 0.0), 0.48));

    let sun_dot = max(dot(dir, sun_dir), 0.0);
    col = mix(col, warm, pow(sun_dot, 8.0) * 0.35);

    let u_axis = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), sun_dir));
    let v_axis = cross(sun_dir, u_axis);
    if (dot(dir, sun_dir) > 0.0) {
        let sx = dot(dir, u_axis) / max(dot(dir, sun_dir), 0.001);
        let sy = dot(dir, v_axis) / max(dot(dir, sun_dir), 0.001);
        if (abs(sx) < 0.055 && abs(sy) < 0.055) {
            col = vec3<f32>(1.0, 0.98, 0.84);
        } else if (abs(sx) < 0.095 && abs(sy) < 0.095) {
            col = mix(col, vec3<f32>(1.0, 0.95, 0.76), 0.38);
        }
    }

    if (dir.y > 0.03) {
        let cloud_t = 60.0 / dir.y;
        let cp = dir.xz * cloud_t + vec2<f32>(time * 1.1, time * 0.25);
        let cell = floor(cp / 12.0);
        let cl = fbm(cell * 0.22);
        if (cl > 0.54 && cloud_t < 900.0) {
            let fade = smoothstep(0.03, 0.16, dir.y) * (1.0 - smoothstep(260.0, 880.0, cloud_t));
            col = mix(col, vec3<f32>(0.97, 0.98, 1.0), fade * 0.85);
        }
    }
    return col;
}

fn trace_voxel_dir_srgb(dir: vec3<f32>, ro: vec3<f32>, sun_dir: vec3<f32>, time: f32) -> vec3<f32> {
    let water_lvl = 11.0;
    var cell = floor(ro);
    let step_s = select(vec3<f32>(-1.0), vec3<f32>(1.0), dir >= vec3<f32>(0.0));
    let safe_dir = select(dir, step_s * 1e-5, abs(dir) < vec3<f32>(1e-5));
    let t_delta = abs(1.0 / safe_dir);
    var t_max = select(
        (ro - cell) * t_delta,
        (cell + 1.0 - ro) * t_delta,
        dir >= vec3<f32>(0.0),
    );
    t_max = select(t_max, vec3<f32>(1e9), abs(dir) < vec3<f32>(1e-5));

    var hit_col = vec3<f32>(0.0);
    var hit_dist = 1000.0;
    var hit = false;
    var normal = vec3<f32>(0.0, 1.0, 0.0);

    for (var i = 0; i < 96; i++) {
        let bx = i32(cell.x);
        let by = i32(cell.y);
        let bz = i32(cell.z);
        let th = terrain_height(bx, bz);
        let cur_t = min(t_max.x, min(t_max.y, t_max.z));

        if (f32(by) <= water_lvl && by > th) {
            hit = true;
            hit_dist = max(cur_t, 0.0);
            let hp = ro + dir * hit_dist;
            let refl_dir = normalize(vec3<f32>(dir.x, abs(dir.y), dir.z));
            let refl = sky_color_srgb(refl_dir, sun_dir, time);
            let ripple = sin(hp.x * 1.4 + time * 1.4) * cos(hp.z * 1.3 - time * 1.1) * 0.025;
            let water_base = vec3<f32>(0.16, 0.42, 0.80) + ripple;
            let fres = clamp(pow(1.0 - max(dot(-dir, vec3<f32>(0.0, 1.0, 0.0)), 0.0), 3.0), 0.16, 0.62);
            hit_col = mix(water_base, refl, fres);
            normal = vec3<f32>(0.0, 1.0, 0.0);
            break;
        }

        if (by <= th) {
            hit = true;
            hit_dist = max(cur_t, 0.0);
            let hp = ro + dir * hit_dist;
            let g = block_grain(hp);
            if (by == th && th <= 12) {
                hit_col = vec3<f32>(0.84, 0.78, 0.56) + g;
            } else if (by == th && th >= 26) {
                hit_col = vec3<f32>(0.91, 0.94, 0.97) + g * 0.4;
            } else if (by == th && normal.y > 0.5) {
                hit_col = vec3<f32>(0.37, 0.62, 0.22) + g;
            } else if (by >= th - 2 && th < 24) {
                hit_col = vec3<f32>(0.48, 0.34, 0.22) + g;
            } else {
                hit_col = vec3<f32>(0.46, 0.47, 0.49) + g;
            }
            if (by == th && normal.y < 0.5 && th > 12 && th < 26 && fract(hp.y) > 0.72) {
                hit_col = vec3<f32>(0.34, 0.58, 0.20) + g;
            }
            break;
        }

        if (by > th && by <= th + 9) {
            let tree = sample_tree(bx, by, bz, th);
            if (tree.a > 0.5) {
                hit = true;
                hit_dist = max(cur_t, 0.0);
                hit_col = tree.rgb + block_grain(ro + dir * hit_dist) * 0.5;
                break;
            }
        }

        if (t_max.x < t_max.y && t_max.x < t_max.z) {
            cell.x += step_s.x;
            t_max.x += t_delta.x;
            normal = vec3<f32>(-step_s.x, 0.0, 0.0);
        } else if (t_max.y < t_max.z) {
            cell.y += step_s.y;
            t_max.y += t_delta.y;
            normal = vec3<f32>(0.0, -step_s.y, 0.0);
        } else {
            cell.z += step_s.z;
            t_max.z += t_delta.z;
            normal = vec3<f32>(0.0, 0.0, -step_s.z);
        }
        if (cur_t > 108.0) {
            break;
        }
    }

    let sky = sky_color_srgb(dir, sun_dir, time);
    if (!hit) {
        return sky;
    }

    var shade = 1.0;
    if (normal.y < -0.5) {
        shade = 0.52;
    } else if (abs(normal.x) > 0.5) {
        shade = 0.70;
    } else if (abs(normal.z) > 0.5) {
        shade = 0.82;
    }
    let lit = hit_col * shade;
    let fog = smoothstep(38.0, 102.0, hit_dist);
    return mix(lit, sky, fog);
}

fn voxel_pano_linear(uv: vec2<f32>, aspect: f32, time: f32) -> vec3<f32> {
    let yaw = time * 0.06 + 0.55;
    let pitch = -0.04 + sin(time * 0.14) * 0.025;
    let ndc = vec2<f32>((uv.x * 2.0 - 1.0) * aspect, 1.0 - uv.y * 2.0);
    let focal = 1.45;
    let local_d = normalize(vec3<f32>(ndc.x, ndc.y, focal));

    let cp = cos(pitch);
    let sp = sin(pitch);
    let cy = cos(yaw);
    let sy = sin(yaw);
    let rx = local_d.x;
    let ry = local_d.y * cp + local_d.z * sp;
    let rz = -local_d.y * sp + local_d.z * cp;
    let dir = normalize(vec3<f32>(rx * cy + rz * sy, ry, -rx * sy + rz * cy));

    let sun_dir = normalize(vec3<f32>(-0.55, 0.44, 0.70));
    let ro = vec3<f32>(sin(time * 0.03) * 2.5, 25.5, cos(time * 0.03) * 2.5);
    let c_srgb = trace_voxel_dir_srgb(dir, ro, sun_dir, time);
    return select(c_srgb, srgb_to_linear(c_srgb), IS_SRGB > 0.5);
}

fn sample_cubemap_pano(uv: vec2<f32>, aspect: f32, time: f32) -> vec3<f32> {
    let yaw = time * 0.08;
    let pitch = -0.05 + sin(time * 0.13) * 0.035;
    let ndc = vec2<f32>((uv.x * 2.0 - 1.0) * aspect, 1.0 - uv.y * 2.0);
    let local_d = normalize(vec3<f32>(ndc.x, ndc.y, 1.35));
    let cp = cos(pitch);
    let sp = sin(pitch);
    let cy = cos(yaw);
    let sy = sin(yaw);
    let ry = local_d.y * cp + local_d.z * sp;
    let rz = -local_d.y * sp + local_d.z * cp;
    let dir = normalize(vec3<f32>(local_d.x * cy + rz * sy, ry, -local_d.x * sy + rz * cy));

    // Soft classic Minecraft panorama 5-tap blur (t_pano is Rgba8UnormSrgb -> already linear!)
    let e = 0.012;
    var c = textureSample(t_pano, s_pano, dir).rgb * 0.40;
    c += textureSample(t_pano, s_pano, normalize(dir + vec3<f32>(e, 0.0, 0.0))).rgb * 0.15;
    c += textureSample(t_pano, s_pano, normalize(dir - vec3<f32>(e, 0.0, 0.0))).rgb * 0.15;
    c += textureSample(t_pano, s_pano, normalize(dir + vec3<f32>(0.0, e, 0.0))).rgb * 0.15;
    c += textureSample(t_pano, s_pano, normalize(dir - vec3<f32>(0.0, e, 0.0))).rgb * 0.15;
    return c;
}

@fragment
fn fs_bg(in: BgOut) -> @location(0) vec4<f32> {
    let sw = max(u_bg.resolution_time_mode.x, 1.0);
    let sh = max(u_bg.resolution_time_mode.y, 1.0);
    let time = u_bg.resolution_time_mode.z;
    let mode = i32(round(u_bg.resolution_time_mode.w));
    let aspect = sw / sh;

    if (mode == 2) {
        // Authentic darkened tiled Minecraft dirt background (t_dirt is Rgba8UnormSrgb -> already linear!)
        let gui_scale = max(u_bg.extra.x, 1.0);
        let tile_px = 32.0 * gui_scale;
        let py = in.uv.y * sh;
        let px_uv = vec2<f32>(in.uv.x * sw / tile_px, py / tile_px);
        let tex = textureSample(t_dirt, s_dirt, px_uv).rgb;
        let header_h = u_bg.extra.y;
        let footer_y = u_bg.extra.z;
        let in_band = (py < header_h) || (py > footer_y);
        // Multiply in linear space (0.06 ≈ sRGB 0.28 list, 0.16 ≈ sRGB 0.44 header/footer)
        var bright = select(0.055, 0.15, in_band);
        if (py >= header_h && py < header_h + 6.0 * gui_scale) {
            let t = (py - header_h) / (6.0 * gui_scale);
            bright *= mix(0.18, 1.0, t);
        }
        if (py <= footer_y && py > footer_y - 6.0 * gui_scale) {
            let t = (footer_y - py) / (6.0 * gui_scale);
            bright *= mix(0.18, 1.0, t);
        }
        var col = tex * bright;
        if (abs(py - header_h) < 1.0 || abs(py - footer_y) < 1.0) {
            col = vec3<f32>(0.0, 0.0, 0.0);
        }
        return vec4<f32>(col, 1.0);
    }

    var col: vec3<f32>;
    if (mode == 0) {
        col = sample_cubemap_pano(in.uv, aspect, time);
    } else {
        col = voxel_pano_linear(in.uv, aspect, time);
    }

    let dist_c = length((in.uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(1.15, 1.0));
    let vig = 1.0 - smoothstep(0.42, 1.12, dist_c) * 0.26;
    col = col * vig;
    return vec4<f32>(col, 1.0);
}
