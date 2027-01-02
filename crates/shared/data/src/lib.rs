//! Shared clean-room generated Minecraft: Java Edition 26.4.1 (protocol 779) tables:
//! blocks (`118` property schemas), items (`1,686`), entity types (`163`) + hitboxes,
//! sound events (`2,049`), particles (`128`), and mob effects (`41`).

pub mod biomes;
pub mod entity_catalog;
pub mod generated_blocks;
pub mod generated_effects;
pub mod generated_entities;
pub mod generated_items;
pub mod generated_particles;
pub mod generated_sounds;
pub mod particle_catalog;

pub use entity_catalog::{
    EntityCategory, EntityTypeSpec, covered_entity_type_count, entity_type_spec,
};
pub use particle_catalog::{ParticleSpec, covered_particle_type_count, particle_spec};

const _: () = {
    assert!(biomes::TOTAL_BIOMES >= 68);
    assert!(generated_blocks::TOTAL_BLOCKS >= 1000);
    assert!(generated_items::TOTAL_ITEMS >= 1600);
    assert!(generated_sounds::TOTAL_SOUND_EVENTS >= 1900);
    assert!(generated_particles::TOTAL_PARTICLE_TYPES >= 100);
    assert!(generated_effects::TOTAL_MOB_EFFECTS >= 35);
};

/// Returns `(width, height)` bounding-box dimensions in blocks for all `163` MC `26.4.1` `entity_type` IDs.
pub const fn entity_hitbox(entity_type: u32) -> (f32, f32) {
    match entity_catalog::entity_type_spec(entity_type) {
        Some(spec) => (spec.width, spec.height),
        None => (0.8, 1.5),
    }
}

/// Returns `true` if `entity_type` is any wood Boat or Chest Boat variant.
#[inline]
pub const fn is_boat_entity_type(entity_type: u32) -> bool {
    matches!(
        entity_type,
        generated_entities::id::ACACIA_BOAT
            | generated_entities::id::BIRCH_BOAT
            | generated_entities::id::CHERRY_BOAT
            | generated_entities::id::DARK_OAK_BOAT
            | generated_entities::id::JUNGLE_BOAT
            | generated_entities::id::MANGROVE_BOAT
            | generated_entities::id::OAK_BOAT
            | generated_entities::id::PALE_OAK_BOAT
            | generated_entities::id::POPLAR_BOAT
            | generated_entities::id::SPRUCE_BOAT
            | generated_entities::id::ACACIA_CHEST_BOAT
            | generated_entities::id::BIRCH_CHEST_BOAT
            | generated_entities::id::CHERRY_CHEST_BOAT
            | generated_entities::id::DARK_OAK_CHEST_BOAT
            | generated_entities::id::JUNGLE_CHEST_BOAT
            | generated_entities::id::MANGROVE_CHEST_BOAT
            | generated_entities::id::OAK_CHEST_BOAT
            | generated_entities::id::PALE_OAK_CHEST_BOAT
            | generated_entities::id::POPLAR_CHEST_BOAT
            | generated_entities::id::SPRUCE_CHEST_BOAT
    )
}

/// Returns `true` if `entity_type` is a Chest Boat variant.
#[inline]
pub const fn is_chest_boat_entity_type(entity_type: u32) -> bool {
    matches!(
        entity_type,
        generated_entities::id::ACACIA_CHEST_BOAT
            | generated_entities::id::BIRCH_CHEST_BOAT
            | generated_entities::id::CHERRY_CHEST_BOAT
            | generated_entities::id::DARK_OAK_CHEST_BOAT
            | generated_entities::id::JUNGLE_CHEST_BOAT
            | generated_entities::id::MANGROVE_CHEST_BOAT
            | generated_entities::id::OAK_CHEST_BOAT
            | generated_entities::id::PALE_OAK_CHEST_BOAT
            | generated_entities::id::POPLAR_CHEST_BOAT
            | generated_entities::id::SPRUCE_CHEST_BOAT
    )
}

/// Returns `true` if `entity_type` is any Minecart variant.
#[inline]
pub const fn is_minecart_entity_type(entity_type: u32) -> bool {
    matches!(
        entity_type,
        generated_entities::id::MINECART
            | generated_entities::id::CHEST_MINECART
            | generated_entities::id::FURNACE_MINECART
            | generated_entities::id::TNT_MINECART
            | generated_entities::id::HOPPER_MINECART
            | generated_entities::id::COMMAND_BLOCK_MINECART
            | generated_entities::id::SPAWNER_MINECART
    )
}

