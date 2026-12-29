# Testing & Verification — Solara-Rust

## Mandatory Quality Gates
Run these from the repository root before every commit:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

## Binary Smoke Checks
```bash
cargo run --bin solara-client -- --help
cargo run --bin solara-server -- --help
cargo run --bin solara-codegen -- --help
```

## CI Matrix (`.github/workflows/ci.yml`)
- **Format Check** (`ubuntu-latest`): `cargo fmt --all -- --check`
- **Build, Clippy & Test** (`ubuntu-latest` and `windows-latest`):
  - Default (online-only) & `--all-features` Clippy with `-D warnings`
  - Full workspace test suite (`cargo test --workspace --all-features`)
  - Debug build & `--help` smoke check of `solara-client`, `solara-server`, and `solara-codegen`

## Release Matrix (`.github/workflows/release.yml`)
Triggered on `v*` tags or manual `workflow_dispatch`:
- Builds optimized release archives for `solara-server` and `solara-client` on both Linux (`x86_64-unknown-linux-gnu`, `.tar.gz`) and Windows (`x86_64-pc-windows-msvc`, `.zip`).
- Publishes `SHA256SUMS.txt` alongside all 4 archives in a single GitHub Release.

## Desktop playtest · v0.1.4

Exercise title hit targets at 640×480 through 4K, local terms acceptance and cancellation, and persistence of audio settings. Mixer tests check overlapping stereo voices and silence after both finish. Physical audio devices and authenticated sessions need separate acceptance checks.
