use crate::UiVertex;
use crate::font::{push_mc_button_px, push_rect_px, push_text_centered_px, push_text_px};
use crate::menus::menu_gui_scale;

/// Quick-craftable recipes displayed inside the `E` Inventory & Crafting screen (`[1]..[9]`).
pub static QUICK_CRAFT_RECIPES: &[(&str, &str)] = &[
    ("oak_planks", "[1] OAK PLANKS X4   (1 LOG)"),
    ("stick", "[2] STICK X4        (2 PLANKS)"),
    ("crafting_table", "[3] CRAFTING TABLE  (4 PLANKS)"),
    ("wooden_pickaxe", "[4] WOOD PICKAXE    (3 PLK + 2 STK)"),
    ("wooden_sword", "[5] WOOD SWORD      (2 PLK + 1 STK)"),
    ("stone_pickaxe", "[6] STONE PICKAXE   (3 COB + 2 STK)"),
    ("stone_sword", "[7] STONE SWORD     (2 COB + 1 STK)"),
    ("torch", "[8] TORCH X4        (1 COAL + 1 STK)"),
    ("cooked_beef", "[9] COOKED BEEF     (1 BEEF + 1 COAL)"),
];

pub const MAX_UI_ENCHANTMENTS: usize = 6;
pub const MAX_UI_CUSTOM_NAME: usize = 32;

