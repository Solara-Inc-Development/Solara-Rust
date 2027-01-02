//! Ender Dragon multi-phase boss fight state machine & End Crystal healing system.

use solara_data::generated_entities::id as entity_id;
use uuid::Uuid;

pub const DRAGON_MAX_HEALTH: f32 = 200.0;
pub const DRAGON_DEATH_TICKS: u16 = 200; // 10 seconds ascending beam sequence
pub const DRAGON_XP_REWARD: i32 = 500;
pub const CRYSTAL_HEAL_RANGE: f64 = 32.0;
pub const CRYSTAL_BACKLASH_DAMAGE: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DragonPhase {
    Circling = 0,
    Strafing = 1,
    Charging = 2,
    Perching = 3,
    Dying = 4,
}

impl DragonPhase {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Strafing,
            2 => Self::Charging,
            3 => Self::Perching,
            4 => Self::Dying,
            _ => Self::Circling,
        }
    }
}

/// Active End Crystal perched atop an obsidian pillar (or placed by a player).
#[derive(Debug, Clone)]
pub struct EndCrystal {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub position: [f64; 3],
    pub show_bottom: bool,
    pub alive: bool,
    pub beam_target: Option<[i32; 3]>,
}

impl EndCrystal {
    pub const PROTOCOL_ENTITY_TYPE: i32 = entity_id::END_CRYSTAL as i32;

    pub fn new(entity_id: i32, position: [f64; 3], show_bottom: bool) -> Self {
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            position,
            show_bottom,
            alive: true,
            beam_target: None,
        }
    }
}

/// Per-tick side effects produced by `EnderDragonFight::step_tick`.
#[derive(Debug, Default)]
pub struct DragonTickOutcome {
    pub moved: bool,
    pub boss_progress: Option<(Uuid, f32)>,
    pub boss_removed: Option<Uuid>,
    pub fire_dragon_fireball: Option<([f64; 3], [f64; 3])>,
    pub spawn_breath_cloud: Option<[f64; 3]>,
    pub damage_players: Vec<(i32, f32)>,
    pub crystal_heal_links: Vec<(i32, Option<[i32; 3]>)>,
    pub dragon_died_finalize: bool,
}

/// Stateful Ender Dragon fight manager residing inside The End `LiveWorld`.
#[derive(Debug, Clone)]
pub struct EnderDragonFight {
    pub dragon_entity_id: i32,
    pub dragon_uuid: Uuid,
    pub alive: bool,
    pub dragon_killed: bool,
    pub portal_active: bool,
    pub egg_placed: bool,
    pub phase: DragonPhase,
    pub phase_ticks: u32,
    pub orbit_angle: f64,
    pub health: f32,
    pub position: [f64; 3],
    pub yaw_deg: f32,
    pub wing_phase: f32,
    pub death_ticks: u16,
    pub crystals: Vec<EndCrystal>,
    pub healing_crystal_eid: Option<i32>,
}

impl EnderDragonFight {
    pub const DRAGON_ENTITY_TYPE: i32 = entity_id::ENDER_DRAGON as i32;

    pub fn new(dragon_entity_id: i32, crystal_eids_and_pos: Vec<(i32, [f64; 3])>) -> Self {
        let crystals = crystal_eids_and_pos
            .into_iter()
            .map(|(eid, pos)| EndCrystal::new(eid, pos, true))
            .collect();
        Self {
            dragon_entity_id,
            dragon_uuid: Uuid::new_v4(),
            alive: true,
            dragon_killed: false,
            portal_active: false,
            egg_placed: false,
            phase: DragonPhase::Circling,
            phase_ticks: 0,
            orbit_angle: 0.0,
            health: DRAGON_MAX_HEALTH,
            position: [0.0, 96.0, 32.0],
            yaw_deg: 0.0,
            wing_phase: 0.0,
            death_ticks: 0,
            crystals,
            healing_crystal_eid: None,
        }
    }

