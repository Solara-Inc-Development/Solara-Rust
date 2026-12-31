// Authentic Minecraft-style menu backdrop shader (linear-correct for sRGB swapchains):
//   mode == 0: Runtime-loaded player panorama_0..5.png cubemap (slow pan + classic soft blur)
//   mode == 1: Clean-room GPU raymarched eye-level 3D autumn forest panorama fallback (blurred
//              like a real Minecraft title screen so buttons/logo pop cleanly with zero harsh rings)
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

// Gentle asymmetric forested hillside with a winding dirt path — zero concentric rings.
fn terrain_height(bx: i32, bz: i32) -> i32 {
    let p = vec2<f32>(f32(bx), f32(bz));
    let base = fbm(p * 0.022 + vec2<f32>(3.4, -7.1));
    let ridge = value_noise(p * 0.055 + vec2<f32>(-5.2, 9.8));
    // Keep foreground clearing gently rolling around y=10..12, higher rocky/wooded slope behind
    let slope = clamp((f32(bz) + 12.0) * 0.08, -1.5, 4.0);
    let h = 9.0 + base * 5.0 + ridge * 1.4 + slope;
    return i32(floor(h));
}

// 16x16 voxel texel noise matching crisp Minecraft pixel-art block grain.
fn texel_grain(hp: vec3<f32>, normal: vec3<f32>) -> f32 {
    let q = floor(hp * 16.0);
    let uv = select(
        select(vec2<f32>(q.x, q.y), vec2<f32>(q.z, q.y), abs(normal.x) > 0.5),
        vec2<f32>(q.x, q.z),
        abs(normal.y) > 0.5,
    );
    return (hash21(uv) - 0.5) * 0.14;
}

// Autumn birch & dappled oak woodland trees (warm orange/amber/crimson foliage, birch bark bands).
fn sample_tree(bx: i32, by: i32, bz: i32, hp: vec3<f32>, normal: vec3<f32>) -> vec4<f32> {
    let cell_x = i32(floor(f32(bx) / 7.0));
    let cell_z = i32(floor(f32(bz) / 7.0));
    let hsh = hash21(vec2<f32>(f32(cell_x) * 4.7 + 1.3, f32(cell_z) * 7.9 - 2.1));
    if (hsh < 0.24) {
        return vec4<f32>(0.0);
    }
    let ox = cell_x * 7 + 2 + i32(floor(fract(hsh * 13.7) * 3.0));
    let oz = cell_z * 7 + 2 + i32(floor(fract(hsh * 29.3) * 3.0));
    // Leave a small clearing directly around the camera eye position so trunks never block the lens.
    if (ox * ox + oz * oz < 20) {
        return vec4<f32>(0.0);
    }
    // Keep the winding path clear of trunks.
    let path_center = sin(f32(oz) * 0.08) * 5.0;
    if (abs(f32(ox) - path_center) < 2.2) {
        return vec4<f32>(0.0);
    }
    let base_h = terrain_height(ox, oz);
    if (by < base_h + 1 || by > base_h + 11) {
        return vec4<f32>(0.0);
    }
    let is_birch = hsh > 0.62;
    let trunk_h = 5 + i32(floor(fract(hsh * 17.3) * 3.0));
    let dx = abs(bx - ox);
    let dz = abs(bz - oz);
    let dy = by - base_h;
    if (dx == 0 && dz == 0 && dy >= 1 && dy <= trunk_h) {
        let g = texel_grain(hp, normal);
        if (is_birch) {
            let py = floor(hp.y * 16.0);
            let px = floor((hp.x + hp.z) * 16.0);
            let stripe = hash21(vec2<f32>(floor(px * 0.33), py)) > 0.78;
            let bark = select(vec3<f32>(0.84, 0.83, 0.80), vec3<f32>(0.24, 0.23, 0.22), stripe);
            return vec4<f32>(bark + g * 0.45, 1.0);
        }
        return vec4<f32>(vec3<f32>(0.30, 0.22, 0.14) + g * 0.6, 1.0);
    }
    if (dy >= trunk_h - 2 && dy <= trunk_h + 2) {
        let rad = select(1, 2, dy <= trunk_h);
        if (dx <= rad && dz <= rad && !(dy == trunk_h + 2 && dx == 1 && dz == 1)) {
            let corner_skip = (dy <= trunk_h && dx == 2 && dz == 2 && hash21(vec2<f32>(f32(bx), f32(bz) + f32(by))) > 0.42);
            if (!corner_skip) {
                let lf = hash21(vec2<f32>(f32(bx) * 3.1 + f32(by) * 1.7, f32(bz) * 2.3));
                var leaf = vec3<f32>(0.76, 0.42, 0.12); // amber orange
                if (hsh < 0.40) {
                    leaf = vec3<f32>(0.68, 0.21, 0.15); // crimson maple
                } else if (is_birch) {
                    leaf = vec3<f32>(0.82, 0.58, 0.18); // golden birch
                } else if (lf > 0.68) {
                    leaf = vec3<f32>(0.54, 0.42, 0.16); // warm olive oak
                }
                let q = floor(hp * 16.0);
                let dapple = hash21(q.xz + q.y * 7.3 + f32(bx) * 0.3);
                let shade = 0.72 + dapple * 0.45;
                return vec4<f32>(leaf * shade, 1.0);
            }
        }
    }
    return vec4<f32>(0.0);
}

