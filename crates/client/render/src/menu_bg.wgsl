// Authentic Minecraft-style menu backdrop shader:
//   mode == 0: Runtime-loaded player panorama_0..5.png cubemap (slow pan + subtle soft blur)
//   mode == 1: Clean-room GPU raymarched 3D sunlit voxel landscape panorama (hills, trees, water, clouds, square sun)
//   mode == 2: Classic darkened tiled 16x16 dirt/menu background with header/footer shadow bands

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
        q = q * 2.03 + vec2<f32>(17.1, 31.7);
        amp *= 0.5;
    }
    return v;
}

// Integer block terrain height at column (bx, bz)
fn terrain_height(bx: i32, bz: i32) -> i32 {
    let p = vec2<f32>(f32(bx), f32(bz));
    // Keep a picturesque bay near origin so water reflects the sky & sun around the camera
    let dist_origin = length(p);
    let n = fbm(p * 0.032 + vec2<f32>(12.3, -4.7));
    let ridge = fbm(p * 0.015 + vec2<f32>(-23.0, 9.1));
    var h = 6.0 + n * 16.0 + ridge * 9.0;
    // Carve a scenic lake around the camera center
    let bay = 1.0 - smoothstep(10.0, 34.0, dist_origin);
    h -= bay * 9.5;
    return i32(floor(h));
}

// Procedural Minecraft-like voxel texture grain for faces
fn block_grain(p: vec3<f32>) -> f32 {
    let q = floor(p * 8.0);
    return (hash21(q.xz + q.y * 19.3) - 0.5) * 0.10;
}

// Returns tree canopy/trunk color if (bx, by, bz) hits an oak tree; alpha=0 otherwise.
fn sample_tree(bx: i32, by: i32, bz: i32, th: i32) -> vec4<f32> {
    let water_lvl = 11;
    if (th <= water_lvl + 1) {
        return vec4<f32>(0.0);
    }
    // Check 5x5 cell grid for a tree anchor near this voxel
    let cell_x = i32(floor(f32(bx) / 7.0));
    let cell_z = i32(floor(f32(bz) / 7.0));
    let hsh = hash21(vec2<f32>(f32(cell_x) * 3.1, f32(cell_z) * 5.7));
    if (hsh < 0.54) {
        return vec4<f32>(0.0);
    }
    let ox = cell_x * 7 + 2 + i32(floor(fract(hsh * 13.7) * 3.0));
    let oz = cell_z * 7 + 2 + i32(floor(fract(hsh * 29.3) * 3.0));
    let base_h = terrain_height(ox, oz);
    if (base_h <= water_lvl + 1 || base_h > 22) {
        return vec4<f32>(0.0);
    }
    let trunk_h = 4 + i32(floor(fract(hsh * 7.1) * 2.0));
    let dx = abs(bx - ox);
    let dz = abs(bz - oz);
    let dy = by - base_h;
    if (dx == 0 && dz == 0 && dy >= 1 && dy <= trunk_h) {
        return vec4<f32>(0.42, 0.28, 0.16, 1.0);
    }
    // Classic Minecraft oak leaf crown
    if (dy >= trunk_h - 1 && dy <= trunk_h + 2) {
        let rad = select(1, 2, dy <= trunk_h);
        if (dx <= rad && dz <= rad && !(dy == trunk_h + 2 && dx == 1 && dz == 1) && !(dy <= trunk_h && dx == 2 && dz == 2 && (hsh > 0.72))) {
            let tint = 0.88 + 0.18 * hash21(vec2<f32>(f32(bx) * 2.3 + f32(by), f32(bz) * 1.9));
            return vec4<f32>(0.24 * tint, 0.52 * tint, 0.16 * tint, 1.0);
        }
    }
    return vec4<f32>(0.0);
}

