//! Player inventories, item stacks, and survival crafting recipes for Solara-Server.

pub mod brewing;
pub mod bundle;
pub mod container;
pub mod creative;
pub mod datapack;
pub mod enchantments;
pub mod item_stack;
pub mod player_inventory;
pub mod recipes;
pub mod smithing;

pub use brewing::{brew_transform, is_brewing_fuel, is_brewing_reagent, is_potion_bottle};
pub use bundle::{BUNDLE_MAX_WEIGHT, BundleContents, bundle_item_weight};
pub use container::{ClickMode, MenuKind, WindowSlotView, match_crafting_grid};
pub use creative::{
    CreativeTab, creative_tab_items, resolve_pick_block_item, validate_creative_slot_write,
};
pub use datapack::{RuntimeDataPack, RuntimeRecipe, RuntimeRecipeKind, SmeltStationKind};
pub use enchantments::{
    AnvilResult, EnchantingOffers, GrindstoneResult, compute_anvil_output, compute_enchant_offers,
    compute_grindstone_output, count_bookshelves, ench_id, enchantment_applies_to_item,
    enchantment_from_name, enchantment_max_level, enchantment_name, enchantments_compatible,
    roll_enchantments_for_slot,
};
pub use item_stack::{ItemStack, ToolCategory, ToolTier};
pub use player_inventory::PlayerInventory;
pub use smithing::{compute_smithing_output, netherite_upgrade_target};

#[cfg(test)]
mod tests {
    use super::*;
    use solara_data::generated_items::id as item_id;

    #[test]
    fn tool_durability_depletes_and_breaks_at_max_damage() {
        let mut pick = ItemStack::new(item_id::WOODEN_PICKAXE, 1);
        assert_eq!(pick.max_durability(), Some(59));
        assert_eq!(
            pick.tool_category_and_tier(),
            (ToolCategory::Pickaxe, ToolTier::WoodOrGold)
        );
        assert_eq!(pick.apply_durability_loss(58), Some(false));
        assert_eq!(pick.damage, 58);
        assert!(!pick.is_empty());
        assert_eq!(pick.apply_durability_loss(1), Some(true));
        assert!(pick.is_empty());
    }

    #[test]
    fn inventory_merges_partial_stacks_and_crafts_tools() {
        let mut inv = PlayerInventory::new_empty();
        assert_eq!(
            inv.insert(ItemStack::new(item_id::OAK_LOG, 40)),
            ItemStack::EMPTY
        );
        assert_eq!(
            inv.insert(ItemStack::new(item_id::OAK_LOG, 40)),
            ItemStack::EMPTY
        );
        assert_eq!(inv.main[0], ItemStack::new(item_id::OAK_LOG, 64));
        assert_eq!(inv.main[1], ItemStack::new(item_id::OAK_LOG, 16));

        // Craft oak_planks -> stick -> wooden_sword!
        assert_eq!(
            inv.craft_recipe("oak_planks").expect("planks"),
            ItemStack::new(item_id::OAK_PLANKS, 4)
        );
        assert_eq!(
            inv.craft_recipe("oak_planks").expect("planks 2"),
            ItemStack::new(item_id::OAK_PLANKS, 4)
        );
        assert_eq!(
            inv.craft_recipe("stick").expect("sticks"),
            ItemStack::new(item_id::STICK, 4)
        );
        let crafted_sword = inv.craft_recipe("wooden_sword").expect("wooden sword");
        assert_eq!(crafted_sword, ItemStack::new(item_id::WOODEN_SWORD, 1));
        assert_eq!(crafted_sword.max_stack_size(), 1);
    }

