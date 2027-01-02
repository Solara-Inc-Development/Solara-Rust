//! Clean-room Singleplayer world directory manager and local loopback (`127.0.0.1`) server
//! process launcher for Solara-Client (Phase 17).
//!
//! Strictly contains ZERO server engine code: it discovers and spawns a locally installed
//! `solara-server` binary (or user-provided `--server-bin`) bound to `127.0.0.1:<port>`.

use anyhow::{Context, Result, bail};
use client_ui::{SingleplayerWorldEntry, sanitize_world_folder_name};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
const SERVER_BIN_NAME: &str = "solara-server.exe";
#[cfg(not(windows))]
const SERVER_BIN_NAME: &str = "solara-server";

/// Discovers a locally installed `solara-server` server binary for Singleplayer loopback play.
pub fn find_local_server_binary(override_bin: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = override_bin
        && p.is_file()
    {
        return Some(p.to_path_buf());
    }
    if let Ok(env_path) = std::env::var("SOLARA_SERVER_BIN") {
        let p = PathBuf::from(env_path);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(SERVER_BIN_NAME);
        if sibling.is_file() {
            return Some(sibling);
        }
        // Dev workspace sibling layout: solara-client/target/<profile> -> solara-server/target/<profile>
        if let Some(target_dir) = dir.parent()
            && let Some(client_root) = target_dir.parent()
            && let Some(ws_root) = client_root.parent()
        {
            for profile in ["release", "debug"] {
                let candidate = ws_root
                    .join("solara-server")
                    .join("target")
                    .join(profile)
                    .join(SERVER_BIN_NAME);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    // Check relative sibling from current working directory
    for rel in [
        format!("./{SERVER_BIN_NAME}"),
        format!("./target/release/{SERVER_BIN_NAME}"),
        format!("./target/debug/{SERVER_BIN_NAME}"),
    ] {
        let p = PathBuf::from(rel);
        if p.is_file() {
            return Some(p);
        }
    }
    // Search PATH
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(SERVER_BIN_NAME);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Scans `<worlds_dir>` for saved Singleplayer worlds.
pub fn scan_singleplayer_worlds(worlds_dir: &Path) -> Vec<SingleplayerWorldEntry> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(worlds_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(folder) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if folder.starts_with('.') {
            continue;
        }
        let meta_path = path.join("world.txt");
        let meta_txt = std::fs::read_to_string(&meta_path).unwrap_or_default();
        out.push(SingleplayerWorldEntry::parse_meta(folder, &meta_txt));
    }
    out.sort_by(|a, b| a.display_name.cmp(&b.display_name));
    out
}

/// Creates a new Singleplayer world folder + `world.txt` metadata file safely inside `worlds_dir`.
pub fn create_singleplayer_world(
    worlds_dir: &Path,
    display_name: &str,
    seed: &str,
    gamemode: &str,
    difficulty: &str,
) -> Result<SingleplayerWorldEntry> {
    std::fs::create_dir_all(worlds_dir)
        .with_context(|| format!("create worlds dir '{}'", worlds_dir.display()))?;
    let base = sanitize_world_folder_name(display_name);
    let mut folder = base.clone();
    let mut suffix = 2u32;
    while worlds_dir.join(&folder).exists() {
        folder = format!("{base}_{suffix}");
        suffix += 1;
    }
    let world_dir = worlds_dir.join(&folder);
    std::fs::create_dir_all(&world_dir)
        .with_context(|| format!("create world dir '{}'", world_dir.display()))?;

    let clean_display = if display_name.trim().is_empty() {
        "New World".to_string()
    } else {
        display_name.trim().to_string()
    };
    let entry = SingleplayerWorldEntry {
        folder_name: folder,
        display_name: clean_display,
        seed: seed.trim().to_string(),
        gamemode: gamemode.to_ascii_lowercase(),
        difficulty: difficulty.to_ascii_lowercase(),
    };
    std::fs::write(world_dir.join("world.txt"), entry.to_meta_txt())
        .context("write world.txt metadata")?;
    Ok(entry)
}

/// Safely deletes a Singleplayer world directory inside `worlds_dir` (prevents path traversal).
pub fn delete_singleplayer_world(worlds_dir: &Path, folder_name: &str) -> Result<()> {
    if folder_name.is_empty()
        || folder_name.contains('/')
        || folder_name.contains('\\')
        || folder_name.contains("..")
    {
        bail!("refusing to delete invalid world folder '{folder_name}'");
    }
    let target = worlds_dir.join(folder_name);
    if target.is_dir() {
        std::fs::remove_dir_all(&target)
            .with_context(|| format!("delete world '{}'", target.display()))?;
    }
    Ok(())
}

/// Reserves a free loopback port on `127.0.0.1`.
pub fn allocate_loopback_port() -> Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).context("bind ephemeral loopback port")?;
    Ok(listener.local_addr()?.port())
}

/// Running local Singleplayer server child process bound to `127.0.0.1:<port>`.
pub struct LocalServerProcess {
    pub port: u16,
    child: Child,
    stderr_log: PathBuf,
}

fn tail_log_lines(path: &Path, max_lines: usize) -> String {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return String::new();
    };
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return String::new();
    }
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].join(" | ")
}

