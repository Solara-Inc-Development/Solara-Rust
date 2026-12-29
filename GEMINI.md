# GEMINI.md — Solara-Rust Project Rules

Rules and conventions for Gemini / Antigravity agents working in `Solara-Inc-Development/Solara-Rust`.

## Project Overview

- **Product:** **Solara-Rust** — native Rust client (`solara-client`) and dedicated server (`solara-server`) for **Minecraft: Java Edition `26.4.1`** (protocol `779`, data version `5141`, Java `25`).
- **Base & License:** Based on Horizon (`horizon-rust/horizon`), licensed under **`LGPL-3.0-or-later`**. Always preserve `LICENSE`, `LICENSES/`, `THIRD_PARTY_NOTICES.md`, upstream copyright headers, and attribution in `README.md` / `BRANDING.md`.
- **Disclaimer:** Keep verbatim in public product docs:
  `NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.`

## Branding & Endpoints

- Use **Solara-Rust** / **Solara Launcher** in all user-facing strings, titles, logs, server console/panel, and docs.
- Route Solara-Rust service endpoints through **`https://rust.solara-inc.in`** via the central table in `crates/horizon-addresses/src/lib.rs` (verified by `python3 tools/check_addresses.py`).
- Preserve internal protocol/compatibility identifiers unless explicitly migrating both ends (`brand == "horizon"` capability check, `horizon.*` lang keys, crate names `horizon-*`, `HORIZON_*` env vars, `horizon-resources.json`, `horizon-mods/`).
- The bundled upstream `launcher/` is removed; players install and launch via **Solara Launcher** (`Solara-Inc-Development/solara-launcher`) using Launch API `v0.1.3` (`horizon-prepare` + `horizon-client --session-stdin`).

## Engineering & Security Standards

1. **Zero Mojang asset redistribution:** Never commit, bundle, mirror, or upload Minecraft `.jar` files, textures, sounds, fonts, or Mojang data. Exporters compile only Horizon's original Java classes (`dev/horizonlab/parity/*.class`).
2. **Owner-only Launch API & secret hygiene:** Never accept or pass session tokens on CLI arguments, logs, or webview IPC. Use `--session-stdin` (or `0600` `--session-file`) strictly after verifying Minecraft: Java Edition ownership.
3. **No panics on untrusted input:** Do not `.unwrap()` / `.expect()` on network packets, NBT, archives, mod manifests, configs, or scripts. Validate paths against traversal (`..`, absolute paths, symlinks) and bound download/extraction sizes.
4. **Concurrency separation:** Keep async network I/O, blocking disk I/O, parallel world/chunk/meshing work, audio mixing, and GPU rendering cleanly separated.
5. **Preserve existing tests:** When updating user-facing text or endpoints, update matching assertions in unit/integration tests and run them before pushing.

## Verification Gates

Run the relevant subset locally before every commit:

- `python3 tools/check_addresses.py`
- `rustfmt --edition 2024 --check <modified .rs files>`
- `cargo test -p horizon-addresses -p horizon-official-servers -p xtask`
- `cargo check -p horizon-prepare -p horizon-server -p horizon-pack-browser -p horizon-port-pack -p horizon-mod-package`
- Validate any edited `crates/horizon-client/assets/horizon/lang/*.json` files parse as JSON dicts.

## Releases & Git Conventions

- Release workflow: [`.github/workflows/release.yml`](.github/workflows/release.yml) builds `exporters/`, `horizon-wasm-std.wasm`, `solara-client`, and `solara-server` across `linux-x86_64` and `windows-x86_64` in parallel matrix jobs with `SHA256SUMS.txt`.
- Tag releases as `vX.Y.Z`; sync the Downloads API manifest on `rust.solara-inc.in/v1/` and update pinned SHA-256 hashes in Solara Launcher.
- Commit cleanly with descriptive messages (no AI co-author trailers and no artificial stat-padding commits).
- Never force-move a release tag while its GitHub Actions release build is actively publishing.
