//! Native `wgpu` + `winit` 3D voxel, GPU mega-buffer + `multi_draw_indexed_indirect`,
//! 3D players & mobs, target block selection outline, FPS mouse-look, and 2D Survival UI renderer
//! for Solara-Client (Windows & Linux).

pub mod gui_atlas;
pub mod perf_opt;
pub mod player_skin;

use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use client_effects::ClientEffects;
use client_particles::{Particle, ParticleWorld};
use client_progression::ProgressionState;
use client_ui::{
    AppScreen, BossBarView, ClientOptions, ContainerExtraHit, ContainerMenuKind, DeathScreenAction,
    HudModel, KeyAction, MenuHitAction, MenuState, OptionsTab, QUICK_CRAFT_RECIPES,
    RecipeBookEntryUi, RecipeBookHitAction, ServerListEntry, ServerPingState,
    SingleplayerWorldEntry, UiSlotDisplay, UiVertex, apply_menu_slider,
    build_full_ui_vertices_layered, build_menu_ui_vertices, collect_menu_sliders,
    hit_test_container_extra, hit_test_container_slot_with_recipe_book, hit_test_death_screen,
    hit_test_menu, hit_test_menu_slider, hit_test_pause_menu, hit_test_recipe_book,
    is_inside_container_panel_with_recipe_book, is_inside_recipe_book_panel, menu_band_bounds_px,
    menu_gui_scale, slider_ratio_from_cursor,
};
use client_world::assets::{
    BlockTextureAtlas, PanoramaCubemap, RuntimeGuiTextures, TILE_BYTES, TILE_SIZE,
    procedural_block_color,
};
use client_world::generated_blocks;
use client_world::mesh::{PackedVoxelVertex, SectionMesh};
use client_world::skins::{
    CAPE_HEIGHT, CAPE_WIDTH, SKIN_HEIGHT, SKIN_WIDTH, SkinModel, procedural_default_skin_64x64,
};
use glam::{Mat4, Vec3, Vec4};
use gui_atlas::GuiTexRenderer;
use player_skin::{build_player_cape_mesh, build_textured_player_mesh, skin_vertex_layout};
use solara_data::{generated_entities, generated_items, item_max_durability};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;
use uuid::Uuid;
use wgpu::util::DeviceExt;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

/// 9-slot building block palette displayed in the client Hotbar HUD (matching Solara-Server slots 0..=8).
pub const HUD_HOTBAR_BLOCKS: [u32; 9] = [
    generated_blocks::default_state::STONE,
    generated_blocks::default_state::COBBLESTONE,
    generated_blocks::default_state::OAK_PLANKS,
    generated_blocks::default_state::OAK_LOG,
    generated_blocks::default_state::DIRT,
    generated_blocks::default_state::GRASS_BLOCK,
    generated_blocks::default_state::SAND,
    generated_blocks::default_state::GLASS,
    generated_blocks::default_state::GLOWSTONE,
];

/// Rich item payload synced from `client-app` to `client-render` (damage, enchantments, potion contents, glint, custom name).
#[derive(Debug, Clone, Default)]
pub struct SceneItemStack {
    pub item_id: u32,
    pub count: u8,
    pub damage: u16,
    pub potion_id: Option<u8>,
    pub trim: Option<(u8, u8)>,
    pub enchantments: Vec<(u8, u8)>,
    pub glint: bool,
    pub custom_name: Option<String>,
}

/// Non-blocking updates pushed from the background network & `rayon` worker to the render thread.
#[derive(Debug)]
pub enum RenderSceneUpdate {
    ResetWorld {
        world_changed: bool,
        survival_physics: bool,
        in_nether: bool,
        in_end: bool,
    },
    PortalIntensity(f32),
    ReplaceSections {
        sections: Vec<WorldSectionMesh>,
        chunk_count: usize,
    },
    Entities(Vec<RemoteEntityVisual>),
    TeleportCamera {
        position: Vec3,
        yaw_rad: f32,
        pitch_rad: f32,
    },
    Vitals {
        health: f32,
        food: i32,
    },
    DayTime(i64),
    InventorySlot {
        slot: usize,
        item: SceneItemStack,
    },
    OpenScreen {
        container_id: i32,
        menu_type: i32,
        title: String,
    },
    OpenMountScreen {
        container_id: i32,
        columns: i32,
        entity_id: i32,
    },
    MountHud {
        jump_charge: Option<f32>,
        hint: Option<String>,
    },
    ContainerContent {
        container_id: i32,
        state_id: i32,
        items: Vec<SceneItemStack>,
        carried: SceneItemStack,
    },
    ContainerSlot {
        container_id: i32,
        state_id: i32,
        slot: i16,
        item: SceneItemStack,
    },
    ContainerData {
        container_id: i32,
        id: i16,
        value: i16,
    },
    ContainerClosed(i32),
    BossEvent {
        uuid: Uuid,
        op: solara_protocol::packets::BossEventOp,
    },
    BeaconBeams(Vec<([i32; 3], u8)>),
    RecipeBookSettings {
        crafting_open: bool,
        crafting_filtering: bool,
        furnace_open: bool,
        furnace_filtering: bool,
    },
    RecipeBookAdd {
        entries: Vec<SceneRecipeBookEntry>,
        replace: bool,
    },
    RecipeBookRemove(Vec<u32>),
    PlaceGhostRecipe {
        container_id: i32,
        ghost_slots: Vec<(usize, u32)>,
    },
    ChatLine(String),
    TabHint(String),
    TargetBlock(Option<[i32; 3]>),
    LocalCrackOverlay(Option<([i32; 3], u8)>),
    RemoteCrackOverlay {
        breaker_id: i32,
        crack: Option<([i32; 3], u8)>,
    },
    SneakState(bool),
    BlockBreakParticles {
        pos: [i32; 3],
        state_id: u32,
    },
    LoveHeartParticles(Vec3),
    BoneMealParticles([i32; 3]),
    PotionSplashParticles {
        pos: Vec3,
        rgba: [u8; 4],
    },
    WeatherRain(bool),
    Experience {
        progress: f32,
        level: i32,
        total_xp: i32,
    },
    MobEffectUpdate {
        effect_id: u32,
        amplifier: u8,
        duration_ticks: i32,
    },
    MerchantOffers {
        offers: Vec<client_ui::MerchantOfferUi>,
        villager_level: u8,
        villager_xp: i32,
    },
    MobEffectRemove(u32),
    FluidEnv {
        head_in_water: bool,
        head_in_lava: bool,
    },
    LocalFluidVitals {
        on_fire: bool,
        air_supply: i32,
    },
    PlayerSkin {
        entity_id: i32,
        model: SkinModel,
        skin_rgba: Vec<u8>,
        cape_rgba: Option<Vec<u8>>,
    },
    MenuServerPing {
        index: usize,
        ping: ServerPingState,
    },
    MenuWorldsUpdated(Vec<SingleplayerWorldEntry>),
    MenuConnectionStatus(String),
    MenuConnectionError(String),
    EnterWorld(Box<EnterWorldPayload>),
    DisconnectedToMenu(String),
    F3WorldInfo {
        sky_light: u8,
        block_light: u8,
        biome_name: String,
        targeted_block: Option<[i32; 3]>,
        targeted_block_name: String,
        targeted_block_props: Vec<String>,
    },
}

/// Complete initial world state pushed into `VoxelApp` when joining from Title/Singleplayer/Multiplayer.
#[derive(Debug)]
pub struct EnterWorldPayload {
    pub camera: VoxelCamera,
    pub sections: Vec<WorldSectionMesh>,
    pub entities: Vec<RemoteEntityVisual>,
    pub initial_health: (f32, i32),
    pub initial_day_time: i64,
    pub initial_inventory: [(u32, u8); 40],
    pub initial_inventory_damage: [u16; 40],
    pub initial_xp: (f32, i32, i32),
    pub initial_survival: bool,
    pub initial_chunks: usize,
    pub server_label: String,
}

#[derive(Debug, Clone)]
pub struct SceneRecipeBookEntry {
    pub id: u32,
    pub category_id: u32,
    pub result_item_id: u32,
    pub ingredients: Vec<Vec<u32>>,
    pub is_furnace: bool,
    pub width: u8,
    pub height: u8,
}

/// Non-blocking gameplay actions pushed from the `winit` window thread to the network worker.
#[derive(Debug, Clone)]
pub enum ClientWindowAction {
    TickCamera {
        eye_pos: [f64; 3],
        look_dir: [f64; 3],
        wish_xz: [f64; 2],
        jump: bool,
        sneak: bool,
        input_flags: u8,
        holding_attack: bool,
        selected_slot: usize,
        survival_physics: bool,
        yaw_deg: f32,
        pitch_deg: f32,
        dt: f64,
    },
    SelectHotbarSlot(u16),
    PrimaryAttackOrBreak {
        eye_pos: [f64; 3],
        look_dir: [f64; 3],
    },
    PlaceLook {
        eye_pos: [f64; 3],
        look_dir: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
    },
    SendChatOrCommand(String),
    RequestTabComplete(String),
    ContainerClick {
        container_id: i32,
        state_id: i32,
        slot_num: i16,
        button_num: i8,
        mode: i32,
        carried: (u32, u8),
    },
    ContainerButtonClick {
        container_id: i32,
        button_id: i32,
    },
    RenameItem {
        name: String,
    },
    SetBeacon {
        primary: Option<u32>,
        secondary: Option<u32>,
    },
    SelectTrade {
        slot_index: i32,
    },
    ContainerClose(i32),
    SwapOffhand,
    PlaceRecipe {
        container_id: i32,
        recipe_id: u32,
        use_max: bool,
    },
    RecipeBookChangeSettings {
        book_type: u8,
        is_open: bool,
        is_filtering: bool,
    },
    OpenMountInventory,
    Respawn,
    SaveOptions(Box<ClientOptions>),
    SaveServerList(Vec<ServerListEntry>),
    PingServerList(Vec<(usize, String)>),
    ConnectMultiplayer {
        address: String,
    },
    LaunchSingleplayer {
        world: SingleplayerWorldEntry,
    },
    CreateAndLaunchWorld {
        name: String,
        seed: String,
        gamemode: String,
        difficulty: String,
    },
    DeleteSingleplayerWorld {
        folder_name: String,
    },
    DisconnectToMenu,
}

/// Live multiplayer channels wired into `run_voxel_window`.
pub struct LiveRenderBridge {
    pub scene_rx: Receiver<RenderSceneUpdate>,
    pub action_tx: Sender<ClientWindowAction>,
}

/// Returns the `wgpu` vertex buffer layout matching `PackedVoxelVertex` (16 bytes/vertex).
pub const fn packed_voxel_vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Uint32x4];
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<PackedVoxelVertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRS,
    }
}

/// Exact 20-byte GPU `VkDrawIndexedIndirectCommand` / WebGPU `DrawIndexedIndirectArgs` struct.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Pod, Zeroable)]
pub struct DrawIndexedIndirectCmd {
    pub index_count: u32,
    pub instance_count: u32,
    pub first_index: u32,
    pub base_vertex: i32,
    pub first_instance: u32,
}

const _: () = assert!(std::mem::size_of::<DrawIndexedIndirectCmd>() == 20);

#[derive(Debug, Clone, Copy)]
pub struct MegaSectionSlot {
    pub origin: Vec3,
    pub solid_y_range: Option<(u8, u8)>,
    pub cmd: DrawIndexedIndirectCmd,
}

#[derive(Debug, Default)]
pub struct PackedMegaMesh {
    pub vertices: Vec<PackedVoxelVertex>,
    pub indices: Vec<u32>,
    pub origins: Vec<[f32; 4]>,
    pub slots: Vec<MegaSectionSlot>,
}

fn pack_mega_mesh_stream(world_sections: &[WorldSectionMesh], translucent: bool) -> PackedMegaMesh {
    let mut total_verts = 0usize;
    let mut total_indices = 0usize;
    let mut non_empty = 0usize;
    for s in world_sections {
        let (v_len, i_len) = if translucent {
            (
                s.mesh.translucent_vertices.len(),
                s.mesh.translucent_indices.len(),
            )
        } else {
            (s.mesh.vertices.len(), s.mesh.indices.len())
        };
        if i_len > 0 {
            total_verts += v_len;
            total_indices += i_len;
            non_empty += 1;
        }
    }

    let mut vertices = Vec::with_capacity(total_verts);
    let mut indices = Vec::with_capacity(total_indices);
    let mut origins = Vec::with_capacity(non_empty.max(1));
    let mut slots = Vec::with_capacity(non_empty);

    for ws in world_sections {
        let (verts_src, indices_src) = if translucent {
            (&ws.mesh.translucent_vertices, &ws.mesh.translucent_indices)
        } else {
            (&ws.mesh.vertices, &ws.mesh.indices)
        };
        if indices_src.is_empty() {
            continue;
        }
        let slot_idx = origins.len() as u32;
        let base_vertex = vertices.len() as i32;
        let first_index = indices.len() as u32;
        let index_count = indices_src.len() as u32;

        vertices.extend_from_slice(verts_src);
        indices.extend_from_slice(indices_src);
        origins.push([ws.origin.x, ws.origin.y, ws.origin.z, 0.0]);
        slots.push(MegaSectionSlot {
            origin: ws.origin,
            solid_y_range: if translucent {
                None
            } else {
                ws.mesh.solid_y_range
            },
            cmd: DrawIndexedIndirectCmd {
                index_count,
                instance_count: 1,
                first_index,
                base_vertex,
                first_instance: slot_idx,
            },
        });
    }

    if origins.is_empty() {
        origins.push([0.0, 0.0, 0.0, 0.0]);
    }

    PackedMegaMesh {
        vertices,
        indices,
        origins,
        slots,
    }
}

pub fn pack_mega_mesh_batch(world_sections: &[WorldSectionMesh]) -> PackedMegaMesh {
    pack_mega_mesh_stream(world_sections, false)
}

pub fn pack_translucent_mega_mesh_batch(world_sections: &[WorldSectionMesh]) -> PackedMegaMesh {
    pack_mega_mesh_stream(world_sections, true)
}

pub fn build_frustum_culled_indirect_cmds(
    slots: &[MegaSectionSlot],
    frustum: &Frustum,
    out_cmds: &mut Vec<DrawIndexedIndirectCmd>,
) {
    out_cmds.clear();
    for s in slots {
        if frustum.intersects_aabb(s.origin, s.origin + Vec3::splat(16.0)) {
            out_cmds.push(s.cmd);
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct EntityVertex {
    pub pos: [f32; 3],
    pub color: [u8; 4],
}

const fn entity_vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<EntityVertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRS,
    }
}

const fn ui_vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4];
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<UiVertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRS,
    }
}

/// Snapshot of a visible remote player, Overworld mob (with baby/sheared state), XP orb,
/// thrown potion, tipped arrow, or lingering `AreaEffectCloud` rendered in 3D.
#[derive(Debug, Clone, Copy, Default)]
pub struct RemoteEntityVisual {
    pub entity_id: i32,
    pub entity_type: u32,
    pub feet_pos: Vec3,
    pub yaw_deg: f32,
    pub sneaking: bool,
    pub is_baby: bool,
    pub sheared: bool,
    pub xp_value: i32,
    pub cloud_radius: f32,
    pub effect_color: Option<[u8; 4]>,
    pub invisible: bool,
    pub glowing: bool,
    pub paddle_left: bool,
    pub paddle_right: bool,
    pub fishing_biting: bool,
    pub horse_tamed: bool,
    pub horse_variant: i32,
    pub has_saddle: bool,
    pub horse_armor_item: u32,
    pub has_chest: bool,
    pub rope_target: Option<Vec3>,
    pub dragon_wing_phase: f32,
    pub dragon_death_progress: f32,
    pub shulker_peek: f32,
    pub wearing_elytra: bool,
    pub is_gliding: bool,
}

pub type RemotePlayerVisual = RemoteEntityVisual;

/// Active `0..=9` block-mining crack stage rendered across all 6 faces of `pos`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockCrackVisual {
    pub pos: [i32; 3],
    pub stage: u8,
}

