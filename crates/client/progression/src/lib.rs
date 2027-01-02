//! Client-side player progression, XP bar state, armor defense calculator, advancement
//! unlocking with bounded toast queue, Hardcore state flag, and saturating player statistics
//! for Solara-Client.

use solara_data::generated_items::id as item_id;
use std::collections::{HashMap, HashSet, VecDeque};

/// Maximum queued advancement toasts kept pending at once.
pub const MAX_TOAST_QUEUE_LEN: usize = 32;
/// Default Vanilla MC advancement toast display duration in seconds.
pub const DEFAULT_TOAST_DURATION_SECS: f32 = 5.0;
/// Hard cap on tracked unlocked advancement keys.
pub const MAX_TRACKED_ADVANCEMENTS: usize = 4_096;
/// Hard cap on distinct custom stat keys tracked client-side.
pub const MAX_CUSTOM_STATS: usize = 4_096;

/// Returns armor defense points (`0..=8`) granted by an MC `26.3` item ID when worn in an armor slot.
pub const fn armor_points_for_item(item_id: u32) -> u8 {
    match item_id {
        item_id::LEATHER_BOOTS => 1,
        item_id::LEATHER_LEGGINGS => 2,
        item_id::LEATHER_CHESTPLATE => 3,
        item_id::LEATHER_HELMET => 1,
        item_id::COPPER_BOOTS => 1,
        item_id::COPPER_LEGGINGS => 3,
        item_id::COPPER_CHESTPLATE => 4,
        item_id::COPPER_HELMET => 2,
        item_id::CHAINMAIL_BOOTS => 1,
        item_id::CHAINMAIL_LEGGINGS => 4,
        item_id::CHAINMAIL_CHESTPLATE => 5,
        item_id::CHAINMAIL_HELMET => 2,
        item_id::GOLDEN_BOOTS => 1,
        item_id::GOLDEN_LEGGINGS => 3,
        item_id::GOLDEN_CHESTPLATE => 5,
        item_id::GOLDEN_HELMET => 2,
        item_id::IRON_BOOTS => 2,
        item_id::IRON_LEGGINGS => 5,
        item_id::IRON_CHESTPLATE => 6,
        item_id::IRON_HELMET => 2,
        item_id::TURTLE_HELMET => 2,
        item_id::DIAMOND_BOOTS => 3,
        item_id::DIAMOND_LEGGINGS => 6,
        item_id::DIAMOND_CHESTPLATE => 8,
        item_id::DIAMOND_HELMET => 3,
        item_id::NETHERITE_BOOTS => 3,
        item_id::NETHERITE_LEGGINGS => 6,
        item_id::NETHERITE_CHESTPLATE => 8,
        item_id::NETHERITE_HELMET => 3,
        _ => 0,
    }
}

/// Live client-side armor & experience state synchronized from `SET_PLAYER_INVENTORY` and `SET_EXPERIENCE`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProgressionState {
    pub armor_items: [u32; 4],
    pub xp_progress: f32,
    pub xp_level: i32,
    pub total_xp: i32,
}

impl ProgressionState {
    pub fn set_armor_slot(&mut self, armor_idx: usize, item_id: u32) {
        if armor_idx < self.armor_items.len() {
            self.armor_items[armor_idx] = item_id;
        }
    }

    pub fn total_armor_points(&self) -> u8 {
        self.armor_items
            .iter()
            .copied()
            .fold(0u8, |acc, id| acc.saturating_add(armor_points_for_item(id)))
            .min(20)
    }

    /// Returns `xp_progress` sanitized into `[0.0, 1.0]` (`NaN` maps to `0.0`).
    pub fn sanitized_xp_progress(&self) -> f32 {
        if self.xp_progress.is_nan() {
            0.0
        } else {
            self.xp_progress.clamp(0.0, 1.0)
        }
    }

    /// Returns the Vanilla MC experience points required to advance from `level` to `level + 1`.
    pub const fn xp_needed_for_level(level: i32) -> i32 {
        if level <= 0 {
            7
        } else {
            let lv = level as i64;
            let raw = if level <= 15 {
                lv * 2 + 7
            } else if level <= 30 {
                lv * 5 - 38
            } else {
                lv * 9 - 158
            };
            if raw > i32::MAX as i64 {
                i32::MAX
            } else {
                raw as i32
            }
        }
    }
}

/// Single queued advancement toast notification.
#[derive(Debug, Clone, PartialEq)]
pub struct AdvancementToast {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub duration_secs: f32,
}

/// Bounded FIFO toast queue displaying one advancement toast at a time.
#[derive(Debug, Clone, Default)]
pub struct ToastQueue {
    active: Option<(AdvancementToast, f32)>,
    pending: VecDeque<AdvancementToast>,
}