fn sky_color(dir: vec3<f32>, sun_dir: vec3<f32>, time: f32) -> vec3<f32> {
    let elev = clamp(dir.y, -0.2, 1.0);
    let horizon = vec3<f32>(0.73, 0.85, 0.99);
    let zenith = vec3<f32>(0.36, 0.58, 0.95);
    let warm = vec3<f32>(1.00, 0.88, 0.68);
    var col = mix(horizon, zenith, pow(max(elev, 0.0), 0.52));

    let sun_dot = max(dot(dir, sun_dir), 0.0);
    col = mix(col, warm, pow(sun_dot, 5.0) * 0.42 * (1.0 - max(elev, 0.0) * 0.4));

    // Classic blocky Minecraft square sun
    let u_axis = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), sun_dir));
    let v_axis = cross(sun_dir, u_axis);
    if (dot(dir, sun_dir) > 0.0) {
        let sx = dot(dir, u_axis) / max(dot(dir, sun_dir), 0.001);
        let sy = dot(dir, v_axis) / max(dot(dir, sun_dir), 0.001);
        if (abs(sx) < 0.075 && abs(sy) < 0.075) {
            col = vec3<f32>(1.0, 0.99, 0.86);
        } else if (abs(sx) < 0.115 && abs(sy) < 0.115) {
            col = mix(col, vec3<f32>(1.0, 0.95, 0.72), 0.45);
        }
    }

    // Classic flat drifting blocky Minecraft clouds
    if (dir.y > 0.04) {
        let cloud_t = (56.0) / dir.y;
        let cp = dir.xz * cloud_t + vec2<f32>(time * 1.4, time * 0.35);
        let cell = floor(cp / 10.0);
        let cl = fbm(cell * 0.24);
        if (cl > 0.53 && cloud_t < 900.0) {
            let fade = smoothstep(0.04, 0.18, dir.y) * (1.0 - smoothstep(260.0, 880.0, cloud_t));
            col = mix(col, vec3<f32>(0.98, 0.99, 1.0), fade * 0.82);
        }
    }
    return col;
}