fn push_oriented_box(
    verts: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
    origin: Vec3,
    yaw_rad: f32,
    local_min: Vec3,
    local_max: Vec3,
    base_rgba: [u8; 4],
) {
    let (sy, cy) = yaw_rad.sin_cos();
    let rot = |p: Vec3| -> [f32; 3] {
        let rx = p.x * cy - p.z * sy;
        let rz = p.x * sy + p.z * cy;
        [origin.x + rx, origin.y + p.y, origin.z + rz]
    };

    let (x0, y0, z0) = (local_min.x, local_min.y, local_min.z);
    let (x1, y1, z1) = (local_max.x, local_max.y, local_max.z);

    let faces: [([Vec3; 4], f32); 6] = [
        (
            [
                Vec3::new(x0, y1, z0),
                Vec3::new(x0, y1, z1),
                Vec3::new(x1, y1, z1),
                Vec3::new(x1, y1, z0),
            ],
            1.0,
        ),
        (
            [
                Vec3::new(x0, y0, z1),
                Vec3::new(x0, y0, z0),
                Vec3::new(x1, y0, z0),
                Vec3::new(x1, y0, z1),
            ],
            0.55,
        ),
        (
            [
                Vec3::new(x0, y0, z1),
                Vec3::new(x1, y0, z1),
                Vec3::new(x1, y1, z1),
                Vec3::new(x0, y1, z1),
            ],
            0.86,
        ),
        (
            [
                Vec3::new(x1, y0, z0),
                Vec3::new(x0, y0, z0),
                Vec3::new(x0, y1, z0),
                Vec3::new(x1, y1, z0),
            ],
            0.72,
        ),
        (
            [
                Vec3::new(x1, y0, z1),
                Vec3::new(x1, y0, z0),
                Vec3::new(x1, y1, z0),
                Vec3::new(x1, y1, z1),
            ],
            0.78,
        ),
        (
            [
                Vec3::new(x0, y0, z0),
                Vec3::new(x0, y0, z1),
                Vec3::new(x0, y1, z1),
                Vec3::new(x0, y1, z0),
            ],
            0.78,
        ),
    ];

    for (quad, shade) in faces {
        let color = [
            ((f32::from(base_rgba[0]) * shade) as u8),
            ((f32::from(base_rgba[1]) * shade) as u8),
            ((f32::from(base_rgba[2]) * shade) as u8),
            base_rgba[3],
        ];
        let base = verts.len() as u32;
        for corner in quad {
            verts.push(EntityVertex {
                pos: rot(corner),
                color,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Emits clean-room progressive `0..=9` fracture bars across all 6 faces of `pos`.
fn push_block_crack_overlay(
    verts: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
    pos: [i32; 3],
    stage: u8,
) {
    let clamped = stage.min(9);
    let span = 0.16 + (f32::from(clamped) * 0.088); // 0.16 at stage 0 -> 0.952 at stage 9
    let half = span * 0.5;
    let bar = 0.032 + (f32::from(clamped) * 0.004);
    let eps = 0.003f32;
    let crack_rgba = [18, 20, 26, 205 + clamped * 4];
    let origin = Vec3::new(pos[0] as f32, pos[1] as f32, pos[2] as f32);

    // Primary cross + progressive stage ribs on all 6 cube faces
    let offsets: &[f32] = match clamped {
        0..=2 => &[0.0],
        3..=5 => &[-0.18, 0.18],
        6..=7 => &[-0.26, 0.0, 0.26],
        _ => &[-0.32, -0.11, 0.11, 0.32],
    };

    for &off in offsets {
        let u0 = (0.5 - half).clamp(0.03, 0.97);
        let u1 = (0.5 + half).clamp(0.03, 0.97);
        let v0 = (0.5 + off - bar * 0.5).clamp(0.03, 0.97);
        let v1 = (0.5 + off + bar * 0.5).clamp(0.03, 0.97);

        // Top (+Y) & Bottom (-Y)
        push_oriented_box(
            verts,
            indices,
            origin,
            0.0,
            Vec3::new(u0, 1.0, v0),
            Vec3::new(u1, 1.0 + eps, v1),
            crack_rgba,
        );
        push_oriented_box(
            verts,
            indices,
            origin,
            0.0,
            Vec3::new(v0, 1.0, u0),
            Vec3::new(v1, 1.0 + eps, u1),
            crack_rgba,
        );
        push_oriented_box(
            verts,
            indices,
            origin,
            0.0,
            Vec3::new(u0, -eps, v0),
            Vec3::new(u1, 0.0, v1),
            crack_rgba,
        );
        // South (+Z) & North (-Z)
        push_oriented_box(
            verts,
            indices,
            origin,
            0.0,
            Vec3::new(u0, v0, 1.0),
            Vec3::new(u1, v1, 1.0 + eps),
            crack_rgba,
        );
        push_oriented_box(
            verts,
            indices,
            origin,
            0.0,
            Vec3::new(v0, u0, 1.0),
            Vec3::new(v1, u1, 1.0 + eps),
            crack_rgba,
        );
        push_oriented_box(
            verts,
            indices,
            origin,
            0.0,
            Vec3::new(u0, v0, -eps),
            Vec3::new(u1, v1, 0.0),
            crack_rgba,
        );
        // East (+X) & West (-X)
        push_oriented_box(
            verts,
            indices,
            origin,
            0.0,
            Vec3::new(1.0, v0, u0),
            Vec3::new(1.0 + eps, v1, u1),
            crack_rgba,
        );
        push_oriented_box(
            verts,
            indices,
            origin,
            0.0,
            Vec3::new(-eps, v0, u0),
            Vec3::new(0.0, v1, u1),
            crack_rgba,
        );
    }
}

/// Builds a batched 3D mesh for all visible remote players, optional `F5` local player,
/// 8 Overworld mob species, 3D particles & rain streaks, target-block wireframe, and `0..=9` crack overlays!
pub fn build_scene_entities_particles_and_outline_mesh_with_cracks(
    entities: &[RemoteEntityVisual],
    local_player: Option<RemoteEntityVisual>,
    particles: &[Particle],
    target_block: Option<[i32; 3]>,
    cracks: &[BlockCrackVisual],
) -> (Vec<EntityVertex>, Vec<u32>) {
    let mut verts =
        Vec::with_capacity(entities.len() * 144 + particles.len() * 24 + cracks.len() * 192 + 432);
    let mut indices =
        Vec::with_capacity(entities.len() * 216 + particles.len() * 36 + cracks.len() * 288 + 648);

    for e in entities.iter().chain(local_player.as_ref()) {
        if e.invisible && !e.glowing {
            continue;
        }
        let yaw_rad = e.yaw_deg.to_radians();
        match e.entity_type {
            generated_entities::id::FISHING_BOBBER => {
                let dip = if e.fishing_biting { -0.09 } else { 0.0 };
                let p = e.feet_pos + Vec3::new(0.0, dip, 0.0);
                // White lower float + Crimson red upper cork
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    p,
                    0.0,
                    Vec3::new(-0.08, 0.0, -0.08),
                    Vec3::new(0.08, 0.09, 0.08),
                    [242, 244, 248, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    p,
                    0.0,
                    Vec3::new(-0.085, 0.09, -0.085),
                    Vec3::new(0.085, 0.18, 0.085),
                    if e.fishing_biting {
                        [255, 76, 68, 255]
                    } else {
                        [212, 42, 38, 255]
                    },
                );
            }
            generated_entities::id::LEASH_KNOT => {
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    0.0,
                    Vec3::new(-0.12, 0.0, -0.12),
                    Vec3::new(0.12, 0.34, 0.12),
                    [188, 146, 86, 255],
                );
            }
            t if solara_data::is_boat_entity_type(t) => {
                let hull_color: [u8; 4] = match t {
                    generated_entities::id::SPRUCE_BOAT
                    | generated_entities::id::SPRUCE_CHEST_BOAT => [116, 86, 48, 255],
                    generated_entities::id::BIRCH_BOAT
                    | generated_entities::id::BIRCH_CHEST_BOAT => [206, 192, 132, 255],
                    generated_entities::id::JUNGLE_BOAT
                    | generated_entities::id::JUNGLE_CHEST_BOAT => [168, 122, 86, 255],
                    generated_entities::id::ACACIA_BOAT
                    | generated_entities::id::ACACIA_CHEST_BOAT => [174, 96, 54, 255],
                    generated_entities::id::CHERRY_BOAT
                    | generated_entities::id::CHERRY_CHEST_BOAT => [226, 174, 178, 255],
                    generated_entities::id::DARK_OAK_BOAT
                    | generated_entities::id::DARK_OAK_CHEST_BOAT => [74, 48, 26, 255],
                    generated_entities::id::MANGROVE_BOAT
                    | generated_entities::id::MANGROVE_CHEST_BOAT => [124, 58, 52, 255],
                    generated_entities::id::PALE_OAK_BOAT
                    | generated_entities::id::PALE_OAK_CHEST_BOAT => [224, 218, 214, 255],
                    _ => [162, 130, 78, 255],
                };
                let trim_color = [
                    hull_color[0].saturating_sub(26),
                    hull_color[1].saturating_sub(24),
                    hull_color[2].saturating_sub(20),
                    255,
                ];
                // Boat bottom + port/starboard/bow/stern walls
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.62, 0.0, -0.82),
                    Vec3::new(0.62, 0.14, 0.82),
                    trim_color,
                );
                for &(mx0, mx1, mz0, mz1) in &[
                    (-0.66, -0.52, -0.82, 0.82),
                    (0.52, 0.66, -0.82, 0.82),
                    (-0.52, 0.52, -0.86, -0.70),
                    (-0.52, 0.52, 0.70, 0.86),
                ] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(mx0, 0.14, mz0),
                        Vec3::new(mx1, 0.52, mz1),
                        hull_color,
                    );
                }
                // Left & Right Paddles (`DATA_ID_PADDLE_LEFT / RIGHT`)
                let l_off = if e.paddle_left { 0.24 } else { 0.0 };
                let r_off = if e.paddle_right { 0.24 } else { 0.0 };
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.98, 0.26, -0.10 + l_off),
                    Vec3::new(-0.56, 0.36, 0.48 + l_off),
                    trim_color,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.56, 0.26, -0.10 + r_off),
                    Vec3::new(0.98, 0.36, 0.48 + r_off),
                    trim_color,
                );
                if solara_data::is_chest_boat_entity_type(t) {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.34, 0.16, -0.62),
                        Vec3::new(0.34, 0.76, -0.02),
                        [172, 122, 54, 255],
                    );
                }
            }
            t if solara_data::is_minecart_entity_type(t) => {
                let iron = [92, 98, 108, 255];
                let iron_dark = [58, 62, 70, 255];
                // Bottom floor + 4 iron tub walls + 4 wheels
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.46, 0.08, -0.54),
                    Vec3::new(0.46, 0.20, 0.54),
                    iron_dark,
                );
                for &(mx0, mx1, mz0, mz1) in &[
                    (-0.48, -0.38, -0.54, 0.54),
                    (0.38, 0.48, -0.54, 0.54),
                    (-0.38, 0.38, -0.56, -0.46),
                    (-0.38, 0.38, 0.46, 0.56),
                ] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(mx0, 0.20, mz0),
                        Vec3::new(mx1, 0.68, mz1),
                        iron,
                    );
                }
                for &(wx, wz) in &[(-0.44, -0.36), (0.34, -0.36), (-0.44, 0.24), (0.34, 0.24)] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(wx, 0.0, wz),
                        Vec3::new(wx + 0.10, 0.14, wz + 0.14),
                        [34, 36, 40, 255],
                    );
                }
                match t {
                    generated_entities::id::CHEST_MINECART => {
                        push_oriented_box(
                            &mut verts,
                            &mut indices,
                            e.feet_pos,
                            yaw_rad,
                            Vec3::new(-0.34, 0.22, -0.34),
                            Vec3::new(0.34, 0.86, 0.34),
                            [174, 122, 54, 255],
                        );
                    }
                    generated_entities::id::FURNACE_MINECART => {
                        push_oriented_box(
                            &mut verts,
                            &mut indices,
                            e.feet_pos,
                            yaw_rad,
                            Vec3::new(-0.34, 0.22, -0.34),
                            Vec3::new(0.34, 0.86, 0.34),
                            [116, 118, 124, 255],
                        );
                    }
                    generated_entities::id::TNT_MINECART => {
                        push_oriented_box(
                            &mut verts,
                            &mut indices,
                            e.feet_pos,
                            yaw_rad,
                            Vec3::new(-0.34, 0.22, -0.34),
                            Vec3::new(0.34, 0.86, 0.34),
                            [210, 58, 48, 255],
                        );
                    }
                    generated_entities::id::HOPPER_MINECART => {
                        push_oriented_box(
                            &mut verts,
                            &mut indices,
                            e.feet_pos,
                            yaw_rad,
                            Vec3::new(-0.36, 0.22, -0.36),
                            Vec3::new(0.36, 0.82, 0.36),
                            [66, 68, 76, 255],
                        );
                    }
                    _ => {}
                }
            }
            t if solara_data::is_equine_entity_type(t) => {
                let coat: [u8; 4] = match t {
                    generated_entities::id::DONKEY => [128, 118, 108, 255],
                    generated_entities::id::MULE => [116, 78, 52, 255],
                    generated_entities::id::SKELETON_HORSE => [212, 212, 204, 255],
                    generated_entities::id::ZOMBIE_HORSE => [94, 134, 72, 255],
                    _ => match e.horse_variant & 0xFF {
                        0 => [238, 238, 240, 255],
                        1 => [214, 184, 138, 255],
                        2 => [164, 92, 50, 255],
                        3 => [112, 74, 42, 255],
                        4 => [42, 42, 46, 255],
                        5 => [168, 168, 174, 255],
                        _ => [68, 46, 32, 255],
                    },
                };
                let mane = [
                    coat[0].saturating_sub(36),
                    coat[1].saturating_sub(34),
                    coat[2].saturating_sub(30),
                    255,
                ];
                let bs = if e.is_baby { 0.56f32 } else { 1.0 };
                // 4 tall equine legs
                for &(lx, lz) in &[(-0.24, -0.58), (0.10, -0.58), (-0.24, 0.42), (0.10, 0.42)] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(lx * bs, 0.0, lz * bs),
                        Vec3::new((lx + 0.14) * bs, 0.72 * bs, (lz + 0.14) * bs),
                        mane,
                    );
                }
                // Equine torso
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.30 * bs, 0.70 * bs, -0.66 * bs),
                    Vec3::new(0.30 * bs, 1.32 * bs, 0.64 * bs),
                    coat,
                );
                // Neck + Elongated Head + Ears
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18 * bs, 1.16 * bs, 0.36 * bs),
                    Vec3::new(0.18 * bs, 1.72 * bs, 0.72 * bs),
                    coat,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18 * bs, 1.56 * bs, 0.48 * bs),
                    Vec3::new(0.18 * bs, 1.94 * bs, 1.06 * bs),
                    coat,
                );
                // Ears (longer for Donkey/Mule)
                let ear_h = if matches!(
                    t,
                    generated_entities::id::DONKEY | generated_entities::id::MULE
                ) {
                    2.22
                } else {
                    2.08
                };
                for &ex in &[-0.16f32, 0.06] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(ex * bs, 1.92 * bs, 0.50 * bs),
                        Vec3::new((ex + 0.09) * bs, ear_h * bs, 0.60 * bs),
                        mane,
                    );
                }
                // Mane & Tail
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.07 * bs, 1.24 * bs, 0.28 * bs),
                    Vec3::new(0.07 * bs, 1.96 * bs, 0.44 * bs),
                    mane,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.07 * bs, 0.66 * bs, -0.82 * bs),
                    Vec3::new(0.07 * bs, 1.24 * bs, -0.66 * bs),
                    mane,
                );
                // Leather Saddle
                if e.has_saddle {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.32 * bs, 1.18 * bs, -0.22 * bs),
                        Vec3::new(0.32 * bs, 1.38 * bs, 0.24 * bs),
                        [142, 68, 32, 255],
                    );
                }
                // Horse Armor Barding
                if e.horse_armor_item > 0 {
                    let armor_rgba = match e.horse_armor_item {
                        generated_items::id::COPPER_HORSE_ARMOR => [212, 126, 78, 255],
                        generated_items::id::IRON_HORSE_ARMOR => [210, 216, 224, 255],
                        generated_items::id::GOLDEN_HORSE_ARMOR => [246, 212, 68, 255],
                        generated_items::id::DIAMOND_HORSE_ARMOR => [74, 232, 222, 255],
                        generated_items::id::NETHERITE_HORSE_ARMOR => [66, 58, 66, 255],
                        _ => [146, 94, 52, 255],
                    };
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.33 * bs, 0.84 * bs, -0.64 * bs),
                        Vec3::new(0.33 * bs, 1.34 * bs, 0.66 * bs),
                        armor_rgba,
                    );
                }
                // Donkey / Mule Chest Saddlebags
                if e.has_chest {
                    for &cx in &[-0.44f32, 0.30] {
                        push_oriented_box(
                            &mut verts,
                            &mut indices,
                            e.feet_pos,
                            yaw_rad,
                            Vec3::new(cx * bs, 0.80 * bs, -0.52 * bs),
                            Vec3::new((cx + 0.14) * bs, 1.24 * bs, -0.10 * bs),
                            [168, 120, 58, 255],
                        );
                    }
                }
            }
            generated_entities::id::ARROW => {
                let fletching = e.effect_color.unwrap_or([246, 248, 252, 255]);
                // 3D wooden shaft + steel arrowhead + tinted/white feather fletching!
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.025, -0.025, -0.34),
                    Vec3::new(0.025, 0.025, 0.24),
                    [168, 126, 72, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.045, -0.045, 0.24),
                    Vec3::new(0.045, 0.045, 0.36),
                    [210, 218, 228, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.06, -0.06, -0.40),
                    Vec3::new(0.06, 0.06, -0.30),
                    fletching,
                );
            }
            generated_entities::id::SPLASH_POTION | generated_entities::id::LINGERING_POTION => {
                let c = e.effect_color.unwrap_or([120, 175, 250, 255]);
                let spin = (e.entity_id as f32) * 0.7 + e.yaw_deg.to_radians();
                let pos = e.feet_pos + Vec3::new(0.0, 0.14, 0.0);
                // Glass body filled with colored potion + cork neck
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    pos,
                    spin,
                    Vec3::new(-0.11, -0.11, -0.11),
                    Vec3::new(0.11, 0.10, 0.11),
                    c,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    pos,
                    spin,
                    Vec3::new(-0.05, 0.10, -0.05),
                    Vec3::new(0.05, 0.18, 0.05),
                    [224, 236, 248, 230],
                );
            }
            generated_entities::id::AREA_EFFECT_CLOUD => {
                let c = e.effect_color.unwrap_or([150, 195, 248, 170]);
                let r = e.cloud_radius.clamp(0.25, 6.0);
                // Luminous translucent potion mist disc resting above impact ground
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos + Vec3::new(0.0, 0.04, 0.0),
                    0.0,
                    Vec3::new(-r * 0.72, 0.0, -r * 0.72),
                    Vec3::new(r * 0.72, 0.10, r * 0.72),
                    [c[0], c[1], c[2], 145],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos + Vec3::new(0.0, 0.04, 0.0),
                    std::f32::consts::FRAC_PI_4,
                    Vec3::new(-r * 0.65, 0.02, -r * 0.65),
                    Vec3::new(r * 0.65, 0.12, r * 0.65),
                    [c[0], c[1], c[2], 110],
                );
            }
            generated_entities::id::EXPERIENCE_ORB => {
                // Glowing pulsing lime-yellow 3D Experience Orb scaled by xp_value
                let size_factor = match e.xp_value {
                    ..=2 => 0.11f32,
                    3..=6 => 0.15,
                    7..=16 => 0.19,
                    _ => 0.24,
                };
                let spin = (e.entity_id as f32) * 0.9 + e.yaw_deg.to_radians();
                let orb_pos = e.feet_pos + Vec3::new(0.0, size_factor + 0.10, 0.0);
                // Bright yellow-white core
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    orb_pos,
                    spin,
                    Vec3::splat(-size_factor * 0.62),
                    Vec3::splat(size_factor * 0.62),
                    [236, 255, 118, 255],
                );
                // Luminous green translucent outer aura
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    orb_pos,
                    -spin * 0.6,
                    Vec3::splat(-size_factor),
                    Vec3::splat(size_factor),
                    [112, 248, 86, 175],
                );
            }
            generated_entities::id::ITEM => {
                let spin = (e.entity_id as f32) * 0.75 + e.yaw_deg.to_radians();
                let loot_pos = e.feet_pos + Vec3::new(0.0, 0.16, 0.0);
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    loot_pos,
                    spin,
                    Vec3::new(-0.14, 0.0, -0.14),
                    Vec3::new(0.14, 0.28, 0.14),
                    [246, 214, 92, 255],
                );
            }
            generated_entities::id::CHICKEN => {
                let feathers = [248, 248, 250, 255];
                let beak = [232, 168, 42, 255];
                let wattle = [214, 48, 48, 255];
                let bs = if e.is_baby { 0.50f32 } else { 1.0 };
                let hs = if e.is_baby { 0.78f32 } else { 1.0 };
                for &lx in &[-0.09, 0.05] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(lx * bs, 0.0, -0.04 * bs),
                        Vec3::new((lx + 0.04) * bs, 0.24 * bs, 0.04 * bs),
                        beak,
                    );
                }
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18 * bs, 0.24 * bs, -0.22 * bs),
                    Vec3::new(0.18 * bs, 0.52 * bs, 0.22 * bs),
                    feathers,
                );
                let head_base_y = 0.44 * bs;
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.12 * hs, head_base_y, 0.14 * bs),
                    Vec3::new(0.12 * hs, head_base_y + 0.26 * hs, 0.14 * bs + 0.20 * hs),
                    feathers,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.08 * hs, head_base_y + 0.08 * hs, 0.14 * bs + 0.20 * hs),
                    Vec3::new(0.08 * hs, head_base_y + 0.16 * hs, 0.14 * bs + 0.30 * hs),
                    beak,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.05 * hs, head_base_y, 0.14 * bs + 0.20 * hs),
                    Vec3::new(0.05 * hs, head_base_y + 0.08 * hs, 0.14 * bs + 0.26 * hs),
                    wattle,
                );
            }
            generated_entities::id::PIG
            | generated_entities::id::COW
            | generated_entities::id::SHEEP => {
                let (coat, head_c, leg_h, body_half_w) = match e.entity_type {
                    generated_entities::id::PIG => {
                        ([242, 168, 178, 255], [246, 178, 186, 255], 0.35, 0.32)
                    }
                    generated_entities::id::COW => {
                        ([92, 62, 42, 255], [120, 88, 66, 255], 0.50, 0.32)
                    }
                    _ => {
                        if e.sheared {
                            ([220, 196, 172, 255], [214, 192, 168, 255], 0.45, 0.24)
                        } else {
                            ([242, 242, 246, 255], [214, 192, 168, 255], 0.45, 0.34)
                        }
                    }
                };
                let bs = if e.is_baby { 0.50f32 } else { 1.0 };
                let hs = if e.is_baby { 0.78f32 } else { 1.0 };
                let lh = leg_h * bs;
                // 4 legs
                for &(lx, lz) in &[(-0.22, -0.30), (0.10, -0.30), (-0.22, 0.22), (0.10, 0.22)] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(lx * bs, 0.0, lz * bs),
                        Vec3::new((lx + 0.14) * bs, lh, (lz + 0.14) * bs),
                        head_c,
                    );
                }
                // Body
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-body_half_w * bs, lh, -0.42 * bs),
                    Vec3::new(body_half_w * bs, lh + 0.48 * bs, 0.42 * bs),
                    coat,
                );
                // Head (proportionally larger on babies like Vanilla!)
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.22 * hs, lh + 0.22 * bs, 0.36 * bs),
                    Vec3::new(0.22 * hs, lh + 0.22 * bs + 0.40 * hs, 0.36 * bs + 0.36 * hs),
                    head_c,
                );
            }
            generated_entities::id::CREEPER => {
                let creeper_green = [74, 168, 66, 255];
                let creeper_dark = [52, 128, 46, 255];
                for &(lx, lz) in &[(-0.24, -0.24), (0.04, -0.24), (-0.24, 0.06), (0.04, 0.06)] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(lx, 0.0, lz),
                        Vec3::new(lx + 0.20, 0.38, lz + 0.18),
                        creeper_dark,
                    );
                }
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.22, 0.38, -0.14),
                    Vec3::new(0.22, 1.22, 0.14),
                    creeper_green,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.25, 1.22, -0.25),
                    Vec3::new(0.25, 1.72, 0.25),
                    creeper_green,
                );
            }
            generated_entities::id::SKELETON => {
                let bone = [226, 224, 214, 255];
                let rib = [194, 192, 182, 255];
                for &lx in &[-0.16, 0.06] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(lx, 0.0, -0.06),
                        Vec3::new(lx + 0.10, 0.76, 0.06),
                        bone,
                    );
                }
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.22, 0.76, -0.10),
                    Vec3::new(0.22, 1.48, 0.10),
                    rib,
                );
                for &ax in &[-0.34, 0.22] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(ax, 1.24, 0.0),
                        Vec3::new(ax + 0.12, 1.46, 0.62),
                        bone,
                    );
                }
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.24, 1.48, -0.24),
                    Vec3::new(0.24, 1.96, 0.24),
                    bone,
                );
            }
            generated_entities::id::SPIDER => {
                let chitin = [48, 42, 46, 255];
                let eyes = [224, 36, 36, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.32, 0.22, -0.52),
                    Vec3::new(0.32, 0.66, 0.08),
                    chitin,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.24, 0.24, 0.08),
                    Vec3::new(0.24, 0.62, 0.48),
                    chitin,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 0.40, 0.48),
                    Vec3::new(0.18, 0.52, 0.53),
                    eyes,
                );
                for &lz in &[-0.36, -0.14, 0.08, 0.28] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.68, 0.04, lz),
                        Vec3::new(0.68, 0.16, lz + 0.09),
                        chitin,
                    );
                }
            }
            generated_entities::id::ZOMBIE => {
                let green_skin = [92, 152, 82, 255];
                let shirt = [56, 146, 162, 255];
                let pants = [62, 58, 132, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.25, 0.0, -0.125),
                    Vec3::new(0.25, 0.75, 0.125),
                    pants,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.25, 0.75, -0.125),
                    Vec3::new(0.25, 1.50, 0.125),
                    shirt,
                );
                // Zombie outstretched arms (+Z)
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.50, 1.25, 0.0),
                    Vec3::new(-0.25, 1.50, 0.68),
                    green_skin,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.25, 1.25, 0.0),
                    Vec3::new(0.50, 1.50, 0.68),
                    green_skin,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.25, 1.45, -0.25),
                    Vec3::new(0.25, 1.95, 0.25),
                    green_skin,
                );
            }
            generated_entities::id::BLAZE => {
                // Golden floating head + glowing core + 12 orbiting blaze rods in 3 rings
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.25, 1.32, -0.25),
                    Vec3::new(0.25, 1.82, 0.25),
                    [248, 198, 42, 255],
                );
                for ring in 0..3usize {
                    let y_off = 0.28 + (ring as f32) * 0.34;
                    let radius = 0.48 - (ring as f32) * 0.06;
                    for i in 0..4usize {
                        let ang = (i as f32) * std::f32::consts::FRAC_PI_2 + (ring as f32) * 0.45;
                        let ox = ang.cos() * radius;
                        let oz = ang.sin() * radius;
                        push_oriented_box(
                            &mut verts,
                            &mut indices,
                            e.feet_pos,
                            yaw_rad,
                            Vec3::new(ox - 0.06, y_off, oz - 0.06),
                            Vec3::new(ox + 0.06, y_off + 0.42, oz + 0.06),
                            [255, 224, 92, 255],
                        );
                    }
                }
            }
            generated_entities::id::GHAST => {
                // Large 4x4 floating white cube + sad dark face + 9 dangling tentacles
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-2.0, 1.0, -2.0),
                    Vec3::new(2.0, 5.0, 2.0),
                    [242, 240, 240, 255],
                );
                for ex in [-0.95f32, 0.55] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(ex, 3.1, 1.98),
                        Vec3::new(ex + 0.4, 3.5, 2.06),
                        [52, 52, 58, 255],
                    );
                }
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.55, 2.2, 1.98),
                    Vec3::new(0.55, 2.75, 2.06),
                    [62, 52, 56, 255],
                );
                for tx in [-1.2f32, 0.0, 1.2] {
                    for tz in [-1.2f32, 0.0, 1.2] {
                        let len = 1.0 + (((tx * tz).abs() * 0.6) % 0.8);
                        push_oriented_box(
                            &mut verts,
                            &mut indices,
                            e.feet_pos,
                            yaw_rad,
                            Vec3::new(tx - 0.14, 1.0 - len, tz - 0.14),
                            Vec3::new(tx + 0.14, 1.0, tz + 0.14),
                            [226, 224, 226, 255],
                        );
                    }
                }
            }
            generated_entities::id::PIGLIN
            | generated_entities::id::PIGLIN_BRUTE
            | generated_entities::id::ZOMBIFIED_PIGLIN => {
                let is_brute = e.entity_type == generated_entities::id::PIGLIN_BRUTE;
                let is_zomb = e.entity_type == generated_entities::id::ZOMBIFIED_PIGLIN;
                let skin = if is_zomb {
                    [116, 152, 92, 255]
                } else {
                    [236, 172, 148, 255]
                };
                let tunic = if is_brute {
                    [44, 34, 34, 255]
                } else if is_zomb {
                    [128, 92, 82, 255]
                } else {
                    [104, 62, 46, 255]
                };
                let accent = if is_brute {
                    [238, 198, 52, 255]
                } else {
                    [186, 142, 72, 255]
                };
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.24, 0.0, -0.12),
                    Vec3::new(-0.02, 0.72, 0.12),
                    tunic,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.02, 0.0, -0.12),
                    Vec3::new(0.24, 0.72, 0.12),
                    tunic,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.25, 0.72, -0.14),
                    Vec3::new(0.25, 1.45, 0.14),
                    tunic,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.26, 0.78, -0.15),
                    Vec3::new(0.26, 0.92, 0.15),
                    accent,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.48, 0.76, -0.12),
                    Vec3::new(-0.25, 1.45, 0.12),
                    skin,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.25, 0.76, -0.12),
                    Vec3::new(0.48, 1.45, 0.12),
                    skin,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.28, 1.45, -0.25),
                    Vec3::new(0.28, 1.95, 0.25),
                    skin,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.14, 1.49, 0.25),
                    Vec3::new(0.14, 1.67, 0.34),
                    [242, 198, 182, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.38, 1.56, -0.10),
                    Vec3::new(-0.26, 1.88, 0.14),
                    skin,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.26, 1.56, -0.10),
                    Vec3::new(0.38, 1.88, 0.14),
                    skin,
                );
            }
            generated_entities::id::HOGLIN | generated_entities::id::ZOGLIN => {
                let hide = if e.entity_type == generated_entities::id::ZOGLIN {
                    [124, 96, 98, 255]
                } else {
                    [186, 108, 86, 255]
                };
                for &(lx, lz) in &[
                    (-0.42f32, -0.58f32),
                    (0.14, -0.58),
                    (-0.42, 0.30),
                    (0.14, 0.30),
                ] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(lx, 0.0, lz),
                        Vec3::new(lx + 0.28, 0.62, lz + 0.28),
                        [110, 68, 56, 255],
                    );
                }
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.52, 0.60, -0.78),
                    Vec3::new(0.52, 1.38, 0.72),
                    hide,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.44, 0.68, 0.68),
                    Vec3::new(0.44, 1.28, 1.32),
                    hide,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.52, 0.78, 1.04),
                    Vec3::new(-0.36, 1.36, 1.22),
                    [242, 236, 224, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.36, 0.78, 1.04),
                    Vec3::new(0.52, 1.36, 1.22),
                    [242, 236, 224, 255],
                );
            }
            generated_entities::id::WITHER_SKELETON => {
                let bone = [34, 34, 38, 255];
                let sword = [122, 126, 134, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.20, 0.0, -0.08),
                    Vec3::new(-0.04, 0.90, 0.08),
                    bone,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.04, 0.0, -0.08),
                    Vec3::new(0.20, 0.90, 0.08),
                    bone,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.28, 0.90, -0.14),
                    Vec3::new(0.28, 1.82, 0.14),
                    bone,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.46, 0.96, -0.08),
                    Vec3::new(-0.28, 1.82, 0.08),
                    bone,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.28, 1.22, -0.08),
                    Vec3::new(0.46, 1.82, 0.08),
                    bone,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.32, 1.24, 0.08),
                    Vec3::new(0.42, 1.38, 0.98),
                    sword,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.28, 1.82, -0.28),
                    Vec3::new(0.28, 2.38, 0.28),
                    bone,
                );
            }
            generated_entities::id::WITHER => {
                let dark = [28, 28, 34, 255];
                let glow_eye = [180, 224, 255, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.14, 0.40, -0.14),
                    Vec3::new(0.14, 2.25, 0.14),
                    dark,
                );
                for ry in [1.05f32, 1.45, 1.85] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.62, ry, -0.12),
                        Vec3::new(0.62, ry + 0.18, 0.12),
                        dark,
                    );
                }
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-1.15, 2.20, -0.16),
                    Vec3::new(1.15, 2.52, 0.16),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.34, 2.52, -0.34),
                    Vec3::new(0.34, 3.22, 0.34),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-1.26, 2.52, -0.24),
                    Vec3::new(-0.74, 3.04, 0.24),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.74, 2.52, -0.24),
                    Vec3::new(1.26, 3.04, 0.24),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.22, 2.86, 0.32),
                    Vec3::new(0.22, 2.98, 0.38),
                    glow_eye,
                );
            }
            generated_entities::id::WITHER_SKULL => {
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.20, 0.0, -0.20),
                    Vec3::new(0.20, 0.40, 0.20),
                    [36, 38, 48, 255],
                );
            }
            generated_entities::id::FIREBALL => {
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.36, 0.0, -0.36),
                    Vec3::new(0.36, 0.72, 0.36),
                    [255, 168, 42, 255],
                );
            }
            generated_entities::id::SMALL_FIREBALL => {
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 0.0, -0.18),
                    Vec3::new(0.18, 0.36, 0.18),
                    [255, 118, 24, 255],
                );
            }
            generated_entities::id::DRAGON_FIREBALL => {
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.34, 0.0, -0.34),
                    Vec3::new(0.34, 0.68, 0.34),
                    [196, 48, 232, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.20, 0.14, -0.20),
                    Vec3::new(0.20, 0.54, 0.20),
                    [255, 198, 255, 255],
                );
            }
            generated_entities::id::EYE_OF_ENDER => {
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.16, 0.0, -0.16),
                    Vec3::new(0.16, 0.32, 0.16),
                    [44, 196, 162, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.07, 0.09, -0.18),
                    Vec3::new(0.07, 0.23, 0.18),
                    [14, 34, 36, 255],
                );
            }
            generated_entities::id::ENDER_PEARL => {
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.14, 0.0, -0.14),
                    Vec3::new(0.14, 0.28, 0.14),
                    [18, 92, 88, 255],
                );
            }
            generated_entities::id::FIREWORK_ROCKET => {
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.08, 0.0, -0.08),
                    Vec3::new(0.08, 0.42, 0.08),
                    [236, 64, 52, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.085, 0.16, -0.085),
                    Vec3::new(0.085, 0.26, 0.085),
                    [246, 246, 248, 255],
                );
            }
            generated_entities::id::SHULKER => {
                let shell = [148, 102, 148, 255];
                let head = [242, 224, 198, 255];
                let eye = [20, 20, 24, 255];
                let peek = e.shulker_peek.clamp(0.0, 1.0) * 0.42;
                // Bottom shell half
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.5, 0.0, -0.5),
                    Vec3::new(0.5, 0.5, 0.5),
                    shell,
                );
                // Inner peeking cream head + dark eyes
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.28, 0.28 + peek * 0.35, -0.28),
                    Vec3::new(0.28, 0.72 + peek * 0.35, 0.28),
                    head,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 0.48 + peek * 0.35, 0.26),
                    Vec3::new(-0.06, 0.58 + peek * 0.35, 0.30),
                    eye,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.06, 0.48 + peek * 0.35, 0.26),
                    Vec3::new(0.18, 0.58 + peek * 0.35, 0.30),
                    eye,
                );
                // Lifting top shell half
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad + peek * 0.6,
                    Vec3::new(-0.5, 0.5 + peek, -0.5),
                    Vec3::new(0.5, 1.0 + peek, 0.5),
                    shell,
                );
            }
            generated_entities::id::TNT => {
                // Red/white banded primed TNT block
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.49, 0.0, -0.49),
                    Vec3::new(0.49, 0.34, 0.49),
                    [204, 48, 38, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.49, 0.34, -0.49),
                    Vec3::new(0.49, 0.64, 0.49),
                    [236, 232, 224, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.49, 0.64, -0.49),
                    Vec3::new(0.49, 0.98, 0.49),
                    [204, 48, 38, 255],
                );
            }
            generated_entities::id::FALLING_BLOCK => {
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.49, 0.0, -0.49),
                    Vec3::new(0.49, 0.98, 0.49),
                    [214, 198, 146, 255],
                );
            }
            generated_entities::id::VILLAGER | generated_entities::id::WANDERING_TRADER => {
                let is_wandering = e.entity_type == generated_entities::id::WANDERING_TRADER;
                let robe = if is_wandering {
                    [44, 78, 138, 255]
                } else {
                    [138, 98, 66, 255]
                };
                let trim = if is_wandering {
                    [224, 192, 68, 255]
                } else {
                    [92, 66, 44, 255]
                };
                let skin = [194, 146, 114, 255];
                // Robe legs + torso
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.26, 0.0, -0.18),
                    Vec3::new(0.26, 1.28, 0.18),
                    robe,
                );
                // Folded arms across chest
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.34, 0.78, 0.04),
                    Vec3::new(0.34, 1.04, 0.28),
                    trim,
                );
                // Head + iconic big nose
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.25, 1.28, -0.25),
                    Vec3::new(0.25, 1.88, 0.25),
                    skin,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.07, 1.24, 0.24),
                    Vec3::new(0.07, 1.50, 0.36),
                    [168, 118, 90, 255],
                );
                if is_wandering {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.28, 1.62, -0.28),
                        Vec3::new(0.28, 1.94, 0.28),
                        robe,
                    );
                }
            }
            generated_entities::id::IRON_GOLEM => {
                let iron = [212, 210, 204, 255];
                let dark = [154, 150, 144, 255];
                let vine = [78, 128, 62, 255];
                let swing = (e.entity_id as f32 * 0.7).sin() * 0.05;
                // Wide heavy legs
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.42, 0.0, -0.18),
                    Vec3::new(-0.08, 1.0, 0.18),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.08, 0.0, -0.18),
                    Vec3::new(0.42, 1.0, 0.18),
                    dark,
                );
                // Massive broad torso with vine accent
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.56, 1.0, -0.34),
                    Vec3::new(0.56, 2.08, 0.34),
                    iron,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.58, 1.55, 0.31),
                    Vec3::new(-0.18, 1.95, 0.37),
                    vine,
                );
                // Long swinging arms
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.84, 0.36 + swing, -0.16),
                    Vec3::new(-0.56, 2.08, 0.18),
                    iron,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.56, 0.36 - swing, -0.16),
                    Vec3::new(0.84, 2.08, 0.18),
                    iron,
                );
                // Head + long iron nose + red glowing eyes
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.26, 2.08, -0.24),
                    Vec3::new(0.26, 2.70, 0.28),
                    iron,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.07, 1.98, 0.27),
                    Vec3::new(0.07, 2.34, 0.40),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 2.36, 0.27),
                    Vec3::new(-0.08, 2.46, 0.31),
                    [196, 44, 44, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.08, 2.36, 0.27),
                    Vec3::new(0.18, 2.46, 0.31),
                    [196, 44, 44, 255],
                );
            }
            generated_entities::id::PILLAGER
            | generated_entities::id::VINDICATOR
            | generated_entities::id::EVOKER
            | generated_entities::id::WITCH => {
                let is_witch = e.entity_type == generated_entities::id::WITCH;
                let coat = match e.entity_type {
                    generated_entities::id::PILLAGER => [92, 62, 54, 255],
                    generated_entities::id::VINDICATOR => [72, 92, 108, 255],
                    generated_entities::id::EVOKER => [58, 56, 62, 255],
                    _ => [78, 54, 98, 255],
                };
                let skin = [148, 154, 154, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.26, 0.0, -0.18),
                    Vec3::new(0.26, 1.28, 0.18),
                    coat,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.25, 1.28, -0.25),
                    Vec3::new(0.25, 1.88, 0.25),
                    skin,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.07, 1.24, 0.24),
                    Vec3::new(0.07, 1.50, 0.36),
                    [128, 134, 134, 255],
                );
                if is_witch {
                    // Pointed witch hat brim + cone
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.34, 1.86, -0.34),
                        Vec3::new(0.34, 1.94, 0.34),
                        [44, 34, 52, 255],
                    );
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.18, 1.94, -0.18),
                        Vec3::new(0.18, 2.28, 0.18),
                        [44, 34, 52, 255],
                    );
                } else if e.entity_type == generated_entities::id::EVOKER {
                    // Gold trim sash
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.27, 0.90, 0.16),
                        Vec3::new(0.27, 1.18, 0.21),
                        [214, 182, 56, 255],
                    );
                }
            }
            generated_entities::id::RAVAGER => {
                let hide = [102, 102, 106, 255];
                let dark = [64, 62, 68, 255];
                let horn = [194, 186, 166, 255];
                // 4 sturdy pillar legs
                for &(lx, lz) in &[(-0.58, -0.58), (0.30, -0.58), (-0.58, 0.36), (0.30, 0.36)] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(lx, 0.0, lz),
                        Vec3::new(lx + 0.28, 0.92, lz + 0.28),
                        dark,
                    );
                }
                // Heavy armored body
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.74, 0.88, -0.78),
                    Vec3::new(0.74, 1.96, 0.72),
                    hide,
                );
                // Bull head + sweeping horns
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.52, 0.92, 0.68),
                    Vec3::new(0.52, 1.98, 1.48),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.68, 1.56, 1.06),
                    Vec3::new(-0.48, 1.72, 1.62),
                    horn,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.48, 1.56, 1.06),
                    Vec3::new(0.68, 1.72, 1.62),
                    horn,
                );
            }
            generated_entities::id::GUARDIAN | generated_entities::id::ELDER_GUARDIAN => {
                let elder = e.entity_type == generated_entities::id::ELDER_GUARDIAN;
                let s = if elder { 1.85f32 } else { 1.0 };
                let body = if elder {
                    [172, 168, 152, 255]
                } else {
                    [92, 158, 146, 255]
                };
                let spike = if elder {
                    [102, 118, 134, 255]
                } else {
                    [208, 128, 72, 255]
                };
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.38 * s, 0.08 * s, -0.38 * s),
                    Vec3::new(0.38 * s, 0.84 * s, 0.38 * s),
                    body,
                );
                // Cyclops eye
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.14 * s, 0.34 * s, 0.37 * s),
                    Vec3::new(0.14 * s, 0.58 * s, 0.43 * s),
                    [224, 92, 62, 255],
                );
                // Dorsal & side spikes + tail fin
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.08 * s, 0.84 * s, -0.08 * s),
                    Vec3::new(0.08 * s, 1.12 * s, 0.08 * s),
                    spike,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.10 * s, 0.34 * s, -0.92 * s),
                    Vec3::new(0.10 * s, 0.54 * s, -0.38 * s),
                    body,
                );
            }
            generated_entities::id::DROWNED => {
                let skin = [92, 152, 132, 255];
                let robe = [48, 86, 84, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.24, 0.0, -0.14),
                    Vec3::new(0.24, 1.32, 0.14),
                    robe,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.24, 1.32, -0.24),
                    Vec3::new(0.24, 1.80, 0.24),
                    skin,
                );
            }
            generated_entities::id::DOLPHIN => {
                let hide = [142, 162, 184, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.24, 0.12, -0.58),
                    Vec3::new(0.24, 0.54, 0.52),
                    hide,
                );
                // Dorsal fin + nose
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.06, 0.54, -0.12),
                    Vec3::new(0.06, 0.80, 0.14),
                    [116, 136, 160, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.10, 0.16, 0.52),
                    Vec3::new(0.10, 0.30, 0.82),
                    hide,
                );
            }
            generated_entities::id::TURTLE => {
                let shell = [62, 118, 52, 255];
                let skin = [96, 146, 78, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.48, 0.06, -0.44),
                    Vec3::new(0.48, 0.38, 0.44),
                    shell,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 0.04, 0.44),
                    Vec3::new(0.18, 0.28, 0.72),
                    skin,
                );
            }
            generated_entities::id::SQUID | generated_entities::id::GLOW_SQUID => {
                let glow = e.entity_type == generated_entities::id::GLOW_SQUID;
                let mantle = if glow {
                    [72, 214, 196, 255]
                } else {
                    [42, 62, 92, 255]
                };
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.32, 0.28, -0.32),
                    Vec3::new(0.32, 1.02, 0.32),
                    mantle,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.24, 0.0, -0.24),
                    Vec3::new(0.24, 0.28, 0.24),
                    mantle,
                );
            }
            generated_entities::id::TRIDENT => {
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.04, 0.0, -0.78),
                    Vec3::new(0.04, 0.08, 0.78),
                    [78, 196, 178, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.16, 0.0, 0.62),
                    Vec3::new(0.16, 0.10, 0.88),
                    [198, 224, 224, 255],
                );
            }
            generated_entities::id::WARDEN => {
                let sculk = [22, 62, 74, 255];
                let dark = [14, 34, 42, 255];
                let rib = [166, 224, 232, 255];
                let horn = [78, 178, 194, 255];
                // Wide legs
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.46, 0.0, -0.22),
                    Vec3::new(-0.10, 0.90, 0.22),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.10, 0.0, -0.22),
                    Vec3::new(0.46, 0.90, 0.22),
                    dark,
                );
                // Massive torso with glowing soul ribcage core
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.56, 0.90, -0.36),
                    Vec3::new(0.56, 2.24, 0.36),
                    sculk,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.32, 1.18, 0.35),
                    Vec3::new(0.32, 1.88, 0.41),
                    rib,
                );
                // Long heavy arms
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.84, 0.38, -0.20),
                    Vec3::new(-0.56, 2.20, 0.20),
                    sculk,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.56, 0.38, -0.20),
                    Vec3::new(0.84, 2.20, 0.20),
                    sculk,
                );
                // Head + iconic acoustic sensor antler horns
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.42, 2.24, -0.28),
                    Vec3::new(0.42, 2.86, 0.28),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.74, 2.54, -0.10),
                    Vec3::new(-0.42, 3.06, 0.10),
                    horn,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.42, 2.54, -0.10),
                    Vec3::new(0.74, 3.06, 0.10),
                    horn,
                );
            }
            generated_entities::id::ALLAY => {
                let body = [96, 224, 255, 255];
                let wing = [166, 242, 255, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.14, 0.10, -0.10),
                    Vec3::new(0.14, 0.42, 0.10),
                    body,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 0.42, -0.18),
                    Vec3::new(0.18, 0.72, 0.18),
                    body,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.46, 0.28, -0.06),
                    Vec3::new(-0.14, 0.48, 0.04),
                    wing,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.14, 0.28, -0.06),
                    Vec3::new(0.46, 0.48, 0.04),
                    wing,
                );
            }
            generated_entities::id::VEX => {
                let pale = [142, 162, 178, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.14, 0.08, -0.10),
                    Vec3::new(0.14, 0.46, 0.10),
                    pale,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 0.46, -0.18),
                    Vec3::new(0.18, 0.78, 0.18),
                    [172, 188, 202, 255],
                );
                // Sword glint
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.18, 0.16, 0.0),
                    Vec3::new(0.24, 0.62, 0.08),
                    [224, 224, 232, 255],
                );
            }
            generated_entities::id::BREEZE => {
                let rod = [176, 168, 224, 255];
                let wind = [204, 232, 252, 255];
                let swirl = [148, 198, 238, 255];
                let eye = [255, 246, 180, 255];
                // Swirling lower wind vortex rings
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.34, 0.12, -0.34),
                    Vec3::new(0.34, 0.36, 0.34),
                    swirl,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.46, 0.56, -0.46),
                    Vec3::new(0.46, 0.88, 0.46),
                    wind,
                );
                // Inner floating wind rod core
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.10, 0.18, -0.10),
                    Vec3::new(0.10, 1.24, 0.10),
                    rod,
                );
                // Floating Breeze head + glowing brow band
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.26, 1.24, -0.26),
                    Vec3::new(0.26, 1.76, 0.26),
                    [168, 184, 228, 255],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.22, 1.44, 0.24),
                    Vec3::new(0.22, 1.56, 0.29),
                    eye,
                );
            }
            generated_entities::id::BOGGED => {
                let bone = [184, 194, 166, 255];
                let moss = [92, 126, 68, 255];
                let mushroom = [148, 96, 62, 255];
                // Legs
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 0.0, -0.07),
                    Vec3::new(-0.04, 0.72, 0.07),
                    bone,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.04, 0.0, -0.07),
                    Vec3::new(0.18, 0.72, 0.07),
                    bone,
                );
                // Mossy ribcage torso
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.24, 0.72, -0.14),
                    Vec3::new(0.24, 1.46, 0.14),
                    moss,
                );
                // Arms
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.36, 0.78, -0.06),
                    Vec3::new(-0.24, 1.44, 0.06),
                    bone,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.24, 0.78, -0.06),
                    Vec3::new(0.36, 1.44, 0.06),
                    bone,
                );
                // Skull + swamp mushroom crown
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.24, 1.46, -0.24),
                    Vec3::new(0.24, 1.94, 0.24),
                    bone,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 1.94, -0.14),
                    Vec3::new(0.04, 2.08, 0.06),
                    mushroom,
                );
            }
            generated_entities::id::WIND_CHARGE | generated_entities::id::BREEZE_WIND_CHARGE => {
                let outer = if e.entity_type == generated_entities::id::BREEZE_WIND_CHARGE {
                    [156, 214, 255, 255]
                } else {
                    [216, 238, 255, 255]
                };
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 0.0, -0.18),
                    Vec3::new(0.18, 0.36, 0.18),
                    outer,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.10, 0.08, -0.10),
                    Vec3::new(0.10, 0.28, 0.10),
                    [255, 255, 255, 255],
                );
            }
            generated_entities::id::OMINOUS_ITEM_SPAWNER => {
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.14, 0.02, -0.14),
                    Vec3::new(0.14, 0.30, 0.14),
                    [42, 186, 198, 255],
                );
            }
            generated_entities::id::ARMOR_STAND => {
                let wood = [166, 134, 86, 255];
                let base = [128, 128, 134, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.38, 0.0, -0.38),
                    Vec3::new(0.38, 0.08, 0.38),
                    base,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 0.08, -0.05),
                    Vec3::new(-0.08, 0.85, 0.05),
                    wood,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.08, 0.08, -0.05),
                    Vec3::new(0.18, 0.85, 0.05),
                    wood,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.24, 0.85, -0.06),
                    Vec3::new(0.24, 1.45, 0.06),
                    wood,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.42, 1.32, -0.05),
                    Vec3::new(0.42, 1.42, 0.05),
                    wood,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.08, 1.45, -0.08),
                    Vec3::new(0.08, 1.88, 0.08),
                    wood,
                );
            }
            generated_entities::id::SHULKER_BULLET => {
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 0.0, -0.18),
                    Vec3::new(0.18, 0.36, 0.18),
                    [236, 224, 248, 255],
                );
            }
            generated_entities::id::ENDERMAN => {
                let dark = [18, 18, 22, 255];
                let eye = [224, 96, 255, 255];
                // Long slender legs
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.20, 0.0, -0.07),
                    Vec3::new(-0.06, 1.55, 0.07),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.06, 0.0, -0.07),
                    Vec3::new(0.20, 1.55, 0.07),
                    dark,
                );
                // Torso
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.24, 1.55, -0.12),
                    Vec3::new(0.24, 2.30, 0.12),
                    dark,
                );
                // Very long arms
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.38, 0.72, -0.07),
                    Vec3::new(-0.24, 2.28, 0.07),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.24, 0.72, -0.07),
                    Vec3::new(0.38, 2.28, 0.07),
                    dark,
                );
                // Head + glowing magenta eyes
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.25, 2.30, -0.25),
                    Vec3::new(0.25, 2.80, 0.25),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.20, 2.48, 0.24),
                    Vec3::new(-0.06, 2.56, 0.28),
                    eye,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.06, 2.48, 0.24),
                    Vec3::new(0.20, 2.56, 0.28),
                    eye,
                );
            }
            generated_entities::id::ENDERMITE => {
                let purple = [76, 42, 98, 255];
                let dark = [40, 22, 54, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.14, 0.0, 0.08),
                    Vec3::new(0.14, 0.22, 0.26),
                    purple,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 0.0, -0.14),
                    Vec3::new(0.18, 0.28, 0.10),
                    dark,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.10, 0.0, -0.32),
                    Vec3::new(0.10, 0.16, -0.14),
                    purple,
                );
            }
            generated_entities::id::END_CRYSTAL => {
                // Bedrock base pedestal
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    0.0,
                    Vec3::new(-0.48, 0.0, -0.48),
                    Vec3::new(0.48, 0.22, 0.48),
                    [72, 72, 78, 255],
                );
                // Floating crystal outer glass frame + bright magenta core
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad + 0.785,
                    Vec3::new(-0.46, 0.65, -0.46),
                    Vec3::new(0.46, 1.57, 0.46),
                    [232, 232, 255, 118],
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad * 1.5,
                    Vec3::new(-0.28, 0.83, -0.28),
                    Vec3::new(0.28, 1.39, 0.28),
                    [236, 48, 224, 255],
                );
            }
            generated_entities::id::ENDER_DRAGON => {
                let scale = [26, 22, 32, 255];
                let ridge = [108, 100, 120, 255];
                let wing_mem = [36, 24, 48, 220];
                let eye = [242, 68, 255, 255];
                let flap = e.dragon_wing_phase.sin();
                // Torso body + spine ridges
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-1.0, 0.8, -2.2),
                    Vec3::new(1.0, 2.5, 2.2),
                    scale,
                );
                for rz in [-1.6f32, -0.5, 0.6, 1.6] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.14, 2.5, rz - 0.18),
                        Vec3::new(0.14, 3.05, rz + 0.18),
                        ridge,
                    );
                }
                // Articulated 3-segment neck
                for seg in 0..3 {
                    let s = seg as f32;
                    let z0 = 2.2 + s * 1.05;
                    let y0 = 1.35 + s * 0.16;
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.42, y0, z0),
                        Vec3::new(0.42, y0 + 0.78, z0 + 1.08),
                        scale,
                    );
                }
                // Horned head, snout, hinged jaw & glowing magenta eyes
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.68, 1.55, 5.3),
                    Vec3::new(0.68, 2.75, 6.7),
                    scale,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.48, 1.95, 6.7),
                    Vec3::new(0.48, 2.48, 7.65),
                    scale,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.44, 1.52, 6.7),
                    Vec3::new(0.44, 1.78, 7.55),
                    ridge,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.56, 2.75, 5.55),
                    Vec3::new(-0.36, 3.25, 6.2),
                    ridge,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.36, 2.75, 5.55),
                    Vec3::new(0.56, 3.25, 6.2),
                    ridge,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.52, 2.25, 6.68),
                    Vec3::new(-0.22, 2.42, 6.76),
                    eye,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.22, 2.25, 6.68),
                    Vec3::new(0.52, 2.42, 6.76),
                    eye,
                );
                // Flapping articulated left & right wings (inner bone + outer tip + membranes)
                let inner_lift = flap * 1.15;
                let outer_lift = inner_lift + flap * 1.45;
                for side in [-1.0f32, 1.0f32] {
                    let x_in = side * 1.0;
                    let x_mid = side * 4.4;
                    let x_tip = side * 7.8;
                    let (ix0, ix1) = (x_in.min(x_mid), x_in.max(x_mid));
                    let (ox0, ox1) = (x_mid.min(x_tip), x_mid.max(x_tip));
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(ix0, 2.0 + inner_lift * 0.4, 0.9),
                        Vec3::new(ix1, 2.38 + inner_lift * 0.8, 1.45),
                        scale,
                    );
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(ix0, 1.9 + inner_lift * 0.3, -2.0),
                        Vec3::new(ix1, 2.08 + inner_lift * 0.7, 0.9),
                        wing_mem,
                    );
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(ox0, 2.05 + outer_lift * 0.5, 0.8),
                        Vec3::new(ox1, 2.34 + outer_lift * 0.85, 1.25),
                        scale,
                    );
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(ox0, 1.95 + outer_lift * 0.4, -1.5),
                        Vec3::new(ox1, 2.12 + outer_lift * 0.8, 0.8),
                        wing_mem,
                    );
                }
                // 4 tucked legs
                for (lx, lz) in [(-0.75f32, 1.2f32), (0.45, 1.2), (-0.82, -1.5), (0.48, -1.5)] {
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(lx, 0.0, lz - 0.35),
                        Vec3::new(lx + 0.34, 0.95, lz + 0.35),
                        scale,
                    );
                }
                // 6-segment trailing tail
                for t in 0..6 {
                    let tf = t as f32;
                    let z_end = -2.2 - tf * 1.15;
                    let sway = (e.dragon_wing_phase - tf * 0.45).sin() * 0.18 * (tf + 1.0);
                    let y_off = 1.4 - tf * 0.08;
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.34 + sway, y_off, z_end - 1.12),
                        Vec3::new(0.34 + sway, y_off + 0.62, z_end),
                        scale,
                    );
                    push_oriented_box(
                        &mut verts,
                        &mut indices,
                        e.feet_pos,
                        yaw_rad,
                        Vec3::new(-0.08 + sway, y_off + 0.62, z_end - 0.82),
                        Vec3::new(0.08 + sway, y_off + 0.94, z_end - 0.25),
                        ridge,
                    );
                }
                // Radiant purple/white death ray beams during dying finale
                if e.dragon_death_progress > 0.0 {
                    push_dragon_death_rays_mesh(
                        &mut verts,
                        &mut indices,
                        e.feet_pos + Vec3::new(0.0, 1.8, 0.0),
                        e.dragon_death_progress,
                    );
                }
            }
            generated_entities::id::LIGHTNING_BOLT => {
                let bolt = [234, 244, 255, 255];
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.18, 0.0, -0.18),
                    Vec3::new(0.18, 24.0, 0.18),
                    bolt,
                );
            }
            generated_entities::id::ITEM_FRAME
            | generated_entities::id::GLOW_ITEM_FRAME
            | generated_entities::id::PAINTING => {
                let frame = if e.entity_type == generated_entities::id::GLOW_ITEM_FRAME {
                    [114, 224, 212, 255]
                } else {
                    [146, 106, 62, 255]
                };
                let inner = if e.entity_type == generated_entities::id::PAINTING {
                    [76, 122, 166, 255]
                } else {
                    [198, 176, 134, 255]
                };
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.38, 0.05, -0.05),
                    Vec3::new(0.38, 0.81, 0.05),
                    frame,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.30, 0.13, -0.06),
                    Vec3::new(0.30, 0.73, 0.06),
                    inner,
                );
            }
            _ if e.entity_type != generated_entities::id::PLAYER => {
                // Phase 34: Scaled procedural 3D model fallback covering all 161/161 MC 26.3 entity types.
                if let Some(spec) = solara_data::entity_type_spec(e.entity_type) {
                    let w = spec.width.max(0.2);
                    let h = spec.height.max(0.2);
                    if spec.primary_rgba[3] > 0 {
                        let hw = w * 0.5;
                        match spec.category {
                            solara_data::EntityCategory::Projectile => {
                                push_oriented_box(
                                    &mut verts,
                                    &mut indices,
                                    e.feet_pos,
                                    yaw_rad,
                                    Vec3::new(-hw, 0.0, -hw),
                                    Vec3::new(hw, h, hw),
                                    spec.primary_rgba,
                                );
                            }
                            solara_data::EntityCategory::Passive
                            | solara_data::EntityCategory::Neutral
                            | solara_data::EntityCategory::Hostile
                            | solara_data::EntityCategory::Boss => {
                                let body_top = h * 0.68;
                                push_oriented_box(
                                    &mut verts,
                                    &mut indices,
                                    e.feet_pos,
                                    yaw_rad,
                                    Vec3::new(-hw, h * 0.18, -hw * 0.7),
                                    Vec3::new(hw, body_top, hw * 0.7),
                                    spec.primary_rgba,
                                );
                                push_oriented_box(
                                    &mut verts,
                                    &mut indices,
                                    e.feet_pos,
                                    yaw_rad,
                                    Vec3::new(-hw * 0.55, body_top, -hw * 0.55),
                                    Vec3::new(hw * 0.55, h, hw * 0.55),
                                    spec.accent_rgba,
                                );
                            }
                            _ => {
                                push_oriented_box(
                                    &mut verts,
                                    &mut indices,
                                    e.feet_pos,
                                    yaw_rad,
                                    Vec3::new(-hw, 0.0, -hw),
                                    Vec3::new(hw, h, hw),
                                    spec.primary_rgba,
                                );
                            }
                        }
                    }
                }
            }
            _ => {
                let hue = (e.entity_id.unsigned_abs().wrapping_mul(2654435761)) & 0xFF;
                let tunic = [
                    48 + ((hue & 0x3F) as u8),
                    156 + (((hue >> 2) & 0x3F) as u8),
                    188,
                    255,
                ];
                let skin = [226, 178, 146, 255];
                let trousers = [58, 66, 128, 255];
                let crouch_drop = if e.sneaking { 0.25 } else { 0.0 };
                let leg_top = 0.75 - crouch_drop * 0.4;

                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.25, 0.0, -0.125),
                    Vec3::new(0.0, leg_top, 0.125),
                    trousers,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.0, 0.0, -0.125),
                    Vec3::new(0.25, leg_top, 0.125),
                    trousers,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.25, leg_top, -0.125),
                    Vec3::new(0.25, 1.50 - crouch_drop, 0.125),
                    tunic,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.50, leg_top, -0.125),
                    Vec3::new(-0.25, 1.50 - crouch_drop, 0.125),
                    tunic,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(0.25, leg_top, -0.125),
                    Vec3::new(0.50, 1.50 - crouch_drop, 0.125),
                    tunic,
                );
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    e.feet_pos,
                    yaw_rad,
                    Vec3::new(-0.25, 1.35 - crouch_drop, -0.25),
                    Vec3::new(0.25, 1.85 - crouch_drop, 0.25),
                    skin,
                );
            }
        }

        // Phase 25: Elytra wings on wearing/gliding players
        if e.wearing_elytra && e.entity_type == generated_entities::id::PLAYER {
            let span = if e.is_gliding { 1.15f32 } else { 0.42f32 };
            let wing_col = [118, 122, 134, 240];
            push_oriented_box(
                &mut verts,
                &mut indices,
                e.feet_pos,
                yaw_rad,
                Vec3::new(-span, 0.95, -0.32),
                Vec3::new(-0.12, 1.48, -0.18),
                wing_col,
            );
            push_oriented_box(
                &mut verts,
                &mut indices,
                e.feet_pos,
                yaw_rad,
                Vec3::new(0.12, 0.95, -0.32),
                Vec3::new(span, 1.48, -0.18),
                wing_col,
            );
        }

        // Phase 20 / 24: 3D Connecting Rope (Fishing Line / Leash) or End Crystal Healing Beam
        if let Some(target) = e.rope_target {
            if e.entity_type == generated_entities::id::END_CRYSTAL {
                push_end_crystal_beam_mesh(
                    &mut verts,
                    &mut indices,
                    e.feet_pos + Vec3::new(0.0, 1.15, 0.0),
                    target,
                );
                continue;
            }
            let is_fishing = e.entity_type == generated_entities::id::FISHING_BOBBER;
            let start = e.feet_pos + Vec3::new(0.0, if is_fishing { 0.16 } else { 0.85 }, 0.0);
            let color = if is_fishing {
                [42, 46, 52, 255]
            } else {
                [192, 150, 88, 255]
            };
            let segments = 6usize;
            for i in 0..segments {
                let t0 = (i as f32) / (segments as f32);
                let t1 = ((i + 1) as f32) / (segments as f32);
                let sag0 = (t0 * std::f32::consts::PI).sin() * if is_fishing { 0.22 } else { 0.18 };
                let sag1 = (t1 * std::f32::consts::PI).sin() * if is_fishing { 0.22 } else { 0.18 };
                let p0 = start.lerp(target, t0) - Vec3::new(0.0, sag0, 0.0);
                let p1 = start.lerp(target, t1) - Vec3::new(0.0, sag1, 0.0);
                let mid = (p0 + p1) * 0.5;
                let half = ((p1 - p0).length() * 0.5).max(0.04);
                let d = (p1 - p0).normalize_or_zero();
                let seg_yaw = d.x.atan2(d.z);
                push_oriented_box(
                    &mut verts,
                    &mut indices,
                    mid,
                    seg_yaw,
                    Vec3::new(-0.025, -0.025, -half),
                    Vec3::new(0.025, 0.025, half),
                    color,
                );
            }
        }
    }

    // 12-edge 3D target block wireframe box (crisp MC-style thin black selection outline)
    if let Some([bx, by, bz]) = target_block {
        let base = Vec3::new(bx as f32 - 0.002, by as f32 - 0.002, bz as f32 - 0.002);
        let s = 1.004f32;
        let t = 0.008f32;
        let wire = [0, 0, 0, 165];

        // 4 X-edges
        for &(ey, ez) in &[(0.0, 0.0), (s - t, 0.0), (0.0, s - t), (s - t, s - t)] {
            push_oriented_box(
                &mut verts,
                &mut indices,
                base,
                0.0,
                Vec3::new(0.0, ey, ez),
                Vec3::new(s, ey + t, ez + t),
                wire,
            );
        }
        // 4 Y-edges
        for &(ex, ez) in &[(0.0, 0.0), (s - t, 0.0), (0.0, s - t), (s - t, s - t)] {
            push_oriented_box(
                &mut verts,
                &mut indices,
                base,
                0.0,
                Vec3::new(ex, 0.0, ez),
                Vec3::new(ex + t, s, ez + t),
                wire,
            );
        }
        // 4 Z-edges
        for &(ex, ey) in &[(0.0, 0.0), (s - t, 0.0), (0.0, s - t), (s - t, s - t)] {
            push_oriented_box(
                &mut verts,
                &mut indices,
                base,
                0.0,
                Vec3::new(ex, ey, 0.0),
                Vec3::new(ex + t, ey + t, s),
                wire,
            );
        }
    }

    // 3D voxel block-break shards, melee hit sparks & falling Overworld rain streaks
    for p in particles {
        push_oriented_box(
            &mut verts,
            &mut indices,
            p.pos,
            0.0,
            -p.half_extents,
            p.half_extents,
            p.color,
        );
    }

    // Progressive 0..=9 3D mining crack overlays (local & remote breakers)
    for c in cracks {
        push_block_crack_overlay(&mut verts, &mut indices, c.pos, c.stage);
    }

    (verts, indices)
}

