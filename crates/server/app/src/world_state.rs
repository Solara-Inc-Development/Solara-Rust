use anyhow::{Context, Result};
use bytes::Bytes;
use rayon::prelude::*;
use server_block_entity::{
    BeaconBlockEntity, BrewingStandBlockEntity, COOK_DURATION_TICKS, ChestBlockEntity,
    FurnaceBlockEntity,
};
use server_effects::{PlayerEffects, is_instantaneous, potion_color, potion_effects};
use server_entity::{
    ActiveRaid, BreezeBrain, DRAGON_XP_REWARD, EndCrystal, EnderDragonFight, MobKind,
    PlayerAdvancements, PlayerStats, PlayerVitals, RaidStatus, RaiderType, VehicleKind,
    VillagerState, WardenBrain, WorldItemDrop, WorldMob, WorldVehicle, WorldXpOrb,
    check_totem_save, check_wither_summon_pattern, compute_mace_smash_damage,
    compute_melee_knockback, raid_wave_roster,
};
use server_inventory::{
    ClickMode, EnchantingOffers, ItemStack, MenuKind, PlayerInventory, WindowSlotView,
    compute_anvil_output, compute_enchant_offers, compute_grindstone_output,
    compute_smithing_output, count_bookshelves, roll_enchantments_for_slot,
};
use server_projectile::{
    FireballKind, WorldAreaEffectCloud, WorldArrow, WorldEnderPearl, WorldEyeOfEnder,
    WorldFireball, WorldFishingHook, WorldShulkerBullet, WorldThrownPotion, WorldWindCharge,
};
use server_protocol::config_play::{Difficulty, GameMode};
use server_protocol::packets::ProfileProperty;
use server_protocol::survival::WireItemStack;
use server_world::anvil::{AnvilRegion, region_coords, region_file_path};
use server_world::automation::{
    Dir6, HOPPER_TRANSFER_COOLDOWN, OBSERVER_PULSE_TICKS, crafter_front_dir, is_crafter,
    is_dispenser, is_dropper, is_hopper, is_jukebox, is_note_block, is_observer, is_piston,
    is_sticky_piston, note_block_instrument_from_below, piston_should_extend,
    solve_piston_structure,
};
use server_world::end::{
    END_GATEWAY_POS, EndGenerator, OUTER_END_ARRIVAL_POS, build_end_gateway_ops,
    build_exit_portal_ops, build_obsidian_spawn_platform_ops, end_crystal_spawn_positions,
};
use server_world::fluids::{
    FIRE_TICK_DELAY, FluidTickQueue, fluid_at, is_fire, is_lava, is_water_or_waterlogged,
    step_fluid_or_fire_at,
};
use server_world::mining::crack_stage_from_progress;
use server_world::nether::NetherGenerator;
use server_world::physics_sim::{
    CHAIN_TNT_FUSE_TICKS, CREEPER_FUSE_TICKS, CREEPER_POWER, CRYSTAL_POWER, TNT_POWER,
    explosion_entity_impact, falling_block_impact_damage, is_falling_block, solve_explosion,
};
use server_world::portal::{
    NETHER_SEARCH_RADIUS, OVERWORLD_SEARCH_RADIUS, PortalAxis, build_safe_portal_ops,
    is_nether_portal,
};
use server_world::redstone::{
    RedstoneEngine, RedstoneQuery, TARGET_ARROW_DELAY, is_daylight_detector, is_pressure_plate,
    is_redstone_wire, is_target_block, propagate_wire_network, set_block_power_prop,
    target_power_from_distance, toggle_redstone_component,
};
use server_world::structures::stronghold_portal_pos;
use server_world::terrain::{TerrainGenerator, worker_threads};
use server_world::{ChunkPos, DimensionKind, WorldChunk, generated_blocks};
use solara_data::generated_effects::id as effect_id;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, mpsc};
use tracing::info;
use uuid::Uuid;

pub const DIRECT_CHANNEL_CAPACITY: usize = 512;
pub const DEFAULT_VIEW_RADIUS_CHUNKS: i32 = 10;

/// Per-player bounded channel event (keeps targeted packets, kicks, and portal transfers off the
/// global broadcast ring buffer so slow sockets or bursts never cause `Lagged` drops).
#[derive(Debug, Clone)]
pub enum DirectEvent {
    Packet {
        packet_id: i32,
        payload: Bytes,
    },
    Kick {
        reason: String,
    },
    PortalTransfer {
        dest_key: &'static str,
        dest_pos: [f64; 3],
    },
}