/// Returns `true` if `entity_type` is an Equine mount (`Horse`, `Donkey`, `Mule`, `SkeletonHorse`, `ZombieHorse`).
#[inline]
pub const fn is_equine_entity_type(entity_type: u32) -> bool {
    matches!(
        entity_type,
        generated_entities::id::HORSE
            | generated_entities::id::DONKEY
            | generated_entities::id::MULE
            | generated_entities::id::SKELETON_HORSE
            | generated_entities::id::ZOMBIE_HORSE
    )
}

/// Returns `true` if `item_id` is a valid MC `26.3` Horse Armor item.
#[inline]
pub const fn is_horse_armor_item(item_id: u32) -> bool {
    matches!(
        item_id,
        generated_items::id::COPPER_HORSE_ARMOR
            | generated_items::id::IRON_HORSE_ARMOR
            | generated_items::id::GOLDEN_HORSE_ARMOR
            | generated_items::id::DIAMOND_HORSE_ARMOR
            | generated_items::id::NETHERITE_HORSE_ARMOR
            | generated_items::id::LEATHER_HORSE_ARMOR
    )
}

/// Canonical `(short_hud_tag, rgba_color)` for all `41` MC `26.4.1` `minecraft:mob_effect` IDs (`0..=40`).
pub const fn mob_effect_badge(effect_id: u32) -> (&'static str, [u8; 4]) {
    match effect_id {
        0 => ("SPEED", [51, 235, 255, 245]),
        1 => ("SLOWNESS", [139, 175, 224, 245]),
        2 => ("HASTE", [217, 192, 67, 245]),
        3 => ("FATIGUE", [110, 100, 42, 245]),
        4 => ("STRENGTH", [255, 199, 0, 245]),
        5 => ("INST HEAL", [248, 36, 35, 245]),
        6 => ("INST DMG", [169, 101, 106, 245]),
        7 => ("JUMP", [253, 255, 132, 245]),
        8 => ("NAUSEA", [138, 62, 128, 245]),
        9 => ("REGEN", [248, 126, 198, 245]),
        10 => ("RESIST", [176, 188, 208, 245]),
        11 => ("FIRE RES", [255, 153, 0, 245]),
        12 => ("WATER BR", [152, 218, 192, 245]),
        13 => ("INVIS", [235, 235, 242, 245]),
        14 => ("BLIND", [92, 92, 108, 245]),
        15 => ("NIGHT VIS", [194, 255, 102, 245]),
        16 => ("HUNGER", [118, 148, 104, 245]),
        17 => ("WEAKNESS", [122, 128, 122, 245]),
        18 => ("POISON", [135, 163, 99, 245]),
        19 => ("WITHER", [140, 118, 108, 245]),
        20 => ("HP BOOST", [248, 125, 35, 245]),
        21 => ("ABSORB", [82, 138, 232, 245]),
        22 => ("SATURAT", [248, 72, 72, 245]),
        23 => ("GLOWING", [178, 196, 112, 245]),
        24 => ("LEVITATE", [206, 255, 255, 245]),
        25 => ("LUCK", [89, 193, 6, 245]),
        26 => ("BAD LUCK", [192, 164, 77, 245]),
        27 => ("SLOW FALL", [243, 207, 185, 245]),
        28 => ("CONDUIT", [29, 194, 209, 245]),
        29 => ("DOLPHIN", [136, 163, 190, 245]),
        30 => ("BAD OMEN", [52, 164, 116, 245]),
        31 => ("HERO", [68, 255, 68, 245]),
        32 => ("DARKNESS", [82, 78, 92, 245]),
        33 => ("TRIAL OMN", [22, 166, 166, 245]),
        34 => ("RAID OMEN", [222, 64, 88, 245]),
        35 => ("WIND CHG", [189, 201, 255, 245]),
        36 => ("WEAVING", [156, 138, 120, 245]),
        37 => ("OOZING", [153, 255, 163, 245]),
        38 => ("INFESTED", [140, 155, 140, 245]),
        39 => ("NAUTILUS", [62, 178, 192, 245]),
        40 => ("FREEZING", [122, 208, 255, 245]),
        _ => ("EFFECT", [190, 168, 248, 245]),
    }
}

