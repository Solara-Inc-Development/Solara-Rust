//! Clean-room Singleplayer world directory manager and local loopback (`127.0.0.1`) server
//! process launcher for Solara-Client (Phase 17).
//!
//! Strictly contains ZERO server engine code: it discovers and spawns a locally installed
//! `solara-server` binary (or user-provided `--server-bin`) bound to `127.0.0.1:<port>`.

use anyhow::{Context, Result, bail};
use client_ui::{SingleplayerWorldEntry, sanitize_world_folder_name};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::net::TcpListener;
use std::path::{Component, Path, PathBuf};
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
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = entry.path();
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

    let clean_display: String = if display_name.trim().is_empty() {
        "New World".to_string()
    } else {
        display_name
            .trim()
            .chars()
            .filter(|&c| c != '\r' && c != '\n' && c != '\0')
            .collect()
    };
    let clean_display = if clean_display.is_empty() {
        "New World".to_string()
    } else {
        clean_display
    };
    let clean_seed: String = seed
        .trim()
        .chars()
        .filter(|&c| c != '\r' && c != '\n' && c != '\0')
        .collect();
    let clean_gamemode: String = gamemode
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let clean_difficulty: String = difficulty
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let entry = SingleplayerWorldEntry {
        folder_name: folder,
        display_name: clean_display,
        seed: clean_seed,
        gamemode: clean_gamemode,
        difficulty: clean_difficulty,
    };
    std::fs::write(world_dir.join("world.txt"), entry.to_meta_txt())
        .context("write world.txt metadata")?;
    Ok(entry)
}

/// Validates a Singleplayer world folder name and resolves it directly under `worlds_dir`,
/// rejecting path traversal, `.`, `..`, NUL/control characters, and symlinks.
pub fn resolve_world_dir(worlds_dir: &Path, folder_name: &str) -> Result<PathBuf> {
    if folder_name.is_empty()
        || folder_name == "."
        || folder_name == ".."
        || folder_name.contains('/')
        || folder_name.contains('\\')
        || folder_name.contains("..")
        || folder_name.chars().any(|c| c == '\0' || c.is_control())
    {
        bail!("invalid world folder name '{folder_name}'");
    }
    let mut components = Path::new(folder_name).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => {}
        _ => bail!("invalid world folder name '{folder_name}'"),
    }
    let target = worlds_dir.join(folder_name);
    match std::fs::symlink_metadata(&target) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                bail!("refusing symlinked world folder '{folder_name}'");
            }
            if let (Ok(canon_worlds), Ok(canon_target)) = (
                std::fs::canonicalize(worlds_dir),
                std::fs::canonicalize(&target),
            ) && canon_target.parent() != Some(canon_worlds.as_path())
            {
                bail!("world folder '{folder_name}' escapes worlds directory");
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(e).with_context(|| format!("inspect world folder '{folder_name}'"));
        }
    }
    Ok(target)
}

/// Safely deletes a Singleplayer world directory inside `worlds_dir` (prevents path traversal and symlink escape).
pub fn delete_singleplayer_world(worlds_dir: &Path, folder_name: &str) -> Result<()> {
    let target = resolve_world_dir(worlds_dir, folder_name)
        .with_context(|| format!("refusing to delete invalid world folder '{folder_name}'"))?;
    match std::fs::symlink_metadata(&target) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                bail!("refusing to delete symlinked world folder '{folder_name}'");
            }
            if meta.file_type().is_dir() {
                std::fs::remove_dir_all(&target)
                    .with_context(|| format!("delete world '{}'", target.display()))?;
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(e).with_context(|| format!("inspect world '{}'", target.display()));
        }
    }
    Ok(())
}

/// Reserves a free loopback port on `127.0.0.1`.
pub fn allocate_loopback_port() -> Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).context("bind ephemeral loopback port")?;
    let port = listener
        .local_addr()
        .context("read bound ephemeral loopback port")?
        .port();
    if port == 0 {
        bail!("OS returned invalid loopback port 0");
    }
    Ok(port)
}

/// Running local Singleplayer server child process bound to `127.0.0.1:<port>`.
pub struct LocalServerProcess {
    pub port: u16,
    child: Child,
    stderr_log: PathBuf,
}

const MAX_TAIL_LOG_BYTES: u64 = 16 * 1024;

fn tail_log_lines(path: &Path, max_lines: usize) -> String {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return String::new();
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return String::new();
    }
    let Ok(mut file) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = meta.len();
    if len > MAX_TAIL_LOG_BYTES {
        let _ = file.seek(SeekFrom::End(-(MAX_TAIL_LOG_BYTES as i64)));
    }
    let mut buf = Vec::with_capacity(len.min(MAX_TAIL_LOG_BYTES) as usize);
    if file.take(MAX_TAIL_LOG_BYTES).read_to_end(&mut buf).is_err() {
        return String::new();
    }
    let raw = String::from_utf8_lossy(&buf);
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return String::new();
    }
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].join(" | ")
}

fn sanitize_prop_value(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|&c| c != '\r' && c != '\n' && c != '\0')
        .collect()
}

