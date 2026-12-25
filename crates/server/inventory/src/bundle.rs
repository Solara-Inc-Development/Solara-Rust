//! Clean-room weight-based Bundle pouch (`64` weight units max: `1` per 64-stackable item,
//! `4` per 16-stackable item, `64` per unstackable item).

use crate::ItemStack;

pub const BUNDLE_MAX_WEIGHT: u32 = 64;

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
        self.entries
            .iter()
            .map(|&s| bundle_item_weight(s) * u32::from(s.count))
            .sum()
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
        let unit_w = bundle_item_weight(stack);
        if unit_w == 0 {
            return stack;
        }
        let can_fit = (self.free_weight() / unit_w).min(u32::from(stack.count)) as u8;
        if can_fit == 0 {
            return stack;
        }
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|e| e.item_id == stack.item_id && e.damage == stack.damage)
            && existing.count < existing.max_stack_size()
        {
            let room = existing.max_stack_size() - existing.count;
            let merge = can_fit.min(room);
            existing.count += merge;
            let mut rest = can_fit - merge;
            while rest > 0 {
                let take = rest.min(stack.max_stack_size());
                let mut part = stack;
                part.count = take;
                self.entries.push(part);
                rest -= take;
            }
        } else {
            let mut rest = can_fit;
            while rest > 0 {
                let take = rest.min(stack.max_stack_size());
                let mut part = stack;
                part.count = take;
                self.entries.push(part);
                rest -= take;
            }
        }
        let leftover = stack.count - can_fit;
        if leftover == 0 {
            ItemStack::EMPTY
        } else {
            let mut out = stack;
            out.count = leftover;
            out
        }
    }

    /// Removes and returns the last inserted stack (LIFO), matching Vanilla right-click extract.
    pub fn pop_last(&mut self) -> Option<ItemStack> {
        self.entries.pop()
    }
}
