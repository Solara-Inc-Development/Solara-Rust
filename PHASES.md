# Phases — Solara-Rust (`Phase 0–40`)

Unified **7-stage, 41-phase** playable-first roadmap covering both **`solara-client`** and **`solara-server`** in every phase.

> **Current Status:** `All Stages 0–6 (Phases 0–40)` **Complete** — released **`v0.1.0`** (`23` workspace members, `191/191` tests passing).

---

## Stage 0 — Core Engine & Basic Survival (`Phases 0–10`)

| Phase | Milestone | Status |
| :---: | :--- | :---: |
| `0–5` | MC `26.3` (`777`) protocol, RSA/AES auth, Velocity/BungeeCord forwarding, `rayon` worldgen, 24-section BFS lighting, Anvil `.mca`, regionized `20 TPS` ticker, `wgpu`+`winit` renderer, 2D greedy meshing, GPU mega-buffer | Done |
| `6` | Modular multi-crate split, generated registries (`1,658` items, `161` entities, `1,991` sounds, `128` particles, `40` effects), survival combat, mob AI, pixel-font HUD | Done |
| `7` | Ores, drops/pickup, crafting, `E` inventory & `T` chat bar, `WorldClock` day/night sky, held hand, OS WAV audio, Lua `server-scripting` | Done |
| `8` | 5 biomes, watchtowers/wells, chests & furnaces, 8 mobs, weather rain, 3D particles, swimming, `F5` camera | Done |
| `9` | Armor protection & HUD, XP levels & bar, 3D bow/arrow projectiles, doors/ladders, 25 recipes | Done |
| `10` | Core status effects, golden apples, beds & night-skip, shields, gold smelting, dynamic torch/glowstone lighting | Done |

## Stage 1 — Fully Playable Core (`Phases 11–18`)

| Phase | Milestone | Status |
| :---: | :--- | :---: |
| `11` | Block hardness, tool tiers, `0..=9` crack overlay, item durability bars & `Shift` sneak/sprint sync | Done |
| `12` | Interactive mouse container GUIs (`3x3` crafting, chests, double chests, furnaces/smokers/blast furnaces) | Done |
| `13` | Runtime datapack loader (`1,669` recipes, `1,187` loot tables, `236` item tags), `eula=true` gate & Recipe Book sidebar | Done |
| `14` | Full block-state placement (`117` schemas), JSON block models, stitched `.mcmeta` atlas, biome colormaps & smooth lighting (AO) | Done |
| `15` | Cellular Water/Lava flow (`0..7`), sloped translucent fluid mesher, buckets, waterlogging, oxygen/drowning, fire/lava damage | Done |
| `16` | Pure-Rust `.ogg` audio (`sounds.json` + 32-voice spatial mixer), `SOUND`/`SOUND_ENTITY` dispatch & `64x64` player skins/capes | Done |
| `17` | Title screen, Singleplayer loopback (`127.0.0.1`), Multiplayer `servers.dat` + async pings, `options.txt`/keybinds, `F3` overlay & admin commands | Done |
| `18` | Enchanting Table, Anvil, Grindstone, core enchantments, scrolling glint shader, XP orbs, farming/crops, Bone Meal, breeding/baby mobs & shears | Done |

## Stage 2 — Unification & Beat-the-Game Progression (`Phases 19–25`)

| Phase | Milestone | Status |
| :---: | :--- | :---: |
| `19` | Brewing Stand, all `40` vanilla mob effects, `46` potions, splash/lingering clouds & tipped arrows | Done |
| `20` | Boats & Chest Boats, Minecarts & rail variants, Horses/Donkeys/Mules + mount chest/jump bar, leads & fishing | Done |
| `21` | Multi-dimension engine, The Nether (`1:8` portals, 5 biomes, Fortresses, Bastions, Respawn Anchor), Nether fog/lighting, portal overlay & biome particles | Done |
| `22` | **Shared Core Extraction** — Extract shared `solara-protocol` & `solara-data` crates + unified `tools/solara-codegen` | Done |
| `23` | **Nether Endgame & Utility** — Blaze, Ghast, Piglin bartering, Hoglin, Wither Skeleton, Smithing (Netherite + trims), Wither boss + bossbar & Beacons | Done |
| `24` | **The End & Ender Dragon** — Eyes of Ender, strongholds, End portal, `the_end` dimension + End sky, obsidian pillars/crystals & Ender Dragon AI/rig | Done |
| `25` | **Outer End, Elytra & Modes** — End gateways/cities/ships, Shulkers + boxes, Ender Chests/Pearls, Elytra + fireworks, Advancements + toasts, stats, Hardcore & Spectator | Done |

## Stage 3 — Redstone & Simulation (`Phases 26–28`)

| Phase | Milestone | Status |
| :---: | :--- | :---: |
| `26` | Redstone signal graph, dust `0..15`, torches, repeaters, comparators, levers/buttons/plates, daylight/target/lamps & iron doors | Done |
| `27` | Pistons & sticky pistons (`12`-block solver), slime/honey, hoppers, droppers, dispensers, crafter, observers, note blocks & jukeboxes | Done |
| `28` | Explosions (TNT, creeper, beds, crystals), falling blocks, armor stands & explosion particles | Done |

## Stage 4 — Full World & Structures (`Phases 29–33`)

| Phase | Milestone | Status |
| :---: | :--- | :---: |
| `29` | Multi-noise router (`50+` surface/cave biomes, colormaps, ambient particles) & core structures (dungeons, mineshafts, geodes, temples, igloos, witch huts, ruined portals) | Done |
| `30` | Jigsaw villages, `15` villager professions, trading/restock/gossip, wandering trader, iron golems, outposts, illagers, raids & totem | Done |
| `31` | Oceans, shipwrecks, treasure maps, monuments, guardians/lasers, conduits & tridents/riptide | Done |
| `32` | Woodland mansions, ancient cities, sculk system, darkness shader & Warden | Done |
| `33` | Trial chambers, vaults, Breeze, Bogged, wind charges, Mace & latest release parity tracking | Done |

## Stage 5 — Complete Content, UI & Extensibility (`Phases 34–37`)

| Phase | Milestone | Status |
| :---: | :--- | :---: |
| `34` | Remaining entities (`161/161`) & particles (`128/128`), signs, books/lecterns, banners/loom, stonecutter, maps/cartography, campfires, candles, copper, pots, chiseled bookshelves & bundles | Done |
| `35` | Creative inventory, pick-block, structure/command blocks, full Brigadier tree, scoreboards, teams, bossbars, tab list, titles & world border | Done |
| `36` | Custom datapacks + `/reload`, functions, resource pack selector + hot reload, server pack prompt, languages & unicode fonts | Done |
| `37` | Pure-Rust Plugin SDK v2 & sandboxed WASM runtime (permissions, multi-world API) | Done |

## Stage 6 — Performance, Parity & Production Launch (`Phases 38–40`)

| Phase | Milestone | Status |
| :---: | :--- | :---: |
| `38` | Server extreme optimization — SIMD worldgen/lighting, lock-free region queues, zero-alloc buffers, dynamic view distance, `1,000+` bot stress (`< 5 ms` p95 MSPT) | Done |
| `39` | Client extreme optimization — Hi-Z occlusion, SIMD meshing, staging ring-buffer, compact distant chunks & zero-alloc frame loop | Done |
| `40` | Differential parity & fuzzing suite (Vanilla/Paper/Velocity), tagged `v0.1.0` releases & `solara-launcher` integration | Done |

## Desktop playtest · v0.1.4

Post-release maintenance covers the menu redesign, native audio, explicit local world terms and launcher session input. The original development phases are unchanged.
