//! Phase 34 utility block entities & station helpers:
//! Signs & Hanging Signs, Lecterns & Books, Banners & Loom, Stonecutter,
//! Maps & Cartography Table, Campfires, Candles, Decorated Pots,
//! Chiseled Bookshelves, and weight-based Bundles.

use server_inventory::ItemStack;
use solara_data::generated_items::id as item_id;

/// Standing, wall, or hanging sign with front and back 4-line text, dye color, glow, and wax lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignBlockEntity {
    pub front_lines: [String; 4],
    pub back_lines: [String; 4],
    pub front_dye_rgba: [u8; 4],
    pub back_dye_rgba: [u8; 4],
    pub front_glowing: bool,
    pub back_glowing: bool,
    pub waxed: bool,
}

impl Default for SignBlockEntity {
    fn default() -> Self {
        Self {
            front_lines: std::array::from_fn(|_| String::new()),
            back_lines: std::array::from_fn(|_| String::new()),
            front_dye_rgba: [24, 24, 24, 255],
            back_dye_rgba: [24, 24, 24, 255],
            front_glowing: false,
            back_glowing: false,
            waxed: false,
        }
    }
}

impl SignBlockEntity {
    pub const MAX_LINE_CHARS: usize = 32;

    pub fn set_line(&mut self, front: bool, row: usize, text: &str) -> bool {
        if self.waxed || row >= 4 {
            return false;
        }
        let clipped: String = text.chars().take(Self::MAX_LINE_CHARS).collect();
        if front {
            self.front_lines[row] = clipped;
        } else {
            self.back_lines[row] = clipped;
        }
        true
    }

    pub fn set_glowing(&mut self, front: bool, glowing: bool) -> bool {
        if self.waxed {
            return false;
        }
        if front {
            self.front_glowing = glowing;
        } else {
            self.back_glowing = glowing;
        }
        true
    }

    pub fn wax(&mut self) -> bool {
        if self.waxed {
            return false;
        }
        self.waxed = true;
        true
    }
}

/// Lectern holding a writable or written book with comparator signal (`1..=15`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LecternBlockEntity {
    pub title: Option<String>,
    pub author: Option<String>,
    pub pages: Vec<String>,
    pub current_page: usize,
    pub has_book: bool,
}

impl LecternBlockEntity {
    pub fn place_book(
        &mut self,
        title: Option<String>,
        author: Option<String>,
        pages: Vec<String>,
    ) -> bool {
        if self.has_book {
            return false;
        }
        self.title = title;
        self.author = author;
        self.pages = if pages.is_empty() {
            vec![String::new()]
        } else {
            pages
        };
        self.current_page = 0;
        self.has_book = true;
        true
    }

    pub fn take_book(&mut self) -> Option<Vec<String>> {
        if !self.has_book {
            return None;
        }
        self.has_book = false;
        self.title = None;
        self.author = None;
        self.current_page = 0;
        Some(std::mem::take(&mut self.pages))
    }

    pub fn set_page(&mut self, page: usize) {
        if self.has_book && !self.pages.is_empty() {
            self.current_page = page.min(self.pages.len() - 1);
        }
    }

    /// Official Vanilla comparator output (`0` if empty, `15` for a 1-page book, `1..=15` scaled).
    pub fn comparator_power(&self) -> u8 {
        if !self.has_book || self.pages.is_empty() {
            return 0;
        }
        if self.pages.len() == 1 {
            return 15;
        }
        let page = self.current_page.min(self.pages.len() - 1);
        ((page as u128 * 14) / (self.pages.len() - 1) as u128) as u8 + 1
    }
}

/// Banner layer & Loom crafting (`MAX_BANNER_LAYERS = 6`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BannerLayer {
    pub pattern: String,
    pub dye_id: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BannerBlockEntity {
    pub base_dye_id: u8,
    pub layers: Vec<BannerLayer>,
}

impl BannerBlockEntity {
    pub const MAX_LAYERS: usize = 6;

    pub fn apply_loom_pattern(&mut self, pattern: &str, dye_id: u8) -> bool {
        if self.layers.len() >= Self::MAX_LAYERS {
            return false;
        }
        self.layers.push(BannerLayer {
            pattern: pattern.to_string(),
            dye_id: dye_id & 0x0F,
        });
        true
    }
}

