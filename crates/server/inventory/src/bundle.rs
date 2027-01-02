//! Clean-room weight-based Bundle pouch (`64` weight units max: `1` per 64-stackable item,
//! `4` per 16-stackable item, `64` per unstackable item).

use crate::ItemStack;
use solara_data::generated_items::id as item_id;

pub const BUNDLE_MAX_WEIGHT: u32 = 64;

const fn is_bundle_item(id: u32) -> bool {
    matches!(id, item_id::BUNDLE..=item_id::BLACK_BUNDLE)
}

/// Computes the per-item weight of `stack` inside a Bundle.
pub fn bundle_item_weight(stack: ItemStack) -> u32 {
    if stack.is_empty() {
        return 0;
    }
    match stack.max_stack_size() {
        1 => 64,
        16 => 4,
        _ => 1,
    }
}

/// Ordered LIFO Bundle contents (`pop_last` removes the most recently inserted stack).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BundleContents {
    entries: Vec<ItemStack>,
}

impl BundleContents {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entries(&self) -> &[ItemStack] {
        &self.entries
    }

    pub fn used_weight(&self) -> u32 {
        self.entries.iter().fold(0u32, |acc, &s| {
            acc.saturating_add(bundle_item_weight(s).saturating_mul(u32::from(s.count)))
        })
    }

    pub fn free_weight(&self) -> u32 {
        BUNDLE_MAX_WEIGHT.saturating_sub(self.used_weight())
    }

    /// Inserts as many units from `stack` as fit within `BUNDLE_MAX_WEIGHT`.
    /// Returns the leftover `ItemStack` (or `ItemStack::EMPTY` if all fit).
    pub fn try_insert(&mut self, stack: ItemStack) -> ItemStack {
        if stack.is_empty() {
            return ItemStack::EMPTY;
        }
        // Prevent recursive nesting of bundles or shulker boxes (no nested payload storage).
        if is_bundle_item(stack.item_id) || solara_data::is_shulker_box_item(stack.item_id) {
            return stack;
        }
        let unit_w = bundle_item_weight(stack);
        if unit_w == 0 {
            return stack;
        }
        let can_fit = (self.free_weight() / unit_w).min(u32::from(stack.count)) as u8;
        if can_fit == 0 {
            return stack;
        }
        let max_s = stack.max_stack_size();
        if max_s > 1
            && let Some(existing) = self
                .entries
                .iter_mut()
                .find(|e| e.can_stack_with(&stack) && e.count < e.max_stack_size())
        {
            let room = existing.max_stack_size().saturating_sub(existing.count);
            let merge = can_fit.min(room);
            existing.count = existing.count.saturating_add(merge);
            let mut rest = can_fit.saturating_sub(merge);
            while rest > 0 {
                let take = rest.min(max_s);
                self.entries.push(stack.with_count(take));
                rest = rest.saturating_sub(take);
            }
        } else {
            let mut rest = can_fit;
            while rest > 0 {
                let take = rest.min(max_s);
                self.entries.push(stack.with_count(take));
                rest = rest.saturating_sub(take);
            }
        }
        let leftover = stack.count.saturating_sub(can_fit);
        if leftover == 0 {
            ItemStack::EMPTY
        } else {
            stack.with_count(leftover)
        }
    }

    /// Removes and returns the last inserted stack (LIFO), matching Vanilla right-click extract.
    pub fn pop_last(&mut self) -> Option<ItemStack> {
        self.entries.pop()
    }
}
