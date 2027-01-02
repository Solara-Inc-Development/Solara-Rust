//! Multi-octave procedural Overworld terrain, 6D multi-noise router covering all 56 MC `26.3`
//! Overworld biomes (surface + underground cave biomes in `4x4x4` palettes), caves, ores, lakes,
//! biome-specific vegetation, and all core Phase 29 structures with `rayon` parallel generation.

use crate::biomes::{OverworldBiome, OverworldNoiseParams, SurfaceBiome};
use crate::perf::{fbm_2d_x4, value_noise_3d_x4, with_chunk_encode_buffers};
use crate::structures::{
    StructureKind, place_abandoned_mineshaft, place_amethyst_geode, place_ancient_city,
    place_buried_treasure, place_desert_pyramid, place_desert_well, place_igloo,
    place_jungle_temple, place_monster_dungeon, place_ocean_monument, place_ocean_ruin,
    place_pillager_outpost, place_ruined_portal, place_shipwreck, place_stronghold_portal_room,
    place_trial_chambers, place_village, place_watchtower_ruin, place_witch_hut,
    place_woodland_mansion, stronghold_portal_pos, surface_structure_in_chunk,
    underground_structure_in_chunk,
};
use crate::{ChunkPos, WorldChunk, generated_blocks};
use rayon::prelude::*;

pub const SEA_LEVEL: i32 = -56;

/// Returns the number of active `rayon` CPU worker threads used for parallel worldgen & lighting.
pub fn worker_threads() -> usize {
    rayon::current_num_threads()
}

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
        sum += amp * value_noise_2d(seed.wrapping_add(oct as u64 * 1013), x, z);
        norm += amp;
        x *= 2.03;
        z *= 2.03;
        amp *= 0.5;
    }
    if norm == 0.0 {
        return 0.0;
    }
    sum / norm
}

#[inline]
fn block_or(name: &str, fallback: u32) -> u32 {
    generated_blocks::default_state_by_name(name).unwrap_or(fallback)
}

/// Deterministic procedural Overworld terrain & 6D multi-noise biome generator.
#[derive(Debug, Clone, Copy)]
pub struct TerrainGenerator {
    pub seed: u64,
}

impl TerrainGenerator {
    pub const fn new(seed: u64) -> Self {
        Self { seed }
    }

    /// Samples the 6D Overworld climate vector at `(wx, wz)` and normalized depth `depth`.
    pub fn noise_params_at(&self, wx: i32, wz: i32, depth: f64) -> OverworldNoiseParams {
        let fx = wx as f64;
        let fz = wz as f64;
        let temperature = fbm_2d(self.seed ^ 0x7E49_1111, fx * 0.0028, fz * 0.0028, 3);
        let humidity = fbm_2d(self.seed ^ 0x40AD_2222, fx * 0.0031, fz * 0.0031, 3);
        let continentalness = fbm_2d(self.seed ^ 0xC097_3333, fx * 0.0024, fz * 0.0024, 4);
        let erosion = fbm_2d(self.seed ^ 0xE205_4444, fx * 0.0034, fz * 0.0034, 3);
        let weirdness = fbm_2d(self.seed ^ 0x9988_7766, fx * 0.0046, fz * 0.0046, 3);
        OverworldNoiseParams {
            temperature,
            humidity,
            continentalness,
            erosion,
            weirdness,
            depth,
        }
    }

    /// Full 56-biome Overworld classification at `(wx, wy, wz)`.
    pub fn overworld_biome_at(&self, wx: i32, wz: i32, top_y: i32, depth: f64) -> OverworldBiome {
        let dx = (wx - 8) as f64;
        let dz = (wz - 8) as f64;
        let dist = (dx * dx + dz * dz).sqrt();
        let mut p = self.noise_params_at(wx, wz, depth);
        // Let high terrain influence erosion slightly so tall peaks look rugged
        if top_y >= -34 && depth < 0.2 {
            p.erosion = p.erosion.min(-0.45);
        }
        OverworldBiome::classify(p, dist)
    }

    /// Backwards-compatible coarse `SurfaceBiome` query.
    pub fn biome_at(&self, wx: i32, wz: i32, top_y: i32) -> SurfaceBiome {
        self.overworld_biome_at(wx, wz, top_y, 0.0)
            .to_surface_biome()
    }

