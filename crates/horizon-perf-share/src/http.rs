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
    let mut bytes = Vec::new();
    reader
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("the capture exceeds 64 MiB".into());
    }
    Ok(bytes)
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
}
