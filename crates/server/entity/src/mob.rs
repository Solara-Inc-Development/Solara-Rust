use solara_data::generated_entities::id as entity_id;
use solara_data::generated_items::id as item_id;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobKind {
    Pig,
    Cow,
    Sheep,
    Chicken,
    Zombie,
    Skeleton,
    Spider,
    Creeper,
    Horse,
    Donkey,
    Mule,
    Blaze,
    Ghast,
    Piglin,
    Hoglin,
    WitherSkeleton,
    Wither,
    Enderman,
    Endermite,
    EnderDragon,
    Shulker,
    Villager,
    WanderingTrader,
    IronGolem,
    Pillager,
    Vindicator,
    Evoker,
    Ravager,
    Witch,
    Guardian,
    ElderGuardian,
    Drowned,
    Dolphin,
    Turtle,
    Squid,
    GlowSquid,
    Warden,
    Allay,
    Vex,
    Breeze,
    Bogged,
}

impl MobKind {
    pub fn from_name(name: &str) -> Option<Self> {
        match name
            .trim()
            .strip_prefix("minecraft:")
            .unwrap_or(name)
            .to_ascii_lowercase()
            .as_str()
        {
            "pig" => Some(Self::Pig),
            "cow" => Some(Self::Cow),
            "sheep" => Some(Self::Sheep),
            "chicken" => Some(Self::Chicken),
            "zombie" => Some(Self::Zombie),
            "skeleton" => Some(Self::Skeleton),
            "spider" => Some(Self::Spider),
            "creeper" => Some(Self::Creeper),
            "horse" => Some(Self::Horse),
            "donkey" => Some(Self::Donkey),
            "mule" => Some(Self::Mule),
            "blaze" => Some(Self::Blaze),
            "ghast" => Some(Self::Ghast),
            "piglin" => Some(Self::Piglin),
            "hoglin" => Some(Self::Hoglin),
            "wither_skeleton" => Some(Self::WitherSkeleton),
            "wither" => Some(Self::Wither),
            "enderman" => Some(Self::Enderman),
            "endermite" => Some(Self::Endermite),
            "ender_dragon" => Some(Self::EnderDragon),
            "shulker" => Some(Self::Shulker),
            "villager" => Some(Self::Villager),
            "wandering_trader" => Some(Self::WanderingTrader),
            "iron_golem" => Some(Self::IronGolem),
            "pillager" => Some(Self::Pillager),
            "vindicator" => Some(Self::Vindicator),
            "evoker" => Some(Self::Evoker),
            "ravager" => Some(Self::Ravager),
            "witch" => Some(Self::Witch),
            "guardian" => Some(Self::Guardian),
            "elder_guardian" => Some(Self::ElderGuardian),
            "drowned" => Some(Self::Drowned),
            "dolphin" => Some(Self::Dolphin),
            "turtle" => Some(Self::Turtle),
            "squid" => Some(Self::Squid),
            "glow_squid" => Some(Self::GlowSquid),
            "warden" => Some(Self::Warden),
            "allay" => Some(Self::Allay),
            "vex" => Some(Self::Vex),
            "breeze" => Some(Self::Breeze),
            "bogged" => Some(Self::Bogged),
            _ => None,
        }
    }

