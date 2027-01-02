//! Fast per-chunk Sky & Block lighting engine producing MC 26.3 4-bit nibble arrays.
//!
//! Phase 38 optimizations:
//! - L1-cached `35 KB` `OnceLock` lookup table packing `(opacity << 4) | emission` for all
//!   `35,723` MC `26.3` block states (eliminates per-voxel string matching inside BFS).
//! - Thread-local flat bit-packed `u32` BFS queue (`LightingScratch`) for zero-alloc lighting.

use crate::perf::{pack_light_node, unpack_light_node, with_lighting_scratch};
use crate::{SECTION_VOLUME, WorldChunk, generated_blocks};
use std::sync::OnceLock;

/// One packed byte per MC `26.3` block state: upper nibble = opacity (`0..=15`), lower = emission.
static BLOCK_LIGHT_LUT: OnceLock<Box<[u8]>> = OnceLock::new();

#[inline]
fn block_light_lut() -> &'static [u8] {
    BLOCK_LIGHT_LUT.get_or_init(|| {
        let mut lut = vec![0u8; generated_blocks::TOTAL_BLOCK_STATES].into_boxed_slice();
        for (state_id, slot) in lut.iter_mut().enumerate() {
            let sid = state_id as u32;
            let op = compute_light_opacity_slow(sid);
            let em = compute_block_emission_slow(sid);
            *slot = (op << 4) | (em & 0x0F);
        }
        lut
    })
}

/// Packed 4-bit nibble light storage (`2048` bytes per 16x16x16 section) for an entire chunk column.
#[derive(Debug, Clone)]
pub struct ChunkLighting {
    pub min_y: i32,
    pub sky_sections: Vec<[u8; 2048]>,
    pub block_sections: Vec<[u8; 2048]>,
}

impl ChunkLighting {
    pub fn get_sky(&self, x: usize, world_y: i32, z: usize) -> u8 {
        if x >= 16 || z >= 16 {
            return 0;
        }
        let rel = i64::from(world_y) - i64::from(self.min_y);
        if rel < 0 {
            return 0;
        }
        let ry = rel as usize;
        let sec = ry / 16;
        let Some(section) = self.sky_sections.get(sec) else {
            return 0;
        };
        let idx = ((ry % 16) << 8) | (z << 4) | x;
        let byte = section[idx >> 1];
        if (idx & 1) == 0 {
            byte & 0x0F
        } else {
            byte >> 4
        }
    }

    pub fn get_block(&self, x: usize, world_y: i32, z: usize) -> u8 {
        if x >= 16 || z >= 16 {
            return 0;
        }
        let rel = i64::from(world_y) - i64::from(self.min_y);
        if rel < 0 {
            return 0;
        }
        let ry = rel as usize;
        let sec = ry / 16;
        let Some(section) = self.block_sections.get(sec) else {
            return 0;
        };
        let idx = ((ry % 16) << 8) | (z << 4) | x;
        let byte = section[idx >> 1];
        if (idx & 1) == 0 {
            byte & 0x0F
        } else {
            byte >> 4
        }
    }
}

#[inline]
fn set_nibble(sections: &mut [[u8; 2048]], ry: usize, x: usize, z: usize, val: u8) {
    let sec = ry >> 4;
    let idx = ((ry & 0xF) << 8) | (z << 4) | x;
    let slot = &mut sections[sec][idx >> 1];
    if (idx & 1) == 0 {
        *slot = (*slot & 0xF0) | (val & 0x0F);
    } else {
        *slot = (*slot & 0x0F) | ((val & 0x0F) << 4);
    }
}

#[inline]
fn get_nibble(sections: &[[u8; 2048]], ry: usize, x: usize, z: usize) -> u8 {
    let sec = ry >> 4;
    let idx = ((ry & 0xF) << 8) | (z << 4) | x;
    let byte = sections[sec][idx >> 1];
    if (idx & 1) == 0 {
        byte & 0x0F
    } else {
        byte >> 4
    }
}