/// Clean-room Stonecutter conversion outputs `(output_item_id, output_count)` for common materials.
pub fn stonecutter_outputs_for(input_item_id: u32) -> &'static [(u32, u8)] {
    match input_item_id {
        item_id::STONE => &[
            (item_id::STONE_BRICKS, 1),
            (item_id::CHISELED_STONE_BRICKS, 1),
            (item_id::STONE_SLAB, 2),
            (item_id::STONE_STAIRS, 1),
            (item_id::STONE_BRICK_SLAB, 2),
            (item_id::STONE_BRICK_STAIRS, 1),
            (item_id::STONE_BRICK_WALL, 1),
        ],
        item_id::COBBLESTONE => &[
            (item_id::COBBLESTONE_SLAB, 2),
            (item_id::COBBLESTONE_STAIRS, 1),
            (item_id::COBBLESTONE_WALL, 1),
        ],
        item_id::COBBLED_DEEPSLATE => &[
            (item_id::POLISHED_DEEPSLATE, 1),
            (item_id::DEEPSLATE_BRICKS, 1),
            (item_id::DEEPSLATE_TILES, 1),
            (item_id::CHISELED_DEEPSLATE, 1),
            (item_id::COBBLED_DEEPSLATE_SLAB, 2),
            (item_id::COBBLED_DEEPSLATE_STAIRS, 1),
            (item_id::COBBLED_DEEPSLATE_WALL, 1),
        ],
        item_id::COPPER_BLOCK => &[
            (item_id::CUT_COPPER, 4),
            (item_id::CHISELED_COPPER, 4),
            (item_id::COPPER_GRATE, 4),
            (item_id::CUT_COPPER_SLAB, 8),
            (item_id::CUT_COPPER_STAIRS, 4),
        ],
        item_id::TUFF => &[
            (item_id::POLISHED_TUFF, 1),
            (item_id::TUFF_BRICKS, 1),
            (item_id::CHISELED_TUFF, 1),
            (item_id::TUFF_SLAB, 2),
            (item_id::TUFF_STAIRS, 1),
            (item_id::TUFF_WALL, 1),
        ],
        item_id::QUARTZ_BLOCK => &[
            (item_id::QUARTZ_BRICKS, 1),
            (item_id::QUARTZ_PILLAR, 1),
            (item_id::CHISELED_QUARTZ_BLOCK, 1),
            (item_id::QUARTZ_SLAB, 2),
            (item_id::QUARTZ_STAIRS, 1),
        ],
        _ => &[],
    }
}

/// Filled Map canvas (`128x128`) & Cartography Table operations (`scale 0..=4`, clone, lock).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapCanvas {
    pub map_id: i32,
    pub scale: u8,
    pub locked: bool,
    pub center_x: i32,
    pub center_z: i32,
    pub colors: Vec<u8>,
}

impl MapCanvas {
    pub const SIDE: usize = 128;

    pub fn new(map_id: i32, center_x: i32, center_z: i32) -> Self {
        Self {
            map_id,
            scale: 0,
            locked: false,
            center_x,
            center_z,
            colors: vec![0u8; Self::SIDE * Self::SIDE],
        }
    }

    pub fn cartography_zoom(&mut self) -> bool {
        if self.locked || self.scale >= 4 {
            return false;
        }
        self.scale += 1;
        true
    }

    pub fn cartography_lock(&mut self) -> bool {
        if self.locked {
            return false;
        }
        self.locked = true;
        true
    }

    pub fn cartography_clone(&self) -> Self {
        self.clone()
    }
}

/// Campfire with `4` cooking slots (`600` gt cook time) and hay-bale signal-smoke detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampfireBlockEntity {
    pub lit: bool,
    pub signal_fire: bool,
    pub items: [ItemStack; 4],
    pub progress_ticks: [u16; 4],
}

impl Default for CampfireBlockEntity {
    fn default() -> Self {
        Self {
            lit: true,
            signal_fire: false,
            items: [ItemStack::EMPTY; 4],
            progress_ticks: [0; 4],
        }
    }
}

impl CampfireBlockEntity {
    pub const COOK_TIME_TICKS: u16 = 600;

    fn cook_output_for(raw_item_id: u32) -> Option<u32> {
        match raw_item_id {
            item_id::BEEF => Some(item_id::COOKED_BEEF),
            item_id::PORKCHOP => Some(item_id::COOKED_PORKCHOP),
            item_id::CHICKEN => Some(item_id::COOKED_CHICKEN),
            item_id::MUTTON => Some(item_id::COOKED_MUTTON),
            item_id::RABBIT => Some(item_id::COOKED_RABBIT),
            item_id::COD => Some(item_id::COOKED_COD),
            item_id::SALMON => Some(item_id::COOKED_SALMON),
            item_id::POTATO => Some(item_id::BAKED_POTATO),
            item_id::KELP => Some(item_id::DRIED_KELP),
            _ => None,
        }
    }

