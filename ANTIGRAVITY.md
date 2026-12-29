# ANTIGRAVITY.md — Solara-Rust Workspace Guide

Antigravity entrypoint for `Solara-Inc-Development/Solara-Rust`. See [`GEMINI.md`](GEMINI.md) for full engineering, branding, security, and release rules.

## Quick Reference

| Area | Path / Value |
| --- | --- |
| Target Minecraft | `26.4.1` (protocol `779`, data `5141`, Java `25`) |
| License & Attribution | `LGPL-3.0-or-later` (`LICENSE`, `LICENSES/`, `THIRD_PARTY_NOTICES.md`) |
| Endpoint Table | `crates/horizon-addresses/src/lib.rs` (`rust.solara-inc.in`) |
| Launch API | `v0.1.3` (`docs/api/launch.md`, `horizon-prepare` + `horizon-client --session-stdin`) |
| Desktop Launcher | `Solara-Inc-Development/solara-launcher` (`native.rs`) |
| Release CI | `.github/workflows/release.yml` (4 parallel jobs + `SHA256SUMS.txt`) |
| Distribution API | `https://rust.solara-inc.in/v1/` |

## Workflow Checklist

1. Keep edits minimal and scoped to the request.
2. Check `python3 tools/check_addresses.py` when touching URLs, hosts, or domains.
3. Verify formatting (`rustfmt --edition 2024 --check`) and targeted `cargo test` / `cargo check`.
4. Confirm zero Mojang files, tokens, or private configs are staged before committing.
5. Update `README.md`, `BRANDING.md`, or `GEMINI.md` whenever public architecture or release flow changes.
