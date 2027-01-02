//! Nether Portal validation (`1:8` Overworld/Nether scaling), frame ignition, connected break
//! propagation, safe destination portal builder, and Respawn Anchor charge helpers.

use crate::generated_blocks;
use std::collections::{HashSet, VecDeque};

pub const MIN_PORTAL_WIDTH: i32 = 2; // interior width
pub const MAX_PORTAL_WIDTH: i32 = 21;
pub const MIN_PORTAL_HEIGHT: i32 = 3; // interior height
pub const MAX_PORTAL_HEIGHT: i32 = 21;

pub const NETHER_SEARCH_RADIUS: i32 = 16;
pub const OVERWORLD_SEARCH_RADIUS: i32 = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortalAxis {
    X,
    Z,
}

impl PortalAxis {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Z => "z",
        }
    }

    pub const fn dir(self) -> (i32, i32) {
        match self {
            Self::X => (1, 0),
            Self::Z => (0, 1),
        }
    }
}

#[inline]
pub fn is_obsidian(state_id: u32) -> bool {
    crate::placement::bare_block_name(state_id) == "obsidian"
}

#[inline]
pub fn is_nether_portal(state_id: u32) -> bool {
    crate::placement::bare_block_name(state_id) == "nether_portal"
}

#[inline]
pub fn is_end_portal(state_id: u32) -> bool {
    crate::placement::bare_block_name(state_id) == "end_portal"
}

#[inline]
pub fn is_end_gateway(state_id: u32) -> bool {
    crate::placement::bare_block_name(state_id) == "end_gateway"
}

#[inline]
pub fn is_end_portal_frame(state_id: u32) -> bool {
    crate::placement::bare_block_name(state_id) == "end_portal_frame"
}

#[inline]
pub fn end_portal_frame_has_eye(state_id: u32) -> Option<bool> {
    if !is_end_portal_frame(state_id) {
        return None;
    }
    Some(generated_blocks::state_property(state_id, "eye") == Some("true"))
}

#[inline]
pub fn with_end_portal_frame_eye(state_id: u32, has_eye: bool) -> u32 {
    let val = if has_eye { "true" } else { "false" };
    generated_blocks::with_state_property(state_id, "eye", val).unwrap_or(state_id)
}

/// Checks whether `frame_pos` belongs to a completed 12-frame End Portal ring where every
/// `end_portal_frame` has `eye=true`. Returns the 9 interior `[x, y, z]` coordinates to fill
/// with `minecraft:end_portal` when complete.
pub fn find_end_portal_interior<F>(frame_pos: [i32; 3], get_block: F) -> Option<Vec<[i32; 3]>>
where
    F: Fn(i32, i32, i32) -> u32,
{
    let [fx, fy, fz] = frame_pos;
    // Candidate 3x3 interior center offset relative to any frame block around its perimeter
    for cdx in -2i32..=2 {
        for cdz in -2i32..=2 {
            if cdx.abs() != 2 && cdz.abs() != 2 {
                continue;
            }
            if cdx.abs() == 2 && cdz.abs() == 2 {
                continue;
            }
            let (Some(cx), Some(cz)) = (fx.checked_add(cdx), fz.checked_add(cdz)) else {
                continue;
            };
            let mut all_eyes = true;
            'ring: for side in -1..=1 {
                let (Some(sx), Some(sz)) = (cx.checked_add(side), cz.checked_add(side)) else {
                    all_eyes = false;
                    break 'ring;
                };
                let (Some(cz_m2), Some(cz_p2), Some(cx_m2), Some(cx_p2)) = (
                    cz.checked_sub(2),
                    cz.checked_add(2),
                    cx.checked_sub(2),
                    cx.checked_add(2),
                ) else {
                    all_eyes = false;
                    break 'ring;
                };
                let ring_coords = [
                    (sx, fy, cz_m2),
                    (sx, fy, cz_p2),
                    (cx_m2, fy, sz),
                    (cx_p2, fy, sz),
                ];
                for (rx, ry, rz) in ring_coords {
                    if end_portal_frame_has_eye(get_block(rx, ry, rz)) != Some(true) {
                        all_eyes = false;
                        break 'ring;
                    }
                }
            }
            if all_eyes {
                let mut interior = Vec::with_capacity(9);
                for iz in -1..=1 {
                    for ix in -1..=1 {
                        interior.push([cx.checked_add(ix)?, fy, cz.checked_add(iz)?]);
                    }
                }
                return Some(interior);
            }
        }
    }
    None
}

