//! Standard Minecraft Anvil (`.mca`) region file reader and writer (`32x32` chunks per region).

use crate::{
    BitStorage, ChunkPos, ChunkSection, OVERWORLD_MIN_Y, OVERWORLD_SECTIONS, PalettedBlocks,
    SECTION_VOLUME, WorldChunk, generated_blocks,
};
use flate2::Compression;
use flate2::read::{GzDecoder, ZlibDecoder};
use flate2::write::ZlibEncoder;
use server_protocol::buf::{PacketReader, PacketWriter};
use server_protocol::nbt::{NbtTag, read_named_nbt, try_write_named_nbt};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;

const SECTOR_BYTES: usize = 4096;
const HEADER_SECTORS: usize = 2; // 4 KiB locations + 4 KiB timestamps
const COMPRESSION_GZIP: u8 = 1;
const COMPRESSION_ZLIB: u8 = 2;
const COMPRESSION_NONE: u8 = 3;
const ANVIL_DATA_VERSION: i32 = 5141; // MC 26.4.1 version.json world_version
const MAX_CHUNK_NBT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum AnvilError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("protocol/NBT decode error: {0}")]
    Protocol(#[from] server_protocol::ProtocolError),
    #[error("corrupt Anvil region file: {0}")]
    CorruptRegion(String),
}

pub fn region_coords(pos: ChunkPos) -> (i32, i32) {
    (pos.x.div_euclid(32), pos.z.div_euclid(32))
}

pub fn region_file_path(region_dir: &Path, rx: i32, rz: i32) -> PathBuf {
    region_dir.join(format!("r.{rx}.{rz}.mca"))
}

fn chunk_slot_index(pos: ChunkPos) -> usize {
    let lx = pos.x.rem_euclid(32) as usize;
    let lz = pos.z.rem_euclid(32) as usize;
    lx + lz * 32
}

/// Encodes a `WorldChunk` into an uncompressed Anvil Level Root NBT compound.
pub fn chunk_to_nbt(chunk: &WorldChunk) -> NbtTag {
    chunk_to_nbt_with_block_entities(chunk, &[])
}

