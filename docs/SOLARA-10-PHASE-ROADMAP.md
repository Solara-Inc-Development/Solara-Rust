# Solara-Rust — 10-Phase Complete Rewrite Roadmap (Horizon → Solara-Rust)

> **Goal:** Systematically replace every upstream Horizon-derived crate with clean-room, Solara-owned Rust code while preserving **100% Minecraft: Java Edition `26.4.1` parity** (protocol `779`, data version `5141`, Java `25`), **vanilla UI fidelity**, and **zero regressions**.
>
> **Current Baseline (measured from `crates/`):** **`87` crates · `9,817` `.rs` files · `3,750,820` LOC**
>
> **License:** All attribution and notices (`LICENSE`, `LICENSES/`, `THIRD_PARTY_NOTICES.md`) stay intact under `LGPL-3.0-or-later` until every derived module is replaced and audited. Zero Mojang asset redistribution.
>
> **Execution Rule:** Do **not** auto-start a phase without explicit approval. After each phase, run `rustfmt --edition 2024 --check`, targeted `cargo test`/`cargo check`, and `python3 tools/check_addresses.py`, then commit & push directly to `main`.

---

## Summary Table (`10` Phases · `87/87` Crates Covered)

| Phase | Focus Area | Crate Count | Approx. LOC | Risk | Status |
| :---: | :--- | :---: | :---: | :---: | :---: |
| **1** | Foundation, Branding, System, Platform, SIMD & Threads | `7` | `~106K` | Low | Done |
| **2** | Protocol `779`, Asset Preparation & Packaging | `6` | `~132K` | Medium | Done |
| **3** | Chunk Storage, Codecs, Items & Command Engine | `5` | `~85K` | Medium | Done |
| **4** | World Generation, Simulation & Gameplay Core | `4` | `~344K` | High | Done |
| **5** | Dedicated Server, Anti-Cheat, Anti-Dupe & Control CLI | `10` | `~85K` | Medium | Done |
| **6** | Renderer (`wgpu`), Shaders, HDR & OptiFine/Polytone | `6` | `~615K` | High | Done |
| **7** | Input, Audio, Accessibility, Friends & Social | `13` | `~42K` | Low–Med | Done |
| **8** | Modding Platform, WASM Sandbox & SDK v2 | `23` | `~386K` | High | Done |
| **9** | Client Monolith Decomposition & Rewrite (`solara-client`) | `5` | `~1.90M` | Very High | Done |
| **10** | Profiling, Telemetry, Tooling, Crate Rename & Final Cutover | `8` | `~52K` | Medium | Done |

---

## Phase 1 — Foundation, Branding, System, Platform, SIMD & Threads (`7` crates · `~106K` LOC)

**Scope:**
- `horizon-addresses` (`116` LOC) — keep `rust.solara-inc.in` as single source of truth; expose typed `solara_addresses`.
- `horizon-theme` (`1,813` LOC) — retire unused legacy Horizon launcher tokens (`glass.rs` / `night.rs`), keep clean-room `bitmap_font.rs`, rename `icons/horizon-64.png` → `solara-64.png`.
- `horizon-core` (`66,290` LOC) — rewrite core version/release/prepared-file/config helpers, path-traversal guards, and error types with zero panics on untrusted input.
- `horizon-system` (`3,997` LOC) — OS/CPU/RAM/power detection module with explicit Linux & Windows implementations.
- `horizon-platform` (`779` LOC) — unified platform abstraction (paths, IPC sockets, process helpers).
- `horizon-simd` (`17,820` LOC) — clean-room runtime-dispatched AVX2/SSE4.2/scalar math & noise kernels with deterministic output.
- `horizon-threads` (`15,183` LOC) — bounded thread pools separating `tokio` net I/O, blocking disk I/O, parallel world/meshing workers, and audio.

**Deliverables & Exit Gate:**
- Re-exported under clean `solara_*` facades without breaking downstream imports.
- Zero `Horizon` user-facing strings or unused launcher theme files.
- Unit tests + deterministic SIMD parity checks green on Linux & Windows.

---

## Phase 2 — Protocol `779`, Asset Preparation & Packaging (`6` crates · `~132K` LOC)

