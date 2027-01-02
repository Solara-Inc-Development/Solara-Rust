//! Deep Dark sculk systems: Vibration frequencies (`1..=15`), Wool occlusion,
//! Sculk Sensor / Calibrated Sensor detection, Catalyst spread, and Shrieker warning escalation.

use std::collections::HashMap;

/// MC `26.3` vibration categories mapped directly to Vanilla comparator output frequencies (`1..=15`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum VibrationKind {
    Step = 1,
    Flap = 2,
    Swim = 3,
    ElytraGlide = 4,
    HitGround = 5,
    ItemInteract = 6,
    PrimeFuse = 7,
    Eat = 8,
    ProjectileShoot = 9,
    BlockChange = 11,
    BlockDestroy = 12,
    BlockPlace = 13,
    Explosion = 15,
}

impl VibrationKind {
    #[inline]
    pub const fn frequency(self) -> u8 {
        self as u8
    }

    #[inline]
    pub const fn muffled_by_sneak(self) -> bool {
        matches!(self, Self::Step | Self::HitGround)
    }
}

/// Checks whether a Sculk Sensor at `sensor_pos` detects a vibration at `event_pos`.
/// Honors sneak muffling, optional Calibrated Sculk Sensor frequency filter, and wool occlusion along segment midpoint.
pub fn sensor_can_hear<F>(
    sensor_pos: (i32, i32, i32),
    event_pos: [f64; 3],
    kind: VibrationKind,
    actor_sneaking: bool,
    calibrated_freq: Option<u8>,
    mut is_wool: F,
) -> bool
where
    F: FnMut(i32, i32, i32) -> bool,
{
    if actor_sneaking && kind.muffled_by_sneak() {
        return false;
    }
    if !event_pos.iter().all(|v| v.is_finite()) {
        return false;
    }
    if let Some(target_f) = calibrated_freq
        && target_f != kind.frequency()
    {
        return false;
    }
    let radius = if calibrated_freq.is_some() { 16.0 } else { 8.0 };
    let dx = event_pos[0] - (sensor_pos.0 as f64 + 0.5);
    let dy = event_pos[1] - (sensor_pos.1 as f64 + 0.5);
    let dz = event_pos[2] - (sensor_pos.2 as f64 + 0.5);
    let dist_sq = dx * dx + dy * dy + dz * dz;
    if !dist_sq.is_finite() || dist_sq > radius * radius {
        return false;
    }
    // Dense interior ray sampling (<= 0.5-block step, capped) so 1-block wool walls never slip through.
    let dist = dist_sq.sqrt();
    let steps = (dist * 2.0).ceil().clamp(1.0, 64.0) as usize;
    for step in 1..steps {
        let t = (step as f64) / (steps as f64);
        let sx = (sensor_pos.0 as f64 + 0.5 + dx * t).floor() as i32;
        let sy = (sensor_pos.1 as f64 + 0.5 + dy * t).floor() as i32;
        let sz = (sensor_pos.2 as f64 + 0.5 + dz * t).floor() as i32;
        if (sx, sy, sz) == sensor_pos {
            continue;
        }
        if is_wool(sx, sy, sz) {
            return false;
        }
    }
    true
}

/// Computes deterministic radial positions for a Sculk Catalyst to spread sculk blocks on mob death.
pub fn sculk_catalyst_spread_positions(
    origin: (i32, i32, i32),
    xp_amount: i32,
) -> Vec<(i32, i32, i32)> {
    let charge = xp_amount.clamp(1, 20);
    let radius = if charge >= 10 { 2i32 } else { 1i32 };
    let mut out = Vec::new();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dz * dz <= radius * radius + 1
                && out.len() < (charge as usize)
                && let (Some(px), Some(pz)) = (origin.0.checked_add(dx), origin.2.checked_add(dz))
            {
                out.push((px, origin.1, pz));
            }
        }
    }
    out
}

/// Tracks per-player Sculk Shrieker warning levels (`0..=4`) and cooldown (`200` ticks = 10s).
#[derive(Debug, Clone, Default)]
pub struct SculkSystem {
    warning_levels: HashMap<i32, u8>,
    last_shriek_tick: HashMap<i32, u64>,
}

