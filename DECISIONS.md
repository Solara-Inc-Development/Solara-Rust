# Architecture Decision Records (DECISIONS.md)

## ADR-001: Native Rust-First Core (`edition = 2024`)
- **Decision:** Build both the client and server primarily in native Rust (`wgpu` + `winit` client, `tokio` + `rayon` server), allowing pragmatic auxiliary languages where appropriate (WGSL shaders, `.lua` scripting, Python/Shell tooling).
- **Rationale:** Zero garbage-collection pauses, predictable memory layout, safe concurrency, and native Windows/Linux executables.

## ADR-002: Unified `Solara-Rust` Monorepo with Separate Binaries
- **Decision:** Maintain client and server in a single unified Cargo workspace (`Solara-Rust`), compiling two independent binaries (`solara-client` and `solara-server`) with zero cross-binary runtime coupling.
- **Rationale:** Eliminates duplicate CI/release pipelines and dual-repo drift, enables shared `protocol`/`data` crates (Phase 22), keeps releases synchronized (`solara-client` + `solara-server` + `SHA256SUMS.txt` in one GitHub Release), while allowing server owners to download only `solara-server` and players to launch `solara-client`.

## ADR-003: Standard Java Edition Wire Protocol Only
- **Decision:** Target the latest official Minecraft: Java Edition release (currently **`26.3`**, protocol **`777`**) with zero mandatory custom extensions.
- **Rationale:** Guarantees full interoperability with Vanilla, Paper, Purpur, Fabric, Velocity, and BungeeCord ecosystems.

## ADR-004: Data-Driven Codegen Pipeline
- **Decision:** Generate block states, property schemas, items, entities, sounds, particles, mob effects, and network tags from official `--reports` JSON rather than hardcoding tables.
- **Rationale:** Keeps future version bumps (`26.3` → `26.4+`) fast, repeatable, and verifiable.

## ADR-005: Online-Mode-Only Production Client & Configurable Server
- **Decision:**
  - `solara-client` default/release builds enforce Microsoft/Mojang online-mode authentication (`dev-offline` is a non-default feature strictly for local CI/E2E testing).
  - `solara-server` supports `online-mode=true`, `online-mode=false`, Velocity modern forwarding (HMAC-SHA256), and BungeeCord IP forwarding.
- **Rationale:** Complies with Mojang ownership rules on the client while giving server administrators standard Paper/Purpur-class deployment flexibility.

## ADR-006: Zero Redistribution of Mojang Files
- **Decision:** Never commit or distribute official `.jar`, texture, model, sound, font, or language assets. Load assets at runtime via `--assets-dir` (client) and `--vanilla-data` (server, gated behind `eula=true`).
- **Rationale:** Clean-room legal hygiene and zero DMCA risk.

## ADR-007: Target Platforms (Windows & Linux First)
- **Decision:** Build, test, and release for `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc` across GitHub Actions CI and Release workflows. macOS support is deferred.
- **Rationale:** Focuses CI and GPU validation on the primary desktop and server platforms.

## ADR-008: Unified `Phase 22` Shared Core Extraction *(Completed)*
- **Decision:** Immediately after monorepo unification, extract duplicated framing, crypto, NBT, and registry code into shared workspace crates (`solara-protocol`, `solara-data`) and merge `client-codegen`/`server-codegen`.
- **Rationale:** Reduces compile times, removes duplicate maintenance, and makes future protocol parity phases faster and less error-prone.

## Desktop playtest · v0.1.4

The Solara title retains its own wordmark with local resource packs loaded. A native audio callback replaces launching a process per sound so concurrent voices advance on the same clock.
