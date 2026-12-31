//! Splitscreen layout and Setup map primitives without window or engine state.
#![forbid(unsafe_code)]

mod draft;
pub mod split_layout;
pub mod split_map;
mod tiling;

/// Solara-Rust facade for splitscreen layout tiling and Setup map projection.
pub mod solara_splitscreen {
    pub use super::{split_layout, split_map};
}
