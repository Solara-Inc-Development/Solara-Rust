//! Warden AI brain: per-target anger (`0..=150`), enraged threshold (`>= 80`),
//! heartbeat cadence curve, and unblockable ranged Sonic Boom attack.

use std::collections::HashMap;

/// Outcome of ticking a Warden's anger & attack brain for one tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WardenTickOutcome {
    pub enraged_target: Option<i32>,
    pub fire_sonic_boom: Option<(i32, f32)>,
    pub heartbeat_interval_ticks: u16,
}

/// Per-Warden anger & Sonic Boom state machine.
#[derive(Debug, Clone, Default)]
pub struct WardenBrain {
    anger: HashMap<i32, u8>,
    pub sonic_boom_cooldown: u16,
}

impl WardenBrain {
    pub const ANGRY_THRESHOLD: u8 = 80;
    pub const MAX_ANGER: u8 = 150;
    pub const SONIC_BOOM_COOLDOWN_TICKS: u16 = 100;
    pub const SONIC_BOOM_DAMAGE: f32 = 10.0;

    pub fn anger_at(&self, target_eid: i32) -> u8 {
        self.anger.get(&target_eid).copied().unwrap_or(0)
    }

    pub fn highest_anger(&self) -> u8 {
        self.anger.values().copied().max().unwrap_or(0)
    }

    pub fn add_anger(&mut self, target_eid: i32, delta: u8) {
        let entry = self.anger.entry(target_eid).or_insert(0);
        *entry = entry.saturating_add(delta).min(Self::MAX_ANGER);
    }

    pub fn tick(
        &mut self,
        tick_number: u64,
        warden_pos: [f64; 3],
        targets: &[(i32, [f64; 3])],
    ) -> WardenTickOutcome {
        if tick_number.is_multiple_of(20) {
            self.anger.retain(|_, v| {
                *v = v.saturating_sub(1);
                *v > 0
            });
        }
        self.sonic_boom_cooldown = self.sonic_boom_cooldown.saturating_sub(1);
        let best = self
            .anger
            .iter()
            .filter(|(_, a)| **a >= Self::ANGRY_THRESHOLD)
            .max_by_key(|&(&eid, &a)| (a, std::cmp::Reverse(eid)))
            .map(|(&eid, &a)| (eid, a));
        let enraged_target = best.map(|(eid, _)| eid);
        let top_anger = self.highest_anger();
        let heartbeat_interval_ticks = if top_anger >= 80 {
            12
        } else if top_anger >= 40 {
            24
        } else {
            40
        };
        let mut fire_sonic_boom = None;
        if let Some(tid) = enraged_target
            && self.sonic_boom_cooldown == 0
            && let Some(&(_, tpos)) = targets.iter().find(|&&(id, _)| id == tid)
        {
            let hdist2 = (tpos[0] - warden_pos[0]).powi(2) + (tpos[2] - warden_pos[2]).powi(2);
            let vdist = (tpos[1] - warden_pos[1]).abs();
            if hdist2 <= 15.0 * 15.0 && vdist <= 20.0 {
                self.sonic_boom_cooldown = Self::SONIC_BOOM_COOLDOWN_TICKS;
                fire_sonic_boom = Some((tid, Self::SONIC_BOOM_DAMAGE));
            }
        }
        WardenTickOutcome {
            enraged_target,
            fire_sonic_boom,
            heartbeat_interval_ticks,
        }
    }
}
