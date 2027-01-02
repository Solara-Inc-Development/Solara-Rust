//! Ballistic 3D projectile simulation (`minecraft:arrow`) for Solara-Server.

use uuid::Uuid;

#[inline]
fn finite_f32(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

#[inline]
fn is_finite_vec3(v: [f64; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

/// Active 3D arrow projectile flying through the Overworld (`minecraft:arrow`).
#[derive(Debug, Clone)]
pub struct WorldArrow {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub shooter_entity_id: i32,
    pub position: [f64; 3],
    pub prev_position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub ticks_alive: u16,
    pub damage: f32,
    pub potion_id: Option<u8>,
}

/// Active thrown splash or lingering potion projectile in flight.
#[derive(Debug, Clone)]
pub struct WorldThrownPotion {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub shooter_entity_id: i32,
    pub is_lingering: bool,
    pub potion_id: u8,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub ticks_alive: u16,
}

impl WorldThrownPotion {
    pub const SPLASH_ENTITY_TYPE: i32 = solara_data::generated_entities::id::SPLASH_POTION as i32;
    pub const LINGERING_ENTITY_TYPE: i32 =
        solara_data::generated_entities::id::LINGERING_POTION as i32;

    pub fn from_aim(
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        is_lingering: bool,
        potion_id: u8,
    ) -> Self {
        let yaw_rad = f64::from(finite_f32(yaw_deg)).to_radians();
        let pitch_rad = f64::from(finite_f32(pitch_deg).clamp(-89.9, 89.9)).to_radians();
        let cp = pitch_rad.cos();
        let dir = [
            -yaw_rad.sin() * cp,
            -pitch_rad.sin() + 0.10,
            yaw_rad.cos() * cp,
        ];
        let speed = 0.55;
        let start = [
            eye_pos[0] + dir[0] * 0.4,
            eye_pos[1] - 0.1 + dir[1] * 0.4,
            eye_pos[2] + dir[2] * 0.4,
        ];
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            shooter_entity_id,
            is_lingering,
            potion_id,
            position: start,
            velocity: [dir[0] * speed, dir[1] * speed, dir[2] * speed],
            ticks_alive: 0,
        }
    }

    pub const fn protocol_entity_type(&self) -> i32 {
        if self.is_lingering {
            Self::LINGERING_ENTITY_TYPE
        } else {
            Self::SPLASH_ENTITY_TYPE
        }
    }

    pub fn step_flight(&mut self) {
        self.position[0] += self.velocity[0];
        self.position[1] += self.velocity[1];
        self.position[2] += self.velocity[2];
        self.velocity[0] *= 0.99;
        self.velocity[1] = self.velocity[1] * 0.99 - 0.05;
        self.velocity[2] *= 0.99;
        self.ticks_alive = self.ticks_alive.saturating_add(1);
    }
}

/// Active lingering `minecraft:area_effect_cloud` (`entity_type = 3`) in the world.
#[derive(Debug, Clone)]
pub struct WorldAreaEffectCloud {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub position: [f64; 3],
    pub potion_id: u8,
    pub argb_color: i32,
    pub radius: f32,
    pub min_radius: f32,
    pub wait_ticks: i32,
    pub ticks_alive: i32,
    pub max_duration_ticks: i32,
}

impl WorldAreaEffectCloud {
    pub const PROTOCOL_ENTITY_TYPE: i32 =
        solara_data::generated_entities::id::AREA_EFFECT_CLOUD as i32;

    pub fn new(entity_id: i32, position: [f64; 3], potion_id: u8, argb_color: i32) -> Self {
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            position,
            potion_id,
            argb_color,
            radius: 3.0,
            min_radius: 0.25,
            wait_ticks: 10,
            ticks_alive: 0,
            max_duration_ticks: 600,
        }
    }

    /// Advances cloud lifetime by 1 tick (`50 ms`); returns `true` when this tick can apply effects.
    pub fn step_tick(&mut self) -> bool {
        self.ticks_alive = self.ticks_alive.saturating_add(1);
        // Shrinks smoothly over 600 ticks (Vanilla radiusPerTick = -3.0 / 600.0 = -0.005)
        self.radius = (self.radius - 0.005).max(0.0);
        self.ticks_alive > self.wait_ticks && self.ticks_alive % 5 == 0
    }

    pub fn consume_on_use(&mut self) {
        self.radius = (self.radius - 0.5).max(0.0);
    }

    pub fn is_expired(&self) -> bool {
        self.ticks_alive >= self.max_duration_ticks
            || !self.radius.is_finite()
            || self.radius < self.min_radius
    }
}

impl WorldArrow {
    pub const PROTOCOL_ENTITY_TYPE: i32 = solara_data::generated_entities::id::ARROW as i32;
    pub const BASE_DAMAGE: f32 = 8.0;
    pub const MAX_LIFETIME_TICKS: u16 = 120;

    /// Spawns a full-draw bow arrow from `eye_pos` using standard Minecraft `(yaw_deg, pitch_deg)`.
    pub fn from_aim(
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
    ) -> Self {
        Self::from_aim_with_power(entity_id, shooter_entity_id, eye_pos, yaw_deg, pitch_deg, 0)
    }

    /// Spawns a bow arrow boosted by `Power` enchantment (`+25% * (power_level + 1)` when `power_level > 0`).
    pub fn from_aim_with_power(
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        power_level: u8,
    ) -> Self {
        let yaw_deg = finite_f32(yaw_deg);
        let pitch_deg = finite_f32(pitch_deg);
        let yaw_rad = f64::from(yaw_deg).to_radians();
        let pitch_rad = f64::from(pitch_deg).to_radians();
        let cp = pitch_rad.cos();
        let dir = [-yaw_rad.sin() * cp, -pitch_rad.sin(), yaw_rad.cos() * cp];
        let speed = 1.45; // ~29 blocks/sec (50 ms tick)
        let start = [
            eye_pos[0] + dir[0] * 0.45,
            eye_pos[1] - 0.10 + dir[1] * 0.45,
            eye_pos[2] + dir[2] * 0.45,
        ];
        let damage = if power_level > 0 {
            Self::BASE_DAMAGE * (1.0 + 0.25 * (f32::from(power_level) + 1.0))
        } else {
            Self::BASE_DAMAGE
        };
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            shooter_entity_id,
            position: start,
            prev_position: start,
            velocity: [dir[0] * speed, dir[1] * speed, dir[2] * speed],
            yaw_deg,
            pitch_deg,
            ticks_alive: 0,
            damage,
            potion_id: None,
        }
    }

    pub fn with_potion(mut self, potion_id: Option<u8>) -> Self {
        self.potion_id = potion_id;
        self
    }

    /// Advances ballistic trajectory by 1 server tick (`50 ms`: velocity + drag + gravity).
    pub fn step_flight(&mut self) {
        self.prev_position = self.position;
        self.position[0] += self.velocity[0];
        self.position[1] += self.velocity[1];
        self.position[2] += self.velocity[2];
        self.velocity[0] *= 0.99;
        self.velocity[1] = self.velocity[1] * 0.99 - 0.05;
        self.velocity[2] *= 0.99;
        let horiz = self.velocity[0].hypot(self.velocity[2]);
        if horiz.is_finite() && self.velocity[1].is_finite() {
            self.pitch_deg = (-self.velocity[1].atan2(horiz.max(1e-6)).to_degrees()) as f32;
        }
        self.ticks_alive = self.ticks_alive.saturating_add(1);
    }

    pub const fn is_expired(&self) -> bool {
        self.ticks_alive >= Self::MAX_LIFETIME_TICKS
    }

    /// Checks swept segment `[prev_position -> position]` against an expanded entity AABB.
    pub fn intersects_target(&self, feet_pos: [f64; 3], half_w: f64, height: f64) -> bool {
        if !is_finite_vec3(self.prev_position)
            || !is_finite_vec3(self.position)
            || !is_finite_vec3(feet_pos)
            || !half_w.is_finite()
            || !height.is_finite()
            || half_w < 0.0
            || height < 0.0
        {
            return false;
        }
        let pad = 0.25;
        let min_b = [
            feet_pos[0] - half_w - pad,
            feet_pos[1] - pad,
            feet_pos[2] - half_w - pad,
        ];
        let max_b = [
            feet_pos[0] + half_w + pad,
            feet_pos[1] + height + pad,
            feet_pos[2] + half_w + pad,
        ];
        let seg = [
            self.position[0] - self.prev_position[0],
            self.position[1] - self.prev_position[1],
            self.position[2] - self.prev_position[2],
        ];
        let mut tmin = 0.0f64;
        let mut tmax = 1.0f64;
        for axis in 0..3 {
            if seg[axis].abs() < 1e-9 {
                if self.prev_position[axis] < min_b[axis] || self.prev_position[axis] > max_b[axis]
                {
                    return false;
                }
            } else {
                let inv = 1.0 / seg[axis];
                let mut t1 = (min_b[axis] - self.prev_position[axis]) * inv;
                let mut t2 = (max_b[axis] - self.prev_position[axis]) * inv;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                }
                tmin = tmin.max(t1);
                tmax = tmax.min(t2);
                if tmin > tmax {
                    return false;
                }
            }
        }
        true
    }
}

