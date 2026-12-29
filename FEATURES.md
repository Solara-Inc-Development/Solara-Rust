# Features — Solara-Rust

Summary of implemented features across **`solara-client`** and **`solara-server`** targeting Minecraft: Java Edition **`26.3`** (protocol **`777`**).

## Core Protocol, Networking & Auth
- [x] Status / Server List Ping, Configuration & Play state machines (`26.3`, protocol `777`)
- [x] Online-mode authentication (RSA key exchange, Mojang session verification, `AES-128-CFB8` stream encryption)
- [x] Server offline-mode (`online-mode=false`, UUIDv3)
- [x] Velocity modern forwarding (HMAC-SHA256) and BungeeCord IP forwarding (`solara-server`)
- [x] `32` synchronized registries and `773` network tags generated from official `--reports`
- [x] Packet size bounds & per-connection rate limiting
- [x] ACL management (`ops.json`, `whitelist.json`, `banned-players.json`, `banned-ips.json`)

## World, Dimensions & Persistence
- [x] Multi-dimension engine (`DimensionKind::Overworld` `24` sections `Y=-64..320` w/ skylight; `DimensionKind::Nether` `16` sections `Y=0..256` w/ zero skylight; `DimensionKind::End` `16` sections `Y=0..256` w/ skylight)
- [x] Shared MC `26.3` biome registry (`67` biomes in `solara_data::biomes`), parallel `rayon` Overworld 6D multi-noise generator (`56` Overworld biomes incl. `dappled_forest`, `cherry_grove`, `pale_garden`, oceans, badlands, jungles, swamps & cave biomes `lush_caves`/`dripstone_caves`/`deep_dark`/`sulfur_caves` in `4x4x4` `PalettedContainer(64)` palettes), ores, caves, biome trees/features, Watchtower Ruins, Desert Wells, Strongholds, Monster Dungeons, Abandoned Mineshafts, Amethyst Geodes, Desert Pyramids, Jungle Temples, Igloos (w/ optional basement), Witch Huts & Ruined Portals
- [x] Live client `F3` biome name lookup, `BiomeColormaps` (`sky_rgb`, `fog_rgb`, grass/foliage/water overrides for all `67` biomes) & Overworld/Nether/End `BiomeAmbient` particles (`CherryPetals`, `PaleLeaves`, `AutumnLeaves`, `SnowFlakes`, `SporeBlossom`, `SulfurMist`, `SculkMotes`, `SwampFireflies`, `DesertDust`, `EndMotes`)
- [x] Nether generator (`5` MC `26.3` biomes, lava ocean `Y=31`, ancient debris/quartz/gold, glowstone, fungi/shroomlight, basalt columns, Fortresses, Bastion Remnants)
- [x] The End generator (main `end_stone` island, `5x5` obsidian arrival platform, `10` obsidian pillars w/ iron-bar cages & crystal pedestals, central bedrock exit portal fountain, `dragon_egg`, End Gateways, Outer End islands, Chorus plants, End Cities & End Ships)
- [x] `1:8` Nether Portals (frame ignition `4x5`–`23x23`, break cascade, safe destination builder), Respawn Anchors (`0..=4`), Eyes of Ender & `12`-frame End Portals
- [x] Fast BFS Sky & Block lighting + dynamic torch/glowstone/lava/fire re-lighting
- [x] Async Anvil (`.mca`) region saving isolated per dimension (`region/`, `DIM-1/region/`, `DIM1/region/`) + optional `--annex` world
- [x] Cellular Water (`5`-tick) & Lava (`30`-tick Overworld / `10`-tick Nether) flow, infinite water, cobble/stone/obsidian generation, water evaporation in Nether, buckets & waterlogging
- [x] Farming (hoe tilling, hydration, wheat/carrots/potatoes/beetroots, random-tick growth, Bone Meal)

