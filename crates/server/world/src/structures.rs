//! Procedural Overworld surface & underground structures:
//! Stronghold End Portal rooms, Watchtower ruins, Desert wells, Monster Dungeons,
//! Abandoned Mineshafts, Amethyst Geodes, Desert & Jungle Temples, Igloos, Witch Huts,
//! and Ruined Portals.

use crate::biomes::OverworldBiome;
use crate::{ChunkPos, WorldChunk, generated_blocks};

/// Core procedural Overworld structure types generated deterministically per chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StructureKind {
    Stronghold,
    Dungeon,
    Mineshaft,
    AmethystGeode,
    DesertTemple,
    JungleTemple,
    Igloo,
    WitchHut,
    RuinedPortal,
    Village,
    PillagerOutpost,
    Shipwreck,
    OceanMonument,
    OceanRuin,
    BuriedTreasure,
    WoodlandMansion,
    AncientCity,
    TrialChambers,
    DesertWell,
    WatchtowerRuin,
}

impl StructureKind {
    pub const fn registry_name(self) -> &'static str {
        match self {
            Self::Stronghold => "minecraft:stronghold",
            Self::Dungeon => "minecraft:monster_room",
            Self::Mineshaft => "minecraft:mineshaft",
            Self::AmethystGeode => "minecraft:amethyst_geode",
            Self::DesertTemple => "minecraft:desert_pyramid",
            Self::JungleTemple => "minecraft:jungle_pyramid",
            Self::Igloo => "minecraft:igloo",
            Self::WitchHut => "minecraft:swamp_hut",
            Self::RuinedPortal => "minecraft:ruined_portal",
            Self::Village => "minecraft:village",
            Self::PillagerOutpost => "minecraft:pillager_outpost",
            Self::Shipwreck => "minecraft:shipwreck",
            Self::OceanMonument => "minecraft:monument",
            Self::OceanRuin => "minecraft:ocean_ruin",
            Self::BuriedTreasure => "minecraft:buried_treasure",
            Self::WoodlandMansion => "minecraft:mansion",
            Self::AncientCity => "minecraft:ancient_city",
            Self::TrialChambers => "minecraft:trial_chambers",
            Self::DesertWell => "minecraft:desert_well",
            Self::WatchtowerRuin => "minecraft:watchtower_ruin",
        }
    }
}

