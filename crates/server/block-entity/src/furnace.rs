use server_inventory::ItemStack;
use solara_data::generated_items::id as item_id;

/// Tick-driven `minecraft:furnace` block entity smelting ores, sand, cobble, and raw meats.
#[derive(Debug, Clone, Default)]
pub struct FurnaceBlockEntity {
    pub input: ItemStack,
    pub fuel: ItemStack,
    pub output: ItemStack,
    pub burn_ticks_left: u16,
    pub burn_max_ticks: u16,
    pub cook_progress_ticks: u16,
}

pub const COOK_DURATION_TICKS: u16 = 60; // Fast 3s responsive Survival smelting

/// Resolves the smelted output item ID for a valid raw input item ID.
pub const fn smelt_output_for(input_item_id: u32) -> Option<u32> {
    match input_item_id {
        item_id::RAW_IRON | item_id::IRON_ORE | item_id::DEEPSLATE_IRON_ORE => {
            Some(item_id::IRON_INGOT)
        }
        item_id::RAW_GOLD
        | item_id::GOLD_ORE
        | item_id::DEEPSLATE_GOLD_ORE
        | item_id::NETHER_GOLD_ORE => Some(item_id::GOLD_INGOT),
        item_id::RAW_COPPER | item_id::COPPER_ORE | item_id::DEEPSLATE_COPPER_ORE => {
            Some(item_id::COPPER_INGOT)
        }
        item_id::COAL_ORE | item_id::DEEPSLATE_COAL_ORE => Some(item_id::COAL),
        item_id::DIAMOND_ORE | item_id::DEEPSLATE_DIAMOND_ORE => Some(item_id::DIAMOND),
        item_id::EMERALD_ORE | item_id::DEEPSLATE_EMERALD_ORE => Some(item_id::EMERALD),
        item_id::LAPIS_ORE | item_id::DEEPSLATE_LAPIS_ORE => Some(item_id::LAPIS_LAZULI),
        item_id::REDSTONE_ORE | item_id::DEEPSLATE_REDSTONE_ORE => Some(item_id::REDSTONE),
        item_id::NETHER_QUARTZ_ORE => Some(item_id::QUARTZ),
        item_id::ANCIENT_DEBRIS => Some(item_id::NETHERITE_SCRAP),
        item_id::SAND | item_id::RED_SAND => Some(item_id::GLASS),
        item_id::COBBLESTONE => Some(item_id::STONE),
        item_id::STONE => Some(item_id::SMOOTH_STONE),
        item_id::COBBLED_DEEPSLATE => Some(item_id::DEEPSLATE),
        item_id::SANDSTONE => Some(item_id::SMOOTH_SANDSTONE),
        item_id::RED_SANDSTONE => Some(item_id::SMOOTH_RED_SANDSTONE),
        item_id::QUARTZ_BLOCK => Some(item_id::SMOOTH_QUARTZ),
        item_id::BASALT => Some(item_id::SMOOTH_BASALT),
        item_id::STONE_BRICKS => Some(item_id::CRACKED_STONE_BRICKS),
        item_id::DEEPSLATE_BRICKS => Some(item_id::CRACKED_DEEPSLATE_BRICKS),
        item_id::DEEPSLATE_TILES => Some(item_id::CRACKED_DEEPSLATE_TILES),
        item_id::NETHER_BRICKS => Some(item_id::CRACKED_NETHER_BRICKS),
        item_id::CLAY_BALL => Some(item_id::BRICK),
        item_id::NETHERRACK => Some(item_id::NETHER_BRICK),
        item_id::CACTUS => Some(item_id::GREEN_DYE),
        item_id::SEA_PICKLE => Some(item_id::LIME_DYE),
        item_id::WET_SPONGE => Some(item_id::SPONGE),
        item_id::CHORUS_FRUIT => Some(item_id::POPPED_CHORUS_FRUIT),
        item_id::RESIN_CLUMP => Some(item_id::RESIN_BRICK),
        item_id::BEEF => Some(item_id::COOKED_BEEF),
        item_id::PORKCHOP => Some(item_id::COOKED_PORKCHOP),
        item_id::CHICKEN => Some(item_id::COOKED_CHICKEN),
        item_id::MUTTON => Some(item_id::COOKED_MUTTON),
        item_id::RABBIT => Some(item_id::COOKED_RABBIT),
        item_id::COD => Some(item_id::COOKED_COD),
        item_id::SALMON => Some(item_id::COOKED_SALMON),
        item_id::POTATO => Some(item_id::BAKED_POTATO),
        item_id::KELP => Some(item_id::DRIED_KELP),
        item_id::OAK_LOG
        | item_id::SPRUCE_LOG
        | item_id::BIRCH_LOG
        | item_id::JUNGLE_LOG
        | item_id::ACACIA_LOG
        | item_id::CHERRY_LOG
        | item_id::PALE_OAK_LOG
        | item_id::DARK_OAK_LOG
        | item_id::MANGROVE_LOG
        | item_id::POPLAR_LOG
        | item_id::STRIPPED_OAK_LOG
        | item_id::STRIPPED_SPRUCE_LOG
        | item_id::STRIPPED_BIRCH_LOG
        | item_id::STRIPPED_JUNGLE_LOG
        | item_id::STRIPPED_ACACIA_LOG
        | item_id::STRIPPED_CHERRY_LOG
        | item_id::STRIPPED_DARK_OAK_LOG
        | item_id::STRIPPED_PALE_OAK_LOG
        | item_id::STRIPPED_MANGROVE_LOG
        | item_id::STRIPPED_POPLAR_LOG => Some(item_id::CHARCOAL),
        _ => None,
    }
}

