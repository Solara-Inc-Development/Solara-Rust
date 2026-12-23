# Solara-Rust

High-performance native **Rust** client and server monorepo for **Minecraft: Java Edition** (`GPL-3.0-only`).

Both products live in one unified Cargo workspace and speak the standard Minecraft: Java Edition wire protocol (currently targeting **`26.3`**, protocol **`777`**):

- **`solara-client`** (`crates/client/*`) — Native `wgpu` + `winit` client (Vulkan / DirectX 12) for fast startup, high FPS, low memory usage, and zero GC stalls. Connects to any standard Java Edition server (Vanilla, Paper, Purpur, Velocity/BungeeCord, or `solara-server`). Designed for online-mode authentication and launcher integration.
- **`solara-server`** (`crates/server/*`) — Native Folia-style regionized multi-core server (`rayon` + `tokio`) targeting steady `20 TPS` with online-mode, offline-mode, Velocity modern forwarding, BungeeCord forwarding, Anvil `.mca` persistence, and plugin scripting. Accepts any standard Java Edition client.

Users can download **`solara-server`** directly to host a server, or launch **`solara-client`** to play multiplayer or singleplayer (spawning a local `solara-server` loopback instance).

> **Disclaimer:** `NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.`

---

## Workspace Layout

| Area | Path | Purpose |
| :--- | :--- | :--- |
| **Shared crates** (`2`) | `crates/shared/{protocol,data}` | Common MC `26.3` framing, `VarInt`, NBT, crypto, packet IDs, and generated registries/blocks |
| **Client crates** (`9`) | `crates/client/{effects,progression,protocol,world,ui,audio,particles,render,app}` | Native `wgpu` + `winit` client binary (`solara-client`) |
| **Server crates** (`11`) | `crates/server/{protocol,world,inventory,block-entity,effects,entity,projectile,command,api,scripting,app}` | Native multi-core server binary (`solara-server`) |
| **Codegen tool** (`1`) | `tools/solara-codegen` | Unified clean-room registry/data generator from official `--reports` JSON |
| **Extra docs** | `docs/client/`, `docs/server/` | Pipeline, plugin SDK, tuning, and compliance notes |
| **Packaging** | `packaging/client/`, `packaging/server/` | Desktop entry, systemd unit, Dockerfile, start scripts, sample Lua plugin |

---

## Quick Start

### Prerequisites
- Rust stable toolchain (`rust-version = "1.88"`, edition `2024`)
- On Linux (for `solara-client`): `pkg-config libx11-dev libxcb1-dev libxkbcommon-dev libwayland-dev`

### Build & Test
```bash
# Check formatting, lints, and run the entire test suite
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features

# Build binaries
cargo build --release --bin solara-server
cargo build --release --bin solara-client
```

### Run Server
```bash
./target/release/solara-server --help
```
On first run, set `eula=true` in `eula.txt` and configure `server.properties` / `solara-server.toml`. Optionally pass `--vanilla-data <path>` to load full vanilla recipes, loot tables, and tags from your own legally obtained server data.

### Run Client
```bash
./target/release/solara-client --help
```
Production client builds are strictly **online-mode only** and read textures, models, and sounds from your local official game assets via `--assets-dir`.

---

## Zero Mojang Asset Redistribution

This repository contains **zero** copyrighted Mojang `.jar` files, textures, models, fonts, sounds, or language files. Both binaries load official assets/data at runtime from the player's or admin's own machine.

---

## Documentation Index

- [`ARCHITECTURE.md`](./ARCHITECTURE.md) — Monorepo crate graph, concurrency model, and binary split
- [`DECISIONS.md`](./DECISIONS.md) — Architecture Decision Records (ADRs)
- [`FEATURES.md`](./FEATURES.md) — Implemented features across client and server
- [`PHASES.md`](./PHASES.md) — Unified `Phase 0–40` completion tracker
- [`ROADMAP.md`](./ROADMAP.md) — 7-stage roadmap toward full Java Edition parity
- [`SECURITY.md`](./SECURITY.md) — Input invariants, auth, proxy forwarding, and asset safety
- [`BRANDING.md`](./BRANDING.md) — Branding and trademark compliance rules
- [`CHANGELOG.md`](./CHANGELOG.md) — Release and development history
- [`TESTING.md`](./TESTING.md) — Verification commands, CI checks, and test scope

---

## License

Licensed under the **GNU General Public License v3.0 only (`GPL-3.0-only`)**. See [`LICENSE`](./LICENSE).
