//! Clean-room Vanilla MC `26.4.1` container window layouts, `2x2` / `3x3` shaped & shapeless
//! crafting grid matcher, and server-authoritative `CONTAINER_CLICK` slot transaction engine.

use crate::{ItemStack, PlayerInventory};
use solara_data::generated_items::id as item_id;

/// MC `26.4.1` `Registries.MENU` protocol IDs (`registries.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    Player,       // container_id = 0
    Chest,        // 2 = minecraft:generic_9x3
    DoubleChest,  // 5 = minecraft:generic_9x6
    Generic3x3,   // 6 = minecraft:generic_3x3 (dispenser / dropper)
    Crafter,      // 7 = minecraft:crafter_3x3
    Anvil,        // 9 = minecraft:anvil
    Beacon,       // 10 = minecraft:beacon
    BlastFurnace, // 11 = minecraft:blast_furnace
    BrewingStand, // 12 = minecraft:brewing_stand
    Crafting,     // 13 = minecraft:crafting
    Enchantment,  // 14 = minecraft:enchantment
    Furnace,      // 15 = minecraft:furnace
    Grindstone,   // 16 = minecraft:grindstone
    Hopper,       // 17 = minecraft:hopper
    Lectern,      // 18 = minecraft:lectern
    Loom,         // 19 = minecraft:loom
    Merchant,     // 20 = minecraft:merchant
    ShulkerBox,   // 21 = minecraft:shulker_box
    EnderChest,   // 2 = minecraft:generic_9x3 (per-player persistent)
    Smithing,     // 22 = minecraft:smithing
    Smoker,       // 23 = minecraft:smoker
    Cartography,  // 24 = minecraft:cartography_table
    Stonecutter,  // 25 = minecraft:stonecutter
}

impl MenuKind {
    pub const fn menu_protocol_id(self) -> Option<i32> {
        match self {
            Self::Player => None,
            Self::Chest | Self::EnderChest => Some(2),
            Self::DoubleChest => Some(5),
            Self::Generic3x3 => Some(6),
            Self::Crafter => Some(7),
            Self::Anvil => Some(9),
            Self::Beacon => Some(10),
            Self::BlastFurnace => Some(11),
            Self::BrewingStand => Some(12),
            Self::Crafting => Some(13),
            Self::Enchantment => Some(14),
            Self::Furnace => Some(15),
            Self::Grindstone => Some(16),
            Self::Hopper => Some(17),
            Self::Lectern => Some(18),
            Self::Loom => Some(19),
            Self::Merchant => Some(20),
            Self::ShulkerBox => Some(21),
            Self::Smithing => Some(22),
            Self::Smoker => Some(23),
            Self::Cartography => Some(24),
            Self::Stonecutter => Some(25),
        }
    }

    pub const fn default_title(self) -> &'static str {
        match self {
            Self::Player => "Inventory",
            Self::Chest => "Chest",
            Self::EnderChest => "Ender Chest",
            Self::DoubleChest => "Large Chest",
            Self::Generic3x3 => "Dispenser",
            Self::Crafter => "Crafter",
            Self::Anvil => "Repair & Name",
            Self::Beacon => "Beacon",
            Self::BlastFurnace => "Blast Furnace",
            Self::BrewingStand => "Brewing Stand",
            Self::Crafting => "Crafting",
            Self::Enchantment => "Enchant",
            Self::Furnace => "Furnace",
            Self::Grindstone => "Repair & Disenchant",
            Self::Hopper => "Item Hopper",
            Self::Lectern => "Lectern",
            Self::Loom => "Loom",
            Self::Merchant => "Villager",
            Self::ShulkerBox => "Shulker Box",
            Self::Smithing => "Upgrade Gear",
            Self::Smoker => "Smoker",
            Self::Cartography => "Cartography Table",
            Self::Stonecutter => "Stonecutter",
        }
    }

    pub const fn total_slots(self) -> usize {
        match self {
            Self::Player => 46, // 0 out, 1..5 craft, 5..9 armor, 9..36 main, 36..45 hotbar, 45 offhand
            Self::Crafting => 46, // 0 out, 1..10 craft, 10..37 main, 37..46 hotbar
            Self::Chest | Self::EnderChest | Self::ShulkerBox => 63, // 0..27 box, 27..54 main, 54..63 hotbar
            Self::DoubleChest => 90, // 0..54 chest, 54..81 main, 81..90 hotbar
            Self::Generic3x3 | Self::Crafter => 45, // 0..9 grid, 9..36 main, 36..45 hotbar
            Self::Hopper => 41,      // 0..5 hopper, 5..32 main, 32..41 hotbar
            Self::Beacon | Self::Lectern => 37, // 0 payment/book, 1..28 main, 28..37 hotbar
            Self::Enchantment | Self::Stonecutter => 38, // 0 in, 1 out, 2..29 main, 29..38 hotbar
            Self::BrewingStand => 41, // 0..3 bottles, 3 reagent, 4 fuel, 5..32 main, 32..41 hotbar
            Self::Smithing | Self::Loom => 40, // 0..4 station, 4..31 main, 31..40 hotbar
            Self::Anvil
            | Self::Grindstone
            | Self::Furnace
            | Self::Smoker
            | Self::BlastFurnace
            | Self::Merchant
            | Self::Cartography => 39, // 0..3 station slots, 3..30 main, 30..39 hotbar
        }
    }

    pub const fn container_slot_count(self) -> usize {
        match self {
            Self::Player => 9,
            Self::Crafting => 10,
            Self::Chest | Self::EnderChest | Self::ShulkerBox => 27,
            Self::DoubleChest => 54,
            Self::Generic3x3 | Self::Crafter => 9,
            Self::Hopper => 5,
            Self::Beacon | Self::Lectern => 1,
            Self::Enchantment | Self::Stonecutter => 2,
            Self::BrewingStand => 5,
            Self::Smithing | Self::Loom => 4,
            Self::Anvil
            | Self::Grindstone
            | Self::Furnace
            | Self::Smoker
            | Self::BlastFurnace
            | Self::Merchant
            | Self::Cartography => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickMode {
    Pickup = 0,
    QuickMove = 1,
    Swap = 2,
    Clone = 3,
    Throw = 4,
    QuickCraft = 5,
    PickupAll = 6,
}

impl ClickMode {
    pub const fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::Pickup),
            1 => Some(Self::QuickMove),
            2 => Some(Self::Swap),
            3 => Some(Self::Clone),
            4 => Some(Self::Throw),
            5 => Some(Self::QuickCraft),
            6 => Some(Self::PickupAll),
            _ => None,
        }
    }
}