/// Fuel burn duration in ticks (`50 ms` per tick), scaled around `COOK_DURATION_TICKS = 60`.
pub const fn fuel_burn_ticks(fuel_item_id: u32) -> Option<u16> {
    match fuel_item_id {
        item_id::LAVA_BUCKET => Some(6000),
        item_id::COAL_BLOCK => Some(4800),
        item_id::DRIED_KELP_BLOCK => Some(1200),
        item_id::BLAZE_ROD => Some(720),
        item_id::COAL | item_id::CHARCOAL => Some(600),
        item_id::OAK_LOG
        | item_id::SPRUCE_LOG
        | item_id::BIRCH_LOG
        | item_id::JUNGLE_LOG
        | item_id::ACACIA_LOG
        | item_id::CHERRY_LOG
        | item_id::PALE_OAK_LOG
        | item_id::DARK_OAK_LOG
        | item_id::MANGROVE_LOG
        | item_id::POPLAR_LOG
        | item_id::STRIPPED_OAK_LOG
        | item_id::STRIPPED_SPRUCE_LOG
        | item_id::STRIPPED_BIRCH_LOG
        | item_id::STRIPPED_JUNGLE_LOG
        | item_id::STRIPPED_ACACIA_LOG
        | item_id::STRIPPED_CHERRY_LOG
        | item_id::STRIPPED_DARK_OAK_LOG
        | item_id::STRIPPED_PALE_OAK_LOG
        | item_id::STRIPPED_MANGROVE_LOG
        | item_id::STRIPPED_POPLAR_LOG => Some(150),
        item_id::OAK_PLANKS
        | item_id::SPRUCE_PLANKS
        | item_id::BIRCH_PLANKS
        | item_id::JUNGLE_PLANKS
        | item_id::ACACIA_PLANKS
        | item_id::CHERRY_PLANKS
        | item_id::DARK_OAK_PLANKS
        | item_id::PALE_OAK_PLANKS
        | item_id::MANGROVE_PLANKS
        | item_id::POPLAR_PLANKS
        | item_id::BAMBOO_PLANKS
        | item_id::CRAFTING_TABLE
        | item_id::CHEST
        | item_id::TRAPPED_CHEST
        | item_id::BARREL
        | item_id::BOOKSHELF
        | item_id::LECTERN
        | item_id::OAK_FENCE
        | item_id::OAK_FENCE_GATE
        | item_id::OAK_STAIRS
        | item_id::OAK_TRAPDOOR
        | item_id::OAK_DOOR
        | item_id::BOW
        | item_id::CROSSBOW
        | item_id::FISHING_ROD
        | item_id::WOODEN_PICKAXE
        | item_id::WOODEN_AXE
        | item_id::WOODEN_SHOVEL
        | item_id::WOODEN_HOE
        | item_id::WOODEN_SWORD
        | item_id::WOODEN_SPEAR
        | item_id::MANGROVE_ROOTS => Some(120),
        item_id::STICK | item_id::OAK_SLAB | item_id::BOWL | item_id::OAK_SIGN => Some(60),
        item_id::BAMBOO
        | item_id::SCAFFOLDING
        | item_id::DEAD_BUSH
        | item_id::SHORT_DRY_GRASS
        | item_id::TALL_DRY_GRASS
        | item_id::LEAF_LITTER => Some(30),
        _ => None,
    }
}

impl FurnaceBlockEntity {
    pub const fn new() -> Self {
        Self {
            input: ItemStack::EMPTY,
            fuel: ItemStack::EMPTY,
            output: ItemStack::EMPTY,
            burn_ticks_left: 0,
            burn_max_ticks: 0,
            cook_progress_ticks: 0,
        }
    }

