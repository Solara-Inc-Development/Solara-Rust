//! Lightweight 3D voxel block-break particles, combat hit sparks, and Overworld rain streaks
//! for Solara-Client, designed for zero-stall per-frame CPU stepping (`swap_remove` + hard cap).

use glam::Vec3;

/// Maximum simultaneous 3D particles/raindrops kept active to guarantee zero frame-time spikes.
pub const MAX_ACTIVE_PARTICLES: usize = 768;

/// Single 3D oriented/axis-aligned colored particle rendered in the entity pass.
#[derive(Debug, Clone, Copy)]
pub struct Particle {
    pub pos: Vec3,
    pub vel: Vec3,
    pub half_extents: Vec3,
    pub color: [u8; 4],
    pub gravity_scale: f32,
    pub life_left: f32,
}

/// Ambient Nether biome particle theme selected from the player's current dimension/biome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetherBiomeAmbient {
    Wastes,
    SoulSandValley,
    CrimsonForest,
    WarpedForest,
    BasaltDeltas,
}

/// Ambient particle theme across Overworld, Nether, and End biomes (`MC 26.3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BiomeAmbient {
    SnowFlakes,
    CherryPetals,
    PaleLeaves,
    AutumnLeaves,
    SporeBlossom,
    SulfurMist,
    SculkMotes,
    SwampFireflies,
    DesertDust,
    EndMotes,
    Nether(NetherBiomeAmbient),
}

/// Deterministic fast xorshift32 PRNG for zero-syscall visual particle scatter.
#[derive(Debug, Clone)]
pub struct ParticleWorld {
    particles: Vec<Particle>,
    evict_cursor: usize,
    raining: bool,
    nether_biome: Option<NetherBiomeAmbient>,
    biome_ambient: Option<BiomeAmbient>,
    rain_accum: f32,
    ambient_accum: f32,
    rng_state: u32,
}

impl Default for ParticleWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl ParticleWorld {
    pub fn new() -> Self {
        Self {
            particles: Vec::with_capacity(MAX_ACTIVE_PARTICLES),
            evict_cursor: 0,
            raining: false,
            nether_biome: None,
            biome_ambient: None,
            rain_accum: 0.0,
            ambient_accum: 0.0,
            rng_state: 0x9E37_79B9,
        }
    }

    #[inline]
    fn next_f32(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = if x == 0 { 0xA5A5_5A5A } else { x };
        ((self.rng_state >> 8) as f32) * (1.0 / 16_777_216.0)
    }

    #[inline]
    fn push_capped(&mut self, p: Particle) {
        if !p.pos.is_finite()
            || !p.vel.is_finite()
            || !p.half_extents.is_finite()
            || p.half_extents.min_element() < 0.0
            || !p.gravity_scale.is_finite()
            || !p.life_left.is_finite()
            || p.life_left <= 0.0
        {
            return;
        }
        if self.particles.len() >= MAX_ACTIVE_PARTICLES {
            let idx = self.evict_cursor % self.particles.len();
            self.evict_cursor = self.evict_cursor.wrapping_add(1);
            self.particles[idx] = p;
        } else {
            self.particles.push(p);
        }
    }

    pub fn set_raining(&mut self, raining: bool) {
        self.raining = raining;
    }

    pub fn is_raining(&self) -> bool {
        self.raining
    }

    pub fn set_nether_biome(&mut self, biome: Option<NetherBiomeAmbient>) {
        self.nether_biome = biome;
        if let Some(nb) = biome {
            self.biome_ambient = Some(BiomeAmbient::Nether(nb));
        } else if matches!(self.biome_ambient, Some(BiomeAmbient::Nether(_))) {
            self.biome_ambient = None;
        }
    }

    pub fn nether_biome(&self) -> Option<NetherBiomeAmbient> {
        self.nether_biome
    }

    pub fn set_biome_ambient(&mut self, ambient: Option<BiomeAmbient>) {
        self.biome_ambient = ambient;
        self.nether_biome = match ambient {
            Some(BiomeAmbient::Nether(nb)) => Some(nb),
            _ => None,
        };
    }

