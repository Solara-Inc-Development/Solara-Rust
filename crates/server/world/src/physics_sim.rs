//! Clean-room Vanilla MC `26.3` raycasted explosions (blast resistance, chain TNT, fire),
//! entity explosion damage/knockback falloff, and gravity falling block physics helpers.

use crate::generated_blocks::{is_air_state, state_property};
use crate::placement::{Coord3, bare_block_name, is_replaceable_state};
use std::collections::HashSet;

pub const DEFAULT_TNT_FUSE_TICKS: u16 = 80;
pub const CHAIN_TNT_FUSE_TICKS: u16 = 16;
pub const CREEPER_FUSE_TICKS: u16 = 30;
pub const TNT_POWER: f32 = 4.0;
pub const CREEPER_POWER: f32 = 3.0;
pub const BED_POWER: f32 = 5.0;
pub const CRYSTAL_POWER: f32 = 6.0;

/// Returns Vanilla-like blast resistance for `state_id` (`>= 100.0` resists TNT, `>= 3_600_000.0` unbreakable).
pub fn block_blast_resistance(state_id: u32) -> f32 {
    if is_air_state(state_id) {
        return 0.0;
    }
    let bare = bare_block_name(state_id);
    if matches!(
        bare,
        "bedrock"
            | "end_portal"
            | "end_portal_frame"
            | "end_gateway"
            | "nether_portal"
            | "barrier"
            | "command_block"
            | "chain_command_block"
            | "repeating_command_block"
            | "reinforced_deepslate"
    ) {
        return 3_600_000.0;
    }
    if matches!(
        bare,
        "obsidian"
            | "crying_obsidian"
            | "respawn_anchor"
            | "anvil"
            | "chipped_anvil"
            | "damaged_anvil"
            | "enchanting_table"
            | "ancient_debris"
            | "netherite_block"
            | "ender_chest"
    ) {
        return 1_200.0;
    }
    if matches!(bare, "water" | "lava") || state_property(state_id, "waterlogged") == Some("true") {
        return 100.0;
    }
    if matches!(
        bare,
        "tnt"
            | "redstone_wire"
            | "torch"
            | "wall_torch"
            | "soul_torch"
            | "redstone_torch"
            | "short_grass"
            | "tall_grass"
            | "fern"
            | "dandelion"
            | "poppy"
            | "wheat"
            | "carrots"
            | "potatoes"
            | "beetroots"
    ) {
        return 0.0;
    }
    if bare == "glass" || bare.ends_with("_stained_glass") || bare.ends_with("_leaves") {
        return 0.3;
    }
    if bare.ends_with("sand") || bare == "gravel" || bare == "dirt" || bare == "grass_block" {
        return 0.6;
    }
    if bare.ends_with("_planks") || bare.ends_with("_log") || bare.ends_with("_wood") {
        return 2.5;
    }
    if bare.contains("stone")
        || bare.contains("deepslate")
        || bare.contains("bricks")
        || bare == "furnace"
        || bare == "iron_block"
        || bare == "gold_block"
        || bare == "diamond_block"
        || bare == "emerald_block"
    {
        return 6.0;
    }
    2.0
}

/// Output of a raycasted explosion simulation.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ExplosionPlan {
    pub destroyed_blocks: Vec<(Coord3, u32)>,
    pub primed_tnts: Vec<Coord3>,
    pub fire_blocks: Vec<Coord3>,
}

/// Deterministic fast xorshift32 for reproducible explosion scatter without OS RNG overhead.
#[inline]
fn xorshift(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = if x == 0 { 0x9E37_79B9 } else { x };
    ((*state >> 8) as f32) * (1.0 / 16_777_216.0)
}