/// Returns `(rgba_tint, upper_display_name)` for all `48` MC `26.4.1` `minecraft:potion` IDs (`0..=47`).
pub const fn potion_color_and_name(potion_id: u8) -> ([u8; 4], &'static str) {
    match potion_id {
        0 => ([56, 93, 198, 255], "WATER"),
        1 => ([56, 93, 198, 255], "MUNDANE"),
        2 => ([56, 93, 198, 255], "THICK"),
        3 => ([56, 93, 198, 255], "AWKWARD"),
        4 | 5 => ([194, 255, 102, 255], "NIGHT VISION"),
        6 | 7 => ([240, 240, 246, 255], "INVISIBILITY"),
        8..=10 => ([253, 255, 132, 255], "LEAPING"),
        11 | 12 => ([255, 153, 0, 255], "FIRE RESISTANCE"),
        13..=15 => ([51, 235, 255, 255], "SWIFTNESS"),
        16..=18 => ([139, 175, 224, 255], "SLOWNESS"),
        19..=21 => ([168, 92, 232, 255], "TURTLE MASTER"),
        22 | 23 => ([152, 218, 192, 255], "WATER BREATHING"),
        24 | 25 => ([248, 36, 35, 255], "HEALING"),
        26 | 27 => ([169, 64, 72, 255], "HARMING"),
        28..=30 => ([135, 163, 99, 255], "POISON"),
        31..=33 => ([205, 92, 171, 255], "REGENERATION"),
        34..=36 => ([255, 199, 0, 255], "STRENGTH"),
        37 | 38 => ([120, 128, 120, 255], "WEAKNESS"),
        39 => ([89, 193, 6, 255], "LUCK"),
        40 | 41 => ([243, 207, 185, 255], "SLOW FALLING"),
        42 => ([189, 201, 255, 255], "WIND CHARGED"),
        43 => ([140, 122, 108, 255], "WEAVING"),
        44 => ([153, 255, 163, 255], "OOZING"),
        45 => ([140, 155, 140, 255], "INFESTED"),
        46 | 47 => ([122, 208, 255, 255], "FREEZING"),
        _ => ([56, 93, 198, 255], "POTION"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCategory {
    None,
    Pickaxe,
    Axe,
    Shovel,
    Hoe,
    Sword,
    Shears,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolTier {
    None = 0,
    WoodOrGold = 1,
    Stone = 2,
    Iron = 3,
    Diamond = 4,
    Netherite = 5,
}

pub type ClientToolCategory = ToolCategory;
pub type ClientToolTier = ToolTier;

/// Official Vanilla MC `26.3` `minecraft:max_damage` durability cap for tools, weapons & armor.
pub fn item_max_durability(item_id: u32) -> Option<u16> {
    if item_id == 0 {
        return None;
    }
    let k = generated_items::by_id(item_id)?.key;
    let short = k.strip_prefix("minecraft:").unwrap_or(k);
    if short.ends_with("_pickaxe")
        || short.ends_with("_axe")
        || short.ends_with("_shovel")
        || short.ends_with("_hoe")
        || short.ends_with("_sword")
    {
        if short.starts_with("wooden_") {
            return Some(59);
        } else if short.starts_with("golden_") {
            return Some(32);
        } else if short.starts_with("stone_") {
            return Some(131);
        } else if short.starts_with("iron_") {
            return Some(250);
        } else if short.starts_with("diamond_") {
            return Some(1561);
        } else if short.starts_with("netherite_") {
            return Some(2031);
        }
    }
    match short {
        "shears" => Some(238),
        "flint_and_steel" | "fishing_rod" => Some(64),
        "bow" => Some(384),
        "shield" => Some(336),
        "crossbow" => Some(465),
        "trident" => Some(250),
        "mace" => Some(500),
        "leather_helmet" => Some(55),
        "leather_chestplate" => Some(80),
        "leather_leggings" => Some(75),
        "leather_boots" => Some(65),
        "golden_helmet" => Some(77),
        "golden_chestplate" => Some(112),
        "golden_leggings" => Some(105),
        "golden_boots" => Some(91),
        "chainmail_helmet" | "iron_helmet" => Some(165),
        "chainmail_chestplate" | "iron_chestplate" => Some(240),
        "chainmail_leggings" | "iron_leggings" => Some(225),
        "chainmail_boots" | "iron_boots" => Some(195),
        "diamond_helmet" => Some(363),
        "diamond_chestplate" => Some(528),
        "diamond_leggings" => Some(495),
        "diamond_boots" => Some(429),
        "netherite_helmet" => Some(407),
        "netherite_chestplate" => Some(592),
        "netherite_leggings" => Some(555),
        "netherite_boots" => Some(481),
        _ => None,
    }
}

/// Resolves `(ToolCategory, ToolTier, speed_multiplier)` for `item_id`.
pub fn item_tool_spec(item_id: u32) -> (ToolCategory, ToolTier, f32) {
    if item_id == 0 {
        return (ToolCategory::None, ToolTier::None, 1.0);
    }
    let Some(def) = generated_items::by_id(item_id) else {
        return (ToolCategory::None, ToolTier::None, 1.0);
    };
    let short = def.key.strip_prefix("minecraft:").unwrap_or(def.key);
    if short == "shears" {
        return (ToolCategory::Shears, ToolTier::Iron, 5.0);
    }
    let cat = if short.ends_with("_pickaxe") {
        ToolCategory::Pickaxe
    } else if short.ends_with("_axe") {
        ToolCategory::Axe
    } else if short.ends_with("_shovel") {
        ToolCategory::Shovel
    } else if short.ends_with("_hoe") {
        ToolCategory::Hoe
    } else if short.ends_with("_sword") {
        ToolCategory::Sword
    } else {
        return (ToolCategory::None, ToolTier::None, 1.0);
    };
    let (tier, speed) = if short.starts_with("wooden_") {
        (ToolTier::WoodOrGold, 2.0)
    } else if short.starts_with("stone_") {
        (ToolTier::Stone, 4.0)
    } else if short.starts_with("iron_") {
        (ToolTier::Iron, 6.0)
    } else if short.starts_with("diamond_") {
        (ToolTier::Diamond, 8.0)
    } else if short.starts_with("netherite_") {
        (ToolTier::Netherite, 9.0)
    } else if short.starts_with("golden_") {
        (ToolTier::WoodOrGold, 12.0)
    } else {
        (ToolTier::None, 1.0)
    };
    (cat, tier, speed)
}

/// Official MC `26.3` `minecraft:trim_material` registry entries in protocol order (`0..=10`).
pub const TRIM_MATERIALS: &[(&str, [u8; 4])] = &[
    ("amethyst", [154, 92, 198, 255]),
    ("copper", [180, 104, 77, 255]),
    ("diamond", [110, 236, 210, 255]),
    ("emerald", [17, 160, 54, 255]),
    ("gold", [222, 177, 45, 255]),
    ("iron", [236, 236, 236, 255]),
    ("lapis", [65, 110, 151, 255]),
    ("netherite", [98, 88, 89, 255]),
    ("quartz", [227, 212, 196, 255]),
    ("redstone", [151, 22, 7, 255]),
    ("resin", [252, 120, 18, 255]),
];

/// Official MC `26.3` `minecraft:trim_pattern` registry entries in protocol order (`0..=17`).
pub const TRIM_PATTERNS: &[&str] = &[
    "bolt",
    "coast",
    "dune",
    "eye",
    "flow",
    "host",
    "raiser",
    "rib",
    "sentry",
    "shaper",
    "silence",
    "snout",
    "spire",
    "tide",
    "vex",
    "ward",
    "wayfinder",
    "wild",
];

#[inline]
pub fn trim_material_info(material_id: u8) -> Option<(&'static str, [u8; 4])> {
    TRIM_MATERIALS.get(usize::from(material_id)).copied()
}

#[inline]
pub fn trim_pattern_name(pattern_id: u8) -> Option<&'static str> {
    TRIM_PATTERNS.get(usize::from(pattern_id)).copied()
}

/// Maps a Vanilla trim material item ID to its `minecraft:trim_material` protocol index (`0..=10`).
pub const fn trim_material_from_item(item_id: u32) -> Option<u8> {
    match item_id {
        generated_items::id::AMETHYST_SHARD => Some(0),
        generated_items::id::COPPER_INGOT => Some(1),
        generated_items::id::DIAMOND => Some(2),
        generated_items::id::EMERALD => Some(3),
        generated_items::id::GOLD_INGOT => Some(4),
        generated_items::id::IRON_INGOT => Some(5),
        generated_items::id::LAPIS_LAZULI => Some(6),
        generated_items::id::NETHERITE_INGOT => Some(7),
        generated_items::id::QUARTZ => Some(8),
        generated_items::id::REDSTONE => Some(9),
        generated_items::id::RESIN_BRICK => Some(10),
        _ => None,
    }
}

/// Maps a Vanilla smithing armor-trim template item ID to its `minecraft:trim_pattern` protocol index (`0..=17`).
pub fn trim_pattern_from_template(item_id: u32) -> Option<u8> {
    let key = generated_items::by_id(item_id)?.key;
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    let pat = short.strip_suffix("_armor_trim_smithing_template")?;
    TRIM_PATTERNS
        .iter()
        .position(|&p| p == pat)
        .map(|i| i as u8)
}

/// Returns `true` if `item_id` is a trimmable armor piece (helmet, chestplate, leggings, boots).
pub fn is_trimmable_armor_item(item_id: u32) -> bool {
    let Some(def) = generated_items::by_id(item_id) else {
        return false;
    };
    let short = def.key.strip_prefix("minecraft:").unwrap_or(def.key);
    short.ends_with("_helmet")
        || short.ends_with("_chestplate")
        || short.ends_with("_leggings")
        || short.ends_with("_boots")
}

/// Returns `true` if `item_id` is any Shulker Box item (uncolored or dyed).
pub fn is_shulker_box_item(item_id: u32) -> bool {
    generated_items::by_id(item_id).is_some_and(|d| d.key.ends_with("shulker_box"))
}

/// Returns `true` if `item_id` is a valid beacon payment item (`minecraft:beacon_payment_items`).
pub const fn is_beacon_payment_item(item_id: u32) -> bool {
    matches!(
        item_id,
        generated_items::id::IRON_INGOT
            | generated_items::id::GOLD_INGOT
            | generated_items::id::DIAMOND
            | generated_items::id::EMERALD
            | generated_items::id::NETHERITE_INGOT
    )
}

/// Returns `true` if a block key is a valid beacon pyramid base block (`minecraft:beacon_base_blocks`).
pub fn is_beacon_base_block_key(key: &str) -> bool {
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    matches!(
        short,
        "iron_block" | "gold_block" | "diamond_block" | "emerald_block" | "netherite_block"
    )
}

/// Beacon power effect IDs organized by required pyramid level (`1..=4`).
pub const BEACON_TIER_EFFECTS: &[[u32; 2]; 3] = &[
    [generated_effects::id::SPEED, generated_effects::id::HASTE],
    [
        generated_effects::id::RESISTANCE,
        generated_effects::id::JUMP_BOOST,
    ],
    [generated_effects::id::STRENGTH, u32::MAX],
];

/// Returns `true` if `effect_id` is a valid primary beacon power unlocked at `pyramid_level`.
pub const fn is_valid_beacon_primary(effect_id: u32, pyramid_level: u8) -> bool {
    match effect_id {
        generated_effects::id::SPEED | generated_effects::id::HASTE => pyramid_level >= 1,
        generated_effects::id::RESISTANCE | generated_effects::id::JUMP_BOOST => pyramid_level >= 2,
        generated_effects::id::STRENGTH => pyramid_level >= 3,
        _ => false,
    }
}

/// Official MC `26.4.1` `Registries.MENU` protocol ID for `minecraft:jukebox`.
pub const MENU_JUKEBOX_ID: i32 = 8;
/// Official MC `26.4.1` `Registries.MENU` protocol ID for `minecraft:merchant`.
pub const MENU_MERCHANT_ID: i32 = 20;

/// Official MC `26.3` `Registries.VILLAGER_PROFESSION` (`0..=14`, 15 entries).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum VillagerProfession {
    #[default]
    None = 0,
    Armorer = 1,
    Butcher = 2,
    Cartographer = 3,
    Cleric = 4,
    Farmer = 5,
    Fisherman = 6,
    Fletcher = 7,
    Leatherworker = 8,
    Librarian = 9,
    Mason = 10,
    Nitwit = 11,
    Shepherd = 12,
    Toolsmith = 13,
    Weaponsmith = 14,
}

impl VillagerProfession {
    pub const ALL: [Self; 15] = [
        Self::None,
        Self::Armorer,
        Self::Butcher,
        Self::Cartographer,
        Self::Cleric,
        Self::Farmer,
        Self::Fisherman,
        Self::Fletcher,
        Self::Leatherworker,
        Self::Librarian,
        Self::Mason,
        Self::Nitwit,
        Self::Shepherd,
        Self::Toolsmith,
        Self::Weaponsmith,
    ];

    pub const fn from_id(id: u8) -> Self {
        match id {
            1 => Self::Armorer,
            2 => Self::Butcher,
            3 => Self::Cartographer,
            4 => Self::Cleric,
            5 => Self::Farmer,
            6 => Self::Fisherman,
            7 => Self::Fletcher,
            8 => Self::Leatherworker,
            9 => Self::Librarian,
            10 => Self::Mason,
            11 => Self::Nitwit,
            12 => Self::Shepherd,
            13 => Self::Toolsmith,
            14 => Self::Weaponsmith,
            _ => Self::None,
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::None => "Villager",
            Self::Armorer => "Armorer",
            Self::Butcher => "Butcher",
            Self::Cartographer => "Cartographer",
            Self::Cleric => "Cleric",
            Self::Farmer => "Farmer",
            Self::Fisherman => "Fisherman",
            Self::Fletcher => "Fletcher",
            Self::Leatherworker => "Leatherworker",
            Self::Librarian => "Librarian",
            Self::Mason => "Mason",
            Self::Nitwit => "Nitwit",
            Self::Shepherd => "Shepherd",
            Self::Toolsmith => "Toolsmith",
            Self::Weaponsmith => "Weaponsmith",
        }
    }

    pub const fn workstation_block_key(self) -> Option<&'static str> {
        match self {
            Self::Armorer => Some("minecraft:blast_furnace"),
            Self::Butcher => Some("minecraft:smoker"),
            Self::Cartographer => Some("minecraft:cartography_table"),
            Self::Cleric => Some("minecraft:brewing_stand"),
            Self::Farmer => Some("minecraft:composter"),
            Self::Fisherman => Some("minecraft:barrel"),
            Self::Fletcher => Some("minecraft:fletching_table"),
            Self::Leatherworker => Some("minecraft:cauldron"),
            Self::Librarian => Some("minecraft:lectern"),
            Self::Mason => Some("minecraft:stonecutter"),
            Self::Shepherd => Some("minecraft:loom"),
            Self::Toolsmith => Some("minecraft:smithing_table"),
            Self::Weaponsmith => Some("minecraft:grindstone"),
            Self::None | Self::Nitwit => None,
        }
    }

    pub fn from_workstation_key(key: &str) -> Option<Self> {
        let short = key.strip_prefix("minecraft:").unwrap_or(key);
        match short {
            "blast_furnace" => Some(Self::Armorer),
            "smoker" => Some(Self::Butcher),
            "cartography_table" => Some(Self::Cartographer),
            "brewing_stand" => Some(Self::Cleric),
            "composter" => Some(Self::Farmer),
            "barrel" => Some(Self::Fisherman),
            "fletching_table" => Some(Self::Fletcher),
            "cauldron" | "water_cauldron" | "lava_cauldron" | "powder_snow_cauldron" => {
                Some(Self::Leatherworker)
            }
            "lectern" => Some(Self::Librarian),
            "stonecutter" => Some(Self::Mason),
            "loom" => Some(Self::Shepherd),
            "smithing_table" => Some(Self::Toolsmith),
            "grindstone" => Some(Self::Weaponsmith),
            _ => None,
        }
    }

    pub const fn robe_color(self) -> [u8; 4] {
        match self {
            Self::None => [124, 92, 64, 255],
            Self::Armorer => [88, 92, 98, 255],
            Self::Butcher => [186, 178, 170, 255],
            Self::Cartographer => [198, 186, 152, 255],
            Self::Cleric => [138, 62, 168, 255],
            Self::Farmer => [168, 134, 72, 255],
            Self::Fisherman => [76, 118, 132, 255],
            Self::Fletcher => [146, 118, 76, 255],
            Self::Leatherworker => [118, 78, 48, 255],
            Self::Librarian => [192, 176, 156, 255],
            Self::Mason => [132, 128, 124, 255],
            Self::Nitwit => [68, 128, 68, 255],
            Self::Shepherd => [174, 158, 138, 255],
            Self::Toolsmith => [72, 76, 86, 255],
            Self::Weaponsmith => [62, 62, 68, 255],
        }
    }

    pub const fn can_trade(self) -> bool {
        !matches!(self, Self::None | Self::Nitwit)
    }
}

/// Official MC `26.3` `Registries.VILLAGER_TYPE` (`0..=6`, 7 biome outfits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum VillagerType {
    Desert = 0,
    Jungle = 1,
    #[default]
    Plains = 2,
    Savanna = 3,
    Snow = 4,
    Swamp = 5,
    Taiga = 6,
}