/// Active fishing bobber projectile (`minecraft:fishing_bobber`).
#[derive(Debug, Clone)]
pub struct WorldFishingHook {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub owner_entity_id: i32,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub ticks_alive: u16,
    pub in_water: bool,
    pub bite_countdown: i32,
    pub hooked_entity_id: Option<i32>,
}

impl WorldFishingHook {
    pub const PROTOCOL_ENTITY_TYPE: i32 =
        solara_data::generated_entities::id::FISHING_BOBBER as i32;

    pub fn from_cast(
        entity_id: i32,
        owner_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        bite_ticks: i32,
    ) -> Self {
        let yaw_deg = finite_f32(yaw_deg);
        let pitch_deg = finite_f32(pitch_deg);
        let yaw_r = f64::from(yaw_deg).to_radians();
        let pitch_r = f64::from(pitch_deg).to_radians();
        let dir = [
            -yaw_r.sin() * pitch_r.cos(),
            -pitch_r.sin() + 0.12,
            yaw_r.cos() * pitch_r.cos(),
        ];
        Self {
            entity_id,
            uuid: Uuid::from_u128(0xF15B_0000_0000_0000_u128 | (entity_id as u64 as u128)),
            owner_entity_id,
            position: [
                eye_pos[0] + dir[0] * 0.4,
                eye_pos[1],
                eye_pos[2] + dir[2] * 0.4,
            ],
            velocity: [dir[0] * 0.65, dir[1] * 0.65, dir[2] * 0.65],
            yaw_deg,
            pitch_deg,
            ticks_alive: 0,
            in_water: false,
            bite_countdown: bite_ticks.max(10),
            hooked_entity_id: None,
        }
    }