    pub const fn protocol_entity_type(self) -> i32 {
        match self {
            Self::Pig => entity_id::PIG as i32,
            Self::Cow => entity_id::COW as i32,
            Self::Sheep => entity_id::SHEEP as i32,
            Self::Chicken => entity_id::CHICKEN as i32,
            Self::Zombie => entity_id::ZOMBIE as i32,
            Self::Skeleton => entity_id::SKELETON as i32,
            Self::Spider => entity_id::SPIDER as i32,
            Self::Creeper => entity_id::CREEPER as i32,
            Self::Horse => entity_id::HORSE as i32,
            Self::Donkey => entity_id::DONKEY as i32,
            Self::Mule => entity_id::MULE as i32,
            Self::Blaze => entity_id::BLAZE as i32,
            Self::Ghast => entity_id::GHAST as i32,
            Self::Piglin => entity_id::PIGLIN as i32,
            Self::Hoglin => entity_id::HOGLIN as i32,
            Self::WitherSkeleton => entity_id::WITHER_SKELETON as i32,
            Self::Wither => entity_id::WITHER as i32,
            Self::Enderman => entity_id::ENDERMAN as i32,
            Self::Endermite => entity_id::ENDERMITE as i32,
            Self::EnderDragon => entity_id::ENDER_DRAGON as i32,
            Self::Shulker => entity_id::SHULKER as i32,
            Self::Villager => entity_id::VILLAGER as i32,
            Self::WanderingTrader => entity_id::WANDERING_TRADER as i32,
            Self::IronGolem => entity_id::IRON_GOLEM as i32,
            Self::Pillager => entity_id::PILLAGER as i32,
            Self::Vindicator => entity_id::VINDICATOR as i32,
            Self::Evoker => entity_id::EVOKER as i32,
            Self::Ravager => entity_id::RAVAGER as i32,
            Self::Witch => entity_id::WITCH as i32,
            Self::Guardian => entity_id::GUARDIAN as i32,
            Self::ElderGuardian => entity_id::ELDER_GUARDIAN as i32,
            Self::Drowned => entity_id::DROWNED as i32,
            Self::Dolphin => entity_id::DOLPHIN as i32,
            Self::Turtle => entity_id::TURTLE as i32,
            Self::Squid => entity_id::SQUID as i32,
            Self::GlowSquid => entity_id::GLOW_SQUID as i32,
            Self::Warden => entity_id::WARDEN as i32,
            Self::Allay => entity_id::ALLAY as i32,
            Self::Vex => entity_id::VEX as i32,
            Self::Breeze => entity_id::BREEZE as i32,
            Self::Bogged => entity_id::BOGGED as i32,
        }
    }

    pub const fn max_health(self) -> f32 {
        match self {
            Self::Pig => 10.0,
            Self::Cow => 10.0,
            Self::Sheep => 8.0,
            Self::Chicken => 4.0,
            Self::Zombie
            | Self::Skeleton
            | Self::Creeper
            | Self::Donkey
            | Self::Mule
            | Self::Blaze
            | Self::WitherSkeleton => 20.0,
            Self::Spider | Self::Piglin => 16.0,
            Self::Horse => 22.0,
            Self::Ghast => 10.0,
            Self::Hoglin | Self::Enderman => 40.0,
            Self::Shulker => 30.0,
            Self::Endermite => 8.0,
            Self::EnderDragon => 200.0,
            Self::Wither => 300.0,
            Self::Villager | Self::WanderingTrader => 20.0,
            Self::IronGolem | Self::Ravager => 100.0,
            Self::Pillager | Self::Vindicator | Self::Evoker => 24.0,
            Self::Witch => 26.0,
            Self::Guardian | Self::Turtle => 30.0,
            Self::ElderGuardian => 80.0,
            Self::Drowned => 20.0,
            Self::Dolphin | Self::Squid | Self::GlowSquid => 10.0,
            Self::Warden => 500.0,
            Self::Allay => 20.0,
            Self::Vex => 14.0,
            Self::Breeze => 30.0,
            Self::Bogged => 16.0,
        }
    }

    pub const fn is_equine(self) -> bool {
        matches!(self, Self::Horse | Self::Donkey | Self::Mule)
    }

    pub const fn is_chested_equine(self) -> bool {
        matches!(self, Self::Donkey | Self::Mule)
    }

