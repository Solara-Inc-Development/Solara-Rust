//! Phase 35 Creative Inventory tabs, search filter, `SET_CREATIVE_MODE_SLOT` (`0x39`)
//! validation, and `PICK_ITEM_FROM_BLOCK` (`0x24`) resolution.

use crate::ItemStack;
use solara_data::generated_items::{ITEMS, by_key};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CreativeTab {
    BuildingBlocks,
    Redstone,
    ToolsUtilities,
    Combat,
    FoodDrinks,
    Ingredients,
    SpawnEggs,
    Search,
}

impl CreativeTab {
    pub const ALL: [Self; 8] = [
        Self::BuildingBlocks,
        Self::Redstone,
        Self::ToolsUtilities,
        Self::Combat,
        Self::FoodDrinks,
        Self::Ingredients,
        Self::SpawnEggs,
        Self::Search,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::BuildingBlocks => "BUILDING",
            Self::Redstone => "REDSTONE",
            Self::ToolsUtilities => "TOOLS",
            Self::Combat => "COMBAT",
            Self::FoodDrinks => "FOOD",
            Self::Ingredients => "INGREDIENTS",
            Self::SpawnEggs => "SPAWN EGGS",
            Self::Search => "SEARCH",
        }
    }
}

fn item_matches_tab(short_key: &str, tab: CreativeTab) -> bool {
    match tab {
        CreativeTab::Search => true,
        CreativeTab::SpawnEggs => short_key.ends_with("_spawn_egg"),
        CreativeTab::Redstone => {
            short_key.contains("redstone")
                || short_key.contains("repeater")
                || short_key.contains("comparator")
                || short_key.contains("piston")
                || short_key.contains("observer")
                || short_key.contains("hopper")
                || short_key.contains("dropper")
                || short_key.contains("dispenser")
                || short_key.contains("crafter")
                || short_key.contains("daylight_detector")
                || short_key.contains("target")
                || short_key.contains("lever")
                || short_key.ends_with("_button")
                || short_key.ends_with("_pressure_plate")
        }
        CreativeTab::Combat => {
            short_key.ends_with("_sword")
                || short_key.ends_with("_helmet")
                || short_key.ends_with("_chestplate")
                || short_key.ends_with("_leggings")
                || short_key.ends_with("_boots")
                || matches!(
                    short_key,
                    "bow" | "crossbow" | "arrow" | "shield" | "trident" | "mace"
                )
        }
        CreativeTab::ToolsUtilities => {
            short_key.ends_with("_pickaxe")
                || short_key.ends_with("_axe")
                || short_key.ends_with("_shovel")
                || short_key.ends_with("_hoe")
                || matches!(
                    short_key,
                    "shears"
                        | "flint_and_steel"
                        | "fishing_rod"
                        | "elytra"
                        | "spyglass"
                        | "compass"
                        | "clock"
                        | "bundle"
                )
        }
        CreativeTab::FoodDrinks => {
            short_key.contains("cooked_")
                || short_key.contains("apple")
                || short_key.contains("bread")
                || short_key.contains("potion")
                || short_key.contains("stew")
                || short_key.contains("carrot")
                || short_key.contains("potato")
                || short_key.contains("berry")
                || short_key.contains("beef")
                || short_key.contains("porkchop")
        }
        CreativeTab::Ingredients => {
            short_key.ends_with("_ingot")
                || short_key.ends_with("_nugget")
                || short_key.ends_with("_dust")
                || short_key.ends_with("_dye")
                || matches!(
                    short_key,
                    "diamond"
                        | "emerald"
                        | "coal"
                        | "charcoal"
                        | "stick"
                        | "string"
                        | "leather"
                        | "paper"
                        | "feather"
                        | "breeze_rod"
                        | "blaze_rod"
                        | "nether_star"
                        | "heavy_core"
                )
        }
        CreativeTab::BuildingBlocks => {
            !short_key.ends_with("_spawn_egg")
                && !short_key.ends_with("_sword")
                && !short_key.ends_with("_pickaxe")
                && short_key != "air"
        }
    }
}

/// Lists item protocol IDs belonging to `tab` matching optional case-insensitive substring `query`.
pub fn creative_tab_items(tab: CreativeTab, query: &str) -> Vec<u32> {
    let q = query.trim().to_ascii_lowercase();
    ITEMS
        .iter()
        .filter(|def| {
            let short = def.key.strip_prefix("minecraft:").unwrap_or(def.key);
            if short == "air" {
                return false;
            }
            if !item_matches_tab(short, tab) {
                return false;
            }
            q.is_empty() || short.contains(&q)
        })
        .map(|def| def.id)
        .collect()
}

/// Validates a client `SET_CREATIVE_MODE_SLOT` (`0x39`) write request.
pub fn validate_creative_slot_write(slot: i16, stack: ItemStack, is_creative: bool) -> bool {
    if !is_creative {
        return false;
    }
    if !(1..=45).contains(&slot) {
        return false;
    }
    if stack.is_empty() {
        return true;
    }
    stack.count <= stack.max_stack_size()
        && usize::from(stack.name_len) <= crate::item_stack::MAX_CUSTOM_NAME_BYTES
        && usize::from(stack.ench_count) <= crate::item_stack::MAX_ITEM_ENCHANTMENTS
        && solara_data::generated_items::by_id(stack.item_id).is_some()
}

/// Resolves `PICK_ITEM_FROM_BLOCK` (`0x24`) block key into the corresponding item ID.
pub fn resolve_pick_block_item(block_key: &str) -> Option<u32> {
    let short = block_key.strip_prefix("minecraft:").unwrap_or(block_key);
    let mapped = match short {
        "redstone_wire" => "redstone",
        "water" => "water_bucket",
        "lava" => "lava_bucket",
        "wheat" => "wheat_seeds",
        "carrots" => "carrot",
        "potatoes" => "potato",
        "beetroots" => "beetroot_seeds",
        "wall_torch" => "torch",
        "soul_wall_torch" => "soul_torch",
        "redstone_wall_torch" => "redstone_torch",
        other => other,
    };
    by_key(mapped).map(|d| d.id)
}
