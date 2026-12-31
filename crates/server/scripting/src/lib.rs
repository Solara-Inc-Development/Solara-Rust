//! Lightweight `.lua` script plugin loader and interpreter for Solara-Server.
//!
//! Allows server administrators to drop `.lua` plugin scripts into `plugins/*.lua` to add custom
//! commands, MOTD overrides, and chat filters/macros without recompiling Rust, while keeping
//! zero C toolchain dependencies across Windows and Linux builds.

pub mod wasm_sandbox;

pub use wasm_sandbox::{
    MAX_WASM_BYTES, MAX_WASM_MEMORY_PAGES, WasmError, WasmModule, WasmPlugin, load_wasm_plugins,
};

use server_api::{ChatEvent, CommandEvent, PluginMeta, ServerPlugin, StatusPingEvent};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use thiserror::Error;
use tracing::info;

#[derive(Debug, Error)]
pub enum ScriptError {
    #[error("I/O error loading Lua plugin: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid Lua plugin syntax at line {line}: {message}")]
    Syntax { line: usize, message: String },
}

/// Declarative + rule-driven Lua plugin compiled into fast in-memory hooks.
#[derive(Debug, Clone)]
pub struct LuaScriptPlugin {
    meta: PluginMeta,
    motd_override: Option<String>,
    custom_commands: HashMap<String, Vec<String>>,
    blocked_words: Vec<String>,
}

impl LuaScriptPlugin {
    /// Parses a Solara-Server `.lua` script source string.
    ///
    /// Supported clean Lua constructs:
    /// - `PLUGIN = { id = "...", name = "...", version = "...", author = "..." }` (or top-level `plugin_id = "..."`)
    /// - `motd = "..."`
    /// - `command("rules", "1. Be respectful\\n2. Have fun!")`
    /// - `block_word("spamword")`
    pub fn from_lua_source(fallback_id: &str, src: &str) -> Result<Self, ScriptError> {
        let mut id = fallback_id.to_owned();
        let mut name = fallback_id.to_owned();
        let mut version = "0.1.0".to_owned();
        let mut author = "ServerAdmin".to_owned();
        let mut motd_override = None;
        let mut custom_commands: HashMap<String, Vec<String>> = HashMap::new();
        let mut blocked_words = Vec::new();

        for (idx, raw_line) in src.lines().enumerate() {
            let line_no = idx + 1;
            let trimmed = strip_lua_comment(raw_line).trim();
            if trimmed.is_empty()
                || trimmed.starts_with("local ") && trimmed.ends_with('{')
                || trimmed == "}"
                || trimmed.starts_with("function ")
                || trimmed == "end"
            {
                continue;
            }

            if let Some(args) = parse_call(trimmed, "command") {
                let (cmd_name, reply) = split_two_string_args(args, line_no)?;
                let lines = reply
                    .split("\\n")
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect();
                custom_commands
                    .insert(cmd_name.trim_start_matches('/').to_ascii_lowercase(), lines);
                continue;
            }

            if let Some(args) = parse_call(trimmed, "block_word") {
                let word = unquote_lua_string(args.trim(), line_no)?;
                if !word.is_empty() {
                    blocked_words.push(word.to_ascii_lowercase());
                }
                continue;
            }

            if let Some((k, v)) = trimmed.trim_end_matches(',').split_once('=') {
                let key = k.trim().trim_start_matches("local ").trim();
                let val_raw = v.trim();
                if val_raw.starts_with('"') || val_raw.starts_with('\'') {
                    let val = unquote_lua_string(val_raw, line_no)?;
                    match key {
                        "plugin_id" | "id" => id = val,
                        "plugin_name" | "name" => name = val,
                        "plugin_version" | "version" => version = val,
                        "plugin_author" | "author" => author = val,
                        "motd" => motd_override = Some(val),
                        _ => {}
                    }
                }
            }
        }

        Ok(Self {
            meta: PluginMeta {
                id,
                name,
                version,
                authors: vec![author],
            },
            motd_override,
            custom_commands,
            blocked_words,
        })
    }