#[inline]
pub fn is_respawn_anchor(state_id: u32) -> bool {
    crate::placement::bare_block_name(state_id) == "respawn_anchor"
}

#[inline]
pub fn respawn_anchor_charges(state_id: u32) -> Option<u8> {
    if !is_respawn_anchor(state_id) {
        return None;
    }
    generated_blocks::state_property(state_id, "charges")
        .and_then(|v| v.parse::<u8>().ok())
        .or(Some(0))
}

#[inline]
pub fn with_respawn_anchor_charges(charges: u8) -> u32 {
    let clamped = charges.min(4).to_string();
    let base = generated_blocks::default_state_by_name("minecraft:respawn_anchor").unwrap_or(0);
    generated_blocks::with_state_property(base, "charges", &clamped).unwrap_or(base)
}

#[inline]
pub fn nether_portal_state(axis: PortalAxis) -> u32 {
    let base = generated_blocks::default_state_by_name("minecraft:nether_portal").unwrap_or(0);
    generated_blocks::with_state_property(base, "axis", axis.as_str()).unwrap_or(base)
}

/// Scales Overworld XZ coordinates to Nether (`1:8`) and clamps Y into safe Nether cavern bounds.
#[inline]
pub fn scale_overworld_to_nether(pos: [f64; 3]) -> [i32; 3] {
    let x = if pos[0].is_finite() {
        (pos[0] / 8.0).floor().clamp(-29_999_984.0, 29_999_984.0) as i32
    } else {
        0
    };
    let y = if pos[1].is_finite() {
        (pos[1].round() as i32).clamp(38, 108)
    } else {
        64
    };
    let z = if pos[2].is_finite() {
        (pos[2] / 8.0).floor().clamp(-29_999_984.0, 29_999_984.0) as i32
    } else {
        0
    };
    [x, y, z]
}

/// Scales Nether XZ coordinates back to Overworld (`8:1`) and clamps Y into Overworld bounds.
#[inline]
pub fn scale_nether_to_overworld(pos: [f64; 3]) -> [i32; 3] {
    let x = if pos[0].is_finite() {
        (pos[0] * 8.0).floor().clamp(-29_999_984.0, 29_999_984.0) as i32
    } else {
        0
    };
    let y = if pos[1].is_finite() {
        (pos[1].round() as i32).clamp(-56, 200)
    } else {
        64
    };
    let z = if pos[2].is_finite() {
        (pos[2] * 8.0).floor().clamp(-29_999_984.0, 29_999_984.0) as i32
    } else {
        0
    };
    [x, y, z]
}

/// Validates an obsidian frame enclosing `start` (an air block inside the frame) along either
/// the X or Z axis, returning the interior portal block coordinates and axis to fill.
pub fn find_portal_frame_blocks<F>(
    start: [i32; 3],
    get_block: F,
) -> Option<(PortalAxis, Vec<[i32; 3]>)>
where
    F: Fn(i32, i32, i32) -> u32,
{
    for axis in [PortalAxis::X, PortalAxis::Z] {
        if let Some(blocks) = validate_frame_on_axis(start, axis, &get_block) {
            return Some((axis, blocks));
        }
    }
    None
}

