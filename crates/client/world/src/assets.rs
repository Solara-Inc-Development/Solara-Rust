//! Mojang EULA-compliant local asset resolver, stitched 2D block texture atlas,
//! `.png.mcmeta` sprite animation scheduler, `grass.png`/`foliage.png` biome colormaps,
//! and clean-room procedural `16x16` pixel-art fallback tiles.
//!
//! `Solara-Client` never bundles or redistributes Mojang game assets. At runtime, official
//! assets are read from the player's local Mojang asset store (`indexes/*.json` +
//! `objects/<xx>/<sha1>`) or an extracted resource directory (`minecraft/...`).

use crate::generated_blocks;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};

pub const TILE_SIZE: u32 = 16;
pub const TILE_BYTES: usize = (TILE_SIZE as usize) * (TILE_SIZE as usize) * 4; // 1024
pub const ATLAS_COLUMNS: u32 = 16;
pub const ATLAS_WIDTH_PX: u32 = ATLAS_COLUMNS * TILE_SIZE; // 256
pub const BUILTIN_TILE_COUNT: usize = 26;
pub const ATLAS_LAYER_COUNT: u32 = BUILTIN_TILE_COUNT as u32;

pub const LAYER_GRASS_TOP: u8 = 0;
pub const LAYER_GRASS_SIDE: u8 = 1;
pub const LAYER_DIRT: u8 = 2;
pub const LAYER_STONE: u8 = 3;
pub const LAYER_COBBLESTONE: u8 = 4;
pub const LAYER_OAK_PLANKS: u8 = 5;
pub const LAYER_OAK_LOG_SIDE: u8 = 6;
pub const LAYER_OAK_LOG_TOP: u8 = 7;
pub const LAYER_OAK_LEAVES: u8 = 8;
pub const LAYER_SAND: u8 = 9;
pub const LAYER_WATER: u8 = 10;
pub const LAYER_GLASS: u8 = 11;
pub const LAYER_GLOWSTONE: u8 = 12;
pub const LAYER_DEEPSLATE: u8 = 13;
pub const LAYER_BEDROCK: u8 = 14;
pub const LAYER_TINTED_SOLID: u8 = 15;
pub const LAYER_TORCH: u8 = 16;
pub const LAYER_LANTERN: u8 = 17;
pub const LAYER_OAK_DOOR_TOP: u8 = 18;
pub const LAYER_OAK_DOOR_BOTTOM: u8 = 19;
pub const LAYER_CHEST_FRONT: u8 = 20;
pub const LAYER_FURNACE_FRONT: u8 = 21;
pub const LAYER_CRAFTING_TOP: u8 = 22;
pub const LAYER_RED_WOOL: u8 = 23;
pub const LAYER_LAVA: u8 = 24;
pub const LAYER_FIRE: u8 = 25;

#[derive(Debug, Clone, Deserialize)]
pub struct AssetObjectEntry {
    pub hash: String,
    pub size: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AssetIndexFile {
    pub objects: HashMap<String, AssetObjectEntry>,
}

/// Parsed `.png.mcmeta` animation schedule (`frametime` in 20 TPS ticks + explicit frame order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McmetaAnimation {
    pub frametime: u32,
    pub interpolate: bool,
    pub frames: Vec<(usize, Option<u32>)>,
}

impl Default for McmetaAnimation {
    fn default() -> Self {
        Self {
            frametime: 2,
            interpolate: false,
            frames: Vec::new(),
        }
    }
}

/// Multi-frame animated `16x16` tile tracked inside `BlockTextureAtlas`.
#[derive(Debug, Clone)]
pub struct AnimatedAtlasSprite {
    pub tile_id: u16,
    pub frames: Vec<[u8; TILE_BYTES]>,
    pub schedule: Vec<(usize, u32)>,
    pub total_ticks: u32,
    pub interpolate: bool,
    pub last_uploaded_step: Option<u32>,
}

/// Stitched 2D RGBA8 block texture atlas (`256 x H` pixels, `16` tiles/row) ready for `wgpu` upload,
/// with fast name->`tile_id` lookup and `.png.mcmeta` animated sprite updates.
#[derive(Debug, Clone)]
pub struct BlockTextureAtlas {
    pub width: u32,
    pub height: u32,
    pub columns: u32,
    pub tile_count: usize,
    pub pixels: Vec<u8>,
    pub loaded_mojang_pngs: usize,
    tile_by_name: HashMap<String, u16>,
    animations: Vec<AnimatedAtlasSprite>,
}

impl Default for BlockTextureAtlas {
    fn default() -> Self {
        LocalMojangAssets::default().build_block_atlas()
    }
}

impl BlockTextureAtlas {
    /// Looks up a stitched `tile_id` by Mojang texture key (`"minecraft:block/oak_planks"`,
    /// `"block/oak_planks"`, or `"oak_planks"`).
    pub fn tile_for_texture(&self, tex_ref: &str) -> Option<u16> {
        let mut clean = tex_ref.strip_prefix("minecraft:").unwrap_or(tex_ref);
        clean = clean.strip_prefix("textures/").unwrap_or(clean);
        clean = clean.strip_prefix("block/").unwrap_or(clean);
        clean = clean.strip_suffix(".png").unwrap_or(clean);
        self.tile_by_name.get(clean).copied()
    }

    pub fn animated_sprite_count(&self) -> usize {
        self.animations.len()
    }

    #[inline]
    pub fn water_still_tile(&self) -> u16 {
        self.tile_for_texture("water_still")
            .unwrap_or(u16::from(LAYER_WATER))
    }

    #[inline]
    pub fn water_flow_tile(&self) -> u16 {
        self.tile_for_texture("water_flow")
            .unwrap_or_else(|| self.water_still_tile())
    }

    #[inline]
    pub fn lava_still_tile(&self) -> u16 {
        self.tile_for_texture("lava_still")
            .unwrap_or(u16::from(LAYER_LAVA))
    }

    #[inline]
    pub fn lava_flow_tile(&self) -> u16 {
        self.tile_for_texture("lava_flow")
            .unwrap_or_else(|| self.lava_still_tile())
    }

    #[inline]
    pub fn fire_tile(&self) -> u16 {
        self.tile_for_texture("fire_0")
            .unwrap_or(u16::from(LAYER_FIRE))
    }

    /// Pixel origin `(px_x, px_y)` of `tile_id` inside the stitched `256 x height` 2D texture.
    #[inline]
    pub const fn tile_pixel_origin(tile_id: u16) -> (u32, u32) {
        let col = (tile_id as u32) % ATLAS_COLUMNS;
        let row = (tile_id as u32) / ATLAS_COLUMNS;
        (col * TILE_SIZE, row * TILE_SIZE)
    }

    fn write_tile_into_sheet(pixels: &mut [u8], tile_id: u16, tile: &[u8; TILE_BYTES]) {
        let (ox, oy) = Self::tile_pixel_origin(tile_id);
        let sheet_stride = (ATLAS_WIDTH_PX as usize) * 4;
        for ry in 0..(TILE_SIZE as usize) {
            let dst_start = ((oy as usize + ry) * sheet_stride) + (ox as usize) * 4;
            let src_start = ry * (TILE_SIZE as usize) * 4;
            if dst_start + 64 <= pixels.len() {
                pixels[dst_start..(dst_start + 64)]
                    .copy_from_slice(&tile[src_start..(src_start + 64)]);
            }
        }
    }

    /// Advances `.mcmeta` animated tiles for the given `20 TPS` tick counter, returning any
    /// `(tile_id, new_16x16_rgba)` tiles that changed so `wgpu` can update only those `16x16` rects.
    pub fn step_animations(&mut self, game_tick: u64) -> Vec<(u16, [u8; TILE_BYTES])> {
        let mut updates = Vec::new();
        for anim in &mut self.animations {
            if anim.frames.len() < 2 || anim.total_ticks == 0 || anim.schedule.is_empty() {
                continue;
            }
            let t = (game_tick % u64::from(anim.total_ticks)) as u32;
            if anim.last_uploaded_step == Some(t) && !anim.interpolate {
                continue;
            }

            let mut acc = 0u32;
            let mut cur_idx = 0usize;
            let mut next_idx = 0usize;
            let mut local_t = 0u32;
            let mut dur = 1u32;
            for (s_pos, &(f_idx, f_dur)) in anim.schedule.iter().enumerate() {
                let d = f_dur.max(1);
                if t < acc + d {
                    cur_idx = f_idx.min(anim.frames.len() - 1);
                    let next_sched = anim.schedule[(s_pos + 1) % anim.schedule.len()].0;
                    next_idx = next_sched.min(anim.frames.len() - 1);
                    local_t = t - acc;
                    dur = d;
                    break;
                }
                acc += d;
            }

            if !anim.interpolate {
                // Only upload when the discrete frame index changes!
                let prev_frame = anim.last_uploaded_step;
                if prev_frame == Some(cur_idx as u32) {
                    continue;
                }
                anim.last_uploaded_step = Some(cur_idx as u32);
                let frame = anim.frames[cur_idx];
                Self::write_tile_into_sheet(&mut self.pixels, anim.tile_id, &frame);
                updates.push((anim.tile_id, frame));
            } else {
                if anim.last_uploaded_step == Some(t) {
                    continue;
                }
                anim.last_uploaded_step = Some(t);
                let a = &anim.frames[cur_idx];
                let b = &anim.frames[next_idx];
                let mut blended = [0u8; TILE_BYTES];
                for i in 0..TILE_BYTES {
                    let va = u32::from(a[i]);
                    let vb = u32::from(b[i]);
                    blended[i] = ((va * (dur - local_t) + vb * local_t) / dur) as u8;
                }
                Self::write_tile_into_sheet(&mut self.pixels, anim.tile_id, &blended);
                updates.push((anim.tile_id, blended));
            }
        }
        updates
    }
}

/// `256x256` Vanilla grass/foliage colormap sampler + MC `26.4.1` biome climate table (`0..67`).
#[derive(Debug, Clone, Default)]
pub struct BiomeColormaps {
    grass_map: Option<Vec<[u8; 3]>>,
    foliage_map: Option<Vec<[u8; 3]>>,
}

impl BiomeColormaps {
    pub fn from_assets(assets: &LocalMojangAssets) -> Self {
        let grass_map = assets
            .read_asset_bytes("minecraft/textures/colormap/grass.png")
            .and_then(|b| decode_png_256x256_rgb(&b));
        let foliage_map = assets
            .read_asset_bytes("minecraft/textures/colormap/foliage.png")
            .and_then(|b| decode_png_256x256_rgb(&b));
        Self {
            grass_map,
            foliage_map,
        }
    }

    fn sample_triangle(
        map: Option<&[[u8; 3]]>,
        temp: f32,
        downfall: f32,
        is_foliage: bool,
    ) -> [u8; 3] {
        let t = temp.clamp(0.0, 1.0);
        let d = downfall.clamp(0.0, 1.0) * t;
        if let Some(px) = map
            && px.len() == 256 * 256
        {
            let x = ((1.0 - t) * 255.0).round().clamp(0.0, 255.0) as usize;
            let y = ((1.0 - d) * 255.0).round().clamp(0.0, 255.0) as usize;
            return px[y * 256 + x];
        }
        // Clean-room bilinear Vanilla climate triangle approximation
        let cold = if is_foliage {
            [96.0f32, 161.0, 123.0]
        } else {
            [128.0f32, 180.0, 151.0]
        };
        let dry_hot = if is_foliage {
            [174.0f32, 164.0, 42.0]
        } else {
            [191.0f32, 183.0, 85.0]
        };
        let wet_hot = if is_foliage {
            [26.0f32, 191.0, 0.0]
        } else {
            [89.0f32, 201.0, 60.0]
        };
        let w_wet = d;
        let w_dry = (t - d).max(0.0);
        let w_cold = (1.0 - t).max(0.0);
        [
            (cold[0] * w_cold + dry_hot[0] * w_dry + wet_hot[0] * w_wet).clamp(0.0, 255.0) as u8,
            (cold[1] * w_cold + dry_hot[1] * w_dry + wet_hot[1] * w_wet).clamp(0.0, 255.0) as u8,
            (cold[2] * w_cold + dry_hot[2] * w_dry + wet_hot[2] * w_wet).clamp(0.0, 255.0) as u8,
        ]
    }