    pub fn biome_ambient(&self) -> Option<BiomeAmbient> {
        self.biome_ambient
    }

    /// Spawns `count` particles for any official MC `26.3` particle registry ID (`0..=127`).
    pub fn spawn_mc_particle(&mut self, particle_id: u32, origin: Vec3, count: usize) -> bool {
        if !origin.is_finite() {
            return false;
        }
        let Some(spec) = solara_data::particle_spec(particle_id) else {
            return false;
        };
        let n = count.min(32);
        for _ in 0..n {
            let ox = (self.next_f32() - 0.5) * 0.6;
            let oy = (self.next_f32() - 0.5) * 0.6;
            let oz = (self.next_f32() - 0.5) * 0.6;
            let vx = spec.vel_base[0] + (self.next_f32() - 0.5) * spec.scatter;
            let vy = spec.vel_base[1] + (self.next_f32() - 0.5) * spec.scatter * 0.5;
            let vz = spec.vel_base[2] + (self.next_f32() - 0.5) * spec.scatter;
            let life = spec.life_base + self.next_f32() * 0.35;
            self.push_capped(Particle {
                pos: origin + Vec3::new(ox, oy, oz),
                vel: Vec3::new(vx, vy, vz),
                half_extents: Vec3::splat(spec.half_extent),
                color: spec.rgba,
                gravity_scale: spec.gravity_scale,
                life_left: life,
            });
        }
        true
    }

    /// Spawns swirling purple sparkles around active Nether portal blocks or during teleport.
    pub fn spawn_portal_sparkles(&mut self, origin: Vec3, count: usize) {
        for _ in 0..count.min(24) {
            let ox = (self.next_f32() - 0.5) * 1.4;
            let oy = (self.next_f32() - 0.2) * 2.0;
            let oz = (self.next_f32() - 0.5) * 1.4;
            let vx = (self.next_f32() - 0.5) * 0.6;
            let vy = 0.25 + self.next_f32() * 0.6;
            let vz = (self.next_f32() - 0.5) * 0.6;
            let purple = if self.next_f32() > 0.4 {
                [178, 72, 246, 235]
            } else {
                [218, 128, 255, 225]
            };
            let life = 0.65 + self.next_f32() * 0.55;
            self.push_capped(Particle {
                pos: origin + Vec3::new(ox, oy, oz),
                vel: Vec3::new(vx, vy, vz),
                half_extents: Vec3::splat(0.055),
                color: purple,
                gravity_scale: 0.0,
                life_left: life,
            });
        }
    }

    pub fn particles(&self) -> &[Particle] {
        &self.particles
    }

    /// Spawns a 3D burst of 18 voxel fragments when a block breaks (`LEVEL_EVENT 2001`).
    pub fn spawn_block_break(&mut self, block_pos: [i32; 3], base_rgba: [u8; 4]) {
        let center = Vec3::new(
            block_pos[0] as f32 + 0.5,
            block_pos[1] as f32 + 0.5,
            block_pos[2] as f32 + 0.5,
        );
        for _ in 0..18 {
            let ox = (self.next_f32() - 0.5) * 0.72;
            let oy = (self.next_f32() - 0.5) * 0.72;
            let oz = (self.next_f32() - 0.5) * 0.72;
            let vx = ox * 4.6 + (self.next_f32() - 0.5) * 1.6;
            let vy = 2.4 + self.next_f32() * 3.2;
            let vz = oz * 4.6 + (self.next_f32() - 0.5) * 1.6;
            let shade = 0.78 + self.next_f32() * 0.30;
            let color = [
                ((f32::from(base_rgba[0]) * shade).clamp(0.0, 255.0)) as u8,
                ((f32::from(base_rgba[1]) * shade).clamp(0.0, 255.0)) as u8,
                ((f32::from(base_rgba[2]) * shade).clamp(0.0, 255.0)) as u8,
                255,
            ];
            let life = 0.45 + self.next_f32() * 0.45;
            self.push_capped(Particle {
                pos: center + Vec3::new(ox, oy, oz),
                vel: Vec3::new(vx, vy, vz),
                half_extents: Vec3::splat(0.065),
                color,
                gravity_scale: 1.0,
                life_left: life,
            });
        }
    }

