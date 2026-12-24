# Changelog — Solara-Rust

## Unreleased — Phase 23, Phase 22 & Monorepo Unification (`Solara-Rust`)
- **Phase 23 (2026-12-24):** Nether Endgame & Utility across both client and server: Blaze, Ghast, Piglin gold-ingot bartering, Hoglin, Wither Skeleton (Wither effect melee), Wither boss (`soul_sand`/`soul_soil` T-pattern summon, spawn invulnerability, charged/regular Wither skulls, `BOSS_EVENT` bossbar sync & `nether_star` drop), Smithing Table (`MenuKind::Smithing`, Netherite upgrades preserving enchants/damage/custom name/trims, plus 18 trim patterns & 11 trim materials via `DATA_COMPONENT_TRIM_ID = 58`), Beacons (`MenuKind::Beacon`, tier `1..=4` pyramid solver, `SET_BEACON` `0x35`, 80-tick effect pulses, payment consumption & vertical sky beam rendering), plus client 3D models, bossbars, Smithing/Beacon GUIs & armor trim tooltips (`123/123` tests passing).
- **Phase 22 (2026-12-24):** Extracted shared `crates/shared/protocol` (`solara-protocol`, including stack-safe iterative NBT decoding, `VarInt`/`PacketReader`/`PacketWriter`, zlib framing, `AES-128-CFB8`, packet IDs & shared login/handshake wire types) and `crates/shared/data` (`solara-data`, consolidating generated MC `26.3` blocks with `117` schemas, items, entities, sounds, particles, effects & hitboxes), and merged `tools/client-codegen` + `tools/server-codegen` into unified `tools/solara-codegen` (`23` workspace members, `120/120` tests passing).
- **Monorepo Unification (2026-12-24):** Unified client (`solara-client`) and server (`solara-server`) into a single `Solara-Rust` Cargo workspace (`GPL-3.0-only`) with unified `.github/workflows/ci.yml` and `.github/workflows/release.yml` building both Linux and Windows artifacts + `SHA256SUMS.txt`.

## Prior Completed Milestones (`Phases 0–21`)
- **Phase 21 (2026-12-21):** Multi-dimension engine (`Overworld` / `the_nether`), `1:8` Nether portals, `5` Nether biomes, Fortresses, Bastions, Respawn Anchors, Nether fog/lighting, purple portal overlay & ambient particles.
- **Phase 20 (2026-12-15):** Boats/Chest Boats, Minecarts & rails, Horses/Donkeys/Mules + mount chest & jump bar, Leads & Fishing.
- **Phase 19 (2026-12-15):** Brewing Stand, all `40` mob effects, `46` potions, splash/lingering potion clouds & tipped arrows.
- **Phase 18 (2026-12-14):** Enchanting Table, Anvil, Grindstone, core enchantments, scrolling glint shader, XP orbs, farming/crops, Bone Meal, animal breeding, baby mobs & shears.
- **Phase 17 (2026-12-14):** Title screen, Singleplayer loopback (`127.0.0.1`), Multiplayer `servers.dat` + async pings, `options.txt`/keybinds, `F3` overlay, seeds, difficulty & admin commands.
- **Phase 16 (2026-12-07):** Pure-Rust `.ogg` audio (`lewton` + `sounds.json`), `SOUND`/`SOUND_ENTITY` dispatch & `64x64` player skins/capes.
- **Phase 15 (2026-12-07):** Cellular Water/Lava flow (`0..7`), sloped translucent fluid mesher, buckets, waterlogging, drowning air supply & fire/lava damage.
- **Phase 14 (2026-12-06):** `117` block-property schemas, placement resolution, runtime JSON block models, stitched `.mcmeta` atlas, biome colormaps & smooth lighting (AO).
- **Phase 13 (2026-12-02):** Runtime datapack loader (`1,669` recipes, `1,187` loot tables, `236` item tags), `eula=true` gate & Recipe Book sidebar.
- **Phase 12 (2026-12-02):** Interactive mouse container GUIs (`3x3` Crafting Table, Chest/Double Chest, Furnace/Smoker/Blast Furnace).
- **Phase 11 (2026-12-02):** Block hardness, tool tiers, `0..=9` crack overlay, durability bars & `Shift` sneak/sprint sync.
- **Phases 0–10 (2026-11-25 → 2026-11-28):** Core MC `26.3` (`777`) protocol, auth, proxy forwarding, parallel worldgen, lighting, Anvil `.mca`, regionized `20 TPS` tick loop, `wgpu`+`winit` renderer, greedy mesher, survival combat, mobs, crafting, Lua scripting, armor/XP/arrows, effects, beds, shields & dynamic lighting.
