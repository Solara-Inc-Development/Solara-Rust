//! Phase 36 client localization (`lang/*.json`), resource pack selector stack & hot reload,
//! and server resource pack confirmation prompt state.

use std::collections::HashMap;
use uuid::Uuid;

/// Lightweight runtime localization catalog with built-in clean-room `en_us` fallback.
#[derive(Debug, Clone)]
pub struct LanguageCatalog {
    pub active_code: String,
    entries: HashMap<String, String>,
}

impl Default for LanguageCatalog {
    fn default() -> Self {
        Self::new("en_us")
    }
}

impl LanguageCatalog {
    pub fn new(code: &str) -> Self {
        let mut entries = HashMap::new();
        entries.insert("menu.singleplayer".into(), "Singleplayer".into());
        entries.insert("menu.multiplayer".into(), "Multiplayer".into());
        entries.insert("menu.options".into(), "Options".into());
        entries.insert("menu.quit".into(), "Quit Game".into());
        entries.insert("options.resourcepack".into(), "Resource Packs".into());
        entries.insert("options.language".into(), "Language".into());
        Self {
            active_code: code.to_string(),
            entries,
        }
    }

    /// Parses and merges a Minecraft-format JSON language map (`{"key": "value"}`).
    pub fn load_json_overlay(&mut self, lang_code: &str, json_src: &str) -> Result<usize, String> {
        let map: HashMap<String, String> =
            serde_json::from_str(json_src).map_err(|e| e.to_string())?;
        let count = map.len();
        self.active_code = lang_code.to_string();
        for (k, v) in map {
            self.entries.insert(k, v);
        }
        Ok(count)
    }

    pub fn translate<'a>(&'a self, key: &'a str) -> &'a str {
        self.entries.get(key).map(String::as_str).unwrap_or(key)
    }

    /// Simple `%s` / `%1$s` positional formatter matching MC lang strings.
    pub fn translate_fmt(&self, key: &str, args: &[&str]) -> String {
        let mut out = self.translate(key).to_string();
        for (idx, arg) in args.iter().enumerate() {
            let pos = format!("%{}$s", idx + 1);
            out = out.replace(&pos, arg);
            if let Some(i) = out.find("%s") {
                out.replace_range(i..i + 2, arg);
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourcePackEntry {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub enabled: bool,
}

/// Ordered Resource Pack stack supporting enable/disable, reorder, and hot-reload tracking.
#[derive(Debug, Clone, Default)]
pub struct ResourcePackStack {
    pub packs: Vec<ResourcePackEntry>,
    pub reload_generation: u64,
}

impl ResourcePackStack {
    pub fn add_pack(&mut self, id: &str, display_name: &str, description: &str, enabled: bool) {
        if !self.packs.iter().any(|p| p.id == id) {
            self.packs.push(ResourcePackEntry {
                id: id.to_string(),
                display_name: display_name.to_string(),
                description: description.to_string(),
                enabled,
            });
        }
    }

    pub fn toggle(&mut self, id: &str) -> bool {
        if let Some(p) = self.packs.iter_mut().find(|p| p.id == id) {
            p.enabled = !p.enabled;
            self.reload_generation += 1;
            return true;
        }
        false
    }

    pub fn move_up(&mut self, id: &str) -> bool {
        if let Some(idx) = self.packs.iter().position(|p| p.id == id)
            && idx > 0
        {
            self.packs.swap(idx, idx - 1);
            self.reload_generation += 1;
            return true;
        }
        false
    }

    pub fn trigger_hot_reload(&mut self) -> u64 {
        self.reload_generation += 1;
        self.reload_generation
    }

    pub fn active_pack_ids(&self) -> Vec<&str> {
        self.packs
            .iter()
            .filter(|p| p.enabled)
            .map(|p| p.id.as_str())
            .collect()
    }
}

/// Server Resource Pack prompt modal state shown when receiving `RESOURCE_PACK_PUSH`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerPackPrompt {
    pub uuid: Uuid,
    pub url: String,
    pub required: bool,
    pub message: String,
}
