<div align="center">

<img src="./.github/assets/solara-banner.svg" alt="Solara-Rust: a native client and server, built in Rust" width="100%" />

# Solara-Rust

**High-performance native Rust client and multi-core server monorepo for Minecraft: Java Edition.**

[![CI](https://github.com/Solara-Inc-Development/Solara-Rust/actions/workflows/ci.yml/badge.svg)](https://github.com/Solara-Inc-Development/Solara-Rust/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Rust-1.88%2B%20(2024%20Edition)-orange?logo=rust)](https://www.rust-lang.org/)
[![Minecraft](https://img.shields.io/badge/MC%20Java-26.3%20(Protocol%20777)-2ea44f)](./PHASES.md)
[![Progress](https://img.shields.io/badge/Roadmap-Phases%200--39%20Done-3b82f6)](./ROADMAP.md)
[![Platforms](https://img.shields.io/badge/Platforms-Linux%20%7C%20Windows-6366f1)](./.github/workflows/release.yml)
[![License](https://img.shields.io/badge/License-GPL--3.0--only-blue)](./LICENSE)

Zero garbage-collection stalls · Low memory footprint · Strict wire-protocol parity

[Overview](#two-binaries-one-workspace) · [Features](#implemented-highlights) · [Architecture](#architecture--concurrency) · [Quick Start](#quick-start) · [Roadmap](#roadmap-status) · [Docs](#documentation)

</div>

---

> **Disclaimer:** `NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.`
>
> This repository contains **zero** copyrighted Mojang `.jar` files, textures, models, sounds, fonts, or language files. Both binaries load official assets/data at runtime from your own machine.

---

## Two Binaries, One Workspace

**Solara-Rust** is a unified **23-crate** Cargo workspace producing two independent native binaries that speak the **standard Minecraft: Java Edition `26.3` (protocol `777`)** wire protocol with zero mandatory custom extensions.

| Binary | Role | Core Stack | Interoperability & Auth |
| :--- | :--- | :--- | :--- |
| **`solara-client`** | Native desktop game client | `wgpu` (Vulkan / DX12), `winit`, `rayon`, `tokio`, `lewton` | Joins Vanilla, Paper, Purpur, Velocity/BungeeCord, and `solara-server` · **Online-mode only** in production builds |
| **`solara-server`** | Folia-style regionized server | `tokio`, `rayon` (`20 TPS` regions), `spawn_blocking` Anvil `.mca` | Accepts Vanilla, Fabric, NeoForge, and `solara-client` · Online-mode, offline-mode, Velocity modern & BungeeCord forwarding |

Run **`solara-server`** standalone to host multiplayer worlds, or launch **`solara-client`** for multiplayer servers and local singleplayer (spawning a loopback `127.0.0.1` `solara-server` process).

---

## Implemented Highlights

Currently at **Phase 40 complete (`v0.1.0` — all Stages 0–6 complete)** with **`191/191` tests passing** and zero Clippy warnings:

- **Protocol, Auth & Proxies** — MC `26.3` (`777`) Status/Config/Play state machines, RSA + Mojang session auth + `AES-128-CFB8` encryption, Velocity modern (HMAC-SHA256) & BungeeCord IP forwarding, `32` synced registries, `773` network tags, bounded frames, rate limits, and ACLs (`ops.json`, `whitelist.json`, bans).
- **World, Biomes & Structures** — Multi-dimension engine (`Overworld` `Y=-64..320`, `the_nether` `Y=0..256`, `the_end` `Y=0..256`), shared `67`-biome registry & 6D multi-noise router (`56` Overworld biomes incl. `cherry_grove`, `pale_garden`, `dappled_forest` & cave biomes in `4x4x4` palettes), Villages, Pillager Outposts, Woodland Mansions, Ancient Cities, Ocean Monuments, Shipwrecks, Ruined Portals, Strongholds, Trial Chambers, Nether Fortresses/Bastions, End Cities/Ships, BFS sky/block lighting, async Anvil `.mca`, cellular water/lava fluids, and crop farming.
- **Native GPU Renderer & Audio (`solara-client`)** — `wgpu` + `winit` pipeline with single-VBO mega-buffer (`multi_draw_indexed_indirect`), dual-path `rayon` mesher (2D greedy opaque + JSON block models + sloped fluids), stitched `.mcmeta` animated atlas, smooth lighting/AO, `BiomeColormaps` & ambient biome particles, Nether/End skies & fog, pulsing `DARKNESS` vignette, portal overlay, scrolling enchantment glint (`glint.wgsl`), pure-Rust `.ogg` Vorbis spatial audio (`32` voices), `64x64` skins/capes, and articulated 3D mob/boss models.
- **Progression, Redstone & Automation** — Mining hardness/tool tiers/`0..=9` crack overlays, runtime datapacks (`1,669` recipes, `1,187` loot tables, `236` item tags), interactive container GUIs (Crafting, Chests, Furnaces, Enchanting, Anvil, Grindstone, Brewing, Smithing + armor trims, Beacon, Merchant trading, Hopper, Dispenser/Dropper, Crafter, Shulker Box), `40` effects/`46` potions, Vehicles/Mounts/Fishing, Wither & Ender Dragon bosses, Outer End/Elytra/Advancements/Hardcore/Spectator, full Redstone signal graph, Pistons (`12`-block solver), Explosions/Falling Blocks/Armor Stands, Raids/Totem, Conduits/Tridents, Sculk/Warden, Vaults/Breeze/Bogged/Wind Charges & Mace.
- **Extensibility (`solara-server`)** — Native Rust `ServerPlugin` API + Plugin SDK v2 (`PermissionSet`, `MultiWorldHost`), zero-C `.lua` scripting & sandboxed pure-Rust `.wasm` runtime (`server-scripting`), `/tps` region profiler, custom datapack `/reload` + `.mcfunction`, and core admin commands.

See [`FEATURES.md`](./FEATURES.md) for the complete checklist.

---

## Architecture & Concurrency

```mermaid
flowchart LR
    subgraph Shared["Shared Core (crates/shared)"]
        SP["solara-protocol\nVarInt · Iterative NBT · AES · Framing"]
        SD["solara-data\n117 Block Schemas · Registries · Hitboxes"]
    end

    subgraph Client["solara-client (9 crates)"]
        CN["tokio TCP + Crypto"] --> CW["rayon Chunk & Mesh Workers"]
        CW --> CR["wgpu Mega-Buffer Renderer + UI"]
        CW --> CA["lewton 32-Voice Spatial Audio"]
    end

    subgraph Server["solara-server (11 crates)"]
        SN["tokio TCP + Rate Limiter"] --> SR["rayon 20 TPS Region Ticker"]
        SR --> SDisk["spawn_blocking Anvil .mca I/O"]
        SR --> SPlug["Rust API & Lua Scripting"]
    end

    SP --> Client
    SD --> Client
    SP --> Server
    SD --> Server
    CN <-->|"Standard MC 26.3 (777) Wire Protocol"| SN
```

<details>
<summary><strong>Workspace Layout (23 Cargo Members)</strong> — click to expand</summary>

| Layer | Path | Members | Responsibility |
| :--- | :--- | :---: | :--- |
| **Shared** | `crates/shared/{protocol,data}` | `2` | `VarInt`, `PacketReader`/`Writer`, zlib framing, stack-safe iterative NBT, `AES-128-CFB8`, MC `26.3` packet IDs, `117` block schemas, items, entities, sounds, particles, effects & hitboxes |
| **Client** | `crates/client/{effects,progression,protocol,world,ui,audio,particles,render,app}` | `9` | `tokio` networking, paletted chunks, JSON models, meshing, physics, pixel-font HUD/menus, `.ogg` spatial audio, particles, `wgpu` rendering & singleplayer loopback |
| **Server** | `crates/server/{protocol,world,inventory,block-entity,effects,entity,projectile,command,api,scripting,app}` | `11` | Config/Play codecs, multi-dimension worldgen, Anvil I/O, datapacks, block entities, `40` effects/`46` potions, mobs/vehicles, projectiles, commands, `ServerPlugin` & Lua scripts |
| **Codegen** | `tools/solara-codegen` | `1` | Unified clean-room Rust table generator from official `--reports` JSON |

</details>

---

## Quick Start

### 1. Prerequisites

- **Rust toolchain:** stable `1.88+` (Edition `2024`)
- **Linux (`solara-client` windowing headers):**
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    pkg-config libx11-dev libxcb1-dev libxkbcommon-dev libwayland-dev
  ```

### 2. Build & Verify

```bash
# Run mandatory quality gates (fmt, clippy, and full test suite)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features

# Build optimized release binaries
cargo build --release --bin solara-server --bin solara-client
```

### 3. Run `solara-server`

```bash
./target/release/solara-server --config-dir ./server-data
```

1. On first launch, accept the Minecraft EULA by setting `eula=true` in `./server-data/eula.txt`.
2. Tune `./server-data/server.properties` and `./server-data/solara-server.toml` (`online-mode`, Velocity/BungeeCord forwarding, region threads, rate limits).
3. *(Optional)* Pass `--vanilla-data <path-to-server.jar-or-data-dir>` (or place `server.jar` / `data/` in `--config-dir`) to enable full vanilla crafting recipes, block loot tables, and tags.
4. *(Optional)* Drop `.lua` scripts into `./server-data/plugins/` (see [`packaging/server/plugins/welcome.lua`](./packaging/server/plugins/welcome.lua)) or run via Docker using [`packaging/server/Dockerfile`](./packaging/server/Dockerfile).

<details>
<summary><strong>Server CLI Flags</strong></summary>

- `--config-dir <DIR>` — Directory for configs, ACL JSONs, and `world/` (default: `.`)
- `--port <PORT>` — Override `server-port` from `server.properties`
- `--world <DIR>` — Custom world folder path
- `--seed <SEED>` — Override `level-seed`
- `--vanilla-data <PATH>` — Local Vanilla `server.jar` or extracted `data/` directory
- `--annex` — Enable a second independent world (`/world annex`)
- `--singleplayer-local <PORT>` — Loopback mode bound strictly to `127.0.0.1:<PORT>`

</details>

### 4. Run `solara-client`

```bash
# Open the Title Screen (Singleplayer / Multiplayer / Options)
./target/release/solara-client --menu --assets-dir <path-to-local-assets>

# Or connect directly to a server
./target/release/solara-client --connect 127.0.0.1:25565 --assets-dir <path-to-local-assets>
```

> **Note:** Production `solara-client` builds are **online-mode only** (`--username`, `--uuid`, `--access-token` provided via `solara-launcher`'s `solara-core::solara_client` module) and load textures, JSON block models, and `.ogg` sounds from your local official game directory via `--assets-dir`.

<details>
<summary><strong>Client CLI Flags</strong></summary>

- `--menu` — Launch directly into the Title Screen
- `--connect <HOST:PORT>` — Join a MC `26.3` server immediately
- `--ping <HOST:PORT>` — Query Server List Ping status and exit
- `--assets-dir <DIR>` — Local game assets directory (default: `./assets`)
- `--game-dir <DIR>` — Directory for `options.txt`, `servers.dat`, and Singleplayer `worlds/` (default: `.`)
- `--server-bin <PATH>` — Explicit `solara-server` binary path for Singleplayer loopback
- `--headless-smoke` / `--gameplay-smoke` — Automated headless verification suites

</details>

---

## Roadmap Status

Every phase ships **both** `solara-server` and `solara-client` together in a single commit and CI run (`41` unified phases across `7` stages):

| Stage | Phases | Focus | Status |
| :---: | :---: | :--- | :---: |
| **Stage 0** | `0–10` | Core protocol `777`, auth, proxy forwarding, parallel worldgen, BFS lighting, Anvil `.mca`, regionized `20 TPS`, `wgpu` renderer, greedy mesher, Lua scripting | **Done** |
| **Stage 1** | `11–18` | Playable survival: mining/durability, mouse GUIs, runtime datapacks & Recipe Book, block models/AO, cellular fluids, `.ogg` audio/skins, menus/`F3`, enchanting/farming | **Done** |
| **Stage 2** | `19–25` | Brewing, vehicles/mounts/fishing, The Nether, Shared Core Extraction, Wither/Smithing/Beacons, The End & Dragon, Outer End & Elytra | **Done** |
| **Stage 3** | `26–28` | Redstone signal graph, pistons (`12`-block solver), hoppers/crafter, explosions & physics entities | **Done** |
| **Stage 4** | `29–33` | Multi-noise `50+` biomes, core structures, villages/raids, ocean monuments, Deep Dark/Warden & Trial Chambers | **Done** |
| **Stage 5** | `34–37` | All `161` entities & `128` particles, utility blocks, creative/Brigadier/HUD, resource packs/i18n & sandboxed WASM Plugin SDK v2 | **Done** |
| **Stage 6** | `38–40` | SIMD server/client optimization, differential parity/fuzzing, tagged `v0.1.0` releases & `solara-launcher` wiring | **Done** |

---

## Documentation

| Document | Description |
| :--- | :--- |
| [`ARCHITECTURE.md`](./ARCHITECTURE.md) | Crate dependency graph, concurrency separation, and protocol boundaries |
| [`FEATURES.md`](./FEATURES.md) | Full checklist of implemented client and server systems |
| [`PHASES.md`](./PHASES.md) | Detailed breakdown of all `41` unified phases (`0–40`) |
| [`ROADMAP.md`](./ROADMAP.md) | 7-stage delivery plan and cross-platform release strategy |
| [`DECISIONS.md`](./DECISIONS.md) | Architecture Decision Records (ADRs) |
| [`SECURITY.md`](./SECURITY.md) | Untrusted input invariants, cryptography, and remote asset safety |
| [`TESTING.md`](./TESTING.md) | Mandatory local quality gates, CI matrix, and release workflow |
| [`BRANDING.md`](./BRANDING.md) | Trademark, naming, and Mojang asset separation guidelines |
| [`CHANGELOG.md`](./CHANGELOG.md) | Milestone and development history |
| [`docs/`](./docs/) | Deep dives on rendering pipeline, server tuning, EULA compliance, and Plugin SDK |

---

## License

Licensed under the **GNU General Public License v3.0 only (`GPL-3.0-only`)**. See [`LICENSE`](./LICENSE) for full terms.

## Desktop playtest · v0.1.4

For a local world, install the matching client and server side by side. Launch with a licensed session, choose Singleplayer, review the EULA, then select Create New. Worlds live under the game directory. Use Settings to adjust video, sound and controls.
