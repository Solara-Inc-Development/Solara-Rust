//! Client-side world block map, Minecraft player AABB collision physics, and 3D DDA block raycasting.

use crate::{ChunkPos, ChunkSection, generated_blocks};
use client_protocol::config_play::DimensionLayout;
use std::collections::HashMap;

pub const PLAYER_HALF_WIDTH: f64 = 0.3;
pub const PLAYER_HEIGHT: f64 = 1.8;
pub const PLAYER_CROUCH_HEIGHT: f64 = 1.5;
pub const PLAYER_EYE_STAND: f64 = 1.62;
pub const PLAYER_EYE_CROUCH: f64 = 1.27;
pub const SNEAK_SPEED_MULT: f64 = 0.30;
pub const GRAVITY_MPS2: f64 = -32.0;
pub const JUMP_VELOCITY_MPS: f64 = 8.4;
pub const TERMINAL_VELOCITY_MPS: f64 = -78.4;

/// Multi-chunk client world store providing fast block queries and live block updates.
#[derive(Debug, Clone)]
pub struct ClientWorldMap {
    layout: DimensionLayout,
    chunks: HashMap<ChunkPos, Vec<ChunkSection>>,
}

impl Default for ClientWorldMap {
    fn default() -> Self {
        Self::new()
    }
}

impl ClientWorldMap {
    pub fn new() -> Self {
        Self::with_layout(DimensionLayout::OVERWORLD)
    }

    pub fn with_layout(layout: DimensionLayout) -> Self {
        Self {
            layout,
            chunks: HashMap::new(),
        }
    }

    pub const fn layout(&self) -> DimensionLayout {
        self.layout
    }

    fn relative_y(&self, y: i32) -> Option<usize> {
        let relative = usize::try_from(y.checked_sub(self.layout.min_y())?).ok()?;
        (relative < self.layout.section_count() * 16).then_some(relative)
    }