    pub fn is_biting(&self) -> bool {
        self.in_water && self.bite_countdown <= 0
    }

    /// Advances the fishing bobber one tick (`50 ms`). Returns `true` if `DATA_BITING` toggled.
    pub fn step_tick(&mut self, is_water: impl Fn(i32, i32, i32) -> bool) -> bool {
        self.ticks_alive = self.ticks_alive.saturating_add(1);
        if !is_finite_vec3(self.position) || !is_finite_vec3(self.velocity) {
            return false;
        }
        let was_biting = self.is_biting();
        let bx = self.position[0].floor() as i32;
        let by = self.position[1].floor() as i32;
        let by_below = by.saturating_sub(1);
        let bz = self.position[2].floor() as i32;
        let now_water = is_water(bx, by, bz) || (by_below != by && is_water(bx, by_below, bz));
        if now_water {
            self.in_water = true;
            self.velocity[0] *= 0.6;
            self.velocity[2] *= 0.6;
            // Bob gently at water surface
            let target_y = if is_water(bx, by, bz) {
                f64::from(by) + 0.85
            } else {
                f64::from(by_below) + 0.85
            };
            self.velocity[1] = (target_y - self.position[1]).clamp(-0.12, 0.12);
            self.position[0] += self.velocity[0];
            self.position[1] += self.velocity[1];
            self.position[2] += self.velocity[2];
            if self.bite_countdown > 0 {
                self.bite_countdown -= 1;
                if self.bite_countdown == 0 {
                    // Splash dip impulse on fish bite
                    self.position[1] -= 0.18;
                }
            } else {
                self.bite_countdown -= 1;
                if self.bite_countdown <= -40 {
                    // Bite window (2s) expired; clear biting and schedule next bite.
                    self.bite_countdown = 120;
                }
            }
        } else {
            self.in_water = false;
            self.velocity[1] -= 0.04;
            self.velocity[0] *= 0.94;
            self.velocity[2] *= 0.94;
            self.position[0] += self.velocity[0];
            self.position[1] = (self.position[1] + self.velocity[1]).max(-64.0);
            self.position[2] += self.velocity[2];
        }
        was_biting != self.is_biting()
    }

    /// Rolls vanilla-weighted fishing loot (`cod`, `salmon`, `tropical_fish`, `pufferfish`,
    /// plus `lily_pad`, `saddle`, `name_tag`) and returned catch XP (`1..=6`).
    pub fn roll_fishing_loot(rng_seed: u64) -> (u32, u8, i32) {
        use solara_data::generated_items::id as item_id;
        let roll = (rng_seed.wrapping_mul(6364136223846793005).wrapping_add(1) >> 32) % 100;
        let xp = 1 + ((rng_seed % 6) as i32);
        let item = match roll {
            0..=50 => item_id::COD,
            51..=74 => item_id::SALMON,
            75..=82 => item_id::PUFFERFISH,
            83..=86 => item_id::TROPICAL_FISH,
            87..=92 => item_id::LILY_PAD,
            93..=96 => item_id::NAME_TAG,
            _ => item_id::SADDLE,
        };
        (item, 1, xp)
    }
}

/// Active Nether/Boss ranged fireball or skull projectile (`SmallFireball`, `Fireball`, `WitherSkull`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FireballKind {
    SmallFireball,  // Blaze
    GhastFireball,  // Ghast
    WitherSkull,    // Wither
    ChargedSkull,   // Blue Wither skull
    DragonFireball, // Ender Dragon
}

