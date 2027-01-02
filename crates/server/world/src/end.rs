//! Deterministic procedural End dimension worldgen (`the_end`, `Y = 0..256`), featuring the
//! central End Stone island, obsidian spawn platform (`(100, 48, 0)`), 10 obsidian pillars with
//! crystal pedestals & iron-bar cages, central bedrock exit portal fountain (`(0, 62, 0)`), and
//! parallel `rayon` chunk encoding.

use crate::biomes::EndBiome;
use crate::{ChunkPos, END_HEIGHT, END_MIN_Y, END_SECTIONS, WorldChunk, generated_blocks};
use rayon::prelude::*;

pub const END_MAIN_ISLAND_RADIUS: f64 = 58.0;
pub const END_PILLAR_RING_RADIUS: f64 = 42.0;
pub const END_PILLAR_COUNT: usize = 10;
pub const END_SPAWN_PLATFORM_CENTER: (i32, i32, i32) = (100, 48, 0);
pub const END_SPAWN_FEET_POS: [f64; 3] = [100.5, 49.0, 0.5];
pub const END_EXIT_PORTAL_POS: (i32, i32, i32) = (0, 62, 0);
pub const END_GATEWAY_POS: (i32, i32, i32) = (96, 75, 0);
pub const OUTER_END_MIN_RADIUS: f64 = 960.0;
pub const OUTER_END_ARRIVAL_POS: [f64; 3] = [1024.5, 65.0, 0.5];

/// Geometry specification for one of the 10 obsidian End pillars circling `(0, 0)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndPillarSpec {
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub height: i32,
    pub guarded: bool,
}

/// Returns the canonical 10 obsidian pillar specifications circling `(0, 0)` at radius `42`.
pub fn end_pillar_specs() -> [EndPillarSpec; END_PILLAR_COUNT] {
    let mut specs = [EndPillarSpec {
        x: 0,
        z: 0,
        radius: 2,
        height: 76,
        guarded: false,
    }; END_PILLAR_COUNT];
    // Deterministic height/radius/cage table matching Vanilla End spike progression
    let layout: [(i32, i32, bool); END_PILLAR_COUNT] = [
        (2, 76, false),
        (2, 79, true),
        (2, 82, true),
        (3, 85, false),
        (3, 88, false),
        (3, 91, false),
        (2, 94, false),
        (2, 97, false),
        (3, 100, false),
        (3, 103, false),
    ];
    for (i, slot) in specs.iter_mut().enumerate() {
        let angle = (i as f64) * std::f64::consts::TAU / (END_PILLAR_COUNT as f64);
        let (radius, height, guarded) = layout[i];
        slot.x = (END_PILLAR_RING_RADIUS * angle.cos()).round() as i32;
        slot.z = (END_PILLAR_RING_RADIUS * angle.sin()).round() as i32;
        slot.radius = radius;
        slot.height = height;
        slot.guarded = guarded;
    }
    specs
}

/// Exact world block coordinates where each End Crystal sits atop its obsidian pillar.
pub fn end_crystal_spawn_positions() -> [[f64; 3]; END_PILLAR_COUNT] {
    let specs = end_pillar_specs();
    let mut out = [[0.0; 3]; END_PILLAR_COUNT];
    for (i, s) in specs.iter().enumerate() {
        out[i] = [s.x as f64 + 0.5, (s.height + 1) as f64, s.z as f64 + 0.5];
    }
    out
}

/// Block edits creating the classic 5x5 obsidian arrival platform at `(100, 48, 0)` with 3 blocks air clearance.
pub fn build_obsidian_spawn_platform_ops() -> Vec<(i32, i32, i32, u32)> {
    let obsidian = generated_blocks::default_state_by_name("minecraft:obsidian").unwrap_or(0);
    let air = generated_blocks::default_state::AIR;
    let (cx, cy, cz) = END_SPAWN_PLATFORM_CENTER;
    let mut ops = Vec::with_capacity(100);
    for dz in -2..=2 {
        for dx in -2..=2 {
            ops.push((cx + dx, cy, cz + dz, obsidian));
            for dy in 1..=3 {
                ops.push((cx + dx, cy + dy, cz + dz, air));
            }
        }
    }
    ops
}

