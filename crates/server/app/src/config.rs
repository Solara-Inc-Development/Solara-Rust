use anyhow::{Context, Result};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Minimum and maximum allowed values for chunk view/simulation distances.
const MIN_DISTANCE_CHUNKS: u8 = 2;
const MAX_DISTANCE_CHUNKS: u8 = 32;
/// Minimum and maximum allowed values for Folia region axis shift (`2^shift` chunks).
const MIN_REGION_SHIFT_CHUNKS: u8 = 1;
const MAX_REGION_SHIFT_CHUNKS: u8 = 16;

fn parse_bool_field(map: &BTreeMap<&str, &str>, key: &str, default: bool) -> bool {
    let Some(&raw) = map.get(key) else {
        return default;
    };
    match raw.parse::<bool>() {
        Ok(v) => v,
        Err(_) => {
            tracing::warn!(
                key,
                raw,
                default,
                "invalid boolean value in server.properties; using default"
            );
            default
        }
    }
}

fn parse_u16_field(map: &BTreeMap<&str, &str>, key: &str, default: u16) -> u16 {
    let Some(&raw) = map.get(key) else {
        return default;
    };
    match raw.parse::<u16>() {
        Ok(v) => v,
        Err(_) => {
            tracing::warn!(
                key,
                raw,
                default,
                "invalid numeric value in server.properties; using default"
            );
            default
        }
    }
}

fn parse_clamped_u8(map: &BTreeMap<&str, &str>, key: &str, default: u8, min: u8, max: u8) -> u8 {
    let Some(&raw) = map.get(key) else {
        return default;
    };
    match raw.parse::<i128>() {
        Ok(v) => {
            let min_i = i128::from(min);
            let max_i = i128::from(max);
            if (min_i..=max_i).contains(&v) {
                v as u8
            } else {
                let clamped = v.clamp(min_i, max_i) as u8;
                tracing::warn!(
                    key,
                    value = %v,
                    clamped,
                    min,
                    max,
                    "server.properties value out of range; clamping"
                );
                clamped
            }
        }
        Err(_) => {
            tracing::warn!(
                key,
                raw,
                default,
                "invalid numeric value in server.properties; using default"
            );
            default
        }
    }
}

fn parse_min_usize(map: &BTreeMap<&str, &str>, key: &str, default: usize, min: usize) -> usize {
    let Some(&raw) = map.get(key) else {
        return default;
    };
    match raw.parse::<i128>() {
        Ok(v) if v < min as i128 => {
            tracing::warn!(
                key,
                value = %v,
                clamped = min,
                min,
                "server.properties value out of range; clamping"
            );
            min
        }
        Ok(v) => usize::try_from(v).unwrap_or_else(|_| {
            tracing::warn!(
                key,
                raw,
                default,
                "server.properties value exceeds platform usize range; using default"
            );
            default
        }),
        Err(_) => {
            tracing::warn!(
                key,
                raw,
                default,
                "invalid numeric value in server.properties; using default"
            );
            default
        }
    }
}

fn parse_min_i32(map: &BTreeMap<&str, &str>, key: &str, default: i32, min: i32) -> i32 {
    let Some(&raw) = map.get(key) else {
        return default;
    };
    match raw.parse::<i128>() {
        Ok(v) if v < i128::from(min) => {
            tracing::warn!(
                key,
                value = %v,
                clamped = min,
                min,
                "server.properties value out of range; clamping"
            );
            min
        }
        Ok(v) if v > i128::from(i32::MAX) => {
            tracing::warn!(
                key,
                value = %v,
                clamped = i32::MAX,
                max = i32::MAX,
                "server.properties value out of range; clamping"
            );
            i32::MAX
        }
        Ok(v) => v as i32,
        Err(_) => {
            tracing::warn!(
                key,
                raw,
                default,
                "invalid numeric value in server.properties; using default"
            );
            default
        }
    }
}

fn clamp_region_shift(raw: i64) -> u8 {
    let min = i64::from(MIN_REGION_SHIFT_CHUNKS);
    let max = i64::from(MAX_REGION_SHIFT_CHUNKS);
    if (min..=max).contains(&raw) {
        raw as u8
    } else {
        let clamped = raw.clamp(min, max) as u8;
        tracing::warn!(
            key = "performance.region_shift_chunks",
            value = raw,
            clamped,
            min = MIN_REGION_SHIFT_CHUNKS,
            max = MAX_REGION_SHIFT_CHUNKS,
            "solara-server.toml value out of range; clamping"
        );
        clamped
    }
}

