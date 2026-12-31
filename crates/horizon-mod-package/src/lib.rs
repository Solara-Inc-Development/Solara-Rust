//! Solara-Rust's mod files (`docs/modding/src/how-to/content-mods.md`): content mods (`.hmod`: blocks, items, data and
//! assets, no code), modpacks and, with `index`, the mod registry's index. Code mods are
//! native (docs/modding/src/how-to/native-mods.md).
pub mod content;
pub mod dependencies;
pub mod enabled;
pub mod game_identity;
#[cfg(all(
    feature = "runtime-process",
    any(target_os = "linux", target_os = "macos", windows)
))]
pub mod holder;
pub mod icon;
#[cfg(feature = "index")]
pub mod index;
pub mod install_lock;
pub mod internals;
#[cfg(all(windows, feature = "junction"))]
pub mod junction;
pub mod layouts;
#[cfg(all(
    feature = "runtime-process",
    any(target_os = "linux", target_os = "macos", windows)
))]
pub mod local_control;
#[cfg(feature = "runtime-process")]
pub mod locks;
pub mod manifest;
pub mod mixins_tool;
pub mod mod_list;
#[cfg(not(target_arch = "wasm32"))]
pub mod modpack;
#[cfg(feature = "runtime-process")]
pub mod output;
pub mod packages;
pub mod runtime;
#[cfg(feature = "runtime-process")]
pub mod runtime_leases;
#[cfg(feature = "scan")]
pub mod scan;
pub mod sdk;
pub mod selection;
pub mod skipped_data;

pub use content::Content;
pub use manifest::{Capability, Manifest, Package, find};
/// A build's surface (`surface.json`) and a mod's uses table: the SDK's records the fit test
/// compares.
#[cfg(feature = "prebuilt")]
pub use mod_surface;
/// The SDK's build-pinned data files and their common header.
pub use mod_surface::build_data;

/// Solara-Rust's mod packaging, manifest & registry index facade.
pub mod solara_mod_package {
    #[cfg(feature = "index")]
    pub use super::index;
    #[cfg(all(windows, feature = "junction"))]
    pub use super::junction;
    #[cfg(feature = "prebuilt")]
    pub use super::mod_surface;
    #[cfg(not(target_arch = "wasm32"))]
    pub use super::modpack;
    #[cfg(feature = "scan")]
    pub use super::scan;
    pub use super::{
        Capability, Content, Manifest, Package, build_data, content, dependencies, enabled, find,
        game_identity, icon, install_lock, internals, layouts, manifest, mixins_tool, mod_list,
        packages, runtime, sdk, selection, skipped_data,
    };
    #[cfg(all(
        feature = "runtime-process",
        any(target_os = "linux", target_os = "macos", windows)
    ))]
    pub use super::{holder, local_control};
    #[cfg(feature = "runtime-process")]
    pub use super::{locks, output, runtime_leases};
}