/// Casts `16x16x16` shell rays matching Vanilla Minecraft's explosion raycasting algorithm.
pub fn solve_explosion(
    origin: [f64; 3],
    power: f32,
    spawn_fire: bool,
    seed: u32,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> ExplosionPlan {
    if !power.is_finite() || power <= 0.0 || !origin.iter().all(|v| v.is_finite()) {
        return ExplosionPlan::default();
    }
    let clamped_power = power.min(100.0);
    let mut rng = if seed == 0 { 0xA5A5_5A5A } else { seed };
    let mut destroy_set: HashSet<Coord3> = HashSet::new();
    let mut tnt_set: HashSet<Coord3> = HashSet::new();
    let grid = 16i32;

    for gx in 0..grid {
        for gy in 0..grid {
            for gz in 0..grid {
                if gx != 0
                    && gx != grid - 1
                    && gy != 0
                    && gy != grid - 1
                    && gz != 0
                    && gz != grid - 1
                {
                    continue;
                }
                let mut dx = (gx as f64 / (grid - 1) as f64) * 2.0 - 1.0;
                let mut dy = (gy as f64 / (grid - 1) as f64) * 2.0 - 1.0;
                let mut dz = (gz as f64 / (grid - 1) as f64) * 2.0 - 1.0;
                let len = (dx * dx + dy * dy + dz * dz).sqrt();
                if len < 1e-6 {
                    continue;
                }
                dx /= len;
                dy /= len;
                dz /= len;

                let mut ray_power = clamped_power * (0.7 + xorshift(&mut rng) * 0.6);
                let mut px = origin[0];
                let mut py = origin[1];
                let mut pz = origin[2];

                while ray_power > 0.0 {
                    if !px.is_finite() || !py.is_finite() || !pz.is_finite() {
                        break;
                    }
                    let bx = px.floor() as i32;
                    let by = py.floor() as i32;
                    let bz = pz.floor() as i32;
                    let st = get_block(bx, by, bz);
                    if !is_air_state(st) {
                        let res = block_blast_resistance(st);
                        ray_power -= (res + 0.3) * 0.3;
                        if ray_power > 0.0 && res < 100.0 {
                            if bare_block_name(st) == "tnt" {
                                tnt_set.insert((bx, by, bz));
                            } else {
                                destroy_set.insert((bx, by, bz));
                            }
                        }
                    }
                    px += dx * 0.3;
                    py += dy * 0.3;
                    pz += dz * 0.3;
                    ray_power -= 0.225;
                }
            }
        }
    }

    let destroyed_blocks: Vec<(Coord3, u32)> = destroy_set
        .iter()
        .map(|&p| (p, get_block(p.0, p.1, p.2)))
        .collect();
    let primed_tnts: Vec<Coord3> = tnt_set.into_iter().collect();

    let mut fire_blocks = Vec::new();
    if spawn_fire {
        for &(p, _) in &destroyed_blocks {
            if xorshift(&mut rng) < 0.25
                && let Some(below_y) = p.1.checked_sub(1)
            {
                let below = get_block(p.0, below_y, p.2);
                if !is_air_state(below)
                    && !is_replaceable_state(below)
                    && !destroy_set.contains(&(p.0, below_y, p.2))
                {
                    fire_blocks.push(p);
                }
            }
        }
    }

    ExplosionPlan {
        destroyed_blocks,
        primed_tnts,
        fire_blocks,
    }
}

/// Computes `(damage, knockback_velocity)` for an entity at `entity_pos` caught inside an explosion.
/// Returns `None` if outside the blast diameter (`2 * power`).
pub fn explosion_entity_impact(
    origin: [f64; 3],
    power: f32,
    entity_pos: [f64; 3],
) -> Option<(f32, [f64; 3])> {
    if !power.is_finite()
        || power <= 0.0
        || !origin.iter().all(|v| v.is_finite())
        || !entity_pos.iter().all(|v| v.is_finite())
    {
        return None;
    }
    let diameter = f64::from(power) * 2.0;
    let dx = entity_pos[0] - origin[0];
    let dy = entity_pos[1] - origin[1];
    let dz = entity_pos[2] - origin[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if !dist.is_finite() || dist > diameter {
        return None;
    }
    let impact = (1.0 - dist / diameter).clamp(0.0, 1.0);
    let dmg = ((impact * impact + impact) * 0.5 * 7.0 * diameter + 1.0) as f32;
    let inv_len = if dist > 1e-4 { 1.0 / dist } else { 0.0 };
    let knock = [
        dx * inv_len * impact * 0.9,
        (dy * inv_len + 0.35) * impact * 0.75,
        dz * inv_len * impact * 0.9,
    ];
    Some((dmg, knock))
}

/// Returns `true` if `state_id` is a gravity-affected block (`sand`, `gravel`, `anvil`, `dragon_egg`, `concrete_powder`).
#[inline]
pub fn is_falling_block(state_id: u32) -> bool {
    let bare = bare_block_name(state_id);
    matches!(
        bare,
        "sand" | "red_sand" | "gravel" | "anvil" | "chipped_anvil" | "damaged_anvil" | "dragon_egg"
    ) || bare.ends_with("_concrete_powder")
}

/// Computes landing impact damage dealt by a falling block (e.g. Anvil) after dropping `fall_distance`.
pub fn falling_block_impact_damage(state_id: u32, fall_distance: f64) -> f32 {
    if !fall_distance.is_finite() || fall_distance <= 1.0 {
        return 0.0;
    }
    let bare = bare_block_name(state_id);
    if matches!(bare, "anvil" | "chipped_anvil" | "damaged_anvil") {
        (((fall_distance - 1.0) * 2.0) as f32).min(40.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generated_blocks::default_state_by_name;
    use std::collections::HashMap;

    #[test]
    fn explosion_destroys_stone_respects_obsidian_and_chains_tnt() {
        let stone = default_state_by_name("stone").unwrap();
        let obsidian = default_state_by_name("obsidian").unwrap();
        let bedrock = default_state_by_name("bedrock").unwrap();
        let tnt = default_state_by_name("tnt").unwrap();
        let world = HashMap::from([
            ((1, 5, 0), stone),
            ((-1, 5, 0), obsidian),
            ((0, 4, 0), bedrock),
            ((0, 5, 2), tnt),
        ]);
        let plan = solve_explosion([0.5, 5.5, 0.5], TNT_POWER, false, 42, &|x, y, z| {
            world.get(&(x, y, z)).copied().unwrap_or(0)
        });
        let destroyed: HashSet<Coord3> = plan.destroyed_blocks.iter().map(|&(p, _)| p).collect();
        assert!(destroyed.contains(&(1, 5, 0)));
        assert!(!destroyed.contains(&(-1, 5, 0)));
        assert!(!destroyed.contains(&(0, 4, 0)));
        assert!(plan.primed_tnts.contains(&(0, 5, 2)));
    }

    #[test]
    fn water_shields_blocks_from_blast_damage() {
        let stone = default_state_by_name("stone").unwrap();
        let water = default_state_by_name("water").unwrap();
        let world = HashMap::from([((1, 5, 0), water), ((2, 5, 0), stone)]);
        let plan = solve_explosion([0.5, 5.5, 0.5], TNT_POWER, false, 7, &|x, y, z| {
            world.get(&(x, y, z)).copied().unwrap_or(0)
        });
        let destroyed: HashSet<Coord3> = plan.destroyed_blocks.iter().map(|&(p, _)| p).collect();
        assert!(!destroyed.contains(&(1, 5, 0)));
    }

    #[test]
    fn explosion_falloff_falling_blocks_and_anvil_damage() {
        let (near_dmg, near_v) =
            explosion_entity_impact([0.0, 0.0, 0.0], 4.0, [1.0, 0.0, 0.0]).unwrap();
        let (far_dmg, _) = explosion_entity_impact([0.0, 0.0, 0.0], 4.0, [6.0, 0.0, 0.0]).unwrap();
        assert!(near_dmg > far_dmg);
        assert!(near_v[0] > 0.0);
        assert!(explosion_entity_impact([0.0, 0.0, 0.0], 4.0, [10.0, 0.0, 0.0]).is_none());

        assert!(is_falling_block(default_state_by_name("sand").unwrap()));
        assert!(is_falling_block(default_state_by_name("gravel").unwrap()));
        assert!(is_falling_block(default_state_by_name("anvil").unwrap()));
        assert!(!is_falling_block(default_state_by_name("stone").unwrap()));
        assert_eq!(
            falling_block_impact_damage(default_state_by_name("anvil").unwrap(), 5.0),
            8.0
        );
        assert_eq!(
            falling_block_impact_damage(default_state_by_name("anvil").unwrap(), 30.0),
            40.0
        );
        assert_eq!(
            falling_block_impact_damage(default_state_by_name("sand").unwrap(), 10.0),
            0.0
        );
    }

    #[test]
    fn physics_guards_against_nan_and_inf() {
        assert!(
            solve_explosion([0.0, 0.0, 0.0], f32::INFINITY, false, 1, &|_, _, _| 0)
                .destroyed_blocks
                .is_empty()
        );
        assert!(
            solve_explosion([f64::NAN, 0.0, 0.0], 4.0, false, 1, &|_, _, _| 0)
                .destroyed_blocks
                .is_empty()
        );
        assert!(explosion_entity_impact([0.0, 0.0, 0.0], 4.0, [f64::NAN, 0.0, 0.0]).is_none());
        assert!(explosion_entity_impact([0.0, 0.0, 0.0], f32::NAN, [0.0, 0.0, 0.0]).is_none());
        assert_eq!(
            falling_block_impact_damage(default_state_by_name("anvil").unwrap(), f64::NAN),
            0.0
        );
    }
}
