//! Lossless Anvil `.mca` NBT serialization and deserialization for all 9 `LiveWorld` block-entity maps.

use crate::world_state::HopperBlockEntity;
use server_block_entity::{
    BREWING_FUEL_USES_PER_POWDER, BREWING_TOTAL_TIME_TICKS, BeaconBlockEntity,
    BrewingStandBlockEntity, ChestBlockEntity, FurnaceBlockEntity,
};
use server_effects::{potion_id_from_name, potion_name};
use server_inventory::item_stack::{NO_POTION_ID, NO_TRIM_ID};
use server_inventory::{ItemStack, enchantment_from_name, enchantment_name};
use server_protocol::nbt::NbtTag;
use server_world::ChunkPos;
use solara_data::{
    TRIM_MATERIALS, TRIM_PATTERNS, generated_effects, generated_items, trim_material_info,
    trim_pattern_name,
};
use std::collections::{HashMap, HashSet};
use tracing::warn;

pub(crate) type BlockPos = (i32, i32, i32);

/// Decoded contents of all 9 persisted `LiveWorld` block-entity maps.
#[derive(Debug, Default)]
pub(crate) struct LoadedBlockEntities {
    pub chests: HashMap<BlockPos, ChestBlockEntity>,
    pub furnaces: HashMap<BlockPos, FurnaceBlockEntity>,
    pub brewing_stands: HashMap<BlockPos, BrewingStandBlockEntity>,
    pub beacons: HashMap<BlockPos, BeaconBlockEntity>,
    pub shulker_boxes: HashMap<BlockPos, [ItemStack; 27]>,
    pub hoppers: HashMap<BlockPos, HopperBlockEntity>,
    pub dispensers: HashMap<BlockPos, [ItemStack; 9]>,
    pub crafters: HashMap<BlockPos, [ItemStack; 9]>,
    pub jukeboxes: HashMap<BlockPos, u32>,
}

impl LoadedBlockEntities {
    /// Hydrates a slice of Anvil `block_entities` NBT tags into these maps, skipping malformed or
    /// unknown entries without panicking.
    pub fn hydrate_from_tags(&mut self, tags: &[NbtTag]) {
        for tag in tags {
            if !matches!(tag, NbtTag::Compound(_)) {
                warn!("skipping non-compound block_entities NBT entry");
                continue;
            }
            let Some(id) = tag_str(tag.get("id")) else {
                warn!("skipping block entity NBT entry missing string id");
                continue;
            };
            let (Some(x), Some(y), Some(z)) = (
                tag_exact_i32(tag.get("x")),
                tag_exact_i32(tag.get("y")),
                tag_exact_i32(tag.get("z")),
            ) else {
                warn!(
                    be_id = id,
                    "skipping block entity NBT entry with invalid coordinates"
                );
                continue;
            };
            let pos = (x, y, z);
            match id {
                "minecraft:chest" => {
                    let chest = ChestBlockEntity {
                        slots: decode_slotted_items::<27>(tag.get("Items")),
                    };
                    self.chests.insert(pos, chest);
                }
                "minecraft:furnace" => {
                    let items = decode_slotted_items::<3>(tag.get("Items"));
                    let furnace = FurnaceBlockEntity {
                        input: items[0],
                        fuel: items[1],
                        output: items[2],
                        burn_ticks_left: tag_u16(tag.get("lit_time_remaining")).unwrap_or(0),
                        burn_max_ticks: tag_u16(tag.get("lit_total_time")).unwrap_or(0),
                        cook_progress_ticks: tag_u16(tag.get("cooking_time_spent")).unwrap_or(0),
                    };
                    self.furnaces.insert(pos, furnace);
                }
                "minecraft:brewing_stand" => {
                    let stand = BrewingStandBlockEntity {
                        items: decode_slotted_items::<5>(tag.get("Items")),
                        brew_time: tag_u16(tag.get("BrewTime")).unwrap_or(0),
                        total_brew_time: tag_u16(tag.get("TotalBrewTime"))
                            .unwrap_or(BREWING_TOTAL_TIME_TICKS),
                        fuel: tag_u16(tag.get("Fuel")).unwrap_or(0),
                        total_fuel: tag_u16(tag.get("TotalFuel"))
                            .unwrap_or(BREWING_FUEL_USES_PER_POWDER),
                        active_reagent_item: decode_item_id_ref(tag.get("ActiveReagent"))
                            .unwrap_or(0),
                    };
                    self.brewing_stands.insert(pos, stand);
                }
                "minecraft:beacon" => {
                    let payment = tag
                        .get("Payment")
                        .and_then(decode_item)
                        .unwrap_or(ItemStack::EMPTY);
                    let beacon = BeaconBlockEntity {
                        levels: tag_u8(tag.get("Levels")).unwrap_or(0),
                        primary_effect: decode_effect_id(tag.get("primary_effect")),
                        secondary_effect: decode_effect_id(tag.get("secondary_effect")),
                        payment,
                        pulse_ticks: tag_u16(tag.get("PulseTicks")).unwrap_or(0),
                    };
                    self.beacons.insert(pos, beacon);
                }
                "minecraft:shulker_box" => {
                    self.shulker_boxes
                        .insert(pos, decode_slotted_items::<27>(tag.get("Items")));
                }
                "minecraft:hopper" => {
                    let hopper = HopperBlockEntity {
                        slots: decode_slotted_items::<5>(tag.get("Items")),
                        transfer_cooldown: tag_u8(tag.get("TransferCooldown")).unwrap_or(0),
                    };
                    self.hoppers.insert(pos, hopper);
                }
                "minecraft:dispenser" | "minecraft:dropper" => {
                    self.dispensers
                        .insert(pos, decode_slotted_items::<9>(tag.get("Items")));
                }
                "minecraft:crafter" => {
                    self.crafters
                        .insert(pos, decode_slotted_items::<9>(tag.get("Items")));
                }
                "minecraft:jukebox" => {
                    if let Some(item) = tag.get("RecordItem").and_then(decode_item)
                        && item.item_id != 0
                    {
                        self.jukeboxes.insert(pos, item.item_id);
                    }
                }
                other => {
                    warn!(be_id = other, x, y, z, "ignoring unknown block entity id");
                }
            }
        }
    }
}

