//! Ocean utilities: Conduit frame solver (`16..=42` prismarine/sea_lantern blocks),
//! Sponge water absorption BFS, and deterministic Buried Treasure map lookup.

use solara_data::{conduit_effect_radius, is_conduit_frame_block_key};
use std::collections::{HashSet, VecDeque};

/// Evaluated state of a Conduit structure at a world position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConduitStatus {
    pub active: bool,
    pub frame_blocks: usize,
    pub radius: f64,
    pub can_attack_hostiles: bool,
}

/// Checks whether a Conduit at `pos` is enclosed in a 3x3x3 water shell and counts activating
/// prismarine/sea_lantern frame blocks along the three orthogonal 5x5 rings centered at `pos`.
pub fn evaluate_conduit<F>(pos: (i32, i32, i32), mut get_block_key: F) -> ConduitStatus
where
    F: FnMut(i32, i32, i32) -> &'static str,
{
    let (cx, cy, cz) = pos;
    let is_water = |k: &str| {
        let s = k.strip_prefix("minecraft:").unwrap_or(k);
        s == "water" || s == "bubble_column"
    };
    // 3x3x3 water shell around conduit (excluding center itself)
    for dy in -1..=1 {
        for dz in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let (Some(wx), Some(wy), Some(wz)) =
                    (cx.checked_add(dx), cy.checked_add(dy), cz.checked_add(dz))
                else {
                    return ConduitStatus {
                        active: false,
                        frame_blocks: 0,
                        radius: 0.0,
                        can_attack_hostiles: false,
                    };
                };
                if !is_water(get_block_key(wx, wy, wz)) {
                    return ConduitStatus {
                        active: false,
                        frame_blocks: 0,
                        radius: 0.0,
                        can_attack_hostiles: false,
                    };
                }
            }
        }
    }

    let mut frame_blocks = 0usize;
    for dy in -2i32..=2 {
        for dz in -2i32..=2 {
            for dx in -2i32..=2 {
                let on_xy = dz == 0 && (dx.abs() == 2 || dy.abs() == 2);
                let on_yz = dx == 0 && (dy.abs() == 2 || dz.abs() == 2);
                let on_xz = dy == 0 && (dx.abs() == 2 || dz.abs() == 2);
                if (on_xy || on_yz || on_xz)
                    && let (Some(wx), Some(wy), Some(wz)) =
                        (cx.checked_add(dx), cy.checked_add(dy), cz.checked_add(dz))
                    && is_conduit_frame_block_key(get_block_key(wx, wy, wz))
                {
                    frame_blocks += 1;
                }
            }
        }
    }

    let radius = conduit_effect_radius(frame_blocks);
    ConduitStatus {
        active: frame_blocks >= 16,
        frame_blocks,
        radius,
        can_attack_hostiles: frame_blocks >= 42,
    }
}

/// Vanilla-style Sponge water absorption BFS (`max_blocks = 65`, `max_dist = 6`).
/// Returns all water block coordinates drained around `origin`.
pub fn collect_sponge_water_blocks<F>(
    origin: (i32, i32, i32),
    mut is_water: F,
) -> Vec<(i32, i32, i32)>
where
    F: FnMut(i32, i32, i32) -> bool,
{
    let mut visited = HashSet::new();
    let mut drained = Vec::new();
    let mut queue = VecDeque::new();
    queue.push_back((origin, 0u8));
    visited.insert(origin);

    while let Some(((x, y, z), dist)) = queue.pop_front() {
        if dist >= 6 || drained.len() >= 65 {
            continue;
        }
        for (dx, dy, dz) in [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            let (Some(nx), Some(ny), Some(nz)) =
                (x.checked_add(dx), y.checked_add(dy), z.checked_add(dz))
            else {
                continue;
            };
            if !visited.insert((nx, ny, nz)) {
                continue;
            }
            if is_water(nx, ny, nz) {
                drained.push((nx, ny, nz));
                if drained.len() >= 65 {
                    break;
                }
                queue.push_back(((nx, ny, nz), dist + 1));
            }
        }
    }
    drained
}

/// Deterministically resolves the nearest Buried Treasure chest `(x, y, z)` for a Treasure Map.
pub fn nearest_buried_treasure(seed: u64, from_xz: (i32, i32)) -> (i32, i32, i32) {
    let cell_x = from_xz.0.div_euclid(160);
    let cell_z = from_xz.1.div_euclid(160);
    let mut best: Option<(i128, (i32, i32, i32))> = None;
    for dz in -1..=1 {
        for dx in -1..=1 {
            let (Some(gx), Some(gz)) = (cell_x.checked_add(dx), cell_z.checked_add(dz)) else {
                continue;
            };
            let mut h = seed
                ^ (gx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ (gz as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
                ^ 0xB021_ED72;
            h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            let wx = (i64::from(gx) * 160 + i64::from((h & 0x7F) as i32) - 64)
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            let wz = (i64::from(gz) * 160 + i64::from(((h >> 8) & 0x7F) as i32) - 64)
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            let ddx = i128::from(wx) - i128::from(from_xz.0);
            let ddz = i128::from(wz) - i128::from(from_xz.1);
            let dist2 = ddx * ddx + ddz * ddz;
            if best.is_none_or(|(bd, _)| dist2 < bd) {
                best = Some((dist2, (wx, -56, wz)));
            }
        }
    }
    best.map(|(_, p)| p).unwrap_or((
        from_xz.0.saturating_add(48),
        -56,
        from_xz.1.saturating_add(48),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conduit_frame_sponge_bfs_and_buried_treasure_work() {
        let active = evaluate_conduit((0, 64, 0), |x: i32, y: i32, z: i32| {
            if (63..=65).contains(&y) && x.abs() <= 1 && z.abs() <= 1 {
                return "minecraft:water";
            }
            let dy = y - 64;
            let on_xy = z == 0 && (x.abs() == 2 || dy.abs() == 2);
            let on_yz = x == 0 && (dy.abs() == 2 || z.abs() == 2);
            let on_xz = dy == 0 && (x.abs() == 2 || z.abs() == 2);
            if (on_xy || on_yz || on_xz) && x.abs() <= 2 && dy.abs() <= 2 && z.abs() <= 2 {
                "minecraft:prismarine"
            } else {
                "minecraft:air"
            }
        });
        assert!(active.active);
        assert!(active.frame_blocks >= 42);
        assert!(active.can_attack_hostiles);
        assert_eq!(active.radius, 96.0);

        let drained = collect_sponge_water_blocks((0, 64, 0), |x, y, z| {
            y == 64 && x.abs() <= 3 && z.abs() <= 3
        });
        assert!(!drained.is_empty() && drained.len() <= 65);

        let t1 = nearest_buried_treasure(12345, (0, 0));
        let t2 = nearest_buried_treasure(12345, (0, 0));
        assert_eq!(t1, t2);
    }

    #[test]
    fn ocean_helpers_do_not_overflow_at_coordinate_extremes() {
        assert!(
            !evaluate_conduit((i32::MAX, i32::MAX, i32::MIN), |_, _, _| "minecraft:water").active
        );
        let _ = collect_sponge_water_blocks((i32::MAX, i32::MIN, 0), |_, _, _| true);
        let _ = nearest_buried_treasure(99, (i32::MAX, i32::MIN));
    }
}
