//! Percent-encoding and URL builders for the Modrinth v2 REST API and site links.

use serde_json::json;

/// Percent-encodes a query value or path segment using RFC 3986 unreserved bytes.
pub fn encode(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let cap = input
        .bytes()
        .fold(0usize, |acc, b| acc + if is_unreserved(b) { 1 } else { 3 });
    let mut out = String::with_capacity(cap);
    for b in input.bytes() {
        if is_unreserved(b) {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

#[inline]
const fn is_unreserved(b: u8) -> bool {
    matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~')
}

/// Extracts a direct `#slug` or `#id` lookup token; returns `None` for ordinary search text or bare `#`.
pub fn parse_named(query: &str) -> Option<&str> {
    query
        .trim()
        .strip_prefix('#')
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

#[inline]
fn strip_trailing_slash(url: &str) -> &str {
    url.trim_end_matches('/')
}

/// Builds a `GET /search` URL with `limit` clamped to Modrinth's `1..=100` bounds.
pub fn search_url(
    api: &str,
    facets: &str,
    index: &str,
    offset: usize,
    limit: usize,
    query: &str,
) -> String {
    let mut url = format!(
        "{}/search?facets={}&index={}&offset={}&limit={}",
        strip_trailing_slash(api),
        encode(facets),
        encode(index),
        offset,
        limit.clamp(1, 100),
    );
    let trimmed = query.trim();
    if !trimmed.is_empty() {
        url.push_str("&query=");
        url.push_str(&encode(trimmed));
    }
    url
}

/// Builds the JSON facet expression for resource-pack search (same group OR'd, distinct groups AND'd).
pub fn resourcepack_facets(selected: &[(&str, &str)]) -> String {
    let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
    for &(group, value) in selected {
        let entry = format!("{group}:{value}");
        if let Some((_, items)) = groups.iter_mut().find(|(g, _)| *g == group) {
            items.push(entry);
        } else {
            groups.push((group, vec![entry]));
        }
    }
    let mut matrix = Vec::with_capacity(groups.len() + 1);
    matrix.push(vec!["project_type:resourcepack".to_owned()]);
    for (_, items) in groups {
        matrix.push(items);
    }
    serde_json::to_string(&matrix).unwrap_or_else(|_| "[[\"project_type:resourcepack\"]]".into())
}

/// Builds a `GET /project/{id_or_slug}` URL.
pub fn project_url(api: &str, id_or_slug: &str) -> String {
    format!(
        "{}/project/{}",
        strip_trailing_slash(api),
        encode(id_or_slug)
    )
}

/// Builds a `GET /projects?ids=[...]` URL.
pub fn projects_url(api: &str, ids: &[String]) -> Option<String> {
    let encoded_ids = serde_json::to_string(ids).ok()?;
    Some(format!(
        "{}/projects?ids={}",
        strip_trailing_slash(api),
        encode(&encoded_ids)
    ))
}

/// Builds a `GET /project/{id_or_slug}/members` URL.
pub fn members_url(api: &str, id_or_slug: &str) -> String {
    format!(
        "{}/project/{}/members",
        strip_trailing_slash(api),
        encode(id_or_slug)
    )
}

/// Builds a `GET /version/{id}` URL.
pub fn version_url(api: &str, id: &str) -> String {
    format!("{}/version/{}", strip_trailing_slash(api), encode(id))
}

/// Builds a `GET /project/{project}/version` URL.
pub fn versions_url(api: &str, project: &str) -> String {
    format!(
        "{}/project/{}/version",
        strip_trailing_slash(api),
        encode(project)
    )
}

/// Builds a `GET /project/{project}/version?game_versions=["..."]` URL.
pub fn versions_for_game_url(api: &str, project: &str, game_version: &str) -> String {
    let filter = serde_json::to_string(&[game_version]).unwrap_or_else(|_| "[]".into());
    format!(
        "{}/project/{}/version?game_versions={}",
        strip_trailing_slash(api),
        encode(project),
        encode(&filter),
    )
}

/// Builds a `POST /version_files` URL.
pub fn version_files_url(api: &str) -> String {
    format!("{}/version_files", strip_trailing_slash(api))
}

/// Builds the JSON payload for `POST /version_files`.
pub fn version_files_body<S: AsRef<str>>(hashes: &[S], algorithm: &str) -> serde_json::Value {
    let list: Vec<&str> = hashes.iter().map(AsRef::as_ref).collect();
    json!({ "hashes": list, "algorithm": algorithm })
}

/// Builds a `GET /tag/category` URL.
pub fn tag_category_url(api: &str) -> String {
    format!("{}/tag/category", strip_trailing_slash(api))
}

/// Builds a `GET /tag/loader` URL.
pub fn tag_loader_url(api: &str) -> String {
    format!("{}/tag/loader", strip_trailing_slash(api))
}

/// Builds a `GET /tag/game_version` URL.
pub fn tag_game_version_url(api: &str) -> String {
    format!("{}/tag/game_version", strip_trailing_slash(api))
}

/// Builds a project's web listing URL (`{site}/{project_type}/{slug}`).
pub fn project_page_url(site: &str, project_type: &str, slug: &str) -> String {
    format!("{}/{project_type}/{slug}", strip_trailing_slash(site))
}