/// Formats a MC `26.3` `minecraft:enchantment` registry ID (`0..=42`) + level into uppercase HUD text.
pub fn format_enchantment_line(ench_id: u8, level: u8) -> String {
    let name = match ench_id {
        0 => "AQUA AFFINITY",
        1 => "BANE OF ARTHROPODS",
        2 => "CURSE OF BINDING",
        3 => "BLAST PROTECTION",
        4 => "BREACH",
        5 => "CHANNELING",
        6 => "DENSITY",
        7 => "DEPTH STRIDER",
        8 => "EFFICIENCY",
        9 => "FEATHER FALLING",
        10 => "FIRE ASPECT",
        11 => "FIRE PROTECTION",
        12 => "FLAME",
        13 => "FORTUNE",
        14 => "FROST WALKER",
        15 => "IMPALING",
        16 => "INFINITY",
        17 => "KNOCKBACK",
        18 => "LOOTING",
        19 => "LOYALTY",
        20 => "LUCK OF THE SEA",
        21 => "LUNGE",
        22 => "LURE",
        23 => "MENDING",
        24 => "MULTISHOT",
        25 => "PIERCING",
        26 => "POWER",
        27 => "PROJECTILE PROT",
        28 => "PROTECTION",
        29 => "PUNCH",
        30 => "QUICK CHARGE",
        31 => "RESPIRATION",
        32 => "RIPTIDE",
        33 => "SHARPNESS",
        34 => "SILK TOUCH",
        35 => "SMITE",
        36 => "SOUL SPEED",
        37 => "SWEEPING EDGE",
        38 => "SWIFT SNEAK",
        39 => "THORNS",
        40 => "UNBREAKING",
        41 => "CURSE OF VANISHING",
        42 => "WIND BURST",
        _ => "ENCHANTMENT",
    };
    let roman = match level {
        0 | 1 if matches!(ench_id, 0 | 2 | 5 | 12 | 16 | 23 | 24 | 34 | 41) => "",
        1 => " I",
        2 => " II",
        3 => " III",
        4 => " IV",
        5 => " V",
        n => return format!("{name} {n}"),
    };
    format!("{name}{roman}")
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UiSlotDisplay {
    pub item_id: u32,
    pub count: u8,
    pub damage: u16,
    pub max_damage: u16,
    pub label: &'static str,
    pub top_color: [u8; 4],
    pub side_color: [u8; 4],
    pub enchanted: bool,
    pub potion_id: Option<u8>,
    pub trim: Option<(u8, u8)>,
    pub ench_count: u8,
    pub enchants: [(u8, u8); MAX_UI_ENCHANTMENTS],
    pub custom_name_len: u8,
    pub custom_name: [u8; MAX_UI_CUSTOM_NAME],
}

impl UiSlotDisplay {
    pub fn set_enchantments(&mut self, list: &[(u8, u8)]) {
        self.enchants = [(0, 0); MAX_UI_ENCHANTMENTS];
        let n = list.len().min(MAX_UI_ENCHANTMENTS);
        self.enchants[..n].copy_from_slice(&list[..n]);
        self.ench_count = n as u8;
        if n > 0 {
            self.enchanted = true;
        }
    }

    pub fn enchantments_slice(&self) -> &[(u8, u8)] {
        &self.enchants[..usize::from(self.ench_count).min(MAX_UI_ENCHANTMENTS)]
    }

    pub fn set_custom_name(&mut self, name: Option<&str>) {
        self.custom_name = [0; MAX_UI_CUSTOM_NAME];
        self.custom_name_len = 0;
        if let Some(n) = name {
            let mut len = 0usize;
            for ch in n.chars() {
                let mut buf = [0u8; 4];
                let s = ch.encode_utf8(&mut buf);
                if len + s.len() > MAX_UI_CUSTOM_NAME {
                    break;
                }
                self.custom_name[len..len + s.len()].copy_from_slice(s.as_bytes());
                len += s.len();
            }
            self.custom_name_len = len as u8;
        }
    }

    pub fn custom_name_str(&self) -> Option<&str> {
        let n = usize::from(self.custom_name_len).min(MAX_UI_CUSTOM_NAME);
        if n == 0 {
            None
        } else {
            std::str::from_utf8(&self.custom_name[..n]).ok()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContainerMenuKind {
    #[default]
    Player,
    Crafting,
    GenericChest {
        rows: u8,
    },
    Chest,
    DoubleChest,
    Generic3x3,
    Crafter,
    Jukebox,
    Hopper,
    Merchant,
    Furnace,
    Smoker,
    BlastFurnace,
    BrewingStand,
    Enchantment,
    Anvil,
    Grindstone,
    ShulkerBox,
    Smithing,
    Beacon,
    Lectern,
    Loom,
    Cartography,
    Stonecutter,
    Mount {
        columns: u8,
    },
}

impl ContainerMenuKind {
    pub const fn from_protocol_id(id: i32) -> Option<Self> {
        match id {
            0 => Some(Self::GenericChest { rows: 1 }),
            1 => Some(Self::GenericChest { rows: 2 }),
            2 => Some(Self::Chest),
            3 => Some(Self::GenericChest { rows: 4 }),
            4 => Some(Self::GenericChest { rows: 5 }),
            5 => Some(Self::DoubleChest),
            6 => Some(Self::Generic3x3),
            7 => Some(Self::Crafter),
            8 => Some(Self::Jukebox),
            9 => Some(Self::Anvil),
            10 => Some(Self::Beacon),
            11 => Some(Self::BlastFurnace),
            12 => Some(Self::BrewingStand),
            13 => Some(Self::Crafting),
            14 => Some(Self::Enchantment),
            15 => Some(Self::Furnace),
            16 => Some(Self::Grindstone),
            17 => Some(Self::Hopper),
            18 => Some(Self::Lectern),
            19 => Some(Self::Loom),
            20 => Some(Self::Merchant),
            21 => Some(Self::ShulkerBox),
            22 => Some(Self::Smithing),
            23 => Some(Self::Smoker),
            24 => Some(Self::Cartography),
            25 => Some(Self::Stonecutter),
            _ => None,
        }
    }

    pub const fn total_slots(self) -> usize {
        match self {
            Self::Player | Self::Crafting => 46,
            Self::GenericChest { rows } => {
                let r = if rows < 1 {
                    1
                } else if rows > 6 {
                    6
                } else {
                    rows
                };
                (r as usize) * 9 + 36
            }
            Self::Chest | Self::ShulkerBox => 63,
            Self::DoubleChest => 90,
            Self::Generic3x3 | Self::Crafter => 45,
            Self::Hopper => 41,
            Self::Beacon | Self::Jukebox | Self::Lectern => 37,
            Self::Enchantment | Self::Stonecutter => 38,
            Self::BrewingStand => 41,
            Self::Smithing | Self::Loom => 40,
            Self::Anvil
            | Self::Grindstone
            | Self::Furnace
            | Self::Smoker
            | Self::BlastFurnace
            | Self::Merchant
            | Self::Cartography => 39,
            Self::Mount { columns } => 2 + (columns as usize) * 3 + 36,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerExtraHit {
    EnchantButton(usize),
    AnvilRenameBox,
    BeaconPrimary(u32),
    BeaconSecondary(u32),
    BeaconConfirm,
    BeaconCancel,
    SelectTrade(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerchantOfferUi {
    pub cost_a_label: String,
    pub cost_a_count: u8,
    pub cost_a_effective: u8,
    pub cost_b_label: Option<String>,
    pub cost_b_count: u8,
    pub result_label: String,
    pub result_count: u8,
    pub out_of_stock: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BossBarView {
    pub title: String,
    pub progress: f32,
    pub color: [u8; 4],
    pub notches: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AdvancementToastView {
    pub title: String,
    pub subtitle: String,
    pub remaining_sec: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoreboardSidebarView {
    pub title: String,
    pub entries: Vec<(String, i32)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TitleOverlayView {
    pub title: String,
    pub subtitle: String,
    pub action_bar: String,
    pub alpha: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TabListView {
    pub header: String,
    pub footer: String,
    pub players: Vec<(String, i32, Option<[u8; 4]>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvancementEntryUi {
    pub key: String,
    pub title: String,
    pub done: bool,
}

#[derive(Debug, Clone)]
pub struct RecipeBookEntryUi {
    pub id: u32,
    pub category_id: u32,
    pub result_item_id: u32,
    pub result_label: &'static str,
    pub top_color: [u8; 4],
    pub side_color: [u8; 4],
    pub ingredients: Vec<Vec<u32>>,
    pub is_furnace: bool,
    pub width: u8,
    pub height: u8,
}

#[derive(Debug, Clone, Default)]
pub struct RecipeBookModel {
    pub open: bool,
    pub craftable_only: bool,
    pub search_query: String,
    pub active_tab: usize, // 0=All, 1=Equip, 2=Build, 3=Redstone, 4=Misc
    pub page: usize,
    pub entries: Vec<RecipeBookEntryUi>,
    pub ghost_slots: Vec<(usize, UiSlotDisplay)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipeBookHitAction {
    ToggleOpen,
    ToggleCraftable,
    SelectTab(usize),
    PrevPage,
    NextPage,
    ClickRecipe(u32),
    FocusSearch,
}

impl RecipeBookModel {
    pub fn supports_menu(menu: ContainerMenuKind) -> bool {
        matches!(
            menu,
            ContainerMenuKind::Player
                | ContainerMenuKind::Crafting
                | ContainerMenuKind::Furnace
                | ContainerMenuKind::Smoker
                | ContainerMenuKind::BlastFurnace
        )
    }

    pub fn filtered_entries(
        &self,
        menu: ContainerMenuKind,
        slots: &[UiSlotDisplay],
    ) -> Vec<(usize, bool)> {
        let is_furnace_menu = matches!(
            menu,
            ContainerMenuKind::Furnace
                | ContainerMenuKind::Smoker
                | ContainerMenuKind::BlastFurnace
        );
        let q = self.search_query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for (idx, e) in self.entries.iter().enumerate() {
            if is_furnace_menu != e.is_furnace {
                continue;
            }
            if !is_furnace_menu
                && menu == ContainerMenuKind::Player
                && (e.width > 2 || e.height > 2)
            {
                continue;
            }
            let tab_ok = match self.active_tab {
                1 => e.category_id == 2, // equipment
                2 => e.category_id == 0, // building
                3 => e.category_id == 1, // redstone
                4 => e.category_id >= 3, // misc
                _ => true,
            };
            if !tab_ok {
                continue;
            }
            if !q.is_empty() && !e.result_label.to_ascii_lowercase().contains(&q) {
                continue;
            }
            let craftable = is_recipe_craftable(e, slots);
            if self.craftable_only && !craftable {
                continue;
            }
            out.push((idx, craftable));
        }
        out
    }
}

fn is_recipe_craftable(entry: &RecipeBookEntryUi, slots: &[UiSlotDisplay]) -> bool {
    let mut avail: Vec<(u32, u8)> = slots
        .iter()
        .filter(|s| s.count > 0 && s.item_id > 0)
        .map(|s| (s.item_id, s.count))
        .collect();
    for req in &entry.ingredients {
        if req.is_empty() {
            continue;
        }
        if let Some((_, cnt)) = avail
            .iter_mut()
            .find(|(id, cnt)| *cnt > 0 && req.contains(id))
        {
            *cnt -= 1;
        } else {
            return false;
        }
    }
    true
}

#[derive(Debug, Clone, Default)]
pub struct ContainerWindowModel {
    pub open: bool,
    pub container_id: i32,
    pub state_id: i32,
    pub menu: ContainerMenuKind,
    pub title: String,
    pub slots: Vec<UiSlotDisplay>,
    pub carried: UiSlotDisplay,
    pub furnace_data: [i16; 4], // [burn_left, burn_max, cook_prog, cook_total]
    pub brewing_data: [i16; 4], // [brew_time, fuel, total_brew_time, total_fuel]
    pub enchant_costs: [i16; 3], // CONTAINER_SET_DATA 0..=2
    pub enchant_clue_ids: [i16; 3], // CONTAINER_SET_DATA 4..=6
    pub enchant_clue_lvls: [i16; 3], // CONTAINER_SET_DATA 7..=9
    pub anvil_cost: i16,        // CONTAINER_SET_DATA 0
    pub anvil_rename_text: String,
    pub anvil_rename_focused: bool,
    pub beacon_data: [i16; 3], // [levels, primary, secondary]
    pub beacon_sel_primary: Option<u32>,
    pub beacon_sel_secondary: Option<u32>,
    pub merchant_offers: Vec<MerchantOfferUi>,
    pub merchant_level: u8,
    pub merchant_xp: i32,
    pub merchant_selected: Option<usize>,
    pub glint_time: f32,
    pub cursor_px: [f32; 2],
    pub hovered_slot: Option<usize>,
    pub has_container_bg: bool,
    pub recipe_book: RecipeBookModel,
}

/// Maps every MC `26.4.1` container menu kind to its runtime `container_bgs` PNG key.
/// Returns `None` for `Jukebox`/`Lectern` (which use the clean `#C6C6C6` beveled fallback).
pub const fn container_bg_key(menu: ContainerMenuKind) -> Option<&'static str> {
    match menu {
        ContainerMenuKind::Player => Some("inventory"),
        ContainerMenuKind::Crafting => Some("crafting_table"),
        ContainerMenuKind::GenericChest { .. }
        | ContainerMenuKind::Chest
        | ContainerMenuKind::DoubleChest => Some("generic_54"),
        ContainerMenuKind::ShulkerBox => Some("shulker_box"),
        ContainerMenuKind::Generic3x3 => Some("dispenser"),
        ContainerMenuKind::Crafter => Some("crafter"),
        ContainerMenuKind::Hopper => Some("hopper"),
        ContainerMenuKind::Merchant => Some("villager"),
        ContainerMenuKind::Furnace => Some("furnace"),
        ContainerMenuKind::Smoker => Some("smoker"),
        ContainerMenuKind::BlastFurnace => Some("blast_furnace"),
        ContainerMenuKind::BrewingStand => Some("brewing_stand"),
        ContainerMenuKind::Enchantment => Some("enchanting_table"),
        ContainerMenuKind::Anvil => Some("anvil"),
        ContainerMenuKind::Grindstone => Some("grindstone"),
        ContainerMenuKind::Smithing => Some("smithing"),
        ContainerMenuKind::Beacon => Some("beacon"),
        ContainerMenuKind::Loom => Some("loom"),
        ContainerMenuKind::Cartography => Some("cartography_table"),
        ContainerMenuKind::Stonecutter => Some("stonecutter"),
        ContainerMenuKind::Mount { .. } => Some("horse"),
        ContainerMenuKind::Jukebox | ContainerMenuKind::Lectern => None,
    }
}

/// Returns authentic Vanilla MC logical `(width, height)` for `menu`.
pub const fn container_logical_size(menu: ContainerMenuKind) -> (f32, f32) {
    match menu {
        ContainerMenuKind::GenericChest { rows } => {
            let r = if rows < 1 {
                1
            } else if rows > 6 {
                6
            } else {
                rows
            };
            (176.0, 114.0 + (r as f32) * 18.0)
        }
        ContainerMenuKind::Chest => (176.0, 168.0),
        ContainerMenuKind::DoubleChest => (176.0, 222.0),
        ContainerMenuKind::Hopper => (176.0, 133.0),
        ContainerMenuKind::Beacon => (230.0, 219.0),
        ContainerMenuKind::Merchant => (276.0, 166.0),
        _ => (176.0, 166.0),
    }
}

/// Integer GUI scale factor for container panels (matches `menu_gui_scale`, clamped to fit).
pub fn container_gui_scale(sw: f32, sh: f32, menu: ContainerMenuKind) -> f32 {
    let (lw, lh) = container_logical_size(menu);
    let mut s = crate::menus::menu_gui_scale(sw, sh, 0);
    while s > 1.0 && (lw * s > sw - 16.0 || lh * s > sh - 16.0) {
        s -= 1.0;
    }
    s.max(1.0)
}

/// Constant horizontal width (logical px) of the Recipe Book sidebar.
pub const RECIPE_BOOK_WIDTH_PX: f32 = 216.0;
/// Minimum margin (physical px) kept between screen edges and container / Recipe Book panels.
pub const CONTAINER_VIEWPORT_MARGIN_PX: f32 = 8.0;
/// Horizontal gap (physical px) between the Recipe Book sidebar and its container panel.
pub const RECIPE_BOOK_GAP_PX: f32 = 8.0;

pub fn container_panel_bounds(sw: f32, sh: f32, menu: ContainerMenuKind) -> [f32; 4] {
    container_panel_bounds_with_recipe_book(sw, sh, menu, false)
}

/// Returns container panel bounds `[x, y, w, h]`. When `recipe_book_open` is true for a
/// recipe-book-supported menu and placing the sidebar to the left of a centered container
/// would cross the left screen margin, shifts the container panel right so both sit side-by-side.
pub fn container_panel_bounds_with_recipe_book(
    sw: f32,
    sh: f32,
    menu: ContainerMenuKind,
    recipe_book_open: bool,
) -> [f32; 4] {
    let (lw, lh) = container_logical_size(menu);
    let s = container_gui_scale(sw, sh, menu);
    let pw = lw * s;
    let ph = lh * s;
    let margin = CONTAINER_VIEWPORT_MARGIN_PX;
    let mut px = ((sw - pw) * 0.5).floor().max(margin);
    let py = ((sh - ph) * 0.5).floor().max(margin);
    if recipe_book_open && RecipeBookModel::supports_menu(menu) {
        let min_px = margin + RECIPE_BOOK_WIDTH_PX + RECIPE_BOOK_GAP_PX;
        if px < min_px {
            let max_px = (sw - pw - margin).max(margin);
            px = min_px.min(max_px);
        }
    }
    [px, py, pw, ph]
}

/// Computes exact `(slot_index, [x, y, size, size])` pixel rects for any open Vanilla container window.
/// Each rect is the exact `18x18` outer slot box aligned pixel-for-pixel with Vanilla container PNGs.
pub fn container_slot_rects(sw: f32, sh: f32, menu: ContainerMenuKind) -> Vec<(usize, [f32; 4])> {
    container_slot_rects_with_recipe_book(sw, sh, menu, false)
}

/// Computes exact `(slot_index, [x, y, size, size])` pixel rects relative to
/// `container_panel_bounds_with_recipe_book(sw, sh, menu, recipe_book_open)`.
pub fn container_slot_rects_with_recipe_book(
    sw: f32,
    sh: f32,
    menu: ContainerMenuKind,
    recipe_book_open: bool,
) -> Vec<(usize, [f32; 4])> {
    let [px, py, _pw, _ph] =
        container_panel_bounds_with_recipe_book(sw, sh, menu, recipe_book_open);
    let s = container_gui_scale(sw, sh, menu);
    let cell = 18.0 * s;
    let slot_rect =
        |lx: f32, ly: f32| -> [f32; 4] { [px + (lx - 1.0) * s, py + (ly - 1.0) * s, cell, cell] };
    let mut out = Vec::with_capacity(menu.total_slots());

    let (inv_x, inv_y) = match menu {
        ContainerMenuKind::GenericChest { rows } => {
            let r = rows.clamp(1, 6) as usize;
            for row in 0..r {
                for col in 0..9usize {
                    out.push((
                        row * 9 + col,
                        slot_rect(8.0 + (col as f32) * 18.0, 18.0 + (row as f32) * 18.0),
                    ));
                }
            }
            (8.0, 31.0 + (r as f32) * 18.0)
        }
        ContainerMenuKind::DoubleChest => {
            for row in 0..6usize {
                for col in 0..9usize {
                    out.push((
                        row * 9 + col,
                        slot_rect(8.0 + (col as f32) * 18.0, 18.0 + (row as f32) * 18.0),
                    ));
                }
            }
            (8.0, 139.0)
        }
        ContainerMenuKind::Chest => {
            for row in 0..3usize {
                for col in 0..9usize {
                    out.push((
                        row * 9 + col,
                        slot_rect(8.0 + (col as f32) * 18.0, 18.0 + (row as f32) * 18.0),
                    ));
                }
            }
            (8.0, 85.0)
        }
        ContainerMenuKind::ShulkerBox => {
            for row in 0..3usize {
                for col in 0..9usize {
                    out.push((
                        row * 9 + col,
                        slot_rect(8.0 + (col as f32) * 18.0, 18.0 + (row as f32) * 18.0),
                    ));
                }
            }
            (8.0, 84.0)
        }
        ContainerMenuKind::Crafting => {
            for row in 0..3usize {
                for col in 0..3usize {
                    out.push((
                        1 + row * 3 + col,
                        slot_rect(30.0 + (col as f32) * 18.0, 17.0 + (row as f32) * 18.0),
                    ));
                }
            }
            out.push((0, slot_rect(124.0, 35.0)));
            (8.0, 84.0)
        }
        ContainerMenuKind::Enchantment => {
            out.push((0, slot_rect(15.0, 47.0)));
            out.push((1, slot_rect(35.0, 47.0)));
            (8.0, 84.0)
        }
        ContainerMenuKind::Anvil => {
            out.push((0, slot_rect(27.0, 47.0)));
            out.push((1, slot_rect(76.0, 47.0)));
            out.push((2, slot_rect(134.0, 47.0)));
            (8.0, 84.0)
        }
        ContainerMenuKind::Generic3x3 | ContainerMenuKind::Crafter => {
            for row in 0..3usize {
                for col in 0..3usize {
                    out.push((
                        row * 3 + col,
                        slot_rect(62.0 + (col as f32) * 18.0, 17.0 + (row as f32) * 18.0),
                    ));
                }
            }
            (8.0, 84.0)
        }
        ContainerMenuKind::Hopper => {
            for col in 0..5usize {
                out.push((col, slot_rect(44.0 + (col as f32) * 18.0, 20.0)));
            }
            (8.0, 51.0)
        }
        ContainerMenuKind::Beacon => {
            out.push((0, slot_rect(136.0, 110.0)));
            (36.0, 137.0)
        }
        ContainerMenuKind::Jukebox | ContainerMenuKind::Lectern => {
            out.push((0, slot_rect(80.0, 36.0)));
            (8.0, 84.0)
        }
        ContainerMenuKind::Stonecutter => {
            out.push((0, slot_rect(20.0, 33.0)));
            out.push((1, slot_rect(143.0, 33.0)));
            (8.0, 84.0)
        }
        ContainerMenuKind::Loom => {
            out.push((0, slot_rect(13.0, 26.0)));
            out.push((1, slot_rect(33.0, 26.0)));
            out.push((2, slot_rect(23.0, 45.0)));
            out.push((3, slot_rect(143.0, 57.0)));
            (8.0, 84.0)
        }
        ContainerMenuKind::Cartography => {
            out.push((0, slot_rect(15.0, 15.0)));
            out.push((1, slot_rect(15.0, 52.0)));
            out.push((2, slot_rect(145.0, 39.0)));
            (8.0, 84.0)
        }
        ContainerMenuKind::Merchant => {
            out.push((0, slot_rect(136.0, 37.0)));
            out.push((1, slot_rect(162.0, 37.0)));
            out.push((2, slot_rect(220.0, 37.0)));
            (108.0, 84.0)
        }
        ContainerMenuKind::Smithing => {
            out.push((0, slot_rect(8.0, 48.0)));
            out.push((1, slot_rect(26.0, 48.0)));
            out.push((2, slot_rect(44.0, 48.0)));
            out.push((3, slot_rect(98.0, 48.0)));
            (8.0, 84.0)
        }
        ContainerMenuKind::Grindstone => {
            out.push((0, slot_rect(49.0, 19.0)));
            out.push((1, slot_rect(49.0, 40.0)));
            out.push((2, slot_rect(129.0, 34.0)));
            (8.0, 84.0)
        }
        ContainerMenuKind::BrewingStand => {
            out.push((0, slot_rect(56.0, 51.0)));
            out.push((1, slot_rect(79.0, 58.0)));
            out.push((2, slot_rect(102.0, 51.0)));
            out.push((3, slot_rect(79.0, 17.0)));
            out.push((4, slot_rect(17.0, 17.0)));
            (8.0, 84.0)
        }
        ContainerMenuKind::Mount { columns } => {
            out.push((0, slot_rect(8.0, 18.0)));
            out.push((1, slot_rect(8.0, 36.0)));
            let cols = (columns as usize).min(5);
            for row in 0..3usize {
                for col in 0..cols {
                    out.push((
                        2 + row * cols + col,
                        slot_rect(80.0 + (col as f32) * 18.0, 18.0 + (row as f32) * 18.0),
                    ));
                }
            }
            (8.0, 84.0)
        }
        ContainerMenuKind::Furnace
        | ContainerMenuKind::Smoker
        | ContainerMenuKind::BlastFurnace => {
            out.push((0, slot_rect(56.0, 17.0)));
            out.push((1, slot_rect(56.0, 53.0)));
            out.push((2, slot_rect(116.0, 35.0)));
            (8.0, 84.0)
        }
        ContainerMenuKind::Player => {
            // 4 armor slots (5=helmet..8=boots)
            for (i, sidx) in (5..=8usize).enumerate() {
                out.push((sidx, slot_rect(8.0, 8.0 + (i as f32) * 18.0)));
            }
            // Offhand (45)
            out.push((45, slot_rect(77.0, 62.0)));
            // 2x2 craft grid (1..=4) + output (0)
            for row in 0..2usize {
                for col in 0..2usize {
                    out.push((
                        1 + row * 2 + col,
                        slot_rect(98.0 + (col as f32) * 18.0, 18.0 + (row as f32) * 18.0),
                    ));
                }
            }
            out.push((0, slot_rect(154.0, 28.0)));
            (8.0, 84.0)
        }
    };

    let main_base = match menu {
        ContainerMenuKind::Player => 9usize,
        ContainerMenuKind::Crafting => 10,
        ContainerMenuKind::GenericChest { rows } => (rows.clamp(1, 6) as usize) * 9,
        ContainerMenuKind::Chest | ContainerMenuKind::ShulkerBox => 27,
        ContainerMenuKind::DoubleChest => 54,
        ContainerMenuKind::Generic3x3 | ContainerMenuKind::Crafter => 9,
        ContainerMenuKind::Hopper => 5,
        ContainerMenuKind::Beacon | ContainerMenuKind::Jukebox | ContainerMenuKind::Lectern => 1,
        ContainerMenuKind::Enchantment | ContainerMenuKind::Stonecutter => 2,
        ContainerMenuKind::Smithing | ContainerMenuKind::Loom => 4,
        ContainerMenuKind::BrewingStand => 5,
        ContainerMenuKind::Anvil
        | ContainerMenuKind::Grindstone
        | ContainerMenuKind::Furnace
        | ContainerMenuKind::Smoker
        | ContainerMenuKind::BlastFurnace
        | ContainerMenuKind::Merchant
        | ContainerMenuKind::Cartography => 3,
        ContainerMenuKind::Mount { columns } => 2 + (columns as usize) * 3,
    };
    for row in 0..3usize {
        for col in 0..9usize {
            out.push((
                main_base + row * 9 + col,
                slot_rect(inv_x + (col as f32) * 18.0, inv_y + (row as f32) * 18.0),
            ));
        }
    }
    let hot_y = inv_y + 58.0;
    for col in 0..9usize {
        out.push((
            main_base + 27 + col,
            slot_rect(inv_x + (col as f32) * 18.0, hot_y),
        ));
    }
    out
}

pub fn hit_test_container_slot(
    sw: f32,
    sh: f32,
    menu: ContainerMenuKind,
    cursor: [f32; 2],
) -> Option<usize> {
    hit_test_container_slot_with_recipe_book(sw, sh, menu, false, cursor)
}

pub fn hit_test_container_slot_with_recipe_book(
    sw: f32,
    sh: f32,
    menu: ContainerMenuKind,
    recipe_book_open: bool,
    cursor: [f32; 2],
) -> Option<usize> {
    for (slot_idx, [x, y, w, h]) in
        container_slot_rects_with_recipe_book(sw, sh, menu, recipe_book_open)
    {
        if cursor[0] >= x && cursor[0] <= x + w && cursor[1] >= y && cursor[1] <= y + h {
            return Some(slot_idx);
        }
    }
    None
}

pub fn is_inside_container_panel(
    sw: f32,
    sh: f32,
    menu: ContainerMenuKind,
    cursor: [f32; 2],
) -> bool {
    is_inside_container_panel_with_recipe_book(sw, sh, menu, false, cursor)
}

pub fn is_inside_container_panel_with_recipe_book(
    sw: f32,
    sh: f32,
    menu: ContainerMenuKind,
    recipe_book_open: bool,
    cursor: [f32; 2],
) -> bool {
    let [px, py, pw, ph] = container_panel_bounds_with_recipe_book(sw, sh, menu, recipe_book_open);
    cursor[0] >= px && cursor[0] <= px + pw && cursor[1] >= py && cursor[1] <= py + ph
}

pub fn enchant_offer_rects(sw: f32, sh: f32) -> [[f32; 4]; 3] {
    let [px, py, _pw, _ph] = container_panel_bounds(sw, sh, ContainerMenuKind::Enchantment);
    let s = container_gui_scale(sw, sh, ContainerMenuKind::Enchantment);
    let ox = px + 60.0 * s;
    let ow = 108.0 * s;
    let oh = 19.0 * s;
    [
        [ox, py + 14.0 * s, ow, oh],
        [ox, py + 33.0 * s, ow, oh],
        [ox, py + 52.0 * s, ow, oh],
    ]
}

pub fn anvil_rename_box_rect(sw: f32, sh: f32) -> [f32; 4] {
    let [px, py, _pw, _ph] = container_panel_bounds(sw, sh, ContainerMenuKind::Anvil);
    let s = container_gui_scale(sw, sh, ContainerMenuKind::Anvil);
    [px + 60.0 * s, py + 20.0 * s, 110.0 * s, 16.0 * s]
}

/// Hit-tests interactive Enchanting offer buttons (`0..=2`), Anvil rename input box,
/// Beacon power buttons, and Merchant trade rows.
pub fn hit_test_container_extra(
    sw: f32,
    sh: f32,
    container: &ContainerWindowModel,
    cursor: [f32; 2],
) -> Option<ContainerExtraHit> {
    let s = container_gui_scale(sw, sh, container.menu);
    match container.menu {
        ContainerMenuKind::Enchantment => {
            for (idx, rect) in enchant_offer_rects(sw, sh).into_iter().enumerate() {
                if point_in_rect(cursor, rect) {
                    return Some(ContainerExtraHit::EnchantButton(idx));
                }
            }
            None
        }
        ContainerMenuKind::Anvil => {
            if point_in_rect(cursor, anvil_rename_box_rect(sw, sh)) {
                Some(ContainerExtraHit::AnvilRenameBox)
            } else {
                None
            }
        }
        ContainerMenuKind::Beacon => {
            let [px, py, _pw, _ph] = container_panel_bounds(sw, sh, ContainerMenuKind::Beacon);
            let buttons: &[(u32, [f32; 4])] = &[
                (0, [px + 42.0 * s, py + 42.0 * s, 22.0 * s, 22.0 * s]), // Speed
                (2, [px + 66.0 * s, py + 42.0 * s, 22.0 * s, 22.0 * s]), // Haste
                (10, [px + 42.0 * s, py + 67.0 * s, 22.0 * s, 22.0 * s]), // Resistance
                (7, [px + 66.0 * s, py + 67.0 * s, 22.0 * s, 22.0 * s]), // Jump
                (4, [px + 54.0 * s, py + 92.0 * s, 22.0 * s, 22.0 * s]), // Strength
            ];
            for &(eff, rect) in buttons {
                if point_in_rect(cursor, rect) {
                    return Some(ContainerExtraHit::BeaconPrimary(eff));
                }
            }
            if point_in_rect(cursor, [px + 155.0 * s, py + 67.0 * s, 22.0 * s, 22.0 * s]) {
                return Some(ContainerExtraHit::BeaconSecondary(9)); // Regeneration
            }
            if point_in_rect(cursor, [px + 164.0 * s, py + 107.0 * s, 22.0 * s, 22.0 * s]) {
                return Some(ContainerExtraHit::BeaconConfirm);
            }
            if point_in_rect(cursor, [px + 190.0 * s, py + 107.0 * s, 22.0 * s, 22.0 * s]) {
                return Some(ContainerExtraHit::BeaconCancel);
            }
            None
        }
        ContainerMenuKind::Merchant => {
            let [px, py, _pw, _ph] = container_panel_bounds(sw, sh, ContainerMenuKind::Merchant);
            for (i, _offer) in container.merchant_offers.iter().take(7).enumerate() {
                let row = [
                    px + 5.0 * s,
                    py + (18.0 + (i as f32) * 20.0) * s,
                    88.0 * s,
                    20.0 * s,
                ];
                if point_in_rect(cursor, row) {
                    return Some(ContainerExtraHit::SelectTrade(i));
                }
            }
            None
        }
        _ => None,
    }
}

pub fn recipe_book_toggle_rect(sw: f32, sh: f32, menu: ContainerMenuKind) -> [f32; 4] {
    recipe_book_toggle_rect_with_state(sw, sh, menu, false)
}

pub fn recipe_book_toggle_rect_with_state(
    sw: f32,
    sh: f32,
    menu: ContainerMenuKind,
    recipe_book_open: bool,
) -> [f32; 4] {
    let [px, py, _pw, _ph] =
        container_panel_bounds_with_recipe_book(sw, sh, menu, recipe_book_open);
    let s = container_gui_scale(sw, sh, menu);
    match menu {
        ContainerMenuKind::Player => [px + 104.0 * s, py + 61.0 * s, 20.0 * s, 18.0 * s],
        ContainerMenuKind::Crafting => [px + 5.0 * s, py + 34.0 * s, 20.0 * s, 18.0 * s],
        _ => [px + 20.0 * s, py + 34.0 * s, 20.0 * s, 18.0 * s],
    }
}

pub fn recipe_book_panel_bounds(sw: f32, sh: f32, menu: ContainerMenuKind) -> [f32; 4] {
    let [px, py, _pw, ph] = container_panel_bounds_with_recipe_book(sw, sh, menu, true);
    let margin = CONTAINER_VIEWPORT_MARGIN_PX;
    let gap = RECIPE_BOOK_GAP_PX;
    let avail = (px - gap - margin).max(0.0);
    let rw = RECIPE_BOOK_WIDTH_PX.min(avail);
    let rx = (px - rw - gap).max(margin);
    [rx, py, rw, ph]
}

fn recipe_book_header_rects(panel: [f32; 4]) -> ([f32; 4], [f32; 4]) {
    let [rx, ry, rw, _rh] = panel;
    let craft_w = 50.0f32.min((rw - 20.0).max(0.0));
    let craft_x = rx + rw - craft_w - 10.0;
    let search_w = 140.0f32.min((rw - craft_w - 26.0).max(40.0));
    (
        [rx + 10.0, ry + 32.0, search_w, 24.0],
        [craft_x, ry + 32.0, craft_w, 24.0],
    )
}

fn point_in_rect(p: [f32; 2], r: [f32; 4]) -> bool {
    p[0] >= r[0] && p[0] <= r[0] + r[2] && p[1] >= r[1] && p[1] <= r[1] + r[3]
}

/// Interactive actions for the Death Screen overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeathScreenAction {
    Respawn,
    TitleScreen,
}

/// Physical-pixel geometry and label for a clickable Death Screen button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeathScreenButton {
    pub rect: [f32; 4],
    pub label: &'static str,
    pub action: DeathScreenAction,
}

/// Returns physical-pixel button geometry for the Death Screen (`"Respawn"` and `"Title Screen"`),
/// matching Vanilla proportions (`200x20` logical buttons at `sh/4 + 72*u` and `sh/4 + 96*u`).
pub fn death_screen_buttons(sw: f32, sh: f32) -> [DeathScreenButton; 2] {
    let u = menu_gui_scale(sw, sh, 0);
    let cx = (sw * 0.5).floor();
    let bw = (200.0 * u).min((sw - 16.0).max(1.0));
    let bh = 20.0 * u;
    let gap = 4.0 * u;
    let bx = (cx - bw * 0.5).floor();
    let y0 = (sh * 0.25 + 72.0 * u)
        .floor()
        .min((sh - (2.0 * bh + gap + 8.0)).max(8.0));
    [
        DeathScreenButton {
            rect: [bx, y0, bw, bh],
            label: "Respawn",
            action: DeathScreenAction::Respawn,
        },
        DeathScreenButton {
            rect: [bx, y0 + bh + gap, bw, bh],
            label: "Title Screen",
            action: DeathScreenAction::TitleScreen,
        },
    ]
}

/// Pure hit-test helper for the Death Screen `"Respawn"` / `"Title Screen"` buttons.
pub fn hit_test_death_screen(sw: f32, sh: f32, cursor: [f32; 2]) -> Option<DeathScreenAction> {
    for btn in death_screen_buttons(sw, sh) {
        if point_in_rect(cursor, btn.rect) {
            return Some(btn.action);
        }
    }
    None
}

/// Shared bottom hotbar coordinate layout used by both fallback rendering and runtime sprites.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HotbarLayout {
    pub slot_px: f32,
    pub gap_px: f32,
    pub total_w: f32,
    pub bar_x: f32,
    pub bar_y: f32,
    /// Top-left X of the `182x22` `hotbar.png` sprite in physical pixels.
    pub hotbar_x: f32,
    /// Top-left Y of the `182x22` `hotbar.png` sprite in physical pixels.
    pub hotbar_y: f32,
    /// Effective GUI pixel scale of the hotbar (`48.0 / 20.0 = 2.4`).
    pub scale: f32,
    pub xp_bar_y: f32,
    pub hearts_y: f32,
}

/// Computes the physical-pixel bottom hotbar layout matching `gui_atlas.rs`.
pub fn hud_hotbar_layout(sw: f32, sh: f32) -> HotbarLayout {
    let slot_px = 44.0f32;
    let gap_px = 4.0f32;
    let total_w = 9.0 * slot_px + 8.0 * gap_px + 12.0;
    let bar_x = ((sw - total_w) * 0.5).floor();
    let bar_y = (sh - slot_px - 22.0).max(64.0);
    let xp_bar_y = bar_y - 16.0;
    let hearts_y = xp_bar_y - 22.0;
    let scale = (slot_px + gap_px) / 20.0; // 2.4 px per logical hotbar pixel
    HotbarLayout {
        slot_px,
        gap_px,
        total_w,
        bar_x,
        bar_y,
        hotbar_x: (bar_x + 2.0).floor(),
        hotbar_y: (bar_y - 4.4).floor(),
        scale,
        xp_bar_y,
        hearts_y,
    }
}

/// Physical-pixel geometry for the left-side offhand HUD slot (`hotbar_offhand_left.png`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OffhandHudSlot {
    /// Full `29x24` logical sprite rect flush against `hotbar_x`.
    pub sprite_rect: [f32; 4],
    /// Visible `22x24` logical frame rect excluding Vanilla's 7px right transparent padding.
    pub frame_rect: [f32; 4],
    /// Inner `16x16` logical item icon rect at `(hotbar_x - 26*s, hotbar_y + 3*s)`.
    pub item_rect: [f32; 4],
}

/// Returns the left-side offhand slot geometry matching Vanilla `hotbar_offhand_left` proportions
/// scaled cleanly into the active `hud_hotbar_layout` coordinate space.
pub fn offhand_slot_layout(sw: f32, sh: f32) -> OffhandHudSlot {
    let hb = hud_hotbar_layout(sw, sh);
    let s = hb.scale;
    let sprite_w = (29.0 * s).round();
    let sprite_h = (24.0 * s).round();
    let sprite_x = hb.hotbar_x - sprite_w;
    let sprite_y = (hb.hotbar_y - 1.0 * s).floor();
    let frame_w = (22.0 * s).round();
    let item_sz = (16.0 * s).round();
    let item_x = (hb.hotbar_x - 26.0 * s).floor();
    let item_y = (hb.hotbar_y + 3.0 * s).floor();
    OffhandHudSlot {
        sprite_rect: [sprite_x, sprite_y, sprite_w, sprite_h],
        frame_rect: [sprite_x, sprite_y, frame_w, sprite_h],
        item_rect: [item_x, item_y, item_sz, item_sz],
    }
}

pub fn hit_test_recipe_book(
    sw: f32,
    sh: f32,
    container: &ContainerWindowModel,
    cursor: [f32; 2],
) -> Option<RecipeBookHitAction> {
    if !RecipeBookModel::supports_menu(container.menu) {
        return None;
    }
    if point_in_rect(
        cursor,
        recipe_book_toggle_rect_with_state(sw, sh, container.menu, container.recipe_book.open),
    ) {
        return Some(RecipeBookHitAction::ToggleOpen);
    }
    if !container.recipe_book.open {
        return None;
    }
    let panel = recipe_book_panel_bounds(sw, sh, container.menu);
    let [rx, ry, rw, rh] = panel;
    if !point_in_rect(cursor, panel) {
        return None;
    }
    // Search box + Craftable toggle
    let (search_rect, craft_rect) = recipe_book_header_rects(panel);
    if point_in_rect(cursor, search_rect) {
        return Some(RecipeBookHitAction::FocusSearch);
    }
    if point_in_rect(cursor, craft_rect) {
        return Some(RecipeBookHitAction::ToggleCraftable);
    }
    // 5 Category tabs
    for tab in 0..5usize {
        let tx = rx + 10.0 + (tab as f32) * 39.5;
        if point_in_rect(cursor, [tx, ry + 62.0, 36.0, 20.0]) {
            return Some(RecipeBookHitAction::SelectTab(tab));
        }
    }
    // Pagination footer
    if point_in_rect(cursor, [rx + 12.0, ry + rh - 30.0, 62.0, 20.0]) {
        return Some(RecipeBookHitAction::PrevPage);
    }
    if point_in_rect(cursor, [rx + rw - 74.0, ry + rh - 30.0, 62.0, 20.0]) {
        return Some(RecipeBookHitAction::NextPage);
    }
    // 4x5 Recipe Grid
    let filtered = container
        .recipe_book
        .filtered_entries(container.menu, &container.slots);
    let per_page = 20usize;
    let total_pages = filtered.len().max(1).div_ceil(per_page);
    let page = container
        .recipe_book
        .page
        .min(total_pages.saturating_sub(1));
    let start = page * per_page;
    let gx = rx + 16.0;
    let gy = ry + 90.0;
    for i in 0..per_page {
        let Some(&(entry_idx, _craftable)) = filtered.get(start + i) else {
            break;
        };
        let col = i % 4;
        let row = i / 4;
        let cell_r = [
            gx + (col as f32) * 46.0,
            gy + (row as f32) * 40.0,
            38.0,
            34.0,
        ];
        if point_in_rect(cursor, cell_r) {
            return Some(RecipeBookHitAction::ClickRecipe(
                container.recipe_book.entries[entry_idx].id,
            ));
        }
    }
    None
}

pub fn is_inside_recipe_book_panel(
    sw: f32,
    sh: f32,
    container: &ContainerWindowModel,
    cursor: [f32; 2],
) -> bool {
    container.recipe_book.open
        && RecipeBookModel::supports_menu(container.menu)
        && point_in_rect(cursor, recipe_book_panel_bounds(sw, sh, container.menu))
}

/// Computes Vanilla-style `(rgba, remaining_ratio)` for a damaged item's durability bar (`green -> yellow -> red`).
pub fn durability_bar_color_and_ratio(damage: u16, max_damage: u16) -> Option<([u8; 4], f32)> {
    if damage == 0 || max_damage == 0 {
        return None;
    }
    let rem =
        ((f32::from(max_damage.saturating_sub(damage))) / f32::from(max_damage)).clamp(0.0, 1.0);
    let color = if rem >= 0.5 {
        let t = (rem - 0.5) * 2.0; // 0 = yellow, 1 = green
        let r = (250.0 - 186.0 * t).round() as u8;
        let g = (232.0 + 13.0 * t).round() as u8;
        let b = (48.0 + 28.0 * t).round() as u8;
        [r, g, b, 255]
    } else {
        let t = rem * 2.0; // 0 = red, 1 = yellow
        let r = (245.0 + 5.0 * t).round() as u8;
        let g = (48.0 + 184.0 * t).round() as u8;
        [r, g, 48, 255]
    };
    Some((color, rem))
}

fn push_slot_durability_bar(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    slot_rect: [f32; 3],
    damage: u16,
    max_damage: u16,
) {
    let Some((color, rem)) = durability_bar_color_and_ratio(damage, max_damage) else {
        return;
    };
    let (sw, sh) = screen;
    let [sx, sy, slot_size] = slot_rect;
    let bar_w = (slot_size - 10.0).max(12.0);
    let bx = sx + 5.0;
    let by = sy + slot_size - 6.0;
    push_rect_px(out, sw, sh, [bx, by, bar_w, 3.5], [10, 12, 16, 245]);
    let fill_w = (bar_w * rem).max(1.5);
    push_rect_px(out, sw, sh, [bx, by, fill_w, 2.5], color);
}

#[derive(Debug, Clone)]
pub struct F3DebugInfo {
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub sky_light: u8,
    pub block_light: u8,
    pub biome_name: String,
    pub targeted_block: Option<[i32; 3]>,
    pub targeted_block_name: String,
    pub targeted_block_props: Vec<String>,
    pub rendered_sections: usize,
    pub total_sections: usize,
    pub render_distance: u8,
    pub fov_deg: f32,
    pub vsync: bool,
    pub max_fps: u32,
    pub gui_scale: u8,
    pub server_label: String,
}

impl Default for F3DebugInfo {
    fn default() -> Self {
        Self {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            sky_light: 15,
            block_light: 0,
            biome_name: "minecraft:plains".into(),
            targeted_block: None,
            targeted_block_name: String::new(),
            targeted_block_props: Vec::new(),
            rendered_sections: 0,
            total_sections: 0,
            render_distance: 8,
            fov_deg: 75.0,
            vsync: false,
            max_fps: 260,
            gui_scale: 1,
            server_label: "MULTIPLAYER".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct HudModel {
    pub width: u32,
    pub height: u32,
    pub selected_slot: usize,
    pub hotbar_top_colors: [[u8; 4]; 9],
    pub hotbar_side_colors: [[u8; 4]; 9],
    pub inventory_slots: [UiSlotDisplay; 36],
    pub offhand_slot: UiSlotDisplay,
    pub health: f32,
    pub food: i32,
    pub air_supply: i32,
    pub head_in_water: bool,
    pub head_in_lava: bool,
    pub in_nether: bool,
    pub in_end: bool,
    pub hardcore: bool,
    pub spectator: bool,
    pub gliding: bool,
    pub advancements_open: bool,
    pub advancements: Vec<AdvancementEntryUi>,
    pub toast: Option<AdvancementToastView>,
    pub portal_intensity: f32,
    pub on_fire: bool,
    pub anim_phase: f32,
    pub armor_points: u8,
    pub xp_level: i32,
    pub xp_progress: f32,
    pub mount_jump_charge: Option<f32>,
    pub mount_hint: Option<String>,
    pub day_time_ticks: i64,
    pub hand_swing: f32,
    pub survival_physics: bool,
    pub sneaking: bool,
    pub paused: bool,
    pub inventory_open: bool,
    pub chat_open: bool,
    pub f3_open: bool,
    pub f3: F3DebugInfo,
    pub chat_input: String,
    pub tab_hint: String,
    pub fps: u32,
    pub frame_ms: f32,
    pub camera_pos: [f32; 3],
    pub chunk_count: usize,
    pub entity_count: usize,
    pub effect_badges: Vec<(String, [u8; 4])>,
    pub boss_bars: Vec<BossBarView>,
    pub scoreboard: Option<ScoreboardSidebarView>,
    pub title_overlay: Option<TitleOverlayView>,
    pub tab_list_open: bool,
    pub tab_list: TabListView,
    pub border_warning_alpha: f32,
    pub creative_open: bool,
    pub creative_tab: usize,
    pub creative_search: String,
    pub chat_lines: Vec<String>,
    pub container: ContainerWindowModel,
    pub has_real_hud_sprites: bool,
    pub has_real_buttons: bool,
    pub has_real_font: bool,
    pub textured_items: std::collections::HashSet<u32>,
}

impl Default for HudModel {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            selected_slot: 0,
            hotbar_top_colors: [[128, 128, 128, 255]; 9],
            hotbar_side_colors: [[100, 100, 100, 255]; 9],
            inventory_slots: [UiSlotDisplay::default(); 36],
            offhand_slot: UiSlotDisplay::default(),
            health: 20.0,
            food: 20,
            air_supply: 300,
            head_in_water: false,
            head_in_lava: false,
            in_nether: false,
            in_end: false,
            hardcore: false,
            spectator: false,
            gliding: false,
            advancements_open: false,
            advancements: Vec::new(),
            toast: None,
            portal_intensity: 0.0,
            on_fire: false,
            anim_phase: 0.0,
            armor_points: 0,
            xp_level: 0,
            xp_progress: 0.0,
            mount_jump_charge: None,
            mount_hint: None,
            day_time_ticks: 1000,
            hand_swing: 0.0,
            survival_physics: true,
            sneaking: false,
            paused: false,
            inventory_open: false,
            chat_open: false,
            f3_open: false,
            f3: F3DebugInfo::default(),
            chat_input: String::new(),
            tab_hint: String::new(),
            fps: 0,
            frame_ms: 0.0,
            camera_pos: [8.0, -56.0, 8.0],
            chunk_count: 0,
            entity_count: 0,
            effect_badges: Vec::new(),
            boss_bars: Vec::new(),
            scoreboard: None,
            title_overlay: None,
            tab_list_open: false,
            tab_list: TabListView::default(),
            border_warning_alpha: 0.0,
            creative_open: false,
            creative_tab: 0,
            creative_search: String::new(),
            chat_lines: Vec::new(),
            container: ContainerWindowModel::default(),
            has_real_hud_sprites: false,
            has_real_buttons: false,
            has_real_font: false,
            textured_items: std::collections::HashSet::new(),
        }
    }
}

fn day_phase_label(day_ticks: i64) -> &'static str {
    let t = day_ticks.rem_euclid(24_000);
    if t < 4_500 {
        "MORNING"
    } else if t < 11_500 {
        "NOON"
    } else if t < 13_800 {
        "SUNSET"
    } else if t < 22_200 {
        "NIGHT"
    } else {
        "DAWN"
    }
}

/// Builds all 2D UI triangles (Telemetry + Crosshair + Hearts + Hunger + Hotbar w/ Stack Counts +
/// Held Item Banner + Chat Feed + Interactive `T` Chat Bar + `E` Inventory/Crafting + Death/Pause Menus).
/// Layered 2D HUD geometry interleaved with runtime textured item sprites so stack counts,
/// durability bars, tooltips, carried items, and death/pause overlays always render on top.
#[derive(Debug, Clone, Default)]
pub struct HudUiLayers {
    /// Underlay HUD chrome, untextured hotbar fallbacks, and bars rendered beneath hotbar item sprites.
    pub hotbar_base: Vec<UiVertex>,
    /// Hotbar glints/counts/durability, chat, F3, container panel, and recessed slot bevels.
    pub container_base: Vec<UiVertex>,
    /// Container glints/counts/durability, Recipe Book, and untextured carried item fallback.
    pub container_fg: Vec<UiVertex>,
    /// Carried item count/durability, hover tooltips, Death Screen, and Pause Menu.
    pub overlay: Vec<UiVertex>,
}

pub fn build_full_ui_vertices(m: &HudModel) -> Vec<UiVertex> {
    let layers = build_full_ui_vertices_layered(m);
    let total = layers.hotbar_base.len()
        + layers.container_base.len()
        + layers.container_fg.len()
        + layers.overlay.len();
    let mut out = Vec::with_capacity(total);
    out.extend(layers.hotbar_base);
    out.extend(layers.container_base);
    out.extend(layers.container_fg);
    out.extend(layers.overlay);
    out
}

pub fn build_full_ui_vertices_layered(m: &HudModel) -> HudUiLayers {
    let sw = m.width.max(1) as f32;
    let sh = m.height.max(1) as f32;
    let mut out = Vec::with_capacity(4096);
    let mut hotbar_fg = Vec::new();
    let mut container_base_layer = Vec::new();
    let mut container_fg_layer = Vec::new();
    let mut tooltip_layer = Vec::new();
    let mut carried_overlay = Vec::new();

    // 0. Underwater / Lava Screen Tint & Animated On-Fire Screen Overlay
    if m.head_in_lava {
        push_rect_px(&mut out, sw, sh, [0.0, 0.0, sw, sh], [214, 58, 12, 118]);
    } else if m.head_in_water {
        push_rect_px(&mut out, sw, sh, [0.0, 0.0, sw, sh], [24, 78, 178, 58]);
    }
    if m.portal_intensity > 0.01 {
        let k = m.portal_intensity.clamp(0.0, 1.0);
        let base_alpha = (k * 124.0) as u8;
        push_rect_px(
            &mut out,
            sw,
            sh,
            [0.0, 0.0, sw, sh],
            [132, 24, 214, base_alpha],
        );
        // Swirling translucent purple wave bands simulating Nether portal warp transition.
        let band_h = (sh / 8.0).max(24.0);
        for i in 0..8 {
            let wave = (m.anim_phase * 5.2 + i as f32 * 0.9).sin();
            let a = ((k * (42.0 + wave.abs() * 52.0)).clamp(0.0, 130.0)) as u8;
            let shift = wave * 28.0;
            push_rect_px(
                &mut out,
                sw,
                sh,
                [
                    shift.max(0.0) - 24.0,
                    i as f32 * band_h,
                    sw + 48.0,
                    band_h * 0.65,
                ],
                [198, 76, 255, a],
            );
        }
    }
    if m.effect_badges
        .iter()
        .any(|(lbl, _)| lbl.starts_with("DARKNESS"))
    {
        let pulse = (m.anim_phase * 1.4).sin() * 0.5 + 0.5;
        let alpha = (90.0 + pulse * 135.0) as u8;
        push_rect_px(&mut out, sw, sh, [0.0, 0.0, sw, sh], [4, 4, 10, alpha]);
    }
    if m.on_fire {
        let col_w = (sw / 12.0).max(40.0);
        for i in 0..12 {
            let phase = m.anim_phase * 9.0 + (i as f32) * 1.1;
            let bob = phase.sin() * 18.0 + (phase * 1.7).cos() * 10.0;
            let flame_h = (sh * 0.19 + bob).max(42.0);
            let fx = (i as f32) * col_w;
            push_rect_px(
                &mut out,
                sw,
                sh,
                [fx, sh - flame_h, col_w + 2.0, flame_h],
                [248, 112, 18, 136],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [
                    fx + col_w * 0.18,
                    sh - flame_h * 0.62,
                    col_w * 0.64,
                    flame_h * 0.62,
                ],
                [255, 214, 52, 152],
            );
        }
    }

    // 1. Top-Left Crisp Telemetry or Full Vanilla-Style F3 Debug Screen
    if m.f3_open {
        let bx = m.camera_pos[0].floor() as i32;
        let by = m.camera_pos[1].floor() as i32;
        let bz = m.camera_pos[2].floor() as i32;
        let cx_ch = bx.div_euclid(16);
        let cy_ch = by.div_euclid(16);
        let cz_ch = bz.div_euclid(16);
        let rx = bx.rem_euclid(16);
        let ry = by.rem_euclid(16);
        let rz = bz.rem_euclid(16);
        let yaw_norm = ((m.f3.yaw_deg % 360.0) + 540.0) % 360.0 - 180.0;
        let facing = if (-45.0..45.0).contains(&yaw_norm) {
            "SOUTH (+Z)"
        } else if (45.0..135.0).contains(&yaw_norm) {
            "WEST (-X)"
        } else if (-135.0..-45.0).contains(&yaw_norm) {
            "EAST (+X)"
        } else {
            "NORTH (-Z)"
        };
        let fps_cap = if m.f3.max_fps >= 260 {
            "INF".to_string()
        } else {
            m.f3.max_fps.to_string()
        };
        let day_num = m.day_time_ticks.div_euclid(24_000);
        let day_ticks = m.day_time_ticks.rem_euclid(24_000);
        let left_lines = [
            format!("SOLARA-RUST 26.4.1 (PROTOCOL 779 / {})", m.f3.server_label),
            format!(
                "{} FPS ({:.2} MS) | VSYNC: {} | CAP: {}",
                m.fps,
                m.frame_ms,
                if m.f3.vsync { "ON" } else { "OFF" },
                fps_cap
            ),
            format!(
                "C: {}/{} SECTIONS | CHUNKS: {} | E: {}",
                m.f3.rendered_sections, m.f3.total_sections, m.chunk_count, m.entity_count
            ),
            format!(
                "XYZ: {:.3} / {:.3} / {:.3}",
                m.camera_pos[0], m.camera_pos[1], m.camera_pos[2]
            ),
            format!("BLOCK: {} {} {} [{} {} {}]", bx, by, bz, rx, ry, rz),
            format!("CHUNK: {} {} {}", cx_ch, cy_ch, cz_ch),
            format!(
                "FACING: {} ({:.1} / {:.1})",
                facing, yaw_norm, m.f3.pitch_deg
            ),
            format!(
                "LIGHT: {} ({} SKY, {} BLOCK) | BIOME: {}",
                m.f3.sky_light.max(m.f3.block_light),
                m.f3.sky_light,
                m.f3.block_light,
                m.f3.biome_name.to_ascii_uppercase()
            ),
            format!(
                "DAY {} ({} {}) | MODE: {}",
                day_num,
                day_phase_label(m.day_time_ticks),
                day_ticks,
                if m.survival_physics {
                    "SURVIVAL"
                } else {
                    "FLY"
                }
            ),
        ];
        for (i, line) in left_lines.iter().enumerate() {
            let ly = 8.0 + (i as f32) * 18.0;
            let lw = (line.len() as f32 * 8.4 + 12.0).min(sw * 0.56);
            push_rect_px(
                &mut out,
                sw,
                sh,
                [6.0, ly - 2.0, lw, 16.0],
                [12, 16, 22, 178],
            );
            push_text_px(
                &mut out,
                (sw, sh),
                (12.0, ly + 1.0),
                1.4,
                line,
                if i == 0 {
                    [112, 242, 176, 255]
                } else {
                    [236, 242, 252, 255]
                },
            );
        }

        let mut right_lines = vec![
            format!(
                "RUST NATIVE WGPU | {}-{}",
                std::env::consts::OS.to_ascii_uppercase(),
                std::env::consts::ARCH.to_ascii_uppercase()
            ),
            format!(
                "DISPLAY: {}X{} | FOV: {:.0} | RD: {} | GUI: {}X",
                m.width, m.height, m.f3.fov_deg, m.f3.render_distance, m.f3.gui_scale
            ),
            format!(
                "ENV: {} | AIR: {}/300 | FIRE: {}",
                if m.head_in_lava {
                    "LAVA"
                } else if m.head_in_water {
                    "WATER"
                } else {
                    "AIR"
                },
                m.air_supply,
                if m.on_fire { "YES" } else { "NO" }
            ),
        ];
        if let Some(tb) = m.f3.targeted_block {
            right_lines.push(format!("TARGETED BLOCK: {}, {}, {}", tb[0], tb[1], tb[2]));
            if !m.f3.targeted_block_name.is_empty() {
                right_lines.push(m.f3.targeted_block_name.to_ascii_uppercase());
            }
            for prop in m.f3.targeted_block_props.iter().take(6) {
                right_lines.push(prop.to_ascii_uppercase());
            }
        }
        for (i, line) in right_lines.iter().enumerate() {
            let ly = 8.0 + (i as f32) * 18.0;
            let lw = (line.len() as f32 * 8.4 + 12.0).min(sw * 0.44);
            let rx_pos = (sw - lw - 6.0).max(sw * 0.52);
            push_rect_px(
                &mut out,
                sw,
                sh,
                [rx_pos, ly - 2.0, lw, 16.0],
                [12, 16, 22, 178],
            );
            push_text_px(
                &mut out,
                (sw, sh),
                (rx_pos + 6.0, ly + 1.0),
                1.4,
                line,
                if i == 0 {
                    [112, 242, 176, 255]
                } else {
                    [226, 236, 250, 255]
                },
            );
        }
    } else {
        push_rect_px(
            &mut out,
            sw,
            sh,
            [10.0, 10.0, 520.0, 60.0],
            [14, 16, 22, 172],
        );
        push_text_px(
            &mut out,
            (sw, sh),
            (18.0, 16.0),
            2.0,
            &format!(
                "SOLARA 26.4.1 | {} FPS ({:.1} MS) | {}",
                m.fps,
                m.frame_ms,
                day_phase_label(m.day_time_ticks)
            ),
            [255, 222, 148, 255],
        );
        push_text_px(
            &mut out,
            (sw, sh),
            (18.0, 34.0),
            1.8,
            &format!(
                "XYZ {:.0} {:.0} {:.0} | CHUNKS {} | ENT {} | {}",
                m.camera_pos[0],
                m.camera_pos[1],
                m.camera_pos[2],
                m.chunk_count,
                m.entity_count,
                if m.survival_physics {
                    if m.sneaking {
                        "SURVIVAL [CROUCH]"
                    } else {
                        "SURVIVAL"
                    }
                } else {
                    "FLY"
                }
            ),
            [228, 235, 248, 255],
        );
        push_text_px(
            &mut out,
            (sw, sh),
            (18.0, 52.0),
            1.5,
            "[F3] DEBUG  [E] INV  [T] CHAT  [F] WALK/FLY  [ESC] MENU",
            [176, 192, 218, 235],
        );
    }

    // 1a. Top-Center Boss Bars (Wither, Ender Dragon, Raids)
    for (b_idx, bar) in m.boss_bars.iter().take(4).enumerate() {
        let bw = 364.0f32.min(sw - 64.0);
        let bh = 10.0f32;
        let bx = ((sw - bw) * 0.5).floor();
        let by = 22.0 + (b_idx as f32) * 32.0;
        let title_x = bx + (bw - (bar.title.len() as f32) * 9.0) * 0.5;
        push_text_px(
            &mut out,
            (sw, sh),
            (title_x.max(bx), by - 14.0),
            1.65,
            &bar.title,
            [246, 240, 255, 255],
        );
        push_rect_px(
            &mut out,
            sw,
            sh,
            [bx - 2.0, by - 2.0, bw + 4.0, bh + 4.0],
            [18, 12, 22, 225],
        );
        push_rect_px(&mut out, sw, sh, [bx, by, bw, bh], [48, 36, 56, 220]);
        let fill = bw * bar.progress.clamp(0.0, 1.0);
        if fill > 0.5 {
            push_rect_px(&mut out, sw, sh, [bx, by, fill, bh], bar.color);
        }
        if bar.notches > 0 {
            for n in 1..bar.notches {
                let nx = bx + bw * (f32::from(n) / f32::from(bar.notches));
                push_rect_px(&mut out, sw, sh, [nx, by, 2.0, bh], [18, 12, 22, 220]);
            }
        }
    }

    // 1b. Top-Right Active Status Potion Effect Badges
    for (idx, (label, accent)) in m.effect_badges.iter().take(6).enumerate() {
        let bx = (sw - 176.0).max(540.0);
        let by = 12.0 + (idx as f32) * 26.0;
        push_rect_px(&mut out, sw, sh, [bx, by, 164.0, 22.0], [16, 20, 28, 205]);
        push_rect_px(&mut out, sw, sh, [bx, by, 5.0, 22.0], *accent);
        push_text_px(
            &mut out,
            (sw, sh),
            (bx + 12.0, by + 5.0),
            1.6,
            label,
            [242, 246, 255, 250],
        );
    }

    // 1c. World Border crimson edge warning tint
    if m.border_warning_alpha > 0.01 {
        let a = (m.border_warning_alpha.clamp(0.0, 0.55) * 255.0) as u8;
        let edge = 28.0;
        let col = [214, 34, 34, a];
        push_rect_px(&mut out, sw, sh, [0.0, 0.0, sw, edge], col);
        push_rect_px(&mut out, sw, sh, [0.0, sh - edge, sw, edge], col);
        push_rect_px(&mut out, sw, sh, [0.0, edge, edge, sh - edge * 2.0], col);
        push_rect_px(
            &mut out,
            sw,
            sh,
            [sw - edge, edge, edge, sh - edge * 2.0],
            col,
        );
    }

    // 1d. Right-side Scoreboard Sidebar
    if let Some(sb) = &m.scoreboard {
        let rows = sb.entries.len().min(15);
        let row_h = 18.0;
        let pw = 196.0f32.min(sw * 0.28);
        let ph = 24.0 + (rows as f32) * row_h + 6.0;
        let px = sw - pw - 10.0;
        let py = ((sh - ph) * 0.5).max(160.0);
        push_rect_px(&mut out, sw, sh, [px, py, pw, ph], [16, 18, 26, 165]);
        push_text_px(
            &mut out,
            (sw, sh),
            (px + 8.0, py + 6.0),
            1.6,
            &sb.title,
            [255, 224, 96, 255],
        );
        for (i, (name, score)) in sb.entries.iter().take(15).enumerate() {
            let ry = py + 24.0 + (i as f32) * row_h;
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 8.0, ry + 3.0),
                1.4,
                name,
                [238, 240, 246, 245],
            );
            let s_txt = score.to_string();
            let sx = px + pw - 8.0 - (s_txt.len() as f32) * 8.4;
            push_text_px(
                &mut out,
                (sw, sh),
                (sx.max(px + 8.0), ry + 3.0),
                1.4,
                &s_txt,
                [252, 92, 92, 255],
            );
        }
    }

    // 1e. Center Title / Subtitle / Action Bar overlay
    if let Some(t) = &m.title_overlay {
        let a = (t.alpha.clamp(0.0, 1.0) * 255.0) as u8;
        if a > 4 {
            if !t.title.is_empty() {
                let scale = 3.2;
                let tx = (sw - (t.title.len() as f32) * 6.0 * scale) * 0.5;
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (tx.max(16.0), sh * 0.36),
                    scale,
                    &t.title,
                    [255, 255, 255, a],
                );
            }
            if !t.subtitle.is_empty() {
                let scale = 2.0;
                let tx = (sw - (t.subtitle.len() as f32) * 6.0 * scale) * 0.5;
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (tx.max(16.0), sh * 0.44),
                    scale,
                    &t.subtitle,
                    [224, 230, 242, a],
                );
            }
            if !t.action_bar.is_empty() {
                let scale = 1.65;
                let tx = (sw - (t.action_bar.len() as f32) * 6.0 * scale) * 0.5;
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (tx.max(16.0), sh - 122.0),
                    scale,
                    &t.action_bar,
                    [250, 244, 212, a],
                );
            }
        }
    }

    // 1f. Tab List overlay (player list, header, footer, team colors & ping)
    if m.tab_list_open {
        let rows = m.tab_list.players.len().clamp(1, 16);
        let pw = 420.0f32.min(sw - 64.0);
        let ph = 60.0 + (rows as f32) * 20.0 + 28.0;
        let px = (sw - pw) * 0.5;
        let py = 48.0;
        push_rect_px(&mut out, sw, sh, [px, py, pw, ph], [14, 16, 24, 215]);
        if !m.tab_list.header.is_empty() {
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 14.0, py + 10.0),
                1.6,
                &m.tab_list.header,
                [122, 224, 255, 255],
            );
        }
        for (i, (name, ping, team_col)) in m.tab_list.players.iter().take(16).enumerate() {
            let ry = py + 38.0 + (i as f32) * 20.0;
            push_rect_px(
                &mut out,
                sw,
                sh,
                [px + 10.0, ry, pw - 20.0, 17.0],
                [34, 38, 52, 185],
            );
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 16.0, ry + 3.0),
                1.4,
                name,
                team_col.unwrap_or([242, 246, 255, 255]),
            );
            let p_txt = format!("{ping}MS");
            push_text_px(
                &mut out,
                (sw, sh),
                (px + pw - 68.0, ry + 3.0),
                1.35,
                &p_txt,
                [132, 244, 148, 245],
            );
        }
        if !m.tab_list.footer.is_empty() {
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 14.0, py + ph - 22.0),
                1.45,
                &m.tab_list.footer,
                [198, 206, 224, 245],
            );
        }
    }

    // 1g. Creative Inventory Tab Bar Header (when creative_open is true)
    if m.creative_open {
        let pw = 468.0f32.min(sw - 40.0);
        let px = (sw - pw) * 0.5;
        let py = (sh - 340.0).max(52.0) * 0.5;
        push_rect_px(&mut out, sw, sh, [px, py, pw, 320.0], [28, 32, 42, 232]);
        let tabs = [
            "BUILD", "REDSTN", "TOOLS", "COMBAT", "FOOD", "INGR", "EGGS", "SEARCH",
        ];
        let tw = pw / tabs.len() as f32;
        for (i, label) in tabs.iter().enumerate() {
            let bg = if i == m.creative_tab {
                [72, 118, 178, 245]
            } else {
                [44, 48, 60, 225]
            };
            push_rect_px(
                &mut out,
                sw,
                sh,
                [px + i as f32 * tw + 1.0, py, tw - 2.0, 26.0],
                bg,
            );
            push_text_px(
                &mut out,
                (sw, sh),
                (px + i as f32 * tw + 5.0, py + 8.0),
                1.15,
                label,
                [245, 248, 255, 255],
            );
        }
        let search_txt = format!("SEARCH: {}", m.creative_search);
        push_rect_px(
            &mut out,
            sw,
            sh,
            [px + 12.0, py + 34.0, pw - 24.0, 22.0],
            [16, 18, 24, 235],
        );
        push_text_px(
            &mut out,
            (sw, sh),
            (px + 18.0, py + 40.0),
            1.4,
            &search_txt,
            [236, 242, 255, 255],
        );
    }

    // 1c. Top-Right Advancement Toast Popup
    if let Some(toast) = &m.toast {
        let tw = 276.0f32;
        let th = 46.0f32;
        let tx = (sw - tw - 16.0).max(16.0);
        let ty = 16.0;
        push_rect_px(
            &mut out,
            sw,
            sh,
            [tx - 2.0, ty - 2.0, tw + 4.0, th + 4.0],
            [238, 194, 62, 240],
        );
        push_rect_px(&mut out, sw, sh, [tx, ty, tw, th], [26, 28, 36, 242]);
        push_text_px(
            &mut out,
            (sw, sh),
            (tx + 12.0, ty + 8.0),
            1.5,
            &toast.title,
            [255, 218, 72, 255],
        );
        push_text_px(
            &mut out,
            (sw, sh),
            (tx + 12.0, ty + 25.0),
            1.45,
            &toast.subtitle,
            [242, 246, 255, 255],
        );
    }

    // 1d. Advancements Modal Panel (`L` toggle)
    if m.advancements_open {
        let pw = 460.0f32.min(sw - 32.0);
        let ph = 320.0f32.min(sh - 48.0);
        let px = ((sw - pw) * 0.5).floor();
        let py = ((sh - ph) * 0.5).floor();
        push_rect_px(
            &mut out,
            sw,
            sh,
            [px - 3.0, py - 3.0, pw + 6.0, ph + 6.0],
            [18, 20, 28, 235],
        );
        push_rect_px(&mut out, sw, sh, [px, py, pw, ph], [44, 48, 60, 242]);
        push_text_px(
            &mut out,
            (sw, sh),
            (px + 18.0, py + 14.0),
            2.0,
            "ADVANCEMENTS  [L]",
            [248, 230, 146, 255],
        );
        for (idx, adv) in m.advancements.iter().take(10).enumerate() {
            let ay = py + 48.0 + (idx as f32) * 24.0;
            let badge = if adv.done {
                [74, 214, 108, 255]
            } else {
                [92, 98, 114, 220]
            };
            push_rect_px(&mut out, sw, sh, [px + 18.0, ay, 14.0, 14.0], badge);
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 40.0, ay + 1.0),
                1.5,
                &adv.title,
                if adv.done {
                    [244, 255, 244, 255]
                } else {
                    [176, 182, 198, 220]
                },
            );
        }
    }

    // 1e. Spectator Mode HUD hint
    if m.spectator {
        push_text_px(
            &mut out,
            (sw, sh),
            (sw * 0.5 - 88.0, sh - 78.0),
            1.7,
            "SPECTATOR MODE",
            [188, 218, 255, 240],
        );
    }

    // 2. Center Crosshair (when playing actively)
    let cx = (sw * 0.5).floor();
    let cy = (sh * 0.5).floor();
    let modal_open =
        m.paused || m.inventory_open || m.container.open || m.chat_open || m.health <= 0.0;
    if !modal_open {
        if !m.has_real_hud_sprites {
            push_rect_px(
                &mut out,
                sw,
                sh,
                [cx - 9.0, cy - 2.0, 18.0, 4.0],
                [20, 20, 24, 180],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [cx - 2.0, cy - 9.0, 4.0, 18.0],
                [20, 20, 24, 180],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [cx - 8.0, cy - 1.0, 16.0, 2.0],
                [245, 248, 255, 235],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [cx - 1.0, cy - 8.0, 2.0, 16.0],
                [245, 248, 255, 235],
            );
        }

        // First-Person Right-Hand / Held Block-Item View (never clips into walls!)
        let swing_arc = (m.hand_swing * std::f32::consts::PI).sin();
        let hx = sw - 185.0 - swing_arc * 52.0;
        let hy = sh - 148.0 + swing_arc * 34.0;
        let sel_disp = m.inventory_slots[m.selected_slot.min(8)];
        if sel_disp.count > 0 {
            push_rect_px(
                &mut out,
                sw,
                sh,
                [hx, hy, 108.0, 28.0],
                [
                    sel_disp.top_color[0],
                    sel_disp.top_color[1],
                    sel_disp.top_color[2],
                    255,
                ],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [hx, hy + 28.0, 54.0, 96.0],
                [
                    sel_disp.side_color[0],
                    sel_disp.side_color[1],
                    sel_disp.side_color[2],
                    255,
                ],
            );
            let dark = [
                ((u16::from(sel_disp.side_color[0]) * 3) / 4) as u8,
                ((u16::from(sel_disp.side_color[1]) * 3) / 4) as u8,
                ((u16::from(sel_disp.side_color[2]) * 3) / 4) as u8,
                255,
            ];
            push_rect_px(&mut out, sw, sh, [hx + 54.0, hy + 28.0, 54.0, 96.0], dark);
        } else {
            // Bare right arm
            push_rect_px(
                &mut out,
                sw,
                sh,
                [hx + 24.0, hy + 10.0, 68.0, 22.0],
                [228, 182, 148, 255],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [hx + 24.0, hy + 32.0, 68.0, 118.0],
                [198, 152, 122, 255],
            );
        }
    }

    // 3. Bottom 9-Slot Hotbar + 10 Survival Hearts + 10 Hunger Icons + Stack Counts
    let hb = hud_hotbar_layout(sw, sh);
    let slot_px = hb.slot_px;
    let gap_px = hb.gap_px;
    let total_w = hb.total_w;
    let bar_x = hb.bar_x;
    let bar_y = hb.bar_y;

    let hp_half_units = m.health.clamp(0.0, 20.0).ceil() as i32;
    let xp_bar_y = hb.xp_bar_y;
    let hearts_y = hb.hearts_y;

    // 10 Authentic Pixel-Art Armor Chestplate Icons (when wearing armor!)
    if m.armor_points > 0 && !m.has_real_hud_sprites {
        let armor_y = hearts_y - 20.0;
        let ap = i32::from(m.armor_points.min(20));
        for a in 0..10i32 {
            let ax = bar_x + (a as f32) * 18.0;
            let thresh = (a + 1) * 2;
            let fill = if ap >= thresh {
                2u8
            } else if ap == thresh - 1 {
                1u8
            } else {
                0u8
            };
            push_mc_armor_icon(&mut out, (sw, sh), ax, armor_y, 2.0, fill);
        }
    }

    // Mount Jump Charge Bar (replaces XP bar while riding Horse/Donkey/Mule) or Classic Framed XP Bar
    if let Some(jump_charge) = m.mount_jump_charge {
        push_rect_px(
            &mut out,
            sw,
            sh,
            [bar_x - 2.0, xp_bar_y - 2.0, total_w + 4.0, 10.0],
            [0, 0, 0, 235],
        );
        push_rect_px(
            &mut out,
            sw,
            sh,
            [bar_x, xp_bar_y, total_w, 6.0],
            [40, 42, 48, 225],
        );
        let clamped = jump_charge.clamp(0.0, 1.0);
        let fill_w = (total_w * clamped).floor();
        if fill_w > 0.0 {
            let color = if clamped >= 0.85 {
                [246, 206, 62, 255]
            } else {
                [92, 232, 168, 255]
            };
            push_rect_px(&mut out, sw, sh, [bar_x, xp_bar_y, fill_w, 6.0], color);
        }
    } else {
        if !m.has_real_hud_sprites {
            push_rect_px(
                &mut out,
                sw,
                sh,
                [bar_x - 2.0, xp_bar_y - 2.0, total_w + 4.0, 10.0],
                [0, 0, 0, 235],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [bar_x, xp_bar_y, total_w, 6.0],
                [28, 42, 22, 230],
            );
            let fill_w = (total_w * m.xp_progress.clamp(0.0, 1.0)).floor();
            if fill_w > 0.0 {
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [bar_x, xp_bar_y, fill_w, 4.0],
                    [128, 255, 64, 255],
                );
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [bar_x, xp_bar_y + 4.0, fill_w, 2.0],
                    [76, 178, 32, 255],
                );
            }
        }
        if m.xp_level > 0 {
            let lvl_str = m.xp_level.to_string();
            let ly = xp_bar_y - 12.0;
            // Classic MC crisp black 4-way outline around green XP level number
            for (ox, oy) in [(-2.0, 0.0), (2.0, 0.0), (0.0, -2.0), (0.0, 2.0)] {
                push_text_centered_px(
                    &mut out,
                    (sw, sh),
                    cx + ox,
                    ly + oy,
                    2.0,
                    &lvl_str,
                    [0, 0, 0, 255],
                );
            }
            push_text_centered_px(
                &mut out,
                (sw, sh),
                cx,
                ly,
                2.0,
                &lvl_str,
                [128, 255, 32, 255],
            );
        }
    }
    if let Some(ref hint) = m.mount_hint {
        push_text_centered_px(
            &mut out,
            (sw, sh),
            cx,
            xp_bar_y - 38.0,
            1.6,
            hint,
            [236, 246, 255, 245],
        );
    }
    let hearts_y = xp_bar_y - 22.0;
    if !m.has_real_hud_sprites {
        for h in 0..10i32 {
            let hx = bar_x + (h as f32) * 18.0;
            let full_thresh = (h + 1) * 2;
            let fill = if hp_half_units >= full_thresh {
                2u8
            } else if hp_half_units == full_thresh - 1 {
                1u8
            } else {
                0u8
            };
            push_mc_heart_icon(&mut out, (sw, sh), hx, hearts_y, 2.0, fill, m.hardcore);
        }

        let food_units = m.food.clamp(0, 20);
        for f in 0..10i32 {
            let fx = (bar_x + total_w - 18.0) - (f as f32) * 18.0;
            let full_thresh = (f + 1) * 2;
            let fill = if food_units >= full_thresh {
                2u8
            } else if food_units == full_thresh - 1 {
                1u8
            } else {
                0u8
            };
            push_mc_food_icon(&mut out, (sw, sh), fx, hearts_y, 2.0, fill);
        }

        // 10 Pixel-Art Oxygen Air Bubbles above Hunger Bar when submerged or recovering air
        if m.head_in_water || m.air_supply < 300 {
            let air_y = hearts_y - 20.0;
            let bubbles = (m.air_supply.clamp(0, 300) * 10 + 299) / 300;
            for b in 0..10i32 {
                let bx = (bar_x + total_w - 18.0) - (b as f32) * 18.0;
                push_mc_bubble_icon(&mut out, (sw, sh), bx, air_y, 2.0, b < bubbles);
            }
        }
    }

    let sel = m.selected_slot.min(8);
    let held_disp = m.inventory_slots[sel];
    let held_label = held_disp.custom_name_str().unwrap_or(held_disp.label);
    if !held_label.is_empty() {
        let label_col = if held_disp.enchanted {
            [175, 224, 255, 255]
        } else {
            [255, 255, 255, 245]
        };
        let has_extra_row = m.armor_points > 0 || m.head_in_water || m.air_supply < 300;
        let held_y = if has_extra_row {
            hearts_y - 38.0
        } else {
            hearts_y - 22.0
        };
        push_text_centered_px(&mut out, (sw, sh), cx, held_y, 1.7, held_label, label_col);
    }

    // Classic Minecraft beveled stone hotbar frame (skipped when real hotbar.png sprite is active)
    if !m.has_real_hud_sprites {
        push_rect_px(
            &mut out,
            sw,
            sh,
            [bar_x - 2.0, bar_y - 6.0, total_w + 4.0, slot_px + 12.0],
            [0, 0, 0, 215],
        );
        push_rect_px(
            &mut out,
            sw,
            sh,
            [bar_x, bar_y - 4.0, total_w, slot_px + 8.0],
            [20, 41, 55, 210],
        );
    }

    for i in 0..9usize {
        let sx = bar_x + 6.0 + (i as f32) * (slot_px + gap_px);
        let sy = bar_y;

        if !m.has_real_hud_sprites {
            // Recessed MC slot border (dark top-left, light bottom-right)
            push_rect_px(
                &mut out,
                sw,
                sh,
                [sx - 2.0, sy - 2.0, slot_px + 4.0, slot_px + 4.0],
                [24, 24, 28, 225],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [sx, sy, slot_px, slot_px],
                [31, 52, 68, 198],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [sx, sy + slot_px - 2.0, slot_px, 2.0],
                [100, 144, 162, 150],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [sx + slot_px - 2.0, sy, 2.0, slot_px],
                [100, 144, 162, 150],
            );
            if i == sel {
                // Amber hotbar selection ring
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx - 4.0, sy - 4.0, slot_px + 8.0, 2.0],
                    [255, 229, 158, 255],
                );
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx - 4.0, sy + slot_px + 2.0, slot_px + 8.0, 2.0],
                    [244, 184, 98, 255],
                );
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx - 4.0, sy - 2.0, 2.0, slot_px + 4.0],
                    [255, 229, 158, 255],
                );
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx + slot_px + 2.0, sy - 2.0, 2.0, slot_px + 4.0],
                    [244, 184, 98, 255],
                );
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx - 2.0, sy - 2.0, slot_px + 4.0, 2.0],
                    [160, 160, 166, 255],
                );
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx - 2.0, sy + slot_px, slot_px + 4.0, 2.0],
                    [110, 110, 116, 255],
                );
            }
        }

        let slot_disp = m.inventory_slots[i];
        let (top_c, side_c, draw_icon) = if slot_disp.count > 0 {
            (slot_disp.top_color, slot_disp.side_color, true)
        } else if !m.survival_physics {
            (m.hotbar_top_colors[i], m.hotbar_side_colors[i], true)
        } else {
            ([0; 4], [0; 4], false)
        };

        if draw_icon {
            let has_tex = slot_disp.count > 0
                && slot_disp.item_id > 0
                && m.textured_items.contains(&slot_disp.item_id);
            if !has_tex {
                let shaded_side = [
                    ((u16::from(side_c[0]) * 4) / 5) as u8,
                    ((u16::from(side_c[1]) * 4) / 5) as u8,
                    ((u16::from(side_c[2]) * 4) / 5) as u8,
                    255,
                ];
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx + 8.0, sy + 8.0, slot_px - 16.0, 10.0],
                    [top_c[0], top_c[1], top_c[2], 255],
                );
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx + 8.0, sy + 18.0, slot_px - 16.0, slot_px - 26.0],
                    shaded_side,
                );
            }
            if slot_disp.enchanted {
                push_slot_enchant_glint(
                    &mut hotbar_fg,
                    (sw, sh),
                    [sx + 6.0, sy + 6.0, slot_px - 12.0, slot_px - 12.0],
                    m.container.glint_time + (i as f32) * 0.35,
                );
            }
            if slot_disp.count > 1 {
                let cnt_txt = slot_disp.count.to_string();
                let tx = sx + slot_px - (cnt_txt.len() as f32) * 9.0 - 3.0;
                push_text_px(
                    &mut hotbar_fg,
                    (sw, sh),
                    (tx, sy + slot_px - 13.0),
                    1.5,
                    &cnt_txt,
                    [255, 255, 255, 255],
                );
            }
            push_slot_durability_bar(
                &mut hotbar_fg,
                (sw, sh),
                [sx, sy, slot_px],
                slot_disp.damage,
                slot_disp.max_damage,
            );
        }
    }

    // Left-side offhand HUD slot (`hotbar_offhand_left.png` sprite or fallback beveled frame)
    if m.offhand_slot.count > 0 && m.offhand_slot.item_id > 0 {
        let off = offhand_slot_layout(sw, sh);
        if !m.has_real_hud_sprites {
            let [fx, fy, fw, fh] = off.frame_rect;
            push_rect_px(&mut out, sw, sh, [fx, fy, fw, fh], [0, 0, 0, 215]);
            push_rect_px(
                &mut out,
                sw,
                sh,
                [fx + 2.0, fy + 2.0, fw - 4.0, fh - 4.0],
                [20, 41, 55, 210],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [fx + 4.0, fy + 4.0, fw - 8.0, fh - 8.0],
                [31, 52, 68, 198],
            );
        }
        let [ix, iy, iw, ih] = off.item_rect;
        if !m.textured_items.contains(&m.offhand_slot.item_id) {
            let top_c = m.offhand_slot.top_color;
            let side_c = m.offhand_slot.side_color;
            let shaded_side = [
                ((u16::from(side_c[0]) * 4) / 5) as u8,
                ((u16::from(side_c[1]) * 4) / 5) as u8,
                ((u16::from(side_c[2]) * 4) / 5) as u8,
                255,
            ];
            push_rect_px(
                &mut out,
                sw,
                sh,
                [ix + 2.0, iy + 2.0, (iw - 4.0).max(1.0), 10.0],
                [top_c[0], top_c[1], top_c[2], 255],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [
                    ix + 2.0,
                    iy + 12.0,
                    (iw - 4.0).max(1.0),
                    (ih - 14.0).max(1.0),
                ],
                shaded_side,
            );
        }
        if m.offhand_slot.enchanted {
            push_slot_enchant_glint(
                &mut hotbar_fg,
                (sw, sh),
                off.item_rect,
                m.container.glint_time + 9.0 * 0.35,
            );
        }
        if m.offhand_slot.count > 1 {
            let cnt_txt = m.offhand_slot.count.to_string();
            let tx = ix + iw - (cnt_txt.len() as f32) * 9.0;
            push_text_px(
                &mut hotbar_fg,
                (sw, sh),
                (tx, iy + ih - 10.0),
                1.5,
                &cnt_txt,
                [255, 255, 255, 255],
            );
        }
        push_slot_durability_bar(
            &mut hotbar_fg,
            (sw, sh),
            [ix - 3.0, iy - 3.0, iw + 6.0],
            m.offhand_slot.damage,
            m.offhand_slot.max_damage,
        );
    }

    let hotbar_base_layer = std::mem::take(&mut out);
    out = hotbar_fg;

    // 4. Recent Chat Feed (bottom-left above hotbar)
    if !m.chat_lines.is_empty() {
        let max_lines = if m.chat_open { 8 } else { 5 };
        let count = m.chat_lines.len().min(max_lines);
        let box_h = (count as f32) * 18.0 + 10.0;
        let box_y = (bar_y - 44.0 - box_h).max(76.0);
        push_rect_px(
            &mut out,
            sw,
            sh,
            [12.0, box_y, 500.0, box_h],
            [12, 14, 20, if m.chat_open { 215 } else { 150 }],
        );
        for (idx, line) in m.chat_lines.iter().rev().take(max_lines).rev().enumerate() {
            let clipped: String = line.chars().take(62).collect();
            push_text_px(
                &mut out,
                (sw, sh),
                (20.0, box_y + 6.0 + (idx as f32) * 18.0),
                1.7,
                &clipped,
                [240, 244, 255, 245],
            );
        }
    }

    // 5. Live Interactive Chat / Command Input Bar (`T` or `/`)
    if m.chat_open {
        let iy = sh - 22.0;
        push_rect_px(
            &mut out,
            sw,
            sh,
            [12.0, iy - 8.0, sw - 24.0, 24.0],
            [10, 12, 18, 235],
        );
        let shown: String = m.chat_input.chars().take(78).collect();
        push_text_px(
            &mut out,
            (sw, sh),
            (20.0, iy - 3.0),
            1.8,
            &format!("> {shown}_"),
            [120, 245, 178, 255],
        );
        if !m.tab_hint.is_empty() {
            push_text_px(
                &mut out,
                (sw, sh),
                (sw - 320.0, iy - 3.0),
                1.6,
                &format!("TAB: {}", m.tab_hint),
                [250, 224, 130, 245],
            );
        }
    }

    // 6. Interactive `E` Inventory & Quick-Crafting Overlay
    if m.inventory_open && !m.container.open {
        push_rect_px(&mut out, sw, sh, [0.0, 0.0, sw, sh], [8, 10, 16, 178]);
        let pw = 740.0f32;
        let ph = 340.0f32;
        let px = (cx - pw * 0.5).max(12.0);
        let py = (cy - ph * 0.5 - 16.0).max(20.0);

        push_rect_px(
            &mut out,
            sw,
            sh,
            [px - 3.0, py - 3.0, pw + 6.0, ph + 6.0],
            [104, 148, 166, 240],
        );
        push_rect_px(&mut out, sw, sh, [px, py, pw, ph], [12, 27, 41, 246]);

        push_text_px(
            &mut out,
            (sw, sh),
            (px + 20.0, py + 14.0),
            2.1,
            "Inventory",
            [255, 222, 148, 255],
        );
        push_text_px(
            &mut out,
            (sw, sh),
            (px + 20.0, py + 38.0),
            1.5,
            "[X] EQUIP NEXT BACKPACK ITEM TO HOTBAR   [E / ESC] CLOSE",
            [188, 202, 226, 240],
        );

        // 3x9 Backpack Grid (slots 9..36)
        let cell = 38.0f32;
        let cgap = 4.0f32;
        let gx = px + 20.0;
        let gy = py + 66.0;
        for row in 0..3usize {
            for col in 0..9usize {
                let idx = 9 + row * 9 + col;
                let sx = gx + (col as f32) * (cell + cgap);
                let sy = gy + (row as f32) * (cell + cgap);
                push_rect_px(&mut out, sw, sh, [sx, sy, cell, cell], [35, 56, 72, 240]);
                let s = m.inventory_slots[idx];
                if s.count > 0 {
                    push_rect_px(
                        &mut out,
                        sw,
                        sh,
                        [sx + 7.0, sy + 7.0, cell - 14.0, 9.0],
                        [s.top_color[0], s.top_color[1], s.top_color[2], 255],
                    );
                    push_rect_px(
                        &mut out,
                        sw,
                        sh,
                        [sx + 7.0, sy + 16.0, cell - 14.0, cell - 23.0],
                        [s.side_color[0], s.side_color[1], s.side_color[2], 255],
                    );
                    let cstr = s.count.to_string();
                    push_text_px(
                        &mut out,
                        (sw, sh),
                        (
                            sx + cell - (cstr.len() as f32) * 8.0 - 2.0,
                            sy + cell - 12.0,
                        ),
                        1.3,
                        &cstr,
                        [255, 255, 255, 255],
                    );
                    push_slot_durability_bar(
                        &mut out,
                        (sw, sh),
                        [sx, sy, cell],
                        s.damage,
                        s.max_damage,
                    );
                }
            }
        }

        // Hotbar mirror row inside Inventory (slots 0..9)
        let hy = gy + 3.0 * (cell + cgap) + 14.0;
        for (col, &s) in m.inventory_slots.iter().enumerate().take(9) {
            let sx = gx + (col as f32) * (cell + cgap);
            if col == sel {
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx - 2.0, hy - 2.0, cell + 4.0, cell + 4.0],
                    [248, 250, 255, 245],
                );
            }
            push_rect_px(&mut out, sw, sh, [sx, hy, cell, cell], [35, 56, 72, 240]);
            if s.count > 0 {
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx + 7.0, hy + 7.0, cell - 14.0, 9.0],
                    [s.top_color[0], s.top_color[1], s.top_color[2], 255],
                );
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx + 7.0, hy + 16.0, cell - 14.0, cell - 23.0],
                    [s.side_color[0], s.side_color[1], s.side_color[2], 255],
                );
                push_slot_durability_bar(
                    &mut out,
                    (sw, sh),
                    [sx, hy, cell],
                    s.damage,
                    s.max_damage,
                );
            }
        }

        // Right-hand Quick-Craft Panel (`[1]..[9]` keys craft instantly!)
        let rx = gx + 9.0 * (cell + cgap) + 22.0;
        push_text_px(
            &mut out,
            (sw, sh),
            (rx, py + 44.0),
            1.7,
            "QUICK CRAFT (PRESS 1-9):",
            [250, 224, 130, 255],
        );
        for (i, &(_key, desc)) in QUICK_CRAFT_RECIPES.iter().enumerate() {
            let ry = py + 68.0 + (i as f32) * 28.0;
            push_rect_px(
                &mut out,
                sw,
                sh,
                [rx - 4.0, ry - 4.0, pw - (rx - px) - 16.0, 23.0],
                [34, 40, 52, 235],
            );
            push_text_px(
                &mut out,
                (sw, sh),
                (rx + 2.0, ry + 2.0),
                1.4,
                desc,
                [235, 242, 255, 255],
            );
        }
    }

    // 6b. Interactive Mouse Container Window (`OPEN_SCREEN` / `E` Player Inventory)
    if m.container.open {
        let rb_open = m.container.recipe_book.open;
        let s = container_gui_scale(sw, sh, m.container.menu);
        let [px, py, pw, ph] =
            container_panel_bounds_with_recipe_book(sw, sh, m.container.menu, rb_open);
        if !m.container.has_container_bg {
            push_rect_px(&mut out, sw, sh, [0.0, 0.0, sw, sh], [16, 16, 16, 192]);
            // Authentic Minecraft Java Edition `#C6C6C6` beveled container GUI panel fallback
            push_rect_px(
                &mut out,
                sw,
                sh,
                [px - s, py - s, pw + 2.0 * s, ph + 2.0 * s],
                [0, 0, 0, 255],
            );
            push_rect_px(&mut out, sw, sh, [px, py, pw, ph], [198, 198, 198, 255]);
            push_rect_px(
                &mut out,
                sw,
                sh,
                [px, py, pw, 2.0 * s],
                [255, 255, 255, 255],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [px, py, 2.0 * s, ph],
                [255, 255, 255, 255],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [px, py + ph - 2.0 * s, pw, 2.0 * s],
                [85, 85, 85, 255],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [px + pw - 2.0 * s, py, 2.0 * s, ph],
                [85, 85, 85, 255],
            );
        }
        let title_str = if m.container.title.is_empty() {
            match m.container.menu {
                ContainerMenuKind::Player => "Crafting",
                ContainerMenuKind::Crafting => "Crafting",
                ContainerMenuKind::Furnace => "Furnace",
                ContainerMenuKind::Smoker => "Smoker",
                ContainerMenuKind::BlastFurnace => "Blast Furnace",
                ContainerMenuKind::Anvil => "Repair & Name",
                ContainerMenuKind::Enchantment => "Enchant",
                ContainerMenuKind::BrewingStand => "Brewing Stand",
                ContainerMenuKind::Grindstone => "Repair & Disenchant",
                ContainerMenuKind::Smithing => "Upgrade Gear",
                ContainerMenuKind::Hopper => "Item Hopper",
                ContainerMenuKind::Merchant => "Villager",
                ContainerMenuKind::Beacon => "Beacon",
                ContainerMenuKind::Loom => "Loom",
                ContainerMenuKind::Cartography => "Cartography Table",
                ContainerMenuKind::Stonecutter => "Stonecutter",
                ContainerMenuKind::ShulkerBox => "Shulker Box",
                ContainerMenuKind::Crafter => "Crafter",
                ContainerMenuKind::Generic3x3 => "Dispenser",
                ContainerMenuKind::DoubleChest => "Large Chest",
                ContainerMenuKind::Jukebox => "Jukebox",
                _ => "Chest",
            }
        } else {
            m.container.title.as_str()
        };
        let (title_lx, title_ly) = match m.container.menu {
            ContainerMenuKind::Player => (97.0, 6.0),
            ContainerMenuKind::Crafting => (29.0, 6.0),
            ContainerMenuKind::Merchant => (108.0, 6.0),
            ContainerMenuKind::Anvil => (60.0, 6.0),
            ContainerMenuKind::Smithing => (44.0, 15.0),
            _ => (8.0, 6.0),
        };
        if m.container.menu != ContainerMenuKind::Beacon {
            crate::font::push_text_shadow_px(
                &mut out,
                (sw, sh),
                (px + title_lx * s, py + title_ly * s),
                s,
                title_str,
                [64, 64, 64, 255],
                [0, 0, 0, 0],
            );
        }

        // Enchanting Table interactive 3-offer cards (`CONTAINER_SET_DATA 0..=9`)
        if m.container.menu == ContainerMenuKind::Enchantment {
            let lapis_count = m.container.slots.get(1).map(|s| s.count).unwrap_or(0);
            let offer_rects = enchant_offer_rects(sw, sh);
            for (idx, rect) in offer_rects.into_iter().enumerate() {
                let cost = m.container.enchant_costs[idx];
                let clue_id = m.container.enchant_clue_ids[idx];
                let clue_lvl = m.container.enchant_clue_lvls[idx];
                let req_lapis = (idx as u8) + 1;
                let affordable =
                    cost > 0 && m.xp_level >= i32::from(cost) && lapis_count >= req_lapis;
                let hovered = point_in_rect(m.container.cursor_px, rect);
                if !m.container.has_container_bg || hovered || cost > 0 {
                    let bg = if cost <= 0 {
                        [
                            52,
                            46,
                            38,
                            if m.container.has_container_bg {
                                90
                            } else {
                                225
                            },
                        ]
                    } else if affordable {
                        if hovered {
                            [112, 92, 68, 220]
                        } else {
                            [86, 70, 52, 200]
                        }
                    } else {
                        [52, 44, 38, 195]
                    };
                    push_rect_px(&mut out, sw, sh, rect, bg);
                }
                if cost > 0 {
                    let clue_txt = if clue_id >= 0 && clue_lvl > 0 {
                        let full = format_enchantment_line(clue_id as u8, clue_lvl as u8);
                        full.chars().take(12).collect::<String>()
                    } else {
                        format!("TIER {}", idx + 1)
                    };
                    push_text_px(
                        &mut out,
                        (sw, sh),
                        (rect[0] + 4.0 * s, rect[1] + 5.0 * s),
                        s * 0.85,
                        &clue_txt,
                        if affordable {
                            [228, 206, 255, 255]
                        } else {
                            [150, 128, 165, 220]
                        },
                    );
                    let cost_s = format!("{cost}");
                    push_text_px(
                        &mut out,
                        (sw, sh),
                        (
                            rect[0] + rect[2] - (cost_s.len() as f32) * 6.0 * s - 3.0 * s,
                            rect[1] + 6.0 * s,
                        ),
                        s,
                        &cost_s,
                        if affordable {
                            [126, 248, 104, 255]
                        } else {
                            [134, 94, 94, 240]
                        },
                    );
                }
            }
        }

        // Anvil editable rename text box + XP cost banner
        if m.container.menu == ContainerMenuKind::Anvil {
            let rbox = anvil_rename_box_rect(sw, sh);
            if !m.container.has_container_bg {
                let border = if m.container.anvil_rename_focused {
                    [255, 255, 255, 255]
                } else {
                    [160, 160, 160, 240]
                };
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [
                        rbox[0] - s,
                        rbox[1] - s,
                        rbox[2] + 2.0 * s,
                        rbox[3] + 2.0 * s,
                    ],
                    border,
                );
                push_rect_px(&mut out, sw, sh, rbox, [28, 28, 28, 248]);
            } else if m.container.anvil_rename_focused {
                push_rect_px(&mut out, sw, sh, rbox, [0, 0, 0, 96]);
            }
            let shown = if m.container.anvil_rename_text.is_empty() {
                if m.container.anvil_rename_focused {
                    "_".to_owned()
                } else {
                    String::new()
                }
            } else if m.container.anvil_rename_focused {
                format!("{}_", m.container.anvil_rename_text)
            } else {
                m.container.anvil_rename_text.clone()
            };
            let clipped: String = shown.chars().take(20).collect();
            push_text_px(
                &mut out,
                (sw, sh),
                (rbox[0] + 3.0 * s, rbox[1] + 4.0 * s),
                s,
                &clipped,
                [246, 250, 255, 255],
            );
            if !m.container.has_container_bg {
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (px + 54.0 * s, py + 50.0 * s),
                    s,
                    "+",
                    [64, 64, 64, 240],
                );
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (px + 104.0 * s, py + 50.0 * s),
                    s,
                    "->",
                    [64, 64, 64, 240],
                );
            }
            if m.container.anvil_cost > 0 {
                let too_exp = m.container.anvil_cost >= 40;
                let affordable = !too_exp && m.xp_level >= i32::from(m.container.anvil_cost);
                let banner = if too_exp {
                    "Too Expensive!".to_owned()
                } else {
                    format!("Enchantment Cost: {}", m.container.anvil_cost)
                };
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (px + 60.0 * s, py + 69.0 * s),
                    s * 0.9,
                    &banner,
                    if affordable {
                        [126, 248, 104, 255]
                    } else {
                        [244, 96, 96, 255]
                    },
                );
            }
        }

        // Smithing Table fallback arrow when no runtime smithing.png is loaded
        if m.container.menu == ContainerMenuKind::Smithing && !m.container.has_container_bg {
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 72.0 * s, py + 52.0 * s),
                s,
                "->",
                [64, 64, 64, 240],
            );
        }

        // Merchant / Villager Trading Panel (integrated inside 276x166 layout)
        if m.container.menu == ContainerMenuKind::Merchant {
            if !m.container.has_container_bg {
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [px + 4.0 * s, py + 17.0 * s, 90.0 * s, 142.0 * s],
                    [139, 139, 139, 255],
                );
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (px + 186.0 * s, py + 41.0 * s),
                    s,
                    "->",
                    [64, 64, 64, 240],
                );
            }
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 12.0 * s, py + 6.0 * s),
                s,
                &format!("Trades Lv{}", m.container.merchant_level.max(1)),
                [64, 64, 64, 255],
            );
            for (i, offer) in m.container.merchant_offers.iter().take(7).enumerate() {
                let ry = py + (18.0 + (i as f32) * 20.0) * s;
                let selected = m.container.merchant_selected == Some(i);
                let bg = if offer.out_of_stock {
                    [78, 42, 42, 220]
                } else if selected {
                    [64, 118, 72, 235]
                } else {
                    [110, 110, 110, 220]
                };
                push_rect_px(&mut out, sw, sh, [px + 5.0 * s, ry, 88.0 * s, 19.0 * s], bg);
                let a_short: String = offer.cost_a_label.chars().take(4).collect();
                let r_short: String = offer.result_label.chars().take(4).collect();
                let label = format!(
                    "{}{a_short}>{}{r_short}",
                    offer.cost_a_effective, offer.result_count,
                );
                let tc = if offer.out_of_stock {
                    [200, 130, 130, 240]
                } else {
                    [246, 246, 246, 255]
                };
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (px + 7.0 * s, ry + 6.0 * s),
                    s * 0.72,
                    &label,
                    tc,
                );
            }
        }

        // Beacon Power Selection GUI (exact 230x219 layout)
        if m.container.menu == ContainerMenuKind::Beacon {
            let lvls = m.container.beacon_data[0].max(0) as u8;
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 34.0 * s, py + 10.0 * s),
                s * 0.9,
                "Primary Power",
                [224, 224, 224, 245],
            );
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 132.0 * s, py + 10.0 * s),
                s * 0.9,
                "Secondary",
                [224, 224, 224, 245],
            );
            let buttons: &[(u32, u8, &str, [f32; 4])] = &[
                (
                    0,
                    1,
                    "S",
                    [px + 42.0 * s, py + 42.0 * s, 22.0 * s, 22.0 * s],
                ),
                (
                    2,
                    1,
                    "H",
                    [px + 66.0 * s, py + 42.0 * s, 22.0 * s, 22.0 * s],
                ),
                (
                    10,
                    2,
                    "R",
                    [px + 42.0 * s, py + 67.0 * s, 22.0 * s, 22.0 * s],
                ),
                (
                    7,
                    2,
                    "J",
                    [px + 66.0 * s, py + 67.0 * s, 22.0 * s, 22.0 * s],
                ),
                (
                    4,
                    3,
                    "T",
                    [px + 54.0 * s, py + 92.0 * s, 22.0 * s, 22.0 * s],
                ),
            ];
            for &(eff, req, label, rect) in buttons {
                let unlocked = lvls >= req;
                let selected = m.container.beacon_sel_primary == Some(eff);
                let bg = if selected {
                    [58, 174, 186, 250]
                } else if unlocked {
                    [110, 118, 126, 240]
                } else {
                    [62, 62, 62, 220]
                };
                push_rect_px(&mut out, sw, sh, rect, bg);
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (rect[0] + 7.0 * s, rect[1] + 7.0 * s),
                    s,
                    label,
                    if unlocked {
                        [240, 252, 255, 255]
                    } else {
                        [130, 136, 144, 200]
                    },
                );
            }
            let sec_unlocked = lvls >= 4;
            let sec_sel = m.container.beacon_sel_secondary == Some(9);
            push_rect_px(
                &mut out,
                sw,
                sh,
                [px + 155.0 * s, py + 67.0 * s, 22.0 * s, 22.0 * s],
                if sec_sel {
                    [204, 82, 168, 250]
                } else if sec_unlocked {
                    [110, 118, 126, 240]
                } else {
                    [62, 62, 62, 220]
                },
            );
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 162.0 * s, py + 74.0 * s),
                s,
                "+",
                if sec_unlocked {
                    [255, 232, 246, 255]
                } else {
                    [130, 136, 144, 200]
                },
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [px + 164.0 * s, py + 107.0 * s, 22.0 * s, 22.0 * s],
                [52, 162, 78, 245],
            );
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 171.0 * s, py + 114.0 * s),
                s,
                "Y",
                [242, 255, 242, 255],
            );
            push_rect_px(
                &mut out,
                sw,
                sh,
                [px + 190.0 * s, py + 107.0 * s, 22.0 * s, 22.0 * s],
                [168, 62, 62, 245],
            );
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 197.0 * s, py + 114.0 * s),
                s,
                "X",
                [255, 242, 242, 255],
            );
        }

        // Grindstone fallback arrow
        if m.container.menu == ContainerMenuKind::Grindstone && !m.container.has_container_bg {
            push_text_px(
                &mut out,
                (sw, sh),
                (px + 94.0 * s, py + 38.0 * s),
                s,
                "->",
                [64, 64, 64, 240],
            );
        }

        // Brewing Stand fuel gauge + active brew progress (`SET_CONTAINER_DATA`)
        if m.container.menu == ContainerMenuKind::BrewingStand {
            let brew_left = f32::from(m.container.brewing_data[0].max(0));
            let fuel = f32::from(m.container.brewing_data[1].max(0));
            let total_brew = f32::from(m.container.brewing_data[2].max(1));
            let total_fuel = f32::from(m.container.brewing_data[3].max(1));
            let fuel_ratio = (fuel / total_fuel).clamp(0.0, 1.0);
            let brew_ratio = if brew_left > 0.0 {
                (1.0 - brew_left / total_brew).clamp(0.0, 1.0)
            } else {
                0.0
            };

            if !m.container.has_container_bg {
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [px + 60.0 * s, py + 44.0 * s, 18.0 * s, 4.0 * s],
                    [55, 55, 55, 240],
                );
            }
            if fuel_ratio > 0.0 {
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [
                        px + 60.0 * s,
                        py + 44.0 * s,
                        (18.0 * fuel_ratio).max(1.0) * s,
                        4.0 * s,
                    ],
                    [250, 168, 42, 255],
                );
            }
            if !m.container.has_container_bg {
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [px + 97.0 * s, py + 16.0 * s, 9.0 * s, 28.0 * s],
                    [55, 55, 55, 240],
                );
            }
            if brew_ratio > 0.0 {
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [
                        px + 97.0 * s,
                        py + 16.0 * s,
                        9.0 * s,
                        (28.0 * brew_ratio).max(1.0) * s,
                    ],
                    [240, 240, 240, 255],
                );
            }
        }

        // Furnace burn flame & cook progress bars (`SET_CONTAINER_DATA`)
        if matches!(
            m.container.menu,
            ContainerMenuKind::Furnace
                | ContainerMenuKind::Smoker
                | ContainerMenuKind::BlastFurnace
        ) {
            let burn_left = f32::from(m.container.furnace_data[0].max(0));
            let burn_max = f32::from(m.container.furnace_data[1].max(1));
            let cook_prog = f32::from(m.container.furnace_data[2].max(0));
            let cook_tot = f32::from(m.container.furnace_data[3].max(1));
            let burn_ratio = (burn_left / burn_max).clamp(0.0, 1.0);
            let cook_ratio = (cook_prog / cook_tot).clamp(0.0, 1.0);
            if !m.container.has_container_bg {
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [px + 56.0 * s, py + 36.0 * s, 14.0 * s, 14.0 * s],
                    [55, 55, 55, 240],
                );
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [px + 79.0 * s, py + 34.0 * s, 24.0 * s, 17.0 * s],
                    [55, 55, 55, 240],
                );
            }
            if burn_ratio > 0.0 {
                let bh = (14.0 * burn_ratio).max(1.0) * s;
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [px + 56.0 * s, py + 50.0 * s - bh, 14.0 * s, bh],
                    [248, 148, 42, 255],
                );
            }
            if cook_ratio > 0.0 {
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [
                        px + 79.0 * s,
                        py + 34.0 * s,
                        (24.0 * cook_ratio).max(1.0) * s,
                        17.0 * s,
                    ],
                    [244, 244, 244, 255],
                );
            }
        }

        let rects = container_slot_rects_with_recipe_book(sw, sh, m.container.menu, rb_open);
        for (slot_idx, [sx, sy, sw_px, sh_px]) in rects {
            let is_hov = m.container.hovered_slot == Some(slot_idx);
            let is_mount_chest_slot = matches!(
                m.container.menu,
                ContainerMenuKind::Mount { columns }
                    if (2..2 + usize::from(columns) * 3).contains(&slot_idx)
            );
            if !m.container.has_container_bg || is_mount_chest_slot {
                // Authentic Minecraft recessed slot bevel (#8B8B8B face, #373737 top/left, #FFFFFF bottom/right)
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx, sy, sw_px, sh_px],
                    [139, 139, 139, 255],
                );
                push_rect_px(&mut out, sw, sh, [sx, sy, sw_px, s], [55, 55, 55, 255]);
                push_rect_px(&mut out, sw, sh, [sx, sy, s, sh_px], [55, 55, 55, 255]);
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx, sy + sh_px - s, sw_px, s],
                    [255, 255, 255, 255],
                );
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx + sw_px - s, sy, s, sh_px],
                    [255, 255, 255, 255],
                );
            }
            // Push hover highlight into container_fg so it draws ON TOP of textured item sprites
            // (and beneath glint/count/durability/tooltip), matching Vanilla MC slot highlighting.
            if is_hov {
                push_rect_px(
                    &mut container_fg_layer,
                    sw,
                    sh,
                    [sx + s, sy + s, sw_px - 2.0 * s, sh_px - 2.0 * s],
                    [255, 255, 255, 110],
                );
            }
            if let Some(&st) = m.container.slots.get(slot_idx)
                && st.count > 0
            {
                if !m.textured_items.contains(&st.item_id) {
                    push_rect_px(
                        &mut out,
                        sw,
                        sh,
                        [sx + 3.0 * s, sy + 3.0 * s, sw_px - 6.0 * s, 4.0 * s],
                        [st.top_color[0], st.top_color[1], st.top_color[2], 255],
                    );
                    push_rect_px(
                        &mut out,
                        sw,
                        sh,
                        [
                            sx + 3.0 * s,
                            sy + 7.0 * s,
                            sw_px - 6.0 * s,
                            sh_px - 10.0 * s,
                        ],
                        [st.side_color[0], st.side_color[1], st.side_color[2], 255],
                    );
                }
                if st.enchanted {
                    push_slot_enchant_glint(
                        &mut container_fg_layer,
                        (sw, sh),
                        [sx + s, sy + s, sw_px - 2.0 * s, sh_px - 2.0 * s],
                        m.container.glint_time + (slot_idx as f32) * 0.27,
                    );
                }
                if st.count > 1 {
                    let cstr = st.count.to_string();
                    push_text_px(
                        &mut container_fg_layer,
                        (sw, sh),
                        (
                            sx + sw_px - (cstr.len() as f32) * 6.0 * s - 1.0 * s,
                            sy + sh_px - 9.0 * s,
                        ),
                        s,
                        &cstr,
                        [255, 255, 255, 255],
                    );
                }
                push_slot_durability_bar(
                    &mut container_fg_layer,
                    (sw, sh),
                    [sx, sy, sw_px],
                    st.damage,
                    st.max_damage,
                );
            }
        }

        container_base_layer = std::mem::take(&mut out);
        out = container_fg_layer;

        // Hover tooltip (suppressed while dragging a carried stack; supports custom name + enchant lines)
        if m.container.carried.count == 0
            && let Some(hov) = m.container.hovered_slot
            && let Some(s) = m.container.slots.get(hov)
            && s.count > 0
            && (!s.label.is_empty() || s.custom_name_str().is_some())
        {
            let title_line = s.custom_name_str().map(str::to_owned).unwrap_or_else(|| {
                if let Some(pid) = s.potion_id {
                    let (_, pname) = solara_data::potion_color_and_name(pid);
                    if s.item_id == solara_data::generated_items::id::SPLASH_POTION {
                        format!("SPLASH POTION OF {pname}")
                    } else if s.item_id == solara_data::generated_items::id::LINGERING_POTION {
                        format!("LINGERING POTION OF {pname}")
                    } else if s.item_id == solara_data::generated_items::id::TIPPED_ARROW {
                        format!("ARROW OF {pname}")
                    } else if pid == 0 {
                        "WATER BOTTLE".to_owned()
                    } else {
                        format!("POTION OF {pname}")
                    }
                } else {
                    s.label.to_ascii_uppercase()
                }
            });
            let mut ench_lines: Vec<String> = s
                .enchantments_slice()
                .iter()
                .map(|&(eid, lvl)| format_enchantment_line(eid, lvl))
                .collect();
            if s.enchanted && ench_lines.is_empty() {
                ench_lines.push("ENCHANTED".to_owned());
            }
            if let Some((mat_id, pat_id)) = s.trim {
                let pat = solara_data::trim_pattern_name(pat_id).unwrap_or("TRIM");
                let mat = solara_data::trim_material_info(mat_id)
                    .map(|(n, _)| n)
                    .unwrap_or("MATERIAL");
                ench_lines.push(format!(
                    "TRIM: {} ({})",
                    pat.to_ascii_uppercase(),
                    mat.to_ascii_uppercase()
                ));
            }
            let max_chars = title_line
                .len()
                .max(ench_lines.iter().map(|l| l.len()).max().unwrap_or(0));
            let tw = ((max_chars as f32) * 9.0 + 18.0).max(76.0).floor();
            let th = (22.0 + (ench_lines.len() as f32) * 16.0).floor();
            let tx = (m.container.cursor_px[0] + 12.0)
                .min(sw - tw - 8.0)
                .max(8.0)
                .floor();
            let ty = (m.container.cursor_px[1] - th - 4.0)
                .min((sh - th - 12.0).max(8.0))
                .max(8.0)
                .floor();
            // Authentic Minecraft Java Edition purple tooltip (#100010 notched background +
            // #5000FF -> #28007F inner border gradient; brighter violet accent when enchanted).
            let bg_col = [16, 0, 16, 240];
            let border_top = if s.enchanted {
                [142, 64, 255, 190]
            } else {
                [80, 0, 255, 130]
            };
            let border_bot = if s.enchanted {
                [72, 16, 168, 190]
            } else {
                [40, 0, 127, 130]
            };
            // Notched outer dark frame (top/bottom 1px inset corners matching MC tooltip silhouette).
            push_rect_px(
                &mut tooltip_layer,
                sw,
                sh,
                [tx - 2.0, ty - 4.0, tw + 4.0, th + 8.0],
                bg_col,
            );
            push_rect_px(
                &mut tooltip_layer,
                sw,
                sh,
                [tx - 4.0, ty - 2.0, tw + 8.0, th + 4.0],
                bg_col,
            );
            // Inner 2px purple gradient border (top/bottom + vertically graded left/right bands).
            push_rect_px(
                &mut tooltip_layer,
                sw,
                sh,
                [tx - 2.0, ty - 2.0, tw + 4.0, 2.0],
                border_top,
            );
            push_rect_px(
                &mut tooltip_layer,
                sw,
                sh,
                [tx - 2.0, ty + th, tw + 4.0, 2.0],
                border_bot,
            );
            let segs = 4usize;
            let seg_h = (th / segs as f32).max(1.0);
            for i in 0..segs {
                let t = (i as f32) / (segs.saturating_sub(1) as f32);
                let lerp = |a: u8, b: u8| -> u8 {
                    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8
                };
                let sc = [
                    lerp(border_top[0], border_bot[0]),
                    lerp(border_top[1], border_bot[1]),
                    lerp(border_top[2], border_bot[2]),
                    lerp(border_top[3], border_bot[3]),
                ];
                let sy = ty + (i as f32) * seg_h;
                let sh_seg = if i + 1 == segs {
                    (ty + th - sy).max(1.0)
                } else {
                    seg_h
                };
                push_rect_px(&mut tooltip_layer, sw, sh, [tx - 2.0, sy, 2.0, sh_seg], sc);
                push_rect_px(&mut tooltip_layer, sw, sh, [tx + tw, sy, 2.0, sh_seg], sc);
            }
            push_text_px(
                &mut tooltip_layer,
                (sw, sh),
                (tx + 8.0, ty + 4.0),
                1.5,
                &title_line,
                if s.enchanted {
                    [165, 228, 255, 255]
                } else {
                    [255, 255, 255, 255]
                },
            );
            for (li, line) in ench_lines.iter().enumerate() {
                push_text_px(
                    &mut tooltip_layer,
                    (sw, sh),
                    (tx + 8.0, ty + 22.0 + (li as f32) * 16.0),
                    1.3,
                    line,
                    [170, 170, 170, 255],
                );
            }
        }

        // Recipe Book Toggle Button + Sidebar (`Phase 13`)
        if RecipeBookModel::supports_menu(m.container.menu) {
            let rb_btn = recipe_book_toggle_rect_with_state(sw, sh, m.container.menu, rb_open);
            let hovered_rb = point_in_rect(m.container.cursor_px, rb_btn);
            let btn_bg = if m.container.recipe_book.open {
                [56, 132, 76, 245]
            } else if hovered_rb {
                [92, 128, 72, 245]
            } else {
                [66, 98, 56, 240]
            };
            push_rect_px(&mut out, sw, sh, rb_btn, [0, 0, 0, 255]);
            push_rect_px(
                &mut out,
                sw,
                sh,
                [
                    rb_btn[0] + s,
                    rb_btn[1] + s,
                    rb_btn[2] - 2.0 * s,
                    rb_btn[3] - 2.0 * s,
                ],
                btn_bg,
            );
            push_text_centered_px(
                &mut out,
                (sw, sh),
                rb_btn[0] + rb_btn[2] * 0.5,
                (rb_btn[1] + (rb_btn[3] - 7.0 * s) * 0.5).floor(),
                s,
                "RB",
                if hovered_rb {
                    [255, 255, 160, 255]
                } else {
                    [245, 250, 255, 255]
                },
            );

            // Ghost recipe overlays inside crafting slots
            let slot_rects =
                container_slot_rects_with_recipe_book(sw, sh, m.container.menu, rb_open);
            for &(gslot, gs) in &m.container.recipe_book.ghost_slots {
                if let Some((_, rect)) = slot_rects.iter().find(|&&(idx, _)| idx == gslot) {
                    push_rect_px(
                        &mut out,
                        sw,
                        sh,
                        [
                            rect[0] + s,
                            rect[1] + s,
                            rect[2] - 2.0 * s,
                            rect[3] - 2.0 * s,
                        ],
                        [gs.top_color[0], gs.top_color[1], gs.top_color[2], 115],
                    );
                }
            }

            if m.container.recipe_book.open {
                let panel = recipe_book_panel_bounds(sw, sh, m.container.menu);
                let [rx, ry, rw, rh] = panel;
                let (search_rect, craft_rect) = recipe_book_header_rects(panel);
                push_rect_px(&mut out, sw, sh, panel, [22, 26, 36, 238]);
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [rx + 3.0, ry + 3.0, rw - 6.0, 24.0],
                    [38, 44, 60, 255],
                );
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (rx + 12.0, ry + 8.0),
                    1.5,
                    "RECIPE BOOK",
                    [235, 242, 255, 255],
                );

                // Search input + Craftable filter toggle
                push_rect_px(&mut out, sw, sh, search_rect, [12, 14, 20, 245]);
                let q_disp = if m.container.recipe_book.search_query.is_empty() {
                    "SEARCH..."
                } else {
                    m.container.recipe_book.search_query.as_str()
                };
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (search_rect[0] + 5.0, search_rect[1] + 6.0),
                    1.25,
                    q_disp,
                    if m.container.recipe_book.search_query.is_empty() {
                        [140, 150, 175, 255]
                    } else {
                        [245, 250, 255, 255]
                    },
                );
                let filt_col = if m.container.recipe_book.craftable_only {
                    [58, 145, 76, 255]
                } else {
                    [82, 88, 108, 255]
                };
                push_rect_px(&mut out, sw, sh, craft_rect, filt_col);
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (craft_rect[0] + 6.0, craft_rect[1] + 6.0),
                    1.2,
                    if m.container.recipe_book.craftable_only {
                        "CAN"
                    } else {
                        "ALL"
                    },
                    [245, 250, 255, 255],
                );

                // 5 Category Tabs
                let tab_labels = ["ALL", "EQP", "BLD", "RED", "MSC"];
                for (tab, lbl) in tab_labels.iter().enumerate() {
                    let tx = rx + 10.0 + (tab as f32) * 39.5;
                    let active = m.container.recipe_book.active_tab == tab;
                    push_rect_px(
                        &mut out,
                        sw,
                        sh,
                        [tx, ry + 62.0, 36.0, 20.0],
                        if active {
                            [72, 114, 178, 255]
                        } else {
                            [42, 48, 66, 255]
                        },
                    );
                    push_text_px(
                        &mut out,
                        (sw, sh),
                        (tx + 5.0, ry + 67.0),
                        1.15,
                        lbl,
                        [240, 246, 255, 255],
                    );
                }

                // 4x5 Recipe Tiles
                let filtered = m
                    .container
                    .recipe_book
                    .filtered_entries(m.container.menu, &m.container.slots);
                let per_page = 20usize;
                let total_pages = filtered.len().max(1).div_ceil(per_page);
                let page = m
                    .container
                    .recipe_book
                    .page
                    .min(total_pages.saturating_sub(1));
                let start = page * per_page;
                let gx = rx + 16.0;
                let gy = ry + 90.0;
                for i in 0..per_page {
                    let Some(&(entry_idx, craftable)) = filtered.get(start + i) else {
                        break;
                    };
                    let entry = &m.container.recipe_book.entries[entry_idx];
                    let col = i % 4;
                    let row = i / 4;
                    let tx = gx + (col as f32) * 46.0;
                    let ty = gy + (row as f32) * 40.0;
                    let border = if craftable {
                        [76, 178, 92, 245]
                    } else {
                        [138, 64, 68, 225]
                    };
                    push_rect_px(&mut out, sw, sh, [tx, ty, 38.0, 34.0], border);
                    push_rect_px(
                        &mut out,
                        sw,
                        sh,
                        [tx + 2.0, ty + 2.0, 34.0, 30.0],
                        [34, 38, 52, 255],
                    );
                    push_rect_px(
                        &mut out,
                        sw,
                        sh,
                        [tx + 6.0, ty + 5.0, 26.0, 8.0],
                        [
                            entry.top_color[0],
                            entry.top_color[1],
                            entry.top_color[2],
                            255,
                        ],
                    );
                    push_rect_px(
                        &mut out,
                        sw,
                        sh,
                        [tx + 6.0, ty + 13.0, 26.0, 16.0],
                        [
                            entry.side_color[0],
                            entry.side_color[1],
                            entry.side_color[2],
                            255,
                        ],
                    );
                }

                // Footer pagination
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [rx + 12.0, ry + rh - 30.0, 62.0, 20.0],
                    [48, 54, 72, 255],
                );
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (rx + 22.0, ry + rh - 25.0),
                    1.2,
                    "< PREV",
                    [240, 246, 255, 255],
                );
                let pg_txt = format!("{}/{}", page + 1, total_pages.max(1));
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (rx + 90.0, ry + rh - 25.0),
                    1.2,
                    &pg_txt,
                    [210, 220, 240, 255],
                );
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [rx + rw - 74.0, ry + rh - 30.0, 62.0, 20.0],
                    [48, 54, 72, 255],
                );
                push_text_px(
                    &mut out,
                    (sw, sh),
                    (rx + rw - 64.0, ry + rh - 25.0),
                    1.2,
                    "NEXT >",
                    [240, 246, 255, 255],
                );
            }
        }

        // Floating cursor carried stack (aligned with `16.0 * s` runtime item sprite in `gui_atlas`).
        if m.container.carried.count > 0 {
            let cs = m.container.carried;
            let item_sz = 16.0 * s;
            let sx = (m.container.cursor_px[0] - item_sz * 0.5).floor();
            let sy = (m.container.cursor_px[1] - item_sz * 0.5).floor();
            if !m.textured_items.contains(&cs.item_id) {
                let top_h = (item_sz * 0.32).round();
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx, sy, item_sz, top_h],
                    [cs.top_color[0], cs.top_color[1], cs.top_color[2], 255],
                );
                push_rect_px(
                    &mut out,
                    sw,
                    sh,
                    [sx, sy + top_h, item_sz, item_sz - top_h],
                    [cs.side_color[0], cs.side_color[1], cs.side_color[2], 255],
                );
            }
            if cs.enchanted {
                push_slot_enchant_glint(
                    &mut carried_overlay,
                    (sw, sh),
                    [sx, sy, item_sz, item_sz],
                    m.container.glint_time,
                );
            }
            if cs.count > 1 {
                let cstr = cs.count.to_string();
                push_text_px(
                    &mut carried_overlay,
                    (sw, sh),
                    (
                        sx + item_sz - (cstr.len() as f32) * 6.0 * s,
                        sy + item_sz - 8.0 * s,
                    ),
                    s,
                    &cstr,
                    [255, 255, 255, 255],
                );
            }
            push_slot_durability_bar(
                &mut carried_overlay,
                (sw, sh),
                [sx - s, sy - s, item_sz + 2.0 * s],
                cs.damage,
                cs.max_damage,
            );
        }
    }

    let (container_base_final, container_fg_final) = if m.container.open {
        (container_base_layer, std::mem::take(&mut out))
    } else {
        (std::mem::take(&mut out), Vec::new())
    };
    carried_overlay.extend(tooltip_layer);
    out = carried_overlay;

    // 7. Authentic Minecraft Death Screen Overlay (`health <= 0.0`)
    if m.health <= 0.0 {
        let u = menu_gui_scale(sw, sh, 0);
        // Classic MC Java vertical dark-red gradient (`#600000` top -> `#803030` bottom).
        let bands = 16usize;
        let bh = sh / (bands as f32);
        for i in 0..bands {
            let t = (i as f32) / ((bands - 1) as f32);
            let lerp = |a: u8, b: u8| -> u8 {
                (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8
            };
            push_rect_px(
                &mut out,
                sw,
                sh,
                [0.0, (i as f32) * bh, sw, bh + 1.0],
                [lerp(96, 128), lerp(0, 48), lerp(0, 48), lerp(128, 168)],
            );
        }
        push_text_centered_px(
            &mut out,
            (sw, sh),
            cx,
            (sh * 0.25).floor(),
            u * 2.0,
            "You Died!",
            [255, 255, 255, 255],
        );
        if m.xp_level >= 0 {
            push_text_centered_px(
                &mut out,
                (sw, sh),
                cx,
                (sh * 0.25 + 28.0 * u).floor(),
                u,
                &format!("Level: {}", m.xp_level),
                [255, 255, 85, 255],
            );
        }
        let cursor = m.container.cursor_px;
        for btn in death_screen_buttons(sw, sh) {
            let hovered = point_in_rect(cursor, btn.rect);
            if !(m.has_real_buttons && m.has_real_font) {
                push_hud_mc_button(
                    &mut out,
                    (sw, sh),
                    btn.rect,
                    u,
                    btn.label,
                    hovered,
                    btn.action == DeathScreenAction::Respawn,
                );
            }
        }
    } else if m.paused {
        // 8. Authentic Minecraft-style "Game menu" Pause Overlay
        push_rect_px(&mut out, sw, sh, [0.0, 0.0, sw, sh], [8, 21, 33, 180]);
        let u = menu_gui_scale(sw, sh, 0);
        let bw = 204.0 * u;
        let bh = 20.0 * u;
        let gap = 4.0 * u;
        let bx = (cx - bw * 0.5).floor();
        let y0 = (cy - 48.0 * u).floor();
        let cursor = m.container.cursor_px;

        push_text_centered_px(
            &mut out,
            (sw, sh),
            cx,
            y0 - 24.0 * u,
            u,
            "Game menu",
            [255, 255, 255, 255],
        );

        let items = [
            "Back to Game",
            "Options...",
            if m.survival_physics {
                "Mode: Survival"
            } else {
                "Mode: Creative Fly"
            },
            "Save and Quit to Title",
            "Quit Game",
        ];
        for (idx, label) in items.iter().enumerate() {
            let iy = y0 + (idx as f32) * (bh + gap);
            let rect = [bx, iy, bw, bh];
            let hovered = point_in_rect(cursor, rect);
            if !(m.has_real_buttons && m.has_real_font) {
                push_hud_mc_button(&mut out, (sw, sh), rect, u, label, hovered, idx == 0);
            }
        }
    }

    HudUiLayers {
        hotbar_base: hotbar_base_layer,
        container_base: container_base_final,
        container_fg: container_fg_final,
        overlay: out,
    }
}