impl VillagerType {
    pub const fn from_id(id: u8) -> Self {
        match id {
            0 => Self::Desert,
            1 => Self::Jungle,
            3 => Self::Savanna,
            4 => Self::Snow,
            5 => Self::Swamp,
            6 => Self::Taiga,
            _ => Self::Plains,
        }
    }

    pub fn from_biome_key(biome_key: &str) -> Self {
        let k = biome_key.strip_prefix("minecraft:").unwrap_or(biome_key);
        if k.contains("desert") || k.contains("badlands") {
            Self::Desert
        } else if k.contains("jungle") {
            Self::Jungle
        } else if k.contains("savanna") {
            Self::Savanna
        } else if k.contains("snow")
            || k.contains("ice")
            || k.contains("frozen")
            || k.contains("grove")
        {
            Self::Snow
        } else if k.contains("swamp") {
            Self::Swamp
        } else if k.contains("taiga") {
            Self::Taiga
        } else {
            Self::Plains
        }
    }
}

/// Returns `true` if `key` is a valid Conduit activating frame block (`prismarine*` or `sea_lantern`).
pub fn is_conduit_frame_block_key(key: &str) -> bool {
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    matches!(
        short,
        "prismarine" | "prismarine_bricks" | "dark_prismarine" | "sea_lantern"
    )
}

