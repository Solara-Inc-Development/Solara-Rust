# Security Policy

## Reporting a Vulnerability

Please report security issues privately through **GitHub Security Advisories** on `Solara-Inc-Development/Solara-Rust` rather than opening a public issue.

Include:
- Affected binary/crate and release tag (e.g. `solara-client v0.2.0`)
- Steps to reproduce or minimal proof of concept
- Impact summary (crash/DoS, path traversal, auth/session exposure, RCE, etc.)

## Security Baseline

- **Session handling:** Microsoft/Minecraft access tokens are passed only via `--session-stdin` (or `0600` `--session-file`), never on command-line arguments or logs.
- **Downloads & extraction:** Archives and assets are integrity-checked (`SHA-256` / `SHA-1`) with strict size caps and path-traversal / symlink rejection.
- **No bundled game files:** Prepared resources are built locally from the player's own licensed copy of Minecraft: Java Edition.