fn validate_frame_on_axis<F>(
    start: [i32; 3],
    axis: PortalAxis,
    get_block: &F,
) -> Option<Vec<[i32; 3]>>
where
    F: Fn(i32, i32, i32) -> u32,
{
    let [sx, sy, sz] = start;
    if !generated_blocks::is_air_state(get_block(sx, sy, sz)) {
        return None;
    }
    let (dx, dz) = axis.dir();

    // Find bottom-most air inside frame
    let mut bottom_y = sy;
    for _ in 0..=MAX_PORTAL_HEIGHT {
        let next_y = bottom_y.checked_sub(1)?;
        let next = get_block(sx, next_y, sz);
        if is_obsidian(next) {
            break;
        }
        if !generated_blocks::is_air_state(next) {
            return None;
        }
        bottom_y = next_y;
    }
    if !is_obsidian(get_block(sx, bottom_y.checked_sub(1)?, sz)) {
        return None;
    }

    // Find left-most air along axis
    let mut min_u = 0i32;
    for step in 1..=MAX_PORTAL_WIDTH {
        let nx = sx.checked_sub(dx * step)?;
        let nz = sz.checked_sub(dz * step)?;
        let st = get_block(nx, bottom_y, nz);
        if is_obsidian(st) {
            min_u = -(step - 1);
            break;
        }
        if !generated_blocks::is_air_state(st) {
            return None;
        }
        if step == MAX_PORTAL_WIDTH {
            return None;
        }
    }

    // Walk right to compute width
    let mut width = 0i32;
    for step in 0..=MAX_PORTAL_WIDTH {
        let u = min_u + step;
        let st = get_block(sx.checked_add(dx * u)?, bottom_y, sz.checked_add(dz * u)?);
        if is_obsidian(st) {
            width = step;
            break;
        }
        if !generated_blocks::is_air_state(st) {
            return None;
        }
    }
    if !(MIN_PORTAL_WIDTH..=MAX_PORTAL_WIDTH).contains(&width) {
        return None;
    }

    // Compute height scanning upward until top obsidian row
    let mut height = 0i32;
    'height_loop: for h in 0..=MAX_PORTAL_HEIGHT {
        let y = bottom_y.checked_add(h)?;
        for step in 0..width {
            let u = min_u + step;
            let st = get_block(sx.checked_add(dx * u)?, y, sz.checked_add(dz * u)?);
            if is_obsidian(st) {
                height = h;
                break 'height_loop;
            }
            if !generated_blocks::is_air_state(st) {
                return None;
            }
        }
        // Check left/right side frame blocks on this interior row
        let left_u = min_u - 1;
        let right_u = min_u + width;
        if !is_obsidian(get_block(
            sx.checked_add(dx * left_u)?,
            y,
            sz.checked_add(dz * left_u)?,
        )) || !is_obsidian(get_block(
            sx.checked_add(dx * right_u)?,
            y,
            sz.checked_add(dz * right_u)?,
        )) {
            return None;
        }
    }
    if !(MIN_PORTAL_HEIGHT..=MAX_PORTAL_HEIGHT).contains(&height) {
        return None;
    }

    // Verify top & bottom obsidian spans across entire interior width
    let below_y = bottom_y.checked_sub(1)?;
    let top_y = bottom_y.checked_add(height)?;
    for step in 0..width {
        let u = min_u + step;
        let wx = sx.checked_add(dx * u)?;
        let wz = sz.checked_add(dz * u)?;
        if !is_obsidian(get_block(wx, below_y, wz)) || !is_obsidian(get_block(wx, top_y, wz)) {
            return None;
        }
    }

    let mut interior = Vec::with_capacity((width * height) as usize);
    for h in 0..height {
        for step in 0..width {
            let u = min_u + step;
            interior.push([sx + dx * u, bottom_y + h, sz + dz * u]);
        }
    }
    Some(interior)
}