/// Returns active Conduit effect radius (`0.0` if `< 16` frame blocks, `32..=96` scaling with frame count).
pub const fn conduit_effect_radius(frame_blocks: usize) -> f64 {
    if frame_blocks < 16 {
        0.0
    } else if frame_blocks < 22 {
        32.0
    } else if frame_blocks < 28 {
        48.0
    } else if frame_blocks < 35 {
        64.0
    } else if frame_blocks < 42 {
        80.0
    } else {
        96.0
    }
}

/// Official MC `26.4.1` `Registries.MENU` protocol IDs for Phase 34 utility blocks.
pub const MENU_LECTERN_ID: i32 = 18;
pub const MENU_LOOM_ID: i32 = 19;
pub const MENU_CARTOGRAPHY_ID: i32 = 24;
pub const MENU_STONECUTTER_ID: i32 = 25;

/// Returns `true` if `key` is a standing, wall, or hanging sign block.
pub fn is_sign_block_key(key: &str) -> bool {
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    short.ends_with("_sign")
}

/// Returns `true` if `key` is a hanging sign block.
pub fn is_hanging_sign_block_key(key: &str) -> bool {
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    short.ends_with("_hanging_sign")
}

/// Returns `true` if `key` is a standing or wall banner block.
pub fn is_banner_block_key(key: &str) -> bool {
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    short.ends_with("_banner")
}