/// Emits a vertical bright Vanilla-style Beacon beam (inner white core + outer cyan aura) above `pos`.
pub fn push_beacon_beam_mesh(
    verts: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
    pos: [i32; 3],
    beam_height: f32,
    tint: [u8; 4],
) {
    let base = Vec3::new(
        pos[0] as f32 + 0.5,
        pos[1] as f32 + 1.0,
        pos[2] as f32 + 0.5,
    );
    let h = beam_height.max(16.0);
    // Inner bright white core
    push_oriented_box(
        verts,
        indices,
        base,
        0.0,
        Vec3::new(-0.12, 0.0, -0.12),
        Vec3::new(0.12, h, 0.12),
        [248, 255, 255, 255],
    );
    // Outer soft aura
    push_oriented_box(
        verts,
        indices,
        base,
        0.0,
        Vec3::new(-0.24, 0.0, -0.24),
        Vec3::new(0.24, h, 0.24),
        [tint[0], tint[1], tint[2], 110],
    );
}

/// Emits a glowing magenta/white segmented healing beam from an End Crystal to the Ender Dragon.
pub fn push_end_crystal_beam_mesh(
    verts: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
    start: Vec3,
    target: Vec3,
) {
    let segs = 10usize;
    for i in 0..segs {
        let t0 = (i as f32) / (segs as f32);
        let t1 = ((i + 1) as f32) / (segs as f32);
        let p0 = start.lerp(target, t0);
        let p1 = start.lerp(target, t1);
        let mid = (p0 + p1) * 0.5;
        let half = ((p1 - p0).length() * 0.5).max(0.15);
        let d = (p1 - p0).normalize_or_zero();
        let seg_yaw = d.x.atan2(d.z);
        let col = if i % 2 == 0 {
            [255, 196, 255, 220]
        } else {
            [218, 48, 238, 195]
        };
        push_oriented_box(
            verts,
            indices,
            mid,
            seg_yaw,
            Vec3::new(-0.18, -0.18, -half),
            Vec3::new(0.18, 0.18, half),
            col,
        );
    }
}

/// Emits radiant purple/white Ender Dragon death ray beams expanding outward during demise.
pub fn push_dragon_death_rays_mesh(
    verts: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
    center: Vec3,
    progress: f32,
) {
    let p = progress.clamp(0.0, 1.0);
    let len = 4.0 + p * 18.0;
    let rays = 8usize;
    for i in 0..rays {
        let angle = (i as f32) * std::f32::consts::TAU / (rays as f32) + p * 2.2;
        let dir = Vec3::new(
            angle.cos(),
            0.25 + ((i as f32) * 1.7).sin() * 0.45,
            angle.sin(),
        )
        .normalize_or_zero();
        let end = center + dir * len;
        let mid = (center + end) * 0.5;
        let seg_yaw = dir.x.atan2(dir.z);
        let col = if i % 2 == 0 {
            [255, 210, 255, 190]
        } else {
            [196, 48, 255, 145]
        };
        push_oriented_box(
            verts,
            indices,
            mid,
            seg_yaw,
            Vec3::new(-0.32, -0.32, -len * 0.5),
            Vec3::new(0.32, 0.32, len * 0.5),
            col,
        );
    }
}

/// Builds a batched 3D mesh for all visible remote players, optional `F5` local player,
/// 8 Overworld mob species, 3D particles & rain streaks, and target-block selection wireframe!
pub fn build_scene_entities_particles_and_outline_mesh(
    entities: &[RemoteEntityVisual],
    local_player: Option<RemoteEntityVisual>,
    particles: &[Particle],
    target_block: Option<[i32; 3]>,
) -> (Vec<EntityVertex>, Vec<u32>) {
    build_scene_entities_particles_and_outline_mesh_with_cracks(
        entities,
        local_player,
        particles,
        target_block,
        &[],
    )
}

/// Builds a batched 3D mesh for entities and optional target-block wireframe.
pub fn build_entities_and_outline_mesh(
    entities: &[RemoteEntityVisual],
    target_block: Option<[i32; 3]>,
) -> (Vec<EntityVertex>, Vec<u32>) {
    build_scene_entities_particles_and_outline_mesh(entities, None, &[], target_block)
}

pub fn build_remote_players_mesh(players: &[RemoteEntityVisual]) -> (Vec<EntityVertex>, Vec<u32>) {
    build_entities_and_outline_mesh(players, None)
}

/// Helper emitting an unculled billboarded quad centered at `center`.
fn push_sky_quad(
    verts: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
    center: Vec3,
    right: Vec3,
    up: Vec3,
    half_extents: [f32; 2],
    color: [u8; 4],
) {
    let base = verts.len() as u32;
    let r = right * half_extents[0];
    let u = up * half_extents[1];
    verts.push(EntityVertex {
        pos: (center - r - u).to_array(),
        color,
    });
    verts.push(EntityVertex {
        pos: (center + r - u).to_array(),
        color,
    });
    verts.push(EntityVertex {
        pos: (center + r + u).to_array(),
        color,
    });
    verts.push(EntityVertex {
        pos: (center - r + u).to_array(),
        color,
    });
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Builds Overworld sun, moon, night stars, and flat scrolling clouds at `y = 192.0`.
/// Keeps all celestial geometry inside `z_far` so chunks occlude the sky cleanly.
pub fn build_overworld_sky_mesh(
    camera_pos: Vec3,
    z_far: f32,
    day_time_ticks: i64,
    is_raining: bool,
) -> (Vec<EntityVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(768);
    let mut indices = Vec::with_capacity(1152);
    // Keep celestial geometry strictly inside z_far even at low render distances.
    let dist = (z_far * 0.76).min(340.0).max(z_far * 0.50);
    let tick_mod = day_time_ticks.rem_euclid(24_000) as f32;
    // MC 26.3 celestial angle: 0 = sunrise (+X), 6000 = noon (+Y), 12000 = sunset (-X), 18000 = midnight (-Y).
    let theta = (tick_mod / 24_000.0) * std::f32::consts::TAU;
    let (sin_t, cos_t) = theta.sin_cos();
    let sun_dir = Vec3::new(cos_t, sin_t, 0.14).normalize();
    let moon_dir = -sun_dir;
    let rain_dim = if is_raining { 0.35 } else { 1.0 };

    // Night star visibility fades cleanly between dusk and dawn.
    let night_factor = ((-sin_t + 0.15) / 0.55).clamp(0.0, 1.0);
    let star_alpha = (night_factor * rain_dim * 215.0).round() as u8;
    if star_alpha > 4 {
        let mut seed = 0x517C_C1B7_2722_0A95u64;
        let next_f = |s: &mut u64| -> f32 {
            *s = s
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((*s >> 40) as f32) / ((1u32 << 24) as f32)
        };
        for _ in 0..72 {
            let sx = next_f(&mut seed) * 2.0 - 1.0;
            let sy = next_f(&mut seed) * 0.92 + 0.08;
            let sz = next_f(&mut seed) * 2.0 - 1.0;
            let base_d = Vec3::new(sx, sy, sz).normalize();
            // Rotate star field slowly around Z axis with celestial day time.
            let dir = Vec3::new(
                base_d.x * cos_t - base_d.y * sin_t,
                base_d.x * sin_t + base_d.y * cos_t,
                base_d.z,
            );
            if dir.y <= -0.05 {
                continue;
            }
            let right = dir.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
            let up = right.cross(dir).normalize();
            let sz_star = 0.65 + next_f(&mut seed) * 0.75;
            push_sky_quad(
                &mut verts,
                &mut indices,
                camera_pos + dir * (dist * 0.98),
                right,
                up,
                [sz_star, sz_star],
                [235, 240, 255, star_alpha],
            );
        }
    }

    // Square Minecraft Sun + soft horizon halo.
    let sun_a = (((sin_t + 0.22) / 0.32).clamp(0.0, 1.0) * rain_dim * 255.0).round() as u8;
    if sun_a > 4 {
        let right = sun_dir.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
        let up = right.cross(sun_dir).normalize();
        let center = camera_pos + sun_dir * (dist * 0.92);
        push_sky_quad(
            &mut verts,
            &mut indices,
            center - sun_dir * 0.8,
            right,
            up,
            [24.0, 24.0],
            [255, 214, 128, (f32::from(sun_a) * 0.32) as u8],
        );
        push_sky_quad(
            &mut verts,
            &mut indices,
            center,
            right,
            up,
            [15.0, 15.0],
            [255, 250, 206, sun_a],
        );
    }

    // Square Minecraft Moon opposite the sun.
    let moon_a = (((-sin_t + 0.22) / 0.32).clamp(0.0, 1.0) * rain_dim * 245.0).round() as u8;
    if moon_a > 4 {
        let right = moon_dir.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
        let up = right.cross(moon_dir).normalize();
        let center = camera_pos + moon_dir * (dist * 0.92);
        push_sky_quad(
            &mut verts,
            &mut indices,
            center - moon_dir * 0.8,
            right,
            up,
            [18.0, 18.0],
            [176, 198, 255, (f32::from(moon_a) * 0.22) as u8],
        );
        push_sky_quad(
            &mut verts,
            &mut indices,
            center,
            right,
            up,
            [11.0, 11.0],
            [228, 236, 255, moon_a],
        );
    }

    // Flat Minecraft cloud layer at y = 192.0 scrolling gently westward with seamless wrap.
    let cloud_y = 192.0f32;
    if camera_pos.y < cloud_y + 120.0 {
        const CLOUD_PERIOD_CELLS: i32 = 256;
        const CLOUD_CELL_SIZE: f32 = 24.0;
        const CLOUD_DRIFT_PER_TICK: f32 = 0.03;
        const CLOUD_PERIOD_TICKS: i64 = 204_800; // 256 * 24.0 / 0.03
        let drift = (day_time_ticks.rem_euclid(CLOUD_PERIOD_TICKS) as f32) * CLOUD_DRIFT_PER_TICK;
        let cell = CLOUD_CELL_SIZE;
        let base_cx = ((camera_pos.x + drift) / cell).floor() as i32;
        let base_cz = (camera_pos.z / cell).floor() as i32;
        let cloud_day = (0.36 + 0.64 * ((sin_t + 0.25) / 0.85).clamp(0.0, 1.0)).clamp(0.28, 1.0);
        let shade = if is_raining { 0.62 } else { 1.0 } * cloud_day;
        let rgb = (248.0 * shade).round() as u8;
        let blue = (255.0 * shade).round() as u8;
        for dz in -5i32..=5 {
            for dx in -5i32..=5 {
                let gx = base_cx + dx;
                let gz = base_cz + dz;
                let hx = gx.rem_euclid(CLOUD_PERIOD_CELLS);
                let h = (hx.wrapping_mul(374_761_393) ^ gz.wrapping_mul(668_265_263))
                    .wrapping_mul(1_274_126_177);
                if (h & 7) >= 3 {
                    continue;
                }
                let wx = (gx as f32) * cell - drift;
                let wz = (gz as f32) * cell;
                let horiz_d = ((wx - camera_pos.x).powi(2) + (wz - camera_pos.z).powi(2)).sqrt();
                let fade = (1.0 - (horiz_d / (cell * 6.0))).clamp(0.0, 1.0);
                let alpha = (fade * if is_raining { 170.0 } else { 145.0 }).round() as u8;
                if alpha < 8 {
                    continue;
                }
                push_sky_quad(
                    &mut verts,
                    &mut indices,
                    Vec3::new(wx, cloud_y, wz),
                    Vec3::X,
                    Vec3::Z,
                    [cell * 0.5, cell * 0.5],
                    [rgb, rgb, blue, alpha],
                );
            }
        }
    }

    (verts, indices)
}

/// First-person 3D voxel camera producing `[0, 1]` depth view-projection matrices for `wgpu`.
#[derive(Debug, Clone)]
pub struct VoxelCamera {
    pub position: Vec3,
    pub yaw_rad: f32,
    pub pitch_rad: f32,
    pub fov_y_rad: f32,
    pub aspect: f32,
    pub z_near: f32,
    pub z_far: f32,
}

impl Default for VoxelCamera {
    fn default() -> Self {
        Self {
            position: Vec3::new(8.0, -56.0, 8.0),
            yaw_rad: 0.0,
            pitch_rad: -0.25,
            fov_y_rad: 70.0_f32.to_radians(),
            aspect: 16.0 / 9.0,
            z_near: 0.05,
            z_far: 512.0,
        }
    }
}

impl VoxelCamera {
    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw_rad.sin_cos();
        let (sp, cp) = self.pitch_rad.sin_cos();
        Vec3::new(cy * cp, sp, sy * cp).normalize()
    }

    pub fn forward_xz(&self) -> Vec3 {
        let (sy, cy) = self.yaw_rad.sin_cos();
        Vec3::new(cy, 0.0, sy).normalize()
    }

    pub fn right_xz(&self) -> Vec3 {
        let (sy, cy) = self.yaw_rad.sin_cos();
        Vec3::new(-sy, 0.0, cy).normalize()
    }

    pub fn view_proj_matrix(&self) -> Mat4 {
        let dir = self.forward();
        let view = Mat4::look_to_rh(self.position, dir, Vec3::Y);
        let proj = Mat4::perspective_rh(self.fov_y_rad, self.aspect, self.z_near, self.z_far);
        proj * view
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    pub fn from_view_proj(vp: Mat4) -> Self {
        let r0 = vp.row(0);
        let r1 = vp.row(1);
        let r2 = vp.row(2);
        let r3 = vp.row(3);

        let raw = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2];
        let mut planes = [Vec4::ZERO; 6];
        for (i, p) in raw.into_iter().enumerate() {
            let inv_len = p.truncate().length().recip();
            planes[i] = p * inv_len;
        }
        Self { planes }
    }

    #[inline]
    pub fn intersects_aabb(&self, min: Vec3, max: Vec3) -> bool {
        for plane in &self.planes {
            let px = if plane.x >= 0.0 { max.x } else { min.x };
            let py = if plane.y >= 0.0 { max.y } else { min.y };
            let pz = if plane.z >= 0.0 { max.z } else { min.z };
            if plane.x * px + plane.y * py + plane.z * pz + plane.w < 0.0 {
                return false;
            }
        }
        true
    }
}

pub fn preferred_backends() -> wgpu::Backends {
    wgpu::Backends::VULKAN | wgpu::Backends::DX12
}

#[derive(Debug, Clone)]
pub struct WorldSectionMesh {
    pub origin: Vec3,
    pub mesh: SectionMesh,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniformRaw {
    view_proj: [[f32; 4]; 4],
    camera_pos_fog: [f32; 4],
    sky_fog_sun: [f32; 4],
}

/// Computes dynamic Overworld `(sky_rgb, sunlight_multiplier)` from MC `26.3` `day_time` (`0..24000`).
pub fn compute_sky_fog_and_sun(day_time_ticks: i64) -> ([f32; 3], f32) {
    let t = (day_time_ticks.rem_euclid(24_000) as f32) / 24_000.0;
    // Smooth continuous MC-style day/sunset/night/dawn curve (t=0 dawn, 0.25 noon, 0.52 sunset, 0.75 midnight).
    let lerp3 = |a: [f32; 3], b: [f32; 3], k: f32| -> [f32; 3] {
        [
            a[0] + (b[0] - a[0]) * k,
            a[1] + (b[1] - a[1]) * k,
            a[2] + (b[2] - a[2]) * k,
        ]
    };
    let smooth = |k: f32| -> f32 {
        let c = k.clamp(0.0, 1.0);
        c * c * (3.0 - 2.0 * c)
    };
    let day_sky = [0.22, 0.46, 0.96];
    let noon_sky = [0.26, 0.50, 0.98];
    let dusk_sky = [0.84, 0.36, 0.28];
    let night_sky = [0.03, 0.04, 0.12];

    if t < 0.06 {
        let k = smooth(t / 0.06);
        (lerp3(dusk_sky, day_sky, k), 0.58 + 0.42 * k)
    } else if t < 0.44 {
        let arc = ((t - 0.06) / 0.38 * std::f32::consts::PI).sin();
        (lerp3(day_sky, noon_sky, arc), 0.96 + 0.04 * arc)
    } else if t < 0.54 {
        let k = smooth((t - 0.44) / 0.10);
        (lerp3(day_sky, dusk_sky, k), 0.96 - 0.40 * k)
    } else if t < 0.62 {
        let k = smooth((t - 0.54) / 0.08);
        (lerp3(dusk_sky, night_sky, k), 0.56 - 0.38 * k)
    } else if t < 0.90 {
        (night_sky, 0.18)
    } else {
        let k = smooth((t - 0.90) / 0.10);
        (lerp3(night_sky, dusk_sky, k), 0.18 + 0.40 * k)
    }
}

/// Resolves zero-allocation `UiSlotDisplay` metadata & clean-room colors for any MC `26.3` item ID!
pub fn ui_slot_for_item(item_id: u32, count: u8) -> UiSlotDisplay {
    ui_slot_for_item_damaged(item_id, count, 0)
}

/// Resolves zero-allocation `UiSlotDisplay` metadata including `damage` and `max_damage` durability bar info!
pub fn ui_slot_for_item_damaged(item_id: u32, count: u8, damage: u16) -> UiSlotDisplay {
    if item_id == 0 || count == 0 {
        return UiSlotDisplay::default();
    }
    let max_damage = item_max_durability(item_id).unwrap_or(0);
    let Some(def) = generated_items::by_id(item_id) else {
        return UiSlotDisplay {
            item_id,
            count,
            damage,
            max_damage,
            label: "item",
            top_color: [180, 180, 190, 255],
            side_color: [140, 140, 150, 255],
            ..Default::default()
        };
    };
    let short = def.key.strip_prefix("minecraft:").unwrap_or(def.key);
    if let Some(st) = generated_blocks::BLOCK_RANGES
        .iter()
        .find(|r| r.name == def.key)
        .map(|r| r.default_state_id)
    {
        return UiSlotDisplay {
            item_id,
            count,
            damage,
            max_damage,
            label: short,
            top_color: procedural_block_color(st, true),
            side_color: procedural_block_color(st, false),
            ..Default::default()
        };
    }
    let (top_color, side_color) = if short.contains("diamond") {
        ([110, 246, 238, 255], [72, 198, 192, 255])
    } else if short == "lapis_lazuli" {
        ([48, 92, 232, 255], [32, 62, 184, 255])
    } else if short == "enchanted_book" || short == "book" {
        ([146, 98, 56, 255], [116, 74, 42, 255])
    } else if short.contains("iron") || short == "shears" {
        ([228, 232, 238, 255], [178, 184, 192, 255])
    } else if short.contains("gold") || short == "wheat" {
        ([250, 216, 86, 255], [212, 168, 48, 255])
    } else if short == "carrot" {
        ([244, 134, 42, 255], [212, 102, 28, 255])
    } else if short == "potato" || short == "baked_potato" {
        ([214, 168, 96, 255], [178, 134, 68, 255])
    } else if short.contains("beetroot") {
        ([188, 56, 72, 255], [148, 38, 54, 255])
    } else if short.contains("seeds") {
        ([116, 178, 62, 255], [88, 142, 44, 255])
    } else if short == "bone_meal" {
        ([242, 240, 232, 255], [212, 208, 196, 255])
    } else if short.contains("stone_") {
        ([156, 158, 164, 255], [116, 118, 124, 255])
    } else if short.contains("wooden_") || short == "stick" {
        ([182, 142, 86, 255], [138, 102, 58, 255])
    } else if short == "coal" {
        ([54, 54, 60, 255], [36, 36, 42, 255])
    } else if short.contains("bread") || short.contains("cooked") {
        ([218, 152, 74, 255], [172, 108, 46, 255])
    } else {
        ([226, 116, 106, 255], [182, 82, 74, 255])
    };
    UiSlotDisplay {
        item_id,
        count,
        damage,
        max_damage,
        label: short,
        top_color,
        side_color,
        enchanted: short == "enchanted_book",
        ..Default::default()
    }
}

/// Resolves full `UiSlotDisplay` metadata including enchantments, potion color/name, glint flag & custom name!
pub fn ui_slot_for_scene_item(item: &SceneItemStack) -> UiSlotDisplay {
    let mut disp = ui_slot_for_item_damaged(item.item_id, item.count, item.damage);
    disp.potion_id = item.potion_id;
    if let Some(pid) = item.potion_id {
        let (pcol, _) = solara_data::potion_color_and_name(pid);
        disp.top_color = pcol;
        disp.side_color = [
            ((u16::from(pcol[0]) * 3) / 4) as u8,
            ((u16::from(pcol[1]) * 3) / 4) as u8,
            ((u16::from(pcol[2]) * 3) / 4) as u8,
            255,
        ];
        if pid >= 4 {
            disp.enchanted = true;
        }
    }
    if !item.enchantments.is_empty() {
        disp.set_enchantments(&item.enchantments);
    }
    if item.glint {
        disp.enchanted = true;
    }
    disp.trim = item.trim;
    if let Some(name) = item.custom_name.as_deref() {
        disp.set_custom_name(Some(name));
    }
    disp
}

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("solara-client-depth"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn hotbar_icon_colors() -> ([[u8; 4]; 9], [[u8; 4]; 9]) {
    let mut tops = [[0u8; 4]; 9];
    let mut sides = [[0u8; 4]; 9];
    for (i, &st) in HUD_HOTBAR_BLOCKS.iter().enumerate() {
        tops[i] = procedural_block_color(st, true);
        sides[i] = procedural_block_color(st, false);
    }
    (tops, sides)
}

/// Sodium-class single-VBO Mega-Buffer `wgpu` renderer with `multi_draw_indexed_indirect`,
/// 3D players & mobs, target block selection outline, and full 2D `client-ui` Survival HUD.
struct PlayerSkinGpu {
    model: SkinModel,
    skin_bg: wgpu::BindGroup,
    cape_bg: Option<wgpu::BindGroup>,
}

struct SkinDrawBatch {
    entity_id: i32,
    skin_vbo: wgpu::Buffer,
    skin_ibo: wgpu::Buffer,
    skin_index_count: u32,
    cape_vbo: Option<wgpu::Buffer>,
    cape_ibo: Option<wgpu::Buffer>,
    cape_index_count: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct MenuBgUniform {
    resolution_time_mode: [f32; 4],
    extra: [f32; 4],
}

fn build_menu_bg_resources(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    panorama: Option<&PanoramaCubemap>,
    dirt_tile: &[u8; TILE_BYTES],
) -> (wgpu::RenderPipeline, wgpu::Buffer, wgpu::BindGroup, bool) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("menu-bg-wgsl"),
        source: wgpu::ShaderSource::Wgsl(include_str!("menu_bg.wgsl").into()),
    });
    let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("menu-bg-uniform"),
        contents: bytemuck::bytes_of(&MenuBgUniform {
            resolution_time_mode: [1280.0, 720.0, 0.0, 1.0],
            extra: [2.0, 64.0, 640.0, 0.0],
        }),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let has_pano = panorama.is_some();
    let face_size = panorama.map_or(1u32, |p| p.face_size.max(1));
    let pano_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("menu-panorama-cubemap"),
        size: wgpu::Extent3d {
            width: face_size,
            height: face_size,
            depth_or_array_layers: 6,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    if let Some(pano) = panorama {
        // Mojang panorama_0..5 -> cube layers [+X, -X, +Y, -Y, +Z, -Z]
        let order = [1usize, 3, 4, 5, 0, 2];
        for (layer, &face_idx) in order.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &pano_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &pano.faces[face_idx],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * face_size),
                    rows_per_image: Some(face_size),
                },
                wgpu::Extent3d {
                    width: face_size,
                    height: face_size,
                    depth_or_array_layers: 1,
                },
            );
        }
    } else {
        let blank = [0u8; 4];
        for layer in 0..6u32 {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &pano_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &blank,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4),
                    rows_per_image: Some(1),
                },
                wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
    let pano_view = pano_tex.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::Cube),
        ..Default::default()
    });
    let pano_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("menu-pano-linear"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });

    let dirt_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("menu-dirt-bg"),
        size: wgpu::Extent3d {
            width: TILE_SIZE,
            height: TILE_SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &dirt_tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        dirt_tile,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * TILE_SIZE),
            rows_per_image: Some(TILE_SIZE),
        },
        wgpu::Extent3d {
            width: TILE_SIZE,
            height: TILE_SIZE,
            depth_or_array_layers: 1,
        },
    );
    let dirt_view = dirt_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let dirt_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("menu-dirt-repeat-nearest"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("menu-bg-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::Cube,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("menu-bg-bg"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&pano_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&pano_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&dirt_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(&dirt_sampler),
            },
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("menu-bg-pipeline-layout"),
        bind_group_layouts: &[&bgl],
        push_constant_ranges: &[],
    });
    let is_srgb_constants = HashMap::from([(
        "IS_SRGB".to_owned(),
        if format.is_srgb() { 1.0 } else { 0.0 },
    )]);
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("menu-bg-pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_bg"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_bg"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &is_srgb_constants,
                ..Default::default()
            },
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    });
    (pipeline, uniform_buf, bg, has_pano)
}