impl ToastQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Enqueues a toast (sanitizing duration and evicting oldest pending toast if at capacity).
    pub fn push(&mut self, mut toast: AdvancementToast) {
        if toast.id.is_empty() {
            return;
        }
        toast.duration_secs = if toast.duration_secs.is_finite() && toast.duration_secs > 0.0 {
            toast.duration_secs.clamp(0.5, 30.0)
        } else {
            DEFAULT_TOAST_DURATION_SECS
        };
        if self
            .active
            .as_ref()
            .is_some_and(|(cur, _)| cur.id == toast.id)
            || self.pending.iter().any(|t| t.id == toast.id)
        {
            return;
        }
        if self.active.is_none() {
            let rem = toast.duration_secs;
            self.active = Some((toast, rem));
            return;
        }
        if self.pending.len() >= MAX_TOAST_QUEUE_LEN {
            self.pending.pop_front();
        }
        self.pending.push_back(toast);
    }

    /// Advances the active toast countdown; returns `true` when the active toast changed or cleared.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if !dt_secs.is_finite() || dt_secs <= 0.0 {
            return false;
        }
        let dt = dt_secs.min(1.0);
        let Some((_, rem)) = self.active.as_mut() else {
            return false;
        };
        *rem -= dt;
        if *rem <= 0.0 || !rem.is_finite() {
            self.active = self.pending.pop_front().map(|t| {
                let d = t.duration_secs;
                (t, d)
            });
            true
        } else {
            false
        }
    }

    pub fn active_toast(&self) -> Option<&AdvancementToast> {
        self.active.as_ref().map(|(t, _)| t)
    }

    pub fn active_remaining_secs(&self) -> f32 {
        self.active.as_ref().map_or(0.0, |(_, rem)| (*rem).max(0.0))
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    pub fn clear(&mut self) {
        self.active = None;
        self.pending.clear();
    }
}

/// Tracks unlocked advancements with duplicate-unlock idempotency, bounded toast queue, and Hardcore flag.
#[derive(Debug, Clone, Default)]
pub struct AdvancementTracker {
    unlocked: HashSet<String>,
    hardcore: bool,
    toasts: ToastQueue,
}

impl AdvancementTracker {
    pub fn new(hardcore: bool) -> Self {
        Self {
            unlocked: HashSet::new(),
            hardcore,
            toasts: ToastQueue::new(),
        }
    }

    pub fn is_hardcore(&self) -> bool {
        self.hardcore
    }

    pub fn set_hardcore(&mut self, hardcore: bool) {
        self.hardcore = hardcore;
    }

    /// Unlocks an advancement once; returns `true` only on the first unlock (and enqueues its toast).
    pub fn unlock(&mut self, id: &str, title: &str, subtitle: &str) -> bool {
        if id.is_empty()
            || self.unlocked.contains(id)
            || self.unlocked.len() >= MAX_TRACKED_ADVANCEMENTS
        {
            return false;
        }
        self.unlocked.insert(id.to_owned());
        self.toasts.push(AdvancementToast {
            id: id.to_owned(),
            title: title.to_owned(),
            subtitle: subtitle.to_owned(),
            duration_secs: DEFAULT_TOAST_DURATION_SECS,
        });
        true
    }

    pub fn revoke(&mut self, id: &str) -> bool {
        self.unlocked.remove(id)
    }

    pub fn is_unlocked(&self, id: &str) -> bool {
        self.unlocked.contains(id)
    }

    pub fn unlocked_count(&self) -> usize {
        self.unlocked.len()
    }

    pub fn step_toasts(&mut self, dt_secs: f32) -> bool {
        self.toasts.step(dt_secs)
    }

    pub fn active_toast(&self) -> Option<&AdvancementToast> {
        self.toasts.active_toast()
    }

    pub fn toasts(&self) -> &ToastQueue {
        &self.toasts
    }
}

/// Saturating client-side player statistics tracker preventing integer overflow on large deltas.
#[derive(Debug, Clone, Default)]
pub struct PlayerStats {
    pub blocks_mined: u64,
    pub blocks_placed: u64,
    pub mobs_killed: u64,
    pub deaths: u64,
    pub distance_walked_cm: u64,
    pub play_time_ticks: u64,
    custom: HashMap<String, u64>,
}

impl PlayerStats {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_blocks_mined(&mut self, delta: u64) -> u64 {
        self.blocks_mined = self.blocks_mined.saturating_add(delta);
        self.blocks_mined
    }

    pub fn add_blocks_placed(&mut self, delta: u64) -> u64 {
        self.blocks_placed = self.blocks_placed.saturating_add(delta);
        self.blocks_placed
    }