impl FireballKind {
    pub const fn protocol_entity_type(self) -> i32 {
        use solara_data::generated_entities::id as eid;
        match self {
            Self::SmallFireball => eid::SMALL_FIREBALL as i32,
            Self::GhastFireball => eid::FIREBALL as i32,
            Self::WitherSkull | Self::ChargedSkull => eid::WITHER_SKULL as i32,
            Self::DragonFireball => eid::DRAGON_FIREBALL as i32,
        }
    }

    pub const fn direct_damage(self) -> f32 {
        match self {
            Self::SmallFireball => 5.0,
            Self::GhastFireball => 6.0,
            Self::WitherSkull => 8.0,
            Self::ChargedSkull => 10.0,
            Self::DragonFireball => 6.0,
        }
    }

    pub const fn speed(self) -> f64 {
        match self {
            Self::SmallFireball => 0.72,
            Self::GhastFireball => 0.58,
            Self::WitherSkull => 0.78,
            Self::ChargedSkull => 0.62,
            Self::DragonFireball => 0.72,
        }
    }

    pub const fn applies_wither_ticks(self) -> i32 {
        match self {
            Self::WitherSkull | Self::ChargedSkull => 200, // 10 seconds Wither I
            _ => 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WorldFireball {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub shooter_entity_id: i32,
    pub kind: FireballKind,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub ticks_alive: u16,
}

impl WorldFireball {
    pub const MAX_LIFETIME_TICKS: u16 = 160;

    pub fn toward_target(
        entity_id: i32,
        shooter_entity_id: i32,
        kind: FireballKind,
        origin: [f64; 3],
        target: [f64; 3],
    ) -> Self {
        let dx = target[0] - origin[0];
        let dy = target[1] - origin[1];
        let dz = target[2] - origin[2];
        let len = dx.hypot(dy).hypot(dz);
        let spd = kind.speed();
        let velocity = if len.is_finite() {
            let len = len.max(1e-5);
            [(dx / len) * spd, (dy / len) * spd, (dz / len) * spd]
        } else {
            [0.0, 0.0, 0.0]
        };
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            shooter_entity_id,
            kind,
            position: origin,
            velocity,
            ticks_alive: 0,
        }
    }

    pub fn step_flight(&mut self) {
        self.position[0] += self.velocity[0];
        self.position[1] += self.velocity[1];
        self.position[2] += self.velocity[2];
        self.ticks_alive = self.ticks_alive.saturating_add(1);
    }

    pub const fn is_expired(&self) -> bool {
        self.ticks_alive >= Self::MAX_LIFETIME_TICKS
    }

    pub fn intersects_point(&self, target: [f64; 3], radius: f64) -> bool {
        if !radius.is_finite() || radius < 0.0 {
            return false;
        }
        let dx = self.position[0] - target[0];
        let dy = self.position[1] - target[1];
        let dz = self.position[2] - target[2];
        dx * dx + dy * dy + dz * dz <= radius * radius
    }
}

/// Active thrown Eye of Ender (`minecraft:eye_of_ender`) floating toward the nearest Stronghold.
#[derive(Debug, Clone)]
pub struct WorldEyeOfEnder {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub position: [f64; 3],
    pub target: [f64; 3],
    pub ticks_alive: u16,
    pub survives: bool,
}

impl WorldEyeOfEnder {
    pub const PROTOCOL_ENTITY_TYPE: i32 = solara_data::generated_entities::id::EYE_OF_ENDER as i32;
    pub const MAX_LIFETIME_TICKS: u16 = 80;

    pub fn new(entity_id: i32, origin: [f64; 3], target: [f64; 3], survives: bool) -> Self {
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            position: origin,
            target,
            ticks_alive: 0,
            survives,
        }
    }

    /// Moves toward Stronghold XZ while gracefully rising; returns `true` when expired.
    pub fn step_flight(&mut self) -> bool {
        self.ticks_alive = self.ticks_alive.saturating_add(1);
        let dx = self.target[0] - self.position[0];
        let dz = self.target[2] - self.position[2];
        let horiz = dx.hypot(dz);
        if !horiz.is_finite() || !self.position[1].is_finite() || !self.target[1].is_finite() {
            return self.ticks_alive >= Self::MAX_LIFETIME_TICKS;
        }
        if horiz > 1.0 {
            let step = horiz.min(0.45);
            self.position[0] += (dx / horiz) * step;
            self.position[2] += (dz / horiz) * step;
        }
        let target_y = if horiz < 12.0 {
            self.target[1]
        } else {
            self.position[1] + 0.14
        };
        self.position[1] += (target_y - self.position[1]).clamp(-0.25, 0.22);
        self.ticks_alive >= Self::MAX_LIFETIME_TICKS
    }
}

/// Active thrown Ender Pearl (`minecraft:ender_pearl`): teleports thrower on impact (`5.0` dmg).
#[derive(Debug, Clone)]
pub struct WorldEnderPearl {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub owner_entity_id: i32,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub ticks_alive: u16,
}

impl WorldEnderPearl {
    pub const PROTOCOL_ENTITY_TYPE: i32 = solara_data::generated_entities::id::ENDER_PEARL as i32;
    pub const MAX_LIFETIME_TICKS: u16 = 120;
    pub const TELEPORT_DAMAGE: f32 = 5.0;

