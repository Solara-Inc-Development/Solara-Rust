# Roadmap — Solara-Rust

Solara-Rust follows a **7-stage, playable-first** roadmap (`Phase 0–40`) where every phase ships **both** `solara-server` and `solara-client` functionality together in a single commit and CI run.

| Stage | Phases | Focus | Status |
| :---: | :---: | :--- | :---: |
| **Stage 0** | `0–10` | Core protocol, worldgen, lighting, renderer, meshing, combat, basic survival & Lua scripting | **Done** |
| **Stage 1** | `11–18` | Fully playable survival: mining, GUIs, runtime datapacks, block models/AO, fluids, audio/skins, menus/singleplayer, enchanting & farming | **Done** |
| **Stage 2** | `19–25` | Brewing, vehicles/mounts/fishing, The Nether, Shared Core Extraction, Wither/Smithing/Beacons, The End & Ender Dragon, Elytra & game modes | **Done** |
| **Stage 3** | `26–28` | Redstone graph, pistons, hoppers/dispensers/crafter, TNT/explosions & physics entities | **Done** |
| **Stage 4** | `29–33` | All `50+` biomes, structures, villages/raids, oceans, Deep Dark/Warden & Trial Chambers | **Done** |
| **Stage 5** | `34–37` | All `161` entities & `128` particles, utility blocks, creative/commands/HUD, packs/i18n & WASM plugins | **Done** |
| **Stage 6** | `38–40` | Server & client extreme optimization, differential parity/fuzzing, tagged `v0.1.0` releases & `solara-launcher` integration | **Done** |

---

## Release Strategy
- **Track latest Minecraft: Java Edition release** continuously (currently `26.3`, protocol `777`) via generated `--reports` data tables.
- **Target OS:** Windows (`x86_64-pc-windows-msvc`) and Linux (`x86_64-unknown-linux-gnu`) first.
- **Dual Artifacts, Single Release:** Every tagged GitHub Release (`v*`) publishes both:
  - `solara-server` (native standalone server binary — direct download for server hosts)
  - `solara-client` (native desktop client binary — designed for `solara-launcher`)
  - `SHA256SUMS.txt`

See [`PHASES.md`](./PHASES.md) for the full phase-by-phase breakdown.

## Desktop playtest · v0.1.4

Desktop acceptance testing should cover Windows and Linux audio devices, account refresh, new worlds, save and reopen, and multiplayer with a compatible server.
