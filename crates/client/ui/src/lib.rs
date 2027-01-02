//! Clean-room 2D UI layout, 5x7 bitmap pixel font, Survival Hearts/Hunger bars,
//! Inventory & Quick-Crafting overlay, Interactive Chat Bar, and Esc Pause menu for Solara-Client.

pub mod font;
pub mod hud_layout;
pub mod i18n;
pub mod menus;
pub mod options;

use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct UiVertex {
    pub pos_ndc: [f32; 2],
    pub color: [u8; 4],
}

pub use hud_layout::{
    AdvancementEntryUi, AdvancementToastView, BossBarView, CONTAINER_VIEWPORT_MARGIN_PX,
    ContainerExtraHit, ContainerMenuKind, ContainerWindowModel, DeathScreenAction,
    DeathScreenButton, F3DebugInfo, HotbarLayout, HudModel, HudUiLayers, MerchantOfferUi,
    OffhandHudSlot, QUICK_CRAFT_RECIPES, RECIPE_BOOK_GAP_PX, RECIPE_BOOK_WIDTH_PX,
    RecipeBookEntryUi, RecipeBookHitAction, RecipeBookModel, ScoreboardSidebarView, TabListView,
    TitleOverlayView, UiSlotDisplay, anvil_rename_box_rect, build_full_ui_vertices,
    build_full_ui_vertices_layered, container_bg_key, container_gui_scale, container_logical_size,
    container_panel_bounds, container_panel_bounds_with_recipe_book, container_slot_rects,
    container_slot_rects_with_recipe_book, death_screen_buttons, durability_bar_color_and_ratio,
    enchant_offer_rects, format_enchantment_line, hit_test_container_extra,
    hit_test_container_slot, hit_test_container_slot_with_recipe_book, hit_test_death_screen,
    hit_test_recipe_book, hud_hotbar_layout, is_inside_container_panel,
    is_inside_container_panel_with_recipe_book, is_inside_recipe_book_panel, offhand_slot_layout,
    recipe_book_panel_bounds, recipe_book_toggle_rect, recipe_book_toggle_rect_with_state,
};
pub use i18n::{LanguageCatalog, ResourcePackEntry, ResourcePackStack, ServerPackPrompt};
pub use menus::{
    AppScreen, MenuHitAction, MenuSliderKind, MenuState, OptionsTab, UiButton, UiSlider,
    apply_menu_slider, build_menu_ui_vertices, collect_menu_buttons, collect_menu_sliders,
    hit_test_menu, hit_test_menu_slider, hit_test_pause_menu, menu_band_bounds_px, menu_gui_scale,
    slider_ratio_from_cursor,
};
pub use options::{
    AudioOptions, ClientOptions, KeyAction, KeyBindings, ServerListEntry, ServerPingState,
    SingleplayerWorldEntry, parse_server_list, sanitize_world_folder_name, serialize_server_list,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase36_i18n_resource_pack_stack_and_unicode_glyphs_work() {
        let mut lang = LanguageCatalog::default();
        assert_eq!(lang.translate("menu.singleplayer"), "Singleplayer");
        let n = lang
            .load_json_overlay(
                "es_es",
                r#"{"menu.singleplayer":"Un jugador","chat.hello":"Hola %s!"}"#,
            )
            .expect("load lang");
        assert_eq!(n, 2);
        assert_eq!(lang.translate("menu.singleplayer"), "Un jugador");
        assert_eq!(
            lang.translate_fmt("chat.hello", &["Solara"]),
            "Hola Solara!"
        );

        let mut packs = ResourcePackStack::default();
        packs.add_pack("base", "Base", "Default", true);
        packs.add_pack("hd", "HD Pack", "High-res", false);
        assert!(packs.toggle("hd"));
        assert!(packs.move_up("hd"));
        assert_eq!(packs.active_pack_ids(), vec!["hd", "base"]);
        assert!(packs.trigger_hot_reload() >= 3);

        let prompt = ServerPackPrompt {
            uuid: uuid::Uuid::new_v4(),
            url: "https://example.com/pack.zip".into(),
            required: false,
            message: "Install server pack?".into(),
        };
        assert!(!prompt.url.is_empty());

        assert_ne!(font::glyph_5x7('é'), font::glyph_5x7(' '));
        assert_ne!(font::glyph_5x7('★'), font::glyph_5x7(' '));
        assert_ne!(font::glyph_5x7('日'), font::glyph_5x7(' '));
    }

    #[test]
    fn phase35_hud_scoreboard_titles_tab_list_border_and_creative_render() {
        let model = HudModel {
            scoreboard: Some(ScoreboardSidebarView {
                title: "TOP KILLS".into(),
                entries: vec![("Alice".into(), 12), ("Bob".into(), 7)],
            }),
            title_overlay: Some(TitleOverlayView {
                title: "VICTORY".into(),
                subtitle: "Wave 5".into(),
                action_bar: "+100 XP".into(),
                alpha: 0.9,
            }),
            tab_list_open: true,
            tab_list: TabListView {
                header: "Solara-Rust".into(),
                footer: "MC 26.4.1".into(),
                players: vec![("Alice".into(), 18, Some([240, 90, 90, 255]))],
            },
            border_warning_alpha: 0.35,
            creative_open: true,
            creative_tab: 1,
            creative_search: "piston".into(),
            ..Default::default()
        };
        let verts = build_full_ui_vertices(&model);
        assert!(verts.len() > 2000);
        assert_eq!(verts.len() % 6, 0);
    }

    #[test]
    fn pixel_font_inventory_chat_durability_bars_and_survival_hud_emit_valid_triangles() {
        let mut model = HudModel {
            selected_slot: 2,
            health: 15.0,
            food: 18,
            sneaking: true,
            inventory_open: true,
            chat_open: true,
            chat_input: "/craft wooden_sword".into(),
            tab_hint: "wooden_sword".into(),
            fps: 280,
            frame_ms: 3.5,
            chunk_count: 81,
            entity_count: 5,
            chat_lines: vec!["Welcome to Solara-Server!".into()],
            container: ContainerWindowModel {
                open: true,
                menu: ContainerMenuKind::Crafting,
                recipe_book: RecipeBookModel {
                    open: true,
                    entries: vec![RecipeBookEntryUi {
                        id: 1,
                        category_id: 3,
                        result_item_id: 1,
                        result_label: "OAK PLANKS",
                        top_color: [184, 148, 95, 255],
                        side_color: [160, 125, 76, 255],
                        ingredients: vec![vec![10]],
                        is_furnace: false,
                        width: 1,
                        height: 1,
                    }],
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };
        model.inventory_slots[0] = UiSlotDisplay {
            item_id: 1,
            count: 1,
            damage: 15,
            max_damage: 59,
            label: "wooden_pickaxe",
            top_color: [182, 142, 86, 255],
            side_color: [138, 102, 58, 255],
            ..Default::default()
        };
        let (green, r_high) = durability_bar_color_and_ratio(5, 100).unwrap();
        let (red, r_low) = durability_bar_color_and_ratio(92, 100).unwrap();
        assert!(r_high > 0.9 && green[1] > green[0]);
        assert!(r_low < 0.1 && red[0] > red[1]);

        let verts = build_full_ui_vertices(&model);
        assert!(verts.len() > 1200);
        assert_eq!(verts.len() % 6, 0);

        // Phase 12: ContainerWindowModel hit-testing & furnace/chest/crafting rendering
        let rects = container_slot_rects(1280.0, 720.0, ContainerMenuKind::Crafting);
        assert_eq!(rects.len(), 46);
        let (slot0, r0) = rects[0];
        assert_eq!(
            hit_test_container_slot(
                1280.0,
                720.0,
                ContainerMenuKind::Crafting,
                [r0[0] + 4.0, r0[1] + 4.0]
            ),
            Some(slot0)
        );
        model.inventory_open = false;
        model.container = ContainerWindowModel {
            open: true,
            container_id: 2,
            state_id: 1,
            menu: ContainerMenuKind::Furnace,
            title: "Furnace".into(),
            slots: vec![model.inventory_slots[0]; 39],
            carried: model.inventory_slots[0],
            furnace_data: [100, 600, 30, 60],
            cursor_px: [r0[0] + 4.0, r0[1] + 4.0],
            hovered_slot: Some(0),
            ..Default::default()
        };
        let cverts = build_full_ui_vertices(&model);
        assert!(cverts.len() > 2400);
        assert_eq!(cverts.len() % 6, 0);

        // Phase 18: Enchanting, Anvil & Grindstone screens + Enchantment tooltips & hit-testing
        let mut ench_pick = model.inventory_slots[0];
        ench_pick.set_enchantments(&[(8, 4), (23, 1)]);
        ench_pick.set_custom_name(Some("Solara Pick"));
        assert!(ench_pick.enchanted);
        assert_eq!(format_enchantment_line(8, 4), "EFFICIENCY IV");
        assert_eq!(format_enchantment_line(23, 1), "MENDING");

        let e_rects = enchant_offer_rects(1280.0, 720.0);
        model.xp_level = 30;
        model.container = ContainerWindowModel {
            open: true,
            container_id: 3,
            state_id: 1,
            menu: ContainerMenuKind::Enchantment,
            title: "Enchant".into(),
            slots: vec![ench_pick; 38],
            enchant_costs: [5, 14, 30],
            enchant_clue_ids: [8, 40, 13],
            enchant_clue_lvls: [1, 2, 3],
            glint_time: 1.5,
            cursor_px: [e_rects[2][0] + 10.0, e_rects[2][1] + 10.0],
            hovered_slot: Some(0),
            ..Default::default()
        };
        assert_eq!(
            hit_test_container_extra(1280.0, 720.0, &model.container, model.container.cursor_px),
            Some(ContainerExtraHit::EnchantButton(2))
        );
        assert!(build_full_ui_vertices(&model).len() > 1000);

        let a_box = anvil_rename_box_rect(1280.0, 720.0);
        model.container.menu = ContainerMenuKind::Anvil;
        model.container.slots = vec![ench_pick; 39];
        model.container.anvil_cost = 6;
        model.container.anvil_rename_text = "Star Drill".into();
        model.container.anvil_rename_focused = true;
        assert_eq!(
            hit_test_container_extra(
                1280.0,
                720.0,
                &model.container,
                [a_box[0] + 8.0, a_box[1] + 8.0]
            ),
            Some(ContainerExtraHit::AnvilRenameBox)
        );
        assert!(build_full_ui_vertices(&model).len() > 1000);

        model.container.menu = ContainerMenuKind::Grindstone;
        assert_eq!(
            container_slot_rects(1280.0, 720.0, ContainerMenuKind::Grindstone).len(),
            39
        );
        assert_eq!(
            container_slot_rects(1280.0, 720.0, ContainerMenuKind::Mount { columns: 0 }).len(),
            38
        );
        assert_eq!(
            container_slot_rects(1280.0, 720.0, ContainerMenuKind::Mount { columns: 5 }).len(),
            53
        );
        model.mount_jump_charge = Some(0.8);
        model.mount_hint = Some("Riding Horse".into());
        assert!(build_full_ui_vertices(&model).len() > 900);

        // Phase 23: Smithing GUI, Armor Trim tooltip, Beacon GUI & Bossbar
        assert_eq!(
            container_slot_rects(1280.0, 720.0, ContainerMenuKind::Smithing).len(),
            40
        );
        assert_eq!(
            container_slot_rects(1280.0, 720.0, ContainerMenuKind::Beacon).len(),
            37
        );
        assert_eq!(
            container_slot_rects(1280.0, 720.0, ContainerMenuKind::Generic3x3).len(),
            45
        );
        assert_eq!(
            container_slot_rects(1280.0, 720.0, ContainerMenuKind::Crafter).len(),
            45
        );
        assert_eq!(
            container_slot_rects(1280.0, 720.0, ContainerMenuKind::Hopper).len(),
            41
        );
        let mut trimmed = model.inventory_slots[0];
        trimmed.trim = Some((4, 10)); // gold silence
        model.boss_bars = vec![BossBarView {
            title: "Wither".into(),
            progress: 0.65,
            color: [190, 0, 236, 255],
            notches: 0,
        }];
        model.container.menu = ContainerMenuKind::Smithing;
        model.container.slots = vec![trimmed; 40];
        model.container.hovered_slot = Some(3);
        assert!(build_full_ui_vertices(&model).len() > 1000);

        model.container.menu = ContainerMenuKind::Beacon;
        model.container.slots = vec![UiSlotDisplay::default(); 37];
        model.container.beacon_data = [4, -1, -1];
        model.container.beacon_sel_primary = Some(0);
        model.container.beacon_sel_secondary = Some(9);
        assert!(build_full_ui_vertices(&model).len() > 1000);

        // Phase 25: Shulker Box menu, Hardcore hearts, Spectator badge, Advancement toast & modal
        assert_eq!(
            ContainerMenuKind::from_protocol_id(21),
            Some(ContainerMenuKind::ShulkerBox)
        );
        assert_eq!(
            container_slot_rects(1280.0, 720.0, ContainerMenuKind::ShulkerBox).len(),
            63
        );
        model.container.open = false;
        model.hardcore = true;
        model.spectator = true;
        model.advancements_open = true;
        model.advancements = vec![
            AdvancementEntryUi {
                key: "minecraft:end/kill_dragon".into(),
                title: "Free the End".into(),
                done: true,
            },
            AdvancementEntryUi {
                key: "minecraft:end/elytra".into(),
                title: "Sky's the Limit".into(),
                done: false,
            },
        ];
        model.toast = Some(AdvancementToastView {
            title: "Advancement Made!".into(),
            subtitle: "Free the End".into(),
            remaining_sec: 4.0,
        });
        assert!(build_full_ui_vertices(&model).len() > 2000);

        // Phase 30: Merchant / Villager trading GUI layout
        model.container.open = true;
        model.container.menu = ContainerMenuKind::Merchant;
        assert_eq!(
            ContainerMenuKind::from_protocol_id(20),
            Some(ContainerMenuKind::Merchant)
        );
        assert_eq!(
            container_slot_rects(1280.0, 720.0, ContainerMenuKind::Merchant).len(),
            39
        );
        model.container.merchant_level = 2;
        model.container.merchant_offers = vec![MerchantOfferUi {
            cost_a_label: "EMERALD".into(),
            cost_a_count: 3,
            cost_a_effective: 2,
            cost_b_label: None,
            cost_b_count: 0,
            result_label: "BREAD".into(),
            result_count: 6,
            out_of_stock: false,
        }];
        let mverts = build_full_ui_vertices(&model);
        assert!(!mverts.is_empty());
        assert_eq!(mverts.len() % 3, 0);
    }

    #[test]
    fn hud_layers_separate_counts_tooltips_and_death_screen_above_item_sprites() {
        let mut slot = UiSlotDisplay {
            item_id: 1,
            count: 64,
            damage: 10,
            max_damage: 100,
            label: "diamond_pickaxe",
            top_color: [90, 220, 220, 255],
            side_color: [60, 180, 180, 255],
            ..Default::default()
        };
        slot.set_enchantments(&[(4, 4), (21, 3)]);
        let mut model = HudModel {
            width: 1280,
            height: 720,
            health: 20.0,
            ..Default::default()
        };
        model.inventory_slots[0] = slot;
        model.textured_items.insert(1);
        model.container = ContainerWindowModel {
            open: true,
            menu: ContainerMenuKind::Chest,
            slots: vec![slot; 63],
            carried: slot,
            hovered_slot: Some(0),
            cursor_px: [640.0, 360.0],
            ..Default::default()
        };

        let layers = build_full_ui_vertices_layered(&model);
        assert!(!layers.hotbar_base.is_empty());
        assert!(!layers.container_base.is_empty());
        assert!(!layers.container_fg.is_empty());
        assert!(!layers.overlay.is_empty());
        let flat = build_full_ui_vertices(&model);
        assert_eq!(
            flat.len(),
            layers.hotbar_base.len()
                + layers.container_base.len()
                + layers.container_fg.len()
                + layers.overlay.len()
        );

        // Verify all 43 MC 26.3 enchantment registry IDs (0..=42) format cleanly.
        for eid in 0..=42u8 {
            let formatted = format_enchantment_line(eid, 1);
            assert!(
                !formatted.starts_with("ENCHANTMENT"),
                "missing enchantment label for id {eid}"
            );
        }
        assert_eq!(format_enchantment_line(4, 4), "BREACH IV");
        assert_eq!(format_enchantment_line(5, 1), "CHANNELING");
        assert_eq!(format_enchantment_line(6, 5), "DENSITY V");
        assert_eq!(format_enchantment_line(21, 3), "LUNGE III");
        assert_eq!(format_enchantment_line(24, 1), "MULTISHOT");
        assert_eq!(format_enchantment_line(42, 3), "WIND BURST III");
    }

    #[test]
    fn all_26_mc_26_4_1_menus_utf8_merchant_and_tooltip_guards() {
        // Every MC 26.4.1 menu protocol ID (0..=25) resolves and produces exact slot rect counts.
        for id in 0..=25i32 {
            let menu = ContainerMenuKind::from_protocol_id(id)
                .unwrap_or_else(|| panic!("missing menu protocol id {id}"));
            let rects = container_slot_rects(1280.0, 720.0, menu);
            assert_eq!(
                rects.len(),
                menu.total_slots(),
                "slot rect count mismatch for menu id {id} ({menu:?})"
            );
        }
        assert_eq!(ContainerMenuKind::from_protocol_id(26), None);

        // Tooltip is suppressed while carrying a stack, and appears cleanly when cursor is empty.
        let slot = UiSlotDisplay {
            item_id: 1,
            count: 8,
            label: "diamond_pickaxe_super_long_name_for_narrow_window",
            top_color: [90, 220, 220, 255],
            side_color: [60, 180, 180, 255],
            ..Default::default()
        };
        let mut model = HudModel {
            width: 320,
            height: 240,
            health: 20.0,
            container: ContainerWindowModel {
                open: true,
                menu: ContainerMenuKind::Chest,
                slots: vec![slot; 63],
                carried: slot,
                hovered_slot: Some(0),
                cursor_px: [20.0, 20.0],
                ..Default::default()
            },
            ..Default::default()
        };
        let dragging = build_full_ui_vertices_layered(&model);
        model.container.carried = UiSlotDisplay::default();
        let hovering = build_full_ui_vertices_layered(&model);
        assert!(
            hovering.overlay.len() > dragging.overlay.len(),
            "hover tooltip must render when not dragging and be suppressed while dragging"
        );
        // Ensure narrow-window tooltip never clips off the left edge (NDC x >= -1.0).
        for v in &hovering.overlay {
            assert!(
                v.pos_ndc[0] >= -1.0,
                "tooltip clipped off left edge: {:?}",
                v.pos_ndc
            );
        }

        // Multibyte UTF-8 merchant labels must never panic when truncated.
        model.width = 1280;
        model.height = 720;
        model.container.menu = ContainerMenuKind::Merchant;
        model.container.slots = vec![UiSlotDisplay::default(); 39];
        model.container.merchant_offers = vec![MerchantOfferUi {
            cost_a_label: "émeraude".into(),
            cost_a_count: 5,
            cost_a_effective: 5,
            cost_b_label: None,
            cost_b_count: 0,
            result_label: "épée_d'or".into(),
            result_count: 1,
            out_of_stock: false,
        }];
        let merchant_layers = build_full_ui_vertices_layered(&model);
        assert!(!merchant_layers.container_base.is_empty());
    }

    #[test]
    fn tooltip_uses_authentic_mc_purple_palette_and_recipe_book_button_avoids_slots() {
        let mut slot = UiSlotDisplay {
            item_id: 1,
            count: 1,
            label: "iron_sword",
            top_color: [200, 200, 200, 255],
            side_color: [160, 160, 160, 255],
            ..Default::default()
        };
        slot.set_enchantments(&[(30, 5)]);
        let model = HudModel {
            width: 1280,
            height: 720,
            health: 20.0,
            container: ContainerWindowModel {
                open: true,
                menu: ContainerMenuKind::Player,
                slots: vec![slot; 46],
                hovered_slot: Some(0),
                cursor_px: [640.0, 360.0],
                ..Default::default()
            },
            ..Default::default()
        };
        let layers = build_full_ui_vertices_layered(&model);
        assert!(
            layers.overlay.iter().any(|v| v.color == [16, 0, 16, 240]),
            "tooltip must emit authentic #100010 background"
        );
        assert!(
            layers
                .overlay
                .iter()
                .any(|v| v.color == [142, 64, 255, 190]),
            "enchanted tooltip must emit bright purple top inner border"
        );

        // Recipe book toggle button must not overlap any Player or Crafting slot rect.
        for menu in [ContainerMenuKind::Player, ContainerMenuKind::Crafting] {
            let [bx, by, bw, bh] = hud_layout::recipe_book_toggle_rect(1280.0, 720.0, menu);
            for (slot_idx, [sx, sy, sw, sh]) in container_slot_rects(1280.0, 720.0, menu) {
                let overlap = bx < sx + sw && bx + bw > sx && by < sy + sh && by + bh > sy;
                assert!(
                    !overlap,
                    "recipe book button overlaps slot {slot_idx} in {menu:?}"
                );
            }
        }

        // Verify bitmap font drop shadow snaps cleanly to integer pixels.
        let mut tverts = Vec::new();
        font::push_text_px(
            &mut tverts,
            (1280.0, 720.0),
            (100.7, 50.3),
            2.0,
            "A",
            [255, 255, 255, 255],
        );
        assert!(!tverts.is_empty());
        assert_eq!(tverts.len() % 6, 0);
        assert_eq!(tverts[0].color, font::mc_shadow_color([255, 255, 255, 255]));

        // Death screen emits MC vertical dark-red gradient bands and takes priority over pause.
        let dead = HudModel {
            width: 1280,
            height: 720,
            health: 0.0,
            xp_level: 7,
            paused: true,
            ..Default::default()
        };
        let dead_layers = build_full_ui_vertices_layered(&dead);
        assert!(
            dead_layers
                .overlay
                .iter()
                .any(|v| v.color == [96, 0, 0, 128])
        );
        assert!(
            dead_layers
                .overlay
                .iter()
                .any(|v| v.color == [128, 48, 48, 168])
        );
        assert!(
            dead_layers
                .overlay
                .iter()
                .any(|v| v.color == [255, 255, 85, 255])
        );
    }

    #[test]
    fn pause_menu_buttons_require_both_button_sprites_and_font_to_skip_fallback() {
        let mk = |has_real_buttons: bool, has_real_font: bool| {
            let m = HudModel {
                width: 1280,
                height: 720,
                health: 20.0,
                paused: true,
                has_real_buttons,
                has_real_font,
                ..Default::default()
            };
            build_full_ui_vertices_layered(&m).overlay
        };
        let full_fallback = mk(false, false);
        let btns_only = mk(true, false);
        let font_only = mk(false, true);
        let both_real = mk(true, true);
        // When either button sprites or font is missing, emit full fallback button + label quads.
        assert_eq!(btns_only.len(), full_fallback.len());
        assert_eq!(font_only.len(), full_fallback.len());
        assert!(both_real.len() < full_fallback.len());
    }

    #[test]
    fn container_hover_layers_above_items_mount_chest_keeps_bevels_and_carried_scales() {
        let slot = UiSlotDisplay {
            item_id: 1,
            count: 8,
            label: "stone",
            top_color: [160, 160, 160, 255],
            side_color: [120, 120, 120, 255],
            ..Default::default()
        };
        let model = HudModel {
            width: 1920,
            height: 1080,
            health: 20.0,
            armor_points: 10,
            inventory_slots: {
                let mut arr = [UiSlotDisplay::default(); 36];
                arr[0] = slot;
                arr
            },
            container: ContainerWindowModel {
                open: true,
                menu: ContainerMenuKind::Mount { columns: 5 },
                slots: vec![slot; ContainerMenuKind::Mount { columns: 5 }.total_slots()],
                hovered_slot: Some(0),
                carried: UiSlotDisplay {
                    item_id: 2,
                    count: 4,
                    label: "diamond",
                    top_color: [66, 222, 232, 255],
                    side_color: [42, 180, 198, 255],
                    ..Default::default()
                },
                cursor_px: [960.0, 540.0],
                has_container_bg: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let layers = build_full_ui_vertices_layered(&model);
        // Hover highlight must live in container_fg (above item sprites), never container_base.
        assert!(
            layers
                .container_fg
                .iter()
                .any(|v| v.color == [255, 255, 255, 110]),
            "hovered slot highlight must draw in container_fg above textured item sprites"
        );
        assert!(
            !layers
                .container_base
                .iter()
                .any(|v| v.color == [255, 255, 255, 110]),
            "hovered slot highlight must not sit behind item sprites in container_base"
        );
        // Mount chest slots have no grid baked into horse.png, so #8B8B8B bevels must remain.
        assert!(
            layers
                .container_base
                .iter()
                .any(|v| v.color == [139, 139, 139, 255]),
            "chested mount slots must retain recessed bevels even when horse.png is loaded"
        );
        // At 1920x1080 (s = 3.0), carried fallback stack spans 48x48 centered at (960, 540).
        let carried_top: Vec<[f32; 2]> = layers
            .container_fg
            .iter()
            .filter(|v| v.color == [66, 222, 232, 255])
            .map(|v| [(v.pos_ndc[0] + 1.0) * 960.0, (1.0 - v.pos_ndc[1]) * 540.0])
            .collect();
        assert!(!carried_top.is_empty());
        let min_x = carried_top
            .iter()
            .map(|p| p[0])
            .fold(f32::INFINITY, f32::min);
        let max_x = carried_top
            .iter()
            .map(|p| p[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            (max_x - min_x - 48.0).abs() < 0.5,
            "carried stack width should scale to 16*s=48px, got {}",
            max_x - min_x
        );

        // Held item label shifts upward when armor bar occupies hearts_y - 20.
        let mut with_armor = HudModel {
            width: 1280,
            height: 720,
            health: 20.0,
            armor_points: 10,
            ..Default::default()
        };
        with_armor.inventory_slots[0] = slot;
        let mut no_armor = with_armor.clone();
        no_armor.armor_points = 0;
        let min_label_y = |m: &HudModel| {
            build_full_ui_vertices_layered(m)
                .hotbar_base
                .iter()
                .filter(|v| v.color == [255, 255, 255, 245])
                .map(|v| (1.0 - v.pos_ndc[1]) * 360.0)
                .fold(f32::INFINITY, f32::min)
        };
        assert!(
            min_label_y(&with_armor) < min_label_y(&no_armor) - 10.0,
            "held item label must shift above armor/air row"
        );
    }

    #[test]
    fn death_screen_buttons_hit_test_hover_and_gate_on_real_assets() {
        for (sw, sh) in [(640.0, 480.0), (1280.0, 720.0), (1920.0, 1080.0)] {
            let btns = death_screen_buttons(sw, sh);
            assert_eq!(btns[0].label, "Respawn");
            assert_eq!(btns[0].action, DeathScreenAction::Respawn);
            assert_eq!(btns[1].label, "Title Screen");
            assert_eq!(btns[1].action, DeathScreenAction::TitleScreen);
            for b in btns {
                let [x, y, w, h] = b.rect;
                assert!(x >= 0.0 && y >= 0.0 && x + w <= sw && y + h <= sh);
                assert_eq!(
                    hit_test_death_screen(sw, sh, [x + w * 0.5, y + h * 0.5]),
                    Some(b.action)
                );
            }
            // Buttons must not overlap vertically.
            assert!(btns[0].rect[1] + btns[0].rect[3] <= btns[1].rect[1]);
            assert_eq!(hit_test_death_screen(sw, sh, [0.0, 0.0]), None);
        }

        // Gating matches Pause Menu: fallback renders unless BOTH button sprites and font exist.
        let mk = |has_real_buttons: bool, has_real_font: bool, cursor_px: [f32; 2]| {
            let m = HudModel {
                width: 1280,
                height: 720,
                health: 0.0,
                xp_level: 3,
                has_real_buttons,
                has_real_font,
                container: ContainerWindowModel {
                    cursor_px,
                    ..Default::default()
                },
                ..Default::default()
            };
            build_full_ui_vertices_layered(&m).overlay
        };
        let fallback = mk(false, false, [0.0, 0.0]);
        let btns_only = mk(true, false, [0.0, 0.0]);
        let font_only = mk(false, true, [0.0, 0.0]);
        let both_real = mk(true, true, [0.0, 0.0]);
        assert_eq!(btns_only.len(), fallback.len());
        assert_eq!(font_only.len(), fallback.len());
        assert!(both_real.len() < fallback.len());

        // Hovering Respawn emits the yellow hover label highlight [255, 255, 160, 255].
        let respawn_r = death_screen_buttons(1280.0, 720.0)[0].rect;
        let hovered = mk(
            false,
            false,
            [
                respawn_r[0] + respawn_r[2] * 0.5,
                respawn_r[1] + respawn_r[3] * 0.5,
            ],
        );
        assert!(hovered.iter().any(|v| v.color == [255, 255, 160, 255]));
        assert!(!fallback.iter().any(|v| v.color == [255, 255, 160, 255]));
    }

    #[test]
    fn offhand_hud_slot_aligns_left_of_hotbar_without_overlap() {
        for (sw, sh) in [(640.0, 480.0), (1280.0, 720.0), (1920.0, 1080.0)] {
            let hb = hud_hotbar_layout(sw, sh);
            let off = offhand_slot_layout(sw, sh);
            let [sx, sy, s_w, s_h] = off.sprite_rect;
            let [fx, fy, fw, fh] = off.frame_rect;
            let [ix, iy, iw, ih] = off.item_rect;

            // 29x24 sprite sits flush to the left of hotbar_x.
            assert!(sx >= 0.0 && sy >= 0.0);
            assert!((sx + s_w - hb.hotbar_x).abs() < 0.01);
            assert!((s_w - 29.0 * hb.scale).abs() <= 0.6);
            assert!((s_h - 24.0 * hb.scale).abs() <= 0.6);
            assert!((sy - (hb.hotbar_y - hb.scale).floor()).abs() < 0.01);

            // Visible frame clears both real hotbar.png and fallback outer black border (bar_x - 2).
            assert!(fx + fw < hb.bar_x - 2.0);
            assert_eq!(fy, sy);
            assert_eq!(fh, s_h);

            // 16x16 item rect lies fully inside the visible frame rect at (hotbar_x - 26*s, hotbar_y + 3*s).
            assert!(ix > fx && ix + iw < fx + fw);
            assert!(iy > fy && iy + ih < fy + fh);
            assert!((iw - 16.0 * hb.scale).abs() <= 0.6);
            assert!((ih - 16.0 * hb.scale).abs() <= 0.6);
        }
    }

    #[test]
    fn recipe_book_avoids_overlap_and_shifts_container_slots_consistently() {
        let menus = [
            ContainerMenuKind::Player,
            ContainerMenuKind::Crafting,
            ContainerMenuKind::Furnace,
        ];
        // Include narrow viewports that force shifting (< 464 + pw) as well as 640x480 / 720p / 1080p.
        let viewports = [
            (380.0, 480.0),
            (480.0, 480.0),
            (640.0, 480.0),
            (640.0, 640.0),
            (1280.0, 720.0),
            (1920.0, 1080.0),
        ];
        for menu in menus {
            for (sw, sh) in viewports {
                let c_closed = container_panel_bounds_with_recipe_book(sw, sh, menu, false);
                let c_open = container_panel_bounds_with_recipe_book(sw, sh, menu, true);
                let rb = recipe_book_panel_bounds(sw, sh, menu);

                // Recipe book and container panel must never overlap horizontally.
                let overlap = rb[0] < c_open[0] + c_open[2]
                    && rb[0] + rb[2] > c_open[0]
                    && rb[1] < c_open[1] + c_open[3]
                    && rb[1] + rb[3] > c_open[1];
                assert!(
                    !overlap,
                    "recipe book {rb:?} overlaps container {c_open:?} at {sw}x{sh} for {menu:?}"
                );
                assert!(rb[0] >= CONTAINER_VIEWPORT_MARGIN_PX - 0.01);
                assert!(c_open[0] + c_open[2] <= sw - CONTAINER_VIEWPORT_MARGIN_PX + 0.01);

                // When centered container leaves too little room on the left, container must shift right.
                if c_closed[0]
                    < CONTAINER_VIEWPORT_MARGIN_PX + RECIPE_BOOK_WIDTH_PX + RECIPE_BOOK_GAP_PX
                {
                    assert!(
                        c_open[0] > c_closed[0],
                        "expected container shift right at {sw}x{sh} for {menu:?}: closed={c_closed:?} open={c_open:?}"
                    );
                } else {
                    assert_eq!(c_open, c_closed);
                }

                // Shifted slot rects, hit-testing, panel check, and toggle button must stay aligned.
                let shift_dx = c_open[0] - c_closed[0];
                let slots_closed = container_slot_rects_with_recipe_book(sw, sh, menu, false);
                let slots_open = container_slot_rects_with_recipe_book(sw, sh, menu, true);
                assert_eq!(slots_closed.len(), slots_open.len());
                for ((i0, r0), (i1, r1)) in slots_closed.iter().zip(&slots_open) {
                    assert_eq!(i0, i1);
                    assert!((r1[0] - (r0[0] + shift_dx)).abs() < 0.01);
                    assert!((r1[1] - r0[1]).abs() < 0.01);
                    let mid = [r1[0] + r1[2] * 0.5, r1[1] + r1[3] * 0.5];
                    assert_eq!(
                        hit_test_container_slot_with_recipe_book(sw, sh, menu, true, mid),
                        Some(*i1)
                    );
                    assert!(is_inside_container_panel_with_recipe_book(
                        sw, sh, menu, true, mid
                    ));
                }

                let toggle_closed = recipe_book_toggle_rect_with_state(sw, sh, menu, false);
                let toggle_open = recipe_book_toggle_rect_with_state(sw, sh, menu, true);
                assert!((toggle_open[0] - (toggle_closed[0] + shift_dx)).abs() < 0.01);
                let model = ContainerWindowModel {
                    open: true,
                    menu,
                    recipe_book: RecipeBookModel {
                        open: true,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                assert_eq!(
                    hit_test_recipe_book(
                        sw,
                        sh,
                        &model,
                        [
                            toggle_open[0] + toggle_open[2] * 0.5,
                            toggle_open[1] + toggle_open[3] * 0.5,
                        ]
                    ),
                    Some(RecipeBookHitAction::ToggleOpen)
                );
            }
        }
    }
}