    /// Returns `(temperature, downfall, special_kind)` for all 68 MC `26.4.1` synchronized biome IDs (`0..67`).
    fn biome_climate(biome_id: u32) -> (f32, f32, u8) {
        // special_kind: 0=normal, 1=badlands, 2=dark_forest, 3=swamp
        if biome_id == solara_data::biomes::id::DARK_FOREST {
            return (0.7, 0.8, 2);
        }
        if matches!(
            biome_id,
            solara_data::biomes::id::BADLANDS
                | solara_data::biomes::id::ERODED_BADLANDS
                | solara_data::biomes::id::WOODED_BADLANDS
        ) {
            return (2.0, 0.0, 1);
        }
        if matches!(
            biome_id,
            solara_data::biomes::id::SWAMP | solara_data::biomes::id::MANGROVE_SWAMP
        ) {
            return (0.8, 0.9, 3);
        }
        if let Some(def) = solara_data::biomes::biome_by_id(biome_id) {
            (def.temperature, def.downfall, 0)
        } else {
            (0.8, 0.4, 0)
        }
    }

    pub fn grass_rgba(&self, biome_id: u32) -> [u8; 4] {
        if let Some(rgb) = solara_data::biomes::biome_by_id(biome_id).and_then(|d| d.grass_override)
        {
            return [rgb[0], rgb[1], rgb[2], 255];
        }
        let (temp, rain, special) = Self::biome_climate(biome_id);
        let rgb = match special {
            1 => [144, 129, 77],
            3 => [106, 112, 57],
            2 => {
                let base = Self::sample_triangle(self.grass_map.as_deref(), temp, rain, false);
                [
                    ((u16::from(base[0]) + 40) / 2) as u8,
                    ((u16::from(base[1]) + 52) / 2) as u8,
                    ((u16::from(base[2]) + 10) / 2) as u8,
                ]
            }
            _ => Self::sample_triangle(self.grass_map.as_deref(), temp, rain, false),
        };
        [rgb[0], rgb[1], rgb[2], 255]
    }

    pub fn foliage_rgba(&self, biome_id: u32, bare_block: &str) -> [u8; 4] {
        match bare_block {
            "spruce_leaves" => return [97, 153, 97, 255],
            "birch_leaves" => return [128, 167, 85, 255],
            "cherry_leaves" | "pale_oak_leaves" => return [255, 255, 255, 255],
            "mangrove_leaves" => return [141, 177, 39, 255],
            _ => {}
        }
        if let Some(rgb) =
            solara_data::biomes::biome_by_id(biome_id).and_then(|d| d.foliage_override)
        {
            return [rgb[0], rgb[1], rgb[2], 255];
        }
        let (temp, rain, special) = Self::biome_climate(biome_id);
        let rgb = match special {
            1 => [158, 129, 77],
            3 => [106, 112, 57],
            _ => Self::sample_triangle(self.foliage_map.as_deref(), temp, rain, true),
        };
        [rgb[0], rgb[1], rgb[2], 255]
    }

    pub fn water_rgba(&self, biome_id: u32) -> [u8; 4] {
        let alpha = if matches!(
            biome_id,
            solara_data::biomes::id::SWAMP | solara_data::biomes::id::MANGROVE_SWAMP
        ) {
            212
        } else {
            204
        };
        if let Some(def) = solara_data::biomes::biome_by_id(biome_id) {
            [def.water_rgb[0], def.water_rgb[1], def.water_rgb[2], alpha]
        } else {
            [63, 118, 228, alpha]
        }
    }

    /// Returns normalized linear-ish sky RGB tint for MC `26.4.1` `biome_id`.
    pub fn sky_rgb(&self, biome_id: u32) -> [f32; 3] {
        let rgb = solara_data::biomes::biome_by_id(biome_id)
            .map(|d| d.sky_rgb)
            .unwrap_or([120, 167, 255]);
        [
            f32::from(rgb[0]) / 255.0,
            f32::from(rgb[1]) / 255.0,
            f32::from(rgb[2]) / 255.0,
        ]
    }

    /// Returns optional biome-specific fog RGB tint (e.g., `pale_garden`, `sulfur_caves`, `dappled_forest`).
    pub fn fog_rgb(&self, biome_id: u32) -> Option<[f32; 3]> {
        solara_data::biomes::biome_by_id(biome_id)
            .and_then(|d| d.fog_rgb)
            .map(|rgb| {
                [
                    f32::from(rgb[0]) / 255.0,
                    f32::from(rgb[1]) / 255.0,
                    f32::from(rgb[2]) / 255.0,
                ]
            })
    }
}

/// Resolver over a local Minecraft `assets/` directory (`indexes/` + `objects/`, extracted
/// `minecraft/`, AND/OR the player's own local client `.jar` ZIP archive).
#[derive(Debug, Clone, Default)]
pub struct LocalMojangAssets {
    root: PathBuf,
    objects: HashMap<String, AssetObjectEntry>,
    jar: Option<LocalJarArchive>,
}

/// Minimal zero-dependency pure-Rust ZIP reader backed by `flate2` for reading assets directly
/// from the player's own legitimate Minecraft: Java Edition `.jar` at runtime (`STORE` & `DEFLATE`).
#[derive(Debug, Clone)]
pub struct LocalJarArchive {
    path: PathBuf,
    entries: HashMap<String, ZipEntry>,
}

#[derive(Debug, Clone, Copy)]
struct ZipEntry {
    method: u16,
    comp_size: u32,
    uncomp_size: u32,
    local_header_offset: u32,
}

impl LocalJarArchive {
    const MAX_ENTRY_BYTES: usize = 32 * 1024 * 1024;

    pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        let data = fs::read(&path)?;
        let entries = parse_zip_central_dir(&data)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid jar/zip"))?;
        Ok(Self { path, entries })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn has_minecraft_assets(&self) -> bool {
        self.entries
            .keys()
            .any(|k| k.starts_with("assets/minecraft/textures/"))
    }

    pub fn list_keys_with_prefix(&self, prefix: &str) -> Vec<&str> {
        self.entries
            .keys()
            .filter(|k| k.starts_with(prefix))
            .map(String::as_str)
            .collect()
    }

    pub fn read_entry(&self, entry_name: &str) -> Option<Vec<u8>> {
        use std::io::{Read, Seek, SeekFrom};
        let ent = *self.entries.get(entry_name)?;
        if ent.uncomp_size as usize > Self::MAX_ENTRY_BYTES
            || ent.comp_size as usize > Self::MAX_ENTRY_BYTES
        {
            return None;
        }
        let mut f = fs::File::open(&self.path).ok()?;
        f.seek(SeekFrom::Start(u64::from(ent.local_header_offset)))
            .ok()?;
        let mut lfh = [0u8; 30];
        f.read_exact(&mut lfh).ok()?;
        if &lfh[0..4] != b"PK\x03\x04" {
            return None;
        }
        let name_len = u16::from_le_bytes([lfh[26], lfh[27]]) as u64;
        let extra_len = u16::from_le_bytes([lfh[28], lfh[29]]) as u64;
        f.seek(SeekFrom::Current((name_len + extra_len) as i64))
            .ok()?;
        let mut comp = vec![0u8; ent.comp_size as usize];
        f.read_exact(&mut comp).ok()?;
        match ent.method {
            0 => Some(comp),
            8 => {
                let mut dec = flate2::read::DeflateDecoder::new(Cursor::new(comp));
                let mut out = Vec::with_capacity(ent.uncomp_size as usize);
                dec.by_ref()
                    .take((Self::MAX_ENTRY_BYTES + 1) as u64)
                    .read_to_end(&mut out)
                    .ok()?;
                if out.len() > Self::MAX_ENTRY_BYTES {
                    return None;
                }
                Some(out)
            }
            _ => None,
        }
    }
}