    pub const fn is_hostile(self) -> bool {
        matches!(
            self,
            Self::Zombie
                | Self::Skeleton
                | Self::Spider
                | Self::Creeper
                | Self::Blaze
                | Self::Ghast
                | Self::Piglin
                | Self::Hoglin
                | Self::WitherSkeleton
                | Self::Wither
                | Self::Enderman
                | Self::Endermite
                | Self::EnderDragon
                | Self::Shulker
                | Self::Pillager
                | Self::Vindicator
                | Self::Evoker
                | Self::Ravager
                | Self::Witch
                | Self::Guardian
                | Self::ElderGuardian
                | Self::Drowned
                | Self::Warden
                | Self::Vex
                | Self::Breeze
                | Self::Bogged
        )
    }

    pub const fn is_aquatic(self) -> bool {
        matches!(
            self,
            Self::Guardian
                | Self::ElderGuardian
                | Self::Drowned
                | Self::Dolphin
                | Self::Turtle
                | Self::Squid
                | Self::GlowSquid
        )
    }

    pub const fn is_raider(self) -> bool {
        matches!(
            self,
            Self::Pillager | Self::Vindicator | Self::Evoker | Self::Ravager | Self::Witch
        )
    }

    pub const fn is_villager_like(self) -> bool {
        matches!(self, Self::Villager | Self::WanderingTrader)
    }

    pub const fn is_flying(self) -> bool {
        matches!(
            self,
            Self::Blaze | Self::Ghast | Self::Wither | Self::EnderDragon | Self::Allay | Self::Vex
        )
    }

    pub const fn is_nether_mob(self) -> bool {
        matches!(
            self,
            Self::Blaze | Self::Ghast | Self::Piglin | Self::Hoglin | Self::WitherSkeleton
        )
    }

    pub const fn chase_speed(self) -> f64 {
        match self {
            Self::Spider => 0.145,
            Self::Zombie | Self::Creeper | Self::WitherSkeleton => 0.115,
            Self::Hoglin => 0.135,
            Self::Enderman => 0.155,
            Self::Endermite => 0.12,
            Self::Piglin => 0.125,
            Self::Skeleton | Self::Blaze => 0.105,
            Self::Ghast => 0.08,
            Self::Wither | Self::EnderDragon => 0.14,
            Self::Vindicator => 0.15,
            Self::Ravager | Self::IronGolem => 0.12,
            Self::Pillager | Self::Evoker | Self::Witch => 0.11,
            Self::Guardian | Self::ElderGuardian => 0.11,
            Self::Drowned => 0.105,
            Self::Dolphin => 0.16,
            Self::Warden => 0.13,
            Self::Vex => 0.145,
            Self::Breeze => 0.15,
            Self::Bogged => 0.10,
            _ => 0.065,
        }
    }

    pub const fn melee_damage(self) -> f32 {
        match self {
            Self::Creeper => 6.0,
            Self::Hoglin => 6.0,
            Self::Enderman => 7.0,
            Self::Endermite => 2.0,
            Self::WitherSkeleton => 5.0,
            Self::Piglin => 5.0,
            Self::Blaze => 4.0,
            Self::Zombie => 3.0,
            Self::Spider | Self::Skeleton => 2.5,
            Self::IronGolem => 15.0,
            Self::Ravager => 12.0,
            Self::Vindicator => 7.0,
            Self::Pillager | Self::Evoker => 4.0,
            Self::Witch => 3.0,
            Self::ElderGuardian => 8.0,
            Self::Guardian => 6.0,
            Self::Drowned => 3.0,
            Self::Warden => 30.0,
            Self::Vex => 5.0,
            Self::Breeze => 3.0,
            Self::Bogged => 2.5,
            _ => 0.0,
        }
    }