/// Encodes a `WorldChunk` plus optional `block_entities` NBT compounds into an Anvil Level Root NBT.
pub fn chunk_to_nbt_with_block_entities(chunk: &WorldChunk, block_entities: &[NbtTag]) -> NbtTag {
    let mut section_tags = Vec::new();

    for (sec_idx, sec) in chunk.sections.iter().enumerate() {
        let base_biome = sec.get_biome_cell(0, 0, 0);
        let has_varied_biomes = (0..64).any(|i| {
            let bx = i & 3;
            let bz = (i >> 2) & 3;
            let by = i >> 4;
            sec.get_biome_cell(bx, by, bz) != base_biome
        });
        if sec.is_empty() && !has_varied_biomes && base_biome == solara_data::biomes::id::PLAINS {
            continue;
        }
        let section_y = ((chunk.min_y / 16) + sec_idx as i32) as i8;

        // Collect unique block state IDs in this section
        let mut state_to_idx: HashMap<u32, u32> = HashMap::new();
        let mut palette_states: Vec<u32> = Vec::new();
        for y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    let st = sec.get(x, y, z);
                    state_to_idx.entry(st).or_insert_with(|| {
                        let idx = palette_states.len() as u32;
                        palette_states.push(st);
                        idx
                    });
                }
            }
        }

        let palette_nbt: Vec<NbtTag> = palette_states
            .iter()
            .map(|&st| {
                // Store canonical block Name, Vanilla Properties compound, and exact SolaraStateId
                // so both Vanilla tools and lossless Solara reloads agree completely.
                let name = generated_blocks::block_by_state_id(st)
                    .map(|b| b.name)
                    .unwrap_or("minecraft:air");
                let mut entry = vec![("Name".into(), NbtTag::String(name.to_owned()))];
                let mut props_buf = [("", ""); 16];
                let prop_count = generated_blocks::state_properties_buf(st, &mut props_buf);
                if prop_count > 0 {
                    let props = props_buf[..prop_count]
                        .iter()
                        .map(|&(k, v)| (k.to_owned(), NbtTag::String(v.to_owned())))
                        .collect();
                    entry.push(("Properties".into(), NbtTag::Compound(props)));
                }
                entry.push(("SolaraStateId".into(), NbtTag::Int(st as i32)));
                NbtTag::Compound(entry)
            })
            .collect();

        let mut block_states_fields = vec![("palette".into(), NbtTag::List(palette_nbt))];

        if palette_states.len() > 1 {
            let bits = (usize::BITS - (palette_states.len() - 1).leading_zeros()).max(4) as u8;
            let mut storage = BitStorage::new(bits, SECTION_VOLUME);
            for i in 0..SECTION_VOLUME {
                let x = i & 0xF;
                let z = (i >> 4) & 0xF;
                let y = i >> 8;
                let st = sec.get(x, y, z);
                storage.set(i, state_to_idx[&st]);
            }
            let longs: Vec<i64> = storage.longs().iter().map(|&w| w as i64).collect();
            block_states_fields.push(("data".into(), NbtTag::LongArray(longs)));
        }

        // Encode 4x4x4 biomes palette + optional packed data array.
        let mut biome_to_idx: HashMap<u32, u32> = HashMap::new();
        let mut biome_palette: Vec<u32> = Vec::new();
        for i in 0..64 {
            let bx = i & 3;
            let bz = (i >> 2) & 3;
            let by = i >> 4;
            let bid = sec.get_biome_cell(bx, by, bz);
            biome_to_idx.entry(bid).or_insert_with(|| {
                let idx = biome_palette.len() as u32;
                biome_palette.push(bid);
                idx
            });
        }
        let biome_palette_nbt: Vec<NbtTag> = biome_palette
            .iter()
            .map(|&bid| NbtTag::String(solara_data::biomes::biome_name_by_id(bid).to_owned()))
            .collect();
        let mut biomes_fields = vec![("palette".into(), NbtTag::List(biome_palette_nbt))];
        if biome_palette.len() > 1 {
            let bits = (usize::BITS - (biome_palette.len() - 1).leading_zeros()).max(1) as u8;
            let mut bstorage = BitStorage::new(bits, 64);
            for i in 0..64 {
                let bx = i & 3;
                let bz = (i >> 2) & 3;
                let by = i >> 4;
                let bid = sec.get_biome_cell(bx, by, bz);
                bstorage.set(i, biome_to_idx[&bid]);
            }
            let longs: Vec<i64> = bstorage.longs().iter().map(|&w| w as i64).collect();
            biomes_fields.push(("data".into(), NbtTag::LongArray(longs)));
        }

        section_tags.push(NbtTag::Compound(vec![
            ("Y".into(), NbtTag::Byte(section_y)),
            ("block_states".into(), NbtTag::Compound(block_states_fields)),
            ("biomes".into(), NbtTag::Compound(biomes_fields)),
        ]));
    }

    let mut root_fields = vec![
        ("DataVersion".into(), NbtTag::Int(ANVIL_DATA_VERSION)),
        ("xPos".into(), NbtTag::Int(chunk.pos.x)),
        ("yPos".into(), NbtTag::Int(chunk.min_y / 16)),
        ("zPos".into(), NbtTag::Int(chunk.pos.z)),
        ("Status".into(), NbtTag::String("minecraft:full".into())),
        ("sections".into(), NbtTag::List(section_tags)),
    ];
    if !block_entities.is_empty() {
        root_fields.push((
            "block_entities".into(),
            NbtTag::List(block_entities.to_vec()),
        ));
    }
    NbtTag::Compound(root_fields)
}

/// Extracts persisted `block_entities` compounds from an Anvil chunk root NBT compound.
pub fn read_block_entities_from_nbt(root: &NbtTag) -> Vec<NbtTag> {
    match root.get("block_entities") {
        Some(NbtTag::List(items)) => items.clone(),
        _ => Vec::new(),
    }
}

