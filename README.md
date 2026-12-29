# Solara-Rust

**Solara-Rust** is a native Rust client & server distribution for **Minecraft: Java Edition**, maintained by **Solara-Inc-Development** (`https://github.com/Solara-Inc-Development/Solara-Rust`).

> **Attribution & License:** Solara-Rust is based on [**Horizon**](https://github.com/horizon-rust/horizon), originally created by the Horizon Team (founded by Ludovic Marie), and distributed under the **GNU Lesser General Public License v3.0 or later (`LGPL-3.0-or-later`)**. All original licenses, copyright headers, and third-party notices remain intact in [`LICENSE`](./LICENSE), [`LICENSES/`](./LICENSES/), and [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md). Code imported prior to Horizon's move from MIT remains available under [`LICENSES/MIT.txt`](./LICENSES/MIT.txt).
>
> The previous standalone Solara-Rust codebase (`v0.1.5`) is preserved on branch `legacy/solara-v0.1.5` and tag `v0.1.5`.

## Key Features
- **Full Vanilla Minecraft: Java Edition `26.4.1` Parity:** Survival, creative, hardcore, and spectator across every dimension — terrain, mobs, villagers, redstone, UI screens, containers, item icons, and audio.
- **Native Performance:** Pure Rust engine, fast startup, multi-core world/tick handling, distant terrain up to `1,024` chunks, HDR, controller support, dynamic lights, and shader packs.
- **Zero Mojang Asset Redistribution:** Solara-Rust ships zero Mojang `.jar`, texture, model, sound, or font files. `horizon-prepare` builds prepared resources locally from your own legitimate Minecraft: Java Edition installation.
- **Launcher Integration:** Exposes the official Launch API (`docs/api/launch.md`, `v0.1.3`) so **Solara Launcher** prepares resources and launches isolated instances cleanly over `--session-stdin`.
- **Dedicated Server & Modding:** Includes the standalone headless server (`horizon-server`), sandboxed WASM/Rust mod runtime, resource packs, and data packs.

## Official Disclaimer

`NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.`

Minecraft is a trademark of Mojang Synergies AB; its code and assets belong to Mojang and Microsoft under the [Minecraft EULA](https://www.minecraft.net/en-us/eula).