    #[test]
    fn container_click_crafting_chest_transfer_and_drag_split() {
        let mut inv = PlayerInventory::new_empty();
        inv.main[9] = ItemStack::new(item_id::OAK_PLANKS, 8);
        let mut chest_slots = [ItemStack::EMPTY; 27];
        let mut craft_grid = [ItemStack::EMPTY; 9];
        let mut carried = ItemStack::EMPTY;
        let mut drag_slots = Vec::new();
        let mut drag_button = 0u8;

        // 1. 2x2 Player Inventory Crafting Table (oak_planks in 1..=4 -> crafting_table)
        {
            let mut view = WindowSlotView {
                menu: MenuKind::Player,
                player_inv: &mut inv,
                container_slots: &mut [],
                craft_grid: &mut craft_grid,
                carried: &mut carried,
                drag_slots: &mut drag_slots,
                drag_button: &mut drag_button,
            };
            // Right-click drag split 4 planks across 2x2 grid slots 1..=4
            view.apply_click(9, 0, ClickMode::Pickup); // pick up 8 planks
            view.apply_click(-999, 4, ClickMode::QuickCraft); // start right-drag (button 1 << 2)
            for s in 1..=4 {
                view.apply_click(s, 5, ClickMode::QuickCraft);
            }
            view.apply_click(-999, 6, ClickMode::QuickCraft); // finish right-drag -> 1 plank each, 4 left on cursor
            assert_eq!(view.carried.count, 4);
            assert_eq!(view.get_slot(0), ItemStack::new(item_id::CRAFTING_TABLE, 1));
            view.apply_click(0, 0, ClickMode::QuickMove); // shift-click crafted table into inventory
            assert_eq!(view.get_slot(0), ItemStack::EMPTY);
        }
        assert!(inv.count_item(item_id::CRAFTING_TABLE) == 1);

        // 2. Chest QuickMove deposit & withdraw
        let mut view = WindowSlotView {
            menu: MenuKind::Chest,
            player_inv: &mut inv,
            container_slots: &mut chest_slots,
            craft_grid: &mut craft_grid,
            carried: &mut carried,
            drag_slots: &mut drag_slots,
            drag_button: &mut drag_button,
        };
        let table_slot = (27..63)
            .find(|&s| view.get_slot(s).item_id == item_id::CRAFTING_TABLE)
            .expect("table in player inv");
        view.apply_click(table_slot as i16, 0, ClickMode::QuickMove);
        assert_eq!(view.get_slot(0), ItemStack::new(item_id::CRAFTING_TABLE, 1));
    }