/// Returns `true` if `key` is a campfire or soul campfire block.
pub fn is_campfire_block_key(key: &str) -> bool {
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    matches!(short, "campfire" | "soul_campfire")
}

/// Returns `true` if `key` is an uncolored or dyed candle block.
pub fn is_candle_block_key(key: &str) -> bool {
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    short == "candle" || short.ends_with("_candle")
}

/// Returns `true` if `key` is a decorated pot or chiseled bookshelf block.
pub fn is_decorated_pot_key(key: &str) -> bool {
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    short == "decorated_pot"
}

pub fn is_chiseled_bookshelf_key(key: &str) -> bool {
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    short == "chiseled_bookshelf"
}

/// Oxidation progression step (`0` = fresh, `1` = exposed, `2` = weathered, `3` = oxidized).
pub fn copper_oxidize_next(key: &str) -> Option<String> {
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    if short.starts_with("waxed_") {
        return None;
    }
    let next = if let Some(rest) = short.strip_prefix("exposed_") {
        format!("minecraft:weathered_{rest}")
    } else if let Some(rest) = short.strip_prefix("weathered_") {
        format!("minecraft:oxidized_{rest}")
    } else if short.starts_with("oxidized_") {
        return None;
    } else if short.contains("copper") {
        format!("minecraft:exposed_{short}")
    } else {
        return None;
    };
    Some(next)
}