#[inline]
fn struct_hash(seed: u64, cx: i32, cz: i32, salt: u64) -> u64 {
    let mut h = seed
        ^ salt
        ^ (cx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (cz as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

#[inline]
fn block_or(name: &str, fallback: u32) -> u32 {
    generated_blocks::default_state_by_name(name).unwrap_or(fallback)
}

/// Deterministically selects which underground structure (if any) spawns inside `pos`.
pub fn underground_structure_in_chunk(seed: u64, pos: ChunkPos) -> Option<StructureKind> {
    if pos == stronghold_chunk_pos(seed) {
        return Some(StructureKind::Stronghold);
    }
    if pos.x.abs() <= 1 && pos.z.abs() <= 1 {
        return None;
    }
    let roll = struct_hash(seed, pos.x, pos.z, 0xD09E_0001) % 100;
    if roll < 4 {
        Some(StructureKind::Dungeon)
    } else if roll < 7 {
        Some(StructureKind::Mineshaft)
    } else if roll < 11 {
        Some(StructureKind::AmethystGeode)
    } else if roll == 12 {
        Some(StructureKind::AncientCity)
    } else if roll == 13 || roll == 14 {
        Some(StructureKind::TrialChambers)
    } else {
        None
    }
}

/// Deterministically selects which surface structure (if any) spawns inside `pos` for `center_biome`.
pub fn surface_structure_in_chunk(
    seed: u64,
    pos: ChunkPos,
    center_biome: OverworldBiome,
    center_y: i32,
    sea_level: i32,
) -> Option<StructureKind> {
    if pos.x.abs() <= 2 && pos.z.abs() <= 2 {
        return None;
    }
    let roll = struct_hash(seed, pos.x, pos.z, 0x5720_C700) % 1000;
    if center_biome.is_ocean() {
        if roll < 14 {
            return Some(StructureKind::OceanMonument);
        } else if (14..32).contains(&roll) {
            return Some(StructureKind::Shipwreck);
        } else if (32..56).contains(&roll) {
            return Some(StructureKind::OceanRuin);
        }
        return None;
    }
    if matches!(
        center_biome,
        OverworldBiome::Beach | OverworldBiome::SnowyBeach
    ) && roll < 22
    {
        return Some(StructureKind::BuriedTreasure);
    }
    if center_y <= sea_level + 1 {
        return None;
    }
    match center_biome {
        OverworldBiome::Desert => {
            if roll < 22 {
                return Some(StructureKind::DesertTemple);
            } else if roll < 42 {
                return Some(StructureKind::DesertWell);
            } else if (42..56).contains(&roll) {
                return Some(StructureKind::Village);
            }
        }
        OverworldBiome::Jungle | OverworldBiome::BambooJungle | OverworldBiome::SparseJungle => {
            if roll < 28 {
                return Some(StructureKind::JungleTemple);
            }
        }
        OverworldBiome::SnowyPlains | OverworldBiome::SnowyTaiga | OverworldBiome::IceSpikes => {
            if roll < 32 {
                return Some(StructureKind::Igloo);
            } else if (32..46).contains(&roll) {
                return Some(StructureKind::Village);
            }
        }
        OverworldBiome::Swamp | OverworldBiome::MangroveSwamp => {
            if roll < 38 {
                return Some(StructureKind::WitchHut);
            }
        }
        OverworldBiome::Plains | OverworldBiome::SunflowerPlains => {
            if roll < 18 {
                return Some(StructureKind::WatchtowerRuin);
            } else if (18..36).contains(&roll) {
                return Some(StructureKind::Village);
            } else if (36..48).contains(&roll) {
                return Some(StructureKind::PillagerOutpost);
            }
        }
        OverworldBiome::Savanna | OverworldBiome::Taiga => {
            if roll < 18 {
                return Some(StructureKind::Village);
            } else if (18..28).contains(&roll) {
                return Some(StructureKind::PillagerOutpost);
            }
        }
        OverworldBiome::DarkForest | OverworldBiome::PaleGarden if roll < 16 => {
            return Some(StructureKind::WoodlandMansion);
        }
        _ => {}
    }
    // Ruined portals can appear across most land biomes
    if !center_biome.is_ocean() && (960..985).contains(&roll) {
        return Some(StructureKind::RuinedPortal);
    }
    None
}

/// Stronghold chunk coordinates (`~128` blocks from spawn at a seed-derived angle).
pub fn stronghold_chunk_pos(seed: u64) -> ChunkPos {
    let mut h = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5720_9640;
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let angle = ((h & 0xFFFF) as f64) / 65536.0 * std::f64::consts::TAU;
    let dist_chunks = 7.0 + ((h >> 16) % 4) as f64; // 7..=10 chunks (112..160 blocks)
    ChunkPos {
        x: (dist_chunks * angle.cos()).round() as i32,
        z: (dist_chunks * angle.sin()).round() as i32,
    }
}

/// World block `(x, y, z)` center of the Stronghold's End Portal room.
pub fn stronghold_portal_pos(seed: u64) -> (i32, i32, i32) {
    let cp = stronghold_chunk_pos(seed);
    (cp.x * 16 + 7, -42, cp.z * 16 + 7)
}

/// Stamps a self-contained Stronghold End Portal room inside a single chunk around `(7, base_y, 7)`
/// with stone bricks, lava basin, iron bars, torches, and a 12-frame `end_portal_frame` ring.
pub fn place_stronghold_portal_room(chunk: &mut WorldChunk, base_y: i32, seed: u64) {
    let stone_bricks = block_or(
        "minecraft:stone_bricks",
        generated_blocks::default_state::STONE,
    );
    let mossy = block_or("minecraft:mossy_stone_bricks", stone_bricks);
    let cracked = block_or("minecraft:cracked_stone_bricks", stone_bricks);
    let lava = block_or("minecraft:lava", generated_blocks::default_state::WATER);
    let iron_bars = block_or("minecraft:iron_bars", stone_bricks);
    let frame_base = block_or("minecraft:end_portal_frame", stone_bricks);
    let torch = block_or(
        "minecraft:torch",
        generated_blocks::default_state::GLOWSTONE,
    );
    let air = generated_blocks::default_state::AIR;

    let brick = |lx: usize, y: i32, lz: usize| {
        let h = seed
            ^ (lx as u64).wrapping_mul(31)
            ^ (y as i64 as u64).wrapping_mul(17)
            ^ (lz as u64).wrapping_mul(13);
        match h % 9 {
            0 => mossy,
            1 => cracked,
            _ => stone_bricks,
        }
    };

    for lz in 2..=12usize {
        for lx in 2..=12usize {
            let wall = lx == 2 || lx == 12 || lz == 2 || lz == 12;
            chunk.set_world_block(lx, base_y, lz, brick(lx, base_y, lz));
            chunk.set_world_block(lx, base_y + 6, lz, brick(lx, base_y + 6, lz));
            for dy in 1..=5 {
                if wall {
                    let window = (lx == 7 || lz == 7) && (dy == 3 || dy == 4);
                    chunk.set_world_block(
                        lx,
                        base_y + dy,
                        lz,
                        if window {
                            iron_bars
                        } else {
                            brick(lx, base_y + dy, lz)
                        },
                    );
                } else {
                    chunk.set_world_block(lx, base_y + dy, lz, air);
                }
            }
        }
    }

    for lz in 5..=9usize {
        for lx in 5..=9usize {
            let inside = (6..=8).contains(&lx) && (6..=8).contains(&lz);
            chunk.set_world_block(lx, base_y + 1, lz, if inside { lava } else { stone_bricks });
        }
    }

    let make_frame = |facing: &str, idx: u64| {
        let with_dir = generated_blocks::with_state_property(frame_base, "facing", facing)
            .unwrap_or(frame_base);
        let has_eye = idx > 0 && seed.wrapping_add(idx * 73).is_multiple_of(7);
        crate::portal::with_end_portal_frame_eye(with_dir, has_eye)
    };
    for (i, s) in [6usize, 7, 8].into_iter().enumerate() {
        chunk.set_world_block(s, base_y + 2, 5, make_frame("south", i as u64));
        chunk.set_world_block(s, base_y + 2, 9, make_frame("north", 3 + i as u64));
        chunk.set_world_block(5, base_y + 2, s, make_frame("east", 6 + i as u64));
        chunk.set_world_block(9, base_y + 2, s, make_frame("west", 9 + i as u64));
    }

    for &(tx, tz) in &[(3usize, 3usize), (11, 3), (3, 11), (11, 11)] {
        chunk.set_world_block(tx, base_y + 1, tz, torch);
    }
}

/// Stamps a Monster Dungeon (`7x5x7`) with mossy/cobble walls, central spawner, and 2 loot chests.
pub fn place_monster_dungeon(chunk: &mut WorldChunk, base_y: i32, seed: u64) {
    let cobble = generated_blocks::default_state::COBBLESTONE;
    let mossy = block_or("minecraft:mossy_cobblestone", cobble);
    let spawner = block_or(
        "minecraft:spawner",
        generated_blocks::default_state::GLOWSTONE,
    );
    let chest = block_or(
        "minecraft:chest",
        generated_blocks::default_state::OAK_PLANKS,
    );
    let air = generated_blocks::default_state::AIR;

    for lz in 4..=10usize {
        for lx in 4..=10usize {
            let floor_blk =
                if struct_hash(seed, lx as i32, lz as i32, base_y as u64).is_multiple_of(3) {
                    mossy
                } else {
                    cobble
                };
            chunk.set_world_block(lx, base_y, lz, floor_blk);
            chunk.set_world_block(lx, base_y + 4, lz, cobble);
            let wall = lx == 4 || lx == 10 || lz == 4 || lz == 10;
            for dy in 1..=3 {
                let doorway = lx == 7 && lz == 4 && dy <= 2;
                let blk = if doorway {
                    air
                } else if wall {
                    if (lx + lz + dy as usize).is_multiple_of(4) {
                        mossy
                    } else {
                        cobble
                    }
                } else {
                    air
                };
                chunk.set_world_block(lx, base_y + dy, lz, blk);
            }
        }
    }
    chunk.set_world_block(7, base_y + 1, 7, spawner);
    chunk.set_world_block(5, base_y + 1, 9, chest);
    chunk.set_world_block(9, base_y + 1, 5, chest);
}

/// Stamps an Abandoned Mineshaft cross-tunnel with oak support frames, rails, cobwebs, and a chest.
pub fn place_abandoned_mineshaft(chunk: &mut WorldChunk, base_y: i32, seed: u64) {
    let planks = generated_blocks::default_state::OAK_PLANKS;
    let fence = block_or(
        "minecraft:oak_fence",
        generated_blocks::default_state::OAK_LOG,
    );
    let rail = block_or("minecraft:rail", generated_blocks::default_state::AIR);
    let cobweb = block_or("minecraft:cobweb", generated_blocks::default_state::AIR);
    let torch = block_or(
        "minecraft:torch",
        generated_blocks::default_state::GLOWSTONE,
    );
    let chest = block_or("minecraft:chest", planks);
    let air = generated_blocks::default_state::AIR;

    // North-South main gallery (x = 6..=8, z = 1..=14)
    for lz in 1..=14usize {
        for lx in 6..=8usize {
            chunk.set_world_block(lx, base_y, lz, planks);
            for dy in 1..=3 {
                chunk.set_world_block(lx, base_y + dy, lz, air);
            }
        }
        chunk.set_world_block(7, base_y + 1, lz, rail);
        if lz == 3 || lz == 8 || lz == 12 {
            chunk.set_world_block(6, base_y + 1, lz, fence);
            chunk.set_world_block(6, base_y + 2, lz, fence);
            chunk.set_world_block(8, base_y + 1, lz, fence);
            chunk.set_world_block(8, base_y + 2, lz, fence);
            for lx in 6..=8usize {
                chunk.set_world_block(lx, base_y + 3, lz, planks);
            }
            chunk.set_world_block(7, base_y + 2, lz, torch);
        }
    }

    // East-West branch tunnel (x = 1..=14, z = 6..=8)
    for lx in 1..=14usize {
        for lz in 6..=8usize {
            chunk.set_world_block(lx, base_y, lz, planks);
            for dy in 1..=3 {
                chunk.set_world_block(lx, base_y + dy, lz, air);
            }
        }
        chunk.set_world_block(lx, base_y + 1, 7, rail);
    }

    if struct_hash(seed, chunk.pos.x, chunk.pos.z, 0xA1B2).is_multiple_of(2) {
        chunk.set_world_block(2, base_y + 1, 6, chest);
    }
    chunk.set_world_block(12, base_y + 2, 6, cobweb);
    chunk.set_world_block(6, base_y + 2, 13, cobweb);
}

/// Stamps a hollow layered Amethyst Geode (`smooth_basalt` -> `calcite` -> `amethyst_block` + buds).
pub fn place_amethyst_geode(chunk: &mut WorldChunk, center_y: i32, seed: u64) {
    let smooth_basalt = block_or(
        "minecraft:smooth_basalt",
        generated_blocks::default_state::DEEPSLATE,
    );
    let calcite = block_or("minecraft:calcite", generated_blocks::default_state::STONE);
    let amethyst_block = block_or(
        "minecraft:amethyst_block",
        generated_blocks::default_state::GLOWSTONE,
    );
    let budding = block_or("minecraft:budding_amethyst", amethyst_block);
    let cluster = block_or("minecraft:amethyst_cluster", amethyst_block);
    let air = generated_blocks::default_state::AIR;

    for dy in -4..=4i32 {
        for dz in -4..=4i32 {
            for dx in -4..=4i32 {
                let d2 = dx * dx + dy * dy + dz * dz;
                let lx = (7 + dx) as usize;
                let lz = (7 + dz) as usize;
                let wy = center_y + dy;
                // Keep a small breach on one side for discovery
                if dx >= 2 && dz.abs() <= 1 && dy.abs() <= 1 {
                    chunk.set_world_block(lx, wy, lz, air);
                    continue;
                }
                if d2 <= 4 {
                    // Hollow interior with occasional protruding clusters
                    if d2 == 4 && struct_hash(seed, dx, dy, dz as u64).is_multiple_of(5) {
                        chunk.set_world_block(lx, wy, lz, cluster);
                    } else {
                        chunk.set_world_block(lx, wy, lz, air);
                    }
                } else if d2 <= 8 {
                    let blk = if struct_hash(seed, dx, dy, (dz + 9) as u64).is_multiple_of(7) {
                        budding
                    } else {
                        amethyst_block
                    };
                    chunk.set_world_block(lx, wy, lz, blk);
                } else if d2 <= 12 {
                    chunk.set_world_block(lx, wy, lz, calcite);
                } else if d2 <= 17 {
                    chunk.set_world_block(lx, wy, lz, smooth_basalt);
                }
            }
        }
    }
}

/// Stamps a Desert Pyramid (`11x11`) with twin front towers, sandstone bands, and hidden treasure shaft.
pub fn place_desert_pyramid(chunk: &mut WorldChunk, base_y: i32) {
    let sandstone = block_or("minecraft:sandstone", generated_blocks::default_state::SAND);
    let cut = block_or("minecraft:cut_sandstone", sandstone);
    let orange_tc = block_or("minecraft:orange_terracotta", sandstone);
    let blue_tc = block_or("minecraft:blue_terracotta", sandstone);
    let tnt = block_or("minecraft:tnt", orange_tc);
    let chest = block_or(
        "minecraft:chest",
        generated_blocks::default_state::OAK_PLANKS,
    );
    let plate = block_or(
        "minecraft:stone_pressure_plate",
        generated_blocks::default_state::AIR,
    );
    let air = generated_blocks::default_state::AIR;

    // Foundation slab + stepped pyramid (centered at 7,7)
    for step in 0..=4usize {
        let lo = 2 + step;
        let hi = 12 - step;
        let wy = base_y + step as i32;
        for lz in lo..=hi {
            for lx in lo..=hi {
                let edge = lx == lo || lx == hi || lz == lo || lz == hi;
                let blk = if step == 0 || edge {
                    if step == 2 && (lx + lz).is_multiple_of(2) {
                        orange_tc
                    } else if step >= 3 {
                        cut
                    } else {
                        sandstone
                    }
                } else {
                    air
                };
                chunk.set_world_block(lx, wy, lz, blk);
            }
        }
    }
    // Capstone & doorway
    chunk.set_world_block(7, base_y + 5, 7, orange_tc);
    chunk.set_world_block(7, base_y + 1, 2, air);
    chunk.set_world_block(7, base_y + 2, 2, air);

    // Front twin corner towers
    for &(tx, tz) in &[(2usize, 2usize), (11usize, 2usize)] {
        for dy in 1..=5 {
            for dz in 0..=1 {
                for dx in 0..=1 {
                    let stripe = dy == 3 && (dx + dz == 0);
                    chunk.set_world_block(
                        tx + dx,
                        base_y + dy,
                        tz + dz,
                        if stripe { orange_tc } else { cut },
                    );
                }
            }
        }
    }

    // Center floor emblem & hidden treasure chamber beneath
    chunk.set_world_block(7, base_y, 7, blue_tc);
    for dy in -4..=-1i32 {
        for lz in 6..=8usize {
            for lx in 6..=8usize {
                let wall = lx == 6 || lx == 8 || lz == 6 || lz == 8;
                let blk = if dy == -4 {
                    sandstone
                } else if wall && dy > -3 {
                    cut
                } else {
                    air
                };
                chunk.set_world_block(lx, base_y + dy, lz, blk);
            }
        }
    }
    chunk.set_world_block(7, base_y - 3, 7, plate);
    chunk.set_world_block(7, base_y - 4, 7, tnt);
    chunk.set_world_block(6, base_y - 3, 7, chest);
    chunk.set_world_block(8, base_y - 3, 7, chest);
    chunk.set_world_block(7, base_y - 3, 8, chest);
}

/// Stamps a Jungle Temple (`9x9`) built from mossy & standard cobblestone with chests and dispenser.
pub fn place_jungle_temple(chunk: &mut WorldChunk, base_y: i32, seed: u64) {
    let cobble = generated_blocks::default_state::COBBLESTONE;
    let mossy = block_or("minecraft:mossy_cobblestone", cobble);
    let chiseled = block_or("minecraft:chiseled_stone_bricks", cobble);
    let chest = block_or(
        "minecraft:chest",
        generated_blocks::default_state::OAK_PLANKS,
    );
    let dispenser = block_or("minecraft:dispenser", cobble);
    let lever = block_or("minecraft:lever", generated_blocks::default_state::AIR);
    let air = generated_blocks::default_state::AIR;

    let pick = |lx: usize, y: i32, lz: usize| {
        if struct_hash(seed, lx as i32, lz as i32, y as u64).is_multiple_of(2) {
            mossy
        } else {
            cobble
        }
    };

    for lz in 3..=11usize {
        for lx in 3..=11usize {
            chunk.set_world_block(lx, base_y, lz, pick(lx, base_y, lz));
            let wall = lx == 3 || lx == 11 || lz == 3 || lz == 11;
            for dy in 1..=4 {
                let doorway = lx == 7 && lz == 3 && dy <= 2;
                let window = (lx == 3 || lx == 11) && lz == 7 && dy == 3;
                let blk = if doorway || window {
                    air
                } else if wall {
                    pick(lx, base_y + dy, lz)
                } else {
                    air
                };
                chunk.set_world_block(lx, base_y + dy, lz, blk);
            }
            chunk.set_world_block(lx, base_y + 5, lz, pick(lx, base_y + 5, lz));
        }
    }
    // Upper stepped roof shrine
    for lz in 5..=9usize {
        for lx in 5..=9usize {
            let wall = lx == 5 || lx == 9 || lz == 5 || lz == 9;
            chunk.set_world_block(lx, base_y + 6, lz, if wall { mossy } else { air });
            chunk.set_world_block(lx, base_y + 7, lz, chiseled);
        }
    }
    chunk.set_world_block(5, base_y + 1, 9, chest);
    chunk.set_world_block(9, base_y + 1, 9, chest);
    chunk.set_world_block(7, base_y + 2, 10, dispenser);
    chunk.set_world_block(6, base_y + 2, 9, lever);
}

/// Stamps a cozy Snow Igloo dome with ice window, carpet, furnace, bed, crafting table,
/// and a ~50% chance stone-brick secret basement beneath.
pub fn place_igloo(chunk: &mut WorldChunk, base_y: i32, seed: u64) {
    let snow = block_or(
        "minecraft:snow_block",
        generated_blocks::default_state::STONE,
    );
    let ice = block_or("minecraft:ice", generated_blocks::default_state::WATER);
    let white_carpet = block_or(
        "minecraft:white_carpet",
        generated_blocks::default_state::AIR,
    );
    let red_carpet = block_or("minecraft:red_carpet", generated_blocks::default_state::AIR);
    let crafting = block_or(
        "minecraft:crafting_table",
        generated_blocks::default_state::OAK_PLANKS,
    );
    let furnace = block_or(
        "minecraft:furnace",
        generated_blocks::default_state::COBBLESTONE,
    );
    let bed = block_or(
        "minecraft:red_bed",
        generated_blocks::default_state::OAK_PLANKS,
    );
    let air = generated_blocks::default_state::AIR;

    for dy in 0..=4i32 {
        for dz in -3..=3i32 {
            for dx in -3..=3i32 {
                let d2 = dx * dx + dy * dy + dz * dz;
                let lx = (7 + dx) as usize;
                let lz = (7 + dz) as usize;
                if dy == 0 {
                    chunk.set_world_block(lx, base_y, lz, snow);
                } else if (6..=11).contains(&d2) {
                    let window = dx.abs() == 3 && dz == 0 && dy == 2;
                    chunk.set_world_block(lx, base_y + dy, lz, if window { ice } else { snow });
                } else if d2 < 6 {
                    chunk.set_world_block(lx, base_y + dy, lz, air);
                }
            }
        }
    }
    // Front entrance tunnel
    for lz in 3..=4usize {
        chunk.set_world_block(6, base_y + 1, lz, snow);
        chunk.set_world_block(8, base_y + 1, lz, snow);
        chunk.set_world_block(7, base_y + 2, lz, snow);
        chunk.set_world_block(7, base_y + 1, lz, air);
        chunk.set_world_block(6, base_y + 2, lz, snow);
        chunk.set_world_block(8, base_y + 2, lz, snow);
    }
    // Interior furnishings
    chunk.set_world_block(7, base_y + 1, 7, red_carpet);
    chunk.set_world_block(7, base_y + 1, 6, white_carpet);
    chunk.set_world_block(6, base_y + 1, 8, crafting);
    chunk.set_world_block(8, base_y + 1, 8, furnace);
    chunk.set_world_block(6, base_y + 1, 7, bed);

    // 50% chance secret stone-brick basement room
    if struct_hash(seed, chunk.pos.x, chunk.pos.z, 0x1610_0001).is_multiple_of(2) {
        let bricks = block_or("minecraft:stone_bricks", snow);
        let ladder = block_or("minecraft:ladder", air);
        let chest = block_or("minecraft:chest", crafting);
        for dy in -5..=-1i32 {
            chunk.set_world_block(7, base_y + dy, 9, ladder);
        }
        for lz in 6..=10usize {
            for lx in 5..=9usize {
                chunk.set_world_block(lx, base_y - 6, lz, bricks);
                let wall = lx == 5 || lx == 9 || lz == 6 || lz == 10;
                for dy in -5..=-3i32 {
                    chunk.set_world_block(lx, base_y + dy, lz, if wall { bricks } else { air });
                }
            }
        }
        chunk.set_world_block(6, base_y - 5, 7, chest);
    }
}

/// Stamps an elevated Swamp Witch Hut on oak log stilts with spruce planks, cauldron, & crafting table.
pub fn place_witch_hut(chunk: &mut WorldChunk, base_y: i32) {
    let spruce = block_or(
        "minecraft:spruce_planks",
        generated_blocks::default_state::OAK_PLANKS,
    );
    let oak_log = generated_blocks::default_state::OAK_LOG;
    let fence = block_or("minecraft:oak_fence", spruce);
    let cauldron = block_or(
        "minecraft:cauldron",
        generated_blocks::default_state::COBBLESTONE,
    );
    let crafting = block_or("minecraft:crafting_table", spruce);
    let air = generated_blocks::default_state::AIR;
    let hut_y = base_y + 2;

    // 4 vertical stilts rooted down to ground
    for &(sx, sz) in &[(5usize, 5usize), (9, 5), (5, 10), (9, 10)] {
        for y in base_y..=(hut_y + 3) {
            chunk.set_world_block(sx, y, sz, oak_log);
        }
    }
    // Spruce floor, walls & small front porch
    for lz in 5..=10usize {
        for lx in 5..=9usize {
            chunk.set_world_block(lx, hut_y, lz, spruce);
            let porch = lz == 5;
            let wall = lx == 5 || lx == 9 || lz == 6 || lz == 10;
            for dy in 1..=2 {
                if porch {
                    chunk.set_world_block(lx, hut_y + dy, lz, air);
                } else if wall {
                    let door = lx == 7 && lz == 6;
                    let win = (lx == 5 || lx == 9) && lz == 8 && dy == 2;
                    chunk.set_world_block(
                        lx,
                        hut_y + dy,
                        lz,
                        if door || win { air } else { spruce },
                    );
                } else {
                    chunk.set_world_block(lx, hut_y + dy, lz, air);
                }
            }
            chunk.set_world_block(lx, hut_y + 3, lz, spruce);
        }
    }
    chunk.set_world_block(6, hut_y + 1, 5, fence);
    chunk.set_world_block(8, hut_y + 1, 5, fence);
    chunk.set_world_block(6, hut_y + 1, 9, cauldron);
    chunk.set_world_block(8, hut_y + 1, 9, crafting);
}

/// Stamps a Ruined Nether Portal (`obsidian` + `crying_obsidian` partial frame, netherrack/magma pad, chest).
pub fn place_ruined_portal(chunk: &mut WorldChunk, base_y: i32, seed: u64) {
    let obsidian = block_or(
        "minecraft:obsidian",
        generated_blocks::default_state::DEEPSLATE,
    );
    let crying = block_or("minecraft:crying_obsidian", obsidian);
    let netherrack = block_or(
        "minecraft:netherrack",
        generated_blocks::default_state::STONE,
    );
    let magma = block_or("minecraft:magma_block", netherrack);
    let gold = block_or(
        "minecraft:gold_block",
        generated_blocks::default_state::GLOWSTONE,
    );
    let chest = block_or(
        "minecraft:chest",
        generated_blocks::default_state::OAK_PLANKS,
    );

    // Corrupted netherrack & magma ground patch
    for dz in -3..=3i32 {
        for dx in -3..=3i32 {
            if dx * dx + dz * dz <= 9 {
                let lx = (7 + dx) as usize;
                let lz = (7 + dz) as usize;
                let blk = if struct_hash(seed, dx, dz, 0x99).is_multiple_of(5) {
                    magma
                } else {
                    netherrack
                };
                chunk.set_world_block(lx, base_y, lz, blk);
            }
        }
    }
    // Partial obsidian portal arch (4 wide x 5 tall)
    let pick_obs = |i: u64| {
        if struct_hash(seed, i as i32, 0, 0xC2).is_multiple_of(4) {
            crying
        } else {
            obsidian
        }
    };
    for lx in 5..=8usize {
        chunk.set_world_block(lx, base_y + 1, 7, pick_obs(lx as u64));
    }
    for dy in 2..=5 {
        chunk.set_world_block(5, base_y + dy, 7, pick_obs(10 + dy as u64));
        if dy <= 4 {
            chunk.set_world_block(8, base_y + dy, 7, pick_obs(20 + dy as u64));
        }
    }
    chunk.set_world_block(6, base_y + 5, 7, pick_obs(31));
    chunk.set_world_block(7, base_y + 5, 7, gold);
    chunk.set_world_block(6, base_y + 1, 5, chest);
}

/// Stamps a cozy 5x5 stone & oak watchtower cabin inside chunk interior `(5..=9, 5..=9)` at `base_y`.
pub fn place_watchtower_ruin(chunk: &mut WorldChunk, base_y: i32) {
    let cobble = generated_blocks::default_state::COBBLESTONE;
    let planks = generated_blocks::default_state::OAK_PLANKS;
    let log = generated_blocks::default_state::OAK_LOG;
    let glow = generated_blocks::default_state::GLOWSTONE;
    let air = generated_blocks::default_state::AIR;

    for lz in 5..=9 {
        for lx in 5..=9 {
            chunk.set_world_block(lx, base_y, lz, planks);
            let corner = (lx == 5 || lx == 9) && (lz == 5 || lz == 9);
            let wall = lx == 5 || lx == 9 || lz == 5 || lz == 9;
            let doorway = lx == 7 && lz == 5;
            for dy in 1..=3 {
                let blk = if doorway && dy <= 2 {
                    air
                } else if corner {
                    log
                } else if wall && dy <= 2 {
                    cobble
                } else {
                    air
                };
                chunk.set_world_block(lx, base_y + dy, lz, blk);
            }
        }
    }
    chunk.set_world_block(7, base_y + 3, 7, glow);
}

/// Stamps a classic 3x3 Desert Sandstone Well with fresh water in the center!
pub fn place_desert_well(chunk: &mut WorldChunk, base_y: i32) {
    let sandstone = block_or("minecraft:sandstone", generated_blocks::default_state::SAND);
    let water = generated_blocks::default_state::WATER;
    let glow = generated_blocks::default_state::GLOWSTONE;

    for lz in 6..=8 {
        for lx in 6..=8 {
            chunk.set_world_block(lx, base_y, lz, sandstone);
            if lx == 7 && lz == 7 {
                chunk.set_world_block(lx, base_y + 1, lz, water);
            } else {
                chunk.set_world_block(lx, base_y + 1, lz, sandstone);
            }
            if (lx == 6 || lx == 8) && (lz == 6 || lz == 8) {
                chunk.set_world_block(lx, base_y + 2, lz, sandstone);
                chunk.set_world_block(lx, base_y + 3, lz, sandstone);
            }
        }
    }
    for lz in 6..=8 {
        for lx in 6..=8 {
            chunk.set_world_block(
                lx,
                base_y + 4,
                lz,
                if lx == 7 && lz == 7 { glow } else { sandstone },
            );
        }
    }
}

/// Stamps a modular Jigsaw-style biome Village chunk with central bell meeting well,
/// gravel/sandstone path roads, villager house with bed + door + job workstation, and crop plot.
pub fn place_village(chunk: &mut WorldChunk, base_y: i32, biome: OverworldBiome, seed: u64) {
    let air = generated_blocks::default_state::AIR;
    let (wall_blk, roof_blk, log_blk, path_blk) = match biome {
        OverworldBiome::Desert => (
            block_or("minecraft:sandstone", generated_blocks::default_state::SAND),
            block_or(
                "minecraft:cut_sandstone",
                generated_blocks::default_state::SAND,
            ),
            block_or(
                "minecraft:smooth_sandstone",
                generated_blocks::default_state::SAND,
            ),
            block_or(
                "minecraft:smooth_sandstone",
                generated_blocks::default_state::SAND,
            ),
        ),
        OverworldBiome::Savanna => (
            block_or(
                "minecraft:acacia_planks",
                generated_blocks::default_state::OAK_PLANKS,
            ),
            block_or(
                "minecraft:terracotta",
                generated_blocks::default_state::COBBLESTONE,
            ),
            block_or(
                "minecraft:acacia_log",
                generated_blocks::default_state::OAK_LOG,
            ),
            block_or("minecraft:dirt_path", generated_blocks::default_state::DIRT),
        ),
        OverworldBiome::SnowyPlains | OverworldBiome::SnowyTaiga | OverworldBiome::IceSpikes => (
            block_or(
                "minecraft:spruce_planks",
                generated_blocks::default_state::OAK_PLANKS,
            ),
            block_or(
                "minecraft:snow_block",
                generated_blocks::default_state::STONE,
            ),
            block_or(
                "minecraft:spruce_log",
                generated_blocks::default_state::OAK_LOG,
            ),
            block_or(
                "minecraft:gravel",
                generated_blocks::default_state::COBBLESTONE,
            ),
        ),
        OverworldBiome::Taiga => (
            block_or(
                "minecraft:spruce_planks",
                generated_blocks::default_state::OAK_PLANKS,
            ),
            generated_blocks::default_state::COBBLESTONE,
            block_or(
                "minecraft:spruce_log",
                generated_blocks::default_state::OAK_LOG,
            ),
            block_or("minecraft:dirt_path", generated_blocks::default_state::DIRT),
        ),
        _ => (
            generated_blocks::default_state::OAK_PLANKS,
            generated_blocks::default_state::COBBLESTONE,
            generated_blocks::default_state::OAK_LOG,
            block_or("minecraft:dirt_path", generated_blocks::default_state::DIRT),
        ),
    };
    let cobble = generated_blocks::default_state::COBBLESTONE;
    let glass = block_or("minecraft:glass_pane", air);
    let bed = block_or("minecraft:yellow_bed", wall_blk);
    let torch = block_or(
        "minecraft:torch",
        generated_blocks::default_state::GLOWSTONE,
    );
    let bell = block_or("minecraft:bell", generated_blocks::default_state::GLOWSTONE);
    let farmland = block_or("minecraft:farmland", generated_blocks::default_state::DIRT);
    let wheat = block_or("minecraft:wheat", air);
    let water = generated_blocks::default_state::WATER;

    let workstations = [
        "minecraft:composter",
        "minecraft:blast_furnace",
        "minecraft:smoker",
        "minecraft:lectern",
        "minecraft:smithing_table",
        "minecraft:grindstone",
        "minecraft:fletching_table",
        "minecraft:cauldron",
        "minecraft:cartography_table",
        "minecraft:brewing_stand",
        "minecraft:loom",
        "minecraft:barrel",
        "minecraft:stonecutter",
    ];
    let ws_idx =
        (struct_hash(seed, chunk.pos.x, chunk.pos.z, 0x7111_A6E0) as usize) % workstations.len();
    let workstation = block_or(workstations[ws_idx], wall_blk);

    // Cross path road so adjacent village chunks link cleanly
    for i in 0..16usize {
        chunk.set_world_block(i, base_y, 7, path_blk);
        chunk.set_world_block(i, base_y, 8, path_blk);
        chunk.set_world_block(7, base_y, i, path_blk);
        chunk.set_world_block(8, base_y, i, path_blk);
    }

    // House quadrant (2..=6, 2..=6)
    for lz in 2..=6usize {
        for lx in 2..=6usize {
            chunk.set_world_block(lx, base_y, lz, cobble);
            let corner = (lx == 2 || lx == 6) && (lz == 2 || lz == 6);
            let wall = lx == 2 || lx == 6 || lz == 2 || lz == 6;
            for dy in 1..=3 {
                let door = lx == 4 && lz == 6 && dy <= 2;
                let window = (lx == 2 || lx == 6) && lz == 4 && dy == 2;
                let blk = if door {
                    air
                } else if window {
                    glass
                } else if corner {
                    log_blk
                } else if wall {
                    wall_blk
                } else {
                    air
                };
                chunk.set_world_block(lx, base_y + dy, lz, blk);
            }
            chunk.set_world_block(lx, base_y + 4, lz, roof_blk);
        }
    }
    chunk.set_world_block(3, base_y + 1, 3, bed);
    chunk.set_world_block(5, base_y + 1, 3, workstation);
    chunk.set_world_block(4, base_y + 3, 4, torch);

    // Meeting plaza with village bell (11, base_y+2, 3)
    chunk.set_world_block(11, base_y, 3, cobble);
    chunk.set_world_block(11, base_y + 1, 3, cobble);
    chunk.set_world_block(11, base_y + 2, 3, bell);

    // Compact village farm plot (10..=14, 10..=14)
    for lz in 10..=14usize {
        for lx in 10..=14usize {
            if lx == 12 && lz == 12 {
                chunk.set_world_block(lx, base_y, lz, water);
                chunk.set_world_block(lx, base_y + 1, lz, air);
            } else {
                chunk.set_world_block(lx, base_y, lz, farmland);
                chunk.set_world_block(lx, base_y + 1, lz, wheat);
            }
        }
    }
    chunk.set_world_block(10, base_y + 1, 10, log_blk);
    chunk.set_world_block(14, base_y + 1, 14, log_blk);
}

/// Stamps a Pillager Outpost watchtower (dark oak & cobblestone, fenced battlements, chest).
pub fn place_pillager_outpost(chunk: &mut WorldChunk, base_y: i32) {
    let dark_oak_log = block_or(
        "minecraft:dark_oak_log",
        generated_blocks::default_state::OAK_LOG,
    );
    let dark_oak_planks = block_or(
        "minecraft:dark_oak_planks",
        generated_blocks::default_state::OAK_PLANKS,
    );
    let dark_oak_fence = block_or("minecraft:dark_oak_fence", dark_oak_planks);
    let cobble = generated_blocks::default_state::COBBLESTONE;
    let chest = block_or("minecraft:chest", dark_oak_planks);
    let lantern = block_or(
        "minecraft:lantern",
        generated_blocks::default_state::GLOWSTONE,
    );
    let air = generated_blocks::default_state::AIR;

    for lz in 4..=10usize {
        for lx in 4..=10usize {
            chunk.set_world_block(lx, base_y, lz, cobble);
            chunk.set_world_block(lx, base_y + 1, lz, cobble);
            let corner = (lx == 4 || lx == 10) && (lz == 4 || lz == 10);
            let wall = lx == 4 || lx == 10 || lz == 4 || lz == 10;
            for dy in 2..=9 {
                let is_floor = dy == 5 || dy == 9;
                let door = lx == 7 && lz == 4 && (dy == 2 || dy == 3);
                let blk = if is_floor {
                    dark_oak_planks
                } else if door {
                    air
                } else if corner {
                    dark_oak_log
                } else if wall && (dy == 2 || dy == 6) {
                    dark_oak_planks
                } else if wall && dy == 7 && (lx + lz).is_multiple_of(2) {
                    dark_oak_fence
                } else {
                    air
                };
                chunk.set_world_block(lx, base_y + dy, lz, blk);
            }
            if wall {
                chunk.set_world_block(lx, base_y + 10, lz, dark_oak_fence);
            }
            chunk.set_world_block(
                lx,
                base_y + 12,
                lz,
                if lx == 4 || lx == 10 || lz == 4 || lz == 10 {
                    dark_oak_planks
                } else {
                    dark_oak_log
                },
            );
        }
    }
    chunk.set_world_block(7, base_y + 10, 7, chest);
    chunk.set_world_block(7, base_y + 11, 7, lantern);
}

/// Stamps a sunken Shipwreck hull with oak/spruce planks, broken mast, stern cabin & loot chest.
pub fn place_shipwreck(chunk: &mut WorldChunk, floor_y: i32, seed: u64) {
    let planks = if struct_hash(seed, chunk.pos.x, chunk.pos.z, 0x5419).is_multiple_of(2) {
        generated_blocks::default_state::OAK_PLANKS
    } else {
        block_or(
            "minecraft:spruce_planks",
            generated_blocks::default_state::OAK_PLANKS,
        )
    };
    let log = generated_blocks::default_state::OAK_LOG;
    let chest = block_or("minecraft:chest", planks);
    let water = generated_blocks::default_state::WATER;

    for lz in 2..=13usize {
        let half_w = if lz <= 3 || lz >= 12 { 1 } else { 2 };
        for dx in 0..=(half_w * 2) {
            let lx = 7 + dx - half_w;
            chunk.set_world_block(lx, floor_y, lz, planks);
            let side = dx == 0 || dx == half_w * 2 || lz == 2 || lz == 13;
            if side {
                chunk.set_world_block(lx, floor_y + 1, lz, planks);
                chunk.set_world_block(lx, floor_y + 2, lz, planks);
            } else {
                chunk.set_world_block(lx, floor_y + 1, lz, water);
            }
        }
    }
    // Mast stump
    for dy in 1..=6 {
        chunk.set_world_block(7, floor_y + dy, 7, log);
    }
    chunk.set_world_block(6, floor_y + 1, 11, chest);
    chunk.set_world_block(8, floor_y + 1, 4, chest);
}

/// Stamps a Prismarine Ocean Monument pyramid with sea lantern columns & central gold treasure core.
pub fn place_ocean_monument(chunk: &mut WorldChunk, floor_y: i32) {
    let prismarine = block_or(
        "minecraft:prismarine",
        generated_blocks::default_state::STONE,
    );
    let p_bricks = block_or("minecraft:prismarine_bricks", prismarine);
    let dark_p = block_or("minecraft:dark_prismarine", prismarine);
    let lantern = block_or(
        "minecraft:sea_lantern",
        generated_blocks::default_state::GLOWSTONE,
    );
    let gold = block_or("minecraft:gold_block", lantern);
    let sponge = block_or("minecraft:wet_sponge", p_bricks);
    let water = generated_blocks::default_state::WATER;

    for step in 0..=4usize {
        let lo = 1 + step;
        let hi = 14 - step;
        let wy = floor_y + step as i32;
        for lz in lo..=hi {
            for lx in lo..=hi {
                let edge = lx == lo || lx == hi || lz == lo || lz == hi;
                let corner = (lx == lo || lx == hi) && (lz == lo || lz == hi);
                let blk = if step == 0 || edge {
                    if corner {
                        lantern
                    } else if step == 4 {
                        dark_p
                    } else if (lx + lz).is_multiple_of(3) {
                        p_bricks
                    } else {
                        prismarine
                    }
                } else {
                    water
                };
                chunk.set_world_block(lx, wy, lz, blk);
            }
        }
    }
    // Capstone + entrance arch + hidden central treasure chamber
    chunk.set_world_block(7, floor_y + 5, 7, lantern);
    chunk.set_world_block(7, floor_y + 1, 1, water);
    chunk.set_world_block(8, floor_y + 1, 1, water);
    chunk.set_world_block(7, floor_y + 2, 1, water);
    chunk.set_world_block(8, floor_y + 2, 1, water);
    for lz in 6..=9usize {
        for lx in 6..=9usize {
            chunk.set_world_block(lx, floor_y + 1, lz, dark_p);
        }
    }
    chunk.set_world_block(7, floor_y + 2, 7, gold);
    chunk.set_world_block(8, floor_y + 2, 7, gold);
    chunk.set_world_block(7, floor_y + 2, 8, sponge);
    chunk.set_world_block(8, floor_y + 2, 8, lantern);
}

/// Stamps a small mossy Ocean Ruin with a sea lantern accent and loot chest.
pub fn place_ocean_ruin(chunk: &mut WorldChunk, floor_y: i32) {
    let mossy = block_or(
        "minecraft:mossy_stone_bricks",
        generated_blocks::default_state::COBBLESTONE,
    );
    let lantern = block_or(
        "minecraft:sea_lantern",
        generated_blocks::default_state::GLOWSTONE,
    );
    let chest = block_or("minecraft:chest", mossy);

    for lz in 5..=9usize {
        for lx in 5..=9usize {
            chunk.set_world_block(lx, floor_y, lz, mossy);
            if (lx == 5 || lx == 9) && (lz == 5 || lz == 9) {
                chunk.set_world_block(lx, floor_y + 1, lz, mossy);
                chunk.set_world_block(lx, floor_y + 2, lz, mossy);
            }
        }
    }
    chunk.set_world_block(7, floor_y + 1, 7, chest);
    chunk.set_world_block(7, floor_y + 2, 5, lantern);
}

/// Stamps a Buried Treasure chest tucked beneath beach sand/gravel.
pub fn place_buried_treasure(chunk: &mut WorldChunk, floor_y: i32) {
    let sand = generated_blocks::default_state::SAND;
    let chest = block_or("minecraft:chest", sand);
    let y = floor_y.saturating_sub(2);
    chunk.set_world_block(7, y, 7, chest);
    chunk.set_world_block(7, y + 1, 7, sand);
}

/// Stamps a multi-story Dark Oak Woodland Mansion with red carpet hall, cobblestone foundation,
/// windows, bookshelves & loot chests.
pub fn place_woodland_mansion(chunk: &mut WorldChunk, base_y: i32) {
    let dark_oak = block_or(
        "minecraft:dark_oak_planks",
        generated_blocks::default_state::OAK_PLANKS,
    );
    let dark_log = block_or(
        "minecraft:dark_oak_log",
        generated_blocks::default_state::OAK_LOG,
    );
    let cobble = generated_blocks::default_state::COBBLESTONE;
    let glass = block_or("minecraft:glass_pane", generated_blocks::default_state::AIR);
    let carpet = block_or("minecraft:red_carpet", dark_oak);
    let bookshelf = block_or("minecraft:bookshelf", dark_oak);
    let chest = block_or("minecraft:chest", dark_oak);
    let air = generated_blocks::default_state::AIR;

    for lz in 1..=14usize {
        for lx in 1..=14usize {
            chunk.set_world_block(lx, base_y, lz, cobble);
            let wall = lx == 1 || lx == 14 || lz == 1 || lz == 14;
            let corner = (lx == 1 || lx == 14) && (lz == 1 || lz == 14);
            for dy in 1..=9 {
                let floor2 = dy == 5;
                let roof = dy == 9;
                let door = (lx == 7 || lx == 8) && lz == 1 && dy <= 2;
                let win = wall && !corner && (dy == 3 || dy == 7) && (lx + lz).is_multiple_of(3);
                let blk = if floor2 || roof {
                    dark_oak
                } else if door {
                    air
                } else if corner {
                    dark_log
                } else if win {
                    glass
                } else if wall {
                    dark_oak
                } else {
                    air
                };
                chunk.set_world_block(lx, base_y + dy, lz, blk);
            }
        }
    }
    // Red carpet grand entry aisle
    for lz in 2..=13usize {
        chunk.set_world_block(7, base_y + 1, lz, carpet);
        chunk.set_world_block(8, base_y + 1, lz, carpet);
    }
    // Library corner + upstairs loot
    for lz in 3..=6usize {
        chunk.set_world_block(2, base_y + 2, lz, bookshelf);
        chunk.set_world_block(2, base_y + 3, lz, bookshelf);
    }
    chunk.set_world_block(12, base_y + 1, 12, chest);
    chunk.set_world_block(7, base_y + 6, 12, chest);
}

/// Stamps an Ancient City center portal plaza (`reinforced_deepslate` frame, `deepslate_bricks`,
/// wool sneaking walkway, sculk blocks, catalyst, shrieker, sensor & soul lanterns).
pub fn place_ancient_city(chunk: &mut WorldChunk, base_y: i32) {
    let ds_bricks = block_or(
        "minecraft:deepslate_bricks",
        generated_blocks::default_state::DEEPSLATE,
    );
    let reinforced = block_or("minecraft:reinforced_deepslate", ds_bricks);
    let sculk = block_or("minecraft:sculk", ds_bricks);
    let catalyst = block_or("minecraft:sculk_catalyst", sculk);
    let shrieker = block_or("minecraft:sculk_shrieker", sculk);
    let sensor = block_or("minecraft:sculk_sensor", sculk);
    let wool = block_or("minecraft:gray_wool", ds_bricks);
    let soul_lantern = block_or(
        "minecraft:soul_lantern",
        generated_blocks::default_state::GLOWSTONE,
    );
    let chest = block_or("minecraft:chest", ds_bricks);
    let air = generated_blocks::default_state::AIR;

    for lz in 1..=14usize {
        for lx in 1..=14usize {
            let floor_blk = if lx == 7 || lx == 8 {
                wool
            } else if (lx + lz).is_multiple_of(3) {
                sculk
            } else {
                ds_bricks
            };
            chunk.set_world_block(lx, base_y, lz, floor_blk);
            for dy in 1..=7 {
                chunk.set_world_block(lx, base_y + dy, lz, air);
            }
        }
    }
    // Iconic Reinforced Deepslate center portal frame
    for lx in 4..=11usize {
        chunk.set_world_block(lx, base_y + 1, 10, reinforced);
        chunk.set_world_block(lx, base_y + 6, 10, reinforced);
    }
    for dy in 1..=6 {
        chunk.set_world_block(4, base_y + dy, 10, reinforced);
        chunk.set_world_block(11, base_y + dy, 10, reinforced);
    }
    // Sculk sensors, catalyst, shrieker, soul lanterns & loot chest
    chunk.set_world_block(3, base_y + 1, 5, shrieker);
    chunk.set_world_block(12, base_y + 1, 5, sensor);
    chunk.set_world_block(7, base_y + 1, 4, catalyst);
    chunk.set_world_block(5, base_y + 1, 2, soul_lantern);
    chunk.set_world_block(10, base_y + 1, 2, soul_lantern);
    chunk.set_world_block(12, base_y + 1, 12, chest);
}

/// Stamps a copper-and-tuff Trial Chambers combat atrium with copper grates, glowing bulbs,
/// normal & ominous Trial Spawners, and normal & ominous Vaults.
pub fn place_trial_chambers(chunk: &mut WorldChunk, base_y: i32, _seed: u64) {
    let tuff_bricks = block_or(
        "minecraft:tuff_bricks",
        generated_blocks::default_state::STONE,
    );
    let polished_tuff = block_or("minecraft:polished_tuff", tuff_bricks);
    let chiseled_tuff = block_or("minecraft:chiseled_tuff", tuff_bricks);
    let copper_block = block_or("minecraft:copper_block", tuff_bricks);
    let chiseled_copper = block_or("minecraft:chiseled_copper", copper_block);
    let copper_grate = block_or("minecraft:copper_grate", copper_block);
    let copper_bulb =
        generated_blocks::parse_block_state_spec("minecraft:copper_bulb[lit=true,powered=false]")
            .unwrap_or(copper_block);
    let trial_spawner =
        crate::trial_chamber::TrialSpawnerState::WaitingForPlayers.block_state_id(false);
    let ominous_spawner =
        crate::trial_chamber::TrialSpawnerState::WaitingForPlayers.block_state_id(true);
    let vault = crate::trial_chamber::VaultState::Active.block_state_id(0, false);
    let ominous_vault = crate::trial_chamber::VaultState::Active.block_state_id(0, true);
    let chest = block_or("minecraft:chest", tuff_bricks);
    let air = generated_blocks::default_state::AIR;

    for lz in 1..=14usize {
        for lx in 1..=14usize {
            let wall = lx == 1 || lx == 14 || lz == 1 || lz == 14;
            let corner = (lx == 1 || lx == 14) && (lz == 1 || lz == 14);
            let floor_blk = if (lx + lz).is_multiple_of(4) {
                chiseled_copper
            } else if (lx == 4 || lx == 11) && (4..=11).contains(&lz) {
                copper_grate
            } else {
                polished_tuff
            };
            chunk.set_world_block(lx, base_y, lz, floor_blk);
            chunk.set_world_block(lx, base_y + 8, lz, tuff_bricks);
            for dy in 1..=7 {
                if corner {
                    chunk.set_world_block(lx, base_y + dy, lz, copper_block);
                } else if wall {
                    let stripe = dy == 4;
                    let bulb = dy == 6 && (lx == 7 || lx == 8 || lz == 7 || lz == 8);
                    chunk.set_world_block(
                        lx,
                        base_y + dy,
                        lz,
                        if bulb {
                            copper_bulb
                        } else if stripe {
                            chiseled_tuff
                        } else {
                            tuff_bricks
                        },
                    );
                } else {
                    chunk.set_world_block(lx, base_y + dy, lz, air);
                }
            }
        }
    }

    // Center combat pedestal with normal + ominous Trial Spawners
    for lx in 6..=9usize {
        for lz in 6..=9usize {
            chunk.set_world_block(lx, base_y + 1, lz, chiseled_copper);
        }
    }
    chunk.set_world_block(7, base_y + 2, 7, trial_spawner);
    chunk.set_world_block(8, base_y + 2, 8, ominous_spawner);

    // Reward Vault alcove & loot chest
    chunk.set_world_block(3, base_y + 1, 12, vault);
    chunk.set_world_block(12, base_y + 1, 12, ominous_vault);
    chunk.set_world_block(7, base_y + 1, 12, chest);
    // Corner copper bulb chandeliers
    chunk.set_world_block(4, base_y + 7, 4, copper_bulb);
    chunk.set_world_block(11, base_y + 7, 4, copper_bulb);
    chunk.set_world_block(4, base_y + 7, 11, copper_bulb);
    chunk.set_world_block(11, base_y + 7, 11, copper_bulb);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trial_chambers_places_lit_copper_bulb() {
        let mut chunk = WorldChunk::new_empty(ChunkPos { x: 10, z: 10 });
        place_trial_chambers(&mut chunk, -32, 42);
        let bulb = chunk.get_world_block(4, -25, 4);
        assert_eq!(crate::placement::bare_block_name(bulb), "copper_bulb");
        assert_eq!(generated_blocks::state_property(bulb, "lit"), Some("true"));
    }
}