#[inline]
pub(crate) fn chunk_pos_of(pos: BlockPos) -> ChunkPos {
    ChunkPos {
        x: pos.0.div_euclid(16),
        z: pos.2.div_euclid(16),
    }
}

#[inline]
fn should_include(pos: BlockPos, filter: Option<&HashSet<ChunkPos>>) -> Option<ChunkPos> {
    let cpos = chunk_pos_of(pos);
    match filter {
        None => Some(cpos),
        Some(set) if set.contains(&cpos) => Some(cpos),
        Some(_) => None,
    }
}

pub(crate) fn push_chests(
    out: &mut HashMap<ChunkPos, Vec<NbtTag>>,
    filter: Option<&HashSet<ChunkPos>>,
    chests: &HashMap<BlockPos, ChestBlockEntity>,
) {
    for (&pos, chest) in chests {
        if let Some(cpos) = should_include(pos, filter) {
            out.entry(cpos).or_default().push(encode_chest(pos, chest));
        }
    }
}

pub(crate) fn push_furnaces(
    out: &mut HashMap<ChunkPos, Vec<NbtTag>>,
    filter: Option<&HashSet<ChunkPos>>,
    furnaces: &HashMap<BlockPos, FurnaceBlockEntity>,
) {
    for (&pos, furnace) in furnaces {
        if let Some(cpos) = should_include(pos, filter) {
            out.entry(cpos)
                .or_default()
                .push(encode_furnace(pos, furnace));
        }
    }
}

pub(crate) fn push_brewing_stands(
    out: &mut HashMap<ChunkPos, Vec<NbtTag>>,
    filter: Option<&HashSet<ChunkPos>>,
    brewing_stands: &HashMap<BlockPos, BrewingStandBlockEntity>,
) {
    for (&pos, stand) in brewing_stands {
        if let Some(cpos) = should_include(pos, filter) {
            out.entry(cpos)
                .or_default()
                .push(encode_brewing_stand(pos, stand));
        }
    }
}

pub(crate) fn push_beacons(
    out: &mut HashMap<ChunkPos, Vec<NbtTag>>,
    filter: Option<&HashSet<ChunkPos>>,
    beacons: &HashMap<BlockPos, BeaconBlockEntity>,
) {
    for (&pos, beacon) in beacons {
        if let Some(cpos) = should_include(pos, filter) {
            out.entry(cpos)
                .or_default()
                .push(encode_beacon(pos, beacon));
        }
    }
}

pub(crate) fn push_shulker_boxes(
    out: &mut HashMap<ChunkPos, Vec<NbtTag>>,
    filter: Option<&HashSet<ChunkPos>>,
    shulker_boxes: &HashMap<BlockPos, [ItemStack; 27]>,
) {
    for (&pos, slots) in shulker_boxes {
        if let Some(cpos) = should_include(pos, filter) {
            out.entry(cpos)
                .or_default()
                .push(encode_shulker_box(pos, slots));
        }
    }
}

pub(crate) fn push_hoppers(
    out: &mut HashMap<ChunkPos, Vec<NbtTag>>,
    filter: Option<&HashSet<ChunkPos>>,
    hoppers: &HashMap<BlockPos, HopperBlockEntity>,
) {
    for (&pos, hopper) in hoppers {
        if let Some(cpos) = should_include(pos, filter) {
            out.entry(cpos)
                .or_default()
                .push(encode_hopper(pos, hopper));
        }
    }
}

pub(crate) fn push_dispensers(
    out: &mut HashMap<ChunkPos, Vec<NbtTag>>,
    filter: Option<&HashSet<ChunkPos>>,
    dispensers: &HashMap<BlockPos, [ItemStack; 9]>,
) {
    for (&pos, slots) in dispensers {
        if let Some(cpos) = should_include(pos, filter) {
            out.entry(cpos)
                .or_default()
                .push(encode_dispenser(pos, slots));
        }
    }
}

pub(crate) fn push_crafters(
    out: &mut HashMap<ChunkPos, Vec<NbtTag>>,
    filter: Option<&HashSet<ChunkPos>>,
    crafters: &HashMap<BlockPos, [ItemStack; 9]>,
) {
    for (&pos, slots) in crafters {
        if let Some(cpos) = should_include(pos, filter) {
            out.entry(cpos)
                .or_default()
                .push(encode_crafter(pos, slots));
        }
    }
}

pub(crate) fn push_jukeboxes(
    out: &mut HashMap<ChunkPos, Vec<NbtTag>>,
    filter: Option<&HashSet<ChunkPos>>,
    jukeboxes: &HashMap<BlockPos, u32>,
) {
    for (&pos, &disc_id) in jukeboxes {
        if disc_id != 0
            && let Some(cpos) = should_include(pos, filter)
        {
            out.entry(cpos)
                .or_default()
                .push(encode_jukebox(pos, disc_id));
        }
    }
}

