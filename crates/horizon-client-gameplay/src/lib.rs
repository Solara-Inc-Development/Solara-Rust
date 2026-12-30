//! Client-only gameplay: what vanilla's client jar adds to the logical side.
#![forbid(unsafe_code)]
extern crate horizon_client_lib as horizon_client;
pub mod boat_models;
pub mod entity_occlusion;
pub mod leads;
pub mod occlusion_culling;
pub mod particle_culling;
pub mod section_scene;
pub mod transient_blocks;

/// Solara-Rust's client-side gameplay facade (occlusion culling, leads, transient blocks).
pub mod solara_client_gameplay {
    pub use super::{
        boat_models, entity_occlusion, leads, occlusion_culling, particle_culling, section_scene,
        transient_blocks,
    };
}
