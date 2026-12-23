# Changelog — Solara-Rust

## Unreleased — Monorepo Unification (`Solara-Rust`)
- Unified client (`solara-client`, `10` crates) and server (`solara-server`, `12` crates) plus both codegen tools (`tools/client-codegen`, `tools/server-codegen`) into a single `24`-member Cargo workspace (`GPL-3.0-only`).
- Standardized crate naming (`crates/client/*`, `crates/server/*`), config (`solara-server.toml`), environment variables (`SOLARA_SERVER_BIN`), and branding under **Solara-Rust**.
- Replaced dual CI/Release pipelines with a single unified `.github/workflows/ci.yml` and `.github/workflows/release.yml` building both `solara-server` and `solara-client` for Linux and Windows with `SHA256SUMS.txt`.
- Redesigned roadmap into a unified 7-stage / 41-phase plan (`Phase 0–40`), introducing **Phase 22: Shared Core Extraction (`solara-protocol` & `solara-data`)**.

## Prior Completed Milestones (`Phases 0–21`)
- **Phase 21 (2026-12-21):** Multi-dimension engine (`Overworld` / `the_nether`), `1:8` Nether portals, `5` Nether biomes, Fortresses, Bastions, Respawn Anchors, Nether fog/lighting, purple portal overlay & ambient particles.
- **Phase 20 (2026-12-15):** Boats/Chest Boats, Minecarts & rails, Horses/Donkeys/Mules + mount chest & jump bar, Leads & Fishing.
- **Phase 19 (2026-12-15):** Brewing Stand, all `40` mob effects, `46` potions, splash/lingering potion clouds & tipped arrows.
- **Phase 18 (2026-12-14):** Enchanting Table, Anvil, Grindstone, core enchantments, scrolling glint shader, XP orbs, farming/crops, Bone Meal, animal breeding, baby mobs & shears.
- **Phase 17 (2026-12-14):** Title screen, Singleplayer loopback (`127.0.0.1`), Multiplayer `servers.dat` + async pings, `options.txt`/keybinds, `F3` overlay, seeds, difficulty & admin commands.
- **Phase 16 (2026-12-07):** Pure-Rust `.ogg` audio (`lewton` + `sounds.json`), `SOUND`/`SOUND_ENTITY` dispatch & `64x64` player skins/capes.
- **Phase 15 (2026-12-07):** Cellular Water/Lava flow (`0..7`), sloped translucent fluid mesher, buckets, waterlogging, drowning air supply & fire/lava damage.
- **Phase 14 (2026-12-06):** `117` block-property schemas, placement resolution, runtime JSON block models, stitched `.mcmeta` atlas, biome colormaps & smooth lighting (AO).
- **Phase 13 (2026-12-02):** Runtime datapack loader (`1,669` recipes, `1,187` loot tables, `236` item tags), `eula=true` gate & Recipe Book sidebar.
- **Phase 12 (2026-12-02):** Interactive mouse container GUIs (`3x3` Crafting Table, Chest/Double Chest, Furnace/Smoker/Blast Furnace).
- **Phase 11 (2026-12-02):** Block hardness, tool tiers, `0..=9` crack overlay, durability bars & `Shift` sneak/sprint sync.
- **Phases 0–10 (2026-11-25 → 2026-11-28):** Core MC `26.3` (`777`) protocol, auth, proxy forwarding, parallel worldgen, lighting, Anvil `.mca`, regionized `20 TPS` tick loop, `wgpu`+`winit` renderer, greedy mesher, survival combat, mobs, crafting, Lua scripting, armor/XP/arrows, effects, beds, shields & dynamic lighting.