    /// Computes surface height at world `(wx, wz)`, smoothly flattening near the `(8, 8)` spawn plaza.
    pub fn surface_height(&self, wx: i32, wz: i32) -> i32 {
        let dx = (wx - 8) as f64;
        let dz = (wz - 8) as f64;
        let dist = (dx * dx + dz * dz).sqrt();

        let blend = ((dist - 12.0) / 16.0).clamp(0.0, 1.0);
        if blend <= 0.0 {
            return -60;
        }

        let continental = fbm_2d(self.seed, wx as f64 * 0.008, wz as f64 * 0.008, 4);
        let detail = fbm_2d(
            self.seed ^ 0xA5A5_5A5A,
            wx as f64 * 0.032,
            wz as f64 * 0.032,
            3,
        );
        let ridge = fbm_2d(
            self.seed ^ 0x9988_7766,
            wx as f64 * 0.014,
            wz as f64 * 0.014,
            3,
        )
        .max(0.0);
        let raw_y = -52.0 + continental * 18.0 + detail * 6.0 + ridge * ridge * 22.0;
        let blended = lerp(-60.0, raw_y, blend);
        (blended.round() as i32).clamp(-62, -20)
    }

    /// Evaluates surface heights for 4 adjacent X columns in lockstep using SIMD-friendly `[f64; 4]`
    /// batch noise kernels (auto-vectorizes to SSE2/AVX2/NEON).
    pub fn surface_heights_x4(&self, wx0: i32, wz: i32) -> [i32; 4] {
        let xs = [
            wx0 as f64,
            (wx0 + 1) as f64,
            (wx0 + 2) as f64,
            (wx0 + 3) as f64,
        ];
        let zs = [wz as f64; 4];

        let xs_c = [xs[0] * 0.008, xs[1] * 0.008, xs[2] * 0.008, xs[3] * 0.008];
        let zs_c = [zs[0] * 0.008; 4];
        let continental = fbm_2d_x4(self.seed, xs_c, zs_c, 4);

        let xs_d = [xs[0] * 0.032, xs[1] * 0.032, xs[2] * 0.032, xs[3] * 0.032];
        let zs_d = [zs[0] * 0.032; 4];
        let detail = fbm_2d_x4(self.seed ^ 0xA5A5_5A5A, xs_d, zs_d, 3);

        let xs_r = [xs[0] * 0.014, xs[1] * 0.014, xs[2] * 0.014, xs[3] * 0.014];
        let zs_r = [zs[0] * 0.014; 4];
        let ridge = fbm_2d_x4(self.seed ^ 0x9988_7766, xs_r, zs_r, 3);

        let mut out = [-60i32; 4];
        for i in 0..4 {
            let dx = xs[i] - 8.0;
            let dz = zs[i] - 8.0;
            let blend = (((dx * dx + dz * dz).sqrt() - 12.0) / 16.0).clamp(0.0, 1.0);
            if blend > 0.0 {
                let r = ridge[i].max(0.0);
                let raw_y = -52.0 + continental[i] * 18.0 + detail[i] * 6.0 + r * r * 22.0;
                out[i] = (lerp(-60.0, raw_y, blend).round() as i32).clamp(-62, -20);
            }
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn place_tree(
        chunk: &mut WorldChunk,
        lx: usize,
        lz: usize,
        top_y: i32,
        log: u32,
        leaves: u32,
        trunk_h: i32,
        conical: bool,
    ) {
        for ty in 1..=trunk_h {
            chunk.set_world_block(lx, top_y + ty, lz, log);
        }
        if conical {
            for (layer, cy) in ((top_y + 2)..=(top_y + trunk_h + 1)).enumerate() {
                let rad: i32 = if layer % 2 == 0 && cy <= top_y + trunk_h {
                    2
                } else {
                    1
                };
                for dz in -rad..=rad {
                    for dx in -rad..=rad {
                        if dx == 0 && dz == 0 && cy <= top_y + trunk_h {
                            continue;
                        }
                        if dx.abs() == rad && dz.abs() == rad {
                            continue;
                        }
                        let nx = lx as i32 + dx;
                        let nz = lz as i32 + dz;
                        if (0..16).contains(&nx) && (0..16).contains(&nz) {
                            chunk.set_world_block(nx as usize, cy, nz as usize, leaves);
                        }
                    }
                }
            }
        } else {
            let crown_base = top_y + trunk_h - 1;
            for cy in crown_base..=(crown_base + 2) {
                let rad: i32 = if cy == crown_base + 2 { 1 } else { 2 };
                for dz in -rad..=rad {
                    for dx in -rad..=rad {
                        if dx == 0 && dz == 0 && cy <= top_y + trunk_h {
                            continue;
                        }
                        if dx.abs() == rad && dz.abs() == rad && cy > crown_base {
                            continue;
                        }
                        let nx = lx as i32 + dx;
                        let nz = lz as i32 + dz;
                        if (0..16).contains(&nx) && (0..16).contains(&nz) {
                            chunk.set_world_block(nx as usize, cy, nz as usize, leaves);
                        }
                    }
                }
            }
        }
    }

    pub fn generate_chunk(&self, pos: ChunkPos) -> WorldChunk {
        let mut chunk = WorldChunk::new_empty(pos);

        let bedrock = generated_blocks::default_state::BEDROCK;
        let deepslate = generated_blocks::default_state::DEEPSLATE;
        let stone = generated_blocks::default_state::STONE;
        let dirt = generated_blocks::default_state::DIRT;
        let grass = generated_blocks::default_state::GRASS_BLOCK;
        let sand = generated_blocks::default_state::SAND;
        let red_sand = block_or("minecraft:red_sand", sand);
        let sandstone = block_or("minecraft:sandstone", sand);
        let terracotta = block_or("minecraft:terracotta", sandstone);
        let orange_tc = block_or("minecraft:orange_terracotta", terracotta);
        let red_tc = block_or("minecraft:red_terracotta", terracotta);
        let yellow_tc = block_or("minecraft:yellow_terracotta", terracotta);
        let white_tc = block_or("minecraft:white_terracotta", terracotta);
        let brown_tc = block_or("minecraft:brown_terracotta", terracotta);
        let mycelium = block_or("minecraft:mycelium", grass);
        let mud = block_or("minecraft:mud", dirt);
        let gravel = block_or("minecraft:gravel", stone);
        let snow_block = block_or("minecraft:snow_block", grass);
        let packed_ice = block_or("minecraft:packed_ice", snow_block);
        let ice = block_or("minecraft:ice", generated_blocks::default_state::WATER);
        let cactus = block_or("minecraft:cactus", generated_blocks::default_state::OAK_LOG);
        let bamboo = block_or("minecraft:bamboo", cactus);
        let water = generated_blocks::default_state::WATER;
        let cobble = generated_blocks::default_state::COBBLESTONE;
        let planks = generated_blocks::default_state::OAK_PLANKS;
        let oak_log = generated_blocks::default_state::OAK_LOG;
        let oak_leaves = generated_blocks::default_state::OAK_LEAVES;
        let birch_log = block_or("minecraft:birch_log", oak_log);
        let birch_leaves = block_or("minecraft:birch_leaves", oak_leaves);
        let spruce_log = block_or("minecraft:spruce_log", oak_log);
        let spruce_leaves = block_or("minecraft:spruce_leaves", oak_leaves);
        let acacia_log = block_or("minecraft:acacia_log", oak_log);
        let acacia_leaves = block_or("minecraft:acacia_leaves", oak_leaves);
        let jungle_log = block_or("minecraft:jungle_log", oak_log);
        let jungle_leaves = block_or("minecraft:jungle_leaves", oak_leaves);
        let dark_oak_log = block_or("minecraft:dark_oak_log", oak_log);
        let dark_oak_leaves = block_or("minecraft:dark_oak_leaves", oak_leaves);
        let cherry_log = block_or("minecraft:cherry_log", oak_log);
        let cherry_leaves = block_or("minecraft:cherry_leaves", oak_leaves);
        let pale_oak_log = block_or("minecraft:pale_oak_log", birch_log);
        let pale_oak_leaves = block_or("minecraft:pale_oak_leaves", birch_leaves);
        let mangrove_log = block_or("minecraft:mangrove_log", oak_log);
        let mangrove_leaves = block_or("minecraft:mangrove_leaves", oak_leaves);
        let moss_block = block_or("minecraft:moss_block", grass);
        let sculk = block_or("minecraft:sculk", deepslate);
        let dripstone = block_or("minecraft:dripstone_block", stone);
        let glowstone = generated_blocks::default_state::GLOWSTONE;
        let coal_ore = block_or("minecraft:coal_ore", stone);
        let iron_ore = block_or("minecraft:iron_ore", stone);
        let gold_ore = block_or("minecraft:deepslate_gold_ore", deepslate);
        let diamond_ore = block_or("minecraft:deepslate_diamond_ore", deepslate);

        let bands = [
            terracotta, orange_tc, red_tc, terracotta, yellow_tc, white_tc, brown_tc,
        ];

        let mut heights = [0i32; 256];
        let mut biomes = [OverworldBiome::Plains; 256];

        for lz in 0..16 {
            let wz = pos.z * 16 + lz as i32;
            // Precompute all 16 column heights in 4-wide SIMD-friendly batches.
            for bx in (0..16).step_by(4) {
                let hs = self.surface_heights_x4(pos.x * 16 + bx as i32, wz);
                heights[lz * 16 + bx..lz * 16 + bx + 4].copy_from_slice(&hs);
            }
            for lx in 0..16 {
                let wx = pos.x * 16 + lx as i32;
                let top_y = heights[lz * 16 + lx];
                let biome = self.overworld_biome_at(wx, wz, top_y, 0.0);
                biomes[lz * 16 + lx] = biome;

                chunk.set_world_block(lx, -64, lz, bedrock);

                let is_beach = top_y <= SEA_LEVEL + 1 && !biome.is_snowy();
                let cave_biome = self.overworld_biome_at(wx, wz, top_y, 0.48);

                let cave_top = top_y - 5;
                let wx_s = wx as f64 * 0.07;
                let wz_s = wz as f64 * 0.07;
                let mut y = -63;
                while y <= top_y {
                    if y > -63 && y <= cave_top {
                        // Evaluate 4 vertical cave-noise samples at once when inside the band.
                        let ys = [
                            y as f64 * 0.09,
                            (y + 1) as f64 * 0.09,
                            (y + 2) as f64 * 0.09,
                            (y + 3) as f64 * 0.09,
                        ];
                        let cave_ns =
                            value_noise_3d_x4(self.seed ^ 0xCAFE_BABE, [wx_s; 4], ys, [wz_s; 4]);
                        let step = ((cave_top - y + 1).min(4)) as usize;
                        for (off, &cave_n) in cave_ns[..step].iter().enumerate() {
                            let cy = y + off as i32;
                            if cave_n > 0.56 {
                                if cy == cave_top && hash3(self.seed ^ 0x777, wx, cy, wz) > 0.92 {
                                    chunk.set_world_block(lx, cy, lz, glowstone);
                                }
                                continue;
                            }
                            let block = if cy < -52 {
                                let ore_roll = hash3(self.seed ^ 0x0E2E_D1A0, wx, cy, wz);
                                if cy <= -57 && ore_roll > 0.985 {
                                    diamond_ore
                                } else if ore_roll > 0.965 {
                                    gold_ore
                                } else if cave_biome == OverworldBiome::DeepDark && ore_roll > 0.72
                                {
                                    sculk
                                } else {
                                    deepslate
                                }
                            } else {
                                let ore_roll = hash3(self.seed ^ 0x0E2E_C0A1, wx, cy, wz);
                                if ore_roll > 0.968 {
                                    iron_ore
                                } else if ore_roll > 0.935 {
                                    coal_ore
                                } else if cave_biome == OverworldBiome::LushCaves && ore_roll > 0.85
                                {
                                    moss_block
                                } else if cave_biome == OverworldBiome::DripstoneCaves
                                    && ore_roll > 0.85
                                {
                                    dripstone
                                } else {
                                    stone
                                }
                            };
                            chunk.set_world_block(lx, cy, lz, block);
                        }
                        y += step as i32;
                        continue;
                    }

                    let block = if y == top_y {
                        if is_beach {
                            match biome {
                                OverworldBiome::StonyShore => stone,
                                OverworldBiome::Badlands
                                | OverworldBiome::ErodedBadlands
                                | OverworldBiome::WoodedBadlands => red_sand,
                                _ => sand,
                            }
                        } else {
                            match biome {
                                OverworldBiome::Desert => sand,
                                OverworldBiome::Badlands
                                | OverworldBiome::ErodedBadlands
                                | OverworldBiome::WoodedBadlands => red_sand,
                                OverworldBiome::MushroomFields => mycelium,
                                OverworldBiome::MangroveSwamp => mud,
                                OverworldBiome::WindsweptGravellyHills => gravel,
                                b if b.is_snowy() => snow_block,
                                OverworldBiome::StonyPeaks
                                | OverworldBiome::JaggedPeaks
                                | OverworldBiome::WindsweptHills
                                | OverworldBiome::StonyShore => {
                                    if hash3(self.seed ^ 0x44, wx, y, wz) > 0.4 {
                                        stone
                                    } else {
                                        cobble
                                    }
                                }
                                _ => grass,
                            }
                        }
                    } else if y >= top_y - 3 {
                        if is_beach {
                            sand
                        } else {
                            match biome {
                                OverworldBiome::Desert => sandstone,
                                OverworldBiome::Badlands
                                | OverworldBiome::ErodedBadlands
                                | OverworldBiome::WoodedBadlands => {
                                    bands[y.rem_euclid(bands.len() as i32) as usize]
                                }
                                OverworldBiome::StonyPeaks
                                | OverworldBiome::JaggedPeaks
                                | OverworldBiome::StonyShore => stone,
                                _ => dirt,
                            }
                        }
                    } else if y < -52 {
                        let ore_roll = hash3(self.seed ^ 0x0E2E_D1A0, wx, y, wz);
                        if y <= -57 && ore_roll > 0.985 {
                            diamond_ore
                        } else if ore_roll > 0.965 {
                            gold_ore
                        } else if cave_biome == OverworldBiome::DeepDark && ore_roll > 0.72 {
                            sculk
                        } else {
                            deepslate
                        }
                    } else {
                        let ore_roll = hash3(self.seed ^ 0x0E2E_C0A1, wx, y, wz);
                        if ore_roll > 0.968 {
                            iron_ore
                        } else if ore_roll > 0.935 {
                            coal_ore
                        } else if cave_biome == OverworldBiome::LushCaves && ore_roll > 0.85 {
                            moss_block
                        } else if cave_biome == OverworldBiome::DripstoneCaves && ore_roll > 0.85 {
                            dripstone
                        } else {
                            stone
                        }
                    };
                    chunk.set_world_block(lx, y, lz, block);
                    y += 1;
                }

                if top_y < SEA_LEVEL && !(pos.x == 0 && pos.z == 0) {
                    let dx = (wx - 8) as f64;
                    let dz = (wz - 8) as f64;
                    if dx * dx + dz * dz > 20.0 * 20.0 {
                        for wy in (top_y + 1)..=SEA_LEVEL {
                            let fluid = if wy == SEA_LEVEL && biome.is_snowy() {
                                ice
                            } else {
                                water
                            };
                            chunk.set_world_block(lx, wy, lz, fluid);
                        }
                    }
                }
            }
        }

        // Populate `4x4x4` biome cells per section (surface biome above, cave biome below y=-44)
        let spawn_chunk = pos.x == 0 && pos.z == 0;
        let center_surface = if spawn_chunk {
            OverworldBiome::Plains
        } else {
            biomes[7 * 16 + 7]
        };
        if spawn_chunk {
            for sec in &mut chunk.sections {
                sec.set_biome_id(OverworldBiome::Plains.protocol_id());
            }
        } else {
            for (sec_idx, sec) in chunk.sections.iter_mut().enumerate() {
                let sec_base_y = chunk.min_y + (sec_idx as i32) * 16;
                if sec_base_y >= -32 {
                    // Pure surface biome cells
                    sec.set_biome_id(center_surface.protocol_id());
                    for bz in 0..4usize {
                        for bx in 0..4usize {
                            let b_id = biomes[(bz * 4 + 1) * 16 + (bx * 4 + 1)].protocol_id();
                            for by in 0..4usize {
                                sec.set_biome_cell(bx, by, bz, b_id);
                            }
                        }
                    }
                } else {
                    sec.set_biome_id(center_surface.protocol_id());
                    for by in 0..4usize {
                        let wy = sec_base_y + (by as i32) * 4;
                        let depth = if wy <= -52 {
                            0.55
                        } else if wy <= -40 {
                            0.35
                        } else {
                            0.0
                        };
                        for bz in 0..4usize {
                            let wz = pos.z * 16 + (bz as i32) * 4 + 1;
                            for bx in 0..4usize {
                                let wx = pos.x * 16 + (bx as i32) * 4 + 1;
                                let cell_b = if depth > 0.0 {
                                    self.overworld_biome_at(wx, wz, heights[7 * 16 + 7], depth)
                                } else {
                                    biomes[(bz * 4 + 1) * 16 + (bx * 4 + 1)]
                                };
                                sec.set_biome_cell(bx, by, bz, cell_b.protocol_id());
                            }
                        }
                    }
                }
            }
        }

        // Stamp deterministic underground structures (Stronghold, Dungeon, Mineshaft, Amethyst Geode)
        if let Some(ug) = underground_structure_in_chunk(self.seed, pos) {
            match ug {
                StructureKind::Stronghold => {
                    let (_, py, _) = stronghold_portal_pos(self.seed);
                    place_stronghold_portal_room(&mut chunk, py - 2, self.seed);
                }
                StructureKind::Dungeon => {
                    place_monster_dungeon(&mut chunk, -52, self.seed);
                }
                StructureKind::Mineshaft => {
                    place_abandoned_mineshaft(&mut chunk, -48, self.seed);
                }
                StructureKind::AmethystGeode => {
                    place_amethyst_geode(&mut chunk, -50, self.seed);
                }
                StructureKind::AncientCity => {
                    place_ancient_city(&mut chunk, -54);
                }
                StructureKind::TrialChambers => {
                    place_trial_chambers(&mut chunk, -32, self.seed);
                }
                _ => {}
            }
        }

        // Preserve the iconic spawn plaza in chunk (0, 0)
        if spawn_chunk {
            for lz in 4..=11 {
                for lx in 4..=11 {
                    let border = lx == 4 || lx == 11 || lz == 4 || lz == 11;
                    chunk.set_world_block(lx, -59, lz, if border { cobble } else { planks });
                }
            }
            for &(px, pz) in &[(4, 4), (4, 11), (11, 4), (11, 11)] {
                for y in -58..=-55 {
                    chunk.set_world_block(px, y, pz, oak_log);
                }
                chunk.set_world_block(px, -54, pz, glowstone);
            }
        } else {
            let center_y = heights[7 * 16 + 7];
            if let Some(surf) =
                surface_structure_in_chunk(self.seed, pos, center_surface, center_y, SEA_LEVEL)
            {
                match surf {
                    StructureKind::DesertTemple => place_desert_pyramid(&mut chunk, center_y),
                    StructureKind::DesertWell => place_desert_well(&mut chunk, center_y),
                    StructureKind::JungleTemple => {
                        place_jungle_temple(&mut chunk, center_y, self.seed)
                    }
                    StructureKind::Igloo => place_igloo(&mut chunk, center_y, self.seed),
                    StructureKind::WitchHut => place_witch_hut(&mut chunk, center_y),
                    StructureKind::WatchtowerRuin => place_watchtower_ruin(&mut chunk, center_y),
                    StructureKind::RuinedPortal => {
                        place_ruined_portal(&mut chunk, center_y, self.seed)
                    }
                    StructureKind::Village => {
                        place_village(&mut chunk, center_y, center_surface, self.seed)
                    }
                    StructureKind::PillagerOutpost => place_pillager_outpost(&mut chunk, center_y),
                    StructureKind::Shipwreck => place_shipwreck(&mut chunk, center_y, self.seed),
                    StructureKind::OceanMonument => place_ocean_monument(&mut chunk, center_y),
                    StructureKind::OceanRuin => place_ocean_ruin(&mut chunk, center_y),
                    StructureKind::BuriedTreasure => place_buried_treasure(&mut chunk, center_y),
                    StructureKind::WoodlandMansion => place_woodland_mansion(&mut chunk, center_y),
                    _ => {}
                }
                return chunk;
            }

            // Biome-specific vegetation & natural features
            for lz in 3..13 {
                for lx in 3..13 {
                    let wx = pos.x * 16 + lx as i32;
                    let wz = pos.z * 16 + lz as i32;
                    let top_y = heights[lz * 16 + lx];
                    let biome = biomes[lz * 16 + lx];
                    if top_y <= SEA_LEVEL + 2 {
                        continue;
                    }
                    let roll = hash3(self.seed ^ 0x1234_5678, wx, top_y, wz);
                    match biome {
                        OverworldBiome::Desert
                        | OverworldBiome::Badlands
                        | OverworldBiome::ErodedBadlands => {
                            if roll > 0.978 {
                                let ch = 2 + ((wx.abs() + wz.abs()) % 2);
                                for cy in 1..=ch {
                                    chunk.set_world_block(lx, top_y + cy, lz, cactus);
                                }
                            }
                        }
                        OverworldBiome::IceSpikes => {
                            if roll > 0.962 {
                                let sh = 6 + ((wx.abs() + wz.abs()) % 6);
                                for sy in 1..=sh {
                                    chunk.set_world_block(lx, top_y + sy, lz, packed_ice);
                                }
                            }
                        }
                        OverworldBiome::SnowyTaiga
                        | OverworldBiome::Taiga
                        | OverworldBiome::OldGrowthPineTaiga
                        | OverworldBiome::OldGrowthSpruceTaiga
                        | OverworldBiome::Grove => {
                            if roll > 0.948 {
                                let trunk_h = 5 + ((wx.abs() + wz.abs()) % 3);
                                Self::place_tree(
                                    &mut chunk,
                                    lx,
                                    lz,
                                    top_y,
                                    spruce_log,
                                    spruce_leaves,
                                    trunk_h,
                                    true,
                                );
                            }
                        }
                        OverworldBiome::CherryGrove => {
                            if roll > 0.952 {
                                Self::place_tree(
                                    &mut chunk,
                                    lx,
                                    lz,
                                    top_y,
                                    cherry_log,
                                    cherry_leaves,
                                    5,
                                    false,
                                );
                            }
                        }
                        OverworldBiome::PaleGarden => {
                            if roll > 0.940 {
                                Self::place_tree(
                                    &mut chunk,
                                    lx,
                                    lz,
                                    top_y,
                                    pale_oak_log,
                                    pale_oak_leaves,
                                    5,
                                    false,
                                );
                            }
                        }
                        OverworldBiome::DarkForest => {
                            if roll > 0.935 {
                                Self::place_tree(
                                    &mut chunk,
                                    lx,
                                    lz,
                                    top_y,
                                    dark_oak_log,
                                    dark_oak_leaves,
                                    5,
                                    false,
                                );
                            }
                        }
                        OverworldBiome::BirchForest | OverworldBiome::OldGrowthBirchForest => {
                            if roll > 0.940 {
                                let h = if biome == OverworldBiome::OldGrowthBirchForest {
                                    6
                                } else {
                                    5
                                };
                                Self::place_tree(
                                    &mut chunk,
                                    lx,
                                    lz,
                                    top_y,
                                    birch_log,
                                    birch_leaves,
                                    h,
                                    false,
                                );
                            }
                        }
                        OverworldBiome::DappledForest => {
                            if roll > 0.940 {
                                let (lg, lv) = if (wx + wz).rem_euclid(2) == 0 {
                                    (birch_log, birch_leaves)
                                } else {
                                    (oak_log, oak_leaves)
                                };
                                Self::place_tree(&mut chunk, lx, lz, top_y, lg, lv, 5, false);
                            }
                        }
                        OverworldBiome::BambooJungle => {
                            if roll > 0.92 {
                                let bh = 4 + ((wx.abs() + wz.abs()) % 5);
                                for by in 1..=bh {
                                    chunk.set_world_block(lx, top_y + by, lz, bamboo);
                                }
                            } else if roll > 0.90 {
                                Self::place_tree(
                                    &mut chunk,
                                    lx,
                                    lz,
                                    top_y,
                                    jungle_log,
                                    jungle_leaves,
                                    6,
                                    false,
                                );
                            }
                        }
                        OverworldBiome::Jungle | OverworldBiome::SparseJungle => {
                            let thr = if biome == OverworldBiome::Jungle {
                                0.935
                            } else {
                                0.962
                            };
                            if roll > thr {
                                Self::place_tree(
                                    &mut chunk,
                                    lx,
                                    lz,
                                    top_y,
                                    jungle_log,
                                    jungle_leaves,
                                    6,
                                    false,
                                );
                            }
                        }
                        OverworldBiome::Savanna
                        | OverworldBiome::SavannaPlateau
                        | OverworldBiome::WindsweptSavanna => {
                            if roll > 0.972 {
                                Self::place_tree(
                                    &mut chunk,
                                    lx,
                                    lz,
                                    top_y,
                                    acacia_log,
                                    acacia_leaves,
                                    5,
                                    false,
                                );
                            }
                        }
                        OverworldBiome::MangroveSwamp => {
                            if roll > 0.952 {
                                Self::place_tree(
                                    &mut chunk,
                                    lx,
                                    lz,
                                    top_y,
                                    mangrove_log,
                                    mangrove_leaves,
                                    5,
                                    false,
                                );
                            }
                        }
                        OverworldBiome::Forest
                        | OverworldBiome::FlowerForest
                        | OverworldBiome::WindsweptForest
                        | OverworldBiome::WoodedBadlands
                        | OverworldBiome::Swamp
                        | OverworldBiome::Plains
                        | OverworldBiome::SunflowerPlains
                        | OverworldBiome::Meadow => {
                            let threshold = if matches!(
                                biome,
                                OverworldBiome::Forest
                                    | OverworldBiome::FlowerForest
                                    | OverworldBiome::WindsweptForest
                            ) {
                                0.935
                            } else {
                                0.972
                            };
                            if roll > threshold {
                                let is_birch = biome == OverworldBiome::Forest
                                    && hash3(self.seed ^ 0xB12C, wx, 0, wz) > 0.25;
                                let (t_log, t_leaves) = if is_birch {
                                    (birch_log, birch_leaves)
                                } else {
                                    (oak_log, oak_leaves)
                                };
                                let trunk_h = 4 + ((wx.abs() + wz.abs()) % 2);
                                Self::place_tree(
                                    &mut chunk, lx, lz, top_y, t_log, t_leaves, trunk_h, false,
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        chunk
    }

    /// Generates procedural terrain, computes 24-section BFS Sky & Block lighting, and serializes
    /// MC `26.3` `LevelChunkWithLight` packets concurrently across all CPU cores via `rayon` using
    /// thread-local zero-alloc encoding scratch buffers.
    pub fn generate_and_encode_batch_parallel(
        &self,
        coords: &[ChunkPos],
    ) -> Vec<(ChunkPos, WorldChunk, Vec<u8>)> {
        coords
            .par_iter()
            .map(|&pos| {
                let chunk = self.generate_chunk(pos);
                let encoded = with_chunk_encode_buffers(|bufs| {
                    chunk.encode_level_chunk_with_light_into(
                        false,
                        &mut bufs.section_buf,
                        &mut bufs.packet_buf,
                    );
                    bufs.packet_buf.clone()
                });
                (pos, chunk, encoded)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_core_batch_generation_matches_deterministic_seed() {
        let terrain_gen = TerrainGenerator::new(0x501A_2A26);
        let coords = [
            ChunkPos { x: -1, z: -1 },
            ChunkPos { x: 0, z: 0 },
            ChunkPos { x: 4, z: 4 },
            ChunkPos { x: -5, z: 6 },
        ];
        let batch = terrain_gen.generate_and_encode_batch_parallel(&coords);
        assert_eq!(batch.len(), coords.len());
        for (pos, _chunk, encoded) in batch {
            let expected = terrain_gen
                .generate_chunk(pos)
                .encode_level_chunk_with_light(false);
            assert_eq!(encoded, expected);
        }
    }

    #[test]
    fn procedural_terrain_generates_multiple_biomes_and_keeps_spawn_plaza() {
        let terrain_gen = TerrainGenerator::new(0x501A_2A26);
        assert_eq!(terrain_gen.surface_height(8, 8), -60);

        let mut seen = std::collections::HashSet::new();
        for z in (-1200..1200).step_by(32) {
            for x in (-1200..1200).step_by(32) {
                let h = terrain_gen.surface_height(x, z);
                seen.insert(terrain_gen.overworld_biome_at(x, z, h, 0.0));
            }
        }
        assert!(
            seen.len() >= 10,
            "expected rich multi-biome distribution across world, got {}",
            seen.len()
        );

        let spawn_chunk = terrain_gen.generate_chunk(ChunkPos { x: 0, z: 0 });
        assert_eq!(
            spawn_chunk.get_world_block(7, -59, 7),
            generated_blocks::default_state::OAK_PLANKS
        );
    }

    #[test]
    fn all_core_phase_29_structures_place_signature_blocks() {
        let seed = 0x501A_2A26;
        let mut c = WorldChunk::new_empty(ChunkPos { x: 10, z: 10 });
        place_monster_dungeon(&mut c, -52, seed);
        assert_eq!(
            c.get_world_block(7, -51, 7),
            block_or(
                "minecraft:spawner",
                generated_blocks::default_state::GLOWSTONE
            )
        );
        assert_eq!(
            c.get_world_block(5, -51, 9),
            block_or(
                "minecraft:chest",
                generated_blocks::default_state::OAK_PLANKS
            )
        );

        let mut m = WorldChunk::new_empty(ChunkPos { x: 11, z: 10 });
        place_abandoned_mineshaft(&mut m, -48, seed);
        assert_eq!(
            m.get_world_block(7, -47, 5),
            block_or("minecraft:rail", generated_blocks::default_state::AIR)
        );

        let mut g = WorldChunk::new_empty(ChunkPos { x: 12, z: 10 });
        place_amethyst_geode(&mut g, -50, seed);
        assert_eq!(
            g.get_world_block(7, -54, 7),
            block_or(
                "minecraft:smooth_basalt",
                generated_blocks::default_state::DEEPSLATE
            )
        );

        let mut dp = WorldChunk::new_empty(ChunkPos { x: 13, z: 10 });
        place_desert_pyramid(&mut dp, -50);
        assert_eq!(
            dp.get_world_block(7, -50, 7),
            block_or(
                "minecraft:blue_terracotta",
                generated_blocks::default_state::SAND
            )
        );
        assert_eq!(
            dp.get_world_block(7, -54, 7),
            block_or("minecraft:tnt", generated_blocks::default_state::SAND)
        );

        let mut jt = WorldChunk::new_empty(ChunkPos { x: 14, z: 10 });
        place_jungle_temple(&mut jt, -50, seed);
        assert_eq!(
            jt.get_world_block(7, -48, 10),
            block_or(
                "minecraft:dispenser",
                generated_blocks::default_state::COBBLESTONE
            )
        );

        let mut ig = WorldChunk::new_empty(ChunkPos { x: 15, z: 10 });
        place_igloo(&mut ig, -50, seed);
        assert_eq!(
            ig.get_world_block(6, -49, 8),
            block_or(
                "minecraft:crafting_table",
                generated_blocks::default_state::OAK_PLANKS
            )
        );

        let mut wh = WorldChunk::new_empty(ChunkPos { x: 16, z: 10 });
        place_witch_hut(&mut wh, -50);
        assert_eq!(
            wh.get_world_block(6, -47, 9),
            block_or(
                "minecraft:cauldron",
                generated_blocks::default_state::COBBLESTONE
            )
        );

        let mut rp = WorldChunk::new_empty(ChunkPos { x: 17, z: 10 });
        place_ruined_portal(&mut rp, -50, seed);
        assert_eq!(
            rp.get_world_block(7, -45, 7),
            block_or(
                "minecraft:gold_block",
                generated_blocks::default_state::GLOWSTONE
            )
        );
    }

    #[test]
    fn simd_surface_heights_x4_matches_scalar() {
        let terrain_gen = TerrainGenerator::new(0x501A_2A26_3000_0777);
        for wz in [-64, -12, 0, 8, 25, 130] {
            for wx0 in [-48, -4, 0, 12, 64] {
                let batch = terrain_gen.surface_heights_x4(wx0, wz);
                for (i, &h) in batch.iter().enumerate() {
                    assert_eq!(h, terrain_gen.surface_height(wx0 + i as i32, wz));
                }
            }
        }
    }
}
