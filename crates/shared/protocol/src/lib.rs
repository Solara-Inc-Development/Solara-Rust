//! Shared Minecraft: Java Edition 26.3 (protocol 777) wire primitives, framing,
//! NBT codecs, AES-128-CFB8 transport crypto, and core handshake/status/login packets.
//!
//! All decoders enforce strict length and depth bounds and never panic on untrusted input.

pub mod buf;
pub mod crypto;
pub mod error;
pub mod frame;
pub mod generated_packets;
pub mod nbt;
pub mod packets;
pub mod resource_pack;
pub mod varint;

pub use error::{ProtocolError, ProtocolResult};
pub use resource_pack::{
    ResourcePackPush, ResourcePackResponse, ResourcePackStatus, is_safe_resource_pack_url,
    is_valid_sha1_hex,
};

/// Targeted Minecraft: Java Edition version name.
pub const MINECRAFT_VERSION: &str = "26.3";

/// Targeted Minecraft: Java Edition protocol number (26.3 "Wilderness Bound").
pub const PROTOCOL_VERSION: i32 = 777;
