//! Shared MC `26.3` Resource Pack Push/Pop/Response codecs & URL/SHA-1 safety validators.
//! Matches Config (`0x08`/`0x09`/`0x06`) and Play (`0x51`/`0x52`/`0x32`) wire layouts.

use crate::buf::{PacketReader, PacketWriter};
use crate::error::ProtocolResult;
use uuid::Uuid;

pub const MAX_PACK_URL_LEN: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ResourcePackStatus {
    SuccessfullyLoaded = 0,
    Declined = 1,
    FailedDownload = 2,
    Accepted = 3,
    Downloaded = 4,
    InvalidUrl = 5,
    FailedReload = 6,
    Discarded = 7,
}

impl ResourcePackStatus {
    pub const fn from_id(id: i32) -> Option<Self> {
        match id {
            0 => Some(Self::SuccessfullyLoaded),
            1 => Some(Self::Declined),
            2 => Some(Self::FailedDownload),
            3 => Some(Self::Accepted),
            4 => Some(Self::Downloaded),
            5 => Some(Self::InvalidUrl),
            6 => Some(Self::FailedReload),
            7 => Some(Self::Discarded),
            _ => None,
        }
    }
}

/// Validates a remote server resource pack URL (`http://` or `https://` only, no control chars).
pub fn is_safe_resource_pack_url(url: &str) -> bool {
    if url.is_empty() || url.len() > MAX_PACK_URL_LEN {
        return false;
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    url.starts_with("https://") || url.starts_with("http://")
}

/// Validates an optional 40-character lowercase/uppercase SHA-1 hex digest.
pub fn is_valid_sha1_hex(hash: &str) -> bool {
    hash.is_empty() || (hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourcePackPush {
    pub uuid: Uuid,
    pub url: String,
    pub sha1_hex: String,
    pub required: bool,
    pub prompt: Option<String>,
}

impl ResourcePackPush {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_uuid(self.uuid);
        w.write_string(&self.url);
        w.write_string(&self.sha1_hex);
        w.write_bool(self.required);
        match &self.prompt {
            Some(msg) => {
                w.write_bool(true);
                w.write_string(msg);
            }
            None => w.write_bool(false),
        }
        w.into_inner()
    }

    pub fn decode(bytes: &[u8]) -> ProtocolResult<Self> {
        let mut r = PacketReader::new(bytes);
        let uuid = r.read_uuid()?;
        let url = r.read_string(MAX_PACK_URL_LEN)?;
        let sha1_hex = r.read_string(64)?;
        let required = r.read_bool()?;
        let prompt = if r.read_bool()? {
            Some(r.read_string(1024)?)
        } else {
            None
        };
        Ok(Self {
            uuid,
            url,
            sha1_hex,
            required,
            prompt,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourcePackResponse {
    pub uuid: Uuid,
    pub status: ResourcePackStatus,
}

impl ResourcePackResponse {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_uuid(self.uuid);
        w.write_varint(self.status as i32);
        w.into_inner()
    }

    pub fn decode(bytes: &[u8]) -> ProtocolResult<Self> {
        let mut r = PacketReader::new(bytes);
        let uuid = r.read_uuid()?;
        let raw = r.read_varint()?;
        let status = ResourcePackStatus::from_id(raw).unwrap_or(ResourcePackStatus::FailedDownload);
        Ok(Self { uuid, status })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase36_resource_pack_codecs_and_url_safety_work() {
        assert!(is_safe_resource_pack_url("https://example.com/pack.zip"));
        assert!(is_safe_resource_pack_url("http://127.0.0.1/pack.zip"));
        assert!(!is_safe_resource_pack_url("file:///etc/passwd"));
        assert!(!is_safe_resource_pack_url("javascript:alert(1)"));
        assert!(is_valid_sha1_hex(
            "0123456789abcdef0123456789abcdef01234567"
        ));
        assert!(!is_valid_sha1_hex("xyz"));

        let push = ResourcePackPush {
            uuid: Uuid::new_v4(),
            url: "https://example.com/solara.zip".into(),
            sha1_hex: "0123456789abcdef0123456789abcdef01234567".into(),
            required: true,
            prompt: Some("Please accept the pack.".into()),
        };
        let decoded = ResourcePackPush::decode(&push.encode()).expect("decode push");
        assert_eq!(decoded, push);

        let resp = ResourcePackResponse {
            uuid: push.uuid,
            status: ResourcePackStatus::SuccessfullyLoaded,
        };
        let dec_resp = ResourcePackResponse::decode(&resp.encode()).expect("decode resp");
        assert_eq!(dec_resp, resp);
    }
}