    /// Loads all `*.lua` scripts from `dir` (creating a default `welcome.lua` if the folder is new).
    pub fn load_directory(dir: &Path) -> Result<Vec<Self>, ScriptError> {
        if !dir.exists() {
            fs::create_dir_all(dir)?;
            let sample = dir.join("welcome.lua");
            fs::write(
                &sample,
                concat!(
                    "-- Solara-Server Lua Plugin Script (auto-loaded at startup)\n",
                    "plugin_id = \"solara-welcome-lua\"\n",
                    "plugin_name = \"WelcomeLua\"\n",
                    "plugin_version = \"1.0.0\"\n",
                    "plugin_author = \"Solara-Server\"\n\n",
                    "command(\"rules\", \"Solara-Server Rules:\\n1. Respect other players\\n2. Mine ores, craft gear & enjoy 20 TPS!\")\n",
                    "command(\"guide\", \"Quick Guide: Press E for inventory/crafting, T to chat, F to toggle walk/fly, R to respawn!\")\n",
                ),
            )?;
        }

        let mut loaded = Vec::new();
        let mut paths = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("lua") {
                paths.push(path);
            }
        }
        paths.sort();

        for path in paths {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("lua-script");
            let raw = fs::read_to_string(&path)?;
            let plugin = Self::from_lua_source(stem, &raw)?;
            info!(
                plugin = %plugin.meta.name,
                commands = plugin.custom_commands.len(),
                path = %path.display(),
                "loaded Lua script plugin"
            );
            loaded.push(plugin);
        }
        Ok(loaded)
    }
}

impl ServerPlugin for LuaScriptPlugin {
    fn meta(&self) -> PluginMeta {
        self.meta.clone()
    }

    fn on_status_ping(&self, event: &mut StatusPingEvent) {
        if let Some(motd) = &self.motd_override {
            event.description.clone_from(motd);
        }
    }

    fn on_chat(&self, event: &mut ChatEvent) {
        if self.blocked_words.is_empty() {
            return;
        }
        let lower = event.message.to_ascii_lowercase();
        if self.blocked_words.iter().any(|w| lower.contains(w)) {
            event.cancelled = true;
        }
    }

    fn on_command(&self, event: &mut CommandEvent) {
        if let Some(lines) = self.custom_commands.get(&event.command) {
            for line in lines {
                event
                    .response_lines
                    .push(line.replace("{player}", &event.sender_username));
            }
            event.handled = true;
        }
    }
}