fn deserialize_region_shift_chunks<'de, D>(deserializer: D) -> std::result::Result<u8, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = i64::deserialize(deserializer)?;
    Ok(clamp_region_shift(raw))
}

/// Default deterministic Overworld seed when `level-seed` is left empty.
pub const DEFAULT_WORLD_SEED: u64 = 0x501A_2A26_3000_0777;

/// Parses a Vanilla `level-seed` string into a deterministic 64-bit world seed.
pub fn parse_world_seed(raw: &str) -> u64 {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return DEFAULT_WORLD_SEED;
    }
    if let Ok(num) = trimmed.parse::<i64>() {
        return num as u64;
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in trimmed.as_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Standard `server.properties` configuration compatible with Vanilla & Paper servers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerProperties {
    pub server_ip: String,
    pub server_port: u16,
    pub motd: String,
    pub max_players: usize,
    pub online_mode: bool,
    pub white_list: bool,
    pub view_distance: u8,
    pub simulation_distance: u8,
    pub network_compression_threshold: i32,
    pub gamemode: String,
    pub difficulty: String,
    pub level_seed: String,
    pub hardcore: bool,
}

impl Default for ServerProperties {
    fn default() -> Self {
        Self {
            server_ip: "0.0.0.0".into(),
            server_port: 25565,
            motd: "A Solara-Server Rust Server (MC 26.4.1)".into(),
            max_players: 100,
            online_mode: true,
            white_list: false,
            view_distance: 10,
            simulation_distance: 10,
            network_compression_threshold: 256,
            gamemode: "survival".into(),
            difficulty: "normal".into(),
            level_seed: String::new(),
            hardcore: false,
        }
    }
}

impl ServerProperties {
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if !path.exists() {
            let props = Self::default();
            fs::write(path, props.to_properties_string())
                .with_context(|| format!("write default {}", path.display()))?;
            return Ok(props);
        }
        let raw = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        Ok(Self::parse(&raw))
    }

    pub fn parse(raw: &str) -> Self {
        let mut map = BTreeMap::new();
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                map.insert(k.trim(), v.trim());
            }
        }

        let mut p = Self::default();
        if let Some(&v) = map.get("server-ip")
            && !v.is_empty()
        {
            p.server_ip = v.to_owned();
        }
        p.server_port = parse_u16_field(&map, "server-port", p.server_port);
        if let Some(&v) = map.get("motd") {
            p.motd = v.to_owned();
        }
        p.max_players = parse_min_usize(&map, "max-players", p.max_players, 1);
        p.online_mode = parse_bool_field(&map, "online-mode", p.online_mode);
        p.white_list = parse_bool_field(&map, "white-list", p.white_list);
        p.view_distance = parse_clamped_u8(
            &map,
            "view-distance",
            p.view_distance,
            MIN_DISTANCE_CHUNKS,
            MAX_DISTANCE_CHUNKS,
        );
        p.simulation_distance = parse_clamped_u8(
            &map,
            "simulation-distance",
            p.simulation_distance,
            MIN_DISTANCE_CHUNKS,
            MAX_DISTANCE_CHUNKS,
        );
        p.network_compression_threshold = parse_min_i32(
            &map,
            "network-compression-threshold",
            p.network_compression_threshold,
            -1,
        );
        if let Some(&v) = map.get("gamemode") {
            p.gamemode = v.to_owned();
        }
        if let Some(&v) = map.get("difficulty") {
            p.difficulty = v.to_owned();
        }
        if let Some(&v) = map.get("level-seed") {
            p.level_seed = v.to_owned();
        }
        p.hardcore = parse_bool_field(&map, "hardcore", p.hardcore);
        p
    }

    pub fn to_properties_string(&self) -> String {
        format!(
            "# Solara-Server server properties (Minecraft 26.4.1)\n\
             server-ip={}\n\
             server-port={}\n\
             motd={}\n\
             max-players={}\n\
             online-mode={}\n\
             white-list={}\n\
             view-distance={}\n\
             simulation-distance={}\n\
             network-compression-threshold={}\n\
             gamemode={}\n\
             difficulty={}\n\
             level-seed={}\n\
             hardcore={}\n",
            self.server_ip,
            self.server_port,
            self.motd,
            self.max_players,
            self.online_mode,
            self.white_list,
            self.view_distance,
            self.simulation_distance,
            self.network_compression_threshold,
            self.gamemode,
            self.difficulty,
            self.level_seed,
            self.hardcore
        )
    }
}

