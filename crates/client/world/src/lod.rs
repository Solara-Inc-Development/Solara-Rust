//! Phase 39 client world optimization primitives:
//! - L1-cached `35 KB` emissive light lookup table (`fast_emissive_light`).
//! - SIMD-friendly 16-wide binary row-mask occupancy culling (`SectionOccupancy`, `512` bytes).
//! - Compact distant chunk LOD (`CompactDistantChunk`, `1 KB` per 16x16 chunk column) & minimal mesher.

use crate::mesh::{PackedVoxelVertex, SectionMesh};
use crate::{ChunkPos, ChunkSection, SECTION_SIDE, generated_blocks};
use std::sync::OnceLock;

static EMISSIVE_LUT: OnceLock<Box<[u8]>> = OnceLock::new();

#[inline]
pub fn fast_emissive_light(state_id: u32) -> u8 {
    let lut = EMISSIVE_LUT.get_or_init(|| {
        let mut table = vec![0u8; generated_blocks::TOTAL_BLOCK_STATES].into_boxed_slice();
        for (sid, slot) in table.iter_mut().enumerate() {
            *slot = compute_emissive_slow(sid as u32);
        }
        table
    });
    lut.get(state_id as usize)
        .copied()
        .unwrap_or_else(|| compute_emissive_slow(state_id))
}

fn compute_emissive_slow(state_id: u32) -> u8 {
    let Some(b) = generated_blocks::block_by_state_id(state_id) else {
        return 0;
    };
    match b.name.strip_prefix("minecraft:").unwrap_or(b.name) {
        "glowstone"
        | "lantern"
        | "sea_lantern"
        | "jack_o_lantern"
        | "shroomlight"
        | "lava"
        | "fire"
        | "beacon"
        | "campfire"
        | "ochre_froglight"
        | "verdant_froglight"
        | "pearlescent_froglight"
        | "glow_berries" => 15,
        "torch" | "wall_torch" | "end_rod" => 14,
        "crying_obsidian" | "soul_torch" | "soul_wall_torch" | "soul_lantern" | "soul_fire"
        | "soul_campfire" => 10,
        "glow_lichen" => 7,
        "amethyst_cluster" => 5,
        "magma_block" => 3,
        "redstone_torch" | "redstone_wall_torch" => {
            if generated_blocks::state_property(state_id, "lit") == Some("false") {
                0
            } else {
                7
            }
        }
        "redstone_lamp" if generated_blocks::state_property(state_id, "lit") == Some("true") => 15,
        "copper_bulb"
        | "exposed_copper_bulb"
        | "weathered_copper_bulb"
        | "oxidized_copper_bulb"
        | "waxed_copper_bulb"
        | "waxed_exposed_copper_bulb"
        | "waxed_weathered_copper_bulb"
        | "waxed_oxidized_copper_bulb"
            if generated_blocks::state_property(state_id, "lit") == Some("true") =>
        {
            15
        }
        _ => 0,
    }
}

/// Bit-packed `16x16x16` opaque occupancy mask (`256` rows x `u16` = `512` bytes, fits in L1 cache).
/// Enables SIMD-friendly 16-voxel parallel face exposure detection using bit shifts.
#[derive(Debug, Clone)]
pub struct SectionOccupancy {
    /// Indexed as `rows[(y << 4) | z]`; bit `x` is `1` when `(x, y, z)` is an opaque full cube.
    pub rows: [u16; 256],
}

impl Default for SectionOccupancy {
    fn default() -> Self {
        Self { rows: [0u16; 256] }
    }
}

impl SectionOccupancy {
    #[inline]
    pub fn from_section(section: &ChunkSection, mut is_opaque: impl FnMut(u32) -> bool) -> Self {
        let mut occ = Self::default();
        if section.is_empty() {
            return occ;
        }
        for y in 0..SECTION_SIDE {
            let y_base = y << 4;
            for z in 0..SECTION_SIDE {
                let mut mask = 0u16;
                for x in 0..SECTION_SIDE {
                    if is_opaque(section.get(x, y, z)) {
                        mask |= 1u16 << x;
                    }
                }
                occ.rows[y_base | z] = mask;
            }
        }
        occ
    }

    #[inline]
    pub fn row(&self, y: usize, z: usize) -> u16 {
        self.rows[(y << 4) | z]
    }