/// Sorts each chunk's block-entity tags deterministically by `(x, y, z, id)`.
pub(crate) fn sort_block_entity_buckets(buckets: &mut HashMap<ChunkPos, Vec<NbtTag>>) {
    for list in buckets.values_mut() {
        list.sort_by(|a, b| {
            let ka = (
                tag_exact_i32(a.get("x")).unwrap_or(0),
                tag_exact_i32(a.get("y")).unwrap_or(0),
                tag_exact_i32(a.get("z")).unwrap_or(0),
                tag_str(a.get("id")).unwrap_or(""),
            );
            let kb = (
                tag_exact_i32(b.get("x")).unwrap_or(0),
                tag_exact_i32(b.get("y")).unwrap_or(0),
                tag_exact_i32(b.get("z")).unwrap_or(0),
                tag_str(b.get("id")).unwrap_or(""),
            );
            ka.cmp(&kb)
        });
    }
}

fn base_fields(id: &str, pos: BlockPos) -> Vec<(String, NbtTag)> {
    vec![
        ("id".into(), NbtTag::String(id.to_owned())),
        ("x".into(), NbtTag::Int(pos.0)),
        ("y".into(), NbtTag::Int(pos.1)),
        ("z".into(), NbtTag::Int(pos.2)),
    ]
}

fn encode_chest(pos: BlockPos, chest: &ChestBlockEntity) -> NbtTag {
    let mut fields = base_fields("minecraft:chest", pos);
    let items = encode_slotted_items(&chest.slots);
    if !items.is_empty() {
        fields.push(("Items".into(), NbtTag::List(items)));
    }
    NbtTag::Compound(fields)
}

fn encode_furnace(pos: BlockPos, furnace: &FurnaceBlockEntity) -> NbtTag {
    let mut fields = base_fields("minecraft:furnace", pos);
    let items = encode_slotted_items(&[furnace.input, furnace.fuel, furnace.output]);
    if !items.is_empty() {
        fields.push(("Items".into(), NbtTag::List(items)));
    }
    fields.push((
        "lit_time_remaining".into(),
        NbtTag::Int(i32::from(furnace.burn_ticks_left)),
    ));
    fields.push((
        "lit_total_time".into(),
        NbtTag::Int(i32::from(furnace.burn_max_ticks)),
    ));
    fields.push((
        "cooking_time_spent".into(),
        NbtTag::Int(i32::from(furnace.cook_progress_ticks)),
    ));
    NbtTag::Compound(fields)
}

fn encode_brewing_stand(pos: BlockPos, stand: &BrewingStandBlockEntity) -> NbtTag {
    let mut fields = base_fields("minecraft:brewing_stand", pos);
    let items = encode_slotted_items(&stand.items);
    if !items.is_empty() {
        fields.push(("Items".into(), NbtTag::List(items)));
    }
    fields.push(("BrewTime".into(), NbtTag::Int(i32::from(stand.brew_time))));
    fields.push((
        "TotalBrewTime".into(),
        NbtTag::Int(i32::from(stand.total_brew_time)),
    ));
    fields.push(("Fuel".into(), NbtTag::Int(i32::from(stand.fuel))));
    fields.push(("TotalFuel".into(), NbtTag::Int(i32::from(stand.total_fuel))));
    if stand.active_reagent_item != 0 {
        fields.push((
            "ActiveReagent".into(),
            encode_item_id_ref(stand.active_reagent_item),
        ));
    }
    NbtTag::Compound(fields)
}

fn encode_beacon(pos: BlockPos, beacon: &BeaconBlockEntity) -> NbtTag {
    let mut fields = base_fields("minecraft:beacon", pos);
    fields.push(("Levels".into(), NbtTag::Int(i32::from(beacon.levels))));
    if let Some(eff) = beacon.primary_effect {
        fields.push(("primary_effect".into(), encode_effect_id(eff)));
    }
    if let Some(eff) = beacon.secondary_effect {
        fields.push(("secondary_effect".into(), encode_effect_id(eff)));
    }
    if let Some(payment_tag) = encode_item(&beacon.payment, None) {
        fields.push(("Payment".into(), payment_tag));
    }
    fields.push((
        "PulseTicks".into(),
        NbtTag::Int(i32::from(beacon.pulse_ticks)),
    ));
    NbtTag::Compound(fields)
}

fn encode_shulker_box(pos: BlockPos, slots: &[ItemStack; 27]) -> NbtTag {
    let mut fields = base_fields("minecraft:shulker_box", pos);
    let items = encode_slotted_items(slots);
    if !items.is_empty() {
        fields.push(("Items".into(), NbtTag::List(items)));
    }
    NbtTag::Compound(fields)
}

fn encode_hopper(pos: BlockPos, hopper: &HopperBlockEntity) -> NbtTag {
    let mut fields = base_fields("minecraft:hopper", pos);
    let items = encode_slotted_items(&hopper.slots);
    if !items.is_empty() {
        fields.push(("Items".into(), NbtTag::List(items)));
    }
    fields.push((
        "TransferCooldown".into(),
        NbtTag::Int(i32::from(hopper.transfer_cooldown)),
    ));
    NbtTag::Compound(fields)
}

