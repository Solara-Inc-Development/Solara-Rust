//! Transport-agnostic Modrinth v2 REST API URL builders and JSON parsers.
//!
//! Callers supply API/site base URLs (centralized in `horizon-addresses`) and execute HTTP
//! requests using their own transport and download policy.
#![forbid(unsafe_code)]

mod parse;
mod url;

pub use parse::{
    DependencyInfo, FileInfo, ProjectHit, ProjectRecord, VersionInfo, extract_version_file,
    is_listed_version, parse_file_info, parse_member_authors, parse_project, parse_project_icons,
    parse_project_titles, parse_search_hit, parse_search_hits, parse_version, parse_version_file,
    parse_version_file_preferring, resolve_version_file, strings,
};
pub use url::{
    encode, members_url, parse_named, project_page_url, project_url, projects_url,
    resourcepack_facets, search_url, tag_category_url, tag_game_version_url, tag_loader_url,
    version_files_body, version_files_url, version_url, versions_for_game_url, versions_url,
};

/// Solara-Rust facade for Modrinth v2 URL building and response parsing.
pub mod solara_modrinth {
    pub use super::{
        DependencyInfo, FileInfo, ProjectHit, ProjectRecord, VersionInfo, encode,
        extract_version_file, is_listed_version, members_url, parse_member_authors, parse_named,
        parse_project, parse_project_icons, parse_project_titles, parse_search_hit,
        parse_search_hits, parse_version, parse_version_file, parse_version_file_preferring,
        project_page_url, project_url, projects_url, resolve_version_file, resourcepack_facets,
        search_url, strings, tag_category_url, tag_game_version_url, tag_loader_url,
        version_files_body, version_files_url, version_url, versions_for_game_url, versions_url,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TEST_API: &str = "https://modrinth.example/v2";
    const TEST_SITE: &str = "https://modrinth.example";

    #[test]
    fn encodes_reserved_and_keeps_unreserved_bytes() {
        assert_eq!(encode("abc-123_4.5~6"), "abc-123_4.5~6");
        assert_eq!(encode("a&b=c ../x"), "a%26b%3Dc%20..%2Fx");
        assert_eq!(encode("[\"26.4\"]"), "%5B%2226.4%22%5D");
        assert_eq!(encode("café"), "caf%C3%A9");
    }

    #[test]
    fn parses_named_queries() {
        assert_eq!(parse_named("#pvc-plus"), Some("pvc-plus"));
        assert_eq!(parse_named("  #  oKsOeGEg  "), Some("oKsOeGEg"));
        assert_eq!(parse_named("#"), None);
        assert_eq!(parse_named(" # "), None);
        assert_eq!(parse_named("pvc-plus"), None);
        assert_eq!(parse_named(""), None);
    }

    #[test]
    fn builds_api_and_site_urls() {
        assert_eq!(
            search_url(
                "https://modrinth.example/v2/",
                r#"[["a"]]"#,
                "downloads",
                20,
                999,
                " blue "
            ),
            "https://modrinth.example/v2/search?facets=%5B%5B%22a%22%5D%5D&index=downloads&offset=20&limit=100&query=blue"
        );
        assert!(
            !search_url(TEST_API, "[]", "relevance", 0, 0, "  ").contains("&query="),
            "empty query omits query parameter"
        );
        assert!(search_url(TEST_API, "[]", "relevance", 0, 0, "").ends_with("&limit=1"));
        assert_eq!(
            project_url(TEST_API, "../search?a"),
            "https://modrinth.example/v2/project/..%2Fsearch%3Fa"
        );
        assert_eq!(
            members_url(TEST_API, "abc"),
            "https://modrinth.example/v2/project/abc/members"
        );
        assert_eq!(
            version_url(TEST_API, "v1"),
            "https://modrinth.example/v2/version/v1"
        );
        assert_eq!(
            versions_for_game_url(TEST_API, "abc", "26.4"),
            "https://modrinth.example/v2/project/abc/version?game_versions=%5B%2226.4%22%5D"
        );
        assert_eq!(
            projects_url(TEST_API, &["a".into(), "b".into()]).as_deref(),
            Some("https://modrinth.example/v2/projects?ids=%5B%22a%22%2C%22b%22%5D")
        );
        assert_eq!(
            version_files_url(TEST_API),
            "https://modrinth.example/v2/version_files"
        );
        assert_eq!(
            tag_category_url(TEST_API),
            "https://modrinth.example/v2/tag/category"
        );
        assert_eq!(
            tag_loader_url(TEST_API),
            "https://modrinth.example/v2/tag/loader"
        );
        assert_eq!(
            tag_game_version_url(TEST_API),
            "https://modrinth.example/v2/tag/game_version"
        );
        assert_eq!(
            project_page_url(TEST_SITE, "datapack", "terralith"),
            "https://modrinth.example/datapack/terralith"
        );
        assert_eq!(
            version_files_body(&["aa", "bb"], "sha512"),
            json!({"hashes": ["aa", "bb"], "algorithm": "sha512"})
        );
    }

    #[test]
    fn groups_resourcepack_facets_by_or_and_and() {
        assert_eq!(
            resourcepack_facets(&[]),
            r#"[["project_type:resourcepack"]]"#
        );
        assert_eq!(
            resourcepack_facets(&[("resolutions", "16x"), ("resolutions", "32x")]),
            r#"[["project_type:resourcepack"],["resolutions:16x","resolutions:32x"]]"#
        );
        assert_eq!(
            resourcepack_facets(&[("categories", "realistic"), ("resolutions", "16x")]),
            r#"[["project_type:resourcepack"],["categories:realistic"],["resolutions:16x"]]"#
        );
    }

    #[test]
    fn parses_hits_projects_versions_and_members() {
        let search = json!({
            "total_hits": 2,
            "hits": [
                {
                    "project_id": "aa",
                    "slug": "blue",
                    "project_type": "resourcepack",
                    "title": "Blue",
                    "description": "d",
                    "author": "alice",
                    "downloads": 12,
                    "icon_url": "https://img.example/blue.png",
                    "license": "MIT"
                },
                {"title": "missing id"}
            ]
        });
        let (hits, total) = parse_search_hits(&search).unwrap();
        assert_eq!((hits.len(), total), (2, Some(2)));
        let hit = parse_search_hit(&hits[0]).unwrap();
        assert_eq!(hit.id, "aa");
        assert_eq!(hit.title.as_deref(), Some("Blue"));
        assert_eq!(hit.author, "alice");
        assert_eq!(hit.license, "MIT");
        assert!(parse_search_hit(&hits[1]).is_none());
        assert!(parse_search_hits(&json!({})).is_err());

        let project = parse_project(&json!({
            "id": "p1",
            "slug": "pack",
            "project_type": "resourcepack",
            "title": "Pack",
            "description": "desc",
            "downloads": 5,
            "icon_url": "",
            "license": {"id": "CC0-1.0"}
        }))
        .unwrap();
        assert_eq!(project.id, "p1");
        assert_eq!(project.icon_url, None);
        assert_eq!(project.license_id, "CC0-1.0");

        let version = parse_version(&json!({
            "id": "v1",
            "version_number": "1.0",
            "date_published": "2026-01-01T00:00:00Z",
            "status": "listed",
            "game_versions": ["26.4"],
            "loaders": ["minecraft"],
            "files": [
                {
                    "url": "https://cdn.example/p.zip",
                    "filename": "p.zip",
                    "size": 42,
                    "primary": true,
                    "hashes": {"sha512": "AB12", "sha1": "CD34"}
                }
            ],
            "dependencies": [
                {"dependency_type": "required", "project_id": "dep", "version_id": 123}
            ]
        }))
        .unwrap();
        assert_eq!(version.files[0].sha512.as_deref(), Some("ab12"));
        assert_eq!(version.files[0].sha1.as_deref(), Some("cd34"));
        assert!(version.dependencies[0].version_id_invalid);

        assert_eq!(
            parse_member_authors(&json!([
                {"role": "Member", "user": {"username": "zoe"}},
                {"role": "Owner", "user": {"username": "bob"}},
                {"role": "Member", "user": {"username": "amy"}}
            ])),
            vec!["bob", "amy", "zoe"]
        );
        assert_eq!(
            parse_project_titles(&json!([
                {"id": "1", "title": "First", "slug": "first"},
                {"id": "2", "title": "", "slug": "second"},
                {"id": "", "title": "Ignored"}
            ])),
            vec![("1".into(), "First".into()), ("2".into(), "second".into())]
        );
        assert_eq!(
            parse_project_icons(&json!([
                {"id": "1", "icon_url": "https://img.example/1.png"},
                {"id": "2", "icon_url": ""},
                {"id": "3"}
            ])),
            vec![("1".into(), "https://img.example/1.png".into())]
        );
    }

    #[test]
    fn primary_file_wins_and_falls_back_to_first_when_unmarked() {
        let body = json!([
            {
                "files": [
                    {"url": "https://cdn.example/x.txt", "filename": "x.txt", "primary": false},
                    {
                        "url": "https://cdn.example/p.zip",
                        "filename": "p.zip",
                        "primary": true,
                        "hashes": {"sha1": "ABC"}
                    }
                ]
            },
            {
                "files": [
                    {"url": "https://cdn.example/old.zip", "filename": "old.zip", "primary": true}
                ]
            }
        ])
        .to_string();
        let file = parse_version_file(&body).unwrap();
        assert_eq!(
            (file.url.as_str(), file.filename.as_str()),
            ("https://cdn.example/p.zip", "p.zip")
        );
        assert_eq!(file.sha1.as_deref(), Some("abc"));

        let unmarked = json!([
            {"files": [{"url": "https://cdn.example/a.zip", "filename": "a.zip"}]}
        ])
        .to_string();
        assert_eq!(parse_version_file(&unmarked).unwrap().filename, "a.zip");
        assert!(parse_version_file("[]").is_err());
        assert!(parse_version_file("{}").is_err());
    }

    #[test]
    fn filters_unlisted_and_archived_versions_and_resolves_fallback() {
        let ver = |name: &str, status: &str, game: &str| {
            json!({
                "status": status,
                "game_versions": [game],
                "files": [{"url": format!("https://cdn.example/{name}"), "filename": name}]
            })
        };
        let body = json!([
            ver("arch.zip", "archived", "26.4"),
            ver("unlisted.zip", "unlisted", "26.4"),
            ver("ok.zip", "listed", "26.3")
        ])
        .to_string();
        for preferred in [&[][..], &["26.4"][..], &["26.3"][..]] {
            assert_eq!(
                parse_version_file_preferring(&body, preferred)
                    .unwrap()
                    .filename,
                "ok.zip",
                "{preferred:?}"
            );
        }
        assert!(
            parse_version_file(&json!([ver("arch.zip", "archived", "26.4")]).to_string()).is_err()
        );

        let mut exact_calls = Vec::new();
        let exact = resolve_version_file(TEST_API, "abc", "26.4", &["26.3"], |url| {
            exact_calls.push(url.to_owned());
            Ok(json!([ver("exact.zip", "listed", "26.4")]).to_string())
        })
        .unwrap();
        assert_eq!(exact.filename, "exact.zip");
        assert_eq!(
            exact_calls,
            vec![versions_for_game_url(TEST_API, "abc", "26.4")]
        );

        let mut err_calls = 0;
        let err = resolve_version_file(TEST_API, "abc", "26.4", &["26.3"], |_| {
            err_calls += 1;
            Err("HTTP 503".into())
        })
        .unwrap_err();
        assert_eq!(err, "HTTP 503");
        assert_eq!(err_calls, 1);

        let mut calls = Vec::new();
        let picked = resolve_version_file(TEST_API, "abc", "26.4", &["26.3"], |url| {
            calls.push(url.to_owned());
            if url.contains("game_versions=") {
                Ok("[]".into())
            } else {
                Ok(json!([
                    ver("future.zip", "listed", "26.5"),
                    ver("old.zip", "listed", "1.21.1"),
                    ver("compat.zip", "listed", "26.3")
                ])
                .to_string())
            }
        })
        .unwrap();
        assert_eq!(picked.filename, "compat.zip");
        assert_eq!(
            calls,
            vec![
                versions_for_game_url(TEST_API, "abc", "26.4"),
                versions_url(TEST_API, "abc"),
            ]
        );
    }

    #[test]
    fn non_array_inputs_return_empty_collections() {
        assert!(strings(&json!({"not": "array"})).is_empty());
        assert!(parse_project_titles(&json!(null)).is_empty());
        assert!(parse_project_icons(&json!("bad")).is_empty());
        assert!(parse_member_authors(&json!(42)).is_empty());
    }
}