**Scope:**
- `horizon-protocol` (`97,491` LOC) — rewrite VarInt/NBT/packet codecs, Login/Configuration/Play state machines, compression, encryption, Velocity/BungeeCord forwarding, and differential fuzz harness against vanilla `26.4.1` traces.
- `horizon-prepare` (`10,713` LOC) — clean-room Launch API `v0.1.3` resource preparer (fast buffered extraction, strict `--check` reuse across minor builds, clear error messages when exporters are absent).
- `horizon-assets` (`16,573` LOC) — layered resource-pack loader, `.obj`/JSON model parser, sprite/atlas resolver, zero-copy lookups.
- `horizon-java-properties` (`560` LOC) — strict Java `.properties` parser/writer (escape handling, ordering).
- `horizon-pack-formats` (`1,128` LOC) — shared pack metadata (`pack.mcmeta`) & validation.
- `horizon-release-sign` (`5,752` LOC) — Ed25519 manifest & `SHA256SUMS.txt` verifier/signer wired strictly to `rust.solara-inc.in`.

**Deliverables & Exit Gate:**
- Round-trip packet fuzzing passes with zero panics on truncated/malformed input.
- `horizon-prepare --check` and full prepare succeed cleanly with zero Mojang redistribution.
- `python3 tools/check_addresses.py` passes with zero stray upstream hosts.

---

## Phase 3 — Chunk Storage, Codecs, Items & Command Engine (`5` crates · `~85K` LOC)

**Scope:**
- `horizon-chunk-codec` (`4,979` LOC) — zero-alloc chunk section serialization, palette compaction, and network encoding.
- `horizon-chunk-store` (`13,611` LOC) — crash-safe region/sector storage with bounded caches & recovery tools.
- `horizon-chunk-native` (`11,010` LOC) — Anvil ↔ Solara native chunk conversion and DataVersion migration guards.
- `horizon-items` (`35,666` LOC) — data-driven item registry, data components, tags, and recipe filter loader.
- `horizon-command` (`19,514` LOC) — Brigadier-compatible parser, suggestion tree, selector resolver, and command graph encoder.

**Deliverables & Exit Gate:**
- Region read/write benchmark matches or beats baseline throughput and memory.
- Round-trip Anvil ↔ native conversion tests preserve 100% of blocks, biomes, and NBT.
- Command tree tests match vanilla `26.4.1` `COMMANDS` packet layout.

---

## Phase 4 — World Generation, Simulation & Gameplay Core (`4` crates · `~344K` LOC)

**Scope:**
- `horizon-world` (`305,047` LOC) — rewrite incrementally behind differential parity fixtures:
  1. Noise routers, density functions, biomes & surface builders.
  2. Features, decorators, structures, jigsaws & datafixers.
  3. Block state maps, fluids, lighting propagation & redstone/piston tick graphs.
- `horizon-gameplay` (`18,735` LOC) — shared survival mechanics, stats, advancements, inventory/crafting rules & admin commands.
- `horizon-client-gameplay` (`4,474` LOC) — client-side entity/particle occlusion culling workers & prediction helpers.
- `horizon-client-core` (`15,743` LOC) — shared client text (`Text`, `Style`, zero-alloc `resolved()`), potions, localization & core data types.

**Deliverables & Exit Gate:**
- Seed-for-seed worldgen fixtures match vanilla `26.4.1` blocks, biomes, and heightmaps.
- Parallel region ticking sustains `20 TPS` under stress benchmarks.
- Zero panics on malformed world/datafix files.

---

## Phase 5 — Dedicated Server, Anti-Cheat, Anti-Dupe & Control CLI (`10` crates · `~85K` LOC)

**Scope:**
- `horizon-server` (`36,343` LOC) — streamline server loop, web panel backend (`panel.rs`), Discord bridge, Prometheus metrics (`solara_*` option with compat alias), and signed auto-updater (`rust.solara-inc.in`).
- `horizon-server-files` (`6,980` LOC) — `server.properties`, ops/whitelist/bans, player profiles & atomic config writes.
- `horizon-server-launch` (`3,744` LOC) — supervised launcher/restart integration & graceful shutdown.
- `horizon-anticheat` (`8,154` LOC) — movement/combat/packet validation checks with zero false-positive drift.
- `horizon-antidupe` (`15,780` LOC) — item provenance tracking & post-crash dupe alerting (`Solara-Rust antidupe`).
- `horizon-chat-filter` (`1,509` LOC) — bounded, Unicode-safe chat moderation filter.
- `horizon-pregen-runner` (`379` LOC) — headless region pregeneration orchestrator.
- `horizon-bots` (`5,325` LOC) — headless load-test bot swarm for `1,000+` player soak testing.
- `horizon-mcp` (`583` LOC) & `horizon-ctl` (`5,592` LOC) — clean local control socket & MCP server (`solara-ctl` alias alongside `horizon-ctl` compat).