fn strip_lua_comment(line: &str) -> &str {
    let mut in_quote: Option<char> = None;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if let Some(q) = in_quote {
            if ch == '\\' {
                i += 2;
                continue;
            }
            if ch == q {
                in_quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            in_quote = Some(ch);
        } else if ch == '-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn parse_call<'a>(line: &'a str, fn_name: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(fn_name)?.trim_start();
    let inner = rest.strip_prefix('(')?.strip_suffix(')')?;
    Some(inner.trim())
}

fn unquote_lua_string(raw: &str, line: usize) -> Result<String, ScriptError> {
    let bytes = raw.as_bytes();
    if bytes.len() < 2 {
        return Err(ScriptError::Syntax {
            line,
            message: "expected quoted Lua string".into(),
        });
    }
    let quote = bytes[0] as char;
    if (quote != '"' && quote != '\'') || bytes[bytes.len() - 1] as char != quote {
        return Err(ScriptError::Syntax {
            line,
            message: "mismatched Lua string quotes".into(),
        });
    }
    Ok(raw[1..raw.len() - 1].replace("\\\"", "\""))
}

fn split_two_string_args(args: &str, line: usize) -> Result<(String, String), ScriptError> {
    let mut in_quote: Option<char> = None;
    let bytes = args.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if let Some(q) = in_quote {
            if ch == '\\' {
                i += 2;
                continue;
            }
            if ch == q {
                in_quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            in_quote = Some(ch);
        } else if ch == ',' {
            let left = unquote_lua_string(args[..i].trim(), line)?;
            let right = unquote_lua_string(args[i + 1..].trim(), line)?;
            return Ok((left, right));
        }
        i += 1;
    }
    Err(ScriptError::Syntax {
        line,
        message: "expected two comma-separated string arguments".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn lua_plugin_handles_custom_commands_and_chat_filters() {
        let src = r#"
            -- Sample server Lua plugin
            plugin_id = "test-lua"
            plugin_name = "TestLua"
            plugin_version = "1.2.0"
            command("hello", "Welcome {player}!\nEnjoy Solara-Server!")
            block_word("badword")
        "#;
        let plugin = LuaScriptPlugin::from_lua_source("fallback", src).expect("parse lua");
        assert_eq!(plugin.meta().name, "TestLua");

        let mut cmd = CommandEvent {
            sender_username: "Alex".into(),
            sender_uuid: Uuid::nil(),
            is_op: false,
            command: "hello".into(),
            args: vec![],
            response_lines: vec![],
            handled: false,
        };
        plugin.on_command(&mut cmd);
        assert!(cmd.handled);
        assert_eq!(cmd.response_lines[0], "Welcome Alex!");

        let mut chat = ChatEvent {
            sender_username: "Alex".into(),
            sender_uuid: Uuid::nil(),
            message: "this contains BADWORD inside".into(),
            cancelled: false,
        };
        plugin.on_chat(&mut chat);
        assert!(chat.cancelled);
    }

    #[test]
    fn phase37_wasm_sandbox_executes_valid_module_and_blocks_unsafe_inputs() {
        // Hand-assembled minimal valid WASM module:
        // (module
        //   (type (func (param i32 i32) (result i32)))
        //   (func (export "add") (param i32 i32) (result i32)
        //     local.get 0 local.get 1 i32.add)
        //   (memory 1))
        let wasm: Vec<u8> = vec![
            0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // header
            0x01, 0x07, 0x01, 0x60, 0x02, 0x7F, 0x7F, 0x01, 0x7F, // type section
            0x03, 0x02, 0x01, 0x00, // func section
            0x05, 0x03, 0x01, 0x00, 0x01, // memory section (min 1 page)
            0x07, 0x07, 0x01, 0x03, b'a', b'd', b'd', 0x00, 0x00, // export "add"
            0x0A, 0x09, 0x01, 0x07, 0x00, 0x20, 0x00, 0x20, 0x01, 0x6A, 0x0B, // code
        ];
        let manifest =
            server_api::PluginManifestV2::sandboxed_default("wasm-add", "WasmAdd", "1.0.0");
        let plugin = WasmPlugin::from_bytes(manifest, &wasm).expect("parse valid wasm");
        assert_eq!(plugin.invoke_i32("add", &[19, 23]), Ok(Some(42)));
        assert_eq!(
            plugin.module().call_i32("add", &[1, 2], 1),
            Err(WasmError::OutOfFuel)
        );
        assert_eq!(
            WasmModule::parse(&[0xDE, 0xAD], 4).unwrap_err(),
            WasmError::InvalidHeader
        );

        // Disallow non-solara host import ("wasi::write")
        let bad_import: Vec<u8> = vec![
            0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // header
            0x02, 0x0E, 0x01, // import section len=14, count=1
            0x04, b'w', b'a', b's', b'i', // module "wasi"
            0x05, b'w', b'r', b'i', b't', b'e', // name "write"
            0x00, 0x00, // func import type 0
        ];
        assert!(matches!(
            WasmModule::parse(&bad_import, 4),
            Err(WasmError::DisallowedImport { .. })
        ));

        // Reject unsupported solara host imports instead of shifting function indices.
        let solara_import: Vec<u8> = vec![
            0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // header
            0x02, 0x0E, 0x01, // import section len=14, count=1
            0x06, b's', b'o', b'l', b'a', b'r', b'a', // module "solara"
            0x03, b'l', b'o', b'g', // name "log"
            0x00, 0x00, // func import type 0
        ];
        assert_eq!(
            WasmModule::parse(&solara_import, 4).unwrap_err(),
            WasmError::Malformed("host imports are not supported in sandbox VM")
        );

        // Reject crafted extra_locals = u32::MAX without allocating.
        let oom_locals: Vec<u8> = vec![
            0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // header
            0x01, 0x04, 0x01, 0x60, 0x00, 0x00, // () -> ()
            0x03, 0x02, 0x01, 0x00, // func 0 -> type 0
            0x0A, 0x0A, 0x01, 0x08, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F, 0x7F, 0x0B,
        ];
        assert_eq!(
            WasmModule::parse(&oom_locals, 4).unwrap_err(),
            WasmError::Malformed("too many function locals")
        );

        // Reject oversized 5th byte in LEB128 u32.
        let bad_leb: Vec<u8> = vec![
            0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // header
            0x01, 0x80, 0x80, 0x80, 0x80, 0x1F, // section len > u32::MAX
        ];
        assert!(matches!(
            WasmModule::parse(&bad_leb, 4),
            Err(WasmError::Malformed("LEB128 u32 overflow"))
        ));

        // Reject wrong argument count cleanly.
        let m = WasmModule::parse(&wasm, 4).expect("valid module");
        assert_eq!(
            m.call_i32("add", &[1], 100),
            Err(WasmError::Trap("argument count mismatch"))
        );

        // Reject negative linear memory address in i32.load.
        let neg_load: Vec<u8> = vec![
            0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // header
            0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7F, // () -> i32
            0x03, 0x02, 0x01, 0x00, // func 0
            0x05, 0x03, 0x01, 0x00, 0x01, // memory 1
            0x07, 0x07, 0x01, 0x03, b'b', b'a', b'd', 0x00, 0x00, // export "bad"
            0x0A, 0x09, 0x01, 0x07, 0x00, 0x41, 0x7C, 0x28, 0x02, 0x00,
            0x0B, // i32.const -4; i32.load
        ];
        let neg_mod = WasmModule::parse(&neg_load, 4).expect("parse neg_load");
        assert_eq!(
            neg_mod.call_i32("bad", &[], 100),
            Err(WasmError::Trap("memory OOB"))
        );

        // load_wasm_plugins checks file size before reading oversized file into memory.
        let dir = std::env::temp_dir().join(format!("solara_wasm_limit_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let f = std::fs::File::create(dir.join("huge.wasm")).expect("create huge");
        f.set_len((MAX_WASM_BYTES as u64) + 1).expect("set_len");
        assert!(matches!(
            load_wasm_plugins(&dir, &server_api::PermissionSet::default()),
            Err(WasmError::ModuleTooLarge(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);

        // Disallowed import after a solara import still reports DisallowedImport.
        let mixed_imports: Vec<u8> = vec![
            0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // header
            0x02, 0x1B, 0x02, // import section len=27, count=2
            0x06, b's', b'o', b'l', b'a', b'r', b'a', 0x03, b'l', b'o', b'g', 0x00, 0x00, 0x04,
            b'w', b'a', b's', b'i', 0x05, b'w', b'r', b'i', b't', b'e', 0x00, 0x00,
        ];
        assert!(matches!(
            WasmModule::parse(&mixed_imports, 4),
            Err(WasmError::DisallowedImport { module, .. }) if module == "wasi"
        ));

        // Returning i32 with an empty stack traps cleanly instead of returning Ok(None).
        let empty_ret: Vec<u8> = vec![
            0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // header
            0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7F, // () -> i32
            0x03, 0x02, 0x01, 0x00, // func 0
            0x07, 0x05, 0x01, 0x01, b'f', 0x00, 0x00, // export "f"
            0x0A, 0x04, 0x01, 0x02, 0x00, 0x0B, // empty body
        ];
        let er_mod = WasmModule::parse(&empty_ret, 4).expect("parse empty_ret");
        assert_eq!(
            er_mod.call_i32("f", &[], 100),
            Err(WasmError::Trap("missing return value"))
        );

        // Calling a () -> i32 helper past MAX_WASM_STACK_DEPTH traps instead of bypassing bound.
        let mut body = vec![0x00]; // 0 local groups
        for _ in 0..(crate::wasm_sandbox::MAX_WASM_STACK_DEPTH + 1) {
            body.extend_from_slice(&[0x10, 0x01]); // call helper
        }
        body.push(0x0B);
        let mut overflow_call: Vec<u8> = vec![
            0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // header
            0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7F, // () -> i32
            0x03, 0x03, 0x02, 0x00, 0x00, // func 0, func 1
            0x07, 0x05, 0x01, 0x01, b'f', 0x00, 0x00, // export "f" -> func 0
        ];
        let helper_body = [0x00, 0x41, 0x01, 0x0B]; // i32.const 1; end
        let sec_payload_len = 1 + (2 + body.len()) + (1 + helper_body.len());
        overflow_call.push(0x0A);
        overflow_call.push((sec_payload_len & 0x7F) as u8 | 0x80);
        overflow_call.push((sec_payload_len >> 7) as u8);
        overflow_call.push(0x02); // 2 bodies
        overflow_call.push((body.len() & 0x7F) as u8 | 0x80);
        overflow_call.push((body.len() >> 7) as u8);
        overflow_call.extend_from_slice(&body);
        overflow_call.push(helper_body.len() as u8);
        overflow_call.extend_from_slice(&helper_body);
        let oc_mod = WasmModule::parse(&overflow_call, 4).expect("parse overflow_call");
        assert_eq!(
            oc_mod.call_i32("f", &[], 10_000),
            Err(WasmError::Trap("value stack overflow"))
        );
    }
}