    /// Spawns 12 bright melee hit sparks at `pos`.
    pub fn spawn_combat_sparks(&mut self, pos: Vec3) {
        for _ in 0..12 {
            let vx = (self.next_f32() - 0.5) * 5.2;
            let vy = 1.6 + self.next_f32() * 3.4;
            let vz = (self.next_f32() - 0.5) * 5.2;
            let life = 0.32 + self.next_f32() * 0.22;
            self.push_capped(Particle {
                pos,
                vel: Vec3::new(vx, vy, vz),
                half_extents: Vec3::splat(0.05),
                color: [252, 96, 78, 255],
                gravity_scale: 0.75,
                life_left: life,
            });
        }
    }

    /// Spawns floating crimson love-heart particles above breeding animals (`ENTITY_EVENT 18`).
    pub fn spawn_love_hearts(&mut self, pos: Vec3) {
        for _ in 0..8 {
            let ox = (self.next_f32() - 0.5) * 0.9;
            let oy = 0.7 + self.next_f32() * 0.55;
            let oz = (self.next_f32() - 0.5) * 0.9;
            let vx = (self.next_f32() - 0.5) * 0.35;
            let vy = 0.85 + self.next_f32() * 0.45;
            let vz = (self.next_f32() - 0.5) * 0.35;
            let life = 0.85 + self.next_f32() * 0.4;
            self.push_capped(Particle {
                pos: pos + Vec3::new(ox, oy, oz),
                vel: Vec3::new(vx, vy, vz),
                half_extents: Vec3::splat(0.085),
                color: [236, 48, 86, 255],
                gravity_scale: 0.0,
                life_left: life,
            });
        }
    }

    /// Spawns emerald green growth sparkles when Bone Meal accelerates a crop (`LEVEL_EVENT 1505`).
    pub fn spawn_bonemeal_sparkles(&mut self, block_pos: [i32; 3]) {
        let base = Vec3::new(
            block_pos[0] as f32 + 0.5,
            block_pos[1] as f32 + 0.4,
            block_pos[2] as f32 + 0.5,
        );
        for _ in 0..14 {
            let ox = (self.next_f32() - 0.5) * 0.95;
            let oy = self.next_f32() * 0.75;
            let oz = (self.next_f32() - 0.5) * 0.95;
            let vx = (self.next_f32() - 0.5) * 0.4;
            let vy = 0.75 + self.next_f32() * 0.6;
            let vz = (self.next_f32() - 0.5) * 0.4;
            let life = 0.55 + self.next_f32() * 0.35;
            self.push_capped(Particle {
                pos: base + Vec3::new(ox, oy, oz),
                vel: Vec3::new(vx, vy, vz),
                half_extents: Vec3::splat(0.055),
                color: [98, 244, 118, 255],
                gravity_scale: 0.0,
                life_left: life,
            });
        }
    }

    /// Spawns potion splash burst particles when a Splash/Lingering Potion shatters (`LEVEL_EVENT 2002`).
    pub fn spawn_potion_splash(&mut self, origin: Vec3, rgba: [u8; 4]) {
        for _ in 0..28 {
            let ang = self.next_f32() * std::f32::consts::TAU;
            let spd = 1.2 + self.next_f32() * 3.8;
            let vx = ang.cos() * spd;
            let vz = ang.sin() * spd;
            let vy = 1.8 + self.next_f32() * 4.2;
            let life = 0.45 + self.next_f32() * 0.45;
            self.push_capped(Particle {
                pos: origin,
                vel: Vec3::new(vx, vy, vz),
                half_extents: Vec3::splat(0.065),
                color: [rgba[0], rgba[1], rgba[2], 235],
                gravity_scale: 0.85,
                life_left: life,
            });
        }
    }