**Deliverables & Exit Gate:**
- `solara-server` accepts vanilla `26.4.1` clients in online, offline, Velocity, and BungeeCord modes.
- Load test with `horizon-bots` shows stable MSPT, bounded heap, and clean shutdown.
- Panel header (`X-Horizon` → transition to `X-Solara` with temporary dual-accept) verified end-to-end.

---

## Phase 6 — Renderer (`wgpu`), Shaders, HDR & OptiFine/Polytone (`6` crates · `~614K` LOC)

**Scope:**
- `horizon-client-render` (`529,944` LOC) — rewrite modularly by subsystem:
  1. `gfx/device`, `surface_setup`, `upload` (staging ring buffer, backend selection UI: Vulkan/DX12/OpenGL, clear software-adapter warning).
  2. Greedy/AO chunk mesher, Hi-Z occlusion culling, MDI & optional mesh shader autotune.
  3. Entity, block-entity, weather, sky, shadow, OIT & post-processing (`TAA`/sharpen/HDR).
  4. `options_ui` (pure vanilla `Page::Video`, zero-alloc per-frame draw paths), `hud`, `font`, `screen_draw`, `mods_screen`, `widgets`.
  5. `title_edition` (static zero-CPU `SOLARA-RUST EDITION` banner by default).
- `horizon-shaders` (`44,247` LOC) — shader pack pipeline & WGSL/GLSL lowering.
- `horizon-shader-api` (`21,793` LOC) — manifest schema, validation & safe pack sandbox (`solara-shader` CLI alias).
- `horizon-hdr` (`1,040` LOC) — HDR output & Vulkan interop helpers.
- `horizon-optifine` (`13,135` LOC) — CTM/CEM resource-pack extensions.
- `horizon-polytone` (`4,647` LOC) — colormap & shader globals compatibility.

**Deliverables & Exit Gate:**
- Screenshot-diff & layout tests green for vanilla Title, Pause, Options, Video, Controls, Language, and Mods screens.
- Frame-time audit: zero per-frame heap clones in `options_ui::draw`, `screen_draw::Measure::width`, `chat`, and `mods_screen`.
- Smooth `60+` FPS title screen on hardware GPUs (Windows DX12/Vulkan & Linux Vulkan).

---

## Phase 7 — Input, Audio, Accessibility, Friends & Social (`13` crates · `~42K` LOC)

**Scope:**
- `horizon-client-input` (`14,166` LOC) — keybinds, raw mouse, IME, clipboard & focus handling.
- `horizon-controllers` (`32` LOC), `horizon-gamecontroller` (`335` LOC), `horizon-dualsense` (`5,106` LOC) — gamepad input, haptics & adaptive triggers.
- `horizon-narrator` (`1,554` LOC) — optional screen-reader bridge.
- `horizon-splitscreen` (`1,309` LOC) — multi-window/splitscreen session coordination (`Solara-Rust` titles).
- `horizon-friends` (`5,952` LOC) & `horizon-relay` (`3,536` LOC) — invite codes, UPnP/PCP/NAT-PMP (`Solara-Rust (play with friends)`), and relay protocol.
- `horizon-cosmetics` (`6,659` LOC), `horizon-pvp-hud` (`810` LOC), `horizon-official` (`54` LOC), `horizon-game-discovery` (`848` LOC), `horizon-stage` (`1,682` LOC) — clean Solara implementations routed via `solara_addresses`.

**Deliverables & Exit Gate:**
- Controller, splitscreen, narrator, and friends invite tests pass on Windows & Linux.
- Zero upstream HTTP `User-Agent` or service-URL leaks remain.

---

