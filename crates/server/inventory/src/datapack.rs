use crate::item_stack::ItemStack;
use crate::recipes::CORE_RECIPES;
use flate2::read::DeflateDecoder;
use serde_json::Value;
use solara_data::generated_items;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

static ACTIVE_DATAPACK: OnceLock<RuntimeDataPack> = OnceLock::new();

pub fn init_active_datapack(dp: RuntimeDataPack) {
    let _ = ACTIVE_DATAPACK.set(dp);
}

pub fn active_datapack() -> Option<&'static RuntimeDataPack> {
    ACTIVE_DATAPACK.get()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmeltStationKind {
    Furnace,
    Blasting,
    Smoking,
    Campfire,
}

#[derive(Debug, Clone)]
pub enum RuntimeRecipeKind {
    CraftingShaped {
        width: u8,
        height: u8,
        /// `width * height` slots; empty vector means empty slot.
        slots: Vec<Vec<u32>>,
    },
    CraftingShapeless {
        ingredients: Vec<Vec<u32>>,
    },
    Smelting {
        station: SmeltStationKind,
        ingredient: Vec<u32>,
        cooking_ticks: u16,
        experience: f32,
    },
    Stonecutting {
        ingredient: Vec<u32>,
    },
}

#[derive(Debug, Clone)]
pub struct RuntimeRecipe {
    pub id: u32,
    pub key: String,
    pub group: String,
    /// `Registries.RECIPE_BOOK_CATEGORY` protocol ID (`0..=12`).
    pub category_id: u32,
    pub result: ItemStack,
    pub kind: RuntimeRecipeKind,
}

#[derive(Debug, Clone)]
pub struct LootEntry {
    pub item_id: Option<u32>,
    pub count_min: u8,
    pub count_max: u8,
    pub requires_silk_touch: bool,
    pub exclude_silk_touch: bool,
    pub fortune_bonus: bool,
    pub required_tool_items: Vec<u32>,
    pub random_chance: Option<f32>,
    pub children: Vec<LootEntry>,
    pub is_alternatives: bool,
}

#[derive(Debug, Clone)]
pub struct LootPool {
    pub rolls_min: u8,
    pub rolls_max: u8,
    pub entries: Vec<LootEntry>,
    pub requires_silk_touch: bool,
    pub required_tool_items: Vec<u32>,
    pub random_chance: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct BlockLootTable {
    pub pools: Vec<LootPool>,
}

#[derive(Debug, Clone)]
pub struct RuntimeDataPack {
    pub from_external_data: bool,
    pub item_tags: HashMap<String, Vec<u32>>,
    pub recipes: Vec<RuntimeRecipe>,
    pub block_loots: HashMap<String, BlockLootTable>,
}

impl Default for RuntimeDataPack {
    fn default() -> Self {
        Self::builtin_fallback()
    }
}

impl RuntimeDataPack {
    /// Minimal built-in fallback used only when no external Vanilla data-pack is configured.
    pub fn builtin_fallback() -> Self {
        let mut recipes = Vec::new();
        for (idx, r) in CORE_RECIPES.iter().enumerate() {
            let mut ingredients = Vec::new();
            for _ in 0..r.input_a.1 {
                ingredients.push(vec![r.input_a.0]);
            }
            if let Some((b_id, b_cnt)) = r.input_b {
                for _ in 0..b_cnt {
                    ingredients.push(vec![b_id]);
                }
            }
            recipes.push(RuntimeRecipe {
                id: idx as u32 + 1,
                key: format!("minecraft:{}", r.name),
                group: String::new(),
                category_id: 3, // crafting_misc
                result: r.output,
                kind: RuntimeRecipeKind::CraftingShapeless { ingredients },
            });
        }
        Self {
            from_external_data: false,
            item_tags: HashMap::new(),
            recipes,
            block_loots: HashMap::new(),
        }
    }

    /// Loads `data/minecraft/{tags/item,recipe,loot_table/blocks}` from an extracted folder
    /// or `.jar`/`.zip` file supplied locally by the server administrator.
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let mut raw_files: HashMap<String, Vec<u8>> = HashMap::new();
        if path.is_dir() {
            collect_dir_datapack_files(path, path, &mut raw_files)?;
        } else if path.is_file() {
            let bytes = fs::read(path)
                .map_err(|e| format!("failed to read data-pack {}: {e}", path.display()))?;
            collect_zip_datapack_files(&bytes, &mut raw_files)?;
        } else {
            return Err(format!("data-pack path not found: {}", path.display()));
        }

        let item_tags = parse_all_item_tags(&raw_files);
        let recipes = parse_all_recipes(&raw_files, &item_tags);
        let block_loots = parse_all_block_loots(&raw_files, &item_tags);
        if recipes.is_empty() && block_loots.is_empty() {
            return Err(format!(
                "no data/minecraft/{{recipe,loot_table}} JSONs found in {}",
                path.display()
            ));
        }

        Ok(Self {
            from_external_data: true,
            item_tags,
            recipes,
            block_loots,
        })
    }

