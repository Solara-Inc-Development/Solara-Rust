//! Trial Chambers combat & AI: Breeze jump/wind-charge brain and MC `26.3` Mace smash solver
//! (fall-distance scaling, `Density`, `Breach`, and `Wind Burst`).

/// Result of computing a Mace attack given the attacker's fall distance and enchantments.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaceSmashOutcome {
    pub total_damage: f32,
    pub is_smash: bool,
    pub is_heavy_smash: bool,
    pub effective_armor_fraction: f32,
    pub wind_burst_upward_vel: f64,
}

/// Computes exact MC `26.3` Mace smash damage:
/// - Triggers when `fall_distance > 1.5` blocks.
/// - First `3` blocks: `4.0` dmg/block; next `5` blocks (`3..=8`): `2.0` dmg/block; beyond `8`: `1.0` dmg/block.
/// - `Density` (`0..=5`): adds `0.5 * density_level * fall_distance`.
/// - `Breach` (`0..=4`): reduces target armor effectiveness by `0.15 * breach_level` (clamped to `0.0..=1.0`).
/// - `Wind Burst` (`0..=3`): launches attacker upward (`0.7 + 0.35 * level` blocks/tick impulse).
pub fn compute_mace_smash_damage(
    base_damage: f32,
    fall_distance: f32,
    density_level: u8,
    breach_level: u8,
    wind_burst_level: u8,
) -> MaceSmashOutcome {
    let base_damage = if base_damage.is_finite() {
        base_damage.max(0.0)
    } else {
        0.0
    };
    let breach_reduction = 0.15 * f32::from(breach_level.min(4));
    let effective_armor_fraction = (1.0 - breach_reduction).clamp(0.0, 1.0);
    if !fall_distance.is_finite() || fall_distance <= 1.5 {
        return MaceSmashOutcome {
            total_damage: base_damage,
            is_smash: false,
            is_heavy_smash: false,
            effective_armor_fraction,
            wind_burst_upward_vel: 0.0,
        };
    }
    let fall = fall_distance.max(0.0);
    let tier1 = fall.min(3.0) * 4.0;
    let tier2 = (fall - 3.0).clamp(0.0, 5.0) * 2.0;
    let tier3 = (fall - 8.0).max(0.0) * 1.0;
    let density_bonus = 0.5 * f32::from(density_level.min(5)) * fall;
    let total_damage = base_damage + tier1 + tier2 + tier3 + density_bonus;
    let is_heavy_smash = fall > 5.0;
    let wind_burst_upward_vel = if wind_burst_level > 0 {
        0.7 + 0.35 * f64::from(wind_burst_level.min(3))
    } else {
        0.0
    };
    MaceSmashOutcome {
        total_damage,
        is_smash: true,
        is_heavy_smash,
        effective_armor_fraction,
        wind_burst_upward_vel,
    }
}

/// Outcome of ticking a Breeze mob's jump & wind-charge AI for one server tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BreezeTickOutcome {
    pub jump_impulse: Option<[f64; 3]>,
    pub fire_wind_charge_at: Option<[f64; 3]>,
}

/// Per-Breeze jump/strafe & wind-charge barrage brain.
#[derive(Debug, Clone, Default)]
pub struct BreezeBrain {
    pub wind_charge_cooldown: u16,
    pub jump_cooldown: u16,
}

impl BreezeBrain {
    pub const SHOOT_COOLDOWN_TICKS: u16 = 45;
    pub const JUMP_COOLDOWN_TICKS: u16 = 60;
    pub const MAX_ATTACK_RANGE: f64 = 16.0;

    /// Breezes deflect standard arrows and tridents (returns `true` if projectile should bounce back).
    pub const fn deflects_projectile(is_wind_charge: bool) -> bool {
        !is_wind_charge
    }

    pub fn tick(&mut self, breeze_pos: [f64; 3], targets: &[(i32, [f64; 3])]) -> BreezeTickOutcome {
        self.wind_charge_cooldown = self.wind_charge_cooldown.saturating_sub(1);
        self.jump_cooldown = self.jump_cooldown.saturating_sub(1);
        let nearest = targets
            .iter()
            .map(|&(_, p)| {
                let dx = p[0] - breeze_pos[0];
                let dy = p[1] - breeze_pos[1];
                let dz = p[2] - breeze_pos[2];
                (p, dx * dx + dy * dy + dz * dz)
            })
            .filter(|&(_, d2)| {
                d2.is_finite() && d2 <= Self::MAX_ATTACK_RANGE * Self::MAX_ATTACK_RANGE
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));

        let mut jump_impulse = None;
        let mut fire_wind_charge_at = None;
        if let Some((tpos, d2)) = nearest {
            if self.jump_cooldown == 0 {
                self.jump_cooldown = Self::JUMP_COOLDOWN_TICKS;
                let dist = d2.sqrt().max(1e-4);
                let dx = (tpos[0] - breeze_pos[0]) / dist;
                let dz = (tpos[2] - breeze_pos[2]) / dist;
                jump_impulse = Some([dx * 0.45, 0.65, dz * 0.45]);
            }
            if self.wind_charge_cooldown == 0 {
                self.wind_charge_cooldown = Self::SHOOT_COOLDOWN_TICKS;
                fire_wind_charge_at = Some([tpos[0], tpos[1] + 0.9, tpos[2]]);
            }
        }
        BreezeTickOutcome {
            jump_impulse,
            fire_wind_charge_at,
        }
    }
}
