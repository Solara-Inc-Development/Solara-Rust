//! Procedural Overworld surface & underground structures (watchtower ruins, desert wells,
//! and deterministic Stronghold End Portal rooms).

use crate::{ChunkPos, WorldChunk, generated_blocks};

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
    let stone_bricks = generated_blocks::default_state_by_name("minecraft:stone_bricks")
        .unwrap_or(generated_blocks::default_state::STONE);
    let mossy = generated_blocks::default_state_by_name("minecraft:mossy_stone_bricks")
        .unwrap_or(stone_bricks);
    let cracked = generated_blocks::default_state_by_name("minecraft:cracked_stone_bricks")
        .unwrap_or(stone_bricks);
    let lava = generated_blocks::default_state_by_name("minecraft:lava")
        .unwrap_or(generated_blocks::default_state::WATER);
    let iron_bars =
        generated_blocks::default_state_by_name("minecraft:iron_bars").unwrap_or(stone_bricks);
    let frame_base = generated_blocks::default_state_by_name("minecraft:end_portal_frame")
        .unwrap_or(stone_bricks);
    let torch = generated_blocks::default_state_by_name("minecraft:torch")
        .unwrap_or(generated_blocks::default_state::GLOWSTONE);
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

    // Enclosed 11x7x11 vaulted room inside (2..=12, base_y..=base_y+6, 2..=12)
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

    // Elevated dais around the central 3x3 portal lava basin
    for lz in 5..=9usize {
        for lx in 5..=9usize {
            let inside = (6..=8).contains(&lx) && (6..=8).contains(&lz);
            chunk.set_world_block(lx, base_y + 1, lz, if inside { lava } else { stone_bricks });
        }
    }

    // 12-block End Portal Frame ring at (base_y + 2) around center (7, 7)
    let make_frame = |facing: &str, idx: u64| {
        let with_dir = generated_blocks::with_state_property(frame_base, "facing", facing)
            .unwrap_or(frame_base);
        // Deterministic ~15% pre-filled eye chance (at least 1 empty so player finishes it)
        let has_eye = idx > 0 && seed.wrapping_add(idx * 73).is_multiple_of(7);
        crate::portal::with_end_portal_frame_eye(with_dir, has_eye)
    };
    for (i, s) in [6usize, 7, 8].into_iter().enumerate() {
        chunk.set_world_block(s, base_y + 2, 5, make_frame("south", i as u64));
        chunk.set_world_block(s, base_y + 2, 9, make_frame("north", 3 + i as u64));
        chunk.set_world_block(5, base_y + 2, s, make_frame("east", 6 + i as u64));
        chunk.set_world_block(9, base_y + 2, s, make_frame("west", 9 + i as u64));
    }

    // Corner torches illuminating the portal chamber
    for &(tx, tz) in &[(3usize, 3usize), (11, 3), (3, 11), (11, 11)] {
        chunk.set_world_block(tx, base_y + 1, tz, torch);
    }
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
    let sandstone = generated_blocks::default_state_by_name("minecraft:sandstone")
        .unwrap_or(generated_blocks::default_state::SAND);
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