    /// Survival loot `(item_id, count)` dropped when this mob is defeated.
    pub const fn death_loot(self) -> (u32, u8) {
        match self {
            Self::Pig => (item_id::PORKCHOP, 2),
            Self::Cow => (item_id::BEEF, 2),
            Self::Sheep => (item_id::WHITE_WOOL, 1),
            Self::Chicken => (item_id::FEATHER, 2),
            Self::Zombie => (item_id::ROTTEN_FLESH, 2),
            Self::Skeleton => (item_id::BONE, 2),
            Self::Spider => (item_id::STRING, 2),
            Self::Creeper => (item_id::GUNPOWDER, 2),
            Self::Horse | Self::Donkey | Self::Mule => (item_id::LEATHER, 2),
            Self::Blaze => (item_id::BLAZE_ROD, 1),
            Self::Ghast => (item_id::GHAST_TEAR, 1),
            Self::Piglin => (item_id::GOLD_NUGGET, 3),
            Self::Hoglin => (item_id::PORKCHOP, 3),
            Self::WitherSkeleton => (item_id::COAL, 2),
            Self::Wither => (item_id::NETHER_STAR, 1),
            Self::Enderman => (item_id::ENDER_PEARL, 1),
            Self::Endermite => (item_id::ENDER_PEARL, 1),
            Self::EnderDragon => (item_id::DRAGON_EGG, 1),
            Self::Shulker => (item_id::SHULKER_SHELL, 1),
            Self::Villager | Self::WanderingTrader => (item_id::EMERALD, 0),
            Self::IronGolem => (item_id::IRON_INGOT, 3),
            Self::Pillager => (item_id::ARROW, 2),
            Self::Vindicator => (item_id::EMERALD, 1),
            Self::Evoker => (item_id::TOTEM_OF_UNDYING, 1),
            Self::Ravager => (item_id::SADDLE, 1),
            Self::Witch => (item_id::REDSTONE, 2),
            Self::Guardian => (item_id::PRISMARINE_SHARD, 2),
            Self::ElderGuardian => (item_id::WET_SPONGE, 1),
            Self::Drowned => (item_id::NAUTILUS_SHELL, 1),
            Self::Dolphin => (item_id::COD, 1),
            Self::Turtle => (item_id::TURTLE_SCUTE, 1),
            Self::Squid => (item_id::INK_SAC, 2),
            Self::GlowSquid => (item_id::GLOW_INK_SAC, 2),
            Self::Warden => (item_id::SCULK_CATALYST, 1),
            Self::Allay => (item_id::AMETHYST_SHARD, 0),
            Self::Vex => (item_id::IRON_SWORD, 0),
            Self::Breeze => (item_id::BREEZE_ROD, 2),
            Self::Bogged => (item_id::ARROW, 2),
        }
    }

    /// Vanilla XP points dropped when an adult mob of this kind is killed.
    pub const fn death_xp(self) -> i32 {
        match self {
            Self::EnderDragon => 500,
            Self::Wither => 50,
            Self::Blaze => 10,
            Self::Zombie
            | Self::Skeleton
            | Self::Spider
            | Self::Creeper
            | Self::Ghast
            | Self::Piglin
            | Self::Hoglin
            | Self::WitherSkeleton
            | Self::Enderman
            | Self::Shulker
            | Self::Pillager
            | Self::Vindicator
            | Self::Witch
            | Self::Drowned => 5,
            Self::Evoker | Self::Guardian | Self::ElderGuardian | Self::Breeze => 10,
            Self::Ravager => 20,
            Self::Warden | Self::Vex | Self::Bogged => 5,
            Self::Allay => 0,
            Self::Dolphin | Self::Turtle | Self::Squid | Self::GlowSquid => 2,
            Self::Villager | Self::WanderingTrader | Self::IronGolem => 0,
            Self::Endermite => 3,
            Self::Pig
            | Self::Cow
            | Self::Sheep
            | Self::Chicken
            | Self::Horse
            | Self::Donkey
            | Self::Mule => 2,
        }
    }

    pub const fn is_breedable(self) -> bool {
        matches!(
            self,
            Self::Pig | Self::Cow | Self::Sheep | Self::Chicken | Self::Horse | Self::Donkey
        )
    }