    /// Spawns swirling lingering potion cloud particles within `radius` around an `AreaEffectCloud`.
    pub fn spawn_potion_cloud(&mut self, origin: Vec3, radius: f32, rgba: [u8; 4]) {
        if !origin.is_finite() || radius.is_nan() {
            return;
        }
        let r = radius.clamp(0.3, 6.0);
        for _ in 0..6 {
            let ang = self.next_f32() * std::f32::consts::TAU;
            let dist = self.next_f32().sqrt() * r;
            let ox = ang.cos() * dist;
            let oz = ang.sin() * dist;
            let oy = self.next_f32() * 0.35;
            let vy = 0.25 + self.next_f32() * 0.45;
            let life = 0.45 + self.next_f32() * 0.35;
            self.push_capped(Particle {
                pos: origin + Vec3::new(ox, oy, oz),
                vel: Vec3::new(0.0, vy, 0.0),
                half_extents: Vec3::splat(0.075),
                color: [rgba[0], rgba[1], rgba[2], 215],
                gravity_scale: 0.0,
                life_left: life,
            });
        }
    }

    /// Advances active particles and spawns falling Overworld 3D rain streaks around `camera_pos`.
    pub fn step(&mut self, dt: f32, camera_pos: Vec3) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.min(0.1);
        let drag = 0.98_f32.powf(dt * 20.0);
        let mut i = 0;
        while i < self.particles.len() {
            if !self.particles[i].pos.is_finite()
                || !self.particles[i].vel.is_finite()
                || !self.particles[i].gravity_scale.is_finite()
                || !self.particles[i].life_left.is_finite()
            {
                self.particles.swap_remove(i);
                continue;
            }
            self.particles[i].life_left -= dt;
            if self.particles[i].life_left <= 0.0 {
                self.particles.swap_remove(i);
                continue;
            }
            let g = self.particles[i].gravity_scale;
            self.particles[i].vel.y -= 18.0 * g * dt;
            if g != 0.0 {
                self.particles[i].vel *= drag;
            }
            let vel = self.particles[i].vel;
            self.particles[i].pos += vel * dt;
            if !self.particles[i].pos.is_finite() || !self.particles[i].vel.is_finite() {
                self.particles.swap_remove(i);
                continue;
            }
            i += 1;
        }

        if !camera_pos.is_finite() {
            return;
        }