    #[test]
    fn runtime_datapack_loads_recipes_tags_and_block_loot_tables() {
        let dir =
            std::env::temp_dir().join(format!("solara-server-dp-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data/minecraft/tags/item")).expect("mkdir tags");
        std::fs::create_dir_all(dir.join("data/minecraft/recipe")).expect("mkdir recipes");
        std::fs::create_dir_all(dir.join("data/minecraft/loot_table/blocks")).expect("mkdir loot");

        std::fs::write(
            dir.join("data/minecraft/tags/item/planks.json"),
            r#"{"values": ["minecraft:oak_planks", "minecraft:birch_planks"]}"#,
        )
        .expect("write tag");
        std::fs::write(
            dir.join("data/minecraft/recipe/birch_chest.json"),
            r####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["###","# #","###"],"key":{"#":"#minecraft:planks"},"result":{"id":"minecraft:chest","count":1}}"####,
        )
        .expect("write shaped");
        std::fs::write(
            dir.join("data/minecraft/recipe/smelt_copper.json"),
            r#"{"type":"minecraft:smelting","category":"misc","ingredient":"minecraft:raw_copper","result":{"id":"minecraft:copper_ingot"},"experience":0.7,"cookingtime":200}"#,
        )
        .expect("write smelt");
        std::fs::write(
            dir.join("data/minecraft/loot_table/blocks/stone.json"),
            r#"{"type":"minecraft:block","pools":[{"rolls":1,"entries":[{"type":"minecraft:alternatives","children":[{"type":"minecraft:item","name":"minecraft:stone","conditions":[{"condition":"minecraft:match_tool","predicate":{"predicates":{"minecraft:enchantments":[{"enchantments":"minecraft:silk_touch"}]}}}]},{"type":"minecraft:item","name":"minecraft:cobblestone"}]}]}]}"#,
        )
        .expect("write loot");

        let dp = RuntimeDataPack::load_from_path(&dir).expect("load datapack");
        assert!(dp.from_external_data);
        assert_eq!(dp.recipes.len(), 2);

        // 3x3 ring of birch_planks (resolved via #minecraft:planks tag) crafts a chest!
        let mut grid = [ItemStack::EMPTY; 9];
        for (i, slot) in grid.iter_mut().enumerate() {
            if i != 4 {
                *slot = ItemStack::new(item_id::BIRCH_PLANKS, 1);
            }
        }
        assert_eq!(
            dp.match_crafting_grid(&grid, 3, 3),
            Some(ItemStack::new(item_id::CHEST, 1))
        );

        let smelted = dp
            .match_smelting(SmeltStationKind::Furnace, item_id::RAW_COPPER)
            .expect("copper smelting");
        assert_eq!(smelted.0, ItemStack::new(item_id::COPPER_INGOT, 1));
        assert_eq!(smelted.1, 200);

        let no_silk = dp
            .evaluate_block_drops("minecraft:stone", None, false, 0, 42)
            .expect("stone loot");
        assert_eq!(no_silk, vec![ItemStack::new(item_id::COBBLESTONE, 1)]);
        let with_silk = dp
            .evaluate_block_drops("minecraft:stone", None, true, 0, 42)
            .expect("stone silk");
        assert_eq!(with_silk, vec![ItemStack::new(item_id::STONE, 1)]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enchanting_anvil_grindstone_and_mending_work_end_to_end() {
        // 1. Enchanting Table offers scale with bookshelves (0 vs 15) and roll valid tool enchantments
        let pick = ItemStack::new(item_id::DIAMOND_PICKAXE, 1);
        let offers_0 = compute_enchant_offers(12345, 0, pick);
        let offers_15 = compute_enchant_offers(12345, 15, pick);
        assert!(offers_0.costs[0] >= 1);
        assert!(offers_15.costs[2] >= 30);
        assert!(offers_15.clue_enchants[2] >= 0);

        let rolled = roll_enchantments_for_slot(12345, 2, i32::from(offers_15.costs[2]), pick);
        assert!(!rolled.is_empty());

        // 2. Anvil combines Enchanted Book + damaged pickaxe + custom rename
        let mut damaged_pick = ItemStack::with_damage(item_id::DIAMOND_PICKAXE, 1, 200);
        damaged_pick.add_enchantment(ench_id::EFFICIENCY, 2);
        let mut book = ItemStack::new(item_id::ENCHANTED_BOOK, 1);
        book.add_enchantment(ench_id::EFFICIENCY, 2);
        book.add_enchantment(ench_id::MENDING, 1);

        let anvil = compute_anvil_output(damaged_pick, book, "Solara Drill", false).expect("anvil");
        assert_eq!(anvil.output.enchantment_level(ench_id::EFFICIENCY), 3);
        assert_eq!(anvil.output.enchantment_level(ench_id::MENDING), 1);
        assert_eq!(anvil.output.custom_name_str(), Some("Solara Drill"));
        assert_eq!(anvil.output.repair_cost, 1);
        assert!(anvil.xp_cost > 0);

        // 3. Mending repairs damaged pickaxe from XP points (2 durability per 1 XP)
        let mut mend_pick = anvil.output;
        let (repaired, rem_xp) = mend_pick.apply_mending_xp(10);
        assert_eq!(repaired, 20);
        assert_eq!(rem_xp, 0);
        assert_eq!(mend_pick.damage, 180);

        // 4. Grindstone strips enchantments, resets repair_cost, and refunds XP
        let grind = compute_grindstone_output(mend_pick, ItemStack::EMPTY).expect("grind");
        assert!(!grind.output.has_enchantments());
        assert_eq!(grind.output.repair_cost, 0);
        assert!(grind.xp_refund > 0);

        // 5. Bookshelf ring count ignores blocked inner gap (16 perimeter - 3 occluded = 13)
        let shelves =
            count_bookshelves((0, 64, 0), |shelf, gap| shelf.1 == 64 && gap != (1, 64, 0));
        assert_eq!(shelves, 13);
        let max_shelves = count_bookshelves((0, 64, 0), |shelf, _| shelf.1 == 64);
        assert_eq!(max_shelves, 15);
    }

    #[test]
    fn brewing_recipes_and_tipped_arrow_imbue_work() {
        let water = ItemStack::with_potion(item_id::POTION, 1, 0);
        let awkward = brew_transform(water, item_id::NETHER_WART).expect("water->awkward");
        assert_eq!(awkward.potion_id_opt(), Some(3));
        let swift = brew_transform(awkward, item_id::SUGAR).expect("awkward->swiftness");
        assert_eq!(swift.potion_id_opt(), Some(13));
        let splash = brew_transform(swift, item_id::GUNPOWDER).expect("swiftness->splash");
        assert_eq!(splash.item_id, item_id::SPLASH_POTION);
        assert_eq!(splash.potion_id_opt(), Some(13));
        let linger = brew_transform(splash, item_id::DRAGON_BREATH).expect("splash->lingering");
        assert_eq!(linger.item_id, item_id::LINGERING_POTION);
        assert_eq!(linger.potion_id_opt(), Some(13));

        let mut grid = [ItemStack::new(item_id::ARROW, 1); 9];
        grid[4] = linger;
        let tipped = match_crafting_grid(3, &grid).expect("8 arrow + lingering -> tipped_arrow");
        assert_eq!(tipped.item_id, item_id::TIPPED_ARROW);
        assert_eq!(tipped.count, 8);
        assert_eq!(tipped.potion_id_opt(), Some(13));
    }

    #[test]
    fn phase34_bundle_weights_and_utility_menus_work() {
        let mut bundle = BundleContents::new();
        assert_eq!(
            bundle.try_insert(ItemStack::new(item_id::EMERALD, 32)),
            ItemStack::EMPTY
        );
        assert_eq!(bundle.used_weight(), 32);
        // 16-stackable pearls weigh 4 each -> 8 fit in remaining 32 weight
        let left = bundle.try_insert(ItemStack::new(item_id::ENDER_PEARL, 10));
        assert_eq!(left, ItemStack::new(item_id::ENDER_PEARL, 2));
        assert_eq!(bundle.free_weight(), 0);
        assert_eq!(
            bundle.pop_last(),
            Some(ItemStack::new(item_id::ENDER_PEARL, 8))
        );

        assert_eq!(MenuKind::Lectern.menu_protocol_id(), Some(18));
        assert_eq!(MenuKind::Loom.menu_protocol_id(), Some(19));
        assert_eq!(MenuKind::Cartography.menu_protocol_id(), Some(24));
        assert_eq!(MenuKind::Stonecutter.menu_protocol_id(), Some(25));
    }

    #[test]
    fn phase35_creative_tabs_slot_validation_and_pick_block_work() {
        let redstone = creative_tab_items(CreativeTab::Redstone, "piston");
        assert!(!redstone.is_empty());
        let all_items = creative_tab_items(CreativeTab::Search, "");
        assert!(all_items.len() > 1000);

        let diamond = ItemStack::new(item_id::DIAMOND, 64);
        assert!(validate_creative_slot_write(36, diamond, true));
        assert!(!validate_creative_slot_write(36, diamond, false));
        assert!(!validate_creative_slot_write(99, diamond, true));
        assert!(!validate_creative_slot_write(
            36,
            ItemStack::new(item_id::DIAMOND, 99),
            true
        ));

        assert_eq!(
            resolve_pick_block_item("minecraft:redstone_wire"),
            Some(item_id::REDSTONE)
        );
        assert_eq!(
            resolve_pick_block_item("minecraft:wheat"),
            Some(item_id::WHEAT_SEEDS)
        );
    }

    #[test]
    fn all_43_mc_26_3_enchantments_roundtrip_name_and_max_level() {
        for eid in 0..=42u8 {
            let name = enchantment_name(eid);
            assert_ne!(name, "unknown", "missing name for enchantment id {eid}");
            assert_eq!(
                enchantment_from_name(name),
                Some(eid),
                "roundtrip failed for {name}"
            );
            assert_eq!(
                enchantment_from_name(&format!("minecraft:{name}")),
                Some(eid)
            );
            assert!(enchantment_max_level(eid) >= 1);
        }
        assert_eq!(enchantment_max_level(ench_id::DENSITY), 5);
        assert_eq!(enchantment_max_level(ench_id::BREACH), 4);
        assert_eq!(enchantment_max_level(ench_id::LUNGE), 3);
        assert_eq!(enchantment_max_level(ench_id::WIND_BURST), 3);
        assert_eq!(enchantment_max_level(ench_id::IMPALING), 5);
        assert_eq!(enchantment_max_level(ench_id::LOYALTY), 3);
        assert_eq!(enchantment_max_level(ench_id::CHANNELING), 1);

        // MC 26.3 exclusive_set incompatibilities
        assert!(!enchantments_compatible(ench_id::DENSITY, ench_id::BREACH));
        assert!(!enchantments_compatible(
            ench_id::SHARPNESS,
            ench_id::IMPALING
        ));
        assert!(!enchantments_compatible(
            ench_id::SHARPNESS,
            ench_id::DENSITY
        ));
        assert!(!enchantments_compatible(
            ench_id::FROST_WALKER,
            ench_id::DEPTH_STRIDER
        ));
        assert!(!enchantments_compatible(
            ench_id::INFINITY,
            ench_id::MENDING
        ));
        assert!(!enchantments_compatible(
            ench_id::MULTISHOT,
            ench_id::PIERCING
        ));
        assert!(!enchantments_compatible(ench_id::RIPTIDE, ench_id::LOYALTY));
        assert!(!enchantments_compatible(
            ench_id::RIPTIDE,
            ench_id::CHANNELING
        ));
        assert!(enchantments_compatible(
            ench_id::LOYALTY,
            ench_id::CHANNELING
        ));
    }

    #[test]
    fn hardening_and_vanilla_parity_regressions() {
        // 1. ItemStack empty guard, max_stack_size parity, and full armor tier defense.
        let empty_stale = ItemStack {
            item_id: item_id::DIAMOND,
            count: 0,
            ..ItemStack::EMPTY
        };
        assert!(!ItemStack::new(item_id::DIAMOND, 1).can_stack_with(&empty_stale));
        assert_eq!(ItemStack::new(item_id::BUNDLE, 1).max_stack_size(), 1);
        assert_eq!(ItemStack::new(item_id::SHULKER_BOX, 1).max_stack_size(), 1);
        assert_eq!(
            ItemStack::new(item_id::WRITTEN_BOOK, 1).max_stack_size(),
            16
        );
        assert_eq!(
            ItemStack::new(item_id::ZOMBIE_SPAWN_EGG, 1).max_stack_size(),
            64
        );
        assert_eq!(
            ItemStack::new(item_id::NETHERITE_CHESTPLATE, 1).armor_slot_and_defense(),
            Some((2, 8))
        );
        assert_eq!(
            ItemStack::new(item_id::GOLDEN_HELMET, 1).armor_slot_and_defense(),
            Some((3, 2))
        );
        assert_eq!(
            ItemStack::new(item_id::CHAINMAIL_LEGGINGS, 1).armor_slot_and_defense(),
            Some((1, 4))
        );
        assert_eq!(
            ItemStack::new(item_id::TURTLE_HELMET, 1).armor_slot_and_defense(),
            Some((3, 2))
        );

        // 2. Brewing parity: Water + Redstone -> Mundane, Long Poison + FSE -> Harming.
        let water = ItemStack::with_potion(item_id::POTION, 1, 0);
        assert_eq!(
            brew_transform(water, item_id::REDSTONE).and_then(|s| s.potion_id_opt()),
            Some(1)
        );
        let long_poison = ItemStack::with_potion(item_id::POTION, 1, 29);
        assert_eq!(
            brew_transform(long_poison, item_id::FERMENTED_SPIDER_EYE)
                .and_then(|s| s.potion_id_opt()),
            Some(26)
        );

        // 3. Bundle blocks nesting & preserves metadata when inserting.
        let mut bundle = BundleContents::new();
        let nested_b = ItemStack::new(item_id::BUNDLE, 1);
        let nested_s = ItemStack::new(item_id::SHULKER_BOX, 1);
        assert_eq!(bundle.try_insert(nested_b), nested_b);
        assert_eq!(bundle.try_insert(nested_s), nested_s);
        let mut named_em = ItemStack::new(item_id::EMERALD, 4);
        named_em.set_custom_name("Shiny");
        assert_eq!(bundle.try_insert(named_em), ItemStack::EMPTY);
        assert_eq!(
            bundle.try_insert(ItemStack::new(item_id::EMERALD, 4)),
            ItemStack::EMPTY
        );
        assert_eq!(bundle.entries().len(), 2);
        assert_eq!(bundle.entries()[0].custom_name_str(), Some("Shiny"));

        // 4. Container click parity: mirrored recipe, atomic craft QuickMove, single-item slots,
        //    armor Swap unequip, ShulkerBox nesting guard, Enchantment lapis QuickMove, Lectern bounds.
        let mut mirrored_hoe = [ItemStack::EMPTY; 9];
        mirrored_hoe[0] = ItemStack::new(item_id::IRON_INGOT, 1);
        mirrored_hoe[1] = ItemStack::new(item_id::IRON_INGOT, 1);
        mirrored_hoe[3] = ItemStack::new(item_id::STICK, 1);
        mirrored_hoe[6] = ItemStack::new(item_id::STICK, 1);
        assert_eq!(
            match_crafting_grid(3, &mirrored_hoe),
            Some(ItemStack::new(item_id::IRON_HOE, 1))
        );

        let mut full_inv = PlayerInventory::new_empty();
        for s in &mut full_inv.main {
            *s = ItemStack::new(item_id::STONE, 64);
        }
        full_inv.main[0] = ItemStack::new(item_id::STICK, 62); // only room for 2 more sticks, not 4!
        let mut craft_grid = [ItemStack::EMPTY; 9];
        craft_grid[0] = ItemStack::new(item_id::OAK_PLANKS, 1);
        craft_grid[2] = ItemStack::new(item_id::OAK_PLANKS, 1);
        let mut carried = ItemStack::EMPTY;
        let mut drag_slots = Vec::new();
        let mut drag_button = 0u8;
        {
            let mut view = WindowSlotView {
                menu: MenuKind::Player,
                player_inv: &mut full_inv,
                container_slots: &mut [],
                craft_grid: &mut craft_grid,
                carried: &mut carried,
                drag_slots: &mut drag_slots,
                drag_button: &mut drag_button,
            };
            view.apply_click(0, 0, ClickMode::QuickMove);
            assert_eq!(view.craft_grid[0].count, 1); // not destroyed on partial fit
            assert_eq!(view.player_inv.main[0].count, 62);
        }

        // Armor Swap unequip to empty hotbar slot
        let mut swap_inv = PlayerInventory::new_empty();
        swap_inv.armor[3] = ItemStack::new(item_id::NETHERITE_HELMET, 1);
        {
            let mut view = WindowSlotView {
                menu: MenuKind::Player,
                player_inv: &mut swap_inv,
                container_slots: &mut [],
                craft_grid: &mut craft_grid,
                carried: &mut carried,
                drag_slots: &mut drag_slots,
                drag_button: &mut drag_button,
            };
            view.apply_click(5, 0, ClickMode::Swap);
        }
        assert!(swap_inv.armor[3].is_empty());
        assert_eq!(
            swap_inv.main[0],
            ItemStack::new(item_id::NETHERITE_HELMET, 1)
        );

        // Beacon slot 0 clamps placed stack to 1
        let mut beacon_slots = [ItemStack::EMPTY; 1];
        carried = ItemStack::new(item_id::EMERALD, 10);
        {
            let mut view = WindowSlotView {
                menu: MenuKind::Beacon,
                player_inv: &mut swap_inv,
                container_slots: &mut beacon_slots,
                craft_grid: &mut craft_grid,
                carried: &mut carried,
                drag_slots: &mut drag_slots,
                drag_button: &mut drag_button,
            };
            view.apply_click(0, 0, ClickMode::Pickup);
        }
        assert_eq!(beacon_slots[0], ItemStack::new(item_id::EMERALD, 1));
        assert_eq!(carried, ItemStack::new(item_id::EMERALD, 9));
        carried = ItemStack::EMPTY;

        // Enchantment QuickMove routes lapis to slot 1
        let mut ench_slots = [ItemStack::EMPTY; 2];
        let mut ench_inv = PlayerInventory::new_empty();
        ench_inv.main[9] = ItemStack::new(item_id::LAPIS_LAZULI, 12);
        {
            let mut view = WindowSlotView {
                menu: MenuKind::Enchantment,
                player_inv: &mut ench_inv,
                container_slots: &mut ench_slots,
                craft_grid: &mut craft_grid,
                carried: &mut carried,
                drag_slots: &mut drag_slots,
                drag_button: &mut drag_button,
            };
            view.apply_click(2, 0, ClickMode::QuickMove);
        }
        assert!(ench_slots[0].is_empty());
        assert_eq!(ench_slots[1], ItemStack::new(item_id::LAPIS_LAZULI, 12));

        // Lectern QuickMove does not spill into main[9]
        let mut lectern_slots = [ItemStack::new(item_id::WRITTEN_BOOK, 1)];
        let mut lec_inv = PlayerInventory::new_empty();
        lec_inv.main[9] = ItemStack::new(item_id::BOOK, 1);
        {
            let mut view = WindowSlotView {
                menu: MenuKind::Lectern,
                player_inv: &mut lec_inv,
                container_slots: &mut lectern_slots,
                craft_grid: &mut craft_grid,
                carried: &mut carried,
                drag_slots: &mut drag_slots,
                drag_button: &mut drag_button,
            };
            view.apply_click(1, 0, ClickMode::QuickMove);
        }
        assert_eq!(lectern_slots[0], ItemStack::new(item_id::WRITTEN_BOOK, 1));
        assert_eq!(lec_inv.main[9], ItemStack::new(item_id::BOOK, 1));

        // Shulker box blocks placing shulker boxes inside
        let mut shulker_slots = [ItemStack::EMPTY; 27];
        carried = ItemStack::new(item_id::RED_SHULKER_BOX, 1);
        {
            let mut view = WindowSlotView {
                menu: MenuKind::ShulkerBox,
                player_inv: &mut lec_inv,
                container_slots: &mut shulker_slots,
                craft_grid: &mut craft_grid,
                carried: &mut carried,
                drag_slots: &mut drag_slots,
                drag_button: &mut drag_button,
            };
            view.apply_click(0, 0, ClickMode::Pickup);
        }
        assert!(shulker_slots[0].is_empty());
        assert_eq!(carried, ItemStack::new(item_id::RED_SHULKER_BOX, 1));

        // 5. PlayerInventory::craft_recipe rolls back atomically when inventory is full.
        let mut rb_inv = PlayerInventory::new_empty();
        for s in &mut rb_inv.main {
            *s = ItemStack::new(item_id::STONE, 64);
        }
        rb_inv.main[0] = ItemStack::new(item_id::OAK_LOG, 2);
        assert!(rb_inv.craft_recipe("oak_planks").is_err());
        assert_eq!(rb_inv.main[0], ItemStack::new(item_id::OAK_LOG, 2));

        // 6. Enchanting, Anvil, Grindstone, Smithing, and Creative guards.
        assert!(compute_enchant_offers(7, 15, ItemStack::new(item_id::TRIDENT, 1)).costs[2] > 0);
        assert!(compute_enchant_offers(7, 15, ItemStack::new(item_id::MACE, 1)).costs[2] > 0);
        assert!(
            compute_enchant_offers(7, 15, ItemStack::new(item_id::NETHERITE_CHESTPLATE, 1)).costs
                [2]
                > 0
        );
        let mut e_book = ItemStack::new(item_id::ENCHANTED_BOOK, 1);
        e_book.add_enchantment(ench_id::SHARPNESS, 3);
        assert!(
            compute_anvil_output(ItemStack::new(item_id::BOOK, 1), e_book, "", false).is_none()
        );
        assert!(
            compute_anvil_output(ItemStack::new(item_id::IRON_SWORD, 2), e_book, "", false)
                .is_none()
        );
        assert!(
            compute_grindstone_output(
                ItemStack::new(item_id::IRON_SWORD, 1),
                ItemStack::new(item_id::IRON_SWORD, 1),
            )
            .is_none()
        );
        let mut cursed_book = ItemStack::new(item_id::ENCHANTED_BOOK, 1);
        cursed_book.add_enchantment(ench_id::SHARPNESS, 2);
        cursed_book.add_enchantment(ench_id::VANISHING_CURSE, 1);
        let g = compute_grindstone_output(cursed_book, ItemStack::EMPTY).expect("cursed grind");
        assert_eq!(g.output.item_id, item_id::ENCHANTED_BOOK);
        assert_eq!(g.output.enchantment_level(ench_id::VANISHING_CURSE), 1);
        assert_eq!(g.output.enchantment_level(ench_id::SHARPNESS), 0);

        assert_eq!(
            netherite_upgrade_target(item_id::DIAMOND_SPEAR),
            Some(item_id::NETHERITE_SPEAR)
        );
        assert!(
            compute_smithing_output(
                ItemStack::new(item_id::NETHERITE_UPGRADE_SMITHING_TEMPLATE, 1),
                ItemStack::new(item_id::DIAMOND_SPEAR, 2),
                ItemStack::new(item_id::NETHERITE_INGOT, 1),
            )
            .is_none()
        );

        let mut bad_name = ItemStack::new(item_id::STONE, 1);
        bad_name.name_len = 200;
        assert!(!validate_creative_slot_write(36, bad_name, true));
    }
}