/// Outcome returned when a Sculk Shrieker activates for a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShriekOutcome {
    pub warning_level: u8,
    pub apply_darkness_ticks: i32,
    pub spawn_warden: bool,
}

impl SculkSystem {
    pub const SHRIEK_COOLDOWN_TICKS: u64 = 200;
    pub const DARKNESS_DURATION_TICKS: i32 = 260;

    pub fn warning_level(&self, player_eid: i32) -> u8 {
        self.warning_levels.get(&player_eid).copied().unwrap_or(0)
    }

    pub fn trigger_shriek(&mut self, player_eid: i32, tick: u64) -> Option<ShriekOutcome> {
        if let Some(&prev) = self.last_shriek_tick.get(&player_eid)
            && tick.saturating_sub(prev) < Self::SHRIEK_COOLDOWN_TICKS
        {
            return None;
        }
        self.last_shriek_tick.insert(player_eid, tick);
        let lvl = self
            .warning_levels
            .entry(player_eid)
            .and_modify(|v| *v = (*v + 1).min(4))
            .or_insert(1);
        let warning_level = *lvl;
        Some(ShriekOutcome {
            warning_level,
            apply_darkness_ticks: Self::DARKNESS_DURATION_TICKS,
            spawn_warden: warning_level >= 4,
        })
    }

    pub fn reset_player(&mut self, player_eid: i32) {
        self.warning_levels.remove(&player_eid);
        self.last_shriek_tick.remove(&player_eid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sculk_sensor_occlusion_shrieker_escalation_and_catalyst_work() {
        // Sneaking footsteps are muffled
        assert!(!sensor_can_hear(
            (0, 0, 0),
            [3.0, 0.5, 0.5],
            VibrationKind::Step,
            true,
            None,
            |_, _, _| false
        ));
        // Loud placement is detected
        assert!(sensor_can_hear(
            (0, 0, 0),
            [5.0, 0.5, 0.5],
            VibrationKind::BlockPlace,
            true,
            None,
            |_, _, _| false
        ));
        // Wool blocks vibration path
        assert!(!sensor_can_hear(
            (0, 0, 0),
            [5.0, 0.5, 0.5],
            VibrationKind::BlockPlace,
            false,
            None,
            |x, _, _| x == 2
        ));
        // Calibrated sensor filters exact frequency
        assert!(sensor_can_hear(
            (0, 0, 0),
            [12.0, 0.5, 0.5],
            VibrationKind::Explosion,
            false,
            Some(15),
            |_, _, _| false
        ));
        assert!(!sensor_can_hear(
            (0, 0, 0),
            [12.0, 0.5, 0.5],
            VibrationKind::Step,
            false,
            Some(15),
            |_, _, _| false
        ));

        let mut sys = SculkSystem::default();
        assert_eq!(sys.trigger_shriek(1, 0).unwrap().warning_level, 1);
        assert!(sys.trigger_shriek(1, 50).is_none()); // cooldown
        assert_eq!(sys.trigger_shriek(1, 250).unwrap().warning_level, 2);
        assert_eq!(sys.trigger_shriek(1, 500).unwrap().warning_level, 3);
        let w4 = sys.trigger_shriek(1, 750).unwrap();
        assert_eq!(w4.warning_level, 4);
        assert!(w4.spawn_warden);
        assert!(!sculk_catalyst_spread_positions((0, 0, 0), 10).is_empty());
    }

    #[test]
    fn sensor_rejects_nan_and_catches_thin_wool_at_calibrated_range() {
        assert!(!sensor_can_hear(
            (0, 0, 0),
            [f64::NAN, 0.5, 0.5],
            VibrationKind::Explosion,
            false,
            None,
            |_, _, _| false
        ));
        // 1-block wool wall at x=5 along a 15-block calibrated vibration ray
        assert!(!sensor_can_hear(
            (0, 0, 0),
            [15.0, 0.5, 0.5],
            VibrationKind::Explosion,
            false,
            Some(15),
            |x, _, _| x == 5
        ));
        // Overflow boundary does not panic
        assert!(!sculk_catalyst_spread_positions((i32::MAX, 0, i32::MIN), 20).is_empty());
    }
}