## Rendering, Audio, UI & Menus (`solara-client`)
- [x] Native `wgpu` + `winit` renderer (Vulkan / DirectX 12, Windows & Linux)
- [x] Dual-path `rayon` mesher: 2D greedy opaque cubes + non-cube JSON block models + sloped translucent fluid pass
- [x] Single-VBO GPU mega-buffer + `multi_draw_indexed_indirect`
- [x] Stitched `.mcmeta` animated texture atlas, biome colormaps & per-vertex smooth lighting / AO
- [x] Dynamic Day/Sunset/Night sky & fog, underwater/lava fog, Nether crimson-ember fog/lighting, End void-purple sky/fog, animated purple Nether Portal overlay & Nether biome ambient particles
- [x] Scrolling additive enchantment glint shader (`glint.wgsl`)
- [x] Pure-Rust `.ogg` Vorbis audio (`lewton`) + `sounds.json` catalog + 32-voice stereo spatial mixer + category volume sliders
- [x] `64x64` classic/slim player skins & capes (strict `https://textures.minecraft.net/texture/...` fetch)
- [x] Title screen, Singleplayer local loopback launcher (`127.0.0.1`), Multiplayer `servers.dat` + async pings, Options/keybinds (`options.txt`), `Esc` pause menu & two-column `F3` debug screen
- [x] Pixel-font HUD (hearts, hunger, armor, oxygen bubbles, XP bar, mount jump bar, 40 effect badges, on-fire overlay, death/respawn screen, `E` inventory, Recipe Book, `T`/`/` chat & Tab-complete)

