//! PvP & HUD widget geometry, metric trackers, and screen-edge snapping layout.
#![forbid(unsafe_code)]

mod layout;
mod metrics;
pub mod pvp_hud;
mod widgets;

/// Solara-Rust facade for PvP & HUD widget utilities.
pub mod solara_pvp_hud {
    pub use super::pvp_hud;
}
