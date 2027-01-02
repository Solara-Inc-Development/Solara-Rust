//! Persistent Chest storage and tick-driven Furnace smelting block entities for Solara-Server.

pub mod beacon;
pub mod brewing_stand;
pub mod chest;
pub mod creative;
pub mod furnace;
pub mod utility;

pub use beacon::{
    BEACON_PULSE_INTERVAL_TICKS, BeaconBlockEntity, beacon_duration_ticks, beacon_range_blocks,
    compute_beacon_pyramid_level,
};

pub use brewing_stand::{
    BREWING_FUEL_USES_PER_POWDER, BREWING_TOTAL_TIME_TICKS, BrewingStandBlockEntity,
};
pub use chest::{CHEST_SLOTS, ChestBlockEntity};
pub use creative::{
    CommandBlockEntity, CommandBlockMode, StructureBlockEntity, StructureBlockMode,
    StructureSnapshot,
};
pub use furnace::{COOK_DURATION_TICKS, FurnaceBlockEntity, fuel_burn_ticks, smelt_output_for};
pub use utility::{
    BannerBlockEntity, BannerLayer, CampfireBlockEntity, CandleState, ChiseledBookshelfBlockEntity,
    DecoratedPotBlockEntity, LecternBlockEntity, MapCanvas, SignBlockEntity,
    stonecutter_outputs_for,
};

#[cfg(test)]
mod tests {
    use super::*;
    use server_inventory::ItemStack;
    use solara_data::generated_items::id as item_id;

    #[test]
    fn chest_deposits_and_furnace_smelts_raw_iron_into_ingots() {
        let mut chest = ChestBlockEntity::new();
        assert_eq!(
            chest.deposit(ItemStack::new(item_id::DIAMOND, 12)),
            ItemStack::EMPTY
        );
        assert_eq!(
            chest.withdraw_first(),
            Some(ItemStack::new(item_id::DIAMOND, 12))
        );

        let mut furnace = FurnaceBlockEntity::new();
        assert_eq!(furnace.interact(ItemStack::new(item_id::RAW_IRON, 2)).0, 2);
        assert_eq!(furnace.interact(ItemStack::new(item_id::COAL, 1)).0, 1);
        let mut smelted = false;
        for _ in 0..COOK_DURATION_TICKS {
            smelted |= furnace.tick_smelt();
        }
        assert!(smelted);
        assert_eq!(
            furnace.interact(ItemStack::EMPTY).1,
            Some(ItemStack::new(item_id::IRON_INGOT, 1))
        );
    }

    #[test]
    fn brewing_stand_consumes_fuel_and_brews_awkward_potion() {
        let mut stand = BrewingStandBlockEntity::new();
        stand.items[0] = ItemStack::with_potion(item_id::POTION, 1, 0);
        stand.items[3] = ItemStack::new(item_id::NETHER_WART, 1);
        stand.items[4] = ItemStack::new(item_id::BLAZE_POWDER, 1);

        let mut finished = false;
        for _ in 0..(BREWING_TOTAL_TIME_TICKS + 2) {
            let (_chg, done) = stand.tick_brew();
            if done {
                finished = true;
                break;
            }
        }
        assert!(finished);
        assert_eq!(stand.items[0].potion_id_opt(), Some(3));
        assert!(stand.items[3].is_empty());
        assert_eq!(stand.fuel, BREWING_FUEL_USES_PER_POWDER - 1);
    }

