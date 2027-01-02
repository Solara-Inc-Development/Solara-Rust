//! Vanilla-compatible `ops.json`, `whitelist.json`, and `banned-players.json` access control.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use uuid::Uuid;

/// Maximum size accepted for `ops.json`, `whitelist.json`, or `banned-players.json`.
const MAX_ACL_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpEntry {
    pub uuid: Uuid,
    pub name: String,
    pub level: u8,
    #[serde(rename = "bypassesPlayerLimit")]
    pub bypasses_player_limit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhitelistEntry {
    pub uuid: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BanEntry {
    pub uuid: Uuid,
    pub name: String,
    pub reason: String,
}

/// Thread-safe operator, whitelist, and player ban store backed by JSON files in `config_dir`.
pub struct AccessControl {
    ops_path: PathBuf,
    whitelist_path: PathBuf,
    bans_path: PathBuf,
    ops: RwLock<BTreeMap<String, OpEntry>>,
    whitelist: RwLock<BTreeMap<String, WhitelistEntry>>,
    bans: RwLock<BTreeMap<String, BanEntry>>,
}

fn normalize_username(username: &str) -> Option<(String, String)> {
    let trimmed = username.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some((trimmed.to_ascii_lowercase(), trimmed.to_owned()))
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("acl.json");
    let tmp_path = parent.join(format!(".{file_name}.{}.tmp", Uuid::new_v4()));

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .with_context(|| format!("create temp file {}", tmp_path.display()))?;

    let write_res = (|| -> Result<()> {
        file.write_all(bytes)
            .with_context(|| format!("write temp file {}", tmp_path.display()))?;
        file.sync_all()
            .with_context(|| format!("sync temp file {}", tmp_path.display()))?;
        Ok(())
    })();
    drop(file);

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err).with_context(|| {
            format!(
                "atomically replace {} from {}",
                path.display(),
                tmp_path.display()
            )
        });
    }

    Ok(())
}

fn load_json_vec<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Vec<T>> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            write_atomic(path, b"[]\n").with_context(|| format!("create {}", path.display()))?;
            return Ok(Vec::new());
        }
        Err(err) => return Err(err).with_context(|| format!("open {}", path.display())),
    };

    let mut bytes = Vec::new();
    file.take(MAX_ACL_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("read {}", path.display()))?;
    if bytes.len() as u64 > MAX_ACL_FILE_BYTES {
        anyhow::bail!(
            "{} exceeds maximum ACL file size ({MAX_ACL_FILE_BYTES} bytes)",
            path.display()
        );
    }

    let raw = String::from_utf8(bytes)
        .with_context(|| format!("{} is not valid UTF-8", path.display()))?;
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&raw).with_context(|| format!("parse {}", path.display()))
}

fn save_json_vec<T: Serialize>(path: &Path, items: &[T]) -> Result<()> {
    let mut raw = serde_json::to_string_pretty(items).context("serialize access control JSON")?;
    raw.push('\n');
    write_atomic(path, raw.as_bytes()).with_context(|| format!("write {}", path.display()))
}

fn index_entries<T>(
    path: &Path,
    entries: Vec<T>,
    mut name_of: impl FnMut(&mut T) -> &mut String,
    uuid_of: impl Fn(&T) -> Uuid,
) -> BTreeMap<String, T> {
    let mut map = BTreeMap::new();
    for mut entry in entries {
        let Some((key, trimmed)) = normalize_username(name_of(&mut entry)) else {
            tracing::warn!(
                path = %path.display(),
                uuid = %uuid_of(&entry),
                "ignoring ACL entry with empty username"
            );
            continue;
        };
        *name_of(&mut entry) = trimmed;
        map.insert(key, entry);
    }
    map
}

