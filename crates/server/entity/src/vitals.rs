pub const MAX_HEALTH: f32 = 20.0;
pub const MAX_FOOD: i32 = 20;
pub const MAX_AIR_SUPPLY: i32 = 300;

/// Outcome of ticking fluid/fire survival hazards for one player tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FluidVitalsOutcome {
    pub health_changed: bool,
    pub air_changed: bool,
    pub fire_changed: bool,
    pub hurt_by_fluid: bool,
}

/// Survival health, hunger, saturation, exhaustion, hurt invulnerability, fall-damage,
/// air supply, fire/lava timers, and XP state.
#[derive(Debug, Clone, Copy)]
pub struct PlayerVitals {
    pub health: f32,
    pub max_health: f32,
    pub absorption: f32,
    pub food: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    pub fall_distance: f32,
    pub last_y: f64,
    pub hurt_invuln_ticks: u8,
    pub air_supply: i32,
    pub fire_ticks: i32,
    pub lava_hurt_cooldown: u8,
    pub fire_hurt_cooldown: u8,
    pub total_xp: i32,
    pub xp_level: i32,
    pub xp_progress: f32,
}

impl Default for PlayerVitals {
    fn default() -> Self {
        Self::new_full(0.0)
    }
}

pub const fn xp_needed_for_next_level(level: i32) -> i32 {
    let lvl = if level < 0 { 0 } else { level };
    if lvl < 16 {
        2 * lvl + 7
    } else if lvl < 31 {
        5 * lvl - 38
    } else {
        let n = lvl.saturating_mul(9).saturating_sub(158);
        if n < 1 { 1 } else { n }
    }
}

/// Closed-form Vanilla cumulative XP required to reach `level`, computed in `i128` (`O(1)`, no overflow).
fn total_xp_for_level(level: i32) -> i32 {
    if level <= 0 {
        return 0;
    }
    let l = i128::from(level);
    let total = if level <= 16 {
        l * l + 6 * l
    } else if level <= 31 {
        (5 * l * l - 81 * l + 720) / 2
    } else {
        (9 * l * l - 325 * l + 4440) / 2
    };
    total.clamp(0, i128::from(i32::MAX)) as i32
}

impl PlayerVitals {
    pub fn new_full(spawn_y: f64) -> Self {
        Self {
            health: MAX_HEALTH,
            max_health: MAX_HEALTH,
            absorption: 0.0,
            food: MAX_FOOD,
            saturation: 5.0,
            exhaustion: 0.0,
            fall_distance: 0.0,
            last_y: spawn_y,
            hurt_invuln_ticks: 0,
            air_supply: MAX_AIR_SUPPLY,
            fire_ticks: 0,
            lava_hurt_cooldown: 0,
            fire_hurt_cooldown: 0,
            total_xp: 0,
            xp_level: 0,
            xp_progress: 0.0,
        }
    }

    pub fn is_dead(&self) -> bool {
        !self.health.is_finite() || self.health <= 0.0
    }

    pub fn respawn_reset(&mut self, spawn_y: f64) {
        *self = Self::new_full(spawn_y);
    }

    pub fn heal_full(&mut self) {
        self.health = self.max_health;
    }

    pub fn heal_amount(&mut self, hp: f32) -> bool {
        if self.is_dead() || !hp.is_finite() || hp <= 0.0 || self.health >= self.max_health {
            return false;
        }
        let before = self.health;
        self.health = (self.health + hp).min(self.max_health);
        (self.health - before).abs() > 1e-4
    }

    pub fn feed_full(&mut self) {
        self.food = MAX_FOOD;
        self.saturation = 5.0;
    }

    /// Consumes food in Survival if hungry (`food < 20`), restoring hunger & saturation.
    pub fn eat_food(&mut self, food_points: i32, saturation_bonus: f32) -> bool {
        if self.is_dead() || self.food >= MAX_FOOD {
            return false;
        }
        let bonus = if saturation_bonus.is_finite() {
            saturation_bonus.max(0.0)
        } else {
            0.0
        };
        let cur_sat = if self.saturation.is_finite() {
            self.saturation.max(0.0)
        } else {
            0.0
        };
        self.food = self.food.saturating_add(food_points).clamp(0, MAX_FOOD);
        self.saturation = (cur_sat + bonus).min(self.food as f32);
        true
    }