    /// Checks whether `item` is Vanilla breeding food for this passive animal.
    pub const fn is_breeding_food(self, item: u32) -> bool {
        match self {
            Self::Cow | Self::Sheep => item == item_id::WHEAT,
            Self::Pig => {
                item == item_id::CARROT || item == item_id::POTATO || item == item_id::BEETROOT
            }
            Self::Chicken => item == item_id::WHEAT_SEEDS || item == item_id::BEETROOT_SEEDS,
            Self::Horse | Self::Donkey => {
                item == item_id::GOLDEN_CARROT || item == item_id::GOLDEN_APPLE
            }
            Self::Mule => false,
            _ => false,
        }
    }
}

/// Active server-side mob ticked inside its Folia spatial region.
#[derive(Debug, Clone)]
pub struct WorldMob {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub kind: MobKind,
    pub position: [f64; 3],
    pub yaw_deg: f32,
    pub health: f32,
    pub is_baby: bool,
    pub grow_up_ticks: u32,
    pub love_ticks: u16,
    pub breed_cooldown: u32,
    pub sheared: bool,
    pub regrow_wool_ticks: u32,
    pub tamed: bool,
    pub temper: u8,
    pub horse_variant: i32,
    pub has_chest: bool,
    pub saddle_equipped: bool,
    pub horse_armor_item: u32,
    pub rider_entity_id: Option<i32>,
    pub leash_holder_eid: Option<i32>,
    pub attack_cooldown: u8,
    pub barter_ticks: u8,
    pub invuln_ticks: u16,
}

impl WorldMob {
    pub const BABY_GROW_TICKS: u32 = 24_000;
    pub const LOVE_DURATION_TICKS: u16 = 600;
    pub const BREED_COOLDOWN_TICKS: u32 = 6_000;
    pub const WOOL_REGROW_TICKS: u32 = 1_200;
    pub const PIGLIN_BARTER_TICKS: u8 = 120;
    pub const WITHER_SPAWN_INVULN_TICKS: u16 = 220;

