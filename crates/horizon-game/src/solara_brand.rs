//! Centralized Solara-Rust branding and default vanilla-native menu style configuration.

use horizon_client::menu_style;

/// User-facing product name.
pub const PRODUCT_NAME: &str = "Solara-Rust";
/// Short tagline shown beneath the boot wordmark.
pub const TAGLINE: &str = "Solara-Rust · Native Client";
/// Brand cyan accent (`#3DD6F5`).
pub const ACCENT_CYAN: u32 = 0x3D_D6_F5;
/// Brand amber accent (`#FFB55A`).
pub const ACCENT_AMBER: u32 = 0xFF_B5_5A;

/// Install Solara-Rust's default vanilla-native menu look (`Surfaces::Vanilla`,
/// default vanilla Minecraft font via `fonts: None`, and neutral Minecraft greys).
/// Must be called once before the first window opens.
pub(crate) fn install_menu_look() {
    menu_style::install(menu_style::NEUTRAL);
}