fn encode_dispenser(pos: BlockPos, slots: &[ItemStack; 9]) -> NbtTag {
    let mut fields = base_fields("minecraft:dispenser", pos);
    let items = encode_slotted_items(slots);
    if !items.is_empty() {
        fields.push(("Items".into(), NbtTag::List(items)));
    }
    NbtTag::Compound(fields)
}

fn encode_crafter(pos: BlockPos, slots: &[ItemStack; 9]) -> NbtTag {
    let mut fields = base_fields("minecraft:crafter", pos);
    let items = encode_slotted_items(slots);
    if !items.is_empty() {
        fields.push(("Items".into(), NbtTag::List(items)));
    }
    NbtTag::Compound(fields)
}

fn encode_jukebox(pos: BlockPos, disc_item_id: u32) -> NbtTag {
    let mut fields = base_fields("minecraft:jukebox", pos);
    if let Some(record_tag) = encode_item(&ItemStack::new(disc_item_id, 1), None) {
        fields.push(("RecordItem".into(), record_tag));
    }
    NbtTag::Compound(fields)
}

fn encode_slotted_items(slots: &[ItemStack]) -> Vec<NbtTag> {
    let mut out = Vec::new();
    for (idx, stack) in slots.iter().enumerate() {
        let Ok(slot) = u8::try_from(idx) else {
            break;
        };
        if let Some(tag) = encode_item(stack, Some(slot)) {
            out.push(tag);
        }
    }
    out
}

fn decode_slotted_items<const N: usize>(tag: Option<&NbtTag>) -> [ItemStack; N] {
    let mut slots = [ItemStack::EMPTY; N];
    let Some(NbtTag::List(entries)) = tag else {
        return slots;
    };
    for entry in entries {
        let Some(slot_idx) = tag_usize(entry.get("Slot")) else {
            continue;
        };
        if slot_idx >= N {
            continue;
        }
        if let Some(item) = decode_item(entry) {
            slots[slot_idx] = item;
        }
    }
    slots
}

fn encode_item_id_ref(item_id: u32) -> NbtTag {
    match generated_items::by_id(item_id) {
        Some(def) => NbtTag::String(def.key.to_owned()),
        None => NbtTag::Int(item_id as i32),
    }
}

fn decode_item_id_ref(tag: Option<&NbtTag>) -> Option<u32> {
    match tag? {
        NbtTag::String(k) => generated_items::by_key(k).map(|d| d.id),
        NbtTag::Int(v) => u32::try_from(*v).ok().filter(|&id| id > 0),
        _ => None,
    }
}

fn encode_effect_id(effect_id: u32) -> NbtTag {
    match generated_effects::by_id(effect_id) {
        Some(def) => NbtTag::String(def.key.to_owned()),
        None => NbtTag::Int(effect_id as i32),
    }
}

fn decode_effect_id(tag: Option<&NbtTag>) -> Option<u32> {
    match tag? {
        NbtTag::String(k) => generated_effects::by_key(k).map(|d| d.id),
        NbtTag::Int(v) => u32::try_from(*v).ok(),
        _ => None,
    }
}

fn encode_item(stack: &ItemStack, slot: Option<u8>) -> Option<NbtTag> {
    if stack.is_empty() {
        return None;
    }
    let mut fields = Vec::new();
    if let Some(s) = slot {
        fields.push(("Slot".into(), NbtTag::Byte(s as i8)));
    }
    match generated_items::by_id(stack.item_id) {
        Some(def) => fields.push(("id".into(), NbtTag::String(def.key.to_owned()))),
        None => fields.push(("SolaraItemId".into(), NbtTag::Int(stack.item_id as i32))),
    }
    fields.push(("count".into(), NbtTag::Int(i32::from(stack.count))));

    if stack.has_metadata() {
        let mut comps = Vec::new();
        if stack.damage > 0 {
            comps.push((
                "minecraft:damage".into(),
                NbtTag::Int(i32::from(stack.damage)),
            ));
        }
        if stack.repair_cost > 0 {
            comps.push((
                "minecraft:repair_cost".into(),
                NbtTag::Int(i32::from(stack.repair_cost)),
            ));
        }
        if stack.potion_id != NO_POTION_ID {
            let potion_field = if stack.potion_id <= 45 {
                (
                    "potion".into(),
                    NbtTag::String(format!("minecraft:{}", potion_name(stack.potion_id))),
                )
            } else {
                (
                    "solara:potion_id".into(),
                    NbtTag::Int(i32::from(stack.potion_id)),
                )
            };
            comps.push((
                "minecraft:potion_contents".into(),
                NbtTag::Compound(vec![potion_field]),
            ));
        }
        if let Some((mat, pat)) = stack.trim_opt() {
            let mat_field = match trim_material_info(mat) {
                Some((name, _)) => (
                    "material".into(),
                    NbtTag::String(format!("minecraft:{name}")),
                ),
                None => ("solara:material_id".into(), NbtTag::Int(i32::from(mat))),
            };
            let pat_field = match trim_pattern_name(pat) {
                Some(name) => (
                    "pattern".into(),
                    NbtTag::String(format!("minecraft:{name}")),
                ),
                None => ("solara:pattern_id".into(), NbtTag::Int(i32::from(pat))),
            };
            comps.push((
                "minecraft:trim".into(),
                NbtTag::Compound(vec![mat_field, pat_field]),
            ));
        }
        if stack.ench_count > 0 {
            let ench_entries: Vec<(String, NbtTag)> = stack
                .enchantments_slice()
                .iter()
                .filter(|&&(_, lvl)| lvl > 0)
                .map(|&(eid, lvl)| {
                    let ename = enchantment_name(eid);
                    let key = if ename != "unknown" {
                        format!("minecraft:{ename}")
                    } else {
                        format!("solara:id_{eid}")
                    };
                    (key, NbtTag::Int(i32::from(lvl)))
                })
                .collect();
            if !ench_entries.is_empty() {
                let comp_key = if stack.is_enchanted_book() {
                    "minecraft:stored_enchantments"
                } else {
                    "minecraft:enchantments"
                };
                comps.push((comp_key.into(), NbtTag::Compound(ench_entries)));
            }
        }
        if let Some(name) = stack.custom_name_str() {
            comps.push((
                "minecraft:custom_name".into(),
                NbtTag::String(name.to_owned()),
            ));
        }
        if !comps.is_empty() {
            fields.push(("components".into(), NbtTag::Compound(comps)));
        }
    }

    Some(NbtTag::Compound(fields))
}