    pub fn from_aim(
        entity_id: i32,
        owner_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
    ) -> Self {
        let yaw_r = f64::from(finite_f32(yaw_deg)).to_radians();
        let pitch_r = f64::from(finite_f32(pitch_deg).clamp(-89.0, 89.0)).to_radians();
        let cp = pitch_r.cos();
        let dir = [-yaw_r.sin() * cp, -pitch_r.sin(), yaw_r.cos() * cp];
        let speed = 1.35;
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            owner_entity_id,
            position: [eye_pos[0], eye_pos[1] - 0.1, eye_pos[2]],
            velocity: [dir[0] * speed, dir[1] * speed, dir[2] * speed],
            ticks_alive: 0,
        }
    }

    pub fn step_flight(&mut self) {
        self.position[0] += self.velocity[0];
        self.position[1] += self.velocity[1];
        self.position[2] += self.velocity[2];
        self.velocity[0] *= 0.99;
        self.velocity[1] = self.velocity[1] * 0.99 - 0.03;
        self.velocity[2] *= 0.99;
        self.ticks_alive = self.ticks_alive.saturating_add(1);
    }

    pub const fn is_expired(&self) -> bool {
        self.ticks_alive >= Self::MAX_LIFETIME_TICKS
    }
}

/// Active homing Shulker Bullet (`minecraft:shulker_bullet`): deals `4.0` dmg + `Levitation I` (`10s`).
#[derive(Debug, Clone)]
pub struct WorldShulkerBullet {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub target_entity_id: i32,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub ticks_alive: u16,
}

impl WorldShulkerBullet {
    pub const PROTOCOL_ENTITY_TYPE: i32 =
        solara_data::generated_entities::id::SHULKER_BULLET as i32;
    pub const MAX_LIFETIME_TICKS: u16 = 200;
    pub const DIRECT_DAMAGE: f32 = 4.0;
    pub const LEVITATION_TICKS: i32 = 200;

    pub fn new(entity_id: i32, target_entity_id: i32, origin: [f64; 3]) -> Self {
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            target_entity_id,
            position: origin,
            velocity: [0.0, 0.25, 0.0],
            ticks_alive: 0,
        }
    }

    /// Steers gently toward `target_pos`; returns `true` if close enough to hit.
    pub fn step_homing(&mut self, target_pos: [f64; 3]) -> bool {
        self.ticks_alive = self.ticks_alive.saturating_add(1);
        let dx = target_pos[0] - self.position[0];
        let dy = (target_pos[1] + 1.0) - self.position[1];
        let dz = target_pos[2] - self.position[2];
        let dist = dx.hypot(dy).hypot(dz);
        if !dist.is_finite() {
            return false;
        }
        let dist = dist.max(1e-4);
        let speed = 0.24;
        self.velocity[0] = self.velocity[0] * 0.72 + (dx / dist) * speed * 0.28;
        self.velocity[1] = self.velocity[1] * 0.72 + (dy / dist) * speed * 0.28;
        self.velocity[2] = self.velocity[2] * 0.72 + (dz / dist) * speed * 0.28;
        self.position[0] += self.velocity[0];
        self.position[1] += self.velocity[1];
        self.position[2] += self.velocity[2];
        dist <= 0.95
    }

    pub const fn is_expired(&self) -> bool {
        self.ticks_alive >= Self::MAX_LIFETIME_TICKS
    }
}

/// Thrown Trident projectile (`minecraft:trident`) with Loyalty return & Riptide launch helpers.
#[derive(Debug, Clone)]
pub struct WorldThrownTrident {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub owner_entity_id: i32,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub loyalty_level: u8,
    pub channeling: bool,
    pub stuck: bool,
    pub returning: bool,
    pub ticks_alive: u16,
}

impl WorldThrownTrident {
    pub const PROTOCOL_ENTITY_TYPE: i32 = solara_data::generated_entities::id::TRIDENT as i32;
    pub const BASE_DAMAGE: f32 = 8.0;