/// Proxy forwarding mode configured in `solara-server.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    #[default]
    None,
    Velocity,
    Bungeecord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyConfig {
    pub mode: ProxyMode,
    pub velocity_secret: String,
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            mode: ProxyMode::None,
            velocity_secret: String::new(),
        }
    }
}

fn default_max_packet_bytes() -> usize {
    2 * 1024 * 1024
}
fn default_target_tps() -> u32 {
    20
}
fn default_region_shift() -> u8 {
    4
}
fn default_random_tick_speed() -> u32 {
    3
}
fn default_autosave_ticks() -> u64 {
    6000
}
fn default_rate_limit() -> u32 {
    600
}

/// Paper/Folia-style tuning settings in `solara-server.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceConfig {
    #[serde(default = "default_max_packet_bytes")]
    pub max_packet_bytes: usize,
    #[serde(default = "default_target_tps")]
    pub target_tps: u32,
    /// `2^region_shift_chunks` chunks per Folia region axis (`4` = `16x16` chunks per region).
    #[serde(
        default = "default_region_shift",
        deserialize_with = "deserialize_region_shift_chunks"
    )]
    pub region_shift_chunks: u8,
    #[serde(default = "default_random_tick_speed")]
    pub random_tick_speed: u32,
    #[serde(default = "default_autosave_ticks")]
    pub autosave_interval_ticks: u64,
    #[serde(default = "default_rate_limit")]
    pub packet_rate_limit_per_sec: u32,
}

impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            max_packet_bytes: default_max_packet_bytes(),
            target_tps: default_target_tps(),
            region_shift_chunks: default_region_shift(),
            random_tick_speed: default_random_tick_speed(),
            autosave_interval_ticks: default_autosave_ticks(),
            packet_rate_limit_per_sec: default_rate_limit(),
        }
    }
}

/// Advanced Solara-Server configuration (`solara-server.toml`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServerConfig {
    #[serde(default)]
    pub proxy: ProxyConfig,
    #[serde(default)]
    pub performance: PerformanceConfig,
    /// Optional path to the admin's local Vanilla `data/` directory or `server.jar`
    /// for runtime loading of all official recipes, item tags, and block loot tables.
    #[serde(default)]
    pub vanilla_data_path: Option<String>,
}

/// Enforces `eula=true` in `<config_dir>/eula.txt` (or `SOLARA_EULA=true`).
pub fn ensure_eula_accepted(config_dir: &Path) -> Result<()> {
    if std::env::var("SOLARA_EULA")
        .map(|v| v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return Ok(());
    }
    let eula_path = config_dir.join("eula.txt");
    if !eula_path.exists() {
        fs::write(
            &eula_path,
            "# By changing the setting below to TRUE you are indicating your agreement to our EULA (https://aka.ms/MinecraftEULA).\neula=false\n",
        )
        .with_context(|| format!("write {}", eula_path.display()))?;
        anyhow::bail!(
            "You need to agree to the EULA in order to run the server. Set eula=true in {}",
            eula_path.display()
        );
    }
    let raw =
        fs::read_to_string(&eula_path).with_context(|| format!("read {}", eula_path.display()))?;
    let accepted = raw.lines().any(|line| {
        let trimmed = line.trim();
        !trimmed.starts_with('#')
            && trimmed.split_once('=').is_some_and(|(k, v)| {
                k.trim().eq_ignore_ascii_case("eula") && v.trim().eq_ignore_ascii_case("true")
            })
    });
    if !accepted {
        anyhow::bail!(
            "You need to agree to the EULA in order to run the server. Set eula=true in {}",
            eula_path.display()
        );
    }
    Ok(())
}