/// Block edits constructing (or lighting) the central End Exit Portal fountain at `(0, 62, 0)`.
/// When `lit` is `true`, fills the 20 interior portal cells with `minecraft:end_portal`.
/// When `place_egg` is `true`, places `minecraft:dragon_egg` atop the central bedrock pillar.
pub fn build_exit_portal_ops(lit: bool, place_egg: bool) -> Vec<(i32, i32, i32, u32)> {
    let bedrock = generated_blocks::default_state::BEDROCK;
    let end_portal = generated_blocks::default_state_by_name("minecraft:end_portal").unwrap_or(0);
    let dragon_egg = generated_blocks::default_state_by_name("minecraft:dragon_egg").unwrap_or(0);
    let torch = generated_blocks::default_state_by_name("minecraft:wall_torch").unwrap_or(0);
    let air = generated_blocks::default_state::AIR;
    let (cx, cy, cz) = END_EXIT_PORTAL_POS;
    let mut ops = Vec::with_capacity(120);

    for dz in -3..=3 {
        for dx in -3..=3 {
            let d2 = dx * dx + dz * dz;
            if d2 > 10 {
                continue;
            }
            // Clear air column above fountain so player always has headroom
            for dy in 1..=5 {
                if dx != 0 || dz != 0 {
                    ops.push((cx + dx, cy + dy, cz + dz, air));
                }
            }
            let is_rim = d2 >= 6;
            if dx == 0 && dz == 0 {
                ops.push((cx, cy, cz, bedrock));
                for dy in 1..=4 {
                    ops.push((cx, cy + dy, cz, bedrock));
                }
                if place_egg {
                    ops.push((cx, cy + 5, cz, dragon_egg));
                }
            } else if is_rim {
                ops.push((cx + dx, cy, cz + dz, bedrock));
                ops.push((cx + dx, cy + 1, cz + dz, bedrock));
            } else {
                ops.push((cx + dx, cy - 1, cz + dz, bedrock));
                ops.push((cx + dx, cy, cz + dz, if lit { end_portal } else { air }));
            }
        }
    }

    // 4 cardinal torches on the central pillar (Y = cy + 3)
    if torch != 0 {
        for (dx, dz, facing) in [
            (1, 0, "east"),
            (-1, 0, "west"),
            (0, 1, "south"),
            (0, -1, "north"),
        ] {
            let st =
                generated_blocks::with_state_property(torch, "facing", facing).unwrap_or(torch);
            ops.push((cx + dx, cy + 3, cz + dz, st));
        }
    }

    ops
}

/// Block edits building a bedrock-framed End Gateway capsule centered at `pos`.
pub fn build_end_gateway_ops(pos: (i32, i32, i32)) -> Vec<(i32, i32, i32, u32)> {
    let bedrock = generated_blocks::default_state::BEDROCK;
    let gateway = generated_blocks::default_state_by_name("minecraft:end_gateway").unwrap_or(0);
    let (cx, cy, cz) = pos;
    let mut ops = Vec::with_capacity(16);
    ops.push((cx, cy, cz, gateway));
    for dy in [-2, -1, 1, 2] {
        ops.push((cx, cy + dy, cz, bedrock));
    }
    for dy in [-1, 1] {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            ops.push((cx + dx, cy + dy, cz + dz, bedrock));
        }
    }
    ops
}

