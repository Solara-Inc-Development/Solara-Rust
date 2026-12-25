//! Phase 36 custom datapack loader (`pack.mcmeta`), `.mcfunction` parser/executor,
//! function tag hooks (`#minecraft:load`, `#minecraft:tick`), and `/reload` manager.

use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

pub const MAX_FUNCTION_CALL_DEPTH: usize = 64;
pub const MAX_COMMANDS_PER_FUNCTION: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackMeta {
    pub name: String,
    pub description: String,
    pub pack_format: i64,
    pub enabled: bool,
}

/// Parses a clean-room `pack.mcmeta` JSON file safely (zero panics on malformed JSON).
pub fn parse_pack_mcmeta(name: &str, raw_json: &str) -> Option<PackMeta> {
    let val: Value = serde_json::from_str(raw_json).ok()?;
    let pack = val.get("pack")?;
    let pack_format = pack.get("pack_format").and_then(Value::as_i64).unwrap_or(0);
    let description = match pack.get("description") {
        Some(Value::String(s)) => s.clone(),
        Some(other) => other
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        None => String::new(),
    };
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
        let lines = source
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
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
        self.reload_count += 1;

        if let Ok(entries) = fs::read_dir(datapacks_dir) {
            let mut dirs: Vec<_> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            for pack_dir in dirs {
                let pack_name = pack_dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("pack");
                let meta_path = pack_dir.join("pack.mcmeta");
                if let Ok(raw) = fs::read_to_string(&meta_path)
                    && let Some(meta) = parse_pack_mcmeta(pack_name, &raw)
                {
                    self.packs.push(meta);
                }
                let data_dir = pack_dir.join("data");
                if let Ok(ns_entries) = fs::read_dir(&data_dir) {
                    for ns_entry in ns_entries.flatten() {
                        let ns_path = ns_entry.path();
                        if !ns_path.is_dir() {
                            continue;
                        }
                        let Some(ns) = ns_path.file_name().and_then(|s| s.to_str()) else {
                            continue;
                        };
                        for folder in ["function", "functions"] {
                            let fn_dir = ns_path.join(folder);
                            self.load_fn_dir(ns, &fn_dir, "");
                        }
                        self.load_tag_file(
                            &ns_path.join("tags/function/load.json"),
                            &mut self.load_tag.clone(),
                            true,
                        );
                        self.load_tag_file(
                            &ns_path.join("tags/function/tick.json"),
                            &mut self.tick_tag.clone(),
                            false,
                        );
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

    fn load_fn_dir(&mut self, ns: &str, dir: &Path, prefix: &str) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(sub) = path.file_name().and_then(|s| s.to_str()) {
                    let next = if prefix.is_empty() {
                        sub.to_string()
                    } else {
                        format!("{prefix}/{sub}")
                    };
                    self.load_fn_dir(ns, &path, &next);
                }
            } else if path.extension().and_then(|e| e.to_str()) == Some("mcfunction")
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                && let Ok(src) = fs::read_to_string(&path)
            {
                let rel = if prefix.is_empty() {
                    stem.to_string()
                } else {
                    format!("{prefix}/{stem}")
                };
                let id = format!("{ns}:{rel}");
                self.functions
                    .insert(id.clone(), McFunction::parse(&id, &src));
            }
        }
    }

    fn load_tag_file(&mut self, path: &Path, _scratch: &mut [String], is_load: bool) {
        let Ok(raw) = fs::read_to_string(path) else {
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
            if let Some(s) = item.as_str()
                && !target.iter().any(|x| x == s)
            {
                target.push(s.to_string());
            }
        }
    }

    pub fn insert_function(&mut self, id: &str, source: &str) {
        self.functions
            .insert(id.to_string(), McFunction::parse(id, source));
    }

    /// Executes `id` recursively (supports nested `function <ns:name>`) with strict depth limit.
    pub fn execute(
        &self,
        id: &str,
        run_cmd: &mut impl FnMut(&str) -> bool,
    ) -> Result<usize, FunctionError> {
        let mut depth_map = HashMap::new();
        self.exec_inner(id, 0, run_cmd, &mut depth_map)
    }

    fn exec_inner(
        &self,
        id: &str,
        depth: usize,
        run_cmd: &mut impl FnMut(&str) -> bool,
        _seen: &mut HashMap<String, usize>,
    ) -> Result<usize, FunctionError> {
        if depth >= MAX_FUNCTION_CALL_DEPTH {
            return Err(FunctionError::MaxDepthExceeded);
        }
        let norm = if id.contains(':') {
            id.to_string()
        } else {
            format!("minecraft:{id}")
        };
        let func = self
            .functions
            .get(&norm)
            .ok_or_else(|| FunctionError::NotFound(norm.clone()))?;
        let mut executed = 0usize;
        for line in &func.lines {
            if let Some(nested) = line.strip_prefix("function ").map(str::trim) {
                executed += self.exec_inner(nested, depth + 1, run_cmd, _seen)?;
            } else {
                let _ = run_cmd(line);
                executed += 1;
            }
        }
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