/// Scrapes one oxidation level off an unwaxed copper block, or removes wax from a waxed one.
pub fn copper_scrape_or_unwax(key: &str) -> Option<String> {
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    if let Some(rest) = short.strip_prefix("waxed_") {
        return Some(format!("minecraft:{rest}"));
    }
    if let Some(rest) = short.strip_prefix("oxidized_") {
        return Some(format!("minecraft:weathered_{rest}"));
    }
    if let Some(rest) = short.strip_prefix("weathered_") {
        return Some(format!("minecraft:exposed_{rest}"));
    }
    if let Some(rest) = short.strip_prefix("exposed_") {
        return Some(format!("minecraft:{rest}"));
    }
    None
}

/// Applies honeycomb wax to an unwaxed copper block.
pub fn copper_wax_apply(key: &str) -> Option<String> {
    let short = key.strip_prefix("minecraft:").unwrap_or(key);
    if short.starts_with("waxed_") || !short.contains("copper") {
        return None;
    }
    Some(format!("minecraft:waxed_{short}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookups_resolve_mc_26_3_items_entities_blocks_and_sounds() {
        let stone = generated_items::by_key("minecraft:stone").expect("stone item");
        assert_eq!(generated_items::by_id(stone.id), Some(stone));

        let player = generated_entities::by_key("player").expect("player entity");
        assert_eq!(player.id, generated_entities::id::PLAYER);

        let zombie = generated_entities::by_key("minecraft:zombie").expect("zombie");
        assert_eq!(zombie.id, generated_entities::id::ZOMBIE);
        assert!(generated_sounds::by_key("block.stone.break").is_some());

        assert!(generated_blocks::is_air_state(
            generated_blocks::default_state::AIR
        ));
        assert!(generated_blocks::parse_block_state_spec("minecraft:oak_log[axis=x]").is_some());
    }

    #[test]
    fn resolves_items_entities_hitboxes_and_durability_specs() {
        assert!(generated_items::by_key("diamond_sword").is_some());
        assert_eq!(entity_hitbox(generated_entities::id::PLAYER), (0.6, 1.8));
        assert_eq!(entity_hitbox(generated_entities::id::PIG), (0.9, 0.9));
        assert_eq!(
            entity_hitbox(generated_entities::id::OAK_BOAT),
            (1.375, 0.5625)
        );
        assert_eq!(entity_hitbox(generated_entities::id::MINECART), (0.98, 0.7));
        assert!(is_boat_entity_type(generated_entities::id::OAK_BOAT));
        assert!(is_chest_boat_entity_type(
            generated_entities::id::OAK_CHEST_BOAT
        ));
        assert!(is_minecart_entity_type(generated_entities::id::MINECART));
        assert!(is_equine_entity_type(generated_entities::id::HORSE));
        assert!(is_horse_armor_item(
            generated_items::id::DIAMOND_HORSE_ARMOR
        ));
        assert_eq!(
            item_max_durability(generated_items::id::WOODEN_PICKAXE),
            Some(59)
        );
        assert_eq!(
            item_max_durability(generated_items::id::IRON_PICKAXE),
            Some(250)
        );
        assert_eq!(
            item_max_durability(generated_items::id::DIAMOND_PICKAXE),
            Some(1561)
        );
        assert_eq!(
            item_tool_spec(generated_items::id::IRON_PICKAXE),
            (ToolCategory::Pickaxe, ToolTier::Iron, 6.0)
        );
        assert_eq!(biomes::BIOMES.len(), 68);
        assert_eq!(
            biomes::biome_name_by_id(biomes::id::DAPPLED_FOREST),
            "minecraft:dappled_forest"
        );
        assert_eq!(biomes::biome_by_key("sulfuric_missing"), None);
        assert_eq!(
            biomes::biome_by_key("sulfur_caves").map(|b| b.id),
            Some(biomes::id::SULFUR_CAVES)
        );
    }

    #[test]
    fn phase34_covers_all_161_entities_128_particles_and_copper_helpers() {
        assert_eq!(
            covered_entity_type_count(),
            generated_entities::TOTAL_ENTITY_TYPES
        );
        assert_eq!(generated_entities::TOTAL_ENTITY_TYPES, 163);
        assert_eq!(entity_type_spec(163), None);

        assert_eq!(
            covered_particle_type_count(),
            generated_particles::TOTAL_PARTICLE_TYPES
        );
        assert_eq!(generated_particles::TOTAL_PARTICLE_TYPES, 128);
        assert_eq!(particle_spec(128), None);

        assert!(is_sign_block_key("minecraft:oak_sign"));
        assert!(is_hanging_sign_block_key("minecraft:cherry_hanging_sign"));
        assert!(is_banner_block_key("minecraft:red_banner"));
        assert!(is_campfire_block_key("minecraft:soul_campfire"));
        assert!(is_candle_block_key("minecraft:cyan_candle"));
        assert_eq!(
            copper_oxidize_next("minecraft:copper_block").as_deref(),
            Some("minecraft:exposed_copper_block")
        );
        assert_eq!(
            copper_scrape_or_unwax("minecraft:waxed_oxidized_copper").as_deref(),
            Some("minecraft:oxidized_copper")
        );
        assert_eq!(
            copper_wax_apply("minecraft:weathered_cut_copper").as_deref(),
            Some("minecraft:waxed_weathered_cut_copper")
        );
    }
}
