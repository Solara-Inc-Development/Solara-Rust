//! Resource decoding for the pinned Java Edition client.
#![forbid(unsafe_code)]

pub mod animation;
pub mod bake;
pub mod blockstate;
pub mod component_codec;
pub mod item_bake;
pub mod item_model;
mod json;
pub mod math;
pub mod model;
pub mod model_loaders;
pub mod obj;
pub mod palette;
pub mod resolve;
pub mod resource_source;
#[cfg(not(target_arch = "wasm32"))]
pub mod zip;

pub use json::DecodeError;

/// Solara-Rust's resource, model, blockstate, and pack-source decoding facade.
pub mod solara_assets {
    #[cfg(not(target_arch = "wasm32"))]
    pub use super::zip;
    pub use super::{
        DecodeError, animation, bake, blockstate, component_codec, item_bake, item_model, math,
        model, model_loaders, obj, palette, resolve, resource_source,
    };
}