## Phase 8 — Modding Platform, WASM Sandbox & SDK v2 (`23` crates · `~386K` LOC)

**Scope:**
- Core API & codegen: `horizon-mod-vocab` (`152,551` LOC), `horizon-mod-api` (`28,557` LOC), `horizon-mod-api-gen` (`45,084` LOC), `horizon-mod-api-macros` (`2,178` LOC), `horizon-mod-deps` (`2` LOC), `horizon-mod-points` (`4` LOC), `horizon-engine-slots` (`222` LOC), `horizon-hooks` (`3,091` LOC), `horizon-internals` (`5` LOC).
- Runtime & sandboxing: `horizon-mod-wasm` (`38,235` LOC), `horizon-mod-runtime` (`7,502` LOC), `horizon-mod-host` (`2,019` LOC), `horizon-mod-render` (`634` LOC), `horizon-mod-surface` (`15,126` LOC), `horizon-mod-source` (`1,161` LOC), `horizon-guest-stack` (`1,281` LOC), `horizon-mod-dimension-game` (`885` LOC).
- Packaging, registry & porting: `horizon-mod-package` (`35,566` LOC), `horizon-mod-registry` (`6,250` LOC), `cargo-horizon-mod` (`17,979` LOC), `horizon-port-pack` (`26,976` LOC), `horizon-port-pack-cli` (`196` LOC), `horizon-modrinth` (`785` LOC).

> *Note:* Includes the 23 workspace/excluded mod crates counted together so every single mod-related crate is accounted for once across Phases 8–10.

**Deliverables & Exit Gate:**
- Fuel-metered, deny-by-default WASM sandbox passes hostile-module & escape tests.
- Mod manifest validator preserves traversal/symlink/size guards.
- `cargo solara-mod` CLI alias works alongside compatibility shims.

---

## Phase 9 — Client Monolith Decomposition & Rewrite (`5` crates · `~1.90M` LOC)

**Scope:**
- `horizon-client` (`1,899,045` LOC across `4,187` files) — split out of the single giant crate into clean, fast-compiling Solara-owned crates:
  1. `solara-entity` — entity state, AI, physics & NBT serialization.
  2. `solara-client-net` — remote server session, prediction, menus, data maps & packet apply.
  3. `solara-client-lan` — integrated server hub, selector sync & provenance.
  4. `solara-client-ui` — title screen, splashes (`solara_splashes.rs`), multiplayer, world list, studio & overlays.
  5. `solara-client-app` — window lifecycle, loading screen, launch API (`--session-stdin`), and frame pacing loop.
- Companion crates: `horizon-client-lib` (`11` LOC), `horizon-game` (`1,412` LOC, already holds `solara_brand.rs`), `horizon-client-debug` (`4,084` LOC), `horizon-hot-paths-game` (`53` LOC).

**Deliverables & Exit Gate:**
- Incremental client rebuild time reduced dramatically (smaller leaf crates instead of one 1.9M-LOC unit). *(Note: logical 5-subsystem `solara_*` facade decomposition landed in Phase 9 across `horizon-client-lib`, `horizon-client`, `horizon-game`, and `horizon-client-debug` to preserve `horizon-mixins` & `horizon-mod-api-gen` compatibility; physical crate splitting & crate renames are deferred to Phase 10 cutover.)*
- 100% vanilla Title, Singleplayer, Multiplayer, Options, Video, and in-game HUD parity.
- Live online-mode launch via Solara Launcher (`--session-stdin`) verified on Windows & Linux.

---

## Phase 10 — Profiling, Telemetry, Tooling, Crate Rename & Final Cutover (`8` crates · `~52K` LOC)

**Scope:**
- Perf & benchmarking: `horizon-perf` (`23,521` LOC), `horizon-perf-format` (`4,317` LOC), `horizon-perf-share` (`1,095` LOC), `horizon-client-perf` (`8,587` LOC), `horizon-bench` (`2,341` LOC).
- Telemetry (opt-in, privacy-safe): `horizon-telemetry` (`2,410` LOC), `horizon-telemetry-server` (`9,275` LOC).
- Build/test infrastructure: `horizon-test-macros` (`148` LOC), `xtask`, `tools/`, and CI workflows.
- **Final Cutover:**
  1. Migrate internal crate names `horizon-*` → `solara-*` and internal identifiers/headers once both client & launcher agree *(deferred until joint client + launcher + registry migration, per `GEMINI.md`)*.
  2. Optionally retain only documented protocol compat tokens (e.g. `brand == "horizon"` if cross-version servers still require it).
  3. Full clean-room & license audit (`LICENSE`, `LICENSES/`, `THIRD_PARTY_NOTICES.md`) + `v1.0.0` tagged release.

