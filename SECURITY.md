# Security Policy & Invariants — Solara-Rust

## Untrusted Input Invariants
- Never use `.unwrap()` or `.expect()` when parsing network packets, NBT, chunk payloads, resource/data packs, `.lua` scripts, or user configuration files.
- Enforce bounded packet frame sizes (`max_packet_bytes`) and per-connection packet rate limits (`packet_rate_limit_per_sec`) on `solara-server`.
- Validate container slot indices, click modes, mining timing, and world folder paths (path-traversal guards in Singleplayer world creation/loading).

## Authentication & Cryptography
- **`solara-client` (online-mode only in production):** RSA key exchange, Mojang `sessionserver.mojang.com/session/minecraft/join` handshake, and `AES-128-CFB8` encrypted streams. Access tokens are redacted in `Debug` output and never logged. `dev-offline` is a non-default Cargo feature strictly for local CI/E2E tests.
- **`solara-server`:** Supports `online-mode=true` (RSA-1024 + Mojang `hasJoined` + `AES-128-CFB8`), `online-mode=false` (UUIDv3 `OfflinePlayer:<username>`), Velocity modern forwarding (HMAC-SHA256 verified), and BungeeCord IP forwarding.

## Remote Texture & Asset Safety
- Client skin and cape downloads strictly allow HTTPS URLs from `https://textures.minecraft.net/texture/...` only.
- Zero copyrighted Mojang assets are stored in Git or distributed in releases.

## Reporting Vulnerabilities
Please report security issues privately to the repository maintainers via GitHub Security Advisories or private contact rather than public issues.

## Desktop playtest · v0.1.4

Launchers should send the session token through an anonymous stdin pipe using `--token-stdin` and close the writer. Never log its contents. Command-line tokens remain available for compatibility and may be visible to other processes.