/// Stamps a branching Chorus Plant rising from `base_y` inside a single chunk.
fn place_chorus_plant(chunk: &mut WorldChunk, lx: usize, base_y: i32, lz: usize, height: i32) {
    let plant = generated_blocks::default_state_by_name("minecraft:chorus_plant").unwrap_or(0);
    let flower = generated_blocks::default_state_by_name("minecraft:chorus_flower").unwrap_or(0);
    if plant == 0 || flower == 0 {
        return;
    }
    for dy in 1..height {
        chunk.set_world_block(lx, base_y + dy, lz, plant);
    }
    chunk.set_world_block(lx, base_y + height, lz, flower);
    if lx > 1 && lx < 14 && height >= 4 {
        chunk.set_world_block(lx + 1, base_y + height - 2, lz, plant);
        chunk.set_world_block(lx + 1, base_y + height - 1, lz, flower);
    }
}

/// Stamps a self-contained End City Purpur tower with loot chest & end rods.
fn place_end_city_tower(chunk: &mut WorldChunk, base_y: i32) {
    let purpur = generated_blocks::default_state_by_name("minecraft:purpur_block").unwrap_or(0);
    let pillar =
        generated_blocks::default_state_by_name("minecraft:purpur_pillar").unwrap_or(purpur);
    let end_bricks =
        generated_blocks::default_state_by_name("minecraft:end_stone_bricks").unwrap_or(purpur);
    let end_rod = generated_blocks::default_state_by_name("minecraft:end_rod").unwrap_or(0);
    let chest = generated_blocks::default_state_by_name("minecraft:chest").unwrap_or(purpur);
    let air = generated_blocks::default_state::AIR;
    for lz in 4..=11usize {
        for lx in 4..=11usize {
            let wall = lx == 4 || lx == 11 || lz == 4 || lz == 11;
            let corner = (lx == 4 || lx == 11) && (lz == 4 || lz == 11);
            chunk.set_world_block(lx, base_y, lz, end_bricks);
            for dy in 1..=10 {
                let floor = dy == 5 || dy == 10;
                let doorway = lx == 7 && lz == 4 && dy <= 2;
                let blk = if corner {
                    pillar
                } else if floor {
                    purpur
                } else if wall && !doorway {
                    if dy % 4 == 0 { end_bricks } else { purpur }
                } else {
                    air
                };
                chunk.set_world_block(lx, base_y + dy, lz, blk);
            }
        }
    }
    chunk.set_world_block(7, base_y + 1, 9, chest);
    chunk.set_world_block(8, base_y + 6, 9, chest);
    if end_rod != 0 {
        chunk.set_world_block(5, base_y + 1, 5, end_rod);
        chunk.set_world_block(10, base_y + 11, 10, end_rod);
    }
}

/// Stamps an iconic floating End Ship (Purpur hull, mast, Elytra chest landmark).
fn place_end_ship(chunk: &mut WorldChunk, base_y: i32) {
    let purpur = generated_blocks::default_state_by_name("minecraft:purpur_block").unwrap_or(0);
    let obsidian = generated_blocks::default_state_by_name("minecraft:obsidian").unwrap_or(purpur);
    let end_rod = generated_blocks::default_state_by_name("minecraft:end_rod").unwrap_or(0);
    let chest = generated_blocks::default_state_by_name("minecraft:chest").unwrap_or(purpur);
    let air = generated_blocks::default_state::AIR;
    for lz in 2..=13usize {
        for lx in 5..=10usize {
            let rim = lx == 5 || lx == 10 || lz == 2 || lz == 13;
            chunk.set_world_block(lx, base_y, lz, if rim { obsidian } else { purpur });
            chunk.set_world_block(lx, base_y + 1, lz, if rim { purpur } else { air });
        }
    }
    for dy in 1..=6 {
        chunk.set_world_block(7, base_y + dy, 7, purpur);
    }
    if end_rod != 0 {
        chunk.set_world_block(7, base_y + 7, 7, end_rod);
    }
    chunk.set_world_block(7, base_y + 1, 11, chest);
}

#[inline]
fn hash2(seed: u64, x: i32, z: i32) -> f64 {
    let mut h = seed
        ^ (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    ((h >> 11) as f64) * (2.0 / ((1u64 << 53) as f64)) - 1.0
}

#[inline]
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + t * (b - a)
}