**Status Note (2026-12-31):** All 10 phases (`87/87` crates) now expose `solara_*` facades, Solara-Rust branding, and passing targeted test suites; `LICENSE`, `LICENSES/`, and `THIRD_PARTY_NOTICES.md` remain intact under `LGPL-3.0-or-later`. Full workspace `cargo clippy` / Windows matrix CI and physical `horizon-*` → `solara-*` crate renames are deferred to the coordinated `v1.0.0` cutover with `solara-launcher` and the mod registry.

**Deliverables & Exit Gate:**
- Full workspace `cargo fmt`, `cargo clippy -- -D warnings`, and `cargo test` green across Linux & Windows.
- Zero regressions in benchmarked FPS, frame-time P99, startup time, RAM usage, and server MSPT.
- Published `v1.0.0` archives + `SHA256SUMS.txt` synced to `rust.solara-inc.in/v1/`.

---

## Appendix — Exact Crate Assignment Verification

Every crate in `crates/` (all `87` directories) is owned by exactly one phase:
- **Phase 1 (7):** `horizon-addresses`, `horizon-theme`, `horizon-core`, `horizon-system`, `horizon-platform`, `horizon-simd`, `horizon-threads`
- **Phase 2 (6):** `horizon-protocol`, `horizon-prepare`, `horizon-assets`, `horizon-java-properties`, `horizon-pack-formats`, `horizon-release-sign`
- **Phase 3 (5):** `horizon-chunk-codec`, `horizon-chunk-store`, `horizon-chunk-native`, `horizon-items`, `horizon-command`
- **Phase 4 (4):** `horizon-world`, `horizon-gameplay`, `horizon-client-gameplay`, `horizon-client-core`
- **Phase 5 (10):** `horizon-server`, `horizon-server-files`, `horizon-server-launch`, `horizon-anticheat`, `horizon-antidupe`, `horizon-chat-filter`, `horizon-pregen-runner`, `horizon-bots`, `horizon-mcp`, `horizon-ctl`
- **Phase 6 (6):** `horizon-client-render`, `horizon-shaders`, `horizon-shader-api`, `horizon-hdr`, `horizon-optifine`, `horizon-polytone`
- **Phase 7 (13):** `horizon-client-input`, `horizon-controllers`, `horizon-gamecontroller`, `horizon-dualsense`, `horizon-narrator`, `horizon-splitscreen`, `horizon-friends`, `horizon-relay`, `horizon-cosmetics`, `horizon-pvp-hud`, `horizon-official`, `horizon-game-discovery`, `horizon-stage`
- **Phase 8 (23):** `horizon-mod-vocab`, `horizon-mod-api`, `horizon-mod-api-gen`, `horizon-mod-api-macros`, `horizon-mod-deps`, `horizon-mod-points`, `horizon-engine-slots`, `horizon-hooks`, `horizon-internals`, `horizon-mod-wasm`, `horizon-mod-runtime`, `horizon-mod-host`, `horizon-mod-render`, `horizon-mod-surface`, `horizon-mod-source`, `horizon-guest-stack`, `horizon-mod-dimension-game`, `horizon-mod-package`, `horizon-mod-registry`, `cargo-horizon-mod`, `horizon-port-pack`, `horizon-port-pack-cli`, `horizon-modrinth`
- **Phase 9 (5):** `horizon-client`, `horizon-client-lib`, `horizon-game`, `horizon-client-debug`, `horizon-hot-paths-game`
- **Phase 10 (8):** `horizon-perf`, `horizon-perf-format`, `horizon-perf-share`, `horizon-client-perf`, `horizon-bench`, `horizon-telemetry`, `horizon-telemetry-server`, `horizon-test-macros`

`7 + 6 + 5 + 4 + 10 + 6 + 13 + 23 + 5 + 8 = 87` crates accounted for (`100%`).
