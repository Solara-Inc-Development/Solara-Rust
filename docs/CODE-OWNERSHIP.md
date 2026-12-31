# Solara-Rust Code Ownership Roadmap

This document tracks **actual code ownership** honestly across the `87` workspace crates (`~3.75M` LOC).

> **Important Legal & Engineering Reality:**
> - Earlier Phases 1–10 ([`SOLARA-10-PHASE-ROADMAP.md`](SOLARA-10-PHASE-ROADMAP.md)) added `solara_*` re-export facades, branding updates, and targeted fixes while leaving upstream Horizon (`LGPL-3.0-or-later`) implementations underneath.
> - **True independent ownership** requires replacing upstream modules from public specifications (or Solara's own `solara-rust-legacy` `v0.1.5` codebase, `~130K` LOC) rather than re-exporting or paraphrasing Horizon code.
> - Attribution and license notices (`LICENSE`, `LICENSES/`, `THIRD_PARTY_NOTICES.md`) **remain intact** under `LGPL-3.0-or-later`.

## Completed Solara-Original Assets & Modules

| Area | Files | Notes |
| --- | --- | --- |
| Brand marks & icons | `docs/media/brand/*`, `packaging/icons/*`, `crates/horizon-client/assets/horizon/textures/gui/mark.png` | Solara cyan→amber emblem + crisp 8×8 HUD pixel mark |
| Pre-resource bitmap font | `crates/horizon-theme/src/bitmap_font.rs` | Pure-Rust zero-dep 5×7 font for boot screen & Discord PNGs; removes all 14 bundled TTF fonts (`1.5 MB` saved) |
| Default menu look & branding | `crates/horizon-game/src/solara_brand.rs` | Centralizes `Solara-Rust` identity & installs `menu_style::NEUTRAL` (`Surfaces::Vanilla`, `fonts: None`) |
| 3D title edition banner | `tools/gen_title_edition.py`, `crates/horizon-client-render/src/title_edition/solara_rust_edition.obj` | Greedy-merged `SOLARA-RUST EDITION` mesh in classic vanilla stone-grey |
| Title screen splashes | `crates/horizon-client/src/solara_splashes.rs` | Original Solara-Rust yellow bouncing splash texts (resource-pack overrides preserved) |
| Server panel theme & social media | `crates/horizon-server/panel/panel.css`, `docs/media/readme/title-*.png`, `docs/media/brand/social/github-social-1280x640.png` | Solara deep-navy + cyan/amber aesthetic with system font stacks |
| Localization rebrand | `crates/horizon-client/assets/horizon/lang/*.json` | All 88 language files rebranded to `Solara-Rust` with placeholder parity preserved |
| Standalone legacy codebase (`v0.1.5`) | `/var/www/solara-minecraft/solara-rust-legacy` (tag `v0.1.5`) | `130,101` LOC original Solara-Rust client & server engine (available as a clean-room reference/source pool) |

## Wave 1 — Modular In-Tree Rewrites (5 Leaf Crates)

These 5 small leaf crates were decomposed and rewritten in-tree with `#![forbid(unsafe_code)]`, zero API breakage, and expanded edge-case tests.

> *Transparency note:* These were rewritten in the same workspace with visibility of the original public interfaces and test suites (not a blind two-room legal clean-room audit), so the repository remains under `LGPL-3.0-or-later` notices.

| Crate | Modules | Deps | Tests Passed |
| --- | --- | --- | --- |
| `horizon-java-properties` | `src/lib.rs`, `src/calendar.rs`, `src/escape.rs`, `src/reader.rs` | stdlib only | 9 unit + 2,000-case `round_trip.rs` |
| `horizon-controllers` | `src/lib.rs`, `src/pad_cursor.rs` | stdlib only | 2 unit (`origin()` + PNG header) |
| `horizon-test-macros` | `src/lib.rs` (preserves `build.rs`) | stdlib `proc_macro` | 6 doc-tests (default + `HORIZON_SKIP_DAILY_TESTS=1`) |
| `horizon-pregen-runner` | `src/lib.rs`, `src/format.rs`, `src/task.rs` | `horizon-hooks` | 5 unit (`total==0`/overshoot hardened) |
| `horizon-mcp` | `src/lib.rs`, `src/protocol.rs`, `src/transport.rs` | `serde_json` | 16 unit (both `2026-07-28` & `2025-06-18`) |

## Wave 2 — Modular In-Tree Rewrites (2 Leaf Crates)

| Crate | Modules | Deps | Tests Passed |
| --- | --- | --- | --- |
| `horizon-modrinth` | `src/lib.rs`, `src/url.rs`, `src/parse.rs` | `serde_json` | 8 unit |
| `horizon-splitscreen` | `src/lib.rs`, `src/tiling.rs`, `src/draft.rs`, `src/split_layout.rs`, `src/split_map.rs` | `winit` | 26 unit (`18` layout + `8` map) |

## Wave 3 — Modular In-Tree Rewrites (2 Leaf Crates)

| Crate | Modules | Deps | Tests Passed |
| --- | --- | --- | --- |
| `horizon-chat-filter` | `src/lib.rs`, `src/config.rs`, `src/filter.rs`, `src/guard.rs`, `src/log.rs`, `src/normalise.rs` | `horizon-server-files`, `serde`, `serde_json`, `toml` | 25 unit + `normalise_invariants.rs` |
| `horizon-pvp-hud` | `src/lib.rs`, `src/widgets.rs`, `src/metrics.rs`, `src/layout.rs`, `src/pvp_hud.rs` | `horizon-client-core` | 13 unit |

## Remaining Queue (78 Crates — Still Horizon-Derived Underneath)

1. **Wave 4 — Remaining Small Leaf & Platform Crates:** `horizon-game-discovery`, `horizon-narrator`, `horizon-hdr`, `horizon-perf-share`, `horizon-gamecontroller`, `horizon-official`, `horizon-game`.
2. **Wave 5 — Server Files, Protocol & Core Primitives (candidate reuse from `solara-rust-legacy` `v0.1.5`):** `horizon-server-files`, `horizon-command`, `horizon-chunk-codec`, `horizon-chunk-store`, `horizon-protocol`.
3. **Wave 6 — Worldgen, Gameplay, Simulation & Dedicated Server:** `horizon-world`, `horizon-gameplay`, `horizon-server`, `horizon-anticheat`, `horizon-antidupe`.
4. **Wave 7 — Renderer, Shaders, Modding Runtime & Client Monolith:** `horizon-client-render`, `horizon-shaders`, `horizon-mod-*`, `horizon-client` (`~1.90M` LOC — requires true multi-crate decomposition into `solara-entity`, `solara-client-net`, `solara-client-lan`, `solara-client-ui`, `solara-client-app`).
5. **Vanilla-First Default (`horizon-extras`):** Horizon's optional addons/extras (cosmetics, emotes, Play with Friends, Horizon Settings & Mods pages) are gated by the `horizon-extras` Cargo feature (see [`forking.md`](forking.md)). Removing `"horizon-extras"` from default builds yields a pure vanilla-look client (`--no-default-features --features audio,controllers`).
6. **Legal Clean-Room Option:** If the goal is dropping `LGPL-3.0-or-later` completely rather than maintaining a Solara fork, build from a fresh specification-only repository reusing `solara-rust-legacy` (`v0.1.5`) and verified spec docs without reading Horizon implementation files.