    /// Applies incoming damage if outside hurt-invulnerability frames; returns actual damage dealt.
    pub fn apply_damage(&mut self, amount: f32) -> f32 {
        self.apply_damage_with_armor(amount, 0)
    }

    /// Applies incoming damage reduced by equipped `armor_points` (`4%` per armor point, up to `80%`)
    /// and Enchantment Protection Factor `epf` (`4%` per EPF point, up to `80%`).
    pub fn apply_damage_with_armor(&mut self, amount: f32, armor_points: u8) -> f32 {
        self.apply_damage_with_armor_and_epf(amount, armor_points, 0)
    }

    pub fn apply_damage_with_armor_and_epf(
        &mut self,
        amount: f32,
        armor_points: u8,
        epf: u8,
    ) -> f32 {
        if !amount.is_finite() || amount <= 0.0 || self.hurt_invuln_ticks > 0 || self.is_dead() {
            return 0.0;
        }
        let armor_red = (f32::from(armor_points.min(20)) * 0.04).clamp(0.0, 0.80);
        let epf_red = (f32::from(epf.min(20)) * 0.04).clamp(0.0, 0.80);
        let mitigated = (amount * (1.0 - armor_red) * (1.0 - epf_red))
            .max(0.25)
            .min(amount);
        self.apply_mitigated_damage(mitigated)
    }

    /// Applies incoming damage using the Vanilla Java Edition 1.9+ armor + toughness curve:
    /// `after_armor = dmg * (1 - clamp(defense - 4*dmg / (toughness + 8), defense/5, 20) / 25)`
    /// followed by Enchantment Protection Factor (`4%` per EPF point, up to `80%`).
    pub fn apply_damage_with_armor_toughness_and_epf(
        &mut self,
        amount: f32,
        armor_points: u8,
        armor_toughness: f32,
        epf: u8,
    ) -> f32 {
        if !amount.is_finite() || amount <= 0.0 || self.hurt_invuln_ticks > 0 || self.is_dead() {
            return 0.0;
        }
        let defense = f32::from(armor_points.min(20));
        let toughness = if armor_toughness.is_finite() {
            armor_toughness.clamp(0.0, 20.0)
        } else {
            0.0
        };
        let eff_defense = (defense - (4.0 * amount) / (toughness + 8.0)).clamp(defense * 0.2, 20.0);
        let armor_red = eff_defense / 25.0;
        let epf_red = (f32::from(epf.min(20)) * 0.04).clamp(0.0, 0.80);
        let mitigated = (amount * (1.0 - armor_red) * (1.0 - epf_red))
            .max(0.25)
            .min(amount);
        self.apply_mitigated_damage(mitigated)
    }

    fn apply_mitigated_damage(&mut self, mitigated: f32) -> f32 {
        let cur_abs = if self.absorption.is_finite() {
            self.absorption.max(0.0)
        } else {
            0.0
        };
        let abs_used = mitigated.min(cur_abs);
        self.absorption = (cur_abs - abs_used).max(0.0);
        let rem = mitigated - abs_used;
        let dealt = rem.min(self.health);
        self.health = (self.health - rem).max(0.0);
        self.hurt_invuln_ticks = 10; // 0.5s (10 ticks) classic Minecraft hurt immunity
        dealt + abs_used
    }

    /// Deducts `levels` XP levels (e.g. Enchanting Table or Anvil), recalculating `total_xp` while keeping `xp_progress`.
    pub fn deduct_levels(&mut self, levels: i32) -> bool {
        if levels <= 0 {
            return true;
        }
        if self.xp_level < levels {
            return false;
        }
        self.xp_level -= levels;
        let total = total_xp_for_level(self.xp_level);
        let prog = if self.xp_progress.is_finite() {
            self.xp_progress.clamp(0.0, 0.999)
        } else {
            0.0
        };
        let cur_bar = (prog * (xp_needed_for_next_level(self.xp_level) as f32)).floor() as i32;
        self.total_xp = total.saturating_add(cur_bar);
        true
    }