    /// Matches a `2x2` or `3x3` crafting grid against loaded recipes (shaped & shapeless).
    pub fn match_crafting_grid(
        &self,
        grid: &[ItemStack],
        width: u8,
        height: u8,
    ) -> Option<ItemStack> {
        if grid.len() != (width as usize) * (height as usize) {
            return None;
        }
        let non_empty: Vec<u32> = grid
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| s.item_id)
            .collect();
        if non_empty.is_empty() {
            return None;
        }

        // Compute tight bounding box of non-empty inputs for shaped recipe matching.
        let mut min_x = width as usize;
        let mut max_x = 0usize;
        let mut min_y = height as usize;
        let mut max_y = 0usize;
        for y in 0..height as usize {
            for x in 0..width as usize {
                if !grid[y * width as usize + x].is_empty() {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        let sub_w = max_x - min_x + 1;
        let sub_h = max_y - min_y + 1;

        for recipe in &self.recipes {
            match &recipe.kind {
                RuntimeRecipeKind::CraftingShaped {
                    width: rw,
                    height: rh,
                    slots,
                } => {
                    if *rw as usize != sub_w || *rh as usize != sub_h {
                        continue;
                    }
                    let mut normal_ok = true;
                    let mut mirrored_ok = true;
                    for y in 0..sub_h {
                        for x in 0..sub_w {
                            let grid_item = grid[(min_y + y) * width as usize + (min_x + x)];
                            let req_normal = &slots[y * sub_w + x];
                            let req_mirror = &slots[y * sub_w + (sub_w - 1 - x)];
                            if !slot_matches(grid_item, req_normal) {
                                normal_ok = false;
                            }
                            if !slot_matches(grid_item, req_mirror) {
                                mirrored_ok = false;
                            }
                        }
                    }
                    if normal_ok || mirrored_ok {
                        return Some(recipe.result);
                    }
                }
                RuntimeRecipeKind::CraftingShapeless { ingredients } => {
                    if ingredients.len() != non_empty.len() {
                        continue;
                    }
                    let mut used = vec![false; non_empty.len()];
                    if match_shapeless_backtrack(ingredients, 0, &non_empty, &mut used) {
                        return Some(recipe.result);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Finds a matching smelting/blasting/smoking/campfire recipe for `input_item_id`.
    pub fn match_smelting(
        &self,
        station: SmeltStationKind,
        input_item_id: u32,
    ) -> Option<(ItemStack, u16, f32)> {
        for recipe in &self.recipes {
            if let RuntimeRecipeKind::Smelting {
                station: st,
                ingredient,
                cooking_ticks,
                experience,
            } = &recipe.kind
                && *st == station
                && ingredient.contains(&input_item_id)
            {
                return Some((recipe.result, *cooking_ticks, *experience));
            }
        }
        None
    }

    /// Evaluates a loaded block loot table with tool/silk-touch/fortune context.
    pub fn evaluate_block_drops(
        &self,
        block_key: &str,
        held_item_key: Option<&str>,
        silk_touch: bool,
        fortune_level: u8,
        seed: u64,
    ) -> Option<Vec<ItemStack>> {
        let short = block_key.strip_prefix("minecraft:").unwrap_or(block_key);
        let table = self
            .block_loots
            .get(short)
            .or_else(|| self.block_loots.get(block_key))?;
        let held_id = held_item_key.and_then(|k| generated_items::by_key(k).map(|i| i.id));
        let mut out = Vec::new();
        let mut rng_state = seed ^ 0x9E37_79B9_7F4A_7C15;

        for pool in &table.pools {
            if pool.requires_silk_touch && !silk_touch {
                continue;
            }
            if !pool.required_tool_items.is_empty()
                && !held_id.is_some_and(|id| pool.required_tool_items.contains(&id))
            {
                continue;
            }
            if let Some(chance) = pool.random_chance
                && next_f32(&mut rng_state) >= chance
            {
                continue;
            }
            let rolls = if pool.rolls_min >= pool.rolls_max {
                pool.rolls_min
            } else {
                let span = u64::from(pool.rolls_max) - u64::from(pool.rolls_min) + 1;
                pool.rolls_min
                    .saturating_add((next_u64(&mut rng_state) % span) as u8)
            };
            for _ in 0..rolls {
                for entry in &pool.entries {
                    eval_loot_entry(
                        entry,
                        held_id,
                        silk_touch,
                        fortune_level,
                        &mut rng_state,
                        &mut out,
                    );
                }
            }
        }
        Some(out)
    }

    /// Finds a loaded recipe by its numeric `RecipeDisplayId` (`id`).
    pub fn recipe_by_id(&self, id: u32) -> Option<&RuntimeRecipe> {
        self.recipes.iter().find(|r| r.id == id)
    }
}

fn slot_matches(stack: ItemStack, allowed: &[u32]) -> bool {
    if allowed.is_empty() {
        stack.is_empty()
    } else {
        !stack.is_empty() && allowed.contains(&stack.item_id)
    }
}

fn match_shapeless_backtrack(
    ingredients: &[Vec<u32>],
    idx: usize,
    inputs: &[u32],
    used: &mut [bool],
) -> bool {
    if idx == ingredients.len() {
        return true;
    }
    let req = &ingredients[idx];
    for (i, item_id) in inputs.iter().enumerate() {
        if !used[i] && req.contains(item_id) {
            used[i] = true;
            if match_shapeless_backtrack(ingredients, idx + 1, inputs, used) {
                return true;
            }
            used[i] = false;
        }
    }
    false
}

fn eval_loot_entry(
    entry: &LootEntry,
    held_id: Option<u32>,
    silk_touch: bool,
    fortune_level: u8,
    rng: &mut u64,
    out: &mut Vec<ItemStack>,
) -> bool {
    if entry.requires_silk_touch && !silk_touch {
        return false;
    }
    if entry.exclude_silk_touch && silk_touch {
        return false;
    }
    if !entry.required_tool_items.is_empty()
        && !held_id.is_some_and(|id| entry.required_tool_items.contains(&id))
    {
        return false;
    }
    if let Some(chance) = entry.random_chance {
        let boosted = (chance + fortune_level as f32 * 0.05).min(1.0);
        if next_f32(rng) >= boosted {
            return false;
        }
    }
    if entry.is_alternatives {
        for child in &entry.children {
            if eval_loot_entry(child, held_id, silk_touch, fortune_level, rng, out) {
                return true;
            }
        }
        return false;
    }
    if let Some(item_id) = entry.item_id {
        let mut cnt = if entry.count_min >= entry.count_max {
            entry.count_min
        } else {
            let span = u64::from(entry.count_max) - u64::from(entry.count_min) + 1;
            entry.count_min.saturating_add((next_u64(rng) % span) as u8)
        };
        if entry.fortune_bonus && fortune_level > 0 {
            let bonus = (next_u64(rng) % (fortune_level as u64 + 2)) as u8;
            if bonus > 1 {
                cnt = cnt.saturating_mul(bonus);
            }
        }
        if cnt > 0 {
            let max_s = ItemStack::new(item_id, 1).max_stack_size();
            let mut rem = cnt;
            while rem > 0 {
                let take = rem.min(max_s);
                out.push(ItemStack::new(item_id, take));
                rem = rem.saturating_sub(take);
            }
            return true;
        }
    }
    false
}

fn next_u64(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state >> 16
}

fn next_f32(state: &mut u64) -> f32 {
    ((next_u64(state) & 0x00FF_FFFF) as f32) / (0x0100_0000 as f32)
}

fn collect_dir_datapack_files(
    root: &Path,
    dir: &Path,
    out: &mut HashMap<String, Vec<u8>>,
) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|e| format!("failed to read dir {}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_dir_datapack_files(root, &path, out)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("json")
            && let Ok(rel) = path.strip_prefix(root)
        {
            let norm = rel.to_string_lossy().replace('\\', "/");
            if is_relevant_datapack_path(&norm)
                && let Ok(bytes) = fs::read(&path)
            {
                out.insert(norm, bytes);
            }
        }
    }
    Ok(())
}

fn is_safe_zip_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains('\0')
        && !path.contains(':')
        && path
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

fn collect_zip_datapack_files(
    bytes: &[u8],
    out: &mut HashMap<String, Vec<u8>>,
) -> Result<(), String> {
    let entries = read_zip_entries(bytes, |name| {
        is_safe_zip_path(name)
            && (is_relevant_datapack_path(name)
                || (name.starts_with("META-INF/versions/") && name.ends_with(".jar")))
    })?;
    let mut nested_jar: Option<Vec<u8>> = None;
    for (name, data) in entries {
        if is_relevant_datapack_path(&name) {
            out.insert(name, data);
        } else if name.starts_with("META-INF/versions/") && name.ends_with(".jar") {
            nested_jar = Some(data);
        }
    }
    if out.is_empty()
        && let Some(inner) = nested_jar
    {
        let inner_entries = read_zip_entries(&inner, is_relevant_datapack_path)?;
        out.extend(inner_entries);
    }
    Ok(())
}

fn is_relevant_datapack_path(path: &str) -> bool {
    if !is_safe_zip_path(path) {
        return false;
    }
    let p = path.strip_prefix("data/").unwrap_or(path);
    p.ends_with(".json")
        && (p.starts_with("minecraft/tags/item/")
            || p.starts_with("minecraft/recipe/")
            || p.starts_with("minecraft/loot_table/blocks/"))
}

const MAX_ZIP_ENTRIES: usize = 65_536;
const MAX_ZIP_JSON_BYTES: usize = 4 * 1024 * 1024;
const MAX_ZIP_NESTED_JAR_BYTES: usize = 96 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: usize = 160 * 1024 * 1024;

/// Minimal bounds-checked ZIP central directory reader supporting Stored (0) & Deflate (8).
fn read_zip_entries<F>(bytes: &[u8], mut filter: F) -> Result<HashMap<String, Vec<u8>>, String>
where
    F: FnMut(&str) -> bool,
{
    if bytes.len() < 22 {
        return Err("zip file too short".into());
    }
    let search_start = bytes.len().saturating_sub(65_557);
    let mut eocd = None;
    for i in (search_start..=bytes.len() - 22).rev() {
        if bytes[i..i + 4] == [0x50, 0x4b, 0x05, 0x06] {
            eocd = Some(i);
            break;
        }
    }
    let eocd = eocd.ok_or_else(|| "missing ZIP EOCD signature".to_string())?;
    let cd_size = u32::from_le_bytes([
        bytes[eocd + 12],
        bytes[eocd + 13],
        bytes[eocd + 14],
        bytes[eocd + 15],
    ]) as usize;
    let cd_offset = u32::from_le_bytes([
        bytes[eocd + 16],
        bytes[eocd + 17],
        bytes[eocd + 18],
        bytes[eocd + 19],
    ]) as usize;
    let Some(cd_end) = cd_offset.checked_add(cd_size) else {
        return Err("corrupt ZIP central directory bounds".into());
    };
    if cd_end > bytes.len() {
        return Err("corrupt ZIP central directory bounds".into());
    }

    let mut out = HashMap::new();
    let mut pos = cd_offset;
    let mut entry_count = 0usize;
    let mut total_bytes = 0usize;
    while pos.checked_add(46).is_some_and(|e| e <= cd_end) {
        if bytes[pos..pos + 4] != [0x50, 0x4b, 0x01, 0x02] {
            break;
        }
        entry_count += 1;
        if entry_count > MAX_ZIP_ENTRIES {
            return Err(format!("ZIP entry count exceeds limit {MAX_ZIP_ENTRIES}"));
        }
        let method = u16::from_le_bytes([bytes[pos + 10], bytes[pos + 11]]);
        let comp_size = u32::from_le_bytes([
            bytes[pos + 20],
            bytes[pos + 21],
            bytes[pos + 22],
            bytes[pos + 23],
        ]) as usize;
        let uncomp_size = u32::from_le_bytes([
            bytes[pos + 24],
            bytes[pos + 25],
            bytes[pos + 26],
            bytes[pos + 27],
        ]) as usize;
        let name_len = u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[pos + 30], bytes[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([bytes[pos + 32], bytes[pos + 33]]) as usize;
        let local_off = u32::from_le_bytes([
            bytes[pos + 42],
            bytes[pos + 43],
            bytes[pos + 44],
            bytes[pos + 45],
        ]) as usize;
        let header_end = pos + 46;
        let Some(name_end) = header_end.checked_add(name_len) else {
            return Err("corrupt ZIP entry name length".into());
        };
        if name_end > cd_end {
            break;
        }
        let name = String::from_utf8_lossy(&bytes[header_end..name_end]).into_owned();
        pos = match name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
        {
            Some(next) => next,
            None => return Err("corrupt ZIP central directory entry size".into()),
        };

        if !filter(&name) {
            continue;
        }
        let Some(local_hdr_end) = local_off.checked_add(30) else {
            return Err(format!("corrupt ZIP local header offset for {name}"));
        };
        if local_hdr_end > bytes.len() {
            continue;
        }
        if bytes[local_off..local_off + 4] != [0x50, 0x4b, 0x03, 0x04] {
            continue;
        }
        let entry_limit = if name.ends_with(".jar") {
            MAX_ZIP_NESTED_JAR_BYTES
        } else {
            MAX_ZIP_JSON_BYTES
        };
        if uncomp_size > entry_limit {
            return Err(format!(
                "ZIP entry {name} declares {uncomp_size} bytes, exceeds limit {entry_limit}"
            ));
        }
        let l_name_len =
            u16::from_le_bytes([bytes[local_off + 26], bytes[local_off + 27]]) as usize;
        let l_extra_len =
            u16::from_le_bytes([bytes[local_off + 28], bytes[local_off + 29]]) as usize;
        let Some(data_start) = local_hdr_end
            .checked_add(l_name_len)
            .and_then(|v| v.checked_add(l_extra_len))
        else {
            return Err(format!("corrupt ZIP local header length for {name}"));
        };
        let Some(data_end) = data_start.checked_add(comp_size) else {
            return Err(format!("corrupt ZIP compressed size for {name}"));
        };
        if data_end > bytes.len() {
            continue;
        }
        let compressed = &bytes[data_start..data_end];
        let decompressed = match method {
            0 => {
                if compressed.len() > entry_limit {
                    return Err(format!(
                        "ZIP entry {name} exceeds limit {entry_limit} bytes"
                    ));
                }
                compressed.to_vec()
            }
            8 => {
                let cap = entry_limit.saturating_add(1);
                let mut dec = DeflateDecoder::new(compressed).take(cap as u64);
                let mut buf = Vec::new();
                if dec.read_to_end(&mut buf).is_err() {
                    continue;
                }
                if buf.len() > entry_limit {
                    return Err(format!(
                        "ZIP entry {name} decompressed size exceeds limit {entry_limit} bytes"
                    ));
                }
                buf
            }
            _ => continue,
        };
        total_bytes = total_bytes.saturating_add(decompressed.len());
        if total_bytes > MAX_ZIP_TOTAL_BYTES {
            return Err(format!(
                "ZIP total decompressed size exceeds limit {MAX_ZIP_TOTAL_BYTES} bytes"
            ));
        }
        out.insert(name, decompressed);
    }
    Ok(out)
}

fn parse_all_item_tags(raw: &HashMap<String, Vec<u8>>) -> HashMap<String, Vec<u32>> {
    let mut raw_tags: HashMap<String, Vec<String>> = HashMap::new();
    for (path, bytes) in raw {
        let p = path.strip_prefix("data/").unwrap_or(path);
        let Some(rest) = p.strip_prefix("minecraft/tags/item/") else {
            continue;
        };
        let tag_key = format!("minecraft:{}", rest.strip_suffix(".json").unwrap_or(rest));
        if let Ok(Value::Object(obj)) = serde_json::from_slice::<Value>(bytes)
            && let Some(Value::Array(vals)) = obj.get("values")
        {
            let mut list = Vec::new();
            for v in vals {
                match v {
                    Value::String(s) => list.push(s.clone()),
                    Value::Object(m) => {
                        if let Some(Value::String(id)) = m.get("id") {
                            list.push(id.clone());
                        }
                    }
                    _ => {}
                }
            }
            raw_tags.insert(tag_key, list);
        }
    }

    let mut resolved = HashMap::new();
    for key in raw_tags.keys() {
        let mut seen = HashSet::new();
        let ids = resolve_tag_recursive(key, &raw_tags, &mut seen);
        resolved.insert(key.clone(), ids);
    }
    resolved
}

fn resolve_tag_recursive(
    tag_key: &str,
    raw_tags: &HashMap<String, Vec<String>>,
    seen: &mut HashSet<String>,
) -> Vec<u32> {
    if !seen.insert(tag_key.to_string()) {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(entries) = raw_tags.get(tag_key) {
        for entry in entries {
            if let Some(nested) = entry.strip_prefix('#') {
                out.extend(resolve_tag_recursive(nested, raw_tags, seen));
            } else if let Some(item) = generated_items::by_key(entry) {
                out.push(item.id);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn resolve_ingredient(val: &Value, item_tags: &HashMap<String, Vec<u32>>) -> Vec<u32> {
    match val {
        Value::String(s) => {
            if let Some(tag) = s.strip_prefix('#') {
                item_tags.get(tag).cloned().unwrap_or_default()
            } else {
                generated_items::by_key(s)
                    .map(|i| vec![i.id])
                    .unwrap_or_default()
            }
        }
        Value::Array(arr) => {
            let mut ids = Vec::new();
            for item in arr {
                ids.extend(resolve_ingredient(item, item_tags));
            }
            ids.sort_unstable();
            ids.dedup();
            ids
        }
        Value::Object(obj) => {
            if let Some(v) = obj.get("item").or_else(|| obj.get("id")) {
                resolve_ingredient(v, item_tags)
            } else if let Some(Value::String(tag)) = obj.get("tag") {
                item_tags.get(tag).cloned().unwrap_or_default()
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    }
}

fn parse_result_stack(val: Option<&Value>) -> Option<ItemStack> {
    let obj = val?.as_object()?;
    let id_str = obj.get("id")?.as_str()?;
    let item = generated_items::by_key(id_str)?;
    let raw_count = obj.get("count").and_then(|c| c.as_u64()).unwrap_or(1);
    let proto = ItemStack::new(item.id, 1);
    let max_s = u64::from(proto.max_stack_size());
    Some(proto.with_count(raw_count.clamp(1, max_s) as u8))
}

fn crafting_category_id(cat: Option<&str>) -> u32 {
    match cat.unwrap_or("misc") {
        "building" => 0,
        "redstone" => 1,
        "equipment" => 2,
        _ => 3,
    }
}

fn parse_all_recipes(
    raw: &HashMap<String, Vec<u8>>,
    item_tags: &HashMap<String, Vec<u32>>,
) -> Vec<RuntimeRecipe> {
    let mut keys: Vec<(&String, &Vec<u8>)> = raw
        .iter()
        .filter(|(p, _)| {
            let s = p.strip_prefix("data/").unwrap_or(p);
            s.starts_with("minecraft/recipe/")
        })
        .collect();
    keys.sort_by(|a, b| a.0.cmp(b.0));

    let mut recipes = Vec::new();
    let mut next_id = 1u32;
    'recipes: for (path, bytes) in keys {
        let Ok(Value::Object(obj)) = serde_json::from_slice::<Value>(bytes) else {
            continue;
        };
        let Some(r_type) = obj.get("type").and_then(|v| v.as_str()) else {
            continue;
        };
        let p = path.strip_prefix("data/").unwrap_or(path);
        let rest = p.strip_prefix("minecraft/recipe/").unwrap_or(p);
        let key = format!("minecraft:{}", rest.strip_suffix(".json").unwrap_or(rest));
        let group = obj
            .get("group")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let category = obj.get("category").and_then(|v| v.as_str());

        let Some(result) = parse_result_stack(obj.get("result")) else {
            continue;
        };

        let (kind, category_id) = match r_type {
            "minecraft:crafting_shaped" => {
                let Some(Value::Array(pattern_vals)) = obj.get("pattern") else {
                    continue;
                };
                let Some(Value::Object(key_map)) = obj.get("key") else {
                    continue;
                };
                let rows: Vec<&str> = pattern_vals.iter().filter_map(|v| v.as_str()).collect();
                let height = rows.len() as u8;
                let width = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0) as u8;
                if width == 0 || height == 0 || width > 3 || height > 3 {
                    continue;
                }
                let mut slots = Vec::with_capacity((width * height) as usize);
                for row in &rows {
                    let chars: Vec<char> = row.chars().collect();
                    for x in 0..width as usize {
                        let ch = chars.get(x).copied().unwrap_or(' ');
                        if ch == ' ' {
                            slots.push(Vec::new());
                        } else {
                            let k = ch.to_string();
                            let allowed = key_map
                                .get(&k)
                                .map(|v| resolve_ingredient(v, item_tags))
                                .unwrap_or_default();
                            if allowed.is_empty() {
                                continue 'recipes;
                            }
                            slots.push(allowed);
                        }
                    }
                }
                (
                    RuntimeRecipeKind::CraftingShaped {
                        width,
                        height,
                        slots,
                    },
                    crafting_category_id(category),
                )
            }
            "minecraft:crafting_shapeless" => {
                let Some(Value::Array(ing_vals)) = obj.get("ingredients") else {
                    continue;
                };
                let mut ingredients = Vec::with_capacity(ing_vals.len());
                for v in ing_vals {
                    let ids = resolve_ingredient(v, item_tags);
                    if ids.is_empty() {
                        continue 'recipes;
                    }
                    ingredients.push(ids);
                }
                if ingredients.is_empty() {
                    continue;
                }
                (
                    RuntimeRecipeKind::CraftingShapeless { ingredients },
                    crafting_category_id(category),
                )
            }
            "minecraft:smelting"
            | "minecraft:blasting"
            | "minecraft:smoking"
            | "minecraft:campfire_cooking" => {
                let Some(ing_val) = obj.get("ingredient") else {
                    continue;
                };
                let ingredient = resolve_ingredient(ing_val, item_tags);
                if ingredient.is_empty() {
                    continue;
                }
                let station = match r_type {
                    "minecraft:blasting" => SmeltStationKind::Blasting,
                    "minecraft:smoking" => SmeltStationKind::Smoking,
                    "minecraft:campfire_cooking" => SmeltStationKind::Campfire,
                    _ => SmeltStationKind::Furnace,
                };
                let default_ticks = match station {
                    SmeltStationKind::Blasting | SmeltStationKind::Smoking => 100,
                    SmeltStationKind::Campfire => 600,
                    SmeltStationKind::Furnace => 200,
                };
                let cooking_ticks = obj
                    .get("cookingtime")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(default_ticks as u64)
                    .min(u64::from(u16::MAX)) as u16;
                let experience = obj
                    .get("experience")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as f32;
                let cat_id = match station {
                    SmeltStationKind::Furnace => match category.unwrap_or("misc") {
                        "food" => 4,
                        "blocks" => 5,
                        _ => 6,
                    },
                    SmeltStationKind::Blasting => {
                        if category == Some("blocks") {
                            7
                        } else {
                            8
                        }
                    }
                    SmeltStationKind::Smoking => 9,
                    SmeltStationKind::Campfire => 12,
                };
                (
                    RuntimeRecipeKind::Smelting {
                        station,
                        ingredient,
                        cooking_ticks,
                        experience,
                    },
                    cat_id,
                )
            }
            "minecraft:stonecutting" => {
                let Some(ing_val) = obj.get("ingredient") else {
                    continue;
                };
                let ingredient = resolve_ingredient(ing_val, item_tags);
                if ingredient.is_empty() {
                    continue;
                }
                (RuntimeRecipeKind::Stonecutting { ingredient }, 10)
            }
            _ => continue,
        };

        recipes.push(RuntimeRecipe {
            id: next_id,
            key,
            group,
            category_id,
            result,
            kind,
        });
        next_id += 1;
    }
    recipes
}

fn parse_all_block_loots(
    raw: &HashMap<String, Vec<u8>>,
    item_tags: &HashMap<String, Vec<u32>>,
) -> HashMap<String, BlockLootTable> {
    let mut loots = HashMap::new();
    for (path, bytes) in raw {
        let p = path.strip_prefix("data/").unwrap_or(path);
        let Some(rest) = p.strip_prefix("minecraft/loot_table/blocks/") else {
            continue;
        };
        let block_short = rest.strip_suffix(".json").unwrap_or(rest).to_string();
        let Ok(Value::Object(obj)) = serde_json::from_slice::<Value>(bytes) else {
            continue;
        };
        let Some(Value::Array(pool_vals)) = obj.get("pools") else {
            continue;
        };
        let mut pools = Vec::new();
        for pv in pool_vals {
            if let Some(pool) = parse_loot_pool(pv, item_tags) {
                pools.push(pool);
            }
        }
        loots.insert(block_short, BlockLootTable { pools });
    }
    loots
}

fn parse_loot_pool(val: &Value, item_tags: &HashMap<String, Vec<u32>>) -> Option<LootPool> {
    let obj = val.as_object()?;
    let (rolls_min, rolls_max) = parse_number_provider(obj.get("rolls"), 1);
    let mut cond = ParsedConditions::default();
    if let Some(c) = obj.get("conditions").or_else(|| obj.get("condition")) {
        parse_conditions(c, item_tags, &mut cond);
    }
    let mut entries = Vec::new();
    if let Some(Value::Array(arr)) = obj.get("entries") {
        for ev in arr {
            if let Some(e) = parse_loot_entry(ev, item_tags) {
                entries.push(e);
            }
        }
    }
    Some(LootPool {
        rolls_min,
        rolls_max,
        entries,
        requires_silk_touch: cond.requires_silk_touch,
        required_tool_items: cond.required_tool_items,
        random_chance: cond.random_chance,
    })
}

fn parse_loot_entry(val: &Value, item_tags: &HashMap<String, Vec<u32>>) -> Option<LootEntry> {
    let obj = val.as_object()?;
    let etype = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let mut cond = ParsedConditions::default();
    if let Some(c) = obj.get("conditions").or_else(|| obj.get("condition")) {
        parse_conditions(c, item_tags, &mut cond);
    }
    let mut count_min = 1u8;
    let mut count_max = 1u8;
    let mut fortune_bonus = false;
    if let Some(Value::Array(funcs)) = obj.get("functions") {
        for f in funcs {
            if let Some(fo) = f.as_object() {
                match fo.get("function").and_then(|v| v.as_str()).unwrap_or("") {
                    "minecraft:set_count" => {
                        let (mn, mx) = parse_number_provider(fo.get("count"), 1);
                        count_min = mn;
                        count_max = mx;
                    }
                    "minecraft:apply_bonus" => {
                        fortune_bonus = true;
                    }
                    _ => {}
                }
            }
        }
    }

    match etype {
        "minecraft:item" => {
            let name = obj.get("name").and_then(|v| v.as_str())?;
            let item = generated_items::by_key(name)?;
            Some(LootEntry {
                item_id: Some(item.id),
                count_min,
                count_max,
                requires_silk_touch: cond.requires_silk_touch,
                exclude_silk_touch: cond.exclude_silk_touch,
                fortune_bonus,
                required_tool_items: cond.required_tool_items,
                random_chance: cond.random_chance,
                children: Vec::new(),
                is_alternatives: false,
            })
        }
        "minecraft:alternatives" => {
            let mut children = Vec::new();
            if let Some(Value::Array(arr)) = obj.get("children") {
                for ch in arr {
                    if let Some(c) = parse_loot_entry(ch, item_tags) {
                        children.push(c);
                    }
                }
            }
            Some(LootEntry {
                item_id: None,
                count_min: 1,
                count_max: 1,
                requires_silk_touch: cond.requires_silk_touch,
                exclude_silk_touch: cond.exclude_silk_touch,
                fortune_bonus: false,
                required_tool_items: cond.required_tool_items,
                random_chance: cond.random_chance,
                children,
                is_alternatives: true,
            })
        }
        _ => None,
    }
}

#[derive(Default)]
struct ParsedConditions {
    requires_silk_touch: bool,
    exclude_silk_touch: bool,
    required_tool_items: Vec<u32>,
    random_chance: Option<f32>,
}

fn parse_conditions(
    val: &Value,
    item_tags: &HashMap<String, Vec<u32>>,
    out: &mut ParsedConditions,
) {
    match val {
        Value::Array(arr) => {
            for v in arr {
                parse_conditions(v, item_tags, out);
            }
        }
        Value::Object(obj) => {
            let ctype = obj
                .get("condition")
                .or_else(|| obj.get("type"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match ctype {
                "minecraft:match_tool" => {
                    if let Some(pred) = obj.get("predicate").and_then(|v| v.as_object()) {
                        if let Some(items) = pred.get("items") {
                            out.required_tool_items
                                .extend(resolve_ingredient(items, item_tags));
                        }
                        if let Ok(pred_str) = serde_json::to_string(pred)
                            && pred_str.contains("silk_touch")
                        {
                            out.requires_silk_touch = true;
                        }
                    }
                }
                "minecraft:inverted" => {
                    if let Some(term) = obj.get("term") {
                        let mut sub = ParsedConditions::default();
                        parse_conditions(term, item_tags, &mut sub);
                        if sub.requires_silk_touch {
                            out.exclude_silk_touch = true;
                        }
                    }
                }
                "minecraft:random_chance" | "minecraft:table_bonus" => {
                    if let Some(ch) = obj.get("chance").and_then(|v| v.as_f64()) {
                        out.random_chance = Some(ch as f32);
                    } else if let Some(Value::Array(chances)) = obj.get("chances")
                        && let Some(first) = chances.first().and_then(|v| v.as_f64())
                    {
                        out.random_chance = Some(first as f32);
                    }
                }
                "minecraft:any_of" | "minecraft:all_of" => {
                    if let Some(terms) = obj.get("terms") {
                        parse_conditions(terms, item_tags, out);
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
}

fn parse_number_provider(val: Option<&Value>, default: u8) -> (u8, u8) {
    match val {
        Some(Value::Number(n)) => {
            let v = n.as_u64().unwrap_or(default as u64).min(u64::from(u8::MAX)) as u8;
            (v, v)
        }
        Some(Value::Object(obj)) => {
            let min = obj
                .get("min")
                .and_then(|v| v.as_u64())
                .unwrap_or(default as u64)
                .min(u64::from(u8::MAX)) as u8;
            let max = obj
                .get("max")
                .and_then(|v| v.as_u64())
                .unwrap_or(min as u64)
                .min(u64::from(u8::MAX)) as u8;
            (min, max.max(min))
        }
        _ => (default, default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::DeflateEncoder;
    use std::io::Write;

    fn build_single_entry_zip(
        name: &str,
        method: u16,
        data: &[u8],
        declared_uncomp: u32,
    ) -> Vec<u8> {
        let mut enc_data = Vec::new();
        if method == 8 {
            let mut e = DeflateEncoder::new(&mut enc_data, Compression::fast());
            e.write_all(data).expect("deflate");
            e.finish().expect("finish deflate");
        } else {
            enc_data.extend_from_slice(data);
        }
        let name_b = name.as_bytes();
        let mut zip = Vec::new();
        // Local file header
        zip.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&method.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&(enc_data.len() as u32).to_le_bytes());
        zip.extend_from_slice(&declared_uncomp.to_le_bytes());
        zip.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(name_b);
        zip.extend_from_slice(&enc_data);

        let cd_offset = zip.len() as u32;
        // Central directory header
        zip.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&method.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&(enc_data.len() as u32).to_le_bytes());
        zip.extend_from_slice(&declared_uncomp.to_le_bytes());
        zip.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(name_b);

        let cd_size = (zip.len() as u32) - cd_offset;
        // End of central directory
        zip.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&cd_size.to_le_bytes());
        zip.extend_from_slice(&cd_offset.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip
    }

    #[test]
    fn read_zip_entries_accepts_valid_and_rejects_deflate_bomb() {
        let payload = br#"{"type":"minecraft:crafting_shapeless"}"#;
        let ok_zip = build_single_entry_zip(
            "data/minecraft/recipe/test.json",
            8,
            payload,
            payload.len() as u32,
        );
        let parsed = read_zip_entries(&ok_zip, is_relevant_datapack_path).expect("valid zip");
        assert_eq!(
            parsed
                .get("data/minecraft/recipe/test.json")
                .map(Vec::as_slice),
            Some(payload.as_slice())
        );

        // Spoofed small declared uncompressed size hiding a > 4 MiB deflate stream.
        let bomb_raw = vec![0u8; MAX_ZIP_JSON_BYTES + 4096];
        let bomb_zip = build_single_entry_zip("data/minecraft/recipe/bomb.json", 8, &bomb_raw, 16);
        let err = read_zip_entries(&bomb_zip, is_relevant_datapack_path)
            .expect_err("zip bomb must be rejected");
        assert!(err.contains("exceeds limit"), "unexpected error: {err}");
    }

    #[test]
    fn datapack_rejects_zip_slip_and_clamps_counts_and_unknown_ingredients() {
        assert!(!is_relevant_datapack_path(
            "data/minecraft/recipe/../../etc/passwd.json"
        ));
        assert!(!is_relevant_datapack_path(
            "data/minecraft/recipe/a\\..\\b.json"
        ));
        assert!(!is_relevant_datapack_path(
            "data/minecraft/recipe/bad\0.json"
        ));
        assert!(!is_safe_zip_path("META-INF/versions/../evil.jar"));
        assert!(is_relevant_datapack_path("data/minecraft/recipe/ok.json"));

        // Result count > max_stack_size and u8 overflow (256) clamp cleanly instead of wrapping.
        let mut raw = HashMap::new();
        raw.insert(
            "data/minecraft/recipe/bad_shaped.json".to_string(),
            br#"{"type":"minecraft:crafting_shaped","pattern":["X"],"key":{"X":"minecraft:not_a_real_item"},"result":{"id":"minecraft:diamond","count":1}}"#.to_vec(),
        );
        raw.insert(
            "data/minecraft/recipe/bad_shapeless.json".to_string(),
            br#"{"type":"minecraft:crafting_shapeless","ingredients":["minecraft:diamond","minecraft:not_a_real_item"],"result":{"id":"minecraft:emerald","count":1}}"#.to_vec(),
        );
        raw.insert(
            "data/minecraft/recipe/clamped_pearl.json".to_string(),
            br#"{"type":"minecraft:crafting_shapeless","ingredients":["minecraft:diamond"],"result":{"id":"minecraft:ender_pearl","count":256}}"#.to_vec(),
        );
        let recipes = parse_all_recipes(&raw, &HashMap::new());
        assert_eq!(recipes.len(), 1);
        assert_eq!(recipes[0].result.count, 16);

        // Loot rolls_max=255 must not overflow u8, and oversized drops split to max_stack_size.
        let loot_json = br#"{"type":"minecraft:block","pools":[{"rolls":{"min":0,"max":255},"entries":[{"type":"minecraft:item","name":"minecraft:ender_pearl","functions":[{"function":"minecraft:set_count","count":{"min":20,"max":20}}]}]}]}"#;
        let mut lraw = HashMap::new();
        lraw.insert(
            "data/minecraft/loot_table/blocks/test_ore.json".to_string(),
            loot_json.to_vec(),
        );
        let dp = RuntimeDataPack {
            from_external_data: true,
            item_tags: HashMap::new(),
            recipes,
            block_loots: parse_all_block_loots(&lraw, &HashMap::new()),
        };
        let drops = dp
            .evaluate_block_drops("minecraft:test_ore", None, false, 0, 123)
            .expect("loot");
        assert!(drops.iter().all(|s| s.count <= s.max_stack_size()));
    }
}
