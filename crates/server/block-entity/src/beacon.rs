//! Persistent state and pyramid validation for `minecraft:beacon` block entities.

use server_inventory::ItemStack;
use solara_data::generated_effects::id as effect_id;
use solara_data::{is_beacon_base_block_key, is_beacon_payment_item, is_valid_beacon_primary};

pub const BEACON_PULSE_INTERVAL_TICKS: u16 = 80; // Vanilla pulses every 4 seconds (80 ticks)

/// Persistent state for a placed `minecraft:beacon`.
#[derive(Debug, Clone)]
pub struct BeaconBlockEntity {
    pub levels: u8,
    pub primary_effect: Option<u32>,
    pub secondary_effect: Option<u32>,
    pub payment: ItemStack,
    pub pulse_ticks: u16,
}

impl Default for BeaconBlockEntity {
    fn default() -> Self {
        Self::new()
    }
}

impl BeaconBlockEntity {
    pub const fn new() -> Self {
        Self {
            levels: 0,
            primary_effect: None,
            secondary_effect: None,
            payment: ItemStack::EMPTY,
            pulse_ticks: 0,
        }
    }

    /// Recomputes pyramid level (`0..=4`) from the surrounding world blocks beneath `(x, y, z)`.
    pub fn recompute_levels<F>(&mut self, pos: (i32, i32, i32), get_block_key: F) -> u8
    where
        F: Fn(i32, i32, i32) -> &'static str,
    {
        self.levels = compute_beacon_pyramid_level(pos, get_block_key);
        if self.levels == 0 {
            self.primary_effect = None;
            self.secondary_effect = None;
        } else {
            if let Some(p) = self.primary_effect
                && !is_valid_beacon_primary(p, self.levels)
            {
                self.primary_effect = None;
            }
            if self.levels < 4 || self.primary_effect.is_none() {
                self.secondary_effect = None;
            }
        }
        self.levels
    }

    /// Applies player-selected beacon powers (`SET_BEACON` packet), consuming 1 valid payment item
    /// if required and enforcing pyramid tier unlocks.
    pub fn apply_power_selection(&mut self, primary: Option<u32>, secondary: Option<u32>) -> bool {
        if self.levels == 0
            || !is_beacon_payment_item(self.payment.item_id)
            || self.payment.is_empty()
        {
            return false;
        }
        let Some(p) = primary else {
            return false;
        };
        if !is_valid_beacon_primary(p, self.levels) {
            return false;
        }
        let valid_secondary = match secondary {
            None => None,
            Some(s) if self.levels >= 4 && (s == effect_id::REGENERATION || s == p) => Some(s),
            Some(_) => None,
        };
        self.primary_effect = Some(p);
        self.secondary_effect = valid_secondary;
        self.payment = self
            .payment
            .with_count(self.payment.count.saturating_sub(1));
        self.pulse_ticks = BEACON_PULSE_INTERVAL_TICKS;
        true
    }

    /// Advances beacon pulse timer; returns `Some((primary, secondary_opt, range, duration_ticks, primary_amp))`
    /// every `80` ticks when active.
    pub fn tick_pulse(&mut self) -> Option<(u32, Option<u32>, f64, i32, u8)> {
        if self.levels == 0 {
            return None;
        }
        let primary = self.primary_effect?;
        self.pulse_ticks = self.pulse_ticks.saturating_add(1);
        if self.pulse_ticks < BEACON_PULSE_INTERVAL_TICKS {
            return None;
        }
        self.pulse_ticks = 0;
        let range = beacon_range_blocks(self.levels);
        let duration = beacon_duration_ticks(self.levels);
        let (primary_amp, secondary_extra) = if self.levels >= 4 {
            match self.secondary_effect {
                Some(s) if s == primary => (1u8, None),
                Some(s) if s == effect_id::REGENERATION => (0u8, Some(s)),
                _ => (0u8, None),
            }
        } else {
            (0u8, None)
        };
        Some((primary, secondary_extra, range, duration, primary_amp))
    }
}

/// Vanilla beacon horizontal/vertical effect range in blocks (`0` if inactive, `30 / 40 / 50 / 60`).
pub const fn beacon_range_blocks(levels: u8) -> f64 {
    if levels == 0 {
        0.0
    } else {
        let clamped = if levels > 4 { 4 } else { levels };
        20.0 + (clamped as f64) * 10.0
    }
}

/// Vanilla beacon effect duration in ticks (`0` if inactive, `(9 + level * 2) * 20` clamped to level `4`).
pub const fn beacon_duration_ticks(levels: u8) -> i32 {
    if levels == 0 {
        0
    } else {
        let clamped = if levels > 4 { 4 } else { levels };
        (9 + (clamped as i32) * 2) * 20
    }
}

/// Checks pyramid layers `1..=4` under `pos` for valid `minecraft:beacon_base_blocks`.
pub fn compute_beacon_pyramid_level<F>(pos: (i32, i32, i32), get_block_key: F) -> u8
where
    F: Fn(i32, i32, i32) -> &'static str,
{
    let (bx, by, bz) = pos;
    let mut level = 0u8;
    for tier in 1..=4i32 {
        let Some(y) = by.checked_sub(tier) else {
            break;
        };
        let mut ok = true;
        'layer: for dx in -tier..=tier {
            let Some(x) = bx.checked_add(dx) else {
                ok = false;
                break 'layer;
            };
            for dz in -tier..=tier {
                let Some(z) = bz.checked_add(dz) else {
                    ok = false;
                    break 'layer;
                };
                if !is_beacon_base_block_key(get_block_key(x, y, z)) {
                    ok = false;
                    break 'layer;
                }
            }
        }
        if ok {
            level = tier as u8;
        } else {
            break;
        }
    }
    level
}

#[cfg(test)]
mod tests {
    use super::*;
    use solara_data::generated_items::id as item_id;

    #[test]
    fn beacon_pyramid_validation_payment_and_pulse() {
        let mut beacon = BeaconBlockEntity::new();
        let lvl = beacon.recompute_levels((0, 64, 0), |_, y, _| {
            if (60..=63).contains(&y) {
                "minecraft:diamond_block"
            } else {
                "minecraft:air"
            }
        });
        assert_eq!(lvl, 4);

        // Cannot activate without payment item
        assert!(
            !beacon.apply_power_selection(Some(effect_id::STRENGTH), Some(effect_id::REGENERATION))
        );

        beacon.payment = ItemStack::new(item_id::EMERALD, 2);
        assert!(
            beacon.apply_power_selection(Some(effect_id::STRENGTH), Some(effect_id::REGENERATION))
        );
        assert_eq!(beacon.payment.count, 1);

        let pulse = beacon.tick_pulse().expect("immediate first pulse");
        assert_eq!(pulse.0, effect_id::STRENGTH);
        assert_eq!(pulse.1, Some(effect_id::REGENERATION));
        assert_eq!(pulse.2, 60.0);
        assert_eq!(pulse.4, 0);
    }
}