fn parse_zip_central_dir(data: &[u8]) -> Option<HashMap<String, ZipEntry>> {
    if data.len() < 22 {
        return None;
    }
    let min_eocd = data.len().saturating_sub(65_557);
    let mut eocd_pos = None;
    for i in (min_eocd..=(data.len() - 22)).rev() {
        if &data[i..i + 4] == b"PK\x05\x06" {
            eocd_pos = Some(i);
            break;
        }
    }
    let eocd = eocd_pos?;
    let total_entries = u16::from_le_bytes([data[eocd + 10], data[eocd + 11]]) as usize;
    let cd_size = u32::from_le_bytes([
        data[eocd + 12],
        data[eocd + 13],
        data[eocd + 14],
        data[eocd + 15],
    ]) as usize;
    let cd_offset = u32::from_le_bytes([
        data[eocd + 16],
        data[eocd + 17],
        data[eocd + 18],
        data[eocd + 19],
    ]) as usize;
    let cd_end = cd_offset.checked_add(cd_size)?;
    if cd_end > data.len() {
        return None;
    }

    let mut pos = cd_offset;
    let mut map = HashMap::with_capacity(total_entries.min(32_768));
    for _ in 0..total_entries {
        if pos + 46 > cd_end || &data[pos..pos + 4] != b"PK\x01\x02" {
            break;
        }
        let method = u16::from_le_bytes([data[pos + 10], data[pos + 11]]);
        let comp_size = u32::from_le_bytes([
            data[pos + 20],
            data[pos + 21],
            data[pos + 22],
            data[pos + 23],
        ]);
        let uncomp_size = u32::from_le_bytes([
            data[pos + 24],
            data[pos + 25],
            data[pos + 26],
            data[pos + 27],
        ]);
        let name_len = u16::from_le_bytes([data[pos + 28], data[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([data[pos + 30], data[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([data[pos + 32], data[pos + 33]]) as usize;
        let local_header_offset = u32::from_le_bytes([
            data[pos + 42],
            data[pos + 43],
            data[pos + 44],
            data[pos + 45],
        ]);
        let name_start = pos + 46;
        let name_end = name_start.checked_add(name_len)?;
        if name_end > cd_end {
            break;
        }
        if let Ok(name) = std::str::from_utf8(&data[name_start..name_end])
            && name.starts_with("assets/minecraft/")
        {
            map.insert(
                name.to_owned(),
                ZipEntry {
                    method,
                    comp_size,
                    uncomp_size,
                    local_header_offset,
                },
            );
        }
        pos = name_end.checked_add(extra_len)?.checked_add(comment_len)?;
    }
    Some(map)
}

impl LocalMojangAssets {
    /// Opens an existing local `assets/` directory and loads `indexes/<index_id>.json` (or auto-discovers
    /// the latest index JSON in `indexes/` when `index_id` is `None`).
    pub fn open(root: impl Into<PathBuf>, index_id: Option<&str>) -> io::Result<Self> {
        let root = root.into();
        let mut objects = HashMap::new();
        let indexes_dir = root.join("indexes");
        let chosen_index = if let Some(id) = index_id {
            let p = indexes_dir.join(format!("{id}.json"));
            p.exists().then_some(p)
        } else if indexes_dir.is_dir() {
            let mut candidates: Vec<PathBuf> = fs::read_dir(&indexes_dir)?
                .filter_map(|e| e.ok().map(|d| d.path()))
                .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
                .collect();
            candidates.sort();
            candidates.pop()
        } else {
            None
        };

        if let Some(index_path) = chosen_index {
            let raw = fs::read_to_string(&index_path)?;
            let parsed: AssetIndexFile = serde_json::from_str(&raw)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            objects = parsed.objects;
        }
        Ok(Self {
            root,
            objects,
            jar: None,
        })
    }

    /// Attaches a player-owned Minecraft client `.jar` so textures, panorama, font, colormaps,
    /// and block models are read directly from it at runtime without extracting or bundling.
    pub fn with_client_jar(mut self, jar_path: impl Into<PathBuf>) -> Self {
        let p = jar_path.into();
        if let Ok(jar) = LocalJarArchive::open(&p)
            && jar.has_minecraft_assets()
        {
            self.jar = Some(jar);
        }
        self
    }

    pub fn client_jar_path(&self) -> Option<&Path> {
        self.jar.as_ref().map(LocalJarArchive::path)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn indexed_count(&self) -> usize {
        self.objects.len()
    }

    /// Resolves a logical Mojang asset key (e.g. `minecraft/sounds/ambient/cave/cave1.ogg`)
    /// to its content-addressed local file `<root>/objects/<xx>/<sha1>`.
    pub fn resolve_object_path(&self, asset_key: &str) -> Option<PathBuf> {
        let entry = self.objects.get(asset_key)?;
        if entry.hash.len() < 2 {
            return None;
        }
        let prefix = &entry.hash[..2];
        let path = self.root.join("objects").join(prefix).join(&entry.hash);
        path.exists().then_some(path)
    }

    /// Reads raw bytes for any logical asset path (`minecraft/...`) from either the Mojang object
    /// store or an extracted resource directory (`<root>/minecraft/...` or `<root>/assets/minecraft/...`).
    pub fn read_asset_bytes(&self, asset_key: &str) -> Option<Vec<u8>> {
        if let Some(obj_path) = self.resolve_object_path(asset_key)
            && let Ok(bytes) = fs::read(obj_path)
        {
            return Some(bytes);
        }
        if !self.root.as_os_str().is_empty() {
            let direct = self.root.join(asset_key);
            if direct.is_file()
                && let Ok(bytes) = fs::read(direct)
            {
                return Some(bytes);
            }
            let nested = self.root.join("assets").join(asset_key);
            if nested.is_file()
                && let Ok(bytes) = fs::read(nested)
            {
                return Some(bytes);
            }
        }
        if let Some(jar) = &self.jar {
            let jar_key = if asset_key.starts_with("assets/") {
                asset_key.to_owned()
            } else {
                format!("assets/{asset_key}")
            };
            if let Some(bytes) = jar.read_entry(&jar_key) {
                return Some(bytes);
            }
        }
        None
    }

    pub fn read_asset_string(&self, asset_key: &str) -> Option<String> {
        let bytes = self.read_asset_bytes(asset_key)?;
        String::from_utf8(bytes).ok()
    }

    /// Reads raw PNG bytes for `minecraft/textures/block/<name>.png`.
    pub fn read_block_png_bytes(&self, png_name: &str) -> Option<Vec<u8>> {
        let clean = png_name.strip_suffix(".png").unwrap_or(png_name);
        self.read_asset_bytes(&format!("minecraft/textures/block/{clean}.png"))
    }

    /// Reads the player's local Minecraft `panorama_0..5.png` cubemap faces when installed.
    /// Zero Mojang assets are bundled; this only reads the user's own local installation at runtime.
    pub fn read_panorama_cubemap(&self) -> Option<PanoramaCubemap> {
        let mut faces: Vec<Vec<u8>> = Vec::with_capacity(6);
        let mut expected_size: Option<u32> = None;
        for i in 0..6 {
            let key = format!("minecraft/textures/gui/title/background/panorama_{i}.png");
            let bytes = self.read_asset_bytes(&key)?;
            let (w, h, rgba) = decode_png_rgba_bounded(&bytes, 2048)?;
            if w != h || w < 16 {
                return None;
            }
            match expected_size {
                None => expected_size = Some(w),
                Some(sz) if sz != w => return None,
                Some(_) => {}
            }
            faces.push(rgba);
        }
        let face_size = expected_size?;
        let arr: [Vec<u8>; 6] = faces.try_into().ok()?;
        Some(PanoramaCubemap {
            face_size,
            faces: arr,
        })
    }

    /// Reads a `16x16` dirt/menu background tile from the player's local assets (falling back to a
    /// clean-room `16x16` procedural soil pixel-art tile when no local assets are installed).
    pub fn read_menu_dirt_tile(&self) -> [u8; TILE_BYTES] {
        for key in [
            "minecraft/textures/gui/menu_background.png",
            "minecraft/textures/gui/options_background.png",
            "minecraft/textures/block/dirt.png",
        ] {
            if let Some(bytes) = self.read_asset_bytes(key)
                && let Some(tile) = decode_png_16x16_rgba(&bytes)
            {
                return tile;
            }
        }
        procedural_menu_dirt_16x16()
    }

    /// Reads runtime Minecraft GUI sprites (logo, 9-slice buttons, font, ping icons, HUD sprites,
    /// and `splashes.txt`) directly from the player's own local `.jar` / assets directory.
    pub fn read_runtime_gui_textures(&self) -> RuntimeGuiTextures {
        let load = |key: &str| -> Option<RawRgbaImage> {
            let bytes = self.read_asset_bytes(key)?;
            let (width, height, rgba) = decode_png_rgba_bounded(&bytes, 2048)?;
            Some(RawRgbaImage {
                width,
                height,
                rgba,
            })
        };
        let splashes = self
            .read_asset_string("minecraft/texts/splashes.txt")
            .map(|raw| {
                raw.lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && s.is_ascii() && s.len() <= 40)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        // Fallback crop from legacy widgets.png for older jars (< 1.20.2) if individual sprites are absent.
        let legacy_widgets = load("minecraft/textures/gui/widgets.png");
        let crop_legacy = |y: u32, w: u32, h: u32| -> Option<RawRgbaImage> {
            let img = legacy_widgets.as_ref()?;
            if img.width < 256 || img.height < y + h {
                return None;
            }
            let mut out = vec![0u8; (w * h * 4) as usize];
            for ry in 0..h {
                let src_off = ((y + ry) * img.width * 4) as usize;
                let dst_off = (ry * w * 4) as usize;
                let len = (w * 4) as usize;
                out[dst_off..dst_off + len].copy_from_slice(&img.rgba[src_off..src_off + len]);
            }
            Some(RawRgbaImage {
                width: w,
                height: h,
                rgba: out,
            })
        };

        let container_keys: &[(&str, &str)] = &[
            (
                "inventory",
                "minecraft/textures/gui/container/inventory.png",
            ),
            (
                "crafting_table",
                "minecraft/textures/gui/container/crafting_table.png",
            ),
            (
                "generic_54",
                "minecraft/textures/gui/container/generic_54.png",
            ),
            (
                "shulker_box",
                "minecraft/textures/gui/container/shulker_box.png",
            ),
            ("furnace", "minecraft/textures/gui/container/furnace.png"),
            (
                "blast_furnace",
                "minecraft/textures/gui/container/blast_furnace.png",
            ),
            ("smoker", "minecraft/textures/gui/container/smoker.png"),
            (
                "brewing_stand",
                "minecraft/textures/gui/container/brewing_stand.png",
            ),
            (
                "enchanting_table",
                "minecraft/textures/gui/container/enchanting_table.png",
            ),
            ("anvil", "minecraft/textures/gui/container/anvil.png"),
            (
                "grindstone",
                "minecraft/textures/gui/container/grindstone.png",
            ),
            ("smithing", "minecraft/textures/gui/container/smithing.png"),
            ("beacon", "minecraft/textures/gui/container/beacon.png"),
            ("villager", "minecraft/textures/gui/container/villager.png"),
            ("hopper", "minecraft/textures/gui/container/hopper.png"),
            (
                "dispenser",
                "minecraft/textures/gui/container/dispenser.png",
            ),
            ("crafter", "minecraft/textures/gui/container/crafter.png"),
            ("loom", "minecraft/textures/gui/container/loom.png"),
            (
                "cartography_table",
                "minecraft/textures/gui/container/cartography_table.png",
            ),
            (
                "stonecutter",
                "minecraft/textures/gui/container/stonecutter.png",
            ),
            ("horse", "minecraft/textures/gui/container/horse.png"),
        ];
        let mut container_bgs = HashMap::new();
        for &(name, key) in container_keys {
            if let Some(img) = load(key) {
                container_bgs.insert(name.to_owned(), img);
            }
        }

        let mut item_sprites = HashMap::new();
        for stem in self.list_available_item_textures().into_iter().take(2000) {
            let key = format!("minecraft/textures/item/{stem}.png");
            if let Some(bytes) = self.read_asset_bytes(&key)
                && let Some((w, h, rgba)) = decode_png_rgba_bounded(&bytes, 64)
                && w == 16
                && h >= 16
            {
                let frame = rgba[..(16 * 16 * 4)].to_vec();
                item_sprites.insert(
                    stem,
                    RawRgbaImage {
                        width: 16,
                        height: 16,
                        rgba: frame,
                    },
                );
            }
        }
        // Populate block-item icon fallbacks (`stone`, `oak_planks`, `grass_block`, `furnace`, etc.)
        // directly from `textures/block/*.png` when no separate `textures/item/*.png` sprite exists.
        for id in 1..=(solara_data::generated_items::TOTAL_ITEMS as u32) {
            if item_sprites.len() >= 2000 {
                break;
            }
            let Some(def) = solara_data::generated_items::by_id(id) else {
                continue;
            };
            let bare = def.key.strip_prefix("minecraft:").unwrap_or(def.key);
            if item_sprites.contains_key(bare) {
                continue;
            }
            let candidates = [
                bare.to_owned(),
                format!("{bare}_side"),
                format!("{bare}_front"),
                format!("{bare}_top"),
            ];
            for cand in &candidates {
                if let Some(bytes) = self.read_block_png_bytes(cand)
                    && let Some((w, h, rgba)) = decode_png_rgba_bounded(&bytes, 64)
                    && w == 16
                    && h >= 16
                {
                    item_sprites.insert(
                        bare.to_owned(),
                        RawRgbaImage {
                            width: 16,
                            height: 16,
                            rgba: rgba[..(16 * 16 * 4)].to_vec(),
                        },
                    );
                    break;
                }
            }
        }

        RuntimeGuiTextures {
            logo_minecraft: load("minecraft/textures/gui/title/minecraft.png"),
            logo_edition: load("minecraft/textures/gui/title/edition.png"),
            button_disabled: load("minecraft/textures/gui/sprites/widget/button_disabled.png")
                .or_else(|| crop_legacy(46, 200, 20)),
            button_normal: load("minecraft/textures/gui/sprites/widget/button.png")
                .or_else(|| crop_legacy(66, 200, 20)),
            button_hover: load("minecraft/textures/gui/sprites/widget/button_highlighted.png")
                .or_else(|| crop_legacy(86, 200, 20)),
            slider_normal: load("minecraft/textures/gui/sprites/widget/slider.png"),
            slider_hover: load("minecraft/textures/gui/sprites/widget/slider_highlighted.png"),
            slider_handle: load("minecraft/textures/gui/sprites/widget/slider_handle.png"),
            slider_handle_hover: load(
                "minecraft/textures/gui/sprites/widget/slider_handle_highlighted.png",
            ),
            header_separator: load("minecraft/textures/gui/header_separator.png"),
            footer_separator: load("minecraft/textures/gui/footer_separator.png"),
            font_ascii: load("minecraft/textures/font/ascii.png"),
            ping_bars: [
                load("minecraft/textures/gui/sprites/server_list/ping_1.png"),
                load("minecraft/textures/gui/sprites/server_list/ping_2.png"),
                load("minecraft/textures/gui/sprites/server_list/ping_3.png"),
                load("minecraft/textures/gui/sprites/server_list/ping_4.png"),
                load("minecraft/textures/gui/sprites/server_list/ping_5.png"),
            ],
            ping_unreachable: load("minecraft/textures/gui/sprites/server_list/unreachable.png"),
            hud_hotbar: load("minecraft/textures/gui/sprites/hud/hotbar.png")
                .or_else(|| crop_legacy(0, 182, 22)),
            hud_hotbar_sel: load("minecraft/textures/gui/sprites/hud/hotbar_selection.png"),
            hud_hotbar_offhand_left: load(
                "minecraft/textures/gui/sprites/hud/hotbar_offhand_left.png",
            ),
            hud_crosshair: load("minecraft/textures/gui/sprites/hud/crosshair.png"),
            hud_xp_bg: load("minecraft/textures/gui/sprites/hud/experience_bar_background.png"),
            hud_xp_fill: load("minecraft/textures/gui/sprites/hud/experience_bar_progress.png"),
            heart_container: load("minecraft/textures/gui/sprites/hud/heart/container.png"),
            heart_full: load("minecraft/textures/gui/sprites/hud/heart/full.png"),
            heart_half: load("minecraft/textures/gui/sprites/hud/heart/half.png"),
            heart_hardcore_full: load("minecraft/textures/gui/sprites/hud/heart/hardcore_full.png"),
            heart_hardcore_half: load("minecraft/textures/gui/sprites/hud/heart/hardcore_half.png"),
            food_empty: load("minecraft/textures/gui/sprites/hud/food_empty.png"),
            food_full: load("minecraft/textures/gui/sprites/hud/food_full.png"),
            food_half: load("minecraft/textures/gui/sprites/hud/food_half.png"),
            armor_empty: load("minecraft/textures/gui/sprites/hud/armor_empty.png"),
            armor_full: load("minecraft/textures/gui/sprites/hud/armor_full.png"),
            armor_half: load("minecraft/textures/gui/sprites/hud/armor_half.png"),
            air_full: load("minecraft/textures/gui/sprites/hud/air.png"),
            air_empty: load("minecraft/textures/gui/sprites/hud/air_empty.png"),
            container_bgs,
            item_sprites,
            splashes,
        }
    }

    /// Reads the player's local `minecraft/textures/font/ascii.png` bitmap font into compact
    /// `8x8` bitmasks + proportional advance widths (zero Mojang font files redistributed).
    pub fn read_ascii_font_glyphs(&self) -> Option<Box<AsciiFontGlyphs>> {
        let bytes = self.read_asset_bytes("minecraft/textures/font/ascii.png")?;
        let (w, h, rgba) = decode_png_rgba_bounded(&bytes, 1024)?;
        if w < 128 || h < 128 || w % 16 != 0 || h % 16 != 0 {
            return None;
        }
        let cw = w / 16;
        let ch = h / 16;
        let mut table = Box::new([([0u8; 8], 4u8); 128]);
        for code in 0x20usize..=0x7Eusize {
            let gx = (code % 16) as u32;
            let gy = (code / 16) as u32;
            if code == 0x20 {
                table[code] = ([0u8; 8], 3);
                continue;
            }
            let mut rows = [0u8; 8];
            let mut max_col: i32 = -1;
            for ry in 0..8u32 {
                let sy = gy * ch + (ry * ch) / 8;
                let mut mask = 0u8;
                for rx in 0..8u32 {
                    let sx = gx * cw + (rx * cw) / 8;
                    let idx = ((sy * w + sx) as usize) * 4;
                    let alpha = rgba.get(idx + 3).copied().unwrap_or(0);
                    if alpha > 96 {
                        mask |= 1u8 << (7 - rx);
                        if (rx as i32) > max_col {
                            max_col = rx as i32;
                        }
                    }
                }
                rows[ry as usize] = mask;
            }
            let width = if max_col < 0 { 3 } else { (max_col + 1) as u8 };
            table[code] = (rows, width);
        }
        Some(table)
    }

    /// Reads optional `.png.mcmeta` animation metadata for `minecraft/textures/block/<name>.png.mcmeta`.
    pub fn read_block_mcmeta_string(&self, png_name: &str) -> Option<String> {
        let clean = png_name.strip_suffix(".png").unwrap_or(png_name);
        self.read_asset_string(&format!("minecraft/textures/block/{clean}.png.mcmeta"))
    }

    pub fn read_blockstate_json(&self, bare_block: &str) -> Option<String> {
        let clean = bare_block.strip_prefix("minecraft:").unwrap_or(bare_block);
        self.read_asset_string(&format!("minecraft/blockstates/{clean}.json"))
    }

    pub fn read_block_model_json(&self, model_ref: &str) -> Option<String> {
        let clean = model_ref
            .strip_prefix("minecraft:")
            .unwrap_or(model_ref)
            .strip_prefix("block/")
            .unwrap_or(model_ref.strip_prefix("minecraft:").unwrap_or(model_ref));
        self.read_asset_string(&format!("minecraft/models/block/{clean}.json"))
    }

    /// Discovers all available `minecraft/textures/item/*.png` texture names (without `.png`).
    pub fn list_available_item_textures(&self) -> Vec<String> {
        let mut names = BTreeMap::new();
        for key in self.objects.keys() {
            if let Some(rest) = key.strip_prefix("minecraft/textures/item/")
                && let Some(stem) = rest.strip_suffix(".png")
                && !stem.contains('/')
            {
                names.insert(stem.to_owned(), ());
            }
        }
        if !self.root.as_os_str().is_empty() {
            for candidate_dir in [
                self.root.join("minecraft/textures/item"),
                self.root.join("assets/minecraft/textures/item"),
            ] {
                if let Ok(entries) = fs::read_dir(candidate_dir) {
                    for ent in entries.flatten() {
                        let p = ent.path();
                        if p.extension().is_some_and(|e| e == "png")
                            && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                        {
                            names.insert(stem.to_owned(), ());
                        }
                    }
                }
            }
        }
        if let Some(jar) = &self.jar {
            for key in jar.list_keys_with_prefix("assets/minecraft/textures/item/") {
                if let Some(rest) = key.strip_prefix("assets/minecraft/textures/item/")
                    && let Some(stem) = rest.strip_suffix(".png")
                    && !stem.contains('/')
                {
                    names.insert(stem.to_owned(), ());
                }
            }
        }
        names.into_keys().collect()
    }

    /// Discovers all available `minecraft/textures/block/*.png` texture names (without `.png`).
    pub fn list_available_block_textures(&self) -> Vec<String> {
        let mut names = BTreeMap::new();
        for key in self.objects.keys() {
            if let Some(rest) = key.strip_prefix("minecraft/textures/block/")
                && let Some(stem) = rest.strip_suffix(".png")
                && !stem.contains('/')
            {
                names.insert(stem.to_owned(), ());
            }
        }
        if !self.root.as_os_str().is_empty() {
            for candidate_dir in [
                self.root.join("minecraft/textures/block"),
                self.root.join("assets/minecraft/textures/block"),
            ] {
                if let Ok(entries) = fs::read_dir(candidate_dir) {
                    for ent in entries.flatten() {
                        let p = ent.path();
                        if p.extension().is_some_and(|e| e == "png")
                            && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                        {
                            names.insert(stem.to_owned(), ());
                        }
                    }
                }
            }
        }
        if let Some(jar) = &self.jar {
            for key in jar.list_keys_with_prefix("assets/minecraft/textures/block/") {
                if let Some(rest) = key.strip_prefix("assets/minecraft/textures/block/")
                    && let Some(stem) = rest.strip_suffix(".png")
                    && !stem.contains('/')
                {
                    names.insert(stem.to_owned(), ());
                }
            }
        }
        names.into_keys().collect()
    }

    /// Stitches all built-in + local `minecraft/textures/block/*.png` tiles (up to `2,048` tiles)
    /// into a single `256 x H` RGBA8 2D texture sheet and registers `.png.mcmeta` animations.
    pub fn build_block_atlas(&self) -> BlockTextureAtlas {
        const BUILTINS: [(u8, Option<&str>); BUILTIN_TILE_COUNT] = [
            (LAYER_GRASS_TOP, Some("grass_block_top")),
            (LAYER_GRASS_SIDE, Some("grass_block_side")),
            (LAYER_DIRT, Some("dirt")),
            (LAYER_STONE, Some("stone")),
            (LAYER_COBBLESTONE, Some("cobblestone")),
            (LAYER_OAK_PLANKS, Some("oak_planks")),
            (LAYER_OAK_LOG_SIDE, Some("oak_log")),
            (LAYER_OAK_LOG_TOP, Some("oak_log_top")),
            (LAYER_OAK_LEAVES, Some("oak_leaves")),
            (LAYER_SAND, Some("sand")),
            (LAYER_WATER, Some("water_still")),
            (LAYER_GLASS, Some("glass")),
            (LAYER_GLOWSTONE, Some("glowstone")),
            (LAYER_DEEPSLATE, Some("deepslate")),
            (LAYER_BEDROCK, Some("bedrock")),
            (LAYER_TINTED_SOLID, None),
            (LAYER_TORCH, Some("torch")),
            (LAYER_LANTERN, Some("lantern")),
            (LAYER_OAK_DOOR_TOP, Some("oak_door_top")),
            (LAYER_OAK_DOOR_BOTTOM, Some("oak_door_bottom")),
            (LAYER_CHEST_FRONT, None),
            (LAYER_FURNACE_FRONT, Some("furnace_front")),
            (LAYER_CRAFTING_TOP, Some("crafting_table_top")),
            (LAYER_RED_WOOL, Some("red_wool")),
            (LAYER_LAVA, Some("lava_still")),
            (LAYER_FIRE, Some("fire_0")),
        ];

        let mut tile_list: Vec<[u8; TILE_BYTES]> = Vec::with_capacity(64);
        let mut tile_by_name: HashMap<String, u16> = HashMap::new();
        let mut animations: Vec<AnimatedAtlasSprite> = Vec::new();
        let mut loaded_mojang_pngs = 0usize;

        for (layer, maybe_stem) in BUILTINS {
            let tile_id = u16::from(layer);
            if let Some(stem) = maybe_stem {
                tile_by_name.insert(stem.to_owned(), tile_id);
                if let Some(raw_bytes) = self.read_block_png_bytes(stem)
                    && let Some(frames) = decode_png_frames_16x16_rgba(&raw_bytes)
                    && !frames.is_empty()
                {
                    tile_list.push(frames[0]);
                    loaded_mojang_pngs += 1;
                    if frames.len() > 1 {
                        let meta = self
                            .read_block_mcmeta_string(stem)
                            .and_then(|s| parse_mcmeta_animation(&s, frames.len()))
                            .unwrap_or_else(|| default_strip_animation(frames.len(), 2));
                        if let Some(anim) = build_animated_sprite(tile_id, frames, &meta) {
                            animations.push(anim);
                        }
                    }
                    continue;
                }
            }
            let proc_tile = generate_procedural_tile(layer);
            tile_list.push(proc_tile);

            // Built-in clean-room procedural shimmer animation for water/lava when no Mojang assets exist!
            if layer == LAYER_WATER {
                let f1 = generate_procedural_water_frame(1);
                let f2 = generate_procedural_water_frame(2);
                let f3 = generate_procedural_water_frame(3);
                let frames = vec![proc_tile, f1, f2, f3];
                let meta = default_strip_animation(4, 4);
                if let Some(anim) = build_animated_sprite(tile_id, frames, &meta) {
                    animations.push(anim);
                }
            } else if layer == LAYER_LAVA {
                let f1 = generate_procedural_lava_frame(1);
                let f2 = generate_procedural_lava_frame(2);
                let f3 = generate_procedural_lava_frame(3);
                let frames = vec![proc_tile, f1, f2, f3];
                let meta = default_strip_animation(4, 6);
                if let Some(anim) = build_animated_sprite(tile_id, frames, &meta) {
                    animations.push(anim);
                }
            }
        }

        // Stitch every additional `minecraft/textures/block/*.png` present in `--assets-dir`!
        for stem in self.list_available_block_textures() {
            if tile_by_name.contains_key(&stem) || tile_list.len() >= 2040 {
                continue;
            }
            if let Some(raw_bytes) = self.read_block_png_bytes(&stem)
                && let Some(frames) = decode_png_frames_16x16_rgba(&raw_bytes)
                && !frames.is_empty()
            {
                let tile_id = tile_list.len() as u16;
                tile_list.push(frames[0]);
                tile_by_name.insert(stem.clone(), tile_id);
                loaded_mojang_pngs += 1;
                if frames.len() > 1 {
                    let meta = self
                        .read_block_mcmeta_string(&stem)
                        .and_then(|s| parse_mcmeta_animation(&s, frames.len()))
                        .unwrap_or_else(|| default_strip_animation(frames.len(), 2));
                    if let Some(anim) = build_animated_sprite(tile_id, frames, &meta) {
                        animations.push(anim);
                    }
                }
            }
        }

        let rows = tile_list.len().div_ceil(ATLAS_COLUMNS as usize).max(2);
        let height = (rows as u32) * TILE_SIZE;
        let mut pixels = vec![0u8; (ATLAS_WIDTH_PX as usize) * (height as usize) * 4];
        for (idx, tile) in tile_list.iter().enumerate() {
            BlockTextureAtlas::write_tile_into_sheet(&mut pixels, idx as u16, tile);
        }

        BlockTextureAtlas {
            width: ATLAS_WIDTH_PX,
            height,
            columns: ATLAS_COLUMNS,
            tile_count: tile_list.len(),
            pixels,
            loaded_mojang_pngs,
            tile_by_name,
            animations,
        }
    }
}

fn default_strip_animation(frame_count: usize, frametime: u32) -> McmetaAnimation {
    McmetaAnimation {
        frametime: frametime.max(1),
        interpolate: false,
        frames: (0..frame_count).map(|i| (i, None)).collect(),
    }
}

fn build_animated_sprite(
    tile_id: u16,
    frames: Vec<[u8; TILE_BYTES]>,
    meta: &McmetaAnimation,
) -> Option<AnimatedAtlasSprite> {
    if frames.len() < 2 {
        return None;
    }
    let default_ft = meta.frametime.max(1);
    let mut schedule = Vec::new();
    let mut total_ticks = 0u32;
    if meta.frames.is_empty() {
        for idx in 0..frames.len() {
            schedule.push((idx, default_ft));
            total_ticks = total_ticks.saturating_add(default_ft);
        }
    } else {
        for &(idx, custom_time) in &meta.frames {
            if idx < frames.len() {
                let dur = custom_time.unwrap_or(default_ft).max(1);
                schedule.push((idx, dur));
                total_ticks = total_ticks.saturating_add(dur);
            }
        }
    }
    if schedule.is_empty() || total_ticks == 0 {
        return None;
    }
    Some(AnimatedAtlasSprite {
        tile_id,
        frames,
        schedule,
        total_ticks,
        interpolate: meta.interpolate,
        last_uploaded_step: None,
    })
}

/// Parses a Mojang `.png.mcmeta` `{"animation": {"frametime": N, "interpolate": bool, "frames": [...]}}` file.
pub fn parse_mcmeta_animation(raw_json: &str, frame_count: usize) -> Option<McmetaAnimation> {
    let root: serde_json::Value = serde_json::from_str(raw_json).ok()?;
    let anim = root.get("animation")?;
    let frametime = anim
        .get("frametime")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .clamp(1, 2400) as u32;
    let interpolate = anim
        .get("interpolate")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut frames = Vec::new();
    if let Some(arr) = anim.get("frames").and_then(|v| v.as_array()) {
        for entry in arr {
            if let Some(idx) = entry.as_u64() {
                frames.push((idx as usize, None));
            } else if let Some(obj) = entry.as_object()
                && let Some(idx) = obj.get("index").and_then(|v| v.as_u64())
            {
                let ft = obj
                    .get("time")
                    .and_then(|v| v.as_u64())
                    .map(|t| t.clamp(1, 2400) as u32);
                frames.push((idx as usize, ft));
            }
        }
    } else {
        for idx in 0..frame_count {
            frames.push((idx, None));
        }
    }
    Some(McmetaAnimation {
        frametime,
        interpolate,
        frames,
    })
}

/// Decodes all vertical `16x16` frames from a PNG image (e.g. `16x16` static or `16x(16*N)` animated strip)
/// without panicking on malformed input.
/// Compact `8x8` bitmask + proportional advance width table (`0x00..=0x7F`).
pub type AsciiFontGlyphs = [([u8; 8], u8); 128];

/// Decoded RGBA8 image loaded at runtime from the player's local assets or `.jar`.
#[derive(Debug, Clone)]
pub struct RawRgbaImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Optional runtime-loaded Minecraft GUI sprites from the player's own local `.jar` / assets dir.
/// Zero Mojang files are bundled or redistributed; every field is `None` when not installed locally.
#[derive(Debug, Clone, Default)]
pub struct RuntimeGuiTextures {
    pub logo_minecraft: Option<RawRgbaImage>,
    pub logo_edition: Option<RawRgbaImage>,
    pub button_normal: Option<RawRgbaImage>,
    pub button_hover: Option<RawRgbaImage>,
    pub button_disabled: Option<RawRgbaImage>,
    pub slider_normal: Option<RawRgbaImage>,
    pub slider_hover: Option<RawRgbaImage>,
    pub slider_handle: Option<RawRgbaImage>,
    pub slider_handle_hover: Option<RawRgbaImage>,
    pub header_separator: Option<RawRgbaImage>,
    pub footer_separator: Option<RawRgbaImage>,
    pub font_ascii: Option<RawRgbaImage>,
    pub ping_bars: [Option<RawRgbaImage>; 5],
    pub ping_unreachable: Option<RawRgbaImage>,
    pub hud_hotbar: Option<RawRgbaImage>,
    pub hud_hotbar_sel: Option<RawRgbaImage>,
    pub hud_hotbar_offhand_left: Option<RawRgbaImage>,
    pub hud_crosshair: Option<RawRgbaImage>,
    pub hud_xp_bg: Option<RawRgbaImage>,
    pub hud_xp_fill: Option<RawRgbaImage>,
    pub heart_container: Option<RawRgbaImage>,
    pub heart_full: Option<RawRgbaImage>,
    pub heart_half: Option<RawRgbaImage>,
    pub heart_hardcore_full: Option<RawRgbaImage>,
    pub heart_hardcore_half: Option<RawRgbaImage>,
    pub food_empty: Option<RawRgbaImage>,
    pub food_full: Option<RawRgbaImage>,
    pub food_half: Option<RawRgbaImage>,
    pub armor_empty: Option<RawRgbaImage>,
    pub armor_full: Option<RawRgbaImage>,
    pub armor_half: Option<RawRgbaImage>,
    pub air_full: Option<RawRgbaImage>,
    pub air_empty: Option<RawRgbaImage>,
    pub container_bgs: HashMap<String, RawRgbaImage>,
    pub item_sprites: HashMap<String, RawRgbaImage>,
    pub splashes: Vec<String>,
}

impl RuntimeGuiTextures {
    pub fn loaded_sprite_count(&self) -> usize {
        let opts = [
            self.logo_minecraft.is_some(),
            self.logo_edition.is_some(),
            self.button_normal.is_some(),
            self.button_hover.is_some(),
            self.button_disabled.is_some(),
            self.font_ascii.is_some(),
            self.ping_unreachable.is_some(),
            self.hud_hotbar.is_some(),
            self.hud_hotbar_sel.is_some(),
            self.hud_hotbar_offhand_left.is_some(),
            self.hud_crosshair.is_some(),
            self.hud_xp_bg.is_some(),
            self.hud_xp_fill.is_some(),
            self.heart_container.is_some(),
            self.heart_full.is_some(),
            self.heart_half.is_some(),
            self.food_empty.is_some(),
            self.food_full.is_some(),
            self.food_half.is_some(),
            self.armor_empty.is_some(),
            self.armor_full.is_some(),
            self.armor_half.is_some(),
            self.air_full.is_some(),
            self.air_empty.is_some(),
        ];
        opts.into_iter().filter(|&b| b).count()
            + self.ping_bars.iter().filter(|p| p.is_some()).count()
    }
}

/// Square RGBA8 cubemap faces loaded at runtime from `panorama_0..5.png`.
#[derive(Debug, Clone)]
pub struct PanoramaCubemap {
    pub face_size: u32,
    pub faces: [Vec<u8>; 6],
}

pub fn decode_png_rgba_bounded(bytes: &[u8], max_dim: u32) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    if info.width == 0 || info.height == 0 || info.width > max_dim || info.height > max_dim {
        return None;
    }
    let buf_size = reader.output_buffer_size();
    if buf_size > 32 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; buf_size];
    let frame = reader.next_frame(&mut buf).ok()?;
    let data = &buf[..frame.buffer_size()];
    let w = frame.width;
    let h = frame.height;
    let px_count = (w as usize).checked_mul(h as usize)?;
    let rgba = match frame.color_type {
        png::ColorType::Rgba if data.len() >= px_count * 4 => data[..px_count * 4].to_vec(),
        png::ColorType::Rgb if data.len() >= px_count * 3 => {
            let mut out = Vec::with_capacity(px_count * 4);
            for &[r, g, b] in data[..px_count * 3].as_chunks::<3>().0 {
                out.extend_from_slice(&[r, g, b, 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha if data.len() >= px_count * 2 => {
            let mut out = Vec::with_capacity(px_count * 4);
            for &[v, a] in data[..px_count * 2].as_chunks::<2>().0 {
                out.extend_from_slice(&[v, v, v, a]);
            }
            out
        }
        png::ColorType::Grayscale if data.len() >= px_count => {
            let mut out = Vec::with_capacity(px_count * 4);
            for &v in &data[..px_count] {
                out.extend_from_slice(&[v, v, v, 255]);
            }
            out
        }
        _ => return None,
    };
    Some((w, h, rgba))
}

fn procedural_menu_dirt_16x16() -> [u8; TILE_BYTES] {
    // Clean-room 16x16 pixel-art soil texture for classic Minecraft menu backgrounds.
    let mut out = [0u8; TILE_BYTES];
    let palette: [[u8; 3]; 5] = [
        [134, 96, 67],
        [121, 85, 58],
        [108, 76, 51],
        [150, 108, 74],
        [89, 61, 41],
    ];
    for y in 0..16u32 {
        for x in 0..16u32 {
            let h = x
                .wrapping_mul(374_761_393)
                .wrapping_add(y.wrapping_mul(668_265_263))
                .rotate_left(13)
                .wrapping_mul(1_274_126_177);
            let sel = (h >> 24) as usize;
            let base = if sel.is_multiple_of(11) {
                [112, 108, 104] // rare tiny pebble fleck
            } else {
                palette[sel % palette.len()]
            };
            let idx = ((y * 16 + x) as usize) * 4;
            out[idx] = base[0];
            out[idx + 1] = base[1];
            out[idx + 2] = base[2];
            out[idx + 3] = 255;
        }
    }
    out
}

/// Checks `explicit` first; if it lacks both `indexes/` and `minecraft/`, searches standard local
/// Java Edition install paths on Windows and Linux so players automatically get their own assets.
pub fn auto_discover_assets_dir(explicit: &Path) -> PathBuf {
    let has_assets = |p: &Path| {
        p.join("indexes").is_dir()
            || p.join("minecraft").is_dir()
            || p.join("assets/minecraft").is_dir()
    };
    if has_assets(explicit) {
        return explicit.to_path_buf();
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let base = PathBuf::from(appdata);
        candidates.push(base.join(".minecraft/assets"));
        candidates.push(base.join(".tlauncher/legacy/Minecraft/game/assets"));
        candidates.push(base.join(".sklauncher/assets"));
        candidates.push(base.join("PrismLauncher/assets"));
        candidates.push(base.join("ModrinthApp/meta/assets"));
        candidates.push(base.join("MultiMC/assets"));
        candidates.push(base.join("ATLauncher/assets"));
        candidates.push(base.join(".feather/assets"));
        candidates.push(base.join("solara/assets"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let b = PathBuf::from(local);
        candidates.push(b.join("ModrinthApp/meta/assets"));
        candidates.push(b.join("Solara/assets"));
        candidates.push(b.join("SolaraLauncher/assets"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let p = PathBuf::from(profile);
        candidates.push(p.join("curseforge/minecraft/Install/assets"));
        candidates.push(p.join("Documents/curseforge/minecraft/Install/assets"));
        candidates.push(p.join(".lunarclient/offline/multiver/assets"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let h = PathBuf::from(home);
        candidates.push(h.join(".minecraft/assets"));
        candidates.push(h.join(".local/share/PrismLauncher/assets"));
        candidates
            .push(h.join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher/assets"));
        candidates.push(h.join(".local/share/ModrinthApp/meta/assets"));
        candidates.push(h.join(".local/share/multimc/assets"));
        candidates.push(h.join("Library/Application Support/minecraft/assets"));
    }
    for cand in candidates {
        if has_assets(&cand) {
            return cand;
        }
    }
    explicit.to_path_buf()
}

fn collect_jars_bounded(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    if depth == 0 || !dir.is_dir() || out.len() >= 128 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_dir() {
            collect_jars_bounded(&p, depth - 1, out);
        } else if p.extension().is_some_and(|e| e == "jar") && p.is_file() {
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !name.contains("server")
                && !name.contains("installer")
                && !name.contains("sources")
                && !name.contains("javadoc")
            {
                out.push(p);
            }
        }
    }
}

/// Automatically locates a player-owned Minecraft: Java Edition client `.jar` (preferring `26.4.1`).
pub fn auto_discover_client_jar(explicit_jar: Option<&Path>, assets_dir: &Path) -> Option<PathBuf> {
    if let Some(p) = explicit_jar
        && p.is_file()
    {
        return Some(p.to_path_buf());
    }

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(parent) = assets_dir.parent() {
        roots.push(parent.join("versions"));
        roots.push(parent.join("libraries/com/mojang/minecraft"));
        roots.push(parent.join("libraries/net/minecraft/client"));
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let b = PathBuf::from(appdata);
        roots.push(b.join(".minecraft/versions"));
        roots.push(b.join(".tlauncher/legacy/Minecraft/game/versions"));
        roots.push(b.join(".sklauncher/versions"));
        roots.push(b.join("PrismLauncher/libraries/com/mojang/minecraft"));
        roots.push(b.join("ModrinthApp/meta/versions"));
        roots.push(b.join("MultiMC/libraries/com/mojang/minecraft"));
        roots.push(b.join("ATLauncher/libraries/net/minecraft/client"));
        roots.push(b.join(".feather/versions"));
        roots.push(b.join("solara/versions"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let b = PathBuf::from(local);
        roots.push(b.join("ModrinthApp/meta/versions"));
        roots.push(b.join("Solara/versions"));
        roots.push(b.join("SolaraLauncher/versions"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let p = PathBuf::from(profile);
        roots.push(p.join("curseforge/minecraft/Install/versions"));
        roots.push(p.join("Documents/curseforge/minecraft/Install/versions"));
        roots.push(p.join(".lunarclient/offline/multiver"));
        roots.push(p.join(".minecraft/versions"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let h = PathBuf::from(home);
        roots.push(h.join(".minecraft/versions"));
        roots.push(h.join(".local/share/PrismLauncher/libraries/com/mojang/minecraft"));
        roots.push(
            h.join(
                ".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher/libraries/com/mojang/minecraft",
            ),
        );
        roots.push(h.join(".local/share/ModrinthApp/meta/versions"));
        roots.push(h.join(".local/share/multimc/libraries/com/mojang/minecraft"));
        roots.push(h.join("Library/Application Support/minecraft/versions"));
    }

    let mut found: Vec<PathBuf> = Vec::new();
    for root in roots {
        collect_jars_bounded(&root, 4, &mut found);
    }
    found.sort_by(|a, b| {
        let a_26 = a.to_string_lossy().contains("26.4.1");
        let b_26 = b.to_string_lossy().contains("26.4.1");
        b_26.cmp(&a_26).then_with(|| b.cmp(a))
    });
    found.dedup();
    found.into_iter().find(|p| {
        LocalJarArchive::open(p)
            .ok()
            .is_some_and(|j| j.has_minecraft_assets())
    })
}

pub fn decode_png_frames_16x16_rgba(bytes: &[u8]) -> Option<Vec<[u8; TILE_BYTES]>> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let buf_size = reader.output_buffer_size();
    if buf_size > 8 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; buf_size];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.width < TILE_SIZE || info.height < TILE_SIZE {
        return None;
    }

    let frame_w = info.width as usize;
    let frame_count = ((info.height as usize) / frame_w).clamp(1, 128);
    let stride = info.line_size;
    let scale = (frame_w / 16).max(1);
    let mut frames = Vec::with_capacity(frame_count);

    for f in 0..frame_count {
        let y_base = f * frame_w;
        let mut out = [0u8; TILE_BYTES];
        for y in 0..16usize {
            let sy = (y_base + y * scale).min(info.height as usize - 1);
            let row = &buf[(sy * stride)..((sy + 1) * stride)];
            for x in 0..16usize {
                let sx = (x * scale).min(frame_w - 1);
                let o = (y * 16 + x) * 4;
                match info.color_type {
                    png::ColorType::Rgba => {
                        let s = sx * 4;
                        out[o..o + 4].copy_from_slice(&row[s..s + 4]);
                    }
                    png::ColorType::Rgb => {
                        let s = sx * 3;
                        out[o] = row[s];
                        out[o + 1] = row[s + 1];
                        out[o + 2] = row[s + 2];
                        out[o + 3] = 255;
                    }
                    png::ColorType::GrayscaleAlpha => {
                        let s = sx * 2;
                        out[o] = row[s];
                        out[o + 1] = row[s];
                        out[o + 2] = row[s];
                        out[o + 3] = row[s + 1];
                    }
                    png::ColorType::Grayscale => {
                        let v = row[sx];
                        out[o] = v;
                        out[o + 1] = v;
                        out[o + 2] = v;
                        out[o + 3] = 255;
                    }
                    png::ColorType::Indexed => return None,
                }
            }
        }
        frames.push(out);
    }
    Some(frames)
}

/// Decodes the top `16x16` frame of a PNG image into `RGBA8`.
pub fn decode_png_16x16_rgba(bytes: &[u8]) -> Option<[u8; TILE_BYTES]> {
    decode_png_frames_16x16_rgba(bytes).and_then(|mut f| (!f.is_empty()).then(|| f.swap_remove(0)))
}

fn decode_png_256x256_rgb(bytes: &[u8]) -> Option<Vec<[u8; 3]>> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let buf_size = reader.output_buffer_size();
    if buf_size > 2 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; buf_size];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.width != 256 || info.height != 256 {
        return None;
    }
    let mut out = vec![[0u8; 3]; 256 * 256];
    let stride = info.line_size;
    for y in 0..256usize {
        let row = &buf[(y * stride)..((y + 1) * stride)];
        for x in 0..256usize {
            out[y * 256 + x] = match info.color_type {
                png::ColorType::Rgba => [row[x * 4], row[x * 4 + 1], row[x * 4 + 2]],
                png::ColorType::Rgb => [row[x * 3], row[x * 3 + 1], row[x * 3 + 2]],
                png::ColorType::GrayscaleAlpha => [row[x * 2], row[x * 2], row[x * 2]],
                png::ColorType::Grayscale => [row[x], row[x], row[x]],
                png::ColorType::Indexed => return None,
            };
        }
    }
    Some(out)
}

#[inline]
fn pixel_hash(seed: u32, x: usize, y: usize) -> i16 {
    let mut h = seed
        .wrapping_add((x as u32).wrapping_mul(374761393))
        .wrapping_add((y as u32).wrapping_mul(668265263));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    (((h >> 16) & 0x1F) as i16) - 16
}

#[inline]
fn clamp_u8(v: i16) -> u8 {
    v.clamp(0, 255) as u8
}

fn generate_procedural_water_frame(phase: usize) -> [u8; TILE_BYTES] {
    let mut out = [0u8; TILE_BYTES];
    for y in 0..16usize {
        for x in 0..16usize {
            let n = pixel_hash(10 * 977 + 17, x, (y + phase * 3) & 15);
            let crest = if ((y + phase * 2) * 2 + x / 2).is_multiple_of(7) {
                26
            } else {
                n / 2
            };
            // Neutral grayscale shimmer so `water_rgba(biome_id)` tints water per biome!
            let v = clamp_u8(214 + crest);
            let o = (y * 16 + x) * 4;
            out[o..o + 4].copy_from_slice(&[v, v, v, 212]);
        }
    }
    out
}

fn generate_procedural_lava_frame(phase: usize) -> [u8; TILE_BYTES] {
    let mut out = [0u8; TILE_BYTES];
    for y in 0..16usize {
        for x in 0..16usize {
            let n = pixel_hash(24 * 977 + 31, (x + phase) & 15, (y + phase * 2) & 15);
            let crust = ((x * 3 + y * 5 + phase * 3) % 11) < 3;
            let rgba = if crust {
                [clamp_u8(168 + n / 2), clamp_u8(48 + n / 3), 10, 255]
            } else {
                [248, clamp_u8(118 + n), clamp_u8(20 + n.max(0) / 3), 255]
            };
            let o = (y * 16 + x) * 4;
            out[o..o + 4].copy_from_slice(&rgba);
        }
    }
    out
}

/// Clean-room procedural `16x16` pixel-art voxel texture generator.
/// Note: `LAYER_GRASS_TOP`, `LAYER_OAK_LEAVES`, and `LAYER_WATER` are neutral grayscale detail
/// masks so per-vertex `BiomeColormaps` (`tintindex = 0` / water) tint them dynamically by biome!
pub fn generate_procedural_tile(layer: u8) -> [u8; TILE_BYTES] {
    if layer == LAYER_WATER {
        return generate_procedural_water_frame(0);
    }
    if layer == LAYER_LAVA {
        return generate_procedural_lava_frame(0);
    }
    let mut out = [0u8; TILE_BYTES];
    for y in 0..16usize {
        for x in 0..16usize {
            let n = pixel_hash(u32::from(layer) * 977 + 17, x, y);
            let rgba: [u8; 4] = match layer {
                LAYER_GRASS_TOP => {
                    let blade = if (x * 3 + y * 5).is_multiple_of(7) {
                        -16
                    } else {
                        n
                    };
                    let v = clamp_u8(224 + blade);
                    [v, v, v, 255]
                }
                LAYER_GRASS_SIDE => {
                    let overhang = 3 + ((x * 7 + 3) % 3);
                    if y < overhang {
                        [
                            clamp_u8(102 + n / 2),
                            clamp_u8(176 + n),
                            clamp_u8(74 + n / 2),
                            255,
                        ]
                    } else {
                        [
                            clamp_u8(134 + n),
                            clamp_u8(96 + (n * 2) / 3),
                            clamp_u8(67 + n / 2),
                            255,
                        ]
                    }
                }
                LAYER_DIRT => [
                    clamp_u8(134 + n),
                    clamp_u8(96 + (n * 2) / 3),
                    clamp_u8(67 + n / 2),
                    255,
                ],
                LAYER_STONE => {
                    let strata = if (y + x / 4).is_multiple_of(4) { -8 } else { 0 };
                    let v = clamp_u8(128 + n / 2 + strata);
                    [v, v, clamp_u8(i16::from(v) + 3), 255]
                }
                LAYER_COBBLESTONE => {
                    let mortar = (x + (y / 4) * 3).is_multiple_of(4) || y.is_multiple_of(4);
                    let base = if mortar { 82 } else { 122 + n };
                    let v = clamp_u8(base);
                    [v, v, clamp_u8(i16::from(v) + 2), 255]
                }
                LAYER_OAK_PLANKS => {
                    let seam = y.is_multiple_of(4) || (x == ((y / 4) * 7 + 5) % 16);
                    let d = if seam { -22 } else { n / 2 };
                    [clamp_u8(166 + d), clamp_u8(133 + d), clamp_u8(80 + d), 255]
                }
                LAYER_OAK_LOG_SIDE => {
                    let ridge = if x.is_multiple_of(3) { -14 } else { 6 };
                    [
                        clamp_u8(106 + ridge + n / 2),
                        clamp_u8(82 + ridge + n / 2),
                        clamp_u8(48 + ridge / 2),
                        255,
                    ]
                }
                LAYER_OAK_LOG_TOP => {
                    let border = x <= 1 || x >= 14 || y <= 1 || y >= 14;
                    if border {
                        [102, 79, 46, 255]
                    } else {
                        let ring = ((x.abs_diff(7).max(y.abs_diff(7))) % 2) as i16 * -10;
                        [
                            clamp_u8(176 + ring),
                            clamp_u8(142 + ring),
                            clamp_u8(88 + ring),
                            255,
                        ]
                    }
                }
                LAYER_OAK_LEAVES => {
                    let gap = (x * 5 + y * 3).is_multiple_of(11);
                    if gap {
                        [0, 0, 0, 0]
                    } else {
                        let d = if (x + y * 3).is_multiple_of(5) {
                            -26
                        } else {
                            n
                        };
                        let v = clamp_u8(216 + d);
                        [v, v, v, 255]
                    }
                }
                LAYER_SAND => {
                    let wave = if (y + x / 3).is_multiple_of(5) { -6 } else { 4 };
                    [
                        clamp_u8(222 + n / 2 + wave),
                        clamp_u8(210 + n / 2 + wave),
                        clamp_u8(164 + n / 2 + wave),
                        255,
                    ]
                }
                LAYER_GLASS => {
                    let frame = x == 0 || x == 15 || y == 0 || y == 15;
                    let streak = (x + y == 5) || (x + y == 6 && x > 1 && y > 1);
                    if frame {
                        [215, 240, 250, 220]
                    } else if streak {
                        [240, 252, 255, 180]
                    } else {
                        [190, 225, 240, 48]
                    }
                }
                LAYER_GLOWSTONE => {
                    let crystal = (((x * 5) ^ (y * 3)) & 3) == 0;
                    if crystal {
                        [255, 246, 188, 255]
                    } else {
                        [clamp_u8(218 + n), clamp_u8(172 + n), clamp_u8(84 + n), 255]
                    }
                }
                LAYER_DEEPSLATE => {
                    let v = clamp_u8(68 + n / 2);
                    [v, v, clamp_u8(i16::from(v) + 6), 255]
                }
                LAYER_BEDROCK => {
                    let dark = ((x * 13 + y * 7) & 3) == 0;
                    let v = if dark { 34 } else { clamp_u8(78 + n) };
                    [v, v, v, 255]
                }
                LAYER_TORCH => {
                    if y <= 2 {
                        [255, 244, 160, 255]
                    } else if y <= 4 {
                        [248, 168, 42, 255]
                    } else {
                        [clamp_u8(142 + n), clamp_u8(108 + n), clamp_u8(62 + n), 255]
                    }
                }
                LAYER_LANTERN => {
                    let frame = x <= 1 || x >= 14 || y <= 1 || y >= 14;
                    if frame {
                        [56, 60, 68, 255]
                    } else {
                        [255, 224, 132, 255]
                    }
                }
                LAYER_OAK_DOOR_TOP => {
                    let window = (3..=12).contains(&x)
                        && (3..=11).contains(&y)
                        && x != 7
                        && x != 8
                        && y != 7;
                    if window {
                        [0, 0, 0, 0]
                    } else {
                        [
                            clamp_u8(164 + n / 2),
                            clamp_u8(126 + n / 2),
                            clamp_u8(72 + n / 2),
                            255,
                        ]
                    }
                }
                LAYER_OAK_DOOR_BOTTOM => {
                    let panel = (3..=12).contains(&x) && (3..=12).contains(&y);
                    let d = if panel { -14 } else { n / 2 };
                    [clamp_u8(164 + d), clamp_u8(126 + d), clamp_u8(72 + d), 255]
                }
                LAYER_CHEST_FRONT => {
                    if (7..=8).contains(&x) && (5..=8).contains(&y) {
                        [216, 218, 224, 255]
                    } else if y == 5 || x == 0 || x == 15 || y == 0 || y == 15 {
                        [74, 52, 24, 255]
                    } else {
                        [
                            clamp_u8(176 + n / 2),
                            clamp_u8(128 + n / 2),
                            clamp_u8(56 + n / 2),
                            255,
                        ]
                    }
                }
                LAYER_FURNACE_FRONT => {
                    if (4..=11).contains(&x) && (8..=13).contains(&y) {
                        [38, 38, 42, 255]
                    } else {
                        let v = clamp_u8(118 + n / 2);
                        [v, v, clamp_u8(i16::from(v) + 4), 255]
                    }
                }
                LAYER_CRAFTING_TOP => {
                    let grid = x.is_multiple_of(5) || y.is_multiple_of(5);
                    if grid {
                        [88, 58, 30, 255]
                    } else {
                        [
                            clamp_u8(168 + n / 2),
                            clamp_u8(122 + n / 2),
                            clamp_u8(68 + n / 2),
                            255,
                        ]
                    }
                }
                LAYER_RED_WOOL => [
                    clamp_u8(196 + n / 2),
                    clamp_u8(42 + n / 3),
                    clamp_u8(48 + n / 3),
                    255,
                ],
                LAYER_FIRE => {
                    let h = 15usize.saturating_sub(y);
                    let tongue = ((x * 5 + y * 2) % 7) + h / 3;
                    if y < 4 || tongue < 3 {
                        [0, 0, 0, 0]
                    } else if y > 11 {
                        [255, 232, 92, 240]
                    } else {
                        [248, clamp_u8(122 + n / 2), 18, 228]
                    }
                }
                _ => {
                    let border = x == 0 || x == 15 || y == 0 || y == 15;
                    let v = if border { 236 } else { clamp_u8(248 + n / 4) };
                    [v, v, v, 255]
                }
            };
            let o = (y * 16 + x) * 4;
            out[o..o + 4].copy_from_slice(&rgba);
        }
    }
    out
}

/// Maps `(state_id, is_top_face, is_bottom_face, biome_id, colormaps)` to `(tile_id, vertex_tint_rgba)`.
pub fn block_face_material_biome(
    state_id: u32,
    is_top_face: bool,
    is_bottom_face: bool,
    biome_id: u32,
    colormaps: &BiomeColormaps,
) -> (u16, [u8; 4]) {
    const WHITE: [u8; 4] = [255, 255, 255, 255];
    let Some(block) = generated_blocks::block_by_state_id(state_id) else {
        return (u16::from(LAYER_TINTED_SOLID), [200, 80, 200, 255]);
    };
    let bare = block.name.strip_prefix("minecraft:").unwrap_or(block.name);
    match bare {
        "grass_block" => {
            if is_top_face {
                (u16::from(LAYER_GRASS_TOP), colormaps.grass_rgba(biome_id))
            } else if is_bottom_face {
                (u16::from(LAYER_DIRT), WHITE)
            } else {
                (u16::from(LAYER_GRASS_SIDE), WHITE)
            }
        }
        "dirt" | "coarse_dirt" => (u16::from(LAYER_DIRT), WHITE),
        "stone" | "andesite" => (u16::from(LAYER_STONE), WHITE),
        "cobblestone" => (u16::from(LAYER_COBBLESTONE), WHITE),
        "oak_planks" => (u16::from(LAYER_OAK_PLANKS), WHITE),
        "oak_log" => {
            if is_top_face || is_bottom_face {
                (u16::from(LAYER_OAK_LOG_TOP), WHITE)
            } else {
                (u16::from(LAYER_OAK_LOG_SIDE), WHITE)
            }
        }
        s if s.ends_with("_leaves") => (
            u16::from(LAYER_OAK_LEAVES),
            colormaps.foliage_rgba(biome_id, s),
        ),
        "sand" => (u16::from(LAYER_SAND), WHITE),
        "water" => (u16::from(LAYER_WATER), colormaps.water_rgba(biome_id)),
        "lava" => (u16::from(LAYER_LAVA), WHITE),
        "fire" | "soul_fire" => (u16::from(LAYER_FIRE), WHITE),
        "glass" => (u16::from(LAYER_GLASS), WHITE),
        "glowstone" => (u16::from(LAYER_GLOWSTONE), WHITE),
        "deepslate" => (u16::from(LAYER_DEEPSLATE), WHITE),
        "bedrock" => (u16::from(LAYER_BEDROCK), WHITE),
        "crafting_table" => {
            if is_top_face {
                (u16::from(LAYER_CRAFTING_TOP), WHITE)
            } else {
                (u16::from(LAYER_OAK_PLANKS), WHITE)
            }
        }
        "furnace" | "smoker" | "blast_furnace" => {
            if is_top_face || is_bottom_face {
                (u16::from(LAYER_STONE), WHITE)
            } else {
                (u16::from(LAYER_FURNACE_FRONT), WHITE)
            }
        }
        _ => (
            u16::from(LAYER_TINTED_SOLID),
            procedural_block_color(state_id, is_top_face),
        ),
    }
}

/// Legacy compatibility helper returning `(u8, [u8; 4])` at temperate Plains (`biome_id = 41`).
pub fn block_face_material(
    state_id: u32,
    is_top_face: bool,
    is_bottom_face: bool,
) -> (u8, [u8; 4]) {
    let (tile, rgba) = block_face_material_biome(
        state_id,
        is_top_face,
        is_bottom_face,
        41,
        &BiomeColormaps::default(),
    );
    (tile.min(255) as u8, rgba)
}

/// Clean-room procedural RGBA color (`[r, g, b, a]`) used for HUD icons, minimaps, and fallback blocks.
pub fn procedural_block_color(state_id: u32, is_top_face: bool) -> [u8; 4] {
    let Some(block) = generated_blocks::block_by_state_id(state_id) else {
        return [200, 80, 200, 255];
    };
    let bare = block.name.strip_prefix("minecraft:").unwrap_or(block.name);
    match bare {
        "grass_block" => {
            if is_top_face {
                [106, 176, 76, 255]
            } else {
                [134, 96, 67, 255]
            }
        }
        "dirt" | "coarse_dirt" => [134, 96, 67, 255],
        "stone" | "andesite" | "stone_stairs" | "stone_slab" => [128, 128, 132, 255],
        "cobblestone" | "cobblestone_stairs" | "cobblestone_slab" => [110, 110, 114, 255],
        "deepslate" => [72, 72, 78, 255],
        "bedrock" => [52, 52, 56, 255],
        "sand" => [219, 207, 163, 255],
        "sandstone" | "sandstone_stairs" | "sandstone_slab" | "sandstone_wall" => {
            if is_top_face {
                [228, 216, 170, 255]
            } else {
                [216, 202, 154, 255]
            }
        }
        "cactus" => [64, 146, 48, 255],
        "snow_block" => [244, 248, 252, 255],
        "ice" => [148, 196, 250, 210],
        "water" => [52, 116, 212, 200],
        "lava" => [244, 112, 22, 255],
        "obsidian" => [32, 22, 48, 255],
        "crying_obsidian" => [78, 28, 128, 255],
        "nether_portal" => [168, 48, 242, 195],
        "respawn_anchor" => [48, 26, 72, 255],
        "netherrack" => [118, 46, 46, 255],
        "nether_bricks" | "nether_brick_fence" | "nether_brick_stairs" | "nether_brick_slab" => {
            [62, 30, 36, 255]
        }
        "nether_wart_block" => [136, 26, 32, 255],
        "nether_wart" => [146, 32, 42, 255],
        "crimson_nylium" => {
            if is_top_face {
                [146, 44, 48, 255]
            } else {
                [112, 44, 46, 255]
            }
        }
        "crimson_stem" | "crimson_planks" => [116, 48, 72, 255],
        "warped_nylium" => {
            if is_top_face {
                [46, 134, 118, 255]
            } else {
                [98, 48, 56, 255]
            }
        }
        "warped_stem" | "warped_planks" => [46, 108, 104, 255],
        "warped_wart_block" => [28, 126, 116, 255],
        "shroomlight" => [246, 178, 78, 255],
        "soul_sand" => [82, 62, 48, 255],
        "soul_soil" => [72, 54, 42, 255],
        "basalt" => [76, 76, 86, 255],
        "blackstone" | "polished_blackstone_bricks" => [44, 40, 48, 255],
        "redstone_block" => [176, 24, 20, 255],
        "redstone_lamp" => {
            if generated_blocks::state_property(state_id, "lit") == Some("true") {
                [248, 208, 128, 255]
            } else {
                [98, 66, 42, 255]
            }
        }
        "target" => [236, 224, 208, 255],
        "daylight_detector" => [186, 166, 114, 255],
        "slime_block" => [118, 198, 92, 205],
        "honey_block" => [242, 178, 52, 210],
        "note_block" => [124, 78, 52, 255],
        "jukebox" => [96, 56, 40, 255],
        "gilded_blackstone" => [128, 96, 48, 255],
        "gold_block" => [246, 208, 64, 255],
        "magma_block" => [168, 68, 24, 255],
        "nether_quartz_ore" => [168, 118, 112, 255],
        "nether_gold_ore" => [156, 98, 46, 255],
        "ancient_debris" => [108, 74, 62, 255],
        "fire" => [252, 148, 34, 240],
        "soul_fire" => [72, 218, 242, 240],
        "oak_log" => [109, 85, 50, 255],
        "oak_leaves" => [76, 153, 56, 255],
        "birch_log" => {
            if is_top_face {
                [208, 196, 158, 255]
            } else {
                [234, 232, 226, 255]
            }
        }
        "birch_leaves" => [112, 168, 78, 255],
        "spruce_log" => [68, 48, 28, 255],
        "spruce_leaves" => [52, 98, 62, 255],
        "oak_planks" | "oak_stairs" | "oak_slab" | "oak_fence" | "oak_fence_gate"
        | "oak_trapdoor" => [162, 130, 78, 255],
        "spruce_planks" | "spruce_stairs" | "spruce_slab" | "spruce_fence" | "spruce_trapdoor"
        | "spruce_door" => [114, 84, 48, 255],
        "birch_planks" | "birch_stairs" | "birch_slab" | "birch_fence" | "birch_trapdoor"
        | "birch_door" => [196, 178, 122, 255],
        "cobblestone_wall" | "mossy_cobblestone" => [96, 118, 92, 255],
        "glass" | "glass_pane" => [210, 235, 245, 140],
        "iron_bars" => [168, 172, 178, 255],
        "glowstone" | "torch" | "wall_torch" | "lantern" => [248, 212, 120, 255],
        "soul_torch" | "soul_wall_torch" | "soul_lantern" => [108, 224, 236, 255],
        "coal_ore" | "deepslate_coal_ore" => [62, 62, 68, 255],
        "iron_ore" | "deepslate_iron_ore" => [186, 148, 122, 255],
        "gold_ore" | "deepslate_gold_ore" => [238, 198, 72, 255],
        "diamond_ore" | "deepslate_diamond_ore" => [88, 232, 224, 255],
        "crafting_table" => [156, 108, 62, 255],
        "furnace" | "smoker" | "blast_furnace" => [118, 118, 124, 255],
        "chest" | "trapped_chest" => [174, 126, 56, 255],
        "oak_door" => [166, 124, 72, 255],
        "ladder" => [158, 126, 74, 255],
        "red_bed" => [208, 46, 52, 255],
        "white_wool" | "white_bed" => [242, 244, 248, 255],
        other => {
            let mut h = 2166136261u32;
            for &b in other.as_bytes() {
                h ^= u32::from(b);
                h = h.wrapping_mul(16777619);
            }
            [
                96 + ((h & 0x7F) as u8),
                96 + (((h >> 8) & 0x7F) as u8),
                96 + (((h >> 16) & 0x7F) as u8),
                255,
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grass_block_has_green_top_and_brown_sides() {
        let grass = generated_blocks::default_state::GRASS_BLOCK;
        let top = procedural_block_color(grass, true);
        let side = procedural_block_color(grass, false);
        assert!(top[1] > top[0], "top of grass block should be green");
        assert!(
            side[0] > side[1],
            "side of grass block should be earthy brown"
        );
    }

    #[test]
    fn stitched_atlas_mcmeta_parser_and_biome_colormaps_work() {
        let mut atlas = BlockTextureAtlas::default();
        assert_eq!(atlas.width, 256);
        assert!(atlas.height >= 32);
        assert_eq!(
            atlas.pixels.len(),
            (atlas.width as usize) * (atlas.height as usize) * 4
        );
        assert_eq!(
            atlas.tile_for_texture("minecraft:block/stone"),
            Some(u16::from(LAYER_STONE))
        );
        for key in [
            "stone",
            "minecraft:stone",
            "block/stone",
            "block/stone.png",
            "textures/block/stone",
            "textures/block/stone.png",
            "minecraft:textures/block/stone",
            "minecraft:textures/block/stone.png",
            "minecraft:block/stone.png",
        ] {
            assert_eq!(
                atlas.tile_for_texture(key),
                Some(u16::from(LAYER_STONE)),
                "expected tile lookup for {key}"
            );
        }
        assert_eq!(atlas.tile_for_texture("textures/block/no_such_tile"), None);
        // Procedural water animation updates frame on tick step!
        let step0 = atlas.step_animations(0);
        let step4 = atlas.step_animations(4);
        assert!(!step0.is_empty() || !step4.is_empty());

        let meta = parse_mcmeta_animation(
            r#"{"animation":{"frametime":3,"interpolate":true,"frames":[0,{"index":2,"time":5},1]}}"#,
            4,
        )
        .expect("parse mcmeta");
        assert_eq!(meta.frametime, 3);
        assert!(meta.interpolate);
        assert_eq!(meta.frames, vec![(0, None), (2, Some(5)), (1, None)]);

        // Encode a 16x32 2-frame vertical strip PNG and verify multi-frame decode
        let mut raw_png = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut raw_png, 16, 32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().expect("png header");
            let mut img = vec![0u8; TILE_BYTES * 2];
            img[0..4].copy_from_slice(&[12, 34, 56, 255]);
            img[TILE_BYTES..TILE_BYTES + 4].copy_from_slice(&[90, 80, 70, 255]);
            writer.write_image_data(&img).expect("png data");
        }
        let frames = decode_png_frames_16x16_rgba(&raw_png).expect("decode 2-frame strip");
        assert_eq!(frames.len(), 2);
        assert_eq!(&frames[0][0..4], &[12, 34, 56, 255]);
        assert_eq!(&frames[1][0..4], &[90, 80, 70, 255]);

        let cmaps = BiomeColormaps::default();
        let plains_grass = cmaps.grass_rgba(solara_data::biomes::id::PLAINS);
        let badlands_grass = cmaps.grass_rgba(0);
        assert_ne!(plains_grass, badlands_grass);
        // Phase 29: MC 26.3 extended biome colormaps, sky & fog tints
        let cherry_grass = cmaps.grass_rgba(solara_data::biomes::id::CHERRY_GROVE);
        let dappled_grass = cmaps.grass_rgba(solara_data::biomes::id::DAPPLED_FOREST);
        let sulfur_water = cmaps.water_rgba(solara_data::biomes::id::SULFUR_CAVES);
        assert_ne!(cherry_grass, plains_grass);
        assert_ne!(dappled_grass, plains_grass);
        assert_eq!(sulfur_water, [0x34, 0xBF, 0x89, 204]);
        assert!(
            cmaps
                .fog_rgb(solara_data::biomes::id::SULFUR_CAVES)
                .is_some()
        );
        assert!(
            cmaps
                .fog_rgb(solara_data::biomes::id::PALE_GARDEN)
                .is_some()
        );
    }

    #[test]
    fn local_jar_archive_reads_store_and_deflate_entries_without_panicking() {
        use std::io::Write;
        assert!(parse_zip_central_dir(b"not a zip").is_none());

        let name_store = b"assets/minecraft/textures/block/demo.png";
        let payload_store = b"PNG_STORE_DATA";
        let name_defl = b"assets/minecraft/textures/font/ascii.png";
        let payload_defl = b"DEFLATE_ASCII_FONT_PAYLOAD_123456";
        let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        enc.write_all(payload_defl).unwrap();
        let comp_defl = enc.finish().unwrap();

        let mut zip = Vec::new();
        let mut cd = Vec::new();
        let entries: [(&[u8], u16, &[u8], u32); 2] = [
            (name_store, 0, payload_store, payload_store.len() as u32),
            (name_defl, 8, &comp_defl, payload_defl.len() as u32),
        ];
        for (name, method, body, uncomp_len) in entries {
            let lfh_off = zip.len() as u32;
            zip.extend_from_slice(b"PK\x03\x04");
            zip.extend_from_slice(&20u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&method.to_le_bytes());
            zip.extend_from_slice(&0u32.to_le_bytes()); // time/date
            zip.extend_from_slice(&0u32.to_le_bytes()); // crc
            zip.extend_from_slice(&(body.len() as u32).to_le_bytes());
            zip.extend_from_slice(&uncomp_len.to_le_bytes());
            zip.extend_from_slice(&(name.len() as u16).to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes()); // extra len
            zip.extend_from_slice(name);
            zip.extend_from_slice(body);

            cd.extend_from_slice(b"PK\x01\x02");
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&method.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&(body.len() as u32).to_le_bytes());
            cd.extend_from_slice(&uncomp_len.to_le_bytes());
            cd.extend_from_slice(&(name.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes()); // extra
            cd.extend_from_slice(&0u16.to_le_bytes()); // comment
            cd.extend_from_slice(&0u16.to_le_bytes()); // disk
            cd.extend_from_slice(&0u16.to_le_bytes()); // int attr
            cd.extend_from_slice(&0u32.to_le_bytes()); // ext attr
            cd.extend_from_slice(&lfh_off.to_le_bytes());
            cd.extend_from_slice(name);
        }
        let cd_off = zip.len() as u32;
        let cd_len = cd.len() as u32;
        zip.extend_from_slice(&cd);
        zip.extend_from_slice(b"PK\x05\x06");
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        zip.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        zip.extend_from_slice(&cd_len.to_le_bytes());
        zip.extend_from_slice(&cd_off.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());

        let tmp = std::env::temp_dir().join(format!("solara_jar_test_{}.jar", std::process::id()));
        std::fs::write(&tmp, &zip).unwrap();
        let assets = LocalMojangAssets::default().with_client_jar(&tmp);
        assert_eq!(
            assets.read_block_png_bytes("demo").as_deref(),
            Some(payload_store.as_slice())
        );
        assert_eq!(
            assets
                .read_asset_bytes("minecraft/textures/font/ascii.png")
                .as_deref(),
            Some(payload_defl.as_slice())
        );
        assert!(
            assets
                .list_available_block_textures()
                .contains(&"demo".to_string())
        );
        let _ = std::fs::remove_file(&tmp);
    }
}