impl ServerConfig {
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if !path.exists() {
            let cfg = Self::default();
            let raw =
                toml::to_string_pretty(&cfg).context("serialize default solara-server.toml")?;
            fs::write(path, raw).with_context(|| format!("write {}", path.display()))?;
            return Ok(cfg);
        }
        let raw = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        toml::from_str(&raw).with_context(|| format!("parse {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_online_and_offline_server_properties_and_tuning_defaults() {
        let raw = "online-mode=false\nwhite-list=true\nserver-port=25570\nmotd=Cracked Test\n";
        let props = ServerProperties::parse(raw);
        assert!(!props.online_mode);
        assert!(props.white_list);
        assert_eq!(props.server_port, 25570);
        assert_eq!(props.motd, "Cracked Test");

        let cfg: ServerConfig = toml::from_str("[performance]\nmax_packet_bytes = 1048576\n")
            .expect("backward-compatible toml");
        assert_eq!(cfg.performance.target_tps, 20);
        assert_eq!(cfg.performance.region_shift_chunks, 4);
        assert_eq!(cfg.performance.random_tick_speed, 3);
    }

    #[test]
    fn parses_level_seed_and_hashes_deterministically() {
        assert_eq!(parse_world_seed(""), DEFAULT_WORLD_SEED);
        assert_eq!(parse_world_seed("  "), DEFAULT_WORLD_SEED);
        assert_eq!(parse_world_seed("123456789"), 123456789);
        assert_eq!(parse_world_seed("-42"), (-42_i64) as u64);
        assert_eq!(
            parse_world_seed("wilderness"),
            parse_world_seed("wilderness")
        );
        assert_ne!(parse_world_seed("wilderness"), parse_world_seed("solara"));

        let props = ServerProperties::parse("level-seed=wilderness\ndifficulty=hard\n");
        assert_eq!(props.level_seed, "wilderness");
        assert_eq!(props.difficulty, "hard");
        assert!(
            props
                .to_properties_string()
                .contains("level-seed=wilderness")
        );
    }

    #[test]
    fn clamps_and_recovers_out_of_range_and_invalid_properties() {
        let low = ServerProperties::parse(
            "max-players=0\nview-distance=1\nsimulation-distance=-5\nnetwork-compression-threshold=-10\n",
        );
        assert_eq!(low.max_players, 1);
        assert_eq!(low.view_distance, 2);
        assert_eq!(low.simulation_distance, 2);
        assert_eq!(low.network_compression_threshold, -1);

        let high = ServerProperties::parse(
            "view-distance=64\nsimulation-distance=500\nnetwork-compression-threshold=-1\n",
        );
        assert_eq!(high.view_distance, 32);
        assert_eq!(high.simulation_distance, 32);
        assert_eq!(high.network_compression_threshold, -1);

        let invalid = ServerProperties::parse(
            "server-port=abc\nmax-players=nope\nview-distance=wat\nsimulation-distance=xyz\n\
             network-compression-threshold=nan\nonline-mode=maybe\nwhite-list=2\nhardcore=yes\n",
        );
        let defaults = ServerProperties::default();
        assert_eq!(invalid.server_port, defaults.server_port);
        assert_eq!(invalid.max_players, defaults.max_players);
        assert_eq!(invalid.view_distance, defaults.view_distance);
        assert_eq!(invalid.simulation_distance, defaults.simulation_distance);
        assert_eq!(
            invalid.network_compression_threshold,
            defaults.network_compression_threshold
        );
        assert_eq!(invalid.online_mode, defaults.online_mode);
        assert_eq!(invalid.white_list, defaults.white_list);
        assert_eq!(invalid.hardcore, defaults.hardcore);
    }

    #[test]
    fn clamps_region_shift_chunks_on_deserialize() {
        let low: ServerConfig =
            toml::from_str("[performance]\nregion_shift_chunks = 0\n").expect("parse low");
        assert_eq!(low.performance.region_shift_chunks, 1);

        let neg: ServerConfig =
            toml::from_str("[performance]\nregion_shift_chunks = -3\n").expect("parse neg");
        assert_eq!(neg.performance.region_shift_chunks, 1);

        let high: ServerConfig =
            toml::from_str("[performance]\nregion_shift_chunks = 99\n").expect("parse high");
        assert_eq!(high.performance.region_shift_chunks, 16);

        let valid: ServerConfig =
            toml::from_str("[performance]\nregion_shift_chunks = 8\n").expect("parse valid");
        assert_eq!(valid.performance.region_shift_chunks, 8);
    }
}