fn voxel_pano(uv: vec2<f32>, aspect: f32, time: f32) -> vec3<f32> {
    let yaw = time * 0.075 + 0.55;
    let pitch = -0.11 + sin(time * 0.16) * 0.025;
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

    let sun_dir = normalize(vec3<f32>(0.58, 0.34, 0.74));
    let ro = vec3<f32>(sin(time * 0.04) * 3.0, 27.5, cos(time * 0.04) * 3.0);
    let water_lvl = 11.0;

    // Classic voxel DDA march (guard near-zero ray components to avoid stalling)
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

        // Water plane intersection
        if (f32(by) <= water_lvl && by > th) {
            hit = true;
            hit_dist = max(cur_t, 0.0);
            let hp = ro + dir * hit_dist;
            let refl_dir = normalize(vec3<f32>(dir.x, abs(dir.y), dir.z));
            let refl = sky_color(refl_dir, sun_dir, time);
            let ripple = sin(hp.x * 1.9 + time * 1.6) * cos(hp.z * 1.7 - time * 1.2) * 0.03;
            let water_base = vec3<f32>(0.18, 0.44, 0.80) + ripple;
            let fres = clamp(pow(1.0 - max(dot(-dir, vec3<f32>(0.0, 1.0, 0.0)), 0.0), 3.0), 0.18, 0.72);
            hit_col = mix(water_base, refl, fres);
            normal = vec3<f32>(0.0, 1.0, 0.0);
            break;
        }

        // Solid terrain voxel
        if (by <= th) {
            hit = true;
            hit_dist = max(cur_t, 0.0);
            let hp = ro + dir * hit_dist;
            let g = block_grain(hp);
            if (by == th && th <= 12) {
                hit_col = vec3<f32>(0.85, 0.79, 0.58) + g; // sand
            } else if (by == th && th >= 24) {
                hit_col = vec3<f32>(0.90, 0.93, 0.96) + g * 0.4; // snow peak
            } else if (by == th && normal.y > 0.5) {
                hit_col = vec3<f32>(0.39, 0.67, 0.25) + g; // grass top
            } else if (by >= th - 2 && th < 23) {
                hit_col = vec3<f32>(0.50, 0.35, 0.22) + g; // dirt side
            } else {
                hit_col = vec3<f32>(0.50, 0.51, 0.53) + g; // stone
            }
            // Subtle grass overhang on top of grass side faces
            if (by == th && normal.y < 0.5 && th > 12 && th < 24 && fract(hp.y) > 0.72) {
                hit_col = vec3<f32>(0.36, 0.63, 0.23) + g;
            }
            break;
        }

        // Optional oak tree trunk/leaves
        if (by > th && by <= th + 9) {
            let tree = sample_tree(bx, by, bz, th);
            if (tree.a > 0.5) {
                hit = true;
                hit_dist = max(cur_t, 0.0);
                hit_col = tree.rgb + block_grain(ro + dir * hit_dist) * 0.6;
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
        if (cur_t > 96.0) {
            break;
        }
    }

    let sky = sky_color(dir, sun_dir, time);
    if (!hit) {
        return sky;
    }

    // Authentic Minecraft directional face shading
    var shade = 1.0;
    if (normal.y < -0.5) {
        shade = 0.52;
    } else if (abs(normal.x) > 0.5) {
        shade = 0.72;
    } else if (abs(normal.z) > 0.5) {
        shade = 0.84;
    }
    let lit = hit_col * shade;
    let fog = smoothstep(32.0, 92.0, hit_dist);
    return mix(lit, sky, fog);
}

fn sample_cubemap_pano(uv: vec2<f32>, aspect: f32, time: f32) -> vec3<f32> {
    let yaw = time * 0.085;
    let pitch = -0.06 + sin(time * 0.14) * 0.04;
    let ndc = vec2<f32>((uv.x * 2.0 - 1.0) * aspect, 1.0 - uv.y * 2.0);
    let local_d = normalize(vec3<f32>(ndc.x, ndc.y, 1.35));
    let cp = cos(pitch);
    let sp = sin(pitch);
    let cy = cos(yaw);
    let sy = sin(yaw);
    let ry = local_d.y * cp + local_d.z * sp;
    let rz = -local_d.y * sp + local_d.z * cp;
    let dir = normalize(vec3<f32>(local_d.x * cy + rz * sy, ry, -local_d.x * sy + rz * cy));

    // Soft classic Minecraft panorama 5-tap blur
    let e = 0.014;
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
        // Authentic darkened tiled Minecraft dirt background for sub-screens
        let gui_scale = max(u_bg.extra.x, 1.0);
        let tile_px = 32.0 * gui_scale;
        let py = in.uv.y * sh;
        let px_uv = vec2<f32>(in.uv.x * sw / tile_px, py / tile_px);
        let tex = textureSample(t_dirt, s_dirt, px_uv).rgb;
        let header_h = u_bg.extra.y;
        let footer_y = u_bg.extra.z;
        let in_band = (py < header_h) || (py > footer_y);
        var bright = select(0.18, 0.34, in_band);
        // Classic crisp MC inner top/bottom drop shadows bordering the scroll list
        if (py >= header_h && py < header_h + 6.0 * gui_scale) {
            let t = (py - header_h) / (6.0 * gui_scale);
            bright *= mix(0.25, 1.0, t);
        }
        if (py <= footer_y && py > footer_y - 6.0 * gui_scale) {
            let t = (footer_y - py) / (6.0 * gui_scale);
            bright *= mix(0.25, 1.0, t);
        }
        var col = tex * bright;
        // Subtle 1px dark separator lines between bands and list
        if (abs(py - header_h) < 1.0 || abs(py - footer_y) < 1.0) {
            col = vec3<f32>(0.02, 0.02, 0.02);
        }
        return vec4<f32>(col, 1.0);
    }

    var col: vec3<f32>;
    if (mode == 0) {
        col = sample_cubemap_pano(in.uv, aspect, time);
    } else {
        col = voxel_pano(in.uv, aspect, time);
    }

    // Subtle classic Minecraft title screen contrast & soft edge vignette
    let dist_c = length((in.uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(1.1, 1.0));
    let vig = 1.0 - smoothstep(0.45, 1.15, dist_c) * 0.24;
    col = col * vig;
    return vec4<f32>(col, 1.0);
}
