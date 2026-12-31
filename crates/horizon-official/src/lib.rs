//! The Solara-Rust game executable: the core engine (`horizon-game`) with Solara's branding
//! and links registered, and zero optional built-in addons or mods.
#![forbid(unsafe_code)]

use horizon_platform::mod_links;

/// The product chooses the built-in Mods screen entries' outside links.
static MOD_LINKS: [mod_links::Links; 2] = [
    mod_links::Links {
        id: "minecraft",
        license: None,
        homepage: Some(horizon_addresses::MINECRAFT_WEBSITE),
        issues: Some(horizon_addresses::MINECRAFT_ISSUES),
    },
    mod_links::Links {
        id: "horizon",
        license: Some(horizon_addresses::LICENSE),
        homepage: Some(horizon_addresses::WEBSITE),
        issues: Some(horizon_addresses::ISSUES),
    },
];

/// Registers Solara-Rust's branding and product links without bundled addons or extras.
pub fn register() {
    horizon_game::set_icon_png(horizon_theme::ICON_PNG);
    horizon_game::set_launcher_download(horizon_addresses::LAUNCHER_DOWNLOAD);
    horizon_game::give_menu_look();
    for result in MOD_LINKS.iter().map(mod_links::register) {
        if let Err(e) = result {
            log::warn!("Solara-Rust: link registration skipped: {e}");
        }
    }
}

/// Solara-Rust's product branding & link registration facade.
pub mod solara_official {
    pub use super::register;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_links_cover_minecraft_and_engine_with_https_urls() {
        assert_eq!(MOD_LINKS.len(), 2);
        assert_eq!(MOD_LINKS[0].id, "minecraft");
        assert_eq!(MOD_LINKS[1].id, "horizon");
        for link in &MOD_LINKS {
            if let Some(homepage) = link.homepage {
                assert!(homepage.starts_with("https://"), "{homepage}");
            }
            if let Some(issues) = link.issues {
                assert!(issues.starts_with("https://"), "{issues}");
            }
            if let Some(license) = link.license {
                assert!(license.starts_with("https://"), "{license}");
            }
        }
    }

    #[test]
    fn register_is_safe_and_idempotent() {
        register();
        register();
    }
}
