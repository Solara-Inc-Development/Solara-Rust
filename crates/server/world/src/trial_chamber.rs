//! Trial Chambers systems: Trial Spawner lifecycle (normal & ominous),
//! Vault & Ominous Vault per-player unlocks, MC `26.3` block-state mappings,
//! and deterministic reward loot tables (including Heavy Core & armor trims).

use solara_data::generated_items::id as item_id;
use std::collections::{HashMap, HashSet};

/// Exact MC `26.3` `minecraft:trial_spawner` states (`35507..=35518`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TrialSpawnerState {
    Inactive = 0,
    WaitingForPlayers = 1,
    Active = 2,
    WaitingForRewardEjection = 3,
    EjectingReward = 4,
    Cooldown = 5,
}

impl TrialSpawnerState {
    #[inline]
    pub const fn block_state_id(self, ominous: bool) -> u32 {
        let base = if ominous { 35507 } else { 35513 };
        base + (self as u32)
    }
}

/// Exact MC `26.3` `minecraft:vault` states (`35519..=35550`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum VaultState {
    Inactive = 0,
    Active = 1,
    Unlocking = 2,
    Ejecting = 3,
}

impl VaultState {
    /// Facing index matches MC `26.3` block state order: `0=north, 1=south, 2=west, 3=east`.
    #[inline]
    pub const fn block_state_id(self, facing: u8, ominous: bool) -> u32 {
        let f = (facing & 3) as u32;
        let omin_off = if ominous { 0 } else { 4 };
        35519 + f * 8 + omin_off + (self as u32)
    }
}

/// Active Trial Spawner tracked by block position.
#[derive(Debug, Clone)]
pub struct TrialSpawnerInstance {
    pub state: TrialSpawnerState,
    pub ominous: bool,
    pub total_mobs: u8,
    pub mobs_defeated: u8,
    pub cooldown_until_tick: u64,
}

impl TrialSpawnerInstance {
    pub const COOLDOWN_TICKS: u64 = 36_000;

    pub const fn new(ominous: bool, total_mobs: u8) -> Self {
        Self {
            state: TrialSpawnerState::WaitingForPlayers,
            ominous,
            total_mobs: if total_mobs == 0 { 3 } else { total_mobs },
            mobs_defeated: 0,
            cooldown_until_tick: 0,
        }
    }

    pub fn try_activate(&mut self, tick: u64, ominous: bool) -> bool {
        if self.state == TrialSpawnerState::Cooldown && tick < self.cooldown_until_tick {
            return false;
        }
        if matches!(
            self.state,
            TrialSpawnerState::Inactive
                | TrialSpawnerState::WaitingForPlayers
                | TrialSpawnerState::Cooldown
        ) {
            self.ominous = ominous || self.ominous;
            self.mobs_defeated = 0;
            self.state = TrialSpawnerState::Active;
            return true;
        }
        false
    }

    /// Records a defeated trial mob; returns `Some(key_item_id)` when the wave finishes.
    pub fn record_mob_defeated(&mut self, tick: u64) -> Option<u32> {
        if self.state != TrialSpawnerState::Active {
            return None;
        }
        self.mobs_defeated = self.mobs_defeated.saturating_add(1);
        if self.mobs_defeated >= self.total_mobs {
            self.state = TrialSpawnerState::Cooldown;
            self.cooldown_until_tick = tick.saturating_add(Self::COOLDOWN_TICKS);
            return Some(if self.ominous {
                item_id::OMINOUS_TRIAL_KEY
            } else {
                item_id::TRIAL_KEY
            });
        }
        None
    }

    pub fn tick_cooldown(&mut self, tick: u64) -> bool {
        if self.state == TrialSpawnerState::Cooldown && tick >= self.cooldown_until_tick {
            self.state = TrialSpawnerState::WaitingForPlayers;
            self.mobs_defeated = 0;
            self.ominous = false;
            return true;
        }
        false
    }
}

/// Active Vault or Ominous Vault tracked by block position with per-player claim memory.
#[derive(Debug, Clone)]
pub struct VaultInstance {
    pub state: VaultState,
    pub ominous: bool,
    pub facing: u8,
    pub rewarded_players: HashSet<[u8; 16]>,
}

impl VaultInstance {
    pub fn new(ominous: bool, facing: u8) -> Self {
        Self {
            state: VaultState::Active,
            ominous,
            facing: facing & 3,
            rewarded_players: HashSet::new(),
        }
    }

    pub const fn required_key(&self) -> u32 {
        if self.ominous {
            item_id::OMINOUS_TRIAL_KEY
        } else {
            item_id::TRIAL_KEY
        }
    }

    /// Attempts to unlock the Vault for `player_uuid` using `key_item_id`.
    /// Returns deterministic `(item_id, count)` rewards on success, or `None` if already claimed or wrong key.
    pub fn try_unlock(
        &mut self,
        player_uuid: [u8; 16],
        key_item_id: u32,
        rng_seed: u64,
    ) -> Option<Vec<(u32, u8)>> {
        if key_item_id != self.required_key() || self.rewarded_players.contains(&player_uuid) {
            return None;
        }
        self.rewarded_players.insert(player_uuid);
        self.state = VaultState::Ejecting;
        Some(roll_vault_loot(self.ominous, rng_seed))
    }
}

