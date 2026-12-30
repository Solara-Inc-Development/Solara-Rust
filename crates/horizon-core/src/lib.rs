//! Solara-Rust's core simulation primitives, targeting the Minecraft Java Edition version in [`version`].
#![forbid(unsafe_code)]

pub mod arm_pose;
pub mod background_writes;
pub mod biome;
pub mod bounding_box;
pub mod carving;
pub mod character_names;
pub mod chunk_alias;
pub mod chunk_shape;
pub mod color;
pub mod connection_kind;
pub mod convention_tags;
pub mod density;
pub mod dimension;
pub mod equipment_slot;
pub mod fast_hash;
pub mod game_mode;
pub mod geometry;
pub mod identifier;
pub mod interned_table;
pub mod java_character;
pub mod java_hash_map;
pub mod java_number;
pub mod jmath;
pub mod json_nbt;
pub mod level_id;
pub mod level_key;
pub mod level_name;
pub mod nbt;
pub mod neighbour_update;
pub mod no_ai;
pub mod no_follow;
pub mod noise;
pub mod paletted;
pub mod position;
pub mod prepared_files;
pub mod provenance;
pub mod random;
pub mod release;
pub mod room;
pub mod run;
pub mod settings_file;
pub mod snbt_text;
pub mod storage;
pub mod text;
pub mod ticker_seq;
pub mod ticks;
pub mod trading;
pub mod use_animation;
pub mod version;

pub use level_key::LevelKey;
pub use level_name::LevelName;
pub use version::VANILLA_VERSION;

/// Queried loot table id before a root roll finishes, or for an unnamed root.
pub const UNKNOWN_LOOT_TABLE: &str = "neoforge:unknown_loot_table";

/// Solara-Rust's clean-room foundation facade and safe path-traversal guards.
pub mod solara_core {
    pub use super::{
        UNKNOWN_LOOT_TABLE, arm_pose, background_writes, biome, bounding_box, carving,
        character_names, chunk_alias, chunk_shape, color, connection_kind, convention_tags,
        density, dimension, equipment_slot, fast_hash, game_mode, geometry, identifier,
        interned_table, java_character, java_hash_map, java_number, jmath, json_nbt, level_id,
        level_key, level_name, nbt, neighbour_update, no_ai, no_follow, noise, paletted, position,
        prepared_files, provenance, random, release, room, run, settings_file, snbt_text, storage,
        text, ticker_seq, ticks, trading, use_animation, version,
    };

    use std::path::{Component, Path, PathBuf};

    /// Typed error returned by Solara-Rust path validation guards on untrusted inputs.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum PathGuardError {
        Empty,
        ContainsNul,
        AbsolutePath,
        ParentTraversal,
        InvalidPrefix,
        ContainsBackslash,
    }

    impl std::fmt::Display for PathGuardError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::Empty => f.write_str("path must not be empty"),
                Self::ContainsNul => f.write_str("path must not contain NUL bytes"),
                Self::AbsolutePath => f.write_str("path must be relative"),
                Self::ParentTraversal => f.write_str("path must not contain '..' traversal"),
                Self::InvalidPrefix => f.write_str("path must not contain a drive or root prefix"),
                Self::ContainsBackslash => f.write_str("path must use '/' separators only"),
            }
        }
    }

    impl std::error::Error for PathGuardError {}

    /// Validates an untrusted `/`-separated relative path against traversal, absolute prefixes,
    /// backslashes, and NUL bytes.
    pub fn validate_relative_path(raw: &str) -> Result<PathBuf, PathGuardError> {
        if raw.is_empty() {
            return Err(PathGuardError::Empty);
        }
        if raw.bytes().any(|b| b == 0) {
            return Err(PathGuardError::ContainsNul);
        }
        if raw.contains('\\') {
            return Err(PathGuardError::ContainsBackslash);
        }
        if raw.starts_with('/') {
            return Err(PathGuardError::AbsolutePath);
        }
        // Reject Windows drive-letter prefixes (e.g. `C:foo`) even on Unix hosts.
        let bytes = raw.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return Err(PathGuardError::InvalidPrefix);
        }
        let mut clean = PathBuf::new();
        for component in Path::new(raw).components() {
            match component {
                Component::Normal(seg) => clean.push(seg),
                Component::CurDir => {}
                Component::ParentDir => return Err(PathGuardError::ParentTraversal),
                Component::RootDir => return Err(PathGuardError::AbsolutePath),
                Component::Prefix(_) => return Err(PathGuardError::InvalidPrefix),
            }
        }
        if clean.as_os_str().is_empty() {
            return Err(PathGuardError::Empty);
        }
        Ok(clean)
    }

    /// Resolves an untrusted relative path strictly beneath `root`.
    pub fn resolve_under_root(root: &Path, untrusted: &str) -> Result<PathBuf, PathGuardError> {
        let rel = validate_relative_path(untrusted)?;
        Ok(root.join(rel))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn validates_safe_relative_paths() {
            assert_eq!(
                validate_relative_path("assets/minecraft/textures/block/stone.png"),
                Ok(PathBuf::from("assets/minecraft/textures/block/stone.png"))
            );
            assert_eq!(
                validate_relative_path("./data/foo.json"),
                Ok(PathBuf::from("data/foo.json"))
            );
            let joined = resolve_under_root(Path::new("/srv/world"), "region/r.0.0.mca").unwrap();
            assert_eq!(joined, PathBuf::from("/srv/world/region/r.0.0.mca"));
        }

        #[test]
        fn rejects_traversal_and_unsafe_paths() {
            assert_eq!(validate_relative_path(""), Err(PathGuardError::Empty));
            assert_eq!(validate_relative_path("."), Err(PathGuardError::Empty));
            assert_eq!(
                validate_relative_path("foo\0bar"),
                Err(PathGuardError::ContainsNul)
            );
            assert_eq!(
                validate_relative_path("a\\b"),
                Err(PathGuardError::ContainsBackslash)
            );
            assert_eq!(
                validate_relative_path("/etc/passwd"),
                Err(PathGuardError::AbsolutePath)
            );
            assert_eq!(
                validate_relative_path("a/../../etc/passwd"),
                Err(PathGuardError::ParentTraversal)
            );
            assert_eq!(
                validate_relative_path("C:secret.txt"),
                Err(PathGuardError::InvalidPrefix)
            );
        }
    }
}