fn decode_item(tag: &NbtTag) -> Option<ItemStack> {
    if !matches!(tag, NbtTag::Compound(_)) {
        return None;
    }
    let item_id = tag_str(tag.get("id"))
        .and_then(generated_items::by_key)
        .map(|d| d.id)
        .or_else(|| {
            tag_exact_i32(tag.get("SolaraItemId"))
                .and_then(|v| u32::try_from(v).ok())
                .filter(|&id| id > 0)
        })?;
    let count = tag_u8(tag.get("count"))
        .or_else(|| tag_u8(tag.get("Count")))
        .filter(|&c| c > 0)?;

    let mut stack = ItemStack::new(item_id, count);
    if let Some(comps) = tag.get("components")
        && matches!(comps, NbtTag::Compound(_))
    {
        if let Some(dmg) = tag_u16(comps.get("minecraft:damage")) {
            stack.damage = dmg;
        }
        if let Some(rc) = tag_u8(comps.get("minecraft:repair_cost")) {
            stack.repair_cost = rc;
        }
        if let Some(potion_comp) = comps.get("minecraft:potion_contents") {
            let pid = tag_str(potion_comp.get("potion"))
                .and_then(potion_id_from_name)
                .or_else(|| tag_u8(potion_comp.get("solara:potion_id")))
                .filter(|&p| p != NO_POTION_ID);
            if let Some(p) = pid {
                stack.potion_id = p;
            }
        }
        if let Some(trim_comp) = comps.get("minecraft:trim") {
            let mat = tag_str(trim_comp.get("material"))
                .and_then(trim_material_from_key)
                .or_else(|| tag_u8(trim_comp.get("solara:material_id")))
                .filter(|&m| m != NO_TRIM_ID);
            let pat = tag_str(trim_comp.get("pattern"))
                .and_then(trim_pattern_from_key)
                .or_else(|| tag_u8(trim_comp.get("solara:pattern_id")))
                .filter(|&p| p != NO_TRIM_ID);
            if let (Some(m), Some(p)) = (mat, pat) {
                stack.set_trim(Some((m, p)));
            }
        }
        for comp_key in ["minecraft:stored_enchantments", "minecraft:enchantments"] {
            if let Some(NbtTag::Compound(entries)) = comps.get(comp_key) {
                for (ekey, eval) in entries {
                    let eid = ekey
                        .strip_prefix("solara:id_")
                        .and_then(|s| s.parse::<u8>().ok())
                        .or_else(|| enchantment_from_name(ekey));
                    if let (Some(id), Some(lvl)) = (eid, tag_u8(Some(eval)))
                        && lvl > 0
                    {
                        stack.add_enchantment(id, lvl);
                    }
                }
            }
        }
        if let Some(name) = tag_str(comps.get("minecraft:custom_name")) {
            stack.set_custom_name(name);
        }
    }
    Some(stack)
}

fn trim_material_from_key(key: &str) -> Option<u8> {
    let bare = key.strip_prefix("minecraft:").unwrap_or(key);
    TRIM_MATERIALS
        .iter()
        .position(|(name, _)| *name == bare)
        .and_then(|i| u8::try_from(i).ok())
}

fn trim_pattern_from_key(key: &str) -> Option<u8> {
    let bare = key.strip_prefix("minecraft:").unwrap_or(key);
    TRIM_PATTERNS
        .iter()
        .position(|&name| name == bare)
        .and_then(|i| u8::try_from(i).ok())
}

fn tag_str(tag: Option<&NbtTag>) -> Option<&str> {
    match tag? {
        NbtTag::String(s) => Some(s.as_str()),
        _ => None,
    }
}

fn tag_exact_i32(tag: Option<&NbtTag>) -> Option<i32> {
    match tag? {
        NbtTag::Int(v) => Some(*v),
        _ => None,
    }
}

fn tag_i64(tag: Option<&NbtTag>) -> Option<i64> {
    match tag? {
        NbtTag::Byte(v) => Some(i64::from(*v)),
        NbtTag::Short(v) => Some(i64::from(*v)),
        NbtTag::Int(v) => Some(i64::from(*v)),
        NbtTag::Long(v) => Some(*v),
        _ => None,
    }
}

fn tag_u8(tag: Option<&NbtTag>) -> Option<u8> {
    u8::try_from(tag_i64(tag)?).ok()
}

