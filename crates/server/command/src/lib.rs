//! Brigadier-style command catalog and `Tab` auto-completion engine for Solara-Server.

pub mod brigadier;
pub mod functions;
pub mod systems;

pub use brigadier::{
    ArgParser, BrigadierNode, BrigadierNodeKind, BrigadierTree, NODE_ARGUMENT, NODE_EXECUTABLE,
    NODE_LITERAL, NODE_REDIRECT, NODE_ROOT, build_default_brigadier_tree,
};
pub use functions::{
    FunctionError, FunctionRegistry, MAX_COMMANDS_PER_FUNCTION, MAX_FUNCTION_CALL_DEPTH,
    McFunction, PackMeta, ReloadSummary, parse_pack_mcmeta,
};
pub use systems::{
    BossBarSystem, CustomBossBar, DisplaySlot, PlayerTeam, ScoreObjective, ScoreboardSystem,
    TabListState, TitleState, WorldBorderState,
};

#[derive(Debug, Clone, Copy)]
pub struct CommandSpec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub usage: &'static str,
    pub requires_op: bool,
    pub arg_hints: &'static [&'static str],
    pub completes_players: bool,
}

pub static BUILTIN_COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "help",
        aliases: &["?"],
        usage: "/help",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "list",
        aliases: &[],
        usage: "/list",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "tps",
        aliases: &["mspt"],
        usage: "/tps",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "plugins",
        aliases: &["pl"],
        usage: "/plugins",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "seed",
        aliases: &[],
        usage: "/seed",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "gamemode",
        aliases: &["gm"],
        usage: "/gamemode <survival|creative|adventure|spectator>",
        requires_op: false,
        arg_hints: &["survival", "creative", "adventure", "spectator"],
        completes_players: false,
    },
    CommandSpec {
        name: "tp",
        aliases: &[],
        usage: "/tp <x> <y> <z>",
        requires_op: false,
        arg_hints: &[],
        completes_players: true,
    },
    CommandSpec {
        name: "setblock",
        aliases: &[],
        usage: "/setblock <x> <y> <z> <block>",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "heal",
        aliases: &[],
        usage: "/heal",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "feed",
        aliases: &[],
        usage: "/feed",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "kill",
        aliases: &[],
        usage: "/kill",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "spawnmob",
        aliases: &["summon"],
        usage: "/spawnmob <pig|cow|sheep|chicken|horse|donkey|mule|zombie|skeleton|spider|creeper>",
        requires_op: false,
        arg_hints: &[
            "pig", "cow", "sheep", "chicken", "horse", "donkey", "mule", "zombie", "skeleton",
            "spider", "creeper",
        ],
        completes_players: false,
    },
    CommandSpec {
        name: "give",
        aliases: &[],
        usage: "/give <item> [count]",
        requires_op: false,
        arg_hints: &[
            "stone",
            "cobblestone",
            "oak_planks",
            "oak_log",
            "glass",
            "glowstone",
            "diamond_sword",
        ],
        completes_players: false,
    },
    CommandSpec {
        name: "clear",
        aliases: &[],
        usage: "/clear",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "craft",
        aliases: &[],
        usage: "/craft <recipe>",
        requires_op: false,
        arg_hints: &[
            "oak_planks",
            "stick",
            "crafting_table",
            "wooden_pickaxe",
            "wooden_sword",
            "stone_pickaxe",
            "stone_sword",
            "iron_ingot",
            "iron_pickaxe",
            "iron_sword",
            "diamond_pickaxe",
            "diamond_sword",
            "torch",
            "furnace",
            "chest",
            "cooked_beef",
            "bow",
            "arrow",
            "ladder",
            "oak_door",
            "iron_helmet",
            "iron_chestplate",
            "iron_leggings",
            "iron_boots",
            "diamond_chestplate",
            "gold_ingot",
            "golden_apple",
            "shield",
            "red_bed",
            "diamond_helmet",
        ],
        completes_players: false,
    },
    CommandSpec {
        name: "recipes",
        aliases: &[],
        usage: "/recipes",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "inv",
        aliases: &["inventory"],
        usage: "/inv",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "time",
        aliases: &[],
        usage: "/time <day|noon|sunset|night|ticks>",
        requires_op: false,
        arg_hints: &["day", "noon", "sunset", "night"],
        completes_players: false,
    },
    CommandSpec {
        name: "weather",
        aliases: &[],
        usage: "/weather <clear|rain|thunder>",
        requires_op: false,
        arg_hints: &["clear", "rain", "thunder"],
        completes_players: false,
    },
    CommandSpec {
        name: "xp",
        aliases: &["experience"],
        usage: "/xp <points>",
        requires_op: false,
        arg_hints: &["10", "50", "100"],
        completes_players: false,
    },
    CommandSpec {
        name: "enchant",
        aliases: &[],
        usage: "/enchant <enchantment> [level]",
        requires_op: false,
        arg_hints: &[
            "efficiency",
            "feather_falling",
            "fortune",
            "mending",
            "power",
            "protection",
            "sharpness",
            "silk_touch",
            "unbreaking",
        ],
        completes_players: false,
    },
    CommandSpec {
        name: "effect",
        aliases: &[],
        usage: "/effect <effect_name|clear> [seconds] [amplifier]",
        requires_op: false,
        arg_hints: &[
            "speed",
            "slowness",
            "haste",
            "mining_fatigue",
            "strength",
            "instant_health",
            "instant_damage",
            "jump_boost",
            "nausea",
            "regeneration",
            "resistance",
            "fire_resistance",
            "water_breathing",
            "invisibility",
            "blindness",
            "night_vision",
            "hunger",
            "weakness",
            "poison",
            "wither",
            "health_boost",
            "absorption",
            "saturation",
            "glowing",
            "levitation",
            "luck",
            "unluck",
            "slow_falling",
            "conduit_power",
            "dolphins_grace",
            "bad_omen",
            "hero_of_the_village",
            "darkness",
            "trial_omen",
            "raid_omen",
            "wind_charged",
            "weaving",
            "oozing",
            "infested",
            "breath_of_the_nautilus",
            "clear",
        ],
        completes_players: false,
    },
    CommandSpec {
        name: "rules",
        aliases: &[],
        usage: "/rules",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "guide",
        aliases: &[],
        usage: "/guide",
        requires_op: false,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "save",
        aliases: &[],
        usage: "/save",
        requires_op: true,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "op",
        aliases: &[],
        usage: "/op <player>",
        requires_op: true,
        arg_hints: &[],
        completes_players: true,
    },
    CommandSpec {
        name: "deop",
        aliases: &[],
        usage: "/deop <player>",
        requires_op: true,
        arg_hints: &[],
        completes_players: true,
    },
    CommandSpec {
        name: "kick",
        aliases: &[],
        usage: "/kick <player> [reason]",
        requires_op: true,
        arg_hints: &[],
        completes_players: true,
    },
    CommandSpec {
        name: "ban",
        aliases: &[],
        usage: "/ban <player> [reason]",
        requires_op: true,
        arg_hints: &[],
        completes_players: true,
    },
    CommandSpec {
        name: "pardon",
        aliases: &[],
        usage: "/pardon <player>",
        requires_op: true,
        arg_hints: &[],
        completes_players: false,
    },
    CommandSpec {
        name: "whitelist",
        aliases: &[],
        usage: "/whitelist <add|remove> <player>",
        requires_op: true,
        arg_hints: &["add", "remove"],
        completes_players: false,
    },
    CommandSpec {
        name: "difficulty",
        aliases: &[],
        usage: "/difficulty [peaceful|easy|normal|hard]",
        requires_op: true,
        arg_hints: &["peaceful", "easy", "normal", "hard"],
        completes_players: false,
    },
];