    pub fn health_fraction(&self) -> f32 {
        if self.health.is_finite() {
            (self.health / DRAGON_MAX_HEALTH).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Applies damage to the Ender Dragon.
    /// Arrows deal 0 damage while perched on the exit portal (Vanilla behavior).
    /// Returns `Some((applied_damage, entered_dying_phase))` when the dragon is alive and targetable.
    pub fn damage_dragon(&mut self, amount: f32, is_arrow: bool) -> Option<(f32, bool)> {
        if !self.alive || self.phase == DragonPhase::Dying || !amount.is_finite() || amount <= 0.0 {
            return None;
        }
        if is_arrow && self.phase == DragonPhase::Perching {
            return Some((0.0, false));
        }
        let applied = amount.min(self.health);
        self.health = (self.health - applied).max(0.0);
        let entered_dying = self.health <= 0.0;
        if entered_dying {
            self.phase = DragonPhase::Dying;
            self.phase_ticks = 0;
            self.death_ticks = 0;
            self.healing_crystal_eid = None;
        }
        Some((applied, entered_dying))
    }

    /// Destroys an End Crystal by entity ID.
    /// If the crystal was actively healing the dragon, returns `CRYSTAL_BACKLASH_DAMAGE`.
    pub fn destroy_crystal(&mut self, crystal_eid: i32) -> Option<([f64; 3], f32)> {
        let c = self
            .crystals
            .iter_mut()
            .find(|c| c.alive && c.entity_id == crystal_eid)?;
        c.alive = false;
        c.beam_target = None;
        let pos = c.position;
        let mut backlash = 0.0;
        if self.healing_crystal_eid == Some(crystal_eid) {
            self.healing_crystal_eid = None;
            backlash = CRYSTAL_BACKLASH_DAMAGE;
            let _ = self.damage_dragon(backlash, false);
        }
        Some((pos, backlash))
    }

    /// Advances the Ender Dragon boss AI by one server tick (`50 ms`).
    pub fn step_tick(
        &mut self,
        tick_number: u64,
        survival_targets: &[(i32, [f64; 3])],
    ) -> DragonTickOutcome {
        let mut out = DragonTickOutcome::default();
        if !self.alive {
            return out;
        }

        self.phase_ticks = self.phase_ticks.saturating_add(1);
        self.wing_phase = (self.wing_phase + 0.14) % std::f32::consts::TAU;

        // Handle dying ascension & beam finale
        if self.phase == DragonPhase::Dying {
            self.death_ticks = self.death_ticks.saturating_add(1);
            self.position[1] = (self.position[1] + 0.12).min(118.0);
            self.yaw_deg = (self.yaw_deg + 4.0) % 360.0;
            out.moved = true;
            if self.death_ticks >= DRAGON_DEATH_TICKS {
                self.alive = false;
                self.dragon_killed = true;
                self.portal_active = true;
                self.egg_placed = true;
                out.dragon_died_finalize = true;
                out.boss_removed = Some(self.dragon_uuid);
            } else if tick_number.is_multiple_of(5) {
                out.boss_progress = Some((self.dragon_uuid, 0.0));
            }
            return out;
        }

        // Update crystal healing link (nearest alive crystal within 32 blocks heals 1 HP/s)
        let prev_heal = self.healing_crystal_eid;
        let dragon_pos = self.position;
        let nearest_crystal_eid = self
            .crystals
            .iter()
            .filter(|c| c.alive)
            .filter_map(|c| {
                let d2 = (c.position[0] - dragon_pos[0]).powi(2)
                    + (c.position[1] - dragon_pos[1]).powi(2)
                    + (c.position[2] - dragon_pos[2]).powi(2);
                (d2 <= CRYSTAL_HEAL_RANGE * CRYSTAL_HEAL_RANGE).then_some((c.entity_id, d2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(eid, _)| eid);
        self.healing_crystal_eid = nearest_crystal_eid;
        if let Some(heal_eid) = nearest_crystal_eid
            && tick_number.is_multiple_of(20)
            && self.health < DRAGON_MAX_HEALTH
        {
            self.health = (self.health + 1.0).min(DRAGON_MAX_HEALTH);
            let _ = heal_eid;
        }
        if prev_heal != nearest_crystal_eid || tick_number.is_multiple_of(10) {
            let block_target = [
                self.position[0].round() as i32,
                self.position[1].round() as i32,
                self.position[2].round() as i32,
            ];
            for c in &mut self.crystals {
                if !c.alive {
                    continue;
                }
                let next_tgt = (nearest_crystal_eid == Some(c.entity_id)).then_some(block_target);
                if c.beam_target != next_tgt || prev_heal != nearest_crystal_eid {
                    c.beam_target = next_tgt;
                    out.crystal_heal_links.push((c.entity_id, next_tgt));
                }
            }
        }

        let nearest_player = survival_targets
            .iter()
            .copied()
            .filter(|(_, p)| p[0].is_finite() && p[1].is_finite() && p[2].is_finite())
            .min_by(|(_, a), (_, b)| {
                let da = (a[0] - dragon_pos[0]).powi(2) + (a[2] - dragon_pos[2]).powi(2);
                let db = (b[0] - dragon_pos[0]).powi(2) + (b[2] - dragon_pos[2]).powi(2);
                da.total_cmp(&db)
            });

        match self.phase {
            DragonPhase::Circling => {
                let speed = 0.025;
                self.orbit_angle = (self.orbit_angle + speed) % std::f64::consts::TAU;
                let r = 32.0 + (self.orbit_angle * 2.0).sin() * 4.0;
                let target_x = r * self.orbit_angle.cos();
                let target_z = r * self.orbit_angle.sin();
                let target_y = 84.0 + (self.orbit_angle * 3.0).sin() * 6.0;
                let dx = target_x - self.position[0];
                let dz = target_z - self.position[2];
                self.position[0] += dx * 0.14;
                self.position[1] += (target_y - self.position[1]) * 0.08;
                self.position[2] += dz * 0.14;
                self.yaw_deg = (dz.atan2(dx).to_degrees() as f32) - 90.0;
                out.moved = true;

                if self.phase_ticks >= 180 {
                    self.phase_ticks = 0;
                    let roll = (tick_number / 180) % 3;
                    self.phase = if nearest_player.is_some() && roll == 0 {
                        DragonPhase::Strafing
                    } else if nearest_player.is_some() && roll == 1 {
                        DragonPhase::Charging
                    } else {
                        DragonPhase::Perching
                    };
                }
            }
            DragonPhase::Strafing => {
                if let Some((_pid, ppos)) = nearest_player {
                    let dx = ppos[0] - self.position[0];
                    let dy = (ppos[1] + 10.0) - self.position[1];
                    let dz = ppos[2] - self.position[2];
                    let horiz = dx.hypot(dz).max(1e-4);
                    let step = 0.55;
                    self.position[0] += (dx / horiz) * step;
                    self.position[1] += dy.clamp(-0.25, 0.25);
                    self.position[2] += (dz / horiz) * step;
                    self.yaw_deg = (dz.atan2(dx).to_degrees() as f32) - 90.0;
                    out.moved = true;
                    if self.phase_ticks == 40 || (horiz < 24.0 && self.phase_ticks == 80) {
                        out.fire_dragon_fireball = Some((
                            [self.position[0], self.position[1] - 0.5, self.position[2]],
                            [ppos[0], ppos[1] + 1.0, ppos[2]],
                        ));
                    }
                }
                if self.phase_ticks >= 100 || nearest_player.is_none() {
                    self.phase = DragonPhase::Circling;
                    self.phase_ticks = 0;
                }
            }
            DragonPhase::Charging => {
                if let Some((pid, ppos)) = nearest_player {
                    let dx = ppos[0] - self.position[0];
                    let dy = (ppos[1] + 2.0) - self.position[1];
                    let dz = ppos[2] - self.position[2];
                    let len = dx.hypot(dy).hypot(dz);
                    if len.is_finite() {
                        let len = len.max(1e-4);
                        let step = 0.9;
                        self.position[0] += (dx / len) * step;
                        self.position[1] += (dy / len) * step;
                        self.position[2] += (dz / len) * step;
                        self.yaw_deg = (dz.atan2(dx).to_degrees() as f32) - 90.0;
                        out.moved = true;
                        if len < 4.0 && self.phase_ticks.is_multiple_of(12) {
                            out.damage_players.push((pid, 10.0));
                        }
                    }
                }
                if self.phase_ticks >= 70 || nearest_player.is_none() {
                    self.phase = DragonPhase::Circling;
                    self.phase_ticks = 0;
                }
            }
            DragonPhase::Perching => {
                let perch = [0.5, 65.5, 0.5];
                let dx = perch[0] - self.position[0];
                let dy = perch[1] - self.position[1];
                let dz = perch[2] - self.position[2];
                let dist = dx.hypot(dy).hypot(dz);
                if dist.is_finite() && dist > 0.6 {
                    let step = dist.min(0.65);
                    self.position[0] += (dx / dist) * step;
                    self.position[1] += (dy / dist) * step;
                    self.position[2] += (dz / dist) * step;
                    self.yaw_deg = (dz.atan2(dx).to_degrees() as f32) - 90.0;
                    out.moved = true;
                } else {
                    self.yaw_deg = (self.yaw_deg + 1.2) % 360.0;
                    out.moved = true;
                    if self.phase_ticks == 60 {
                        let yaw_r = f64::from(self.yaw_deg).to_radians();
                        out.spawn_breath_cloud = Some([
                            perch[0] - yaw_r.sin() * 4.5,
                            63.5,
                            perch[2] + yaw_r.cos() * 4.5,
                        ]);
                    }
                }
                if self.phase_ticks >= 160 {
                    self.phase = DragonPhase::Circling;
                    self.phase_ticks = 0;
                }
            }
            DragonPhase::Dying => {}
        }

        if tick_number.is_multiple_of(8) {
            out.boss_progress = Some((self.dragon_uuid, self.health_fraction()));
        }
        out
    }
}