fn push_hud_mc_button(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    rect: [f32; 4],
    u: f32,
    label: &str,
    hovered: bool,
    accent: bool,
) {
    push_mc_button_px(out, screen, rect, u, true, hovered, accent);
    push_text_centered_px(
        out,
        screen,
        rect[0] + rect[2] * 0.5,
        (rect[1] + (rect[3] - 7.0 * u) * 0.5).floor(),
        u,
        label,
        if hovered {
            [255, 255, 160, 255]
        } else {
            [224, 224, 224, 255]
        },
    );
}

fn draw_mc_sprite_9x9(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    x: f32,
    y: f32,
    p: f32,
    rows: &[&str; 9],
    pal: impl Fn(u8) -> Option<[u8; 4]>,
) {
    let (sw, sh) = screen;
    for (ry, row) in rows.iter().enumerate() {
        for (rx, b) in row.bytes().enumerate() {
            if let Some(col) = pal(b) {
                push_rect_px(
                    out,
                    sw,
                    sh,
                    [x + rx as f32 * p, y + ry as f32 * p, p, p],
                    col,
                );
            }
        }
    }
}

fn push_mc_heart_icon(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    x: f32,
    y: f32,
    p: f32,
    fill: u8,
    hardcore: bool,
) {
    const HEART: [&str; 9] = [
        " ## ## ", "##W##R#", "#W####R", "#RRRRRR", "#RRRRRR", " #RRRR ", "  #RR  ", "   #   ",
        "       ",
    ];
    // Centered 9x9 silhouette matching vanilla MC heart outline & sheen
    const SPRITE: [&str; 9] = [
        "  BB BB  ",
        " BLLBLRB ",
        "BWLRRRRRB",
        "BRRRRRRRB",
        "BRRRRRRRB",
        " BRRRRRB ",
        "  BRRRB  ",
        "   BRB   ",
        "    B    ",
    ];
    let _ = HEART;
    let main_red = if hardcore {
        [176, 18, 28, 255]
    } else {
        [255, 19, 19, 255]
    };
    let dark_red = if hardcore {
        [110, 8, 16, 255]
    } else {
        [187, 19, 19, 255]
    };
    let glint = if hardcore {
        [232, 118, 118, 255]
    } else {
        [255, 200, 200, 255]
    };
    let (sw, sh) = screen;
    for (ry, row) in SPRITE.iter().enumerate() {
        for (rx, b) in row.bytes().enumerate() {
            let right_half = rx >= 5 || (rx == 4 && fill == 1);
            let col = match b {
                b'B' => Some([0, 0, 0, 255]),
                b'W' => Some(if fill >= 1 { glint } else { [46, 28, 28, 230] }),
                b'L' => Some(if fill == 2 || (fill >= 1 && !right_half) {
                    main_red
                } else {
                    [46, 28, 28, 230]
                }),
                b'R' => Some(if fill == 2 || (fill == 1 && rx < 4) {
                    if ry >= 5 { dark_red } else { main_red }
                } else {
                    [46, 28, 28, 230]
                }),
                _ => None,
            };
            if let Some(c) = col {
                push_rect_px(out, sw, sh, [x + rx as f32 * p, y + ry as f32 * p, p, p], c);
            }
        }
    }
}