const MAX_COMMAND_SUGGESTIONS: usize = 128;
const MAX_COMPLETION_INPUT_BYTES: usize = 4096;

/// Computes `(replace_start, replace_len, suggestions)` using UTF-16 code unit indices
/// matching MC `26.3` `ClientboundCommandSuggestionsPacket`.
pub fn complete_command_input(
    raw_input: &str,
    is_op: bool,
    online_players: &[String],
) -> (usize, usize, Vec<String>) {
    let raw_utf16_len = raw_input.encode_utf16().count();
    if raw_input.len() > MAX_COMPLETION_INPUT_BYTES {
        return (raw_utf16_len, 0, Vec::new());
    }
    let has_slash = raw_input.starts_with('/');
    let body = raw_input.strip_prefix('/').unwrap_or(raw_input);
    let base_offset = usize::from(has_slash);

    if let Some((cmd_part, rest)) = body.split_once(' ') {
        let lower_cmd = cmd_part.to_ascii_lowercase();
        let arg_start = base_offset + cmd_part.encode_utf16().count() + 1;
        let rest_utf16_len = rest.encode_utf16().count();
        // Complete only the first argument token if no second space yet
        if !rest.contains(' ')
            && let Some(spec) = BUILTIN_COMMANDS
                .iter()
                .find(|s| s.name == lower_cmd || s.aliases.contains(&lower_cmd.as_str()))
        {
            if spec.requires_op && !is_op {
                return (arg_start, rest_utf16_len, Vec::new());
            }
            let prefix = rest.to_ascii_lowercase();
            let mut matches: Vec<String> = spec
                .arg_hints
                .iter()
                .filter(|h| h.starts_with(&prefix))
                .map(|&s| s.to_owned())
                .collect();
            if spec.completes_players {
                for p in online_players {
                    if p.to_ascii_lowercase().starts_with(&prefix) {
                        matches.push(p.clone());
                    }
                }
            }
            matches.sort();
            matches.truncate(MAX_COMMAND_SUGGESTIONS);
            return (arg_start, rest_utf16_len, matches);
        }
        return (raw_utf16_len, 0, Vec::new());
    }

    let prefix = body.to_ascii_lowercase();
    let mut out = Vec::new();
    for spec in BUILTIN_COMMANDS {
        if spec.requires_op && !is_op {
            continue;
        }
        if spec.name.starts_with(&prefix) {
            out.push(spec.name.to_owned());
        }
    }
    out.sort();
    out.truncate(MAX_COMMAND_SUGGESTIONS);
    (base_offset, body.encode_utf16().count(), out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_completer_suggests_root_commands_and_subarguments() {
        let (start, len, list) = complete_command_input("/ga", false, &[]);
        assert_eq!((start, len), (1, 2));
        assert_eq!(list, vec!["gamemode"]);

        let (s2, l2, sub) = complete_command_input("/spawnmob z", false, &[]);
        assert_eq!((s2, l2), (10, 1));
        assert_eq!(sub, vec!["zombie"]);
        let (_, _, hsub) = complete_command_input("/spawnmob h", false, &[]);
        assert_eq!(hsub, vec!["horse"]);

        let (_, _, op_targets) =
            complete_command_input("/kick Sol", true, &["SolaraAlpha".into(), "Other".into()]);
        assert_eq!(op_targets, vec!["SolaraAlpha"]);

        let (_, _, diff_cmds) = complete_command_input("/dif", true, &[]);
        assert_eq!(diff_cmds, vec!["difficulty"]);

        let (_, _, diff_args) = complete_command_input("/difficulty p", true, &[]);
        assert_eq!(diff_args, vec!["peaceful"]);
    }

    #[test]
    fn phase35_brigadier_tree_scoreboards_teams_bossbars_titles_and_worldborder_work() {
        let tree = build_default_brigadier_tree();
        let roots = tree.root_literals();
        for expected in [
            "scoreboard",
            "team",
            "bossbar",
            "title",
            "worldborder",
            "gamemode",
        ] {
            assert!(
                roots.contains(&expected),
                "missing root literal /{expected}"
            );
        }
        let encoded = tree.encode_payload();
        assert!(encoded.len() > 200);

        let mut sb = ScoreboardSystem::default();
        assert!(sb.add_objective("kills", "playerKillCount", "TOP KILLS"));
        sb.set_display(DisplaySlot::Sidebar, Some("kills"));
        assert!(sb.set_score("kills", "Alice", 5));
        assert_eq!(sb.add_score("kills", "Bob", 9), Some(9));
        let (title, rows) = sb.sidebar_snapshot().expect("sidebar");
        assert_eq!(title, "TOP KILLS");
        assert_eq!(rows[0], ("Bob".into(), 9));

        assert!(sb.add_team("red", "Red Team", [235, 64, 52, 255]));
        if let Some(t) = sb.teams.get_mut("red") {
            t.prefix = "[RED] ".into();
        }
        assert!(sb.join_team("red", "Alice"));
        assert_eq!(sb.format_player_name("Alice"), "[RED] Alice");

        let mut bb = BossBarSystem::default();
        assert!(bb.add("solara:event", "Event Boss"));
        if let Some(bar) = bb.bars.get_mut("solara:event") {
            bar.value = 25;
            bar.max_value = 100;
            assert!((bar.progress() - 0.25).abs() < 0.001);
        }

        let mut titles = TitleState::default();
        titles.show_title("VICTORY");
        titles.show_subtitle("Wave 5 Cleared");
        titles.show_action_bar("+100 XP");
        assert!(titles.ticks_remaining > 0 && titles.action_bar_ticks > 0);
        titles.clear();
        assert!(titles.title.is_empty() && titles.action_bar.is_empty());

        let mut wb = WorldBorderState::default();
        wb.set_size(100.0, 0);
        assert!(wb.is_inside(49.0, 0.0));
        assert!(!wb.is_inside(55.0, 0.0));
        assert_eq!(wb.outside_damage_per_sec(60.0, 0.0), 1.0);
        wb.set_size(200.0, 10);
        for _ in 0..10 {
            wb.tick();
        }
        assert!((wb.diameter - 200.0).abs() < 0.001);
    }

    #[test]
    fn phase36_datapack_reload_and_mcfunction_recursion_guard_work() {
        let dir = std::env::temp_dir().join(format!("solara-p36-dp-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let fn_dir = dir.join("demo/data/demo/function");
        let tag_dir = dir.join("demo/data/demo/tags/function");
        std::fs::create_dir_all(&fn_dir).expect("mkdir fn");
        std::fs::create_dir_all(&tag_dir).expect("mkdir tag");
        std::fs::write(
            dir.join("demo/pack.mcmeta"),
            r#"{"pack":{"pack_format":48,"description":"Demo Pack"}}"#,
        )
        .expect("mcmeta");
        std::fs::write(
            fn_dir.join("greet.mcfunction"),
            "# comment\nsay hello\nfunction demo:sub\n",
        )
        .expect("greet");
        std::fs::write(fn_dir.join("sub.mcfunction"), "/say nested\n").expect("sub");
        std::fs::write(tag_dir.join("load.json"), r#"{"values":["demo:greet"]}"#)
            .expect("load tag");

        let mut reg = FunctionRegistry::default();
        let summary = reg.reload_from_dir(&dir);
        assert_eq!(summary.packs_loaded, 1);
        assert_eq!(summary.functions_loaded, 2);
        assert_eq!(summary.load_entries, 1);

        let mut ran = Vec::new();
        let n = reg
            .execute("demo:greet", &mut |cmd| {
                ran.push(cmd.to_string());
                true
            })
            .expect("exec");
        assert_eq!(n, 2);
        assert_eq!(ran, vec!["say hello", "say nested"]);

        // Infinite recursion must stop cleanly with MaxDepthExceeded
        reg.insert_function("demo:loop", "function demo:loop\n");
        assert_eq!(
            reg.execute("demo:loop", &mut |_| true),
            Err(FunctionError::MaxDepthExceeded)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn brigadier_and_systems_handle_invalid_and_extreme_inputs() {
        let mut tree = build_default_brigadier_tree();
        assert_eq!(tree.validate(), Ok(()));
        let count_before = tree.nodes().len();
        assert_eq!(tree.add_literal(999_999, "orphan", true), tree.root_index());
        assert_eq!(
            tree.add_argument(999_999, "x", ArgParser::Integer, true),
            tree.root_index()
        );
        assert_eq!(tree.nodes().len(), count_before);

        // UTF-16 offset handling for non-ASCII completion input and oversized input cap.
        let (s, l, matches) = complete_command_input("/tp é", false, &["élan".into()]);
        assert_eq!((s, l), (4, 1));
        assert_eq!(matches, vec!["élan"]);
        let huge = format!("/{}", "a".repeat(10_000));
        let (hs, hl, hmatches) = complete_command_input(&huge, true, &[]);
        assert_eq!((hs, hl, hmatches.len()), (10_001, 0, 0));

        // TitleState fade timing overflow must saturate instead of panicking.
        let mut title = TitleState {
            fade_in: u32::MAX,
            stay: 10,
            fade_out: 20,
            ..Default::default()
        };
        title.show_title(&"🎉".repeat(2000));
        assert_eq!(title.ticks_remaining, u32::MAX);
        assert!(title.title.len() <= 4096);

        // Bossbar precision and extreme values.
        let mut bb = BossBarSystem::default();
        assert!(!bb.add("", "empty"));
        assert!(bb.add("solara:huge", "Huge"));
        let bar = bb.bars.get_mut("solara:huge").expect("bar");
        bar.value = i32::MIN;
        bar.max_value = i32::MAX;
        assert_eq!(bar.progress(), 0.0);
        bar.value = 16_777_216;
        bar.max_value = 16_777_217;
        assert!(bar.progress() <= 1.0);
        bar.max_value = 0;
        assert_eq!(bar.progress(), 0.0);

        // Scoreboard saturating arithmetic and empty-name guards.
        let mut sb = ScoreboardSystem::default();
        assert!(!sb.add_objective("", "dummy", "bad"));
        assert!(sb.add_objective("pts", "dummy", "Points"));
        assert!(sb.set_score("pts", "Alice", i32::MAX));
        assert_eq!(sb.add_score("pts", "Alice", 50), Some(i32::MAX));
        assert!(sb.set_score("pts", "Bob", i32::MIN));
        assert_eq!(sb.add_score("pts", "Bob", -50), Some(i32::MIN));

        // WorldBorder rejects NaN and clamps Inf/extreme values without poisoning state.
        let mut wb = WorldBorderState::default();
        wb.set_size(100.0, 0);
        wb.set_size(f64::NAN, 0);
        assert_eq!(wb.diameter, 100.0);
        wb.set_size(f64::INFINITY, 0);
        assert_eq!(wb.diameter, 59_999_968.0);
        wb.set_size(f64::NEG_INFINITY, 0);
        assert_eq!(wb.diameter, 1.0);
        assert!(!wb.is_inside(f64::NAN, 0.0));
        assert!(!wb.is_inside(f64::INFINITY, 0.0));
        assert_eq!(wb.outside_damage_per_sec(f64::NAN, 0.0), 0.0);
        assert_eq!(wb.outside_damage_per_sec(f64::INFINITY, 0.0), 0.0);
        let huge_dmg = wb.outside_damage_per_sec(1e308, 0.0);
        assert!(huge_dmg.is_finite() && huge_dmg > 0.0);
        wb.damage_buffer = f64::NAN;
        assert_eq!(wb.outside_damage_per_sec(500.0, 0.0), 0.0);
    }

    #[test]
    fn mcfunction_bounds_cycle_dag_budget_and_symlink_guards_work() {
        // Oversized pack.mcmeta is rejected cleanly.
        let big_json = format!(
            r#"{{"pack":{{"pack_format":48,"description":"{}"}}}}"#,
            "x".repeat(functions::MAX_PACK_MCMETA_BYTES)
        );
        assert!(parse_pack_mcmeta("big", &big_json).is_none());

        // Oversized lines and NUL control characters are dropped; truncation avoids partial line.
        let long_line = format!(
            "say {}",
            "a".repeat(functions::MAX_FUNCTION_LINE_BYTES + 10)
        );
        let src = format!("{long_line}\nsay bad\0cmd\nsay ok\n");
        let parsed = McFunction::parse("demo:test", &src);
        assert_eq!(parsed.lines, vec!["say ok"]);

        let mut huge_src = "say keep\n".repeat(10);
        huge_src.push_str(&"x".repeat(functions::MAX_FUNCTION_FILE_BYTES));
        huge_src.push_str("say tail");
        let truncated = McFunction::parse("demo:trunc", &huge_src);
        assert!(!truncated.lines.iter().any(|l| l.starts_with('x')));
        assert!(!truncated.lines.iter().any(|l| l == "say tail"));

        // Indirect cycle fails immediately with MaxDepthExceeded.
        let mut reg = FunctionRegistry::default();
        reg.insert_function("demo:a", "function demo:b\n");
        reg.insert_function("demo:b", "function demo:a\n");
        assert_eq!(
            reg.execute("demo:a", &mut |_| true),
            Err(FunctionError::MaxDepthExceeded)
        );

        // Diamond DAG exponential blowup is halted by global command budget.
        let mut dag = FunctionRegistry::default();
        dag.insert_function("d:l0", "say leaf\n");
        for i in 1..=20 {
            let prev = i - 1;
            dag.insert_function(
                &format!("d:l{i}"),
                &format!("function d:l{prev}\nfunction d:l{prev}\n"),
            );
        }
        assert_eq!(
            dag.execute("d:l20", &mut |_| true),
            Err(FunctionError::MaxDepthExceeded)
        );

        // Invalid resource IDs are rejected cleanly.
        assert_eq!(
            reg.execute("demo:../escape", &mut |_| true),
            Err(FunctionError::NotFound("demo:../escape".into()))
        );
        assert_eq!(
            reg.execute("demo:bad\0id", &mut |_| true),
            Err(FunctionError::NotFound("demo:bad\0id".into()))
        );

        // Symlinked .mcfunction and malformed UTF-8 files are skipped on reload.
        let dir = std::env::temp_dir().join(format!("solara-fn-sec-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let fn_dir = dir.join("pack/data/demo/function");
        std::fs::create_dir_all(&fn_dir).expect("mkdir");
        std::fs::write(fn_dir.join("bad_utf8.mcfunction"), [0xFF, 0xFE, 0xFD]).expect("bad utf8");
        std::fs::write(fn_dir.join("ok.mcfunction"), "say safe\n").expect("ok");
        #[cfg(unix)]
        {
            let outside = dir.join("secret.mcfunction");
            std::fs::write(&outside, "say leaked\n").expect("secret");
            let _ = std::os::unix::fs::symlink(&outside, fn_dir.join("link.mcfunction"));
        }
        let mut sec_reg = FunctionRegistry::default();
        let summary = sec_reg.reload_from_dir(&dir);
        assert_eq!(summary.functions_loaded, 1);
        assert!(sec_reg.functions.contains_key("demo:ok"));
        assert!(!sec_reg.functions.contains_key("demo:link"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
