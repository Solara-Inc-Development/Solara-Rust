//! `[chat_filter]` configuration parsing and validation from `server.toml`.

use serde::{Deserialize, Serialize};

/// Configuration block controlling automatic chat filtering and strike escalation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub enabled: bool,
    /// Hit count within `window_minutes` that triggers a mute (`0` disables auto-mutes).
    pub mute_after: u32,
    /// Hit count within `window_minutes` that triggers a tempban (`0` disables auto-bans).
    pub tempban_after: u32,
    /// Sliding strike window length in minutes (time spent muted is excluded).
    pub window_minutes: u32,
    pub mute_minutes: u32,
    pub tempban_hours: u32,
    /// Optional custom word list path relative to the server folder (`""` uses built-in list).
    pub words_file: String,
    /// Log file path relative to the server folder (`""` disables logging).
    pub log: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            mute_after: 2,
            tempban_after: 3,
            window_minutes: 10,
            mute_minutes: 10,
            tempban_hours: 24,
            words_file: String::new(),
            log: "logs/chat-filter.log".into(),
        }
    }
}

impl Config {
    /// Parses only the `[chat_filter]` table from a full `server.toml` document.
    pub fn from_server_toml(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Wrapper {
            #[serde(default)]
            chat_filter: Config,
        }

        let mut root: toml::Table = toml::from_str(text).map_err(|err| err.to_string())?;
        let mut scoped = toml::Table::new();
        if let Some(section) = root.remove("chat_filter") {
            scoped.insert("chat_filter".into(), section);
        }
        let parsed: Wrapper = scoped
            .try_into()
            .map_err(|err: toml::de::Error| format!("[chat_filter]: {err}"))?;
        parsed.chat_filter.check()?;
        Ok(parsed.chat_filter)
    }

    /// Rejects zero-length windows or zero-length enabled punishments.
    pub fn check(&self) -> Result<(), String> {
        if self.window_minutes == 0 {
            return Err("chat_filter.window_minutes must be 1 or more".into());
        }
        if self.mute_after > 0 && self.mute_minutes == 0 {
            return Err("chat_filter.mute_minutes must be 1 or more when mute_after is".into());
        }
        if self.tempban_after > 0 && self.tempban_hours == 0 {
            return Err("chat_filter.tempban_hours must be 1 or more when tempban_after is".into());
        }
        Ok(())
    }
}