fn value_noise_2d(seed: u64, x: f64, z: f64) -> f64 {
    let xi = x.floor() as i32;
    let zi = z.floor() as i32;
    let xf = fade(x - xi as f64);
    let zf = fade(z - zi as f64);
    let xi1 = xi.wrapping_add(1);
    let zi1 = zi.wrapping_add(1);
    lerp(
        lerp(hash2(seed, xi, zi), hash2(seed, xi1, zi), xf),
        lerp(hash2(seed, xi, zi1), hash2(seed, xi1, zi1), xf),
        zf,
    )
}

#[derive(Debug, Clone, Copy)]
struct EndBlocks {
    end_stone: u32,
    obsidian: u32,
    bedrock: u32,
    iron_bars: u32,
}

impl EndBlocks {
    fn resolve() -> Self {
        let by_name = |name: &str, fallback: u32| {
            generated_blocks::default_state_by_name(name).unwrap_or(fallback)
        };
        let stone = generated_blocks::default_state::STONE;
        Self {
            end_stone: by_name("minecraft:end_stone", stone),
            obsidian: by_name("minecraft:obsidian", stone),
            bedrock: generated_blocks::default_state::BEDROCK,
            iron_bars: by_name("minecraft:iron_bars", stone),
        }
    }
}

/// Deterministic End dimension generator (`min_y = 0`, `16` sections, skylight enabled).
#[derive(Debug, Clone, Copy)]
pub struct EndGenerator {
    pub seed: u64,
}

impl EndGenerator {
    pub const fn new(seed: u64) -> Self {
        Self { seed }
    }

    pub const fn safe_origin_spawn(&self) -> [f64; 3] {
        END_SPAWN_FEET_POS
    }

    /// Computes main island surface height at `(wx, wz)`, returning `None` over void.
    pub fn island_surface_y(&self, wx: i32, wz: i32) -> Option<i32> {
        let dist = (wx as f64).hypot(wz as f64);
        let edge_n = value_noise_2d(self.seed ^ 0xE1D0_0001, wx as f64 * 0.04, wz as f64 * 0.04);
        let eff_r = END_MAIN_ISLAND_RADIUS + edge_n * 5.0;
        if dist > eff_r {
            return None;
        }
        let h_noise = value_noise_2d(
            self.seed ^ 0xE1D0_0002,
            wx as f64 * 0.035,
            wz as f64 * 0.035,
        ) * 3.0;
        let flat_blend = ((dist - 8.0) / 14.0).clamp(0.0, 1.0);
        Some((61.0 + h_noise * flat_blend).round() as i32)
    }

    pub fn surface_height(&self, wx: i32, wz: i32) -> i32 {
        self.island_surface_y(wx, wz).unwrap_or(0)
    }

