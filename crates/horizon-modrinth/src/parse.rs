//! Typed JSON parsers and version selection logic for Modrinth v2 API payloads.

use crate::url::{versions_for_game_url, versions_url};
use serde_json::Value;

/// Search hit parsed from `GET /search`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectHit {
    pub id: String,
    pub slug: String,
    pub project_type: Option<String>,
    pub title: Option<String>,
    pub description: String,
    pub author: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
    pub license: String,
}

/// Project record parsed from `GET /project/{id_or_slug}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectRecord {
    pub id: String,
    pub slug: String,
    pub project_type: Option<String>,
    pub title: Option<String>,
    pub description: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
    pub license_id: String,
}

/// File entry attached to a Modrinth version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInfo {
    pub url: String,
    pub filename: String,
    pub size: u64,
    pub sha512: Option<String>,
    pub sha1: Option<String>,
    pub primary: bool,
}

/// Dependency entry attached to a Modrinth version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DependencyInfo {
    pub dependency_type: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    /// True when `version_id` is present, non-null, and not a string.
    pub version_id_invalid: bool,
    pub file_name: Option<String>,
}

/// Version record parsed from `GET /version/{id}` or `GET /project/{id}/version`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionInfo {
    pub id: String,
    pub number: String,
    pub published: String,
    pub status: Option<String>,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub files: Vec<FileInfo>,
    pub dependencies: Vec<DependencyInfo>,
}

/// Extracts all string elements from a JSON array without retaining excess capacity.
pub fn strings(value: &Value) -> Vec<String> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if let Some(s) = item.as_str() {
            out.push(s.to_owned());
        }
    }
    out
}