    pub fn from_aim(
        entity_id: i32,
        owner_entity_id: i32,
        origin: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        loyalty_level: u8,
        channeling: bool,
    ) -> Self {
        let yaw = f64::from(finite_f32(yaw_deg)).to_radians();
        let pitch = f64::from(finite_f32(pitch_deg)).to_radians();
        let speed = 2.5;
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            owner_entity_id,
            position: origin,
            velocity: [
                -yaw.sin() * pitch.cos() * speed,
                -pitch.sin() * speed,
                yaw.cos() * pitch.cos() * speed,
            ],
            loyalty_level,
            channeling,
            stuck: false,
            returning: false,
            ticks_alive: 0,
        }
    }

    /// Computes Riptide launch velocity impulse (`level = 1..=3`) when thrown in water or rain.
    pub fn riptide_impulse(yaw_deg: f32, pitch_deg: f32, level: u8) -> [f64; 3] {
        let yaw = f64::from(finite_f32(yaw_deg)).to_radians();
        let pitch = f64::from(finite_f32(pitch_deg)).to_radians();
        let mult = 1.0 + 0.5 * f64::from(level.clamp(1, 3));
        [
            -yaw.sin() * pitch.cos() * mult,
            -pitch.sin() * mult,
            yaw.cos() * pitch.cos() * mult,
        ]
    }

    /// Advances trident flight or Loyalty return toward `owner_pos`. Returns `true` when picked up by owner.
    pub fn step_with_owner(&mut self, owner_pos: [f64; 3]) -> bool {
        self.ticks_alive = self.ticks_alive.saturating_add(1);
        if self.returning && self.loyalty_level > 0 {
            let dx = owner_pos[0] - self.position[0];
            let dy = owner_pos[1] + 1.0 - self.position[1];
            let dz = owner_pos[2] - self.position[2];
            let dist = dx.hypot(dy).hypot(dz);
            if !dist.is_finite() {
                return false;
            }
            if dist <= 1.25 {
                return true;
            }
            let pull = 0.65 * f64::from(self.loyalty_level);
            self.position[0] += (dx / dist) * pull.min(dist);
            self.position[1] += (dy / dist) * pull.min(dist);
            self.position[2] += (dz / dist) * pull.min(dist);
            return false;
        }
        if !self.stuck {
            self.position[0] += self.velocity[0];
            self.position[1] += self.velocity[1];
            self.position[2] += self.velocity[2];
            self.velocity[0] *= 0.99;
            self.velocity[1] = self.velocity[1] * 0.99 - 0.05;
            self.velocity[2] *= 0.99;
        }
        if self.ticks_alive >= 60 && self.loyalty_level > 0 {
            self.returning = true;
        }
        false
    }
}

/// Active Wind Charge (`minecraft:wind_charge` or `minecraft:breeze_wind_charge`) projectile.
#[derive(Debug, Clone)]
pub struct WorldWindCharge {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub shooter_entity_id: i32,
    pub is_breeze: bool,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub ticks_alive: u16,
}

impl WorldWindCharge {
    pub const PLAYER_ENTITY_TYPE: i32 = solara_data::generated_entities::id::WIND_CHARGE as i32;
    pub const BREEZE_ENTITY_TYPE: i32 =
        solara_data::generated_entities::id::BREEZE_WIND_CHARGE as i32;
    pub const MAX_LIFETIME_TICKS: u16 = 80;