    pub fn add_mobs_killed(&mut self, delta: u64) -> u64 {
        self.mobs_killed = self.mobs_killed.saturating_add(delta);
        self.mobs_killed
    }

    pub fn record_death(&mut self) -> u64 {
        self.deaths = self.deaths.saturating_add(1);
        self.deaths
    }

    pub fn add_distance_walked_cm(&mut self, delta: u64) -> u64 {
        self.distance_walked_cm = self.distance_walked_cm.saturating_add(delta);
        self.distance_walked_cm
    }

    pub fn add_play_time_ticks(&mut self, delta: u64) -> u64 {
        self.play_time_ticks = self.play_time_ticks.saturating_add(delta);
        self.play_time_ticks
    }

    pub fn increment_custom(&mut self, key: &str, delta: u64) -> u64 {
        if key.is_empty() {
            return 0;
        }
        if let Some(val) = self.custom.get_mut(key) {
            *val = val.saturating_add(delta);
            return *val;
        }
        if self.custom.len() >= MAX_CUSTOM_STATS {
            return 0;
        }
        self.custom.insert(key.to_owned(), delta);
        delta
    }

    pub fn get_custom(&self, key: &str) -> u64 {
        self.custom.get(key).copied().unwrap_or(0)
    }

    pub fn custom_count(&self) -> usize {
        self.custom.len()
    }

