//! Deterministic procedural Nether worldgen (`the_nether`, `Y = 0..256`, cavern roof at `Y = 127`),
//! featuring all 5 official MC `26.3` Nether biomes, lava ocean (`Y = 31`), ores (`ancient_debris`),
//! hanging glowstone, fungi trees, basalt columns, Nether Fortresses, and Bastion Remnants.

use crate::biomes::NetherBiome;
use crate::{ChunkPos, NETHER_HEIGHT, NETHER_MIN_Y, NETHER_SECTIONS, WorldChunk, generated_blocks};
use rayon::prelude::*;

pub const NETHER_LAVA_LEVEL: i32 = 31;
pub const NETHER_ROOF_Y: i32 = 127;

#[inline]
fn hash3(seed: u64, x: i32, y: i32, z: i32) -> f64 {
    let mut h = seed
        ^ (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (z as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    ((h >> 11) as f64) * (2.0 / ((1u64 << 53) as f64)) - 1.0
}

#[inline]
fn hash2_u64(seed: u64, x: i32, z: i32) -> u64 {
    let mut h = seed
        ^ (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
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
    let v00 = hash3(seed, xi, 0, zi);
    let v10 = hash3(seed, xi1, 0, zi);
    let v01 = hash3(seed, xi, 0, zi1);
    let v11 = hash3(seed, xi1, 0, zi1);
    lerp(lerp(v00, v10, xf), lerp(v01, v11, xf), zf)
}

fn fbm_2d(seed: u64, mut x: f64, mut z: f64, octaves: usize) -> f64 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    for oct in 0..octaves {
        sum += amp * value_noise_2d(seed.wrapping_add(oct as u64 * 1019), x, z);
        norm += amp;
        x *= 2.02;
        z *= 2.02;
        amp *= 0.5;
    }
    if norm == 0.0 {
        return 0.0;
    }
    sum / norm
}

#[derive(Debug, Clone, Copy)]
struct NetherBlocks {
    air: u32,
    bedrock: u32,
    netherrack: u32,
    lava: u32,
    glowstone: u32,
    soul_sand: u32,
    soul_soil: u32,
    soul_fire: u32,
    basalt: u32,
    blackstone: u32,
    polished_blackstone_bricks: u32,
    gilded_blackstone: u32,
    gold_block: u32,
    magma_block: u32,
    crimson_nylium: u32,
    crimson_stem: u32,
    nether_wart_block: u32,
    warped_nylium: u32,
    warped_stem: u32,
    warped_wart_block: u32,
    shroomlight: u32,
    nether_quartz_ore: u32,
    nether_gold_ore: u32,
    ancient_debris: u32,
    nether_bricks: u32,
    nether_brick_fence: u32,
    nether_wart: u32,
    chest: u32,
}

impl NetherBlocks {
    fn resolve() -> Self {
        let by_name = |name: &str, fallback: u32| {
            generated_blocks::default_state_by_name(name).unwrap_or(fallback)
        };
        let netherrack = by_name(
            "minecraft:netherrack",
            generated_blocks::default_state::STONE,
        );
        let stone = generated_blocks::default_state::STONE;
        Self {
            air: generated_blocks::default_state::AIR,
            bedrock: generated_blocks::default_state::BEDROCK,
            netherrack,
            lava: by_name("minecraft:lava", generated_blocks::default_state::WATER),
            glowstone: generated_blocks::default_state::GLOWSTONE,
            soul_sand: by_name("minecraft:soul_sand", netherrack),
            soul_soil: by_name("minecraft:soul_soil", netherrack),
            soul_fire: by_name("minecraft:soul_fire", generated_blocks::default_state::AIR),
            basalt: by_name("minecraft:basalt", stone),
            blackstone: by_name("minecraft:blackstone", stone),
            polished_blackstone_bricks: by_name("minecraft:polished_blackstone_bricks", stone),
            gilded_blackstone: by_name("minecraft:gilded_blackstone", stone),
            gold_block: by_name("minecraft:gold_block", stone),
            magma_block: by_name("minecraft:magma_block", netherrack),
            crimson_nylium: by_name("minecraft:crimson_nylium", netherrack),
            crimson_stem: by_name("minecraft:crimson_stem", netherrack),
            nether_wart_block: by_name("minecraft:nether_wart_block", netherrack),
            warped_nylium: by_name("minecraft:warped_nylium", netherrack),
            warped_stem: by_name("minecraft:warped_stem", netherrack),
            warped_wart_block: by_name("minecraft:warped_wart_block", netherrack),
            shroomlight: by_name(
                "minecraft:shroomlight",
                generated_blocks::default_state::GLOWSTONE,
            ),
            nether_quartz_ore: by_name("minecraft:nether_quartz_ore", netherrack),
            nether_gold_ore: by_name("minecraft:nether_gold_ore", netherrack),
            ancient_debris: by_name("minecraft:ancient_debris", netherrack),
            nether_bricks: by_name("minecraft:nether_bricks", stone),
            nether_brick_fence: by_name("minecraft:nether_brick_fence", stone),
            nether_wart: by_name(
                "minecraft:nether_wart",
                generated_blocks::default_state::AIR,
            ),
            chest: by_name(
                "minecraft:chest",
                generated_blocks::default_state::OAK_PLANKS,
            ),
        }
    }
}

/// Deterministic multi-biome Nether generator (`min_y = 0`, `16` sections, no skylight).
#[derive(Debug, Clone, Copy)]
pub struct NetherGenerator {
    pub seed: u64,
}

impl NetherGenerator {
    pub const fn new(seed: u64) -> Self {
        Self { seed }
    }

    pub fn biome_at(&self, wx: i32, wz: i32) -> NetherBiome {
        let dist = ((wx - 8) as f64).hypot((wz - 8) as f64);
        let temp = fbm_2d(
            self.seed ^ 0xA11A_1111,
            wx as f64 * 0.006,
            wz as f64 * 0.006,
            3,
        );
        let humid = fbm_2d(
            self.seed ^ 0xB22B_2222,
            wx as f64 * 0.0065,
            wz as f64 * 0.0065,
            3,
        );
        NetherBiome::classify(temp, humid, dist)
    }

    /// Returns the solid floor height (in `Y = 34..=66`) at world `(wx, wz)`.
    pub fn floor_height(&self, wx: i32, wz: i32) -> i32 {
        let dist = ((wx - 8) as f64).hypot((wz - 8) as f64);
        let base = 42.0
            + fbm_2d(
                self.seed ^ 0xC33C_3333,
                wx as f64 * 0.022,
                wz as f64 * 0.022,
                3,
            ) * 18.0;
        let plateau = fbm_2d(
            self.seed ^ 0xD44D_4444,
            wx as f64 * 0.009,
            wz as f64 * 0.009,
            2,
        ) * 10.0;
        let raw = (base + plateau).round() as i32;
        if dist < 12.0 {
            // Flat, safe landing shelf around the origin so Nether entry never dumps into lava.
            44
        } else {
            raw.clamp(24, 68)
        }
    }

    /// Returns the cavern ceiling underside height (in `Y = 82..=114`) at world `(wx, wz)`.
    pub fn ceiling_height(&self, wx: i32, wz: i32) -> i32 {
        let raw = 96.0
            + fbm_2d(
                self.seed ^ 0xE55E_5555,
                wx as f64 * 0.018,
                wz as f64 * 0.018,
                3,
            ) * 16.0;
        (raw.round() as i32).clamp(80, 114)
    }

    /// Safe landing feet position near origin `(8.5, y, 8.5)` in the Nether.
    pub fn safe_origin_spawn(&self) -> [f64; 3] {
        [8.5, (self.floor_height(8, 8) + 1) as f64, 8.5]
    }

    pub fn generate_chunk(&self, pos: ChunkPos) -> WorldChunk {
        let b = NetherBlocks::resolve();
        let mut chunk =
            WorldChunk::new_empty_with_bounds(pos, NETHER_MIN_Y, NETHER_SECTIONS, false);
        let center_biome = self.biome_at(pos.x * 16 + 8, pos.z * 16 + 8);
        let biome_id = center_biome.protocol_id();
        for sec in &mut chunk.sections {
            sec.biome_id = biome_id;
        }

        let base_x = pos.x * 16;
        let base_z = pos.z * 16;
        let mut floor_grid = [[0i32; 16]; 16];
        let mut ceil_grid = [[0i32; 16]; 16];

        for lz in 0..16 {
            for lx in 0..16 {
                let wx = base_x + lx as i32;
                let wz = base_z + lz as i32;
                let floor_y = self.floor_height(wx, wz);
                let ceil_y = self.ceiling_height(wx, wz).max(floor_y + 16);
                floor_grid[lz][lx] = floor_y;
                ceil_grid[lz][lx] = ceil_y;
                let col_biome = self.biome_at(wx, wz);

                // Solid floor bedrock + ceiling bedrock
                chunk.set_world_block(lx, 0, lz, b.bedrock);
                chunk.set_world_block(lx, NETHER_ROOF_Y, lz, b.bedrock);
                let bottom_br = 1 + (hash2_u64(self.seed ^ 17, wx, wz) & 3) as i32;
                let top_br = NETHER_ROOF_Y - (hash2_u64(self.seed ^ 31, wx, wz) & 3) as i32;

                let surface_block = match col_biome {
                    NetherBiome::NetherWastes => b.netherrack,
                    NetherBiome::SoulSandValley => {
                        if hash2_u64(self.seed ^ 51, wx, wz) & 1 == 0 {
                            b.soul_sand
                        } else {
                            b.soul_soil
                        }
                    }
                    NetherBiome::CrimsonForest => {
                        if floor_y > NETHER_LAVA_LEVEL {
                            b.crimson_nylium
                        } else {
                            b.netherrack
                        }
                    }
                    NetherBiome::WarpedForest => {
                        if floor_y > NETHER_LAVA_LEVEL {
                            b.warped_nylium
                        } else {
                            b.netherrack
                        }
                    }
                    NetherBiome::BasaltDeltas => {
                        if hash2_u64(self.seed ^ 73, wx, wz).is_multiple_of(3) {
                            b.blackstone
                        } else {
                            b.basalt
                        }
                    }
                };

                let base_rock = match col_biome {
                    NetherBiome::BasaltDeltas => b.blackstone,
                    _ => b.netherrack,
                };

                for y in 1..NETHER_ROOF_Y {
                    if (y <= bottom_br && hash3(self.seed ^ 19, wx, y, wz) > -0.25)
                        || (y >= top_br && hash3(self.seed ^ 23, wx, y, wz) > -0.25)
                    {
                        chunk.set_world_block(lx, y, lz, b.bedrock);
                    } else if y <= floor_y {
                        let mat = if y == floor_y {
                            surface_block
                        } else if y == floor_y - 1 && col_biome == NetherBiome::SoulSandValley {
                            b.soul_soil
                        } else {
                            // Ores embedded inside netherrack
                            let ore_h = hash3(self.seed ^ 901, wx, y, wz);
                            if (8..=22).contains(&y) && ore_h > 0.985 {
                                b.ancient_debris
                            } else if ore_h > 0.965 {
                                b.nether_gold_ore
                            } else if ore_h < -0.95 {
                                b.nether_quartz_ore
                            } else {
                                base_rock
                            }
                        };
                        chunk.set_world_block(lx, y, lz, mat);
                    } else if y >= ceil_y {
                        chunk.set_world_block(lx, y, lz, b.netherrack);
                    } else if y <= NETHER_LAVA_LEVEL {
                        chunk.set_world_block(lx, y, lz, b.lava);
                    }
                }

                // Soul fire patches in Soul Sand Valley & magma pools in Basalt Deltas
                if floor_y > NETHER_LAVA_LEVEL {
                    let h = hash2_u64(self.seed ^ 131, wx, wz);
                    match col_biome {
                        NetherBiome::SoulSandValley
                            if h.is_multiple_of(47) && floor_y + 1 < ceil_y =>
                        {
                            chunk.set_world_block(lx, floor_y, lz, b.soul_soil);
                            chunk.set_world_block(lx, floor_y + 1, lz, b.soul_fire);
                        }
                        NetherBiome::BasaltDeltas if h.is_multiple_of(29) => {
                            chunk.set_world_block(lx, floor_y, lz, b.magma_block);
                        }
                        _ => {}
                    }
                }
            }
        }

        // Biome surface features kept inside chunk interior so chunk seams stay clean.
        let ch = hash2_u64(self.seed ^ 0xF00D_1234, pos.x, pos.z);
        if (pos.x, pos.z) != (0, 0) {
            match center_biome {
                NetherBiome::CrimsonForest | NetherBiome::WarpedForest => {
                    let is_crimson = center_biome == NetherBiome::CrimsonForest;
                    let stem = if is_crimson {
                        b.crimson_stem
                    } else {
                        b.warped_stem
                    };
                    let cap = if is_crimson {
                        b.nether_wart_block
                    } else {
                        b.warped_wart_block
                    };
                    for i in 0..2u64 {
                        let fh = hash2_u64(ch.wrapping_add(i * 97), pos.x, pos.z);
                        let lx = 3 + (fh % 10) as usize;
                        let lz = 3 + ((fh >> 8) % 10) as usize;
                        let fy = floor_grid[lz][lx];
                        if fy > NETHER_LAVA_LEVEL && fy + 8 < ceil_grid[lz][lx] {
                            place_huge_fungus(&mut chunk, lx, fy + 1, lz, stem, cap, b.shroomlight);
                        }
                    }
                }
                NetherBiome::BasaltDeltas => {
                    let lx = 3 + (ch % 10) as usize;
                    let lz = 3 + ((ch >> 6) % 10) as usize;
                    let fy = floor_grid[lz][lx];
                    let height = 4 + (ch % 6) as i32;
                    if fy > NETHER_LAVA_LEVEL && fy + height < ceil_grid[lz][lx] {
                        for dy in 1..=height {
                            chunk.set_world_block(lx, fy + dy, lz, b.basalt);
                        }
                    }
                }
                NetherBiome::SoulSandValley => {
                    if ch.is_multiple_of(3) {
                        let lx = 7;
                        let lz = 7;
                        let fy = floor_grid[lz][lx];
                        let cy = ceil_grid[lz][lx];
                        for y in (fy + 1)..cy {
                            chunk.set_world_block(lx, y, lz, b.basalt);
                        }
                    }
                }
                NetherBiome::NetherWastes => {}
            }
        }

        // Hanging glowstone clusters on the cavern ceiling
        if ch.is_multiple_of(2) {
            let lx = 4 + ((ch >> 12) % 8) as usize;
            let lz = 4 + ((ch >> 16) % 8) as usize;
            let cy = ceil_grid[lz][lx];
            if cy > 70 {
                chunk.set_world_block(lx, cy - 1, lz, b.glowstone);
                chunk.set_world_block(lx, cy - 2, lz, b.glowstone);
                chunk.set_world_block(lx - 1, cy - 2, lz, b.glowstone);
                chunk.set_world_block(lx + 1, cy - 2, lz, b.glowstone);
                chunk.set_world_block(lx, cy - 2, lz - 1, b.glowstone);
                chunk.set_world_block(lx, cy - 2, lz + 1, b.glowstone);
            }
        }

        // Deterministic Nether structures (non-overlapping grid cells)
        if pos.x.rem_euclid(8) == 2 && pos.z.rem_euclid(8) == 2 && (pos.x, pos.z) != (0, 0) {
            let fy = floor_grid[8][8].clamp(NETHER_LAVA_LEVEL + 6, 68);
            place_nether_fortress(&mut chunk, fy, &b);
        } else if pos.x.rem_euclid(8) == 6 && pos.z.rem_euclid(8) == 6 && (pos.x, pos.z) != (0, 0) {
            let fy = floor_grid[8][8].clamp(NETHER_LAVA_LEVEL + 4, 66);
            place_bastion_remnant(&mut chunk, fy, &b);
        }

        let _ = b.air;
        let _ = NETHER_HEIGHT;
        chunk
    }

    /// Generates and wire-encodes a batch of Nether chunks in parallel across all CPU cores.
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

fn place_huge_fungus(
    chunk: &mut WorldChunk,
    cx: usize,
    base_y: i32,
    cz: usize,
    stem: u32,
    cap: u32,
    shroomlight: u32,
) {
    let height = 5;
    for dy in 0..height {
        chunk.set_world_block(cx, base_y + dy, cz, stem);
    }
    for dz in -2isize..=2 {
        for dx in -2isize..=2 {
            let ax = cx as isize + dx;
            let az = cz as isize + dz;
            if !(0..16).contains(&ax) || !(0..16).contains(&az) {
                continue;
            }
            let edge = dx.abs() == 2 && dz.abs() == 2;
            if !edge {
                let blk = if dx.abs() == 1 && dz == 0 {
                    shroomlight
                } else {
                    cap
                };
                chunk.set_world_block(ax as usize, base_y + height - 1, az as usize, blk);
            }
            if dx.abs() <= 1 && dz.abs() <= 1 {
                chunk.set_world_block(ax as usize, base_y + height, az as usize, cap);
            }
        }
    }
}

fn place_nether_fortress(chunk: &mut WorldChunk, base_y: i32, b: &NetherBlocks) {
    // Support pillars down to floor/lava
    for &(px, pz) in &[(2usize, 2usize), (13, 2), (2, 13), (13, 13)] {
        for y in (NETHER_LAVA_LEVEL - 2)..base_y {
            chunk.set_world_block(px, y, pz, b.nether_bricks);
        }
    }
    // Bridge deck + battlements + interior clearance
    for lz in 2..=13 {
        for lx in 2..=13 {
            chunk.set_world_block(lx, base_y, lz, b.nether_bricks);
            let border = lx == 2 || lx == 13 || lz == 2 || lz == 13;
            for dy in 1..=4 {
                let blk = if border && dy == 1 {
                    b.nether_brick_fence
                } else {
                    b.air
                };
                chunk.set_world_block(lx, base_y + dy, lz, blk);
            }
        }
    }
    // Soul sand + Nether Wart garden patch & fortress loot chest
    for lz in 6..=9 {
        for lx in 6..=9 {
            chunk.set_world_block(lx, base_y, lz, b.soul_sand);
            chunk.set_world_block(lx, base_y + 1, lz, b.nether_wart);
        }
    }
    chunk.set_world_block(4, base_y + 1, 7, b.chest);
    chunk.set_world_block(11, base_y + 3, 7, b.glowstone);
    // Archway pillars
    for dy in 1..=4 {
        for &(px, pz) in &[(2usize, 2usize), (13, 2), (2, 13), (13, 13)] {
            chunk.set_world_block(px, base_y + dy, pz, b.nether_bricks);
        }
    }
}

fn place_bastion_remnant(chunk: &mut WorldChunk, base_y: i32, b: &NetherBlocks) {
    // Foundation + tiered blackstone ramparts
    for lz in 3..=12 {
        for lx in 3..=12 {
            for y in (base_y - 4)..=base_y {
                chunk.set_world_block(lx, y, lz, b.blackstone);
            }
            let wall = lx == 3 || lx == 12 || lz == 3 || lz == 12;
            let doorway = (lx == 7 || lx == 8) && lz == 3;
            for dy in 1..=5 {
                let blk = if wall && !(doorway && dy <= 3) {
                    if (lx + lz + dy as usize).is_multiple_of(7) {
                        b.gilded_blackstone
                    } else {
                        b.polished_blackstone_bricks
                    }
                } else {
                    b.air
                };
                chunk.set_world_block(lx, base_y + dy, lz, blk);
            }
        }
    }
    // Treasure gold core & bastion loot chest
    chunk.set_world_block(7, base_y + 1, 8, b.gold_block);
    chunk.set_world_block(8, base_y + 1, 8, b.gold_block);
    chunk.set_world_block(7, base_y + 2, 8, b.gold_block);
    chunk.set_world_block(8, base_y + 1, 9, b.chest);
    chunk.set_world_block(7, base_y + 4, 7, b.shroomlight);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nether_generator_builds_valid_16_section_chunk_with_no_skylight() {
        let generator = NetherGenerator::new(12345);
        let chunk = generator.generate_chunk(ChunkPos { x: 0, z: 0 });
        assert_eq!(chunk.min_y, 0);
        assert_eq!(chunk.sections.len(), 16);
        assert!(!chunk.has_skylight);
        let light = crate::lighting::compute_chunk_lighting(&chunk);
        assert!(light.sky_sections.iter().all(|s| s.iter().all(|&b| b == 0)));
        assert_eq!(
            chunk.get_world_block(8, 0, 8),
            generated_blocks::default_state::BEDROCK
        );
        assert_eq!(
            chunk.get_world_block(8, 127, 8),
            generated_blocks::default_state::BEDROCK
        );
        let encoded = chunk.encode_level_chunk_with_light(false);
        assert!(encoded.len() > 8000);
    }

    #[test]
    fn nether_fortress_and_bastion_cells_generate_structures() {
        let generator = NetherGenerator::new(999);
        let fortress = generator.generate_chunk(ChunkPos { x: 2, z: 2 });
        let bricks = generated_blocks::default_state_by_name("minecraft:nether_bricks").unwrap();
        let mut found_bricks = false;
        for y in 30..80 {
            if fortress.get_world_block(2, y, 2) == bricks {
                found_bricks = true;
                break;
            }
        }
        assert!(found_bricks);

        let bastion = generator.generate_chunk(ChunkPos { x: 6, z: 6 });
        let gold = generated_blocks::default_state_by_name("minecraft:gold_block").unwrap();
        let mut found_gold = false;
        for y in 30..80 {
            if bastion.get_world_block(7, y, 8) == gold {
                found_gold = true;
                break;
            }
        }
        assert!(found_gold);
    }
}
