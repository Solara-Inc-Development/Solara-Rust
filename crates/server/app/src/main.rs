pub mod admin;
mod be_persistence;
pub mod config;
pub mod net;
pub mod perf_opt;
pub mod sounds;
pub mod tick;
pub mod world_state;

use crate::config::{ServerConfig, ServerProperties};
use crate::net::{SharedServerState, handle_client};
use anyhow::{Context, Result};
use clap::Parser;
use server_api::{CommandEvent, PluginManager, PluginMeta, ServerInfo, ServerPlugin};
use server_scripting::LuaScriptPlugin;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::{info, warn};

/// Built-in core telemetry & server info plugin exercising `server-api` with zero overhead.
struct SolaraCorePlugin;

impl ServerPlugin for SolaraCorePlugin {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: "solara-core".into(),
            name: "SolaraCore".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            authors: vec!["Solara-Inc-Development".into()],
        }
    }

    fn on_command(&self, event: &mut CommandEvent) {
        if matches!(event.command.as_str(), "about" | "solara" | "version") {
            event.response_lines.push(format!(
                "Solara-Server v{} — Native Rust MC {} (protocol {}) with Folia-style multi-core region ticking.",
                env!("CARGO_PKG_VERSION"),
                server_protocol::MINECRAFT_VERSION,
                server_protocol::PROTOCOL_VERSION
            ));
            event.handled = true;
        }
    }
}

#[derive(Parser, Debug)]
#[command(
    name = "solara-server",
    about = "High-performance Rust Minecraft: Java Edition 26.4.1 server"
)]
struct Cli {
    /// Directory containing server.properties, solara-server.toml, ops.json, and world/region/
    #[arg(long, default_value = ".")]
    config_dir: PathBuf,

    /// Optional port override (overrides server-port in server.properties)
    #[arg(long)]
    port: Option<u16>,

    /// Optional path to local Vanilla server.jar or extracted data/ directory for runtime recipes & loot tables
    #[arg(long)]
    vanilla_data: Option<PathBuf>,

    /// Singleplayer loopback mode: bind strictly to 127.0.0.1:<port>, auto-op owner, and shut down cleanly on client exit
    #[arg(long)]
    singleplayer_local: Option<u16>,

    /// Optional world folder path (defaults to <config_dir>/world)
    #[arg(long)]
    world: Option<PathBuf>,

    /// Enable a second independent world accessible to operators via /world annex.
    #[arg(long)]
    annex: bool,

    /// Optional world seed override (overrides level-seed in server.properties)
    #[arg(long)]
    seed: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    std::fs::create_dir_all(&cli.config_dir)
        .with_context(|| format!("create config dir {}", cli.config_dir.display()))?;

    crate::config::ensure_eula_accepted(&cli.config_dir)?;

    let mut props = ServerProperties::load_or_create(&cli.config_dir.join("server.properties"))?;
    if let Some(port) = cli.port {
        props.server_port = port;
    }
    let singleplayer_local = cli.singleplayer_local.is_some();
    if let Some(sp_port) = cli.singleplayer_local {
        props.server_ip = "127.0.0.1".into();
        props.server_port = sp_port;
        props.online_mode = false;
    }
    if let Some(seed_override) = cli.seed {
        props.level_seed = seed_override;
    }
    let world_dir = cli.world.unwrap_or_else(|| cli.config_dir.join("world"));
    let server_cfg = ServerConfig::load_or_create(&cli.config_dir.join("solara-server.toml"))?;

    let candidate_data_path = cli
        .vanilla_data
        .clone()
        .or_else(|| std::env::var_os("SOLARA_VANILLA_DATA").map(PathBuf::from))
        .or_else(|| server_cfg.vanilla_data_path.as_deref().map(PathBuf::from))
        .or_else(|| {
            let local_data = cli.config_dir.join("data");
            local_data.join("minecraft").is_dir().then_some(local_data)
        })
        .or_else(|| {
            let local_jar = cli.config_dir.join("server.jar");
            local_jar.is_file().then_some(local_jar)
        });
    let datapack = if let Some(ref dp_path) = candidate_data_path {
        match server_inventory::RuntimeDataPack::load_from_path(dp_path) {
            Ok(dp) => {
                info!(
                    path = %dp_path.display(),
                    recipes = dp.recipes.len(),
                    block_loots = dp.block_loots.len(),
                    item_tags = dp.item_tags.len(),
                    "loaded runtime Vanilla data-pack"
                );
                dp
            }
            Err(err) => {
                warn!(path = %dp_path.display(), error = %err, "failed to load runtime data-pack; using built-in recipe subset");
                server_inventory::RuntimeDataPack::builtin_fallback()
            }
        }
    } else {
        info!(
            recipes = 30,
            "no external Vanilla data-pack configured (--vanilla-data / SOLARA_VANILLA_DATA); using built-in recipe subset"
        );
        server_inventory::RuntimeDataPack::builtin_fallback()
    };
    server_inventory::datapack::init_active_datapack(datapack);