    pub fn new(entity_id: i32, kind: MobKind, position: [f64; 3]) -> Self {
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            kind,
            position,
            yaw_deg: 0.0,
            health: kind.max_health(),
            is_baby: false,
            grow_up_ticks: 0,
            love_ticks: 0,
            breed_cooldown: 0,
            sheared: false,
            regrow_wool_ticks: 0,
            tamed: false,
            temper: 0,
            horse_variant: (entity_id.unsigned_abs() % 7) as i32,
            has_chest: false,
            saddle_equipped: false,
            horse_armor_item: 0,
            rider_entity_id: None,
            leash_holder_eid: None,
            attack_cooldown: 20,
            barter_ticks: 0,
            invuln_ticks: if kind == MobKind::Wither {
                Self::WITHER_SPAWN_INVULN_TICKS
            } else {
                0
            },
        }
    }

    /// Starts a Piglin gold-ingot barter cycle (6 seconds = 120 ticks).
    pub fn try_start_piglin_barter(&mut self, item: u32) -> bool {
        if self.kind != MobKind::Piglin || self.is_baby || self.barter_ticks > 0 {
            return false;
        }
        if item != item_id::GOLD_INGOT {
            return false;
        }
        self.barter_ticks = Self::PIGLIN_BARTER_TICKS;
        true
    }

    /// Advances Piglin bartering timer; returns `Some((item_id, count))` when finished.
    pub fn tick_piglin_barter(&mut self, rng_seed: u64) -> Option<(u32, u8)> {
        if self.kind != MobKind::Piglin || self.barter_ticks == 0 {
            return None;
        }
        self.barter_ticks -= 1;
        if self.barter_ticks == 0 {
            return Some(Self::roll_piglin_barter_loot(rng_seed));
        }
        None
    }

    /// Official Vanilla-style weighted Piglin bartering loot table.
    pub fn roll_piglin_barter_loot(rng_seed: u64) -> (u32, u8) {
        let roll = (rng_seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407)
            >> 32)
            % 100;
        let var = (rng_seed % 5) as u8;
        match roll {
            0..=4 => (item_id::ENDER_PEARL, 2 + (var % 3)),
            5..=14 => (item_id::OBSIDIAN, 1),
            15..=24 => (item_id::CRYING_OBSIDIAN, 1 + (var % 3)),
            25..=34 => (item_id::FIRE_CHARGE, 1),
            35..=44 => (item_id::LEATHER, 2 + (var % 3)),
            45..=54 => (item_id::SOUL_SAND, 2 + var),
            55..=64 => (item_id::NETHER_BRICK, 2 + var),
            65..=72 => (item_id::QUARTZ, 4 + var),
            73..=80 => (item_id::GLOWSTONE_DUST, 4 + var),
            81..=88 => (item_id::GRAVEL, 6 + var),
            89..=94 => (item_id::IRON_NUGGET, 10 + var * 4),
            _ => (item_id::STRING, 3 + var),
        }
    }

    /// Returns `true` if Wither is in its second-phase armored state (`health <= 50%`).
    pub fn wither_is_armored(&self) -> bool {
        self.kind == MobKind::Wither && self.health <= (MobKind::Wither.max_health() * 0.5)
    }

    /// Returns `true` if feeding/riding increased temper enough to tame an untamed Horse/Donkey/Mule.
    pub fn try_tame_step(&mut self, temper_gain: u8) -> bool {
        if !self.kind.is_equine() || self.is_baby || self.tamed {
            return false;
        }
        self.temper = self.temper.saturating_add(temper_gain);
        if self.temper >= 100 {
            self.tamed = true;
            return true;
        }
        false
    }

    /// Feeds taming/healing equine food (`wheat`, `sugar`, `apple`, `hay_block`, `golden_carrot`, `golden_apple`).
    pub fn try_feed_equine(&mut self, item: u32) -> bool {
        if !self.kind.is_equine() {
            return false;
        }
        let (heal, gain) = match item {
            item_id::SUGAR => (1.0, 25u8),
            item_id::WHEAT => (2.0, 25),
            item_id::APPLE => (3.0, 34),
            item_id::GOLDEN_CARROT => (4.0, 50),
            item_id::GOLDEN_APPLE => (10.0, 100),
            item_id::HAY_BLOCK => (20.0, 100),
            _ => return false,
        };
        self.health = (self.health + heal).min(self.kind.max_health());
        self.try_tame_step(gain);
        true
    }

    pub const fn horse_armor_item_valid(item: u32) -> bool {
        matches!(
            item,
            item_id::LEATHER_HORSE_ARMOR
                | item_id::COPPER_HORSE_ARMOR
                | item_id::IRON_HORSE_ARMOR
                | item_id::GOLDEN_HORSE_ARMOR
                | item_id::DIAMOND_HORSE_ARMOR
        )
    }

    /// Pulls a leashed mob smoothly toward `holder_pos`.
    /// Returns `(moved, snapped)` where `snapped == true` when distance exceeds `10.0` blocks.
    pub fn step_leash_pull(&mut self, holder_pos: [f64; 3]) -> (bool, bool) {
        let dx = holder_pos[0] - self.position[0];
        let dy = holder_pos[1] - self.position[1];
        let dz = holder_pos[2] - self.position[2];
        let dist = dx.hypot(dy).hypot(dz);
        if !dist.is_finite() {
            return (false, false);
        }
        if dist > 10.0 {
            self.leash_holder_eid = None;
            return (false, true);
        }
        if dist > 4.0 {
            let pull = ((dist - 3.5) * 0.14).clamp(0.08, 0.45);
            self.position[0] += (dx / dist) * pull;
            self.position[2] += (dz / dist) * pull;
            self.position[1] = holder_pos[1];
            self.yaw_deg = ((-dx).atan2(dz).to_degrees()) as f32;
            return (true, false);
        }
        (false, false)
    }

    pub fn new_baby(entity_id: i32, kind: MobKind, position: [f64; 3]) -> Self {
        let mut mob = Self::new(entity_id, kind, position);
        mob.is_baby = true;
        mob.grow_up_ticks = Self::BABY_GROW_TICKS;
        mob
    }

    /// Feeds breeding food to this passive animal.
    /// Returns `Some(true)` if adult entered love mode, `Some(false)` if baby growth was accelerated, or `None` if rejected.
    pub fn try_feed_breeding_food(&mut self, item: u32) -> Option<bool> {
        if !self.kind.is_breeding_food(item) {
            return None;
        }
        if self.is_baby {
            let reduce = (self.grow_up_ticks / 10).max(200);
            self.grow_up_ticks = self.grow_up_ticks.saturating_sub(reduce);
            if self.grow_up_ticks == 0 {
                self.is_baby = false;
            }
            return Some(false);
        }
        if self.breed_cooldown > 0 || self.love_ticks > 0 {
            return None;
        }
        self.love_ticks = Self::LOVE_DURATION_TICKS;
        Some(true)
    }

    /// Shears an adult unsheared sheep (returning `1..=3` wool) or a Bogged (returning `2` mushrooms).
    pub fn try_shear(&mut self, rng_seed: u64) -> Option<u8> {
        if self.kind == MobKind::Bogged && !self.sheared {
            self.sheared = true;
            self.regrow_wool_ticks = 0;
            return Some(2);
        }
        if self.kind != MobKind::Sheep || self.is_baby || self.sheared {
            return None;
        }
        self.sheared = true;
        self.regrow_wool_ticks = Self::WOOL_REGROW_TICKS;
        Some(1 + ((rng_seed % 3) as u8))
    }

    /// Advances baby growth, love timer, breeding cooldown, and sheep wool regrowth by 1 tick.
    /// Returns `true` if visible entity metadata (`is_baby` or `sheared`) changed.
    pub fn tick_life_timers(&mut self) -> bool {
        let mut meta_changed = false;
        if self.is_baby {
            self.grow_up_ticks = self.grow_up_ticks.saturating_sub(1);
            if self.grow_up_ticks == 0 {
                self.is_baby = false;
                meta_changed = true;
            }
        }
        if self.love_ticks > 0 {
            self.love_ticks -= 1;
        }
        if self.breed_cooldown > 0 {
            self.breed_cooldown -= 1;
        }
        if self.kind == MobKind::Sheep && self.sheared {
            self.regrow_wool_ticks = self.regrow_wool_ticks.saturating_sub(1);
            if self.regrow_wool_ticks == 0 {
                self.sheared = false;
                meta_changed = true;
            }
        }
        meta_changed
    }

    /// Steps deterministic wandering / hostile-pursuit AI for one tick (`50 ms`).
    pub fn step_ai(
        &mut self,
        tick_number: u64,
        nearest_survival_player: Option<[f64; 3]>,
        surface_y_fn: impl Fn(i32, i32) -> i32,
    ) -> bool {
        let nearest_survival_player = nearest_survival_player
            .filter(|p| p[0].is_finite() && p[1].is_finite() && p[2].is_finite());
        let mut target_dir: Option<(f64, f64, f64)> = None;

        if self.kind.is_hostile()
            && let Some(ppos) = nearest_survival_player
        {
            let dx = ppos[0] - self.position[0];
            let dz = ppos[2] - self.position[2];
            let dist = dx.hypot(dz);
            if (1.1..22.0).contains(&dist) {
                target_dir = Some((dx / dist, dz / dist, self.kind.chase_speed()));
            }
        }

        if target_dir.is_none() {
            let eid = self.entity_id as u64;
            let phase = tick_number.wrapping_add(eid.wrapping_mul(37)) % 120;
            if phase < 50 {
                let angle_rad = (((tick_number / 120)
                    .wrapping_mul(2654435761)
                    .wrapping_add(eid.wrapping_mul(97)))
                    % 360) as f64
                    * std::f64::consts::PI
                    / 180.0;
                target_dir = Some((angle_rad.cos(), angle_rad.sin(), 0.065));
            }
        }

        let Some((vx, vz, speed)) = target_dir else {
            return false;
        };

        let nx = self.position[0] + vx * speed;
        let nz = self.position[2] + vz * speed;
        if self.kind.is_flying() {
            let hover_y = if let Some(ppos) = nearest_survival_player {
                let target_alt = match self.kind {
                    MobKind::Ghast => ppos[1] + 5.0,
                    MobKind::Wither => ppos[1] + 3.5,
                    _ => ppos[1] + 2.0,
                };
                self.position[1] + (target_alt - self.position[1]).clamp(-0.08, 0.08)
            } else {
                self.position[1]
            };
            self.position = [nx, hover_y, nz];
            self.yaw_deg = (vz.atan2(vx).to_degrees() as f32) - 90.0;
            return true;
        }
        let ground_y = surface_y_fn(nx.floor() as i32, nz.floor() as i32).saturating_add(1);
        if (ground_y as f64 - self.position[1]).abs() > 1.25 {
            return false;
        }
        self.position = [nx, ground_y as f64, nz];
        self.yaw_deg = (vz.atan2(vx).to_degrees() as f32) - 90.0;
        true
    }
}