pub struct VoxelRenderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,
    atlas_cpu: BlockTextureAtlas,
    atlas_tex: wgpu::Texture,
    atlas_view: wgpu::TextureView,
    atlas_sampler: wgpu::Sampler,
    anim_tick_accum: f32,
    anim_tick_counter: u64,
    voxel_global_bgl: wgpu::BindGroupLayout,
    voxel_pipeline: wgpu::RenderPipeline,
    translucent_pipeline: wgpu::RenderPipeline,
    entity_pipeline: wgpu::RenderPipeline,
    glint_pipeline: wgpu::RenderPipeline,
    glint_uniform_buf: wgpu::Buffer,
    glint_bg: wgpu::BindGroup,
    glint_vbo: Option<wgpu::Buffer>,
    glint_ibo: Option<wgpu::Buffer>,
    glint_index_count: u32,
    glint_time_sec: f32,
    skin_pipeline: wgpu::RenderPipeline,
    skin_tex_bgl: wgpu::BindGroupLayout,
    skin_sampler: wgpu::Sampler,
    default_skin_bg: wgpu::BindGroup,
    player_skins: HashMap<i32, PlayerSkinGpu>,
    skin_draws: Vec<SkinDrawBatch>,
    menu_bg_pipeline: wgpu::RenderPipeline,
    menu_bg_uniform_buf: wgpu::Buffer,
    menu_bg_bind_group: wgpu::BindGroup,
    menu_has_panorama: bool,
    gui_tex: GuiTexRenderer,
    hud_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    sky_vbo: wgpu::Buffer,
    sky_ibo: wgpu::Buffer,
    sky_index_cap: u32,
    camera_buf: wgpu::Buffer,
    voxel_global_bg: wgpu::BindGroup,
    translucent_global_bg: wgpu::BindGroup,
    entity_camera_bg: wgpu::BindGroup,
    supports_mdi: bool,
    mega_vbo: Option<wgpu::Buffer>,
    mega_ibo: Option<wgpu::Buffer>,
    indirect_buf: wgpu::Buffer,
    indirect_capacity: usize,
    section_slots: Vec<MegaSectionSlot>,
    visible_cmds: Vec<DrawIndexedIndirectCmd>,
    translucent_vbo: Option<wgpu::Buffer>,
    translucent_ibo: Option<wgpu::Buffer>,
    translucent_indirect_buf: wgpu::Buffer,
    translucent_indirect_capacity: usize,
    translucent_slots: Vec<MegaSectionSlot>,
    visible_translucent_cmds: Vec<DrawIndexedIndirectCmd>,
    opaque_sort_scratch: Vec<(f32, usize)>,
    trans_sort_scratch: Vec<(f32, DrawIndexedIndirectCmd)>,
    hiz_pyramid: perf_opt::HiZPyramid,
    staging_ring: perf_opt::StagingRingBuffer,
    last_visible_sections: usize,
    last_occluded_sections: usize,
    entities_cache: Vec<RemoteEntityVisual>,
    local_player_model: Option<RemoteEntityVisual>,
    particle_world: ParticleWorld,
    progression: ProgressionState,
    client_effects: ClientEffects,
    target_block: Option<[i32; 3]>,
    local_crack: Option<BlockCrackVisual>,
    remote_cracks: HashMap<i32, BlockCrackVisual>,
    beacon_beams_cache: Vec<([i32; 3], u8)>,
    entity_vbo: Option<wgpu::Buffer>,
    entity_ibo: Option<wgpu::Buffer>,
    entity_index_count: u32,
    hud_vbo: Option<wgpu::Buffer>,
    hud_vertex_count: u32,
    hud_mid_vbo: Option<wgpu::Buffer>,
    hud_mid_count: u32,
    hud_fg_vbo: Option<wgpu::Buffer>,
    hud_fg_count: u32,
    hud_top_vbo: Option<wgpu::Buffer>,
    hud_top_count: u32,
    hud_model: HudModel,
}

