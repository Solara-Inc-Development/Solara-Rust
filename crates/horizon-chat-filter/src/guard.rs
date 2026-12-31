//! Persistent mute storage, strike escalation, and `horizon_server_files::chat_guard` wiring.

use crate::config::Config;
use crate::filter::Filter;
use crate::log::{append_log, log_line};
use horizon_server_files::chat_guard::{self, Action, ChatGuard, Loaded, Mute, Place};
use horizon_server_files::duration::now_millis;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// File name storing active mutes beside `server.properties`.
pub const MUTES_FILE: &str = "chat-filter-mutes.json";

const MS_PER_MINUTE: i64 = 60_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedMute {
    uuid: String,
    name: String,
    pub(crate) until: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

impl From<SavedMute> for Mute {
    fn from(s: SavedMute) -> Self {
        Self {
            uuid: s.uuid,
            name: s.name,
            until: s.until,
            by: s.by,
            reason: s.reason,
        }
    }
}

impl From<Mute> for SavedMute {
    fn from(m: Mute) -> Self {
        Self {
            uuid: m.uuid,
            name: m.name,
            until: m.until,
            by: m.by,
            reason: m.reason,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct MutesFile {
    pub(crate) mutes: Vec<SavedMute>,
}

#[derive(Clone, Copy, Debug)]
struct StrikeState {
    count: u32,
    expires_at: i64,
}

/// Stateful moderation guard tracking strikes and persistent mutes.
pub struct Guard {
    pub config: Config,
    pub filter: Filter,
    strikes: HashMap<u128, StrikeState>,
    mutes: HashMap<u128, Mute>,
    file: Option<PathBuf>,
}

impl Guard {
    /// Creates a guard, loading persisted mutes if `file` exists and is valid JSON.
    pub fn new(config: Config, filter: Filter, file: Option<PathBuf>) -> Self {
        let mut mutes = HashMap::new();
        if let Some(raw) = file.as_ref().and_then(|p| std::fs::read_to_string(p).ok())
            && let Ok(parsed) = serde_json::from_str::<MutesFile>(&raw)
        {
            for entry in parsed.mutes {
                if let Some(id) = parse_uuid(&entry.uuid) {
                    mutes.insert(id, entry.into());
                }
            }
        }
        Self {
            config,
            filter,
            strikes: HashMap::new(),
            mutes,
            file,
        }
    }

    /// Loads `config.words_file` (falling back to the built-in list on error) and persisted mutes in `dir`.
    pub fn load(config: Config, dir: &Path) -> (Self, Option<String>) {
        let mut warning = None;
        let filter = if config.words_file.is_empty() {
            Filter::default_list()
        } else {
            match std::fs::read_to_string(dir.join(&config.words_file)) {
                Ok(text) => Filter::new(&text),
                Err(err) => {
                    warning = Some(format!(
                        "chat_filter.words_file {}: {err}; using the built-in list",
                        config.words_file
                    ));
                    Filter::default_list()
                }
            }
        };
        (
            Self::new(config, filter, Some(dir.join(MUTES_FILE))),
            warning,
        )
    }

    /// Returns the player's active mute at `now`, if any.
    pub fn muted(&self, uuid: u128, now: i64) -> Option<&Mute> {
        self.mutes.get(&uuid).filter(|m| m.active(now))
    }

    /// Returns all active mutes at `now`, sorted by player name.
    pub fn mutes(&self, now: i64) -> Vec<&Mute> {
        let mut active: Vec<&Mute> = self.mutes.values().filter(|m| m.active(now)).collect();
        active.sort_by(|a, b| a.name.cmp(&b.name));
        active
    }

    /// Installs or replaces an operator mute (`/mute` or `/tempmute`).
    pub fn mute(
        &mut self,
        uuid: u128,
        name: &str,
        until: Option<i64>,
        by: &str,
        reason: Option<String>,
    ) {
        self.mutes.insert(
            uuid,
            Mute {
                uuid: format_uuid(uuid),
                name: name.to_owned(),
                until,
                by: Some(by.to_owned()),
                reason,
            },
        );
        self.persist();
    }

    /// Records a violation at `now` and returns `(strike_number, resulting_action)`.
    pub fn strike(&mut self, uuid: u128, name: &str, now: i64) -> (u32, Action) {
        let cfg = &self.config;
        let window_ms = i64::from(cfg.window_minutes) * MS_PER_MINUTE;
        let state = self.strikes.entry(uuid).or_insert(StrikeState {
            count: 0,
            expires_at: 0,
        });
        if now > state.expires_at {
            state.count = 0;
        }
        state.count = state.count.saturating_add(1);
        state.expires_at = now + window_ms;
        let hit = state.count;

        let action = if cfg.tempban_after > 0 && hit >= cfg.tempban_after {
            self.strikes.remove(&uuid);
            Action::Banned {
                until: now + i64::from(cfg.tempban_hours) * 60 * MS_PER_MINUTE,
            }
        } else if cfg.mute_after > 0 && hit >= cfg.mute_after {
            let until = now + i64::from(cfg.mute_minutes) * MS_PER_MINUTE;
            state.expires_at = until + window_ms;
            let keep_existing = self
                .mutes
                .get(&uuid)
                .is_some_and(|m| m.until.is_none_or(|existing| existing >= until));
            if !keep_existing {
                self.mutes.insert(
                    uuid,
                    Mute {
                        uuid: format_uuid(uuid),
                        name: name.to_owned(),
                        until: Some(until),
                        by: None,
                        reason: None,
                    },
                );
                self.persist();
            }
            Action::Muted { until }
        } else {
            Action::Refused
        };
        (hit, action)
    }

    /// Removes a player's mute and strike history by case-insensitive name.
    pub fn unmute(&mut self, name: &str) -> Option<String> {
        let id = *self
            .mutes
            .iter()
            .find(|(_, m)| m.name.eq_ignore_ascii_case(name))?
            .0;
        let removed = self.mutes.remove(&id)?;
        self.strikes.remove(&id);
        self.persist();
        Some(removed.name)
    }

    fn persist(&mut self) {
        let Some(path) = &self.file else {
            return;
        };
        let now = now_millis();
        self.mutes.retain(|_, m| m.active(now));
        let mut records: Vec<SavedMute> = self.mutes.values().cloned().map(Into::into).collect();
        records.sort_by(|a, b| a.name.cmp(&b.name));
        if let Ok(json) = serde_json::to_string_pretty(&MutesFile { mutes: records }) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }
}

impl ChatGuard for Guard {
    fn matches(&self, text: &str) -> bool {
        self.filter.matches(text)
    }

    fn muted(&self, uuid: u128, now: i64) -> Option<&Mute> {
        Guard::muted(self, uuid, now)
    }

    fn mutes(&self, now: i64) -> Vec<&Mute> {
        Guard::mutes(self, now)
    }

    fn mute(
        &mut self,
        uuid: u128,
        name: &str,
        until: Option<i64>,
        by: &str,
        reason: Option<String>,
    ) {
        Guard::mute(self, uuid, name, until, by, reason);
    }

    fn strike(&mut self, uuid: u128, name: &str, now: i64) -> (u32, Action) {
        Guard::strike(self, uuid, name, now)
    }

    fn unmute(&mut self, name: &str) -> Option<String> {
        Guard::unmute(self, name)
    }

    fn log(
        &mut self,
        now: i64,
        name: &str,
        uuid: u128,
        place: Place,
        count: u32,
        action: Action,
        text: &str,
    ) -> Result<(), String> {
        let log_path = &self.config.log;
        if log_path.is_empty() {
            return Ok(());
        }
        let entry = log_line(now, name, uuid, place.name(), count, action, text);
        append_log(Path::new(log_path), &entry).map_err(|err| format!("{log_path}: {err}"))
    }
}

/// Loader entrypoint invoked by `horizon_server_files::chat_guard`.
pub fn load(server_toml: &str, dir: &Path) -> Loaded {
    let mut loaded = Loaded::default();
    let config = match Config::from_server_toml(server_toml) {
        Ok(cfg) => cfg,
        Err(err) => {
            loaded.log.push((
                "ERROR",
                format!("server.toml: {err}; text_allowed refuses nothing extra"),
            ));
            return loaded;
        }
    };
    if !config.enabled {
        return loaded;
    }
    let (guard, warning) = Guard::load(config, dir);
    if let Some(msg) = warning {
        loaded.log.push(("WARN", msg));
    }
    loaded.log.push((
        "INFO",
        format!(
            "Chat filter on: {} words (server.toml [chat_filter]; enabled = false turns it off)",
            guard.filter.len()
        ),
    ));
    loaded.guard = Some(Box::new(guard));
    loaded
}

/// Registers this chat filter implementation with the dedicated server hook.
pub fn install() {
    chat_guard::install(load);
}

pub(crate) fn format_uuid(value: u128) -> String {
    let hex = format!("{value:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn parse_uuid(text: &str) -> Option<u128> {
    let hex = text.replace('-', "");
    if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(&hex, 16).ok()
}