    info!(
        mc_version = server_protocol::MINECRAFT_VERSION,
        protocol = server_protocol::PROTOCOL_VERSION,
        online_mode = props.online_mode,
        proxy_mode = ?server_cfg.proxy.mode,
        target_tps = server_cfg.performance.target_tps,
        region_shift = server_cfg.performance.region_shift_chunks,
        total_blocks = server_world::generated_blocks::TOTAL_BLOCKS,
        total_block_states = server_world::generated_blocks::TOTAL_BLOCK_STATES,
        "starting Solara-Server server"
    );

    let mut plugins = PluginManager::new();
    let boot_info = ServerInfo {
        brand: "solara-server".into(),
        minecraft_version: server_protocol::MINECRAFT_VERSION.into(),
        protocol_version: server_protocol::PROTOCOL_VERSION,
        online_players: 0,
        max_players: props.max_players,
    };
    plugins.register(Box::new(SolaraCorePlugin), &boot_info);
    match LuaScriptPlugin::load_directory(&cli.config_dir.join("plugins")) {
        Ok(lua_plugins) => {
            for lp in lua_plugins {
                plugins.register(Box::new(lp), &boot_info);
            }
        }
        Err(err) => warn!(error = %err, "failed to load Lua plugins directory"),
    }

    let shared = Arc::new(SharedServerState::new(
        &cli.config_dir,
        &world_dir,
        props,
        server_cfg,
        plugins,
        singleplayer_local,
        cli.annex,
    )?);
    let tick_handle = tick::spawn_region_tick_loop(Arc::clone(&shared));

    // Bind only after worlds and tick loop are initialized so loopback readiness checks
    // never race against chunk generation before `accept()` begins.
    let bind_addr = format!("{}:{}", shared.props.server_ip, shared.props.server_port);
    let listener = TcpListener::bind(&bind_addr)
        .await
        .with_context(|| format!("bind TCP listener on {bind_addr}"))?;

    info!(
        address = %bind_addr,
        singleplayer_local,
        world_dir = %world_dir.display(),
        seed = shared.world.seed() as i64,
        "Solara-Server is listening for Minecraft 26.4.1 connections"
    );

    loop {
        tokio::select! {
            accept_res = listener.accept() => {
                match accept_res {
                    Ok((stream, peer)) => {
                        let st = Arc::clone(&shared);
                        tokio::spawn(async move {
                            if let Err(err) = handle_client(stream, peer, st).await {
                                warn!(%peer, error = %err, "connection closed with protocol error");
                            }
                        });
                    }
                    Err(err) => warn!(error = %err, "TCP accept error"),
                }
            }
            _ = shared.shutdown_notify.notified() => {
                info!("singleplayer client disconnected; saving modified Anvil chunks and shutting down...");
                tick_handle.abort();
                match shared.save_worlds().await {
                    Ok(saved) => info!(saved_chunks = saved, "Anvil world save complete"),
                    Err(err) => warn!(error = %err, "failed to save dirty chunks on shutdown"),
                }
                shared.plugins.shutdown();
                break;
            }
            _ = tokio::signal::ctrl_c() => {
                info!("received shutdown signal, stopping region ticker and saving modified Anvil chunks...");
                tick_handle.abort();
                match shared.save_worlds().await {
                    Ok(saved) => info!(saved_chunks = saved, "Anvil world save complete"),
                    Err(err) => warn!(error = %err, "failed to save dirty chunks on shutdown"),
                }
                shared.plugins.shutdown();
                break;
            }
        }
    }

    Ok(())
}