#[inline]
fn owned_str_or_empty(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

#[inline]
fn non_empty_str(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

#[inline]
fn opt_str(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

/// Extracts `(hits, total_hits)` from a `GET /search` payload.
pub fn parse_search_hits(value: &Value) -> Result<(&[Value], Option<u64>), String> {
    let hits = value
        .get("hits")
        .and_then(Value::as_array)
        .ok_or_else(|| "the reply has no hits".to_owned())?;
    Ok((hits, value.get("total_hits").and_then(Value::as_u64)))
}

/// Parses one search hit; returns `None` when `project_id` is absent or not a string.
pub fn parse_search_hit(hit: &Value) -> Option<ProjectHit> {
    Some(ProjectHit {
        id: hit.get("project_id")?.as_str()?.to_owned(),
        slug: owned_str_or_empty(&hit["slug"]),
        project_type: opt_str(hit.get("project_type")),
        title: opt_str(hit.get("title")),
        description: owned_str_or_empty(&hit["description"]),
        author: owned_str_or_empty(&hit["author"]),
        downloads: hit.get("downloads").and_then(Value::as_u64).unwrap_or(0),
        icon_url: non_empty_str(hit.get("icon_url")),
        license: owned_str_or_empty(&hit["license"]),
    })
}

/// Parses one project object; returns `None` when `id` is absent or not a string.
pub fn parse_project(project: &Value) -> Option<ProjectRecord> {
    Some(ProjectRecord {
        id: project.get("id")?.as_str()?.to_owned(),
        slug: owned_str_or_empty(&project["slug"]),
        project_type: opt_str(project.get("project_type")),
        title: opt_str(project.get("title")),
        description: owned_str_or_empty(&project["description"]),
        downloads: project
            .get("downloads")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        icon_url: non_empty_str(project.get("icon_url")),
        license_id: owned_str_or_empty(&project["license"]["id"]),
    })
}

/// Parses a single version file entry, normalizing SHA digests to lowercase ASCII hex.
pub fn parse_file_info(file: &Value) -> Option<FileInfo> {
    let hashes = file.get("hashes");
    Some(FileInfo {
        url: file.get("url")?.as_str()?.to_owned(),
        filename: file.get("filename")?.as_str()?.to_owned(),
        size: file.get("size").and_then(Value::as_u64).unwrap_or(0),
        sha512: hashes
            .and_then(|h| h.get("sha512"))
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase),
        sha1: hashes
            .and_then(|h| h.get("sha1"))
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase),
        primary: file
            .get("primary")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

/// Parses a full version entry including files and dependencies.
pub fn parse_version(version: &Value) -> Option<VersionInfo> {
    let files_arr = version.get("files")?.as_array()?;
    let mut files = Vec::with_capacity(files_arr.len());
    for entry in files_arr {
        if let Some(info) = parse_file_info(entry) {
            files.push(info);
        }
    }

    let deps_arr = version.get("dependencies").and_then(Value::as_array);
    let mut dependencies = Vec::with_capacity(deps_arr.map_or(0, Vec::len));
    for dep in deps_arr.into_iter().flatten() {
        let raw_ver = dep.get("version_id").unwrap_or(&Value::Null);
        let version_id = opt_str(Some(raw_ver));
        let version_id_invalid = !raw_ver.is_null() && version_id.is_none();
        dependencies.push(DependencyInfo {
            dependency_type: owned_str_or_empty(&dep["dependency_type"]),
            project_id: opt_str(dep.get("project_id")),
            version_id,
            version_id_invalid,
            file_name: opt_str(dep.get("file_name")),
        });
    }

    Some(VersionInfo {
        id: version.get("id")?.as_str()?.to_owned(),
        number: owned_str_or_empty(&version["version_number"]),
        published: owned_str_or_empty(&version["date_published"]),
        status: opt_str(version.get("status")),
        game_versions: strings(&version["game_versions"]),
        loaders: strings(&version["loaders"]),
        files,
        dependencies,
    })
}

/// Returns `true` when `status` is absent or `"listed"`.
pub fn is_listed_version(version: &Value) -> bool {
    version
        .get("status")
        .and_then(Value::as_str)
        .is_none_or(|status| status == "listed")
}

/// Extracts the primary file (or first file if none is marked primary) from a version JSON object.
pub fn extract_version_file(version: &Value) -> Option<FileInfo> {
    let files = version.get("files")?.as_array()?;
    let chosen = files
        .iter()
        .find(|f| f.get("primary").and_then(Value::as_bool) == Some(true))
        .or_else(|| files.first())?;
    parse_file_info(chosen)
}

fn targets_game_version(version: &Value, wanted: &str) -> bool {
    version
        .get("game_versions")
        .and_then(Value::as_array)
        .is_some_and(|list| list.iter().any(|v| v.as_str() == Some(wanted)))
}

/// Selects the primary file of the newest listed version in `body`.
pub fn parse_version_file(body: &str) -> Result<FileInfo, String> {
    parse_version_file_preferring(body, &[])
}

/// Selects the primary file of the newest listed version, prioritizing `preferred_versions` in order.
pub fn parse_version_file_preferring(
    body: &str,
    preferred_versions: &[&str],
) -> Result<FileInfo, String> {
    let decoded: Value = serde_json::from_str(body).map_err(|err| err.to_string())?;
    let versions = decoded
        .as_array()
        .ok_or_else(|| "the reply is not a version list".to_owned())?;

    for preferred in preferred_versions {
        if let Some(found) = versions
            .iter()
            .filter(|v| is_listed_version(v) && targets_game_version(v, preferred))
            .find_map(extract_version_file)
        {
            return Ok(found);
        }
    }

    versions
        .iter()
        .filter(|v| is_listed_version(v))
        .find_map(extract_version_file)
        .ok_or_else(|| "no version of this pack names this game version".into())
}

/// Fetches versions for `game_version` first, falling back to the full version list when the
/// first reply is a JSON array with no usable listed file.
pub fn resolve_version_file(
    api: &str,
    project: &str,
    game_version: &str,
    preferred_fallbacks: &[&str],
    mut fetch: impl FnMut(&str) -> Result<String, String>,
) -> Result<FileInfo, String> {
    let body = fetch(&versions_for_game_url(api, project, game_version))?;
    match parse_version_file(&body) {
        Ok(file) => Ok(file),
        Err(err) => {
            let was_array = serde_json::from_str::<Value>(&body)
                .ok()
                .is_some_and(|v| v.is_array());
            if was_array {
                let all_body = fetch(&versions_url(api, project))?;
                parse_version_file_preferring(&all_body, preferred_fallbacks)
            } else {
                Err(err)
            }
        }
    }
}

/// Parses `(id, display_title)` pairs from a `GET /projects?ids=[...]` response, falling back to `slug`.
pub fn parse_project_titles(projects: &Value) -> Vec<(String, String)> {
    let Some(items) = projects.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(items.len());
    for proj in items {
        let id = owned_str_or_empty(&proj["id"]);
        if id.is_empty() {
            continue;
        }
        let Some(title) =
            non_empty_str(proj.get("title")).or_else(|| non_empty_str(proj.get("slug")))
        else {
            continue;
        };
        out.push((id, title));
    }
    out
}

/// Parses `(id, icon_url)` pairs from a `GET /projects?ids=[...]` response.
pub fn parse_project_icons(projects: &Value) -> Vec<(String, String)> {
    let Some(items) = projects.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(items.len());
    for proj in items {
        let id = owned_str_or_empty(&proj["id"]);
        if id.is_empty() {
            continue;
        }
        if let Some(icon) = non_empty_str(proj.get("icon_url")) {
            out.push((id, icon));
        }
    }
    out
}

/// Parses team usernames from `GET /project/{id}/members`, ordering owners before other roles and
/// sorting alphabetically within each group.
pub fn parse_member_authors(members: &Value) -> Vec<String> {
    let Some(items) = members.as_array() else {
        return Vec::new();
    };
    let mut ranked: Vec<(bool, String)> = items
        .iter()
        .filter_map(|member| {
            let username = member["user"]["username"].as_str()?.to_owned();
            let non_owner = member["role"].as_str() != Some("Owner");
            Some((non_owner, username))
        })
        .collect();
    ranked.sort();
    ranked.into_iter().map(|(_, name)| name).collect()
}
