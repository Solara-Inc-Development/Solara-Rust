# Solara-Rust Code Ownership Roadmap

This document tracks **actual code ownership** honestly across the `87` workspace crates (`~3.75M` LOC).

> **Important Legal & Engineering Reality:**
> - Earlier Phases 1–10 ([`SOLARA-10-PHASE-ROADMAP.md`](SOLARA-10-PHASE-ROADMAP.md)) added `solara_*` re-export facades, branding updates, and targeted fixes while leaving upstream Horizon (`LGPL-3.0-or-later`) implementations underneath.
> - **True independent ownership** requires replacing upstream modules from public specifications (or Solara's own `solara-rust-legacy` `v0.1.5` codebase, `~130K` LOC) rather than re-exporting or paraphrasing Horizon code.
> - Attribution and license notices (`LICENSE`, `LICENSES/`, `THIRD_PARTY_NOTICES.md`) **remain intact** under `LGPL-3.0-or-later`.

## Completed Solara-Original Assets & Modules

| Area | Files | Notes |
| --- | --- | --- |
| Brand marks & icons | `docs/media/brand/*`, `packaging/icons/*`, `crates/horizon-client/assets/horizon/textures/gui/mark.png` | Solara cyan→amber emblem + crisp 8×8 HUD pixel mark |
| Pre-resource bitmap font | `crates/horizon-theme/src/bitmap_font.rs` | Pure-Rust zero-dep 5×7 font for boot screen & Discord PNGs; removes all 14 bundled TTF fonts (`1.5 MB` saved) |
| Default menu look & branding | `crates/horizon-game/src/solara_brand.rs` | Centralizes `Solara-Rust` identity & installs `menu_style::NEUTRAL` (`Surfaces::Vanilla`, `fonts: None`) |
| 3D title edition banner | `tools/gen_title_edition.py`, `crates/horizon-client-render/src/title_edition/solara_rust_edition.obj` | Greedy-merged `SOLARA-RUST EDITION` mesh in classic vanilla stone-grey |
| Title screen splashes | `crates/horizon-client/src/solara_splashes.rs` | Original Solara-Rust yellow bouncing splash texts (resource-pack overrides preserved) |
| Server panel theme & social media | `crates/horizon-server/panel/panel.css`, `docs/media/readme/title-*.png`, `docs/media/brand/social/github-social-1280x640.png` | Solara deep-navy + cyan/amber aesthetic with system font stacks |
| Localization rebrand | `crates/horizon-client/assets/horizon/lang/*.json` | All 88 language files rebranded to `Solara-Rust` with placeholder parity preserved |
| Standalone legacy codebase (`v0.1.5`) | `/var/www/solara-minecraft/solara-rust-legacy` (tag `v0.1.5`) | `130,101` LOC original Solara-Rust client & server engine (available as a clean-room reference/source pool) |

## Wave 1 — Modular In-Tree Rewrites (5 Leaf Crates)

These 5 small leaf crates were decomposed and rewritten in-tree with `#![forbid(unsafe_code)]`, zero API breakage, and expanded edge-case tests.

> *Transparency note:* These were rewritten in the same workspace with visibility of the original public interfaces and test suites (not a blind two-room legal clean-room audit), so the repository remains under `LGPL-3.0-or-later` notices.

| Crate | Modules | Deps | Tests Passed |
| --- | --- | --- | --- |
| `horizon-java-properties` | `src/lib.rs`, `src/calendar.rs`, `src/escape.rs`, `src/reader.rs` | stdlib only | 9 unit + 2,000-case `round_trip.rs` |
| `horizon-controllers` | `src/lib.rs`, `src/pad_cursor.rs` | stdlib only | 2 unit (`origin()` + PNG header) |
| `horizon-test-macros` | `src/lib.rs` (preserves `build.rs`) | stdlib `proc_macro` | 6 doc-tests (default + `HORIZON_SKIP_DAILY_TESTS=1`) |
| `horizon-pregen-runner` | `src/lib.rs`, `src/format.rs`, `src/task.rs` | `horizon-hooks` | 5 unit (`total==0`/overshoot hardened) |
| `horizon-mcp` | `src/lib.rs`, `src/protocol.rs`, `src/transport.rs` | `serde_json` | 16 unit (both `2026-07-28` & `2025-06-18`) |

## Wave 2 — Modular In-Tree Rewrites (2 Leaf Crates)

| Crate | Modules | Deps | Tests Passed |
| --- | --- | --- | --- |
| `horizon-modrinth` | `src/lib.rs`, `src/url.rs`, `src/parse.rs` | `serde_json` | 8 unit |
| `horizon-splitscreen` | `src/lib.rs`, `src/tiling.rs`, `src/draft.rs`, `src/split_layout.rs`, `src/split_map.rs` | `winit` | 26 unit (`18` layout + `8` map) |

## Wave 3 — Modular In-Tree Rewrites (2 Leaf Crates)

| Crate | Modules | Deps | Tests Passed |
| --- | --- | --- | --- |
| `horizon-chat-filter` | `src/lib.rs`, `src/config.rs`, `src/filter.rs`, `src/guard.rs`, `src/log.rs`, `src/normalise.rs` | `horizon-server-files`, `serde`, `serde_json`, `toml` | 25 unit + `normalise_invariants.rs` |
| `horizon-pvp-hud` | `src/lib.rs`, `src/widgets.rs`, `src/metrics.rs`, `src/layout.rs`, `src/pvp_hud.rs` | `horizon-client-core` | 13 unit |

## Wave 4 — Modular In-Tree Rewrites & Hardening (7 Small Leaf & Platform Crates)

| Crate | Modules | Safety / Hardening | Tests Passed |
| --- | --- | --- | --- |
| `horizon-game-discovery` | `src/lib.rs`, `src/declarations.rs`, `src/hooks.rs`, `src/exports.rs`, `src/main.rs` | `#![forbid(unsafe_code)]` (lib + bin), removed `.unwrap()` on `file_stem()`, unique temp dirs in tests, duplicate logical `game-module-name` detection (allowing complementary `cfg` / `not(cfg)` pairs such as `friends.rs` / `friends_off.rs`) | 8 unit |
| `horizon-narrator` | `src/lib.rs`, `src/status.rs`, `src/narrator.rs`, `src/screen.rs`, `src/speech.rs`, `src/speech/*.rs` | `#[deny(unsafe_code)]` on `status.rs`/`narrator.rs`, poisoned-mutex recovery in `speech.rs`, removed `.expect()` & clamped non-finite volume in `speech/linux.rs` & `narrator.rs` | 24 unit |
| `horizon-hdr` | `src/lib.rs`, `src/device.rs`, `src/metadata.rs`, `src/vulkan_interop/mod.rs`, `src/vulkan_interop/validation.rs`, `src/wayland.rs` | `#[deny(unsafe_code)]` on `validation.rs`, sanitized non-finite/inverted HDR luminance values, enforces `VK_MAX_EXTENSION_NAME_SIZE - 1` (255 bytes) | 7 unit |
| `horizon-perf-share` | `src/lib.rs`, `src/http.rs`, `src/local.rs`, `src/share.rs` | `#![forbid(unsafe_code)]`, shared URL/bounded-read helpers (with file size pre-check and limit-accurate error message), rejects non-HTTP(S)/`"null"` CORS origins, strips existing `#fragment`, exact `REQUEST_HEAD` limit + delimiter slicing, fixed stale `user-agent` assertion | 9 unit (6 ignored daily) + 4 integration (`--include-ignored`) |
| `horizon-gamecontroller` | `src/lib.rs`, `src/profile.rs`, `src/macos.rs` | `#[cfg_attr(not(target_os = "macos"), forbid(unsafe_code))]`, clamps triggers `0..=1` and maps `NaN`/`±Inf` sticks & triggers to `0.0` | 7 unit (non-macOS host; `macos.rs` uncompiled here) |
| `horizon-official` | `src/lib.rs`, `src/main.rs` | `#![forbid(unsafe_code)]`, already minimal Solara-branded facade; added `MOD_LINKS`/idempotency unit tests | 2 unit + `horizon-extras` off/on check |
| `horizon-game` | `src/lib.rs`, `src/main.rs`, `src/solara_brand.rs` | `#![forbid(unsafe_code)]`, already minimal Solara-branded facade; added `solara_brand` unit test | 1 unit |

## Wave 5 — In-Tree Hardening & Safety Audits (5 Storage, Server-Files, Command & Protocol Crates)

Checked `/var/www/solara-minecraft/solara-rust-legacy` (`v0.1.5`) as a reference: legacy `config.rs`, `admin.rs`, and `crates/shared/protocol` (`10` files) do not implement Java-exact `Properties`, Gson HTML-safe JSON, lenient `SimpleDateFormat`, `durable::write_in_place` crash recovery, `OldUsersConverter`, full 26.3 packet enums, multi-version adapters (`1.20.2`–`26.4`), RSA/secure chat, item component codecs, or SRV/IPv6 resolution, so these crates were **hardened in-tree** to preserve full vanilla/crash-safety/protocol parity (not replaced from scratch).

| Crate | Modules Hardened | Safety / Hardening | Tests Passed |
| --- | --- | --- | --- |
| `horizon-server-files` | `src/lib.rs`, `src/json.rs`, `src/duration.rs`, `src/eula.rs`, `src/biome_regions.rs`, `src/old_users.rs`, `src/properties.rs`, `src/private_file.rs`, `src/mob_spawning.rs`, `src/chat_guard.rs`, `src/mod_http.rs` | `#![cfg_attr(not(windows), forbid(unsafe_code))]`, `checked_add` on `\uXXXX` escape parsing, ASCII-safe `dat_stem()` replacing potential UTF-8 char-boundary slicing in `old_users.rs`, `SystemEntropy::next_int(0)` zero-bound guard, unique scratch dirs in `private_file.rs`, expanded unit tests across JSON/duration/eula/biome_regions/mob_spawning/chat_guard/mod_http | 95 unit (1 ignored daily) + clippy clean |
| `horizon-chunk-codec` | `src/lib.rs`, `src/delta.rs`, `src/native.rs`, `src/tables.rs`, `src/rest.rs` | `#![forbid(unsafe_code)]`, removed `.expect()`/`.unwrap()` in `DeltaCodec::track` and `unwrap_map`, poisoned-`RwLock` recovery in `native.rs` & `tables.rs`, `checked_mul(8)` in `Reader::container`, `saturating_sub` in property bound check, malformed header/varint/delta-mask/LZ4-limit tests | 3 unit (`--no-default-features`) + 59 unit (1 ignored, default features) + clippy clean |
| `horizon-chunk-store` | `src/sector/alloc.rs`, `src/sector/format.rs`, `src/sector/mod.rs`, `src/sector/region.rs`, `src/sector/tests/mod.rs` | `checked_add` overflow guards + `start >= self.end` early return in `Alloc::free`, removed `.try_into().unwrap()` in `Root::decode`, `decode_index`, and `Commit::decode`, replaced unrecovered `.lock().unwrap()` / `.read().unwrap()` / `.write().unwrap()` across `sector/mod.rs` & `sector/region.rs` with fail-closed `io::Error` helpers (plus `PoisonError::into_inner` for pure in-memory `KindTable`/`tables` lookups and non-panicking `evict`/`finish`), removed `region.table(kind).unwrap()` in `maintain_locked` (now skips missing table via `?`) and `.expect()` in `region.rs::relocate` (now returns `corrupt` `io::Error`), added overflow/truncation & poisoned-lock tests covering `SectorStore`, `RegionWriter`, `KindTable`, `Region::tables`, `flush`, `heal`, and `region()` (`vfs.rs` still holds 2 Unix `libc` unsafe calls) | 140 unit (13 ignored) + clippy clean |
| `horizon-command` | `src/codec.rs`, `src/codec/slot_sources.rs`, `src/item.rs` | `#![forbid(unsafe_code)]` (existing), added `MAX_CODEC_DEPTH = 64` across predicates, item modifiers, loot tables, and slot sources; fixed `O(2^depth)` exponential recursive `either(...)` error blowup in `element_or_list` (reuse `first` instead of re-evaluating `element(t)` twice, `MAX_ERROR_BYTES = 65_535` cap, accurate `"; "` separator byte accounting) and `slot_sources::decode_depth`; removed `.expect()`/`.unwrap()` in `predicate_fields`, `loot_table_holder_set`, `slot_sources::typed`, and `item.rs::decoded_component_value`; added depth-limit, mixed/alternating combinator nesting, wide invalid list, and sub-limit error-size tests (`packrat.rs:448` still panics on internal unbound grammar rules) | 142 unit (1 ignored) + clippy clean |
| `horizon-protocol` | `src/connection/memory.rs`, `src/connection.rs`, `src/item/v1_20_3.rs`, `src/frame.rs`, `src/packets/play.rs`, `src/packets/play/commands.rs`, `src/adapter.rs`, `src/adapter/{legacy,session,client_session,translate}.rs`, `src/adapter/translate/{v1_20_2,v1_20_3,v1_21_1,v1_21_3,v1_21_4,v1_21_5,v1_21_8,v26_3}.rs`, `src/adapter/translate/v1_21_1/{boats,recipes}.rs` | `#![deny(unsafe_code)]` (existing; only `crypto/blocks.rs` allows ARMv8/x86 AES intrinsics), recovered poisoned `Mutex`/`Condvar` via `PoisonError::into_inner` in `connection/memory.rs` (preventing double-panic abort inside `Drop for End`), `connection.rs`, `item/v1_20_3.rs`, and all 14 `adapter/` production files (94 `.lock().unwrap()` sites via shared `adapter::lock_unpoison`); fixed TOCTOU lock-gap `[&data.id]` panic in `translate/v1_21_4.rs::entity_data`; replaced uncharged `(0..n).map(|_| r.string(32767)).collect()` in `NodeSuggestions::read` with `r.collect(r.remaining(), |r| r.string(32767))?`; charged `Vec<String>` backing storage in `BookPages::read`; removed dead duplicate `MAX_UNCOMPRESSED` arm in `frame::contents_into`; added poisoned-pipe, poisoned-session, poisoned-minecart, and truncated literal-suggestion tests | 946 unit (21 ignored) + clippy clean |

## Wave 6 Part 1 — In-Tree Hardening & Safety Audits (3 Anticheat, Anti-Dupe & Gameplay Crates)

Checked `/var/www/solara-minecraft/solara-rust-legacy` (`v0.1.5`): it has no anticheat or anti-dupe crates, and its server gameplay crates do not implement vanilla 26.3 logical-side parity (`allays`, `dim`, `lan/arrival_writes`, `cauldron_contents`, `class_tags`, `stats`, `tick_profile`), so these crates were **hardened in-tree** (not replaced from scratch).

| Crate | Modules Hardened | Safety / Hardening | Tests Passed |
| --- | --- | --- | --- |
| `horizon-anticheat` | `src/lib.rs`, `src/autoclicker.rs`, `src/combat.rs`, `src/rotation.rs`, `src/timer.rs`, `src/shadow.rs`, `src/world.rs`, `src/fp_guard.rs`, `src/cases.rs`, `src/export.rs` | `#![forbid(unsafe_code)]`; guarded `f64::clamp` panic on negative/`NaN` `max_latency_margin` in `check_reach_with_attr`; validated finiteness/sign in `check_hitbox_ray`, `Hop::moved`/`Hop::faked`, `RotationTracker::record`, `ClickTracker::judge` (plus `i64` arithmetic in `drift`), `Balance::tick_end_with_context`, `Shadow::add_at` (prevents permanent `NaN` window entries, validates `shadow_kick.is_finite()`, caps `shadow_ticks` at `MAX_SHADOW_TICKS = 100_000` in both `Config::check` and `Shadow::add_at`), `WorldTracker::on_dig_stop` (plus `saturating_sub` in `DigPackets`), `GraceState::grant`, `CircuitBreaker::record_flag`, `CaseStore::record_flag`/`label_case` (prevents `NaN` timestamps from merging backward into live cases or breaking `alert_agg` eviction, enforces `MAX_ALERT_AGG` hard cap, clamps `total_vl` to `f32::MAX`), and `Player::vl_at`/`flag_inner` (finite non-negative `decay`, finite `cap`, finite `restricted_until`); bounded `last_link` read via `.take(MAX_RECORD)`, used `checked_add(1)` in `verify_chain`, and rotated instead of duplicating `seq` at `u64::MAX` in `Exporter::with_clock`/`emit`; added 11 edge-case unit tests | 120 unit + clippy clean |
| `horizon-antidupe` | `src/lib.rs`, `src/wal.rs`, `src/wal/codec.rs`, `src/wal/history.rs`, `src/ledger.rs` | `#![forbid(unsafe_code)]`; added shared `lock_unpoison` / `read_unpoison` / `write_unpoison` helpers and replaced all production unrecovered `.lock().unwrap()` / `.get_mut().unwrap()` / `.read().unwrap()` / `.write().unwrap()` / `.wait_while(...).unwrap()` in `wal.rs` (including the enqueue-failure site at line 1166), `wal/history.rs` (including inside `Drop for IndexWriter`, removing double-panic abort risk), and `ledger.rs` (14 lock sites in `Ledger::open`, `impl Sink`, and `observe_census`; `Drop for Ledger` intentionally skips save when poisoned); replaced `.try_into().unwrap()` / `split_at_checked().unwrap()` in `wal.rs` & `wal/codec.rs` with `split_last_chunk::<4>()` / checked conversions; guarded `Allocator::reserve` (`checked_add`), `skip_through` (`saturating_add`), `length_damaged` (`checked_add(4)`), `health.wal_bytes`/`queued_bytes`/`Hashed::len` (`saturating_add`), `history.rs` `total` (`saturating_sub`), and `ledger.rs` (`reserve`, status count, `restored_ids` arithmetic + all 4 `active` lookup sites in `mark_missing`, collision handling, player reconciliation, and census diff); added poisoned-`WriterHealth`, poisoned-`Ledger::inner`, short-CRC, and `u32::MAX` bit-flip tests | 119 unit (2 ignored) + clippy clean |
| `horizon-gameplay` | `src/dim.rs`, `src/lan/arrival_writes.rs`, `src/allays.rs`, `src/cauldron_contents.rs`, `src/class_tags.rs`, `src/stats.rs`, `src/tick_profile.rs`, `src/minecarts.rs`, `src/wandering_trader.rs`, `src/api_values/block_state.rs` | `#![forbid(unsafe_code)]` (existing); recovered poisoned `EXTRA_DIMS` `RwLock` across all 6 read/write sites and replaced `.expect(...)` in `Dim::id`; recovered poisoned queue `Mutex` and removed `.unwrap()`/`.expect()` panics in `lan/arrival_writes.rs`; removed `allay.as_mut().unwrap()` (plus `saturating_sub`) in `allays.rs`, `integers.last().unwrap()` in `cauldron_contents.rs`, `tags.get_mut(...).unwrap()` in `class_tags.rs`, `kinds.get_mut(id).expect(...)` in `tick_profile.rs`, and `.expect("registry index")` in `api_values/block_state.rs`; converted recursive `class_tags::refers_to_class` to iterative stack traversal; used `saturating_sub`/`saturating_add` in `stats.rs` (`phantom_due`/`phantom_delay`) and `wandering_trader.rs` (`Spawner::due`); sanitized non-finite NBT `PushX`/`PushZ`/`explosion_power`/`explosion_speed_factor` in `minecarts.rs`; added poisoned-lock, deep-nesting, non-finite NBT, and extreme-delay unit tests | 130 unit + clippy clean |

## Remaining Queue (63 Hardening Pending / Full Independent Rewrites Still Open)

1. **Wave 5 & Wave 6 Part 1 (complete for in-tree hardening):** Full from-scratch replacement of hardened crates remains open if dropping `LGPL-3.0-or-later`.
2. **Wave 6 Part 2 — Worldgen & Dedicated Server:** `horizon-world`, `horizon-server` (and deeper audit of `horizon-gameplay` submodules / `horizon-antidupe/src/ledger.rs`).
3. **Wave 7 — Renderer, Shaders, Modding Runtime & Client Monolith:** `horizon-client-render`, `horizon-shaders`, `horizon-mod-*`, `horizon-client` (`~1.90M` LOC — requires true multi-crate decomposition into `solara-entity`, `solara-client-net`, `solara-client-lan`, `solara-client-ui`, `solara-client-app`).
4. **Vanilla-First Default (`horizon-extras` — DONE):** Horizon's optional addons/extras (cosmetics, emotes, Play with Friends hosting, Horizon Settings & Mods pages, animated reload overlay) are now **off by default** across `horizon-client`, `horizon-game`, and `horizon-mod-host` (`--features horizon-extras` opts back in). `options_ui::HORIZON_EXTRAS` also now defaults to `false` directly at definition (and `entry.rs` explicitly stores `cfg!(feature = "horizon-extras")`). All engine optimizations remain active.
5. **Legal Clean-Room Option:** If the goal is dropping `LGPL-3.0-or-later` completely rather than maintaining a Solara fork, build from a fresh specification-only repository reusing `solara-rust-legacy` (`v0.1.5`) and verified spec docs without reading Horizon implementation files.