impl AccessControl {
    pub fn load_or_create(config_dir: &Path) -> Result<Self> {
        let ops_path = config_dir.join("ops.json");
        let whitelist_path = config_dir.join("whitelist.json");
        let bans_path = config_dir.join("banned-players.json");

        let ops_list: Vec<OpEntry> = load_json_vec(&ops_path)?;
        let wl_list: Vec<WhitelistEntry> = load_json_vec(&whitelist_path)?;
        let ban_list: Vec<BanEntry> = load_json_vec(&bans_path)?;

        let ops = index_entries(&ops_path, ops_list, |e| &mut e.name, |e| e.uuid);
        let whitelist = index_entries(&whitelist_path, wl_list, |e| &mut e.name, |e| e.uuid);
        let bans = index_entries(&bans_path, ban_list, |e| &mut e.name, |e| e.uuid);

        Ok(Self {
            ops_path,
            whitelist_path,
            bans_path,
            ops: RwLock::new(ops),
            whitelist: RwLock::new(whitelist),
            bans: RwLock::new(bans),
        })
    }

    /// Returns `true` if `username` is an operator (or when `ops.json` is empty on a fresh dev server
    /// only if explicitly granted; console/explicit ops have `level >= 4`).
    pub fn is_op(&self, username: &str) -> bool {
        let Some((key, _)) = normalize_username(username) else {
            return false;
        };
        self.ops
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&key)
    }

    pub fn has_any_ops(&self) -> bool {
        !self
            .ops
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    }

    pub fn ban_reason(&self, username: &str, uuid: Uuid) -> Option<String> {
        let guard = self.bans.read().unwrap_or_else(|e| e.into_inner());
        if let Some((key, _)) = normalize_username(username)
            && let Some(b) = guard.get(&key)
        {
            return Some(b.reason.clone());
        }
        guard
            .values()
            .find(|b| b.uuid == uuid)
            .map(|b| b.reason.clone())
    }

    pub fn is_whitelisted(&self, username: &str, uuid: Uuid) -> bool {
        if self.is_op(username) {
            return true;
        }
        let guard = self.whitelist.read().unwrap_or_else(|e| e.into_inner());
        if let Some((key, _)) = normalize_username(username)
            && guard.contains_key(&key)
        {
            return true;
        }
        guard.values().any(|w| w.uuid == uuid)
    }

    pub fn grant_op(&self, username: &str, uuid: Uuid) -> Result<()> {
        let Some((key, trimmed)) = normalize_username(username) else {
            anyhow::bail!("username must not be empty");
        };
        let mut guard = self.ops.write().unwrap_or_else(|e| e.into_inner());
        let prev = guard.insert(
            key.clone(),
            OpEntry {
                uuid,
                name: trimmed,
                level: 4,
                bypasses_player_limit: true,
            },
        );
        let list: Vec<OpEntry> = guard.values().cloned().collect();
        if let Err(err) = save_json_vec(&self.ops_path, &list) {
            match prev {
                Some(old) => {
                    guard.insert(key, old);
                }
                None => {
                    guard.remove(&key);
                }
            }
            return Err(err);
        }
        Ok(())
    }

    pub fn revoke_op(&self, username: &str) -> Result<bool> {
        let Some((key, _)) = normalize_username(username) else {
            return Ok(false);
        };
        let mut guard = self.ops.write().unwrap_or_else(|e| e.into_inner());
        let Some(prev) = guard.remove(&key) else {
            return Ok(false);
        };
        let list: Vec<OpEntry> = guard.values().cloned().collect();
        if let Err(err) = save_json_vec(&self.ops_path, &list) {
            guard.insert(key, prev);
            return Err(err);
        }
        Ok(true)
    }

    pub fn add_whitelist(&self, username: &str, uuid: Uuid) -> Result<()> {
        let Some((key, trimmed)) = normalize_username(username) else {
            anyhow::bail!("username must not be empty");
        };
        let mut guard = self.whitelist.write().unwrap_or_else(|e| e.into_inner());
        let prev = guard.insert(
            key.clone(),
            WhitelistEntry {
                uuid,
                name: trimmed,
            },
        );
        let list: Vec<WhitelistEntry> = guard.values().cloned().collect();
        if let Err(err) = save_json_vec(&self.whitelist_path, &list) {
            match prev {
                Some(old) => {
                    guard.insert(key, old);
                }
                None => {
                    guard.remove(&key);
                }
            }
            return Err(err);
        }
        Ok(())
    }

    pub fn remove_whitelist(&self, username: &str) -> Result<bool> {
        let Some((key, _)) = normalize_username(username) else {
            return Ok(false);
        };
        let mut guard = self.whitelist.write().unwrap_or_else(|e| e.into_inner());
        let Some(prev) = guard.remove(&key) else {
            return Ok(false);
        };
        let list: Vec<WhitelistEntry> = guard.values().cloned().collect();
        if let Err(err) = save_json_vec(&self.whitelist_path, &list) {
            guard.insert(key, prev);
            return Err(err);
        }
        Ok(true)
    }

    pub fn ban_player(&self, username: &str, uuid: Uuid, reason: &str) -> Result<()> {
        let Some((key, trimmed)) = normalize_username(username) else {
            anyhow::bail!("username must not be empty");
        };
        let mut guard = self.bans.write().unwrap_or_else(|e| e.into_inner());
        let prev = guard.insert(
            key.clone(),
            BanEntry {
                uuid,
                name: trimmed,
                reason: reason.to_owned(),
            },
        );
        let list: Vec<BanEntry> = guard.values().cloned().collect();
        if let Err(err) = save_json_vec(&self.bans_path, &list) {
            match prev {
                Some(old) => {
                    guard.insert(key, old);
                }
                None => {
                    guard.remove(&key);
                }
            }
            return Err(err);
        }
        Ok(())
    }

    pub fn pardon_player(&self, username: &str) -> Result<bool> {
        let Some((key, _)) = normalize_username(username) else {
            return Ok(false);
        };
        let mut guard = self.bans.write().unwrap_or_else(|e| e.into_inner());
        let Some(prev) = guard.remove(&key) else {
            return Ok(false);
        };
        let list: Vec<BanEntry> = guard.values().cloned().collect();
        if let Err(err) = save_json_vec(&self.bans_path, &list) {
            guard.insert(key, prev);
            return Err(err);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(label: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("solara-server-{label}-{}", Uuid::new_v4()));
            fs::create_dir_all(&path).expect("mkdir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn ops_whitelist_and_bans_persist_and_roundtrip() {
        let tmp = TempDirGuard::new("acl");
        let uid = Uuid::new_v4();

        let acl = AccessControl::load_or_create(tmp.path()).expect("init acl");
        acl.grant_op("SolaraAdmin", uid).expect("op");
        acl.add_whitelist("BuilderOne", Uuid::new_v4()).expect("wl");
        acl.ban_player("Griefer99", Uuid::new_v4(), "Griefing spawn")
            .expect("ban");

        let reloaded = AccessControl::load_or_create(tmp.path()).expect("reload acl");
        assert!(reloaded.is_op("solaraadmin"));
        assert!(reloaded.is_whitelisted("builderone", Uuid::nil()));
        assert_eq!(
            reloaded.ban_reason("griefer99", Uuid::nil()).as_deref(),
            Some("Griefing spawn")
        );
        assert!(reloaded.pardon_player("Griefer99").expect("pardon"));
        assert!(reloaded.ban_reason("Griefer99", Uuid::nil()).is_none());

        // Atomic saves must not leave stray temp files behind.
        let names: Vec<String> = fs::read_dir(tmp.path())
            .expect("read_dir")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        assert!(!names.iter().any(|n| n.ends_with(".tmp")));
    }

    #[test]
    fn normalizes_usernames_and_ignores_empty_entries() {
        let tmp = TempDirGuard::new("acl-norm");
        let valid_uid = Uuid::new_v4();
        let ops_json = serde_json::json!([
            {
                "uuid": Uuid::new_v4(),
                "name": "   ",
                "level": 4,
                "bypassesPlayerLimit": true
            },
            {
                "uuid": valid_uid,
                "name": "  MixedCaseAdmin  ",
                "level": 4,
                "bypassesPlayerLimit": true
            }
        ]);
        fs::write(
            tmp.path().join("ops.json"),
            serde_json::to_string(&ops_json).expect("json"),
        )
        .expect("write ops");

        let acl = AccessControl::load_or_create(tmp.path()).expect("load acl");
        assert!(acl.is_op("  mixedcaseadmin "));
        assert!(acl.is_op("MIXEDCASEADMIN"));
        assert!(!acl.is_op(""));
        assert!(!acl.is_op("   "));

        assert!(acl.grant_op("   ", Uuid::new_v4()).is_err());
        assert!(acl.add_whitelist("", Uuid::new_v4()).is_err());
        assert!(acl.ban_player("  \t ", Uuid::new_v4(), "bad").is_err());
        assert!(!acl.revoke_op("   ").expect("revoke empty"));
        assert!(!acl.remove_whitelist("").expect("remove empty"));
        assert!(!acl.pardon_player(" ").expect("pardon empty"));

        acl.add_whitelist("  TrimMe  ", Uuid::new_v4())
            .expect("add wl");
        let raw_wl = fs::read_to_string(tmp.path().join("whitelist.json")).expect("read wl");
        let wl_entries: Vec<WhitelistEntry> = serde_json::from_str(&raw_wl).expect("parse wl");
        assert_eq!(wl_entries.len(), 1);
        assert_eq!(wl_entries[0].name, "TrimMe");
    }

    #[test]
    fn handles_empty_malformed_utf8_and_oversized_files_without_panic() {
        let tmp_empty = TempDirGuard::new("acl-empty");
        fs::write(tmp_empty.path().join("ops.json"), "   \n\t  ").expect("write");
        let acl = AccessControl::load_or_create(tmp_empty.path()).expect("empty ok");
        assert!(!acl.has_any_ops());

        let tmp_bad = TempDirGuard::new("acl-bad");
        fs::write(tmp_bad.path().join("ops.json"), "{broken json").expect("write");
        assert!(AccessControl::load_or_create(tmp_bad.path()).is_err());

        let tmp_utf8 = TempDirGuard::new("acl-utf8");
        fs::write(tmp_utf8.path().join("whitelist.json"), [0xff, 0xfe]).expect("write");
        assert!(AccessControl::load_or_create(tmp_utf8.path()).is_err());

        let tmp_big = TempDirGuard::new("acl-big");
        let big = vec![b' '; (MAX_ACL_FILE_BYTES + 1) as usize];
        fs::write(tmp_big.path().join("banned-players.json"), big).expect("write");
        assert!(AccessControl::load_or_create(tmp_big.path()).is_err());
    }

    #[test]
    fn recovers_from_poisoned_locks_and_rolls_back_failed_save() {
        let tmp = TempDirGuard::new("acl-poison");
        let acl = std::sync::Arc::new(AccessControl::load_or_create(tmp.path()).expect("init"));
        let uid = Uuid::new_v4();
        acl.grant_op("Keeper", uid).expect("grant");

        let acl_clone = std::sync::Arc::clone(&acl);
        let _ = std::thread::spawn(move || {
            let _ops = acl_clone.ops.write().expect("lock ops");
            panic!("simulate panic while holding ops lock");
        })
        .join();

        assert!(acl.ops.is_poisoned());
        assert!(acl.has_any_ops());
        assert!(acl.is_op("keeper"));
        assert!(acl.revoke_op("Keeper").expect("revoke after poison"));
        assert!(!acl.is_op("Keeper"));

        // Replacing ops.json with a directory forces atomic rename failure and verifies rollback.
        let tmp_fail = TempDirGuard::new("acl-fail");
        let acl_fail = AccessControl::load_or_create(tmp_fail.path()).expect("init fail");
        fs::remove_file(tmp_fail.path().join("ops.json")).expect("rm ops");
        fs::create_dir(tmp_fail.path().join("ops.json")).expect("mkdir ops");
        assert!(acl_fail.grant_op("Ghost", Uuid::new_v4()).is_err());
        assert!(!acl_fail.is_op("Ghost"));
        let leftover_tmp = fs::read_dir(tmp_fail.path())
            .expect("read_dir")
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().ends_with(".tmp"));
        assert!(!leftover_tmp);
    }
}