/// Reconstructs a `WorldChunk` from an Anvil Level Root NBT compound using Overworld bounds.
pub fn chunk_from_nbt(root: &NbtTag) -> Result<WorldChunk, AnvilError> {
    chunk_from_nbt_with_bounds(root, OVERWORLD_MIN_Y, OVERWORLD_SECTIONS, true)
}

/// Reconstructs a `WorldChunk` from an Anvil Level Root NBT compound with explicit dimension bounds.
pub fn chunk_from_nbt_with_bounds(
    root: &NbtTag,
    min_y: i32,
    section_count: usize,
    has_skylight: bool,
) -> Result<WorldChunk, AnvilError> {
    let cx = match root.get("xPos") {
        Some(NbtTag::Int(v)) => *v,
        _ => return Err(AnvilError::CorruptRegion("missing xPos Int".into())),
    };
    let cz = match root.get("zPos") {
        Some(NbtTag::Int(v)) => *v,
        _ => return Err(AnvilError::CorruptRegion("missing zPos Int".into())),
    };

    let mut chunk = WorldChunk::new_empty_with_bounds(
        ChunkPos { x: cx, z: cz },
        min_y,
        section_count,
        has_skylight,
    );

    let Some(NbtTag::List(sections)) = root.get("sections") else {
        return Ok(chunk);
    };

    for sec_tag in sections {
        let Some(NbtTag::Byte(sec_y)) = sec_tag.get("Y") else {
            continue;
        };
        let sec_idx_i32 = i32::from(*sec_y) - (min_y / 16);
        if !(0..section_count as i32).contains(&sec_idx_i32) {
            continue;
        }
        let sec_idx = sec_idx_i32 as usize;

        if let Some(bs_tag) = sec_tag.get("block_states")
            && let Some(NbtTag::List(palette_list)) = bs_tag.get("palette")
            && !palette_list.is_empty()
        {
            let mut palette_ids = Vec::with_capacity(palette_list.len());
            for entry in palette_list {
                if let Some(NbtTag::Int(exact_id)) = entry.get("SolaraStateId")
                    && let Ok(st) = u32::try_from(*exact_id)
                    && generated_blocks::block_by_state_id(st).is_some()
                {
                    palette_ids.push(st);
                } else if let Some(NbtTag::String(name)) = entry.get("Name") {
                    let mut st = generated_blocks::default_state_by_name(name).unwrap_or(0);
                    if let Some(NbtTag::Compound(props)) = entry.get("Properties") {
                        for (pk, pv) in props {
                            if let NbtTag::String(val) = pv
                                && let Some(updated) =
                                    generated_blocks::with_state_property(st, pk, val)
                            {
                                st = updated;
                            }
                        }
                    }
                    palette_ids.push(st);
                } else {
                    palette_ids.push(0);
                }
            }

            if palette_ids.len() == 1 {
                let st = palette_ids[0];
                if st != generated_blocks::default_state::AIR {
                    for y in 0..16 {
                        for z in 0..16 {
                            for x in 0..16 {
                                chunk.sections[sec_idx].set(x, y, z, st);
                            }
                        }
                    }
                }
            } else if let Some(NbtTag::LongArray(longs)) = bs_tag.get("data") {
                let bits = (usize::BITS - (palette_ids.len() - 1).leading_zeros()).max(4) as usize;
                let entries_per_long = 64 / bits;
                let mask = (1u64 << bits) - 1;
                let mut section = ChunkSection::new_air();
                for i in 0..SECTION_VOLUME {
                    let long_idx = i / entries_per_long;
                    let bit_off = (i % entries_per_long) * bits;
                    if let Some(&word) = longs.get(long_idx) {
                        let p_idx = (((word as u64) >> bit_off) & mask) as usize;
                        let st = palette_ids.get(p_idx).copied().unwrap_or(0);
                        if st != generated_blocks::default_state::AIR {
                            section.set(i & 0xF, i >> 8, (i >> 4) & 0xF, st);
                        }
                    }
                }
                let _ = PalettedBlocks::filled(0); // keep import clean
                chunk.sections[sec_idx] = section;
            }
        }

        // Restore 4x4x4 biomes AFTER block_states so replacing the section never clears them.
        if let Some(biomes_tag) = sec_tag.get("biomes")
            && let Some(NbtTag::List(b_palette)) = biomes_tag.get("palette")
            && !b_palette.is_empty()
        {
            let b_ids: Vec<u32> = b_palette
                .iter()
                .map(|entry| match entry {
                    NbtTag::String(k) => solara_data::biomes::biome_by_key(k)
                        .map(|d| d.id)
                        .unwrap_or(solara_data::biomes::id::PLAINS),
                    _ => solara_data::biomes::id::PLAINS,
                })
                .collect();
            if b_ids.len() == 1 {
                chunk.sections[sec_idx].set_biome_id(b_ids[0]);
            } else if let Some(NbtTag::LongArray(longs)) = biomes_tag.get("data") {
                let bits = (usize::BITS - (b_ids.len() - 1).leading_zeros()).max(1) as usize;
                let entries_per_long = 64 / bits;
                let mask = (1u64 << bits) - 1;
                for i in 0..64 {
                    let long_idx = i / entries_per_long;
                    let bit_off = (i % entries_per_long) * bits;
                    if let Some(&word) = longs.get(long_idx) {
                        let p_idx = (((word as u64) >> bit_off) & mask) as usize;
                        let bid = b_ids
                            .get(p_idx)
                            .copied()
                            .unwrap_or(solara_data::biomes::id::PLAINS);
                        chunk.sections[sec_idx].set_biome_cell(i & 3, i >> 4, (i >> 2) & 3, bid);
                    }
                }
            }
        }
    }

    Ok(chunk)
}

