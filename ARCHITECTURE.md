# Architecture — Solara-Rust

Solara-Rust is a **single Cargo workspace** (`24` members) producing **two independent native binaries** — `solara-client` and `solara-server` — that communicate solely via the standard **Minecraft: Java Edition** network protocol (currently `26.3`, protocol `777`).

```
Solara-Rust/
├── Cargo.toml                  # Unified workspace (edition 2024, GPL-3.0-only)
├── crates/
│   ├── client/                 # 10 client crates -> binary: solara-client
│   │   ├── data                # Generated block/item/entity/sound/effect/potion registries
│   │   ├── effects             # 40 status effect timers, movement/mining/vision modifiers
│   │   ├── progression         # Armor, XP bar, combat/progression UI state
│   │   ├── protocol            # Async TCP, framing, RSA/AES-128-CFB8, zlib, MC 26.3 codecs
│   │   ├── world               # Paletted chunks, JSON block models, atlas, fluids, meshing, physics
│   │   ├── ui                  # Pixel-font HUD, containers, recipe book, menus, options.txt, F3
│   │   ├── audio               # Pure-Rust OGG Vorbis (lewton) + 32-voice stereo spatial mixer
│   │   ├── particles           # Block break bursts, rain, potion clouds, Nether ambient emitters
│   │   ├── render              # wgpu pipelines (voxel, translucent, glint, skin, sky, entities, UI)
│   │   └── app                 # CLI, SessionConfig, singleplayer loopback supervisor, main loop
│   └── server/                 # 12 server crates -> binary: solara-server
│       ├── data                # Generated block/state schemas, items, entities, sounds, tags
│       ├── protocol            # Framing, RSA/AES-128-CFB8, Velocity/BungeeCord, MC 26.3 codecs
│       ├── world               # Multi-dimension chunks, Overworld/Nether worldgen, lighting, Anvil, fluids, portals, farming
│       ├── inventory           # ItemStacks, enchantments, brewing, containers, runtime datapack loader
│       ├── block-entity        # Chests, Double Chests, Furnaces/Smokers/Blast Furnaces, Brewing Stands
│       ├── effects             # All 40 mob effects and 46 potions
│       ├── entity              # Mobs, breeding/babies, vehicles (Boats/Minecarts/Horses), drops, XP orbs
│       ├── projectile          # Arrows, tipped arrows, splash/lingering potions, fishing bobbers
│       ├── command             # Command parsing, dispatch, and Tab completion
│       ├── api                 # Native Rust ServerPlugin trait
│       ├── scripting           # Zero-C Lua plugin loader (plugins/*.lua)
│       └── app                 # CLI, server.properties/solara-server.toml, TCP listener, 20 TPS region ticker
└── tools/
    ├── client-codegen          # Generates client registries from official --reports JSON
    └── server-codegen          # Generates server registries & 117 block-property schemas
```

> **Next Architectural Milestone (Phase 22):** Extract shared protocol framing, `VarInt`/NBT/crypto primitives, and generated registries into shared `crates/shared/{protocol,data}` crates with a single `tools/solara-codegen` tool to eliminate duplication and cut Minecraft version bump effort in half.

---

## Concurrency Separation

### Client (`solara-client`)
- **Network task (`tokio`)**: Async TCP I/O, compression, encryption, and packet decode/encode; communicates via bounded channels so frame rendering never blocks on sockets.
- **Worker pool (`rayon`)**: Chunk decoding, lighting lookup, 2D greedy opaque meshing, non-cube JSON model meshing, and sloped translucent fluid meshing.
- **Audio worker**: Dedicated stereo mixing thread consuming sound commands and streaming OGG Vorbis assets via `lewton`.
- **Render thread (`winit` + `wgpu`)**: Non-blocking GPU submission using mega-buffers, depth-sorted translucent pass, additive glint pass, player skin/cape pipeline, and pixel-space UI overlay.

### Server (`solara-server`)
- **Network tasks (`tokio`)**: Per-connection async TCP framing, rate limiting, packet size caps, RSA/AES encryption, and Velocity/BungeeCord handshake verification.
- **Regionized tick loop (`rayon`)**: Folia-style parallel region ticking across loaded dimensions (`Overworld`, `the_nether`, optional annex worlds) with steady `20 TPS` pacing and `/tps` profiling.
- **Persistence worker (`spawn_blocking`)**: Asynchronous Anvil `.mca` region reads/writes isolated per dimension (`region/`, `DIM-1/region/`) so disk I/O never stalls ticking.

---

## Wire Interoperability

Even though client and server share one repository, **no private or mandatory custom protocol extensions are allowed**. Both speak strictly standard Minecraft: Java Edition `26.3` (`777`) packets so:
- `solara-client` joins Vanilla, Paper, Purpur, Velocity, BungeeCord, and `solara-server`.
- `solara-server` accepts Vanilla, Fabric, NeoForge, and `solara-client`.