fn sky_color_srgb(dir: vec3<f32>, sun_dir: vec3<f32>, time: f32) -> vec3<f32> {
    let elev = clamp(dir.y, -0.2, 1.0);
    let horizon = vec3<f32>(0.74, 0.84, 1.00);
    let zenith = vec3<f32>(0.42, 0.63, 0.99);
    var col = mix(horizon, zenith, pow(max(elev, 0.0), 0.52));

    let sun_dot = max(dot(dir, sun_dir), 0.0);
    col = mix(col, vec3<f32>(1.00, 0.92, 0.76), pow(sun_dot, 10.0) * 0.32);

    if (dir.y > 0.06) {
        let cloud_t = 55.0 / dir.y;
        let cp = dir.xz * cloud_t + vec2<f32>(time * 0.9, time * 0.2);
        let cell = floor(cp / 10.0);
        let cl = fbm(cell * 0.22);
        if (cl > 0.55 && cloud_t < 750.0) {
            let fade = smoothstep(0.06, 0.20, dir.y) * (1.0 - smoothstep(260.0, 740.0, cloud_t));
            col = mix(col, vec3<f32>(0.97, 0.98, 1.0), fade * 0.80);
        }
    }
    return col;
}

fn trace_voxel_dir_srgb(dir: vec3<f32>, ro: vec3<f32>, sun_dir: vec3<f32>, time: f32) -> vec3<f32> {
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

    for (var i = 0; i < 84; i++) {
        let bx = i32(cell.x);
        let by = i32(cell.y);
        let bz = i32(cell.z);
        let th = terrain_height(bx, bz);
        let cur_t = min(t_max.x, min(t_max.y, t_max.z));

        if (by <= th) {
            hit = true;
            hit_dist = max(cur_t, 0.0);
            let hp = ro + dir * hit_dist;
            let g = texel_grain(hp, normal);
            let path_center = sin(f32(bz) * 0.08) * 5.0;
            let on_path = abs(f32(bx) - path_center) < 1.9 + value_noise(vec2<f32>(f32(bx), f32(bz)) * 0.3) * 0.8;
            let leaf_litter = hash21(vec2<f32>(f32(bx) * 1.7, f32(bz) * 2.9));
            if (by == th && normal.y > 0.5) {
                if (on_path) {
                    // Warm ochre packed dirt path
                    hit_col = vec3<f32>(0.59, 0.43, 0.25) + g;
                } else if (leaf_litter > 0.52) {
                    // Podzol / fallen autumn leaves
                    hit_col = vec3<f32>(0.50, 0.30, 0.16) + g;
                } else if (leaf_litter > 0.22) {
                    // Warm moss/autumn grass
                    hit_col = vec3<f32>(0.42, 0.44, 0.19) + g;
                } else {
                    // Coarse dirt
                    hit_col = vec3<f32>(0.44, 0.31, 0.20) + g;
                }
            } else if (by >= th - 2) {
                hit_col = vec3<f32>(0.44, 0.30, 0.19) + g;
            } else {
                hit_col = vec3<f32>(0.45, 0.44, 0.43) + g;
            }
            break;
        }

        if (by > th && by <= th + 11) {
            let hp = ro + dir * max(cur_t, 0.0);
            let tree = sample_tree(bx, by, bz, hp, normal);
            if (tree.a > 0.5) {
                hit = true;
                hit_dist = max(cur_t, 0.0);
                hit_col = tree.rgb;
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
        if (cur_t > 64.0) {
            break;
        }
    }

    let sky = sky_color_srgb(dir, sun_dir, time);
    if (!hit) {
        return sky;
    }

    var shade = 1.0;
    if (normal.y < -0.5) {
        shade = 0.55;
    } else if (abs(normal.x) > 0.5) {
        shade = 0.72;
    } else if (abs(normal.z) > 0.5) {
        shade = 0.84;
    }
    let lit = hit_col * shade;
    let fog = smoothstep(18.0, 58.0, hit_dist);
    return mix(lit, sky * vec3<f32>(0.96, 0.94, 0.90), fog);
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

fn voxel_pano_linear(uv: vec2<f32>, aspect: f32, time: f32) -> vec3<f32> {
    let yaw = time * 0.055 + 0.35;
    let pitch = -0.02 + sin(time * 0.14) * 0.025;
    let sun_dir = normalize(vec3<f32>(-0.55, 0.42, 0.72));
    // Eye-level walk-in vantage inside the autumn woodland clearing.
    let ro = vec3<f32>(0.5, f32(terrain_height(0, 0)) + 2.6, 0.5);

    // Subtle 3-tap soft blur matching Vanilla's title screen dreamy panorama backdrop.
    let d0 = dir_for_uv(uv, aspect, yaw, pitch, 1.25);
    let d1 = dir_for_uv(uv + vec2<f32>(0.0025, 0.0025), aspect, yaw, pitch, 1.25);
    let d2 = dir_for_uv(uv - vec2<f32>(0.0025, 0.0025), aspect, yaw, pitch, 1.25);
    let c_srgb = trace_voxel_dir_srgb(d0, ro, sun_dir, time) * 0.50
        + trace_voxel_dir_srgb(d1, ro, sun_dir, time) * 0.25
        + trace_voxel_dir_srgb(d2, ro, sun_dir, time) * 0.25;
    return select(c_srgb, srgb_to_linear(c_srgb), IS_SRGB > 0.5);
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

    if (mode == 2) {
        // Authentic darkened tiled Minecraft dirt background (t_dirt is Rgba8UnormSrgb -> already linear).
        let gui_scale = max(u_bg.extra.x, 1.0);
        let tile_px = 32.0 * gui_scale;
        let py = in.uv.y * sh;
        let px_uv = vec2<f32>(in.uv.x * sw / tile_px, py / tile_px);
        let tex = textureSample(t_dirt, s_dirt, px_uv).rgb;
        let header_h = u_bg.extra.y;
        let footer_y = u_bg.extra.z;
        let in_band = (py < header_h) || (py > footer_y);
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
    let vig = 1.0 - smoothstep(0.38, 1.12, dist_c) * 0.28;
    // Subtle Minecraft Java Edition title screen top-to-bottom overlay readability gradient.
    let top_veil = (1.0 - smoothstep(0.0, 0.36, in.uv.y)) * 0.10;
    let bot_veil = smoothstep(0.72, 1.0, in.uv.y) * 0.14;
    col = col * vig * (1.0 - top_veil - bot_veil);
    return vec4<f32>(col, 1.0);
}