impl LocalServerProcess {
    /// Spawns a locally installed `solara-server` server binary in `--singleplayer-local` loopback mode
    /// and waits until its TCP listener accepts connections.
    pub fn spawn(
        server_bin: &Path,
        world_dir: &Path,
        world: &SingleplayerWorldEntry,
    ) -> Result<Self> {
        std::fs::create_dir_all(world_dir)
            .with_context(|| format!("create world directory '{}'", world_dir.display()))?;
        let logs_dir = world_dir.join("logs");
        let _ = std::fs::create_dir_all(&logs_dir);
        let stderr_log = logs_dir.join("latest-error.log");
        let eula_path = world_dir.join("eula.txt");
        if !eula_path.exists() {
            std::fs::write(&eula_path, "eula=true\n").context("save world configuration")?;
        }
        let props_path = world_dir.join("server.properties");
        if !props_path.exists() {
            let mut props = format!(
                "server-ip=127.0.0.1\nonline-mode=false\ngamemode={}\ndifficulty={}\n",
                world.gamemode, world.difficulty
            );
            if !world.seed.trim().is_empty() {
                let clean_seed: String = world
                    .seed
                    .trim()
                    .chars()
                    .filter(|&c| c != '\r' && c != '\n' && c != '\0')
                    .collect();
                props.push_str(&format!("level-seed={clean_seed}\n"));
            }
            std::fs::write(&props_path, props).context("save world properties")?;
        }

        let stderr_stdio = std::fs::File::create(&stderr_log)
            .map(Stdio::from)
            .unwrap_or_else(|_| Stdio::null());

        let port = allocate_loopback_port()?;
        let mut cmd = Command::new(server_bin);
        cmd.arg("--config-dir")
            .arg(world_dir)
            .arg("--singleplayer-local")
            .arg(port.to_string())
            .arg("--world")
            .arg(world_dir.join("world"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr_stdio);
        if !world.seed.trim().is_empty() {
            cmd.arg("--seed").arg(world.seed.trim());
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let child = cmd
            .spawn()
            .with_context(|| format!("failed to launch world engine '{}'", server_bin.display()))?;

        let mut proc_handle = Self {
            port,
            child,
            stderr_log,
        };
        proc_handle.wait_until_ready(Duration::from_secs(30))?;
        Ok(proc_handle)
    }

    fn wait_until_ready(&mut self, timeout: Duration) -> Result<()> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Ok(Some(status)) = self.child.try_wait() {
                let tail = tail_log_lines(&self.stderr_log, 4);
                if tail.is_empty() {
                    bail!("world exited early ({status})");
                }
                bail!("world exited early ({status}): {tail}");
            }
            if std::net::TcpStream::connect_timeout(
                &std::net::SocketAddr::from(([127, 0, 0, 1], self.port)),
                Duration::from_millis(120),
            )
            .is_ok()
            {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(60));
        }
        let tail = tail_log_lines(&self.stderr_log, 4);
        if tail.is_empty() {
            bail!("timed out while loading world");
        }
        bail!("timed out while loading world: {tail}")
    }

    /// Gracefully waits briefly for `--singleplayer-local` auto-save & exit, then kills if needed.
    pub fn shutdown(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for LocalServerProcess {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn singleplayer_world_lifecycle_and_path_traversal_guard() {
        let base =
            std::env::temp_dir().join(format!("solara_client_p17_worlds_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);

        let w1 = create_singleplayer_world(&base, "My Survival!", "12345", "survival", "normal")
            .expect("create world 1");
        assert_eq!(w1.folder_name, "my_survival");
        assert_eq!(w1.seed, "12345");

        let w2 = create_singleplayer_world(&base, "My Survival!", "", "creative", "peaceful")
            .expect("create world 2");
        assert_eq!(w2.folder_name, "my_survival_2");

        let scanned = scan_singleplayer_worlds(&base);
        assert_eq!(scanned.len(), 2);

        // Path traversal must be rejected
        assert!(delete_singleplayer_world(&base, "../escape").is_err());
        delete_singleplayer_world(&base, &w1.folder_name).expect("delete world 1");
        assert_eq!(scan_singleplayer_worlds(&base).len(), 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn allocates_ephemeral_loopback_port() {
        let port = allocate_loopback_port().expect("ephemeral loopback port");
        assert!(port > 0);
    }
}
