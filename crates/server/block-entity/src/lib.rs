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
}
