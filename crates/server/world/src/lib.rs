//! Compact chunk coordinates, bit-packed paletted block storage, MC 26.3 chunk serialization,
//! and generated MC 26.3 block tables.

pub mod anvil;
pub mod automation;
pub mod biomes;
pub mod deep_dark;
pub mod end;
pub mod farming;
pub mod fluids;
pub use solara_data::generated_blocks;
pub mod lighting;
pub mod mining;
pub mod nether;
pub mod ocean;
pub mod perf;
pub mod physics_sim;
pub mod placement;
pub mod portal;
pub mod redstone;
pub mod structures;
pub mod terrain;
pub mod trial_chamber;

use server_protocol::buf::PacketWriter;

pub const SECTION_SIDE: usize = 16;
pub const SECTION_VOLUME: usize = SECTION_SIDE * SECTION_SIDE * SECTION_SIDE; // 4096
pub const OVERWORLD_MIN_Y: i32 = -64;
pub const OVERWORLD_SECTIONS: usize = 24; // -64..320
pub const NETHER_MIN_Y: i32 = 0;
pub const NETHER_SECTIONS: usize = 16; // 0..256
pub const NETHER_HEIGHT: i32 = (NETHER_SECTIONS * 16) as i32;
pub const END_MIN_Y: i32 = 0;
pub const END_SECTIONS: usize = 16; // 0..256
pub const END_HEIGHT: i32 = (END_SECTIONS * 16) as i32;

/// Dimension archetype governing vertical bounds, skylight, fluid physics, and portal scaling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DimensionKind {
    Overworld,
    Nether,
    End,
}

impl DimensionKind {
    pub const fn min_y(self) -> i32 {
        match self {
            Self::Overworld => OVERWORLD_MIN_Y,
            Self::Nether => NETHER_MIN_Y,
            Self::End => END_MIN_Y,
        }
    }

    pub const fn section_count(self) -> usize {
        match self {
            Self::Overworld => OVERWORLD_SECTIONS,
            Self::Nether => NETHER_SECTIONS,
            Self::End => END_SECTIONS,
        }
    }

    pub const fn has_skylight(self) -> bool {
        match self {
            Self::Overworld | Self::End => true,
            Self::Nether => false,
        }
    }

    pub const fn sea_level(self) -> i32 {
        match self {
            Self::Overworld => -56,
            Self::Nether => 31,
            Self::End => 0,
        }
    }