/// Collects all connected `nether_portal` blocks reachable from neighbors of `origin`.
pub fn collect_connected_portal_blocks<F>(origin: [i32; 3], get_block: F) -> Vec<[i32; 3]>
where
    F: Fn(i32, i32, i32) -> u32,
{
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    let mut out = Vec::new();
    for (dx, dy, dz) in [
        (0, 0, 0),
        (1, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ] {
        let (Some(px), Some(py), Some(pz)) = (
            origin[0].checked_add(dx),
            origin[1].checked_add(dy),
            origin[2].checked_add(dz),
        ) else {
            continue;
        };
        let p = [px, py, pz];
        if is_nether_portal(get_block(p[0], p[1], p[2])) && visited.insert(p) {
            queue.push_back(p);
        }
    }
    while let Some(p) = queue.pop_front() {
        out.push(p);
        if out.len() >= 512 {
            break;
        }
        for (dx, dy, dz) in [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            let (Some(nx), Some(ny), Some(nz)) = (
                p[0].checked_add(dx),
                p[1].checked_add(dy),
                p[2].checked_add(dz),
            ) else {
                continue;
            };
            let np = [nx, ny, nz];
            if is_nether_portal(get_block(np[0], np[1], np[2])) && visited.insert(np) {
                queue.push_back(np);
            }
        }
    }
    out
}

/// Generates block placements for a safe standard 4x5 lit obsidian portal with a solid floor pad
/// anchored with its interior bottom-left at `(x, base_y + 1, z)` oriented along `axis`.
pub fn build_safe_portal_ops(base: [i32; 3], axis: PortalAxis) -> Vec<(i32, i32, i32, u32)> {
    let obsidian = generated_blocks::default_state_by_name("minecraft:obsidian").unwrap_or(0);
    let portal = nether_portal_state(axis);
    let air = generated_blocks::default_state::AIR;
    let [bx, by, bz] = base;
    let (dx, dz) = axis.dir();
    let (px, pz) = (-dz, dx); // perpendicular depth

    let mut ops = Vec::with_capacity(64);
    // Solid 4x3 obsidian landing pad beneath portal
    for u in -1..=2 {
        for v in -1..=1 {
            ops.push((bx + dx * u + px * v, by, bz + dz * u + pz * v, obsidian));
        }
    }
    // Clear breathing room on both sides of the portal
    for h in 1..=4 {
        for u in 0..=1 {
            for v in [-1, 1] {
                ops.push((bx + dx * u + px * v, by + h, bz + dz * u + pz * v, air));
            }
        }
    }
    // 4x5 obsidian frame + 2x3 portal interior
    for h in 0..=4 {
        for u in -1..=2 {
            let x = bx + dx * u;
            let y = by + h;
            let z = bz + dz * u;
            let is_frame = u == -1 || u == 2 || h == 0 || h == 4;
            ops.push((x, y, z, if is_frame { obsidian } else { portal }));
        }
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn validates_4x5_portal_frame_and_clears_connected_blocks() {
        let obsidian = generated_blocks::default_state_by_name("minecraft:obsidian").unwrap();
        let mut blocks: HashMap<(i32, i32, i32), u32> = HashMap::new();
        for x in 0..=3 {
            blocks.insert((x, 10, 0), obsidian);
            blocks.insert((x, 14, 0), obsidian);
        }
        for y in 11..=13 {
            blocks.insert((0, y, 0), obsidian);
            blocks.insert((3, y, 0), obsidian);
        }
        let (axis, interior) = find_portal_frame_blocks([1, 11, 0], |x, y, z| {
            blocks.get(&(x, y, z)).copied().unwrap_or(0)
        })
        .expect("valid 4x5 frame");
        assert_eq!(axis, PortalAxis::X);
        assert_eq!(interior.len(), 6);
        let portal_state = nether_portal_state(axis);
        for [x, y, z] in interior {
            blocks.insert((x, y, z), portal_state);
        }
        let connected = collect_connected_portal_blocks([0, 12, 0], |x, y, z| {
            blocks.get(&(x, y, z)).copied().unwrap_or(0)
        });
        assert_eq!(connected.len(), 6);
    }

    #[test]
    fn coordinate_scaling_and_respawn_anchor_charges_round_trip() {
        assert_eq!(scale_overworld_to_nether([80.0, 64.0, -64.0]), [10, 64, -8]);
        assert_eq!(scale_nether_to_overworld([10.0, 64.0, -8.0]), [80, 64, -64]);
        for c in 0..=4 {
            let st = with_respawn_anchor_charges(c);
            assert_eq!(respawn_anchor_charges(st), Some(c));
        }
    }

    #[test]
    fn end_portal_frame_completion_detects_all_12_eyes() {
        let base_frame =
            generated_blocks::default_state_by_name("minecraft:end_portal_frame").unwrap();
        let eye_frame = with_end_portal_frame_eye(base_frame, true);
        let mut blocks: HashMap<(i32, i32, i32), u32> = HashMap::new();
        for s in -1..=1 {
            blocks.insert((s, 20, -2), eye_frame);
            blocks.insert((s, 20, 2), eye_frame);
            blocks.insert((-2, 20, s), eye_frame);
            blocks.insert((2, 20, s), eye_frame);
        }
        // Missing one eye -> not complete
        blocks.insert((1, 20, 2), base_frame);
        assert!(
            find_end_portal_interior([0, 20, -2], |x, y, z| {
                blocks.get(&(x, y, z)).copied().unwrap_or(0)
            })
            .is_none()
        );
        // Fill last eye -> completes 3x3 interior (9 blocks)
        blocks.insert((1, 20, 2), eye_frame);
        let interior = find_end_portal_interior([1, 20, 2], |x, y, z| {
            blocks.get(&(x, y, z)).copied().unwrap_or(0)
        })
        .expect("complete 12-frame End Portal");
        assert_eq!(interior.len(), 9);
    }

    #[test]
    fn portal_scaling_clamps_non_finite_and_world_border() {
        assert_eq!(
            scale_overworld_to_nether([f64::NAN, f64::NAN, f64::INFINITY]),
            [0, 64, 0]
        );
        assert_eq!(
            scale_nether_to_overworld([1e12, 100.0, -1e12]),
            [29_999_984, 100, -29_999_984]
        );
        assert!(find_portal_frame_blocks([i32::MAX, i32::MIN, 0], |_, _, _| 0).is_none());
    }
}
