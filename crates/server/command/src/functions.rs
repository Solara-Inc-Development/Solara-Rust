//! Phase 36 custom datapack loader (`pack.mcmeta`), `.mcfunction` parser/executor,
//! function tag hooks (`#minecraft:load`, `#minecraft:tick`), and `/reload` manager.

use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::Path;

pub const MAX_FUNCTION_CALL_DEPTH: usize = 64;
pub const MAX_COMMANDS_PER_FUNCTION: usize = 4096;
pub const MAX_TOTAL_COMMANDS_EXECUTED: usize = 65_536;
pub const MAX_PACK_MCMETA_BYTES: usize = 64 * 1024;
pub const MAX_TAG_FILE_BYTES: usize = 256 * 1024;
pub const MAX_FUNCTION_FILE_BYTES: usize = 512 * 1024;
pub const MAX_FUNCTION_LINE_BYTES: usize = 4096;
pub const MAX_FUNCTION_DIR_DEPTH: usize = 16;
pub const MAX_LOADED_PACKS: usize = 256;
pub const MAX_LOADED_FUNCTIONS: usize = 4096;
pub const MAX_TAG_ENTRIES: usize = 1024;
const MAX_FUNCTION_ID_BYTES: usize = 256;
const MAX_PACK_DESCRIPTION_BYTES: usize = 4096;

fn floor_char_boundary(s: &str, max_bytes: usize) -> usize {
    if max_bytes >= s.len() {
        return s.len();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    end
}

fn is_valid_pack_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
        && !name.chars().any(char::is_control)
}

fn is_valid_resource_segment(seg: &str) -> bool {
    !seg.is_empty()
        && seg.len() <= 128
        && seg != "."
        && seg != ".."
        && !seg.contains("..")
        && seg.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.')
        })
}

fn is_valid_function_id(id: &str) -> bool {
    if id.is_empty()
        || id.len() > MAX_FUNCTION_ID_BYTES
        || id.contains("..")
        || id.contains('\\')
        || id.contains('\0')
        || id.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let path = match id.split_once(':') {
        Some((ns, rest)) => {
            if !is_valid_resource_segment(ns) || rest.contains(':') {
                return false;
            }
            rest
        }
        None => id,
    };
    !path.is_empty() && path.split('/').all(is_valid_resource_segment)
}

