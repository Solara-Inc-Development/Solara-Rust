//! Opt-in observation of item identity and conservation on dedicated servers.
#![forbid(unsafe_code)]

mod config;
mod ledger;
mod shards;
mod velocity;
mod wal;

pub use config::{
    Config, MintSourceConfig, ModCopies, Mode, Track, VelocityConfig, VelocityRule, VelocityScope,
    parse_section,
};
use horizon_core::provenance::{self, Loaded};
use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard},
};

pub(crate) fn lock_unpoison<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn read_unpoison<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn write_unpoison<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(PoisonError::into_inner)
}

pub fn install() {
    provenance::register_loader(load_from_server_toml);
    provenance::register_preloader(preload_from_server_toml);
}

/// Starts decoding the ledger of an enabled `[antidupe]` on a thread of its own, for the open
/// that follows. It only reads.
pub fn preload_from_server_toml(server_toml: &str, world_dir: &Path) {
    if let Ok(config) = parse_section(server_toml)
        && config.enabled
    {
        ledger::preload(&config, world_dir);
    }
}

pub fn load_from_server_toml(server_toml: &str, world_dir: &Path) -> Loaded {
    let config = match parse_section(server_toml) {
        Ok(config) if config.enabled => config,
        Ok(_) => return Loaded::Disabled,
        Err(err) => return Loaded::Error(err),
    };
    match ledger::Ledger::open(config, world_dir) {
        Ok(ledger) => Loaded::Active(Arc::new(ledger)),
        Err(err) => Loaded::Error(format!(
            "open anti-dupe ledger for {}: {err}",
            world_dir.display()
        )),
    }
}

#[cfg(test)]
mod fuzz;
#[cfg(test)]
mod tests;

/// Solara-Rust's item provenance & anti-dupe facade.
pub mod solara_antidupe {
    pub use super::{
        Config, MintSourceConfig, ModCopies, Mode, Track, VelocityConfig, VelocityRule,
        VelocityScope, install, load_from_server_toml, parse_section, preload_from_server_toml,
    };
}