/// Deterministic MC `26.3` Vault / Ominous Vault loot roll.
pub fn roll_vault_loot(ominous: bool, seed: u64) -> Vec<(u32, u8)> {
    let mut h = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ if ominous { 0x0AA1 } else { 0x721A };
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let r = h % 100;
    if ominous {
        let mut out = vec![(item_id::WIND_CHARGE, 8 + ((h >> 8) % 5) as u8)];
        if r < 15 {
            out.push((item_id::HEAVY_CORE, 1));
        } else if r < 35 {
            out.push((item_id::FLOW_ARMOR_TRIM_SMITHING_TEMPLATE, 1));
        } else if r < 55 {
            out.push((item_id::OMINOUS_BOTTLE, 1));
        } else if r < 80 {
            out.push((item_id::EMERALD_BLOCK, 1));
        } else {
            out.push((item_id::DIAMOND, 2 + ((h >> 12) % 3) as u8));
        }
        out.push((item_id::BREEZE_ROD, 2 + ((h >> 16) % 3) as u8));
        out
    } else {
        let mut out = vec![(item_id::EMERALD, 3 + ((h >> 8) % 4) as u8)];
        if r < 20 {
            out.push((item_id::BOLT_ARMOR_TRIM_SMITHING_TEMPLATE, 1));
        } else if r < 45 {
            out.push((item_id::WIND_CHARGE, 4 + ((h >> 12) % 5) as u8));
        } else if r < 70 {
            out.push((item_id::GOLDEN_APPLE, 1));
        } else {
            out.push((item_id::BREEZE_ROD, 1 + ((h >> 16) % 2) as u8));
        }
        out
    }
}

/// Manages active Trial Spawners and Vaults across loaded Trial Chambers.
#[derive(Debug, Clone, Default)]
pub struct TrialChamberSystem {
    pub spawners: HashMap<(i32, i32, i32), TrialSpawnerInstance>,
    pub vaults: HashMap<(i32, i32, i32), VaultInstance>,
}

impl TrialChamberSystem {
    pub fn ensure_spawner(
        &mut self,
        pos: (i32, i32, i32),
        ominous: bool,
    ) -> &mut TrialSpawnerInstance {
        self.spawners
            .entry(pos)
            .or_insert_with(|| TrialSpawnerInstance::new(ominous, if ominous { 4 } else { 3 }))
    }

    pub fn ensure_vault(
        &mut self,
        pos: (i32, i32, i32),
        ominous: bool,
        facing: u8,
    ) -> &mut VaultInstance {
        self.vaults
            .entry(pos)
            .or_insert_with(|| VaultInstance::new(ominous, facing))
    }

    pub fn tick_all(&mut self, tick: u64) -> Vec<((i32, i32, i32), u32)> {
        let mut changed = Vec::new();
        for (&pos, spawner) in &mut self.spawners {
            if spawner.tick_cooldown(tick) {
                changed.push((pos, spawner.state.block_state_id(spawner.ominous)));
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trial_spawner_and_vault_lifecycle_match_mc_26_3() {
        assert_eq!(TrialSpawnerState::Inactive.block_state_id(false), 35513);
        assert_eq!(TrialSpawnerState::Active.block_state_id(true), 35509);
        assert_eq!(VaultState::Inactive.block_state_id(0, false), 35523);
        assert_eq!(VaultState::Active.block_state_id(0, true), 35520);

        let mut sp = TrialSpawnerInstance::new(false, 2);
        assert!(sp.try_activate(10, false));
        assert_eq!(sp.record_mob_defeated(20), None);
        assert_eq!(sp.record_mob_defeated(30), Some(item_id::TRIAL_KEY));
        assert!(!sp.try_activate(100, false));
        assert!(sp.tick_cooldown(30 + TrialSpawnerInstance::COOLDOWN_TICKS));

        let mut osp = TrialSpawnerInstance::new(true, 1);
        assert!(osp.try_activate(0, true));
        assert_eq!(
            osp.record_mob_defeated(10),
            Some(item_id::OMINOUS_TRIAL_KEY)
        );

        let p1 = [1u8; 16];
        let mut vault = VaultInstance::new(true, 0);
        assert!(vault.try_unlock(p1, item_id::TRIAL_KEY, 42).is_none());
        let loot = vault.try_unlock(p1, item_id::OMINOUS_TRIAL_KEY, 42);
        assert!(loot.is_some());
        assert!(
            vault
                .try_unlock(p1, item_id::OMINOUS_TRIAL_KEY, 43)
                .is_none()
        );

        // Verify Heavy Core appears on low ominous hash roll
        let found_heavy_core = (0..200u64).any(|s| {
            roll_vault_loot(true, s)
                .iter()
                .any(|&(id, _)| id == item_id::HEAVY_CORE)
        });
        assert!(found_heavy_core);
    }
}