    #[test]
    fn phase34_utility_blocks_signs_lecterns_banners_maps_campfires_pots_bookshelves() {
        let mut sign = SignBlockEntity::default();
        assert!(sign.set_line(true, 0, "Welcome to Solara"));
        assert!(sign.set_glowing(true, true));
        assert!(sign.wax());
        assert!(!sign.set_line(true, 0, "Locked"));

        let mut lectern = LecternBlockEntity::default();
        assert!(lectern.place_book(
            Some("Guide".into()),
            Some("Solara".into()),
            vec!["p1".into(), "p2".into(), "p3".into()]
        ));
        assert_eq!(lectern.comparator_power(), 1);
        lectern.set_page(2);
        assert_eq!(lectern.comparator_power(), 15);
        assert!(lectern.take_book().is_some());
        assert_eq!(lectern.comparator_power(), 0);

        let mut banner = BannerBlockEntity::default();
        for i in 0..BannerBlockEntity::MAX_LAYERS {
            assert!(banner.apply_loom_pattern("stripe_top", i as u8));
        }
        assert!(!banner.apply_loom_pattern("border", 1));

        assert!(!stonecutter_outputs_for(item_id::STONE).is_empty());
        assert!(!stonecutter_outputs_for(item_id::COPPER_BLOCK).is_empty());

        let mut map = MapCanvas::new(1, 0, 0);
        assert!(map.cartography_zoom());
        assert_eq!(map.scale, 1);
        assert!(map.cartography_lock());
        assert!(!map.cartography_zoom());

        let mut fire = CampfireBlockEntity::default();
        assert!(fire.try_insert(ItemStack::new(item_id::BEEF, 1)));
        let mut cooked = Vec::new();
        for _ in 0..CampfireBlockEntity::COOK_TIME_TICKS {
            cooked.extend(fire.tick_cook());
        }
        assert_eq!(cooked, vec![ItemStack::new(item_id::COOKED_BEEF, 1)]);

        let mut candle = CandleState::default();
        assert!(candle.add_candle());
        candle.lit = true;
        assert_eq!(candle.light_level(), 6);

        let mut pot = DecoratedPotBlockEntity::default();
        assert!(pot.insert_one(ItemStack::new(item_id::EMERALD, 1)));
        assert!(pot.comparator_power() >= 1);

        let mut shelf = ChiseledBookshelfBlockEntity::default();
        assert_eq!(
            shelf.interact_slot(3, Some(ItemStack::new(item_id::BOOK, 1))),
            None
        );
        assert_eq!(shelf.occupied_mask(), 1 << 3);
        assert_eq!(shelf.comparator_power(), 4);
        assert_eq!(
            shelf.interact_slot(3, None),
            Some(ItemStack::new(item_id::BOOK, 1))
        );
        assert_eq!(shelf.occupied_mask(), 0);
    }

    #[test]
    fn phase35_command_block_and_structure_block_entities_work() {
        let mut cb = CommandBlockEntity {
            mode: CommandBlockMode::Impulse,
            command: "/say hello".into(),
            conditional: true,
            always_active: false,
            powered: true,
            ..Default::default()
        };
        assert!(!cb.should_execute(false, false));
        assert!(cb.should_execute(false, true));
        assert!(!cb.should_execute(true, true));
        cb.mode = CommandBlockMode::Repeat;
        assert!(cb.should_execute(true, true));

        let mut sb = StructureBlockEntity {
            name: "solara:test_box".into(),
            offset: [1, 2, 3],
            ..Default::default()
        };
        sb.set_size(2, 2, 2);
        let snap = sb.save_region(|x, y, z| (x * 100 + y * 10 + z) as u32);
        assert_eq!(snap.blocks.len(), 8);
        let mut written = Vec::new();
        let count = sb.load_region(&snap, |x, y, z, s| written.push((x, y, z, s)));
        assert_eq!(count, 8);
        assert_eq!(written[0], (1, 2, 3, 123));
    }