    /// Returns a 16-bit mask of voxels along row `(y, z)` whose `-X` face is exposed (neighbor air/non-opaque).
    #[inline]
    pub fn exposed_neg_x(&self, y: usize, z: usize) -> u16 {
        let cur = self.row(y, z);
        cur & !(cur << 1)
    }

    /// Returns a 16-bit mask of voxels along row `(y, z)` whose `+X` face is exposed.
    #[inline]
    pub fn exposed_pos_x(&self, y: usize, z: usize) -> u16 {
        let cur = self.row(y, z);
        cur & !(cur >> 1)
    }

    /// Returns a 16-bit mask of voxels along row `(y, z)` whose `-Y` face is exposed.
    #[inline]
    pub fn exposed_neg_y(&self, y: usize, z: usize, below_row: u16) -> u16 {
        let cur = self.row(y, z);
        let nb = if y > 0 { self.row(y - 1, z) } else { below_row };
        cur & !nb
    }

    /// Returns a 16-bit mask of voxels along row `(y, z)` whose `+Y` face is exposed.
    #[inline]
    pub fn exposed_pos_y(&self, y: usize, z: usize, above_row: u16) -> u16 {
        let cur = self.row(y, z);
        let nb = if y < 15 {
            self.row(y + 1, z)
        } else {
            above_row
        };
        cur & !nb
    }

    /// Returns a 16-bit mask of voxels along row `(y, z)` whose `-Z` face is exposed.
    #[inline]
    pub fn exposed_neg_z(&self, y: usize, z: usize) -> u16 {
        let cur = self.row(y, z);
        let nb = if z > 0 { self.row(y, z - 1) } else { 0 };
        cur & !nb
    }

    /// Returns a 16-bit mask of voxels along row `(y, z)` whose `+Z` face is exposed.
    #[inline]
    pub fn exposed_pos_z(&self, y: usize, z: usize) -> u16 {
        let cur = self.row(y, z);
        let nb = if z < 15 { self.row(y, z + 1) } else { 0 };
        cur & !nb
    }

    /// Fast count of total opaque blocks in this section using hardware `popcnt`.
    #[inline]
    pub fn opaque_count(&self) -> u32 {
        self.rows.iter().map(|r| r.count_ones()).sum()
    }
}

/// Ultra-compact `16x16` distant chunk column summary (`256 * u32 = 1,024` bytes per chunk).
///
/// Cell bit layout: `rel_y (9b: 0..=511) | r (5b) | g (6b) | b (5b) | sky (4b) | flags (3b)`.
#[derive(Debug, Clone)]
pub struct CompactDistantChunk {
    pub pos: ChunkPos,
    pub min_y: i32,
    pub cells: Box<[u32; 256]>,
}

impl CompactDistantChunk {
    #[inline]
    pub const fn pack_cell(rel_y: u16, rgb: [u8; 3], sky: u8, has_block: bool) -> u32 {
        let y = (rel_y as u32) & 0x1FF;
        let r = ((rgb[0] >> 3) as u32) & 0x1F;
        let g = ((rgb[1] >> 2) as u32) & 0x3F;
        let b = ((rgb[2] >> 3) as u32) & 0x1F;
        let s = (sky as u32) & 0x0F;
        let f = if has_block { 1u32 } else { 0u32 };
        y | (r << 9) | (g << 14) | (b << 20) | (s << 25) | (f << 29)
    }

    #[inline]
    pub const fn unpack_cell(packed: u32) -> (u16, [u8; 3], u8, bool) {
        let y = (packed & 0x1FF) as u16;
        let r = (((packed >> 9) & 0x1F) as u8) << 3;
        let g = (((packed >> 14) & 0x3F) as u8) << 2;
        let b = (((packed >> 20) & 0x1F) as u8) << 3;
        let sky = ((packed >> 25) & 0x0F) as u8;
        let has_block = ((packed >> 29) & 1) != 0;
        (y, [r, g, b], sky, has_block)
    }