/// In-memory Anvil `.mca` region container (`32x32` compressed chunk payloads) with atomic disk save.
#[derive(Debug, Clone)]
pub struct AnvilRegion {
    compressed_chunks: Vec<Option<(u32, Vec<u8>)>>,
}

impl Default for AnvilRegion {
    fn default() -> Self {
        Self::new_empty()
    }
}

impl AnvilRegion {
    pub fn new_empty() -> Self {
        Self {
            compressed_chunks: vec![None; 1024],
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, AnvilError> {
        if bytes.is_empty() {
            return Ok(Self::new_empty());
        }
        if bytes.len() < HEADER_SECTORS * SECTOR_BYTES {
            return Err(AnvilError::CorruptRegion(
                "region file shorter than 8 KiB header".into(),
            ));
        }

        let mut compressed_chunks = vec![None; 1024];
        for (slot, slot_entry) in compressed_chunks.iter_mut().enumerate() {
            let loc_off = slot * 4;
            let entry = u32::from_be_bytes([
                bytes[loc_off],
                bytes[loc_off + 1],
                bytes[loc_off + 2],
                bytes[loc_off + 3],
            ]);
            let sector_offset = (entry >> 8) as usize;
            let sector_count = (entry & 0xFF) as usize;
            if sector_offset == 0 && sector_count == 0 {
                continue;
            }
            if sector_offset < HEADER_SECTORS || sector_count == 0 {
                return Err(AnvilError::CorruptRegion(
                    "sector offset points into region header or has zero count".into(),
                ));
            }

            let ts_off = SECTOR_BYTES + slot * 4;
            let timestamp = u32::from_be_bytes([
                bytes[ts_off],
                bytes[ts_off + 1],
                bytes[ts_off + 2],
                bytes[ts_off + 3],
            ]);

            let byte_start = sector_offset
                .checked_mul(SECTOR_BYTES)
                .ok_or_else(|| AnvilError::CorruptRegion("sector offset overflow".into()))?;
            let sector_bytes = sector_count
                .checked_mul(SECTOR_BYTES)
                .ok_or_else(|| AnvilError::CorruptRegion("sector count overflow".into()))?;
            let byte_limit = byte_start
                .checked_add(sector_bytes)
                .ok_or_else(|| AnvilError::CorruptRegion("sector limit overflow".into()))?;
            if byte_start.checked_add(5).is_none_or(|n| n > bytes.len()) || byte_limit > bytes.len()
            {
                return Err(AnvilError::CorruptRegion("sector out of bounds".into()));
            }

            let exact_len = u32::from_be_bytes([
                bytes[byte_start],
                bytes[byte_start + 1],
                bytes[byte_start + 2],
                bytes[byte_start + 3],
            ]) as usize;
            let payload_end = byte_start
                .checked_add(4)
                .and_then(|n| n.checked_add(exact_len))
                .ok_or_else(|| AnvilError::CorruptRegion("chunk length overflow".into()))?;
            if exact_len == 0 || payload_end > byte_limit {
                return Err(AnvilError::CorruptRegion(
                    "chunk payload exceeds sector allocation".into(),
                ));
            }
            let payload = bytes[byte_start + 4..payload_end].to_vec();
            *slot_entry = Some((timestamp, payload));
        }

        Ok(Self { compressed_chunks })
    }

    pub fn load_or_create(path: &Path) -> Result<Self, AnvilError> {
        if !path.exists() {
            return Ok(Self::new_empty());
        }
        let raw = fs::read(path)?;
        Self::from_bytes(&raw)
    }

    pub fn put_chunk(&mut self, chunk: &WorldChunk, timestamp_secs: u32) -> Result<(), AnvilError> {
        self.put_chunk_with_block_entities(chunk, &[], timestamp_secs)
    }

    pub fn put_chunk_with_block_entities(
        &mut self,
        chunk: &WorldChunk,
        block_entities: &[NbtTag],
        timestamp_secs: u32,
    ) -> Result<(), AnvilError> {
        let nbt = chunk_to_nbt_with_block_entities(chunk, block_entities);
        let mut w = PacketWriter::with_capacity(4096);
        try_write_named_nbt(&mut w, "", &nbt)?;

        let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
        z.write_all(w.as_slice())?;
        let compressed = z.finish()?;

        let mut payload = Vec::with_capacity(1 + compressed.len());
        payload.push(COMPRESSION_ZLIB);
        payload.extend_from_slice(&compressed);

        let slot = chunk_slot_index(chunk.pos);
        self.compressed_chunks[slot] = Some((timestamp_secs, payload));
        Ok(())
    }

    pub fn get_chunk(&self, pos: ChunkPos) -> Result<Option<WorldChunk>, AnvilError> {
        self.get_chunk_with_bounds(pos, OVERWORLD_MIN_Y, OVERWORLD_SECTIONS, true)
    }

    pub fn get_chunk_with_bounds(
        &self,
        pos: ChunkPos,
        min_y: i32,
        section_count: usize,
        has_skylight: bool,
    ) -> Result<Option<WorldChunk>, AnvilError> {
        Ok(self
            .get_chunk_with_block_entities(pos, min_y, section_count, has_skylight)?
            .map(|(chunk, _)| chunk))
    }

    pub fn get_chunk_with_block_entities(
        &self,
        pos: ChunkPos,
        min_y: i32,
        section_count: usize,
        has_skylight: bool,
    ) -> Result<Option<(WorldChunk, Vec<NbtTag>)>, AnvilError> {
        let slot = chunk_slot_index(pos);
        let Some((_, payload)) = &self.compressed_chunks[slot] else {
            return Ok(None);
        };
        if payload.is_empty() {
            return Ok(None);
        }

        let scheme = payload[0];
        let body = &payload[1..];
        let mut raw_nbt = Vec::new();
        match scheme {
            COMPRESSION_GZIP => {
                GzDecoder::new(body)
                    .take((MAX_CHUNK_NBT_BYTES as u64) + 1)
                    .read_to_end(&mut raw_nbt)?;
                if raw_nbt.len() > MAX_CHUNK_NBT_BYTES {
                    return Err(AnvilError::CorruptRegion(
                        "decompressed chunk exceeds 16 MiB limit".into(),
                    ));
                }
            }
            COMPRESSION_ZLIB => {
                ZlibDecoder::new(body)
                    .take((MAX_CHUNK_NBT_BYTES as u64) + 1)
                    .read_to_end(&mut raw_nbt)?;
                if raw_nbt.len() > MAX_CHUNK_NBT_BYTES {
                    return Err(AnvilError::CorruptRegion(
                        "decompressed chunk exceeds 16 MiB limit".into(),
                    ));
                }
            }
            COMPRESSION_NONE => {
                if body.len() > MAX_CHUNK_NBT_BYTES {
                    return Err(AnvilError::CorruptRegion(
                        "uncompressed chunk exceeds 16 MiB limit".into(),
                    ));
                }
                raw_nbt.extend_from_slice(body);
            }
            other => {
                return Err(AnvilError::CorruptRegion(format!(
                    "unsupported Anvil compression type {other}"
                )));
            }
        }

        let mut r = PacketReader::new(&raw_nbt);
        let (_name, tag) = read_named_nbt(&mut r)?;
        let chunk = chunk_from_nbt_with_bounds(&tag, min_y, section_count, has_skylight)?;
        let block_entities = read_block_entities_from_nbt(&tag);
        Ok(Some((chunk, block_entities)))
    }

    pub fn try_to_bytes(&self) -> Result<Vec<u8>, AnvilError> {
        let mut out = vec![0u8; HEADER_SECTORS * SECTOR_BYTES];
        let mut next_sector = HEADER_SECTORS;

        for (slot, maybe) in self.compressed_chunks.iter().enumerate() {
            let Some((timestamp, payload)) = maybe else {
                continue;
            };
            let total_chunk_bytes = 4usize.checked_add(payload.len()).ok_or_else(|| {
                AnvilError::CorruptRegion(format!("chunk slot {slot} byte length overflow"))
            })?;
            let sectors_needed = total_chunk_bytes.div_ceil(SECTOR_BYTES);
            if sectors_needed > 255 {
                return Err(AnvilError::CorruptRegion(format!(
                    "chunk slot {slot} requires {sectors_needed} sectors (Anvil max is 255)"
                )));
            }
            if next_sector > 0x00FF_FFFF {
                return Err(AnvilError::CorruptRegion(format!(
                    "region sector offset {next_sector} exceeds 24-bit Anvil header limit"
                )));
            }

            let loc_entry = ((next_sector as u32) << 8) | (sectors_needed as u32);
            let loc_off = slot * 4;
            out[loc_off..loc_off + 4].copy_from_slice(&loc_entry.to_be_bytes());

            let ts_off = SECTOR_BYTES + slot * 4;
            out[ts_off..ts_off + 4].copy_from_slice(&timestamp.to_be_bytes());

            let start = out.len();
            out.resize(start + sectors_needed * SECTOR_BYTES, 0);
            out[start..start + 4].copy_from_slice(&(payload.len() as u32).to_be_bytes());
            out[start + 4..start + 4 + payload.len()].copy_from_slice(payload);

            next_sector += sectors_needed;
        }
        Ok(out)
    }

    pub fn save_atomic(&self, path: &Path) -> Result<(), AnvilError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("mca.tmp");
        fs::write(&tmp, self.try_to_bytes()?)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anvil_mca_region_roundtrips_modified_chunks() {
        let pos = ChunkPos { x: 0, z: 0 };
        let mut chunk = WorldChunk::generate_spawn_world(pos);
        let glass = generated_blocks::default_state::GLASS;
        let deepslate = generated_blocks::default_state::DEEPSLATE;
        chunk.set_world_block(7, -57, 7, glass);
        chunk.set_world_block(2, 10, 14, deepslate);

        let mut region = AnvilRegion::new_empty();
        region.put_chunk(&chunk, 1_700_000_000).expect("put chunk");

        let mca_bytes = region.try_to_bytes().expect("serialize mca");
        assert_eq!(mca_bytes.len() % SECTOR_BYTES, 0);

        let parsed = AnvilRegion::from_bytes(&mca_bytes).expect("parse mca");
        let loaded = parsed
            .get_chunk(pos)
            .expect("get chunk")
            .expect("chunk exists");

        assert_eq!(loaded.pos, pos);
        assert_eq!(loaded.sections[0].get(7, (-57 - -64) as usize, 7), glass);
        assert_eq!(
            loaded.sections[((10 - -64) / 16) as usize].get(2, ((10 - -64) % 16) as usize, 14),
            deepslate
        );
    }

    #[test]
    fn anvil_rejects_corrupt_header_and_out_of_bounds_sector() {
        assert!(matches!(
            AnvilRegion::from_bytes(&[0u8; 64]),
            Err(AnvilError::CorruptRegion(_))
        ));
        let mut bad = vec![0u8; HEADER_SECTORS * SECTOR_BYTES];
        // sector_offset = 10, sector_count = 1 (past EOF)
        let loc = (10u32 << 8) | 1u32;
        bad[0..4].copy_from_slice(&loc.to_be_bytes());
        assert!(matches!(
            AnvilRegion::from_bytes(&bad),
            Err(AnvilError::CorruptRegion(_))
        ));

        // sector_offset = 1 (inside header timestamp sector) must be rejected, not skipped
        let hdr_loc = (1u32 << 8) | 1u32;
        bad[0..4].copy_from_slice(&hdr_loc.to_be_bytes());
        assert!(matches!(
            AnvilRegion::from_bytes(&bad),
            Err(AnvilError::CorruptRegion(_))
        ));
    }

    #[test]
    fn anvil_uses_mc_26_3_data_version_rejects_zlib_bomb_and_bad_state_id() {
        let pos = ChunkPos { x: 0, z: 0 };
        let chunk = WorldChunk::generate_spawn_world(pos);
        let nbt = chunk_to_nbt(&chunk);
        assert_eq!(nbt.get("DataVersion"), Some(&NbtTag::Int(5141)));

        // Invalid SolaraStateId falls back cleanly to Name lookup or air.
        let bad_state_nbt = NbtTag::Compound(vec![
            ("xPos".into(), NbtTag::Int(0)),
            ("zPos".into(), NbtTag::Int(0)),
            (
                "sections".into(),
                NbtTag::List(vec![NbtTag::Compound(vec![
                    ("Y".into(), NbtTag::Byte(-4)),
                    (
                        "block_states".into(),
                        NbtTag::Compound(vec![(
                            "palette".into(),
                            NbtTag::List(vec![NbtTag::Compound(vec![
                                ("Name".into(), NbtTag::String("minecraft:stone".into())),
                                ("SolaraStateId".into(), NbtTag::Int(-42)),
                            ])]),
                        )]),
                    ),
                ])]),
            ),
        ]);
        let decoded = chunk_from_nbt(&bad_state_nbt).expect("safe fallback");
        assert_eq!(
            decoded.sections[0].get(0, 0, 0),
            generated_blocks::default_state::STONE
        );

        // Zlib payload decompressing above 16 MiB fails explicitly.
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
        let zeros = vec![0u8; 64 * 1024];
        for _ in 0..((MAX_CHUNK_NBT_BYTES / zeros.len()) + 1) {
            enc.write_all(&zeros).expect("write zeros");
        }
        let zbytes = enc.finish().expect("finish zlib");
        let mut region = AnvilRegion::new_empty();
        let mut payload = Vec::with_capacity(1 + zbytes.len());
        payload.push(COMPRESSION_ZLIB);
        payload.extend_from_slice(&zbytes);
        region.compressed_chunks[0] = Some((1, payload));
        assert!(matches!(
            region.get_chunk(ChunkPos { x: 0, z: 0 }),
            Err(AnvilError::CorruptRegion(_))
        ));
    }

    #[test]
    fn anvil_roundtrips_properties_biomes_block_entities_and_rejects_over_255_sectors() {
        let pos = ChunkPos { x: 1, z: -1 };
        let mut chunk = WorldChunk::new_empty(pos);
        let base_stair =
            generated_blocks::default_state_by_name("minecraft:oak_stairs").expect("oak_stairs");
        let east_top_stair = generated_blocks::with_state_property(base_stair, "facing", "east")
            .and_then(|s| generated_blocks::with_state_property(s, "half", "top"))
            .and_then(|s| generated_blocks::with_state_property(s, "waterlogged", "true"))
            .expect("stair props");
        chunk.set_world_block(3, -60, 5, east_top_stair);
        chunk.sections[0].set_biome_cell(0, 0, 0, solara_data::biomes::id::DESERT);
        chunk.sections[0].set_biome_cell(2, 1, 3, solara_data::biomes::id::CHERRY_GROVE);
        chunk.sections[0].set_biome_cell(3, 3, 3, solara_data::biomes::id::LUSH_CAVES);

        let chest_be = NbtTag::Compound(vec![
            ("id".into(), NbtTag::String("minecraft:chest".into())),
            ("x".into(), NbtTag::Int(19)),
            ("y".into(), NbtTag::Int(-60)),
            ("z".into(), NbtTag::Int(-11)),
            ("Items".into(), NbtTag::List(Vec::new())),
        ]);

        // Verify vanilla Properties decode works even when SolaraStateId is stripped.
        let vanilla_nbt = NbtTag::Compound(vec![
            ("xPos".into(), NbtTag::Int(1)),
            ("zPos".into(), NbtTag::Int(-1)),
            (
                "sections".into(),
                NbtTag::List(vec![NbtTag::Compound(vec![
                    ("Y".into(), NbtTag::Byte(-4)),
                    (
                        "block_states".into(),
                        NbtTag::Compound(vec![(
                            "palette".into(),
                            NbtTag::List(vec![NbtTag::Compound(vec![
                                ("Name".into(), NbtTag::String("minecraft:oak_stairs".into())),
                                (
                                    "Properties".into(),
                                    NbtTag::Compound(vec![
                                        ("facing".into(), NbtTag::String("east".into())),
                                        ("half".into(), NbtTag::String("top".into())),
                                        ("waterlogged".into(), NbtTag::String("true".into())),
                                    ]),
                                ),
                            ])]),
                        )]),
                    ),
                ])]),
            ),
        ]);
        let from_vanilla = chunk_from_nbt(&vanilla_nbt).expect("decode vanilla props");
        assert_eq!(from_vanilla.sections[0].get(0, 0, 0), east_top_stair);

        // Full AnvilRegion roundtrip preserves Properties, biomes, and block_entities.
        let mut region = AnvilRegion::new_empty();
        region
            .put_chunk_with_block_entities(&chunk, std::slice::from_ref(&chest_be), 1_700_000_001)
            .expect("put chunk");
        let bytes = region.try_to_bytes().expect("serialize");
        let parsed = AnvilRegion::from_bytes(&bytes).expect("parse");
        let (loaded, bes) = parsed
            .get_chunk_with_block_entities(pos, OVERWORLD_MIN_Y, OVERWORLD_SECTIONS, true)
            .expect("get")
            .expect("exists");
        assert_eq!(loaded.sections[0].get(3, 4, 5), east_top_stair);
        assert_eq!(
            loaded.sections[0].get_biome_cell(0, 0, 0),
            solara_data::biomes::id::DESERT
        );
        assert_eq!(
            loaded.sections[0].get_biome_cell(2, 1, 3),
            solara_data::biomes::id::CHERRY_GROVE
        );
        assert_eq!(
            loaded.sections[0].get_biome_cell(3, 3, 3),
            solara_data::biomes::id::LUSH_CAVES
        );
        assert_eq!(bes, vec![chest_be]);

        // Oversized chunk requiring > 255 sectors must fail explicitly instead of being dropped.
        let mut huge = AnvilRegion::new_empty();
        huge.compressed_chunks[0] = Some((1, vec![COMPRESSION_NONE; 255 * SECTOR_BYTES + 1]));
        assert!(matches!(
            huge.try_to_bytes(),
            Err(AnvilError::CorruptRegion(_))
        ));
    }
}