fn read_bounded_utf8(path: &Path, max_bytes: usize) -> Option<String> {
    let smeta = fs::symlink_metadata(path).ok()?;
    if smeta.file_type().is_symlink() || !smeta.file_type().is_file() {
        return None;
    }
    if smeta.len() > max_bytes as u64 {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > max_bytes as u64 {
        return None;
    }
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0).min(max_bytes));
    file.take((max_bytes as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > max_bytes {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| !m.file_type().is_symlink() && m.file_type().is_dir())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackMeta {
    pub name: String,
    pub description: String,
    pub pack_format: i64,
    pub enabled: bool,
}

/// Parses a clean-room `pack.mcmeta` JSON file safely (zero panics on malformed JSON).
pub fn parse_pack_mcmeta(name: &str, raw_json: &str) -> Option<PackMeta> {
    if raw_json.len() > MAX_PACK_MCMETA_BYTES {
        return None;
    }
    let val: Value = serde_json::from_str(raw_json).ok()?;
    let pack = val.get("pack")?;
    let pack_format = pack.get("pack_format").and_then(Value::as_i64).unwrap_or(0);
    let mut description = match pack.get("description") {
        Some(Value::String(s)) => s.clone(),
        Some(other) => other
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        None => String::new(),
    };
    let end = floor_char_boundary(&description, MAX_PACK_DESCRIPTION_BYTES);
    description.truncate(end);
    Some(PackMeta {
        name: name.to_string(),
        description,
        pack_format,
        enabled: true,
    })
}

/// Parsed `.mcfunction` command script with comments/blank lines stripped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McFunction {
    pub id: String,
    pub lines: Vec<String>,
}

impl McFunction {
    pub fn parse(id: &str, source: &str) -> Self {
        let bounded = if source.len() > MAX_FUNCTION_FILE_BYTES {
            let cut = floor_char_boundary(source, MAX_FUNCTION_FILE_BYTES);
            let slice = &source[..cut];
            // Drop the trailing partial line so a truncated command is never half-executed.
            slice.rfind('\n').map_or("", |pos| &slice[..pos])
        } else {
            source
        };
        let lines = bounded
            .lines()
            .map(str::trim)
            .filter(|l| {
                !l.is_empty()
                    && !l.starts_with('#')
                    && l.len() <= MAX_FUNCTION_LINE_BYTES
                    && !l.chars().any(|c| c.is_control() && c != '\t')
            })
            .take(MAX_COMMANDS_PER_FUNCTION)
            .map(|l| l.strip_prefix('/').unwrap_or(l).to_string())
            .collect();
        Self {
            id: id.to_string(),
            lines,
        }
    }
}

/// Registry of loaded custom datapacks, `.mcfunction` scripts, and `#load`/`#tick` tags.
#[derive(Debug, Clone, Default)]
pub struct FunctionRegistry {
    pub packs: Vec<PackMeta>,
    pub functions: BTreeMap<String, McFunction>,
    pub load_tag: Vec<String>,
    pub tick_tag: Vec<String>,
    pub reload_count: u64,
}

impl FunctionRegistry {
    /// Reloads all datapacks under `datapacks_dir` (`<pack>/pack.mcmeta` + `data/<ns>/function/*.mcfunction`).
    pub fn reload_from_dir(&mut self, datapacks_dir: &Path) -> ReloadSummary {
        self.packs.clear();
        self.functions.clear();
        self.load_tag.clear();
        self.tick_tag.clear();
        self.reload_count = self.reload_count.saturating_add(1);

        if is_real_dir(datapacks_dir)
            && let Ok(entries) = fs::read_dir(datapacks_dir)
        {
            let mut dirs: Vec<_> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| is_real_dir(p))
                .collect();
            dirs.sort();
            for pack_dir in dirs.into_iter().take(MAX_LOADED_PACKS) {
                let Some(pack_name) = pack_dir.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !is_valid_pack_name(pack_name) {
                    continue;
                }
                let meta_path = pack_dir.join("pack.mcmeta");
                if let Some(raw) = read_bounded_utf8(&meta_path, MAX_PACK_MCMETA_BYTES)
                    && let Some(meta) = parse_pack_mcmeta(pack_name, &raw)
                {
                    self.packs.push(meta);
                }
                let data_dir = pack_dir.join("data");
                if is_real_dir(&data_dir)
                    && let Ok(ns_entries) = fs::read_dir(&data_dir)
                {
                    let mut ns_paths: Vec<_> = ns_entries
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| is_real_dir(p))
                        .collect();
                    ns_paths.sort();
                    for ns_path in ns_paths {
                        let Some(ns) = ns_path.file_name().and_then(|s| s.to_str()) else {
                            continue;
                        };
                        if !is_valid_resource_segment(ns) {
                            continue;
                        }
                        for folder in ["function", "functions"] {
                            let fn_dir = ns_path.join(folder);
                            if is_real_dir(&fn_dir) {
                                self.load_fn_dir(ns, &fn_dir, "", 0);
                            }
                        }
                        let tags_dir = ns_path.join("tags");
                        let fn_tags_dir = tags_dir.join("function");
                        if is_real_dir(&tags_dir) && is_real_dir(&fn_tags_dir) {
                            self.load_tag_file(&fn_tags_dir.join("load.json"), true);
                            self.load_tag_file(&fn_tags_dir.join("tick.json"), false);
                        }
                    }
                }
            }
        }

        ReloadSummary {
            packs_loaded: self.packs.len(),
            functions_loaded: self.functions.len(),
            load_entries: self.load_tag.len(),
            tick_entries: self.tick_tag.len(),
            reload_generation: self.reload_count,
        }
    }

    fn load_fn_dir(&mut self, ns: &str, dir: &Path, prefix: &str, dir_depth: usize) {
        if dir_depth >= MAX_FUNCTION_DIR_DEPTH || self.functions.len() >= MAX_LOADED_FUNCTIONS {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            if self.functions.len() >= MAX_LOADED_FUNCTIONS {
                return;
            }
            let Ok(smeta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if smeta.file_type().is_symlink() {
                continue;
            }
            if smeta.file_type().is_dir() {
                if let Some(sub) = path.file_name().and_then(|s| s.to_str())
                    && is_valid_resource_segment(sub)
                {
                    let next = if prefix.is_empty() {
                        sub.to_string()
                    } else {
                        format!("{prefix}/{sub}")
                    };
                    self.load_fn_dir(ns, &path, &next, dir_depth + 1);
                }
            } else if smeta.file_type().is_file()
                && path.extension().and_then(|e| e.to_str()) == Some("mcfunction")
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                && is_valid_resource_segment(stem)
                && let Some(src) = read_bounded_utf8(&path, MAX_FUNCTION_FILE_BYTES)
            {
                let rel = if prefix.is_empty() {
                    stem.to_string()
                } else {
                    format!("{prefix}/{stem}")
                };
                let id = format!("{ns}:{rel}");
                if is_valid_function_id(&id) {
                    self.functions
                        .insert(id.clone(), McFunction::parse(&id, &src));
                }
            }
        }
    }

    fn load_tag_file(&mut self, path: &Path, is_load: bool) {
        let Some(raw) = read_bounded_utf8(path, MAX_TAG_FILE_BYTES) else {
            return;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            return;
        };
        let Some(arr) = val.get("values").and_then(Value::as_array) else {
            return;
        };
        let target = if is_load {
            &mut self.load_tag
        } else {
            &mut self.tick_tag
        };
        for item in arr {
            if target.len() >= MAX_TAG_ENTRIES {
                break;
            }
            if let Some(s) = item.as_str()
                && is_valid_function_id(s)
                && !target.iter().any(|x| x == s)
            {
                target.push(s.to_string());
            }
        }
    }

    pub fn insert_function(&mut self, id: &str, source: &str) {
        if self.functions.len() >= MAX_LOADED_FUNCTIONS && !self.functions.contains_key(id) {
            return;
        }
        self.functions
            .insert(id.to_string(), McFunction::parse(id, source));
    }

    /// Executes `id` recursively (supports nested `function <ns:name>`) with strict depth,
    /// cycle, and global command-budget limits.
    pub fn execute(
        &self,
        id: &str,
        run_cmd: &mut impl FnMut(&str) -> bool,
    ) -> Result<usize, FunctionError> {
        let mut active_stack = HashSet::new();
        let mut remaining_budget = MAX_TOTAL_COMMANDS_EXECUTED;
        self.exec_inner(id, 0, run_cmd, &mut active_stack, &mut remaining_budget)
    }

    fn exec_inner(
        &self,
        id: &str,
        depth: usize,
        run_cmd: &mut impl FnMut(&str) -> bool,
        active_stack: &mut HashSet<String>,
        remaining_budget: &mut usize,
    ) -> Result<usize, FunctionError> {
        if depth >= MAX_FUNCTION_CALL_DEPTH {
            return Err(FunctionError::MaxDepthExceeded);
        }
        let norm = if id.contains(':') {
            id.to_string()
        } else {
            format!("minecraft:{id}")
        };
        if !is_valid_function_id(&norm) {
            return Err(FunctionError::NotFound(norm));
        }
        if !active_stack.insert(norm.clone()) {
            return Err(FunctionError::MaxDepthExceeded);
        }
        let Some(func) = self.functions.get(&norm) else {
            active_stack.remove(&norm);
            return Err(FunctionError::NotFound(norm));
        };
        let mut executed = 0usize;
        for line in &func.lines {
            if *remaining_budget == 0 {
                active_stack.remove(&norm);
                return Err(FunctionError::MaxDepthExceeded);
            }
            *remaining_budget -= 1;
            if let Some(nested) = line
                .strip_prefix("function")
                .and_then(|r| r.strip_prefix(char::is_whitespace))
                .map(str::trim)
            {
                match self.exec_inner(nested, depth + 1, run_cmd, active_stack, remaining_budget) {
                    Ok(n) => executed = executed.saturating_add(n),
                    Err(e) => {
                        active_stack.remove(&norm);
                        return Err(e);
                    }
                }
            } else {
                let _ = run_cmd(line);
                executed = executed.saturating_add(1);
            }
        }
        active_stack.remove(&norm);
        Ok(executed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReloadSummary {
    pub packs_loaded: usize,
    pub functions_loaded: usize,
    pub load_entries: usize,
    pub tick_entries: usize,
    pub reload_generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FunctionError {
    NotFound(String),
    MaxDepthExceeded,
}