fn compute_light_opacity_slow(state_id: u32) -> u8 {
    if generated_blocks::is_air_state(state_id)
        || state_id == generated_blocks::default_state::GLASS
    {
        return 0;
    }
    let bare = crate::placement::bare_block_name(state_id);
    if bare == "water" {
        return 2;
    }
    if bare == "lava" {
        return 15;
    }
    if bare.ends_with("_leaves") {
        1
    } else if bare == "glass"
        || bare.ends_with("_stained_glass")
        || crate::placement::is_door_name(bare)
        || crate::placement::is_trapdoor_name(bare)
        || crate::placement::is_stairs_name(bare)
        || (crate::placement::is_slab_name(bare)
            && generated_blocks::state_property(state_id, "type") != Some("double"))
        || crate::placement::is_fence_name(bare)
        || crate::placement::is_fence_gate_name(bare)
        || crate::placement::is_wall_name(bare)
        || crate::placement::is_pane_or_bars_name(bare)
        || crate::placement::is_bed_name(bare)
        || crate::placement::is_chest_name(bare)
        || matches!(
            bare,
            "torch"
                | "wall_torch"
                | "soul_torch"
                | "soul_wall_torch"
                | "redstone_torch"
                | "redstone_wall_torch"
                | "redstone_wire"
                | "repeater"
                | "comparator"
                | "lever"
                | "daylight_detector"
                | "hopper"
                | "piston_head"
                | "lantern"
                | "soul_lantern"
                | "ladder"
                | "fire"
                | "soul_fire"
                | "short_grass"
                | "tall_grass"
                | "fern"
                | "dandelion"
                | "poppy"
        )
        || bare.ends_with("_button")
        || bare.ends_with("_pressure_plate")
    {
        0
    } else {
        15
    }
}

#[inline]
pub fn block_emission(state_id: u32) -> u8 {
    let lut = block_light_lut();
    if let Some(&packed) = lut.get(state_id as usize) {
        packed & 0x0F
    } else {
        compute_block_emission_slow(state_id)
    }
}

fn compute_block_emission_slow(state_id: u32) -> u8 {
    match crate::placement::bare_block_name(state_id) {
        "glowstone" | "lantern" | "sea_lantern" | "jack_o_lantern" | "shroomlight" | "lava"
        | "fire" => 15,
        "torch" | "wall_torch" | "end_rod" => 14,
        "nether_portal" => 11,
        "soul_torch" | "soul_wall_torch" | "soul_lantern" | "soul_fire" | "crying_obsidian" => 10,
        "redstone_torch" | "redstone_wall_torch" => {
            if generated_blocks::state_property(state_id, "lit") == Some("false") {
                0
            } else {
                7
            }
        }
        "redstone_lamp" if generated_blocks::state_property(state_id, "lit") == Some("true") => 15,
        "magma_block" => 3,
        "respawn_anchor" => match crate::portal::respawn_anchor_charges(state_id).unwrap_or(0) {
            1 => 3,
            2 => 7,
            3 => 11,
            4 => 15,
            _ => 0,
        },
        _ => 0,
    }
}

fn bfs_propagate(chunk: &WorldChunk, sections: &mut [[u8; 2048]], queue: &mut Vec<u32>) {
    // `pack_light_node` stores `ry` in 10 bits (`0..=1023`).
    let world_height = (chunk.sections.len() * 16).min(1024) as isize;
    if world_height == 0 {
        return;
    }
    let lut = block_light_lut();
    const DIRS: [(isize, isize, isize); 6] = [
        (-1, 0, 0),
        (1, 0, 0),
        (0, -1, 0),
        (0, 1, 0),
        (0, 0, -1),
        (0, 0, 1),
    ];

    let mut head = 0usize;
    while head < queue.len() {
        let node = queue[head];
        head += 1;
        let (x, ry, z, level) = unpack_light_node(node);
        if level <= 1 {
            continue;
        }
        for (dx, dy, dz) in DIRS {
            let nx = x as isize + dx;
            let nry = ry as isize + dy;
            let nz = z as isize + dz;
            if !(0..16).contains(&nx) || !(0..world_height).contains(&nry) || !(0..16).contains(&nz)
            {
                continue;
            }
            let (ux, ury, uz) = (nx as usize, nry as usize, nz as usize);
            let st = chunk.sections[ury >> 4].get(ux, ury & 0xF, uz);
            let raw_op = lut
                .get(st as usize)
                .map(|&p| p >> 4)
                .unwrap_or_else(|| compute_light_opacity_slow(st));
            let opacity = raw_op.max(1);
            if opacity >= level {
                continue;
            }
            let next_level = level - opacity;
            if next_level > get_nibble(sections, ury, ux, uz) {
                set_nibble(sections, ury, ux, uz, next_level);
                queue.push(pack_light_node(ux as u8, ury as u16, uz as u8, next_level));
            }
        }
    }
}

