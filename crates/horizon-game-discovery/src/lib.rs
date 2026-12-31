//! Directory-derived game module declarations.
#![forbid(unsafe_code)]

use std::{fs, path::Path};

mod declarations;
pub mod exports;
mod hooks;

pub use declarations::{declarations, folder_modules};
pub use hooks::{
    folder_hooks, host_modules, lan_action_modules, native_hook_files, native_hook_modules,
};

/// Solara-Rust's directory-derived game module discovery facade.
pub mod solara_game_discovery {
    pub use super::{
        declarations, exports, folder_hooks, folder_modules, host_modules, lan_action_modules,
        module_files, native_hook_files, native_hook_modules,
    };
}

/// Sorted source module stems, using the same validation as directory-derived declarations.
pub fn module_files(directory: &Path) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(directory).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            let stem = path
                .file_stem()
                .ok_or_else(|| format!("{}: missing file stem", path.display()))?;
            let name = stem.to_string_lossy().into_owned();
            if name != "mod" {
                syn::parse_str::<syn::Ident>(&name).map_err(|_| {
                    format!("{}: the file name is not a Rust identifier", path.display())
                })?;
                names.push(name);
            }
        }
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!("{name}-{}-{id}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self(root)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn hook_folder(name: &str, files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new(name);
        for (file, text) in files {
            fs::write(dir.0.join(file), text).unwrap();
        }
        dir
    }

    #[test]
    fn folder_hooks_forward_each_method_to_its_file_and_fan_out_register_in_file_order() {
        let root = hook_folder(
            "folder-hooks",
            &[
                (
                    "b.rs",
                    "pub(super) struct BHooks;\nimpl BHooks {\n pub(super) fn register(&self, r: &mut dyn Registrar) {}\n pub(super) fn toss(&self, _: &dyn Host, e: &mut Event<'_>) -> Flow { Flow::Cancel }\n}\n",
                ),
                (
                    "a.rs",
                    "pub(super) struct AHooks;\nimpl AHooks { fn register(&self, r: &mut dyn Registrar) {} }\nimpl Other for AHooks { fn toss(&self) {} }\nimpl Hooks for AHooks { fn ignored(&self) {} }\n",
                ),
                (
                    "c.rs",
                    "struct Native;\nimpl Hooks for Native { fn toss(&self) {} }",
                ),
                ("d.txt", "impl Hooks for Nope { fn toss(&self) {} }"),
            ],
        );
        let code = folder_hooks(&root.0).unwrap();
        let normalized: String = code.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(normalized.contains("struct Mod ; impl Hooks for Mod {"));
        assert!(normalized.contains(
            "fn toss (& self , argument_1 : & dyn Host , argument_2 : & mut Event < '_ >) -> Flow { b :: BHooks :: toss (& b :: BHooks , argument_1 , argument_2) }"
        ));
        let a = normalized.find("a :: AHooks :: register").unwrap();
        let b = normalized.find("b :: BHooks :: register").unwrap();
        assert!(a < b);
        assert!(!normalized.contains("Nope") && !normalized.contains("Native"));
    }

    #[test]
    fn folder_hooks_name_both_files_of_a_method_defined_twice() {
        let root = hook_folder(
            "folder-hooks-clash",
            &[
                (
                    "one.rs",
                    "struct OneHooks;\nimpl OneHooks { fn toss(&self) {} }",
                ),
                (
                    "two.rs",
                    "struct TwoHooks;\nimpl TwoHooks { fn toss(&self) {} }",
                ),
            ],
        );
        let error = folder_hooks(&root.0).unwrap_err();
        assert!(
            error.contains("`toss`") && error.contains("one.rs and two.rs"),
            "{error}"
        );
    }

    #[test]
    fn folder_hooks_refuse_fan_out_register_with_return_value() {
        let root = hook_folder(
            "folder-hooks-ret",
            &[
                (
                    "one.rs",
                    "struct OneHooks;\nimpl OneHooks { fn register(&self) -> bool { true } }",
                ),
                (
                    "two.rs",
                    "struct TwoHooks;\nimpl TwoHooks { fn register(&self) -> bool { false } }",
                ),
            ],
        );
        let error = folder_hooks(&root.0).unwrap_err();
        assert!(error.contains("returns a value"), "{error}");
    }

    #[test]
    fn generic_headers_and_explicit_roots_preserve_the_module_contract() {
        let dir = TempDir::new("engine-discovery");
        let root = &dir.0;
        let area = root.join("runtime");
        fs::create_dir_all(&area).unwrap();
        fs::write(area.join(".game-area"), "").unwrap();
        fs::write(root.join("separate.rs"), "").unwrap();
        fs::write(
            area.join("service.rs"),
            "// game-module-cfg: all(feature = \"network\", not(test))\n\
             // game-module-name: transport\n\
             // game-module-visibility: pub(crate)\n",
        )
        .unwrap();
        fs::write(area.join("probe_tests.rs"), "").unwrap();
        fs::write(area.join("shared_tests.rs"), "// game-module-cfg: always\n").unwrap();
        let code = declarations(root, &["separate"]).unwrap();
        assert!(code.contains("#[cfg(all(feature = \"network\", not(test)))]"));
        assert!(code.contains("pub(crate) mod transport;"));
        let parsed = syn::parse_file(&code).unwrap();
        let attributes: Vec<_> = parsed
            .items
            .iter()
            .map(|item| match item {
                syn::Item::Mod(item) => (
                    item.ident.to_string(),
                    item.attrs.iter().any(|attr| attr.path().is_ident("cfg")),
                ),
                _ => panic!("unexpected item"),
            })
            .collect();
        assert_eq!(
            attributes,
            [
                ("probe_tests".into(), true),
                ("transport".into(), true),
                ("shared_tests".into(), false)
            ]
        );
        assert!(declarations(root, &[]).unwrap_err().contains("area folder"));
        fs::write(area.join("service.rs"), "// game-module-cfg: !\n").unwrap();
        assert!(
            declarations(root, &["separate"])
                .unwrap_err()
                .contains("invalid game module cfg")
        );
        fs::write(
            area.join("service.rs"),
            "// game-module-visibility: pub(super)\n",
        )
        .unwrap();
        assert!(
            declarations(root, &["separate"])
                .unwrap_err()
                .contains("invalid game module visibility")
        );
    }

    #[test]
    fn declarations_refuse_missing_area_marker_and_duplicate_module() {
        let dir = TempDir::new("engine-discovery-dup");
        let root = &dir.0;
        let unmarked = root.join("unmarked");
        fs::create_dir_all(&unmarked).unwrap();
        assert!(
            declarations(root, &[])
                .unwrap_err()
                .contains("missing .game-area")
        );

        fs::write(unmarked.join(".game-area"), "").unwrap();
        fs::write(unmarked.join("dup.rs"), "").unwrap();
        let other = root.join("other");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join(".game-area"), "").unwrap();
        fs::write(other.join("dup.rs"), "").unwrap();
        assert!(
            declarations(root, &[])
                .unwrap_err()
                .contains("duplicate game module dup")
        );
    }

    #[test]
    fn declarations_refuse_duplicate_logical_module_name() {
        let dir = TempDir::new("engine-discovery-logical-dup");
        let root = &dir.0;
        let first = root.join("first");
        let second = root.join("second");
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        fs::write(first.join(".game-area"), "").unwrap();
        fs::write(second.join(".game-area"), "").unwrap();
        fs::write(first.join("alpha.rs"), "// game-module-name: shared\n").unwrap();
        fs::write(second.join("beta.rs"), "// game-module-name: shared\n").unwrap();
        let error = declarations(root, &[]).unwrap_err();
        assert!(error.contains("duplicate game module shared"), "{error}");
    }

    #[test]
    fn declarations_allow_complementary_cfg_pair_and_reject_third() {
        let dir = TempDir::new("engine-discovery-cfg-pair");
        let root = &dir.0;
        let area = root.join("network");
        fs::create_dir_all(&area).unwrap();
        fs::write(area.join(".game-area"), "").unwrap();
        fs::write(
            area.join("friends.rs"),
            "// game-module-cfg: feature = \"friends\"\n",
        )
        .unwrap();
        fs::write(
            area.join("friends_off.rs"),
            "// game-module-cfg: not(feature = \"friends\")\n// game-module-name: friends\n",
        )
        .unwrap();
        let code = declarations(root, &[]).unwrap();
        assert!(code.contains("#[cfg(feature = \"friends\")]"));
        assert!(code.contains("#[cfg(not(feature = \"friends\"))]"));
        assert_eq!(code.matches("mod friends;").count(), 2);

        fs::write(
            area.join("friends_third.rs"),
            "// game-module-cfg: feature = \"friends\"\n// game-module-name: friends\n",
        )
        .unwrap();
        let error = declarations(root, &[]).unwrap_err();
        assert!(error.contains("duplicate game module friends"), "{error}");
    }

    #[test]
    fn folder_modules_declare_each_file_in_name_order_and_refuse_what_they_cannot_declare() {
        let dir = TempDir::new("folder-modules");
        let root = &dir.0;
        fs::write(root.join("zebra.rs"), "").unwrap();
        fs::write(root.join("apple.rs"), "").unwrap();
        fs::write(root.join("notes.txt"), "").unwrap();
        let absolute = root.canonicalize().unwrap();
        assert_eq!(
            folder_modules(root).unwrap(),
            format!(
                "#[path = {:?}]\nmod apple;\n#[path = {:?}]\nmod zebra;\n",
                absolute.join("apple.rs").to_string_lossy(),
                absolute.join("zebra.rs").to_string_lossy()
            )
        );
        for refused in ["loot-tags.rs", "mod.rs", "nested"] {
            let path = root.join(refused);
            if refused == "nested" {
                fs::create_dir(&path).unwrap();
            } else {
                fs::write(&path, "").unwrap();
            }
            let error = folder_modules(root).unwrap_err();
            assert!(error.contains(refused), "{error}");
            if refused == "nested" {
                fs::remove_dir(&path).unwrap();
            } else {
                fs::remove_file(&path).unwrap();
            }
        }
    }
}