/// Checks whether placing a Wither Skeleton Skull at `skull_pos` completes a valid Vanilla
/// Wither summoning T-pattern (4 `soul_sand`/`soul_soil` + 3 `wither_skeleton_skull`).
/// Returns all 7 block coordinates to clear when matched.
pub fn check_wither_summon_pattern<F>(
    skull_pos: (i32, i32, i32),
    mut get_block_key: F,
) -> Option<[(i32, i32, i32); 7]>
where
    F: FnMut(i32, i32, i32) -> &'static str,
{
    let is_soul = |k: &str| {
        let s = k.strip_prefix("minecraft:").unwrap_or(k);
        matches!(s, "soul_sand" | "soul_soil")
    };
    let is_skull = |k: &str| {
        let s = k.strip_prefix("minecraft:").unwrap_or(k);
        matches!(s, "wither_skeleton_skull" | "wither_skeleton_wall_skull")
    };

    let (sx, sy, sz) = skull_pos;
    // Try both X-aligned and Z-aligned T-shapes, with placed skull at left, center, or right top position.
    for &(dx, dz) in &[(1i32, 0i32), (0i32, 1i32)] {
        for offset in -1i32..=1i32 {
            let (Some(cx), Some(cz), Some(sy1), Some(sy2)) = (
                sx.checked_sub(dx * offset),
                sz.checked_sub(dz * offset),
                sy.checked_sub(1),
                sy.checked_sub(2),
            ) else {
                continue;
            };
            let (Some(lx), Some(lz), Some(rx), Some(rz)) = (
                cx.checked_sub(dx),
                cz.checked_sub(dz),
                cx.checked_add(dx),
                cz.checked_add(dz),
            ) else {
                continue;
            };
            let coords = [
                (lx, sy, lz),
                (cx, sy, cz),
                (rx, sy, rz),
                (lx, sy1, lz),
                (cx, sy1, cz),
                (rx, sy1, rz),
                (cx, sy2, cz),
            ];
            let skulls_ok = is_skull(get_block_key(coords[0].0, coords[0].1, coords[0].2))
                && is_skull(get_block_key(coords[1].0, coords[1].1, coords[1].2))
                && is_skull(get_block_key(coords[2].0, coords[2].1, coords[2].2));
            let base_ok = is_soul(get_block_key(coords[3].0, coords[3].1, coords[3].2))
                && is_soul(get_block_key(coords[4].0, coords[4].1, coords[4].2))
                && is_soul(get_block_key(coords[5].0, coords[5].1, coords[5].2))
                && is_soul(get_block_key(coords[6].0, coords[6].1, coords[6].2));
            if skulls_ok && base_ok {
                return Some(coords);
            }
        }
    }
    None
}