    /// Steps the furnace by 1 server tick (`50 ms`). Returns `true` when an item finishes smelting.
    pub fn tick_smelt(&mut self) -> bool {
        self.tick_smelt_with_resolver(smelt_output_for)
    }

    /// Steps the furnace by 1 server tick using a custom runtime output resolver.
    pub fn tick_smelt_with_resolver<F>(&mut self, resolve_output: F) -> bool
    where
        F: FnOnce(u32) -> Option<u32>,
    {
        if self.burn_ticks_left > 0 {
            self.burn_ticks_left -= 1;
            if self.burn_ticks_left == 0 {
                self.burn_max_ticks = 0;
            }
        }

        let Some(target_out) = (!self.input.is_empty())
            .then(|| {
                resolve_output(self.input.item_id).or_else(|| smelt_output_for(self.input.item_id))
            })
            .flatten()
        else {
            self.cook_progress_ticks = 0;
            return false;
        };

        let out_proto = ItemStack::new(target_out, 1);
        let out_max = out_proto.max_stack_size();
        let can_fit_output = self.output.is_empty()
            || (self.output.can_stack_with(&out_proto) && self.output.count < out_max);
        if !can_fit_output {
            self.cook_progress_ticks = 0;
            return false;
        }

        if self.burn_ticks_left == 0
            && !self.fuel.is_empty()
            && let Some(burn) = fuel_burn_ticks(self.fuel.item_id)
        {
            let consumed_id = self.fuel.item_id;
            self.fuel.count = self.fuel.count.saturating_sub(1);
            if self.fuel.count == 0 {
                self.fuel = if consumed_id == item_id::LAVA_BUCKET {
                    ItemStack::new(item_id::BUCKET, 1)
                } else {
                    ItemStack::EMPTY
                };
            }
            self.burn_ticks_left = burn;
            self.burn_max_ticks = burn;
        }

        if self.burn_ticks_left == 0 {
            self.cook_progress_ticks = self.cook_progress_ticks.saturating_sub(1);
            return false;
        }

        self.cook_progress_ticks = self.cook_progress_ticks.saturating_add(1);
        if self.cook_progress_ticks >= COOK_DURATION_TICKS {
            self.cook_progress_ticks = 0;
            self.input.count = self.input.count.saturating_sub(1);
            if self.input.count == 0 {
                self.input = ItemStack::EMPTY;
            }
            if self.output.is_empty() {
                self.output = out_proto;
            } else {
                self.output.count = self.output.count.saturating_add(1).min(out_max);
            }
            return true;
        }
        false
    }

    /// Collects finished output if ready, or inserts fuel/smeltable input from `held`.
    /// Returns `(taken_from_held, collected_output)`.
    pub fn interact(&mut self, held: ItemStack) -> (u8, Option<ItemStack>) {
        if !self.output.is_empty() {
            let ready = self.output;
            self.output = ItemStack::EMPTY;
            return (0, Some(ready));
        }
        if held.is_empty() {
            return (0, None);
        }
        let max_s = held.max_stack_size();
        if smelt_output_for(held.item_id).is_some()
            && (self.input.is_empty()
                || (self.input.can_stack_with(&held) && self.input.count < max_s))
        {
            let space = if self.input.is_empty() {
                max_s
            } else {
                max_s.saturating_sub(self.input.count)
            };
            let move_cnt = space.min(held.count);
            if move_cnt == 0 {
                return (0, None);
            }
            if self.input.is_empty() {
                self.input = held.with_count(move_cnt);
            } else {
                self.input.count = self.input.count.saturating_add(move_cnt);
            }
            return (move_cnt, None);
        }
        if fuel_burn_ticks(held.item_id).is_some()
            && (self.fuel.is_empty()
                || (self.fuel.can_stack_with(&held) && self.fuel.count < max_s))
        {
            let space = if self.fuel.is_empty() {
                max_s
            } else {
                max_s.saturating_sub(self.fuel.count)
            };
            let move_cnt = space.min(held.count);
            if move_cnt == 0 {
                return (0, None);
            }
            if self.fuel.is_empty() {
                self.fuel = held.with_count(move_cnt);
            } else {
                self.fuel.count = self.fuel.count.saturating_add(move_cnt);
            }
            return (move_cnt, None);
        }
        (0, None)
    }

    pub fn drain_all(&mut self) -> Vec<ItemStack> {
        let mut out = Vec::new();
        for s in [&mut self.input, &mut self.fuel, &mut self.output] {
            if !s.is_empty() {
                out.push(*s);
                *s = ItemStack::EMPTY;
            }
        }
        out
    }
}
