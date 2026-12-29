# Architecture — Solara-Rust

Solara-Rust is a **single Cargo workspace** (`23` members) producing **two independent native binaries** — `solara-client` and `solara-server` — that communicate solely via the standard **Minecraft: Java Edition** network protocol (currently `26.3`, protocol `777`).

```
Solara-Rust/
├── Cargo.toml                  # Unified workspace (edition 2024, GPL-3.0-only)
├── crates/
│   ├── shared/                 # 2 shared core crates
│   │   ├── data                # Generated MC 26.3 blocks (117 schemas), 67 biomes, villager professions, items, entities, sounds, particles, effects & hitboxes
│   │   └── protocol            # Shared VarInt, PacketReader/Writer, zlib framing, iterative NBT, AES-128-CFB8, packet IDs & handshake/login codecs
│   ├── client/                 # 9 client crates -> binary: solara-client
│   │   ├── effects             # 40 status effect timers, movement/mining/vision modifiers & DARKNESS vignette
│   │   ├── progression         # Armor, XP bar, advancements/toasts, stats, combat/progression UI state
│   │   ├── protocol            # Async TCP, RSA login, Configuration sync, Play/Survival/Merchant/Beacon codecs
│   │   ├── world               # Paletted chunks, biome colormaps, JSON block models, atlas, fluids, redstone tint, meshing, physics
│   │   ├── ui                  # Pixel-font HUD, containers (incl. Merchant/Smithing/Beacon/Hopper/Crafter/Shulker), bossbars, recipe book, menus, options.txt, F3
│   │   ├── audio               # Pure-Rust OGG Vorbis (lewton) + 32-voice stereo spatial mixer
│   │   ├── particles           # Block break bursts, explosions, rain, potion clouds, biome ambient emitters
│   │   ├── render              # wgpu pipelines (voxel, translucent, glint, skin, sky/Nether/End, articulated entities, UI)
│   │   └── app                 # CLI, SessionConfig, singleplayer loopback supervisor, main loop
│   └── server/                 # 11 server crates -> binary: solara-server
│       ├── protocol            # Server Configuration/Play codecs, synchronized registries & Velocity forwarding
│       ├── world               # Multi-dimension chunks, 6D biome router, Overworld/Nether/End worldgen, structures, lighting, Anvil, fluids, redstone, automation, physics_sim, ocean, deep_dark, trial_chamber
│       ├── inventory           # ItemStacks, enchantments, brewing, smithing/trims, containers, runtime datapack loader
│       ├── block-entity        # Chests, Ender Chests, Shulker Boxes, Furnaces, Brewing Stands, Beacons, Hoppers, Dispensers/Droppers, Crafters, Jukeboxes
│       ├── effects             # All 40 mob effects and 46 potions
│       ├── entity              # Mobs, bosses (Wither, Ender Dragon), villagers/trades/raids, Warden, Breeze/Bogged, aquatic mobs, vehicles, advancements
│       ├── projectile          # Arrows, tipped arrows, potions, fishing bobbers, Ender Pearls, Eyes of Ender, Dragon Fireballs, Shulker Bullets, Tridents, Wind Charges
│       ├── command             # Command parsing, dispatch, and Tab completion
│       ├── api                 # Native Rust ServerPlugin trait
│       ├── scripting           # Zero-C Lua plugin loader (plugins/*.lua)
│       └── app                 # CLI, server.properties/solara-server.toml, TCP listener, 20 TPS region ticker
└── tools/
    └── solara-codegen          # Unified generator for packets, 117 block schemas, registries, items, entities, sounds, particles & effects
```

> **Completed Architectural Milestone (Phase 22):** Extracted shared protocol framing, `VarInt`, stack-safe iterative NBT, crypto primitives, generated block tables, and registries into `crates/shared/{protocol,data}` with unified `tools/solara-codegen`.

---

## Concurrency Separation

### Client (`solara-client`)
- **Network task (`tokio`)**: Async TCP I/O, compression, encryption, and packet decode/encode; communicates via bounded channels so frame rendering never blocks on sockets.
- **Worker pool (`rayon`)**: Chunk decoding, lighting lookup, 2D greedy opaque meshing, non-cube JSON model meshing, and sloped translucent fluid meshing.
- **Audio worker**: Dedicated stereo mixing thread consuming sound commands and streaming OGG Vorbis assets via `lewton`.
- **Render thread (`winit` + `wgpu`)**: Non-blocking GPU submission using mega-buffers, depth-sorted translucent pass, additive glint pass, player skin/cape pipeline, and pixel-space UI overlay.

### Server (`solara-server`)
- **Network tasks (`tokio`)**: Per-connection async TCP framing, rate limiting, packet size caps, RSA/AES encryption, and Velocity/BungeeCord handshake verification.
- **Regionized tick loop (`rayon`)**: Folia-style parallel region ticking across loaded dimensions (`Overworld`, `the_nether`, `the_end`, optional annex worlds) with steady `20 TPS` pacing and `/tps` profiling.
- **Persistence worker (`spawn_blocking`)**: Asynchronous Anvil `.mca` region reads/writes isolated per dimension (`region/`, `DIM-1/region/`, `DIM1/region/`) so disk I/O never stalls ticking.

---

## Wire Interoperability

Even though client and server share one repository, **no private or mandatory custom protocol extensions are allowed**. Both speak strictly standard Minecraft: Java Edition `26.3` (`777`) packets so:
- `solara-client` joins Vanilla, Paper, Purpur, Velocity, BungeeCord, and `solara-server`.
- `solara-server` accepts Vanilla, Fabric, NeoForge, and `solara-client`.

## Desktop playtest · v0.1.4

Menu drawing and hit testing share physical rectangles. The renderer uploads a bundled original landscape as an sRGB texture. A process-wide audio endpoint (WASAPI through CPAL on Windows, miniaudio on Linux) pulls stereo PCM from the mixer. Producers submit voices through a bounded queue.
