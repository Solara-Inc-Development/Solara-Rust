//! Phase 37 Pure-Rust Plugin SDK v2: capability permissions, manifests, and multi-world API.

use std::collections::HashSet;
use uuid::Uuid;

pub const PLUGIN_SDK_V2_API_VERSION: u32 = 2;

/// Fine-grained capability permissions enforced for every Plugin SDK v2 & WASM plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluginPermission {
    ReadWorld,
    ModifyWorld,
    ChatBroadcast,
    CommandRegister,
    PlayerTeleport,
    MultiWorld,
    NetworkOutbound,
    FilesystemRead,
}

/// Capability grant set (deny-by-default).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PermissionSet {
    granted: HashSet<PluginPermission>,
}

impl PermissionSet {
    pub fn deny_all() -> Self {
        Self::default()
    }

    pub fn grant(&mut self, perm: PluginPermission) -> &mut Self {
        self.granted.insert(perm);
        self
    }

    pub fn has(&self, perm: PluginPermission) -> bool {
        self.granted.contains(&perm)
    }

    pub fn require(&self, perm: PluginPermission) -> Result<(), HostAccessError> {
        if self.has(perm) {
            Ok(())
        } else {
            Err(HostAccessError::PermissionDenied(perm))
        }
    }

    pub fn len(&self) -> usize {
        self.granted.len()
    }

    pub fn is_empty(&self) -> bool {
        self.granted.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostAccessError {
    PermissionDenied(PluginPermission),
    UnknownWorld(String),
    UnknownPlayer(Uuid),
    OutOfBounds,
}

/// Manifest describing a Plugin SDK v2 native or sandboxed WASM plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginManifestV2 {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api_version: u32,
    pub authors: Vec<String>,
    pub permissions: PermissionSet,
    pub wasm_fuel_limit: u64,
    pub wasm_max_memory_pages: u32,
}

impl PluginManifestV2 {
    pub fn sandboxed_default(id: &str, name: &str, version: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            version: version.to_string(),
            api_version: PLUGIN_SDK_V2_API_VERSION,
            authors: Vec::new(),
            permissions: PermissionSet::deny_all(),
            wasm_fuel_limit: 50_000,
            wasm_max_memory_pages: 4, // 256 KiB linear memory cap
        }
    }
}

/// Multi-world host interface exposed to Plugin SDK v2 plugins behind permission checks.
pub trait MultiWorldHost: Send + Sync {
    fn list_worlds(&self) -> Vec<String>;
    fn get_block(&self, world: &str, x: i32, y: i32, z: i32) -> Result<u32, HostAccessError>;
    fn set_block(
        &mut self,
        world: &str,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
    ) -> Result<(), HostAccessError>;
    fn broadcast(&mut self, world: &str, message: &str) -> Result<(), HostAccessError>;
    fn teleport_player(
        &mut self,
        player_uuid: Uuid,
        world: &str,
        x: f64,
        y: f64,
        z: f64,
    ) -> Result<(), HostAccessError>;
}

/// Permission-enforcing gateway wrapping a `MultiWorldHost` for one plugin.
pub struct PluginHostContext<'a> {
    permissions: &'a PermissionSet,
    host: &'a mut dyn MultiWorldHost,
}

const MAX_WORLD_ID_BYTES: usize = 256;
const MAX_BROADCAST_BYTES: usize = 4096;
const MAX_WORLD_COORD: i32 = 30_000_000;
const MAX_WORLD_COORD_F64: f64 = 30_000_000.0;
const MIN_WORLD_Y: i32 = -2048;
const MAX_WORLD_Y: i32 = 2048;

fn validate_world_id(world: &str) -> Result<(), HostAccessError> {
    if world.is_empty()
        || world.len() > MAX_WORLD_ID_BYTES
        || world.contains("..")
        || world.contains('\\')
        || world.contains('\0')
        || world.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(HostAccessError::UnknownWorld(world.to_string()));
    }
    Ok(())
}

fn validate_block_coords(x: i32, y: i32, z: i32) -> Result<(), HostAccessError> {
    if !(-MAX_WORLD_COORD..=MAX_WORLD_COORD).contains(&x)
        || !(MIN_WORLD_Y..=MAX_WORLD_Y).contains(&y)
        || !(-MAX_WORLD_COORD..=MAX_WORLD_COORD).contains(&z)
    {
        return Err(HostAccessError::OutOfBounds);
    }
    Ok(())
}

impl<'a> PluginHostContext<'a> {
    pub fn new(permissions: &'a PermissionSet, host: &'a mut dyn MultiWorldHost) -> Self {
        Self { permissions, host }
    }

    pub fn list_worlds(&self) -> Result<Vec<String>, HostAccessError> {
        self.permissions.require(PluginPermission::MultiWorld)?;
        Ok(self.host.list_worlds())
    }

    pub fn get_block(&self, world: &str, x: i32, y: i32, z: i32) -> Result<u32, HostAccessError> {
        self.permissions.require(PluginPermission::ReadWorld)?;
        if world != "minecraft:overworld" {
            self.permissions.require(PluginPermission::MultiWorld)?;
        }
        validate_world_id(world)?;
        validate_block_coords(x, y, z)?;
        self.host.get_block(world, x, y, z)
    }

    pub fn set_block(
        &mut self,
        world: &str,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
    ) -> Result<(), HostAccessError> {
        self.permissions.require(PluginPermission::ModifyWorld)?;
        if world != "minecraft:overworld" {
            self.permissions.require(PluginPermission::MultiWorld)?;
        }
        validate_world_id(world)?;
        validate_block_coords(x, y, z)?;
        self.host.set_block(world, x, y, z, state_id)
    }

    pub fn broadcast(&mut self, world: &str, message: &str) -> Result<(), HostAccessError> {
        self.permissions.require(PluginPermission::ChatBroadcast)?;
        if world != "minecraft:overworld" {
            self.permissions.require(PluginPermission::MultiWorld)?;
        }
        validate_world_id(world)?;
        if message.len() > MAX_BROADCAST_BYTES || message.contains('\0') {
            return Err(HostAccessError::OutOfBounds);
        }
        self.host.broadcast(world, message)
    }

    pub fn teleport_player(
        &mut self,
        player_uuid: Uuid,
        world: &str,
        x: f64,
        y: f64,
        z: f64,
    ) -> Result<(), HostAccessError> {
        self.permissions.require(PluginPermission::PlayerTeleport)?;
        if world != "minecraft:overworld" {
            self.permissions.require(PluginPermission::MultiWorld)?;
        }
        validate_world_id(world)?;
        if !x.is_finite()
            || !y.is_finite()
            || !z.is_finite()
            || x.abs() > MAX_WORLD_COORD_F64
            || z.abs() > MAX_WORLD_COORD_F64
            || !(f64::from(MIN_WORLD_Y)..=f64::from(MAX_WORLD_Y)).contains(&y)
        {
            return Err(HostAccessError::OutOfBounds);
        }
        self.host.teleport_player(player_uuid, world, x, y, z)
    }
}