/// Computes full Sky Light and Block Light nibble arrays for `chunk` across all its sections.
pub fn compute_chunk_lighting(chunk: &WorldChunk) -> ChunkLighting {
    let sec_count = chunk.sections.len();
    let world_height = sec_count * 16;
    let lut = block_light_lut();
    let mut sky_sections = vec![[0u8; SECTION_VOLUME / 2]; sec_count];
    let mut block_sections = vec![[0u8; SECTION_VOLUME / 2]; sec_count];

    with_lighting_scratch(|scratch| {
        if chunk.has_skylight && sec_count > 0 {
            // Highest non-empty section optimization: everything above `top_non_empty` is pure 15 sky light!
            let top_non_empty = chunk
                .sections
                .iter()
                .rposition(|s| !s.is_empty())
                .unwrap_or(0);

            for sec in &mut sky_sections[(top_non_empty + 1)..sec_count] {
                sec.fill(0xFF);
            }

            let max_scan_ry = ((top_non_empty + 1) * 16).min(world_height).min(1024) - 1;

            for z in 0..16 {
                for x in 0..16 {
                    let mut current_sky = 15u8;
                    for ry in (0..=max_scan_ry).rev() {
                        let st = chunk.sections[ry >> 4].get(x, ry & 0xF, z);
                        let op = lut
                            .get(st as usize)
                            .map(|&p| p >> 4)
                            .unwrap_or_else(|| compute_light_opacity_slow(st));
                        if op >= 15 {
                            current_sky = 0;
                        } else {
                            current_sky = current_sky.saturating_sub(op);
                        }
                        if current_sky > 0 {
                            set_nibble(&mut sky_sections, ry, x, z, current_sky);
                            scratch.sky_queue.push(pack_light_node(
                                x as u8,
                                ry as u16,
                                z as u8,
                                current_sky,
                            ));
                        }
                    }
                }
            }
            bfs_propagate(chunk, &mut sky_sections, &mut scratch.sky_queue);
        }

        // Block light pass from emissive blocks (lava, glowstone, shroomlight, portals, respawn anchor)
        for (sec_idx, sec) in chunk.sections.iter().enumerate() {
            if sec.is_empty() {
                continue;
            }
            for ly in 0..16 {
                let ry = (sec_idx << 4) | ly;
                for z in 0..16 {
                    for x in 0..16 {
                        let st = sec.get(x, ly, z);
                        let em = lut
                            .get(st as usize)
                            .map(|&p| p & 0x0F)
                            .unwrap_or_else(|| compute_block_emission_slow(st));
                        if em > 0 {
                            set_nibble(&mut block_sections, ry, x, z, em);
                            scratch
                                .block_queue
                                .push(pack_light_node(x as u8, ry as u16, z as u8, em));
                        }
                    }
                }
            }
        }
        if !scratch.block_queue.is_empty() {
            bfs_propagate(chunk, &mut block_sections, &mut scratch.block_queue);
        }
    });

    ChunkLighting {
        min_y: chunk.min_y,
        sky_sections,
        block_sections,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChunkPos;

    #[test]
    fn sky_and_block_lighting_propagate_accurately() {
        let mut chunk = WorldChunk::generate_spawn_world(ChunkPos { x: 0, z: 0 });
        chunk.set_world_block(8, -58, 8, generated_blocks::default_state::GLOWSTONE);
        // Roof block at (2, -55, 2) casting shadow beneath
        chunk.set_world_block(2, -55, 2, generated_blocks::default_state::STONE);

        let light = compute_chunk_lighting(&chunk);
        // Open sky above plaza = 15
        assert_eq!(light.get_sky(8, -50, 8), 15);
        // Deep inside solid dirt at y = -62 = 0
        assert_eq!(light.get_sky(8, -62, 8), 0);
        // Under single block roof at (2, -56, 2): horizontal BFS spills sky light 14!
        assert_eq!(light.get_sky(2, -56, 2), 14);
        // Emissive glowstone at (8, -58, 8) = 15, neighbor (9, -58, 8) = 14
        assert_eq!(light.get_block(8, -58, 8), 15);
        assert_eq!(light.get_block(9, -58, 8), 14);
    }

    #[test]
    fn lighting_getters_clamp_oob_and_handle_empty_chunks() {
        let empty = WorldChunk::new_empty_with_bounds(ChunkPos { x: 0, z: 0 }, 0, 0, true);
        let light = compute_chunk_lighting(&empty);
        assert_eq!(light.get_sky(0, -100, 0), 0);
        assert_eq!(light.get_sky(16, 0, 0), 0);
        assert_eq!(light.get_block(0, i32::MIN, 0), 0);
        assert_eq!(light.get_block(0, i32::MAX, 16), 0);
    }
}