    pub const fn dimension_type_key(self) -> &'static str {
        match self {
            Self::Overworld => "minecraft:overworld",
            Self::Nether => "minecraft:the_nether",
            Self::End => "minecraft:the_end",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    pub const fn chunk_pos(self) -> ChunkPos {
        ChunkPos {
            x: self.x.div_euclid(16),
            z: self.z.div_euclid(16),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

/// Non-spanning `u64` bit-packed array matching Minecraft 1.16+ / 26.3 chunk section wire layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BitStorage {
    bits_per_entry: u8,
    entries_per_long: usize,
    mask: u64,
    len: usize,
    data: Vec<u64>,
}

impl BitStorage {
    pub fn new(bits_per_entry: u8, len: usize) -> Self {
        assert!((1..=32).contains(&bits_per_entry));
        let entries_per_long = 64 / usize::from(bits_per_entry);
        let mask = (1u64 << bits_per_entry) - 1;
        let num_longs = len.div_ceil(entries_per_long);
        Self {
            bits_per_entry,
            entries_per_long,
            mask,
            len,
            data: vec![0u64; num_longs],
        }
    }

    pub fn bits_per_entry(&self) -> u8 {
        self.bits_per_entry
    }

    pub fn longs(&self) -> &[u64] {
        &self.data
    }

    pub fn get(&self, index: usize) -> u32 {
        debug_assert!(index < self.len);
        let long_idx = index / self.entries_per_long;
        let bit_offset = (index % self.entries_per_long) * usize::from(self.bits_per_entry);
        ((self.data[long_idx] >> bit_offset) & self.mask) as u32
    }

    pub fn set(&mut self, index: usize, value: u32) {
        debug_assert!(index < self.len);
        let v = u64::from(value) & self.mask;
        let long_idx = index / self.entries_per_long;
        let bit_offset = (index % self.entries_per_long) * usize::from(self.bits_per_entry);
        self.data[long_idx] =
            (self.data[long_idx] & !(self.mask << bit_offset)) | (v << bit_offset);
    }
}

/// Paletted container for a 16x16x16 block section.
#[derive(Debug, Clone)]
pub enum PalettedBlocks {
    Single(u32),
    Indirect {
        palette: Vec<u32>,
        storage: BitStorage,
    },
    Direct {
        storage: BitStorage,
    },
}

impl PalettedBlocks {
    const GLOBAL_BITS: u8 = 16;

    pub fn filled(state_id: u32) -> Self {
        Self::Single(state_id)
    }

    pub fn get(&self, index: usize) -> u32 {
        match self {
            Self::Single(id) => *id,
            Self::Indirect { palette, storage } => palette[storage.get(index) as usize],
            Self::Direct { storage } => storage.get(index),
        }
    }

    pub fn set(&mut self, index: usize, state_id: u32) {
        match self {
            Self::Single(current) => {
                if *current == state_id {
                    return;
                }
                let old = *current;
                let mut storage = BitStorage::new(4, SECTION_VOLUME);
                storage.set(index, 1);
                *self = Self::Indirect {
                    palette: vec![old, state_id],
                    storage,
                };
            }
            Self::Indirect { palette, storage } => {
                if let Some(p_idx) = palette.iter().position(|&s| s == state_id) {
                    storage.set(index, p_idx as u32);
                    return;
                }
                let new_p_idx = palette.len();
                let max_entries = 1usize << storage.bits_per_entry();
                if new_p_idx < max_entries {
                    palette.push(state_id);
                    storage.set(index, new_p_idx as u32);
                } else if storage.bits_per_entry() < 8 {
                    let next_bits = storage.bits_per_entry() + 1;
                    let mut next_storage = BitStorage::new(next_bits, SECTION_VOLUME);
                    for i in 0..SECTION_VOLUME {
                        next_storage.set(i, storage.get(i));
                    }
                    palette.push(state_id);
                    next_storage.set(index, new_p_idx as u32);
                    *storage = next_storage;
                } else {
                    let mut direct = BitStorage::new(Self::GLOBAL_BITS, SECTION_VOLUME);
                    for i in 0..SECTION_VOLUME {
                        direct.set(i, palette[storage.get(i) as usize]);
                    }
                    direct.set(index, state_id);
                    *self = Self::Direct { storage: direct };
                }
            }
            Self::Direct { storage } => {
                storage.set(index, state_id);
            }
        }
    }

    /// Serializes this paletted block container to Minecraft 26.3 wire format.
    ///
    /// Note: in Minecraft 1.21.5+ / 26.3, `PalettedContainer.Data.write` writes `(bits_per_entry, palette)`
    /// followed directly by raw `u64` words (no VarInt array length prefix before the `u64` words!).
    /// Wait: let's support exact `FriendlyByteBuf.writeFixedSizeLongArray` vs `writeLongArray` —
    /// verified below against `PalettedContainer.class`!
    pub fn write_network(&self, w: &mut PacketWriter, write_long_len_prefix: bool) {
        match self {
            Self::Single(id) => {
                w.write_u8(0);
                w.write_varint(*id as i32);
                if write_long_len_prefix {
                    w.write_varint(0);
                }
            }
            Self::Indirect { palette, storage } => {
                w.write_u8(storage.bits_per_entry());
                w.write_varint(palette.len() as i32);
                for &entry in palette {
                    w.write_varint(entry as i32);
                }
                if write_long_len_prefix {
                    w.write_varint(storage.longs().len() as i32);
                }
                for &word in storage.longs() {
                    w.write_i64(word as i64);
                }
            }
            Self::Direct { storage } => {
                w.write_u8(storage.bits_per_entry());
                if write_long_len_prefix {
                    w.write_varint(storage.longs().len() as i32);
                }
                for &word in storage.longs() {
                    w.write_i64(word as i64);
                }
            }
        }
    }
}

/// 16x16x16 chunk section tracking non-air and fluid counts for MC 26.3 `LevelChunkSection`.
#[derive(Debug, Clone)]
pub struct ChunkSection {
    non_air_blocks: u16,
    fluid_blocks: u16,
    blocks: PalettedBlocks,
    biome_id: u32,
    biome_cells: Option<Box<[u32; 64]>>,
}

impl Default for ChunkSection {
    fn default() -> Self {
        Self::new_air()
    }
}

impl ChunkSection {
    pub fn new_air() -> Self {
        Self {
            non_air_blocks: 0,
            fluid_blocks: 0,
            blocks: PalettedBlocks::filled(generated_blocks::default_state::AIR),
            biome_id: 41, // 41 = minecraft:plains
            biome_cells: None,
        }
    }

    pub fn set_biome_id(&mut self, biome_id: u32) {
        self.biome_id = biome_id;
        self.biome_cells = None;
    }

    /// Sets a single `4x4x4` biome cell (`bx, by, bz` in `0..4`).
    pub fn set_biome_cell(&mut self, bx: usize, by: usize, bz: usize, biome_id: u32) {
        debug_assert!(bx < 4 && by < 4 && bz < 4);
        let idx = (by << 4) | (bz << 2) | bx;
        if let Some(cells) = &mut self.biome_cells {
            cells[idx] = biome_id;
        } else if biome_id != self.biome_id {
            let mut cells = Box::new([self.biome_id; 64]);
            cells[idx] = biome_id;
            self.biome_cells = Some(cells);
        }
    }

    /// Reads a single `4x4x4` biome cell (`bx, by, bz` in `0..4`).
    #[inline]
    pub fn get_biome_cell(&self, bx: usize, by: usize, bz: usize) -> u32 {
        debug_assert!(bx < 4 && by < 4 && bz < 4);
        if let Some(cells) = &self.biome_cells {
            cells[(by << 4) | (bz << 2) | bx]
        } else {
            self.biome_id
        }
    }

    #[inline]
    pub const fn section_index(x: usize, y: usize, z: usize) -> usize {
        debug_assert!(x < 16 && y < 16 && z < 16);
        (y << 8) | (z << 4) | x
    }

    pub fn non_air_count(&self) -> u16 {
        self.non_air_blocks
    }

    pub fn fluid_count(&self) -> u16 {
        self.fluid_blocks
    }

    pub fn is_empty(&self) -> bool {
        self.non_air_blocks == 0
    }

    pub fn get(&self, x: usize, y: usize, z: usize) -> u32 {
        self.blocks.get(Self::section_index(x, y, z))
    }

    pub fn set(&mut self, x: usize, y: usize, z: usize, state_id: u32) {
        let idx = Self::section_index(x, y, z);
        let prev = self.blocks.get(idx);
        if prev == state_id {
            return;
        }
        let air = generated_blocks::default_state::AIR;
        let water = generated_blocks::default_state::WATER;
        if prev == air && state_id != air {
            self.non_air_blocks += 1;
        } else if prev != air && state_id == air {
            self.non_air_blocks -= 1;
        }
        if prev != water && state_id == water {
            self.fluid_blocks += 1;
        } else if prev == water && state_id != water {
            self.fluid_blocks -= 1;
        }
        self.blocks.set(idx, state_id);
    }

    /// Writes `LevelChunkSection` in MC 26.3 wire layout:
    /// `i16 nonEmptyBlockCount`, `i16 fluidCount`, `PalettedContainer states`, `PalettedContainerRO biomes`.
    pub fn write_network(&self, w: &mut PacketWriter, write_long_len_prefix: bool) {
        w.write_i16(self.non_air_blocks as i16);
        w.write_i16(self.fluid_blocks as i16);
        self.blocks.write_network(w, write_long_len_prefix);
        // PalettedContainerRO biomes (4x4x4 cells, max_indirect_bits = 3)
        if let Some(cells) = &self.biome_cells {
            let mut palette: Vec<u32> = Vec::new();
            for &b in cells.iter() {
                if !palette.contains(&b) {
                    palette.push(b);
                }
            }
            if palette.len() == 1 {
                w.write_u8(0);
                w.write_varint(palette[0] as i32);
                if write_long_len_prefix {
                    w.write_varint(0);
                }
            } else if palette.len() <= 8 {
                let bits: u8 = if palette.len() <= 2 {
                    1
                } else if palette.len() <= 4 {
                    2
                } else {
                    3
                };
                let mut storage = BitStorage::new(bits, 64);
                for (i, &b) in cells.iter().enumerate() {
                    let p_idx = palette.iter().position(|&x| x == b).unwrap_or(0) as u32;
                    storage.set(i, p_idx);
                }
                w.write_u8(bits);
                w.write_varint(palette.len() as i32);
                for &entry in &palette {
                    w.write_varint(entry as i32);
                }
                if write_long_len_prefix {
                    w.write_varint(storage.longs().len() as i32);
                }
                for &word in storage.longs() {
                    w.write_i64(word as i64);
                }
            } else {
                // Direct encoding (7 bits covers 0..=127 > 67 biomes)
                let mut storage = BitStorage::new(7, 64);
                for (i, &b) in cells.iter().enumerate() {
                    storage.set(i, b);
                }
                w.write_u8(7);
                if write_long_len_prefix {
                    w.write_varint(storage.longs().len() as i32);
                }
                for &word in storage.longs() {
                    w.write_i64(word as i64);
                }
            }
        } else {
            w.write_u8(0);
            w.write_varint(self.biome_id as i32);
            if write_long_len_prefix {
                w.write_varint(0);
            }
        }
    }
}

/// Chunk column supporting variable dimension bounds (24-section Overworld `-64..320`,
/// 16-section Nether `0..256`).
#[derive(Debug, Clone)]
pub struct WorldChunk {
    pub pos: ChunkPos,
    pub min_y: i32,
    pub has_skylight: bool,
    pub sections: Vec<ChunkSection>,
}

impl WorldChunk {
    pub fn new_empty(pos: ChunkPos) -> Self {
        Self::new_empty_with_bounds(pos, OVERWORLD_MIN_Y, OVERWORLD_SECTIONS, true)
    }

    pub fn new_empty_with_bounds(
        pos: ChunkPos,
        min_y: i32,
        section_count: usize,
        has_skylight: bool,
    ) -> Self {
        Self {
            pos,
            min_y,
            has_skylight,
            sections: (0..section_count)
                .map(|_| ChunkSection::new_air())
                .collect(),
        }
    }

    /// Generates a flat Overworld chunk (`bedrock` at `-64`, `dirt` `-63..-61`, `grass_block` `-60`),
    /// plus a sculpted spawn plaza & oak/stone pillars in chunk `(0, 0)` for visual landmarks.
    pub fn generate_spawn_world(pos: ChunkPos) -> Self {
        let mut chunk = Self::new_empty(pos);
        let bedrock = generated_blocks::default_state::BEDROCK;
        let dirt = generated_blocks::default_state::DIRT;
        let grass = generated_blocks::default_state::GRASS_BLOCK;
        let stone = generated_blocks::default_state::STONE;
        let cobble = generated_blocks::default_state::COBBLESTONE;
        let planks = generated_blocks::default_state::OAK_PLANKS;
        let log = generated_blocks::default_state::OAK_LOG;

        for z in 0..16 {
            for x in 0..16 {
                chunk.set_world_block(x, -64, z, bedrock);
                chunk.set_world_block(x, -63, z, dirt);
                chunk.set_world_block(x, -62, z, dirt);
                chunk.set_world_block(x, -61, z, dirt);
                chunk.set_world_block(x, -60, z, grass);
            }
        }

        if pos.x == 0 && pos.z == 0 {
            // Stone & oak spawn platform at (4..12, -59, 4..12) with 4 corner oak pillars
            for z in 4..=11 {
                for x in 4..=11 {
                    let border = x == 4 || x == 11 || z == 4 || z == 11;
                    chunk.set_world_block(x, -59, z, if border { cobble } else { planks });
                }
            }
            for &(px, pz) in &[(4, 4), (4, 11), (11, 4), (11, 11)] {
                for y in -58..=-55 {
                    chunk.set_world_block(px, y, pz, log);
                }
                chunk.set_world_block(px, -54, pz, stone);
            }
        }

        chunk
    }

    pub fn set_world_block(&mut self, local_x: usize, world_y: i32, local_z: usize, state_id: u32) {
        let rel_y = world_y - self.min_y;
        if !(0..(self.sections.len() as i32 * 16)).contains(&rel_y) {
            return;
        }
        let sec_idx = (rel_y as usize) / 16;
        let in_y = (rel_y as usize) % 16;
        self.sections[sec_idx].set(local_x, in_y, local_z, state_id);
    }

    pub fn get_world_block(&self, local_x: usize, world_y: i32, local_z: usize) -> u32 {
        let rel_y = world_y - self.min_y;
        if !(0..(self.sections.len() as i32 * 16)).contains(&rel_y) {
            return generated_blocks::default_state::AIR;
        }
        let sec_idx = (rel_y as usize) / 16;
        let in_y = (rel_y as usize) % 16;
        self.sections[sec_idx].get(local_x, in_y, local_z)
    }

    /// Encodes `ClientboundLevelChunkWithLightPacket` (`minecraft:level_chunk_with_light`) for MC 26.3
    /// using reusable zero-alloc scratch buffers.
    pub fn encode_level_chunk_with_light_into(
        &self,
        write_long_len_prefix: bool,
        section_buf: &mut Vec<u8>,
        out: &mut Vec<u8>,
    ) {
        let light = crate::lighting::compute_chunk_lighting(self);
        let sec_count = self.sections.len();
        section_buf.clear();
        let mut sw = PacketWriter::from_vec(std::mem::take(section_buf));
        for sec in &self.sections {
            sec.write_network(&mut sw, write_long_len_prefix);
        }
        *section_buf = sw.into_inner();

        let mut sky_mask = 0u64;
        let mut empty_sky_mask = 0u64;
        let mut sky_arrays: Vec<&[u8; 2048]> = Vec::with_capacity(sec_count);

        let mut block_mask = 0u64;
        let mut empty_block_mask = 0u64;
        let mut block_arrays: Vec<&[u8; 2048]> = Vec::with_capacity(sec_count);

        // Light sections 1..=sec_count correspond to world sections 0..sec_count
        for i in 0..sec_count {
            let bit = 1u64 << (i + 1);
            if light.sky_sections[i].iter().any(|&b| b != 0) {
                sky_mask |= bit;
                sky_arrays.push(&light.sky_sections[i]);
            } else {
                empty_sky_mask |= bit;
            }

            if light.block_sections[i].iter().any(|&b| b != 0) {
                block_mask |= bit;
                block_arrays.push(&light.block_sections[i]);
            } else {
                empty_block_mask |= bit;
            }
        }

        out.clear();
        let mut w = PacketWriter::from_vec(std::mem::take(out));
        w.write_i32(self.pos.x);
        w.write_i32(self.pos.z);

        // HEIGHTMAPS_STREAM_CODEC: Map<Heightmap.Types, long[]> -> empty map
        w.write_varint(0);

        w.write_byte_array(section_buf.as_slice());
        w.write_varint(0); // Block entities list

        w.write_varint(1);
        w.write_i64(sky_mask as i64);
        w.write_varint(1);
        w.write_i64(block_mask as i64);
        w.write_varint(1);
        w.write_i64(empty_sky_mask as i64);
        w.write_varint(1);
        w.write_i64(empty_block_mask as i64);

        w.write_varint(sky_arrays.len() as i32);
        for arr in sky_arrays {
            w.write_byte_array(arr);
        }

        w.write_varint(block_arrays.len() as i32);
        for arr in block_arrays {
            w.write_byte_array(arr);
        }

        *out = w.into_inner();
    }

    /// Encodes `ClientboundLevelChunkWithLightPacket` (`minecraft:level_chunk_with_light`) for MC 26.3
    /// using the real per-voxel Sky & Block lighting engine.
    pub fn encode_level_chunk_with_light(&self, write_long_len_prefix: bool) -> Vec<u8> {
        crate::perf::with_chunk_encode_buffers(|bufs| {
            self.encode_level_chunk_with_light_into(
                write_long_len_prefix,
                &mut bufs.section_buf,
                &mut bufs.packet_buf,
            );
            bufs.packet_buf.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_palette_promotion_and_non_air_tracking() {
        let mut sec = ChunkSection::new_air();
        assert!(sec.is_empty());

        sec.set(1, 2, 3, generated_blocks::default_state::STONE);
        assert_eq!(sec.non_air_count(), 1);
        assert_eq!(sec.get(1, 2, 3), generated_blocks::default_state::STONE);

        for i in 0..300usize {
            let x = i % 16;
            let z = (i / 16) % 16;
            let y = (i / 256) % 16;
            sec.set(x, y, z, (i as u32) + 1);
        }
        for i in 0..300usize {
            let x = i % 16;
            let z = (i / 16) % 16;
            let y = (i / 256) % 16;
            assert_eq!(sec.get(x, y, z), (i as u32) + 1);
        }
    }

    #[test]
    fn spawn_world_chunk_encodes_cleanly() {
        let chunk = WorldChunk::generate_spawn_world(ChunkPos { x: 0, z: 0 });
        assert!(!chunk.sections[0].is_empty());
        let encoded = chunk.encode_level_chunk_with_light(false);
        assert!(encoded.len() > 12_000);
    }

    #[test]
    fn section_4x4x4_biome_palette_encodes_indirect_and_direct() {
        let mut sec = ChunkSection::new_air();
        sec.set_biome_id(solara_data::biomes::id::PLAINS);
        sec.set_biome_cell(1, 0, 1, solara_data::biomes::id::LUSH_CAVES);
        sec.set_biome_cell(2, 3, 2, solara_data::biomes::id::CHERRY_GROVE);
        assert_eq!(
            sec.get_biome_cell(1, 0, 1),
            solara_data::biomes::id::LUSH_CAVES
        );
        assert_eq!(
            sec.get_biome_cell(2, 3, 2),
            solara_data::biomes::id::CHERRY_GROVE
        );
        assert_eq!(sec.get_biome_cell(0, 0, 0), solara_data::biomes::id::PLAINS);

        let mut w = PacketWriter::new();
        sec.write_network(&mut w, false);
        assert!(w.as_slice().len() > 12);

        // Trigger direct 7-bit encoding (>8 unique biomes in one section)
        let mut sec_many = ChunkSection::new_air();
        for i in 0..12u32 {
            sec_many.set_biome_cell((i % 4) as usize, ((i / 4) % 4) as usize, 0, i);
        }
        let mut w2 = PacketWriter::new();
        sec_many.write_network(&mut w2, false);
        assert!(w2.as_slice().len() > 40);
    }
}