fn tag_u16(tag: Option<&NbtTag>) -> Option<u16> {
    u16::try_from(tag_i64(tag)?).ok()
}

fn tag_usize(tag: Option<&NbtTag>) -> Option<usize> {
    usize::try_from(tag_i64(tag)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use server_inventory::ench_id;
    use server_protocol::buf::{PacketReader, PacketWriter};
    use server_protocol::nbt::{read_named_nbt, try_write_named_nbt};
    use solara_data::generated_effects::id as effect_id;
    use solara_data::generated_items::id as item_id;

    fn nbt_roundtrip(tags: &[NbtTag]) -> Vec<NbtTag> {
        let root = NbtTag::Compound(vec![("block_entities".into(), NbtTag::List(tags.to_vec()))]);
        let mut w = PacketWriter::with_capacity(1024);
        try_write_named_nbt(&mut w, "", &root).expect("encode named nbt");
        let mut r = PacketReader::new(w.as_slice());
        let (_name, decoded) = read_named_nbt(&mut r).expect("decode named nbt");
        match decoded.get("block_entities") {
            Some(NbtTag::List(items)) => items.clone(),
            _ => panic!("missing block_entities list"),
        }
    }

    fn rich_netherite_chestplate() -> ItemStack {
        let mut s = ItemStack::with_damage(item_id::NETHERITE_CHESTPLATE, 1, 123);
        s.repair_cost = 7;
        s.set_trim(Some((4, 10))); // gold + silence
        s.add_enchantment(ench_id::PROTECTION, 4);
        s.add_enchantment(ench_id::UNBREAKING, 3);
        s.add_enchantment(ench_id::MENDING, 1);
        s.set_custom_name("Solara Aegis");
        s
    }

    fn rich_enchanted_book() -> ItemStack {
        let mut s = ItemStack::new(item_id::ENCHANTED_BOOK, 1);
        s.repair_cost = 3;
        s.add_enchantment(ench_id::SHARPNESS, 5);
        s.add_enchantment(ench_id::LOOTING, 3);
        s.set_custom_name("War Manual");
        s
    }

    fn rich_potion() -> ItemStack {
        let mut s = ItemStack::with_potion(item_id::SPLASH_POTION, 1, 25); // strong_healing
        s.set_custom_name("救急");
        s
    }

    #[test]
    fn all_nine_block_entity_types_and_item_metadata_roundtrip_via_named_nbt() {
        let mut chests = HashMap::new();
        let mut chest = ChestBlockEntity::new();
        chest.slots[0] = rich_netherite_chestplate();
        chest.slots[1] = rich_enchanted_book();
        chest.slots[2] = rich_potion();
        let mut fallback_potion = ItemStack::with_potion(item_id::POTION, 1, 200);
        fallback_potion.set_trim(Some((99, 120)));
        fallback_potion.add_enchantment(250, 2);
        chest.slots[3] = fallback_potion;
        chest.slots[26] = ItemStack::new(item_id::DIAMOND, 64);
        chests.insert((1, 64, 2), chest);

        let mut furnaces = HashMap::new();
        furnaces.insert(
            (-17, 70, 3),
            FurnaceBlockEntity {
                input: ItemStack::new(item_id::RAW_IRON, 12),
                fuel: ItemStack::new(item_id::COAL, 5),
                output: ItemStack::new(item_id::IRON_INGOT, 3),
                burn_ticks_left: 40_000, // exceeds i16::MAX
                burn_max_ticks: 45_000,
                cook_progress_ticks: 42,
            },
        );

        let mut brewing_stands = HashMap::new();
        let mut stand = BrewingStandBlockEntity::new();
        stand.items[0] = ItemStack::with_potion(item_id::POTION, 1, 3); // awkward
        stand.items[3] = ItemStack::new(item_id::GLOWSTONE_DUST, 4);
        stand.items[4] = ItemStack::new(item_id::BLAZE_POWDER, 2);
        stand.brew_time = 215;
        stand.total_brew_time = 350;
        stand.fuel = 17;
        stand.total_fuel = 25;
        stand.active_reagent_item = item_id::GLOWSTONE_DUST;
        brewing_stands.insert((5, 65, -18), stand);

        let mut beacons = HashMap::new();
        beacons.insert(
            (0, 80, 0),
            BeaconBlockEntity {
                levels: 4,
                primary_effect: Some(effect_id::STRENGTH),
                secondary_effect: Some(effect_id::REGENERATION),
                payment: ItemStack::new(item_id::EMERALD, 1),
                pulse_ticks: 63,
            },
        );

        let mut shulker_boxes = HashMap::new();
        let mut sb = [ItemStack::EMPTY; 27];
        sb[0] = rich_netherite_chestplate();
        sb[13] = ItemStack::new(item_id::NETHERITE_INGOT, 9);
        shulker_boxes.insert((10, 60, 10), sb);

        let mut hoppers = HashMap::new();
        let mut hopper = HopperBlockEntity::default();
        hopper.slots[0] = ItemStack::new(item_id::GOLD_INGOT, 15);
        hopper.slots[4] = rich_enchanted_book();
        hopper.transfer_cooldown = 7;
        hoppers.insert((2, 63, 2), hopper);

        let mut dispensers = HashMap::new();
        let mut disp = [ItemStack::EMPTY; 9];
        disp[0] = ItemStack::new(item_id::ARROW, 32);
        disp[8] = rich_potion();
        dispensers.insert((3, 64, 4), disp);

        let mut crafters = HashMap::new();
        let mut crafter = [ItemStack::EMPTY; 9];
        crafter[0] = ItemStack::new(item_id::OAK_PLANKS, 8);
        crafter[4] = ItemStack::new(item_id::STICK, 16);
        crafters.insert((-5, 64, -5), crafter);

        let mut jukeboxes = HashMap::new();
        let disc_id = generated_items::by_key("minecraft:music_disc_cat")
            .expect("music_disc_cat")
            .id;
        jukeboxes.insert((8, 65, 8), disc_id);

        let mut buckets = HashMap::new();
        push_chests(&mut buckets, None, &chests);
        push_furnaces(&mut buckets, None, &furnaces);
        push_brewing_stands(&mut buckets, None, &brewing_stands);
        push_beacons(&mut buckets, None, &beacons);
        push_shulker_boxes(&mut buckets, None, &shulker_boxes);
        push_hoppers(&mut buckets, None, &hoppers);
        push_dispensers(&mut buckets, None, &dispensers);
        push_crafters(&mut buckets, None, &crafters);
        push_jukeboxes(&mut buckets, None, &jukeboxes);
        sort_block_entity_buckets(&mut buckets);

        let all_tags: Vec<NbtTag> = buckets.into_values().flatten().collect();
        assert_eq!(all_tags.len(), 9);

        // Verify canonical IDs were emitted, including stored_enchantments for enchanted books.
        let chest_tag = all_tags
            .iter()
            .find(|t| tag_str(t.get("id")) == Some("minecraft:chest"))
            .expect("chest tag");
        let Some(NbtTag::List(chest_items)) = chest_tag.get("Items") else {
            panic!("chest Items missing");
        };
        let book_tag = chest_items
            .iter()
            .find(|t| tag_str(t.get("id")) == Some("minecraft:enchanted_book"))
            .expect("book tag");
        assert!(
            book_tag
                .get("components")
                .and_then(|c| c.get("minecraft:stored_enchantments"))
                .is_some()
        );

        let roundtripped = nbt_roundtrip(&all_tags);
        let mut loaded = LoadedBlockEntities::default();
        loaded.hydrate_from_tags(&roundtripped);

        assert_eq!(loaded.chests.len(), 1);
        assert_eq!(loaded.chests[&(1, 64, 2)].slots, chests[&(1, 64, 2)].slots);

        let lf = &loaded.furnaces[&(-17, 70, 3)];
        let ef = &furnaces[&(-17, 70, 3)];
        assert_eq!(
            (
                lf.input,
                lf.fuel,
                lf.output,
                lf.burn_ticks_left,
                lf.burn_max_ticks,
                lf.cook_progress_ticks
            ),
            (
                ef.input,
                ef.fuel,
                ef.output,
                ef.burn_ticks_left,
                ef.burn_max_ticks,
                ef.cook_progress_ticks
            )
        );

        let lbs = &loaded.brewing_stands[&(5, 65, -18)];
        let ebs = &brewing_stands[&(5, 65, -18)];
        assert_eq!(lbs.items, ebs.items);
        assert_eq!(
            (
                lbs.brew_time,
                lbs.total_brew_time,
                lbs.fuel,
                lbs.total_fuel,
                lbs.active_reagent_item
            ),
            (
                ebs.brew_time,
                ebs.total_brew_time,
                ebs.fuel,
                ebs.total_fuel,
                ebs.active_reagent_item
            )
        );

        let lb = &loaded.beacons[&(0, 80, 0)];
        let eb = &beacons[&(0, 80, 0)];
        assert_eq!(
            (
                lb.levels,
                lb.primary_effect,
                lb.secondary_effect,
                lb.payment,
                lb.pulse_ticks
            ),
            (
                eb.levels,
                eb.primary_effect,
                eb.secondary_effect,
                eb.payment,
                eb.pulse_ticks
            )
        );

        assert_eq!(loaded.shulker_boxes, shulker_boxes);
        assert_eq!(
            loaded.hoppers[&(2, 63, 2)].slots,
            hoppers[&(2, 63, 2)].slots
        );
        assert_eq!(loaded.hoppers[&(2, 63, 2)].transfer_cooldown, 7);
        assert_eq!(loaded.dispensers, dispensers);
        assert_eq!(loaded.crafters, crafters);
        assert_eq!(loaded.jukeboxes, jukeboxes);
    }

    #[test]
    fn unknown_and_malformed_nbt_is_skipped_without_panic_and_dropper_maps_to_dispensers() {
        let tags = vec![
            NbtTag::String("not a compound".into()),
            NbtTag::Compound(vec![]),
            NbtTag::Compound(vec![("id".into(), NbtTag::Int(123))]),
            NbtTag::Compound(vec![
                ("id".into(), NbtTag::String("minecraft:chest".into())),
                ("x".into(), NbtTag::String("bad".into())),
                ("y".into(), NbtTag::Int(0)),
                ("z".into(), NbtTag::Int(0)),
            ]),
            NbtTag::Compound(vec![
                ("id".into(), NbtTag::String("minecraft:future_be".into())),
                ("x".into(), NbtTag::Int(1)),
                ("y".into(), NbtTag::Int(2)),
                ("z".into(), NbtTag::Int(3)),
            ]),
            // Chest with corrupt items mixed with one valid item
            NbtTag::Compound(vec![
                ("id".into(), NbtTag::String("minecraft:chest".into())),
                ("x".into(), NbtTag::Int(4)),
                ("y".into(), NbtTag::Int(5)),
                ("z".into(), NbtTag::Int(6)),
                (
                    "Items".into(),
                    NbtTag::List(vec![
                        NbtTag::Int(42),
                        NbtTag::Compound(vec![
                            ("Slot".into(), NbtTag::Byte(-1)),
                            ("id".into(), NbtTag::String("minecraft:diamond".into())),
                            ("count".into(), NbtTag::Int(1)),
                        ]),
                        NbtTag::Compound(vec![
                            ("Slot".into(), NbtTag::Byte(99)),
                            ("id".into(), NbtTag::String("minecraft:diamond".into())),
                            ("count".into(), NbtTag::Int(1)),
                        ]),
                        NbtTag::Compound(vec![
                            ("Slot".into(), NbtTag::Byte(0)),
                            ("id".into(), NbtTag::String("minecraft:no_such_item".into())),
                            ("count".into(), NbtTag::Int(1)),
                        ]),
                        NbtTag::Compound(vec![
                            ("Slot".into(), NbtTag::Byte(1)),
                            ("id".into(), NbtTag::String("minecraft:diamond".into())),
                            ("count".into(), NbtTag::Int(0)),
                        ]),
                        NbtTag::Compound(vec![
                            ("Slot".into(), NbtTag::Byte(2)),
                            ("id".into(), NbtTag::String("minecraft:diamond".into())),
                            ("count".into(), NbtTag::Int(999)),
                        ]),
                        NbtTag::Compound(vec![
                            ("Slot".into(), NbtTag::Byte(3)),
                            ("id".into(), NbtTag::String("minecraft:iron_sword".into())),
                            ("count".into(), NbtTag::Int(1)),
                            (
                                "components".into(),
                                NbtTag::Compound(vec![
                                    ("minecraft:damage".into(), NbtTag::String("nan".into())),
                                    (
                                        "minecraft:trim".into(),
                                        NbtTag::Compound(vec![(
                                            "material".into(),
                                            NbtTag::String("minecraft:gold".into()),
                                        )]), // missing pattern
                                    ),
                                    (
                                        "minecraft:enchantments".into(),
                                        NbtTag::Compound(vec![
                                            ("minecraft:sharpness".into(), NbtTag::Int(-5)),
                                            ("minecraft:fake_ench".into(), NbtTag::Int(2)),
                                        ]),
                                    ),
                                ]),
                            ),
                        ]),
                    ]),
                ),
            ]),
            // Dropper maps into dispensers
            NbtTag::Compound(vec![
                ("id".into(), NbtTag::String("minecraft:dropper".into())),
                ("x".into(), NbtTag::Int(7)),
                ("y".into(), NbtTag::Int(8)),
                ("z".into(), NbtTag::Int(9)),
                (
                    "Items".into(),
                    NbtTag::List(vec![NbtTag::Compound(vec![
                        ("Slot".into(), NbtTag::Byte(0)),
                        ("id".into(), NbtTag::String("minecraft:cobblestone".into())),
                        ("count".into(), NbtTag::Int(4)),
                    ])]),
                ),
            ]),
            // Empty/corrupt jukebox skipped
            NbtTag::Compound(vec![
                ("id".into(), NbtTag::String("minecraft:jukebox".into())),
                ("x".into(), NbtTag::Int(1)),
                ("y".into(), NbtTag::Int(1)),
                ("z".into(), NbtTag::Int(1)),
                ("RecordItem".into(), NbtTag::String("corrupt".into())),
            ]),
        ];

        let mut loaded = LoadedBlockEntities::default();
        loaded.hydrate_from_tags(&tags);
        assert_eq!(loaded.chests.len(), 1);
        let chest = &loaded.chests[&(4, 5, 6)];
        assert!(chest.slots[0].is_empty());
        assert!(chest.slots[1].is_empty());
        assert!(chest.slots[2].is_empty());
        assert_eq!(chest.slots[3], ItemStack::new(item_id::IRON_SWORD, 1));
        assert_eq!(loaded.dispensers.len(), 1);
        assert_eq!(
            loaded.dispensers[&(7, 8, 9)][0],
            ItemStack::new(item_id::COBBLESTONE, 4)
        );
        assert!(loaded.jukeboxes.is_empty());
    }

    #[test]
    fn custom_item_id_fallback_roundtrips() {
        let mut s = ItemStack::new(999_999, 5);
        s.set_custom_name("Fallback Item");
        let encoded = encode_item(&s, Some(4)).expect("encode fallback item");
        let decoded = decode_item(&encoded).expect("decode fallback item");
        assert_eq!(decoded, s);
    }

    #[test]
    fn brewing_stand_defaults_when_total_fields_absent() {
        let tags = vec![NbtTag::Compound(vec![
            (
                "id".into(),
                NbtTag::String("minecraft:brewing_stand".into()),
            ),
            ("x".into(), NbtTag::Int(0)),
            ("y".into(), NbtTag::Int(64)),
            ("z".into(), NbtTag::Int(0)),
        ])];
        let mut loaded = LoadedBlockEntities::default();
        loaded.hydrate_from_tags(&tags);
        let stand = &loaded.brewing_stands[&(0, 64, 0)];
        assert_eq!(stand.total_brew_time, BREWING_TOTAL_TIME_TICKS);
        assert_eq!(stand.total_fuel, BREWING_FUEL_USES_PER_POWDER);
        assert_eq!(stand.active_reagent_item, 0);
    }
}