impl VoxelRenderer {
    #[allow(clippy::too_many_arguments)]
    pub async fn new(
        window: Arc<Window>,
        atlas: &BlockTextureAtlas,
        initial_sections: &[WorldSectionMesh],
        initial_entities: &[RemoteEntityVisual],
        initial_health: (f32, i32),
        initial_day_time: i64,
        initial_inventory: &[(u32, u8); 40],
        initial_inventory_damage: &[u16; 40],
        initial_xp: (f32, i32, i32),
        initial_survival: bool,
        initial_chunk_count: usize,
    ) -> Result<Self> {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: preferred_backends(),
            ..Default::default()
        });
        let surface = instance
            .create_surface(window)
            .context("create wgpu window surface")?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .context("no compatible Vulkan/DX12 GPU adapter found")?;

        let desired_mdi =
            wgpu::Features::MULTI_DRAW_INDIRECT | wgpu::Features::INDIRECT_FIRST_INSTANCE;
        let supports_mdi = adapter.features().contains(desired_mdi);
        let required_features = if supports_mdi {
            desired_mdi
        } else {
            wgpu::Features::empty()
        };

        tracing::info!(
            adapter = ?adapter.get_info(),
            multi_draw_indirect = supports_mdi,
            "initialized Solara-Client GPU adapter"
        );

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("solara-client-device"),
                    required_features,
                    required_limits: wgpu::Limits::default(),
                    memory_hints: wgpu::MemoryHints::Performance,
                },
                None,
            )
            .await
            .context("request wgpu logical device")?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoNoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        let depth_view = create_depth_view(&device, config.width, config.height);

        let atlas_tex = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: Some("block-stitched-atlas-2d"),
                size: wgpu::Extent3d {
                    width: atlas.width,
                    height: atlas.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &atlas.pixels,
        );
        let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("block-stitched-atlas-view"),
            dimension: Some(wgpu::TextureViewDimension::D2),
            ..Default::default()
        });
        let atlas_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("block-atlas-nearest-repeat"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let voxel_global_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("voxel-global-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let entity_camera_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("entity-camera-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let camera_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("camera-uniform"),
            contents: bytemuck::bytes_of(&CameraUniformRaw {
                view_proj: Mat4::IDENTITY.to_cols_array_2d(),
                camera_pos_fog: [0.0, 0.0, 0.0, 256.0],
                sky_fog_sun: [0.20, 0.44, 0.96, 1.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let dummy_origins_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("origins-storage-init"),
            contents: bytemuck::cast_slice(&[[0.0f32; 4]]),
            usage: wgpu::BufferUsages::STORAGE,
        });

        let voxel_global_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("voxel-global-bg"),
            layout: &voxel_global_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&atlas_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: dummy_origins_buf.as_entire_binding(),
                },
            ],
        });

        let translucent_global_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("translucent-global-bg"),
            layout: &voxel_global_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&atlas_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: dummy_origins_buf.as_entire_binding(),
                },
            ],
        });

        let entity_camera_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("entity-camera-bg"),
            layout: &entity_camera_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buf.as_entire_binding(),
            }],
        });

        let indirect_capacity = 4096usize;
        let indirect_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mega-indirect-draw-buf"),
            size: (indirect_capacity * std::mem::size_of::<DrawIndexedIndirectCmd>())
                as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let translucent_indirect_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("translucent-indirect-draw-buf"),
            size: (indirect_capacity * std::mem::size_of::<DrawIndexedIndirectCmd>())
                as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let voxel_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("voxel-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("voxel.wgsl").into()),
        });
        let entity_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("entity-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("entity.wgsl").into()),
        });
        let skin_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("skin-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("skin.wgsl").into()),
        });
        let hud_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hud-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("hud.wgsl").into()),
        });

        let voxel_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("voxel-pipeline-layout"),
            bind_group_layouts: &[&voxel_global_bgl],
            push_constant_ranges: &[],
        });
        let voxel_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("voxel-pipeline"),
            layout: Some(&voxel_layout),
            vertex: wgpu::VertexState {
                module: &voxel_shader,
                entry_point: Some("vs_main"),
                buffers: &[packed_voxel_vertex_layout()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &voxel_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let translucent_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("translucent-voxel-pipeline"),
            layout: Some(&voxel_layout),
            vertex: wgpu::VertexState {
                module: &voxel_shader,
                entry_point: Some("vs_main"),
                buffers: &[packed_voxel_vertex_layout()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &voxel_shader,
                entry_point: Some("fs_translucent"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let entity_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("entity-pipeline-layout"),
            bind_group_layouts: &[&entity_camera_bgl],
            push_constant_ranges: &[],
        });
        let entity_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("entity-pipeline"),
            layout: Some(&entity_layout),
            vertex: wgpu::VertexState {
                module: &entity_shader,
                entry_point: Some("vs_entity"),
                buffers: &[entity_vertex_layout()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &entity_shader,
                entry_point: Some("fs_entity"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky-pipeline"),
            layout: Some(&entity_layout),
            vertex: wgpu::VertexState {
                module: &entity_shader,
                entry_point: Some("vs_entity"),
                buffers: &[entity_vertex_layout()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &entity_shader,
                entry_point: Some("fs_entity"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let sky_vert_cap = 1024usize;
        let sky_index_cap = 1536u32;
        let sky_vbo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky-vbo"),
            size: (sky_vert_cap * std::mem::size_of::<EntityVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_ibo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky-ibo"),
            size: (sky_index_cap as usize * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let glint_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("enchanted-glint-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("glint.wgsl").into()),
        });
        let glint_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glint-uniform-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let glint_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("glint-uniform-buf"),
            contents: bytemuck::cast_slice(&[0.0f32; 4]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let glint_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glint-uniform-bg"),
            layout: &glint_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: glint_uniform_buf.as_entire_binding(),
            }],
        });
        let glint_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glint-pipeline-layout"),
            bind_group_layouts: &[&entity_camera_bgl, &glint_bgl],
            push_constant_ranges: &[],
        });
        let glint_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("enchanted-glint-pipeline"),
            layout: Some(&glint_layout),
            vertex: wgpu::VertexState {
                module: &glint_shader,
                entry_point: Some("vs_glint"),
                buffers: &[entity_vertex_layout()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &glint_shader,
                entry_point: Some("fs_glint"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::SrcAlpha,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent::OVER,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let skin_tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("skin-tex-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let skin_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("skin-nearest-sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let default_skin_rgba = procedural_default_skin_64x64(Uuid::nil(), SkinModel::Classic);
        let default_skin_bg = Self::create_rgba_texture_bg_with(
            &device,
            &queue,
            &skin_tex_bgl,
            &skin_sampler,
            "default-player-skin",
            SKIN_WIDTH as u32,
            SKIN_HEIGHT as u32,
            &default_skin_rgba,
        );
        let skin_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("skin-pipeline-layout"),
            bind_group_layouts: &[&entity_camera_bgl, &skin_tex_bgl],
            push_constant_ranges: &[],
        });
        let skin_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("skin-pipeline"),
            layout: Some(&skin_layout),
            vertex: wgpu::VertexState {
                module: &skin_shader,
                entry_point: Some("vs_skin"),
                buffers: &[skin_vertex_layout()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &skin_shader,
                entry_point: Some("fs_skin"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let hud_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hud-pipeline-layout"),
            bind_group_layouts: &[],
            push_constant_ranges: &[],
        });
        let hud_is_srgb_constants = HashMap::from([(
            "IS_SRGB".to_owned(),
            if config.format.is_srgb() { 1.0 } else { 0.0 },
        )]);
        let hud_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hud-pipeline"),
            layout: Some(&hud_layout),
            vertex: wgpu::VertexState {
                module: &hud_shader,
                entry_point: Some("vs_hud"),
                buffers: &[ui_vertex_layout()],
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &hud_is_srgb_constants,
                    ..Default::default()
                },
            },
            fragment: Some(wgpu::FragmentState {
                module: &hud_shader,
                entry_point: Some("fs_hud"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let (menu_bg_pipeline, menu_bg_uniform_buf, menu_bg_bind_group, menu_has_panorama) =
            build_menu_bg_resources(&device, &queue, config.format, None, &[112u8; TILE_BYTES]);
        let gui_tex = GuiTexRenderer::new(
            &device,
            &queue,
            config.format,
            &RuntimeGuiTextures::default(),
        );

        let (tops, sides) = hotbar_icon_colors();
        let mut inv_slots = [UiSlotDisplay::default(); 36];
        for (idx, &(iid, cnt)) in initial_inventory.iter().take(36).enumerate() {
            inv_slots[idx] = ui_slot_for_item_damaged(iid, cnt, initial_inventory_damage[idx]);
        }
        let mut progression = ProgressionState {
            armor_items: [0; 4],
            xp_progress: initial_xp.0,
            xp_level: initial_xp.1,
            total_xp: initial_xp.2,
        };
        for (a_idx, &(iid, cnt)) in initial_inventory[36..40].iter().enumerate() {
            if cnt > 0 {
                progression.set_armor_slot(a_idx, iid);
            }
        }
        let hud_model = HudModel {
            width: config.width,
            height: config.height,
            selected_slot: 0,
            hotbar_top_colors: tops,
            hotbar_side_colors: sides,
            inventory_slots: inv_slots,
            offhand_slot: UiSlotDisplay::default(),
            health: initial_health.0,
            food: initial_health.1,
            air_supply: 300,
            head_in_water: false,
            head_in_lava: false,
            in_nether: false,
            in_end: false,
            hardcore: false,
            spectator: false,
            gliding: false,
            advancements_open: false,
            advancements: Vec::new(),
            toast: None,
            portal_intensity: 0.0,
            on_fire: false,
            anim_phase: 0.0,
            armor_points: progression.total_armor_points(),
            xp_level: progression.xp_level,
            xp_progress: progression.xp_progress,
            mount_jump_charge: None,
            mount_hint: None,
            day_time_ticks: initial_day_time,
            hand_swing: 0.0,
            survival_physics: initial_survival,
            sneaking: false,
            paused: false,
            inventory_open: false,
            chat_open: false,
            f3_open: false,
            f3: Default::default(),
            chat_input: String::new(),
            tab_hint: String::new(),
            fps: 0,
            frame_ms: 0.0,
            camera_pos: [8.0, -56.0, 8.0],
            chunk_count: initial_chunk_count,
            entity_count: initial_entities.len(),
            effect_badges: Vec::new(),
            boss_bars: Vec::new(),
            scoreboard: None,
            title_overlay: None,
            tab_list_open: false,
            tab_list: Default::default(),
            border_warning_alpha: 0.0,
            creative_open: false,
            creative_tab: 0,
            creative_search: String::new(),
            chat_lines: Vec::new(),
            container: Default::default(),
            has_real_hud_sprites: false,
            has_real_buttons: false,
            has_real_font: false,
            textured_items: Default::default(),
        };

        let mut renderer = Self {
            surface,
            device,
            queue,
            config,
            depth_view,
            atlas_cpu: atlas.clone(),
            atlas_tex,
            atlas_view,
            atlas_sampler,
            anim_tick_accum: 0.0,
            anim_tick_counter: 0,
            voxel_global_bgl,
            voxel_pipeline,
            translucent_pipeline,
            entity_pipeline,
            glint_pipeline,
            glint_uniform_buf,
            glint_bg,
            glint_vbo: None,
            glint_ibo: None,
            glint_index_count: 0,
            glint_time_sec: 0.0,
            skin_pipeline,
            skin_tex_bgl,
            skin_sampler,
            default_skin_bg,
            player_skins: HashMap::new(),
            skin_draws: Vec::new(),
            menu_bg_pipeline,
            menu_bg_uniform_buf,
            menu_bg_bind_group,
            menu_has_panorama,
            gui_tex,
            hud_pipeline,
            sky_pipeline,
            sky_vbo,
            sky_ibo,
            sky_index_cap,
            camera_buf,
            voxel_global_bg,
            translucent_global_bg,
            entity_camera_bg,
            supports_mdi,
            mega_vbo: None,
            mega_ibo: None,
            indirect_buf,
            indirect_capacity,
            section_slots: Vec::new(),
            visible_cmds: Vec::with_capacity(indirect_capacity),
            translucent_vbo: None,
            translucent_ibo: None,
            translucent_indirect_buf,
            translucent_indirect_capacity: indirect_capacity,
            translucent_slots: Vec::new(),
            visible_translucent_cmds: Vec::with_capacity(indirect_capacity),
            opaque_sort_scratch: Vec::with_capacity(indirect_capacity),
            trans_sort_scratch: Vec::with_capacity(indirect_capacity),
            hiz_pyramid: perf_opt::HiZPyramid::new(64, 36),
            staging_ring: perf_opt::StagingRingBuffer::new(256 * 1024, 16),
            last_visible_sections: 0,
            last_occluded_sections: 0,
            entities_cache: initial_entities.to_vec(),
            local_player_model: None,
            particle_world: ParticleWorld::new(),
            progression,
            client_effects: ClientEffects::new(),
            target_block: None,
            local_crack: None,
            remote_cracks: HashMap::new(),
            beacon_beams_cache: Vec::new(),
            entity_vbo: None,
            entity_ibo: None,
            entity_index_count: 0,
            hud_vbo: None,
            hud_vertex_count: 0,
            hud_mid_vbo: None,
            hud_mid_count: 0,
            hud_fg_vbo: None,
            hud_fg_count: 0,
            hud_top_vbo: None,
            hud_top_count: 0,
            hud_model,
        };
        renderer.upload_sections(initial_sections);
        renderer.rebuild_entity_and_outline_buffers();
        renderer.rebuild_skin_draw_batches();
        renderer.rebuild_hud();
        Ok(renderer)
    }

    #[allow(clippy::too_many_arguments)]
    fn create_rgba_texture_bg_with(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        label: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> wgpu::BindGroup {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    pub fn set_player_skin(
        &mut self,
        entity_id: i32,
        model: SkinModel,
        skin_rgba: &[u8],
        cape_rgba: Option<&[u8]>,
    ) {
        if skin_rgba.len() != SKIN_WIDTH * SKIN_HEIGHT * 4 {
            return;
        }
        let skin_bg = Self::create_rgba_texture_bg_with(
            &self.device,
            &self.queue,
            &self.skin_tex_bgl,
            &self.skin_sampler,
            "player-skin-64x64",
            SKIN_WIDTH as u32,
            SKIN_HEIGHT as u32,
            skin_rgba,
        );
        let cape_bg = cape_rgba
            .filter(|b| b.len() == CAPE_WIDTH * CAPE_HEIGHT * 4)
            .map(|bytes| {
                Self::create_rgba_texture_bg_with(
                    &self.device,
                    &self.queue,
                    &self.skin_tex_bgl,
                    &self.skin_sampler,
                    "player-cape-64x32",
                    CAPE_WIDTH as u32,
                    CAPE_HEIGHT as u32,
                    bytes,
                )
            });
        self.player_skins.insert(
            entity_id,
            PlayerSkinGpu {
                model,
                skin_bg,
                cape_bg,
            },
        );
        self.rebuild_skin_draw_batches();
    }

    pub fn hud_mut(&mut self) -> &mut HudModel {
        &mut self.hud_model
    }

    pub fn draw_stats(&self) -> (usize, usize, usize, bool) {
        (
            self.last_visible_sections,
            self.section_slots.len(),
            self.entities_cache.len(),
            self.supports_mdi,
        )
    }

    pub fn set_selected_slot(&mut self, slot: usize) {
        let clamped = slot.min(8);
        if self.hud_model.selected_slot != clamped {
            self.hud_model.selected_slot = clamped;
            self.rebuild_hud();
        }
    }

    pub fn rebuild_hud(&mut self) {
        self.hud_model.width = self.config.width;
        self.hud_model.height = self.config.height;
        self.hud_model.entity_count = self.entities_cache.len();
        let sw = self.config.width.max(1) as f32;
        let sh = self.config.height.max(1) as f32;
        self.hud_model.container.has_container_bg = self.hud_model.container.open
            && self
                .gui_tex
                .atlas
                .container_bg_for_menu(self.hud_model.container.menu)
                .is_some();
        self.gui_tex
            .rebuild_hud_overlay(&self.device, sw, sh, &self.hud_model);
        let layers = build_full_ui_vertices_layered(&self.hud_model);
        let make_hud_vbo = |label: &str, verts: &[UiVertex]| {
            (!verts.is_empty()).then(|| {
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some(label),
                        contents: bytemuck::cast_slice(verts),
                        usage: wgpu::BufferUsages::VERTEX,
                    })
            })
        };
        self.hud_vertex_count = layers.hotbar_base.len() as u32;
        self.hud_vbo = make_hud_vbo("hud-base-vbo", &layers.hotbar_base);
        self.hud_mid_count = layers.container_base.len() as u32;
        self.hud_mid_vbo = make_hud_vbo("hud-mid-vbo", &layers.container_base);
        self.hud_fg_count = layers.container_fg.len() as u32;
        self.hud_fg_vbo = make_hud_vbo("hud-fg-vbo", &layers.container_fg);
        self.hud_top_count = layers.overlay.len() as u32;
        self.hud_top_vbo = make_hud_vbo("hud-top-vbo", &layers.overlay);
    }

    pub fn set_entities(&mut self, entities: Vec<RemoteEntityVisual>) {
        self.entities_cache = entities;
        self.rebuild_entity_and_outline_buffers();
        self.rebuild_skin_draw_batches();
    }

    pub fn set_target_block(&mut self, block: Option<[i32; 3]>) {
        if self.target_block != block {
            self.target_block = block;
            self.rebuild_entity_and_outline_buffers();
        }
    }

    pub fn set_local_crack(&mut self, crack: Option<([i32; 3], u8)>) {
        let next = crack.map(|(pos, stage)| BlockCrackVisual { pos, stage });
        if self.local_crack != next {
            self.local_crack = next;
            self.rebuild_entity_and_outline_buffers();
        }
    }

    pub fn set_remote_crack(&mut self, breaker_id: i32, crack: Option<([i32; 3], u8)>) {
        let changed = match crack {
            Some((pos, stage)) => {
                let next = BlockCrackVisual { pos, stage };
                self.remote_cracks.insert(breaker_id, next) != Some(next)
            }
            None => self.remote_cracks.remove(&breaker_id).is_some(),
        };
        if changed {
            self.rebuild_entity_and_outline_buffers();
        }
    }

    pub fn set_local_player_model(&mut self, model: Option<RemoteEntityVisual>) {
        self.local_player_model = model;
        self.rebuild_entity_and_outline_buffers();
        self.rebuild_skin_draw_batches();
    }

    pub fn spawn_block_break_particles(&mut self, pos: [i32; 3], state_id: u32) {
        let rgba = procedural_block_color(state_id, true);
        self.particle_world.spawn_block_break(pos, rgba);
        self.rebuild_entity_and_outline_buffers();
    }

    pub fn spawn_love_hearts(&mut self, pos: Vec3) {
        self.particle_world.spawn_love_hearts(pos);
        self.rebuild_entity_and_outline_buffers();
    }

    pub fn spawn_bonemeal_sparkles(&mut self, pos: [i32; 3]) {
        self.particle_world.spawn_bonemeal_sparkles(pos);
        self.rebuild_entity_and_outline_buffers();
    }

    pub fn spawn_potion_splash(&mut self, pos: Vec3, rgba: [u8; 4]) {
        self.particle_world.spawn_potion_splash(pos, rgba);
        self.rebuild_entity_and_outline_buffers();
    }

    pub fn set_weather_rain(&mut self, raining: bool) {
        self.particle_world.set_raining(raining);
    }

    pub fn update_armor_slot(&mut self, armor_idx: usize, item_id: u32, count: u8) {
        self.progression
            .set_armor_slot(armor_idx, if count > 0 { item_id } else { 0 });
        self.hud_model.armor_points = self.progression.total_armor_points();
    }

    pub fn update_experience(&mut self, progress: f32, level: i32, total_xp: i32) {
        self.progression.xp_progress = progress;
        self.progression.xp_level = level;
        self.progression.total_xp = total_xp;
        self.hud_model.xp_progress = progress;
        self.hud_model.xp_level = level;
    }

    pub fn apply_mob_effect(&mut self, effect_id: u32, amplifier: u8, duration_ticks: i32) {
        self.client_effects
            .apply_or_refresh(effect_id, amplifier, duration_ticks);
        self.hud_model.effect_badges = self.client_effects.hud_badges();
    }

    pub fn remove_mob_effect(&mut self, effect_id: u32) {
        self.client_effects.remove(effect_id);
        self.hud_model.effect_badges = self.client_effects.hud_badges();
    }

    pub fn step_effects(&mut self, dt: f32) -> bool {
        if self.client_effects.step(dt) {
            self.hud_model.effect_badges = self.client_effects.hud_badges();
            true
        } else {
            false
        }
    }

    pub fn speed_multiplier(&self) -> f32 {
        self.client_effects.speed_multiplier()
    }

    pub fn step_particles(&mut self, dt: f32, camera_pos: Vec3) {
        self.glint_time_sec = (self.glint_time_sec + dt) % 10_000.0;
        self.queue.write_buffer(
            &self.glint_uniform_buf,
            0,
            bytemuck::cast_slice(&[self.glint_time_sec, 0.0f32, 0.0, 0.0]),
        );
        self.hud_model.container.glint_time = self.glint_time_sec;
        let any_enchanted_visible = self.hud_model.inventory_slots[..9]
            .iter()
            .any(|s| s.enchanted)
            || (self.hud_model.container.open
                && self.hud_model.container.slots.iter().any(|s| s.enchanted));
        if any_enchanted_visible {
            self.rebuild_hud();
        }
        self.anim_tick_accum += dt;
        while self.anim_tick_accum >= 0.05 {
            self.anim_tick_accum -= 0.05;
            self.anim_tick_counter = self.anim_tick_counter.wrapping_add(1);
            for (tile_id, rgba) in self.atlas_cpu.step_animations(self.anim_tick_counter) {
                let (ox, oy) = BlockTextureAtlas::tile_pixel_origin(tile_id);
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &self.atlas_tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: ox, y: oy, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &rgba,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(TILE_SIZE * 4),
                        rows_per_image: Some(TILE_SIZE),
                    },
                    wgpu::Extent3d {
                        width: TILE_SIZE,
                        height: TILE_SIZE,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        let mut has_cloud_emitters = false;
        for e in &self.entities_cache {
            if e.entity_type == generated_entities::id::AREA_EFFECT_CLOUD {
                let col = e.effect_color.unwrap_or([150, 195, 248, 220]);
                self.particle_world
                    .spawn_potion_cloud(e.feet_pos, e.cloud_radius.max(0.5), col);
                has_cloud_emitters = true;
            }
        }
        let had_active = has_cloud_emitters
            || !self.particle_world.particles().is_empty()
            || self.particle_world.is_raining();
        if had_active {
            self.particle_world.step(dt, camera_pos);
            self.rebuild_entity_and_outline_buffers();
        }
    }

    fn rebuild_skin_draw_batches(&mut self) {
        self.skin_draws.clear();
        for e in self
            .entities_cache
            .iter()
            .chain(self.local_player_model.as_ref())
        {
            if e.entity_type != generated_entities::id::PLAYER {
                continue;
            }
            let skin_entry = self.player_skins.get(&e.entity_id);
            let model = skin_entry.map(|s| s.model).unwrap_or(SkinModel::Classic);
            let skin_mesh = build_textured_player_mesh(e.feet_pos, e.yaw_deg, e.sneaking, model);
            let skin_vbo = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("player-skin-vbo"),
                    contents: bytemuck::cast_slice(&skin_mesh.verts),
                    usage: wgpu::BufferUsages::VERTEX,
                });
            let skin_ibo = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("player-skin-ibo"),
                    contents: bytemuck::cast_slice(&skin_mesh.indices),
                    usage: wgpu::BufferUsages::INDEX,
                });
            let (cape_vbo, cape_ibo, cape_index_count) =
                if skin_entry.is_some_and(|s| s.cape_bg.is_some()) {
                    let cm = build_player_cape_mesh(e.feet_pos, e.yaw_deg, e.sneaking);
                    let cv = self
                        .device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("player-cape-vbo"),
                            contents: bytemuck::cast_slice(&cm.verts),
                            usage: wgpu::BufferUsages::VERTEX,
                        });
                    let ci = self
                        .device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("player-cape-ibo"),
                            contents: bytemuck::cast_slice(&cm.indices),
                            usage: wgpu::BufferUsages::INDEX,
                        });
                    (Some(cv), Some(ci), cm.indices.len() as u32)
                } else {
                    (None, None, 0)
                };
            self.skin_draws.push(SkinDrawBatch {
                entity_id: e.entity_id,
                skin_vbo,
                skin_ibo,
                skin_index_count: skin_mesh.indices.len() as u32,
                cape_vbo,
                cape_ibo,
                cape_index_count,
            });
        }
    }

    fn rebuild_entity_and_outline_buffers(&mut self) {
        let mut active_cracks = Vec::with_capacity(self.remote_cracks.len() + 1);
        if let Some(lc) = self.local_crack {
            active_cracks.push(lc);
        }
        active_cracks.extend(self.remote_cracks.values().copied());
        let dragon_pos = self
            .entities_cache
            .iter()
            .find(|e| e.entity_type == generated_entities::id::ENDER_DRAGON)
            .map(|e| e.feet_pos + Vec3::new(0.0, 1.8, 0.0));
        let anim_t = self.glint_time_sec;
        let non_player_entities: Vec<RemoteEntityVisual> = self
            .entities_cache
            .iter()
            .copied()
            .filter(|e| e.entity_type != generated_entities::id::PLAYER)
            .map(|mut e| {
                if e.entity_type == generated_entities::id::ENDER_DRAGON {
                    e.dragon_wing_phase = anim_t * 3.2;
                } else if e.entity_type == generated_entities::id::END_CRYSTAL {
                    e.yaw_deg = (anim_t * 72.0) % 360.0;
                    if let Some(dpos) = dragon_pos
                        && e.feet_pos.distance_squared(dpos) <= 32.0 * 32.0
                    {
                        e.rope_target = Some(dpos);
                    }
                } else if e.entity_type == generated_entities::id::SHULKER {
                    e.shulker_peek = (anim_t * 1.4).sin().max(0.0);
                }
                e
            })
            .collect();
        let (mut verts, mut indices) = build_scene_entities_particles_and_outline_mesh_with_cracks(
            &non_player_entities,
            None,
            self.particle_world.particles(),
            self.target_block,
            &active_cracks,
        );
        for &(bpos, _lvls) in &self.beacon_beams_cache {
            push_beacon_beam_mesh(&mut verts, &mut indices, bpos, 256.0, [110, 232, 245, 255]);
        }
        self.entity_index_count = indices.len() as u32;
        if indices.is_empty() {
            self.entity_vbo = None;
            self.entity_ibo = None;
            return;
        }
        self.entity_vbo = Some(
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("entities-outline-vbo"),
                    contents: bytemuck::cast_slice(&verts),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
        );
        self.entity_ibo = Some(
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("entities-outline-ibo"),
                    contents: bytemuck::cast_slice(&indices),
                    usage: wgpu::BufferUsages::INDEX,
                }),
        );

        // Build 3D enchanted glint overlay shells for enchanted dropped items / XP aura
        let mut gverts = Vec::new();
        let mut gindices = Vec::new();
        for e in &non_player_entities {
            if e.entity_type == generated_entities::id::EXPERIENCE_ORB {
                let r = 0.22f32;
                push_oriented_box(
                    &mut gverts,
                    &mut gindices,
                    e.feet_pos + Vec3::new(0.0, r + 0.08, 0.0),
                    (e.entity_id as f32) * 0.5,
                    Vec3::splat(-r),
                    Vec3::splat(r),
                    [200, 128, 255, 160],
                );
            }
        }
        self.glint_index_count = gindices.len() as u32;
        if gindices.is_empty() {
            self.glint_vbo = None;
            self.glint_ibo = None;
        } else {
            self.glint_vbo = Some(self.device.create_buffer_init(
                &wgpu::util::BufferInitDescriptor {
                    label: Some("enchanted-glint-vbo"),
                    contents: bytemuck::cast_slice(&gverts),
                    usage: wgpu::BufferUsages::VERTEX,
                },
            ));
            self.glint_ibo = Some(self.device.create_buffer_init(
                &wgpu::util::BufferInitDescriptor {
                    label: Some("enchanted-glint-ibo"),
                    contents: bytemuck::cast_slice(&gindices),
                    usage: wgpu::BufferUsages::INDEX,
                },
            ));
        }
    }

    pub fn upload_sections(&mut self, world_sections: &[WorldSectionMesh]) {
        let packed = pack_mega_mesh_batch(world_sections);
        self.section_slots = packed.slots;

        if packed.indices.is_empty() {
            self.mega_vbo = None;
            self.mega_ibo = None;
        } else {
            if self.section_slots.len() > self.indirect_capacity {
                self.indirect_capacity = self.section_slots.len().next_power_of_two();
                self.indirect_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("mega-indirect-draw-buf"),
                    size: (self.indirect_capacity * std::mem::size_of::<DrawIndexedIndirectCmd>())
                        as wgpu::BufferAddress,
                    usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }

            self.mega_vbo = Some(self.device.create_buffer_init(
                &wgpu::util::BufferInitDescriptor {
                    label: Some("mega-voxel-vbo"),
                    contents: bytemuck::cast_slice(&packed.vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                },
            ));
            self.mega_ibo = Some(self.device.create_buffer_init(
                &wgpu::util::BufferInitDescriptor {
                    label: Some("mega-voxel-ibo"),
                    contents: bytemuck::cast_slice(&packed.indices),
                    usage: wgpu::BufferUsages::INDEX,
                },
            ));
            let origins_buf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("mega-section-origins-ssbo"),
                    contents: bytemuck::cast_slice(&packed.origins),
                    usage: wgpu::BufferUsages::STORAGE,
                });

            self.voxel_global_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("voxel-global-bg"),
                layout: &self.voxel_global_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.camera_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.atlas_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.atlas_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: origins_buf.as_entire_binding(),
                    },
                ],
            });
        }

        let trans = pack_translucent_mega_mesh_batch(world_sections);
        self.translucent_slots = trans.slots;
        if trans.indices.is_empty() {
            self.translucent_vbo = None;
            self.translucent_ibo = None;
        } else {
            if self.translucent_slots.len() > self.translucent_indirect_capacity {
                self.translucent_indirect_capacity =
                    self.translucent_slots.len().next_power_of_two();
                self.translucent_indirect_buf =
                    self.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("translucent-indirect-draw-buf"),
                        size: (self.translucent_indirect_capacity
                            * std::mem::size_of::<DrawIndexedIndirectCmd>())
                            as wgpu::BufferAddress,
                        usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
            }
            self.translucent_vbo = Some(self.device.create_buffer_init(
                &wgpu::util::BufferInitDescriptor {
                    label: Some("translucent-voxel-vbo"),
                    contents: bytemuck::cast_slice(&trans.vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                },
            ));
            self.translucent_ibo = Some(self.device.create_buffer_init(
                &wgpu::util::BufferInitDescriptor {
                    label: Some("translucent-voxel-ibo"),
                    contents: bytemuck::cast_slice(&trans.indices),
                    usage: wgpu::BufferUsages::INDEX,
                },
            ));
            let trans_origins_buf =
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("translucent-origins-ssbo"),
                        contents: bytemuck::cast_slice(&trans.origins),
                        usage: wgpu::BufferUsages::STORAGE,
                    });
            self.translucent_global_bg =
                self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("translucent-global-bg"),
                    layout: &self.voxel_global_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.camera_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&self.atlas_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&self.atlas_sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: trans_origins_buf.as_entire_binding(),
                        },
                    ],
                });
        }
    }

    pub fn resize(&mut self, new_size: PhysicalSize<u32>) {
        if new_size.width > 0 && new_size.height > 0 {
            self.config.width = new_size.width;
            self.config.height = new_size.height;
            self.surface.configure(&self.device, &self.config);
            self.depth_view =
                create_depth_view(&self.device, self.config.width, self.config.height);
            self.rebuild_hud();
        }
    }

    pub fn render(&mut self, camera: &VoxelCamera) -> std::result::Result<(), wgpu::SurfaceError> {
        let vp = camera.view_proj_matrix();
        let frustum = Frustum::from_view_proj(vp);
        let (mut sky_rgb, mut sun_mult) = if self.hud_model.in_nether {
            ([0.24, 0.05, 0.04], 0.34)
        } else if self.hud_model.in_end {
            ([0.06, 0.03, 0.10], 0.68)
        } else {
            compute_sky_fog_and_sun(self.hud_model.day_time_ticks)
        };
        if !self.hud_model.in_nether && !self.hud_model.in_end && self.particle_world.is_raining() {
            sky_rgb = [sky_rgb[0] * 0.62, sky_rgb[1] * 0.66, sky_rgb[2] * 0.72];
            sun_mult = (sun_mult * 0.72).max(0.20);
        }
        if self.client_effects.has_night_vision() {
            sky_rgb = [
                sky_rgb[0].max(0.16),
                sky_rgb[1].max(0.22),
                sky_rgb[2].max(0.38),
            ];
            sun_mult = sun_mult.max(0.88);
        }
        let mut fog_dist = if self.hud_model.in_nether {
            camera.z_far.min(96.0) * 0.72
        } else if self.hud_model.in_end {
            camera.z_far.min(180.0) * 0.85
        } else {
            camera.z_far * 0.65
        };
        if self.hud_model.head_in_lava {
            sky_rgb = [0.64, 0.12, 0.02];
            fog_dist = 3.5;
        } else if self.hud_model.head_in_water {
            sky_rgb = [0.05, 0.20, 0.44];
            fog_dist = 24.0;
        } else if self.client_effects.has_blindness_or_darkness() {
            sky_rgb = [0.02, 0.02, 0.04];
            fog_dist = 8.0;
        }

        self.queue.write_buffer(
            &self.camera_buf,
            0,
            bytemuck::bytes_of(&CameraUniformRaw {
                view_proj: vp.to_cols_array_2d(),
                camera_pos_fog: [
                    camera.position.x,
                    camera.position.y,
                    camera.position.z,
                    fog_dist,
                ],
                sky_fog_sun: [sky_rgb[0], sky_rgb[1], sky_rgb[2], sun_mult],
            }),
        );

        // Phase 39: Zero-alloc front-to-back frustum + conservative Hi-Z occlusion culling!
        self.opaque_sort_scratch.clear();
        for (idx, s) in self.section_slots.iter().enumerate() {
            if frustum.intersects_aabb(s.origin, s.origin + Vec3::splat(16.0)) {
                let d2 = (s.origin + Vec3::splat(8.0)).distance_squared(camera.position);
                self.opaque_sort_scratch.push((d2, idx));
            }
        }
        self.opaque_sort_scratch
            .sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

        self.hiz_pyramid.clear();
        self.visible_cmds.clear();
        let mut hiz_dirty = false;
        let mut occluded_count = 0usize;
        for &(_d2, idx) in &self.opaque_sort_scratch {
            let s = self.section_slots[idx];
            let min = s.origin;
            let max = s.origin + Vec3::splat(16.0);
            if hiz_dirty {
                self.hiz_pyramid.build_mips();
                hiz_dirty = false;
            }
            if self.visible_cmds.len() >= 4
                && self.hiz_pyramid.is_occluded(vp, camera.position, min, max)
            {
                occluded_count += 1;
                continue;
            }
            self.visible_cmds.push(s.cmd);
            // Seed Hi-Z strictly with mathematically guaranteed-solid horizontal slabs (zero false culling).
            if let Some((y_lo, y_hi)) = s.solid_y_range
                && y_hi > y_lo
            {
                let occ_min = Vec3::new(min.x, min.y + f32::from(y_lo), min.z);
                let occ_max = Vec3::new(max.x, min.y + f32::from(y_hi) + 1.0, max.z);
                self.hiz_pyramid.insert_occluder_aabb(vp, occ_min, occ_max);
                hiz_dirty = true;
            }
        }
        self.last_visible_sections = self.visible_cmds.len();
        self.last_occluded_sections = occluded_count;

        // Zero-alloc back-to-front translucent sort reusing `self.trans_sort_scratch`!
        self.trans_sort_scratch.clear();
        for s in &self.translucent_slots {
            if frustum.intersects_aabb(s.origin, s.origin + Vec3::splat(16.0)) {
                let d2 = (s.origin + Vec3::splat(8.0)).distance_squared(camera.position);
                self.trans_sort_scratch.push((d2, s.cmd));
            }
        }
        self.trans_sort_scratch
            .sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        self.visible_translucent_cmds.clear();
        for &(_, cmd) in &self.trans_sort_scratch {
            self.visible_translucent_cmds.push(cmd);
        }

        if self.supports_mdi && !self.visible_cmds.is_empty() {
            let cmd_bytes: &[u8] = bytemuck::cast_slice(&self.visible_cmds);
            if let Some(off) = self.staging_ring.write(cmd_bytes) {
                self.queue.write_buffer(
                    &self.indirect_buf,
                    0,
                    self.staging_ring.slice(off, cmd_bytes.len()),
                );
            } else {
                self.queue.write_buffer(&self.indirect_buf, 0, cmd_bytes);
            }
        }
        if self.supports_mdi && !self.visible_translucent_cmds.is_empty() {
            let cmd_bytes: &[u8] = bytemuck::cast_slice(&self.visible_translucent_cmds);
            if let Some(off) = self.staging_ring.write(cmd_bytes) {
                self.queue.write_buffer(
                    &self.translucent_indirect_buf,
                    0,
                    self.staging_ring.slice(off, cmd_bytes.len()),
                );
            } else {
                self.queue
                    .write_buffer(&self.translucent_indirect_buf, 0, cmd_bytes);
            }
        }

        let mut sky_index_count = 0u32;
        if !self.hud_model.in_nether
            && !self.hud_model.in_end
            && !self.hud_model.head_in_lava
            && !self.hud_model.head_in_water
            && !self.client_effects.has_blindness_or_darkness()
        {
            let (sverts, sinds) = build_overworld_sky_mesh(
                camera.position,
                camera.z_far,
                self.hud_model.day_time_ticks,
                self.particle_world.is_raining(),
            );
            let max_verts = 1024usize;
            if sverts.len() <= max_verts
                && sinds.len() <= self.sky_index_cap as usize
                && !sinds.is_empty()
            {
                self.queue
                    .write_buffer(&self.sky_vbo, 0, bytemuck::cast_slice(&sverts));
                self.queue
                    .write_buffer(&self.sky_ibo, 0, bytemuck::cast_slice(&sinds));
                sky_index_count = sinds.len() as u32;
            }
        }

        let frame = self.surface.get_current_texture()?;
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("voxel-frame-encoder"),
            });

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("voxel-3d-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(sky_rgb[0]),
                            g: f64::from(sky_rgb[1]),
                            b: f64::from(sky_rgb[2]),
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            if !self.visible_cmds.is_empty()
                && let (Some(vbo), Some(ibo)) = (&self.mega_vbo, &self.mega_ibo)
            {
                rpass.set_pipeline(&self.voxel_pipeline);
                rpass.set_bind_group(0, &self.voxel_global_bg, &[]);
                rpass.set_vertex_buffer(0, vbo.slice(..));
                rpass.set_index_buffer(ibo.slice(..), wgpu::IndexFormat::Uint32);

                if self.supports_mdi {
                    rpass.multi_draw_indexed_indirect(
                        &self.indirect_buf,
                        0,
                        self.visible_cmds.len() as u32,
                    );
                } else {
                    for cmd in &self.visible_cmds {
                        rpass.draw_indexed(
                            cmd.first_index..(cmd.first_index + cmd.index_count),
                            cmd.base_vertex,
                            cmd.first_instance..(cmd.first_instance + 1),
                        );
                    }
                }
            }

            if sky_index_count > 0 {
                rpass.set_pipeline(&self.sky_pipeline);
                rpass.set_bind_group(0, &self.entity_camera_bg, &[]);
                rpass.set_vertex_buffer(0, self.sky_vbo.slice(..));
                rpass.set_index_buffer(self.sky_ibo.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(0..sky_index_count, 0, 0..1);
            }

            if self.entity_index_count > 0
                && let (Some(vbo), Some(ibo)) = (&self.entity_vbo, &self.entity_ibo)
            {
                rpass.set_pipeline(&self.entity_pipeline);
                rpass.set_bind_group(0, &self.entity_camera_bg, &[]);
                rpass.set_vertex_buffer(0, vbo.slice(..));
                rpass.set_index_buffer(ibo.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(0..self.entity_index_count, 0, 0..1);
            }

            if self.glint_index_count > 0
                && let (Some(gvbo), Some(gibo)) = (&self.glint_vbo, &self.glint_ibo)
            {
                rpass.set_pipeline(&self.glint_pipeline);
                rpass.set_bind_group(0, &self.entity_camera_bg, &[]);
                rpass.set_bind_group(1, &self.glint_bg, &[]);
                rpass.set_vertex_buffer(0, gvbo.slice(..));
                rpass.set_index_buffer(gibo.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(0..self.glint_index_count, 0, 0..1);
            }

            if !self.skin_draws.is_empty() {
                rpass.set_pipeline(&self.skin_pipeline);
                rpass.set_bind_group(0, &self.entity_camera_bg, &[]);
                for draw in &self.skin_draws {
                    let skin_entry = self.player_skins.get(&draw.entity_id);
                    let skin_bg = skin_entry
                        .map(|s| &s.skin_bg)
                        .unwrap_or(&self.default_skin_bg);
                    rpass.set_bind_group(1, skin_bg, &[]);
                    rpass.set_vertex_buffer(0, draw.skin_vbo.slice(..));
                    rpass.set_index_buffer(draw.skin_ibo.slice(..), wgpu::IndexFormat::Uint32);
                    rpass.draw_indexed(0..draw.skin_index_count, 0, 0..1);
                    if let (Some(cape_bg), Some(cv), Some(ci)) = (
                        skin_entry.and_then(|s| s.cape_bg.as_ref()),
                        &draw.cape_vbo,
                        &draw.cape_ibo,
                    ) {
                        rpass.set_bind_group(1, cape_bg, &[]);
                        rpass.set_vertex_buffer(0, cv.slice(..));
                        rpass.set_index_buffer(ci.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(0..draw.cape_index_count, 0, 0..1);
                    }
                }
            }

            if !self.visible_translucent_cmds.is_empty()
                && let (Some(vbo), Some(ibo)) = (&self.translucent_vbo, &self.translucent_ibo)
            {
                rpass.set_pipeline(&self.translucent_pipeline);
                rpass.set_bind_group(0, &self.translucent_global_bg, &[]);
                rpass.set_vertex_buffer(0, vbo.slice(..));
                rpass.set_index_buffer(ibo.slice(..), wgpu::IndexFormat::Uint32);

                if self.supports_mdi {
                    rpass.multi_draw_indexed_indirect(
                        &self.translucent_indirect_buf,
                        0,
                        self.visible_translucent_cmds.len() as u32,
                    );
                } else {
                    for cmd in &self.visible_translucent_cmds {
                        rpass.draw_indexed(
                            cmd.first_index..(cmd.first_index + cmd.index_count),
                            cmd.base_vertex,
                            cmd.first_instance..(cmd.first_instance + 1),
                        );
                    }
                }
            }
        }

        let draw_gui_tex = self.gui_tex.nearest_count > 0 && self.gui_tex.nearest_vbo.is_some();
        let has_hud_any = (self.hud_vertex_count > 0 && self.hud_vbo.is_some())
            || (self.hud_mid_count > 0 && self.hud_mid_vbo.is_some())
            || (self.hud_fg_count > 0 && self.hud_fg_vbo.is_some())
            || (self.hud_top_count > 0 && self.hud_top_vbo.is_some())
            || (self.gui_tex.overlay_count > 0 && self.gui_tex.overlay_vbo.is_some())
            || (self.gui_tex.container_bg_count > 0 && self.gui_tex.container_bg_vbo.is_some())
            || (self.gui_tex.container_items_count > 0
                && self.gui_tex.container_items_vbo.is_some())
            || (self.gui_tex.carried_item_count > 0 && self.gui_tex.carried_item_vbo.is_some())
            || (self.gui_tex.pause_buttons_count > 0 && self.gui_tex.pause_buttons_vbo.is_some())
            || draw_gui_tex;
        if has_hud_any {
            let mut hpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hud-2d-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let draw_tex =
                |pass: &mut wgpu::RenderPass<'_>, vbo: &Option<wgpu::Buffer>, count: u32| {
                    if count > 0
                        && let Some(buf) = vbo
                    {
                        pass.set_pipeline(&self.gui_tex.nearest_pipeline);
                        pass.set_bind_group(0, &self.gui_tex.nearest_bg, &[]);
                        pass.set_vertex_buffer(0, buf.slice(..));
                        pass.draw(0..count, 0..1);
                    }
                };
            let draw_hud =
                |pass: &mut wgpu::RenderPass<'_>, vbo: &Option<wgpu::Buffer>, count: u32| {
                    if count > 0
                        && let Some(buf) = vbo
                    {
                        pass.set_pipeline(&self.hud_pipeline);
                        pass.set_vertex_buffer(0, buf.slice(..));
                        pass.draw(0..count, 0..1);
                    }
                };
            // Painter's order: HUD chrome -> hotbar items -> hotbar counts/chat/F3/container panels
            // -> container slot items -> container counts/glints/recipe book -> carried item
            // -> carried count/tooltips/death/pause scrim -> death/pause 9-slice buttons.
            let show_overlay_buttons = (self.hud_model.paused && self.hud_model.health > 0.0)
                || self.hud_model.health <= 0.0;
            draw_tex(
                &mut hpass,
                &self.gui_tex.nearest_vbo,
                self.gui_tex.nearest_count,
            );
            draw_hud(&mut hpass, &self.hud_vbo, self.hud_vertex_count);
            draw_tex(
                &mut hpass,
                &self.gui_tex.overlay_vbo,
                self.gui_tex.overlay_count,
            );
            if self.hud_model.container.open {
                draw_tex(
                    &mut hpass,
                    &self.gui_tex.container_bg_vbo,
                    self.gui_tex.container_bg_count,
                );
            }
            draw_hud(&mut hpass, &self.hud_mid_vbo, self.hud_mid_count);
            if self.hud_model.container.open {
                draw_tex(
                    &mut hpass,
                    &self.gui_tex.container_items_vbo,
                    self.gui_tex.container_items_count,
                );
            }
            draw_hud(&mut hpass, &self.hud_fg_vbo, self.hud_fg_count);
            if self.hud_model.container.open {
                draw_tex(
                    &mut hpass,
                    &self.gui_tex.carried_item_vbo,
                    self.gui_tex.carried_item_count,
                );
            }
            draw_hud(&mut hpass, &self.hud_top_vbo, self.hud_top_count);
            if show_overlay_buttons {
                draw_tex(
                    &mut hpass,
                    &self.gui_tex.pause_buttons_vbo,
                    self.gui_tex.pause_buttons_count,
                );
            }
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        Ok(())
    }

    pub fn set_vsync(&mut self, vsync: bool) {
        let mode = if vsync {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.surface.configure(&self.device, &self.config);
        }
    }

    pub fn rebuild_menu_ui(&mut self, menu: &MenuState) {
        let sw = self.config.width.max(1) as f32;
        let sh = self.config.height.max(1) as f32;
        self.gui_tex
            .rebuild_menu_overlay(&self.device, sw, sh, menu);
        let verts = build_menu_ui_vertices(sw, sh, menu);
        self.hud_mid_vbo = None;
        self.hud_mid_count = 0;
        self.hud_fg_vbo = None;
        self.hud_fg_count = 0;
        self.hud_top_vbo = None;
        self.hud_top_count = 0;
        self.hud_vertex_count = verts.len() as u32;
        if verts.is_empty() {
            self.hud_vbo = None;
        } else {
            self.hud_vbo = Some(self.device.create_buffer_init(
                &wgpu::util::BufferInitDescriptor {
                    label: Some("menu-2d-vbo"),
                    contents: bytemuck::cast_slice(&verts),
                    usage: wgpu::BufferUsages::VERTEX,
                },
            ));
        }
    }

    pub fn set_gui_textures(&mut self, gui: &RuntimeGuiTextures) {
        self.gui_tex = GuiTexRenderer::new(&self.device, &self.queue, self.config.format, gui);
        self.hud_model.has_real_hud_sprites = self.gui_tex.atlas.has_real_hud_sprites();
        self.hud_model.has_real_buttons = self.gui_tex.atlas.has_real_buttons();
        self.hud_model.has_real_font = self.gui_tex.atlas.has_font();
        self.hud_model.textured_items = self.gui_tex.atlas.known_item_ids();
    }

    pub fn set_menu_backdrop(
        &mut self,
        panorama: Option<&PanoramaCubemap>,
        dirt_tile: &[u8; TILE_BYTES],
    ) {
        let (pipe, ubuf, bg, has_pano) = build_menu_bg_resources(
            &self.device,
            &self.queue,
            self.config.format,
            panorama,
            dirt_tile,
        );
        self.menu_bg_pipeline = pipe;
        self.menu_bg_uniform_buf = ubuf;
        self.menu_bg_bind_group = bg;
        self.menu_has_panorama = has_pano;
    }

    pub fn render_menu_only(
        &mut self,
        menu: &MenuState,
    ) -> std::result::Result<(), wgpu::SurfaceError> {
        let sw = self.config.width.max(1) as f32;
        let sh = self.config.height.max(1) as f32;
        let mode = if menu.screen == AppScreen::Title {
            if self.menu_has_panorama { 0.0 } else { 1.0 }
        } else {
            2.0
        };
        let gui_scale = menu_gui_scale(sw, sh, menu.options.gui_scale);
        let (header_h, footer_y) = menu_band_bounds_px(sw, sh, menu);
        let uniform = MenuBgUniform {
            resolution_time_mode: [sw, sh, menu.anim_time, mode],
            extra: [gui_scale, header_h, footer_y, 0.0],
        };
        self.queue
            .write_buffer(&self.menu_bg_uniform_buf, 0, bytemuck::bytes_of(&uniform));

        let frame = self.surface.get_current_texture()?;
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("menu-frame-encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("menu-2d-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.06,
                            g: 0.09,
                            b: 0.16,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.menu_bg_pipeline);
            pass.set_bind_group(0, &self.menu_bg_bind_group, &[]);
            pass.draw(0..3, 0..1);
            if self.hud_vertex_count > 0
                && let Some(hud_vbo) = &self.hud_vbo
            {
                pass.set_pipeline(&self.hud_pipeline);
                pass.set_vertex_buffer(0, hud_vbo.slice(..));
                pass.draw(0..self.hud_vertex_count, 0..1);
            }
            if self.gui_tex.linear_count > 0
                && let Some(lvbo) = &self.gui_tex.linear_vbo
            {
                pass.set_pipeline(&self.gui_tex.linear_pipeline);
                pass.set_bind_group(0, &self.gui_tex.linear_bg, &[]);
                pass.set_vertex_buffer(0, lvbo.slice(..));
                pass.draw(0..self.gui_tex.linear_count, 0..1);
            }
            if self.gui_tex.nearest_count > 0
                && let Some(nvbo) = &self.gui_tex.nearest_vbo
            {
                pass.set_pipeline(&self.gui_tex.nearest_pipeline);
                pass.set_bind_group(0, &self.gui_tex.nearest_bg, &[]);
                pass.set_vertex_buffer(0, nvbo.slice(..));
                pass.draw(0..self.gui_tex.nearest_count, 0..1);
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        Ok(())
    }

    fn reset_world(
        &mut self,
        world_changed: bool,
        survival_physics: bool,
        in_nether: bool,
        in_end: bool,
    ) {
        if world_changed {
            self.upload_sections(&[]);
            self.hud_model.chunk_count = 0;
            self.particle_world = ParticleWorld::new();
            self.entities_cache.clear();
            self.remote_cracks.clear();
            self.rebuild_skin_draw_batches();
        }
        self.particle_world
            .set_nether_biome(in_nether.then_some(client_particles::NetherBiomeAmbient::Wastes));
        self.hud_model.in_nether = in_nether;
        self.hud_model.in_end = in_end;
        self.hud_model.portal_intensity = 0.0;
        self.target_block = None;
        self.local_crack = None;
        self.rebuild_entity_and_outline_buffers();
        self.hud_model.survival_physics = survival_physics;
        self.hud_model.mount_jump_charge = None;
        self.hud_model.mount_hint = None;
        self.hud_model.container.open = false;
        self.hud_model.container.carried = UiSlotDisplay::default();
        self.hud_model.container.recipe_book.ghost_slots.clear();
        self.hud_model.head_in_water = false;
        self.hud_model.head_in_lava = false;
    }

    pub fn apply_recipe_book_add(&mut self, entries: &[SceneRecipeBookEntry], replace: bool) {
        let rb = &mut self.hud_model.container.recipe_book;
        if replace {
            rb.entries.clear();
        }
        for e in entries {
            let disp = ui_slot_for_item(e.result_item_id, 1);
            rb.entries.push(RecipeBookEntryUi {
                id: e.id,
                category_id: e.category_id,
                result_item_id: e.result_item_id,
                result_label: disp.label,
                top_color: disp.top_color,
                side_color: disp.side_color,
                ingredients: e.ingredients.clone(),
                is_furnace: e.is_furnace,
                width: e.width,
                height: e.height,
            });
        }
    }

    pub fn enter_world_session(&mut self, payload: &EnterWorldPayload) {
        self.upload_sections(&payload.sections);
        self.hud_model.chunk_count = payload.initial_chunks;
        self.set_entities(payload.entities.clone());
        self.hud_model.health = payload.initial_health.0;
        self.hud_model.food = payload.initial_health.1;
        self.hud_model.day_time_ticks = payload.initial_day_time;
        self.hud_model.survival_physics = payload.initial_survival;
        self.hud_model.paused = false;
        self.hud_model.inventory_open = false;
        self.hud_model.chat_open = false;
        self.hud_model.container.open = false;
        self.hud_model.offhand_slot = UiSlotDisplay::default();
        self.hud_model.f3.server_label = payload.server_label.clone();
        self.update_experience(
            payload.initial_xp.0,
            payload.initial_xp.1,
            payload.initial_xp.2,
        );
        for (slot, &(item_id, count)) in payload.initial_inventory.iter().enumerate() {
            let dmg = payload
                .initial_inventory_damage
                .get(slot)
                .copied()
                .unwrap_or(0);
            if slot < self.hud_model.inventory_slots.len() {
                self.hud_model.inventory_slots[slot] =
                    ui_slot_for_item_damaged(item_id, count, dmg);
            } else if (36..40).contains(&slot) {
                self.update_armor_slot(slot - 36, item_id, count);
            } else if slot == 40 {
                self.hud_model.offhand_slot = ui_slot_for_item_damaged(item_id, count, dmg);
            }
        }
        self.rebuild_hud();
    }
}

pub struct WindowLaunchConfig {
    pub title: String,
    pub atlas: BlockTextureAtlas,
    pub camera: VoxelCamera,
    pub sections: Vec<WorldSectionMesh>,
    pub entities: Vec<RemoteEntityVisual>,
    pub initial_health: (f32, i32),
    pub initial_day_time: i64,
    pub initial_inventory: [(u32, u8); 40],
    pub initial_inventory_damage: [u16; 40],
    pub initial_xp: (f32, i32, i32),
    pub initial_recipes: Vec<SceneRecipeBookEntry>,
    pub initial_survival: bool,
    pub initial_chunks: usize,
    pub bridge: Option<LiveRenderBridge>,
    pub initial_screen: AppScreen,
    pub initial_options: ClientOptions,
    pub initial_servers: Vec<ServerListEntry>,
    pub initial_worlds: Vec<SingleplayerWorldEntry>,
    pub singleplayer_server_found: bool,
    pub server_label: String,
    pub menu_panorama: Option<PanoramaCubemap>,
    pub menu_dirt_tile: [u8; TILE_BYTES],
    pub menu_gui: RuntimeGuiTextures,
    pub has_client_jar: bool,
}

struct VoxelApp {
    cfg: Option<WindowLaunchConfig>,
    base_title: String,
    bridge: Option<LiveRenderBridge>,
    camera: VoxelCamera,
    window: Option<Arc<Window>>,
    renderer: Option<VoxelRenderer>,
    menu: MenuState,
    f3_open: bool,
    pressed_keys: HashSet<KeyCode>,
    lmb_held: bool,
    drag_button: Option<u8>,
    recipe_book_search_focused: bool,
    last_slot_click: Option<(Instant, usize)>,
    paused: bool,
    inventory_open: bool,
    chat_open: bool,
    cursor_locked: bool,
    survival_physics: bool,
    third_person: bool,
    swing_timer: f32,
    boss_bars: Vec<(Uuid, BossBarView)>,
    beacon_beams: Vec<([i32; 3], u8)>,
    last_frame: Instant,
    fps_timer: f32,
    fps_frames: u32,
}

fn keycode_to_mc_name(code: KeyCode) -> Option<&'static str> {
    Some(match code {
        KeyCode::KeyA => "key.keyboard.a",
        KeyCode::KeyB => "key.keyboard.b",
        KeyCode::KeyC => "key.keyboard.c",
        KeyCode::KeyD => "key.keyboard.d",
        KeyCode::KeyE => "key.keyboard.e",
        KeyCode::KeyF => "key.keyboard.f",
        KeyCode::KeyG => "key.keyboard.g",
        KeyCode::KeyH => "key.keyboard.h",
        KeyCode::KeyI => "key.keyboard.i",
        KeyCode::KeyJ => "key.keyboard.j",
        KeyCode::KeyK => "key.keyboard.k",
        KeyCode::KeyL => "key.keyboard.l",
        KeyCode::KeyM => "key.keyboard.m",
        KeyCode::KeyN => "key.keyboard.n",
        KeyCode::KeyO => "key.keyboard.o",
        KeyCode::KeyP => "key.keyboard.p",
        KeyCode::KeyQ => "key.keyboard.q",
        KeyCode::KeyR => "key.keyboard.r",
        KeyCode::KeyS => "key.keyboard.s",
        KeyCode::KeyT => "key.keyboard.t",
        KeyCode::KeyU => "key.keyboard.u",
        KeyCode::KeyV => "key.keyboard.v",
        KeyCode::KeyW => "key.keyboard.w",
        KeyCode::KeyX => "key.keyboard.x",
        KeyCode::KeyY => "key.keyboard.y",
        KeyCode::KeyZ => "key.keyboard.z",
        KeyCode::Space => "key.keyboard.space",
        KeyCode::ShiftLeft => "key.keyboard.left.shift",
        KeyCode::ShiftRight => "key.keyboard.right.shift",
        KeyCode::ControlLeft => "key.keyboard.left.control",
        KeyCode::ControlRight => "key.keyboard.right.control",
        KeyCode::AltLeft => "key.keyboard.left.alt",
        KeyCode::AltRight => "key.keyboard.right.alt",
        KeyCode::Tab => "key.keyboard.tab",
        KeyCode::F1 => "key.keyboard.f1",
        KeyCode::F2 => "key.keyboard.f2",
        KeyCode::F3 => "key.keyboard.f3",
        KeyCode::F4 => "key.keyboard.f4",
        KeyCode::F5 => "key.keyboard.f5",
        KeyCode::F6 => "key.keyboard.f6",
        KeyCode::F7 => "key.keyboard.f7",
        KeyCode::F8 => "key.keyboard.f8",
        KeyCode::F9 => "key.keyboard.f9",
        KeyCode::F10 => "key.keyboard.f10",
        KeyCode::F11 => "key.keyboard.f11",
        KeyCode::F12 => "key.keyboard.f12",
        _ => return None,
    })
}

fn mc_name_to_keycode(name: &str) -> Option<KeyCode> {
    Some(match name {
        "key.keyboard.a" => KeyCode::KeyA,
        "key.keyboard.b" => KeyCode::KeyB,
        "key.keyboard.c" => KeyCode::KeyC,
        "key.keyboard.d" => KeyCode::KeyD,
        "key.keyboard.e" => KeyCode::KeyE,
        "key.keyboard.f" => KeyCode::KeyF,
        "key.keyboard.g" => KeyCode::KeyG,
        "key.keyboard.h" => KeyCode::KeyH,
        "key.keyboard.i" => KeyCode::KeyI,
        "key.keyboard.j" => KeyCode::KeyJ,
        "key.keyboard.k" => KeyCode::KeyK,
        "key.keyboard.l" => KeyCode::KeyL,
        "key.keyboard.m" => KeyCode::KeyM,
        "key.keyboard.n" => KeyCode::KeyN,
        "key.keyboard.o" => KeyCode::KeyO,
        "key.keyboard.p" => KeyCode::KeyP,
        "key.keyboard.q" => KeyCode::KeyQ,
        "key.keyboard.r" => KeyCode::KeyR,
        "key.keyboard.s" => KeyCode::KeyS,
        "key.keyboard.t" => KeyCode::KeyT,
        "key.keyboard.u" => KeyCode::KeyU,
        "key.keyboard.v" => KeyCode::KeyV,
        "key.keyboard.w" => KeyCode::KeyW,
        "key.keyboard.x" => KeyCode::KeyX,
        "key.keyboard.y" => KeyCode::KeyY,
        "key.keyboard.z" => KeyCode::KeyZ,
        "key.keyboard.space" => KeyCode::Space,
        "key.keyboard.left.shift" => KeyCode::ShiftLeft,
        "key.keyboard.right.shift" => KeyCode::ShiftRight,
        "key.keyboard.left.control" => KeyCode::ControlLeft,
        "key.keyboard.right.control" => KeyCode::ControlRight,
        "key.keyboard.left.alt" => KeyCode::AltLeft,
        "key.keyboard.right.alt" => KeyCode::AltRight,
        "key.keyboard.tab" => KeyCode::Tab,
        "key.keyboard.f1" => KeyCode::F1,
        "key.keyboard.f2" => KeyCode::F2,
        "key.keyboard.f3" => KeyCode::F3,
        "key.keyboard.f4" => KeyCode::F4,
        "key.keyboard.f5" => KeyCode::F5,
        "key.keyboard.f6" => KeyCode::F6,
        "key.keyboard.f7" => KeyCode::F7,
        "key.keyboard.f8" => KeyCode::F8,
        "key.keyboard.f9" => KeyCode::F9,
        "key.keyboard.f10" => KeyCode::F10,
        "key.keyboard.f11" => KeyCode::F11,
        "key.keyboard.f12" => KeyCode::F12,
        _ => return None,
    })
}

impl VoxelApp {
    fn is_action_pressed(&self, action: KeyAction) -> bool {
        mc_name_to_keycode(self.menu.options.keybinds.get(action))
            .is_some_and(|kc| self.pressed_keys.contains(&kc))
    }

    fn matches_action(&self, code: KeyCode, action: KeyAction) -> bool {
        mc_name_to_keycode(self.menu.options.keybinds.get(action)) == Some(code)
    }

    fn apply_options_live(&mut self) {
        self.camera.fov_y_rad = self.menu.options.fov_deg.to_radians();
        if let Some(r) = &mut self.renderer {
            r.set_vsync(self.menu.options.vsync);
            r.hud_mut().f3.render_distance = self.menu.options.render_distance;
            r.hud_mut().f3.fov_deg = self.menu.options.fov_deg;
            r.hud_mut().f3.vsync = self.menu.options.vsync;
            r.hud_mut().f3.max_fps = self.menu.options.max_fps;
            r.hud_mut().f3.gui_scale = self.menu.options.gui_scale;
        }
    }

    fn trigger_server_pings(&mut self) {
        let mut req = Vec::with_capacity(self.menu.servers.len());
        for (idx, s) in self.menu.servers.iter_mut().enumerate() {
            s.ping = ServerPingState::Pinging;
            req.push((idx, s.address.clone()));
        }
        if let Some(b) = &self.bridge {
            let _ = b.action_tx.send(ClientWindowAction::PingServerList(req));
        }
    }

    fn handle_menu_action(&mut self, event_loop: &ActiveEventLoop, action: MenuHitAction) {
        let audio = &self.menu.options.audio;
        client_audio::menu_click(audio.master, audio.ui);
        self.menu.error_message.clear();
        self.menu.active_slider = None;
        match action {
            MenuHitAction::OpenSingleplayer | MenuHitAction::AcceptLocalTerms => {
                self.menu.local_terms_accepted = true;
                self.menu.screen = AppScreen::Singleplayer;
                if self.menu.selected_world.is_none() && !self.menu.worlds.is_empty() {
                    self.menu.selected_world = Some(0);
                }
            }
            MenuHitAction::OpenMultiplayer => {
                self.menu.screen = AppScreen::Multiplayer;
                if self.menu.selected_server.is_none() && !self.menu.servers.is_empty() {
                    self.menu.selected_server = Some(0);
                }
                self.trigger_server_pings();
            }
            MenuHitAction::OpenOptionsFromTitle => {
                self.menu.rebinding_action = None;
                self.menu.screen = AppScreen::Options {
                    return_to_game: false,
                    tab: OptionsTab::Video,
                };
            }
            MenuHitAction::QuitGame | MenuHitAction::PauseQuit => {
                event_loop.exit();
                return;
            }
            MenuHitAction::BackToTitle => {
                self.menu.screen = AppScreen::Title;
            }
            MenuHitAction::SelectWorld(idx) => {
                if idx < self.menu.worlds.len() {
                    self.menu.selected_world = Some(idx);
                }
            }
            MenuHitAction::PlaySelectedWorld => {
                if let Some(idx) = self.menu.selected_world
                    && let Some(world) = self.menu.worlds.get(idx).cloned()
                {
                    self.menu.status_message = "Loading world...".into();
                    self.menu.screen = AppScreen::Connecting;
                    if let Some(b) = &self.bridge {
                        let _ = b
                            .action_tx
                            .send(ClientWindowAction::LaunchSingleplayer { world });
                    }
                }
            }
            MenuHitAction::OpenCreateWorld => {
                self.menu.input_primary = "New World".into();
                self.menu.input_secondary.clear();
                self.menu.active_field = 0;
                self.menu.screen = AppScreen::CreateWorld;
            }
            MenuHitAction::DeleteSelectedWorld => {
                if let Some(idx) = self.menu.selected_world
                    && idx < self.menu.worlds.len()
                {
                    let removed = self.menu.worlds.remove(idx);
                    self.menu.selected_world = if self.menu.worlds.is_empty() {
                        None
                    } else {
                        Some(idx.min(self.menu.worlds.len() - 1))
                    };
                    if let Some(b) = &self.bridge {
                        let _ = b
                            .action_tx
                            .send(ClientWindowAction::DeleteSingleplayerWorld {
                                folder_name: removed.folder_name,
                            });
                    }
                }
            }
            MenuHitAction::FocusField(f) => {
                self.menu.active_field = f;
            }
            MenuHitAction::ToggleCreateGamemode => {
                self.menu.create_gamemode = 1 - self.menu.create_gamemode;
            }
            MenuHitAction::CycleCreateDifficulty => {
                self.menu.create_difficulty = (self.menu.create_difficulty + 1) % 4;
            }
            MenuHitAction::ConfirmCreateWorld => {
                let name = if self.menu.input_primary.trim().is_empty() {
                    "New World".to_string()
                } else {
                    self.menu.input_primary.trim().to_string()
                };
                let seed = self.menu.input_secondary.trim().to_string();
                let gamemode = self.menu.gamemode_str().to_string();
                let difficulty = self.menu.difficulty_str().to_string();
                self.menu.status_message = format!("CREATING & LAUNCHING '{}'...", name);
                self.menu.screen = AppScreen::Connecting;
                if let Some(b) = &self.bridge {
                    let _ = b.action_tx.send(ClientWindowAction::CreateAndLaunchWorld {
                        name,
                        seed,
                        gamemode,
                        difficulty,
                    });
                }
            }
            MenuHitAction::CancelCreateWorld => {
                self.menu.screen = AppScreen::Singleplayer;
            }
            MenuHitAction::SelectServer(idx) => {
                if idx < self.menu.servers.len() {
                    self.menu.selected_server = Some(idx);
                }
            }
            MenuHitAction::JoinSelectedServer => {
                if let Some(idx) = self.menu.selected_server
                    && let Some(srv) = self.menu.servers.get(idx)
                {
                    let address = srv.address.clone();
                    self.menu.status_message = format!("CONNECTING TO {address}...");
                    self.menu.screen = AppScreen::Connecting;
                    if let Some(b) = &self.bridge {
                        let _ = b
                            .action_tx
                            .send(ClientWindowAction::ConnectMultiplayer { address });
                    }
                }
            }
            MenuHitAction::OpenDirectConnect => {
                self.menu.input_primary = "127.0.0.1:25565".into();
                self.menu.active_field = 0;
                self.menu.screen = AppScreen::DirectConnect;
            }
            MenuHitAction::OpenAddServer => {
                self.menu.input_primary = "Minecraft Server".into();
                self.menu.input_secondary = "127.0.0.1:25565".into();
                self.menu.active_field = 0;
                self.menu.screen = AppScreen::AddServer { editing_idx: None };
            }
            MenuHitAction::OpenEditServer => {
                if let Some(idx) = self.menu.selected_server
                    && let Some(srv) = self.menu.servers.get(idx)
                {
                    self.menu.input_primary = srv.name.clone();
                    self.menu.input_secondary = srv.address.clone();
                    self.menu.active_field = 0;
                    self.menu.screen = AppScreen::AddServer {
                        editing_idx: Some(idx),
                    };
                }
            }
            MenuHitAction::DeleteSelectedServer => {
                if let Some(idx) = self.menu.selected_server
                    && idx < self.menu.servers.len()
                {
                    self.menu.servers.remove(idx);
                    self.menu.selected_server = if self.menu.servers.is_empty() {
                        None
                    } else {
                        Some(idx.min(self.menu.servers.len() - 1))
                    };
                    if let Some(b) = &self.bridge {
                        let _ = b.action_tx.send(ClientWindowAction::SaveServerList(
                            self.menu.servers.clone(),
                        ));
                    }
                }
            }
            MenuHitAction::RefreshServers => {
                self.trigger_server_pings();
            }
            MenuHitAction::ConfirmSaveServer => {
                let name = if self.menu.input_primary.trim().is_empty() {
                    "Minecraft Server".to_string()
                } else {
                    self.menu.input_primary.trim().to_string()
                };
                let addr = self.menu.input_secondary.trim().to_string();
                if addr.is_empty() {
                    self.menu.error_message = "SERVER ADDRESS CANNOT BE EMPTY".into();
                } else {
                    if let AppScreen::AddServer {
                        editing_idx: Some(idx),
                    } = self.menu.screen
                        && idx < self.menu.servers.len()
                    {
                        self.menu.servers[idx] = ServerListEntry::new(name, addr);
                        self.menu.selected_server = Some(idx);
                    } else {
                        self.menu.servers.push(ServerListEntry::new(name, addr));
                        self.menu.selected_server = Some(self.menu.servers.len() - 1);
                    }
                    if let Some(b) = &self.bridge {
                        let _ = b.action_tx.send(ClientWindowAction::SaveServerList(
                            self.menu.servers.clone(),
                        ));
                    }
                    self.menu.screen = AppScreen::Multiplayer;
                    self.trigger_server_pings();
                }
            }
            MenuHitAction::CancelAddServer | MenuHitAction::CancelDirectConnect => {
                self.menu.screen = AppScreen::Multiplayer;
            }
            MenuHitAction::ConfirmDirectConnect => {
                let address = self.menu.input_primary.trim().to_string();
                if address.is_empty() {
                    self.menu.error_message = "ENTER A SERVER ADDRESS".into();
                } else {
                    self.menu.status_message = format!("CONNECTING TO {address}...");
                    self.menu.screen = AppScreen::Connecting;
                    if let Some(b) = &self.bridge {
                        let _ = b
                            .action_tx
                            .send(ClientWindowAction::ConnectMultiplayer { address });
                    }
                }
            }
            MenuHitAction::SelectOptionsTab(tab) => {
                if let AppScreen::Options { return_to_game, .. } = self.menu.screen {
                    self.menu.rebinding_action = None;
                    self.menu.screen = AppScreen::Options {
                        return_to_game,
                        tab,
                    };
                }
            }
            MenuHitAction::AdjustRenderDistance(delta) => {
                let cur = i16::from(self.menu.options.render_distance) + i16::from(delta);
                self.menu.options.render_distance = cur.clamp(2, 16) as u8;
                self.apply_options_live();
            }
            MenuHitAction::AdjustFov(delta) => {
                self.menu.options.fov_deg =
                    (self.menu.options.fov_deg + f32::from(delta)).clamp(50.0, 110.0);
                self.apply_options_live();
            }
            MenuHitAction::CycleGuiScale => {
                self.menu.options.gui_scale = (self.menu.options.gui_scale + 1) % 5;
                self.apply_options_live();
            }
            MenuHitAction::ToggleVsync => {
                self.menu.options.vsync = !self.menu.options.vsync;
                self.apply_options_live();
            }
            MenuHitAction::CycleMaxFps => {
                self.menu.options.cycle_max_fps(true);
                self.apply_options_live();
            }
            MenuHitAction::AdjustAudioSlider(idx, delta) => {
                self.menu
                    .options
                    .audio
                    .adjust_slider(idx, f32::from(delta) * 0.10);
            }
            MenuHitAction::AdjustMouseSensitivity(delta) => {
                let next = self.menu.options.mouse_sensitivity + f32::from(delta) * 0.10;
                self.menu.options.mouse_sensitivity = (next * 20.0).round().clamp(2.0, 40.0) / 20.0;
            }
            MenuHitAction::StartRebindKey(key_action) => {
                self.menu.rebinding_action = Some(key_action);
            }
            MenuHitAction::ResetKeybinds => {
                self.menu.options.keybinds = client_ui::KeyBindings::default();
                self.menu.rebinding_action = None;
            }
            MenuHitAction::OptionsDone => {
                self.menu.rebinding_action = None;
                self.apply_options_live();
                if let Some(b) = &self.bridge {
                    let _ = b.action_tx.send(ClientWindowAction::SaveOptions(Box::new(
                        self.menu.options.clone(),
                    )));
                }
                let ret_game = matches!(
                    self.menu.screen,
                    AppScreen::Options {
                        return_to_game: true,
                        ..
                    }
                );
                if ret_game {
                    self.menu.screen = AppScreen::InGame;
                    self.paused = true;
                    if let Some(r) = &mut self.renderer {
                        r.hud_mut().paused = true;
                        r.rebuild_hud();
                    }
                } else {
                    self.menu.screen = AppScreen::Title;
                }
            }
            MenuHitAction::CancelConnecting => {
                if let Some(b) = &self.bridge {
                    let _ = b.action_tx.send(ClientWindowAction::DisconnectToMenu);
                }
                self.menu.screen = AppScreen::Title;
            }
            MenuHitAction::PauseResume => {
                self.paused = false;
                self.set_cursor_locked(true);
                if let Some(r) = &mut self.renderer {
                    r.hud_mut().paused = false;
                    r.rebuild_hud();
                }
            }
            MenuHitAction::PauseOptions => {
                self.menu.rebinding_action = None;
                self.menu.screen = AppScreen::Options {
                    return_to_game: true,
                    tab: OptionsTab::Video,
                };
            }
            MenuHitAction::PauseToggleMode => {
                self.survival_physics = !self.survival_physics;
                if let Some(r) = &mut self.renderer {
                    r.hud_mut().survival_physics = self.survival_physics;
                    r.rebuild_hud();
                }
            }
            MenuHitAction::PauseDisconnectToTitle => {
                self.paused = false;
                self.inventory_open = false;
                self.chat_open = false;
                self.set_cursor_locked(false);
                if let Some(b) = &self.bridge {
                    let _ = b.action_tx.send(ClientWindowAction::DisconnectToMenu);
                }
                self.menu.screen = AppScreen::Title;
            }
        }
        if self.menu.screen != AppScreen::InGame
            && let Some(r) = &mut self.renderer
        {
            r.rebuild_menu_ui(&self.menu);
        }
    }

    fn set_cursor_locked(&mut self, lock: bool) {
        if let Some(win) = &self.window {
            if lock {
                let grabbed = win.set_cursor_grab(CursorGrabMode::Locked).is_ok()
                    || win.set_cursor_grab(CursorGrabMode::Confined).is_ok();
                if grabbed {
                    win.set_cursor_visible(false);
                    self.cursor_locked = true;
                } else {
                    win.set_cursor_visible(true);
                    self.cursor_locked = false;
                }
            } else {
                let _ = win.set_cursor_grab(CursorGrabMode::None);
                win.set_cursor_visible(true);
                self.cursor_locked = false;
            }
        }
    }
}

impl ApplicationHandler for VoxelApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let Some(cfg) = self.cfg.take() else {
            return;
        };
        self.base_title = cfg.title;
        self.camera = cfg.camera;
        self.bridge = cfg.bridge;
        self.survival_physics = cfg.initial_survival;
        self.menu = MenuState {
            screen: cfg.initial_screen,
            options: cfg.initial_options,
            servers: cfg.initial_servers,
            selected_server: None,
            worlds: cfg.initial_worlds,
            selected_world: None,
            singleplayer_server_found: cfg.singleplayer_server_found,
            ..Default::default()
        };
        if !self.menu.servers.is_empty() {
            self.menu.selected_server = Some(0);
        }
        if !self.menu.worlds.is_empty() {
            self.menu.selected_world = Some(0);
        }
        let server_label = cfg.server_label;

        let attrs = Window::default_attributes()
            .with_title(self.base_title.clone())
            .with_inner_size(PhysicalSize::new(1280, 720));
        match event_loop.create_window(attrs) {
            Ok(win) => {
                let win = Arc::new(win);
                let size = win.inner_size();
                self.camera.aspect = size.width.max(1) as f32 / size.height.max(1) as f32;
                match pollster::block_on(VoxelRenderer::new(
                    Arc::clone(&win),
                    &cfg.atlas,
                    &cfg.sections,
                    &cfg.entities,
                    cfg.initial_health,
                    cfg.initial_day_time,
                    &cfg.initial_inventory,
                    &cfg.initial_inventory_damage,
                    cfg.initial_xp,
                    cfg.initial_survival,
                    cfg.initial_chunks,
                )) {
                    Ok(mut renderer) => {
                        renderer.set_menu_backdrop(cfg.menu_panorama.as_ref(), &cfg.menu_dirt_tile);
                        renderer.set_gui_textures(&cfg.menu_gui);
                        if !cfg.initial_recipes.is_empty() {
                            renderer.apply_recipe_book_add(&cfg.initial_recipes, true);
                        }
                        self.menu.has_real_logo = renderer.gui_tex.atlas.has_title_logo();
                        self.menu.has_real_buttons = renderer.gui_tex.atlas.has_real_buttons();
                        self.menu.has_real_sliders = renderer.gui_tex.atlas.has_real_sliders();
                        self.menu.has_real_font = renderer.gui_tex.atlas.has_font();
                        self.menu.has_real_ping = renderer.gui_tex.atlas.has_real_ping();
                        self.menu.has_client_jar = cfg.has_client_jar;
                        renderer.hud_mut().f3.server_label = server_label;
                        self.window = Some(win);
                        self.renderer = Some(renderer);
                        self.apply_options_live();
                        if self.menu.screen == AppScreen::InGame {
                            self.set_cursor_locked(true);
                            if let Some(r) = &mut self.renderer {
                                r.rebuild_hud();
                            }
                        } else {
                            self.set_cursor_locked(false);
                            if let Some(r) = &mut self.renderer {
                                r.rebuild_menu_ui(&self.menu);
                            }
                        }
                        self.last_frame = Instant::now();
                    }
                    Err(err) => {
                        tracing::error!(error = %err, "failed to initialize wgpu renderer");
                        event_loop.exit();
                    }
                }
            }
            Err(err) => {
                tracing::error!(error = %err, "failed to create window");
                event_loop.exit();
            }
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if self.menu.screen == AppScreen::InGame
            && !self.paused
            && !self.inventory_open
            && !self.chat_open
            && self.cursor_locked
            && let DeviceEvent::MouseMotion { delta: (dx, dy) } = event
        {
            let sens = self.menu.options.mouse_rad_per_px();
            self.camera.yaw_rad += (dx as f32) * sens;
            self.camera.pitch_rad = (self.camera.pitch_rad - (dy as f32) * sens).clamp(-1.54, 1.54);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    self.camera.aspect = size.width as f32 / size.height as f32;
                }
                if let Some(r) = &mut self.renderer {
                    r.resize(size);
                    if self.menu.screen != AppScreen::InGame {
                        r.rebuild_menu_ui(&self.menu);
                    } else {
                        r.rebuild_hud();
                    }
                }
            }
            WindowEvent::Focused(false) => {
                self.pressed_keys.clear();
                self.lmb_held = false;
                self.drag_button = None;
                if self.cursor_locked {
                    self.set_cursor_locked(false);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let cx = position.x as f32;
                let cy = position.y as f32;
                self.menu.cursor_px = [cx, cy];
                if self.menu.screen != AppScreen::InGame {
                    if let Some(active) = self.menu.active_slider
                        && let Some(r) = &self.renderer
                    {
                        let sw = r.config.width.max(1) as f32;
                        let sh = r.config.height.max(1) as f32;
                        let u = menu_gui_scale(sw, sh, self.menu.options.gui_scale);
                        if let Some(sl) = collect_menu_sliders(sw, sh, &self.menu)
                            .into_iter()
                            .find(|s| s.kind == active)
                        {
                            let ratio = slider_ratio_from_cursor(sl.rect, cx, u);
                            if apply_menu_slider(&mut self.menu, active, ratio) {
                                self.apply_options_live();
                            }
                        }
                    }
                    if let Some(r) = &mut self.renderer {
                        r.rebuild_menu_ui(&self.menu);
                    }
                    return;
                }
                if self
                    .renderer
                    .as_ref()
                    .is_some_and(|r| r.hud_model.health <= 0.0)
                {
                    if self.cursor_locked {
                        self.set_cursor_locked(false);
                    }
                    if let Some(r) = &mut self.renderer {
                        r.hud_mut().container.cursor_px = [cx, cy];
                        r.rebuild_hud();
                    }
                    return;
                }
                if self.paused
                    && let Some(r) = &mut self.renderer
                {
                    r.hud_mut().container.cursor_px = [cx, cy];
                    r.rebuild_hud();
                    return;
                }
                if let Some(r) = &mut self.renderer
                    && r.hud_model.container.open
                {
                    r.hud_model.container.cursor_px = [cx, cy];
                    let sw = r.config.width.max(1) as f32;
                    let sh = r.config.height.max(1) as f32;
                    let menu = r.hud_model.container.menu;
                    let rb_open = r.hud_model.container.recipe_book.open;
                    let hov =
                        hit_test_container_slot_with_recipe_book(sw, sh, menu, rb_open, [cx, cy]);
                    r.hud_model.container.hovered_slot = hov;
                    if let (Some(btn), Some(slot_idx)) = (self.drag_button, hov)
                        && let Some(bridge) = &self.bridge
                    {
                        let _ = bridge.action_tx.send(ClientWindowAction::ContainerClick {
                            container_id: r.hud_model.container.container_id,
                            state_id: r.hud_model.container.state_id,
                            slot_num: slot_idx as i16,
                            button_num: ((btn << 2) | 1) as i8,
                            mode: 5, // QUICK_CRAFT phase 1 (add slot)
                            carried: (
                                r.hud_model.container.carried.item_id,
                                r.hud_model.container.carried.count,
                            ),
                        });
                    }
                    r.rebuild_hud();
                } else if self.paused
                    && let Some(r) = &mut self.renderer
                {
                    r.hud_model.container.cursor_px = [cx, cy];
                    r.rebuild_hud();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let container_open = self
                    .renderer
                    .as_ref()
                    .is_some_and(|r| r.hud_model.container.open);
                if self.paused || self.inventory_open || container_open || self.chat_open {
                    return;
                }
                let step: isize = match delta {
                    MouseScrollDelta::LineDelta(_, y) => {
                        if y > 0.1 {
                            -1
                        } else if y < -0.1 {
                            1
                        } else {
                            0
                        }
                    }
                    MouseScrollDelta::PixelDelta(p) => {
                        if p.y > 4.0 {
                            -1
                        } else if p.y < -4.0 {
                            1
                        } else {
                            0
                        }
                    }
                };
                if step != 0
                    && let Some(r) = &mut self.renderer
                {
                    let cur = r.hud_mut().selected_slot as isize;
                    let next = (cur + step).rem_euclid(9) as usize;
                    r.set_selected_slot(next);
                    if let Some(b) = &self.bridge {
                        let _ = b
                            .action_tx
                            .send(ClientWindowAction::SelectHotbarSlot(next as u16));
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if self.menu.screen != AppScreen::InGame {
                    if state == ElementState::Released && button == MouseButton::Left {
                        if self.menu.active_slider.take().is_some()
                            && let Some(rr) = &mut self.renderer
                        {
                            rr.rebuild_menu_ui(&self.menu);
                        }
                        return;
                    }
                    if state == ElementState::Pressed
                        && button == MouseButton::Left
                        && let Some(r) = &self.renderer
                    {
                        let sw = r.config.width.max(1) as f32;
                        let sh = r.config.height.max(1) as f32;
                        if let Some((kind, ratio)) =
                            hit_test_menu_slider(sw, sh, &self.menu, self.menu.cursor_px)
                        {
                            self.menu.active_slider = Some(kind);
                            if apply_menu_slider(&mut self.menu, kind, ratio) {
                                self.apply_options_live();
                            }
                            if let Some(rr) = &mut self.renderer {
                                rr.rebuild_menu_ui(&self.menu);
                            }
                            return;
                        }
                        if let Some(action) = hit_test_menu(sw, sh, &self.menu, self.menu.cursor_px)
                        {
                            self.handle_menu_action(event_loop, action);
                        }
                    }
                    return;
                }
                if self
                    .renderer
                    .as_ref()
                    .is_some_and(|r| r.hud_model.health <= 0.0)
                {
                    if self.cursor_locked {
                        self.set_cursor_locked(false);
                    }
                    if state == ElementState::Pressed && button == MouseButton::Left {
                        let action = self.renderer.as_ref().and_then(|r| {
                            let sw = r.config.width.max(1) as f32;
                            let sh = r.config.height.max(1) as f32;
                            let cursor = r.hud_model.container.cursor_px;
                            hit_test_death_screen(sw, sh, cursor)
                        });
                        if let Some(action) = action {
                            match action {
                                DeathScreenAction::Respawn => {
                                    if let Some(b) = &self.bridge {
                                        let _ = b.action_tx.send(ClientWindowAction::Respawn);
                                    }
                                }
                                DeathScreenAction::TitleScreen => {
                                    self.handle_menu_action(
                                        event_loop,
                                        MenuHitAction::PauseDisconnectToTitle,
                                    );
                                }
                            }
                        }
                    }
                    return;
                }
                if self.paused {
                    if state == ElementState::Pressed
                        && button == MouseButton::Left
                        && let Some(r) = &self.renderer
                    {
                        let sw = r.config.width.max(1) as f32;
                        let sh = r.config.height.max(1) as f32;
                        if let Some(action) = hit_test_pause_menu(sw, sh, self.menu.cursor_px) {
                            self.handle_menu_action(event_loop, action);
                        }
                    }
                    return;
                }
                if let Some(r) = &mut self.renderer
                    && r.hud_model.container.open
                {
                    let cid = r.hud_model.container.container_id;
                    let sid = r.hud_model.container.state_id;
                    let carried = (
                        r.hud_model.container.carried.item_id,
                        r.hud_model.container.carried.count,
                    );
                    let sw = r.config.width.max(1) as f32;
                    let sh = r.config.height.max(1) as f32;
                    let cursor = r.hud_model.container.cursor_px;
                    let menu = r.hud_model.container.menu;
                    let rb_hit = if state == ElementState::Pressed {
                        hit_test_recipe_book(sw, sh, &r.hud_model.container, cursor)
                    } else {
                        None
                    };
                    if let Some(action) = rb_hit {
                        let shift_held = self.pressed_keys.contains(&KeyCode::ShiftLeft)
                            || self.pressed_keys.contains(&KeyCode::ShiftRight);
                        let book_type = match menu {
                            ContainerMenuKind::Furnace => 1,
                            ContainerMenuKind::BlastFurnace => 2,
                            ContainerMenuKind::Smoker => 3,
                            _ => 0,
                        };
                        self.recipe_book_search_focused =
                            matches!(action, RecipeBookHitAction::FocusSearch);
                        match action {
                            RecipeBookHitAction::ToggleOpen => {
                                r.hud_mut().container.recipe_book.open =
                                    !r.hud_model.container.recipe_book.open;
                                let is_open = r.hud_model.container.recipe_book.open;
                                let is_filt = r.hud_model.container.recipe_book.craftable_only;
                                if let Some(b) = &self.bridge {
                                    let _ = b.action_tx.send(
                                        ClientWindowAction::RecipeBookChangeSettings {
                                            book_type,
                                            is_open,
                                            is_filtering: is_filt,
                                        },
                                    );
                                }
                            }
                            RecipeBookHitAction::ToggleCraftable => {
                                r.hud_mut().container.recipe_book.craftable_only =
                                    !r.hud_model.container.recipe_book.craftable_only;
                                r.hud_mut().container.recipe_book.page = 0;
                                let is_open = r.hud_model.container.recipe_book.open;
                                let is_filt = r.hud_model.container.recipe_book.craftable_only;
                                if let Some(b) = &self.bridge {
                                    let _ = b.action_tx.send(
                                        ClientWindowAction::RecipeBookChangeSettings {
                                            book_type,
                                            is_open,
                                            is_filtering: is_filt,
                                        },
                                    );
                                }
                            }
                            RecipeBookHitAction::SelectTab(tab) => {
                                r.hud_mut().container.recipe_book.active_tab = tab;
                                r.hud_mut().container.recipe_book.page = 0;
                            }
                            RecipeBookHitAction::PrevPage => {
                                let p = r.hud_model.container.recipe_book.page;
                                r.hud_mut().container.recipe_book.page = p.saturating_sub(1);
                            }
                            RecipeBookHitAction::NextPage => {
                                r.hud_mut().container.recipe_book.page += 1;
                            }
                            RecipeBookHitAction::FocusSearch => {}
                            RecipeBookHitAction::ClickRecipe(recipe_id) => {
                                r.hud_mut().container.recipe_book.ghost_slots.clear();
                                if let Some(b) = &self.bridge {
                                    let _ = b.action_tx.send(ClientWindowAction::PlaceRecipe {
                                        container_id: cid,
                                        recipe_id,
                                        use_max: shift_held,
                                    });
                                }
                            }
                        }
                        r.rebuild_hud();
                        return;
                    }
                    if state == ElementState::Pressed {
                        self.recipe_book_search_focused = false;
                        if let Some(extra_hit) =
                            hit_test_container_extra(sw, sh, &r.hud_model.container, cursor)
                        {
                            match extra_hit {
                                ContainerExtraHit::EnchantButton(btn_idx) => {
                                    r.hud_mut().container.anvil_rename_focused = false;
                                    if let Some(b) = &self.bridge {
                                        let _ = b.action_tx.send(
                                            ClientWindowAction::ContainerButtonClick {
                                                container_id: cid,
                                                button_id: btn_idx as i32,
                                            },
                                        );
                                    }
                                    r.rebuild_hud();
                                    return;
                                }
                                ContainerExtraHit::AnvilRenameBox => {
                                    r.hud_mut().container.anvil_rename_focused = true;
                                    r.rebuild_hud();
                                    return;
                                }
                                ContainerExtraHit::BeaconPrimary(eff) => {
                                    r.hud_mut().container.beacon_sel_primary = Some(eff);
                                    r.rebuild_hud();
                                    return;
                                }
                                ContainerExtraHit::BeaconSecondary(eff) => {
                                    r.hud_mut().container.beacon_sel_secondary = Some(eff);
                                    r.rebuild_hud();
                                    return;
                                }
                                ContainerExtraHit::BeaconConfirm => {
                                    let p = r.hud_model.container.beacon_sel_primary;
                                    let s = r.hud_model.container.beacon_sel_secondary;
                                    if let Some(b) = &self.bridge {
                                        let _ = b.action_tx.send(ClientWindowAction::SetBeacon {
                                            primary: p,
                                            secondary: s,
                                        });
                                    }
                                    r.rebuild_hud();
                                    return;
                                }
                                ContainerExtraHit::BeaconCancel => {
                                    r.hud_mut().container.beacon_sel_primary = None;
                                    r.hud_mut().container.beacon_sel_secondary = None;
                                    r.rebuild_hud();
                                    return;
                                }
                                ContainerExtraHit::SelectTrade(idx) => {
                                    r.hud_mut().container.merchant_selected = Some(idx);
                                    if let Some(b) = &self.bridge {
                                        let _ = b.action_tx.send(ClientWindowAction::SelectTrade {
                                            slot_index: idx as i32,
                                        });
                                    }
                                    r.rebuild_hud();
                                    return;
                                }
                            }
                        } else if r.hud_model.container.anvil_rename_focused {
                            r.hud_mut().container.anvil_rename_focused = false;
                            r.rebuild_hud();
                        }
                    }
                    let inside_rb =
                        is_inside_recipe_book_panel(sw, sh, &r.hud_model.container, cursor);
                    let rb_open = r.hud_model.container.recipe_book.open;
                    let hov =
                        hit_test_container_slot_with_recipe_book(sw, sh, menu, rb_open, cursor);

                    if state == ElementState::Released {
                        if let Some(btn) = self.drag_button.take()
                            && let Some(bridge) = &self.bridge
                        {
                            let _ = bridge.action_tx.send(ClientWindowAction::ContainerClick {
                                container_id: cid,
                                state_id: sid,
                                slot_num: -999,
                                button_num: ((btn << 2) | 2) as i8,
                                mode: 5, // QUICK_CRAFT phase 2 (end)
                                carried,
                            });
                        }
                        if button == MouseButton::Left {
                            self.lmb_held = false;
                        }
                        return;
                    }

                    let shift_held = self.pressed_keys.contains(&KeyCode::ShiftLeft)
                        || self.pressed_keys.contains(&KeyCode::ShiftRight);
                    if let Some(bridge) = &self.bridge {
                        if let Some(slot_idx) = hov {
                            if shift_held {
                                let _ = bridge.action_tx.send(ClientWindowAction::ContainerClick {
                                    container_id: cid,
                                    state_id: sid,
                                    slot_num: slot_idx as i16,
                                    button_num: if button == MouseButton::Right { 1 } else { 0 },
                                    mode: 1, // QUICK_MOVE
                                    carried,
                                });
                            } else if button == MouseButton::Left
                                && carried.0 > 0
                                && self.last_slot_click.is_some_and(|(t, s)| {
                                    s == slot_idx && t.elapsed().as_millis() < 320
                                })
                            {
                                self.last_slot_click = None;
                                let _ = bridge.action_tx.send(ClientWindowAction::ContainerClick {
                                    container_id: cid,
                                    state_id: sid,
                                    slot_num: slot_idx as i16,
                                    button_num: 0,
                                    mode: 6, // PICKUP_ALL (double-click collect)
                                    carried,
                                });
                            } else {
                                if button == MouseButton::Left {
                                    self.last_slot_click = Some((Instant::now(), slot_idx));
                                }
                                let _ = bridge.action_tx.send(ClientWindowAction::ContainerClick {
                                    container_id: cid,
                                    state_id: sid,
                                    slot_num: slot_idx as i16,
                                    button_num: if button == MouseButton::Right { 1 } else { 0 },
                                    mode: 0, // PICKUP
                                    carried,
                                });
                            }
                        } else if !inside_rb
                            && !is_inside_container_panel_with_recipe_book(
                                sw, sh, menu, rb_open, cursor,
                            )
                            && carried.0 > 0
                        {
                            let _ = bridge.action_tx.send(ClientWindowAction::ContainerClick {
                                container_id: cid,
                                state_id: sid,
                                slot_num: -999,
                                button_num: if button == MouseButton::Right { 1 } else { 0 },
                                mode: 0, // drop carried outside window
                                carried,
                            });
                        }
                    }
                    return;
                }
                if state == ElementState::Released {
                    if button == MouseButton::Left {
                        self.lmb_held = false;
                    }
                    return;
                }
                if self.chat_open || self.inventory_open {
                    return;
                }
                if self.paused {
                    self.paused = false;
                    self.set_cursor_locked(true);
                    if let Some(r) = &mut self.renderer {
                        r.hud_mut().paused = false;
                        r.rebuild_hud();
                    }
                    return;
                }
                if !self.cursor_locked {
                    self.set_cursor_locked(true);
                }
                self.swing_timer = 1.0;
                if let Some(bridge) = &self.bridge {
                    let eye = [
                        f64::from(self.camera.position.x),
                        f64::from(self.camera.position.y),
                        f64::from(self.camera.position.z),
                    ];
                    let fwd = self.camera.forward();
                    let dir = [f64::from(fwd.x), f64::from(fwd.y), f64::from(fwd.z)];
                    match button {
                        MouseButton::Left => {
                            self.lmb_held = true;
                            let _ =
                                bridge
                                    .action_tx
                                    .send(ClientWindowAction::PrimaryAttackOrBreak {
                                        eye_pos: eye,
                                        look_dir: dir,
                                    });
                        }
                        MouseButton::Right => {
                            let _ = bridge.action_tx.send(ClientWindowAction::PlaceLook {
                                eye_pos: eye,
                                look_dir: dir,
                                yaw_deg: self.camera.yaw_rad.to_degrees(),
                                pitch_deg: self.camera.pitch_rad.to_degrees(),
                            });
                        }
                        _ => {}
                    }
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        text,
                        ..
                    },
                ..
            } => {
                if self.menu.screen != AppScreen::InGame {
                    if state == ElementState::Pressed {
                        if let Some(rebind) = self.menu.rebinding_action {
                            if code == KeyCode::Escape {
                                self.menu.rebinding_action = None;
                            } else if let Some(mc_key) = keycode_to_mc_name(code) {
                                self.menu.options.keybinds.set(rebind, mc_key.into());
                                self.menu.rebinding_action = None;
                            }
                            if let Some(r) = &mut self.renderer {
                                r.rebuild_menu_ui(&self.menu);
                            }
                            return;
                        }
                        let is_text_screen = matches!(
                            self.menu.screen,
                            AppScreen::CreateWorld
                                | AppScreen::AddServer { .. }
                                | AppScreen::DirectConnect
                        );
                        if is_text_screen {
                            match code {
                                KeyCode::Escape => match self.menu.screen {
                                    AppScreen::CreateWorld => {
                                        self.handle_menu_action(
                                            event_loop,
                                            MenuHitAction::CancelCreateWorld,
                                        );
                                    }
                                    AppScreen::AddServer { .. } => {
                                        self.handle_menu_action(
                                            event_loop,
                                            MenuHitAction::CancelAddServer,
                                        );
                                    }
                                    AppScreen::DirectConnect => {
                                        self.handle_menu_action(
                                            event_loop,
                                            MenuHitAction::CancelDirectConnect,
                                        );
                                    }
                                    _ => {}
                                },
                                KeyCode::Tab => {
                                    self.menu.active_field = 1 - self.menu.active_field;
                                    if let Some(r) = &mut self.renderer {
                                        r.rebuild_menu_ui(&self.menu);
                                    }
                                }
                                KeyCode::Enter | KeyCode::NumpadEnter => match self.menu.screen {
                                    AppScreen::CreateWorld => {
                                        self.handle_menu_action(
                                            event_loop,
                                            MenuHitAction::ConfirmCreateWorld,
                                        );
                                    }
                                    AppScreen::AddServer { .. } => {
                                        self.handle_menu_action(
                                            event_loop,
                                            MenuHitAction::ConfirmSaveServer,
                                        );
                                    }
                                    AppScreen::DirectConnect => {
                                        self.handle_menu_action(
                                            event_loop,
                                            MenuHitAction::ConfirmDirectConnect,
                                        );
                                    }
                                    _ => {}
                                },
                                KeyCode::Backspace => {
                                    let target = if self.menu.active_field == 0
                                        || self.menu.screen == AppScreen::DirectConnect
                                    {
                                        &mut self.menu.input_primary
                                    } else {
                                        &mut self.menu.input_secondary
                                    };
                                    target.pop();
                                    if let Some(r) = &mut self.renderer {
                                        r.rebuild_menu_ui(&self.menu);
                                    }
                                }
                                _ => {
                                    if let Some(txt) = text.as_deref() {
                                        let target = if self.menu.active_field == 0
                                            || self.menu.screen == AppScreen::DirectConnect
                                        {
                                            &mut self.menu.input_primary
                                        } else {
                                            &mut self.menu.input_secondary
                                        };
                                        let mut changed = false;
                                        for ch in txt.chars() {
                                            if ch.is_ascii()
                                                && !ch.is_ascii_control()
                                                && target.len() < 48
                                            {
                                                target.push(ch);
                                                changed = true;
                                            }
                                        }
                                        if changed && let Some(r) = &mut self.renderer {
                                            r.rebuild_menu_ui(&self.menu);
                                        }
                                    }
                                }
                            }
                            return;
                        }
                        if code == KeyCode::Escape {
                            match self.menu.screen {
                                AppScreen::Options { .. } => {
                                    self.handle_menu_action(event_loop, MenuHitAction::OptionsDone);
                                }
                                AppScreen::LocalTerms
                                | AppScreen::Singleplayer
                                | AppScreen::Multiplayer => {
                                    self.handle_menu_action(event_loop, MenuHitAction::BackToTitle);
                                }
                                AppScreen::Connecting => {
                                    self.handle_menu_action(
                                        event_loop,
                                        MenuHitAction::CancelConnecting,
                                    );
                                }
                                _ => {}
                            }
                        }
                    }
                    return;
                }
                if self.chat_open {
                    if state == ElementState::Pressed {
                        match code {
                            KeyCode::Escape => {
                                self.chat_open = false;
                                let should_lock = !self.paused
                                    && !self.inventory_open
                                    && self.renderer.as_ref().is_some_and(|r| {
                                        r.hud_model.health > 0.0 && !r.hud_model.container.open
                                    });
                                if should_lock {
                                    self.set_cursor_locked(true);
                                }
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().chat_open = false;
                                    r.hud_mut().chat_input.clear();
                                    r.hud_mut().tab_hint.clear();
                                    r.rebuild_hud();
                                }
                            }
                            KeyCode::Enter => {
                                let msg = self
                                    .renderer
                                    .as_mut()
                                    .map(|r| std::mem::take(&mut r.hud_mut().chat_input))
                                    .unwrap_or_default();
                                self.chat_open = false;
                                let should_lock = !self.paused
                                    && !self.inventory_open
                                    && self.renderer.as_ref().is_some_and(|r| {
                                        r.hud_model.health > 0.0 && !r.hud_model.container.open
                                    });
                                if should_lock {
                                    self.set_cursor_locked(true);
                                }
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().chat_open = false;
                                    r.hud_mut().tab_hint.clear();
                                    r.rebuild_hud();
                                }
                                let trimmed = msg.trim();
                                if !trimmed.is_empty()
                                    && let Some(b) = &self.bridge
                                {
                                    let capped: String = trimmed.chars().take(256).collect();
                                    let _ = b
                                        .action_tx
                                        .send(ClientWindowAction::SendChatOrCommand(capped));
                                }
                            }
                            KeyCode::Backspace => {
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().chat_input.pop();
                                    let cur = r.hud_mut().chat_input.clone();
                                    r.rebuild_hud();
                                    if cur.starts_with('/')
                                        && let Some(b) = &self.bridge
                                    {
                                        let _ = b
                                            .action_tx
                                            .send(ClientWindowAction::RequestTabComplete(cur));
                                    }
                                }
                            }
                            KeyCode::Tab => {
                                if let Some(r) = &mut self.renderer {
                                    let hint = r.hud_mut().tab_hint.clone();
                                    if !hint.is_empty() {
                                        let input = &mut r.hud_mut().chat_input;
                                        if let Some((prefix, _)) = input.rsplit_once(' ') {
                                            *input = format!("{prefix} {hint}");
                                        } else {
                                            *input = format!("/{hint} ");
                                        }
                                        r.hud_mut().tab_hint.clear();
                                        r.rebuild_hud();
                                    } else if r.hud_mut().chat_input.starts_with('/')
                                        && let Some(b) = &self.bridge
                                    {
                                        let _ = b.action_tx.send(
                                            ClientWindowAction::RequestTabComplete(
                                                r.hud_mut().chat_input.clone(),
                                            ),
                                        );
                                    }
                                }
                            }
                            _ => {
                                if let Some(txt) = text.as_deref()
                                    && let Some(r) = &mut self.renderer
                                {
                                    let mut changed = false;
                                    for ch in txt.chars() {
                                        if ch.is_ascii() && !ch.is_ascii_control() {
                                            r.hud_mut().chat_input.push(ch);
                                            changed = true;
                                        }
                                    }
                                    if changed {
                                        let cur = r.hud_mut().chat_input.clone();
                                        r.rebuild_hud();
                                        if cur.starts_with('/')
                                            && let Some(b) = &self.bridge
                                        {
                                            let _ = b
                                                .action_tx
                                                .send(ClientWindowAction::RequestTabComplete(cur));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    return;
                }

                if state == ElementState::Pressed {
                    if self.renderer.as_ref().is_some_and(|r| {
                        r.hud_model.container.open && r.hud_model.container.anvil_rename_focused
                    }) {
                        match code {
                            KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter => {
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().container.anvil_rename_focused = false;
                                    r.rebuild_hud();
                                }
                                return;
                            }
                            KeyCode::Backspace => {
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().container.anvil_rename_text.pop();
                                    let name = r.hud_model.container.anvil_rename_text.clone();
                                    r.rebuild_hud();
                                    if let Some(b) = &self.bridge {
                                        let _ = b
                                            .action_tx
                                            .send(ClientWindowAction::RenameItem { name });
                                    }
                                }
                                return;
                            }
                            _ => {
                                if let Some(txt) = text.as_deref() {
                                    let chars: String = txt
                                        .chars()
                                        .filter(|c| c.is_ascii_graphic() || *c == ' ')
                                        .collect();
                                    if !chars.is_empty()
                                        && let Some(r) = &mut self.renderer
                                    {
                                        let q = &mut r.hud_mut().container.anvil_rename_text;
                                        for ch in chars.chars() {
                                            if q.len() < 50 {
                                                q.push(ch);
                                            }
                                        }
                                        let name = q.clone();
                                        r.rebuild_hud();
                                        if let Some(b) = &self.bridge {
                                            let _ = b
                                                .action_tx
                                                .send(ClientWindowAction::RenameItem { name });
                                        }
                                        return;
                                    }
                                }
                            }
                        }
                    }
                    if self.recipe_book_search_focused
                        && self
                            .renderer
                            .as_ref()
                            .is_some_and(|r| r.hud_model.container.open)
                    {
                        match code {
                            KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter => {
                                self.recipe_book_search_focused = false;
                                return;
                            }
                            KeyCode::Backspace => {
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().container.recipe_book.search_query.pop();
                                    r.hud_mut().container.recipe_book.page = 0;
                                    r.rebuild_hud();
                                }
                                return;
                            }
                            _ => {
                                if let Some(txt) = text.as_deref() {
                                    let chars: String = txt
                                        .chars()
                                        .filter(|c| c.is_ascii_graphic() || *c == ' ')
                                        .collect();
                                    if !chars.is_empty()
                                        && let Some(r) = &mut self.renderer
                                    {
                                        let q = &mut r.hud_mut().container.recipe_book.search_query;
                                        if q.len() < 24 {
                                            q.push_str(&chars);
                                        }
                                        r.hud_mut().container.recipe_book.page = 0;
                                        r.rebuild_hud();
                                        return;
                                    }
                                }
                            }
                        }
                    }
                    match code {
                        KeyCode::Escape => {
                            let open_cid = self.renderer.as_ref().and_then(|r| {
                                r.hud_model
                                    .container
                                    .open
                                    .then_some(r.hud_model.container.container_id)
                            });
                            if let Some(cid) = open_cid {
                                self.drag_button = None;
                                if let Some(b) = &self.bridge {
                                    let _ =
                                        b.action_tx.send(ClientWindowAction::ContainerClose(cid));
                                }
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().container.open = false;
                                    r.hud_mut().container.carried = UiSlotDisplay::default();
                                    r.rebuild_hud();
                                }
                                self.set_cursor_locked(true);
                                return;
                            }
                            if self.inventory_open {
                                self.inventory_open = false;
                                self.set_cursor_locked(true);
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().inventory_open = false;
                                    r.rebuild_hud();
                                }
                                return;
                            }
                            self.paused = !self.paused;
                            self.set_cursor_locked(!self.paused);
                            if let Some(r) = &mut self.renderer {
                                r.hud_mut().paused = self.paused;
                                r.rebuild_hud();
                            }
                            return;
                        }
                        KeyCode::KeyE => {
                            self.paused = false;
                            let was_container_open = self
                                .renderer
                                .as_ref()
                                .is_some_and(|r| r.hud_model.container.open);
                            if was_container_open {
                                self.drag_button = None;
                                if let Some(r) = &mut self.renderer {
                                    let cid = r.hud_model.container.container_id;
                                    if let Some(b) = &self.bridge {
                                        let _ = b
                                            .action_tx
                                            .send(ClientWindowAction::ContainerClose(cid));
                                    }
                                    r.hud_mut().container.open = false;
                                    r.hud_mut().container.carried = UiSlotDisplay::default();
                                    r.rebuild_hud();
                                }
                                self.set_cursor_locked(true);
                                return;
                            }
                            if self
                                .renderer
                                .as_ref()
                                .is_some_and(|r| r.hud_model.mount_jump_charge.is_some())
                                && !self.paused
                                && !self.inventory_open
                                && !self.chat_open
                                && let Some(b) = &self.bridge
                            {
                                let _ = b.action_tx.send(ClientWindowAction::OpenMountInventory);
                                return;
                            }
                            self.inventory_open = !self.inventory_open;
                            self.set_cursor_locked(!self.inventory_open);
                            self.pressed_keys.clear();
                            if let Some(r) = &mut self.renderer {
                                r.hud_mut().paused = false;
                                r.hud_mut().inventory_open = self.inventory_open;
                                r.rebuild_hud();
                            }
                            return;
                        }
                        KeyCode::KeyL
                            if !self.paused && !self.inventory_open && !self.chat_open =>
                        {
                            if let Some(r) = &mut self.renderer {
                                r.hud_mut().advancements_open = !r.hud_model.advancements_open;
                                r.rebuild_hud();
                            }
                            return;
                        }
                        KeyCode::KeyT | KeyCode::Slash
                            if !self.paused
                                && !self.inventory_open
                                && !self
                                    .renderer
                                    .as_ref()
                                    .is_some_and(|r| r.hud_model.container.open) =>
                        {
                            self.chat_open = true;
                            self.set_cursor_locked(false);
                            self.pressed_keys.clear();
                            if let Some(r) = &mut self.renderer {
                                r.hud_mut().chat_open = true;
                                r.hud_mut().chat_input = if code == KeyCode::Slash {
                                    "/".into()
                                } else {
                                    String::new()
                                };
                                r.hud_mut().tab_hint.clear();
                                r.rebuild_hud();
                            }
                            return;
                        }
                        KeyCode::KeyQ if self.paused => {
                            event_loop.exit();
                            return;
                        }
                        KeyCode::KeyO if self.paused => {
                            self.handle_menu_action(event_loop, MenuHitAction::PauseOptions);
                            return;
                        }
                        KeyCode::KeyM if self.paused => {
                            self.handle_menu_action(
                                event_loop,
                                MenuHitAction::PauseDisconnectToTitle,
                            );
                            return;
                        }
                        KeyCode::KeyQ => {
                            if let Some(r) = &self.renderer
                                && r.hud_model.container.open
                                && let Some(hov) = r.hud_model.container.hovered_slot
                                && let Some(b) = &self.bridge
                            {
                                let ctrl = self.pressed_keys.contains(&KeyCode::ControlLeft)
                                    || self.pressed_keys.contains(&KeyCode::ControlRight);
                                let _ = b.action_tx.send(ClientWindowAction::ContainerClick {
                                    container_id: r.hud_model.container.container_id,
                                    state_id: r.hud_model.container.state_id,
                                    slot_num: hov as i16,
                                    button_num: if ctrl { 1 } else { 0 },
                                    mode: 4, // THROW
                                    carried: (
                                        r.hud_model.container.carried.item_id,
                                        r.hud_model.container.carried.count,
                                    ),
                                });
                                return;
                            }
                        }
                        KeyCode::KeyF => {
                            if let Some(b) = &self.bridge {
                                let _ = b.action_tx.send(ClientWindowAction::SwapOffhand);
                            }
                        }
                        KeyCode::F8 => {
                            self.survival_physics = !self.survival_physics;
                            if let Some(r) = &mut self.renderer {
                                r.hud_mut().survival_physics = self.survival_physics;
                                r.rebuild_hud();
                            }
                        }
                        KeyCode::F5 => {
                            self.third_person = !self.third_person;
                            if !self.third_person
                                && let Some(r) = &mut self.renderer
                            {
                                r.set_local_player_model(None);
                            }
                        }
                        KeyCode::KeyR => {
                            if self
                                .renderer
                                .as_ref()
                                .is_some_and(|r| r.hud_model.health <= 0.0)
                                && let Some(b) = &self.bridge
                            {
                                let _ = b.action_tx.send(ClientWindowAction::Respawn);
                            }
                        }
                        _ if self.matches_action(code, KeyAction::DebugScreen) => {
                            self.f3_open = !self.f3_open;
                            if let Some(r) = &mut self.renderer {
                                r.hud_mut().f3_open = self.f3_open;
                                r.rebuild_hud();
                            }
                        }
                        _ if self.matches_action(code, KeyAction::TogglePerspective) => {
                            self.third_person = !self.third_person;
                            if !self.third_person
                                && let Some(r) = &mut self.renderer
                            {
                                r.set_local_player_model(None);
                            }
                        }
                        _ => {}
                    }

                    let digit_key = match code {
                        KeyCode::Digit1 => Some(0usize),
                        KeyCode::Digit2 => Some(1),
                        KeyCode::Digit3 => Some(2),
                        KeyCode::Digit4 => Some(3),
                        KeyCode::Digit5 => Some(4),
                        KeyCode::Digit6 => Some(5),
                        KeyCode::Digit7 => Some(6),
                        KeyCode::Digit8 => Some(7),
                        KeyCode::Digit9 => Some(8),
                        _ => None,
                    };
                    if let Some(slot) = digit_key {
                        if let Some(r) = &self.renderer
                            && r.hud_model.container.open
                        {
                            if let Some(hov) = r.hud_model.container.hovered_slot
                                && let Some(b) = &self.bridge
                            {
                                let _ = b.action_tx.send(ClientWindowAction::ContainerClick {
                                    container_id: r.hud_model.container.container_id,
                                    state_id: r.hud_model.container.state_id,
                                    slot_num: hov as i16,
                                    button_num: slot as i8,
                                    mode: 2, // SWAP (hotbar 0..=8)
                                    carried: (
                                        r.hud_model.container.carried.item_id,
                                        r.hud_model.container.carried.count,
                                    ),
                                });
                            }
                        } else if self.inventory_open {
                            if let Some(&(recipe_key, _)) = QUICK_CRAFT_RECIPES.get(slot)
                                && let Some(b) = &self.bridge
                            {
                                let _ = b.action_tx.send(ClientWindowAction::SendChatOrCommand(
                                    format!("/craft {recipe_key}"),
                                ));
                            }
                        } else {
                            if let Some(r) = &mut self.renderer {
                                r.set_selected_slot(slot);
                            }
                            if let Some(b) = &self.bridge {
                                let _ = b
                                    .action_tx
                                    .send(ClientWindowAction::SelectHotbarSlot(slot as u16));
                            }
                        }
                    }
                }

                match state {
                    ElementState::Pressed => {
                        self.pressed_keys.insert(code);
                    }
                    ElementState::Released => {
                        self.pressed_keys.remove(&code);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().min(0.1);
                self.last_frame = now;

                let mut hud_dirty = false;
                let mut unlock_cursor = false;
                let mut lock_cursor = false;
                if let Some(bridge) = &self.bridge {
                    while let Ok(update) = bridge.scene_rx.try_recv() {
                        match update {
                            RenderSceneUpdate::ResetWorld {
                                world_changed,
                                survival_physics,
                                in_nether,
                                in_end,
                            } => {
                                self.survival_physics = survival_physics;
                                self.inventory_open = false;
                                self.recipe_book_search_focused = false;
                                if let Some(r) = &mut self.renderer {
                                    r.reset_world(
                                        world_changed,
                                        survival_physics,
                                        in_nether,
                                        in_end,
                                    );
                                }
                                lock_cursor = !self.paused && !self.chat_open;
                                hud_dirty = true;
                            }
                            RenderSceneUpdate::PortalIntensity(intensity) => {
                                if let Some(r) = &mut self.renderer {
                                    let clamped = intensity.clamp(0.0, 1.0);
                                    if (r.hud_model.portal_intensity - clamped).abs() > 0.01 {
                                        r.hud_mut().portal_intensity = clamped;
                                        if clamped > 0.15 {
                                            r.particle_world
                                                .spawn_portal_sparkles(self.camera.position, 2);
                                        }
                                        hud_dirty = true;
                                    }
                                }
                            }
                            RenderSceneUpdate::ReplaceSections {
                                sections,
                                chunk_count,
                            } => {
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().chunk_count = chunk_count;
                                    r.upload_sections(&sections);
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::Entities(list) => {
                                if let Some(r) = &mut self.renderer {
                                    r.set_entities(list);
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::TeleportCamera {
                                position,
                                yaw_rad,
                                pitch_rad,
                            } => {
                                self.camera.position = position;
                                self.camera.yaw_rad = yaw_rad;
                                self.camera.pitch_rad = pitch_rad;
                            }
                            RenderSceneUpdate::Vitals { health, food } => {
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().health = health;
                                    r.hud_mut().food = food;
                                    if health <= 0.0 {
                                        unlock_cursor = true;
                                    }
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::DayTime(dt_ticks) => {
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().day_time_ticks = dt_ticks;
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::InventorySlot { slot, item } => {
                                if let Some(r) = &mut self.renderer {
                                    if slot < r.hud_mut().inventory_slots.len() {
                                        r.hud_mut().inventory_slots[slot] =
                                            ui_slot_for_scene_item(&item);
                                        hud_dirty = true;
                                    } else if (36..40).contains(&slot) {
                                        r.update_armor_slot(slot - 36, item.item_id, item.count);
                                        hud_dirty = true;
                                    } else if slot == 40 {
                                        r.hud_mut().offhand_slot = ui_slot_for_scene_item(&item);
                                        hud_dirty = true;
                                    }
                                }
                            }
                            RenderSceneUpdate::OpenScreen {
                                container_id,
                                menu_type,
                                title,
                            } => {
                                if let Some(menu) = ContainerMenuKind::from_protocol_id(menu_type)
                                    && let Some(r) = &mut self.renderer
                                {
                                    self.paused = false;
                                    self.inventory_open = false;
                                    self.chat_open = false;
                                    self.pressed_keys.clear();
                                    let c = &mut r.hud_mut().container;
                                    c.open = true;
                                    c.container_id = container_id;
                                    c.state_id = 0;
                                    c.menu = menu;
                                    c.title = title;
                                    c.slots = vec![UiSlotDisplay::default(); menu.total_slots()];
                                    c.carried = UiSlotDisplay::default();
                                    c.furnace_data = [0, 0, 0, 60];
                                    c.brewing_data = [0, 0, 400, 20];
                                    c.enchant_costs = [0; 3];
                                    c.enchant_clue_ids = [-1; 3];
                                    c.enchant_clue_lvls = [-1; 3];
                                    c.anvil_cost = 0;
                                    c.anvil_rename_text.clear();
                                    c.anvil_rename_focused = false;
                                    c.hovered_slot = None;
                                    unlock_cursor = true;
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::OpenMountScreen {
                                container_id,
                                columns,
                                entity_id: _,
                            } => {
                                if let Some(r) = &mut self.renderer {
                                    self.paused = false;
                                    self.inventory_open = false;
                                    self.chat_open = false;
                                    self.pressed_keys.clear();
                                    let cols = columns.clamp(0, 5) as u8;
                                    let menu = ContainerMenuKind::Mount { columns: cols };
                                    let c = &mut r.hud_mut().container;
                                    c.open = true;
                                    c.container_id = container_id;
                                    c.state_id = 0;
                                    c.menu = menu;
                                    c.title = if cols > 0 {
                                        "DONKEY / MULE CHEST".to_owned()
                                    } else {
                                        "HORSE INVENTORY".to_owned()
                                    };
                                    c.slots = vec![UiSlotDisplay::default(); menu.total_slots()];
                                    c.carried = UiSlotDisplay::default();
                                    c.hovered_slot = None;
                                    unlock_cursor = true;
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::MountHud { jump_charge, hint } => {
                                if let Some(r) = &mut self.renderer {
                                    let hud = r.hud_mut();
                                    hud.mount_jump_charge = jump_charge;
                                    hud.mount_hint = hint;
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::ContainerContent {
                                container_id,
                                state_id,
                                items,
                                carried,
                            } => {
                                if let Some(r) = &mut self.renderer {
                                    let c = &mut r.hud_mut().container;
                                    if c.open && c.container_id == container_id {
                                        c.state_id = state_id;
                                        c.slots =
                                            items.iter().map(ui_slot_for_scene_item).collect();
                                        c.carried = ui_slot_for_scene_item(&carried);
                                        hud_dirty = true;
                                    }
                                }
                            }
                            RenderSceneUpdate::ContainerSlot {
                                container_id,
                                state_id,
                                slot,
                                item,
                            } => {
                                if let Some(r) = &mut self.renderer {
                                    let c = &mut r.hud_mut().container;
                                    if c.open && c.container_id == container_id {
                                        c.state_id = state_id;
                                        let disp = ui_slot_for_scene_item(&item);
                                        if slot == -1 {
                                            c.carried = disp;
                                        } else if let Some(dst) = c.slots.get_mut(slot as usize) {
                                            *dst = disp;
                                        }
                                        hud_dirty = true;
                                    }
                                }
                            }
                            RenderSceneUpdate::ContainerData {
                                container_id,
                                id,
                                value,
                            } => {
                                if let Some(r) = &mut self.renderer {
                                    let c = &mut r.hud_mut().container;
                                    if c.open && c.container_id == container_id {
                                        match c.menu {
                                            ContainerMenuKind::Enchantment => {
                                                match id {
                                                    0..=2 => c.enchant_costs[id as usize] = value,
                                                    4..=6 => {
                                                        c.enchant_clue_ids[(id - 4) as usize] =
                                                            value
                                                    }
                                                    7..=9 => {
                                                        c.enchant_clue_lvls[(id - 7) as usize] =
                                                            value
                                                    }
                                                    _ => {}
                                                }
                                                hud_dirty = true;
                                            }
                                            ContainerMenuKind::Anvil => {
                                                if id == 0 {
                                                    c.anvil_cost = value;
                                                    hud_dirty = true;
                                                }
                                            }
                                            ContainerMenuKind::BrewingStand => {
                                                if (0..4).contains(&id) {
                                                    c.brewing_data[id as usize] = value;
                                                    hud_dirty = true;
                                                }
                                            }
                                            ContainerMenuKind::Beacon => {
                                                if (0..3).contains(&id) {
                                                    c.beacon_data[id as usize] = value;
                                                    hud_dirty = true;
                                                }
                                            }
                                            _ => {
                                                if (0..4).contains(&id) {
                                                    c.furnace_data[id as usize] = value;
                                                    hud_dirty = true;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            RenderSceneUpdate::BeaconBeams(beams) => {
                                self.beacon_beams = beams.clone();
                                if let Some(r) = &mut self.renderer {
                                    r.beacon_beams_cache = beams;
                                    r.rebuild_entity_and_outline_buffers();
                                }
                            }
                            RenderSceneUpdate::BossEvent { uuid, op } => {
                                use solara_protocol::packets::BossEventOp;
                                match op {
                                    BossEventOp::Add {
                                        name,
                                        progress,
                                        color,
                                        overlay,
                                        ..
                                    } => {
                                        let view = BossBarView {
                                            title: name,
                                            progress,
                                            color: color.rgba(),
                                            notches: overlay.notches(),
                                        };
                                        if let Some(entry) =
                                            self.boss_bars.iter_mut().find(|(id, _)| *id == uuid)
                                        {
                                            entry.1 = view;
                                        } else {
                                            self.boss_bars.push((uuid, view));
                                        }
                                    }
                                    BossEventOp::Remove => {
                                        self.boss_bars.retain(|(id, _)| *id != uuid);
                                    }
                                    BossEventOp::UpdateProgress { progress } => {
                                        if let Some(entry) =
                                            self.boss_bars.iter_mut().find(|(id, _)| *id == uuid)
                                        {
                                            entry.1.progress = progress;
                                        }
                                    }
                                    BossEventOp::UpdateName { name } => {
                                        if let Some(entry) =
                                            self.boss_bars.iter_mut().find(|(id, _)| *id == uuid)
                                        {
                                            entry.1.title = name;
                                        }
                                    }
                                    BossEventOp::UpdateStyle { color, overlay } => {
                                        if let Some(entry) =
                                            self.boss_bars.iter_mut().find(|(id, _)| *id == uuid)
                                        {
                                            entry.1.color = color.rgba();
                                            entry.1.notches = overlay.notches();
                                        }
                                    }
                                    BossEventOp::UpdateProperties { .. } => {}
                                }
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().boss_bars =
                                        self.boss_bars.iter().map(|(_, v)| v.clone()).collect();
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::ContainerClosed(cid) => {
                                if let Some(r) = &mut self.renderer
                                    && r.hud_mut().container.open
                                    && r.hud_mut().container.container_id == cid
                                {
                                    r.hud_mut().container.open = false;
                                    r.hud_mut().container.carried = UiSlotDisplay::default();
                                    r.hud_mut().container.recipe_book.ghost_slots.clear();
                                    self.recipe_book_search_focused = false;
                                    lock_cursor = true;
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::RecipeBookSettings {
                                crafting_open,
                                crafting_filtering,
                                ..
                            } => {
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().container.recipe_book.open = crafting_open;
                                    r.hud_mut().container.recipe_book.craftable_only =
                                        crafting_filtering;
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::RecipeBookAdd { entries, replace } => {
                                if let Some(r) = &mut self.renderer {
                                    r.apply_recipe_book_add(&entries, replace);
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::RecipeBookRemove(ids) => {
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut()
                                        .container
                                        .recipe_book
                                        .entries
                                        .retain(|e| !ids.contains(&e.id));
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::PlaceGhostRecipe {
                                container_id,
                                ghost_slots,
                            } => {
                                if let Some(r) = &mut self.renderer
                                    && r.hud_model.container.container_id == container_id
                                {
                                    r.hud_mut().container.recipe_book.ghost_slots = ghost_slots
                                        .into_iter()
                                        .map(|(slot, id)| (slot, ui_slot_for_item(id, 1)))
                                        .collect();
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::LocalCrackOverlay(crack) => {
                                if let Some(r) = &mut self.renderer {
                                    r.set_local_crack(crack);
                                }
                            }
                            RenderSceneUpdate::RemoteCrackOverlay { breaker_id, crack } => {
                                if let Some(r) = &mut self.renderer {
                                    r.set_remote_crack(breaker_id, crack);
                                }
                            }
                            RenderSceneUpdate::SneakState(sneaking) => {
                                if let Some(r) = &mut self.renderer
                                    && r.hud_mut().sneaking != sneaking
                                {
                                    r.hud_mut().sneaking = sneaking;
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::ChatLine(line) => {
                                if let Some(r) = &mut self.renderer {
                                    let lines = &mut r.hud_mut().chat_lines;
                                    lines.push(line);
                                    if lines.len() > 16 {
                                        lines.remove(0);
                                    }
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::TabHint(hint) => {
                                if let Some(r) = &mut self.renderer {
                                    r.hud_mut().tab_hint = hint;
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::TargetBlock(tb) => {
                                if let Some(r) = &mut self.renderer {
                                    r.set_target_block(tb);
                                }
                            }
                            RenderSceneUpdate::BlockBreakParticles { pos, state_id } => {
                                if let Some(r) = &mut self.renderer {
                                    r.spawn_block_break_particles(pos, state_id);
                                }
                            }
                            RenderSceneUpdate::LoveHeartParticles(pos) => {
                                if let Some(r) = &mut self.renderer {
                                    r.spawn_love_hearts(pos);
                                }
                            }
                            RenderSceneUpdate::BoneMealParticles(pos) => {
                                if let Some(r) = &mut self.renderer {
                                    r.spawn_bonemeal_sparkles(pos);
                                }
                            }
                            RenderSceneUpdate::PotionSplashParticles { pos, rgba } => {
                                if let Some(r) = &mut self.renderer {
                                    r.spawn_potion_splash(pos, rgba);
                                }
                            }
                            RenderSceneUpdate::WeatherRain(raining) => {
                                if let Some(r) = &mut self.renderer {
                                    r.set_weather_rain(raining);
                                }
                            }
                            RenderSceneUpdate::Experience {
                                progress,
                                level,
                                total_xp,
                            } => {
                                if let Some(r) = &mut self.renderer {
                                    r.update_experience(progress, level, total_xp);
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::MobEffectUpdate {
                                effect_id,
                                amplifier,
                                duration_ticks,
                            } => {
                                if let Some(r) = &mut self.renderer {
                                    r.apply_mob_effect(effect_id, amplifier, duration_ticks);
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::MerchantOffers {
                                offers,
                                villager_level,
                                villager_xp,
                            } => {
                                if let Some(r) = &mut self.renderer {
                                    let c = &mut r.hud_mut().container;
                                    c.merchant_offers = offers;
                                    c.merchant_level = villager_level;
                                    c.merchant_xp = villager_xp;
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::MobEffectRemove(effect_id) => {
                                if let Some(r) = &mut self.renderer {
                                    r.remove_mob_effect(effect_id);
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::FluidEnv {
                                head_in_water,
                                head_in_lava,
                            } => {
                                if let Some(r) = &mut self.renderer
                                    && (r.hud_model.head_in_water != head_in_water
                                        || r.hud_model.head_in_lava != head_in_lava)
                                {
                                    r.hud_mut().head_in_water = head_in_water;
                                    r.hud_mut().head_in_lava = head_in_lava;
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::LocalFluidVitals {
                                on_fire,
                                air_supply,
                            } => {
                                if let Some(r) = &mut self.renderer
                                    && (r.hud_model.on_fire != on_fire
                                        || r.hud_model.air_supply != air_supply)
                                {
                                    r.hud_mut().on_fire = on_fire;
                                    r.hud_mut().air_supply = air_supply;
                                    hud_dirty = true;
                                }
                            }
                            RenderSceneUpdate::PlayerSkin {
                                entity_id,
                                model,
                                skin_rgba,
                                cape_rgba,
                            } => {
                                if let Some(r) = &mut self.renderer {
                                    r.set_player_skin(
                                        entity_id,
                                        model,
                                        &skin_rgba,
                                        cape_rgba.as_deref(),
                                    );
                                }
                            }
                            RenderSceneUpdate::MenuServerPing { index, ping } => {
                                if let Some(srv) = self.menu.servers.get_mut(index) {
                                    srv.ping = ping;
                                    if self.menu.screen == AppScreen::Multiplayer
                                        && let Some(r) = &mut self.renderer
                                    {
                                        r.rebuild_menu_ui(&self.menu);
                                    }
                                }
                            }
                            RenderSceneUpdate::MenuWorldsUpdated(worlds) => {
                                self.menu.worlds = worlds;
                                if self.menu.worlds.is_empty() {
                                    self.menu.selected_world = None;
                                } else if self
                                    .menu
                                    .selected_world
                                    .is_none_or(|i| i >= self.menu.worlds.len())
                                {
                                    self.menu.selected_world = Some(0);
                                }
                                if self.menu.screen == AppScreen::Singleplayer
                                    && let Some(r) = &mut self.renderer
                                {
                                    r.rebuild_menu_ui(&self.menu);
                                }
                            }
                            RenderSceneUpdate::MenuConnectionStatus(msg) => {
                                self.menu.status_message = msg;
                                self.menu.error_message.clear();
                                if self.menu.screen == AppScreen::Connecting
                                    && let Some(r) = &mut self.renderer
                                {
                                    r.rebuild_menu_ui(&self.menu);
                                }
                            }
                            RenderSceneUpdate::MenuConnectionError(err) => {
                                self.menu.error_message = err;
                                if self.menu.screen != AppScreen::InGame
                                    && let Some(r) = &mut self.renderer
                                {
                                    r.rebuild_menu_ui(&self.menu);
                                }
                            }
                            RenderSceneUpdate::EnterWorld(payload) => {
                                self.camera = payload.camera.clone();
                                if let Some(win) = &self.window {
                                    let s = win.inner_size();
                                    self.camera.aspect =
                                        s.width.max(1) as f32 / s.height.max(1) as f32;
                                }
                                self.survival_physics = payload.initial_survival;
                                self.paused = false;
                                self.inventory_open = false;
                                self.chat_open = false;
                                self.menu.screen = AppScreen::InGame;
                                self.menu.error_message.clear();
                                self.menu.status_message.clear();
                                self.camera.fov_y_rad = self.menu.options.fov_deg.to_radians();
                                if let Some(r) = &mut self.renderer {
                                    r.set_vsync(self.menu.options.vsync);
                                    r.hud_mut().f3.render_distance =
                                        self.menu.options.render_distance;
                                    r.hud_mut().f3.fov_deg = self.menu.options.fov_deg;
                                    r.hud_mut().f3.vsync = self.menu.options.vsync;
                                    r.hud_mut().f3.max_fps = self.menu.options.max_fps;
                                    r.hud_mut().f3.gui_scale = self.menu.options.gui_scale;
                                    r.enter_world_session(&payload);
                                }
                                lock_cursor = true;
                                hud_dirty = true;
                            }
                            RenderSceneUpdate::DisconnectedToMenu(reason) => {
                                self.paused = false;
                                self.inventory_open = false;
                                self.chat_open = false;
                                self.menu.screen = AppScreen::Title;
                                self.menu.error_message = reason;
                                unlock_cursor = true;
                                if let Some(r) = &mut self.renderer {
                                    r.rebuild_menu_ui(&self.menu);
                                }
                            }
                            RenderSceneUpdate::F3WorldInfo {
                                sky_light,
                                block_light,
                                biome_name,
                                targeted_block,
                                targeted_block_name,
                                targeted_block_props,
                            } => {
                                if let Some(r) = &mut self.renderer {
                                    let ambient = match biome_name.as_str() {
                                        "minecraft:cherry_grove" => {
                                            Some(client_particles::BiomeAmbient::CherryPetals)
                                        }
                                        "minecraft:pale_garden" => {
                                            Some(client_particles::BiomeAmbient::PaleLeaves)
                                        }
                                        "minecraft:dappled_forest" => {
                                            Some(client_particles::BiomeAmbient::AutumnLeaves)
                                        }
                                        "minecraft:lush_caves" => {
                                            Some(client_particles::BiomeAmbient::SporeBlossom)
                                        }
                                        "minecraft:sulfur_caves" => {
                                            Some(client_particles::BiomeAmbient::SulfurMist)
                                        }
                                        "minecraft:deep_dark" => {
                                            Some(client_particles::BiomeAmbient::SculkMotes)
                                        }
                                        "minecraft:swamp" | "minecraft:mangrove_swamp" => {
                                            Some(client_particles::BiomeAmbient::SwampFireflies)
                                        }
                                        "minecraft:desert"
                                        | "minecraft:badlands"
                                        | "minecraft:eroded_badlands"
                                        | "minecraft:wooded_badlands" => {
                                            Some(client_particles::BiomeAmbient::DesertDust)
                                        }
                                        "minecraft:snowy_plains"
                                        | "minecraft:snowy_taiga"
                                        | "minecraft:snowy_beach"
                                        | "minecraft:snowy_slopes"
                                        | "minecraft:frozen_peaks"
                                        | "minecraft:frozen_river"
                                        | "minecraft:frozen_ocean"
                                        | "minecraft:deep_frozen_ocean"
                                        | "minecraft:ice_spikes"
                                        | "minecraft:grove" => {
                                            Some(client_particles::BiomeAmbient::SnowFlakes)
                                        }
                                        "minecraft:nether_wastes" => {
                                            Some(client_particles::BiomeAmbient::Nether(
                                                client_particles::NetherBiomeAmbient::Wastes,
                                            ))
                                        }
                                        "minecraft:soul_sand_valley" => Some(
                                            client_particles::BiomeAmbient::Nether(
                                                client_particles::NetherBiomeAmbient::SoulSandValley,
                                            ),
                                        ),
                                        "minecraft:crimson_forest" => Some(
                                            client_particles::BiomeAmbient::Nether(
                                                client_particles::NetherBiomeAmbient::CrimsonForest,
                                            ),
                                        ),
                                        "minecraft:warped_forest" => Some(
                                            client_particles::BiomeAmbient::Nether(
                                                client_particles::NetherBiomeAmbient::WarpedForest,
                                            ),
                                        ),
                                        "minecraft:basalt_deltas" => Some(
                                            client_particles::BiomeAmbient::Nether(
                                                client_particles::NetherBiomeAmbient::BasaltDeltas,
                                            ),
                                        ),
                                        "minecraft:the_end"
                                        | "minecraft:end_highlands"
                                        | "minecraft:end_midlands"
                                        | "minecraft:end_barrens"
                                        | "minecraft:small_end_islands" => {
                                            Some(client_particles::BiomeAmbient::EndMotes)
                                        }
                                        _ => None,
                                    };
                                    r.particle_world.set_biome_ambient(ambient);
                                    let f3 = &mut r.hud_mut().f3;
                                    f3.sky_light = sky_light;
                                    f3.block_light = block_light;
                                    f3.biome_name = biome_name;
                                    f3.targeted_block = targeted_block;
                                    f3.targeted_block_name = targeted_block_name;
                                    f3.targeted_block_props = targeted_block_props;
                                    if self.f3_open {
                                        hud_dirty = true;
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(r) = &mut self.renderer
                    && r.hud_model.on_fire
                {
                    r.hud_mut().anim_phase += dt;
                    hud_dirty = true;
                }
                if unlock_cursor {
                    self.set_cursor_locked(false);
                } else if lock_cursor {
                    self.set_cursor_locked(true);
                }

                if self.swing_timer > 0.0 {
                    self.swing_timer = (self.swing_timer - dt * 4.5).max(0.0);
                    if let Some(r) = &mut self.renderer {
                        r.hud_mut().hand_swing = 1.0 - self.swing_timer;
                    }
                    hud_dirty = true;
                } else if let Some(r) = &mut self.renderer
                    && r.hud_mut().hand_swing > 0.0
                {
                    r.hud_mut().hand_swing = 0.0;
                    hud_dirty = true;
                }

                if self.menu.screen != AppScreen::InGame {
                    if unlock_cursor {
                        self.set_cursor_locked(false);
                    }
                    self.menu.anim_time += dt;
                    if let Some(r) = &mut self.renderer {
                        r.rebuild_menu_ui(&self.menu);
                        match r.render_menu_only(&self.menu) {
                            Ok(()) => {}
                            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                                if let Some(w) = &self.window {
                                    r.resize(w.inner_size());
                                }
                            }
                            Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                            Err(err) => tracing::warn!(?err, "wgpu menu surface error"),
                        }
                    }
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                    return;
                }

                let container_open = self
                    .renderer
                    .as_ref()
                    .is_some_and(|r| r.hud_model.container.open);
                if !self.paused && !self.inventory_open && !container_open && !self.chat_open {
                    let turn_speed = 2.0;
                    if self.pressed_keys.contains(&KeyCode::ArrowLeft) {
                        self.camera.yaw_rad -= turn_speed * dt;
                    }
                    if self.pressed_keys.contains(&KeyCode::ArrowRight) {
                        self.camera.yaw_rad += turn_speed * dt;
                    }
                    if self.pressed_keys.contains(&KeyCode::ArrowUp) {
                        self.camera.pitch_rad = (self.camera.pitch_rad + turn_speed * dt).min(1.54);
                    }
                    if self.pressed_keys.contains(&KeyCode::ArrowDown) {
                        self.camera.pitch_rad =
                            (self.camera.pitch_rad - turn_speed * dt).max(-1.54);
                    }

                    let sneak = self.survival_physics && self.is_action_pressed(KeyAction::Sneak);
                    let sprint = !sneak && self.is_action_pressed(KeyAction::Sprint);
                    let fwd_xz = self.camera.forward_xz();
                    let right_xz = self.camera.right_xz();
                    let mut move_xz = Vec3::ZERO;
                    let key_w = self.is_action_pressed(KeyAction::Forward);
                    let key_s = self.is_action_pressed(KeyAction::Back);
                    let key_a = self.is_action_pressed(KeyAction::Left);
                    let key_d = self.is_action_pressed(KeyAction::Right);
                    let key_jump = self.is_action_pressed(KeyAction::Jump);
                    if key_w {
                        move_xz += fwd_xz;
                    }
                    if key_s {
                        move_xz -= fwd_xz;
                    }
                    if key_d {
                        move_xz += right_xz;
                    }
                    if key_a {
                        move_xz -= right_xz;
                    }
                    if move_xz.length_squared() > 0.001 {
                        move_xz = move_xz.normalize();
                    }

                    if !self.survival_physics {
                        let fly_speed = if sprint { 28.0 } else { 12.0 };
                        let fwd_3d = self.camera.forward();
                        if key_w {
                            self.camera.position += fwd_3d * fly_speed * dt;
                        }
                        if key_s {
                            self.camera.position -= fwd_3d * fly_speed * dt;
                        }
                        if key_d {
                            self.camera.position += right_xz * fly_speed * dt;
                        }
                        if key_a {
                            self.camera.position -= right_xz * fly_speed * dt;
                        }
                        if key_jump {
                            self.camera.position.y += fly_speed * dt;
                        }
                        if self.pressed_keys.contains(&KeyCode::ShiftLeft) {
                            self.camera.position.y -= fly_speed * dt;
                        }
                    }

                    if self.lmb_held && self.swing_timer <= 0.05 {
                        self.swing_timer = 1.0;
                    }

                    if let Some(bridge) = &self.bridge {
                        let (spd_mult, sel_slot) = self.renderer.as_ref().map_or((1.0, 0), |r| {
                            (r.speed_multiplier(), r.hud_model.selected_slot)
                        });
                        let walk_spd = (if sprint { 5.612 } else { 4.317 }) * f64::from(spd_mult);
                        let fwd = self.camera.forward();
                        let mut input_flags = 0u8;
                        if key_w {
                            input_flags |= 0x01;
                        }
                        if key_s {
                            input_flags |= 0x02;
                        }
                        if key_a {
                            input_flags |= 0x04;
                        }
                        if key_d {
                            input_flags |= 0x08;
                        }
                        if key_jump {
                            input_flags |= 0x10;
                        }
                        if sneak {
                            input_flags |= 0x20;
                        }
                        if sprint && key_w {
                            input_flags |= 0x40;
                        }
                        let _ = bridge.action_tx.send(ClientWindowAction::TickCamera {
                            eye_pos: [
                                f64::from(self.camera.position.x),
                                f64::from(self.camera.position.y),
                                f64::from(self.camera.position.z),
                            ],
                            look_dir: [f64::from(fwd.x), f64::from(fwd.y), f64::from(fwd.z)],
                            wish_xz: [
                                f64::from(move_xz.x) * walk_spd,
                                f64::from(move_xz.z) * walk_spd,
                            ],
                            jump: key_jump,
                            sneak,
                            input_flags,
                            holding_attack: self.lmb_held,
                            selected_slot: sel_slot,
                            survival_physics: self.survival_physics,
                            yaw_deg: self.camera.yaw_rad.to_degrees(),
                            pitch_deg: self.camera.pitch_rad.to_degrees(),
                            dt: f64::from(dt),
                        });
                    }
                } else if self.lmb_held {
                    self.lmb_held = false;
                }

                self.fps_frames += 1;
                self.fps_timer += dt;
                if self.fps_timer >= 0.4 {
                    let fps = (self.fps_frames as f32 / self.fps_timer).round() as u32;
                    let ms = (self.fps_timer * 1000.0) / (self.fps_frames.max(1) as f32);
                    if let (Some(w), Some(r)) = (&self.window, &mut self.renderer) {
                        r.hud_mut().fps = fps;
                        r.hud_mut().frame_ms = ms;
                        r.hud_mut().camera_pos = self.camera.position.to_array();
                        hud_dirty = true;
                        let (vis, tot, ecnt, mdi) = r.draw_stats();
                        let mode = if mdi { "MDI" } else { "MegaBatch" };
                        w.set_title(&format!(
                            "{} | {} FPS ({:.2} ms) | {}: {}/{} secs | Entities: {}",
                            self.base_title, fps, ms, mode, vis, tot, ecnt
                        ));
                    }
                    self.fps_frames = 0;
                    self.fps_timer = 0.0;
                }

                if let Some(r) = &mut self.renderer
                    && r.step_effects(dt)
                {
                    hud_dirty = true;
                }

                if hud_dirty && let Some(r) = &mut self.renderer {
                    let (vis, tot, _, _) = r.draw_stats();
                    r.hud_mut().camera_pos = self.camera.position.to_array();
                    r.hud_mut().f3.yaw_deg = 90.0 - self.camera.yaw_rad.to_degrees();
                    r.hud_mut().f3.pitch_deg = -self.camera.pitch_rad.to_degrees();
                    r.hud_mut().f3.rendered_sections = vis;
                    r.hud_mut().f3.total_sections = tot;
                    r.rebuild_hud();
                }

                if let Some(r) = &mut self.renderer {
                    r.step_particles(dt, self.camera.position);
                    let mut render_cam = self.camera.clone();
                    if self.third_person {
                        let is_sneaking = r.hud_model.sneaking;
                        let eye_off = if is_sneaking { 1.27 } else { 1.62 };
                        let feet = self.camera.position - Vec3::new(0.0, eye_off, 0.0);
                        r.set_local_player_model(Some(RemoteEntityVisual {
                            entity_id: -1,
                            entity_type: generated_entities::id::PLAYER,
                            feet_pos: feet,
                            yaw_deg: 90.0 - self.camera.yaw_rad.to_degrees(),
                            sneaking: is_sneaking,
                            ..Default::default()
                        }));
                        render_cam.position = self.camera.position - self.camera.forward() * 3.8
                            + Vec3::new(0.0, 0.35, 0.0);
                    }
                    match r.render(&render_cam) {
                        Ok(()) => {}
                        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                            if let Some(w) = &self.window {
                                r.resize(w.inner_size());
                            }
                        }
                        Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                        Err(err) => tracing::warn!(?err, "wgpu surface error"),
                    }
                }

                if !self.menu.options.vsync && self.menu.options.max_fps < 260 {
                    let target = std::time::Duration::from_secs_f64(
                        1.0 / f64::from(self.menu.options.max_fps),
                    );
                    let spent = self.last_frame.elapsed();
                    if spent < target {
                        std::thread::sleep(target - spent);
                    }
                }

                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }
}

/// Opens the native `winit` + `wgpu` 3D voxel window with FPS mouse-look, Survival HUD, and Pause Menu.
pub fn run_voxel_window(launch: WindowLaunchConfig) -> Result<()> {
    let event_loop = EventLoop::new().context("create winit event loop")?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = VoxelApp {
        cfg: Some(launch),
        base_title: String::new(),
        bridge: None,
        camera: VoxelCamera::default(),
        window: None,
        renderer: None,
        menu: MenuState::default(),
        f3_open: false,
        pressed_keys: HashSet::new(),
        lmb_held: false,
        drag_button: None,
        recipe_book_search_focused: false,
        last_slot_click: None,
        paused: false,
        inventory_open: false,
        chat_open: false,
        cursor_locked: false,
        survival_physics: true,
        third_person: false,
        swing_timer: 0.0,
        boss_bars: Vec::new(),
        beacon_beams: Vec::new(),
        last_frame: Instant::now(),
        fps_timer: 0.0,
        fps_frames: 0,
    };
    event_loop.run_app(&mut app).context("run winit event loop")
}

#[cfg(test)]
mod tests {
    use super::*;
    use client_world::ChunkSection;
    use client_world::mesh::mesh_section;

    #[test]
    fn frustum_culls_chunks_behind_camera_and_keeps_visible_chunks() {
        let cam = VoxelCamera {
            position: Vec3::ZERO,
            yaw_rad: 0.0,
            pitch_rad: 0.0,
            ..Default::default()
        };
        let frustum = Frustum::from_view_proj(cam.view_proj_matrix());

        assert!(frustum.intersects_aabb(Vec3::new(32.0, -8.0, -8.0), Vec3::new(48.0, 8.0, 8.0)));
        assert!(!frustum.intersects_aabb(Vec3::new(-48.0, -8.0, -8.0), Vec3::new(-32.0, 8.0, 8.0)));
    }

    #[test]
    fn mega_buffer_and_mob_outline_meshes_build_cleanly() {
        let mut s0 = ChunkSection::new_air();
        s0.set(1, 1, 1, generated_blocks::default_state::STONE);
        let packed = pack_mega_mesh_batch(&[WorldSectionMesh {
            origin: Vec3::new(32.0, 0.0, 0.0),
            mesh: mesh_section(&s0),
        }]);
        assert_eq!(packed.slots.len(), 1);

        let (verts, idx) = build_entities_and_outline_mesh(
            &[
                RemoteEntityVisual {
                    entity_id: 1,
                    entity_type: generated_entities::id::PIG,
                    feet_pos: Vec3::ZERO,
                    yaw_deg: 0.0,
                    sneaking: false,
                    ..Default::default()
                },
                RemoteEntityVisual {
                    entity_id: 2,
                    entity_type: generated_entities::id::ZOMBIE,
                    feet_pos: Vec3::new(2.0, 0.0, 0.0),
                    yaw_deg: 90.0,
                    sneaking: false,
                    ..Default::default()
                },
                RemoteEntityVisual {
                    entity_id: 3,
                    entity_type: generated_entities::id::CREEPER,
                    feet_pos: Vec3::new(4.0, 0.0, 0.0),
                    yaw_deg: 180.0,
                    sneaking: false,
                    ..Default::default()
                },
                RemoteEntityVisual {
                    entity_id: 4,
                    entity_type: generated_entities::id::SPIDER,
                    feet_pos: Vec3::new(6.0, 0.0, 0.0),
                    yaw_deg: 270.0,
                    sneaking: false,
                    ..Default::default()
                },
                RemoteEntityVisual {
                    entity_id: 5,
                    entity_type: generated_entities::id::OAK_BOAT,
                    feet_pos: Vec3::new(8.0, 0.0, 0.0),
                    paddle_left: true,
                    paddle_right: false,
                    ..Default::default()
                },
                RemoteEntityVisual {
                    entity_id: 6,
                    entity_type: generated_entities::id::MINECART,
                    feet_pos: Vec3::new(10.0, 0.0, 0.0),
                    ..Default::default()
                },
                RemoteEntityVisual {
                    entity_id: 7,
                    entity_type: generated_entities::id::HORSE,
                    feet_pos: Vec3::new(12.0, 0.0, 0.0),
                    horse_tamed: true,
                    has_saddle: true,
                    horse_armor_item: generated_items::id::DIAMOND_HORSE_ARMOR,
                    rope_target: Some(Vec3::new(14.0, 1.2, 0.0)),
                    ..Default::default()
                },
                RemoteEntityVisual {
                    entity_id: 8,
                    entity_type: generated_entities::id::FISHING_BOBBER,
                    feet_pos: Vec3::new(14.0, 0.0, 2.0),
                    fishing_biting: true,
                    rope_target: Some(Vec3::new(12.0, 1.4, 0.0)),
                    ..Default::default()
                },
            ],
            Some([4, -59, 4]),
        );
        assert!(verts.len() > 400);
        assert!(idx.len() > 600);

        let (_, crack0) = build_scene_entities_particles_and_outline_mesh_with_cracks(
            &[],
            Some(RemoteEntityVisual {
                entity_id: 99,
                entity_type: generated_entities::id::PLAYER,
                feet_pos: Vec3::ZERO,
                yaw_deg: 0.0,
                sneaking: true,
                ..Default::default()
            }),
            &[],
            None,
            &[BlockCrackVisual {
                pos: [4, -59, 4],
                stage: 0,
            }],
        );
        let (_, crack9) = build_scene_entities_particles_and_outline_mesh_with_cracks(
            &[],
            None,
            &[],
            None,
            &[BlockCrackVisual {
                pos: [4, -59, 4],
                stage: 9,
            }],
        );
        assert!(crack9.len() > crack0.len() * 2);

        // Phase 18: Baby mob scaling (< adult height), sheared sheep & 3D XP orbs
        let (adult_v, _) = build_entities_and_outline_mesh(
            &[RemoteEntityVisual {
                entity_id: 10,
                entity_type: generated_entities::id::SHEEP,
                feet_pos: Vec3::ZERO,
                ..Default::default()
            }],
            None,
        );
        let (baby_v, _) = build_entities_and_outline_mesh(
            &[RemoteEntityVisual {
                entity_id: 11,
                entity_type: generated_entities::id::SHEEP,
                feet_pos: Vec3::ZERO,
                is_baby: true,
                sheared: true,
                ..Default::default()
            }],
            None,
        );
        let adult_max_y = adult_v.iter().map(|v| v.pos[1]).fold(0.0f32, f32::max);
        let baby_max_y = baby_v.iter().map(|v| v.pos[1]).fold(0.0f32, f32::max);
        assert!(
            baby_max_y < adult_max_y * 0.85,
            "baby sheep must be smaller than adult"
        );

        let (orb_v, orb_i) = build_entities_and_outline_mesh(
            &[RemoteEntityVisual {
                entity_id: 12,
                entity_type: generated_entities::id::EXPERIENCE_ORB,
                feet_pos: Vec3::new(1.0, 64.0, 1.0),
                xp_value: 10,
                ..Default::default()
            }],
            None,
        );
        assert_eq!(orb_v.len(), 48); // inner core cube + outer halo cube
        assert_eq!(orb_i.len(), 72);

        // Phase 19: AreaEffectCloud, SplashPotion, and Tinted Tipped Arrow
        let (pot_v, _) = build_entities_and_outline_mesh(
            &[
                RemoteEntityVisual {
                    entity_id: 20,
                    entity_type: generated_entities::id::AREA_EFFECT_CLOUD,
                    feet_pos: Vec3::new(2.0, 64.0, 2.0),
                    cloud_radius: 3.0,
                    effect_color: Some([135, 163, 99, 255]),
                    ..Default::default()
                },
                RemoteEntityVisual {
                    entity_id: 21,
                    entity_type: generated_entities::id::SPLASH_POTION,
                    feet_pos: Vec3::new(3.0, 65.0, 3.0),
                    effect_color: Some([248, 36, 35, 255]),
                    ..Default::default()
                },
                RemoteEntityVisual {
                    entity_id: 22,
                    entity_type: generated_entities::id::ARROW,
                    feet_pos: Vec3::new(4.0, 65.0, 4.0),
                    effect_color: Some([51, 235, 255, 255]),
                    ..Default::default()
                },
            ],
            None,
        );
        assert!(pot_v.len() > 100);

        // Phase 23: Nether mob models, Wither boss, projectiles & Beacon beam
        let nether_ents = [
            generated_entities::id::BLAZE,
            generated_entities::id::GHAST,
            generated_entities::id::PIGLIN,
            generated_entities::id::HOGLIN,
            generated_entities::id::WITHER_SKELETON,
            generated_entities::id::WITHER,
            generated_entities::id::WITHER_SKULL,
            generated_entities::id::FIREBALL,
            generated_entities::id::SMALL_FIREBALL,
        ];
        let visuals: Vec<RemoteEntityVisual> = nether_ents
            .iter()
            .enumerate()
            .map(|(i, &et)| RemoteEntityVisual {
                entity_id: 100 + i as i32,
                entity_type: et,
                feet_pos: Vec3::new(i as f32 * 4.0, 64.0, 0.0),
                ..Default::default()
            })
            .collect();
        let (mut nv, mut ni) = build_entities_and_outline_mesh(&visuals, None);
        assert!(nv.len() > 500 && ni.len() == (nv.len() / 4) * 6);
        let before = ni.len();
        push_beacon_beam_mesh(&mut nv, &mut ni, [0, 64, 0], 128.0, [110, 232, 245, 255]);
        assert!(ni.len() > before);

        // Phase 24: Ender Dragon multi-part rig + death rays, End Crystal + healing beam, Enderman, Endermite, Eye of Ender & Dragon Fireball
        let end_visuals = [
            RemoteEntityVisual {
                entity_id: 200,
                entity_type: generated_entities::id::ENDER_DRAGON,
                feet_pos: Vec3::new(0.0, 90.0, 0.0),
                dragon_wing_phase: 1.1,
                dragon_death_progress: 0.6,
                ..Default::default()
            },
            RemoteEntityVisual {
                entity_id: 201,
                entity_type: generated_entities::id::END_CRYSTAL,
                feet_pos: Vec3::new(20.0, 82.0, 0.0),
                rope_target: Some(Vec3::new(0.0, 91.0, 0.0)),
                ..Default::default()
            },
            RemoteEntityVisual {
                entity_id: 202,
                entity_type: generated_entities::id::ENDERMAN,
                feet_pos: Vec3::new(5.0, 62.0, 5.0),
                ..Default::default()
            },
            RemoteEntityVisual {
                entity_id: 203,
                entity_type: generated_entities::id::ENDERMITE,
                feet_pos: Vec3::new(7.0, 62.0, 5.0),
                ..Default::default()
            },
            RemoteEntityVisual {
                entity_id: 204,
                entity_type: generated_entities::id::EYE_OF_ENDER,
                feet_pos: Vec3::new(0.0, 70.0, 10.0),
                ..Default::default()
            },
            RemoteEntityVisual {
                entity_id: 205,
                entity_type: generated_entities::id::DRAGON_FIREBALL,
                feet_pos: Vec3::new(-4.0, 72.0, 8.0),
                ..Default::default()
            },
        ];
        let (ev, ei) = build_entities_and_outline_mesh(&end_visuals, None);
        assert!(ev.len() > 800 && ei.len() == (ev.len() / 4) * 6);

        // Phase 25: Shulker animation, Shulker Bullet, Ender Pearl, Firework Rocket & Elytra wings
        let p25_visuals = [
            RemoteEntityVisual {
                entity_id: 210,
                entity_type: generated_entities::id::SHULKER,
                feet_pos: Vec3::new(0.0, 64.0, 0.0),
                shulker_peek: 0.9,
                ..Default::default()
            },
            RemoteEntityVisual {
                entity_id: 211,
                entity_type: generated_entities::id::SHULKER_BULLET,
                feet_pos: Vec3::new(2.0, 65.0, 0.0),
                ..Default::default()
            },
            RemoteEntityVisual {
                entity_id: 212,
                entity_type: generated_entities::id::ENDER_PEARL,
                feet_pos: Vec3::new(4.0, 65.0, 0.0),
                ..Default::default()
            },
            RemoteEntityVisual {
                entity_id: 213,
                entity_type: generated_entities::id::FIREWORK_ROCKET,
                feet_pos: Vec3::new(6.0, 65.0, 0.0),
                ..Default::default()
            },
            RemoteEntityVisual {
                entity_id: 214,
                entity_type: generated_entities::id::PLAYER,
                feet_pos: Vec3::new(8.0, 64.0, 0.0),
                wearing_elytra: true,
                is_gliding: true,
                ..Default::default()
            },
        ];
        let (pv, pi) = build_entities_and_outline_mesh(&p25_visuals, None);
        assert!(pv.len() > 200 && pi.len() == (pv.len() / 4) * 6);
    }

    #[test]
    fn sky_fog_and_sun_transition_is_continuous_and_bounded() {
        let (_, noon_sun) = compute_sky_fog_and_sun(6_000);
        let (midnight_rgb, midnight_sun) = compute_sky_fog_and_sun(18_000);
        let (dusk_rgb, _) = compute_sky_fog_and_sun(12_960);
        assert!(noon_sun > 0.95);
        assert!(midnight_sun < 0.25 && midnight_rgb[2] > midnight_rgb[0]);
        assert!(
            dusk_rgb[0] > dusk_rgb[2],
            "sunset must glow warm red/orange"
        );

        let mut prev = compute_sky_fog_and_sun(0);
        for tick in (50..=24_000).step_by(50) {
            let cur = compute_sky_fog_and_sun(tick);
            for ch in 0..3 {
                assert!(
                    (0.0..=1.0).contains(&cur.0[ch]),
                    "sky channel out of range at tick {tick}: {:?}",
                    cur.0
                );
                assert!(
                    (cur.0[ch] - prev.0[ch]).abs() < 0.08,
                    "abrupt sky discontinuity at tick {tick}: {prev:?} -> {cur:?}"
                );
            }
            assert!((0.1..=1.0).contains(&cur.1));
            prev = cur;
        }
    }

    #[test]
    fn overworld_sky_mesh_renders_sun_at_noon_stars_and_moon_at_night_and_clouds() {
        let cam = Vec3::new(0.0, 70.0, 0.0);
        let (noon_v, noon_i) = build_overworld_sky_mesh(cam, 512.0, 6_000, false);
        let (night_v, night_i) = build_overworld_sky_mesh(cam, 512.0, 18_000, false);
        assert_eq!(noon_i.len(), (noon_v.len() / 4) * 6);
        assert_eq!(night_i.len(), (night_v.len() / 4) * 6);
        assert!(
            night_v.len() > noon_v.len() + 100,
            "midnight sky should include stars in addition to moon and clouds"
        );
        // Sun sits near zenith (+Y) at noon; moon sits near zenith at midnight.
        assert!(
            noon_v
                .iter()
                .any(|v| v.color[0] == 255 && v.color[1] == 250 && v.pos[1] > 200.0)
        );
        assert!(
            night_v
                .iter()
                .any(|v| v.color[2] == 255 && v.color[0] == 228 && v.pos[1] > 200.0)
        );
        // Clouds sit flat at y = 192.0 and never exceed pre-allocated sky buffer capacity.
        assert!(noon_v.iter().any(|v| (v.pos[1] - 192.0).abs() < 0.01));
        assert!(noon_v.len() <= 1024 && noon_i.len() <= 1536);
        assert!(night_v.len() <= 1024 && night_i.len() <= 1536);

        // Low render distance: celestial geometry must remain strictly inside z_far.
        let (near_v, _) = build_overworld_sky_mesh(cam, 80.0, 6_000, false);
        let sun_verts: Vec<&EntityVertex> = near_v
            .iter()
            .filter(|v| v.color[0] == 255 && v.color[1] == 250)
            .collect();
        assert!(!sun_verts.is_empty());
        for v in sun_verts {
            assert!(
                Vec3::from_array(v.pos).distance(cam) < 80.0,
                "sun vertex clipped past z_far=80: {:?}",
                v.pos
            );
        }

        // Cloud pattern wraps seamlessly across CLOUD_PERIOD_TICKS (204_800) with a 0.03-block step.
        // Filter interior clouds (|x| <= 96) so the outer fade cutoff doesn't drop a single edge quad.
        let cloud_xs = |t: i64| {
            let (vs, _) = build_overworld_sky_mesh(cam, 512.0, t, false);
            let mut xs: Vec<(i32, i32)> = vs
                .iter()
                .filter(|v| (v.pos[1] - 192.0).abs() < 0.01 && v.pos[0].abs() < 90.0)
                .map(|v| {
                    (
                        (v.pos[0] * 100.0).round() as i32,
                        (v.pos[2] * 100.0).round() as i32,
                    )
                })
                .collect();
            xs.sort_unstable();
            xs
        };
        let before = cloud_xs(204_799);
        let after = cloud_xs(204_800);
        assert_eq!(before.len(), after.len());
        assert!(!before.is_empty());
        for (b, a) in before.iter().zip(after.iter()) {
            assert_eq!(b.1, a.1, "cloud Z shifted across wrap");
            assert_eq!(
                b.0 - a.0,
                3,
                "cloud X must step exactly 0.03 blocks across wrap"
            );
        }
    }
}