fn push_mc_food_icon(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    x: f32,
    y: f32,
    p: f32,
    fill: u8,
) {
    const SPRITE: [&str; 9] = [
        "    BBB  ",
        "   BMMMB ",
        "  BMLMMMB",
        "  BMMMMMB",
        "  BMMMDMB",
        " BBMBBB  ",
        "BWB      ",
        "BWB      ",
        " BB      ",
    ];
    draw_mc_sprite_9x9(out, screen, x, y, p, &SPRITE, |b| match b {
        b'B' => Some([0, 0, 0, 255]),
        b'W' => Some(if fill >= 1 {
            [230, 224, 210, 255]
        } else {
            [54, 42, 34, 220]
        }),
        b'L' => Some(if fill == 2 {
            [214, 152, 92, 255]
        } else {
            [54, 42, 34, 220]
        }),
        b'M' => Some(if fill == 2 {
            [157, 109, 67, 255]
        } else if fill == 1 {
            [112, 76, 46, 230]
        } else {
            [54, 42, 34, 220]
        }),
        b'D' => Some(if fill == 2 {
            [116, 70, 38, 255]
        } else {
            [46, 36, 28, 220]
        }),
        _ => None,
    });
}

fn push_mc_armor_icon(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    x: f32,
    y: f32,
    p: f32,
    fill: u8,
) {
    const SPRITE: [&str; 9] = [
        "BB     BB",
        "BWBB BBWB",
        "BWMWBWMDB",
        " BMMMMDB ",
        " BMMMMDB ",
        " BMMMMDB ",
        " BMMMMDB ",
        " BDDDDDB ",
        "  BBBBB  ",
    ];
    let (sw, sh) = screen;
    for (ry, row) in SPRITE.iter().enumerate() {
        for (rx, b) in row.bytes().enumerate() {
            let active = fill == 2 || (fill == 1 && rx < 4);
            let col = match b {
                b'B' => Some([0, 0, 0, 255]),
                b'W' => Some(if active {
                    [244, 248, 255, 255]
                } else {
                    [46, 48, 54, 210]
                }),
                b'M' => Some(if active {
                    [186, 194, 206, 255]
                } else {
                    [46, 48, 54, 210]
                }),
                b'D' => Some(if active {
                    [124, 132, 146, 255]
                } else {
                    [36, 38, 44, 210]
                }),
                _ => None,
            };
            if let Some(c) = col {
                push_rect_px(out, sw, sh, [x + rx as f32 * p, y + ry as f32 * p, p, p], c);
            }
        }
    }
}