    pub fn from_aim(
        entity_id: i32,
        shooter_entity_id: i32,
        origin: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        is_breeze: bool,
    ) -> Self {
        let yaw = f64::from(finite_f32(yaw_deg)).to_radians();
        let pitch = f64::from(finite_f32(pitch_deg).clamp(-89.9, 89.9)).to_radians();
        let speed = if is_breeze { 0.9 } else { 1.5 };
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            shooter_entity_id,
            is_breeze,
            position: origin,
            velocity: [
                -yaw.sin() * pitch.cos() * speed,
                -pitch.sin() * speed,
                yaw.cos() * pitch.cos() * speed,
            ],
            ticks_alive: 0,
        }
    }

    pub fn from_direction(
        entity_id: i32,
        shooter_entity_id: i32,
        origin: [f64; 3],
        target: [f64; 3],
        is_breeze: bool,
    ) -> Self {
        let dx = target[0] - origin[0];
        let dy = target[1] - origin[1];
        let dz = target[2] - origin[2];
        let dist = dx.hypot(dy).hypot(dz);
        let speed = if is_breeze { 0.9 } else { 1.5 };
        let velocity = if dist.is_finite() {
            let dist = dist.max(1e-4);
            [
                (dx / dist) * speed,
                (dy / dist) * speed,
                (dz / dist) * speed,
            ]
        } else {
            [0.0, 0.0, 0.0]
        };
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            shooter_entity_id,
            is_breeze,
            position: origin,
            velocity,
            ticks_alive: 0,
        }
    }

    pub const fn protocol_entity_type(&self) -> i32 {
        if self.is_breeze {
            Self::BREEZE_ENTITY_TYPE
        } else {
            Self::PLAYER_ENTITY_TYPE
        }
    }

    pub const fn burst_radius(&self) -> f64 {
        if self.is_breeze { 3.0 } else { 1.2 }
    }

    /// Advances wind charge linearly with zero gravity.
    pub fn step_flight(&mut self) {
        self.position[0] += self.velocity[0];
        self.position[1] += self.velocity[1];
        self.position[2] += self.velocity[2];
        self.ticks_alive = self.ticks_alive.saturating_add(1);
    }

    pub const fn is_expired(&self) -> bool {
        self.ticks_alive >= Self::MAX_LIFETIME_TICKS
    }

    /// Computes radial knockback displacement for an entity at `entity_pos` from a burst at `self.position`.
    pub fn burst_knockback(&self, entity_pos: [f64; 3]) -> Option<[f64; 3]> {
        let dx = entity_pos[0] - self.position[0];
        let dy = entity_pos[1] - self.position[1];
        let dz = entity_pos[2] - self.position[2];
        let dist = dx.hypot(dy).hypot(dz);
        let radius = self.burst_radius();
        if !dist.is_finite() || dist > radius {
            return None;
        }
        let strength = if self.is_breeze { 1.0 } else { 1.2 } * (1.0 - dist / (radius + 0.5));
        let inv = if dist > 1e-4 { 1.0 / dist } else { 0.0 };
        Some([
            dx * inv * strength,
            (dy * inv * 0.4 + 0.85) * strength,
            dz * inv * strength,
        ])
    }

    /// Returns `true` if a Wind Charge burst toggles this MC `26.3` block (non-iron doors/trapdoors, levers, buttons, fence gates, copper bulbs, bell).
    pub fn can_toggle_redstone_block(block_name: &str) -> bool {
        let bare = block_name.strip_prefix("minecraft:").unwrap_or(block_name);
        (bare.ends_with("_door") && bare != "iron_door")
            || (bare.ends_with("_trapdoor") && bare != "iron_trapdoor")
            || bare.ends_with("_button")
            || bare.ends_with("_fence_gate")
            || bare == "lever"
            || bare.contains("copper_bulb")
            || bare == "bell"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_flies_forward_and_detects_target_intersection() {
        // yaw = 0 in Minecraft faces +Z
        let mut arrow = WorldArrow::from_aim(500, 1, [0.0, 1.62, 0.0], 0.0, 0.0);
        arrow.step_flight();
        assert!(arrow.position[2] > 1.5);
        assert!(arrow.intersects_target([0.0, 0.0, 1.8], 0.4, 1.95));
        assert!(!arrow.intersects_target([10.0, 0.0, 1.8], 0.4, 1.95));
    }

    #[test]
    fn fishing_hook_lands_in_water_bites_and_rolls_loot() {
        let mut hook = WorldFishingHook::from_cast(900, 1, [0.0, 65.6, 0.0], 0.0, 10.0, 10);
        let mut triggered_bite = false;
        for _ in 0..16 {
            if hook.step_tick(|_, y, _| y == 64) {
                triggered_bite = true;
            }
        }
        assert!(hook.in_water);
        assert!(triggered_bite);
        assert!(hook.is_biting());
        let (loot_id, cnt, xp) = WorldFishingHook::roll_fishing_loot(42);
        assert!(loot_id > 0 && cnt == 1 && (1..=6).contains(&xp));
    }

    #[test]
    fn phase25_ender_pearl_and_shulker_bullet_step_cleanly() {
        let mut pearl = WorldEnderPearl::from_aim(910, 1, [0.0, 65.6, 0.0], 0.0, 0.0);
        pearl.step_flight();
        assert!(pearl.position[2] > 1.2);

        let mut bullet = WorldShulkerBullet::new(911, 1, [0.0, 66.0, 0.0]);
        let mut hit = false;
        for _ in 0..40 {
            if bullet.step_homing([2.0, 65.0, 0.0]) {
                hit = true;
                break;
            }
        }
        assert!(hit);
    }

    #[test]
    fn phase31_trident_riptide_and_loyalty_return_work() {
        let imp = WorldThrownTrident::riptide_impulse(0.0, 0.0, 3);
        assert!(imp[2] > 2.4);
        let mut t = WorldThrownTrident::from_aim(912, 1, [0.0, 65.0, 0.0], 0.0, 0.0, 3, true);
        assert!(t.channeling);
        for _ in 0..61 {
            let _ = t.step_with_owner([0.0, 65.0, 0.0]);
        }
        assert!(t.returning);
        let mut returned = false;
        for _ in 0..100 {
            if t.step_with_owner([0.0, 65.0, 0.0]) {
                returned = true;
                break;
            }
        }
        assert!(returned);
    }

    #[test]
    fn phase33_wind_charge_flight_knockback_and_redstone_toggle_work() {
        let mut wc = WorldWindCharge::from_aim(913, 1, [0.0, 65.0, 0.0], 0.0, 0.0, false);
        wc.step_flight();
        assert!(wc.position[2] > 1.4);
        assert_eq!(
            wc.protocol_entity_type(),
            WorldWindCharge::PLAYER_ENTITY_TYPE
        );
        let kb = wc
            .burst_knockback([0.0, 65.0, 1.8])
            .expect("in burst radius");
        assert!(kb[1] > 0.4);
        assert!(wc.burst_knockback([10.0, 65.0, 0.0]).is_none());
        assert!(WorldWindCharge::can_toggle_redstone_block(
            "minecraft:copper_bulb"
        ));
        assert!(WorldWindCharge::can_toggle_redstone_block(
            "minecraft:oak_trapdoor"
        ));
        assert!(!WorldWindCharge::can_toggle_redstone_block(
            "minecraft:iron_door"
        ));
    }

    #[test]
    fn projectile_safety_and_parity_fixes_work() {
        // Power level u8::MAX must not overflow
        let max_pow = WorldArrow::from_aim_with_power(
            1,
            2,
            [0.0, 64.0, 0.0],
            f32::NAN,
            f32::INFINITY,
            u8::MAX,
        );
        assert!(max_pow.damage.is_finite() && max_pow.position.iter().all(|v| v.is_finite()));

        // Arrow AABB intersection rejects NaN and negative dims
        assert!(!max_pow.intersects_target([f64::NAN, 64.0, 0.0], 0.5, 1.8));
        assert!(!max_pow.intersects_target([0.0, 64.0, 0.0], -1.0, 1.8));

        // Thrown potion / pearl / wind charge sanitize NaN angles
        let pot = WorldThrownPotion::from_aim(2, 1, [0.0, 64.0, 0.0], f32::NAN, f32::NAN, false, 1);
        assert!(pot.velocity.iter().all(|v| v.is_finite()));
        let pearl = WorldEnderPearl::from_aim(3, 1, [0.0, 64.0, 0.0], f32::INFINITY, f32::NAN);
        assert!(pearl.velocity.iter().all(|v| v.is_finite()));
        let wc =
            WorldWindCharge::from_direction(4, 1, [0.0, 64.0, 0.0], [f64::NAN, 64.0, 0.0], false);
        assert_eq!(wc.velocity, [0.0, 0.0, 0.0]);
        assert!(wc.burst_knockback([f64::NAN, 64.0, 0.0]).is_none());

        // AreaEffectCloud expires cleanly when radius is NaN
        let mut cloud = WorldAreaEffectCloud::new(5, [0.0, 64.0, 0.0], 1, 0);
        cloud.radius = f32::NAN;
        assert!(cloud.is_expired());

        // Fireball rejects negative radius and non-finite targets
        let fb = WorldFireball::toward_target(
            6,
            1,
            FireballKind::GhastFireball,
            [0.0, 64.0, 0.0],
            [f64::NAN, 64.0, 0.0],
        );
        assert_eq!(fb.velocity, [0.0, 0.0, 0.0]);
        assert!(!fb.intersects_point([0.0, 64.0, 0.0], -5.0));

        // Shulker bullet rejects NaN target without poisoning position
        let mut bullet = WorldShulkerBullet::new(7, 1, [0.0, 64.0, 0.0]);
        assert!(!bullet.step_homing([f64::NAN, 64.0, 0.0]));
        assert!(bullet.position.iter().all(|v| v.is_finite()));

        // Fishing hook clears biting after 40-tick bite window & exits water cleanly & handles i32::MIN
        let mut hook = WorldFishingHook::from_cast(8, 1, [0.0, 64.8, 0.0], 0.0, 0.0, 10);
        let mut saw_bite = false;
        let mut saw_expire = false;
        for _ in 0..55 {
            if hook.step_tick(|_, y, _| y == 64) {
                if hook.is_biting() {
                    saw_bite = true;
                } else if saw_bite {
                    saw_expire = true;
                }
            }
        }
        assert!(saw_bite && saw_expire && !hook.is_biting());
        hook.step_tick(|_, _, _| false);
        assert!(!hook.in_water);
        hook.position[1] = f64::from(i32::MIN);
        let _ = hook.step_tick(|_, _, _| false);

        // Stuck Loyalty trident still transitions to returning after 60 ticks and applies air drag in flight
        let mut stuck_trident =
            WorldThrownTrident::from_aim(9, 1, [0.0, 64.0, 10.0], 0.0, 0.0, 3, false);
        stuck_trident.stuck = true;
        for _ in 0..60 {
            let _ = stuck_trident.step_with_owner([0.0, 64.0, 0.0]);
        }
        assert!(stuck_trident.returning);
        assert!(!stuck_trident.step_with_owner([f64::NAN, 64.0, 0.0]));

        let mut flying = WorldThrownTrident::from_aim(10, 1, [0.0, 64.0, 0.0], 0.0, 0.0, 0, false);
        let v0 = flying.velocity[2];
        let _ = flying.step_with_owner([0.0, 64.0, 0.0]);
        assert!(flying.velocity[2] < v0);
    }
}