    pub fn insert_chunk(&mut self, pos: ChunkPos, sections: Vec<ChunkSection>) {
        self.chunks.insert(pos, sections);
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn chunks_iter(&self) -> impl Iterator<Item = (&ChunkPos, &Vec<ChunkSection>)> {
        self.chunks.iter()
    }

    pub fn get_block(&self, x: i32, y: i32, z: i32) -> u32 {
        let Some(rel_y) = self.relative_y(y) else {
            return generated_blocks::default_state::AIR;
        };
        let cpos = ChunkPos {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        };
        let Some(sections) = self.chunks.get(&cpos) else {
            return generated_blocks::default_state::AIR;
        };
        let sec_idx = rel_y / 16;
        let in_y = rel_y % 16;
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;
        sections
            .get(sec_idx)
            .map(|s| s.get(lx, in_y, lz))
            .unwrap_or(generated_blocks::default_state::AIR)
    }

    /// Samples the `4x4x4` biome ID at world block coordinates `(x, y, z)`.
    pub fn biome_at(&self, x: i32, y: i32, z: i32) -> u32 {
        let Some(rel_y) = self.relative_y(y) else {
            return solara_data::biomes::id::PLAINS;
        };
        let cpos = ChunkPos {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        };
        let Some(sections) = self.chunks.get(&cpos) else {
            return solara_data::biomes::id::PLAINS;
        };
        let sec_idx = rel_y / 16;
        let in_y = rel_y % 16;
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;
        sections
            .get(sec_idx)
            .map(|s| s.biome_id(lx, in_y, lz))
            .unwrap_or(solara_data::biomes::id::PLAINS)
    }

    pub fn set_block(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
    ) -> Option<(ChunkPos, usize)> {
        let rel_y = self.relative_y(y)?;
        let cpos = ChunkPos {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        };
        let sections = self.chunks.get_mut(&cpos)?;
        let sec_idx = rel_y / 16;
        let in_y = rel_y % 16;
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;
        sections.get_mut(sec_idx)?.set(lx, in_y, lz, state_id);
        Some((cpos, sec_idx))
    }

    #[inline]
    pub fn is_solid_block(&self, x: i32, y: i32, z: i32) -> bool {
        let st = self.get_block(x, y, z);
        if generated_blocks::is_air_state(st) {
            return false;
        }
        let Some(b) = generated_blocks::block_by_state_id(st) else {
            return true;
        };
        let bare = b.name.strip_prefix("minecraft:").unwrap_or(b.name);
        if matches!(
            bare,
            "water"
                | "lava"
                | "fire"
                | "soul_fire"
                | "nether_portal"
                | "ladder"
                | "torch"
                | "wall_torch"
                | "soul_torch"
                | "soul_wall_torch"
                | "redstone_torch"
                | "redstone_wall_torch"
                | "short_grass"
                | "tall_grass"
                | "fern"
                | "large_fern"
                | "dead_bush"
                | "dandelion"
                | "poppy"
                | "vine"
                | "wheat"
                | "carrots"
                | "potatoes"
                | "beetroots"
                | "rail"
                | "powered_rail"
                | "detector_rail"
                | "activator_rail"
                | "redstone_wire"
                | "lever"
                | "repeater"
                | "comparator"
                | "sugar_cane"
                | "bamboo_sapling"
                | "kelp"
                | "kelp_plant"
                | "seagrass"
                | "tall_seagrass"
                | "nether_wart"
                | "cobweb"
                | "sweet_berry_bush"
                | "cave_vines"
                | "cave_vines_plant"
                | "weeping_vines"
                | "weeping_vines_plant"
                | "twisting_vines"
                | "twisting_vines_plant"
                | "crimson_roots"
                | "warped_roots"
                | "nether_sprouts"
                | "glow_lichen"
                | "sculk_vein"
                | "pink_petals"
                | "wildflowers"
                | "leaf_litter"
                | "allium"
                | "azure_bluet"
                | "blue_orchid"
                | "cornflower"
                | "lily_of_the_valley"
                | "oxeye_daisy"
                | "wither_rose"
                | "torchflower"
                | "pitcher_plant"
                | "sunflower"
                | "lilac"
                | "rose_bush"
                | "peony"
                | "brown_mushroom"
                | "red_mushroom"
                | "crimson_fungus"
                | "warped_fungus"
                | "spore_blossom"
                | "structure_void"
                | "light"
                | "end_portal"
                | "end_gateway"
                | "tripwire"
                | "tripwire_hook"
                | "moss_carpet"
        ) || bare.ends_with("_button")
            || bare.ends_with("_pressure_plate")
            || bare.ends_with("_sapling")
            || bare.ends_with("_tulip")
            || bare.ends_with("_carpet")
            || bare.ends_with("_sign")
            || bare.ends_with("_banner")
            || bare.ends_with("_coral")
            || bare.ends_with("_coral_fan")
            || bare.ends_with("_wall_fan")
            || (bare == "snow" && generated_blocks::state_property(st, "layers") == Some("1"))
        {
            return false;
        }
        if ((bare.ends_with("_door") && !bare.ends_with("_trapdoor"))
            || bare.ends_with("_trapdoor")
            || bare.ends_with("_fence_gate"))
            && generated_blocks::state_property(st, "open") == Some("true")
        {
            return false;
        }
        true
    }

    #[inline]
    pub fn is_raycast_target(&self, x: i32, y: i32, z: i32) -> bool {
        let st = self.get_block(x, y, z);
        if generated_blocks::is_air_state(st) {
            return false;
        }
        !matches!(
            generated_blocks::block_by_state_id(st).map(|b| b.name),
            Some("minecraft:water" | "minecraft:lava")
        )
    }

    #[inline]
    pub fn is_fluid_source_target(&self, x: i32, y: i32, z: i32) -> bool {
        let st = self.get_block(x, y, z);
        if matches!(
            generated_blocks::block_by_state_id(st).map(|b| b.name),
            Some("minecraft:water" | "minecraft:lava")
        ) {
            return generated_blocks::state_property(st, "level") == Some("0");
        }
        generated_blocks::state_property(st, "waterlogged") == Some("true")
    }

    #[inline]
    pub fn is_water_block(&self, x: i32, y: i32, z: i32) -> bool {
        let st = self.get_block(x, y, z);
        generated_blocks::block_by_state_id(st).is_some_and(|b| b.name == "minecraft:water")
            || generated_blocks::state_property(st, "waterlogged") == Some("true")
    }

    #[inline]
    pub fn is_lava_block(&self, x: i32, y: i32, z: i32) -> bool {
        let st = self.get_block(x, y, z);
        generated_blocks::block_by_state_id(st).is_some_and(|b| b.name == "minecraft:lava")
    }

    #[inline]
    pub fn is_nether_portal_block(&self, x: i32, y: i32, z: i32) -> bool {
        let st = self.get_block(x, y, z);
        generated_blocks::block_by_state_id(st).is_some_and(|b| b.name == "minecraft:nether_portal")
    }

    #[inline]
    pub fn water_flow_push(&self, x: i32, y: i32, z: i32) -> [f64; 2] {
        let st = self.get_block(x, y, z);
        if !generated_blocks::block_by_state_id(st).is_some_and(|b| b.name == "minecraft:water") {
            return [0.0, 0.0];
        }
        let lvl = generated_blocks::state_property(st, "level")
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0);
        if lvl == 0 || lvl >= 8 {
            return [0.0, 0.0];
        }
        let mut px = 0.0f64;
        let mut pz = 0.0f64;
        for (dx, dz) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
            let nst = self.get_block(x + dx, y, z + dz);
            if generated_blocks::block_by_state_id(nst).is_some_and(|b| b.name == "minecraft:water")
            {
                let nl = generated_blocks::state_property(nst, "level")
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(0);
                let diff = f64::from(nl - lvl);
                px += f64::from(dx) * diff;
                pz += f64::from(dz) * diff;
            }
        }
        let mag = (px * px + pz * pz).sqrt();
        if mag > 0.01 {
            [px / mag * 1.4, pz / mag * 1.4]
        } else {
            [0.0, 0.0]
        }
    }

    #[inline]
    pub fn is_ladder_block(&self, x: i32, y: i32, z: i32) -> bool {
        generated_blocks::block_by_state_id(self.get_block(x, y, z))
            .is_some_and(|b| b.name == "minecraft:ladder")
    }
}

