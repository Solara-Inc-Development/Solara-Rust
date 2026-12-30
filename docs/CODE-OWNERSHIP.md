# Solara-Rust Code Ownership Roadmap

This document tracks which modules are Solara-Rust original implementations and how remaining engine subsystems derived from upstream Horizon (`LGPL-3.0-or-later`) will be progressively replaced without breaking Minecraft: Java Edition `26.4.1` parity or UI behavior.

## Completed Solara-Owned Modules

| Area | Files | Notes |
| --- | --- | --- |
| Brand marks & icons | `docs/media/brand/*`, `packaging/icons/*`, `crates/horizon-client/assets/horizon/textures/gui/mark.png` | Solara cyan→amber emblem + crisp 8×8 HUD pixel mark |
| Pre-resource bitmap font | `crates/horizon-theme/src/bitmap_font.rs` | Pure-Rust zero-dep 5×7 font for boot screen & Discord PNGs; removes all 14 bundled TTF fonts (`1.5 MB` saved) |
| Default menu look & branding | `crates/horizon-game/src/solara_brand.rs` | Centralizes `Solara-Rust` identity & installs `menu_style::NEUTRAL` (`Surfaces::Vanilla`, `fonts: None`) |
| 3D title edition banner | `tools/gen_title_edition.py`, `crates/horizon-client-render/src/title_edition/solara_rust_edition.obj` | Clean-room greedy-merged `SOLARA-RUST EDITION` mesh in classic vanilla stone-grey |
| Title screen splashes | `crates/horizon-client/src/solara_splashes.rs` | Original Solara-Rust yellow bouncing splash texts (resource-pack overrides preserved) |
| Server panel theme & social media | `crates/horizon-server/panel/panel.css`, `docs/media/readme/title-*.png`, `docs/media/brand/social/github-social-1280x640.png` | Solara deep-navy + cyan/amber aesthetic with system font stacks |
| Localization rebrand | `crates/horizon-client/assets/horizon/lang/*.json` | All 88 language files rebranded to `Solara-Rust` with placeholder parity preserved |

## Progressive Replacement Queue (Parity-Preserved)

1. **UI / Presentation Layer:** Consolidate `settings_shell`, `mods_screen`, and `ui_theme` helpers into Solara-owned crates while keeping `Surfaces::Vanilla` regression tests green.
2. **Server Operations:** Replace `horizon-server/src/panel.rs` and `discord.rs` templates/routing with streamlined Solara server control modules.
3. **Theme Crate Cleanup:** Retire unused legacy Horizon launcher tokens (`glass.rs` / `night.rs`) once no external consumer references them.
4. **Core Engine Crates:** Replace subsystems incrementally behind existing differential parity tests so worldgen, networking, physics, and rendering stay 100% vanilla-accurate.

> Attribution & license notices (`LICENSE`, `LICENSES/`, `THIRD_PARTY_NOTICES.md`) remain intact under `LGPL-3.0-or-later`.
>
> See [`SOLARA-10-PHASE-ROADMAP.md`](SOLARA-10-PHASE-ROADMAP.md) for the complete 10-phase rewrite plan covering all `87` workspace crates (`3.75M` LOC).
