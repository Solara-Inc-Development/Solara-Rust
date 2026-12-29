# Contributing to Solara-Rust

Thank you for contributing to **Solara-Rust** (based on Horizon, `LGPL-3.0-or-later`).

> NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.

## Development Setup

- **Rust:** `1.95+` (edition `2024`)
- **Java:** JDK `25` (only needed when compiling exporter classes or running `horizon-prepare` development tasks)
- **Linux desktop deps:** `libasound2-dev libudev-dev cmake libxcursor-dev libxi-dev libxrandr-dev libxss-dev libxtst-dev`

## Ground Rules

- Do **not** commit or redistribute Minecraft `.jar` files, textures, sounds, fonts, or proprietary assets.
- Do **not** remove `LICENSE`, `LICENSES/`, `THIRD_PARTY_NOTICES.md`, copyright headers, or upstream attribution.
- Keep external Solara-Rust URLs centralized in `crates/horizon-addresses/src/lib.rs` and run `python3 tools/check_addresses.py`.
- Keep changes focused, panic-free on untrusted input, and covered by tests where practical.

## Before Opening a PR

```bash
python3 tools/check_addresses.py
rustfmt --edition 2024 --check <changed-files.rs>
cargo test -p horizon-addresses -p horizon-official-servers -p xtask
cargo check -p horizon-prepare -p horizon-server -p horizon-pack-browser -p horizon-port-pack -p horizon-mod-package
```