        if let Some(ambient) = self.biome_ambient {
            let (rate, color, vel_base, half, life_base) = match ambient {
                BiomeAmbient::Nether(NetherBiomeAmbient::BasaltDeltas) => (
                    32.0,
                    [168, 166, 174, 195],
                    Vec3::new(-0.35, -0.55, 0.25),
                    0.045,
                    1.4,
                ),
                BiomeAmbient::Nether(NetherBiomeAmbient::SoulSandValley) => (
                    18.0,
                    [132, 224, 232, 185],
                    Vec3::new(0.2, 0.15, -0.2),
                    0.042,
                    1.4,
                ),
                BiomeAmbient::Nether(NetherBiomeAmbient::CrimsonForest) => (
                    24.0,
                    [224, 72, 68, 210],
                    Vec3::new(0.15, -0.35, 0.15),
                    0.040,
                    1.4,
                ),
                BiomeAmbient::Nether(NetherBiomeAmbient::WarpedForest) => (
                    24.0,
                    [64, 218, 198, 210],
                    Vec3::new(-0.15, 0.22, 0.15),
                    0.040,
                    1.4,
                ),
                BiomeAmbient::Nether(NetherBiomeAmbient::Wastes) => (
                    12.0,
                    [242, 142, 52, 200],
                    Vec3::new(0.1, 0.28, -0.1),
                    0.036,
                    1.4,
                ),
                BiomeAmbient::CherryPetals => (
                    22.0,
                    [250, 178, 208, 235],
                    Vec3::new(0.42, -0.68, 0.18),
                    0.052,
                    2.2,
                ),
                BiomeAmbient::PaleLeaves => (
                    16.0,
                    [210, 216, 212, 200],
                    Vec3::new(-0.22, -0.45, 0.18),
                    0.048,
                    2.0,
                ),
                BiomeAmbient::AutumnLeaves => (
                    20.0,
                    [232, 134, 48, 225],
                    Vec3::new(0.32, -0.58, -0.14),
                    0.050,
                    2.0,
                ),
                BiomeAmbient::SnowFlakes => (
                    38.0,
                    [240, 246, 255, 220],
                    Vec3::new(-0.28, -1.6, 0.16),
                    0.040,
                    1.8,
                ),
                BiomeAmbient::SporeBlossom => (
                    18.0,
                    [114, 234, 138, 200],
                    Vec3::new(0.08, -0.25, -0.06),
                    0.040,
                    2.1,
                ),
                BiomeAmbient::SulfurMist => (
                    16.0,
                    [184, 212, 68, 175],
                    Vec3::new(0.12, 0.14, 0.08),
                    0.055,
                    1.8,
                ),
                BiomeAmbient::SculkMotes => (
                    14.0,
                    [36, 178, 198, 205],
                    Vec3::new(0.06, 0.18, -0.06),
                    0.038,
                    1.9,
                ),
                BiomeAmbient::SwampFireflies => (
                    10.0,
                    [228, 250, 96, 230],
                    Vec3::new(0.18, 0.08, -0.14),
                    0.042,
                    1.6,
                ),
                BiomeAmbient::DesertDust => (
                    16.0,
                    [222, 196, 136, 165],
                    Vec3::new(0.95, 0.08, 0.22),
                    0.040,
                    1.5,
                ),
                BiomeAmbient::EndMotes => (
                    12.0,
                    [198, 132, 242, 185],
                    Vec3::new(0.08, 0.12, -0.08),
                    0.036,
                    1.8,
                ),
            };
            self.ambient_accum = (self.ambient_accum + dt * rate).clamp(0.0, 24.0);
            let spawn_cnt = (self.ambient_accum as usize).min(12);
            self.ambient_accum -= spawn_cnt as f32;
            for _ in 0..spawn_cnt {
                let rx = (self.next_f32() - 0.5) * 20.0;
                let ry = (self.next_f32() - 0.35) * 10.0;
                let rz = (self.next_f32() - 0.5) * 20.0;
                let jx = (self.next_f32() - 0.5) * 0.25;
                let jy = (self.next_f32() - 0.5) * 0.15;
                let jz = (self.next_f32() - 0.5) * 0.25;
                let life = life_base + self.next_f32() * 1.2;
                self.push_capped(Particle {
                    pos: camera_pos + Vec3::new(rx, ry, rz),
                    vel: vel_base + Vec3::new(jx, jy, jz),
                    half_extents: Vec3::splat(half),
                    color,
                    gravity_scale: 0.0,
                    life_left: life,
                });
            }
        }
        if self.nether_biome.is_none()
            && !matches!(
                self.biome_ambient,
                Some(BiomeAmbient::Nether(_) | BiomeAmbient::EndMotes)
            )
            && self.raining
        {
            self.rain_accum = (self.rain_accum + dt * 180.0).clamp(0.0, 48.0);
            let spawn_cnt = (self.rain_accum as usize).min(24);
            self.rain_accum -= spawn_cnt as f32;
            for _ in 0..spawn_cnt {
                let rx = (self.next_f32() - 0.5) * 26.0;
                let rz = (self.next_f32() - 0.5) * 26.0;
                let ry = 7.0 + self.next_f32() * 8.0;
                self.push_capped(Particle {
                    pos: camera_pos + Vec3::new(rx, ry, rz),
                    vel: Vec3::new(-0.6, -24.0, 0.4),
                    half_extents: Vec3::new(0.018, 0.28, 0.018),
                    color: [112, 172, 250, 205],
                    gravity_scale: 0.0,
                    life_left: 0.75,
                });
            }
        }
    }
    /// Spawns bright orange/yellow blast flash, billowing smoke, and flying debris particles.
    pub fn spawn_explosion(&mut self, origin: Vec3, power: f32) {
        if !origin.is_finite() || !power.is_finite() || power <= 0.0 {
            return;
        }
        let power = power.clamp(0.25, 16.0);
        let count = ((power * 8.0) as usize).clamp(16, 48);
        for i in 0..count {
            let ox = (self.next_f32() - 0.5) * power * 0.6;
            let oy = (self.next_f32() - 0.5) * power * 0.5;
            let oz = (self.next_f32() - 0.5) * power * 0.6;
            let vx = ox * 3.8 + (self.next_f32() - 0.5) * 3.2;
            let vy = 1.0 + self.next_f32() * 4.5;
            let vz = oz * 3.8 + (self.next_f32() - 0.5) * 3.2;
            let (color, size, grav, life) = if i % 3 == 0 {
                (
                    [255, 178, 56, 255],
                    0.22,
                    -0.1,
                    0.28 + self.next_f32() * 0.18,
                )
            } else if i % 3 == 1 {
                (
                    [86, 84, 88, 225],
                    0.28,
                    -0.05,
                    0.65 + self.next_f32() * 0.55,
                )
            } else {
                (
                    [228, 226, 220, 240],
                    0.18,
                    0.65,
                    0.45 + self.next_f32() * 0.35,
                )
            };
            self.push_capped(Particle {
                pos: origin + Vec3::new(ox, oy, oz),
                vel: Vec3::new(vx, vy, vz),
                half_extents: Vec3::splat(size),
                color,
                gravity_scale: grav,
                life_left: life,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nether_biome_ambient_and_portal_sparkles_spawn_and_expire() {
        let mut pw = ParticleWorld::new();
        pw.set_nether_biome(Some(NetherBiomeAmbient::CrimsonForest));
        pw.spawn_portal_sparkles(Vec3::new(0.0, 46.0, 0.0), 10);
        pw.spawn_explosion(Vec3::new(0.0, 46.0, 0.0), 4.0);
        pw.step(0.1, Vec3::new(0.0, 46.0, 0.0));
        assert!(pw.particles().len() >= 32);
        pw.set_nether_biome(None);
        for _ in 0..35 {
            pw.step(0.1, Vec3::ZERO);
        }
        assert!(pw.particles().is_empty());
    }

    #[test]
    fn overworld_biome_ambient_particles_spawn_and_expire() {
        let mut pw = ParticleWorld::new();
        pw.set_biome_ambient(Some(BiomeAmbient::CherryPetals));
        pw.step(0.1, Vec3::ZERO);
        assert!(!pw.particles().is_empty());
        pw.set_biome_ambient(Some(BiomeAmbient::SulfurMist));
        pw.step(0.1, Vec3::ZERO);
        pw.set_biome_ambient(None);
        for _ in 0..45 {
            pw.step(0.1, Vec3::ZERO);
        }
        assert!(pw.particles().is_empty());
    }

    #[test]
    fn block_break_and_rain_particles_spawn_move_and_expire() {
        let mut pw = ParticleWorld::new();
        pw.spawn_block_break([4, -59, 4], [128, 128, 132, 255]);
        assert_eq!(pw.particles().len(), 18);

        pw.set_raining(true);
        pw.step(0.05, Vec3::new(0.0, -56.0, 0.0));
        assert!(pw.particles().len() > 18);

        pw.set_raining(false);
        for _ in 0..20 {
            pw.step(0.1, Vec3::ZERO);
        }
        assert!(pw.particles().is_empty());
    }

    #[test]
    fn all_128_mc_26_3_particles_spawn_cleanly() {
        assert_eq!(
            solara_data::covered_particle_type_count(),
            solara_data::generated_particles::TOTAL_PARTICLE_TYPES
        );
        let mut pw = ParticleWorld::new();
        for pid in 0..solara_data::generated_particles::TOTAL_PARTICLE_TYPES as u32 {
            assert!(
                pw.spawn_mc_particle(pid, Vec3::ZERO, 1),
                "particle {pid} failed to spawn"
            );
        }
        assert!(pw.spawn_mc_particle(0, Vec3::ZERO, 0));
        assert!(!pw.spawn_mc_particle(128, Vec3::ZERO, 1));
        assert!(!pw.spawn_mc_particle(0, Vec3::splat(f32::NAN), 4));
        assert!(!pw.spawn_mc_particle(0, Vec3::splat(f32::INFINITY), 4));
        assert!(!pw.particles().is_empty());
    }

    #[test]
    fn pool_cap_and_nan_inf_guards_prevent_oom_and_poisoning() {
        let mut pw = ParticleWorld::new();
        for _ in 0..100 {
            pw.spawn_explosion(Vec3::ZERO, 100.0);
        }
        assert_eq!(pw.particles().len(), MAX_ACTIVE_PARTICLES);
        assert!(
            pw.particles()
                .iter()
                .all(|p| p.pos.is_finite() && p.vel.is_finite())
        );

        let mut clean = ParticleWorld::new();
        clean.spawn_explosion(Vec3::ZERO, f32::NAN);
        clean.spawn_explosion(Vec3::ZERO, f32::INFINITY);
        clean.spawn_explosion(Vec3::ZERO, -2.0);
        clean.spawn_potion_cloud(Vec3::ZERO, f32::NAN, [255, 0, 255, 255]);
        clean.spawn_combat_sparks(Vec3::splat(f32::NAN));
        clean.spawn_love_hearts(Vec3::splat(f32::INFINITY));
        assert!(clean.particles().is_empty());

        // Valid particle survives NaN/negative dt without corruption, then decays with gravity & drag.
        clean.spawn_block_break([0, 0, 0], [180, 180, 180, 255]);
        let initial_vel = clean.particles()[0].vel;
        clean.step(f32::NAN, Vec3::ZERO);
        clean.step(-0.1, Vec3::ZERO);
        assert_eq!(clean.particles()[0].vel, initial_vel);
        clean.step(0.05, Vec3::splat(f32::NAN));
        assert!(clean.particles()[0].vel.y < initial_vel.y);
        assert!(clean.particles()[0].vel.x.abs() <= initial_vel.x.abs());
        assert!(clean.particles().iter().all(|p| p.pos.is_finite()));
    }

    #[test]
    fn rain_suppressed_in_nether_and_end_and_all_biomes_expire() {
        let mut pw = ParticleWorld::new();
        pw.set_raining(true);
        pw.set_biome_ambient(Some(BiomeAmbient::EndMotes));
        pw.step(0.1, Vec3::ZERO);
        assert!(pw.particles().iter().all(|p| p.vel.y > -5.0));

        let biomes = [
            BiomeAmbient::SnowFlakes,
            BiomeAmbient::CherryPetals,
            BiomeAmbient::PaleLeaves,
            BiomeAmbient::AutumnLeaves,
            BiomeAmbient::SporeBlossom,
            BiomeAmbient::SulfurMist,
            BiomeAmbient::SculkMotes,
            BiomeAmbient::SwampFireflies,
            BiomeAmbient::DesertDust,
            BiomeAmbient::EndMotes,
            BiomeAmbient::Nether(NetherBiomeAmbient::Wastes),
            BiomeAmbient::Nether(NetherBiomeAmbient::SoulSandValley),
            BiomeAmbient::Nether(NetherBiomeAmbient::CrimsonForest),
            BiomeAmbient::Nether(NetherBiomeAmbient::WarpedForest),
            BiomeAmbient::Nether(NetherBiomeAmbient::BasaltDeltas),
        ];
        pw.set_raining(false);
        for biome in biomes {
            pw.set_biome_ambient(Some(biome));
            pw.step(0.1, Vec3::ZERO);
            assert!(!pw.particles().is_empty());
        }
        pw.set_biome_ambient(None);
        for _ in 0..50 {
            pw.step(0.1, Vec3::ZERO);
        }
        assert!(pw.particles().is_empty());
    }
}