#[derive(Debug, Clone, Copy)]
struct Aabb {
    min_x: f64,
    min_y: f64,
    min_z: f64,
    max_x: f64,
    max_y: f64,
    max_z: f64,
}

impl Aabb {
    fn from_feet_height(pos: [f64; 3], height: f64) -> Self {
        Self {
            min_x: pos[0] - PLAYER_HALF_WIDTH,
            min_y: pos[1],
            min_z: pos[2] - PLAYER_HALF_WIDTH,
            max_x: pos[0] + PLAYER_HALF_WIDTH,
            max_y: pos[1] + height,
            max_z: pos[2] + PLAYER_HALF_WIDTH,
        }
    }

    fn intersects_solid(&self, world: &ClientWorldMap) -> bool {
        const EPS: f64 = 1e-7;
        let x0 = (self.min_x + EPS).floor() as i32;
        let x1 = (self.max_x - EPS).floor() as i32;
        let y0 = (self.min_y + EPS).floor() as i32;
        let y1 = (self.max_y - EPS).floor() as i32;
        let z0 = (self.min_z + EPS).floor() as i32;
        let z1 = (self.max_z - EPS).floor() as i32;

        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if world.is_solid_block(x, y, z) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn intersects_water(&self, world: &ClientWorldMap) -> bool {
        const EPS: f64 = 1e-7;
        let x0 = (self.min_x + EPS).floor() as i32;
        let x1 = (self.max_x - EPS).floor() as i32;
        let y0 = (self.min_y + EPS).floor() as i32;
        let y1 = (self.max_y - EPS).floor() as i32;
        let z0 = (self.min_z + EPS).floor() as i32;
        let z1 = (self.max_z - EPS).floor() as i32;

        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if world.is_water_block(x, y, z) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn intersects_lava(&self, world: &ClientWorldMap) -> bool {
        const EPS: f64 = 1e-7;
        let x0 = (self.min_x + EPS).floor() as i32;
        let x1 = (self.max_x - EPS).floor() as i32;
        let y0 = (self.min_y + EPS).floor() as i32;
        let y1 = (self.max_y - EPS).floor() as i32;
        let z0 = (self.min_z + EPS).floor() as i32;
        let z1 = (self.max_z - EPS).floor() as i32;

        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if world.is_lava_block(x, y, z) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn intersects_ladder(&self, world: &ClientWorldMap) -> bool {
        const EPS: f64 = 1e-7;
        let x0 = (self.min_x + EPS).floor() as i32;
        let x1 = (self.max_x - EPS).floor() as i32;
        let y0 = (self.min_y + EPS).floor() as i32;
        let y1 = (self.max_y - EPS).floor() as i32;
        let z0 = (self.min_z + EPS).floor() as i32;
        let z1 = (self.max_z - EPS).floor() as i32;

        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if world.is_ladder_block(x, y, z) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// Kinematic & collision state for the local player (`0.6 x 1.8` standing / `0.6 x 1.5` crouch hitbox).
#[derive(Debug, Clone, Copy)]
pub struct PlayerBody {
    pub feet_pos: [f64; 3],
    pub velocity: [f64; 3],
    pub on_ground: bool,
    pub in_water: bool,
    pub in_lava: bool,
    pub head_in_water: bool,
    pub head_in_lava: bool,
    pub on_ladder: bool,
    pub sneaking: bool,
    pub eye_height: f64,
}

impl PlayerBody {
    pub fn new(feet_pos: [f64; 3]) -> Self {
        Self {
            feet_pos,
            velocity: [0.0, 0.0, 0.0],
            on_ground: false,
            in_water: false,
            in_lava: false,
            head_in_water: false,
            head_in_lava: false,
            on_ladder: false,
            sneaking: false,
            eye_height: PLAYER_EYE_STAND,
        }
    }

    pub fn eye_pos(&self) -> [f64; 3] {
        [
            self.feet_pos[0],
            self.feet_pos[1] + self.eye_height,
            self.feet_pos[2],
        ]
    }

    /// Advances gravity/buoyancy/ladder-climb, jump/swimming, and axis-by-axis (`Y`, `X`, `Z`) voxel AABB collision.
    pub fn step(&mut self, world: &ClientWorldMap, wish_vel_xz: [f64; 2], jump: bool, dt: f64) {
        self.step_with_sneak(world, wish_vel_xz, jump, false, dt);
    }

    /// Advances physics including `ShiftLeft` Survival sneaking:
    /// - `1.5 m` crouch hitbox (remains crouched if ceiling blocks standing `1.8 m`)
    /// - smooth `1.62 -> 1.27 m` eye height transition
    /// - `0.30x` horizontal speed multiplier
    /// - Vanilla `on_ground` ledge-guard preventing walking off block edges while sneaking
    pub fn step_with_sneak(
        &mut self,
        world: &ClientWorldMap,
        wish_vel_xz: [f64; 2],
        jump: bool,
        want_sneak: bool,
        dt: f64,
    ) {
        self.step_with_effects(world, wish_vel_xz, jump, want_sneak, 1.0, 0.0, false, dt);
    }

    /// Advances physics with crouching and active potion modifiers (`Speed`/`Slowness`,
    /// `Jump Boost` vertical velocity bonus, and `Slow Falling` reduced downward acceleration).
    #[allow(clippy::too_many_arguments)]
    pub fn step_with_effects(
        &mut self,
        world: &ClientWorldMap,
        wish_vel_xz: [f64; 2],
        jump: bool,
        want_sneak: bool,
        speed_mult: f64,
        jump_bonus_mps: f64,
        slow_falling: bool,
        dt: f64,
    ) {
        let can_stand =
            !Aabb::from_feet_height(self.feet_pos, PLAYER_HEIGHT).intersects_solid(world);
        self.sneaking = want_sneak || (self.sneaking && !can_stand);
        let active_height = if self.sneaking {
            PLAYER_CROUCH_HEIGHT
        } else {
            PLAYER_HEIGHT
        };
        let target_eye = if self.sneaking {
            PLAYER_EYE_CROUCH
        } else {
            PLAYER_EYE_STAND
        };
        let blend = (dt * 14.0).clamp(0.0, 1.0);
        self.eye_height += (target_eye - self.eye_height) * blend;

        let cur_box = Aabb::from_feet_height(self.feet_pos, active_height);
        self.in_water = cur_box.intersects_water(world);
        self.in_lava = cur_box.intersects_lava(world);
        let eye = self.eye_pos();
        let (ex, ey, ez) = (
            eye[0].floor() as i32,
            eye[1].floor() as i32,
            eye[2].floor() as i32,
        );
        self.head_in_water = world.is_water_block(ex, ey, ez);
        self.head_in_lava = world.is_lava_block(ex, ey, ez);
        self.on_ladder = cur_box.intersects_ladder(world);

        let sneak_mult = if self.sneaking && !self.in_water && !self.in_lava && !self.on_ladder {
            SNEAK_SPEED_MULT
        } else {
            1.0
        };
        let eff_wish_x = wish_vel_xz[0] * sneak_mult * speed_mult.max(0.0);
        let eff_wish_z = wish_vel_xz[1] * sneak_mult * speed_mult.max(0.0);

        if self.on_ladder {
            self.velocity[0] = eff_wish_x.clamp(-2.8, 2.8);
            self.velocity[2] = eff_wish_z.clamp(-2.8, 2.8);
            if self.sneaking && !jump {
                self.velocity[1] = 0.0;
            } else if jump || eff_wish_x.abs() > 0.1 || eff_wish_z.abs() > 0.1 {
                self.velocity[1] = 3.6;
            } else {
                self.velocity[1] = -2.0;
            }
        } else if self.in_lava {
            self.velocity[0] = eff_wish_x * 0.45;
            self.velocity[2] = eff_wish_z * 0.45;
            if jump {
                self.velocity[1] = 2.2;
                self.on_ground = false;
            } else {
                self.velocity[1] = (self.velocity[1] * 0.55 - 2.4 * dt).max(-1.4);
            }
        } else if self.in_water {
            let flow = world.water_flow_push(
                self.feet_pos[0].floor() as i32,
                self.feet_pos[1].floor() as i32,
                self.feet_pos[2].floor() as i32,
            );
            self.velocity[0] = eff_wish_x * 0.72 + flow[0];
            self.velocity[2] = eff_wish_z * 0.72 + flow[1];
            if jump {
                self.velocity[1] = 4.2;
                self.on_ground = false;
            } else if self.sneaking {
                self.velocity[1] = -3.2;
            } else {
                self.velocity[1] = (self.velocity[1] * 0.80 - 4.5 * dt).max(-2.4);
            }
        } else {
            self.velocity[0] = eff_wish_x;
            self.velocity[2] = eff_wish_z;
            if jump && self.on_ground {
                self.velocity[1] = (JUMP_VELOCITY_MPS + jump_bonus_mps).max(1.0);
                self.on_ground = false;
            }
            let (grav, term) = if slow_falling && self.velocity[1] <= 0.0 {
                (GRAVITY_MPS2 * 0.14, -2.5)
            } else {
                (GRAVITY_MPS2, TERMINAL_VELOCITY_MPS)
            };
            self.velocity[1] = (self.velocity[1] + grav * dt).max(term);
        }

        let dy = self.velocity[1] * dt;
        let mut dx = self.velocity[0] * dt;
        let mut dz = self.velocity[2] * dt;

        // Resolve Y axis first (accurate ground & ceiling detection)
        self.on_ground = false;
        let next_y = self.feet_pos[1] + dy;
        let cand_y =
            Aabb::from_feet_height([self.feet_pos[0], next_y, self.feet_pos[2]], active_height);
        if !cand_y.intersects_solid(world) {
            self.feet_pos[1] = next_y;
        } else {
            if dy < 0.0 {
                // Snap cleanly onto the top surface of the supporting block beneath `next_y`
                // without jumping upward when crossing a block plane during a fast fall.
                let support_y = (next_y.ceil()).min((self.feet_pos[1] + 1e-4).floor());
                self.feet_pos[1] = support_y;
                let mut guard = 0u8;
                while guard < 2
                    && Aabb::from_feet_height(self.feet_pos, active_height).intersects_solid(world)
                {
                    self.feet_pos[1] += 1.0;
                    guard += 1;
                }
                self.on_ground = true;
            }
            self.velocity[1] = 0.0;
        }

        // Vanilla Sneak Ledge-Guard: while crouching on ground, clamp dx/dz so footprint never leaves solid ground!
        if self.sneaking && self.on_ground {
            let probe_y = self.feet_pos[1] - 0.06;
            let has_support = |px: f64, pz: f64| -> bool {
                Aabb::from_feet_height([px, probe_y, pz], 0.05).intersects_solid(world)
            };
            while dx.abs() > 1e-4 && !has_support(self.feet_pos[0] + dx, self.feet_pos[2]) {
                if dx.abs() < 0.02 {
                    dx = 0.0;
                } else {
                    dx -= dx.signum() * 0.02;
                }
            }
            while dz.abs() > 1e-4 && !has_support(self.feet_pos[0], self.feet_pos[2] + dz) {
                if dz.abs() < 0.02 {
                    dz = 0.0;
                } else {
                    dz -= dz.signum() * 0.02;
                }
            }
            while (dx.abs() > 1e-4 || dz.abs() > 1e-4)
                && !has_support(self.feet_pos[0] + dx, self.feet_pos[2] + dz)
            {
                if dx.abs() < 0.02 {
                    dx = 0.0;
                } else {
                    dx -= dx.signum() * 0.02;
                }
                if dz.abs() < 0.02 {
                    dz = 0.0;
                } else {
                    dz -= dz.signum() * 0.02;
                }
            }
        }

        // Resolve X axis
        let next_x = self.feet_pos[0] + dx;
        let cand_x =
            Aabb::from_feet_height([next_x, self.feet_pos[1], self.feet_pos[2]], active_height);
        if !cand_x.intersects_solid(world) {
            self.feet_pos[0] = next_x;
        } else {
            self.velocity[0] = 0.0;
        }

        // Resolve Z axis
        let next_z = self.feet_pos[2] + dz;
        let cand_z =
            Aabb::from_feet_height([self.feet_pos[0], self.feet_pos[1], next_z], active_height);
        if !cand_z.intersects_solid(world) {
            self.feet_pos[2] = next_z;
        } else {
            self.velocity[2] = 0.0;
        }
    }
}

/// Result of a 3D Amanatides-Woo voxel DDA raycast.
///
/// `face_direction` uses Minecraft's protocol `Direction` IDs:
/// `0 = Down (-Y), 1 = Up (+Y), 2 = North (-Z), 3 = South (+Z), 4 = West (-X), 5 = East (+X)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoxelRayHit {
    pub block_pos: (i32, i32, i32),
    pub adjacent_pos: (i32, i32, i32),
    pub face_direction: i32,
    pub hit_cursor: [f32; 3],
}

/// Performs an exact 3D Amanatides-Woo voxel traversal up to `max_dist` blocks (excluding fluids).
pub fn raycast_blocks(
    world: &ClientWorldMap,
    origin: [f64; 3],
    dir: [f64; 3],
    max_dist: f64,
) -> Option<VoxelRayHit> {
    raycast_blocks_with_fluids(world, origin, dir, max_dist, false)
}

/// Performs an exact 3D Amanatides-Woo voxel traversal, optionally hitting fluid source blocks (for buckets).
pub fn raycast_blocks_with_fluids(
    world: &ClientWorldMap,
    origin: [f64; 3],
    dir: [f64; 3],
    max_dist: f64,
    hit_fluid_sources: bool,
) -> Option<VoxelRayHit> {
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if len < 1e-9 {
        return None;
    }
    let dx = dir[0] / len;
    let dy = dir[1] / len;
    let dz = dir[2] / len;

    let mut x = origin[0].floor() as i32;
    let mut y = origin[1].floor() as i32;
    let mut z = origin[2].floor() as i32;

    let step_x = if dx >= 0.0 { 1 } else { -1 };
    let step_y = if dy >= 0.0 { 1 } else { -1 };
    let step_z = if dz >= 0.0 { 1 } else { -1 };

    let t_delta_x = if dx.abs() < 1e-12 {
        f64::INFINITY
    } else {
        (1.0 / dx).abs()
    };
    let t_delta_y = if dy.abs() < 1e-12 {
        f64::INFINITY
    } else {
        (1.0 / dy).abs()
    };
    let t_delta_z = if dz.abs() < 1e-12 {
        f64::INFINITY
    } else {
        (1.0 / dz).abs()
    };

    let mut t_max_x = if dx.abs() < 1e-12 {
        f64::INFINITY
    } else if dx > 0.0 {
        ((x + 1) as f64 - origin[0]) * t_delta_x
    } else {
        (origin[0] - x as f64) * t_delta_x
    };
    let mut t_max_y = if dy.abs() < 1e-12 {
        f64::INFINITY
    } else if dy > 0.0 {
        ((y + 1) as f64 - origin[1]) * t_delta_y
    } else {
        (origin[1] - y as f64) * t_delta_y
    };
    let mut t_max_z = if dz.abs() < 1e-12 {
        f64::INFINITY
    } else if dz > 0.0 {
        ((z + 1) as f64 - origin[2]) * t_delta_z
    } else {
        (origin[2] - z as f64) * t_delta_z
    };

    let mut last_face = 1i32; // Up
    let mut prev = (x, y + 1, z);
    let mut t = 0.0;

    while t <= max_dist {
        let hit = world.is_raycast_target(x, y, z)
            || (hit_fluid_sources && world.is_fluid_source_target(x, y, z));
        if hit {
            let hx = ((origin[0] + dx * t) - x as f64).clamp(0.0, 1.0) as f32;
            let hy = ((origin[1] + dy * t) - y as f64).clamp(0.0, 1.0) as f32;
            let hz = ((origin[2] + dz * t) - z as f64).clamp(0.0, 1.0) as f32;
            return Some(VoxelRayHit {
                block_pos: (x, y, z),
                adjacent_pos: prev,
                face_direction: last_face,
                hit_cursor: [hx, hy, hz],
            });
        }
        prev = (x, y, z);

        if t_max_x < t_max_y {
            if t_max_x < t_max_z {
                x += step_x;
                t = t_max_x;
                t_max_x += t_delta_x;
                last_face = if step_x > 0 { 4 } else { 5 }; // entered via West (-X) or East (+X)
            } else {
                z += step_z;
                t = t_max_z;
                t_max_z += t_delta_z;
                last_face = if step_z > 0 { 2 } else { 3 }; // North (-Z) or South (+Z)
            }
        } else if t_max_y < t_max_z {
            y += step_y;
            t = t_max_y;
            t_max_y += t_delta_y;
            last_face = if step_y > 0 { 0 } else { 1 }; // Down (-Y) or Up (+Y)
        } else {
            z += step_z;
            t = t_max_z;
            t_max_z += t_delta_z;
            last_face = if step_z > 0 { 2 } else { 3 };
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OVERWORLD_SECTIONS;

    #[test]
    fn world_block_lookup_uses_the_dimension_vertical_origin() {
        let layout = DimensionLayout::new(32, 32, true).unwrap();
        let mut world = ClientWorldMap::with_layout(layout);
        let pos = ChunkPos { x: 0, z: 0 };
        world.insert_chunk(pos, vec![ChunkSection::new_air(); layout.section_count()]);
        let stone = generated_blocks::default_state::STONE;
        assert_eq!(world.set_block(0, 32, 0, stone), Some((pos, 0)));
        assert_eq!(world.set_block(0, 63, 0, stone), Some((pos, 1)));
        assert!(world.is_solid_block(0, 32, 0));
        assert!(world.is_solid_block(0, 63, 0));
        for y in [i32::MIN, 31, 64, i32::MAX] {
            assert!(world.set_block(0, y, 0, stone).is_none());
            assert!(!world.is_solid_block(0, y, 0));
        }
    }

    fn flat_test_world() -> ClientWorldMap {
        let mut world = ClientWorldMap::new();
        let mut sections: Vec<ChunkSection> = (0..OVERWORLD_SECTIONS)
            .map(|_| ChunkSection::new_air())
            .collect();
        let stone = generated_blocks::default_state::STONE;
        // Solid floor at world y = -60 (section 0, local y = 4)
        for z in 0..16 {
            for x in 0..16 {
                sections[0].set(x, 4, z, stone);
            }
        }
        // Wall block at (5, -59, 5)
        sections[0].set(5, 5, 5, stone);
        world.insert_chunk(ChunkPos { x: 0, z: 0 }, sections);
        world
    }

    #[test]
    fn player_gravity_lands_cleanly_on_floor_and_stops_at_wall() {
        let world = flat_test_world();
        let mut body = PlayerBody::new([2.5, -56.0, 5.5]);

        for _ in 0..40 {
            body.step(&world, [0.0, 0.0], false, 0.05);
        }
        assert!(body.on_ground);
        assert!((body.feet_pos[1] - -59.0).abs() < 1e-5);

        // Walk +X toward wall at x=5..6 -> player half-width 0.3 must stop before x = 4.7
        for _ in 0..40 {
            body.step(&world, [4.0, 0.0], false, 0.05);
        }
        assert!(body.feet_pos[0] <= 4.7001);
    }

    #[test]
    fn dda_raycast_hits_floor_top_face() {
        let world = flat_test_world();
        let hit = raycast_blocks(&world, [2.5, -57.38, 2.5], [0.0, -1.0, 0.0], 5.0)
            .expect("should hit floor");
        assert_eq!(hit.block_pos, (2, -60, 2));
        assert_eq!(hit.adjacent_pos, (2, -59, 2));
        assert_eq!(hit.face_direction, 1); // Up (+Y)
    }

    #[test]
    fn player_swims_upward_in_water_when_holding_jump() {
        let mut world = flat_test_world();
        world.set_block(2, -59, 2, generated_blocks::default_state::WATER);
        world.set_block(2, -58, 2, generated_blocks::default_state::WATER);
        let mut body = PlayerBody::new([2.5, -59.0, 2.5]);
        body.step(&world, [0.0, 0.0], true, 0.05);
        assert!(body.in_water);
        assert!(body.feet_pos[1] > -59.0);
    }

    #[test]
    fn player_climbs_ladder_and_walks_through_open_oak_door() {
        let mut world = flat_test_world();
        let ladder = generated_blocks::BLOCK_RANGES
            .iter()
            .find(|r| r.name == "minecraft:ladder")
            .unwrap()
            .default_state_id;
        world.set_block(2, -59, 2, ladder);
        let mut body = PlayerBody::new([2.5, -59.0, 2.5]);
        body.step(&world, [0.0, 0.0], true, 0.05);
        assert!(body.on_ladder);
        assert!(body.feet_pos[1] > -59.0);

        // Closed oak_door (7254) is solid; open oak_door (7252) is passable
        world.set_block(3, -59, 2, 7254);
        assert!(world.is_solid_block(3, -59, 2));
        world.set_block(3, -59, 2, 7252);
        assert!(!world.is_solid_block(3, -59, 2));
    }

    #[test]
    fn sneaking_lowers_eye_height_and_ledge_guard_clamps_platform_edge() {
        let mut world = ClientWorldMap::new();
        let mut sections: Vec<ChunkSection> = (0..OVERWORLD_SECTIONS)
            .map(|_| ChunkSection::new_air())
            .collect();
        // Single 1x1 stone pillar top at world (4, -60, 4) -> top surface at y = -59.0
        sections[0].set(4, 4, 4, generated_blocks::default_state::STONE);
        world.insert_chunk(ChunkPos { x: 0, z: 0 }, sections);

        let mut body = PlayerBody::new([4.5, -59.0, 4.5]);
        for _ in 0..40 {
            body.step_with_sneak(&world, [4.317, 0.0], false, true, 0.05);
        }
        assert!(body.sneaking);
        assert!(body.on_ground);
        // Ledge-guard must keep feet_pos[0] within 4.0..=5.3 (never falling off the single block at x=4..5!)
        assert!(body.feet_pos[1] >= -59.001);
        assert!(body.feet_pos[0] <= 5.31);
        assert!((body.eye_height - PLAYER_EYE_CROUCH).abs() < 0.02);

        // Releasing Shift allows walking right off the edge and falling below y = -59.0
        for _ in 0..25 {
            body.step_with_sneak(&world, [4.317, 0.0], false, false, 0.05);
        }
        assert!(body.feet_pos[1] < -59.2);
    }

    #[test]
    fn fluid_source_raycast_and_submersion_detection_work() {
        let mut world = flat_test_world();
        let water_src = generated_blocks::default_state::WATER;
        let water_flow = generated_blocks::with_state_property(water_src, "level", "3").unwrap();
        world.set_block(2, -59, 2, water_src);
        world.set_block(2, -58, 2, water_src);
        world.set_block(3, -59, 2, water_flow);

        // Normal raycast passes through water and hits stone floor below
        let normal_hit = raycast_blocks(&world, [2.5, -56.5, 2.5], [0.0, -1.0, 0.0], 5.0).unwrap();
        assert_eq!(normal_hit.block_pos, (2, -60, 2));

        // Bucket fluid-source raycast stops at the top water source block
        let bucket_hit =
            raycast_blocks_with_fluids(&world, [2.5, -56.5, 2.5], [0.0, -1.0, 0.0], 5.0, true)
                .unwrap();
        assert_eq!(bucket_hit.block_pos, (2, -58, 2));

        // Flowing water level=3 is skipped by source-only raycast
        let flow_hit =
            raycast_blocks_with_fluids(&world, [3.5, -56.5, 2.5], [0.0, -1.0, 0.0], 5.0, true)
                .unwrap();
        assert_eq!(flow_hit.block_pos, (3, -60, 2));

        let mut body = PlayerBody::new([2.5, -59.4, 2.5]);
        body.step(&world, [0.0, 0.0], false, 0.05);
        assert!(body.in_water);
        assert!(body.head_in_water);
    }
}
