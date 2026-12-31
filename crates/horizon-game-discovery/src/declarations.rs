//! Directory-derived game module and flat test-folder declarations.

use std::{collections::BTreeMap, fs, path::Path};

use crate::module_files;

const VISIBILITY_HEADER: &str = "// game-module-visibility: ";
const CFG_HEADER: &str = "// game-module-cfg: ";
const NAME_HEADER: &str = "// game-module-name: ";

/// Discover area-root modules in deterministic filename order, preserving their logical scope.
/// `explicit` lists root files or directories declared separately by the caller. Every other
/// directory needs a `.game-area` marker. Headers select visibility, cfg and an optional logical
/// name; `_tests` modules default to `cfg(test)`, unless their cfg header says `always`.
pub fn declarations(game: &Path, explicit: &[&str]) -> Result<String, String> {
    let mut modules = BTreeMap::new();
    let mut seen_names: BTreeMap<String, Vec<Option<syn::Meta>>> = BTreeMap::new();
    for entry in fs::read_dir(game).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            if path
                .file_stem()
                .is_some_and(|name| explicit.iter().any(|item| name == *item))
            {
                continue;
            }
            return Err(format!(
                "{}: put game module roots in an area folder",
                path.display()
            ));
        }
        if !path.join(".game-area").is_file() {
            if path.is_dir()
                && path
                    .file_name()
                    .is_none_or(|name| !explicit.iter().any(|item| name == *item))
            {
                return Err(format!("{}: missing .game-area marker", path.display()));
            }
            continue;
        }
        let roots = collect_area_roots(&path)?;
        for (name, file) in roots {
            let (declaration_name, cfg_meta, declaration) = render_declaration(&name, &file)?;
            if modules.contains_key(&name) {
                return Err(format!("duplicate game module {name}"));
            }
            let existing = seen_names.entry(declaration_name.clone()).or_default();
            if !existing.is_empty()
                && !(existing.len() == 1
                    && cfgs_are_complementary(existing[0].as_ref(), cfg_meta.as_ref()))
            {
                return Err(format!("duplicate game module {declaration_name}"));
            }
            existing.push(cfg_meta);
            modules.insert(name, declaration);
        }
    }
    Ok(modules.into_values().collect())
}

/// Returns `true` when one `#[cfg(...)]` meta is the exact logical negation `not(<other>)`
/// of the other (allowing mutually exclusive fallback pairs such as `friends.rs` / `friends_off.rs`).
fn cfgs_are_complementary(a: Option<&syn::Meta>, b: Option<&syn::Meta>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    let negates = |wrapper: &syn::Meta, inner: &syn::Meta| match wrapper {
        syn::Meta::List(list) if list.path.is_ident("not") => list
            .parse_args::<syn::Meta>()
            .is_ok_and(|arg| quote::quote!(#arg).to_string() == quote::quote!(#inner).to_string()),
        _ => false,
    };
    negates(a, b) || negates(b, a)
}

fn collect_area_roots(area: &Path) -> Result<Vec<(String, std::path::PathBuf)>, String> {
    let mut roots: Vec<_> = module_files(area)?
        .into_iter()
        .map(|name| (name.clone(), area.join(format!("{name}.rs"))))
        .collect();
    for child in fs::read_dir(area).map_err(|e| e.to_string())? {
        let child = child.map_err(|e| e.to_string())?;
        let file = child.path().join("mod.rs");
        if file.is_file() {
            let name = child.file_name().to_string_lossy().into_owned();
            syn::parse_str::<syn::Ident>(&name).map_err(|e| e.to_string())?;
            roots.push((name, file));
        }
    }
    Ok(roots)
}

fn render_declaration(
    name: &str,
    file: &Path,
) -> Result<(String, Option<syn::Meta>, String), String> {
    let source = fs::read_to_string(file).map_err(|e| e.to_string())?;
    let visibility = source
        .lines()
        .find_map(|line| line.strip_prefix(VISIBILITY_HEADER))
        .unwrap_or("");
    if !matches!(visibility, "" | "pub" | "pub(crate)") {
        return Err(format!(
            "{}: invalid game module visibility",
            file.display()
        ));
    }
    let condition = source
        .lines()
        .find_map(|line| line.strip_prefix(CFG_HEADER));
    let (cfg_meta, cfg) = match condition {
        Some("always") => (None, String::new()),
        Some(condition) => {
            let meta = syn::parse_str::<syn::Meta>(condition)
                .map_err(|e| format!("{}: invalid game module cfg: {e}", file.display()))?;
            (Some(meta), format!("#[cfg({condition})]\n"))
        }
        None if name.ends_with("_tests") => (
            syn::parse_str::<syn::Meta>("test").ok(),
            "#[cfg(test)]\n".to_owned(),
        ),
        None => (None, String::new()),
    };
    let absolute = file.canonicalize().map_err(|e| e.to_string())?;
    let declaration_name = source
        .lines()
        .find_map(|line| line.strip_prefix(NAME_HEADER))
        .unwrap_or(name);
    syn::parse_str::<syn::Ident>(declaration_name).map_err(|e| e.to_string())?;
    Ok((
        declaration_name.to_owned(),
        cfg_meta,
        format!(
            "{cfg}#[path = {:?}]\n{visibility} mod {declaration_name};\n",
            absolute.to_string_lossy()
        ),
    ))
}

/// Declare every `*.rs` file of `directory` as a module named after its file, in file-name order,
/// for a test target's root to `include!`: a new file there needs no hand-written `mod` line. A
/// subfolder or a `mod.rs` is refused, since the flat folder would silently skip it.
pub fn folder_modules(directory: &Path) -> Result<String, String> {
    for entry in fs::read_dir(directory).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() || path.file_name().is_some_and(|name| name == "mod.rs") {
            return Err(format!(
                "{}: put each module in a file of its own here, not a folder or mod.rs",
                path.display()
            ));
        }
    }
    let mut code = String::new();
    for name in module_files(directory)? {
        let absolute = directory
            .join(format!("{name}.rs"))
            .canonicalize()
            .map_err(|e| e.to_string())?;
        code.push_str(&format!(
            "#[path = {:?}]\nmod {name};\n",
            absolute.to_string_lossy()
        ));
    }
    Ok(code)
}
