//! PvP & HUD's HUD widgets (`docs/pvp.md`): the lines each widget shows, their sizes, the
//! keystrokes' keys and the places widgets sit at.
//!
//! `horizon-client-render` re-exports this as `pvp_hud` while it still draws them.
#![forbid(unsafe_code)]

pub mod pvp_hud;

/// Solara-Rust's PvP & HUD widgets facade.
pub mod solara_pvp_hud {
    pub use super::pvp_hud;
}