    #[test]
    fn furnace_parity_lava_bucket_fuels_fallbacks_and_metadata_safety() {
        assert_eq!(fuel_burn_ticks(item_id::CHARCOAL), Some(600));
        assert_eq!(fuel_burn_ticks(item_id::BLAZE_ROD), Some(720));
        assert_eq!(fuel_burn_ticks(item_id::DRIED_KELP_BLOCK), Some(1200));
        assert_eq!(fuel_burn_ticks(item_id::LAVA_BUCKET), Some(6000));
        assert_eq!(fuel_burn_ticks(item_id::COAL_BLOCK), Some(4800));
        assert_eq!(fuel_burn_ticks(item_id::CRIMSON_PLANKS), None);
        assert_eq!(fuel_burn_ticks(item_id::WARPED_PLANKS), None);

        assert_eq!(
            smelt_output_for(item_id::RAW_COPPER),
            Some(item_id::COPPER_INGOT)
        );
        assert_eq!(
            smelt_output_for(item_id::ANCIENT_DEBRIS),
            Some(item_id::NETHERITE_SCRAP)
        );
        assert_eq!(smelt_output_for(item_id::OAK_LOG), Some(item_id::CHARCOAL));
        assert_eq!(smelt_output_for(item_id::WET_SPONGE), Some(item_id::SPONGE));

        // Lava bucket returns empty bucket when consumed and cannot stack past 1.
        let mut f = FurnaceBlockEntity::new();
        assert_eq!(f.interact(ItemStack::new(item_id::RAW_COPPER, 2)).0, 2);
        assert_eq!(f.interact(ItemStack::new(item_id::LAVA_BUCKET, 1)).0, 1);
        assert_eq!(f.interact(ItemStack::new(item_id::LAVA_BUCKET, 1)).0, 0);
        assert!(!f.tick_smelt());
        assert_eq!(f.fuel, ItemStack::new(item_id::BUCKET, 1));
        assert_eq!(f.burn_ticks_left, 6000);
        for _ in 1..COOK_DURATION_TICKS {
            let _ = f.tick_smelt();
        }
        assert_eq!(f.output, ItemStack::new(item_id::COPPER_INGOT, 1));

        // Overflow safety on corrupt cook_progress_ticks.
        f.cook_progress_ticks = u16::MAX;
        assert!(f.tick_smelt());
        assert_eq!(f.output, ItemStack::new(item_id::COPPER_INGOT, 2));

        // Do not stack or strip metadata in furnace input slot.
        let mut f2 = FurnaceBlockEntity::new();
        let mut named = ItemStack::new(item_id::BEEF, 2);
        named.set_custom_name("Prime");
        assert_eq!(f2.interact(named).0, 2);
        assert_eq!(f2.input.custom_name_str(), Some("Prime"));
        assert_eq!(f2.interact(ItemStack::new(item_id::BEEF, 1)).0, 0);
    }

    #[test]
    fn chest_preserves_metadata_and_refuses_mismatched_stack_merge() {
        let mut chest = ChestBlockEntity::new();
        let mut named_a = ItemStack::new(item_id::APPLE, 10);
        named_a.set_custom_name("Gold-ish");
        let plain = ItemStack::new(item_id::APPLE, 5);
        assert_eq!(chest.deposit(named_a), ItemStack::EMPTY);
        assert_eq!(chest.deposit(plain), ItemStack::EMPTY);
        assert_eq!(chest.slots[0].count, 10);
        assert_eq!(chest.slots[0].custom_name_str(), Some("Gold-ish"));
        assert_eq!(chest.slots[1], plain);
    }

