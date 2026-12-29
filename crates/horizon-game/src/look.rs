//! Default menu look for Solara-Rust: vanilla Minecraft surfaces, vanilla palette greys/chat
//! colours, and the player's own default resource-pack font (`fonts: None`).
use horizon_client::menu_style;

/// Install the vanilla-native menu look once, before the first window opens.
pub(crate) fn give_menus() {
    horizon_client::menu_style::install(menu_style::NEUTRAL);
}
