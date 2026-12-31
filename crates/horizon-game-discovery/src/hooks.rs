//! Hook forwarder assembly and native/LAN/host module declarations.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use crate::module_files;

/// The hook method that several files may define: its forwarder calls each in file-name order.
const FAN_OUT_HOOK: &str = "register";

struct Fragment {
    file: String,
    owner: proc_macro2::TokenStream,
    sig: syn::Signature,
}

/// Assemble the one `Hooks` object of a test target from the fragments in `directory`: every `*.rs`
/// file may hold inherent `impl <Feature>Hooks { pub(super) fn <hook>(&self, ..) }` blocks
/// (`<Feature>Hooks` a unit struct of that file), and the result is `struct Mod;` with one
/// `impl Hooks for Mod` whose methods forward to the fragments, each signature copied verbatim, so
/// the compiler checks it against `Hooks` there. A hook method has one owner: two files defining it
/// is an error naming both. The exception is `register`, the registration moment every feature
/// takes part in: it forwards to each definition in file-name order.
pub fn folder_hooks(directory: &Path) -> Result<String, String> {
    let mut methods: BTreeMap<String, Vec<Fragment>> = BTreeMap::new();
    for stem in module_files(directory)? {
        let file = format!("{stem}.rs");
        let text = fs::read_to_string(directory.join(&file)).map_err(|e| format!("{file}: {e}"))?;
        let parsed = syn::parse_file(&text).map_err(|e| format!("{file}: {e}"))?;
        let module = syn::Ident::new(&stem, proc_macro2::Span::call_site());
        collect_hook_fragments(&file, &module, parsed, &mut methods);
    }
    let mut forwarders = Vec::new();
    for (name, fragments) in methods {
        forwarders.push(build_forwarder(&name, &fragments)?);
    }
    let tokens = quote::quote!(struct Mod; impl Hooks for Mod { #(#forwarders)* });
    Ok(format!(
        "// The guest's one Hooks object, assembled by horizon_game_discovery::folder_hooks from the\n\
         // `impl <Feature>Hooks` blocks of tests/wire_loopback/*.rs; each hook method has one owner file.\n\
         // `register` is the one method several files may define; they run in file-name order.\n{tokens}\n"
    ))
}

fn collect_hook_fragments(
    file: &str,
    module: &syn::Ident,
    parsed: syn::File,
    methods: &mut BTreeMap<String, Vec<Fragment>>,
) {
    for item in parsed.items {
        let syn::Item::Impl(item) = item else {
            continue;
        };
        let syn::Type::Path(owner) = &*item.self_ty else {
            continue;
        };
        let Some(owner) = owner
            .path
            .get_ident()
            .filter(|owner| item.trait_.is_none() && owner.to_string().ends_with("Hooks"))
        else {
            continue;
        };
        for member in item.items {
            let syn::ImplItem::Fn(method) = member else {
                continue;
            };
            methods
                .entry(method.sig.ident.to_string())
                .or_default()
                .push(Fragment {
                    file: file.to_owned(),
                    owner: quote::quote!(#module::#owner),
                    sig: method.sig,
                });
        }
    }
}

fn build_forwarder(name: &str, fragments: &[Fragment]) -> Result<proc_macro2::TokenStream, String> {
    if fragments.len() > 1 && name != FAN_OUT_HOOK {
        let files: Vec<_> = fragments.iter().map(|f| f.file.as_str()).collect();
        return Err(format!(
            "hook `{name}` is defined in {}: `Hooks` has one method per moment; keep it in one file",
            files.join(" and ")
        ));
    }
    let mut sig = fragments[0].sig.clone();
    let mut arguments = Vec::new();
    for (index, input) in sig.inputs.iter_mut().enumerate() {
        if let syn::FnArg::Typed(typed) = input {
            let argument =
                syn::Ident::new(&format!("argument_{index}"), proc_macro2::Span::call_site());
            *typed.pat = syn::parse_quote!(#argument);
            arguments.push(argument);
        }
    }
    let method = &sig.ident;
    let calls: Vec<_> = fragments
        .iter()
        .map(|f| {
            let owner = &f.owner;
            quote::quote!(#owner::#method(&#owner, #(#arguments),*))
        })
        .collect();
    let body = if fragments.len() == 1 {
        quote::quote!(#(#calls)*)
    } else if matches!(sig.output, syn::ReturnType::Default) {
        quote::quote!(#(#calls;)*)
    } else {
        return Err(format!(
            "hook `{name}` is defined in several files but returns a value"
        ));
    };
    Ok(quote::quote!(#sig { #body }))
}

/// The hand-written sources, in deterministic order; `fire.rs` includes generated dispatch.
pub fn native_hook_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let dir = root.join("crates/horizon-client/src/game/native_hooks");
    let mut paths = fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .map(|entry| entry.map(|entry| entry.path()).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    paths.retain(|path| {
        path.extension().is_some_and(|ext| ext == "rs")
            && path.file_name().is_some_and(|name| name != "fire.rs")
    });
    paths.sort();
    Ok(paths)
}

/// The generated native-hook module list, shared by the compiler and source-only inventories.
pub fn native_hook_modules(root: &Path) -> Result<String, String> {
    let mut modules = String::new();
    for path in native_hook_files(root)? {
        let module = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| format!("{}: invalid native hook module name", path.display()))?;
        if matches!(module, "mod" | "shared") {
            continue;
        }
        syn::parse_str::<syn::Ident>(module).map_err(|e| e.to_string())?;
        let path = fs::canonicalize(&path).map_err(|e| e.to_string())?;
        modules.push_str(&format!("#[path = {path:?}] mod {module};\n"));
    }
    Ok(modules)
}

/// Declare LAN actions in the caller's canonical order (catalog order for generation).
pub fn lan_action_modules(directory: &Path, modules: Vec<String>) -> Result<String, String> {
    let mut declarations = String::new();
    for module in modules.into_iter().chain(std::iter::once("mod".to_owned())) {
        let path = directory.join(format!("{module}.rs"));
        if matches!(module.as_str(), "mod" | "shared") {
            reject_game_impls_in_shared(&module, &path)?;
            continue;
        }
        let absolute = path.canonicalize().map_err(|e| e.to_string())?;
        declarations.push_str(&format!("#[path = {absolute:?}] mod {module};\n"));
    }
    Ok(declarations)
}

fn reject_game_impls_in_shared(module: &str, path: &Path) -> Result<(), String> {
    let source = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let file = syn::parse_file(&source).map_err(|e| e.to_string())?;
    for item in file.items {
        let syn::Item::Impl(item) = item else {
            continue;
        };
        let syn::Type::Path(ty) = &*item.self_ty else {
            continue;
        };
        if ty.path.segments.len() != 1 || ty.path.segments[0].ident != "Game" {
            continue;
        }
        if module == "shared"
            && item.items.iter().all(|member| {
                matches!(member, syn::ImplItem::Fn(method)
                if (method.sig.ident == "vehicle_has_other_viewers"
                    || method.sig.ident.to_string().starts_with("__fnr_"))
                    && method.sig.receiver().is_none())
            })
        {
            continue;
        }
        return Err(format!(
            "{}: put Game methods in an action area",
            path.display()
        ));
    }
    Ok(())
}

/// Hand-written host modules; the generator appends its real generated forwarders separately.
pub fn host_modules(root: &Path) -> Result<String, String> {
    let directory = root.join("crates/horizon-client/src/game/host");
    let mut modules = String::new();
    for stem in ["draw", "services"] {
        let path =
            fs::canonicalize(directory.join(format!("{stem}.rs"))).map_err(|e| e.to_string())?;
        modules.push_str(&format!("#[path = {path:?}] pub(crate) mod {stem};\n"));
    }
    Ok(modules)
}