## Gameplay, Survival, Vehicles & Plugins
- [x] Block hardness, tool tiers, `0..=9` crack overlay, durability bars, `Shift` sneak/ledge-guard & sprint sync
- [x] Interactive mouse container GUIs (`3x3` Crafting Table, Chest/Double Chest, Ender Chest, Shulker Box, Furnace/Smoker/Blast Furnace, Enchanting Table, Anvil, Grindstone, Brewing Stand, Smithing Table, Beacon, Mount chests)
- [x] Runtime datapack loader (`1,669` recipes, `1,187` block loot tables, `236` item tags) gated behind `eula=true`
- [x] All `40` vanilla mob effects, `46` potions, splash/lingering potion clouds & tipped arrows
- [x] Enchanting (9 core enchantments, bookshelf power `0..=15`), Anvil repair/combine/rename, Grindstone disenchant & XP orbs
- [x] `8` Overworld mobs, melee PvP/PvE combat, shields, bows/arrows, animal breeding, baby mobs & Sheep shearing
- [x] Boats & Chest Boats, Minecarts & rail variants, Horses/Donkeys/Mules (taming, saddle, armor, chest, jump), Leads & Fishing
- [x] Nether mobs & endgame: Blaze, Ghast, Piglin bartering, Hoglin, Wither Skeleton, Wither boss (`soul_sand` T-pattern summon, `BOSS_EVENT` bossbar, Wither skulls & `nether_star`), Smithing upgrades/trims (`18` patterns, `11` materials, `DATA_COMPONENT_TRIM_ID = 58`) & Beacons (pyramid levels `1..=4`, `SET_BEACON`, effect pulses & sky beams)
- [x] The End & Ender Dragon: Eyes of Ender, Strongholds, End Portal activation, `10` End Crystals (healing beams, backlash damage & placement), multi-phase Ender Dragon AI (`Circling`, `Strafing`, `Charging`, `Perching`, `Dying` ascension finale w/ exit portal, `dragon_egg` & `500` XP), `DragonFireball`, Endermen, Endermite, articulated flapping dragon 3D rig & death rays
- [x] Outer End, Elytra & Modes: End Gateways, Outer End islands/cities/ships, Chorus Fruit teleport, Shulkers & homing Shulker Bullets (`Levitation`), Ender Chests, Shulker Boxes, Ender Pearls, Elytra + Firework boost, Advancements (`L` screen + toasts), Stats, Hardcore hearts/death-to-Spectator & Spectator HUD
- [x] Redstone Signal Graph & Components: `0..=15` wire decay & BFS propagation, strong/weak power, Redstone Torches (+ burnout), Repeaters (delay `1..=4` + locking), Comparators (compare/subtract + analog container reads), Levers, Buttons, Pressure Plates (normal & weighted), Daylight Detectors (normal/inverted), Target Blocks (arrow hit pulse), Redstone Lamps (emissive `15`), redstone-driven Iron/Wood Doors/Trapdoors/Fence Gates, client wire tint & component models
- [x] Pistons, Containers & Automation: Pistons & Sticky Pistons (`12`-block push/pull solver w/ slime & honey stickiness + quasi-connectivity), Observers (`2`-gt pulse), Hoppers (`MenuKind::Hopper = 16`, `8`-tick cooldown, locking, pull/push/pickup), Droppers & Dispensers (`MenuKind::Generic3x3 = 6`, arrow launch), Crafters (`MenuKind::Crafter = 7`, `3x3` redstone auto-craft), Note Blocks (`16` instruments, `0..=24` pitch), Jukeboxes (music disc playback/eject), client GUIs & component models
- [x] Villages, Villagers, Trading & Raids: modular biome Villages & Pillager Outposts, all `15` villager professions (`0..=14`) & `7` biome outfits, tier `1..=5` trades w/ restock/gossip/Hero of the Village discounts, `MenuKind::Merchant` (`19`) GUI & `MERCHANT_OFFERS`/`SELECT_TRADE` protocol, Wandering Trader, Iron Golem defense, Pillager/Vindicator/Evoker/Ravager/Witch raiders, multi-wave Raids (`/raid`) w/ red notched bossbar, Totem of Undying fatal-damage save (`ENTITY_EVENT` `35`) & client 3D models
- [x] Oceans, Monuments, Conduits & Tridents: Shipwrecks, Ocean Monuments (prismarine/sea-lantern/gold/wet-sponge), Ocean Ruins, Buried Treasure (`/treasure`), Conduit frame solver (`16..=42` blocks -> `32..=96` radius, `CONDUIT_POWER` + hostile zap), Sponge water absorption BFS, Guardian/Elder Guardian/Drowned/Dolphin/Turtle/Squid/Glow Squid mobs, `WorldThrownTrident` (`Loyalty`, `Riptide`, `Channeling`) & client 3D aquatic models
- [x] Woodland Mansions, Ancient Cities, Sculk & Warden: dark-oak multi-story Woodland Mansions, underground Ancient Cities (reinforced deepslate frame + wool walkways + soul lanterns), `VibrationKind` (`1..=15`) sensors w/ sneak muffling & wool occlusion, Catalyst spread, Shrieker warning (`0..=4` -> `DARKNESS` + Warden), `WardenBrain` anger & Sonic Boom (`10` unblockable dmg), `Allay` & `Vex` mobs, client pulsing `DARKNESS` overlay & 3D entity models
- [x] Trial Chambers, Vaults, Breeze, Bogged, Wind Charges & Mace: copper-and-tuff Trial Chambers atrium worldgen, normal & ominous Trial Spawners (`35507..=35518`), per-player Vaults & Ominous Vaults (`35519..=35550`, `HEAVY_CORE`, `FLOW`/`BOLT` trims & `OMINOUS_BOTTLE` -> `TRIAL_OMEN`), `Breeze` (jump AI, wind charge barrage & projectile deflection), `Bogged` (shearable for mushrooms), `WorldWindCharge` (radial knockback & non-iron redstone/copper-bulb toggling), Mace fall-distance smash curve (`DENSITY`, `BREACH`, `WIND_BURST` bounce), `6` Trial advancements & client 3D models
- [x] Pure-Rust Plugin SDK v2 & Sandboxed WASM Runtime: `server-api::sdk_v2` (deny-by-default `PermissionSet`, `PluginManifestV2`, `MultiWorldHost` & permission-checked `PluginHostContext`) and zero-C `server-scripting::wasm_sandbox` (`.wasm` validator, `2 MiB`/page/stack/fuel caps, non-`solara` import rejection, fuel-metered MVP interpreter, `WasmPlugin` & `load_wasm_plugins`)
- [x] Custom Datapacks, `/reload`, `.mcfunction`, Resource Packs, Languages & Unicode Fonts: `server-command::functions` (`pack.mcmeta`, `#load`/`#tick` tags, recursion-guarded `.mcfunction` execution, `/reload`, `/function`, `/datapack`), shared `solara-protocol::resource_pack` (`ResourcePackPush`/`ResourcePackResponse` codecs + URL/SHA-1 safety validators), `client-ui::i18n` (`LanguageCatalog`, `ResourcePackStack` w/ hot-reload generation, `ServerPackPrompt`) & `glyph_5x7_unicode` fallback
- [x] Creative Inventory, Brigadier, Scoreboards, Teams, Bossbars, Tab List, Titles & World Border: MC `26.3` `COMMANDS` (`0x10`) Brigadier tree encoder, `ScoreboardSystem` (objectives/display slots/top-15 sidebar/teams), `BossBarSystem`, `TabListState`, `TitleState` (title/subtitle/action bar), `WorldBorderState` (linear lerp + edge warning/damage), `CommandBlockEntity` (Impulse/Chain/Repeat), `StructureBlockEntity` (Save/Load `1..=48`), `CreativeTab` (`1,658` items + search), `SET_CREATIVE_MODE_SLOT` (`0x39`) validation, `PICK_ITEM_FROM_BLOCK` (`0x24`) & matching `client-ui` HUD overlays
- [x] Complete Entities (`161/161`), Particles (`128/128`) & Utility Blocks: explicit `solara_data::entity_catalog` (`0..=160` hitboxes/categories/health/swatches) & `server-entity::catalog`, `solara_data::particle_catalog` (`0..=127`) & `client-particles::spawn_mc_particle`, client scaled procedural fallback models (+ `LIGHTNING_BOLT`/`ITEM_FRAME`/`GLOW_ITEM_FRAME`/`PAINTING`), Signs & Hanging Signs (front/back/glow/wax), Lecterns & Books (comparator `1..=15`), Banners & Loom (`6` layers), Stonecutter recipes, Maps & Cartography Table (zoom/lock/clone), Campfires (`4` slots/`600` gt), Candles (`1..=4`, light `3 * count`), Copper oxidation/waxing/scraping, Decorated Pots, Chiseled Bookshelves (`6` slots, comparator `1..=6`), Bundles (`64`-unit weight pouch) & `Lectern`/`Loom`/`Cartography`/`Stonecutter` menu layouts (`17`/`18`/`23`/`24`)
- [x] Explosions & Physics Entities: raycasted explosions w/ blast resistance (bedrock/obsidian/water shielding), chain TNT detonation, Primed TNT (`flint_and_steel`), Creeper proximity fuse/blast, Beds (Nether & End), Respawn Anchors (Overworld), End Crystal blasts, gravity Falling Blocks (`sand`, `gravel`, `anvil` damage, `dragon_egg`, concrete powder), Armor Stands (place, equip swap, 2-hit break), plus client explosion particles & `TNT`/`FALLING_BLOCK`/`ARMOR_STAND` models
- [x] Native Rust `ServerPlugin` API (`server-api`) & zero-C `.lua` plugin scripting (`server-scripting`)
- [x] Folia-style regionized `20 TPS` tick loop, `/tps` profiler & core admin commands (`/seed`, `/difficulty`, `/gamemode`, `/tp`, `/give`, `/kill`, `/enchant`, `/effect`, `/weather`, `/time`, `/world`)

## Desktop playtest · v0.1.4

The client includes an alpine valley backdrop, amber hotbar selection, desktop menu controls and native stereo effects. The connection screen and server list constrain long text to the available space.