    /// Returns `true` when Hardcore mode is active and at least one death has been recorded.
    pub const fn is_hardcore_locked(&self, hardcore: bool) -> bool {
        hardcore && self.deaths > 0
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_full_iron_and_diamond_armor_points() {
        let mut p = ProgressionState::default();
        p.set_armor_slot(0, item_id::IRON_BOOTS);
        p.set_armor_slot(1, item_id::IRON_LEGGINGS);
        p.set_armor_slot(2, item_id::IRON_CHESTPLATE);
        p.set_armor_slot(3, item_id::IRON_HELMET);
        assert_eq!(p.total_armor_points(), 15);

        p.set_armor_slot(0, item_id::DIAMOND_BOOTS);
        p.set_armor_slot(1, item_id::DIAMOND_LEGGINGS);
        p.set_armor_slot(2, item_id::DIAMOND_CHESTPLATE);
        p.set_armor_slot(3, item_id::DIAMOND_HELMET);
        assert_eq!(p.total_armor_points(), 20);
    }

    #[test]
    fn computes_all_mc_26_3_armor_tiers_and_guards_slot_bounds() {
        let sets = [
            (
                [
                    item_id::LEATHER_BOOTS,
                    item_id::LEATHER_LEGGINGS,
                    item_id::LEATHER_CHESTPLATE,
                    item_id::LEATHER_HELMET,
                ],
                7,
            ),
            (
                [
                    item_id::COPPER_BOOTS,
                    item_id::COPPER_LEGGINGS,
                    item_id::COPPER_CHESTPLATE,
                    item_id::COPPER_HELMET,
                ],
                10,
            ),
            (
                [
                    item_id::CHAINMAIL_BOOTS,
                    item_id::CHAINMAIL_LEGGINGS,
                    item_id::CHAINMAIL_CHESTPLATE,
                    item_id::CHAINMAIL_HELMET,
                ],
                12,
            ),
            (
                [
                    item_id::GOLDEN_BOOTS,
                    item_id::GOLDEN_LEGGINGS,
                    item_id::GOLDEN_CHESTPLATE,
                    item_id::GOLDEN_HELMET,
                ],
                11,
            ),
            (
                [
                    item_id::NETHERITE_BOOTS,
                    item_id::NETHERITE_LEGGINGS,
                    item_id::NETHERITE_CHESTPLATE,
                    item_id::NETHERITE_HELMET,
                ],
                20,
            ),
        ];
        for (items, expected) in sets {
            let mut p = ProgressionState::default();
            for (idx, item) in items.into_iter().enumerate() {
                p.set_armor_slot(idx, item);
            }
            assert_eq!(p.total_armor_points(), expected);
        }
        assert_eq!(armor_points_for_item(item_id::TURTLE_HELMET), 2);
        let mut p = ProgressionState::default();
        p.set_armor_slot(99, item_id::DIAMOND_CHESTPLATE);
        assert_eq!(p.total_armor_points(), 0);
    }

    #[test]
    fn sanitizes_xp_progress_and_level_thresholds() {
        let mut p = ProgressionState {
            xp_progress: f32::NAN,
            ..Default::default()
        };
        assert_eq!(p.sanitized_xp_progress(), 0.0);
        p.xp_progress = f32::INFINITY;
        assert_eq!(p.sanitized_xp_progress(), 1.0);
        p.xp_progress = -0.5;
        assert_eq!(p.sanitized_xp_progress(), 0.0);

        assert_eq!(ProgressionState::xp_needed_for_level(0), 7);
        assert_eq!(ProgressionState::xp_needed_for_level(15), 37);
        assert_eq!(ProgressionState::xp_needed_for_level(16), 42);
        assert_eq!(ProgressionState::xp_needed_for_level(30), 112);
        assert_eq!(ProgressionState::xp_needed_for_level(31), 121);
        assert_eq!(ProgressionState::xp_needed_for_level(i32::MIN), 7);
        assert_eq!(ProgressionState::xp_needed_for_level(i32::MAX), i32::MAX);
    }

    #[test]
    fn advancement_unlock_is_idempotent_and_toast_queue_is_bounded() {
        let mut tracker = AdvancementTracker::new(true);
        assert!(tracker.is_hardcore());
        assert!(!tracker.unlock("", "Empty", "Ignored"));
        assert!(tracker.unlock("story/mine_stone", "Stone Age", "Mine stone"));
        assert!(!tracker.unlock("story/mine_stone", "Stone Age", "Duplicate"));
        assert_eq!(tracker.unlocked_count(), 1);
        assert_eq!(tracker.toasts().pending_len(), 0);
        assert_eq!(
            tracker.active_toast().map(|t| t.id.as_str()),
            Some("story/mine_stone")
        );

        assert!(tracker.revoke("story/mine_stone"));
        assert!(!tracker.is_unlocked("story/mine_stone"));
        assert!(tracker.unlock("story/mine_stone", "Stone Age", "Re-unlocked"));

        // Duplicate active toast ID is not re-enqueued; queue remains bounded.
        assert_eq!(tracker.toasts().pending_len(), 0);
        for i in 0..(MAX_TOAST_QUEUE_LEN + 10) {
            let id = format!("story/adv_{i}");
            assert!(tracker.unlock(&id, "Adv", "Sub"));
        }
        assert_eq!(tracker.toasts().pending_len(), MAX_TOAST_QUEUE_LEN);

        // NaN/negative dt are ignored; advancing past 5s switches to the next toast.
        assert!(!tracker.step_toasts(f32::NAN));
        assert!(!tracker.step_toasts(-1.0));
        for _ in 0..4 {
            assert!(!tracker.step_toasts(1.0));
        }
        assert!(tracker.step_toasts(1.0));
        assert_ne!(
            tracker.active_toast().map(|t| t.id.as_str()),
            Some("story/mine_stone")
        );

        let mut tq = ToastQueue::new();
        tq.push(AdvancementToast {
            id: "a".into(),
            title: "A".into(),
            subtitle: "B".into(),
            duration_secs: f32::NAN,
        });
        assert!((tq.active_remaining_secs() - DEFAULT_TOAST_DURATION_SECS).abs() < 1e-4);
    }

    #[test]
    fn stats_saturate_on_overflow_and_check_hardcore_lock() {
        let mut stats = PlayerStats::new();
        assert!(!stats.is_hardcore_locked(true));
        assert_eq!(stats.add_blocks_mined(u64::MAX), u64::MAX);
        assert_eq!(stats.add_blocks_mined(10), u64::MAX);
        assert_eq!(stats.add_blocks_placed(u64::MAX), u64::MAX);
        assert_eq!(stats.add_blocks_placed(1), u64::MAX);
        assert_eq!(stats.add_mobs_killed(u64::MAX), u64::MAX);
        assert_eq!(stats.add_mobs_killed(5), u64::MAX);
        assert_eq!(stats.add_distance_walked_cm(u64::MAX), u64::MAX);
        assert_eq!(stats.add_distance_walked_cm(42), u64::MAX);
        assert_eq!(stats.add_play_time_ticks(u64::MAX), u64::MAX);
        assert_eq!(stats.add_play_time_ticks(20), u64::MAX);

        assert_eq!(stats.increment_custom("custom:jumps", u64::MAX), u64::MAX);
        assert_eq!(stats.increment_custom("custom:jumps", 7), u64::MAX);
        assert_eq!(stats.get_custom("custom:jumps"), u64::MAX);
        assert_eq!(stats.increment_custom("", 5), 0);

        stats.deaths = u64::MAX;
        assert_eq!(stats.record_death(), u64::MAX);
        assert!(stats.is_hardcore_locked(true));
        assert!(!stats.is_hardcore_locked(false));

        for i in 0..(MAX_CUSTOM_STATS + 20) {
            let _ = stats.increment_custom(&format!("k{i}"), 1);
        }
        assert_eq!(stats.custom_count(), MAX_CUSTOM_STATS);
    }
}