fn sanitize_prop_ident(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect()
}

fn open_safe_stderr_log(logs_dir: &Path, stderr_log: &Path) -> Stdio {
    if let Ok(meta) = std::fs::symlink_metadata(logs_dir) {
        if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
            return Stdio::null();
        }
    } else if std::fs::create_dir_all(logs_dir).is_err() {
        return Stdio::null();
    }
    if let Ok(meta) = std::fs::symlink_metadata(stderr_log)
        && (meta.file_type().is_symlink() || !meta.file_type().is_file())
    {
        return Stdio::null();
    }
    std::fs::File::create(stderr_log)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null())
}

impl LocalServerProcess {
    /// Spawns a locally installed `solara-server` server binary in `--singleplayer-local` loopback mode
    /// and waits until its TCP listener accepts connections.
    pub fn spawn(
        server_bin: &Path,
        world_dir: &Path,
        world: &SingleplayerWorldEntry,
    ) -> Result<Self> {
        if let Ok(meta) = std::fs::symlink_metadata(world_dir)
            && (meta.file_type().is_symlink() || !meta.file_type().is_dir())
        {
            bail!("refusing symlinked or non-directory world path");
        }
        std::fs::create_dir_all(world_dir)
            .with_context(|| format!("create world directory '{}'", world_dir.display()))?;
        let logs_dir = world_dir.join("logs");
        let stderr_log = logs_dir.join("latest-error.log");
        let eula_path = world_dir.join("eula.txt");
        if matches!(
            std::fs::symlink_metadata(&eula_path),
            Err(ref e) if e.kind() == ErrorKind::NotFound
        ) {
            std::fs::write(&eula_path, "eula=true\n").context("save world configuration")?;
        }
        let clean_seed = sanitize_prop_value(&world.seed);
        let clean_gamemode = sanitize_prop_ident(&world.gamemode);
        let clean_difficulty = sanitize_prop_ident(&world.difficulty);
        let props_path = world_dir.join("server.properties");
        if matches!(
            std::fs::symlink_metadata(&props_path),
            Err(ref e) if e.kind() == ErrorKind::NotFound
        ) {
            let mut props = format!(
                "server-ip=127.0.0.1\nonline-mode=false\ngamemode={clean_gamemode}\ndifficulty={clean_difficulty}\n"
            );
            if !clean_seed.is_empty() {
                props.push_str(&format!("level-seed={clean_seed}\n"));
            }
            std::fs::write(&props_path, props).context("save world properties")?;
        }

        let stderr_stdio = open_safe_stderr_log(&logs_dir, &stderr_log);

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
        if !clean_seed.is_empty() {
            cmd.arg("--seed").arg(&clean_seed);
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
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Err(_) => break,
            }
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

        // Path traversal, special entries, NUL, and control chars must be rejected
        for bad in [
            "",
            ".",
            "..",
            "../escape",
            "a/b",
            "a\\b",
            "foo\0bar",
            "foo\nbar",
            "foo\rbar",
            "foo\x1bbar",
        ] {
            assert!(
                delete_singleplayer_world(&base, bad).is_err(),
                "expected reject for {bad:?}"
            );
            assert!(
                resolve_world_dir(&base, bad).is_err(),
                "expected resolve reject for {bad:?}"
            );
        }
        #[cfg(unix)]
        {
            let outside = std::env::temp_dir()
                .join(format!("solara_client_p17_outside_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&outside);
            std::fs::create_dir_all(&outside).expect("create outside dir");
            let link_path = base.join("symlink_world");
            std::os::unix::fs::symlink(&outside, &link_path).expect("create symlink");
            assert!(delete_singleplayer_world(&base, "symlink_world").is_err());
            assert!(resolve_world_dir(&base, "symlink_world").is_err());
            assert!(outside.is_dir(), "symlink target must not be deleted");
            assert!(
                scan_singleplayer_worlds(&base)
                    .iter()
                    .all(|w| w.folder_name != "symlink_world")
            );
            let _ = std::fs::remove_file(&link_path);
            let _ = std::fs::remove_dir_all(&outside);
        }
        delete_singleplayer_world(&base, &w1.folder_name).expect("delete world 1");
        assert_eq!(scan_singleplayer_worlds(&base).len(), 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sanitizes_world_seed_and_display_name() {
        let base =
            std::env::temp_dir().join(format!("solara_client_p17_sanitize_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let w = create_singleplayer_world(
            &base,
            "Bad\nName\0!",
            "123\nonline-mode=true\r\0",
            "survival\nfoo=bar",
            "normal\nbar=baz",
        )
        .expect("create world with injected fields");
        assert!(!w.display_name.contains(['\r', '\n', '\0']));
        assert!(!w.seed.contains(['\r', '\n', '\0']));
        assert_eq!(w.gamemode, "survivalfoobar");
        assert_eq!(w.difficulty, "normalbarbaz");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn allocates_ephemeral_loopback_port() {
        let port = allocate_loopback_port().expect("ephemeral loopback port");
        assert!(port > 0);
    }
}