    #[test]
    fn beacon_utility_and_creative_bounds_and_parity() {
        // Beacon range/duration inactive at 0, clamped at 4, safe at i32::MAX.
        assert_eq!(beacon_range_blocks(0), 0.0);
        assert_eq!(beacon_duration_ticks(0), 0);
        assert_eq!(beacon_range_blocks(99), 60.0);
        assert_eq!(beacon_duration_ticks(99), 340);
        assert_eq!(
            compute_beacon_pyramid_level((i32::MAX, i32::MIN, 0), |_, _, _| {
                "minecraft:diamond_block"
            }),
            0
        );
        let mut b = BeaconBlockEntity::new();
        b.levels = 2;
        b.primary_effect = Some(solara_data::generated_effects::id::SPEED);
        b.secondary_effect = Some(solara_data::generated_effects::id::REGENERATION);
        assert_eq!(b.tick_pulse(), None);
        b.pulse_ticks = BEACON_PULSE_INTERVAL_TICKS;
        let pulse = b.tick_pulse().expect("pulse");
        assert_eq!(pulse.1, None);
        assert_eq!(pulse.4, 0);

        // Lectern: 1-page book outputs 15; direct out-of-bounds page clamped.
        let mut lectern = LecternBlockEntity::default();
        assert!(lectern.place_book(None, None, vec!["only page".into()]));
        assert_eq!(lectern.comparator_power(), 15);
        lectern.current_page = 999;
        assert_eq!(lectern.comparator_power(), 15);

        // Campfire rejects non-cookable items.
        let mut fire = CampfireBlockEntity::default();
        assert!(!fire.try_insert(ItemStack::new(item_id::COBBLESTONE, 1)));
        assert!(fire.try_insert(ItemStack::new(item_id::KELP, 1)));

        // Candle light clamps at 12.
        let c = CandleState {
            count: 200,
            lit: true,
        };
        assert_eq!(c.light_level(), 12);

        // Decorated Pot respects max_stack_size (16 for ender pearl, 1 for sword) and metadata.
        let mut pot = DecoratedPotBlockEntity::default();
        for _ in 0..16 {
            assert!(pot.insert_one(ItemStack::new(item_id::ENDER_PEARL, 1)));
        }
        assert!(!pot.insert_one(ItemStack::new(item_id::ENDER_PEARL, 1)));
        assert_eq!(pot.comparator_power(), 15);

        let mut sword_pot = DecoratedPotBlockEntity::default();
        let mut named_sword = ItemStack::new(item_id::IRON_SWORD, 1);
        named_sword.set_custom_name("Urn Blade");
        assert!(sword_pot.insert_one(named_sword));
        assert!(!sword_pot.insert_one(named_sword));
        assert_eq!(sword_pot.item.custom_name_str(), Some("Urn Blade"));
        assert_eq!(sword_pot.comparator_power(), 15);

        // Chiseled Bookshelf rejects non-books, ignores no-op empty clicks, clamps comparator.
        let mut shelf = ChiseledBookshelfBlockEntity::default();
        let rock = ItemStack::new(item_id::STONE, 1);
        assert_eq!(shelf.interact_slot(2, Some(rock)), Some(rock));
        assert_eq!(shelf.last_interacted_slot, None);
        assert_eq!(shelf.comparator_power(), 0);
        assert_eq!(shelf.interact_slot(2, None), None);
        assert_eq!(shelf.last_interacted_slot, None);
        let mut e_book = ItemStack::new(item_id::ENCHANTED_BOOK, 1);
        e_book.set_custom_name("Tome");
        assert_eq!(shelf.interact_slot(1, Some(e_book)), None);
        assert_eq!(shelf.slots[1].custom_name_str(), Some("Tome"));
        shelf.last_interacted_slot = Some(99);
        assert_eq!(shelf.comparator_power(), 0);

        // Impulse + always_active fires only on rising edge; StructureBlock clamps & handles overflow.
        let cb = CommandBlockEntity {
            mode: CommandBlockMode::Impulse,
            command: "/say once".into(),
            always_active: true,
            ..Default::default()
        };
        assert!(cb.should_execute(false, true));
        assert!(!cb.should_execute(true, true));

        let sb = StructureBlockEntity {
            offset: [i32::MAX, 0, 0],
            size: [255, 255, 255],
            ..Default::default()
        };
        let short_snap = StructureSnapshot {
            name: "bad".into(),
            size: [255, 255, 255],
            blocks: vec![1, 2, 3],
        };
        let mut calls = 0usize;
        assert_eq!(sb.load_region(&short_snap, |_, _, _, _| calls += 1), 3);
        assert_eq!(calls, 1); // dx=0 fits at i32::MAX, dx=1/2 overflow and skip cleanly
    }
}