fn push_mc_bubble_icon(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    x: f32,
    y: f32,
    p: f32,
    full: bool,
) {
    const FULL: [&str; 9] = [
        "  BBBBB  ",
        " BWCBCBB ",
        "BWWCCCCB ",
        "BCCCCCCB ",
        "BCCCCDCB ",
        " BCDCCDB ",
        "  BBBBB  ",
        "         ",
        "         ",
    ];
    const EMPTY: [&str; 9] = [
        "  C   C  ",
        " C     C ",
        "         ",
        "C       C",
        "         ",
        " C     C ",
        "  C   C  ",
        "         ",
        "         ",
    ];
    if full {
        draw_mc_sprite_9x9(out, screen, x, y, p, &FULL, |b| match b {
            b'B' => Some([14, 48, 128, 240]),
            b'C' => Some([68, 152, 244, 225]),
            b'D' => Some([32, 92, 188, 235]),
            b'W' => Some([232, 248, 255, 255]),
            _ => None,
        });
    } else {
        draw_mc_sprite_9x9(out, screen, x, y, p, &EMPTY, |b| match b {
            b'C' => Some([120, 192, 255, 160]),
            _ => None,
        });
    }
}

/// Renders an animated violet-magenta enchanted glint shimmer band across an item slot icon.
fn push_slot_enchant_glint(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    rect: [f32; 4],
    phase: f32,
) {
    let (sw, sh) = screen;
    let [x, y, w, h] = rect;
    let pulse = 0.5 + 0.5 * (phase * 3.2).sin();
    let alpha = (68.0 + pulse * 58.0) as u8;
    // Soft violet sheen tint over the entire item icon
    push_rect_px(out, sw, sh, [x, y, w, h], [176, 86, 255, alpha / 2]);
    // Scrolling bright diagonal glint stripe
    let band_t = (phase * 0.75).rem_euclid(1.0);
    let band_x = x + band_t * (w - 6.0).max(2.0);
    push_rect_px(
        out,
        sw,
        sh,
        [band_x, y, 5.0f32.min(w), h],
        [226, 152, 255, alpha],
    );
}