/// Dimension-wide global broadcast event (chat, time, weather, difficulty, player roster).
#[derive(Debug, Clone)]
pub enum BroadcastEvent {
    Packet {
        exclude_entity_id: Option<i32>,
        packet_id: i32,
        payload: Bytes,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct ActiveMining {
    pub pos: (i32, i32, i32),
    pub started_at: Instant,
    pub elapsed_ticks: u32,
    pub expected_ticks: u32,
    pub last_stage: Option<u8>,
}

/// Converts an internal `ItemStack` to a zero-alloc `WireItemStack` carrying MC `26.3` components.
pub fn to_wire_item(st: &ItemStack) -> WireItemStack<'_> {
    if st.is_empty() {
        return WireItemStack::EMPTY;
    }
    WireItemStack {
        item_id: st.item_id,
        count: st.count,
        damage: st.damage,
        repair_cost: st.repair_cost,
        potion_id: st.potion_id_opt(),
        trim: st.trim_opt(),
        enchantments: st.enchantments_slice(),
        stored_enchantments: st.is_enchanted_book(),
        custom_name: st.custom_name_str(),
    }
}

#[derive(Debug, Clone)]
pub struct OpenContainerState {
    pub container_id: i32,
    pub state_id: i32,
    pub menu: MenuKind,
    pub block_pos: Option<(i32, i32, i32)>,
    pub partner_pos: Option<(i32, i32, i32)>,
    pub merchant_entity_id: Option<i32>,
    pub selected_trade_idx: Option<usize>,
    pub craft_grid: [ItemStack; 9],
    pub station_slots: [ItemStack; 4],
    pub anvil_rename: String,
    pub anvil_cost: i32,
    pub anvil_right_consumed: u8,
    pub enchant_bookshelves: u8,
    pub enchant_offers: EnchantingOffers,
    pub grindstone_xp_refund: i32,
    pub carried: ItemStack,
    pub drag_slots: Vec<usize>,
    pub drag_button: u8,
}

impl Default for OpenContainerState {
    fn default() -> Self {
        Self {
            container_id: 0,
            state_id: 1,
            menu: MenuKind::Player,
            block_pos: None,
            partner_pos: None,
            merchant_entity_id: None,
            selected_trade_idx: None,
            craft_grid: [ItemStack::EMPTY; 9],
            station_slots: [ItemStack::EMPTY; 4],
            anvil_rename: String::new(),
            anvil_cost: 0,
            anvil_right_consumed: 0,
            enchant_bookshelves: 0,
            enchant_offers: EnchantingOffers::default(),
            grindstone_xp_refund: 0,
            carried: ItemStack::EMPTY,
            drag_slots: Vec::new(),
            drag_button: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConnectedPlayer {
    pub entity_id: i32,
    pub username: String,
    pub uuid: Uuid,
    pub properties: Vec<ProfileProperty>,
    pub position: [f64; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub on_ground: bool,
    pub sneaking: bool,
    pub sprinting: bool,
    pub active_mining: Option<ActiveMining>,
    pub container: OpenContainerState,
    pub next_window_id: i32,
    pub game_mode: GameMode,
    pub vitals: PlayerVitals,
    pub inventory: PlayerInventory,
    pub effects: PlayerEffects,
    pub bed_spawn: Option<[f64; 3]>,
    pub anchor_spawn: Option<[i32; 3]>,
    pub portal_ticks: u16,
    pub portal_cooldown: u16,
    pub step_distance: f64,
    pub enchantment_seed: i32,
    pub riding_entity_id: Option<i32>,
    pub active_fishing_hook: Option<i32>,
    pub mount_screen_eid: Option<i32>,
    pub ender_chest: [ItemStack; 27],
    pub advancements: PlayerAdvancements,
    pub stats: PlayerStats,
    pub is_gliding: bool,
}

#[derive(Debug, Clone)]
pub struct ContainerClickOutcome {
    pub state_id: i32,
    pub slots: Vec<ItemStack>,
    pub carried: ItemStack,
    pub drops: Vec<ItemStack>,
    pub extra_data: Vec<(i16, i16)>,
    pub xp_vitals: Option<PlayerVitals>,
    pub spawn_xp_orb: Option<([f64; 3], i32)>,
    pub anvil_used: Option<((i32, i32, i32), Option<u32>)>,
    pub grindstone_used: Option<(i32, i32, i32)>,
}

#[derive(Debug, Clone)]
pub struct EnchantButtonOutcome {
    pub container_id: i32,
    pub state_id: i32,
    pub slots: Vec<ItemStack>,
    pub carried: ItemStack,
    pub extra_data: Vec<(i16, i16)>,
    pub vitals: PlayerVitals,
    pub table_pos: (i32, i32, i32),
}

#[derive(Debug, Clone)]
pub struct AnvilRenameOutcome {
    pub container_id: i32,
    pub state_id: i32,
    pub output_slot: ItemStack,
    pub cost: i16,
}

#[derive(Debug, Clone)]
pub struct VaultUnlockOutcome {
    pub new_state: u32,
    pub ominous: bool,
    pub loot: Vec<(u32, u8)>,
}

#[derive(Debug, Clone)]
pub enum MobInteractOutcome {
    ShearedSheep {
        mob_id: i32,
        mob_pos: [f64; 3],
        wool_count: u8,
        drop_item_id: u32,
        updated_held: Option<(usize, ItemStack)>,
    },
    EnteredLove {
        mob_id: i32,
        updated_held: (usize, ItemStack),
    },
    FedBaby {
        mob_id: i32,
        grew_up: bool,
        sheared_opt: Option<bool>,
        updated_held: (usize, ItemStack),
    },
    TamedEquine {
        mob_id: i32,
        kind: MobKind,
        variant: i32,
        tamed: bool,
        has_chest: Option<bool>,
        updated_held: Option<(usize, ItemStack)>,
    },
    EquippedMount {
        mob_id: i32,
        kind: MobKind,
        variant: i32,
        tamed: bool,
        has_chest: Option<bool>,
        saddle: bool,
        armor_item: u32,
        updated_held: (usize, ItemStack),
    },
    MountedEntity {
        vehicle_id: i32,
        passengers: Vec<i32>,
        pos: [f64; 3],
        yaw: f32,
    },
    OpenMountInventory {
        mount_eid: i32,
    },
    LeashedMob {
        mob_id: i32,
        holder_eid: i32,
        updated_held: Option<(usize, ItemStack)>,
    },
    StartedBarter {
        mob_id: i32,
        updated_held: Option<(usize, ItemStack)>,
    },
    OpenMerchant {
        container_id: i32,
        state_id: i32,
        title: String,
        offers: Vec<server_protocol::survival::MerchantOfferWire>,
        level: i32,
        xp: i32,
        is_wandering: bool,
        slots: Vec<ItemStack>,
    },
}

pub type DragonFinalizeOutcome = (Vec<(i32, i32, i32, u32)>, [f64; 3], i32);
pub type WitherSummonOutcome = (WorldMob, [(i32, i32, i32); 7]);
pub type BeaconPulse = ((i32, i32, i32), u32, Option<u32>, f64, i32, u8);
pub type TradeSelectOutcome = (i32, i32, Vec<ItemStack>, Option<(&'static str, bool)>);

pub type FishingLootCatch = (u32, u8, i32);
pub type MountEquipmentUpdate = (i32, bool, u32);

#[derive(Debug, Clone)]
pub struct MountScreenSnapshot {
    pub container_id: i32,
    pub state_id: i32,
    pub entity_id: i32,
    pub columns: i32,
    pub slots: Vec<ItemStack>,
}

#[derive(Debug, Clone)]
pub struct FurnaceSyncUpdate {
    pub player_id: i32,
    pub container_id: i32,
    pub state_id: i32,
    pub slots: [ItemStack; 3],
    pub data: [i16; 4],
}

#[derive(Debug, Clone)]
pub struct OpenedContainerSnapshot {
    pub container_id: i32,
    pub state_id: i32,
    pub menu: MenuKind,
    pub slots: Vec<ItemStack>,
    pub furnace_data: Option<[i16; 4]>,
    pub extra_data: Vec<(i16, i16)>,
}

#[derive(Debug, Default)]
pub struct FluidWorldTickOutcome {
    pub block_changes: Vec<((i32, i32, i32), u32)>,
    pub relight_chunks: Vec<ChunkPos>,
    pub washed_drops: Vec<((i32, i32, i32), u32)>,
}

#[derive(Debug, Default)]
pub struct RedstoneWorldTickOutcome {
    pub block_changes: Vec<((i32, i32, i32), u32)>,
    pub relight_chunks: Vec<ChunkPos>,
    pub burnout_torches: Vec<(i32, i32, i32)>,
    pub door_toggles: Vec<((i32, i32, i32), &'static str, u32)>,
}

#[derive(Debug, Default)]
pub struct AutomationTickOutcome {
    pub block_changes: Vec<((i32, i32, i32), u32)>,
    pub dropped_blocks: Vec<((i32, i32, i32), u32)>,
    pub spawned_items: Vec<([f64; 3], ItemStack)>,
    pub spawned_arrows: Vec<WorldArrow>,
    pub piston_sounds: Vec<((i32, i32, i32), bool)>,
    pub note_sounds: Vec<((i32, i32, i32), &'static str, u8)>,
    pub dispenser_sounds: Vec<((i32, i32, i32), bool, bool)>,
    pub crafter_sounds: Vec<((i32, i32, i32), bool)>,
    pub despawned_items: Vec<i32>,
}

#[derive(Debug, Clone)]
pub struct HopperBlockEntity {
    pub slots: [ItemStack; 5],
    pub transfer_cooldown: u8,
}

impl Default for HopperBlockEntity {
    fn default() -> Self {
        Self {
            slots: [ItemStack::EMPTY; 5],
            transfer_cooldown: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PrimedTnt {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub fuse_ticks: u16,
}

#[derive(Debug, Clone)]
pub struct FallingBlockEntity {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub state_id: u32,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub fall_distance: f64,
}

#[derive(Debug, Clone)]
pub struct ArmorStandEntity {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub position: [f64; 3],
    pub yaw_deg: f32,
    pub armor: [ItemStack; 4],
    pub mainhand: ItemStack,
    pub hits: u8,
}

#[derive(Debug, Default)]
pub struct PhysicsTickOutcome {
    pub block_changes: Vec<((i32, i32, i32), u32)>,
    pub dropped_blocks: Vec<((i32, i32, i32), u32)>,
    pub spawned_entities: Vec<(i32, Uuid, u32, [f64; 3], f32)>,
    pub moved_entities: Vec<(i32, [f64; 3], f32)>,
    pub removed_entities: Vec<i32>,
    pub explosion_sounds: Vec<([f64; 3], f32)>,
    pub tnt_primed_sounds: Vec<[f64; 3]>,
    pub creeper_primed_sounds: Vec<[f64; 3]>,
    pub anvil_lands: Vec<(i32, i32, i32)>,
    pub hurt_players: Vec<(i32, PlayerVitals)>,
    pub relight_chunks: Vec<ChunkPos>,
}

#[derive(Debug, Default)]
struct AutomationTracker {
    pistons: HashSet<(i32, i32, i32)>,
    observers: HashMap<(i32, i32, i32), (u32, u64)>, // (last_watched_state, pulse_off_tick)
    hoppers: HashSet<(i32, i32, i32)>,
    dispensers: HashSet<(i32, i32, i32)>,
    crafters: HashSet<(i32, i32, i32)>,
    note_blocks: HashSet<(i32, i32, i32)>,
}

#[derive(Debug, Clone)]
pub struct BrewingSyncUpdate {
    pub player_id: i32,
    pub container_id: i32,
    pub state_id: i32,
    pub slots: [ItemStack; 5],
    pub data: [i16; 4],
}

#[derive(Debug, Default)]
pub struct WorldTickOutcome {
    pub moved_mobs: Vec<WorldMob>,
    pub spawned_babies: Vec<WorldMob>,
    pub mob_meta_updates: Vec<(i32, bool, Option<bool>)>,
    pub moved_arrows: Vec<WorldArrow>,
    pub moved_potions: Vec<WorldThrownPotion>,
    pub potion_impacts: Vec<(i32, [f64; 3], bool, u8, i32)>,
    pub pending_clouds: Vec<([f64; 3], u8, i32)>,
    pub cloud_updates: Vec<(i32, f32, bool, i32)>,
    pub applied_effects: Vec<(i32, u32, u8, i32)>,
    pub arrow_hit_mobs: Vec<(WorldMob, f32, bool)>,
    pub moved_xp_orbs: Vec<WorldXpOrb>,
    pub collected_xp_orbs: Vec<(i32, i32)>,
    pub breed_xp_spawns: Vec<([f64; 3], i32)>,
    pub levelup_players: Vec<i32>,
    pub xp_updates: Vec<(i32, PlayerVitals)>,
    pub expired_effects: Vec<(i32, u32)>,
    pub healed_players: Vec<(i32, PlayerVitals)>,
    pub fluid_hurt_players: Vec<(i32, PlayerVitals)>,
    pub metadata_updates: Vec<(i32, bool, bool, bool, bool, bool, i32)>,
    pub zombie_hits: Vec<(ConnectedPlayer, f32)>,
    pub slot_updates: Vec<(i32, usize, ItemStack)>,
    pub crack_updates: Vec<(i32, (i32, i32, i32), u8)>,
    pub furnace_updates: Vec<FurnaceSyncUpdate>,
    pub brewing_updates: Vec<BrewingSyncUpdate>,
    pub picked_up_items: Vec<(i32, i32, u8, PlayerInventory)>,
    pub despawned_items: Vec<i32>,
    pub moved_vehicles: Vec<WorldVehicle>,
    pub detector_updates: Vec<((i32, i32, i32), u32)>,
    pub ejected_players: Vec<(i32, i32)>,
    pub hook_meta_updates: Vec<(i32, Option<i32>, bool)>,
    pub hook_moved: Vec<WorldFishingHook>,
    pub unleashed_mobs: Vec<(i32, [f64; 3])>,
    pub barter_drops: Vec<([f64; 3], u32, u8)>,
    pub spawned_fireballs: Vec<WorldFireball>,
    pub moved_fireballs: Vec<WorldFireball>,
    pub removed_fireballs: Vec<i32>,
    pub boss_bar_progress: Vec<(Uuid, f32)>,
    pub boss_bar_removals: Vec<Uuid>,
    pub beacon_data_updates: Vec<(i32, i32, [i16; 3])>,
    pub moved_eyes: Vec<WorldEyeOfEnder>,
    pub removed_eyes: Vec<(i32, [f64; 3], bool)>,
    pub dragon_moved: Option<(i32, Uuid, [f64; 3], f32, u8)>,
    pub dragon_killed_finalize: Option<DragonFinalizeOutcome>,
    pub crystal_heal_links: Vec<(i32, Option<[i32; 3]>)>,
    pub crystal_removals: Vec<(i32, [f64; 3])>,
    pub moved_pearls: Vec<WorldEnderPearl>,
    pub landed_pearls: Vec<(i32, i32, [f64; 3], PlayerVitals)>,
    pub spawned_shulker_bullets: Vec<WorldShulkerBullet>,
    pub moved_shulker_bullets: Vec<WorldShulkerBullet>,
    pub removed_shulker_bullets: Vec<i32>,
    pub spawned_wind_charges: Vec<WorldWindCharge>,
    pub moved_wind_charges: Vec<WorldWindCharge>,
    pub removed_wind_charges: Vec<i32>,
    pub wind_burst_positions: Vec<[f64; 3]>,
    pub raid_boss_adds: Vec<(Uuid, String, f32)>,
    pub raid_boss_updates: Vec<(Uuid, String, f32)>,
    pub raid_boss_removals: Vec<Uuid>,
    pub spawned_raiders: Vec<WorldMob>,
    pub totem_pops: Vec<(i32, PlayerVitals)>,
    pub hero_awards: Vec<(i32, &'static str)>,
}

/// Thread-safe multi-core procedural Overworld chunk store, zero-copy `Bytes` packet cache,
/// survival player roster, world mobs, 3D arrows, floating item drops, Overworld clock, and Anvil persistence.
pub struct LiveWorld {
    dimension_kind: DimensionKind,
    region_dir: PathBuf,
    seed: u64,
    difficulty: AtomicU8,
    generator: TerrainGenerator,
    nether_generator: NetherGenerator,
    end_generator: EndGenerator,
    chunks: RwLock<HashMap<ChunkPos, WorldChunk>>,
    chunk_packet_cache: RwLock<HashMap<ChunkPos, Bytes>>,
    dirty_chunks: RwLock<HashSet<ChunkPos>>,
    players: RwLock<HashMap<i32, ConnectedPlayer>>,
    mobs: RwLock<HashMap<i32, WorldMob>>,
    vehicles: RwLock<HashMap<i32, WorldVehicle>>,
    arrows: RwLock<HashMap<i32, WorldArrow>>,
    thrown_potions: RwLock<HashMap<i32, WorldThrownPotion>>,
    area_clouds: RwLock<HashMap<i32, WorldAreaEffectCloud>>,
    fishing_hooks: RwLock<HashMap<i32, WorldFishingHook>>,
    item_drops: RwLock<HashMap<i32, WorldItemDrop>>,
    xp_orbs: RwLock<HashMap<i32, WorldXpOrb>>,
    chests: RwLock<HashMap<(i32, i32, i32), ChestBlockEntity>>,
    furnaces: RwLock<HashMap<(i32, i32, i32), FurnaceBlockEntity>>,
    brewing_stands: RwLock<HashMap<(i32, i32, i32), BrewingStandBlockEntity>>,
    beacons: RwLock<HashMap<(i32, i32, i32), BeaconBlockEntity>>,
    conduits: RwLock<HashSet<(i32, i32, i32)>>,
    sculk: RwLock<server_world::deep_dark::SculkSystem>,
    warden_brains: RwLock<HashMap<i32, WardenBrain>>,
    trial_chambers: RwLock<server_world::trial_chamber::TrialChamberSystem>,
    breeze_brains: RwLock<HashMap<i32, BreezeBrain>>,
    wind_charges: RwLock<Vec<WorldWindCharge>>,
    shulker_boxes: RwLock<HashMap<(i32, i32, i32), [ItemStack; 27]>>,
    hoppers: RwLock<HashMap<(i32, i32, i32), HopperBlockEntity>>,
    dispensers: RwLock<HashMap<(i32, i32, i32), [ItemStack; 9]>>,
    crafters: RwLock<HashMap<(i32, i32, i32), [ItemStack; 9]>>,
    jukeboxes: RwLock<HashMap<(i32, i32, i32), u32>>,
    primed_tnts: RwLock<HashMap<i32, PrimedTnt>>,
    falling_blocks: RwLock<HashMap<i32, FallingBlockEntity>>,
    armor_stands: RwLock<HashMap<i32, ArmorStandEntity>>,
    creeper_fuses: RwLock<HashMap<i32, u16>>,
    pending_gravity_checks: std::sync::Mutex<HashSet<(i32, i32, i32)>>,
    automation: std::sync::Mutex<AutomationTracker>,
    fireballs: RwLock<Vec<WorldFireball>>,
    eyes_of_ender: RwLock<Vec<WorldEyeOfEnder>>,
    ender_pearls: RwLock<Vec<WorldEnderPearl>>,
    shulker_bullets: RwLock<Vec<WorldShulkerBullet>>,
    dragon_fight: RwLock<Option<EnderDragonFight>>,
    villagers: RwLock<HashMap<i32, VillagerState>>,
    active_raid: RwLock<Option<ActiveRaid>>,
    mount_chests: RwLock<HashMap<i32, [ItemStack; 15]>>,
    fluid_queue: std::sync::Mutex<FluidTickQueue>,
    redstone: std::sync::Mutex<RedstoneEngine>,
    raining: AtomicBool,
    game_time: AtomicI64,
    day_time: AtomicI64,
    broadcast_tx: broadcast::Sender<BroadcastEvent>,
    direct_senders: RwLock<HashMap<i32, mpsc::Sender<DirectEvent>>>,
    player_view_radii: RwLock<HashMap<i32, i32>>,
}

impl LiveWorld {
    pub fn load_or_generate(
        region_dir: PathBuf,
        spawn_radius: i32,
        seed: u64,
        difficulty: Difficulty,
    ) -> Result<Self> {
        Self::load_or_generate_dimension(
            region_dir,
            spawn_radius,
            seed,
            difficulty,
            DimensionKind::Overworld,
        )
    }

    pub fn load_or_generate_dimension(
        region_dir: PathBuf,
        spawn_radius: i32,
        seed: u64,
        difficulty: Difficulty,
        dimension_kind: DimensionKind,
    ) -> Result<Self> {
        std::fs::create_dir_all(&region_dir)
            .with_context(|| format!("create region dir {}", region_dir.display()))?;

        let generator = TerrainGenerator::new(seed);
        let nether_generator = NetherGenerator::new(seed);
        let end_generator = EndGenerator::new(seed);
        let min_y = dimension_kind.min_y();
        let section_count = dimension_kind.section_count();
        let has_skylight = dimension_kind.has_skylight();
        let mut region_cache: HashMap<(i32, i32), AnvilRegion> = HashMap::new();
        let mut disk_chunks: Vec<WorldChunk> = Vec::new();
        let mut loaded_bes = crate::be_persistence::LoadedBlockEntities::default();
        let mut missing_coords: Vec<ChunkPos> = Vec::new();

        for cz in -spawn_radius..=spawn_radius {
            for cx in -spawn_radius..=spawn_radius {
                let pos = ChunkPos { x: cx, z: cz };
                let rcoords = region_coords(pos);
                if let std::collections::hash_map::Entry::Vacant(e) = region_cache.entry(rcoords) {
                    let path = region_file_path(&region_dir, rcoords.0, rcoords.1);
                    let reg = AnvilRegion::load_or_create(&path)?;
                    e.insert(reg);
                }
                let reg = &region_cache[&rcoords];
                if let Some((saved, bes)) =
                    reg.get_chunk_with_block_entities(pos, min_y, section_count, has_skylight)?
                {
                    disk_chunks.push(saved);
                    loaded_bes.hydrate_from_tags(&bes);
                } else {
                    missing_coords.push(pos);
                }
            }
        }

        let loaded_from_disk = disk_chunks.len();
        let generated_count = missing_coords.len();

        let encoded_disk: Vec<(ChunkPos, WorldChunk, Vec<u8>)> = disk_chunks
            .into_par_iter()
            .map(|chunk| {
                let pos = chunk.pos;
                let pkt = chunk.encode_level_chunk_with_light(false);
                (pos, chunk, pkt)
            })
            .collect();

        let encoded_generated = match dimension_kind {
            DimensionKind::Overworld => {
                generator.generate_and_encode_batch_parallel(&missing_coords)
            }
            DimensionKind::Nether => {
                nether_generator.generate_and_encode_batch_parallel(&missing_coords)
            }
            DimensionKind::End => end_generator.generate_and_encode_batch_parallel(&missing_coords),
        };

        let total_cap = encoded_disk.len() + encoded_generated.len();
        let mut chunks = HashMap::with_capacity(total_cap);
        let mut packet_cache = HashMap::with_capacity(total_cap);

        for (pos, chunk, pkt) in encoded_disk.into_iter().chain(encoded_generated) {
            packet_cache.insert(pos, Bytes::from(pkt));
            chunks.insert(pos, chunk);
        }

        // Seed starter mobs in Overworld & Endermen + Ender Dragon fight in The End.
        let mut initial_mobs = HashMap::new();
        let mut initial_villagers = HashMap::new();
        let mut dragon_fight = None;
        if dimension_kind == DimensionKind::Overworld {
            let starter_spawns = [
                (1, MobKind::Pig, 16, 8),
                (2, MobKind::Cow, -4, 14),
                (3, MobKind::Sheep, 12, -6),
                (4, MobKind::Chicken, -8, -4),
                (5, MobKind::Zombie, 24, 20),
                (6, MobKind::Skeleton, -20, 22),
                (7, MobKind::Spider, 26, -16),
                (8, MobKind::Creeper, -22, -18),
                (9, MobKind::Horse, 10, 6),
                (10, MobKind::Donkey, -10, 8),
                (11, MobKind::Villager, 6, -4),
                (12, MobKind::Villager, -6, -6),
                (13, MobKind::Villager, 10, -10),
                (14, MobKind::IronGolem, 2, -8),
                (15, MobKind::WanderingTrader, -12, -2),
            ];
            for (id, kind, wx, wz) in starter_spawns {
                let sy = (generator.surface_height(wx, wz) + 1) as f64;
                initial_mobs.insert(
                    id,
                    WorldMob::new(id, kind, [wx as f64 + 0.5, sy, wz as f64 + 0.5]),
                );
                if kind == MobKind::Villager {
                    let prof = match id {
                        11 => solara_data::VillagerProfession::Farmer,
                        12 => solara_data::VillagerProfession::Librarian,
                        _ => solara_data::VillagerProfession::Weaponsmith,
                    };
                    initial_villagers.insert(
                        id,
                        VillagerState::new(
                            prof,
                            solara_data::VillagerType::Plains,
                            seed ^ id as u64,
                        ),
                    );
                } else if kind == MobKind::WanderingTrader {
                    initial_villagers.insert(id, VillagerState::new_wandering_trader(seed));
                }
            }
        } else if dimension_kind == DimensionKind::End {
            let enderman_spots = [(14, 10), (-16, 8), (12, -18), (-14, -14), (24, -4)];
            for (idx, (wx, wz)) in enderman_spots.into_iter().enumerate() {
                let id = 200 + idx as i32;
                let sy = (end_generator.surface_height(wx, wz) + 1) as f64;
                initial_mobs.insert(
                    id,
                    WorldMob::new(
                        id,
                        MobKind::Enderman,
                        [wx as f64 + 0.5, sy, wz as f64 + 0.5],
                    ),
                );
            }
            let crystal_positions = end_crystal_spawn_positions();
            let crystals: Vec<(i32, [f64; 3])> = crystal_positions
                .into_iter()
                .enumerate()
                .map(|(i, pos)| (880_000 + i as i32, pos))
                .collect();
            dragon_fight = Some(EnderDragonFight::new(879_999, crystals));
        }

        info!(
            dimension = ?dimension_kind,
            worker_threads = worker_threads(),
            generated_chunks = generated_count,
            loaded_from_disk,
            spawned_mobs = initial_mobs.len(),
            "multi-core spawn world initialization complete"
        );

        let (broadcast_tx, _) = broadcast::channel(4096);
        Ok(Self {
            dimension_kind,
            region_dir,
            seed,
            difficulty: AtomicU8::new(difficulty as u8),
            generator,
            nether_generator,
            end_generator,
            chunks: RwLock::new(chunks),
            chunk_packet_cache: RwLock::new(packet_cache),
            dirty_chunks: RwLock::new(HashSet::new()),
            players: RwLock::new(HashMap::new()),
            mobs: RwLock::new(initial_mobs),
            vehicles: RwLock::new(HashMap::new()),
            arrows: RwLock::new(HashMap::new()),
            thrown_potions: RwLock::new(HashMap::new()),
            area_clouds: RwLock::new(HashMap::new()),
            fishing_hooks: RwLock::new(HashMap::new()),
            item_drops: RwLock::new(HashMap::new()),
            xp_orbs: RwLock::new(HashMap::new()),
            chests: RwLock::new(loaded_bes.chests),
            furnaces: RwLock::new(loaded_bes.furnaces),
            brewing_stands: RwLock::new(loaded_bes.brewing_stands),
            beacons: RwLock::new(loaded_bes.beacons),
            conduits: RwLock::new(HashSet::new()),
            sculk: RwLock::new(server_world::deep_dark::SculkSystem::default()),
            warden_brains: RwLock::new(HashMap::new()),
            trial_chambers: RwLock::new(server_world::trial_chamber::TrialChamberSystem::default()),
            breeze_brains: RwLock::new(HashMap::new()),
            wind_charges: RwLock::new(Vec::new()),
            shulker_boxes: RwLock::new(loaded_bes.shulker_boxes),
            hoppers: RwLock::new(loaded_bes.hoppers),
            dispensers: RwLock::new(loaded_bes.dispensers),
            crafters: RwLock::new(loaded_bes.crafters),
            jukeboxes: RwLock::new(loaded_bes.jukeboxes),
            primed_tnts: RwLock::new(HashMap::new()),
            falling_blocks: RwLock::new(HashMap::new()),
            armor_stands: RwLock::new(HashMap::new()),
            creeper_fuses: RwLock::new(HashMap::new()),
            pending_gravity_checks: std::sync::Mutex::new(HashSet::new()),
            automation: std::sync::Mutex::new(AutomationTracker::default()),
            fireballs: RwLock::new(Vec::new()),
            eyes_of_ender: RwLock::new(Vec::new()),
            ender_pearls: RwLock::new(Vec::new()),
            shulker_bullets: RwLock::new(Vec::new()),
            dragon_fight: RwLock::new(dragon_fight),
            villagers: RwLock::new(initial_villagers),
            active_raid: RwLock::new(None),
            mount_chests: RwLock::new(HashMap::new()),
            fluid_queue: std::sync::Mutex::new(FluidTickQueue::new()),
            redstone: std::sync::Mutex::new(RedstoneEngine::new()),
            raining: AtomicBool::new(false),
            game_time: AtomicI64::new(0),
            day_time: AtomicI64::new(1000),
            broadcast_tx,
            direct_senders: RwLock::new(HashMap::new()),
            player_view_radii: RwLock::new(HashMap::new()),
        })
    }

    pub fn dimension_kind(&self) -> DimensionKind {
        self.dimension_kind
    }

    pub fn is_nether(&self) -> bool {
        self.dimension_kind == DimensionKind::Nether
    }

    pub fn is_end(&self) -> bool {
        self.dimension_kind == DimensionKind::End
    }

    pub fn safe_spawn_pos(&self) -> [f64; 3] {
        match self.dimension_kind {
            DimensionKind::Overworld => {
                [8.5, (self.generator.surface_height(8, 8) + 1) as f64, 8.5]
            }
            DimensionKind::Nether => self.nether_generator.safe_origin_spawn(),
            DimensionKind::End => self.end_generator.safe_origin_spawn(),
        }
    }

    /// World block center of the Overworld Stronghold End Portal room.
    pub fn stronghold_target(&self) -> [f64; 3] {
        let (x, y, z) = stronghold_portal_pos(self.seed);
        [x as f64 + 0.5, y as f64, z as f64 + 0.5]
    }

    /// Spawns a floating Eye of Ender homing toward this world's Stronghold.
    pub fn spawn_eye_of_ender(
        &self,
        entity_id: i32,
        origin: [f64; 3],
        survives: bool,
    ) -> WorldEyeOfEnder {
        let eye = WorldEyeOfEnder::new(entity_id, origin, self.stronghold_target(), survives);
        self.eyes_of_ender
            .write()
            .expect("eyes_of_ender lock")
            .push(eye.clone());
        eye
    }

    /// Spawns a thrown Ender Pearl projectile.
    pub fn spawn_ender_pearl(
        &self,
        entity_id: i32,
        owner_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
    ) -> WorldEnderPearl {
        let pearl =
            WorldEnderPearl::from_aim(entity_id, owner_entity_id, eye_pos, yaw_deg, pitch_deg);
        self.ender_pearls
            .write()
            .expect("ender_pearls lock")
            .push(pearl.clone());
        pearl
    }

    /// Ensures the Outer End arrival platform near `OUTER_END_ARRIVAL_POS` exists.
    pub fn outer_end_arrival_pos(&self) -> [f64; 3] {
        OUTER_END_ARRIVAL_POS
    }

    /// Ensures the obsidian arrival platform at `(100, 48, 0)` is intact in The End.
    pub fn ensure_end_spawn_platform(&self) {
        if !self.is_end() {
            return;
        }
        for (x, y, z, st) in build_obsidian_spawn_platform_ops() {
            self.set_block(x, y, z, st);
        }
    }

    /// Snapshots `(entity_id, uuid, pos, yaw_deg, phase_byte, health_frac)` of the living Ender Dragon.
    pub fn snapshot_dragon(&self) -> Option<(i32, Uuid, [f64; 3], f32, u8, f32)> {
        let guard = self.dragon_fight.read().expect("dragon_fight lock");
        let f = guard.as_ref()?;
        f.alive.then_some((
            f.dragon_entity_id,
            f.dragon_uuid,
            f.position,
            f.yaw_deg,
            f.phase.as_u8(),
            f.health_fraction(),
        ))
    }

    /// Snapshots all alive End Crystals in The End.
    pub fn snapshot_end_crystals(&self) -> Vec<EndCrystal> {
        let guard = self.dragon_fight.read().expect("dragon_fight lock");
        guard
            .as_ref()
            .map(|f| f.crystals.iter().filter(|c| c.alive).cloned().collect())
            .unwrap_or_default()
    }

    /// Places a new End Crystal (e.g. player right-clicking obsidian/bedrock with `end_crystal`).
    pub fn spawn_end_crystal(&self, entity_id: i32, pos: [f64; 3]) -> Option<EndCrystal> {
        let mut guard = self.dragon_fight.write().expect("dragon_fight lock");
        let f = guard.as_mut()?;
        let c = EndCrystal::new(entity_id, pos, false);
        f.crystals.push(c.clone());
        Some(c)
    }

    /// Damages the Ender Dragon if `target_eid` matches. Returns `(applied, entered_dying, dragon_uuid, health_frac)`.
    pub fn attack_dragon(
        &self,
        target_eid: i32,
        amount: f32,
        is_arrow: bool,
    ) -> Option<(f32, bool, Uuid, f32)> {
        let mut guard = self.dragon_fight.write().expect("dragon_fight lock");
        let f = guard.as_mut()?;
        if f.dragon_entity_id != target_eid {
            return None;
        }
        let (applied, entered_dying) = f.damage_dragon(amount, is_arrow)?;
        Some((applied, entered_dying, f.dragon_uuid, f.health_fraction()))
    }

    /// Destroys an End Crystal if `target_eid` matches, returning `(crystal_pos, backlash_damage, dragon_uuid, health_frac)`.
    pub fn destroy_end_crystal(&self, target_eid: i32) -> Option<([f64; 3], f32, Uuid, f32)> {
        let mut guard = self.dragon_fight.write().expect("dragon_fight lock");
        let f = guard.as_mut()?;
        let (cpos, backlash) = f.destroy_crystal(target_eid)?;
        Some((cpos, backlash, f.dragon_uuid, f.health_fraction()))
    }

    /// Searches for an existing lit `nether_portal` block within Vanilla search radius around
    /// `target`, or builds a safe 4x5 obsidian portal platform if none is found.
    pub fn find_or_create_portal(&self, target: [i32; 3]) -> ([f64; 3], Vec<ChunkPos>) {
        let is_nether = self.is_nether();
        let search_r = if is_nether {
            NETHER_SEARCH_RADIUS
        } else {
            OVERWORLD_SEARCH_RADIUS.min(24)
        };
        let min_y = if is_nether { 32 } else { -56 };
        let max_y = if is_nether { 116 } else { 180 };

        let mut best: Option<(i32, [i32; 3])> = None;
        for dx in -search_r..=search_r {
            for dz in -search_r..=search_r {
                let x = target[0] + dx;
                let z = target[2] + dz;
                let cpos = ChunkPos {
                    x: x.div_euclid(16),
                    z: z.div_euclid(16),
                };
                if !self.chunks.read().expect("chunks lock").contains_key(&cpos) {
                    continue;
                }
                for y in min_y..=max_y {
                    if is_nether_portal(self.get_block(x, y, z)) {
                        let d2 = dx * dx + dz * dz + (y - target[1]).abs();
                        if best.is_none_or(|(bd, _)| d2 < bd) {
                            best = Some((d2, [x, y, z]));
                        }
                    }
                }
            }
        }
        if let Some((_, [px, py, pz])) = best {
            let mut floor_y = py;
            while floor_y > min_y && is_nether_portal(self.get_block(px, floor_y - 1, pz)) {
                floor_y -= 1;
            }
            return ([px as f64 + 0.5, floor_y as f64, pz as f64 + 0.5], vec![]);
        }

        // Build a safe 4x5 lit obsidian portal at the destination.
        let base_y = if is_nether {
            self.nether_generator
                .floor_height(target[0], target[2])
                .clamp(38, 108)
        } else {
            self.generator
                .surface_height(target[0], target[2])
                .clamp(-56, 120)
        };
        let ops = build_safe_portal_ops([target[0], base_y, target[2]], PortalAxis::X);
        let mut dirty = HashSet::new();
        for (x, y, z, st) in ops {
            if self.set_block(x, y, z, st) {
                dirty.insert(ChunkPos {
                    x: x.div_euclid(16),
                    z: z.div_euclid(16),
                });
            }
        }
        let mut relight: Vec<ChunkPos> = dirty.into_iter().collect();
        for &cpos in &relight {
            let _ = self.reencode_chunk_packet(cpos);
        }
        relight.sort_by_key(|c| (c.x, c.z));
        (
            [
                target[0] as f64 + 0.5,
                (base_y + 1) as f64,
                target[2] as f64 + 0.5,
            ],
            relight,
        )
    }

    pub fn subscribe(&self) -> broadcast::Receiver<BroadcastEvent> {
        self.broadcast_tx.subscribe()
    }

    pub fn register_direct_channel(
        &self,
        entity_id: i32,
        view_radius_chunks: i32,
    ) -> mpsc::Receiver<DirectEvent> {
        let (tx, rx) = mpsc::channel(DIRECT_CHANNEL_CAPACITY);
        self.direct_senders
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(entity_id, tx);
        self.player_view_radii
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(entity_id, view_radius_chunks.max(2));
        rx
    }

    pub fn unregister_direct_channel(&self, entity_id: i32) {
        self.direct_senders
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&entity_id);
        self.player_view_radii
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&entity_id);
    }

    fn send_direct_event(&self, target_entity_id: i32, event: DirectEvent) {
        let tx = self
            .direct_senders
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&target_entity_id)
            .cloned();
        if let Some(tx) = tx {
            match tx.try_send(event) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(_)) => {
                    tracing::debug!(
                        entity_id = target_entity_id,
                        "direct player channel full; dropping packet to avoid blocking tick"
                    );
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    self.unregister_direct_channel(target_entity_id);
                }
            }
        }
    }

    fn dispatch_to_recipients(&self, recipients: Vec<i32>, packet_id: i32, payload: Bytes) {
        if recipients.is_empty() {
            return;
        }
        let mut closed = Vec::new();
        {
            let sguard = self
                .direct_senders
                .read()
                .unwrap_or_else(|e| e.into_inner());
            for eid in recipients {
                if let Some(tx) = sguard.get(&eid) {
                    match tx.try_send(DirectEvent::Packet {
                        packet_id,
                        payload: payload.clone(),
                    }) {
                        Ok(()) | Err(mpsc::error::TrySendError::Full(_)) => {}
                        Err(mpsc::error::TrySendError::Closed(_)) => closed.push(eid),
                    }
                }
            }
        }
        for eid in closed {
            self.unregister_direct_channel(eid);
        }
    }

    /// Sends a packet via per-player direct channels to players within their view radius of `cpos`.
    pub fn broadcast_chunk(&self, cpos: ChunkPos, packet_id: i32, payload: impl Into<Bytes>) {
        let payload = payload.into();
        let recipients: Vec<i32> = {
            let pguard = self.players.read().unwrap_or_else(|e| e.into_inner());
            let vguard = self
                .player_view_radii
                .read()
                .unwrap_or_else(|e| e.into_inner());
            pguard
                .values()
                .filter_map(|p| {
                    let pcx = (p.position[0].floor() as i32).div_euclid(16);
                    let pcz = (p.position[2].floor() as i32).div_euclid(16);
                    let vr = vguard
                        .get(&p.entity_id)
                        .copied()
                        .unwrap_or(DEFAULT_VIEW_RADIUS_CHUNKS);
                    ((pcx - cpos.x).abs().max((pcz - cpos.z).abs()) <= vr).then_some(p.entity_id)
                })
                .collect()
        };
        self.dispatch_to_recipients(recipients, packet_id, payload);
    }

    /// Sends a block-anchored packet to players within view radius of chunk containing `(bx, bz)`.
    #[inline]
    pub fn broadcast_block_chunk(
        &self,
        bx: i32,
        bz: i32,
        packet_id: i32,
        payload: impl Into<Bytes>,
    ) {
        self.broadcast_chunk(
            ChunkPos {
                x: bx.div_euclid(16),
                z: bz.div_euclid(16),
            },
            packet_id,
            payload,
        );
    }

    /// Sends a packet via per-player direct channels to players within their view radius of `cpos`,
    /// excluding `exclude_entity_id`.
    pub fn broadcast_chunk_others(
        &self,
        cpos: ChunkPos,
        exclude_entity_id: i32,
        packet_id: i32,
        payload: impl Into<Bytes>,
    ) {
        let payload = payload.into();
        let recipients: Vec<i32> = {
            let pguard = self.players.read().unwrap_or_else(|e| e.into_inner());
            let vguard = self
                .player_view_radii
                .read()
                .unwrap_or_else(|e| e.into_inner());
            pguard
                .values()
                .filter_map(|p| {
                    if p.entity_id == exclude_entity_id {
                        return None;
                    }
                    let pcx = (p.position[0].floor() as i32).div_euclid(16);
                    let pcz = (p.position[2].floor() as i32).div_euclid(16);
                    let vr = vguard
                        .get(&p.entity_id)
                        .copied()
                        .unwrap_or(DEFAULT_VIEW_RADIUS_CHUNKS);
                    ((pcx - cpos.x).abs().max((pcz - cpos.z).abs()) <= vr).then_some(p.entity_id)
                })
                .collect()
        };
        self.dispatch_to_recipients(recipients, packet_id, payload);
    }

    /// Sends a packet via per-player direct channels to players within `radius_chunks` of `(x, z)`
    /// (Chebyshev chunk distance), optionally excluding `exclude_entity_id`.
    pub fn broadcast_near(
        &self,
        x: f64,
        z: f64,
        radius_chunks: i32,
        exclude_entity_id: Option<i32>,
        packet_id: i32,
        payload: impl Into<Bytes>,
    ) {
        let payload = payload.into();
        let cx = (x.floor() as i32).div_euclid(16);
        let cz = (z.floor() as i32).div_euclid(16);
        let rad = radius_chunks.max(0);
        let recipients: Vec<i32> = {
            let pguard = self.players.read().unwrap_or_else(|e| e.into_inner());
            pguard
                .values()
                .filter_map(|p| {
                    if exclude_entity_id == Some(p.entity_id) {
                        return None;
                    }
                    let pcx = (p.position[0].floor() as i32).div_euclid(16);
                    let pcz = (p.position[2].floor() as i32).div_euclid(16);
                    ((pcx - cx).abs().max((pcz - cz).abs()) <= rad).then_some(p.entity_id)
                })
                .collect()
        };
        self.dispatch_to_recipients(recipients, packet_id, payload);
    }

    /// Looks up the current position of any tracked entity in this world.
    pub fn entity_pos(&self, entity_id: i32) -> Option<[f64; 3]> {
        if let Some(p) = self
            .players
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
        {
            return Some(p.position);
        }
        if let Some(m) = self
            .mobs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
        {
            return Some(m.position);
        }
        if let Some(v) = self
            .vehicles
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
        {
            return Some(v.position);
        }
        if let Some(a) = self
            .armor_stands
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
        {
            return Some(a.position);
        }
        if let Some(d) = self
            .item_drops
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
        {
            return Some(d.position);
        }
        if let Some(o) = self
            .xp_orbs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
        {
            return Some(o.position);
        }
        if let Some(arr) = self
            .arrows
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
        {
            return Some(arr.position);
        }
        if let Some(h) = self
            .fishing_hooks
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
        {
            return Some(h.position);
        }
        if let Some(c) = self
            .area_clouds
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
        {
            return Some(c.position);
        }
        if let Some(t) = self
            .primed_tnts
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
        {
            return Some(t.position);
        }
        if let Some(fb) = self
            .falling_blocks
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
        {
            return Some(fb.position);
        }
        if let Some(fight) = self
            .dragon_fight
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            if fight.dragon_entity_id == entity_id {
                return Some(fight.position);
            }
            if let Some(c) = fight.crystals.iter().find(|c| c.entity_id == entity_id) {
                return Some(c.position);
            }
        }
        None
    }

    /// Returns `(position, max_reach)` for melee attack reach validation (dragon gets `16.0`).
    pub fn attack_target_pos_and_reach(&self, target_id: i32) -> Option<([f64; 3], f64)> {
        if let Some(fight) = self
            .dragon_fight
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            && fight.dragon_entity_id == target_id
        {
            return Some((fight.position, 16.0));
        }
        self.entity_pos(target_id).map(|pos| (pos, 6.5))
    }

    /// Sends a packet near an entity using its current position (within `radius_chunks`).
    pub fn broadcast_near_entity(
        &self,
        entity_id: i32,
        radius_chunks: i32,
        exclude_entity_id: Option<i32>,
        packet_id: i32,
        payload: impl Into<Bytes>,
    ) {
        if let Some(pos) = self.entity_pos(entity_id) {
            self.broadcast_near(
                pos[0],
                pos[2],
                radius_chunks,
                exclude_entity_id,
                packet_id,
                payload,
            );
        }
    }

    /// Sends a packet to players within view radius of `entity_id`'s chunk.
    pub fn broadcast_entity_chunk(
        &self,
        entity_id: i32,
        exclude_entity_id: Option<i32>,
        packet_id: i32,
        payload: impl Into<Bytes>,
    ) {
        if let Some(pos) = self.entity_pos(entity_id) {
            let cpos = ChunkPos {
                x: (pos[0].floor() as i32).div_euclid(16),
                z: (pos[2].floor() as i32).div_euclid(16),
            };
            if let Some(excl) = exclude_entity_id {
                self.broadcast_chunk_others(cpos, excl, packet_id, payload);
            } else {
                self.broadcast_chunk(cpos, packet_id, payload);
            }
        }
    }

    pub fn send_portal_transfer(
        &self,
        target_entity_id: i32,
        dest_key: &'static str,
        dest_pos: [f64; 3],
    ) {
        self.send_direct_event(
            target_entity_id,
            DirectEvent::PortalTransfer { dest_key, dest_pos },
        );
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn difficulty(&self) -> Difficulty {
        Difficulty::from_u8(self.difficulty.load(Ordering::Relaxed)).unwrap_or(Difficulty::Normal)
    }

    pub fn set_difficulty(&self, difficulty: Difficulty) {
        self.difficulty.store(difficulty as u8, Ordering::Relaxed);
    }

    pub fn find_player_by_name(&self, username: &str) -> Option<(i32, String, [f64; 3], GameMode)> {
        let lower = username.to_ascii_lowercase();
        let guard = self.players.read().unwrap_or_else(|e| e.into_inner());
        guard
            .values()
            .find(|p| p.username.to_ascii_lowercase() == lower)
            .map(|p| (p.entity_id, p.username.clone(), p.position, p.game_mode))
    }

    pub fn send_to_player(&self, target_entity_id: i32, packet_id: i32, payload: impl Into<Bytes>) {
        self.send_direct(target_entity_id, packet_id, payload);
    }

    pub fn broadcast_all(&self, packet_id: i32, payload: impl Into<Bytes>) {
        let _ = self.broadcast_tx.send(BroadcastEvent::Packet {
            exclude_entity_id: None,
            packet_id,
            payload: payload.into(),
        });
    }

    pub fn broadcast_others(
        &self,
        sender_entity_id: i32,
        packet_id: i32,
        payload: impl Into<Bytes>,
    ) {
        let _ = self.broadcast_tx.send(BroadcastEvent::Packet {
            exclude_entity_id: Some(sender_entity_id),
            packet_id,
            payload: payload.into(),
        });
    }

    pub fn send_direct(&self, target_entity_id: i32, packet_id: i32, payload: impl Into<Bytes>) {
        self.send_direct_event(
            target_entity_id,
            DirectEvent::Packet {
                packet_id,
                payload: payload.into(),
            },
        );
    }

    pub fn kick_player(&self, username: &str, reason: impl Into<String>) {
        let Some((target_entity_id, _, _, _)) = self.find_player_by_name(username) else {
            return;
        };
        self.send_direct_event(
            target_entity_id,
            DirectEvent::Kick {
                reason: reason.into(),
            },
        );
    }

    pub fn clock_snapshot(&self) -> (i64, i64) {
        (
            self.game_time.load(Ordering::Relaxed),
            self.day_time.load(Ordering::Relaxed),
        )
    }

    pub fn advance_world_clock(&self) -> (i64, i64) {
        let gt = self.game_time.fetch_add(1, Ordering::Relaxed) + 1;
        let prev_day = self.day_time.load(Ordering::Relaxed);
        let next_day = (prev_day + 1).rem_euclid(24_000);
        self.day_time.store(next_day, Ordering::Relaxed);
        (gt, next_day)
    }

    pub fn set_day_time(&self, day_ticks: i64) -> (i64, i64) {
        let normalized = day_ticks.rem_euclid(24_000);
        self.day_time.store(normalized, Ordering::Relaxed);
        (self.game_time.load(Ordering::Relaxed), normalized)
    }

    pub fn is_raining(&self) -> bool {
        self.raining.load(Ordering::Relaxed)
    }

    pub fn set_raining(&self, rain: bool) {
        self.raining.store(rain, Ordering::Relaxed);
    }

    pub fn schedule_fluid_pos(&self, pos: (i32, i32, i32), delay: u64) {
        let gt = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        self.fluid_queue
            .lock()
            .expect("fluid queue lock")
            .schedule(gt + delay, pos);
    }

    pub fn schedule_fluid_and_neighbors(&self, pos: (i32, i32, i32)) {
        let gt = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        let offsets = [
            (0, 0, 0),
            (-1, 0, 0),
            (1, 0, 0),
            (0, -1, 0),
            (0, 1, 0),
            (0, 0, -1),
            (0, 0, 1),
        ];
        let mut items = Vec::with_capacity(offsets.len());
        for (dx, dy, dz) in offsets {
            let p = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
            let st = self.get_block(p.0, p.1, p.2);
            let delay = if let Some((kind, _)) = fluid_at(st) {
                kind.tick_delay(self.is_nether())
            } else if is_fire(st) {
                FIRE_TICK_DELAY
            } else if server_world::fluids::is_waterlogged(st) {
                server_world::fluids::WATER_TICK_DELAY
            } else {
                continue;
            };
            items.push((gt + delay, p));
        }
        if !items.is_empty() {
            let mut q = self.fluid_queue.lock().expect("fluid queue lock");
            for (t, p) in items {
                q.schedule(t, p);
            }
        }
    }

    /// Processes up to `256` scheduled fluid & fire ticks due at the current world `game_time`.
    pub fn step_fluids(&self, tick_number: u64) -> FluidWorldTickOutcome {
        let mut out = FluidWorldTickOutcome::default();
        let gt = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        let due = {
            let mut q = self.fluid_queue.lock().expect("fluid queue lock");
            q.pop_due(gt, 256)
        };
        if due.is_empty() {
            return out;
        }
        let raining = !self.is_nether() && self.is_raining();
        let mut relight = HashSet::new();
        for (idx, pos) in due.into_iter().enumerate() {
            let seed = tick_number
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(idx as u64)
                ^ ((pos.0 as i64 as u64) << 16)
                ^ (pos.2 as i64 as u64);
            let rain_here = raining && !self.has_opaque_above(pos.0, pos.1, pos.2);
            let step = step_fluid_or_fire_at(pos, self.is_nether(), rain_here, seed, &|x, y, z| {
                self.get_block(x, y, z)
            });
            for (dpos, dst) in step.dropped_blocks {
                out.washed_drops.push((dpos, dst));
            }
            let mut changed_positions = Vec::with_capacity(step.edits.len());
            for (epos, est) in step.edits {
                let prev = self.get_block(epos.0, epos.1, epos.2);
                if prev != est && self.set_block(epos.0, epos.1, epos.2, est) {
                    out.block_changes.push((epos, est));
                    changed_positions.push(epos);
                    if server_world::lighting::block_emission(prev) > 0
                        || server_world::lighting::block_emission(est) > 0
                    {
                        relight.insert(ChunkPos {
                            x: epos.0.div_euclid(16),
                            z: epos.2.div_euclid(16),
                        });
                    }
                }
            }
            for cpos in changed_positions {
                self.schedule_fluid_and_neighbors(cpos);
            }
            for (spos, delay) in step.schedule_ticks {
                self.schedule_fluid_pos(spos, delay);
            }
        }
        out.relight_chunks = relight.into_iter().collect();
        out
    }

    fn has_opaque_above(&self, x: i32, y: i32, z: i32) -> bool {
        for cy in (y + 1)..(y + 16).min(319) {
            if !generated_blocks::is_air_state(self.get_block(x, cy, z)) {
                return true;
            }
        }
        false
    }

    /// Reads Vanilla analog comparator power (`0..=15`) from a container block entity at `pos`.
    pub fn container_comparator_power(&self, pos: (i32, i32, i32)) -> Option<u8> {
        use server_world::redstone::comparator_level_from_slots;
        if let Some(chest) = self.chests.read().expect("chests lock").get(&pos) {
            return Some(comparator_level_from_slots(
                chest
                    .slots
                    .iter()
                    .map(|s| (u32::from(s.count), u32::from(s.max_stack_size()))),
            ));
        }
        if let Some(f) = self.furnaces.read().expect("furnaces lock").get(&pos) {
            return Some(comparator_level_from_slots([
                (
                    u32::from(f.input.count),
                    u32::from(f.input.max_stack_size()),
                ),
                (u32::from(f.fuel.count), u32::from(f.fuel.max_stack_size())),
                (
                    u32::from(f.output.count),
                    u32::from(f.output.max_stack_size()),
                ),
            ]));
        }
        if let Some(b) = self
            .brewing_stands
            .read()
            .expect("brewing_stands lock")
            .get(&pos)
        {
            return Some(comparator_level_from_slots(
                b.items
                    .iter()
                    .map(|s| (u32::from(s.count), u32::from(s.max_stack_size()))),
            ));
        }
        if let Some(sb) = self
            .shulker_boxes
            .read()
            .expect("shulker_boxes lock")
            .get(&pos)
        {
            return Some(comparator_level_from_slots(
                sb.iter()
                    .map(|s| (u32::from(s.count), u32::from(s.max_stack_size()))),
            ));
        }
        if let Some(h) = self.hoppers.read().expect("hoppers lock").get(&pos) {
            return Some(comparator_level_from_slots(
                h.slots
                    .iter()
                    .map(|s| (u32::from(s.count), u32::from(s.max_stack_size()))),
            ));
        }
        if let Some(d) = self.dispensers.read().expect("dispensers lock").get(&pos) {
            return Some(comparator_level_from_slots(
                d.iter()
                    .map(|s| (u32::from(s.count), u32::from(s.max_stack_size()))),
            ));
        }
        if let Some(c) = self.crafters.read().expect("crafters lock").get(&pos) {
            let filled = c.iter().filter(|s| !s.is_empty()).count() as u8;
            return Some(filled);
        }
        if let Some(&disc_id) = self.jukeboxes.read().expect("jukeboxes lock").get(&pos) {
            return Some(((disc_id % 15) as u8).max(1));
        }
        None
    }

    /// Registers a placed/broken block with the redstone tracker and schedules updates around `pos`.
    /// Immediately updates connected `redstone_wire` networks and returns changed wire states.
    pub fn notify_redstone_update(&self, pos: (i32, i32, i32)) -> Vec<((i32, i32, i32), u32)> {
        let now = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        let cur_st = self.get_block(pos.0, pos.1, pos.2);
        let mut wire_seeds = Vec::new();
        for dx in -1i32..=1 {
            for dy in -1i32..=1 {
                for dz in -1i32..=1 {
                    if dx.abs() + dy.abs() + dz.abs() > 2 {
                        continue;
                    }
                    let p = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
                    if is_redstone_wire(self.get_block(p.0, p.1, p.2)) {
                        wire_seeds.push(p);
                    }
                }
            }
        }
        let cmp_snapshot = {
            let mut auto = self.automation.lock().expect("automation lock");
            for dx in -1i32..=1 {
                for dy in -1i32..=1 {
                    for dz in -1i32..=1 {
                        let p = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
                        let st = self.get_block(p.0, p.1, p.2);
                        if is_piston(st) {
                            auto.pistons.insert(p);
                        } else {
                            auto.pistons.remove(&p);
                        }
                        if is_observer(st) {
                            auto.observers.entry(p).or_insert_with(|| {
                                let watched = generated_blocks::state_property(st, "facing")
                                    .and_then(Dir6::parse)
                                    .map(|d| d.offset_pos(p))
                                    .map(|wp| self.get_block(wp.0, wp.1, wp.2))
                                    .unwrap_or(0);
                                (watched, 0)
                            });
                        } else {
                            auto.observers.remove(&p);
                        }
                        if is_hopper(st) {
                            auto.hoppers.insert(p);
                        } else {
                            auto.hoppers.remove(&p);
                        }
                        if is_dispenser(st) || is_dropper(st) {
                            auto.dispensers.insert(p);
                        } else {
                            auto.dispensers.remove(&p);
                        }
                        if is_crafter(st) {
                            auto.crafters.insert(p);
                        } else {
                            auto.crafters.remove(&p);
                        }
                        if is_note_block(st) {
                            auto.note_blocks.insert(p);
                        } else {
                            auto.note_blocks.remove(&p);
                        }
                    }
                }
            }
            drop(auto);
            let mut rs = self.redstone.lock().expect("redstone lock");
            rs.register_if_tracked(pos, cur_st);
            rs.schedule_around(pos, now, &|x, y, z| self.get_block(x, y, z));
            rs.comparator_power.clone()
        };
        if wire_seeds.is_empty() {
            return Vec::new();
        }
        let wire_edits = propagate_wire_network(
            &wire_seeds,
            &|x, y, z| self.get_block(x, y, z),
            &cmp_snapshot,
        );
        let mut applied = Vec::with_capacity(wire_edits.len());
        for (epos, est) in wire_edits {
            if self.set_block(epos.0, epos.1, epos.2, est) {
                applied.push((epos, est));
                self.redstone
                    .lock()
                    .expect("redstone lock")
                    .schedule_around(epos, now, &|x, y, z| self.get_block(x, y, z));
            }
        }
        applied
    }

    /// Right-click toggle handler for `lever`, `*_button`, `repeater`, `comparator`, and `daylight_detector`.
    pub fn toggle_redstone_block(
        &self,
        pos: (i32, i32, i32),
        state_id: u32,
    ) -> Option<Vec<server_world::placement::BlockEdit>> {
        let now = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        let is_ne = self.is_nether() || self.is_end();
        let dt = self.day_time.load(Ordering::Relaxed);
        let rain = self.is_raining();
        let sky_fn = |p: (i32, i32, i32)| {
            if self.has_opaque_above(p.0, p.1, p.2) {
                0
            } else {
                15
            }
        };
        let get_fn = |x: i32, y: i32, z: i32| self.get_block(x, y, z);
        let cnt_fn = |p: (i32, i32, i32)| self.container_comparator_power(p);
        let ent_fn = |_: (i32, i32, i32), _: bool| 0;
        let q = RedstoneQuery {
            get_block: &get_fn,
            container_power: &cnt_fn,
            entity_count_on: &ent_fn,
            day_time: dt,
            is_raining: rain,
            is_nether_or_end: is_ne,
            sky_light_at: &sky_fn,
        };
        let (edits, sched) = toggle_redstone_component(pos, state_id, &q)?;
        let mut applied = Vec::new();
        for (epos, est) in edits {
            if self.set_block(epos.0, epos.1, epos.2, est) {
                applied.push((epos, est));
            }
        }
        {
            let mut rs = self.redstone.lock().expect("redstone lock");
            for (spos, delay) in sched {
                rs.schedule(now + delay, spos);
            }
        }
        applied.extend(self.notify_redstone_update(pos));
        Some(applied)
    }

    /// Processes scheduled redstone component ticks, pressure plate entity polling, and daylight sensors.
    pub fn step_redstone(&self, tick_number: u64) -> RedstoneWorldTickOutcome {
        let mut out = RedstoneWorldTickOutcome::default();
        let now = self.game_time.load(Ordering::Relaxed).max(0) as u64;

        // Collect lightweight entity foot positions for pressure plate checks.
        let mut living_feet: HashMap<(i32, i32, i32), u32> = HashMap::new();
        let mut all_feet: HashMap<(i32, i32, i32), u32> = HashMap::new();
        for p in self.players.read().expect("players lock").values() {
            let bp = (
                p.position[0].floor() as i32,
                p.position[1].floor() as i32,
                p.position[2].floor() as i32,
            );
            *living_feet.entry(bp).or_insert(0) += 1;
            *all_feet.entry(bp).or_insert(0) += 1;
        }
        for m in self.mobs.read().expect("mobs lock").values() {
            let bp = (
                m.position[0].floor() as i32,
                m.position[1].floor() as i32,
                m.position[2].floor() as i32,
            );
            *living_feet.entry(bp).or_insert(0) += 1;
            *all_feet.entry(bp).or_insert(0) += 1;
        }
        for d in self.item_drops.read().expect("item_drops lock").values() {
            let bp = (
                d.position[0].floor() as i32,
                d.position[1].floor() as i32,
                d.position[2].floor() as i32,
            );
            *all_feet.entry(bp).or_insert(0) += 1;
        }

        let due = {
            let mut rs = self.redstone.lock().expect("redstone lock");
            // Check tracked pressure plates under entities every 2 ticks.
            if tick_number.is_multiple_of(2) {
                let plate_coords: Vec<(i32, i32, i32)> =
                    rs.active_pressure_plates.iter().copied().collect();
                for ppos in plate_coords {
                    if !is_pressure_plate(self.get_block(ppos.0, ppos.1, ppos.2)) {
                        rs.active_pressure_plates.remove(&ppos);
                        continue;
                    }
                    if all_feet.contains_key(&ppos) {
                        rs.schedule(now, ppos);
                    }
                }
            }
            // Refresh tracked daylight detectors once per second.
            if tick_number.is_multiple_of(20) {
                let det_coords: Vec<(i32, i32, i32)> =
                    rs.active_daylight_detectors.iter().copied().collect();
                for dpos in det_coords {
                    if !is_daylight_detector(self.get_block(dpos.0, dpos.1, dpos.2)) {
                        rs.active_daylight_detectors.remove(&dpos);
                        continue;
                    }
                    rs.schedule(now, dpos);
                }
            }
            rs.pop_due(now, 256)
        };
        if due.is_empty() {
            return out;
        }

        let is_ne = self.is_nether() || self.is_end();
        let dt = self.day_time.load(Ordering::Relaxed);
        let rain = self.is_raining();
        let sky_fn = |p: (i32, i32, i32)| {
            if self.has_opaque_above(p.0, p.1, p.2) {
                0
            } else {
                15
            }
        };
        let get_fn = |x: i32, y: i32, z: i32| self.get_block(x, y, z);
        let cnt_fn = |p: (i32, i32, i32)| self.container_comparator_power(p);
        let ent_fn = |p: (i32, i32, i32), include_items: bool| {
            if include_items {
                all_feet.get(&p).copied().unwrap_or(0)
            } else {
                living_feet.get(&p).copied().unwrap_or(0)
            }
        };
        let q = RedstoneQuery {
            get_block: &get_fn,
            container_power: &cnt_fn,
            entity_count_on: &ent_fn,
            day_time: dt,
            is_raining: rain,
            is_nether_or_end: is_ne,
            sky_light_at: &sky_fn,
        };

        let mut changed_positions = Vec::new();
        let mut relight = HashSet::new();
        for pos in due {
            let (edits, burned_out) = {
                let mut rs = self.redstone.lock().expect("redstone lock");
                rs.step_component_at(pos, now, &q)
            };
            if burned_out {
                out.burnout_torches.push(pos);
            }
            for (epos, est) in edits {
                let prev = self.get_block(epos.0, epos.1, epos.2);
                if self.set_block(epos.0, epos.1, epos.2, est) {
                    if prev != est {
                        out.block_changes.push((epos, est));
                        let prev_open = generated_blocks::state_property(prev, "open");
                        let next_open = generated_blocks::state_property(est, "open");
                        if prev_open != next_open {
                            let bare = server_world::placement::bare_block_name(est);
                            out.door_toggles.push((epos, bare, est));
                        }
                        if server_world::lighting::block_emission(prev)
                            != server_world::lighting::block_emission(est)
                        {
                            relight.insert(ChunkPos {
                                x: epos.0.div_euclid(16),
                                z: epos.2.div_euclid(16),
                            });
                        }
                    }
                    changed_positions.push(epos);
                }
            }
        }
        for cpos in changed_positions {
            for wchg in self.notify_redstone_update(cpos) {
                out.block_changes.push(wchg);
            }
        }
        out.relight_chunks = relight.into_iter().collect();
        out
    }

    /// Attempts to insert a single item into any container block entity at `pos`.
    /// Returns `true` if inserted successfully.
    fn try_insert_one_into_container(&self, pos: (i32, i32, i32), item: ItemStack) -> bool {
        if item.is_empty() {
            return false;
        }
        let one = item.with_count(1);
        let max_s = one.max_stack_size();
        let insert_slice = |slots: &mut [ItemStack]| -> bool {
            for s in slots.iter_mut() {
                if s.item_id == one.item_id
                    && s.damage == one.damage
                    && s.potion_id == one.potion_id
                    && s.count < max_s
                {
                    s.count += 1;
                    return true;
                }
            }
            for s in slots.iter_mut() {
                if s.is_empty() {
                    *s = one;
                    return true;
                }
            }
            false
        };
        let inserted = 'ins: {
            if let Some(c) = self.chests.write().expect("chests lock").get_mut(&pos) {
                break 'ins insert_slice(&mut c.slots);
            }
            if let Some(h) = self.hoppers.write().expect("hoppers lock").get_mut(&pos) {
                break 'ins insert_slice(&mut h.slots);
            }
            if let Some(d) = self
                .dispensers
                .write()
                .expect("dispensers lock")
                .get_mut(&pos)
            {
                break 'ins insert_slice(d);
            }
            if let Some(cr) = self.crafters.write().expect("crafters lock").get_mut(&pos) {
                break 'ins insert_slice(cr);
            }
            if let Some(sb) = self
                .shulker_boxes
                .write()
                .expect("shulker_boxes lock")
                .get_mut(&pos)
            {
                break 'ins insert_slice(sb);
            }
            if let Some(f) = self.furnaces.write().expect("furnaces lock").get_mut(&pos) {
                if f.input.is_empty() {
                    f.input = one;
                    break 'ins true;
                }
                if f.input.item_id == one.item_id && f.input.count < max_s {
                    f.input.count += 1;
                    break 'ins true;
                }
            }
            false
        };
        if inserted {
            self.mark_chunk_dirty_at(pos);
        }
        inserted
    }

    /// Attempts to extract a single item from any container block entity at `pos`.
    fn try_extract_one_from_container(&self, pos: (i32, i32, i32)) -> Option<ItemStack> {
        let take_slice = |slots: &mut [ItemStack]| -> Option<ItemStack> {
            for s in slots.iter_mut() {
                if !s.is_empty() {
                    let one = s.with_count(1);
                    s.count -= 1;
                    if s.count == 0 {
                        *s = ItemStack::EMPTY;
                    }
                    return Some(one);
                }
            }
            None
        };
        let extracted = 'ext: {
            if let Some(c) = self.chests.write().expect("chests lock").get_mut(&pos) {
                break 'ext take_slice(&mut c.slots);
            }
            if let Some(h) = self.hoppers.write().expect("hoppers lock").get_mut(&pos) {
                break 'ext take_slice(&mut h.slots);
            }
            if let Some(d) = self
                .dispensers
                .write()
                .expect("dispensers lock")
                .get_mut(&pos)
            {
                break 'ext take_slice(d);
            }
            if let Some(cr) = self.crafters.write().expect("crafters lock").get_mut(&pos) {
                break 'ext take_slice(cr);
            }
            if let Some(sb) = self
                .shulker_boxes
                .write()
                .expect("shulker_boxes lock")
                .get_mut(&pos)
            {
                break 'ext take_slice(sb);
            }
            if let Some(f) = self.furnaces.write().expect("furnaces lock").get_mut(&pos)
                && !f.output.is_empty()
            {
                let one = f.output.with_count(1);
                f.output.count -= 1;
                if f.output.count == 0 {
                    f.output = ItemStack::EMPTY;
                }
                break 'ext Some(one);
            }
            None
        };
        if extracted.is_some() {
            self.mark_chunk_dirty_at(pos);
        }
        extracted
    }

    /// Tunes a `note_block` (`0..=24 -> 0`), updates its instrument from the block beneath, and returns `(new_state, instrument, note)`.
    pub fn tune_and_play_note_block(
        &self,
        pos: (i32, i32, i32),
        state_id: u32,
    ) -> Option<(u32, &'static str, u8)> {
        if !is_note_block(state_id) {
            return None;
        }
        let cur_note = generated_blocks::state_property(state_id, "note")
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(0);
        let next_note = (cur_note + 1) % 25;
        let below = self.get_block(pos.0, pos.1 - 1, pos.2);
        let inst = note_block_instrument_from_below(below);
        let note_str = [
            "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
            "16", "17", "18", "19", "20", "21", "22", "23", "24",
        ][usize::from(next_note)];
        let ns = generated_blocks::with_state_property(state_id, "instrument", inst)
            .and_then(|s| generated_blocks::with_state_property(s, "note", note_str))?;
        self.set_block(pos.0, pos.1, pos.2, ns);
        self.automation
            .lock()
            .expect("automation lock")
            .note_blocks
            .insert(pos);
        Some((ns, inst, next_note))
    }

    /// Inserts or ejects a music disc from a `jukebox`. Returns `(new_state, Option<inserted_disc_id>, Option<ejected_disc_item>)`.
    pub fn interact_jukebox(
        &self,
        pos: (i32, i32, i32),
        state_id: u32,
        held_item_id: u32,
    ) -> Option<(u32, Option<u32>, Option<ItemStack>)> {
        if !is_jukebox(state_id) {
            return None;
        }
        let mut jguard = self.jukeboxes.write().expect("jukeboxes lock");
        if let Some(prev_disc) = jguard.remove(&pos) {
            drop(jguard);
            self.mark_chunk_dirty_at(pos);
            let ns = generated_blocks::with_state_property(state_id, "has_record", "false")?;
            self.set_block(pos.0, pos.1, pos.2, ns);
            return Some((ns, None, Some(ItemStack::new(prev_disc, 1))));
        }
        let key = solara_data::generated_items::by_id(held_item_id)?.key;
        if !key.starts_with("minecraft:music_disc_") {
            return None;
        }
        jguard.insert(pos, held_item_id);
        drop(jguard);
        self.mark_chunk_dirty_at(pos);
        let ns = generated_blocks::with_state_property(state_id, "has_record", "true")?;
        self.set_block(pos.0, pos.1, pos.2, ns);
        Some((ns, Some(held_item_id), None))
    }

    /// Steps active pistons, observers, hoppers, dispensers, droppers, crafters, and redstone-powered note blocks.
    pub fn step_automation(
        &self,
        next_eid: &std::sync::atomic::AtomicI32,
    ) -> AutomationTickOutcome {
        let mut out = AutomationTickOutcome::default();
        let now = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        let cmp_snapshot = self
            .redstone
            .lock()
            .expect("redstone lock")
            .comparator_power
            .clone();
        let air = generated_blocks::default_state::AIR;
        let mut dirty_notify = Vec::new();

        let (obs_list, piston_list, hopper_list, disp_list, craft_list, note_list) = {
            let auto = self.automation.lock().expect("automation lock");
            (
                auto.observers.keys().copied().collect::<Vec<_>>(),
                auto.pistons.iter().copied().collect::<Vec<_>>(),
                auto.hoppers.iter().copied().collect::<Vec<_>>(),
                auto.dispensers.iter().copied().collect::<Vec<_>>(),
                auto.crafters.iter().copied().collect::<Vec<_>>(),
                auto.note_blocks.iter().copied().collect::<Vec<_>>(),
            )
        };

        // 1. Observers (`1`-redstone-tick pulse on watched block state change)
        for opos in obs_list {
            let ost = self.get_block(opos.0, opos.1, opos.2);
            if !is_observer(ost) {
                self.automation
                    .lock()
                    .expect("automation lock")
                    .observers
                    .remove(&opos);
                continue;
            }
            let Some(facing) =
                generated_blocks::state_property(ost, "facing").and_then(Dir6::parse)
            else {
                continue;
            };
            let wpos = facing.offset_pos(opos);
            let wst = self.get_block(wpos.0, wpos.1, wpos.2);
            let powered = generated_blocks::state_property(ost, "powered") == Some("true");
            let mut turn_on = false;
            let mut turn_off = false;
            {
                let mut auto = self.automation.lock().expect("automation lock");
                if let Some((last_w, off_tick)) = auto.observers.get_mut(&opos) {
                    if *last_w != wst && !powered {
                        *last_w = wst;
                        *off_tick = now + OBSERVER_PULSE_TICKS;
                        turn_on = true;
                    } else if powered && now >= *off_tick {
                        *last_w = wst;
                        turn_off = true;
                    } else {
                        *last_w = wst;
                    }
                }
            }
            if turn_on || turn_off {
                let p_str = if turn_on { "true" } else { "false" };
                if let Some(ns) = generated_blocks::with_state_property(ost, "powered", p_str)
                    && self.set_block(opos.0, opos.1, opos.2, ns)
                {
                    out.block_changes.push((opos, ns));
                    dirty_notify.push(opos);
                }
            }
        }

        // 2. Pistons & Sticky Pistons (12-block solver + slime/honey stickiness)
        for ppos in piston_list {
            let pst = self.get_block(ppos.0, ppos.1, ppos.2);
            if !is_piston(pst) {
                self.automation
                    .lock()
                    .expect("automation lock")
                    .pistons
                    .remove(&ppos);
                continue;
            }
            let Some(facing) =
                generated_blocks::state_property(pst, "facing").and_then(Dir6::parse)
            else {
                continue;
            };
            let extended = generated_blocks::state_property(pst, "extended") == Some("true");
            let want_ext = piston_should_extend(
                ppos,
                facing,
                &|x, y, z| self.get_block(x, y, z),
                &cmp_snapshot,
            );
            if want_ext == extended {
                continue;
            }
            let sticky = is_sticky_piston(pst);
            if let Some(plan) =
                solve_piston_structure(ppos, facing, want_ext, sticky, &|x, y, z| {
                    self.get_block(x, y, z)
                })
            {
                for (dpos, dst) in plan.destroyed {
                    if self.set_block(dpos.0, dpos.1, dpos.2, air) {
                        out.block_changes.push((dpos, air));
                        out.dropped_blocks.push((dpos, dst));
                        dirty_notify.push(dpos);
                    }
                }
                for (from, to, mst) in plan.moved {
                    let _ = self.set_block(from.0, from.1, from.2, air);
                    let _ = self.set_block(to.0, to.1, to.2, mst);
                    out.block_changes.push((from, air));
                    out.block_changes.push((to, mst));
                    dirty_notify.push(from);
                    dirty_notify.push(to);
                }
                for (epos, est) in plan.piston_edits {
                    if self.set_block(epos.0, epos.1, epos.2, est) {
                        out.block_changes.push((epos, est));
                        dirty_notify.push(epos);
                    }
                }
                out.piston_sounds.push((ppos, want_ext));
            }
        }

        // 3. Hoppers (8-tick transfer cooldown, redstone lock, pull/pickup & push)
        for hpos in hopper_list {
            let hst = self.get_block(hpos.0, hpos.1, hpos.2);
            if !is_hopper(hst) {
                self.automation
                    .lock()
                    .expect("automation lock")
                    .hoppers
                    .remove(&hpos);
                continue;
            }
            let powered = server_world::redstone::received_power(
                hpos,
                false,
                &|x, y, z| self.get_block(x, y, z),
                &cmp_snapshot,
            ) > 0;
            let enabled = !powered;
            let cur_en = generated_blocks::state_property(hst, "enabled") != Some("false");
            if cur_en != enabled
                && let Some(ns) = generated_blocks::with_state_property(
                    hst,
                    "enabled",
                    if enabled { "true" } else { "false" },
                )
                && self.set_block(hpos.0, hpos.1, hpos.2, ns)
            {
                out.block_changes.push((hpos, ns));
            }
            if !enabled {
                continue;
            }
            let ready = {
                let mut hguard = self.hoppers.write().expect("hoppers lock");
                let h = hguard.entry(hpos).or_default();
                if h.transfer_cooldown > 0 {
                    h.transfer_cooldown -= 1;
                    drop(hguard);
                    self.mark_chunk_dirty_at(hpos);
                    false
                } else {
                    true
                }
            };
            if !ready {
                continue;
            }
            let mut moved_any = false;
            // Push 1 item toward facing container
            if let Some(facing) =
                generated_blocks::state_property(hst, "facing").and_then(Dir6::parse)
            {
                let target = facing.offset_pos(hpos);
                let cand = {
                    let hguard = self.hoppers.read().expect("hoppers lock");
                    hguard.get(&hpos).and_then(|h| {
                        h.slots
                            .iter()
                            .enumerate()
                            .find(|(_, s)| !s.is_empty())
                            .map(|(i, s)| (i, *s))
                    })
                };
                if let Some((slot_idx, st)) = cand
                    && self.try_insert_one_into_container(target, st)
                {
                    let mut hguard = self.hoppers.write().expect("hoppers lock");
                    if let Some(h) = hguard.get_mut(&hpos) {
                        h.slots[slot_idx].count = h.slots[slot_idx].count.saturating_sub(1);
                        if h.slots[slot_idx].count == 0 {
                            h.slots[slot_idx] = ItemStack::EMPTY;
                        }
                    }
                    moved_any = true;
                    dirty_notify.push(target);
                }
            }
            // Pull 1 item from container directly above
            let above = (hpos.0, hpos.1 + 1, hpos.2);
            if let Some(pulled) = self.try_extract_one_from_container(above) {
                if !self.try_insert_one_into_container(hpos, pulled) {
                    let _ = self.try_insert_one_into_container(above, pulled);
                } else {
                    moved_any = true;
                    dirty_notify.push(above);
                }
            } else {
                // Otherwise pick up 1 floating item drop sitting on top of the hopper
                let picked = {
                    let mut ig = self.item_drops.write().expect("item_drops lock");
                    let found = ig.iter().find_map(|(&eid, d)| {
                        let dx = d.position[0] - (hpos.0 as f64 + 0.5);
                        let dy = d.position[1] - (hpos.1 as f64 + 1.0);
                        let dz = d.position[2] - (hpos.2 as f64 + 0.5);
                        (dx.abs() < 0.65 && dz.abs() < 0.65 && (-0.5..=0.75).contains(&dy))
                            .then_some((eid, ItemStack::new(d.item_id, d.count)))
                    });
                    if let Some((eid, stack)) = found {
                        if self.try_insert_one_into_container(hpos, stack) {
                            if let Some(d) = ig.get_mut(&eid) {
                                d.count = d.count.saturating_sub(1);
                                if d.count == 0 {
                                    ig.remove(&eid);
                                    out.despawned_items.push(eid);
                                }
                            }
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                };
                if picked {
                    moved_any = true;
                }
            }
            if moved_any {
                let mut hguard = self.hoppers.write().expect("hoppers lock");
                hguard.entry(hpos).or_default().transfer_cooldown = HOPPER_TRANSFER_COOLDOWN;
                drop(hguard);
                self.mark_chunk_dirty_at(hpos);
                dirty_notify.push(hpos);
            }
        }

        // 4. Dispensers & Droppers (rising-edge redstone trigger)
        for dpos in disp_list {
            let dst = self.get_block(dpos.0, dpos.1, dpos.2);
            let is_disp = is_dispenser(dst);
            if !is_disp && !is_dropper(dst) {
                self.automation
                    .lock()
                    .expect("automation lock")
                    .dispensers
                    .remove(&dpos);
                continue;
            }
            let powered = server_world::redstone::received_power(
                dpos,
                false,
                &|x, y, z| self.get_block(x, y, z),
                &cmp_snapshot,
            ) > 0;
            let triggered = generated_blocks::state_property(dst, "triggered") == Some("true");
            if powered == triggered {
                continue;
            }
            if let Some(ns) = generated_blocks::with_state_property(
                dst,
                "triggered",
                if powered { "true" } else { "false" },
            ) && self.set_block(dpos.0, dpos.1, dpos.2, ns)
            {
                out.block_changes.push((dpos, ns));
            }
            if !powered {
                continue;
            }
            let Some(facing) =
                generated_blocks::state_property(dst, "facing").and_then(Dir6::parse)
            else {
                continue;
            };
            let picked = {
                let mut dguard = self.dispensers.write().expect("dispensers lock");
                let slots = dguard.entry(dpos).or_insert([ItemStack::EMPTY; 9]);
                slots.iter_mut().find(|s| !s.is_empty()).map(|s| {
                    let one = s.with_count(1);
                    s.count -= 1;
                    if s.count == 0 {
                        *s = ItemStack::EMPTY;
                    }
                    one
                })
            };
            let Some(item) = picked else {
                out.dispenser_sounds.push((dpos, true, false));
                continue;
            };
            self.mark_chunk_dirty_at(dpos);
            let front = facing.offset_pos(dpos);
            let (fdx, fdy, fdz) = facing.offset();
            let spawn_pos = [
                dpos.0 as f64 + 0.5 + fdx as f64 * 0.7,
                dpos.1 as f64 + 0.5 + fdy as f64 * 0.7,
                dpos.2 as f64 + 0.5 + fdz as f64 * 0.7,
            ];
            if !is_disp && self.try_insert_one_into_container(front, item) {
                out.dispenser_sounds.push((dpos, false, false));
                dirty_notify.push(front);
            } else if is_disp
                && (item.item_id == solara_data::generated_items::id::ARROW
                    || item.item_id == solara_data::generated_items::id::TIPPED_ARROW)
            {
                let aid = next_eid.fetch_add(1, Ordering::Relaxed);
                let mut arrow = WorldArrow::from_aim(aid, 0, spawn_pos, 0.0, 0.0);
                arrow.velocity = [fdx as f64 * 1.1, fdy as f64 * 1.1 + 0.1, fdz as f64 * 1.1];
                self.arrows
                    .write()
                    .expect("arrows lock")
                    .insert(aid, arrow.clone());
                out.spawned_arrows.push(arrow);
                out.dispenser_sounds.push((dpos, false, true));
            } else {
                out.spawned_items.push((spawn_pos, item));
                out.dispenser_sounds.push((dpos, false, false));
            }
            dirty_notify.push(dpos);
        }

        // 5. Crafters (rising-edge redstone auto-crafting!)
        for cpos in craft_list {
            let cst = self.get_block(cpos.0, cpos.1, cpos.2);
            if !is_crafter(cst) {
                self.automation
                    .lock()
                    .expect("automation lock")
                    .crafters
                    .remove(&cpos);
                continue;
            }
            let powered = server_world::redstone::received_power(
                cpos,
                false,
                &|x, y, z| self.get_block(x, y, z),
                &cmp_snapshot,
            ) > 0;
            let triggered = generated_blocks::state_property(cst, "triggered") == Some("true");
            if powered == triggered {
                continue;
            }
            if let Some(ns) = generated_blocks::with_state_property(
                cst,
                "triggered",
                if powered { "true" } else { "false" },
            ) && self.set_block(cpos.0, cpos.1, cpos.2, ns)
            {
                out.block_changes.push((cpos, ns));
            }
            if !powered {
                continue;
            }
            let grid = {
                let cguard = self.crafters.read().expect("crafters lock");
                cguard.get(&cpos).copied().unwrap_or([ItemStack::EMPTY; 9])
            };
            if let Some(crafted) = server_inventory::match_crafting_grid(3, &grid) {
                {
                    let mut cguard = self.crafters.write().expect("crafters lock");
                    let slots = cguard.entry(cpos).or_insert([ItemStack::EMPTY; 9]);
                    for s in slots.iter_mut() {
                        if !s.is_empty() {
                            s.count -= 1;
                            if s.count == 0 {
                                *s = ItemStack::EMPTY;
                            }
                        }
                    }
                }
                self.mark_chunk_dirty_at(cpos);
                let facing = crafter_front_dir(cst);
                let front = facing.offset_pos(cpos);
                let mut rem = crafted;
                while rem.count > 0 && self.try_insert_one_into_container(front, rem) {
                    rem.count -= 1;
                }
                if rem.count > 0 {
                    let (fdx, fdy, fdz) = facing.offset();
                    let spawn_pos = [
                        cpos.0 as f64 + 0.5 + fdx as f64 * 0.7,
                        cpos.1 as f64 + 0.5 + fdy as f64 * 0.7,
                        cpos.2 as f64 + 0.5 + fdz as f64 * 0.7,
                    ];
                    out.spawned_items.push((spawn_pos, rem));
                }
                out.crafter_sounds.push((cpos, true));
                dirty_notify.push(cpos);
                dirty_notify.push(front);
            } else {
                out.crafter_sounds.push((cpos, false));
            }
        }

        // 6. Note Blocks (rising-edge redstone playback!)
        for npos in note_list {
            let nst = self.get_block(npos.0, npos.1, npos.2);
            if !is_note_block(nst) {
                self.automation
                    .lock()
                    .expect("automation lock")
                    .note_blocks
                    .remove(&npos);
                continue;
            }
            let powered = server_world::redstone::received_power(
                npos,
                false,
                &|x, y, z| self.get_block(x, y, z),
                &cmp_snapshot,
            ) > 0;
            let was_pow = generated_blocks::state_property(nst, "powered") == Some("true");
            if powered == was_pow {
                continue;
            }
            let below = self.get_block(npos.0, npos.1 - 1, npos.2);
            let inst = note_block_instrument_from_below(below);
            let note = generated_blocks::state_property(nst, "note")
                .and_then(|v| v.parse::<u8>().ok())
                .unwrap_or(0);
            if let Some(ns) = generated_blocks::with_state_property(
                nst,
                "powered",
                if powered { "true" } else { "false" },
            ) && let Some(ns2) = generated_blocks::with_state_property(ns, "instrument", inst)
                && self.set_block(npos.0, npos.1, npos.2, ns2)
            {
                out.block_changes.push((npos, ns2));
            }
            if powered {
                out.note_sounds.push((npos, inst, note));
            }
        }

        for dp in dirty_notify {
            for wchg in self.notify_redstone_update(dp) {
                out.block_changes.push(wchg);
            }
        }
        out
    }

    /// Queues gravity checks for `(x, y..=y+2, z)` so sand/gravel/anvils above broken/exploded cells fall.
    pub fn queue_gravity_around(&self, pos: (i32, i32, i32)) {
        let mut g = self
            .pending_gravity_checks
            .lock()
            .expect("pending_gravity_checks lock");
        for dy in 0..=2 {
            g.insert((pos.0, pos.1 + dy, pos.2));
        }
    }

    /// Spawns a Primed TNT entity at block `pos`, replacing the TNT block with air.
    pub fn prime_tnt(
        &self,
        pos: (i32, i32, i32),
        fuse_ticks: u16,
        next_eid: &std::sync::atomic::AtomicI32,
    ) -> Option<PrimedTnt> {
        let st = self.get_block(pos.0, pos.1, pos.2);
        if server_world::placement::bare_block_name(st) != "tnt" {
            return None;
        }
        let air = generated_blocks::default_state::AIR;
        if !self.set_block(pos.0, pos.1, pos.2, air) {
            return None;
        }
        let eid = next_eid.fetch_add(1, Ordering::Relaxed);
        let tnt = PrimedTnt {
            entity_id: eid,
            uuid: Uuid::new_v4(),
            position: [pos.0 as f64 + 0.5, pos.1 as f64, pos.2 as f64 + 0.5],
            velocity: [0.02, 0.2, 0.02],
            fuse_ticks,
        };
        self.primed_tnts
            .write()
            .expect("primed_tnts lock")
            .insert(eid, tnt.clone());
        self.queue_gravity_around(pos);
        Some(tnt)
    }

    /// Executes a raycasted explosion immediately, updating blocks, chaining TNT, spawning fire,
    /// and damaging nearby Survival players & mobs.
    pub fn execute_explosion(
        &self,
        origin: [f64; 3],
        power: f32,
        spawn_fire: bool,
        seed: u32,
        next_eid: &std::sync::atomic::AtomicI32,
    ) -> PhysicsTickOutcome {
        let mut out = PhysicsTickOutcome::default();
        let air = generated_blocks::default_state::AIR;
        let plan = solve_explosion(origin, power, spawn_fire, seed, &|x, y, z| {
            self.get_block(x, y, z)
        });
        let mut relight = HashSet::new();

        for (bpos, old_st) in plan.destroyed_blocks {
            if self.set_block(bpos.0, bpos.1, bpos.2, air) {
                out.block_changes.push((bpos, air));
                if server_world::lighting::block_emission(old_st) > 0 {
                    relight.insert(ChunkPos {
                        x: bpos.0.div_euclid(16),
                        z: bpos.2.div_euclid(16),
                    });
                }
                if seed
                    .wrapping_add((bpos.0 ^ bpos.2) as u32)
                    .is_multiple_of(3)
                {
                    out.dropped_blocks.push((bpos, old_st));
                }
                self.queue_gravity_around(bpos);
            }
        }
        for tpos in plan.primed_tnts {
            if let Some(tnt) = self.prime_tnt(tpos, CHAIN_TNT_FUSE_TICKS, next_eid) {
                out.block_changes.push((tpos, air));
                out.spawned_entities.push((
                    tnt.entity_id,
                    tnt.uuid,
                    solara_data::generated_entities::id::TNT,
                    tnt.position,
                    0.0,
                ));
                out.tnt_primed_sounds.push(tnt.position);
            }
        }
        if spawn_fire && let Some(fire_st) = generated_blocks::default_state_by_name("fire") {
            for fpos in plan.fire_blocks {
                if generated_blocks::is_air_state(self.get_block(fpos.0, fpos.1, fpos.2))
                    && self.set_block(fpos.0, fpos.1, fpos.2, fire_st)
                {
                    out.block_changes.push((fpos, fire_st));
                    relight.insert(ChunkPos {
                        x: fpos.0.div_euclid(16),
                        z: fpos.2.div_euclid(16),
                    });
                }
            }
        }

        // Damage nearby Survival players
        {
            let mut pguard = self.players.write().expect("players lock");
            for p in pguard.values_mut() {
                if p.game_mode != GameMode::Survival {
                    continue;
                }
                if let Some((dmg, _knock)) = explosion_entity_impact(origin, power, p.position) {
                    let applied = p.vitals.apply_damage(dmg);
                    if applied > 0.0 {
                        out.hurt_players.push((p.entity_id, p.vitals));
                    }
                }
            }
        }
        // Damage nearby mobs
        {
            let mut mguard = self.mobs.write().expect("mobs lock");
            let dead: Vec<i32> = mguard
                .values_mut()
                .filter_map(|m| {
                    let (dmg, _) = explosion_entity_impact(origin, power, m.position)?;
                    m.health -= dmg;
                    (m.health <= 0.0).then_some(m.entity_id)
                })
                .collect();
            for mid in dead {
                mguard.remove(&mid);
                out.removed_entities.push(mid);
            }
        }

        out.explosion_sounds
            .push((origin, (power * 0.5).clamp(1.0, 4.0)));
        out.relight_chunks = relight.into_iter().collect();
        out
    }

    /// Places a new Armor Stand entity at `pos`.
    pub fn place_armor_stand(
        &self,
        pos: [f64; 3],
        yaw_deg: f32,
        next_eid: &std::sync::atomic::AtomicI32,
    ) -> ArmorStandEntity {
        let eid = next_eid.fetch_add(1, Ordering::Relaxed);
        let stand = ArmorStandEntity {
            entity_id: eid,
            uuid: Uuid::new_v4(),
            position: pos,
            yaw_deg,
            armor: [ItemStack::EMPTY; 4],
            mainhand: ItemStack::EMPTY,
            hits: 0,
        };
        self.armor_stands
            .write()
            .expect("armor_stands lock")
            .insert(eid, stand.clone());
        stand
    }

    /// Swaps an armor piece or hand item onto an existing Armor Stand.
    pub fn interact_armor_stand(
        &self,
        entity_id: i32,
        held: ItemStack,
    ) -> Option<(ItemStack, [ItemStack; 4], ItemStack)> {
        let mut agu = self.armor_stands.write().expect("armor_stands lock");
        let stand = agu.get_mut(&entity_id)?;
        let prev = if let Some((slot_idx, _)) = held.armor_slot_and_defense() {
            let old = stand.armor[slot_idx];
            stand.armor[slot_idx] = if held.is_empty() {
                ItemStack::EMPTY
            } else {
                held.with_count(1)
            };
            old
        } else {
            let old = stand.mainhand;
            stand.mainhand = if held.is_empty() {
                ItemStack::EMPTY
            } else {
                held.with_count(1)
            };
            old
        };
        Some((prev, stand.armor, stand.mainhand))
    }

    /// Damages an Armor Stand; returns `Some(drops)` when broken on 2nd hit.
    pub fn damage_armor_stand(&self, entity_id: i32) -> Option<([f64; 3], Option<Vec<ItemStack>>)> {
        let mut agu = self.armor_stands.write().expect("armor_stands lock");
        let stand = agu.get_mut(&entity_id)?;
        stand.hits += 1;
        let pos = stand.position;
        if stand.hits >= 2 {
            let removed = agu.remove(&entity_id)?;
            let mut drops = vec![ItemStack::new(
                solara_data::generated_items::id::ARMOR_STAND,
                1,
            )];
            drops.extend(removed.armor.into_iter().filter(|s| !s.is_empty()));
            if !removed.mainhand.is_empty() {
                drops.push(removed.mainhand);
            }
            Some((pos, Some(drops)))
        } else {
            Some((pos, None))
        }
    }

    /// Steps Primed TNT fuses, Creeper proximity fuses, gravity Falling Blocks & redstone-triggered TNT.
    pub fn step_physics_entities(
        &self,
        tick_number: u64,
        next_eid: &std::sync::atomic::AtomicI32,
    ) -> PhysicsTickOutcome {
        let mut out = PhysicsTickOutcome::default();
        let air = generated_blocks::default_state::AIR;
        let cmp_snapshot = self
            .redstone
            .lock()
            .expect("redstone lock")
            .comparator_power
            .clone();

        // 1. Check pending gravity cells (convert unsupported sand/gravel/anvil into FallingBlockEntity)
        let pending_g: Vec<(i32, i32, i32)> = self
            .pending_gravity_checks
            .lock()
            .expect("pending_gravity_checks lock")
            .drain()
            .collect();
        for gpos in pending_g {
            let st = self.get_block(gpos.0, gpos.1, gpos.2);
            if !is_falling_block(st) {
                continue;
            }
            let below = self.get_block(gpos.0, gpos.1 - 1, gpos.2);
            if server_world::placement::is_replaceable_state(below)
                && self.set_block(gpos.0, gpos.1, gpos.2, air)
            {
                let eid = next_eid.fetch_add(1, Ordering::Relaxed);
                let fb = FallingBlockEntity {
                    entity_id: eid,
                    uuid: Uuid::new_v4(),
                    state_id: st,
                    position: [gpos.0 as f64 + 0.5, gpos.1 as f64, gpos.2 as f64 + 0.5],
                    velocity: [0.0, 0.0, 0.0],
                    fall_distance: 0.0,
                };
                self.falling_blocks
                    .write()
                    .expect("falling_blocks lock")
                    .insert(eid, fb.clone());
                out.block_changes.push((gpos, air));
                out.spawned_entities.push((
                    fb.entity_id,
                    fb.uuid,
                    solara_data::generated_entities::id::FALLING_BLOCK,
                    fb.position,
                    0.0,
                ));
                self.queue_gravity_around((gpos.0, gpos.1 + 1, gpos.2));
            }
        }

        // 2. Step Primed TNT physics & detonation
        let mut tnt_explosions = Vec::new();
        {
            let mut tg = self.primed_tnts.write().expect("primed_tnts lock");
            let ids: Vec<i32> = tg.keys().copied().collect();
            for tid in ids {
                let Some(tnt) = tg.get_mut(&tid) else {
                    continue;
                };
                tnt.velocity[1] -= 0.04;
                let nx = tnt.position[0] + tnt.velocity[0];
                let ny = tnt.position[1] + tnt.velocity[1];
                let nz = tnt.position[2] + tnt.velocity[2];
                if !server_world::placement::is_replaceable_state(self.get_block(
                    nx.floor() as i32,
                    ny.floor() as i32,
                    nz.floor() as i32,
                )) {
                    tnt.velocity = [tnt.velocity[0] * 0.7, 0.0, tnt.velocity[2] * 0.7];
                } else {
                    tnt.position = [nx, ny, nz];
                }
                tnt.velocity[0] *= 0.98;
                tnt.velocity[2] *= 0.98;
                if tnt.fuse_ticks <= 1 {
                    let pos = tnt.position;
                    tg.remove(&tid);
                    out.removed_entities.push(tid);
                    tnt_explosions.push((pos, TNT_POWER));
                } else {
                    tnt.fuse_ticks -= 1;
                    out.moved_entities.push((tid, tnt.position, 0.0));
                }
            }
        }

        // 3. Step Falling Blocks
        {
            let mut fg = self.falling_blocks.write().expect("falling_blocks lock");
            let ids: Vec<i32> = fg.keys().copied().collect();
            for fid in ids {
                let Some(fb) = fg.get_mut(&fid) else {
                    continue;
                };
                fb.velocity[1] = (fb.velocity[1] - 0.04).max(-2.5);
                let ny = fb.position[1] + fb.velocity[1];
                let bx = fb.position[0].floor() as i32;
                let by = ny.floor() as i32;
                let bz = fb.position[2].floor() as i32;
                let below = self.get_block(bx, by, bz);
                if server_world::placement::is_replaceable_state(below) && ny > -63.0 {
                    fb.fall_distance += (fb.position[1] - ny).max(0.0);
                    fb.position[1] = ny;
                    out.moved_entities.push((fid, fb.position, 0.0));
                } else {
                    let land_pos = (bx, by + 1, bz);
                    let fb_copy = fb.clone();
                    fg.remove(&fid);
                    out.removed_entities.push(fid);
                    let existing = self.get_block(land_pos.0, land_pos.1, land_pos.2);
                    if server_world::placement::is_replaceable_state(existing)
                        && self.set_block(land_pos.0, land_pos.1, land_pos.2, fb_copy.state_id)
                    {
                        out.block_changes.push((land_pos, fb_copy.state_id));
                    } else {
                        out.dropped_blocks.push((land_pos, fb_copy.state_id));
                    }
                    let dmg = falling_block_impact_damage(fb_copy.state_id, fb_copy.fall_distance);
                    if dmg > 0.0 {
                        out.anvil_lands.push(land_pos);
                        let mut pguard = self.players.write().expect("players lock");
                        for p in pguard.values_mut() {
                            if p.game_mode == GameMode::Survival
                                && (p.position[0] - fb_copy.position[0]).abs() < 0.85
                                && (p.position[2] - fb_copy.position[2]).abs() < 0.85
                                && (p.position[1] - land_pos.1 as f64).abs() < 1.5
                                && p.vitals.apply_damage(dmg) > 0.0
                            {
                                out.hurt_players.push((p.entity_id, p.vitals));
                            }
                        }
                    }
                }
            }
        }

        // 4. Creeper proximity fuse -> explosion!
        let survival_players: Vec<[f64; 3]> = self
            .players
            .read()
            .expect("players lock")
            .values()
            .filter(|p| p.game_mode == GameMode::Survival)
            .map(|p| p.position)
            .collect();
        let creeper_snapshot: Vec<(i32, [f64; 3])> = self
            .mobs
            .read()
            .expect("mobs lock")
            .values()
            .filter(|m| m.kind == MobKind::Creeper)
            .map(|m| (m.entity_id, m.position))
            .collect();
        let mut creeper_detonate = Vec::new();
        {
            let mut cf = self.creeper_fuses.write().expect("creeper_fuses lock");
            for (cid, cpos) in creeper_snapshot {
                let min_d2 = survival_players
                    .iter()
                    .map(|pp| {
                        let dx = pp[0] - cpos[0];
                        let dy = pp[1] - cpos[1];
                        let dz = pp[2] - cpos[2];
                        dx * dx + dy * dy + dz * dz
                    })
                    .fold(f64::INFINITY, f64::min);
                if let Some(fuse) = cf.get_mut(&cid) {
                    if min_d2 > 36.0 {
                        cf.remove(&cid);
                    } else if *fuse <= 1 {
                        cf.remove(&cid);
                        creeper_detonate.push((cid, cpos));
                    } else {
                        *fuse -= 1;
                    }
                } else if min_d2 <= 9.0 {
                    cf.insert(cid, CREEPER_FUSE_TICKS);
                    out.creeper_primed_sounds.push(cpos);
                }
            }
        }
        for (cid, cpos) in creeper_detonate {
            self.mobs.write().expect("mobs lock").remove(&cid);
            out.removed_entities.push(cid);
            tnt_explosions.push((cpos, CREEPER_POWER));
        }

        // 5. Execute all detonations (and keep redstone power TNT priming snappy)
        for (idx, (pos, power)) in tnt_explosions.into_iter().enumerate() {
            let sub = self.execute_explosion(
                pos,
                power,
                false,
                (tick_number as u32)
                    .wrapping_mul(31)
                    .wrapping_add(idx as u32 + 1),
                next_eid,
            );
            out.block_changes.extend(sub.block_changes);
            out.dropped_blocks.extend(sub.dropped_blocks);
            out.spawned_entities.extend(sub.spawned_entities);
            out.removed_entities.extend(sub.removed_entities);
            out.explosion_sounds.extend(sub.explosion_sounds);
            out.tnt_primed_sounds.extend(sub.tnt_primed_sounds);
            out.hurt_players.extend(sub.hurt_players);
            out.relight_chunks.extend(sub.relight_chunks);
        }

        let _ = (CRYSTAL_POWER, cmp_snapshot);
        out
    }

    /// Deposits or withdraws items from a `minecraft:chest` at `pos`, returning `(summary, inventory_changed)`.
    pub fn interact_chest(
        &self,
        entity_id: i32,
        pos: (i32, i32, i32),
        slot: usize,
    ) -> Option<(String, PlayerInventory)> {
        let mut pguard = self.players.write().expect("players lock");
        let player = pguard.get_mut(&entity_id)?;
        let mut cguard = self.chests.write().expect("chests lock");
        let chest = cguard.entry(pos).or_default();

        let held = player.inventory.main[slot];
        let mut modified = false;
        let msg = if !held.is_empty() {
            let leftover = chest.deposit(held);
            player.inventory.main[slot] = leftover;
            modified = true;
            format!("[Chest] Stored stack -> contents: {}", chest.summary())
        } else if let Some(withdrawn) = chest.withdraw_first() {
            let leftover = player.inventory.insert(withdrawn);
            if !leftover.is_empty() {
                let _ = chest.deposit(leftover);
            }
            modified = true;
            format!("[Chest] Withdrew item -> remaining: {}", chest.summary())
        } else {
            "[Chest] Chest is empty (hold an item & right-click to deposit).".to_owned()
        };
        if modified {
            self.mark_chunk_dirty_at(pos);
        }
        Some((msg, player.inventory.clone()))
    }

    /// Interacts with a `minecraft:furnace` at `pos` (collects smelted output or loads ore/food/fuel).
    pub fn interact_furnace(
        &self,
        entity_id: i32,
        pos: (i32, i32, i32),
        slot: usize,
    ) -> Option<(String, PlayerInventory)> {
        let mut pguard = self.players.write().expect("players lock");
        let player = pguard.get_mut(&entity_id)?;
        let mut fguard = self.furnaces.write().expect("furnaces lock");
        let furnace = fguard.entry(pos).or_default();

        let held = player.inventory.main[slot];
        let (taken, collected) = furnace.interact(held);
        if taken > 0 {
            let _ = player.inventory.consume_slot(slot, taken);
        }
        if let Some(out_stack) = collected {
            let _ = player.inventory.insert(out_stack);
        }
        if taken > 0 || collected.is_some() {
            self.mark_chunk_dirty_at(pos);
        }
        let summary = format!(
            "[Furnace] In: {}x | Fuel: {}x | Out: {}x | Burn: {}t",
            furnace.input.count, furnace.fuel.count, furnace.output.count, furnace.burn_ticks_left
        );
        Some((summary, player.inventory.clone()))
    }

    /// Removes any Chest or Furnace block entity at `pos` when broken, returning stored stacks to drop!
    pub fn drain_broken_block_entity(&self, pos: (i32, i32, i32)) -> Vec<ItemStack> {
        let mut out = Vec::new();
        let mut removed_any = false;
        if let Some(mut c) = self.chests.write().expect("chests lock").remove(&pos) {
            out.extend(c.drain_all());
            removed_any = true;
        }
        if let Some(mut f) = self.furnaces.write().expect("furnaces lock").remove(&pos) {
            out.extend(f.drain_all());
            removed_any = true;
        }
        if let Some(bs) = self
            .brewing_stands
            .write()
            .expect("brewing_stands lock")
            .remove(&pos)
        {
            out.extend(bs.non_empty_drops());
            removed_any = true;
        }
        if let Some(beacon) = self.beacons.write().expect("beacons lock").remove(&pos) {
            removed_any = true;
            if !beacon.payment.is_empty() {
                out.push(beacon.payment);
            }
        }
        if let Some(h) = self.hoppers.write().expect("hoppers lock").remove(&pos) {
            out.extend(h.slots.into_iter().filter(|s| !s.is_empty()));
            removed_any = true;
        }
        if let Some(d) = self
            .dispensers
            .write()
            .expect("dispensers lock")
            .remove(&pos)
        {
            out.extend(d.into_iter().filter(|s| !s.is_empty()));
            removed_any = true;
        }
        if let Some(c) = self.crafters.write().expect("crafters lock").remove(&pos) {
            out.extend(c.into_iter().filter(|s| !s.is_empty()));
            removed_any = true;
        }
        if let Some(jukebox_disc) = self.jukeboxes.write().expect("jukeboxes lock").remove(&pos) {
            out.push(ItemStack::new(jukebox_disc, 1));
            removed_any = true;
        }
        if let Some(sb) = self
            .shulker_boxes
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&pos)
        {
            out.extend(sb.into_iter().filter(|s| !s.is_empty()));
            removed_any = true;
        }
        if removed_any {
            self.mark_chunk_dirty_at(pos);
        }
        out
    }

    /// Checks whether placing a Wither Skeleton Skull at `skull_pos` forms the Wither T-pattern.
    /// If matched, clears all 7 blocks and spawns a `MobKind::Wither` boss, returning `(wither, cleared_coords)`.
    pub fn try_summon_wither(
        &self,
        skull_pos: (i32, i32, i32),
        entity_id: i32,
    ) -> Option<WitherSummonOutcome> {
        let coords = check_wither_summon_pattern(skull_pos, |x, y, z| {
            let st = self.get_block(x, y, z);
            generated_blocks::block_by_state_id(st)
                .map(|b| b.name)
                .unwrap_or("minecraft:air")
        })?;
        let air = generated_blocks::default_state::AIR;
        for &(x, y, z) in &coords {
            self.set_block(x, y, z, air);
        }
        let pos = [
            f64::from(coords[4].0) + 0.5,
            f64::from(coords[6].1),
            f64::from(coords[4].2) + 0.5,
        ];
        let wither = WorldMob::new(entity_id, MobKind::Wither, pos);
        self.mobs
            .write()
            .expect("mobs lock")
            .insert(entity_id, wither.clone());
        Some((wither, coords))
    }

    /// Applies `c2s::SET_BEACON` (`0x35`) on the player's currently open Beacon block entity.
    pub fn apply_player_set_beacon(
        &self,
        entity_id: i32,
        primary: Option<u32>,
        secondary: Option<u32>,
    ) -> Option<(i32, i32, [i16; 3], ItemStack)> {
        let (cid, state_id, bpos) = {
            let pguard = self.players.read().expect("players lock");
            let p = pguard.get(&entity_id)?;
            if p.container.menu != MenuKind::Beacon {
                return None;
            }
            (
                p.container.container_id,
                p.container.state_id,
                p.container.block_pos?,
            )
        };
        let mut bguard = self.beacons.write().expect("beacons lock");
        let beacon = bguard.entry(bpos).or_default();
        if !beacon.apply_power_selection(primary, secondary) {
            return None;
        }
        self.mark_chunk_dirty_at(bpos);
        let data = [
            i16::from(beacon.levels),
            beacon.primary_effect.map(|v| v as i16).unwrap_or(-1),
            beacon.secondary_effect.map(|v| v as i16).unwrap_or(-1),
        ];
        Some((cid, state_id, data, beacon.payment))
    }

    /// Returns active `(position, levels)` for all beacons currently in this world.
    pub fn active_beacon_snapshot(&self) -> Vec<((i32, i32, i32), u8)> {
        self.beacons
            .read()
            .expect("beacons lock")
            .iter()
            .filter(|(_, b)| b.levels > 0)
            .map(|(&pos, b)| (pos, b.levels))
            .collect()
    }

    /// Registers or unregisters a Conduit block coordinate.
    pub fn set_conduit_present(&self, pos: (i32, i32, i32), present: bool) {
        let mut guard = self.conduits.write().expect("conduits lock");
        if present {
            guard.insert(pos);
        } else {
            guard.remove(&pos);
        }
    }

    /// Absorbs nearby water blocks around a placed Sponge, returning `(drained_coords, became_wet)`.
    pub fn try_absorb_sponge(&self, pos: (i32, i32, i32)) -> (Vec<(i32, i32, i32)>, bool) {
        let drained = server_world::ocean::collect_sponge_water_blocks(pos, |x, y, z| {
            is_water_or_waterlogged(self.get_block(x, y, z))
        });
        if drained.is_empty() {
            return (Vec::new(), false);
        }
        let air = generated_blocks::default_state::AIR;
        for &(dx, dy, dz) in &drained {
            self.set_block(dx, dy, dz, air);
        }
        if let Some(wet) = generated_blocks::default_state_by_name("minecraft:wet_sponge") {
            self.set_block(pos.0, pos.1, pos.2, wet);
        }
        (drained, true)
    }

    pub fn loaded_chunk_count(&self) -> usize {
        self.chunks.read().expect("chunks lock").len()
    }

    pub fn with_chunks_read<R>(&self, f: impl FnOnce(&HashMap<ChunkPos, WorldChunk>) -> R) -> R {
        let guard = self.chunks.read().expect("chunks lock");
        f(&guard)
    }

    pub fn find_online_player(&self, username: &str) -> Option<ConnectedPlayer> {
        let target = username.to_ascii_lowercase();
        self.players
            .read()
            .expect("players lock")
            .values()
            .find(|p| p.username.to_ascii_lowercase() == target)
            .cloned()
    }

    pub async fn get_or_generate_chunk_packets_batch(
        &self,
        coords: &[ChunkPos],
    ) -> Result<Vec<(ChunkPos, Bytes)>> {
        let mut ready: Vec<(ChunkPos, Bytes)> = Vec::with_capacity(coords.len());
        let mut uncached: Vec<ChunkPos> = Vec::new();

        {
            let cache = self.chunk_packet_cache.read().expect("packet cache lock");
            for &pos in coords {
                if let Some(pkt) = cache.get(&pos) {
                    ready.push((pos, pkt.clone()));
                } else {
                    uncached.push(pos);
                }
            }
        }

        if uncached.is_empty() {
            return Ok(ready);
        }

        let mut modified_existing: Vec<WorldChunk> = Vec::new();
        let mut brand_new: Vec<ChunkPos> = Vec::new();
        {
            let guard = self.chunks.read().expect("chunks lock");
            for pos in uncached {
                if let Some(existing) = guard.get(&pos) {
                    modified_existing.push(existing.clone());
                } else {
                    brand_new.push(pos);
                }
            }
        }

        let dim = self.dimension_kind;
        let generator = self.generator;
        let nether_generator = self.nether_generator;
        let end_generator = self.end_generator;
        let built = tokio::task::spawn_blocking(move || {
            let reencoded: Vec<(ChunkPos, Option<WorldChunk>, Bytes)> = modified_existing
                .into_par_iter()
                .map(|c| {
                    let pos = c.pos;
                    let pkt = Bytes::from(c.encode_level_chunk_with_light(false));
                    (pos, None, pkt)
                })
                .collect();

            let raw_gen = match dim {
                DimensionKind::Overworld => {
                    generator.generate_and_encode_batch_parallel(&brand_new)
                }
                DimensionKind::Nether => {
                    nether_generator.generate_and_encode_batch_parallel(&brand_new)
                }
                DimensionKind::End => end_generator.generate_and_encode_batch_parallel(&brand_new),
            };
            let generated: Vec<(ChunkPos, Option<WorldChunk>, Bytes)> = raw_gen
                .into_iter()
                .map(|(pos, chunk, pkt)| (pos, Some(chunk), Bytes::from(pkt)))
                .collect();

            let mut combined = reencoded;
            combined.extend(generated);
            combined
        })
        .await
        .context("join multi-core rayon chunk generation batch")?;

        {
            let mut chunks_guard = self.chunks.write().expect("chunks lock");
            let mut cache_guard = self.chunk_packet_cache.write().expect("packet cache lock");
            for (pos, maybe_new_chunk, pkt) in built {
                if let Some(new_chunk) = maybe_new_chunk {
                    chunks_guard.entry(pos).or_insert(new_chunk);
                }
                cache_guard.insert(pos, pkt.clone());
                ready.push((pos, pkt));
            }
        }

        Ok(ready)
    }

    pub fn get_block(&self, x: i32, y: i32, z: i32) -> u32 {
        let cpos = ChunkPos {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        };
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;
        let guard = self.chunks.read().expect("chunks lock");
        guard
            .get(&cpos)
            .map(|c| c.get_world_block(lx, y, lz))
            .unwrap_or(generated_blocks::default_state::AIR)
    }

    pub fn set_block(&self, x: i32, y: i32, z: i32, state_id: u32) -> bool {
        let min_y = self.dimension_kind.min_y();
        let max_y = min_y + (self.dimension_kind.section_count() as i32) * 16;
        if !(min_y..max_y).contains(&y) {
            return false;
        }
        let cpos = ChunkPos {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        };
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;

        {
            let mut guard = self.chunks.write().expect("chunks lock");
            let chunk = guard
                .entry(cpos)
                .or_insert_with(|| match self.dimension_kind {
                    DimensionKind::Overworld => self.generator.generate_chunk(cpos),
                    DimensionKind::Nether => self.nether_generator.generate_chunk(cpos),
                    DimensionKind::End => self.end_generator.generate_chunk(cpos),
                });
            chunk.set_world_block(lx, y, lz, state_id);
        }
        self.chunk_packet_cache
            .write()
            .expect("packet cache lock")
            .remove(&cpos);
        self.dirty_chunks.write().expect("dirty lock").insert(cpos);
        true
    }

    fn mark_chunk_dirty_at(&self, pos: (i32, i32, i32)) {
        self.dirty_chunks
            .write()
            .expect("dirty lock")
            .insert(crate::be_persistence::chunk_pos_of(pos));
    }

    /// Recomputes 24-section Sky & Block lighting for `cpos` (e.g. after Torch/Glowstone edit) and caches the packet.
    pub fn reencode_chunk_packet(&self, cpos: ChunkPos) -> Option<Bytes> {
        let chunk_clone = self
            .chunks
            .read()
            .expect("chunks lock")
            .get(&cpos)
            .cloned()?;
        let pkt = Bytes::from(chunk_clone.encode_level_chunk_with_light(false));
        self.chunk_packet_cache
            .write()
            .expect("packet cache lock")
            .insert(cpos, pkt.clone());
        Some(pkt)
    }

    pub fn snapshot_players(&self) -> Vec<ConnectedPlayer> {
        self.players
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect()
    }

    /// Lightweight chunk coordinate snapshot for the 20 TPS tick loop (avoids cloning inventories).
    pub fn snapshot_player_chunk_coords(&self) -> Vec<ChunkPos> {
        self.players
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .map(|p| ChunkPos {
                x: (p.position[0].floor() as i32).div_euclid(16),
                z: (p.position[2].floor() as i32).div_euclid(16),
            })
            .collect()
    }

    /// Lightweight `(entity_id, position, game_mode)` snapshot for once-per-tick portal checks.
    pub fn snapshot_player_tick_info(&self) -> Vec<(i32, [f64; 3], GameMode)> {
        self.players
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .map(|p| (p.entity_id, p.position, p.game_mode))
            .collect()
    }

    pub fn snapshot_mobs(&self) -> Vec<WorldMob> {
        self.mobs
            .read()
            .expect("mobs lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn snapshot_item_drops(&self) -> Vec<WorldItemDrop> {
        self.item_drops
            .read()
            .expect("item_drops lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn snapshot_arrows(&self) -> Vec<WorldArrow> {
        self.arrows
            .read()
            .expect("arrows lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn spawn_arrow(
        &self,
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
    ) -> WorldArrow {
        self.spawn_arrow_with_power(entity_id, shooter_entity_id, eye_pos, yaw_deg, pitch_deg, 0)
    }

    pub fn spawn_arrow_with_power(
        &self,
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        power_level: u8,
    ) -> WorldArrow {
        self.spawn_arrow_with_potion(
            entity_id,
            shooter_entity_id,
            eye_pos,
            yaw_deg,
            pitch_deg,
            power_level,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_arrow_with_potion(
        &self,
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        power_level: u8,
        potion_id: Option<u8>,
    ) -> WorldArrow {
        let arrow = WorldArrow::from_aim_with_power(
            entity_id,
            shooter_entity_id,
            eye_pos,
            yaw_deg,
            pitch_deg,
            power_level,
        )
        .with_potion(potion_id);
        self.arrows
            .write()
            .expect("arrows lock")
            .insert(entity_id, arrow.clone());
        arrow
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_thrown_potion(
        &self,
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        is_lingering: bool,
        potion_id: u8,
    ) -> WorldThrownPotion {
        let proj = WorldThrownPotion::from_aim(
            entity_id,
            shooter_entity_id,
            eye_pos,
            yaw_deg,
            pitch_deg,
            is_lingering,
            potion_id,
        );
        self.thrown_potions
            .write()
            .expect("thrown_potions lock")
            .insert(entity_id, proj.clone());
        proj
    }

    pub fn spawn_area_effect_cloud(
        &self,
        entity_id: i32,
        position: [f64; 3],
        potion_id: u8,
        argb_color: i32,
    ) -> WorldAreaEffectCloud {
        let cloud = WorldAreaEffectCloud::new(entity_id, position, potion_id, argb_color);
        self.area_clouds
            .write()
            .expect("area_clouds lock")
            .insert(entity_id, cloud.clone());
        cloud
    }

    pub fn snapshot_area_clouds(&self) -> Vec<WorldAreaEffectCloud> {
        self.area_clouds
            .read()
            .expect("area_clouds lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn spawn_vehicle(
        &self,
        entity_id: i32,
        kind: VehicleKind,
        position: [f64; 3],
        yaw_deg: f32,
    ) -> WorldVehicle {
        let v = WorldVehicle::new(entity_id, kind, position, yaw_deg);
        self.vehicles
            .write()
            .expect("vehicles lock")
            .insert(entity_id, v.clone());
        v
    }

    pub fn snapshot_vehicles(&self) -> Vec<WorldVehicle> {
        self.vehicles
            .read()
            .expect("vehicles lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn snapshot_fishing_hooks(&self) -> Vec<WorldFishingHook> {
        self.fishing_hooks
            .read()
            .expect("fishing_hooks lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn spawn_fishing_hook(
        &self,
        entity_id: i32,
        owner_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        lure_level: u8,
    ) -> WorldFishingHook {
        let bite_ticks = (60 - i32::from(lure_level.min(3)) * 12).max(15);
        let hook = WorldFishingHook::from_cast(
            entity_id,
            owner_entity_id,
            eye_pos,
            yaw_deg,
            pitch_deg,
            bite_ticks,
        );
        self.fishing_hooks
            .write()
            .expect("fishing_hooks lock")
            .insert(entity_id, hook.clone());
        if let Some(p) = self
            .players
            .write()
            .expect("players lock")
            .get_mut(&owner_entity_id)
        {
            p.active_fishing_hook = Some(entity_id);
        }
        hook
    }

    /// Reels in a player's active fishing bobber, returning `(removed_hook, Option<(item_id, count, xp)>)`.
    pub fn reel_fishing_hook(
        &self,
        owner_entity_id: i32,
        rng_seed: u64,
    ) -> Option<(WorldFishingHook, Option<FishingLootCatch>)> {
        let hook_id = {
            let mut pguard = self.players.write().expect("players lock");
            pguard
                .get_mut(&owner_entity_id)?
                .active_fishing_hook
                .take()?
        };
        let hook = self
            .fishing_hooks
            .write()
            .expect("fishing_hooks lock")
            .remove(&hook_id)?;
        let loot = (hook.in_water && (hook.is_biting() || hook.ticks_alive >= 15))
            .then(|| WorldFishingHook::roll_fishing_loot(rng_seed));
        Some((hook, loot))
    }

    pub fn set_boat_paddles(
        &self,
        rider_entity_id: i32,
        left: bool,
        right: bool,
    ) -> Option<(i32, bool, bool)> {
        let vid = {
            let pguard = self.players.read().expect("players lock");
            pguard.get(&rider_entity_id)?.riding_entity_id?
        };
        let mut vguard = self.vehicles.write().expect("vehicles lock");
        let v = vguard.get_mut(&vid)?;
        if !v.kind.is_boat() {
            return None;
        }
        v.paddle_left = left;
        v.paddle_right = right;
        Some((vid, left, right))
    }

    pub fn move_vehicle_by_rider(
        &self,
        rider_entity_id: i32,
        pos: [f64; 3],
        yaw_deg: f32,
    ) -> Option<(i32, [f64; 3], f32)> {
        let vid = {
            let mut pguard = self.players.write().expect("players lock");
            let p = pguard.get_mut(&rider_entity_id)?;
            let vid = p.riding_entity_id?;
            p.position = [pos[0], pos[1] + 0.35, pos[2]];
            p.yaw_deg = yaw_deg;
            vid
        };
        if let Some(v) = self.vehicles.write().expect("vehicles lock").get_mut(&vid) {
            v.position = pos;
            v.yaw_deg = yaw_deg;
            return Some((vid, pos, yaw_deg));
        }
        if let Some(m) = self.mobs.write().expect("mobs lock").get_mut(&vid) {
            m.position = pos;
            m.yaw_deg = yaw_deg;
            return Some((vid, pos, yaw_deg));
        }
        None
    }

    pub fn dismount_player(&self, player_id: i32) -> Option<(i32, Vec<i32>, [f64; 3])> {
        let (vid, pos) = {
            let mut pguard = self.players.write().expect("players lock");
            let p = pguard.get_mut(&player_id)?;
            let vid = p.riding_entity_id.take()?;
            (vid, p.position)
        };
        if let Some(v) = self.vehicles.write().expect("vehicles lock").get_mut(&vid) {
            v.remove_passenger(player_id);
            return Some((vid, v.passengers.clone(), pos));
        }
        if let Some(m) = self.mobs.write().expect("mobs lock").get_mut(&vid) {
            if m.rider_entity_id == Some(player_id) {
                m.rider_entity_id = None;
            }
            let pass: Vec<i32> = m.rider_entity_id.into_iter().collect();
            return Some((vid, pass, pos));
        }
        None
    }

    pub fn open_mount_screen(&self, player_id: i32, mount_eid: i32) -> Option<MountScreenSnapshot> {
        let (kind, tamed, has_chest, saddle, armor) = {
            let mguard = self.mobs.read().expect("mobs lock");
            let mob = mguard.get(&mount_eid)?;
            if !mob.kind.is_equine() || !mob.tamed {
                return None;
            }
            (
                mob.kind,
                mob.tamed,
                mob.has_chest,
                mob.saddle_equipped,
                mob.horse_armor_item,
            )
        };
        let _ = (tamed, kind);
        let cols = if has_chest { 5 } else { 0 };
        let chest_slots = self
            .mount_chests
            .read()
            .expect("mount_chests lock")
            .get(&mount_eid)
            .copied()
            .unwrap_or([ItemStack::EMPTY; 15]);
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&player_id)?;
        let cid = p.next_window_id;
        p.next_window_id = if p.next_window_id >= 100 {
            1
        } else {
            p.next_window_id + 1
        };
        p.container.container_id = cid;
        p.container.state_id = 1;
        p.container.block_pos = None;
        p.mount_screen_eid = Some(mount_eid);

        let mut slots = Vec::with_capacity(2 + cols as usize * 3 + 36);
        slots.push(if saddle {
            ItemStack::new(solara_data::generated_items::id::SADDLE, 1)
        } else {
            ItemStack::EMPTY
        });
        slots.push(if armor > 0 {
            ItemStack::new(armor, 1)
        } else {
            ItemStack::EMPTY
        });
        if has_chest {
            slots.extend_from_slice(&chest_slots);
        }
        slots.extend_from_slice(&p.inventory.main[9..36]);
        slots.extend_from_slice(&p.inventory.main[..9]);
        Some(MountScreenSnapshot {
            container_id: cid,
            state_id: 1,
            entity_id: mount_eid,
            columns: cols,
            slots,
        })
    }

    /// Executes `c2s::CONTAINER_CLICK` (`0x12`) inside an open Horse / Donkey / Mule inventory screen.
    /// Slot 0 = Saddle (`SADDLE` only), Slot 1 = Body/Horse Armor (`Horse` armor items only),
    /// Slots `2..2+cols*3` = Donkey/Mule chest (`15` slots when `has_chest`), followed by `27 + 9` player slots.
    pub fn apply_mount_click(
        &self,
        player_id: i32,
        container_id: i32,
        slot_num: i16,
        button_num: i8,
        mode: ClickMode,
    ) -> Option<(ContainerClickOutcome, Option<MountEquipmentUpdate>)> {
        let mount_eid = {
            let pguard = self.players.read().expect("players lock");
            let p = pguard.get(&player_id)?;
            if p.container.container_id != container_id {
                return None;
            }
            p.mount_screen_eid?
        };
        let (kind, has_chest, old_saddle, old_armor) = {
            let mguard = self.mobs.read().expect("mobs lock");
            let mob = mguard.get(&mount_eid)?;
            if !mob.kind.is_equine() || !mob.tamed {
                return None;
            }
            (
                mob.kind,
                mob.has_chest,
                mob.saddle_equipped,
                mob.horse_armor_item,
            )
        };
        let mut chest_slots = self
            .mount_chests
            .read()
            .expect("mount_chests lock")
            .get(&mount_eid)
            .copied()
            .unwrap_or([ItemStack::EMPTY; 15]);
        let mut saddle_slot = if old_saddle {
            ItemStack::new(solara_data::generated_items::id::SADDLE, 1)
        } else {
            ItemStack::EMPTY
        };
        let mut armor_slot = if old_armor > 0 {
            ItemStack::new(old_armor, 1)
        } else {
            ItemStack::EMPTY
        };

        let chest_len = if has_chest { 15usize } else { 0usize };
        let inv_start = 2 + chest_len;
        let total_slots = inv_start + 36;

        let is_valid_mount_item = |slot: usize, item: ItemStack| -> bool {
            if item.is_empty() {
                return true;
            }
            match slot {
                0 => item.item_id == solara_data::generated_items::id::SADDLE,
                1 => kind == MobKind::Horse && WorldMob::horse_armor_item_valid(item.item_id),
                _ => true,
            }
        };

        let mut drops = Vec::new();
        let (new_state_id, carried, snapshot) = {
            let mut pguard = self.players.write().expect("players lock");
            let p = pguard.get_mut(&player_id)?;
            if p.container.container_id != container_id || p.mount_screen_eid != Some(mount_eid) {
                return None;
            }
            p.container.state_id = p.container.state_id.wrapping_add(1).max(1);
            let new_state = p.container.state_id;

            let read_slot = |idx: usize,
                             p: &ConnectedPlayer,
                             s: ItemStack,
                             a: ItemStack,
                             c: &[ItemStack; 15]|
             -> ItemStack {
                if idx == 0 {
                    s
                } else if idx == 1 {
                    a
                } else if idx < inv_start {
                    c[idx - 2]
                } else if idx < inv_start + 27 {
                    p.inventory.main[idx - inv_start + 9]
                } else if idx < total_slots {
                    p.inventory.main[idx - inv_start - 27]
                } else {
                    ItemStack::EMPTY
                }
            };
            let write_slot = |idx: usize,
                              val: ItemStack,
                              p: &mut ConnectedPlayer,
                              s: &mut ItemStack,
                              a: &mut ItemStack,
                              c: &mut [ItemStack; 15]| {
                if idx == 0 {
                    *s = val;
                } else if idx == 1 {
                    *a = val;
                } else if idx < inv_start {
                    c[idx - 2] = val;
                } else if idx < inv_start + 27 {
                    p.inventory.main[idx - inv_start + 9] = val;
                } else if idx < total_slots {
                    p.inventory.main[idx - inv_start - 27] = val;
                }
            };

            if slot_num == -999 {
                if !p.container.carried.is_empty() && matches!(mode, ClickMode::Pickup) {
                    if button_num == 0 {
                        drops.push(p.container.carried);
                        p.container.carried = ItemStack::EMPTY;
                    } else if button_num == 1 {
                        let mut one = p.container.carried;
                        one.count = 1;
                        drops.push(one);
                        if p.container.carried.count <= 1 {
                            p.container.carried = ItemStack::EMPTY;
                        } else {
                            p.container.carried.count -= 1;
                        }
                    }
                }
            } else if slot_num >= 0 && (slot_num as usize) < total_slots {
                let sidx = slot_num as usize;
                let existing = read_slot(sidx, p, saddle_slot, armor_slot, &chest_slots);
                match mode {
                    ClickMode::Pickup => {
                        let max_slot_stack = if sidx < 2 { 1 } else { 64 };
                        if p.container.carried.is_empty() {
                            if !existing.is_empty() {
                                if button_num == 0 {
                                    p.container.carried = existing;
                                    write_slot(
                                        sidx,
                                        ItemStack::EMPTY,
                                        p,
                                        &mut saddle_slot,
                                        &mut armor_slot,
                                        &mut chest_slots,
                                    );
                                } else if button_num == 1 {
                                    let take = existing.count.div_ceil(2);
                                    let mut taken = existing;
                                    taken.count = take;
                                    p.container.carried = taken;
                                    let mut rem = existing;
                                    rem.count -= take;
                                    if rem.count == 0 {
                                        rem = ItemStack::EMPTY;
                                    }
                                    write_slot(
                                        sidx,
                                        rem,
                                        p,
                                        &mut saddle_slot,
                                        &mut armor_slot,
                                        &mut chest_slots,
                                    );
                                }
                            }
                        } else if is_valid_mount_item(sidx, p.container.carried) {
                            let place = if button_num == 1 {
                                1
                            } else {
                                p.container.carried.count
                            };
                            if existing.is_empty() {
                                let amt = place.min(max_slot_stack).min(p.container.carried.count);
                                if amt > 0 {
                                    let mut placed = p.container.carried;
                                    placed.count = amt;
                                    write_slot(
                                        sidx,
                                        placed,
                                        p,
                                        &mut saddle_slot,
                                        &mut armor_slot,
                                        &mut chest_slots,
                                    );
                                    if p.container.carried.count <= amt {
                                        p.container.carried = ItemStack::EMPTY;
                                    } else {
                                        p.container.carried.count -= amt;
                                    }
                                }
                            } else if existing.can_stack_with(&p.container.carried) && sidx >= 2 {
                                let space = existing
                                    .max_stack_size()
                                    .saturating_sub(existing.count)
                                    .min(place);
                                if space > 0 {
                                    let mut merged = existing;
                                    merged.count += space;
                                    write_slot(
                                        sidx,
                                        merged,
                                        p,
                                        &mut saddle_slot,
                                        &mut armor_slot,
                                        &mut chest_slots,
                                    );
                                    if p.container.carried.count <= space {
                                        p.container.carried = ItemStack::EMPTY;
                                    } else {
                                        p.container.carried.count -= space;
                                    }
                                }
                            } else if button_num == 0
                                && (sidx >= 2 || p.container.carried.count == 1)
                            {
                                let prev = existing;
                                write_slot(
                                    sidx,
                                    p.container.carried,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                                p.container.carried = prev;
                            }
                        }
                    }
                    ClickMode::QuickMove => {
                        if !existing.is_empty() {
                            if sidx < inv_start {
                                let rem = p.inventory.insert(existing);
                                write_slot(
                                    sidx,
                                    rem,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                            } else if existing.item_id == solara_data::generated_items::id::SADDLE
                                && saddle_slot.is_empty()
                            {
                                saddle_slot = ItemStack::new(existing.item_id, 1);
                                let mut rem = existing;
                                rem.count -= 1;
                                if rem.count == 0 {
                                    rem = ItemStack::EMPTY;
                                }
                                write_slot(
                                    sidx,
                                    rem,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                            } else if kind == MobKind::Horse
                                && WorldMob::horse_armor_item_valid(existing.item_id)
                                && armor_slot.is_empty()
                            {
                                armor_slot = ItemStack::new(existing.item_id, 1);
                                let mut rem = existing;
                                rem.count -= 1;
                                if rem.count == 0 {
                                    rem = ItemStack::EMPTY;
                                }
                                write_slot(
                                    sidx,
                                    rem,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                            } else if has_chest {
                                let mut rem = existing;
                                for cslot in &mut chest_slots {
                                    if cslot.is_empty() {
                                        *cslot = rem;
                                        rem = ItemStack::EMPTY;
                                        break;
                                    } else if cslot.can_stack_with(&rem) {
                                        let space =
                                            cslot.max_stack_size().saturating_sub(cslot.count);
                                        let mv = space.min(rem.count);
                                        if mv > 0 {
                                            cslot.count += mv;
                                            rem.count -= mv;
                                            if rem.count == 0 {
                                                rem = ItemStack::EMPTY;
                                                break;
                                            }
                                        }
                                    }
                                }
                                write_slot(
                                    sidx,
                                    rem,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                            }
                        }
                    }
                    ClickMode::Throw => {
                        if !existing.is_empty() {
                            if button_num == 1 {
                                drops.push(existing);
                                write_slot(
                                    sidx,
                                    ItemStack::EMPTY,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                            } else {
                                let mut one = existing;
                                one.count = 1;
                                drops.push(one);
                                let mut rem = existing;
                                rem.count -= 1;
                                if rem.count == 0 {
                                    rem = ItemStack::EMPTY;
                                }
                                write_slot(
                                    sidx,
                                    rem,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                            }
                        }
                    }
                    ClickMode::Swap if (0..9).contains(&button_num) => {
                        let hotbar_slot = inv_start + 27 + button_num as usize;
                        let hb = p.inventory.main[button_num as usize];
                        if is_valid_mount_item(sidx, hb) && (sidx >= 2 || hb.count <= 1) {
                            write_slot(
                                sidx,
                                hb,
                                p,
                                &mut saddle_slot,
                                &mut armor_slot,
                                &mut chest_slots,
                            );
                            write_slot(
                                hotbar_slot,
                                existing,
                                p,
                                &mut saddle_slot,
                                &mut armor_slot,
                                &mut chest_slots,
                            );
                        }
                    }
                    _ => {}
                }
            }

            let mut snap = Vec::with_capacity(total_slots);
            for i in 0..total_slots {
                snap.push(read_slot(i, p, saddle_slot, armor_slot, &chest_slots));
            }
            (new_state, p.container.carried, snap)
        };

        let new_saddle = !saddle_slot.is_empty()
            && saddle_slot.item_id == solara_data::generated_items::id::SADDLE;
        let new_armor = if !armor_slot.is_empty()
            && kind == MobKind::Horse
            && WorldMob::horse_armor_item_valid(armor_slot.item_id)
        {
            armor_slot.item_id
        } else {
            0
        };
        if has_chest {
            self.mount_chests
                .write()
                .expect("mount_chests lock")
                .insert(mount_eid, chest_slots);
        }
        let equip_changed = new_saddle != old_saddle || new_armor != old_armor;
        if equip_changed {
            let mut mguard = self.mobs.write().expect("mobs lock");
            if let Some(mob) = mguard.get_mut(&mount_eid) {
                mob.saddle_equipped = new_saddle;
                mob.horse_armor_item = new_armor;
            }
        }

        let equip_update = equip_changed.then_some((mount_eid, new_saddle, new_armor));
        Some((
            ContainerClickOutcome {
                state_id: new_state_id,
                slots: snapshot,
                carried,
                drops,
                extra_data: Vec::new(),
                xp_vitals: None,
                spawn_xp_orb: None,
                anvil_used: None,
                grindstone_used: None,
            },
            equip_update,
        ))
    }

    pub fn snapshot_xp_orbs(&self) -> Vec<WorldXpOrb> {
        self.xp_orbs
            .read()
            .expect("xp_orbs lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn spawn_xp_orb(&self, entity_id: i32, pos: [f64; 3], xp_value: i32) -> WorldXpOrb {
        let now_tick = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        let orb = WorldXpOrb::new(entity_id, pos, xp_value, now_tick);
        self.xp_orbs
            .write()
            .expect("xp_orbs lock")
            .insert(entity_id, orb.clone());
        orb
    }

    pub fn grant_player_xp(&self, entity_id: i32, points: i32) -> Option<(PlayerVitals, bool)> {
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        let leveled = p.vitals.add_experience(points);
        Some((p.vitals, leveled))
    }

    pub fn spawn_mob(&self, entity_id: i32, kind: MobKind, pos: [f64; 3]) -> WorldMob {
        let mob = WorldMob::new(entity_id, kind, pos);
        self.mobs
            .write()
            .expect("mobs lock")
            .insert(entity_id, mob.clone());
        if kind == MobKind::Villager {
            let prof_idx = ((entity_id.unsigned_abs() % 13) + 1) as u8;
            let prof = solara_data::VillagerProfession::from_id(prof_idx);
            self.villagers.write().expect("villagers lock").insert(
                entity_id,
                VillagerState::new(
                    prof,
                    solara_data::VillagerType::Plains,
                    self.seed ^ entity_id as u64,
                ),
            );
        } else if kind == MobKind::WanderingTrader {
            self.villagers.write().expect("villagers lock").insert(
                entity_id,
                VillagerState::new_wandering_trader(self.seed ^ entity_id as u64),
            );
        } else if kind == MobKind::Warden {
            self.warden_brains
                .write()
                .expect("warden_brains lock")
                .insert(entity_id, WardenBrain::default());
        } else if kind == MobKind::Breeze {
            self.breeze_brains
                .write()
                .expect("breeze_brains lock")
                .insert(entity_id, BreezeBrain::default());
        }
        mob
    }

    /// Spawns a player- or Breeze-thrown `WorldWindCharge` projectile into the active world.
    pub fn spawn_wind_charge(
        &self,
        entity_id: i32,
        shooter_eid: i32,
        origin: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        is_breeze: bool,
    ) -> WorldWindCharge {
        let wc = WorldWindCharge::from_aim(
            entity_id,
            shooter_eid,
            origin,
            yaw_deg,
            pitch_deg,
            is_breeze,
        );
        self.wind_charges
            .write()
            .expect("wind_charges lock")
            .push(wc.clone());
        wc
    }

    /// Attempts to unlock a Vault or Ominous Vault at `pos` with `key_item_id`.
    pub fn try_unlock_vault(
        &self,
        pos: (i32, i32, i32),
        vault_state: u32,
        player_uuid: Uuid,
        key_item_id: u32,
    ) -> Option<VaultUnlockOutcome> {
        let ominous = generated_blocks::state_property(vault_state, "ominous") == Some("true");
        let facing = match generated_blocks::state_property(vault_state, "facing") {
            Some("south") => 1,
            Some("west") => 2,
            Some("east") => 3,
            _ => 0,
        };
        let seed = self.seed
            ^ (pos.0 as i64 as u64).wrapping_mul(31)
            ^ (pos.1 as i64 as u64).wrapping_mul(17)
            ^ (pos.2 as i64 as u64).wrapping_mul(13)
            ^ (self.game_time.load(Ordering::Relaxed).max(0) as u64);
        let mut tc = self.trial_chambers.write().expect("trial_chambers lock");
        let vault = tc.ensure_vault(pos, ominous, facing);
        let loot = vault.try_unlock(*player_uuid.as_bytes(), key_item_id, seed)?;
        let new_state = vault.state.block_state_id(vault.facing, vault.ominous);
        drop(tc);
        let _ = self.set_block(pos.0, pos.1, pos.2, new_state);
        Some(VaultUnlockOutcome {
            new_state,
            ominous,
            loot,
        })
    }

    /// Evaluates a Mace attack using the attacker's current fall distance and enchantments.
    pub fn eval_mace_smash(
        &self,
        attacker_eid: i32,
        base_damage: f32,
        density_lvl: u8,
        breach_lvl: u8,
        wind_burst_lvl: u8,
    ) -> server_entity::MaceSmashOutcome {
        let fall_dist = self
            .players
            .read()
            .expect("players lock")
            .get(&attacker_eid)
            .map(|p| p.vitals.fall_distance)
            .unwrap_or(0.0);
        let out = compute_mace_smash_damage(
            base_damage,
            fall_dist,
            density_lvl,
            breach_lvl,
            wind_burst_lvl,
        );
        if out.is_smash
            && let Some(p) = self
                .players
                .write()
                .expect("players lock")
                .get_mut(&attacker_eid)
        {
            p.vitals.fall_distance = 0.0;
        }
        out
    }

    /// Triggers a Sculk Shrieker escalation for `player_eid` (applying `DARKNESS` and optionally spawning a Warden at level 4).
    pub fn trigger_sculk_shrieker(
        &self,
        player_eid: i32,
        shrieker_pos: (i32, i32, i32),
    ) -> Option<server_world::deep_dark::ShriekOutcome> {
        let now_tick = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        let outcome = self
            .sculk
            .write()
            .expect("sculk lock")
            .trigger_shriek(player_eid, now_tick)?;
        if let Some(p) = self
            .players
            .write()
            .expect("players lock")
            .get_mut(&player_eid)
        {
            p.effects.apply(
                solara_data::generated_effects::id::DARKNESS,
                0,
                outcome.apply_darkness_ticks,
            );
        }
        if outcome.spawn_warden {
            let wid = 890_000 + (now_tick as i32).abs() % 9_000;
            self.spawn_mob(
                wid,
                MobKind::Warden,
                [
                    shrieker_pos.0 as f64 + 0.5,
                    shrieker_pos.1 as f64 + 1.0,
                    shrieker_pos.2 as f64 + 0.5,
                ],
            );
            if let Some(brain) = self
                .warden_brains
                .write()
                .expect("warden_brains lock")
                .get_mut(&wid)
            {
                brain.add_anger(player_eid, 80);
            }
        }
        Some(outcome)
    }

    /// Returns `(position, uuid)` of an online player if connected.
    pub fn player_pos_and_uuid(&self, entity_id: i32) -> Option<([f64; 3], Uuid)> {
        let pguard = self.players.read().expect("players lock");
        let p = pguard.get(&entity_id)?;
        Some((p.position, p.uuid))
    }

    /// Starts a new village raid centered at `center`. Returns `(boss_uuid, title, progress)` if started.
    pub fn start_raid(
        &self,
        center: (i32, i32, i32),
        bad_omen_level: u8,
        starter_uuid: Uuid,
    ) -> Option<(Uuid, String, f32)> {
        let mut guard = self.active_raid.write().expect("active_raid lock");
        if guard.is_some() {
            return None;
        }
        let raid = ActiveRaid::new(center, bad_omen_level.max(1), starter_uuid);
        let res = (raid.boss_uuid, raid.boss_title(), 0.0);
        *guard = Some(raid);
        Some(res)
    }

    /// Handles `c2s::SELECT_TRADE` (`0x34`) inside an open `MenuKind::Merchant` screen.
    pub fn apply_player_select_trade(
        &self,
        entity_id: i32,
        trade_idx: usize,
    ) -> Option<TradeSelectOutcome> {
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        if p.container.menu != MenuKind::Merchant {
            return None;
        }
        let mid = p.container.merchant_entity_id?;
        let hero_lvl = p
            .effects
            .amplifier_of(solara_data::generated_effects::id::HERO_OF_THE_VILLAGE)
            .map(|a| a + 1);
        let trade = {
            let vguard = self.villagers.read().expect("villagers lock");
            let v = vguard.get(&mid)?;
            let offers = v.personalized_trades(p.uuid, hero_lvl);
            offers.get(trade_idx)?.clone()
        };
        if trade.is_out_of_stock() {
            return None;
        }
        p.container.selected_trade_idx = Some(trade_idx);
        // Auto-populate payment slots if player carries required cost items
        let need_a = trade.effective_cost_a(0, hero_lvl);
        let need_a_item = trade.cost_a_item;
        let have_a = p.inventory.count_item(need_a_item);
        let have_b = match trade.cost_b_item {
            Some(bid) if trade.cost_b_count > 0 => p.inventory.count_item(bid),
            _ => u32::MAX,
        };
        let mut adv_grant = None;
        if have_a >= u32::from(need_a) && have_b >= u32::from(trade.cost_b_count) {
            let _ = p.inventory.consume_item(need_a_item, need_a);
            if let Some(bid) = trade.cost_b_item
                && trade.cost_b_count > 0
            {
                let _ = p.inventory.consume_item(bid, trade.cost_b_count);
            }
            let _ = p
                .inventory
                .insert(ItemStack::new(trade.result_item, trade.result_count));
            p.stats.trades_completed += 1;
            let first_trade = p.advancements.grant("minecraft:adventure/trade");
            drop(pguard);
            let leveled = self
                .villagers
                .write()
                .expect("villagers lock")
                .get_mut(&mid)
                .is_some_and(|v| v.record_trade(trade_idx, Uuid::nil(), self.seed));
            if first_trade.is_some() {
                adv_grant = Some(("minecraft:adventure/trade", leveled));
            } else if leveled {
                adv_grant = Some(("", true));
            }
            let mut pguard = self.players.write().expect("players lock");
            let p = pguard.get_mut(&entity_id)?;
            p.container.state_id = p.container.state_id.wrapping_add(1);
            let view = WindowSlotView {
                menu: MenuKind::Merchant,
                player_inv: &mut p.inventory,
                container_slots: &mut p.container.station_slots[..3],
                craft_grid: &mut p.container.craft_grid,
                carried: &mut p.container.carried,
                drag_slots: &mut p.container.drag_slots,
                drag_button: &mut p.container.drag_button,
            };
            return Some((
                p.container.container_id,
                p.container.state_id,
                view.snapshot_all_slots(),
                adv_grant,
            ));
        }
        p.container.state_id = p.container.state_id.wrapping_add(1);
        let view = WindowSlotView {
            menu: MenuKind::Merchant,
            player_inv: &mut p.inventory,
            container_slots: &mut p.container.station_slots[..3],
            craft_grid: &mut p.container.craft_grid,
            carried: &mut p.container.carried,
            drag_slots: &mut p.container.drag_slots,
            drag_button: &mut p.container.drag_button,
        };
        Some((
            p.container.container_id,
            p.container.state_id,
            view.snapshot_all_slots(),
            None,
        ))
    }

    /// Checks whether a player holds a Totem of Undying on fatal damage and saves them!
    /// Returns `Some(updated_vitals)` if saved.
    pub fn try_consume_totem_of_undying(&self, player_id: i32) -> Option<PlayerVitals> {
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&player_id)?;
        if !p.vitals.is_dead() {
            return None;
        }
        let main_id = p.inventory.held_stack().item_id;
        let off_id = p.inventory.offhand.item_id;
        let used_offhand = check_totem_save(main_id, off_id)?;
        if used_offhand {
            p.inventory.offhand = ItemStack::EMPTY;
        } else {
            let slot = p.inventory.selected_hotbar.min(8);
            let _ = p.inventory.consume_slot(slot, 1);
        }
        p.vitals.health = 1.0;
        let _ = p.effects.clear();
        p.effects.apply(effect_id::REGENERATION, 1, 900);
        p.effects.apply(effect_id::ABSORPTION, 1, 100);
        p.effects.apply(effect_id::FIRE_RESISTANCE, 0, 800);
        let _ = p.advancements.grant("minecraft:adventure/totem_of_undying");
        Some(p.vitals)
    }

    /// Returns a fresh `MerchantOfferWire` snapshot for the currently open merchant of `entity_id`.
    pub fn current_merchant_offers(
        &self,
        entity_id: i32,
    ) -> Option<(
        i32,
        Vec<server_protocol::survival::MerchantOfferWire>,
        i32,
        i32,
        bool,
    )> {
        let pguard = self.players.read().expect("players lock");
        let p = pguard.get(&entity_id)?;
        if p.container.menu != MenuKind::Merchant {
            return None;
        }
        let mid = p.container.merchant_entity_id?;
        let cid = p.container.container_id;
        let hero_lvl = p
            .effects
            .amplifier_of(solara_data::generated_effects::id::HERO_OF_THE_VILLAGE)
            .map(|a| a + 1);
        let vguard = self.villagers.read().expect("villagers lock");
        let v = vguard.get(&mid)?;
        let offers = v
            .personalized_trades(p.uuid, hero_lvl)
            .into_iter()
            .map(|t| server_protocol::survival::MerchantOfferWire {
                cost_a_item: t.cost_a_item,
                cost_a_count: t.cost_a_count,
                cost_b_item: t.cost_b_item,
                cost_b_count: t.cost_b_count,
                result_item: t.result_item,
                result_count: t.result_count,
                uses: t.uses,
                max_uses: t.max_uses,
                xp_reward: t.xp_reward,
                special_price_diff: t.special_price_diff,
                price_multiplier: t.price_multiplier,
                demand: t.demand,
            })
            .collect();
        Some((cid, offers, i32::from(v.level), v.xp, v.is_wandering))
    }

    pub fn spawn_item_drop(
        &self,
        entity_id: i32,
        item_id: u32,
        count: u8,
        pos: [f64; 3],
    ) -> WorldItemDrop {
        let now_tick = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        let drop = WorldItemDrop::new(entity_id, item_id, count, pos, now_tick);
        self.item_drops
            .write()
            .expect("item_drops lock")
            .insert(entity_id, drop.clone());
        drop
    }

    pub fn add_player(&self, player: ConnectedPlayer) {
        self.players
            .write()
            .expect("players lock")
            .insert(player.entity_id, player);
    }

    pub fn update_player_transform(&self, entity_id: i32, pos: [f64; 3], yaw: f32, pitch: f32) {
        if let Some(p) = self
            .players
            .write()
            .expect("players lock")
            .get_mut(&entity_id)
        {
            p.position = pos;
            p.yaw_deg = yaw;
            p.pitch_deg = pitch;
        }
    }

    /// Updates player transform, sprint hunger exhaustion & fall distance;
    /// returns `Some((vitals, fall_dmg))` whenever `SET_HEALTH` should be synced!
    pub fn record_player_movement(
        &self,
        entity_id: i32,
        pos: [f64; 3],
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    ) -> Option<(PlayerVitals, f32)> {
        let mut guard = self.players.write().expect("players lock");
        let p = guard.get_mut(&entity_id)?;
        let prev_pos = p.position;
        p.position = pos;
        p.yaw_deg = yaw;
        p.pitch_deg = pitch;
        p.on_ground = on_ground;

        let dx = pos[0] - prev_pos[0];
        let dz = pos[2] - prev_pos[2];
        let horiz = (dx * dx + dz * dz).sqrt();
        if on_ground && !p.sneaking && (0.01..8.0).contains(&horiz) {
            p.step_distance += horiz;
        }
        let vulnerable = matches!(p.game_mode, GameMode::Survival | GameMode::Adventure);
        let mut hunger_changed = false;
        if vulnerable && p.sprinting && (0.01..8.0).contains(&horiz) {
            hunger_changed = p.vitals.add_exhaustion((horiz as f32) * 0.1);
        }

        let feet_x = pos[0].floor() as i32;
        let feet_y = pos[1].floor() as i32;
        let feet_z = pos[2].floor() as i32;
        let feet_st = self.get_block(feet_x, feet_y, feet_z);
        let on_ladder = generated_blocks::block_by_state_id(feet_st)
            .is_some_and(|b| b.name == "minecraft:ladder");
        let in_fluid = is_water_or_waterlogged(feet_st) || is_lava(feet_st);
        if on_ladder || in_fluid {
            p.vitals.fall_distance = 0.0;
            p.vitals.last_y = pos[1];
            return hunger_changed.then_some((p.vitals, 0.0));
        }
        let fall_epf = p.inventory.fall_protection_epf();
        let jump_red = p.effects.fall_distance_reduction();
        let slow_fall = p.effects.has_slow_falling();
        let dmg = p.vitals.update_movement_with_modifiers(
            pos[1], on_ground, vulnerable, fall_epf, jump_red, slow_fall,
        );
        (dmg > 0.0 || hunger_changed).then_some((p.vitals, dmg))
    }

    /// Consumes a full `1.8`-block stride on ground and returns the non-air supporting block state.
    pub fn take_step_sound_block(&self, entity_id: i32) -> Option<(u32, [f64; 3])> {
        let pos = {
            let mut guard = self.players.write().expect("players lock");
            let p = guard.get_mut(&entity_id)?;
            if !p.on_ground || p.step_distance < 1.8 {
                return None;
            }
            p.step_distance = (p.step_distance - 1.8).min(1.8);
            p.position
        };
        let bx = pos[0].floor() as i32;
        let by = (pos[1] - 0.1).floor() as i32;
        let bz = pos[2].floor() as i32;
        let st = self.get_block(bx, by, bz);
        (st != server_world::generated_blocks::default_state::AIR
            && !is_water_or_waterlogged(st)
            && !is_lava(st))
        .then_some((st, pos))
    }

    pub fn mutate_player<R>(
        &self,
        entity_id: i32,
        f: impl FnOnce(&mut ConnectedPlayer) -> R,
    ) -> Option<R> {
        let mut guard = self.players.write().expect("players lock");
        guard.get_mut(&entity_id).map(f)
    }

    /// Opens a server-authoritative container window (`Crafting`, `Chest`, `Furnace`, `Smoker`, `BlastFurnace`).
    pub fn open_container_window(
        &self,
        entity_id: i32,
        menu: MenuKind,
        block_pos: (i32, i32, i32),
    ) -> Option<OpenedContainerSnapshot> {
        let paired_chests = if menu == MenuKind::Chest {
            let st = self.get_block(block_pos.0, block_pos.1, block_pos.2);
            server_world::placement::paired_chest_positions(block_pos, st, &|x, y, z| {
                self.get_block(x, y, z)
            })
        } else {
            None
        };
        let (effective_menu, primary_pos, partner_pos) =
            if let Some((right_pos, left_pos)) = paired_chests {
                (MenuKind::DoubleChest, right_pos, Some(left_pos))
            } else {
                (menu, block_pos, None)
            };

        let bookshelves = if effective_menu == MenuKind::Enchantment {
            let bookshelf_state = generated_blocks::default_state_by_name("minecraft:bookshelf");
            count_bookshelves(primary_pos, |shelf, gap| {
                let s_st = self.get_block(shelf.0, shelf.1, shelf.2);
                let g_st = self.get_block(gap.0, gap.1, gap.2);
                bookshelf_state.is_some_and(|bs| s_st == bs) && generated_blocks::is_air_state(g_st)
            })
        } else {
            0
        };

        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        let cid = p.next_window_id.clamp(1, 100);
        p.next_window_id = if cid >= 100 { 1 } else { cid + 1 };
        let init_offers = if effective_menu == MenuKind::Enchantment {
            compute_enchant_offers(p.enchantment_seed, bookshelves, ItemStack::EMPTY)
        } else {
            EnchantingOffers::default()
        };
        p.container = OpenContainerState {
            container_id: cid,
            state_id: p.container.state_id.wrapping_add(1).max(1),
            menu: effective_menu,
            block_pos: Some(primary_pos),
            partner_pos,
            merchant_entity_id: None,
            selected_trade_idx: None,
            craft_grid: [ItemStack::EMPTY; 9],
            station_slots: [ItemStack::EMPTY; 4],
            anvil_rename: String::new(),
            anvil_cost: 0,
            anvil_right_consumed: 0,
            enchant_bookshelves: bookshelves,
            enchant_offers: init_offers,
            grindstone_xp_refund: 0,
            carried: ItemStack::EMPTY,
            drag_slots: Vec::new(),
            drag_button: 0,
        };
        let state_id = p.container.state_id;
        match effective_menu {
            MenuKind::DoubleChest => {
                let left_pos = partner_pos?;
                let mut cguard = self.chests.write().expect("chests lock");
                let right_slots = cguard.entry(primary_pos).or_default().slots;
                let left_slots = cguard.entry(left_pos).or_default().slots;
                let mut combined = [ItemStack::EMPTY; 54];
                combined[..27].copy_from_slice(&right_slots);
                combined[27..54].copy_from_slice(&left_slots);
                let view = WindowSlotView {
                    menu: effective_menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut combined,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu: effective_menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
            MenuKind::Chest => {
                let mut cguard = self.chests.write().expect("chests lock");
                let chest = cguard.entry(primary_pos).or_default();
                let view = WindowSlotView {
                    menu: effective_menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut chest.slots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu: effective_menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
            MenuKind::EnderChest => {
                let view = WindowSlotView {
                    menu: effective_menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut p.ender_chest,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu: effective_menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
            MenuKind::ShulkerBox => {
                let mut sguard = self.shulker_boxes.write().expect("shulker_boxes lock");
                let box_slots = sguard.entry(primary_pos).or_insert([ItemStack::EMPTY; 27]);
                let view = WindowSlotView {
                    menu: effective_menu,
                    player_inv: &mut p.inventory,
                    container_slots: box_slots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu: effective_menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
            MenuKind::Generic3x3 => {
                let mut dguard = self.dispensers.write().expect("dispensers lock");
                let dslots = dguard.entry(primary_pos).or_insert([ItemStack::EMPTY; 9]);
                let view = WindowSlotView {
                    menu: effective_menu,
                    player_inv: &mut p.inventory,
                    container_slots: dslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu: effective_menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
            MenuKind::Crafter => {
                let mut cguard = self.crafters.write().expect("crafters lock");
                let cslots = cguard.entry(primary_pos).or_insert([ItemStack::EMPTY; 9]);
                let view = WindowSlotView {
                    menu: effective_menu,
                    player_inv: &mut p.inventory,
                    container_slots: cslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu: effective_menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
            MenuKind::Hopper => {
                let mut hguard = self.hoppers.write().expect("hoppers lock");
                let hopper = hguard.entry(primary_pos).or_default();
                let view = WindowSlotView {
                    menu: effective_menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut hopper.slots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu: effective_menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
            MenuKind::Furnace | MenuKind::Smoker | MenuKind::BlastFurnace => {
                let mut fguard = self.furnaces.write().expect("furnaces lock");
                let furnace = fguard.entry(block_pos).or_default();
                let mut fslots = [furnace.input, furnace.fuel, furnace.output];
                let fdata = [
                    furnace.burn_ticks_left as i16,
                    furnace.burn_max_ticks as i16,
                    furnace.cook_progress_ticks as i16,
                    COOK_DURATION_TICKS as i16,
                ];
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut fslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: Some(fdata),
                    extra_data: Vec::new(),
                })
            }
            MenuKind::BrewingStand => {
                let mut bguard = self.brewing_stands.write().expect("brewing_stands lock");
                let stand = bguard.entry(block_pos).or_default();
                let mut bslots = stand.items;
                let bdata = [
                    stand.brew_time as i16,
                    stand.fuel as i16,
                    stand.total_brew_time as i16,
                    stand.total_fuel as i16,
                ];
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut bslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: Some(bdata),
                    extra_data: Vec::new(),
                })
            }
            MenuKind::Beacon => {
                let mut bguard = self.beacons.write().expect("beacons lock");
                let beacon = bguard.entry(block_pos).or_default();
                beacon.recompute_levels(block_pos, |x, y, z| {
                    generated_blocks::block_by_state_id(self.get_block(x, y, z))
                        .map(|b| b.name)
                        .unwrap_or("minecraft:air")
                });
                let mut bslots = [beacon.payment];
                let extra = vec![
                    (0, i16::from(beacon.levels)),
                    (1, beacon.primary_effect.map(|v| v as i16).unwrap_or(-1)),
                    (2, beacon.secondary_effect.map(|v| v as i16).unwrap_or(-1)),
                ];
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut bslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: extra,
                })
            }
            MenuKind::Merchant => {
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut p.container.station_slots[..3],
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
            MenuKind::Smithing => {
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut p.container.station_slots[..4],
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
            MenuKind::Enchantment => {
                let extra = p.container.enchant_offers.to_data_slots().to_vec();
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut p.container.station_slots[..2],
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: extra,
                })
            }
            MenuKind::Anvil | MenuKind::Grindstone => {
                let extra = if menu == MenuKind::Anvil {
                    vec![(0, 0)]
                } else {
                    Vec::new()
                };
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut p.container.station_slots[..3],
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: extra,
                })
            }
            _ => {
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut [],
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
        }
    }

    /// Returns the world position of the player's currently open block-entity container, if any.
    pub fn open_container_block_pos(&self, entity_id: i32) -> Option<(i32, i32, i32)> {
        self.players
            .read()
            .expect("players lock")
            .get(&entity_id)
            .and_then(|p| p.container.block_pos)
    }

    /// Executes `c2s::CONTAINER_CLICK` (`0x12`) with server-authoritative `state_id` tracking
    /// across Player, Crafting, Chest, DoubleChest, Furnace/Smoker/BlastFurnace, Enchantment, Anvil & Grindstone.
    pub fn apply_player_container_click(
        &self,
        entity_id: i32,
        container_id: i32,
        slot_num: i16,
        button_num: i8,
        mode: ClickMode,
    ) -> Option<ContainerClickOutcome> {
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        if p.container.container_id != container_id {
            return None;
        }
        p.container.state_id = p.container.state_id.wrapping_add(1).max(1);
        let new_state_id = p.container.state_id;
        let menu = p.container.menu;
        let bpos = p.container.block_pos;
        let ppos = p.container.partner_pos;

        let mut extra_data: Vec<(i16, i16)> = Vec::new();
        let mut xp_vitals: Option<PlayerVitals> = None;
        let mut spawn_xp_orb: Option<([f64; 3], i32)> = None;
        let mut anvil_used: Option<((i32, i32, i32), Option<u32>)> = None;
        let mut grindstone_used: Option<(i32, i32, i32)> = None;

        // Special output slot take for Anvil (slot 2) & Grindstone (slot 2)
        let mut handled_station_output = false;
        let mut station_drops = Vec::new();
        if matches!(menu, MenuKind::Anvil | MenuKind::Grindstone)
            && slot_num == 2
            && matches!(
                mode,
                ClickMode::Pickup | ClickMode::QuickMove | ClickMode::Throw
            )
        {
            let out_item = p.container.station_slots[2];
            if !out_item.is_empty() {
                let creative = p.game_mode == GameMode::Creative;
                let can_afford = match menu {
                    MenuKind::Anvil => creative || p.vitals.xp_level >= p.container.anvil_cost,
                    MenuKind::Grindstone => true,
                    _ => false,
                };
                let can_take = match mode {
                    ClickMode::Pickup => p.container.carried.is_empty(),
                    ClickMode::QuickMove | ClickMode::Throw => true,
                    _ => false,
                };
                if can_afford && can_take {
                    let taken = match mode {
                        ClickMode::Pickup => {
                            p.container.carried = out_item;
                            true
                        }
                        ClickMode::QuickMove => {
                            let rem = p.inventory.insert(out_item);
                            rem.is_empty()
                        }
                        ClickMode::Throw => {
                            station_drops.push(out_item);
                            true
                        }
                        _ => false,
                    };
                    if taken {
                        handled_station_output = true;
                        if menu == MenuKind::Anvil {
                            if !creative {
                                p.vitals.deduct_levels(p.container.anvil_cost);
                                xp_vitals = Some(p.vitals);
                            }
                            p.container.station_slots[0] = ItemStack::EMPTY;
                            let consumed = p.container.anvil_right_consumed;
                            if consumed > 0 && !p.container.station_slots[1].is_empty() {
                                if p.container.station_slots[1].count <= consumed {
                                    p.container.station_slots[1] = ItemStack::EMPTY;
                                } else {
                                    p.container.station_slots[1].count -= consumed;
                                }
                            }
                            p.container.station_slots[2] = ItemStack::EMPTY;
                            p.container.anvil_rename.clear();
                            p.container.anvil_cost = 0;
                            p.container.anvil_right_consumed = 0;
                            if let Some(pos) = bpos {
                                // Vanilla 12% anvil degradation chance in Survival
                                let degrade_roll = (self.game_time.load(Ordering::Relaxed) as u64
                                    ^ (entity_id as u64 * 31))
                                    % 100;
                                let next_state =
                                    if !creative && degrade_roll < 12 {
                                        let cur_st = self.get_block(pos.0, pos.1, pos.2);
                                        let facing =
                                            generated_blocks::state_property(cur_st, "facing")
                                                .unwrap_or("north");
                                        match generated_blocks::block_by_state_id(cur_st)
                                            .map(|b| b.name)
                                        {
                                            Some("minecraft:anvil") => {
                                                generated_blocks::default_state_by_name(
                                                    "minecraft:chipped_anvil",
                                                )
                                                .and_then(|s| {
                                                    generated_blocks::with_state_property(
                                                        s, "facing", facing,
                                                    )
                                                })
                                            }
                                            Some("minecraft:chipped_anvil") => {
                                                generated_blocks::default_state_by_name(
                                                    "minecraft:damaged_anvil",
                                                )
                                                .and_then(|s| {
                                                    generated_blocks::with_state_property(
                                                        s, "facing", facing,
                                                    )
                                                })
                                            }
                                            Some("minecraft:damaged_anvil") => {
                                                Some(generated_blocks::default_state::AIR)
                                            }
                                            _ => None,
                                        }
                                    } else {
                                        None
                                    };
                                anvil_used = Some((pos, next_state));
                            }
                        } else if menu == MenuKind::Grindstone {
                            let refund = p.container.grindstone_xp_refund;
                            p.container.station_slots = [ItemStack::EMPTY; 4];
                            p.container.grindstone_xp_refund = 0;
                            if refund > 0 {
                                spawn_xp_orb = Some((
                                    [p.position[0], p.position[1] + 0.5, p.position[2]],
                                    refund,
                                ));
                            }
                            if let Some(pos) = bpos {
                                grindstone_used = Some(pos);
                            }
                        }
                    }
                } else {
                    handled_station_output = true;
                }
            } else {
                handled_station_output = true;
            }
        }

        // Intercept Smithing Table output slot (slot 3)
        if menu == MenuKind::Smithing
            && slot_num == 3
            && matches!(
                mode,
                ClickMode::Pickup | ClickMode::QuickMove | ClickMode::Throw
            )
        {
            let out_item = p.container.station_slots[3];
            if !out_item.is_empty() {
                let can_take = match mode {
                    ClickMode::Pickup => p.container.carried.is_empty(),
                    ClickMode::QuickMove | ClickMode::Throw => true,
                    _ => false,
                };
                if can_take {
                    let taken = match mode {
                        ClickMode::Pickup => {
                            p.container.carried = out_item;
                            true
                        }
                        ClickMode::QuickMove => p.inventory.insert(out_item).is_empty(),
                        ClickMode::Throw => {
                            station_drops.push(out_item);
                            true
                        }
                        _ => false,
                    };
                    if taken {
                        for st in p.container.station_slots.iter_mut().take(3) {
                            if !st.is_empty() {
                                if st.count <= 1 {
                                    *st = ItemStack::EMPTY;
                                } else {
                                    st.count -= 1;
                                }
                            }
                        }
                        p.container.station_slots[3] = ItemStack::EMPTY;
                    }
                }
            }
            handled_station_output = true;
        }

        let drops = if handled_station_output {
            station_drops
        } else {
            match menu {
                MenuKind::DoubleChest => {
                    let right_pos = bpos?;
                    let left_pos = ppos?;
                    let mut cguard = self.chests.write().expect("chests lock");
                    let mut combined = [ItemStack::EMPTY; 54];
                    combined[..27].copy_from_slice(&cguard.entry(right_pos).or_default().slots);
                    combined[27..54].copy_from_slice(&cguard.entry(left_pos).or_default().slots);
                    let drops = {
                        let mut view = WindowSlotView {
                            menu,
                            player_inv: &mut p.inventory,
                            container_slots: &mut combined,
                            craft_grid: &mut p.container.craft_grid,
                            carried: &mut p.container.carried,
                            drag_slots: &mut p.container.drag_slots,
                            drag_button: &mut p.container.drag_button,
                        };
                        view.apply_click(slot_num, button_num, mode)
                    };
                    cguard
                        .entry(right_pos)
                        .or_default()
                        .slots
                        .copy_from_slice(&combined[..27]);
                    cguard
                        .entry(left_pos)
                        .or_default()
                        .slots
                        .copy_from_slice(&combined[27..54]);
                    drop(cguard);
                    self.mark_chunk_dirty_at(right_pos);
                    self.mark_chunk_dirty_at(left_pos);
                    drops
                }
                MenuKind::Chest => {
                    let pos = bpos?;
                    let drops = {
                        let mut cguard = self.chests.write().expect("chests lock");
                        let chest = cguard.entry(pos).or_default();
                        let mut view = WindowSlotView {
                            menu,
                            player_inv: &mut p.inventory,
                            container_slots: &mut chest.slots,
                            craft_grid: &mut p.container.craft_grid,
                            carried: &mut p.container.carried,
                            drag_slots: &mut p.container.drag_slots,
                            drag_button: &mut p.container.drag_button,
                        };
                        view.apply_click(slot_num, button_num, mode)
                    };
                    self.mark_chunk_dirty_at(pos);
                    drops
                }
                MenuKind::EnderChest => {
                    let mut view = WindowSlotView {
                        menu,
                        player_inv: &mut p.inventory,
                        container_slots: &mut p.ender_chest,
                        craft_grid: &mut p.container.craft_grid,
                        carried: &mut p.container.carried,
                        drag_slots: &mut p.container.drag_slots,
                        drag_button: &mut p.container.drag_button,
                    };
                    view.apply_click(slot_num, button_num, mode)
                }
                MenuKind::ShulkerBox => {
                    let pos = bpos?;
                    let drops = {
                        let mut sguard = self.shulker_boxes.write().expect("shulker_boxes lock");
                        let box_slots = sguard.entry(pos).or_insert([ItemStack::EMPTY; 27]);
                        let mut view = WindowSlotView {
                            menu,
                            player_inv: &mut p.inventory,
                            container_slots: box_slots,
                            craft_grid: &mut p.container.craft_grid,
                            carried: &mut p.container.carried,
                            drag_slots: &mut p.container.drag_slots,
                            drag_button: &mut p.container.drag_button,
                        };
                        view.apply_click(slot_num, button_num, mode)
                    };
                    self.mark_chunk_dirty_at(pos);
                    drops
                }
                MenuKind::Generic3x3 => {
                    let pos = bpos?;
                    let drops = {
                        let mut dguard = self.dispensers.write().expect("dispensers lock");
                        let dslots = dguard.entry(pos).or_insert([ItemStack::EMPTY; 9]);
                        let mut view = WindowSlotView {
                            menu,
                            player_inv: &mut p.inventory,
                            container_slots: dslots,
                            craft_grid: &mut p.container.craft_grid,
                            carried: &mut p.container.carried,
                            drag_slots: &mut p.container.drag_slots,
                            drag_button: &mut p.container.drag_button,
                        };
                        view.apply_click(slot_num, button_num, mode)
                    };
                    self.mark_chunk_dirty_at(pos);
                    drops
                }
                MenuKind::Crafter => {
                    let pos = bpos?;
                    let drops = {
                        let mut cguard = self.crafters.write().expect("crafters lock");
                        let cslots = cguard.entry(pos).or_insert([ItemStack::EMPTY; 9]);
                        let mut view = WindowSlotView {
                            menu,
                            player_inv: &mut p.inventory,
                            container_slots: cslots,
                            craft_grid: &mut p.container.craft_grid,
                            carried: &mut p.container.carried,
                            drag_slots: &mut p.container.drag_slots,
                            drag_button: &mut p.container.drag_button,
                        };
                        view.apply_click(slot_num, button_num, mode)
                    };
                    self.mark_chunk_dirty_at(pos);
                    drops
                }
                MenuKind::Hopper => {
                    let pos = bpos?;
                    let drops = {
                        let mut hguard = self.hoppers.write().expect("hoppers lock");
                        let hopper = hguard.entry(pos).or_default();
                        let mut view = WindowSlotView {
                            menu,
                            player_inv: &mut p.inventory,
                            container_slots: &mut hopper.slots,
                            craft_grid: &mut p.container.craft_grid,
                            carried: &mut p.container.carried,
                            drag_slots: &mut p.container.drag_slots,
                            drag_button: &mut p.container.drag_button,
                        };
                        view.apply_click(slot_num, button_num, mode)
                    };
                    self.mark_chunk_dirty_at(pos);
                    drops
                }
                MenuKind::Furnace | MenuKind::Smoker | MenuKind::BlastFurnace => {
                    let pos = bpos?;
                    let drops = {
                        let mut fguard = self.furnaces.write().expect("furnaces lock");
                        let furnace = fguard.entry(pos).or_default();
                        let mut fslots = [furnace.input, furnace.fuel, furnace.output];
                        let drops = {
                            let mut view = WindowSlotView {
                                menu,
                                player_inv: &mut p.inventory,
                                container_slots: &mut fslots,
                                craft_grid: &mut p.container.craft_grid,
                                carried: &mut p.container.carried,
                                drag_slots: &mut p.container.drag_slots,
                                drag_button: &mut p.container.drag_button,
                            };
                            view.apply_click(slot_num, button_num, mode)
                        };
                        furnace.input = fslots[0];
                        furnace.fuel = fslots[1];
                        furnace.output = fslots[2];
                        drops
                    };
                    self.mark_chunk_dirty_at(pos);
                    drops
                }
                MenuKind::BrewingStand => {
                    let pos = bpos?;
                    let drops = {
                        let mut bguard = self.brewing_stands.write().expect("brewing_stands lock");
                        let stand = bguard.entry(pos).or_default();
                        let mut bslots = stand.items;
                        let drops = {
                            let mut view = WindowSlotView {
                                menu,
                                player_inv: &mut p.inventory,
                                container_slots: &mut bslots,
                                craft_grid: &mut p.container.craft_grid,
                                carried: &mut p.container.carried,
                                drag_slots: &mut p.container.drag_slots,
                                drag_button: &mut p.container.drag_button,
                            };
                            view.apply_click(slot_num, button_num, mode)
                        };
                        stand.items = bslots;
                        extra_data.extend_from_slice(&[
                            (0, stand.brew_time as i16),
                            (1, stand.fuel as i16),
                            (2, stand.total_brew_time as i16),
                            (3, stand.total_fuel as i16),
                        ]);
                        drops
                    };
                    self.mark_chunk_dirty_at(pos);
                    drops
                }
                MenuKind::Beacon => {
                    let pos = bpos?;
                    let drops = {
                        let mut bguard = self.beacons.write().expect("beacons lock");
                        let beacon = bguard.entry(pos).or_default();
                        let mut bslots = [beacon.payment];
                        let drops = {
                            let mut view = WindowSlotView {
                                menu,
                                player_inv: &mut p.inventory,
                                container_slots: &mut bslots,
                                craft_grid: &mut p.container.craft_grid,
                                carried: &mut p.container.carried,
                                drag_slots: &mut p.container.drag_slots,
                                drag_button: &mut p.container.drag_button,
                            };
                            view.apply_click(slot_num, button_num, mode)
                        };
                        beacon.payment = bslots[0];
                        extra_data.extend_from_slice(&[
                            (0, i16::from(beacon.levels)),
                            (1, beacon.primary_effect.map(|v| v as i16).unwrap_or(-1)),
                            (2, beacon.secondary_effect.map(|v| v as i16).unwrap_or(-1)),
                        ]);
                        drops
                    };
                    self.mark_chunk_dirty_at(pos);
                    drops
                }
                MenuKind::Merchant => {
                    let mut view = WindowSlotView {
                        menu,
                        player_inv: &mut p.inventory,
                        container_slots: &mut p.container.station_slots[..3],
                        craft_grid: &mut p.container.craft_grid,
                        carried: &mut p.container.carried,
                        drag_slots: &mut p.container.drag_slots,
                        drag_button: &mut p.container.drag_button,
                    };
                    view.apply_click(slot_num, button_num, mode)
                }
                MenuKind::Smithing => {
                    let mut view = WindowSlotView {
                        menu,
                        player_inv: &mut p.inventory,
                        container_slots: &mut p.container.station_slots[..4],
                        craft_grid: &mut p.container.craft_grid,
                        carried: &mut p.container.carried,
                        drag_slots: &mut p.container.drag_slots,
                        drag_button: &mut p.container.drag_button,
                    };
                    view.apply_click(slot_num, button_num, mode)
                }
                MenuKind::Enchantment => {
                    let mut view = WindowSlotView {
                        menu,
                        player_inv: &mut p.inventory,
                        container_slots: &mut p.container.station_slots[..2],
                        craft_grid: &mut p.container.craft_grid,
                        carried: &mut p.container.carried,
                        drag_slots: &mut p.container.drag_slots,
                        drag_button: &mut p.container.drag_button,
                    };
                    view.apply_click(slot_num, button_num, mode)
                }
                MenuKind::Anvil | MenuKind::Grindstone => {
                    let mut view = WindowSlotView {
                        menu,
                        player_inv: &mut p.inventory,
                        container_slots: &mut p.container.station_slots[..3],
                        craft_grid: &mut p.container.craft_grid,
                        carried: &mut p.container.carried,
                        drag_slots: &mut p.container.drag_slots,
                        drag_button: &mut p.container.drag_button,
                    };
                    view.apply_click(slot_num, button_num, mode)
                }
                _ => {
                    let mut view = WindowSlotView {
                        menu,
                        player_inv: &mut p.inventory,
                        container_slots: &mut [],
                        craft_grid: &mut p.container.craft_grid,
                        carried: &mut p.container.carried,
                        drag_slots: &mut p.container.drag_slots,
                        drag_button: &mut p.container.drag_button,
                    };
                    view.apply_click(slot_num, button_num, mode)
                }
            }
        };

        // Recompute Enchanting offers / Anvil preview / Grindstone preview / Smithing output after any slot change
        match menu {
            MenuKind::Smithing => {
                p.container.station_slots[3] = compute_smithing_output(
                    p.container.station_slots[0],
                    p.container.station_slots[1],
                    p.container.station_slots[2],
                )
                .unwrap_or(ItemStack::EMPTY);
            }
            MenuKind::Enchantment => {
                p.container.enchant_offers = compute_enchant_offers(
                    p.enchantment_seed,
                    p.container.enchant_bookshelves,
                    p.container.station_slots[0],
                );
                extra_data.extend_from_slice(&p.container.enchant_offers.to_data_slots());
            }
            MenuKind::Anvil => {
                if let Some(res) = compute_anvil_output(
                    p.container.station_slots[0],
                    p.container.station_slots[1],
                    &p.container.anvil_rename,
                    p.game_mode == GameMode::Creative,
                ) {
                    p.container.station_slots[2] = res.output;
                    p.container.anvil_cost = res.xp_cost;
                    p.container.anvil_right_consumed = res.right_consumed;
                } else {
                    p.container.station_slots[2] = ItemStack::EMPTY;
                    p.container.anvil_cost = 0;
                    p.container.anvil_right_consumed = 0;
                }
                extra_data.push((0, p.container.anvil_cost as i16));
            }
            MenuKind::Grindstone => {
                if let Some(res) = compute_grindstone_output(
                    p.container.station_slots[0],
                    p.container.station_slots[1],
                ) {
                    p.container.station_slots[2] = res.output;
                    p.container.grindstone_xp_refund = res.xp_refund;
                } else {
                    p.container.station_slots[2] = ItemStack::EMPTY;
                    p.container.grindstone_xp_refund = 0;
                }
            }
            _ => {}
        }

        let snapshot = match menu {
            MenuKind::DoubleChest => {
                let right_pos = bpos?;
                let left_pos = ppos?;
                let mut cguard = self.chests.write().expect("chests lock");
                let mut combined = [ItemStack::EMPTY; 54];
                combined[..27].copy_from_slice(&cguard.entry(right_pos).or_default().slots);
                combined[27..54].copy_from_slice(&cguard.entry(left_pos).or_default().slots);
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut combined,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::Chest => {
                let pos = bpos?;
                let mut cguard = self.chests.write().expect("chests lock");
                let chest = cguard.entry(pos).or_default();
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut chest.slots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::EnderChest => WindowSlotView {
                menu,
                player_inv: &mut p.inventory,
                container_slots: &mut p.ender_chest,
                craft_grid: &mut p.container.craft_grid,
                carried: &mut p.container.carried,
                drag_slots: &mut p.container.drag_slots,
                drag_button: &mut p.container.drag_button,
            }
            .snapshot_all_slots(),
            MenuKind::ShulkerBox => {
                let pos = bpos?;
                let mut sguard = self.shulker_boxes.write().expect("shulker_boxes lock");
                let box_slots = sguard.entry(pos).or_insert([ItemStack::EMPTY; 27]);
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: box_slots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::Generic3x3 => {
                let pos = bpos?;
                let mut dguard = self.dispensers.write().expect("dispensers lock");
                let dslots = dguard.entry(pos).or_insert([ItemStack::EMPTY; 9]);
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: dslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::Crafter => {
                let pos = bpos?;
                let mut cguard = self.crafters.write().expect("crafters lock");
                let cslots = cguard.entry(pos).or_insert([ItemStack::EMPTY; 9]);
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: cslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::Hopper => {
                let pos = bpos?;
                let mut hguard = self.hoppers.write().expect("hoppers lock");
                let hopper = hguard.entry(pos).or_default();
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut hopper.slots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::Furnace | MenuKind::Smoker | MenuKind::BlastFurnace => {
                let pos = bpos?;
                let mut fguard = self.furnaces.write().expect("furnaces lock");
                let furnace = fguard.entry(pos).or_default();
                let mut fslots = [furnace.input, furnace.fuel, furnace.output];
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut fslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::BrewingStand => {
                let pos = bpos?;
                let mut bguard = self.brewing_stands.write().expect("brewing_stands lock");
                let stand = bguard.entry(pos).or_default();
                let mut bslots = stand.items;
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut bslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::Beacon => {
                let pos = bpos?;
                let mut bguard = self.beacons.write().expect("beacons lock");
                let beacon = bguard.entry(pos).or_default();
                let mut bslots = [beacon.payment];
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut bslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::Merchant => WindowSlotView {
                menu,
                player_inv: &mut p.inventory,
                container_slots: &mut p.container.station_slots[..3],
                craft_grid: &mut p.container.craft_grid,
                carried: &mut p.container.carried,
                drag_slots: &mut p.container.drag_slots,
                drag_button: &mut p.container.drag_button,
            }
            .snapshot_all_slots(),
            MenuKind::Smithing => WindowSlotView {
                menu,
                player_inv: &mut p.inventory,
                container_slots: &mut p.container.station_slots[..4],
                craft_grid: &mut p.container.craft_grid,
                carried: &mut p.container.carried,
                drag_slots: &mut p.container.drag_slots,
                drag_button: &mut p.container.drag_button,
            }
            .snapshot_all_slots(),
            MenuKind::Enchantment => WindowSlotView {
                menu,
                player_inv: &mut p.inventory,
                container_slots: &mut p.container.station_slots[..2],
                craft_grid: &mut p.container.craft_grid,
                carried: &mut p.container.carried,
                drag_slots: &mut p.container.drag_slots,
                drag_button: &mut p.container.drag_button,
            }
            .snapshot_all_slots(),
            MenuKind::Anvil | MenuKind::Grindstone => WindowSlotView {
                menu,
                player_inv: &mut p.inventory,
                container_slots: &mut p.container.station_slots[..3],
                craft_grid: &mut p.container.craft_grid,
                carried: &mut p.container.carried,
                drag_slots: &mut p.container.drag_slots,
                drag_button: &mut p.container.drag_button,
            }
            .snapshot_all_slots(),
            _ => WindowSlotView {
                menu,
                player_inv: &mut p.inventory,
                container_slots: &mut [],
                craft_grid: &mut p.container.craft_grid,
                carried: &mut p.container.carried,
                drag_slots: &mut p.container.drag_slots,
                drag_button: &mut p.container.drag_button,
            }
            .snapshot_all_slots(),
        };

        Some(ContainerClickOutcome {
            state_id: new_state_id,
            slots: snapshot,
            carried: p.container.carried,
            drops,
            extra_data,
            xp_vitals,
            spawn_xp_orb,
            anvil_used,
            grindstone_used,
        })
    }

    /// Handles `c2s::CONTAINER_BUTTON_CLICK` (`0x11`) on an open Enchanting Table (`button_id = 0..=2`).
    pub fn apply_enchant_button_click(
        &self,
        entity_id: i32,
        container_id: i32,
        button_id: i32,
    ) -> Option<EnchantButtonOutcome> {
        if !(0..3).contains(&button_id) {
            return None;
        }
        let slot = button_id as usize;
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        if p.container.container_id != container_id || p.container.menu != MenuKind::Enchantment {
            return None;
        }
        let cost = i32::from(p.container.enchant_offers.costs[slot]);
        let lapis_cost = (slot as u8) + 1;
        let creative = p.game_mode == GameMode::Creative;
        let target = p.container.station_slots[0];
        let lapis = p.container.station_slots[1];
        if cost <= 0 || target.is_empty() || target.has_enchantments() {
            return None;
        }
        if !creative {
            if p.vitals.xp_level < cost {
                return None;
            }
            if lapis.item_id != solara_data::generated_items::id::LAPIS_LAZULI
                || lapis.count < lapis_cost
            {
                return None;
            }
        }
        let rolled = roll_enchantments_for_slot(p.enchantment_seed, slot, cost, target);
        if rolled.is_empty() {
            return None;
        }

        let mut enchanted = if target.item_id == solara_data::generated_items::id::BOOK {
            ItemStack::new(solara_data::generated_items::id::ENCHANTED_BOOK, 1)
        } else {
            target
        };
        for (eid, lvl) in rolled {
            enchanted.add_enchantment(eid, lvl);
        }
        p.container.station_slots[0] = enchanted;

        if !creative {
            p.vitals.deduct_levels(i32::from(lapis_cost));
            if p.container.station_slots[1].count <= lapis_cost {
                p.container.station_slots[1] = ItemStack::EMPTY;
            } else {
                p.container.station_slots[1].count -= lapis_cost;
            }
        }

        // Rotate deterministic player enchantment seed
        p.enchantment_seed = p
            .enchantment_seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        p.container.enchant_offers = compute_enchant_offers(
            p.enchantment_seed,
            p.container.enchant_bookshelves,
            p.container.station_slots[0],
        );
        p.container.state_id = p.container.state_id.wrapping_add(1).max(1);
        let state_id = p.container.state_id;
        let extra_data = p.container.enchant_offers.to_data_slots().to_vec();
        let table_pos = p.container.block_pos.unwrap_or((0, 0, 0));
        let vitals = p.vitals;
        let carried = p.container.carried;
        let slots = WindowSlotView {
            menu: MenuKind::Enchantment,
            player_inv: &mut p.inventory,
            container_slots: &mut p.container.station_slots[..2],
            craft_grid: &mut p.container.craft_grid,
            carried: &mut p.container.carried,
            drag_slots: &mut p.container.drag_slots,
            drag_button: &mut p.container.drag_button,
        }
        .snapshot_all_slots();

        Some(EnchantButtonOutcome {
            container_id,
            state_id,
            slots,
            carried,
            extra_data,
            vitals,
            table_pos,
        })
    }

    /// Handles `c2s::RENAME_ITEM` (`0x31`) while an Anvil window is open.
    pub fn apply_anvil_rename(&self, entity_id: i32, raw_name: &str) -> Option<AnvilRenameOutcome> {
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        if p.container.menu != MenuKind::Anvil {
            return None;
        }
        let clean: String = raw_name
            .chars()
            .filter(|c| !c.is_control() && *c != '§')
            .take(50)
            .collect();
        p.container.anvil_rename = clean;
        if let Some(res) = compute_anvil_output(
            p.container.station_slots[0],
            p.container.station_slots[1],
            &p.container.anvil_rename,
            p.game_mode == GameMode::Creative,
        ) {
            p.container.station_slots[2] = res.output;
            p.container.anvil_cost = res.xp_cost;
            p.container.anvil_right_consumed = res.right_consumed;
        } else {
            p.container.station_slots[2] = ItemStack::EMPTY;
            p.container.anvil_cost = 0;
            p.container.anvil_right_consumed = 0;
        }
        p.container.state_id = p.container.state_id.wrapping_add(1).max(1);
        Some(AnvilRenameOutcome {
            container_id: p.container.container_id,
            state_id: p.container.state_id,
            output_slot: p.container.station_slots[2],
            cost: p.container.anvil_cost as i16,
        })
    }

    /// Handles right-clicking a mob or vehicle (`c2s::INTERACT = 0x1A`).
    pub fn interact_mob(
        &self,
        player_id: i32,
        target_eid: i32,
        secondary: bool,
        rng_seed: u64,
    ) -> Option<MobInteractOutcome> {
        let (held, sel_slot, creative, ppos) = {
            let pguard = self.players.read().expect("players lock");
            let p = pguard.get(&player_id)?;
            (
                p.inventory.held_stack(),
                p.inventory.selected_hotbar.min(8),
                p.game_mode == GameMode::Creative,
                p.position,
            )
        };

        // 0. Check Boats / Minecarts first
        {
            let mut vguard = self.vehicles.write().expect("vehicles lock");
            if let Some(veh) = vguard.get_mut(&target_eid) {
                let d2 = (ppos[0] - veh.position[0]).powi(2)
                    + (ppos[1] - veh.position[1]).powi(2)
                    + (ppos[2] - veh.position[2]).powi(2);
                if d2 <= 6.5 * 6.5 && veh.add_passenger(player_id) {
                    let passengers = veh.passengers.clone();
                    let vpos = veh.position;
                    let vyaw = veh.yaw_deg;
                    drop(vguard);
                    if let Some(p) = self
                        .players
                        .write()
                        .expect("players lock")
                        .get_mut(&player_id)
                    {
                        p.riding_entity_id = Some(target_eid);
                        p.position = [vpos[0], vpos[1] + 0.35, vpos[2]];
                    }
                    return Some(MobInteractOutcome::MountedEntity {
                        vehicle_id: target_eid,
                        passengers,
                        pos: vpos,
                        yaw: vyaw,
                    });
                }
                return None;
            }
        }

        let mut mguard = self.mobs.write().expect("mobs lock");
        let mob = mguard.get_mut(&target_eid)?;
        let dist_sq = (ppos[0] - mob.position[0]).powi(2)
            + (ppos[1] - mob.position[1]).powi(2)
            + (ppos[2] - mob.position[2]).powi(2);
        if dist_sq > 6.5 * 6.5 {
            return None;
        }

        // 0.2 Villager & Wandering Trader opening Merchant screen
        if mob.kind.is_villager_like() {
            let v_opt = self
                .villagers
                .read()
                .expect("villagers lock")
                .get(&target_eid)
                .cloned();
            drop(mguard);
            if let Some(v) = v_opt
                && (v.is_wandering || v.profession.can_trade())
            {
                let mut pguard = self.players.write().expect("players lock");
                let p = pguard.get_mut(&player_id)?;
                let cid = p.next_window_id;
                p.next_window_id = if cid >= 100 { 1 } else { cid + 1 };
                p.container.container_id = cid;
                p.container.state_id = p.container.state_id.wrapping_add(1);
                p.container.menu = MenuKind::Merchant;
                p.container.block_pos = None;
                p.container.merchant_entity_id = Some(target_eid);
                p.container.selected_trade_idx = None;
                p.container.station_slots = [ItemStack::EMPTY; 4];
                let hero_lvl = p
                    .effects
                    .amplifier_of(solara_data::generated_effects::id::HERO_OF_THE_VILLAGE)
                    .map(|a| a + 1);
                let offers = v
                    .personalized_trades(p.uuid, hero_lvl)
                    .into_iter()
                    .map(|t| server_protocol::survival::MerchantOfferWire {
                        cost_a_item: t.cost_a_item,
                        cost_a_count: t.cost_a_count,
                        cost_b_item: t.cost_b_item,
                        cost_b_count: t.cost_b_count,
                        result_item: t.result_item,
                        result_count: t.result_count,
                        uses: t.uses,
                        max_uses: t.max_uses,
                        xp_reward: t.xp_reward,
                        special_price_diff: t.special_price_diff,
                        price_multiplier: t.price_multiplier,
                        demand: t.demand,
                    })
                    .collect();
                let slots = WindowSlotView {
                    menu: MenuKind::Merchant,
                    player_inv: &mut p.inventory,
                    container_slots: &mut p.container.station_slots[..3],
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots();
                let title = if v.is_wandering {
                    "Wandering Trader".to_string()
                } else {
                    v.profession.display_name().to_string()
                };
                return Some(MobInteractOutcome::OpenMerchant {
                    container_id: cid,
                    state_id: p.container.state_id,
                    title,
                    offers,
                    level: i32::from(v.level),
                    xp: v.xp,
                    is_wandering: v.is_wandering,
                    slots,
                });
            }
            return None;
        }

        // 0.5 Piglin bartering (right-click adult Piglin with Gold Ingot)
        if mob.kind == MobKind::Piglin && mob.try_start_piglin_barter(held.item_id) {
            drop(mguard);
            let mut pguard = self.players.write().expect("players lock");
            let p = pguard.get_mut(&player_id)?;
            let updated_held = if creative {
                None
            } else {
                Some((
                    sel_slot,
                    p.inventory
                        .consume_slot(sel_slot, 1)
                        .unwrap_or(ItemStack::EMPTY),
                ))
            };
            return Some(MobInteractOutcome::StartedBarter {
                mob_id: target_eid,
                updated_held,
            });
        }

        // 1. Lead attach/detach on passive or equine mobs
        if held.item_id == solara_data::generated_items::id::LEAD && !mob.kind.is_hostile() {
            if mob.leash_holder_eid == Some(player_id) {
                mob.leash_holder_eid = None;
                return Some(MobInteractOutcome::LeashedMob {
                    mob_id: target_eid,
                    holder_eid: 0,
                    updated_held: None,
                });
            }
            mob.leash_holder_eid = Some(player_id);
            drop(mguard);
            let mut updated_held = None;
            if !creative {
                let mut pguard = self.players.write().expect("players lock");
                if let Some(p) = pguard.get_mut(&player_id) {
                    let after = p
                        .inventory
                        .consume_slot(sel_slot, 1)
                        .unwrap_or(p.inventory.main[sel_slot]);
                    updated_held = Some((sel_slot, after));
                }
            }
            return Some(MobInteractOutcome::LeashedMob {
                mob_id: target_eid,
                holder_eid: player_id,
                updated_held,
            });
        }
        if held.is_empty() && mob.leash_holder_eid == Some(player_id) && !mob.kind.is_equine() {
            mob.leash_holder_eid = None;
            return Some(MobInteractOutcome::LeashedMob {
                mob_id: target_eid,
                holder_eid: 0,
                updated_held: None,
            });
        }

        // 2. Equine interactions (Horse, Donkey, Mule): feed/tame, saddle, horse_armor, chest, mount/inventory
        if mob.kind.is_equine() {
            if secondary && mob.tamed {
                return Some(MobInteractOutcome::OpenMountInventory {
                    mount_eid: target_eid,
                });
            }
            if !held.is_empty() {
                if mob.tamed
                    && held.item_id == solara_data::generated_items::id::SADDLE
                    && !mob.saddle_equipped
                {
                    mob.saddle_equipped = true;
                    let (kind, variant, tamed, has_chest, armor) = (
                        mob.kind,
                        mob.horse_variant,
                        mob.tamed,
                        mob.kind.is_chested_equine().then_some(mob.has_chest),
                        mob.horse_armor_item,
                    );
                    drop(mguard);
                    let mut pguard = self.players.write().expect("players lock");
                    let p = pguard.get_mut(&player_id)?;
                    let updated = if creative {
                        p.inventory.main[sel_slot]
                    } else {
                        p.inventory
                            .consume_slot(sel_slot, 1)
                            .unwrap_or(ItemStack::EMPTY)
                    };
                    return Some(MobInteractOutcome::EquippedMount {
                        mob_id: target_eid,
                        kind,
                        variant,
                        tamed,
                        has_chest,
                        saddle: true,
                        armor_item: armor,
                        updated_held: (sel_slot, updated),
                    });
                }
                if mob.tamed
                    && mob.kind == MobKind::Horse
                    && WorldMob::horse_armor_item_valid(held.item_id)
                {
                    mob.horse_armor_item = held.item_id;
                    let (variant, tamed, saddle, armor) = (
                        mob.horse_variant,
                        mob.tamed,
                        mob.saddle_equipped,
                        mob.horse_armor_item,
                    );
                    drop(mguard);
                    let mut pguard = self.players.write().expect("players lock");
                    let p = pguard.get_mut(&player_id)?;
                    let updated = if creative {
                        p.inventory.main[sel_slot]
                    } else {
                        p.inventory
                            .consume_slot(sel_slot, 1)
                            .unwrap_or(ItemStack::EMPTY)
                    };
                    return Some(MobInteractOutcome::EquippedMount {
                        mob_id: target_eid,
                        kind: MobKind::Horse,
                        variant,
                        tamed,
                        has_chest: None,
                        saddle,
                        armor_item: armor,
                        updated_held: (sel_slot, updated),
                    });
                }
                if mob.tamed
                    && mob.kind.is_chested_equine()
                    && held.item_id == solara_data::generated_items::id::CHEST
                    && !mob.has_chest
                {
                    mob.has_chest = true;
                    let (kind, tamed, saddle) = (mob.kind, mob.tamed, mob.saddle_equipped);
                    drop(mguard);
                    let mut pguard = self.players.write().expect("players lock");
                    let p = pguard.get_mut(&player_id)?;
                    let updated = if creative {
                        p.inventory.main[sel_slot]
                    } else {
                        p.inventory
                            .consume_slot(sel_slot, 1)
                            .unwrap_or(ItemStack::EMPTY)
                    };
                    return Some(MobInteractOutcome::EquippedMount {
                        mob_id: target_eid,
                        kind,
                        variant: 0,
                        tamed,
                        has_chest: Some(true),
                        saddle,
                        armor_item: 0,
                        updated_held: (sel_slot, updated),
                    });
                }
                if mob.try_feed_equine(held.item_id) {
                    if mob.tamed {
                        let _ = mob.try_feed_breeding_food(held.item_id);
                    }
                    let (kind, variant, tamed, has_chest) = (
                        mob.kind,
                        mob.horse_variant,
                        mob.tamed,
                        mob.kind.is_chested_equine().then_some(mob.has_chest),
                    );
                    drop(mguard);
                    let mut pguard = self.players.write().expect("players lock");
                    let p = pguard.get_mut(&player_id)?;
                    let updated = if creative {
                        p.inventory.main[sel_slot]
                    } else {
                        p.inventory
                            .consume_slot(sel_slot, 1)
                            .unwrap_or(p.inventory.main[sel_slot])
                    };
                    return Some(MobInteractOutcome::TamedEquine {
                        mob_id: target_eid,
                        kind,
                        variant,
                        tamed,
                        has_chest,
                        updated_held: Some((sel_slot, updated)),
                    });
                }
            }
            if !mob.is_baby && mob.rider_entity_id.is_none() {
                mob.rider_entity_id = Some(player_id);
                let _newly_tamed = mob.try_tame_step(35);
                let mpos = mob.position;
                let myaw = mob.yaw_deg;
                drop(mguard);
                if let Some(p) = self
                    .players
                    .write()
                    .expect("players lock")
                    .get_mut(&player_id)
                {
                    p.riding_entity_id = Some(target_eid);
                    p.position = [mpos[0], mpos[1] + 1.0, mpos[2]];
                }
                return Some(MobInteractOutcome::MountedEntity {
                    vehicle_id: target_eid,
                    passengers: vec![player_id],
                    pos: mpos,
                    yaw: myaw,
                });
            }
        }

        if held.is_empty() {
            return None;
        }

        // 3. Shears on Sheep or Bogged
        if held.item_id == solara_data::generated_items::id::SHEARS
            && let Some(wool_count) = mob.try_shear(rng_seed)
        {
            let mob_pos = mob.position;
            let drop_item_id = if mob.kind == MobKind::Bogged {
                if rng_seed.is_multiple_of(2) {
                    solara_data::generated_items::id::BROWN_MUSHROOM
                } else {
                    solara_data::generated_items::id::RED_MUSHROOM
                }
            } else {
                solara_data::generated_items::id::WHITE_WOOL
            };
            drop(mguard);
            let updated_held = if !creative {
                let mut pguard = self.players.write().expect("players lock");
                pguard
                    .get_mut(&player_id)
                    .and_then(|p| {
                        p.inventory
                            .damage_held_item_with_roll(1, (rng_seed % 100) as u8)
                    })
                    .map(|(s, st, _)| (s, st))
            } else {
                None
            };
            return Some(MobInteractOutcome::ShearedSheep {
                mob_id: target_eid,
                mob_pos,
                wool_count,
                drop_item_id,
                updated_held,
            });
        }

        // 4. Breeding food on Cow / Sheep / Pig / Chicken
        let was_baby = mob.is_baby;
        if let Some(entered_love) = mob.try_feed_breeding_food(held.item_id) {
            let grew_up = was_baby && !mob.is_baby;
            let sheared_opt = (mob.kind == MobKind::Sheep).then_some(mob.sheared);
            drop(mguard);
            let mut pguard = self.players.write().expect("players lock");
            let p = pguard.get_mut(&player_id)?;
            let updated = if creative {
                p.inventory.main[sel_slot]
            } else {
                p.inventory
                    .consume_slot(sel_slot, 1)
                    .unwrap_or(p.inventory.main[sel_slot])
            };
            return if entered_love {
                Some(MobInteractOutcome::EnteredLove {
                    mob_id: target_eid,
                    updated_held: (sel_slot, updated),
                })
            } else {
                Some(MobInteractOutcome::FedBaby {
                    mob_id: target_eid,
                    grew_up,
                    sheared_opt,
                    updated_held: (sel_slot, updated),
                })
            };
        }

        None
    }

    /// Swaps the player's currently selected hotbar slot (`0..=8`) with the offhand slot (`40`).
    pub fn swap_player_offhand(
        &self,
        entity_id: i32,
        held_slot: usize,
    ) -> Option<(ItemStack, ItemStack)> {
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        let slot = held_slot.min(8);
        std::mem::swap(&mut p.inventory.main[slot], &mut p.inventory.offhand);
        Some((p.inventory.main[slot], p.inventory.offhand))
    }

    /// Closes an open container only when `cid` matches the active window (ignoring stale closes).
    pub fn close_player_container_if_id(
        &self,
        entity_id: i32,
        cid: i32,
    ) -> (Vec<ItemStack>, Option<PlayerInventory>) {
        let active = self
            .players
            .read()
            .expect("players lock")
            .get(&entity_id)
            .map(|p| p.container.container_id);
        match active {
            Some(cur) if cur == cid => self.close_player_container(entity_id),
            _ => (Vec::new(), None),
        }
    }

    /// Closes any open container window (`c2s::CONTAINER_CLOSE`), returning craft-grid / station / cursor items
    /// to player inventory (and returning any overflow items to drop in the world).
    pub fn close_player_container(
        &self,
        entity_id: i32,
    ) -> (Vec<ItemStack>, Option<PlayerInventory>) {
        let mut pguard = self.players.write().expect("players lock");
        let Some(p) = pguard.get_mut(&entity_id) else {
            return (Vec::new(), None);
        };
        p.mount_screen_eid = None;
        let mut overflow = Vec::new();
        for st in &mut p.container.craft_grid {
            if !st.is_empty() {
                let rem = p.inventory.insert(*st);
                if !rem.is_empty() {
                    overflow.push(rem);
                }
                *st = ItemStack::EMPTY;
            }
        }
        // Return Enchanting / Anvil / Grindstone / Smithing input slots (0..3; never output preview!)
        let return_count = if p.container.menu == MenuKind::Smithing {
            3
        } else {
            2
        };
        for st in &mut p.container.station_slots[..return_count] {
            if !st.is_empty() {
                let rem = p.inventory.insert(*st);
                if !rem.is_empty() {
                    overflow.push(rem);
                }
                *st = ItemStack::EMPTY;
            }
        }
        p.container.station_slots[2] = ItemStack::EMPTY;
        p.container.station_slots[3] = ItemStack::EMPTY;
        if !p.container.carried.is_empty() {
            let rem = p.inventory.insert(p.container.carried);
            if !rem.is_empty() {
                overflow.push(rem);
            }
            p.container.carried = ItemStack::EMPTY;
        }
        p.container.container_id = 0;
        p.container.menu = MenuKind::Player;
        p.container.block_pos = None;
        p.container.partner_pos = None;
        p.container.anvil_rename.clear();
        p.container.anvil_cost = 0;
        p.container.grindstone_xp_refund = 0;
        p.container.drag_slots.clear();
        (overflow, Some(p.inventory.clone()))
    }

    /// Applies melee damage & knockback against a `WorldMob`. Returns `(mob, hurt_yaw_deg, died)`.
    pub fn attack_mob(
        &self,
        mob_id: i32,
        attacker_pos: [f64; 3],
        damage: f32,
    ) -> Option<(WorldMob, f32, bool)> {
        let mut guard = self.mobs.write().expect("mobs lock");
        let mob = guard.get_mut(&mob_id)?;
        let (kb, hurt_yaw) = compute_melee_knockback(attacker_pos, mob.position, 0.55);
        mob.health = (mob.health - damage).max(0.0);
        let nx = mob.position[0] + kb[0];
        let nz = mob.position[2] + kb[2];
        let sy = (self
            .generator
            .surface_height(nx.floor() as i32, nz.floor() as i32)
            + 1) as f64;
        mob.position = [nx, sy, nz];
        let snapshot = mob.clone();
        let died = snapshot.health <= 0.0;
        if died {
            guard.remove(&mob_id);
            self.villagers
                .write()
                .expect("villagers lock")
                .remove(&mob_id);
            self.warden_brains
                .write()
                .expect("warden_brains lock")
                .remove(&mob_id);
            self.breeze_brains
                .write()
                .expect("breeze_brains lock")
                .remove(&mob_id);
            if snapshot.kind.is_raider()
                && let Some(raid) = self.active_raid.write().expect("active_raid lock").as_mut()
            {
                raid.on_raider_removed(mob_id);
            }
        }
        Some((snapshot, hurt_yaw, died))
    }

    /// Applies melee PvP damage & knockback against an online player.
    /// Returns `(updated_victim, damage_dealt, hurt_yaw_deg)`.
    pub fn attack_player(
        &self,
        victim_id: i32,
        attacker_pos: [f64; 3],
        damage: f32,
    ) -> Option<(ConnectedPlayer, f32, f32)> {
        let mut guard = self.players.write().expect("players lock");
        let victim = guard.get_mut(&victim_id)?;
        if matches!(victim.game_mode, GameMode::Creative | GameMode::Spectator) {
            return None;
        }
        let shield_mult =
            if victim.inventory.held_stack().item_id == solara_data::generated_items::id::SHIELD {
                0.50
            } else {
                1.0
            };
        let eff_dmg = damage * shield_mult * victim.effects.damage_resistance_multiplier();
        let armor_pts = victim.inventory.total_armor_points();
        let epf = victim.inventory.total_protection_epf();
        let dealt = victim
            .vitals
            .apply_damage_with_armor_and_epf(eff_dmg, armor_pts, epf);
        if dealt <= 0.0 {
            return None;
        }
        let roll = (self.game_time.load(Ordering::Relaxed) as u8).wrapping_add(victim_id as u8);
        if shield_mult < 1.0 {
            let _ = victim.inventory.damage_held_item_with_roll(1, roll);
        }
        let _ = victim.inventory.damage_armor_pieces_with_roll(1, roll);
        let (kb, hurt_yaw) = compute_melee_knockback(attacker_pos, victim.position, 0.50);
        victim.position[0] += kb[0];
        victim.position[1] += kb[1];
        victim.position[2] += kb[2];
        Some((victim.clone(), dealt, hurt_yaw))
    }

    /// Steps mob wandering/pursuit AI, hostile zombie melee hits, floating item auto-pickup,
    /// and player natural health regeneration for one tick (`50 ms`).
    pub fn step_mobs_and_vitals(&self, tick_number: u64) -> WorldTickOutcome {
        let mut out = WorldTickOutcome::default();

        let (survival_targets, player_fluid_env, player_positions) = {
            let snapshots: Vec<(i32, [f64; 3], bool, GameMode, bool)> = {
                let pguard = self.players.read().expect("players lock");
                pguard
                    .values()
                    .map(|p| {
                        (
                            p.entity_id,
                            p.position,
                            p.sneaking,
                            p.game_mode,
                            p.vitals.is_dead(),
                        )
                    })
                    .collect()
            };
            let targets: Vec<(i32, [f64; 3])> = snapshots
                .iter()
                .filter(|(_, _, _, gm, dead)| *gm == GameMode::Survival && !*dead)
                .map(|&(eid, pos, _, _, _)| (eid, pos))
                .collect();
            let pos_map: HashMap<i32, [f64; 3]> = snapshots
                .iter()
                .map(|&(eid, pos, _, _, _)| (eid, pos))
                .collect();
            let raining = self.is_raining();
            let mut env_map: HashMap<i32, (bool, bool, bool, bool)> =
                HashMap::with_capacity(snapshots.len());
            for &(eid, pos, sneaking, _, _) in &snapshots {
                let bx = pos[0].floor() as i32;
                let bz = pos[2].floor() as i32;
                let feet_y = pos[1].floor() as i32;
                let waist_y = (pos[1] + 0.65).floor() as i32;
                let eye_h = if sneaking { 1.27 } else { 1.62 };
                let head_y = (pos[1] + eye_h).floor() as i32;

                let feet_st = self.get_block(bx, feet_y, bz);
                let waist_st = self.get_block(bx, waist_y, bz);
                let head_st = self.get_block(bx, head_y, bz);

                let head_in_water = is_water_or_waterlogged(head_st);
                let feet_in_water = is_water_or_waterlogged(feet_st)
                    || is_water_or_waterlogged(waist_st)
                    || (raining && !self.has_opaque_above(bx, head_y, bz));
                let in_lava = is_lava(feet_st) || is_lava(waist_st) || is_lava(head_st);
                let in_fire = is_fire(feet_st) || is_fire(waist_st);
                env_map.insert(eid, (head_in_water, feet_in_water, in_lava, in_fire));
            }
            (targets, env_map, pos_map)
        };

        // Tick active furnaces (smelting raw iron, sand, cobblestone, meats) & sync open viewers
        let dirty_furnaces: Vec<(i32, i32, i32)> = {
            let mut fguard = self.furnaces.write().expect("furnaces lock");
            let mut finished_positions = HashSet::new();
            let mut dirty_positions = Vec::new();
            for (&fpos, furnace) in fguard.iter_mut() {
                let was_active = furnace.burn_ticks_left > 0 || furnace.cook_progress_ticks > 0;
                let finished = furnace.tick_smelt_with_resolver(|input_id| {
                    server_inventory::datapack::active_datapack()
                        .and_then(|dp| {
                            dp.match_smelting(server_inventory::SmeltStationKind::Furnace, input_id)
                        })
                        .map(|(s, _, _)| s.item_id)
                });
                if finished {
                    finished_positions.insert(fpos);
                }
                if finished
                    || was_active
                    || furnace.burn_ticks_left > 0
                    || furnace.cook_progress_ticks > 0
                {
                    dirty_positions.push(fpos);
                }
            }
            let pguard = self.players.read().expect("players lock");
            for p in pguard.values() {
                if matches!(
                    p.container.menu,
                    MenuKind::Furnace | MenuKind::Smoker | MenuKind::BlastFurnace
                ) && let Some(bpos) = p.container.block_pos
                    && let Some(f) = fguard.get(&bpos)
                    && (f.burn_ticks_left > 0
                        || f.cook_progress_ticks > 0
                        || finished_positions.contains(&bpos))
                {
                    out.furnace_updates.push(FurnaceSyncUpdate {
                        player_id: p.entity_id,
                        container_id: p.container.container_id,
                        state_id: p.container.state_id,
                        slots: [f.input, f.fuel, f.output],
                        data: [
                            f.burn_ticks_left as i16,
                            f.burn_max_ticks as i16,
                            f.cook_progress_ticks as i16,
                            COOK_DURATION_TICKS as i16,
                        ],
                    });
                }
            }
            dirty_positions
        };
        for fpos in dirty_furnaces {
            self.mark_chunk_dirty_at(fpos);
        }

        // Tick active Brewing Stands (400-tick brew & Blaze Powder fuel) & sync open viewers
        let dirty_brewing: HashSet<(i32, i32, i32)> = {
            let mut bguard = self.brewing_stands.write().expect("brewing_stands lock");
            let mut changed_positions = HashSet::new();
            for (&bpos, stand) in bguard.iter_mut() {
                let (prog_changed, _) = stand.tick_brew();
                if prog_changed {
                    changed_positions.insert(bpos);
                }
            }
            let pguard = self.players.read().expect("players lock");
            for p in pguard.values() {
                if p.container.menu == MenuKind::BrewingStand
                    && let Some(bpos) = p.container.block_pos
                    && let Some(stand) = bguard.get(&bpos)
                    && (stand.brew_time > 0 || changed_positions.contains(&bpos))
                {
                    out.brewing_updates.push(BrewingSyncUpdate {
                        player_id: p.entity_id,
                        container_id: p.container.container_id,
                        state_id: p.container.state_id,
                        slots: stand.items,
                        data: [
                            stand.brew_time as i16,
                            stand.fuel as i16,
                            stand.total_brew_time as i16,
                            stand.total_fuel as i16,
                        ],
                    });
                }
            }
            changed_positions
        };
        for bpos in dirty_brewing {
            self.mark_chunk_dirty_at(bpos);
        }

        let mut pending_hostile_strikes: Vec<(i32, [f64; 3], f32, bool)> = Vec::new();
        let mut new_fireballs: Vec<WorldFireball> = Vec::new();
        {
            let mut mguard = self.mobs.write().expect("mobs lock");
            for mob in mguard.values_mut() {
                if mob.tick_life_timers() {
                    let sheared = (mob.kind == MobKind::Sheep).then_some(mob.sheared);
                    out.mob_meta_updates
                        .push((mob.entity_id, mob.is_baby, sheared));
                }
                if mob.kind == MobKind::Piglin
                    && let Some((loot_id, loot_cnt)) = mob.tick_piglin_barter(
                        tick_number
                            .wrapping_mul(31)
                            .wrapping_add(mob.entity_id as u64 * 17),
                    )
                {
                    out.barter_drops.push((mob.position, loot_id, loot_cnt));
                }
                if mob.invuln_ticks > 0 {
                    mob.invuln_ticks -= 1;
                }
                if mob.attack_cooldown > 0 {
                    mob.attack_cooldown -= 1;
                }
                let nearest = survival_targets.iter().copied().min_by(|(_, a), (_, b)| {
                    let da = (a[0] - mob.position[0]).powi(2) + (a[2] - mob.position[2]).powi(2);
                    let db = (b[0] - mob.position[0]).powi(2) + (b[2] - mob.position[2]).powi(2);
                    da.total_cmp(&db)
                });
                if mob.kind == MobKind::Wither && tick_number.is_multiple_of(10) {
                    let frac = (mob.health / MobKind::Wither.max_health()).clamp(0.0, 1.0);
                    out.boss_bar_progress.push((mob.uuid, frac));
                }
                if mob.step_ai(tick_number, nearest.map(|(_, pos)| pos), |wx, wz| {
                    self.generator.surface_height(wx, wz)
                }) {
                    out.moved_mobs.push(mob.clone());
                }
                if let Some(holder_eid) = mob.leash_holder_eid
                    && let Some(&hpos) = player_positions.get(&holder_eid)
                {
                    let (pulled, snapped) = mob.step_leash_pull(hpos);
                    if snapped {
                        out.unleashed_mobs.push((mob.entity_id, mob.position));
                    } else if pulled {
                        out.moved_mobs.push(mob.clone());
                    }
                }
                if mob.kind.is_hostile()
                    && let Some((target_pid, ppos)) = nearest
                {
                    let d2 = (ppos[0] - mob.position[0]).powi(2)
                        + (ppos[1] - mob.position[1]).powi(2)
                        + (ppos[2] - mob.position[2]).powi(2);
                    if mob.invuln_ticks == 0 && mob.attack_cooldown == 0 {
                        match mob.kind {
                            MobKind::Blaze if d2 <= 24.0 * 24.0 => {
                                mob.attack_cooldown = 45;
                                let fid = 900_000
                                    + ((tick_number as i32)
                                        .wrapping_mul(13)
                                        .wrapping_add(mob.entity_id)
                                        .abs()
                                        % 80_000);
                                let origin =
                                    [mob.position[0], mob.position[1] + 1.4, mob.position[2]];
                                let target = [ppos[0], ppos[1] + 1.1, ppos[2]];
                                let fb = WorldFireball::toward_target(
                                    fid,
                                    mob.entity_id,
                                    FireballKind::SmallFireball,
                                    origin,
                                    target,
                                );
                                new_fireballs.push(fb);
                            }
                            MobKind::Ghast if d2 <= 36.0 * 36.0 => {
                                mob.attack_cooldown = 60;
                                let fid = 900_000
                                    + ((tick_number as i32)
                                        .wrapping_mul(17)
                                        .wrapping_add(mob.entity_id)
                                        .abs()
                                        % 80_000);
                                let origin =
                                    [mob.position[0], mob.position[1] + 1.8, mob.position[2]];
                                let target = [ppos[0], ppos[1] + 1.1, ppos[2]];
                                let fb = WorldFireball::toward_target(
                                    fid,
                                    mob.entity_id,
                                    FireballKind::GhastFireball,
                                    origin,
                                    target,
                                );
                                new_fireballs.push(fb);
                            }
                            MobKind::Wither if d2 <= 42.0 * 42.0 => {
                                mob.attack_cooldown = 36;
                                let fid = 900_000
                                    + ((tick_number as i32)
                                        .wrapping_mul(19)
                                        .wrapping_add(mob.entity_id)
                                        .abs()
                                        % 80_000);
                                let kind = if tick_number.is_multiple_of(3) {
                                    FireballKind::ChargedSkull
                                } else {
                                    FireballKind::WitherSkull
                                };
                                let origin =
                                    [mob.position[0], mob.position[1] + 2.6, mob.position[2]];
                                let target = [ppos[0], ppos[1] + 1.2, ppos[2]];
                                let fb = WorldFireball::toward_target(
                                    fid,
                                    mob.entity_id,
                                    kind,
                                    origin,
                                    target,
                                );
                                new_fireballs.push(fb);
                            }
                            _ if d2 <= 1.65 * 1.65 && !mob.kind.is_flying() => {
                                mob.attack_cooldown = 20;
                                pending_hostile_strikes.push((
                                    target_pid,
                                    mob.position,
                                    mob.kind.melee_damage(),
                                    mob.kind == MobKind::WitherSkeleton,
                                ));
                            }
                            _ => {}
                        }
                    }
                }
            }

            // Passive animal breeding: pair two same-kind adults in love within 4.5 blocks
            let love_candidates: Vec<(i32, MobKind, [f64; 3])> = mguard
                .values()
                .filter(|m| !m.is_baby && m.love_ticks > 0 && m.kind.is_breedable())
                .map(|m| (m.entity_id, m.kind, m.position))
                .collect();
            let mut paired = HashSet::new();
            for i in 0..love_candidates.len() {
                let (id_a, kind_a, pos_a) = love_candidates[i];
                if paired.contains(&id_a) {
                    continue;
                }
                for &(id_b, kind_b, pos_b) in &love_candidates[(i + 1)..] {
                    if kind_a != kind_b || paired.contains(&id_b) {
                        continue;
                    }
                    let d2 = (pos_a[0] - pos_b[0]).powi(2)
                        + (pos_a[1] - pos_b[1]).powi(2)
                        + (pos_a[2] - pos_b[2]).powi(2);
                    if d2 <= 4.5 * 4.5 {
                        paired.insert(id_a);
                        paired.insert(id_b);
                        if let Some(ma) = mguard.get_mut(&id_a) {
                            ma.love_ticks = 0;
                            ma.breed_cooldown = WorldMob::BREED_COOLDOWN_TICKS;
                        }
                        if let Some(mb) = mguard.get_mut(&id_b) {
                            mb.love_ticks = 0;
                            mb.breed_cooldown = WorldMob::BREED_COOLDOWN_TICKS;
                        }
                        let mid_pos = [
                            (pos_a[0] + pos_b[0]) * 0.5,
                            pos_a[1].max(pos_b[1]),
                            (pos_a[2] + pos_b[2]) * 0.5,
                        ];
                        let baby_id = 500_000
                            + ((tick_number as i32).wrapping_mul(17) ^ id_a ^ (id_b << 4)).abs()
                                % 400_000;
                        let baby = WorldMob::new_baby(baby_id, kind_a, mid_pos);
                        mguard.insert(baby_id, baby.clone());
                        out.spawned_babies.push(baby);
                        out.breed_xp_spawns.push((mid_pos, 3));
                        break;
                    }
                }
            }
        }

        // Tick active thrown Ender Pearls (teleport owner + 5.0 fall damage on impact)
        {
            let mut ep_guard = self.ender_pearls.write().expect("ender_pearls lock");
            let mut keep = Vec::with_capacity(ep_guard.len());
            for mut pearl in ep_guard.drain(..) {
                pearl.step_flight();
                let bx = pearl.position[0].floor() as i32;
                let by = pearl.position[1].floor() as i32;
                let bz = pearl.position[2].floor() as i32;
                let solid = !server_world::placement::is_passable_state(self.get_block(bx, by, bz));
                if solid || pearl.is_expired() {
                    let land_pos = [
                        pearl.position[0],
                        pearl.position[1] + 0.25,
                        pearl.position[2],
                    ];
                    let mut pguard = self.players.write().expect("players lock");
                    if let Some(owner) = pguard.get_mut(&pearl.owner_entity_id) {
                        owner.position = land_pos;
                        if matches!(owner.game_mode, GameMode::Survival | GameMode::Adventure) {
                            let _ = owner.vitals.apply_damage(WorldEnderPearl::TELEPORT_DAMAGE);
                        }
                        owner.stats.pearls_thrown += 1;
                        out.landed_pearls.push((
                            pearl.entity_id,
                            pearl.owner_entity_id,
                            land_pos,
                            owner.vitals,
                        ));
                    } else {
                        out.removed_shulker_bullets.push(pearl.entity_id);
                    }
                } else {
                    out.moved_pearls.push(pearl.clone());
                    keep.push(pearl);
                }
            }
            *ep_guard = keep;
        }

        // Tick active homing Shulker Bullets (Levitation I + 4.0 dmg on hit)
        {
            let mut sb_guard = self.shulker_bullets.write().expect("shulker_bullets lock");
            let mut keep = Vec::with_capacity(sb_guard.len());
            for mut bullet in sb_guard.drain(..) {
                let target_pos = player_positions.get(&bullet.target_entity_id).copied();
                let hit = target_pos.is_some_and(|tp| bullet.step_homing(tp));
                if hit {
                    let mut pguard = self.players.write().expect("players lock");
                    if let Some(victim) = pguard.get_mut(&bullet.target_entity_id)
                        && matches!(victim.game_mode, GameMode::Survival | GameMode::Adventure)
                    {
                        let _ = victim
                            .vitals
                            .apply_damage(WorldShulkerBullet::DIRECT_DAMAGE);
                        victim.effects.apply(
                            effect_id::LEVITATION,
                            0,
                            WorldShulkerBullet::LEVITATION_TICKS,
                        );
                        out.applied_effects.push((
                            victim.entity_id,
                            effect_id::LEVITATION,
                            0,
                            WorldShulkerBullet::LEVITATION_TICKS,
                        ));
                        out.fluid_hurt_players
                            .push((victim.entity_id, victim.vitals));
                    }
                    out.removed_shulker_bullets.push(bullet.entity_id);
                } else if bullet.is_expired() || target_pos.is_none() {
                    out.removed_shulker_bullets.push(bullet.entity_id);
                } else {
                    out.moved_shulker_bullets.push(bullet.clone());
                    keep.push(bullet);
                }
            }
            *sb_guard = keep;
        }

        // Tick active Eyes of Ender homing toward the Stronghold
        {
            let mut eguard = self.eyes_of_ender.write().expect("eyes_of_ender lock");
            let mut keep = Vec::with_capacity(eguard.len());
            for mut eye in eguard.drain(..) {
                if eye.step_flight() {
                    out.removed_eyes
                        .push((eye.entity_id, eye.position, eye.survives));
                } else {
                    out.moved_eyes.push(eye.clone());
                    keep.push(eye);
                }
            }
            *eguard = keep;
        }

        // Tick Ender Dragon boss fight & End Crystal healing beams
        let mut dragon_damage_players: Vec<(i32, f32)> = Vec::new();
        {
            let mut dguard = self.dragon_fight.write().expect("dragon_fight lock");
            if let Some(fight) = dguard.as_mut() {
                let dout = fight.step_tick(tick_number, &survival_targets);
                if dout.moved {
                    out.dragon_moved = Some((
                        fight.dragon_entity_id,
                        fight.dragon_uuid,
                        fight.position,
                        fight.yaw_deg,
                        fight.phase.as_u8(),
                    ));
                }
                if let Some((bu, bp)) = dout.boss_progress {
                    out.boss_bar_progress.push((bu, bp));
                }
                if let Some(bu) = dout.boss_removed {
                    out.boss_bar_removals.push(bu);
                }
                if let Some((origin, target)) = dout.fire_dragon_fireball {
                    let fid = 910_000 + ((tick_number as i32).wrapping_mul(23).abs() % 70_000);
                    new_fireballs.push(WorldFireball::toward_target(
                        fid,
                        fight.dragon_entity_id,
                        FireballKind::DragonFireball,
                        origin,
                        target,
                    ));
                }
                if let Some(cloud_pos) = dout.spawn_breath_cloud {
                    out.pending_clouds
                        .push((cloud_pos, 26, 0xCC_C8_00_E0u32 as i32)); // Harming purple dragon breath
                }
                dragon_damage_players.extend(dout.damage_players);
                out.crystal_heal_links.extend(dout.crystal_heal_links);
                if dout.dragon_died_finalize {
                    let mut ops = build_exit_portal_ops(true, true);
                    ops.extend(build_end_gateway_ops(END_GATEWAY_POS));
                    drop(dguard);
                    for &(x, y, z, st) in &ops {
                        self.set_block(x, y, z, st);
                    }
                    out.dragon_killed_finalize = Some((ops, [0.5, 64.0, 0.5], DRAGON_XP_REWARD));
                }
            }
        }
        if !dragon_damage_players.is_empty() {
            let mut pguard = self.players.write().expect("players lock");
            for (pid, dmg) in dragon_damage_players {
                if let Some(p) = pguard.get_mut(&pid)
                    && matches!(p.game_mode, GameMode::Survival | GameMode::Adventure)
                {
                    let applied = p.vitals.apply_damage(dmg);
                    if applied > 0.0 {
                        out.fluid_hurt_players.push((pid, p.vitals));
                    }
                }
            }
        }

        // Periodic Villager restock (every 200 ticks = 10s)
        if tick_number.is_multiple_of(200) {
            let dt = self.day_time.load(Ordering::Relaxed);
            for v in self.villagers.write().expect("villagers lock").values_mut() {
                let _ = v.restock_if_due(dt);
            }
        }

        // Active Village Raid state machine (waves, spawning, bossbar, victory rewards)
        let mut raid_victory_players: Vec<Uuid> = Vec::new();
        {
            let mut rguard = self.active_raid.write().expect("active_raid lock");
            if let Some(raid) = rguard.as_mut() {
                match raid.status {
                    RaidStatus::Preparing => {
                        if raid.prep_ticks > 0 {
                            raid.prep_ticks -= 1;
                            if raid.prep_ticks.is_multiple_of(10) {
                                out.raid_boss_updates.push((
                                    raid.boss_uuid,
                                    raid.boss_title(),
                                    raid.progress_from_remaining_hp(0.0),
                                ));
                            }
                        } else {
                            raid.wave += 1;
                            raid.status = RaidStatus::Ongoing;
                            let roster = raid_wave_roster(raid.wave);
                            let mut total_hp = 0.0f32;
                            let mut mguard = self.mobs.write().expect("mobs lock");
                            for (i, rtype) in roster.into_iter().enumerate() {
                                let kind = match rtype {
                                    RaiderType::Pillager => MobKind::Pillager,
                                    RaiderType::Vindicator => MobKind::Vindicator,
                                    RaiderType::Witch => MobKind::Witch,
                                    RaiderType::Ravager => MobKind::Ravager,
                                    RaiderType::Evoker => MobKind::Evoker,
                                };
                                let angle = (i as f64) * 1.1 + f64::from(raid.wave) * 0.7;
                                let rx = raid.center.0 as f64 + angle.cos() * 16.0;
                                let rz = raid.center.2 as f64 + angle.sin() * 16.0;
                                let ry = (self
                                    .generator
                                    .surface_height(rx.floor() as i32, rz.floor() as i32)
                                    + 1) as f64;
                                let eid = 760_000 + i32::from(raid.wave) * 100 + i as i32;
                                let m = WorldMob::new(eid, kind, [rx, ry, rz]);
                                total_hp += kind.max_health();
                                mguard.insert(eid, m.clone());
                                raid.raider_entity_ids.push(eid);
                                out.spawned_raiders.push(m);
                            }
                            raid.wave_total_hp = total_hp.max(1.0);
                            out.raid_boss_updates
                                .push((raid.boss_uuid, raid.boss_title(), 1.0));
                        }
                    }
                    RaidStatus::Ongoing => {
                        if tick_number.is_multiple_of(10) {
                            let mguard = self.mobs.read().expect("mobs lock");
                            let rem_hp: f32 = raid
                                .raider_entity_ids
                                .iter()
                                .filter_map(|id| mguard.get(id).map(|m| m.health))
                                .sum();
                            out.raid_boss_updates.push((
                                raid.boss_uuid,
                                raid.boss_title(),
                                raid.progress_from_remaining_hp(rem_hp),
                            ));
                        }
                    }
                    RaidStatus::Victory => {
                        if raid.celebration_ticks == 200 {
                            raid_victory_players.extend(raid.participants.iter().copied());
                            out.raid_boss_updates
                                .push((raid.boss_uuid, raid.boss_title(), 1.0));
                        }
                        if raid.celebration_ticks > 0 {
                            raid.celebration_ticks -= 1;
                        } else {
                            out.raid_boss_removals.push(raid.boss_uuid);
                            *rguard = None;
                        }
                    }
                    RaidStatus::Loss => {
                        out.raid_boss_removals.push(raid.boss_uuid);
                        *rguard = None;
                    }
                }
            }
        }
        if !raid_victory_players.is_empty() {
            let mut pguard = self.players.write().expect("players lock");
            for p in pguard.values_mut() {
                if raid_victory_players.contains(&p.uuid) {
                    p.effects.apply(
                        solara_data::generated_effects::id::HERO_OF_THE_VILLAGE,
                        0,
                        48_000,
                    );
                    p.stats.raids_won += 1;
                    let _ = p
                        .advancements
                        .grant("minecraft:adventure/hero_of_the_village");
                    out.applied_effects.push((
                        p.entity_id,
                        solara_data::generated_effects::id::HERO_OF_THE_VILLAGE,
                        0,
                        48_000,
                    ));
                    out.hero_awards.push((p.entity_id, "Hero of the Village"));
                }
            }
        }

        // Iron Golems attack nearby hostile raiders/monsters
        if tick_number.is_multiple_of(20) {
            let mut mguard = self.mobs.write().expect("mobs lock");
            let golems: Vec<(i32, [f64; 3])> = mguard
                .values()
                .filter(|m| m.kind == MobKind::IronGolem)
                .map(|m| (m.entity_id, m.position))
                .collect();
            let mut killed_by_golem = Vec::new();
            for (_gid, gpos) in golems {
                if let Some((&tid, target)) = mguard.iter_mut().find(|(_, m)| {
                    m.kind.is_hostile()
                        && (m.position[0] - gpos[0]).powi(2) + (m.position[2] - gpos[2]).powi(2)
                            <= 6.0 * 6.0
                }) {
                    target.health = (target.health - 15.0).max(0.0);
                    let died = target.health <= 0.0;
                    if died {
                        killed_by_golem.push((tid, target.kind));
                    }
                }
            }
            for (tid, kind) in killed_by_golem {
                mguard.remove(&tid);
                if kind.is_raider()
                    && let Some(raid) = self.active_raid.write().expect("active_raid lock").as_mut()
                {
                    raid.on_raider_removed(tid);
                }
            }
        }

        // Step active Nether/Wither/Dragon fireballs & collect hits
        let mut pending_fireball_hits: Vec<(i32, [f64; 3], f32, i32)> = Vec::new();
        {
            let mut fb_guard = self.fireballs.write().expect("fireballs lock");
            for fb in new_fireballs {
                out.spawned_fireballs.push(fb.clone());
                fb_guard.push(fb);
            }
            let mut keep = Vec::with_capacity(fb_guard.len());
            for mut fb in fb_guard.drain(..) {
                fb.step_flight();
                if let Some(&(pid, _ppos)) = survival_targets.iter().find(|&&(_, ppos)| {
                    fb.intersects_point([ppos[0], ppos[1] + 0.9, ppos[2]], 1.05)
                }) {
                    pending_fireball_hits.push((
                        pid,
                        fb.position,
                        fb.kind.direct_damage(),
                        fb.kind.applies_wither_ticks(),
                    ));
                    out.removed_fireballs.push(fb.entity_id);
                    continue;
                }
                if fb.is_expired() {
                    out.removed_fireballs.push(fb.entity_id);
                    continue;
                }
                out.moved_fireballs.push(fb.clone());
                keep.push(fb);
            }
            *fb_guard = keep;
        }

        // Tick active Beacons (80-tick effect pulse to players within pyramid range)
        let mut beacon_pulses: Vec<BeaconPulse> = Vec::new();
        let dirty_beacons: Vec<(i32, i32, i32)> = {
            let mut bguard = self.beacons.write().expect("beacons lock");
            let mut dirty_positions = Vec::new();
            for (&bpos, beacon) in bguard.iter_mut() {
                if beacon.levels > 0 && beacon.primary_effect.is_some() {
                    dirty_positions.push(bpos);
                }
                if let Some((primary, secondary, range, duration, p_amp)) = beacon.tick_pulse() {
                    beacon_pulses.push((bpos, primary, secondary, range, duration, p_amp));
                }
            }
            dirty_positions
        };
        for bpos in dirty_beacons {
            self.mark_chunk_dirty_at(bpos);
        }

        // Tick Warden brains (anger decay + unblockable Sonic Boom attacks)
        {
            let wardens: Vec<(i32, [f64; 3])> = self
                .mobs
                .read()
                .expect("mobs lock")
                .values()
                .filter(|m| m.kind == MobKind::Warden)
                .map(|m| (m.entity_id, m.position))
                .collect();
            let mut sonic_hits = Vec::new();
            let mut wguard = self.warden_brains.write().expect("warden_brains lock");
            for (wid, wpos) in wardens {
                let brain = wguard.entry(wid).or_default();
                let wout = brain.tick(tick_number, wpos, &survival_targets);
                if let Some((tid, dmg)) = wout.fire_sonic_boom {
                    sonic_hits.push((tid, dmg));
                }
            }
            drop(wguard);
            if !sonic_hits.is_empty() {
                let mut pguard = self.players.write().expect("players lock");
                for (tid, dmg) in sonic_hits {
                    if let Some(p) = pguard.get_mut(&tid)
                        && matches!(p.game_mode, GameMode::Survival | GameMode::Adventure)
                        && p.vitals.apply_damage(dmg) > 0.0
                    {
                        out.fluid_hurt_players.push((tid, p.vitals));
                    }
                }
            }
        }

        // Tick Breeze jump & Wind Charge barrage brains + active Wind Charges
        {
            let breezes: Vec<(i32, [f64; 3])> = self
                .mobs
                .read()
                .expect("mobs lock")
                .values()
                .filter(|m| m.kind == MobKind::Breeze)
                .map(|m| (m.entity_id, m.position))
                .collect();
            let mut breeze_shots = Vec::new();
            let mut breeze_jumps = Vec::new();
            {
                let mut bguard = self.breeze_brains.write().expect("breeze_brains lock");
                for (bid, bpos) in breezes {
                    let brain = bguard.entry(bid).or_default();
                    let bout = brain.tick(bpos, &survival_targets);
                    if let Some(imp) = bout.jump_impulse {
                        breeze_jumps.push((bid, imp));
                    }
                    if let Some(tpos) = bout.fire_wind_charge_at {
                        breeze_shots.push((bid, bpos, tpos));
                    }
                }
            }
            if !breeze_jumps.is_empty() {
                let mut mguard = self.mobs.write().expect("mobs lock");
                for (bid, imp) in breeze_jumps {
                    if let Some(m) = mguard.get_mut(&bid) {
                        m.position[0] += imp[0];
                        m.position[1] += imp[1].max(0.0);
                        m.position[2] += imp[2];
                    }
                }
            }
            if !breeze_shots.is_empty() {
                let mut wguard = self.wind_charges.write().expect("wind_charges lock");
                for (idx, (bid, bpos, tpos)) in breeze_shots.into_iter().enumerate() {
                    let eid = 860_000
                        + ((tick_number as i32).wrapping_mul(7) + idx as i32).abs() % 20_000;
                    let origin = [bpos[0], bpos[1] + 1.1, bpos[2]];
                    let wc = WorldWindCharge::from_direction(eid, bid, origin, tpos, true);
                    out.spawned_wind_charges.push(wc.clone());
                    wguard.push(wc);
                }
            }

            // Step active Wind Charges (burst on block/entity hit & toggle non-iron redstone blocks)
            let mut burst_charges: Vec<WorldWindCharge> = Vec::new();
            {
                let mut wguard = self.wind_charges.write().expect("wind_charges lock");
                let mut keep = Vec::with_capacity(wguard.len());
                for mut wc in wguard.drain(..) {
                    wc.step_flight();
                    let bx = wc.position[0].floor() as i32;
                    let by = wc.position[1].floor() as i32;
                    let bz = wc.position[2].floor() as i32;
                    let hit_block = !generated_blocks::is_air_state(self.get_block(bx, by, bz));
                    let hit_player = survival_targets.iter().any(|&(eid, pos)| {
                        eid != wc.shooter_entity_id
                            && (pos[0] - wc.position[0]).powi(2)
                                + (pos[1] + 0.9 - wc.position[1]).powi(2)
                                + (pos[2] - wc.position[2]).powi(2)
                                <= 1.2 * 1.2
                    });
                    if hit_block || hit_player || wc.is_expired() {
                        out.removed_wind_charges.push(wc.entity_id);
                        if hit_block || hit_player {
                            burst_charges.push(wc);
                        }
                    } else {
                        out.moved_wind_charges.push(wc.clone());
                        keep.push(wc);
                    }
                }
                *wguard = keep;
            }
            for wc in burst_charges {
                out.wind_burst_positions.push(wc.position);
                // Knock back nearby players
                let mut pguard = self.players.write().expect("players lock");
                for p in pguard.values_mut() {
                    if let Some(kb) = wc.burst_knockback(p.position) {
                        p.position[0] += kb[0];
                        p.position[1] = (p.position[1] + kb[1].max(0.0)).min(319.0);
                        p.position[2] += kb[2];
                    }
                }
                drop(pguard);
                // Toggle nearby non-iron doors/trapdoors/levers/buttons/copper bulbs
                let cx = wc.position[0].floor() as i32;
                let cy = wc.position[1].floor() as i32;
                let cz = wc.position[2].floor() as i32;
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        for dx in -1..=1 {
                            let pos = (cx + dx, cy + dy, cz + dz);
                            let st = self.get_block(pos.0, pos.1, pos.2);
                            if let Some(b) = generated_blocks::block_by_state_id(st)
                                && WorldWindCharge::can_toggle_redstone_block(b.name)
                            {
                                let _ = self.toggle_redstone_block(pos, st);
                            }
                        }
                    }
                }
            }

            // Tick Trial Spawner cooldowns
            let spawner_changes = self
                .trial_chambers
                .write()
                .expect("trial_chambers lock")
                .tick_all(tick_number);
            for (pos, new_st) in spawner_changes {
                let _ = self.set_block(pos.0, pos.1, pos.2, new_st);
                out.detector_updates.push((pos, new_st));
            }
        }

        // Tick active Conduits (CONDUIT_POWER + hostile zap at >= 42 frames) every 40 ticks
        if tick_number.is_multiple_of(40) {
            let conduit_positions: Vec<(i32, i32, i32)> = self
                .conduits
                .read()
                .expect("conduits lock")
                .iter()
                .copied()
                .collect();
            for cpos in conduit_positions {
                let status = server_world::ocean::evaluate_conduit(cpos, |x, y, z| {
                    generated_blocks::block_by_state_id(self.get_block(x, y, z))
                        .map(|b| b.name)
                        .unwrap_or("minecraft:air")
                });
                if !status.active {
                    continue;
                }
                let r2 = status.radius * status.radius;
                let mut pguard = self.players.write().expect("players lock");
                for p in pguard.values_mut() {
                    let d2 = (p.position[0] - cpos.0 as f64).powi(2)
                        + (p.position[1] - cpos.1 as f64).powi(2)
                        + (p.position[2] - cpos.2 as f64).powi(2);
                    if d2 <= r2
                        && is_water_or_waterlogged(self.get_block(
                            p.position[0].floor() as i32,
                            p.position[1].floor() as i32,
                            p.position[2].floor() as i32,
                        ))
                    {
                        p.effects
                            .apply(solara_data::generated_effects::id::CONDUIT_POWER, 0, 260);
                        out.applied_effects.push((
                            p.entity_id,
                            solara_data::generated_effects::id::CONDUIT_POWER,
                            0,
                            260,
                        ));
                    }
                }
                drop(pguard);
                if status.can_attack_hostiles {
                    let mut mguard = self.mobs.write().expect("mobs lock");
                    if let Some((&tid, target)) = mguard.iter_mut().find(|(_, m)| {
                        m.kind.is_hostile()
                            && (m.position[0] - cpos.0 as f64).powi(2)
                                + (m.position[1] - cpos.1 as f64).powi(2)
                                + (m.position[2] - cpos.2 as f64).powi(2)
                                <= 64.0
                    }) {
                        target.health = (target.health - 4.0).max(0.0);
                        if target.health <= 0.0 {
                            mguard.remove(&tid);
                        }
                    }
                }
            }

            // Dolphin's Grace proximity aura + Elder Guardian Mining Fatigue III pulse
            let aqua_mobs: Vec<(MobKind, [f64; 3])> = self
                .mobs
                .read()
                .expect("mobs lock")
                .values()
                .filter(|m| {
                    matches!(
                        m.kind,
                        MobKind::Dolphin | MobKind::ElderGuardian | MobKind::Guardian
                    )
                })
                .map(|m| (m.kind, m.position))
                .collect();
            let mut pguard = self.players.write().expect("players lock");
            for (kind, mpos) in aqua_mobs {
                for p in pguard.values_mut() {
                    let d2 = (p.position[0] - mpos[0]).powi(2)
                        + (p.position[1] - mpos[1]).powi(2)
                        + (p.position[2] - mpos[2]).powi(2);
                    match kind {
                        MobKind::Dolphin if d2 <= 9.0 * 9.0 => {
                            p.effects.apply(
                                solara_data::generated_effects::id::DOLPHINS_GRACE,
                                0,
                                100,
                            );
                            out.applied_effects.push((
                                p.entity_id,
                                solara_data::generated_effects::id::DOLPHINS_GRACE,
                                0,
                                100,
                            ));
                        }
                        MobKind::ElderGuardian
                            if d2 <= 50.0 * 50.0 && tick_number.is_multiple_of(1200) =>
                        {
                            p.effects.apply(
                                solara_data::generated_effects::id::MINING_FATIGUE,
                                2,
                                6000,
                            );
                            out.applied_effects.push((
                                p.entity_id,
                                solara_data::generated_effects::id::MINING_FATIGUE,
                                2,
                                6000,
                            ));
                        }
                        MobKind::Guardian
                            if d2 <= 14.0 * 14.0
                                && tick_number.is_multiple_of(80)
                                && matches!(
                                    p.game_mode,
                                    GameMode::Survival | GameMode::Adventure
                                )
                                && p.vitals.apply_damage(6.0) > 0.0 =>
                        {
                            out.fluid_hurt_players.push((p.entity_id, p.vitals));
                        }
                        _ => {}
                    }
                }
            }
        }

        // Apply hostile mob melee strikes, fireball hits, beacons, active status potion effects & natural survival regeneration
        {
            let diff = self.difficulty();
            let mut pguard = self.players.write().expect("players lock");
            if diff != Difficulty::Peaceful {
                for (pid, mpos, dmg, apply_wither) in pending_hostile_strikes {
                    if let Some(victim) = pguard.get_mut(&pid) {
                        let shield_mult = if victim.inventory.held_stack().item_id
                            == solara_data::generated_items::id::SHIELD
                        {
                            0.50
                        } else {
                            1.0
                        };
                        let eff_dmg =
                            dmg * shield_mult * victim.effects.damage_resistance_multiplier();
                        let armor_pts = victim.inventory.total_armor_points();
                        let epf = victim.inventory.total_protection_epf();
                        if victim
                            .vitals
                            .apply_damage_with_armor_and_epf(eff_dmg, armor_pts, epf)
                            > 0.0
                        {
                            if apply_wither {
                                victim.effects.apply(effect_id::WITHER, 0, 200);
                                out.applied_effects.push((pid, effect_id::WITHER, 0, 200));
                            }
                            let roll =
                                ((tick_number as u8).wrapping_add(victim.entity_id as u8)) % 100;
                            if shield_mult < 1.0
                                && let Some((slot, st, _)) =
                                    victim.inventory.damage_held_item_with_roll(1, roll)
                            {
                                out.slot_updates.push((victim.entity_id, slot, st));
                            }
                            for (slot, st, _) in
                                victim.inventory.damage_armor_pieces_with_roll(1, roll)
                            {
                                out.slot_updates.push((victim.entity_id, slot, st));
                            }
                            let (kb, hurt_yaw) =
                                compute_melee_knockback(mpos, victim.position, 0.35);
                            victim.position[0] += kb[0];
                            victim.position[2] += kb[2];
                            if victim.vitals.is_dead()
                                && let Some(off) = check_totem_save(
                                    victim.inventory.held_stack().item_id,
                                    victim.inventory.offhand.item_id,
                                )
                            {
                                if off {
                                    victim.inventory.offhand = ItemStack::EMPTY;
                                } else {
                                    let _ = victim
                                        .inventory
                                        .consume_slot(victim.inventory.selected_hotbar.min(8), 1);
                                }
                                victim.vitals.health = 1.0;
                                let _ = victim.effects.clear();
                                victim.effects.apply(effect_id::REGENERATION, 1, 900);
                                victim.effects.apply(effect_id::ABSORPTION, 1, 100);
                                victim.effects.apply(effect_id::FIRE_RESISTANCE, 0, 800);
                                let _ = victim
                                    .advancements
                                    .grant("minecraft:adventure/totem_of_undying");
                                out.totem_pops.push((victim.entity_id, victim.vitals));
                            }
                            out.zombie_hits.push((victim.clone(), hurt_yaw));
                        }
                    }
                }
                for (pid, fb_pos, dmg, wither_ticks) in pending_fireball_hits {
                    if let Some(victim) = pguard.get_mut(&pid) {
                        let eff_dmg = dmg * victim.effects.damage_resistance_multiplier();
                        let armor_pts = victim.inventory.total_armor_points();
                        let epf = victim.inventory.total_protection_epf();
                        if victim
                            .vitals
                            .apply_damage_with_armor_and_epf(eff_dmg, armor_pts, epf)
                            > 0.0
                        {
                            if wither_ticks > 0 {
                                victim.effects.apply(effect_id::WITHER, 0, wither_ticks);
                                out.applied_effects
                                    .push((pid, effect_id::WITHER, 0, wither_ticks));
                            }
                            let (kb, hurt_yaw) =
                                compute_melee_knockback(fb_pos, victim.position, 0.25);
                            victim.position[0] += kb[0];
                            victim.position[2] += kb[2];
                            out.zombie_hits.push((victim.clone(), hurt_yaw));
                        }
                    }
                }
            }
            for (bpos, primary, secondary, range, duration, p_amp) in beacon_pulses {
                let bx = f64::from(bpos.0) + 0.5;
                let bz = f64::from(bpos.2) + 0.5;
                for p in pguard.values_mut() {
                    if (p.position[0] - bx).abs() <= range && (p.position[2] - bz).abs() <= range {
                        p.effects.apply(primary, p_amp, duration);
                        out.applied_effects
                            .push((p.entity_id, primary, p_amp, duration));
                        if let Some(sec) = secondary {
                            p.effects.apply(sec, 0, duration);
                            out.applied_effects.push((p.entity_id, sec, 0, duration));
                        }
                    }
                }
            }
            for p in pguard.values_mut() {
                if let Some(mining) = &mut p.active_mining {
                    mining.elapsed_ticks = mining.elapsed_ticks.saturating_add(1);
                    if mining.expected_ticks > 0 {
                        let prog = (mining.elapsed_ticks as f32) / (mining.expected_ticks as f32);
                        if let Some(stage) = crack_stage_from_progress(prog)
                            && mining.last_stage != Some(stage)
                        {
                            mining.last_stage = Some(stage);
                            out.crack_updates.push((p.entity_id, mining.pos, stage));
                        }
                    }
                }
                let was_invisible = p.effects.has_invisibility();
                let was_glowing = p.effects.has_glowing();
                let eff_out = p.effects.tick_detailed(tick_number);
                p.vitals.max_health = 20.0 + p.effects.health_boost_bonus();
                if p.vitals.health > p.vitals.max_health {
                    p.vitals.health = p.vitals.max_health;
                }
                if !p.effects.has_effect(effect_id::ABSORPTION) && p.vitals.absorption > 0.0 {
                    p.vitals.absorption = 0.0;
                }
                for eid in eff_out.expired {
                    out.expired_effects.push((p.entity_id, eid));
                }
                let inv_or_glow_changed = was_invisible != p.effects.has_invisibility()
                    || was_glowing != p.effects.has_glowing();
                let mut changed = false;
                if eff_out.heal_hp > 0.0 && p.vitals.heal_amount(eff_out.heal_hp) {
                    changed = true;
                }
                if eff_out.poison_damage > 0.0 && !p.vitals.is_dead() && p.vitals.health > 1.0 {
                    p.vitals.health = (p.vitals.health - eff_out.poison_damage).max(1.0);
                    changed = true;
                }
                if eff_out.wither_damage > 0.0 && !p.vitals.is_dead() {
                    p.vitals.health = (p.vitals.health - eff_out.wither_damage).max(0.0);
                    changed = true;
                }
                if eff_out.exhaustion_penalty > 0.0
                    && p.vitals.add_exhaustion(eff_out.exhaustion_penalty)
                {
                    changed = true;
                }
                if p.vitals.tick_natural(tick_number) {
                    changed = true;
                }
                let &(head_w, feet_w, in_lava, in_fire) = player_fluid_env
                    .get(&p.entity_id)
                    .unwrap_or(&(false, false, false, false));
                let vulnerable = matches!(p.game_mode, GameMode::Survival | GameMode::Adventure);
                let armor_pts = p.inventory.total_armor_points();
                let fire_res = p.effects.has_fire_resistance();
                let f_res = p.vitals.tick_fluids(
                    head_w && !p.effects.has_water_breathing(),
                    feet_w,
                    in_lava && !fire_res,
                    in_fire && !fire_res,
                    armor_pts,
                    vulnerable,
                );
                if fire_res && p.vitals.fire_ticks > 0 {
                    p.vitals.fire_ticks = 0;
                }
                if f_res.health_changed {
                    changed = true;
                }
                if f_res.hurt_by_fluid {
                    out.fluid_hurt_players.push((p.entity_id, p.vitals));
                }
                if f_res.air_changed || f_res.fire_changed || inv_or_glow_changed {
                    out.metadata_updates.push((
                        p.entity_id,
                        p.vitals.fire_ticks > 0,
                        p.sneaking,
                        p.sprinting,
                        p.effects.has_invisibility(),
                        p.effects.has_glowing(),
                        p.vitals.air_supply,
                    ));
                }
                if changed {
                    out.healed_players.push((p.entity_id, p.vitals));
                }
            }
        }

        // Step active 3D arrows (ballistic flight, block impact, mob/PvP hits, and shooter XP!)
        {
            let mut aguard = self.arrows.write().expect("arrows lock");
            let arrow_ids: Vec<i32> = aguard.keys().copied().collect();
            for aid in arrow_ids {
                let Some(mut arrow) = aguard.get(&aid).cloned() else {
                    continue;
                };
                arrow.step_flight();
                if arrow.is_expired() {
                    aguard.remove(&aid);
                    out.despawned_items.push(aid);
                    continue;
                }

                // Solid terrain impact check (+ Target Block signal pulse!)
                let bx = arrow.position[0].floor() as i32;
                let by = arrow.position[1].floor() as i32;
                let bz = arrow.position[2].floor() as i32;
                let st = self.get_block(bx, by, bz);
                let passable = server_world::placement::is_passable_state(st);
                if !passable {
                    if is_target_block(st) {
                        let fx = (arrow.position[0] - (bx as f64 + 0.5)).abs() as f32;
                        let fy = (arrow.position[1] - (by as f64 + 0.5)).abs() as f32;
                        let fz = (arrow.position[2] - (bz as f64 + 0.5)).abs() as f32;
                        let dist = ((fx * fx + fy * fy + fz * fz).sqrt() / 0.72).clamp(0.0, 1.0);
                        let p = target_power_from_distance(dist);
                        let ns = set_block_power_prop(st, p);
                        if self.set_block(bx, by, bz, ns) {
                            let now = self.game_time.load(Ordering::Relaxed).max(0) as u64;
                            out.detector_updates.push(((bx, by, bz), ns));
                            self.redstone
                                .lock()
                                .expect("redstone lock")
                                .schedule(now + TARGET_ARROW_DELAY, (bx, by, bz));
                            for wchg in self.notify_redstone_update((bx, by, bz)) {
                                out.detector_updates.push(wchg);
                            }
                        }
                    }
                    aguard.remove(&aid);
                    out.despawned_items.push(aid);
                    continue;
                }

                // Check End Crystal or Ender Dragon hit by arrow
                let (hit_crystal_eid, hit_dragon_eid) = {
                    let dguard = self.dragon_fight.read().expect("dragon_fight lock");
                    if let Some(fight) = dguard.as_ref() {
                        let hc = fight
                            .crystals
                            .iter()
                            .find(|c| c.alive && arrow.intersects_target(c.position, 1.0, 2.0))
                            .map(|c| c.entity_id);
                        let hd = if hc.is_none()
                            && fight.alive
                            && arrow.intersects_target(fight.position, 4.0, 5.0)
                        {
                            Some(fight.dragon_entity_id)
                        } else {
                            None
                        };
                        (hc, hd)
                    } else {
                        (None, None)
                    }
                };
                if let Some(ceid) = hit_crystal_eid {
                    aguard.remove(&aid);
                    out.despawned_items.push(aid);
                    if let Some((cpos, backlash, duuid, hfrac)) = self.destroy_end_crystal(ceid) {
                        out.crystal_removals.push((ceid, cpos));
                        if backlash > 0.0 {
                            out.boss_bar_progress.push((duuid, hfrac));
                        }
                    }
                    continue;
                }
                if let Some(deid) = hit_dragon_eid {
                    aguard.remove(&aid);
                    out.despawned_items.push(aid);
                    if let Some((applied, _dying, duuid, hfrac)) =
                        self.attack_dragon(deid, arrow.damage, true)
                        && applied > 0.0
                    {
                        out.boss_bar_progress.push((duuid, hfrac));
                    }
                    continue;
                }

                // Check Overworld mob hit
                let hit_mob_id = {
                    let mguard = self.mobs.read().expect("mobs lock");
                    mguard
                        .values()
                        .find(|m| arrow.intersects_target(m.position, 0.42, 1.85))
                        .map(|m| m.entity_id)
                };
                if let Some(mid) = hit_mob_id {
                    aguard.remove(&aid);
                    out.despawned_items.push(aid);
                    if let Some((mob_snap, hyaw, died)) =
                        self.attack_mob(mid, arrow.prev_position, arrow.damage)
                    {
                        if let Some(pid) = arrow.potion_id {
                            for spec in potion_effects(pid) {
                                if spec.effect_id == effect_id::INSTANT_DAMAGE && !died {
                                    let bonus = 6.0 * (1 << spec.amplifier.min(2)) as f32;
                                    let _ = self.attack_mob(mid, arrow.position, bonus);
                                }
                            }
                        }
                        if died && !mob_snap.is_baby {
                            out.breed_xp_spawns
                                .push((mob_snap.position, mob_snap.kind.death_xp()));
                        }
                        out.arrow_hit_mobs.push((mob_snap, hyaw, died));
                    }
                    continue;
                }

                // Check PvP player hit
                let hit_pid = {
                    let pguard = self.players.read().expect("players lock");
                    pguard
                        .values()
                        .find(|p| {
                            p.entity_id != arrow.shooter_entity_id
                                && matches!(p.game_mode, GameMode::Survival | GameMode::Adventure)
                                && !p.vitals.is_dead()
                                && arrow.intersects_target(p.position, 0.35, 1.8)
                        })
                        .map(|p| p.entity_id)
                };
                if let Some(pid) = hit_pid {
                    aguard.remove(&aid);
                    out.despawned_items.push(aid);
                    if let Some((victim, _, hyaw)) =
                        self.attack_player(pid, arrow.prev_position, arrow.damage)
                    {
                        for (armor_idx, ast) in victim.inventory.armor.iter().enumerate() {
                            out.slot_updates
                                .push((victim.entity_id, 36 + armor_idx, *ast));
                        }
                        let v_slot = victim.inventory.selected_hotbar.min(8);
                        out.slot_updates.push((
                            victim.entity_id,
                            v_slot,
                            victim.inventory.main[v_slot],
                        ));
                        out.zombie_hits.push((victim, hyaw));
                    }
                    if let Some(pot_id) = arrow.potion_id {
                        let applied = self.apply_potion_to_player(pid, pot_id, 0.125);
                        for (eff_id, amp, dur) in applied.effects {
                            out.applied_effects.push((pid, eff_id, amp, dur));
                        }
                        if let Some(v) = applied.vitals_changed {
                            out.healed_players.push((pid, v));
                        }
                    }
                    continue;
                }

                out.moved_arrows.push(arrow.clone());
                aguard.insert(aid, arrow);
            }
        }

        // Step thrown splash & lingering potions
        {
            let mut tguard = self.thrown_potions.write().expect("thrown_potions lock");
            let t_ids: Vec<i32> = tguard.keys().copied().collect();
            for tid in t_ids {
                let Some(mut proj) = tguard.get(&tid).cloned() else {
                    continue;
                };
                proj.step_flight();
                let st = self.get_block(
                    proj.position[0].floor() as i32,
                    proj.position[1].floor() as i32,
                    proj.position[2].floor() as i32,
                );
                let hit_block = !server_world::placement::is_passable_state(st);
                let hit_entity = {
                    let pguard = self.players.read().expect("players lock");
                    pguard.values().any(|p| {
                        (p.entity_id != proj.shooter_entity_id || proj.ticks_alive > 4)
                            && !p.vitals.is_dead()
                            && ((p.position[0] - proj.position[0]).powi(2)
                                + ((p.position[1] + 0.9) - proj.position[1]).powi(2)
                                + (p.position[2] - proj.position[2]).powi(2))
                                <= 0.65 * 0.65
                    })
                };
                if hit_block || hit_entity || proj.ticks_alive >= 100 {
                    tguard.remove(&tid);
                    let argb = potion_color(proj.potion_id);
                    out.despawned_items.push(tid);
                    out.potion_impacts.push((
                        tid,
                        proj.position,
                        proj.is_lingering,
                        proj.potion_id,
                        argb,
                    ));
                    if proj.is_lingering {
                        out.pending_clouds
                            .push((proj.position, proj.potion_id, argb));
                    } else {
                        let affected_ids: Vec<(i32, f32)> = {
                            let pguard = self.players.read().expect("players lock");
                            pguard
                                .values()
                                .filter(|p| {
                                    !p.vitals.is_dead() && p.game_mode != GameMode::Spectator
                                })
                                .filter_map(|p| {
                                    let dx = (p.position[0] - proj.position[0]).abs();
                                    let dy = ((p.position[1] + 0.9) - proj.position[1]).abs();
                                    let dz = (p.position[2] - proj.position[2]).abs();
                                    if dx <= 4.0 && dy <= 2.0 && dz <= 4.0 {
                                        let d = (dx * dx + dy * dy + dz * dz).sqrt();
                                        if d <= 4.0 {
                                            Some((
                                                p.entity_id,
                                                (1.0 - d / 4.0).clamp(0.25, 1.0) as f32,
                                            ))
                                        } else {
                                            None
                                        }
                                    } else {
                                        None
                                    }
                                })
                                .collect()
                        };
                        for (pid, scale) in affected_ids {
                            let applied = self.apply_potion_to_player(pid, proj.potion_id, scale);
                            for (eff_id, amp, dur) in applied.effects {
                                out.applied_effects.push((pid, eff_id, amp, dur));
                            }
                            if let Some(v) = applied.vitals_changed {
                                out.healed_players.push((pid, v));
                            }
                        }
                    }
                } else {
                    out.moved_potions.push(proj.clone());
                    tguard.insert(tid, proj);
                }
            }
        }

        // Step active lingering AreaEffectClouds (`radius`, periodic effects & despawn)
        {
            let mut cguard = self.area_clouds.write().expect("area_clouds lock");
            let c_ids: Vec<i32> = cguard.keys().copied().collect();
            for cid in c_ids {
                let Some(mut cloud) = cguard.get(&cid).cloned() else {
                    continue;
                };
                let can_apply = cloud.step_tick();
                if can_apply {
                    let inside: Vec<i32> = {
                        let pguard = self.players.read().expect("players lock");
                        let r2 = f64::from(cloud.radius) * f64::from(cloud.radius);
                        pguard
                            .values()
                            .filter(|p| !p.vitals.is_dead() && p.game_mode != GameMode::Spectator)
                            .filter(|p| {
                                let dx = p.position[0] - cloud.position[0];
                                let dz = p.position[2] - cloud.position[2];
                                let dy = (p.position[1] - cloud.position[1]).abs();
                                dx * dx + dz * dz <= r2 && dy <= 2.0
                            })
                            .map(|p| p.entity_id)
                            .collect()
                    };
                    for pid in inside {
                        cloud.consume_on_use();
                        let applied = self.apply_potion_to_player(pid, cloud.potion_id, 0.25);
                        for (eff_id, amp, dur) in applied.effects {
                            out.applied_effects.push((pid, eff_id, amp, dur));
                        }
                        if let Some(v) = applied.vitals_changed {
                            out.healed_players.push((pid, v));
                        }
                    }
                }
                if cloud.is_expired() {
                    cguard.remove(&cid);
                    out.despawned_items.push(cid);
                } else {
                    if tick_number.is_multiple_of(5) {
                        out.cloud_updates.push((
                            cid,
                            cloud.radius,
                            cloud.ticks_alive < cloud.wait_ticks,
                            cloud.argb_color,
                        ));
                    }
                    cguard.insert(cid, cloud);
                }
            }
        }

        // Auto-pickup nearby floating item drops within 2.0 blocks!
        {
            let mut pguard = self.players.write().expect("players lock");
            let mut dguard = self.item_drops.write().expect("item_drops lock");
            let drop_ids: Vec<i32> = dguard.keys().copied().collect();
            for drop_id in drop_ids {
                let Some(drop) = dguard.get(&drop_id).cloned() else {
                    continue;
                };
                if tick_number > drop.spawn_tick + 6_000 {
                    dguard.remove(&drop_id);
                    out.despawned_items.push(drop_id);
                    continue;
                }
                if tick_number < drop.spawn_tick + 4 {
                    continue;
                }
                let collector_id = pguard
                    .values()
                    .filter(|p| !p.vitals.is_dead() && p.game_mode != GameMode::Spectator)
                    .find(|p| {
                        let dx = p.position[0] - drop.position[0];
                        let dy = (p.position[1] + 0.5) - drop.position[1];
                        let dz = p.position[2] - drop.position[2];
                        dx * dx + dy * dy + dz * dz <= 2.15 * 2.15
                    })
                    .map(|p| p.entity_id);

                if let Some(pid) = collector_id
                    && let Some(collector) = pguard.get_mut(&pid)
                {
                    let stack = ItemStack::new(drop.item_id, drop.count);
                    let leftover = collector.inventory.insert(stack);
                    let picked = drop.count.saturating_sub(leftover.count);
                    if picked > 0 {
                        if leftover.is_empty() {
                            dguard.remove(&drop_id);
                        } else if let Some(d) = dguard.get_mut(&drop_id) {
                            d.count = leftover.count;
                        }
                        out.picked_up_items.push((
                            drop_id,
                            pid,
                            picked,
                            collector.inventory.clone(),
                        ));
                    }
                }
            }
        }

        // Tick floating XP Orbs: magnetic attraction, Mending repair & XP bar grant
        {
            let mut pguard = self.players.write().expect("players lock");
            let mut oguard = self.xp_orbs.write().expect("xp_orbs lock");
            let orb_ids: Vec<i32> = oguard.keys().copied().collect();
            for orb_id in orb_ids {
                let Some(mut orb) = oguard.get(&orb_id).cloned() else {
                    continue;
                };
                if orb.is_expired(tick_number) {
                    oguard.remove(&orb_id);
                    out.despawned_items.push(orb_id);
                    continue;
                }
                let nearest = pguard
                    .values()
                    .filter(|p| !p.vitals.is_dead() && p.game_mode != GameMode::Spectator)
                    .map(|p| {
                        let dx = p.position[0] - orb.position[0];
                        let dy = (p.position[1] + 0.6) - orb.position[1];
                        let dz = p.position[2] - orb.position[2];
                        (p.entity_id, p.position, dx * dx + dy * dy + dz * dz)
                    })
                    .min_by(|a, b| a.2.total_cmp(&b.2));

                if let Some((pid, ppos, d2)) = nearest {
                    if d2 <= WorldXpOrb::PICKUP_RADIUS * WorldXpOrb::PICKUP_RADIUS {
                        oguard.remove(&orb_id);
                        if let Some(collector) = pguard.get_mut(&pid) {
                            let (rem_xp, repaired_slots) =
                                collector.inventory.apply_mending_xp(orb.xp_value);
                            for (slot, st) in repaired_slots {
                                out.slot_updates.push((pid, slot, st));
                            }
                            if rem_xp > 0 {
                                let leveled = collector.vitals.add_experience(rem_xp);
                                out.xp_updates.push((pid, collector.vitals));
                                if leveled {
                                    out.levelup_players.push(pid);
                                }
                            }
                            out.collected_xp_orbs.push((orb_id, pid));
                        }
                        continue;
                    }
                    if orb.step_toward_player(ppos) {
                        out.moved_xp_orbs.push(orb.clone());
                        oguard.insert(orb_id, orb);
                    }
                }
            }
        }

        // Step active Boats & Minecarts (water buoyancy, rail tracking, detector/activator rails)
        {
            let mut vguard = self.vehicles.write().expect("vehicles lock");
            let v_ids: Vec<i32> = vguard.keys().copied().collect();
            let mut detector_edits: Vec<((i32, i32, i32), bool)> = Vec::new();
            for vid in v_ids {
                let Some(mut veh) = vguard.get(&vid).cloned() else {
                    continue;
                };
                let step_out = veh.step_physics(
                    |x, y, z| self.get_block(x, y, z) == generated_blocks::default_state::WATER,
                    |x, y, z| {
                        let st = self.get_block(x, y, z);
                        !server_world::generated_blocks::is_air_state(st)
                            && st != generated_blocks::default_state::WATER
                    },
                    |x, y, z| {
                        let st = self.get_block(x, y, z);
                        let bare = server_world::placement::bare_block_name(st);
                        if !server_world::placement::is_rail_name(bare) {
                            return None;
                        }
                        let shape =
                            generated_blocks::state_property(st, "shape").unwrap_or("north_south");
                        let own_pow =
                            generated_blocks::state_property(st, "powered") == Some("true");
                        let adj_pow = own_pow
                            || [
                                (x + 1, y, z),
                                (x - 1, y, z),
                                (x, y, z + 1),
                                (x, y, z - 1),
                                (x, y - 1, z),
                            ]
                            .into_iter()
                            .any(|(ax, ay, az)| {
                                let ab = server_world::placement::bare_block_name(
                                    self.get_block(ax, ay, az),
                                );
                                matches!(
                                    ab,
                                    "redstone_torch" | "redstone_wall_torch" | "redstone_block"
                                ) || generated_blocks::state_property(
                                    self.get_block(ax, ay, az),
                                    "powered",
                                ) == Some("true")
                            });
                        Some((bare, shape, adj_pow))
                    },
                );
                detector_edits.extend(step_out.detector_changes);
                if step_out.eject_riders {
                    let mut pguard = self.players.write().expect("players lock");
                    for p in pguard.values_mut() {
                        if p.riding_entity_id == Some(vid) {
                            p.riding_entity_id = None;
                            out.ejected_players.push((p.entity_id, vid));
                        }
                    }
                }
                if step_out.moved {
                    out.moved_vehicles.push(veh.clone());
                }
                vguard.insert(vid, veh);
            }
            drop(vguard);
            for (dpos, active) in detector_edits {
                let st = self.get_block(dpos.0, dpos.1, dpos.2);
                if server_world::placement::bare_block_name(st) == "detector_rail"
                    && let Some(next_st) = generated_blocks::with_state_property(
                        st,
                        "powered",
                        if active { "true" } else { "false" },
                    )
                    && self.set_block(dpos.0, dpos.1, dpos.2, next_st)
                {
                    out.detector_updates.push((dpos, next_st));
                }
            }
        }

        // Step active Fishing Bobbers (`bite_countdown`, `DATA_BITING`)
        {
            let mut fguard = self.fishing_hooks.write().expect("fishing_hooks lock");
            let f_ids: Vec<i32> = fguard.keys().copied().collect();
            for fid in f_ids {
                let Some(mut hook) = fguard.get(&fid).cloned() else {
                    continue;
                };
                let prev_pos = hook.position;
                let meta_changed = hook.step_tick(|x, y, z| {
                    self.get_block(x, y, z) == generated_blocks::default_state::WATER
                });
                if meta_changed {
                    out.hook_meta_updates.push((
                        hook.entity_id,
                        hook.hooked_entity_id,
                        hook.is_biting(),
                    ));
                }
                let d2 = (hook.position[0] - prev_pos[0]).powi(2)
                    + (hook.position[1] - prev_pos[1]).powi(2)
                    + (hook.position[2] - prev_pos[2]).powi(2);
                if d2 > 1e-6 {
                    out.hook_moved.push(hook.clone());
                }
                fguard.insert(fid, hook);
            }
        }

        out
    }

    pub fn update_player_gamemode(&self, entity_id: i32, mode: GameMode) {
        if let Some(p) = self
            .players
            .write()
            .expect("players lock")
            .get_mut(&entity_id)
        {
            p.game_mode = mode;
        }
    }

    pub fn remove_player(&self, entity_id: i32) -> Option<ConnectedPlayer> {
        let _ = self.dismount_player(entity_id);
        self.fishing_hooks
            .write()
            .expect("fishing_hooks lock")
            .retain(|_, h| h.owner_entity_id != entity_id);
        for mob in self.mobs.write().expect("mobs lock").values_mut() {
            if mob.leash_holder_eid == Some(entity_id) {
                mob.leash_holder_eid = None;
            }
        }
        let removed = self
            .players
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&entity_id);
        self.unregister_direct_channel(entity_id);
        removed
    }

    pub fn online_usernames(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .players
            .read()
            .expect("players lock")
            .values()
            .map(|p| p.username.clone())
            .collect();
        names.sort();
        names
    }

    pub async fn save_dirty_chunks(&self, force_all: bool) -> Result<usize> {
        let to_save: Vec<WorldChunk> = {
            let mut dirty = self.dirty_chunks.write().expect("dirty lock");
            let chunks = self.chunks.read().expect("chunks lock");
            if force_all {
                dirty.clear();
                chunks.values().cloned().collect()
            } else {
                let coords: Vec<ChunkPos> = dirty.drain().collect();
                coords
                    .into_iter()
                    .filter_map(|p| chunks.get(&p).cloned())
                    .collect()
            }
        };

        if to_save.is_empty() {
            return Ok(0);
        }

        // Snapshot block entities one map at a time so no BE locks are nested with each other or dirty_chunks.
        let chunk_filter: HashSet<ChunkPos> = to_save.iter().map(|c| c.pos).collect();
        let mut bes_by_chunk: HashMap<ChunkPos, Vec<server_protocol::nbt::NbtTag>> = HashMap::new();
        {
            let guard = self.chests.read().expect("chests lock");
            crate::be_persistence::push_chests(&mut bes_by_chunk, Some(&chunk_filter), &guard);
        }
        {
            let guard = self.furnaces.read().expect("furnaces lock");
            crate::be_persistence::push_furnaces(&mut bes_by_chunk, Some(&chunk_filter), &guard);
        }
        {
            let guard = self.brewing_stands.read().expect("brewing_stands lock");
            crate::be_persistence::push_brewing_stands(
                &mut bes_by_chunk,
                Some(&chunk_filter),
                &guard,
            );
        }
        {
            let guard = self.beacons.read().expect("beacons lock");
            crate::be_persistence::push_beacons(&mut bes_by_chunk, Some(&chunk_filter), &guard);
        }
        {
            let guard = self.shulker_boxes.read().expect("shulker_boxes lock");
            crate::be_persistence::push_shulker_boxes(
                &mut bes_by_chunk,
                Some(&chunk_filter),
                &guard,
            );
        }
        {
            let guard = self.hoppers.read().expect("hoppers lock");
            crate::be_persistence::push_hoppers(&mut bes_by_chunk, Some(&chunk_filter), &guard);
        }
        {
            let guard = self.dispensers.read().expect("dispensers lock");
            crate::be_persistence::push_dispensers(&mut bes_by_chunk, Some(&chunk_filter), &guard);
        }
        {
            let guard = self.crafters.read().expect("crafters lock");
            crate::be_persistence::push_crafters(&mut bes_by_chunk, Some(&chunk_filter), &guard);
        }
        {
            let guard = self.jukeboxes.read().expect("jukeboxes lock");
            crate::be_persistence::push_jukeboxes(&mut bes_by_chunk, Some(&chunk_filter), &guard);
        }
        crate::be_persistence::sort_block_entity_buckets(&mut bes_by_chunk);

        let region_dir = self.region_dir.clone();
        tokio::task::spawn_blocking(move || -> Result<usize> {
            let now_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as u32;

            let mut by_region: HashMap<(i32, i32), Vec<WorldChunk>> = HashMap::new();
            for c in to_save {
                by_region.entry(region_coords(c.pos)).or_default().push(c);
            }

            let mut total = 0usize;
            for ((rx, rz), list) in by_region {
                let path = region_file_path(&region_dir, rx, rz);
                let mut reg = AnvilRegion::load_or_create(&path)?;
                for c in &list {
                    let bes = bes_by_chunk.get(&c.pos).map(Vec::as_slice).unwrap_or(&[]);
                    reg.put_chunk_with_block_entities(c, bes, now_secs)?;
                    total += 1;
                }
                reg.save_atomic(&path)?;
            }
            Ok(total)
        })
        .await
        .context("join Anvil save worker")?
    }

    /// Auto-fills an open `2x2` or `3x3` crafting grid from the player's inventory for `c2s::PLACE_RECIPE`.
    pub fn apply_place_recipe(
        &self,
        entity_id: i32,
        container_id: i32,
        recipe_id: u32,
        use_max: bool,
    ) -> Option<(OpenedContainerSnapshot, PlayerInventory)> {
        let dp = server_inventory::datapack::active_datapack()?;
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        apply_place_recipe_for_player(dp, p, container_id, recipe_id, use_max)
    }

    /// Applies all instant + timed effects of `potion_id` (`0..=45`) scaled by `duration_scale` to `entity_id`.
    pub fn apply_potion_to_player(
        &self,
        entity_id: i32,
        potion_id: u8,
        duration_scale: f32,
    ) -> AppliedPotionOutcome {
        let mut out = AppliedPotionOutcome::default();
        let mut pguard = self.players.write().expect("players lock");
        let Some(p) = pguard.get_mut(&entity_id) else {
            return out;
        };
        let specs = potion_effects(potion_id);
        let mut vitals_dirty = false;
        for &spec in specs {
            if is_instantaneous(spec.effect_id) {
                match spec.effect_id {
                    effect_id::INSTANT_HEALTH => {
                        let hp = 4.0 * (1 << spec.amplifier.min(3)) as f32 * duration_scale;
                        if p.vitals.heal_amount(hp) {
                            vitals_dirty = true;
                        }
                    }
                    effect_id::INSTANT_DAMAGE => {
                        let dmg = 6.0 * (1 << spec.amplifier.min(3)) as f32 * duration_scale;
                        if p.vitals.apply_damage_with_armor(dmg, 0) > 0.0 {
                            vitals_dirty = true;
                        }
                    }
                    effect_id::SATURATION => {
                        let food = (spec.amplifier as i32 + 1).max(1);
                        p.vitals.food = (p.vitals.food + food).min(20);
                        p.vitals.saturation =
                            (p.vitals.saturation + (food as f32) * 2.0).min(p.vitals.food as f32);
                        vitals_dirty = true;
                    }
                    _ => {}
                }
            } else {
                let dur = ((spec.duration_ticks as f32) * duration_scale)
                    .round()
                    .max(1.0) as i32;
                p.effects.apply(spec.effect_id, spec.amplifier, dur);
                if spec.effect_id == effect_id::ABSORPTION {
                    p.vitals.absorption = p
                        .vitals
                        .absorption
                        .max(4.0 * (f32::from(spec.amplifier) + 1.0));
                } else if spec.effect_id == effect_id::HEALTH_BOOST {
                    p.vitals.max_health = 20.0 + p.effects.health_boost_bonus();
                }
                out.effects.push((spec.effect_id, spec.amplifier, dur));
            }
        }
        if vitals_dirty {
            out.vitals_changed = Some(p.vitals);
        }
        out
    }
}

#[derive(Debug, Clone, Default)]
pub struct AppliedPotionOutcome {
    pub effects: Vec<(u32, u8, i32)>,
    pub vitals_changed: Option<PlayerVitals>,
}

/// Auto-fills a player's open `2x2` or `3x3` crafting grid from `dp` without mixing
/// distinct item IDs within a single crafting slot or exceeding max stack sizes.
pub fn apply_place_recipe_for_player(
    dp: &server_inventory::RuntimeDataPack,
    p: &mut ConnectedPlayer,
    container_id: i32,
    recipe_id: u32,
    use_max: bool,
) -> Option<(OpenedContainerSnapshot, PlayerInventory)> {
    let recipe = dp.recipe_by_id(recipe_id)?;
    if p.container.container_id != container_id {
        return None;
    }
    let grid_side = match p.container.menu {
        MenuKind::Player => 2usize,
        MenuKind::Crafting => 3usize,
        _ => return None,
    };

    let mut target_slots: Vec<Vec<u32>> = vec![Vec::new(); grid_side * grid_side];
    match &recipe.kind {
        server_inventory::RuntimeRecipeKind::CraftingShaped {
            width,
            height,
            slots,
        } => {
            if (*width as usize) > grid_side || (*height as usize) > grid_side {
                return None;
            }
            for y in 0..(*height as usize) {
                for x in 0..(*width as usize) {
                    target_slots[y * grid_side + x] = slots[y * (*width as usize) + x].clone();
                }
            }
        }
        server_inventory::RuntimeRecipeKind::CraftingShapeless { ingredients } => {
            if ingredients.len() > grid_side * grid_side {
                return None;
            }
            for (i, ing) in ingredients.iter().enumerate() {
                target_slots[i] = ing.clone();
            }
        }
        _ => return None,
    }

    // Snapshot before returning existing grid items so any failure leaves server/client in sync.
    let orig_grid = p.container.craft_grid;
    let orig_inv = p.inventory.clone();
    for g in &mut p.container.craft_grid {
        if !g.is_empty() {
            let rem = p.inventory.insert(*g);
            *g = rem;
        }
    }
    if p.container.craft_grid.iter().any(|s| !s.is_empty()) {
        p.container.craft_grid = orig_grid;
        p.inventory = orig_inv;
        return None;
    }

    let rounds = if use_max { 64 } else { 1 };
    let mut filled_any = false;
    let mut locked_item_ids: Vec<Option<u32>> = vec![None; target_slots.len()];
    for _ in 0..rounds {
        // Check if we can fill one complete set of ingredients without mixing stack types
        // or exceeding any item's max stack size.
        let mut picks: Vec<Option<(usize, u32)>> = Vec::with_capacity(target_slots.len());
        let mut temp_counts = [0u8; 36];
        for (i, st) in p.inventory.main.iter().enumerate() {
            temp_counts[i] = st.count;
        }
        let mut ok = true;
        for (grid_idx, req) in target_slots.iter().enumerate() {
            if req.is_empty() {
                picks.push(None);
                continue;
            }
            let locked_id = locked_item_ids[grid_idx];
            if let Some((slot_idx, st)) = p.inventory.main.iter().enumerate().find(|(idx, s)| {
                if s.is_empty() || temp_counts[*idx] == 0 || !req.contains(&s.item_id) {
                    return false;
                }
                if let Some(id) = locked_id
                    && s.item_id != id
                {
                    return false;
                }
                let cur = p.container.craft_grid[grid_idx];
                cur.is_empty() || (cur.item_id == s.item_id && cur.count < cur.max_stack_size())
            }) {
                temp_counts[slot_idx] -= 1;
                locked_item_ids[grid_idx] = Some(st.item_id);
                picks.push(Some((slot_idx, st.item_id)));
            } else {
                ok = false;
                break;
            }
        }
        if !ok {
            break;
        }
        for (grid_idx, pick) in picks.into_iter().enumerate() {
            if let Some((inv_slot, item_id)) = pick {
                let slot_ref = &mut p.container.craft_grid[grid_idx];
                if slot_ref.is_empty() {
                    *slot_ref = ItemStack::new(item_id, 1);
                } else if slot_ref.item_id == item_id && slot_ref.count < slot_ref.max_stack_size()
                {
                    slot_ref.count += 1;
                } else {
                    continue;
                }
                p.inventory.main[inv_slot].count -= 1;
                if p.inventory.main[inv_slot].count == 0 {
                    p.inventory.main[inv_slot] = ItemStack::EMPTY;
                }
                filled_any = true;
            }
        }
    }
    if !filled_any {
        p.container.craft_grid = orig_grid;
        p.inventory = orig_inv;
        return None;
    }

    p.container.state_id += 1;
    let view = server_inventory::WindowSlotView {
        menu: p.container.menu,
        player_inv: &mut p.inventory,
        container_slots: &mut [],
        craft_grid: &mut p.container.craft_grid,
        carried: &mut p.container.carried,
        drag_slots: &mut p.container.drag_slots,
        drag_button: &mut p.container.drag_button,
    };
    let total = view.menu.total_slots();
    let mut slots: Vec<ItemStack> = (0..total).map(|i| view.get_slot(i)).collect();
    if let Some(res) = dp.match_crafting_grid(
        &p.container.craft_grid[..grid_side * grid_side],
        grid_side as u8,
        grid_side as u8,
    ) {
        slots[0] = res;
    }
    let snap = OpenedContainerSnapshot {
        container_id: p.container.container_id,
        state_id: p.container.state_id,
        menu: p.container.menu,
        slots,
        furnace_data: None,
        extra_data: Vec::new(),
    };
    Some((snap, p.inventory.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use server_inventory::{RuntimeDataPack, RuntimeRecipe, RuntimeRecipeKind};
    use solara_data::generated_items::id as item_id;

    fn test_player(menu: MenuKind, container_id: i32) -> ConnectedPlayer {
        ConnectedPlayer {
            entity_id: 1,
            username: "Tester".into(),
            uuid: Uuid::nil(),
            properties: Vec::new(),
            position: [0.0, 0.0, 0.0],
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            on_ground: true,
            sneaking: false,
            sprinting: false,
            active_mining: None,
            container: OpenContainerState {
                container_id,
                menu,
                ..Default::default()
            },
            next_window_id: 1,
            game_mode: GameMode::Survival,
            vitals: PlayerVitals::new_full(0.0),
            inventory: PlayerInventory::new_empty(),
            effects: PlayerEffects::default(),
            bed_spawn: None,
            anchor_spawn: None,
            portal_ticks: 0,
            portal_cooldown: 0,
            step_distance: 0.0,
            enchantment_seed: 0,
            riding_entity_id: None,
            active_fishing_hook: None,
            mount_screen_eid: None,
            ender_chest: [ItemStack::EMPTY; 27],
            advancements: PlayerAdvancements::default(),
            stats: PlayerStats::default(),
            is_gliding: false,
        }
    }

    #[test]
    fn apply_place_recipe_use_max_with_mixed_planks_keeps_slots_homogeneous() {
        let oak = item_id::OAK_PLANKS;
        let spruce = item_id::SPRUCE_PLANKS;
        let stick = item_id::STICK;
        let dp = RuntimeDataPack {
            from_external_data: true,
            item_tags: HashMap::from([("minecraft:planks".into(), vec![oak, spruce])]),
            recipes: vec![RuntimeRecipe {
                id: 7,
                key: "minecraft:stick".into(),
                group: String::new(),
                category_id: 3,
                result: ItemStack::new(stick, 4),
                kind: RuntimeRecipeKind::CraftingShaped {
                    width: 1,
                    height: 2,
                    slots: vec![vec![oak, spruce], vec![oak, spruce]],
                },
            }],
            block_loots: HashMap::new(),
        };

        // Case 1: 1 oak + 3 spruce with use_max=true places oak in slot 0 and spruce in slot 1
        // (mixed #minecraft:planks across slots), stops before mixing types inside slot 0, and
        // leaves the remaining 2 spruce safely in inventory.
        let mut player = test_player(MenuKind::Player, 0);
        player.inventory.main[0] = ItemStack::new(oak, 1);
        player.inventory.main[1] = ItemStack::new(spruce, 3);
        let (snap, inv_after) =
            apply_place_recipe_for_player(&dp, &mut player, 0, 7, true).expect("recipe placed");
        assert_eq!(player.container.craft_grid[0], ItemStack::new(oak, 1));
        assert_eq!(player.container.craft_grid[2], ItemStack::new(spruce, 1));
        assert_eq!(inv_after.main[0], ItemStack::EMPTY);
        assert_eq!(inv_after.main[1], ItemStack::new(spruce, 2));
        assert_eq!(snap.slots[0], ItemStack::new(stick, 4));

        // Case 2: 2 oak + 4 spruce places 1 oak in each slot (locked to oak per slot), never mixes
        // spruce into an oak-occupied slot, and preserves all 4 spruce in inventory.
        let mut player2 = test_player(MenuKind::Player, 0);
        player2.inventory.main[0] = ItemStack::new(oak, 2);
        player2.inventory.main[1] = ItemStack::new(spruce, 4);
        let (_, inv2) =
            apply_place_recipe_for_player(&dp, &mut player2, 0, 7, true).expect("recipe placed");
        assert_eq!(player2.container.craft_grid[0], ItemStack::new(oak, 1));
        assert_eq!(player2.container.craft_grid[2], ItemStack::new(oak, 1));
        assert_eq!(inv2.main[0], ItemStack::EMPTY);
        assert_eq!(inv2.main[1], ItemStack::new(spruce, 4));

        // Case 3: Failed fill (not enough ingredients) must roll back craft_grid & inventory
        // so the server never silently desyncs from the client.
        let mut player3 = test_player(MenuKind::Player, 0);
        player3.container.craft_grid[0] = ItemStack::new(item_id::COBBLESTONE, 3);
        player3.inventory.main[0] = ItemStack::new(oak, 1);
        assert!(apply_place_recipe_for_player(&dp, &mut player3, 0, 7, false).is_none());
        assert_eq!(
            player3.container.craft_grid[0],
            ItemStack::new(item_id::COBBLESTONE, 3)
        );
        assert_eq!(player3.inventory.main[0], ItemStack::new(oak, 1));
        assert_eq!(player3.inventory.main[1], ItemStack::EMPTY);
    }

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(label: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path =
                std::env::temp_dir().join(format!("solara_{label}_{}_{nanos}", std::process::id()));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn live_world_save_and_reload_persists_all_nine_block_entities() {
        let dir = TempDirGuard::new("be_roundtrip");
        let region_dir = dir.0.join("region");

        let mut sword = ItemStack::with_damage(item_id::NETHERITE_SWORD, 1, 77);
        sword.repair_cost = 5;
        sword.add_enchantment(server_inventory::ench_id::SHARPNESS, 5);
        sword.add_enchantment(server_inventory::ench_id::MENDING, 1);
        sword.set_custom_name("Dawnbreaker");

        let mut armor = ItemStack::with_damage(item_id::DIAMOND_CHESTPLATE, 1, 21);
        armor.set_trim(Some((2, 10))); // diamond + silence
        armor.add_enchantment(server_inventory::ench_id::PROTECTION, 4);

        let potion = ItemStack::with_potion(item_id::POTION, 1, 31); // regeneration
        let disc_id = solara_data::generated_items::by_key("minecraft:music_disc_blocks")
            .expect("music_disc_blocks")
            .id;

        let chest_pos = (3, 64, 5);
        let furnace_pos = (-15, 68, -2); // negative chunk (-1, -1)
        let brew_pos = (1, 65, -16); // chunk (0, -1)
        let beacon_pos = (0, 72, 0);
        let shulker_pos = (16, 64, 16); // chunk (1, 1)
        let hopper_pos = (-16, 63, 15); // chunk (-1, 0)
        let dispenser_pos = (7, 64, -7);
        let crafter_pos = (-1, 64, -1);
        let jukebox_pos = (14, 65, 14);

        {
            let world = LiveWorld::load_or_generate_dimension(
                region_dir.clone(),
                1,
                12345,
                Difficulty::Normal,
                DimensionKind::Overworld,
            )
            .expect("create world");

            let mut chest = ChestBlockEntity::new();
            chest.slots[0] = sword;
            chest.slots[1] = armor;
            chest.slots[2] = potion;
            world
                .chests
                .write()
                .expect("chests")
                .insert(chest_pos, chest);

            world.furnaces.write().expect("furnaces").insert(
                furnace_pos,
                FurnaceBlockEntity {
                    input: ItemStack::new(item_id::RAW_GOLD, 9),
                    fuel: ItemStack::new(item_id::COAL, 3),
                    output: ItemStack::new(item_id::GOLD_INGOT, 4),
                    burn_ticks_left: 500,
                    burn_max_ticks: 600,
                    cook_progress_ticks: 35,
                },
            );

            let mut stand = BrewingStandBlockEntity::new();
            stand.items[0] = potion;
            stand.items[3] = ItemStack::new(item_id::REDSTONE, 2);
            stand.items[4] = ItemStack::new(item_id::BLAZE_POWDER, 1);
            stand.brew_time = 120;
            stand.total_brew_time = 400;
            stand.fuel = 19;
            stand.total_fuel = 20;
            stand.active_reagent_item = item_id::REDSTONE;
            world
                .brewing_stands
                .write()
                .expect("brewing_stands")
                .insert(brew_pos, stand);

            world.beacons.write().expect("beacons").insert(
                beacon_pos,
                BeaconBlockEntity {
                    levels: 4,
                    primary_effect: Some(effect_id::HASTE),
                    secondary_effect: Some(effect_id::REGENERATION),
                    payment: ItemStack::new(item_id::DIAMOND, 2),
                    pulse_ticks: 55,
                },
            );

            let mut sb = [ItemStack::EMPTY; 27];
            sb[26] = armor;
            world
                .shulker_boxes
                .write()
                .expect("shulker_boxes")
                .insert(shulker_pos, sb);

            let mut hopper = HopperBlockEntity::default();
            hopper.slots[2] = ItemStack::new(item_id::IRON_INGOT, 11);
            hopper.transfer_cooldown = 6;
            world
                .hoppers
                .write()
                .expect("hoppers")
                .insert(hopper_pos, hopper);

            let mut disp = [ItemStack::EMPTY; 9];
            disp[4] = ItemStack::new(item_id::ARROW, 16);
            world
                .dispensers
                .write()
                .expect("dispensers")
                .insert(dispenser_pos, disp);

            let mut crafter = [ItemStack::EMPTY; 9];
            crafter[0] = ItemStack::new(item_id::OAK_PLANKS, 3);
            world
                .crafters
                .write()
                .expect("crafters")
                .insert(crafter_pos, crafter);

            world
                .jukeboxes
                .write()
                .expect("jukeboxes")
                .insert(jukebox_pos, disc_id);

            let saved_count = world.save_dirty_chunks(true).await.expect("save all");
            assert_eq!(saved_count, 9);
        }

        let reloaded = LiveWorld::load_or_generate_dimension(
            region_dir,
            1,
            12345,
            Difficulty::Normal,
            DimensionKind::Overworld,
        )
        .expect("reload world");

        let rc = &reloaded.chests.read().expect("chests")[&chest_pos];
        assert_eq!(rc.slots[0], sword);
        assert_eq!(rc.slots[1], armor);
        assert_eq!(rc.slots[2], potion);

        let rf = &reloaded.furnaces.read().expect("furnaces")[&furnace_pos];
        assert_eq!(rf.input, ItemStack::new(item_id::RAW_GOLD, 9));
        assert_eq!(rf.fuel, ItemStack::new(item_id::COAL, 3));
        assert_eq!(rf.output, ItemStack::new(item_id::GOLD_INGOT, 4));
        assert_eq!(rf.burn_ticks_left, 500);
        assert_eq!(rf.burn_max_ticks, 600);
        assert_eq!(rf.cook_progress_ticks, 35);

        let rbs = &reloaded.brewing_stands.read().expect("brewing_stands")[&brew_pos];
        assert_eq!(rbs.items[0], potion);
        assert_eq!(rbs.items[3], ItemStack::new(item_id::REDSTONE, 2));
        assert_eq!(rbs.items[4], ItemStack::new(item_id::BLAZE_POWDER, 1));
        assert_eq!(rbs.brew_time, 120);
        assert_eq!(rbs.total_brew_time, 400);
        assert_eq!(rbs.fuel, 19);
        assert_eq!(rbs.total_fuel, 20);
        assert_eq!(rbs.active_reagent_item, item_id::REDSTONE);

        let rb = &reloaded.beacons.read().expect("beacons")[&beacon_pos];
        assert_eq!(rb.levels, 4);
        assert_eq!(rb.primary_effect, Some(effect_id::HASTE));
        assert_eq!(rb.secondary_effect, Some(effect_id::REGENERATION));
        assert_eq!(rb.payment, ItemStack::new(item_id::DIAMOND, 2));
        assert_eq!(rb.pulse_ticks, 55);

        assert_eq!(
            reloaded.shulker_boxes.read().expect("shulker_boxes")[&shulker_pos][26],
            armor
        );
        let rh = &reloaded.hoppers.read().expect("hoppers")[&hopper_pos];
        assert_eq!(rh.slots[2], ItemStack::new(item_id::IRON_INGOT, 11));
        assert_eq!(rh.transfer_cooldown, 6);
        assert_eq!(
            reloaded.dispensers.read().expect("dispensers")[&dispenser_pos][4],
            ItemStack::new(item_id::ARROW, 16)
        );
        assert_eq!(
            reloaded.crafters.read().expect("crafters")[&crafter_pos][0],
            ItemStack::new(item_id::OAK_PLANKS, 3)
        );
        assert_eq!(
            reloaded.jukeboxes.read().expect("jukeboxes")[&jukebox_pos],
            disc_id
        );
    }

    #[tokio::test]
    async fn live_world_save_dirty_chunks_false_persists_chest_mutation_and_removal() {
        let dir = TempDirGuard::new("be_dirty");
        let region_dir = dir.0.join("region");
        let pos = (4, 64, 4);

        let world = LiveWorld::load_or_generate_dimension(
            region_dir.clone(),
            0,
            7,
            Difficulty::Normal,
            DimensionKind::Overworld,
        )
        .expect("create world");
        let mut p = test_player(MenuKind::Player, 0);
        p.inventory.main[0] = ItemStack::new(item_id::EMERALD, 5);
        world
            .players
            .write()
            .expect("players")
            .insert(p.entity_id, p);

        world.interact_chest(1, pos, 0).expect("deposit emerald");
        assert_eq!(world.save_dirty_chunks(false).await.expect("save dirty"), 1);

        let after_insert = LiveWorld::load_or_generate_dimension(
            region_dir.clone(),
            0,
            7,
            Difficulty::Normal,
            DimensionKind::Overworld,
        )
        .expect("reload after insert");
        assert_eq!(
            after_insert.chests.read().expect("chests")[&pos].slots[0],
            ItemStack::new(item_id::EMERALD, 5)
        );

        let dropped = after_insert.drain_broken_block_entity(pos);
        assert_eq!(dropped, vec![ItemStack::new(item_id::EMERALD, 5)]);
        assert_eq!(
            after_insert
                .save_dirty_chunks(false)
                .await
                .expect("save removal"),
            1
        );

        let after_remove = LiveWorld::load_or_generate_dimension(
            region_dir,
            0,
            7,
            Difficulty::Normal,
            DimensionKind::Overworld,
        )
        .expect("reload after remove");
        assert!(
            !after_remove
                .chests
                .read()
                .expect("chests")
                .contains_key(&pos)
        );
    }

    #[tokio::test]
    async fn direct_channels_isolate_recipients_and_broadcast_near_filters_by_distance() {
        let dir = TempDirGuard::new("direct_spatial");
        let world = LiveWorld::load_or_generate_dimension(
            dir.0.join("region"),
            0,
            11,
            Difficulty::Normal,
            DimensionKind::Overworld,
        )
        .expect("create world");

        let mut p1 = test_player(MenuKind::Player, 0);
        p1.entity_id = 101;
        p1.username = "NearPlayer".to_owned();
        p1.position = [8.0, 64.0, 8.0];
        let mut p2 = test_player(MenuKind::Player, 0);
        p2.entity_id = 202;
        p2.username = "FarPlayer".to_owned();
        p2.position = [800.0, 64.0, 800.0];

        let mut rx1 = world.register_direct_channel(101, 4);
        let mut rx2 = world.register_direct_channel(202, 4);
        world.add_player(p1);
        world.add_player(p2);

        // Direct packet only hits target player.
        world.send_direct(101, 77, Bytes::from_static(b"direct"));
        match rx1.try_recv() {
            Ok(DirectEvent::Packet {
                packet_id: 77,
                payload,
            }) => {
                assert_eq!(&payload[..], b"direct");
            }
            other => panic!("expected direct packet for p1, got {other:?}"),
        }
        assert!(
            rx2.try_recv().is_err(),
            "p2 must not receive p1's direct packet"
        );

        // Spatial broadcast hits near player only.
        world.broadcast_near(8.0, 8.0, 4, None, 88, Bytes::from_static(b"near"));
        match rx1.try_recv() {
            Ok(DirectEvent::Packet {
                packet_id: 88,
                payload,
            }) => {
                assert_eq!(&payload[..], b"near");
            }
            other => panic!("expected near packet for p1, got {other:?}"),
        }
        assert!(
            rx2.try_recv().is_err(),
            "distant player must not receive near packet"
        );

        // Chunk broadcast honors player view radius.
        world.broadcast_chunk(ChunkPos { x: 0, z: 0 }, 89, Bytes::from_static(b"chunk"));
        match rx1.try_recv() {
            Ok(DirectEvent::Packet { packet_id: 89, .. }) => {}
            other => panic!("expected chunk packet for p1, got {other:?}"),
        }
        assert!(
            rx2.try_recv().is_err(),
            "distant player must not receive chunk packet"
        );

        // Kick targets only named player's direct channel.
        world.kick_player("FarPlayer", "bye");
        assert!(rx1.try_recv().is_err(), "p1 must not receive p2's kick");
        match rx2.try_recv() {
            Ok(DirectEvent::Kick { reason }) => assert_eq!(reason, "bye"),
            other => panic!("expected kick for p2, got {other:?}"),
        }

        // Removing player cleans up direct sender entry.
        assert!(world.remove_player(101).is_some());
        assert!(!world.direct_senders.read().unwrap().contains_key(&101));
    }

    #[tokio::test]
    async fn breaking_shulker_box_drains_contents_and_clears_persistence() {
        let dir = TempDirGuard::new("shulker_break");
        let region_dir = dir.0.join("region");
        let pos = (3, 64, 3);
        let world = LiveWorld::load_or_generate_dimension(
            region_dir.clone(),
            0,
            17,
            Difficulty::Normal,
            DimensionKind::Overworld,
        )
        .expect("create world");

        let mut box_slots = [ItemStack::EMPTY; 27];
        box_slots[0] = ItemStack::new(item_id::DIAMOND, 4);
        box_slots[12] = ItemStack::new(item_id::GOLD_INGOT, 9);
        world
            .shulker_boxes
            .write()
            .expect("shulker_boxes")
            .insert(pos, box_slots);
        world.mark_chunk_dirty_at(pos);
        assert_eq!(world.save_dirty_chunks(false).await.expect("save"), 1);

        let dropped = world.drain_broken_block_entity(pos);
        assert_eq!(
            dropped,
            vec![
                ItemStack::new(item_id::DIAMOND, 4),
                ItemStack::new(item_id::GOLD_INGOT, 9),
            ]
        );
        assert!(
            !world
                .shulker_boxes
                .read()
                .expect("shulker_boxes")
                .contains_key(&pos)
        );
        assert_eq!(
            world.save_dirty_chunks(false).await.expect("save removal"),
            1
        );

        let reloaded = LiveWorld::load_or_generate_dimension(
            region_dir,
            0,
            17,
            Difficulty::Normal,
            DimensionKind::Overworld,
        )
        .expect("reload");
        assert!(
            !reloaded
                .shulker_boxes
                .read()
                .expect("shulker_boxes")
                .contains_key(&pos)
        );
    }
}