    /// Grants `amount` experience points, advancing `xp_level` and `xp_progress` (`0.0..1.0`).
    /// Returns `true` if the player leveled up!
    pub fn add_experience(&mut self, amount: i32) -> bool {
        if amount <= 0 {
            return false;
        }
        let prev_level = self.xp_level;
        self.total_xp = self.total_xp.saturating_add(amount);
        let mut rem = self.total_xp.max(0);
        let mut lvl = 0i32;
        loop {
            let need = xp_needed_for_next_level(lvl).max(1);
            if rem >= need {
                rem -= need;
                lvl += 1;
            } else {
                self.xp_level = lvl;
                self.xp_progress = (rem as f32 / need as f32).clamp(0.0, 0.999);
                break;
            }
        }
        self.xp_level > prev_level
    }

    /// Updates fall distance on player movement and returns fall damage (`> 0.0`) when landing!
    pub fn update_movement(&mut self, new_y: f64, on_ground: bool, vulnerable: bool) -> f32 {
        self.update_movement_with_epf(new_y, on_ground, vulnerable, 0)
    }

    pub fn update_movement_with_epf(
        &mut self,
        new_y: f64,
        on_ground: bool,
        vulnerable: bool,
        fall_epf: u8,
    ) -> f32 {
        self.update_movement_with_modifiers(new_y, on_ground, vulnerable, fall_epf, 0.0, false)
    }

    pub fn update_movement_with_modifiers(
        &mut self,
        new_y: f64,
        on_ground: bool,
        vulnerable: bool,
        fall_epf: u8,
        jump_boost_reduction: f32,
        slow_falling: bool,
    ) -> f32 {
        if !new_y.is_finite() {
            self.fall_distance = 0.0;
            return 0.0;
        }
        if !self.last_y.is_finite() {
            self.last_y = new_y;
        }
        if !self.fall_distance.is_finite() {
            self.fall_distance = 0.0;
        }
        let dy = new_y - self.last_y;
        self.last_y = new_y;

        if !vulnerable || slow_falling {
            self.fall_distance = 0.0;
            return 0.0;
        }

        if dy < 0.0 {
            self.fall_distance += (-dy) as f32;
        }

        if on_ground {
            let jb = if jump_boost_reduction.is_finite() {
                jump_boost_reduction.max(0.0)
            } else {
                0.0
            };
            let dist = (self.fall_distance - jb).max(0.0);
            self.fall_distance = 0.0;
            if dist > 3.25 {
                let raw_dmg = (dist - 3.0).ceil();
                self.apply_damage_with_armor_and_epf(raw_dmg, 0, fall_epf)
            } else {
                0.0
            }
        } else {
            0.0
        }
    }

    /// Accumulates Vanilla hunger exhaustion (`4.0` exhaustion drains `1.0` saturation or `1` food).
    /// Returns `true` if `food` or `saturation` changed and should be synced via `SET_HEALTH`.
    pub fn add_exhaustion(&mut self, amount: f32) -> bool {
        if !amount.is_finite() || amount <= 0.0 || self.is_dead() {
            return false;
        }
        if !self.exhaustion.is_finite() {
            self.exhaustion = 0.0;
        }
        self.exhaustion = (self.exhaustion + amount).min(40.0);
        let mut changed = false;
        while self.exhaustion >= 4.0 {
            self.exhaustion -= 4.0;
            if self.saturation > 0.0 {
                self.saturation = (self.saturation - 1.0).max(0.0);
                changed = true;
            } else if self.food > 0 {
                self.food -= 1;
                changed = true;
            }
        }
        changed
    }

    /// Advances invulnerability timer and natural survival health regeneration
    /// (Vanilla fast saturation regen at `food == 20` every `10` ticks, slow regen at `food >= 18` every `80` ticks).
    /// Returns `true` if health/food changed and should be synced via `SetHealth`.
    pub fn tick_natural(&mut self, tick_number: u64) -> bool {
        if self.hurt_invuln_ticks > 0 {
            self.hurt_invuln_ticks -= 1;
        }
        if !self.saturation.is_finite() {
            self.saturation = 0.0;
        }
        if self.is_dead() || self.health >= self.max_health {
            return false;
        }
        if self.food >= MAX_FOOD && self.saturation > 0.0 && tick_number.is_multiple_of(10) {
            let boost = self.saturation.min(6.0);
            self.health = (self.health + boost / 6.0).min(self.max_health);
            self.add_exhaustion(boost);
            return true;
        }
        if self.food >= 18 && tick_number.is_multiple_of(80) {
            self.health = (self.health + 1.0).min(self.max_health);
            if self.saturation > 0.0 {
                self.saturation = (self.saturation - 1.0).max(0.0);
            } else {
                self.food = (self.food - 1).max(0);
            }
            return true;
        }
        false
    }