    pub fn generate_chunk(&self, pos: ChunkPos) -> WorldChunk {
        let b = EndBlocks::resolve();
        let mut chunk = WorldChunk::new_empty_with_bounds(pos, END_MIN_Y, END_SECTIONS, true);
        let biome_id = EndBiome::TheEnd.protocol_id();
        for sec in &mut chunk.sections {
            sec.set_biome_id(biome_id);
        }

        let base_x = pos.x * 16;
        let base_z = pos.z * 16;
        let pillars = end_pillar_specs();

        for lz in 0..16 {
            let wz = base_z + lz as i32;
            for lx in 0..16 {
                let wx = base_x + lx as i32;
                let dist = (wx as f64).hypot(wz as f64);

                // Central main End Stone island with classic tapered underside
                if let Some(top_y) = self.island_surface_y(wx, wz) {
                    let frac = (dist / END_MAIN_ISLAND_RADIUS).clamp(0.0, 1.0);
                    let thickness = ((1.0 - frac * frac) * 26.0 + 4.0).round() as i32;
                    let bot_y = (top_y - thickness).max(20);
                    for y in bot_y..=top_y {
                        chunk.set_world_block(lx, y, lz, b.end_stone);
                    }
                }

                // Stamp any obsidian pillar intersecting this column
                for p in &pillars {
                    let dx = wx - p.x;
                    let dz = wz - p.z;
                    if dx.abs() <= p.radius && dz.abs() <= p.radius {
                        let d2 = dx * dx + dz * dz;
                        if d2 <= p.radius * p.radius + 1 {
                            for y in 0..=p.height {
                                chunk.set_world_block(lx, y, lz, b.obsidian);
                            }
                            if dx == 0 && dz == 0 {
                                chunk.set_world_block(lx, p.height, lz, b.bedrock);
                            }
                        }
                        // Iron-bar cage surrounding guarded End Crystals
                        if p.guarded {
                            let on_edge = dx.abs() == p.radius || dz.abs() == p.radius;
                            if on_edge {
                                for dy in 1..=3 {
                                    chunk.set_world_block(lx, p.height + dy, lz, b.iron_bars);
                                }
                                if dx.abs() == p.radius && dz.abs() == p.radius {
                                    chunk.set_world_block(lx, p.height + 4, lz, b.iron_bars);
                                }
                            }
                            for dy in 1..=3 {
                                if !on_edge
                                    && (dx.abs() == p.radius - 1 || dz.abs() == p.radius - 1)
                                {
                                    let _ = dy;
                                }
                            }
                            if dx.abs() < p.radius && dz.abs() < p.radius && (dx != 0 || dz != 0) {
                                chunk.set_world_block(lx, p.height + 4, lz, b.iron_bars);
                            }
                        }
                    }
                }
            }
        }

        // Stamp unlit central Exit Portal fountain if overlapping this chunk
        for (wx, wy, wz, st) in build_exit_portal_ops(false, false) {
            if wx.div_euclid(16) == pos.x && wz.div_euclid(16) == pos.z {
                chunk.set_world_block(
                    wx.rem_euclid(16) as usize,
                    wy,
                    wz.rem_euclid(16) as usize,
                    st,
                );
            }
        }

        // Stamp 5x5 obsidian spawn platform if overlapping this chunk
        for (wx, wy, wz, st) in build_obsidian_spawn_platform_ops() {
            if wx.div_euclid(16) == pos.x && wz.div_euclid(16) == pos.z {
                chunk.set_world_block(
                    wx.rem_euclid(16) as usize,
                    wy,
                    wz.rem_euclid(16) as usize,
                    st,
                );
            }
        }

        // Outer End islands (dist >= 960), Chorus plants, End Cities & floating End Ships
        let center_dist = ((base_x + 8) as f64).hypot((base_z + 8) as f64);
        if center_dist >= OUTER_END_MIN_RADIUS - 32.0 {
            let outer_biome = EndBiome::EndHighlands.protocol_id();
            for sec in &mut chunk.sections {
                sec.set_biome_id(outer_biome);
            }
            for lz in 0..16 {
                let wz = base_z + lz as i32;
                for lx in 0..16 {
                    let wx = base_x + lx as i32;
                    let island_n = value_noise_2d(
                        self.seed ^ 0x0E7E_0001,
                        wx as f64 * 0.025,
                        wz as f64 * 0.025,
                    );
                    let near_arrival = ((wx - 1024) as f64).hypot(wz as f64) < 18.0;
                    if near_arrival || island_n > 0.15 {
                        let h = 61 + (island_n.max(0.0) * 6.0).round() as i32;
                        let bot = h - if near_arrival {
                            8
                        } else {
                            (island_n.max(0.0) * 14.0).round() as i32 + 4
                        };
                        for y in bot.max(36)..=h {
                            chunk.set_world_block(lx, y, lz, b.end_stone);
                        }
                    }
                }
            }
            let cx_mod = pos.x.rem_euclid(16);
            let cz_mod = pos.z.rem_euclid(16);
            let center_y = chunk.get_world_block(7, 62, 7);
            if cx_mod == 4 && cz_mod == 4 {
                place_end_city_tower(&mut chunk, 63);
            } else if cx_mod == 12 && cz_mod == 12 {
                place_end_ship(&mut chunk, 84);
            } else if center_y == b.end_stone && (cx_mod + cz_mod).rem_euclid(3) == 0 {
                place_chorus_plant(&mut chunk, 7, 62, 7, 3 + (cx_mod % 3));
            }
        }

        let _ = END_HEIGHT;
        chunk
    }