    /// Builds a compact `1 KB` LOD column from decoded chunk sections.
    pub fn from_sections(
        pos: ChunkPos,
        min_y: i32,
        sections: &[ChunkSection],
        mut color_of: impl FnMut(u32) -> [u8; 3],
    ) -> Self {
        let mut cells = Box::new([0u32; 256]);
        let sec_count = sections.len();
        for z in 0..SECTION_SIDE {
            for x in 0..SECTION_SIDE {
                let mut found = 0u32;
                'scan: for sec_idx in (0..sec_count).rev() {
                    let sec = &sections[sec_idx];
                    if sec.is_empty() {
                        continue;
                    }
                    for ly in (0..SECTION_SIDE).rev() {
                        let st = sec.get(x, ly, z);
                        if !generated_blocks::is_air_state(st) {
                            let rel_y = (sec_idx * 16 + ly) as u16;
                            let rgb = color_of(st);
                            let sky = sec.sky_light(x, ly, z);
                            found = Self::pack_cell(rel_y, rgb, sky, true);
                            break 'scan;
                        }
                    }
                }
                cells[z * SECTION_SIDE + x] = found;
            }
        }
        Self { pos, min_y, cells }
    }

    /// Memory footprint in bytes (always `1024` for the grid cells).
    #[inline]
    pub const fn grid_bytes(&self) -> usize {
        std::mem::size_of::<[u32; 256]>()
    }

    /// Builds a simplified distant surface mesh (grouped into `4x4` macro-quads with vertical
    /// skirts between differing neighbors so sloped hills never show floating cracks).
    pub fn build_lod_mesh(&self, section_base_y: i32) -> SectionMesh {
        let mut mesh = SectionMesh {
            vertices: Vec::with_capacity(160),
            indices: Vec::with_capacity(240),
            translucent_vertices: Vec::new(),
            translucent_indices: Vec::new(),
            solid_y_range: None,
        };

        let mut grid_top = [[None::<(f32, [u8; 4], u8)>; 4]; 4];
        for (mz, row) in grid_top.iter_mut().enumerate() {
            for (mx, slot) in row.iter_mut().enumerate() {
                let mut max_y = 0u16;
                let mut has_any = false;
                let mut r_sum = 0u32;
                let mut g_sum = 0u32;
                let mut b_sum = 0u32;
                let mut sky_max = 0u8;
                let mut count = 0u32;

                for dz in 0..4usize {
                    for dx in 0..4usize {
                        let packed = self.cells[(mz * 4 + dz) * 16 + (mx * 4 + dx)];
                        let (ry, rgb, sky, ok) = Self::unpack_cell(packed);
                        if ok {
                            has_any = true;
                            max_y = max_y.max(ry);
                            r_sum += u32::from(rgb[0]);
                            g_sum += u32::from(rgb[1]);
                            b_sum += u32::from(rgb[2]);
                            sky_max = sky_max.max(sky);
                            count += 1;
                        }
                    }
                }
                if !has_any {
                    continue;
                }
                let y_top = (self.min_y + i32::from(max_y) + 1 - section_base_y) as f32;
                let y_clamped = y_top.clamp(-3.5, 59.0);
                let rgba = [
                    (r_sum / count) as u8,
                    (g_sum / count) as u8,
                    (b_sum / count) as u8,
                    255,
                ];
                let sky_sum = sky_max.saturating_mul(4).min(60);
                *slot = Some((y_clamped, rgba, sky_sum));
            }
        }

        let tile = u16::from(crate::assets::LAYER_TINTED_SOLID);
        let uvs = [[0.0, 0.0], [0.0, 16.0], [16.0, 16.0], [16.0, 0.0]];
        let mut push_quad = |pts: [[f32; 3]; 4], shade: u8, sky_sum: u8, rgba: [u8; 4]| {
            let base = mesh.vertices.len() as u32;
            for i in 0..4 {
                mesh.vertices.push(PackedVoxelVertex::pack_smooth(
                    pts[i], uvs[i], tile, false, 3, shade, sky_sum, 0, rgba,
                ));
            }
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        };

        for (mz, row) in grid_top.iter().enumerate() {
            for (mx, cell) in row.iter().enumerate() {
                let Some((y_top, rgba, sky_sum)) = *cell else {
                    continue;
                };
                let x0 = (mx * 4) as f32;
                let z0 = (mz * 4) as f32;
                // Top macro-quad
                push_quad(
                    [
                        [x0, y_top, z0],
                        [x0, y_top, z0 + 4.0],
                        [x0 + 4.0, y_top, z0 + 4.0],
                        [x0 + 4.0, y_top, z0],
                    ],
                    0,
                    sky_sum,
                    rgba,
                );
                // Emit vertical skirts downward along stepped edges (4x4 macro neighbors or chunk drop).
                let neighbor_y = |nx: isize, nz: isize| -> f32 {
                    if (0..4).contains(&nx) && (0..4).contains(&nz) {
                        grid_top[nz as usize][nx as usize]
                            .map(|(y, _, _)| y)
                            .unwrap_or(-3.5)
                    } else {
                        (y_top - 4.0).max(-3.5)
                    }
                };
                let mxi = mx as isize;
                let mzi = mz as isize;
                let y_w = neighbor_y(mxi - 1, mzi);
                if y_w < y_top {
                    push_quad(
                        [
                            [x0, y_w, z0],
                            [x0, y_w, z0 + 4.0],
                            [x0, y_top, z0 + 4.0],
                            [x0, y_top, z0],
                        ],
                        2,
                        sky_sum,
                        rgba,
                    );
                }
                let y_e = neighbor_y(mxi + 1, mzi);
                if y_e < y_top {
                    push_quad(
                        [
                            [x0 + 4.0, y_e, z0 + 4.0],
                            [x0 + 4.0, y_e, z0],
                            [x0 + 4.0, y_top, z0],
                            [x0 + 4.0, y_top, z0 + 4.0],
                        ],
                        2,
                        sky_sum,
                        rgba,
                    );
                }
                let y_n = neighbor_y(mxi, mzi - 1);
                if y_n < y_top {
                    push_quad(
                        [
                            [x0 + 4.0, y_n, z0],
                            [x0, y_n, z0],
                            [x0, y_top, z0],
                            [x0 + 4.0, y_top, z0],
                        ],
                        1,
                        sky_sum,
                        rgba,
                    );
                }
                let y_s = neighbor_y(mxi, mzi + 1);
                if y_s < y_top {
                    push_quad(
                        [
                            [x0, y_s, z0 + 4.0],
                            [x0 + 4.0, y_s, z0 + 4.0],
                            [x0 + 4.0, y_top, z0 + 4.0],
                            [x0, y_top, z0 + 4.0],
                        ],
                        1,
                        sky_sum,
                        rgba,
                    );
                }
            }
        }
        mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_occupancy_culls_interior_faces() {
        let mut sec = ChunkSection::new_air();
        let stone = generated_blocks::default_state::STONE;
        for x in 2..=5 {
            sec.set(x, 4, 4, stone);
        }
        let occ = SectionOccupancy::from_section(&sec, |st| st == stone);
        assert_eq!(occ.opaque_count(), 4);
        assert_eq!(occ.exposed_neg_x(4, 4), 1u16 << 2);
        assert_eq!(occ.exposed_pos_x(4, 4), 1u16 << 5);
        assert_eq!(occ.exposed_neg_y(4, 4, 0), 0b0011_1100);
    }

    #[test]
    fn compact_distant_chunk_uses_1kb_and_builds_macro_lod() {
        let mut sec = ChunkSection::new_air();
        let grass = generated_blocks::default_state::GRASS_BLOCK;
        for z in 0..16 {
            for x in 0..16 {
                sec.set(x, 3, z, grass);
            }
        }
        let lod = CompactDistantChunk::from_sections(ChunkPos { x: 2, z: -3 }, -64, &[sec], |_| {
            [92, 168, 72]
        });
        assert_eq!(lod.grid_bytes(), 1024);
        let mesh = lod.build_lod_mesh(-64);
        // 16 top 4x4 macro-quads + 16 outer perimeter skirt quads (0 internal skirts on flat chunk).
        assert_eq!(mesh.quad_count(), 32);
        assert_eq!(mesh.vertices.len(), 128);

        // Stepped chunk emits internal cliff skirts between higher and lower macro-cells.
        let mut stepped = ChunkSection::new_air();
        for z in 0..16 {
            for x in 0..16 {
                let h = if x < 4 { 7 } else { 3 };
                stepped.set(x, h, z, grass);
            }
        }
        let stepped_lod =
            CompactDistantChunk::from_sections(ChunkPos { x: 0, z: 0 }, -64, &[stepped], |_| {
                [92, 168, 72]
            });
        assert!(stepped_lod.build_lod_mesh(-64).quad_count() > 32);
    }

    #[test]
    fn fast_emissive_lut_matches_glowstone_and_stone() {
        assert_eq!(
            fast_emissive_light(generated_blocks::default_state::GLOWSTONE),
            15
        );
        assert_eq!(
            fast_emissive_light(generated_blocks::default_state::STONE),
            0
        );
    }
}