    pub fn try_insert(&mut self, stack: ItemStack) -> bool {
        if !self.lit || stack.is_empty() || Self::cook_output_for(stack.item_id).is_none() {
            return false;
        }
        for i in 0..4 {
            if self.items[i].is_empty() {
                self.items[i] = stack.with_count(1);
                self.progress_ticks[i] = 0;
                return true;
            }
        }
        false
    }

    /// Advances cooking progress on all lit campfire slots; returns freshly cooked outputs.
    pub fn tick_cook(&mut self) -> Vec<ItemStack> {
        let mut done = Vec::new();
        if !self.lit {
            return done;
        }
        for i in 0..4 {
            if self.items[i].is_empty() {
                continue;
            }
            let Some(out_id) = Self::cook_output_for(self.items[i].item_id) else {
                continue;
            };
            self.progress_ticks[i] = self.progress_ticks[i].saturating_add(1);
            if self.progress_ticks[i] >= Self::COOK_TIME_TICKS {
                self.items[i] = ItemStack::EMPTY;
                self.progress_ticks[i] = 0;
                done.push(ItemStack::new(out_id, 1));
            }
        }
        done
    }
}

/// Candle cluster state (`count 1..=4`, `lit`, emissive light `3 * count`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandleState {
    pub count: u8,
    pub lit: bool,
}

impl Default for CandleState {
    fn default() -> Self {
        Self {
            count: 1,
            lit: false,
        }
    }
}

impl CandleState {
    pub fn add_candle(&mut self) -> bool {
        if self.count >= 4 {
            return false;
        }
        self.count = self.count.saturating_add(1);
        true
    }

    pub const fn light_level(self) -> u8 {
        if self.lit {
            let clamped = if self.count > 4 { 4 } else { self.count };
            clamped * 3
        } else {
            0
        }
    }
}

/// Decorated Pot with `4` optional pottery sherd IDs and a single internal item slot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DecoratedPotBlockEntity {
    pub sherds: [Option<u32>; 4],
    pub item: ItemStack,
}

impl DecoratedPotBlockEntity {
    pub fn insert_one(&mut self, stack: ItemStack) -> bool {
        if stack.is_empty() {
            return false;
        }
        let max_s = stack.max_stack_size();
        if self.item.is_empty() {
            self.item = stack.with_count(1);
            true
        } else if self.item.can_stack_with(&stack) && self.item.count < max_s {
            self.item.count = self.item.count.saturating_add(1);
            true
        } else {
            false
        }
    }

    pub fn comparator_power(&self) -> u8 {
        if self.item.is_empty() {
            0
        } else {
            let max_s = u16::from(self.item.max_stack_size().max(1));
            let count = u16::from(self.item.count).min(max_s);
            ((count * 14) / max_s) as u8 + 1
        }
    }
}

/// Chiseled Bookshelf with `6` individual book slots and `last_interacted_slot` comparator (`1..=6`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChiseledBookshelfBlockEntity {
    pub slots: [ItemStack; 6],
    pub last_interacted_slot: Option<u8>,
}

impl ChiseledBookshelfBlockEntity {
    const fn is_bookshelf_book(id: u32) -> bool {
        matches!(
            id,
            item_id::BOOK
                | item_id::WRITABLE_BOOK
                | item_id::WRITTEN_BOOK
                | item_id::ENCHANTED_BOOK
                | item_id::KNOWLEDGE_BOOK
        )
    }

    pub fn occupied_mask(&self) -> u8 {
        let mut mask = 0u8;
        for (i, s) in self.slots.iter().enumerate() {
            if !s.is_empty() {
                mask |= 1 << i;
            }
        }
        mask
    }

    pub fn interact_slot(&mut self, slot: usize, book: Option<ItemStack>) -> Option<ItemStack> {
        if slot >= 6 {
            return book;
        }
        if self.slots[slot].is_empty() {
            if let Some(b) = book.filter(|s| !s.is_empty()) {
                if !Self::is_bookshelf_book(b.item_id) {
                    return Some(b);
                }
                self.slots[slot] = b.with_count(1);
                self.last_interacted_slot = Some(slot as u8);
                return None;
            }
            None
        } else {
            let taken = self.slots[slot];
            self.slots[slot] = ItemStack::EMPTY;
            self.last_interacted_slot = Some(slot as u8);
            Some(taken)
        }
    }

    pub fn comparator_power(&self) -> u8 {
        self.last_interacted_slot
            .filter(|&s| s < 6)
            .map_or(0, |s| s + 1)
    }
}