    pub fn generate_and_encode_batch_parallel(
        &self,
        coords: &[ChunkPos],
    ) -> Vec<(ChunkPos, WorldChunk, Vec<u8>)> {
        coords
            .par_iter()
            .map(|&pos| {
                let chunk = self.generate_chunk(pos);
                let pkt = chunk.encode_level_chunk_with_light(false);
                (pos, chunk, pkt)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_generator_builds_main_island_pillars_exit_portal_and_spawn_platform() {
        let generator = EndGenerator::new(0xE1D_2026);
        let origin = generator.generate_chunk(ChunkPos { x: 0, z: 0 });
        assert_eq!(origin.min_y, 0);
        assert_eq!(origin.sections.len(), 16);
        assert!(origin.has_skylight);
        assert_eq!(
            origin.get_world_block(0, END_EXIT_PORTAL_POS.1, 0),
            generated_blocks::default_state::BEDROCK
        );

        let pillars = end_pillar_specs();
        assert_eq!(pillars.len(), 10);
        let p0 = pillars[0];
        let pc = ChunkPos {
            x: p0.x.div_euclid(16),
            z: p0.z.div_euclid(16),
        };
        let pchunk = generator.generate_chunk(pc);
        let obsidian = generated_blocks::default_state_by_name("minecraft:obsidian").unwrap();
        assert_eq!(
            pchunk.get_world_block(
                p0.x.rem_euclid(16) as usize,
                p0.height - 1,
                p0.z.rem_euclid(16) as usize
            ),
            obsidian
        );

        let spawn_chunk = generator.generate_chunk(ChunkPos {
            x: END_SPAWN_PLATFORM_CENTER.0.div_euclid(16),
            z: END_SPAWN_PLATFORM_CENTER.2.div_euclid(16),
        });
        assert_eq!(
            spawn_chunk.get_world_block(
                END_SPAWN_PLATFORM_CENTER.0.rem_euclid(16) as usize,
                END_SPAWN_PLATFORM_CENTER.1,
                END_SPAWN_PLATFORM_CENTER.2.rem_euclid(16) as usize,
            ),
            obsidian
        );
        assert_eq!(end_crystal_spawn_positions().len(), 10);
    }

    #[test]
    fn exit_portal_lighting_places_end_portal_and_dragon_egg() {
        let end_portal = generated_blocks::default_state_by_name("minecraft:end_portal").unwrap();
        let dragon_egg = generated_blocks::default_state_by_name("minecraft:dragon_egg").unwrap();
        let ops = build_exit_portal_ops(true, true);
        assert!(ops.iter().any(|&(_, _, _, st)| st == end_portal));
        assert!(ops.iter().any(|&(_, _, _, st)| st == dragon_egg));
    }

    #[test]
    fn end_gateway_and_outer_end_cities_and_ships_generate() {
        let gateway = generated_blocks::default_state_by_name("minecraft:end_gateway").unwrap();
        let gops = build_end_gateway_ops(END_GATEWAY_POS);
        assert!(gops.iter().any(|&(_, _, _, st)| st == gateway));

        let generator = EndGenerator::new(0xE1D_2026);
        let purpur = generated_blocks::default_state_by_name("minecraft:purpur_block").unwrap();
        let pillar = generated_blocks::default_state_by_name("minecraft:purpur_pillar").unwrap();
        let city = generator.generate_chunk(ChunkPos { x: 68, z: 4 });
        assert_eq!(city.get_world_block(4, 64, 4), pillar);
        assert_eq!(city.get_world_block(5, 64, 4), purpur);
        let ship = generator.generate_chunk(ChunkPos { x: 76, z: 12 });
        assert_eq!(ship.get_world_block(6, 84, 6), purpur);
    }
}
