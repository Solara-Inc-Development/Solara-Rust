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

/// Computes `(replace_start, replace_len, suggestions)` for MC `26.3` `ClientboundCommandSuggestionsPacket`.
pub fn complete_command_input(
    raw_input: &str,
    is_op: bool,
    online_players: &[String],
) -> (usize, usize, Vec<String>) {
    let has_slash = raw_input.starts_with('/');
    let body = raw_input.strip_prefix('/').unwrap_or(raw_input);
    let base_offset = usize::from(has_slash);

    if let Some((cmd_part, rest)) = body.split_once(' ') {
        let lower_cmd = cmd_part.to_ascii_lowercase();
        let arg_start = base_offset + cmd_part.len() + 1;
        // Complete only the first argument token if no second space yet
        if !rest.contains(' ')
            && let Some(spec) = BUILTIN_COMMANDS
                .iter()
                .find(|s| s.name == lower_cmd || s.aliases.contains(&lower_cmd.as_str()))
        {
            if spec.requires_op && !is_op {
                return (arg_start, rest.len(), Vec::new());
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
            return (arg_start, rest.len(), matches);
        }
        return (raw_input.len(), 0, Vec::new());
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
    (base_offset, body.len(), out)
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
}
