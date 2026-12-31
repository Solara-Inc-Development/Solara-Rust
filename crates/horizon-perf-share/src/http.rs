//! Shared URL validation, bounded reads, and HTTP client helpers for performance captures.

use std::io::Read;
use std::time::Duration;

use serde::Deserialize;
use url::Url;

pub(crate) const MAX_BYTES: u64 = 64 * 1024 * 1024;
pub(crate) const CONTENT_TYPE: &str = "application/vnd.horizon.perf";
pub(crate) const USER_AGENT: &str = "Solara-Rust/0.1";

#[derive(Debug, Deserialize)]
struct ErrorReply {
    error: ErrorDetail,
}

#[derive(Debug, Deserialize)]
struct ErrorDetail {
    code: String,
    message: String,
}

pub(crate) fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(60))
        .redirects(0)
        .build()
}

/// Validates that `text` is an HTTP or HTTPS URL without embedded credentials.
pub(crate) fn parse_http_url(text: &str) -> Result<Url, String> {
    let url = Url::parse(text).map_err(|e| e.to_string())?;
    if !matches!(url.scheme(), "https" | "http")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("capture URLs must use HTTP or HTTPS without credentials".into());
    }
    Ok(url)
}

/// Reads at most `MAX_BYTES` from `reader`, returning an error if the stream exceeds the cap.
pub(crate) fn read_bounded(reader: impl Read) -> Result<Vec<u8>, String> {
    read_bounded_with_limit(reader, MAX_BYTES)
}

pub(crate) fn limit_exceeded_message(limit: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    if limit > 0 && limit.is_multiple_of(MIB) {
        format!("the capture exceeds {} MiB", limit / MIB)
    } else {
        format!("the capture exceeds {limit} bytes")
    }
}

/// Reads at most `limit` bytes from `reader`, returning an error if the stream exceeds `limit`.
pub(crate) fn read_bounded_with_limit(reader: impl Read, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err(limit_exceeded_message(limit));
    }
    Ok(bytes)
}

/// Opens a file and reads at most `MAX_BYTES`, rejecting oversized regular files before reading.
pub(crate) fn read_bounded_file(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if let Ok(meta) = file.metadata()
        && meta.is_file()
        && meta.len() > MAX_BYTES
    {
        return Err(limit_exceeded_message(MAX_BYTES));
    }
    read_bounded(file)
}

pub(crate) fn response(
    result: Result<ureq::Response, ureq::Error>,
) -> Result<ureq::Response, String> {
    response_status(result).map_err(|(_, message)| message)
}

pub(crate) fn response_status(
    result: Result<ureq::Response, ureq::Error>,
) -> Result<ureq::Response, (Option<u16>, String)> {
    result.map_err(|error| match error {
        ureq::Error::Status(status, response) => {
            let message = match serde_json::from_reader::<_, ErrorReply>(
                response.into_reader().take(16 * 1024),
            ) {
                Ok(reply) => format!(
                    "upload API {status}: {} ({})",
                    reply.error.message, reply.error.code
                ),
                Err(_) => format!("upload API answered HTTP {status}"),
            };
            (Some(status), message)
        }
        other => (None, other.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_http_and_credentialed_urls() {
        assert!(parse_http_url("https://viewer.example/perf").is_ok());
        assert!(parse_http_url("http://127.0.0.1:8080/api").is_ok());
        assert!(parse_http_url("ftp://example.com/file").is_err());
        assert!(parse_http_url("data:text/plain,hi").is_err());
        assert!(parse_http_url("https://user:pass@example.com/api").is_err());
        assert!(parse_http_url("https://user@example.com/api").is_err());
    }

    #[test]
    fn read_bounded_accepts_small_payload() {
        let data = b"hello capture".as_slice();
        assert_eq!(read_bounded(data).unwrap(), data);
    }

    #[test]
    fn read_bounded_with_limit_enforces_exact_boundary() {
        let exact = b"12345".as_slice();
        assert_eq!(read_bounded_with_limit(exact, 5).unwrap(), exact);
        let over = b"123456".as_slice();
        let err = read_bounded_with_limit(over, 5).unwrap_err();
        assert_eq!(err, "the capture exceeds 5 bytes");
        assert_eq!(
            limit_exceeded_message(MAX_BYTES),
            "the capture exceeds 64 MiB"
        );
        assert_eq!(limit_exceeded_message(0), "the capture exceeds 0 bytes");
    }
}