struct ShapedPattern {
    w: usize,
    h: usize,
    cells: &'static [u32], // 0 = empty
    output: ItemStack,
}

const OAK_PLANK: u32 = item_id::OAK_PLANKS;
const STICK_ID: u32 = item_id::STICK;
const COBBLE: u32 = item_id::COBBLESTONE;
const IRON: u32 = item_id::IRON_INGOT;
const GOLD: u32 = item_id::GOLD_INGOT;
const DIAMOND_ID: u32 = item_id::DIAMOND;
const WOOL: u32 = item_id::WHITE_WOOL;

static SHAPED_RECIPES: &[ShapedPattern] = &[
    ShapedPattern {
        w: 1,
        h: 2,
        cells: &[OAK_PLANK, OAK_PLANK],
        output: ItemStack::new(item_id::STICK, 4),
    },
    ShapedPattern {
        w: 2,
        h: 2,
        cells: &[OAK_PLANK, OAK_PLANK, OAK_PLANK, OAK_PLANK],
        output: ItemStack::new(item_id::CRAFTING_TABLE, 1),
    },
    ShapedPattern {
        w: 1,
        h: 2,
        cells: &[item_id::COAL, STICK_ID],
        output: ItemStack::new(item_id::TORCH, 4),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            COBBLE, COBBLE, COBBLE, COBBLE, 0, COBBLE, COBBLE, COBBLE, COBBLE,
        ],
        output: ItemStack::new(item_id::FURNACE, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            OAK_PLANK, OAK_PLANK, OAK_PLANK, OAK_PLANK, 0, OAK_PLANK, OAK_PLANK, OAK_PLANK,
            OAK_PLANK,
        ],
        output: ItemStack::new(item_id::CHEST, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            OAK_PLANK, OAK_PLANK, OAK_PLANK, 0, STICK_ID, 0, 0, STICK_ID, 0,
        ],
        output: ItemStack::new(item_id::WOODEN_PICKAXE, 1),
    },
    ShapedPattern {
        w: 1,
        h: 3,
        cells: &[OAK_PLANK, OAK_PLANK, STICK_ID],
        output: ItemStack::new(item_id::WOODEN_SWORD, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[COBBLE, COBBLE, COBBLE, 0, STICK_ID, 0, 0, STICK_ID, 0],
        output: ItemStack::new(item_id::STONE_PICKAXE, 1),
    },
    ShapedPattern {
        w: 1,
        h: 3,
        cells: &[COBBLE, COBBLE, STICK_ID],
        output: ItemStack::new(item_id::STONE_SWORD, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[IRON, IRON, IRON, 0, STICK_ID, 0, 0, STICK_ID, 0],
        output: ItemStack::new(item_id::IRON_PICKAXE, 1),
    },
    ShapedPattern {
        w: 1,
        h: 3,
        cells: &[IRON, IRON, STICK_ID],
        output: ItemStack::new(item_id::IRON_SWORD, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            DIAMOND_ID, DIAMOND_ID, DIAMOND_ID, 0, STICK_ID, 0, 0, STICK_ID, 0,
        ],
        output: ItemStack::new(item_id::DIAMOND_PICKAXE, 1),
    },
    ShapedPattern {
        w: 1,
        h: 3,
        cells: &[DIAMOND_ID, DIAMOND_ID, STICK_ID],
        output: ItemStack::new(item_id::DIAMOND_SWORD, 1),
    },
    ShapedPattern {
        w: 3,
        h: 2,
        cells: &[IRON, IRON, IRON, IRON, 0, IRON],
        output: ItemStack::new(item_id::IRON_HELMET, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[IRON, 0, IRON, IRON, IRON, IRON, IRON, IRON, IRON],
        output: ItemStack::new(item_id::IRON_CHESTPLATE, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[IRON, IRON, IRON, IRON, 0, IRON, IRON, 0, IRON],
        output: ItemStack::new(item_id::IRON_LEGGINGS, 1),
    },
    ShapedPattern {
        w: 3,
        h: 2,
        cells: &[IRON, 0, IRON, IRON, 0, IRON],
        output: ItemStack::new(item_id::IRON_BOOTS, 1),
    },
    ShapedPattern {
        w: 3,
        h: 2,
        cells: &[
            DIAMOND_ID, DIAMOND_ID, DIAMOND_ID, DIAMOND_ID, 0, DIAMOND_ID,
        ],
        output: ItemStack::new(item_id::DIAMOND_HELMET, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            DIAMOND_ID, 0, DIAMOND_ID, DIAMOND_ID, DIAMOND_ID, DIAMOND_ID, DIAMOND_ID, DIAMOND_ID,
            DIAMOND_ID,
        ],
        output: ItemStack::new(item_id::DIAMOND_CHESTPLATE, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            STICK_ID, 0, STICK_ID, STICK_ID, STICK_ID, STICK_ID, STICK_ID, 0, STICK_ID,
        ],
        output: ItemStack::new(item_id::LADDER, 3),
    },
    ShapedPattern {
        w: 2,
        h: 3,
        cells: &[
            OAK_PLANK, OAK_PLANK, OAK_PLANK, OAK_PLANK, OAK_PLANK, OAK_PLANK,
        ],
        output: ItemStack::new(item_id::OAK_DOOR, 3),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            0,
            STICK_ID,
            item_id::STRING,
            STICK_ID,
            0,
            item_id::STRING,
            0,
            STICK_ID,
            item_id::STRING,
        ],
        output: ItemStack::new(item_id::BOW, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            OAK_PLANK, IRON, OAK_PLANK, OAK_PLANK, OAK_PLANK, OAK_PLANK, 0, OAK_PLANK, 0,
        ],
        output: ItemStack::new(item_id::SHIELD, 1),
    },
    ShapedPattern {
        w: 3,
        h: 2,
        cells: &[WOOL, WOOL, WOOL, OAK_PLANK, OAK_PLANK, OAK_PLANK],
        output: ItemStack::new(item_id::RED_BED, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            GOLD,
            GOLD,
            GOLD,
            GOLD,
            item_id::APPLE,
            GOLD,
            GOLD,
            GOLD,
            GOLD,
        ],
        output: ItemStack::new(item_id::GOLDEN_APPLE, 1),
    },
    ShapedPattern {
        w: 3,
        h: 1,
        cells: &[item_id::WHEAT, item_id::WHEAT, item_id::WHEAT],
        output: ItemStack::new(item_id::BREAD, 1),
    },
    ShapedPattern {
        w: 2,
        h: 2,
        cells: &[0, IRON, IRON, 0],
        output: ItemStack::new(item_id::SHEARS, 1),
    },
    ShapedPattern {
        w: 2,
        h: 3,
        cells: &[OAK_PLANK, OAK_PLANK, 0, STICK_ID, 0, STICK_ID],
        output: ItemStack::new(item_id::WOODEN_HOE, 1),
    },
    ShapedPattern {
        w: 2,
        h: 3,
        cells: &[IRON, IRON, 0, STICK_ID, 0, STICK_ID],
        output: ItemStack::new(item_id::IRON_HOE, 1),
    },
    ShapedPattern {
        w: 2,
        h: 3,
        cells: &[DIAMOND_ID, DIAMOND_ID, 0, STICK_ID, 0, STICK_ID],
        output: ItemStack::new(item_id::DIAMOND_HOE, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            OAK_PLANK,
            OAK_PLANK,
            OAK_PLANK,
            item_id::BOOK,
            item_id::BOOK,
            item_id::BOOK,
            OAK_PLANK,
            OAK_PLANK,
            OAK_PLANK,
        ],
        output: ItemStack::new(item_id::BOOKSHELF, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            0,
            item_id::BOOK,
            0,
            DIAMOND_ID,
            item_id::OBSIDIAN,
            DIAMOND_ID,
            item_id::OBSIDIAN,
            item_id::OBSIDIAN,
            item_id::OBSIDIAN,
        ],
        output: ItemStack::new(item_id::ENCHANTING_TABLE, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            item_id::IRON_BLOCK,
            item_id::IRON_BLOCK,
            item_id::IRON_BLOCK,
            0,
            IRON,
            0,
            IRON,
            IRON,
            IRON,
        ],
        output: ItemStack::new(item_id::ANVIL, 1),
    },
    ShapedPattern {
        w: 3,
        h: 2,
        cells: &[
            STICK_ID,
            item_id::STONE_SLAB,
            STICK_ID,
            OAK_PLANK,
            0,
            OAK_PLANK,
        ],
        output: ItemStack::new(item_id::GRINDSTONE, 1),
    },
    ShapedPattern {
        w: 3,
        h: 2,
        cells: &[0, item_id::BLAZE_ROD, 0, COBBLE, COBBLE, COBBLE],
        output: ItemStack::new(item_id::BREWING_STAND, 1),
    },
    ShapedPattern {
        w: 3,
        h: 2,
        cells: &[item_id::GLASS, 0, item_id::GLASS, 0, item_id::GLASS, 0],
        output: ItemStack::new(item_id::GLASS_BOTTLE, 3),
    },
    ShapedPattern {
        w: 3,
        h: 2,
        cells: &[OAK_PLANK, 0, OAK_PLANK, OAK_PLANK, OAK_PLANK, OAK_PLANK],
        output: ItemStack::new(item_id::OAK_BOAT, 1),
    },
    ShapedPattern {
        w: 3,
        h: 2,
        cells: &[IRON, 0, IRON, IRON, IRON, IRON],
        output: ItemStack::new(item_id::MINECART, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[IRON, 0, IRON, IRON, STICK_ID, IRON, IRON, 0, IRON],
        output: ItemStack::new(item_id::RAIL, 16),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            item_id::GOLD_INGOT,
            0,
            item_id::GOLD_INGOT,
            item_id::GOLD_INGOT,
            STICK_ID,
            item_id::GOLD_INGOT,
            item_id::GOLD_INGOT,
            item_id::REDSTONE,
            item_id::GOLD_INGOT,
        ],
        output: ItemStack::new(item_id::POWERED_RAIL, 6),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            IRON,
            0,
            IRON,
            IRON,
            item_id::STONE_PRESSURE_PLATE,
            IRON,
            IRON,
            item_id::REDSTONE,
            IRON,
        ],
        output: ItemStack::new(item_id::DETECTOR_RAIL, 6),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            IRON,
            STICK_ID,
            IRON,
            IRON,
            item_id::REDSTONE_TORCH,
            IRON,
            IRON,
            STICK_ID,
            IRON,
        ],
        output: ItemStack::new(item_id::ACTIVATOR_RAIL, 6),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            0,
            0,
            STICK_ID,
            0,
            STICK_ID,
            item_id::STRING,
            STICK_ID,
            0,
            item_id::STRING,
        ],
        output: ItemStack::new(item_id::FISHING_ROD, 1),
    },
    ShapedPattern {
        w: 3,
        h: 3,
        cells: &[
            item_id::STRING,
            item_id::STRING,
            0,
            item_id::STRING,
            item_id::SLIME_BALL,
            0,
            0,
            0,
            item_id::STRING,
        ],
        output: ItemStack::new(item_id::LEAD, 2),
    },
];