    /// Steps underwater oxygen supply (`air_supply`), drowning, lava damage, and fire burning.
    pub fn tick_fluids(
        &mut self,
        head_in_water: bool,
        feet_in_water_or_rain: bool,
        in_lava: bool,
        in_fire: bool,
        armor_points: u8,
        vulnerable: bool,
    ) -> FluidVitalsOutcome {
        let mut out = FluidVitalsOutcome::default();
        self.lava_hurt_cooldown = self.lava_hurt_cooldown.saturating_sub(1);
        self.fire_hurt_cooldown = self.fire_hurt_cooldown.saturating_sub(1);

        if !vulnerable || self.is_dead() {
            if self.air_supply != MAX_AIR_SUPPLY {
                self.air_supply = MAX_AIR_SUPPLY;
                out.air_changed = true;
            }
            if self.fire_ticks > 0 {
                self.fire_ticks = 0;
                out.fire_changed = true;
            }
            return out;
        }

        // 1. Air supply & drowning
        let prev_air = self.air_supply;
        if head_in_water {
            self.fall_distance = 0.0;
            self.air_supply -= 1;
            if self.air_supply <= -20 {
                self.air_supply = 0;
                // Drowning bypasses armor in Vanilla
                if self.apply_damage_with_armor(2.0, 0) > 0.0 {
                    out.health_changed = true;
                    out.hurt_by_fluid = true;
                }
            }
        } else if self.air_supply < MAX_AIR_SUPPLY {
            self.air_supply = (self.air_supply + 4).min(MAX_AIR_SUPPLY);
        }
        out.air_changed = self.air_supply != prev_air;

        // 2. Lava & Fire burning
        let was_on_fire = self.fire_ticks > 0;
        if in_lava {
            self.fall_distance = 0.0;
            self.fire_ticks = self.fire_ticks.max(300);
            if self.lava_hurt_cooldown == 0 {
                if self.apply_damage_with_armor(4.0, armor_points) > 0.0 {
                    out.health_changed = true;
                    out.hurt_by_fluid = true;
                }
                self.lava_hurt_cooldown = 10;
            }
        } else if in_fire {
            self.fire_ticks = self.fire_ticks.max(160);
            if self.fire_hurt_cooldown == 0 {
                if self.apply_damage_with_armor(1.0, armor_points) > 0.0 {
                    out.health_changed = true;
                    out.hurt_by_fluid = true;
                }
                self.fire_hurt_cooldown = 10;
            }
        }

        if feet_in_water_or_rain && !in_lava {
            self.fire_ticks = 0;
        } else if self.fire_ticks > 0 {
            self.fire_ticks -= 1;
            if !in_lava
                && !in_fire
                && self.fire_ticks > 0
                && self.fire_ticks % 20 == 0
                && self.apply_damage_with_armor(1.0, armor_points) > 0.0
            {
                out.health_changed = true;
                out.hurt_by_fluid = true;
            }
        }
        out.fire_changed = was_on_fire != (self.fire_ticks > 0);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drowning_drains_air_and_deals_armorless_damage() {
        let mut v = PlayerVitals::new_full(64.0);
        for _ in 0..320 {
            v.tick_fluids(true, true, false, false, 20, true);
        }
        assert!(
            v.health < MAX_HEALTH,
            "submerged player should take drowning damage"
        );
        assert_eq!(v.air_supply, 0);

        let r = v.tick_fluids(false, false, false, false, 0, true);
        assert!(r.air_changed);
        assert_eq!(v.air_supply, 4);
    }

    #[test]
    fn lava_sets_fire_and_water_extinguishes() {
        let mut v = PlayerVitals::new_full(64.0);
        let r1 = v.tick_fluids(false, false, true, false, 0, true);
        assert!(r1.health_changed);
        assert!(r1.fire_changed);
        assert!(v.fire_ticks > 0);

        let r2 = v.tick_fluids(false, true, false, false, 0, true);
        assert!(r2.fire_changed);
        assert_eq!(v.fire_ticks, 0);
    }
}