#[cfg(test)]
mod offhand_tests {
    use super::*;

    #[test]
    fn offhand_fallback_emits_frame_only_without_real_hud_sprites() {
        let base = HudModel::default();
        let mut with_offhand = HudModel {
            offhand_slot: UiSlotDisplay {
                item_id: 1,
                count: 1,
                top_color: [180, 180, 180, 255],
                side_color: [120, 120, 120, 255],
                ..Default::default()
            },
            ..Default::default()
        };
        let base_layers = build_full_ui_vertices_layered(&base);
        let fb_layers = build_full_ui_vertices_layered(&with_offhand);
        // 3 beveled frame quads + 2 fallback icon quads = 5 quads = 30 vertices.
        assert_eq!(
            fb_layers.hotbar_base.len() - base_layers.hotbar_base.len(),
            30
        );

        // When real HUD sprites are active, hud_layout omits the fallback frame (no double border).
        with_offhand.has_real_hud_sprites = true;
        let sprite_base = build_full_ui_vertices_layered(&HudModel {
            has_real_hud_sprites: true,
            ..Default::default()
        });
        let sprite_off = build_full_ui_vertices_layered(&with_offhand);
        assert_eq!(
            sprite_off.hotbar_base.len() - sprite_base.hotbar_base.len(),
            12
        );
    }
}