/// Evaluates `2x2` or `3x3` crafting grid contents against shaped & shapeless Survival recipes,
/// including `minecraft:crafting_imbue` Tipped Arrows (`8 arrow + 1 lingering_potion`).
pub fn match_crafting_grid(grid_side: usize, grid: &[ItemStack]) -> Option<ItemStack> {
    if grid_side == 0 || grid_side > usize::from(u8::MAX) {
        return None;
    }
    let cell_count = grid_side.checked_mul(grid_side)?;
    if grid.len() < cell_count {
        return None;
    }
    let active_grid = &grid[..cell_count];
    if grid_side == 3 {
        let mut arrow_cnt = 0usize;
        let mut lingering = None;
        for &st in active_grid {
            if st.is_empty() {
                continue;
            }
            if st.item_id == item_id::ARROW {
                arrow_cnt += 1;
            } else if st.item_id == item_id::LINGERING_POTION && lingering.is_none() {
                lingering = Some(st);
            } else {
                lingering = None;
                arrow_cnt = 0;
                break;
            }
        }
        if arrow_cnt == 8
            && let Some(ling) = lingering
        {
            return Some(ItemStack::with_potion(
                item_id::TIPPED_ARROW,
                8,
                ling.potion_id_opt().unwrap_or(0),
            ));
        }
    }
    if let Some(dp) = crate::datapack::active_datapack()
        && let Some(res) = dp.match_crafting_grid(active_grid, grid_side as u8, grid_side as u8)
    {
        return Some(res);
    }

    // 1. Shapeless recipes
    let mut non_empty = Vec::new();
    for &st in active_grid {
        if !st.is_empty() {
            non_empty.push(st.item_id);
        }
    }
    if non_empty.is_empty() {
        return None;
    }
    if non_empty.as_slice() == [item_id::OAK_LOG] {
        return Some(ItemStack::new(item_id::OAK_PLANKS, 4));
    }
    if non_empty.as_slice() == [item_id::BONE] {
        return Some(ItemStack::new(item_id::BONE_MEAL, 3));
    }
    if non_empty.as_slice() == [item_id::BLAZE_ROD] {
        return Some(ItemStack::new(item_id::BLAZE_POWDER, 2));
    }

    // 2. Shaped bounding box
    let mut min_x = grid_side;
    let mut max_x = 0usize;
    let mut min_y = grid_side;
    let mut max_y = 0usize;
    for y in 0..grid_side {
        for x in 0..grid_side {
            if !active_grid[y * grid_side + x].is_empty() {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    let bw = max_x - min_x + 1;
    let bh = max_y - min_y + 1;

    for pat in SHAPED_RECIPES {
        if pat.w == bw && pat.h == bh {
            let mut normal_ok = true;
            let mut mirror_ok = true;
            for py in 0..bh {
                for px in 0..bw {
                    let st = active_grid[(min_y + py) * grid_side + (min_x + px)];
                    let actual = if st.is_empty() { 0 } else { st.item_id };
                    if actual != pat.cells[py * pat.w + px] {
                        normal_ok = false;
                    }
                    if actual != pat.cells[py * pat.w + (pat.w - 1 - px)] {
                        mirror_ok = false;
                    }
                    if !normal_ok && !mirror_ok {
                        break;
                    }
                }
                if !normal_ok && !mirror_ok {
                    break;
                }
            }
            if normal_ok || mirror_ok {
                return Some(pat.output);
            }
        }
    }
    None
}

fn can_stack_together(a: ItemStack, b: ItemStack) -> bool {
    a.can_stack_with(&b) && a.max_stack_size() > 1
}

/// Unified mutable view over any open Vanilla window (`Player`, `Crafting`, `Chest`, `Furnace`, etc.).
pub struct WindowSlotView<'a> {
    pub menu: MenuKind,
    pub player_inv: &'a mut PlayerInventory,
    pub container_slots: &'a mut [ItemStack], // chest (27/54) or furnace (3)
    pub craft_grid: &'a mut [ItemStack; 9],   // 2x2 uses 0..4, 3x3 uses 0..9
    pub carried: &'a mut ItemStack,
    pub drag_slots: &'a mut Vec<usize>,
    pub drag_button: &'a mut u8,
}

impl<'a> WindowSlotView<'a> {
    pub fn total_slots(&self) -> usize {
        self.menu.total_slots()
    }

    pub fn crafting_side(&self) -> usize {
        match self.menu {
            MenuKind::Player => 2,
            MenuKind::Crafting => 3,
            _ => 0,
        }
    }

    pub fn is_craft_output(&self, slot: usize) -> bool {
        matches!(self.menu, MenuKind::Player | MenuKind::Crafting) && slot == 0
    }

    fn is_output_slot(&self, slot: usize) -> bool {
        self.is_craft_output(slot)
            || (self.menu == MenuKind::Stonecutter && slot == 1)
            || (matches!(self.menu, MenuKind::Smithing | MenuKind::Loom) && slot == 3)
            || (matches!(
                self.menu,
                MenuKind::Anvil
                    | MenuKind::Grindstone
                    | MenuKind::Furnace
                    | MenuKind::Smoker
                    | MenuKind::BlastFurnace
                    | MenuKind::Merchant
                    | MenuKind::Cartography
            ) && slot == 2)
    }

    fn is_single_item_slot(&self, slot: usize) -> bool {
        (matches!(self.menu, MenuKind::Enchantment | MenuKind::Beacon) && slot == 0)
            || (self.menu == MenuKind::BrewingStand && (0..=2).contains(&slot))
    }

    fn can_fit_all(&self, stack: ItemStack, range: std::ops::Range<usize>) -> bool {
        if stack.is_empty() {
            return true;
        }
        let max_s = stack.max_stack_size();
        let mut remaining = u32::from(stack.count);
        if max_s > 1 {
            for idx in range.clone() {
                let cur = self.get_slot(idx);
                if can_stack_together(cur, stack) && cur.count < max_s {
                    remaining =
                        remaining.saturating_sub(u32::from(max_s.saturating_sub(cur.count)));
                    if remaining == 0 {
                        return true;
                    }
                }
            }
        }
        for idx in range {
            if self.get_slot(idx).is_empty() && self.can_place_in_slot(idx, stack) {
                let cap = if self.is_single_item_slot(idx) {
                    1
                } else {
                    u32::from(max_s)
                };
                remaining = remaining.saturating_sub(cap);
                if remaining == 0 {
                    return true;
                }
            }
        }
        false
    }

    pub fn get_slot(&self, slot: usize) -> ItemStack {
        match self.menu {
            MenuKind::Player => match slot {
                0 => match_crafting_grid(2, &self.craft_grid[..4]).unwrap_or(ItemStack::EMPTY),
                1..=4 => self.craft_grid[slot - 1],
                5..=8 => self.player_inv.armor[8 - slot], // 5=helmet(3), 8=boots(0)
                9..=35 => self.player_inv.main[slot],
                36..=44 => self.player_inv.main[slot - 36],
                45 => self.player_inv.offhand,
                _ => ItemStack::EMPTY,
            },
            MenuKind::Crafting => match slot {
                0 => match_crafting_grid(3, &self.craft_grid[..9]).unwrap_or(ItemStack::EMPTY),
                1..=9 => self.craft_grid[slot - 1],
                10..=36 => self.player_inv.main[slot - 1], // 10..37 -> main[9..36]
                37..=45 => self.player_inv.main[slot - 37],
                _ => ItemStack::EMPTY,
            },
            MenuKind::Chest | MenuKind::EnderChest | MenuKind::ShulkerBox => {
                if slot < 27 {
                    self.container_slots.get(slot).copied().unwrap_or_default()
                } else if slot < 54 {
                    self.player_inv.main[slot - 27 + 9]
                } else if slot < 63 {
                    self.player_inv.main[slot - 54]
                } else {
                    ItemStack::EMPTY
                }
            }
            MenuKind::DoubleChest => {
                if slot < 54 {
                    self.container_slots.get(slot).copied().unwrap_or_default()
                } else if slot < 81 {
                    self.player_inv.main[slot - 54 + 9]
                } else if slot < 90 {
                    self.player_inv.main[slot - 81]
                } else {
                    ItemStack::EMPTY
                }
            }
            MenuKind::Generic3x3 | MenuKind::Crafter => {
                if slot < 9 {
                    self.container_slots.get(slot).copied().unwrap_or_default()
                } else if slot < 36 {
                    self.player_inv.main[slot - 9 + 9]
                } else if slot < 45 {
                    self.player_inv.main[slot - 36]
                } else {
                    ItemStack::EMPTY
                }
            }
            MenuKind::Hopper => {
                if slot < 5 {
                    self.container_slots.get(slot).copied().unwrap_or_default()
                } else if slot < 32 {
                    self.player_inv.main[slot - 5 + 9]
                } else if slot < 41 {
                    self.player_inv.main[slot - 32]
                } else {
                    ItemStack::EMPTY
                }
            }
            MenuKind::Beacon => {
                if slot == 0 {
                    self.container_slots.first().copied().unwrap_or_default()
                } else if slot < 28 {
                    self.player_inv.main[slot - 1 + 9]
                } else if slot < 37 {
                    self.player_inv.main[slot - 28]
                } else {
                    ItemStack::EMPTY
                }
            }
            MenuKind::Smithing => {
                if slot < 4 {
                    self.container_slots.get(slot).copied().unwrap_or_default()
                } else if slot < 31 {
                    self.player_inv.main[slot - 4 + 9]
                } else if slot < 40 {
                    self.player_inv.main[slot - 31]
                } else {
                    ItemStack::EMPTY
                }
            }
            MenuKind::Enchantment | MenuKind::Stonecutter => {
                if slot < 2 {
                    self.container_slots.get(slot).copied().unwrap_or_default()
                } else if slot < 29 {
                    self.player_inv.main[slot - 2 + 9]
                } else if slot < 38 {
                    self.player_inv.main[slot - 29]
                } else {
                    ItemStack::EMPTY
                }
            }
            MenuKind::Lectern => {
                if slot == 0 {
                    self.container_slots.first().copied().unwrap_or_default()
                } else if slot < 28 {
                    self.player_inv.main[slot - 1 + 9]
                } else if slot < 37 {
                    self.player_inv.main[slot - 28]
                } else {
                    ItemStack::EMPTY
                }
            }
            MenuKind::Loom => {
                if slot < 4 {
                    self.container_slots.get(slot).copied().unwrap_or_default()
                } else if slot < 31 {
                    self.player_inv.main[slot - 4 + 9]
                } else if slot < 40 {
                    self.player_inv.main[slot - 31]
                } else {
                    ItemStack::EMPTY
                }
            }
            MenuKind::BrewingStand => {
                if slot < 5 {
                    self.container_slots.get(slot).copied().unwrap_or_default()
                } else if slot < 32 {
                    self.player_inv.main[slot - 5 + 9]
                } else if slot < 41 {
                    self.player_inv.main[slot - 32]
                } else {
                    ItemStack::EMPTY
                }
            }
            MenuKind::Anvil
            | MenuKind::Grindstone
            | MenuKind::Furnace
            | MenuKind::Smoker
            | MenuKind::BlastFurnace
            | MenuKind::Merchant
            | MenuKind::Cartography => {
                if slot < 3 {
                    self.container_slots.get(slot).copied().unwrap_or_default()
                } else if slot < 30 {
                    self.player_inv.main[slot - 3 + 9]
                } else if slot < 39 {
                    self.player_inv.main[slot - 30]
                } else {
                    ItemStack::EMPTY
                }
            }
        }
    }

    pub fn set_slot(&mut self, slot: usize, val: ItemStack) {
        let val = if val.is_empty() {
            ItemStack::EMPTY
        } else {
            val
        };
        match self.menu {
            MenuKind::Player => match slot {
                0 => {}
                1..=4 => self.craft_grid[slot - 1] = val,
                5..=8 => self.player_inv.armor[8 - slot] = val,
                9..=35 => self.player_inv.main[slot] = val,
                36..=44 => self.player_inv.main[slot - 36] = val,
                45 => self.player_inv.offhand = val,
                _ => {}
            },
            MenuKind::Crafting => match slot {
                0 => {}
                1..=9 => self.craft_grid[slot - 1] = val,
                10..=36 => self.player_inv.main[slot - 1] = val,
                37..=45 => self.player_inv.main[slot - 37] = val,
                _ => {}
            },
            MenuKind::Chest | MenuKind::EnderChest | MenuKind::ShulkerBox => {
                if slot < 27 {
                    if let Some(s) = self.container_slots.get_mut(slot) {
                        *s = val;
                    }
                } else if slot < 54 {
                    self.player_inv.main[slot - 27 + 9] = val;
                } else if slot < 63 {
                    self.player_inv.main[slot - 54] = val;
                }
            }
            MenuKind::DoubleChest => {
                if slot < 54 {
                    if let Some(s) = self.container_slots.get_mut(slot) {
                        *s = val;
                    }
                } else if slot < 81 {
                    self.player_inv.main[slot - 54 + 9] = val;
                } else if slot < 90 {
                    self.player_inv.main[slot - 81] = val;
                }
            }
            MenuKind::Generic3x3 | MenuKind::Crafter => {
                if slot < 9 {
                    if let Some(s) = self.container_slots.get_mut(slot) {
                        *s = val;
                    }
                } else if slot < 36 {
                    self.player_inv.main[slot - 9 + 9] = val;
                } else if slot < 45 {
                    self.player_inv.main[slot - 36] = val;
                }
            }
            MenuKind::Hopper => {
                if slot < 5 {
                    if let Some(s) = self.container_slots.get_mut(slot) {
                        *s = val;
                    }
                } else if slot < 32 {
                    self.player_inv.main[slot - 5 + 9] = val;
                } else if slot < 41 {
                    self.player_inv.main[slot - 32] = val;
                }
            }
            MenuKind::Beacon | MenuKind::Lectern => {
                if slot == 0 {
                    if let Some(s) = self.container_slots.first_mut() {
                        *s = val;
                    }
                } else if slot < 28 {
                    self.player_inv.main[slot - 1 + 9] = val;
                } else if slot < 37 {
                    self.player_inv.main[slot - 28] = val;
                }
            }
            MenuKind::Smithing | MenuKind::Loom => {
                if slot < 4 {
                    if let Some(s) = self.container_slots.get_mut(slot) {
                        *s = val;
                    }
                } else if slot < 31 {
                    self.player_inv.main[slot - 4 + 9] = val;
                } else if slot < 40 {
                    self.player_inv.main[slot - 31] = val;
                }
            }
            MenuKind::Enchantment | MenuKind::Stonecutter => {
                if slot < 2 {
                    if let Some(s) = self.container_slots.get_mut(slot) {
                        *s = val;
                    }
                } else if slot < 29 {
                    self.player_inv.main[slot - 2 + 9] = val;
                } else if slot < 38 {
                    self.player_inv.main[slot - 29] = val;
                }
            }
            MenuKind::BrewingStand => {
                if slot < 5 {
                    if let Some(s) = self.container_slots.get_mut(slot) {
                        *s = val;
                    }
                } else if slot < 32 {
                    self.player_inv.main[slot - 5 + 9] = val;
                } else if slot < 41 {
                    self.player_inv.main[slot - 32] = val;
                }
            }
            MenuKind::Anvil
            | MenuKind::Grindstone
            | MenuKind::Furnace
            | MenuKind::Smoker
            | MenuKind::BlastFurnace
            | MenuKind::Merchant
            | MenuKind::Cartography => {
                if slot < 3 {
                    if let Some(s) = self.container_slots.get_mut(slot) {
                        *s = val;
                    }
                } else if slot < 30 {
                    self.player_inv.main[slot - 3 + 9] = val;
                } else if slot < 39 {
                    self.player_inv.main[slot - 30] = val;
                }
            }
        }
    }

    pub fn snapshot_all_slots(&self) -> Vec<ItemStack> {
        (0..self.total_slots()).map(|i| self.get_slot(i)).collect()
    }

    fn consume_one_craft_input(&mut self) {
        let count = self.crafting_side() * self.crafting_side();
        for st in &mut self.craft_grid[..count] {
            if !st.is_empty() {
                st.count = st.count.saturating_sub(1);
                if st.count == 0 {
                    *st = ItemStack::EMPTY;
                }
            }
        }
    }

    fn can_place_in_slot(&self, slot: usize, stack: ItemStack) -> bool {
        if self.is_output_slot(slot) {
            return false;
        }
        if self.menu == MenuKind::Player && (5..=8).contains(&slot) {
            if stack.is_empty() {
                return true;
            }
            let expected_armor_idx = 8 - slot;
            return stack
                .armor_slot_and_defense()
                .is_some_and(|(a_idx, _)| a_idx == expected_armor_idx);
        }
        if self.menu == MenuKind::ShulkerBox
            && slot < 27
            && !stack.is_empty()
            && solara_data::is_shulker_box_item(stack.item_id)
        {
            return false;
        }
        if self.menu == MenuKind::Beacon && slot == 0 && !stack.is_empty() {
            return solara_data::is_beacon_payment_item(stack.item_id)
                && (stack.count == 1 || self.get_slot(0).is_empty());
        }
        if self.menu == MenuKind::Enchantment && slot == 1 && !stack.is_empty() {
            return stack.item_id == item_id::LAPIS_LAZULI;
        }
        if self.menu == MenuKind::Enchantment && slot == 0 && !stack.is_empty() {
            return stack.count == 1 || self.get_slot(0).is_empty();
        }
        if self.menu == MenuKind::BrewingStand && !stack.is_empty() {
            return match slot {
                0..=2 => {
                    crate::brewing::is_potion_bottle(stack.item_id)
                        && (stack.count == 1 || self.get_slot(slot).is_empty())
                }
                3 => crate::brewing::is_brewing_reagent(stack.item_id),
                4 => crate::brewing::is_brewing_fuel(stack.item_id),
                _ => true,
            };
        }
        true
    }

    fn move_into_range(
        &mut self,
        mut stack: ItemStack,
        range: std::ops::Range<usize>,
    ) -> ItemStack {
        if stack.is_empty() {
            return ItemStack::EMPTY;
        }
        let max_s = stack.max_stack_size();
        if max_s > 1 {
            for idx in range.clone() {
                let cur = self.get_slot(idx);
                if can_stack_together(cur, stack) && cur.count < max_s {
                    let take = max_s.saturating_sub(cur.count).min(stack.count);
                    let mut next = cur;
                    next.count = next.count.saturating_add(take);
                    self.set_slot(idx, next);
                    stack.count = stack.count.saturating_sub(take);
                    if stack.count == 0 {
                        return ItemStack::EMPTY;
                    }
                }
            }
        }
        for idx in range {
            if self.get_slot(idx).is_empty() && self.can_place_in_slot(idx, stack) {
                let take = if self.is_single_item_slot(idx) {
                    1
                } else {
                    max_s.min(stack.count)
                };
                self.set_slot(idx, stack.with_count(take));
                stack.count = stack.count.saturating_sub(take);
                if stack.count == 0 {
                    return ItemStack::EMPTY;
                }
            }
        }
        stack
    }

    /// Executes a server-authoritative Vanilla `CONTAINER_CLICK` transaction, returning any dropped items.
    pub fn apply_click(
        &mut self,
        slot_num: i16,
        button_num: i8,
        mode: ClickMode,
    ) -> Vec<ItemStack> {
        let mut drops = Vec::new();
        let total = self.total_slots();

        match mode {
            ClickMode::QuickCraft => {
                let phase = button_num & 0x03;
                let btn = ((button_num >> 2) & 0x03) as u8;
                match phase {
                    0 => {
                        self.drag_slots.clear();
                        *self.drag_button = btn;
                    }
                    1 => {
                        if slot_num >= 0 {
                            let s = slot_num as usize;
                            if s < total
                                && !self.drag_slots.contains(&s)
                                && self.can_place_in_slot(s, *self.carried)
                            {
                                self.drag_slots.push(s);
                            }
                        }
                    }
                    2 => {
                        if !self.carried.is_empty()
                            && !self.drag_slots.is_empty()
                            && (*self.drag_button == 0 || *self.drag_button == 1)
                        {
                            let mut rem = *self.carried;
                            if *self.drag_button == 0
                                && usize::from(rem.count) < self.drag_slots.len()
                            {
                                self.drag_slots.clear();
                                return drops;
                            }
                            let per_slot = if *self.drag_button == 1 {
                                1u8
                            } else {
                                (usize::from(rem.count) / self.drag_slots.len()).max(1) as u8
                            };
                            let slots = self.drag_slots.clone();
                            for s in slots {
                                if rem.is_empty() {
                                    break;
                                }
                                if !self.can_place_in_slot(s, rem) {
                                    continue;
                                }
                                let cur = self.get_slot(s);
                                if cur.is_empty() || can_stack_together(cur, rem) {
                                    let max_s = if self.is_single_item_slot(s) {
                                        1
                                    } else {
                                        rem.max_stack_size()
                                    };
                                    let cur_cnt = cur.count;
                                    let add =
                                        per_slot.min(max_s.saturating_sub(cur_cnt)).min(rem.count);
                                    if add > 0 {
                                        self.set_slot(
                                            s,
                                            rem.with_count(cur_cnt.saturating_add(add)),
                                        );
                                        rem.count = rem.count.saturating_sub(add);
                                    }
                                }
                            }
                            *self.carried = if rem.count == 0 {
                                ItemStack::EMPTY
                            } else {
                                rem
                            };
                        }
                        self.drag_slots.clear();
                    }
                    _ => self.drag_slots.clear(),
                }
                return drops;
            }
            ClickMode::Pickup => {
                if slot_num == -999 {
                    if !self.carried.is_empty() {
                        if button_num == 0 {
                            drops.push(*self.carried);
                            *self.carried = ItemStack::EMPTY;
                        } else if button_num == 1 {
                            drops.push(self.carried.with_count(1));
                            self.carried.count = self.carried.count.saturating_sub(1);
                            if self.carried.count == 0 {
                                *self.carried = ItemStack::EMPTY;
                            }
                        }
                    }
                    return drops;
                }
                if slot_num < 0 || (slot_num as usize) >= total {
                    return drops;
                }
                let s = slot_num as usize;

                if self.is_craft_output(s) {
                    let out = self.get_slot(s);
                    if !out.is_empty() {
                        if self.carried.is_empty() {
                            *self.carried = out;
                            self.consume_one_craft_input();
                        } else if can_stack_together(*self.carried, out)
                            && self
                                .carried
                                .count
                                .checked_add(out.count)
                                .is_some_and(|sum| sum <= out.max_stack_size())
                        {
                            self.carried.count += out.count;
                            self.consume_one_craft_input();
                        }
                    }
                    return drops;
                }

                let cur = self.get_slot(s);
                if button_num == 0 {
                    if self.carried.is_empty() {
                        *self.carried = cur;
                        self.set_slot(s, ItemStack::EMPTY);
                    } else if self.can_place_in_slot(s, *self.carried) {
                        if cur.is_empty() {
                            if self.is_single_item_slot(s) && self.carried.count > 1 {
                                self.set_slot(s, self.carried.with_count(1));
                                self.carried.count = self.carried.count.saturating_sub(1);
                            } else {
                                self.set_slot(s, *self.carried);
                                *self.carried = ItemStack::EMPTY;
                            }
                        } else if can_stack_together(cur, *self.carried) {
                            let max_s = if self.is_single_item_slot(s) {
                                1
                            } else {
                                cur.max_stack_size()
                            };
                            let move_cnt = max_s.saturating_sub(cur.count).min(self.carried.count);
                            let mut next = cur;
                            next.count = next.count.saturating_add(move_cnt);
                            self.set_slot(s, next);
                            self.carried.count = self.carried.count.saturating_sub(move_cnt);
                            if self.carried.count == 0 {
                                *self.carried = ItemStack::EMPTY;
                            }
                        } else {
                            self.set_slot(s, *self.carried);
                            *self.carried = cur;
                        }
                    }
                } else if button_num == 1 {
                    if self.carried.is_empty() {
                        if !cur.is_empty() {
                            let take = cur.count.div_ceil(2);
                            let left = cur.count.saturating_sub(take);
                            *self.carried = cur.with_count(take);
                            self.set_slot(
                                s,
                                if left == 0 {
                                    ItemStack::EMPTY
                                } else {
                                    cur.with_count(left)
                                },
                            );
                        }
                    } else if self.can_place_in_slot(s, *self.carried) {
                        if cur.is_empty() {
                            self.set_slot(s, self.carried.with_count(1));
                            self.carried.count = self.carried.count.saturating_sub(1);
                            if self.carried.count == 0 {
                                *self.carried = ItemStack::EMPTY;
                            }
                        } else if can_stack_together(cur, *self.carried)
                            && !self.is_single_item_slot(s)
                            && cur.count < cur.max_stack_size()
                        {
                            let mut next = cur;
                            next.count = next.count.saturating_add(1);
                            self.set_slot(s, next);
                            self.carried.count = self.carried.count.saturating_sub(1);
                            if self.carried.count == 0 {
                                *self.carried = ItemStack::EMPTY;
                            }
                        }
                    }
                }
            }
            ClickMode::QuickMove => {
                if slot_num < 0 || (slot_num as usize) >= total {
                    return drops;
                }
                let s = slot_num as usize;
                let cont_n = self.menu.container_slot_count();
                let main_start = cont_n;
                let main_end = cont_n + 27;
                let hot_start = main_end;
                let hot_end = hot_start + 9;

                if self.is_craft_output(s) {
                    for _ in 0..64 {
                        let out = self.get_slot(s);
                        if out.is_empty() || !self.can_fit_all(out, main_start..hot_end) {
                            break;
                        }
                        let _ = self.move_into_range(out, main_start..hot_end);
                        self.consume_one_craft_input();
                    }
                    return drops;
                }

                let cur = self.get_slot(s);
                if cur.is_empty() {
                    return drops;
                }
                let leftover = if s < cont_n {
                    self.move_into_range(cur, main_start..hot_end)
                } else if self.menu == MenuKind::Player {
                    if (9..36).contains(&s) {
                        self.move_into_range(cur, 36..45)
                    } else if (36..45).contains(&s) {
                        self.move_into_range(cur, 9..36)
                    } else {
                        self.move_into_range(cur, 9..45)
                    }
                } else if self.menu == MenuKind::Crafting {
                    if (10..37).contains(&s) {
                        self.move_into_range(cur, 37..46)
                    } else {
                        self.move_into_range(cur, 10..37)
                    }
                } else if matches!(
                    self.menu,
                    MenuKind::Chest
                        | MenuKind::DoubleChest
                        | MenuKind::EnderChest
                        | MenuKind::ShulkerBox
                        | MenuKind::Generic3x3
                        | MenuKind::Crafter
                        | MenuKind::Hopper
                ) {
                    self.move_into_range(cur, 0..cont_n)
                } else if matches!(
                    self.menu,
                    MenuKind::Beacon | MenuKind::Lectern | MenuKind::Stonecutter
                ) {
                    self.move_into_range(cur, 0..1)
                } else if self.menu == MenuKind::Enchantment {
                    if cur.item_id == item_id::LAPIS_LAZULI {
                        self.move_into_range(cur, 1..2)
                    } else {
                        self.move_into_range(cur, 0..1)
                    }
                } else if self.menu == MenuKind::Smithing || self.menu == MenuKind::Loom {
                    self.move_into_range(cur, 0..3)
                } else if matches!(
                    self.menu,
                    MenuKind::Furnace | MenuKind::Smoker | MenuKind::BlastFurnace
                ) {
                    if matches!(
                        cur.item_id,
                        item_id::COAL
                            | item_id::CHARCOAL
                            | item_id::COAL_BLOCK
                            | item_id::BLAZE_ROD
                            | item_id::LAVA_BUCKET
                            | item_id::DRIED_KELP_BLOCK
                    ) {
                        self.move_into_range(cur, 1..2)
                    } else {
                        self.move_into_range(cur, 0..2)
                    }
                } else if self.menu == MenuKind::BrewingStand {
                    if crate::brewing::is_brewing_fuel(cur.item_id) {
                        let rem = self.move_into_range(cur, 4..5);
                        if !rem.is_empty() && crate::brewing::is_brewing_reagent(rem.item_id) {
                            self.move_into_range(rem, 3..4)
                        } else {
                            rem
                        }
                    } else if crate::brewing::is_brewing_reagent(cur.item_id) {
                        self.move_into_range(cur, 3..4)
                    } else if crate::brewing::is_potion_bottle(cur.item_id) {
                        self.move_into_range(cur, 0..3)
                    } else {
                        cur
                    }
                } else {
                    self.move_into_range(cur, 0..2)
                };
                self.set_slot(s, leftover);
            }
            ClickMode::Swap => {
                if slot_num < 0 || (slot_num as usize) >= total {
                    return drops;
                }
                let s = slot_num as usize;
                let cont_n = self.menu.container_slot_count();
                let hot_base = cont_n + 27;
                let target_slot = if button_num == 40 && self.menu == MenuKind::Player {
                    Some(45usize)
                } else if (0..9).contains(&button_num) {
                    Some(hot_base + (button_num as usize))
                } else {
                    None
                };
                if let Some(t) = target_slot
                    && t < total
                    && !self.is_output_slot(s)
                {
                    let a = self.get_slot(s);
                    let b = self.get_slot(t);
                    let single_ok = (!self.is_single_item_slot(s) || b.count <= 1)
                        && (!self.is_single_item_slot(t) || a.count <= 1);
                    if single_ok && self.can_place_in_slot(s, b) && self.can_place_in_slot(t, a) {
                        self.set_slot(s, b);
                        self.set_slot(t, a);
                    }
                }
            }
            ClickMode::Throw => {
                if slot_num < 0 || (slot_num as usize) >= total {
                    return drops;
                }
                let s = slot_num as usize;
                if self.is_craft_output(s) {
                    let out = self.get_slot(s);
                    if !out.is_empty() {
                        drops.push(out);
                        self.consume_one_craft_input();
                    }
                    return drops;
                }
                let cur = self.get_slot(s);
                if !cur.is_empty() {
                    if button_num == 1 {
                        drops.push(cur);
                        self.set_slot(s, ItemStack::EMPTY);
                    } else {
                        drops.push(cur.with_count(1));
                        let rem = cur.count.saturating_sub(1);
                        self.set_slot(
                            s,
                            if rem == 0 {
                                ItemStack::EMPTY
                            } else {
                                cur.with_count(rem)
                            },
                        );
                    }
                }
            }
            ClickMode::PickupAll => {
                if !self.carried.is_empty() && self.carried.max_stack_size() > 1 {
                    let max_s = self.carried.max_stack_size();
                    for idx in 0..total {
                        if self.carried.count >= max_s {
                            break;
                        }
                        if self.is_output_slot(idx) {
                            continue;
                        }
                        let cur = self.get_slot(idx);
                        if can_stack_together(cur, *self.carried) {
                            let take = max_s.saturating_sub(self.carried.count).min(cur.count);
                            self.carried.count = self.carried.count.saturating_add(take);
                            let left = cur.count.saturating_sub(take);
                            self.set_slot(
                                idx,
                                if left == 0 {
                                    ItemStack::EMPTY
                                } else {
                                    cur.with_count(left)
                                },
                            );
                        }
                    }
                }
            }
            ClickMode::Clone => {}
        }

        drops
    }
}
