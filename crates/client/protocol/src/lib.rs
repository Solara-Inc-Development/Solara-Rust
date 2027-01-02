//! Minecraft: Java Edition 26.4.1 (protocol 779) client protocol primitives, online auth,
//! Configuration/Play state handlers, and Server List Ping.

pub mod client;
pub mod config_play;
pub mod crypto;

pub use solara_protocol::{
    MINECRAFT_VERSION, PROTOCOL_VERSION, ProtocolError, ProtocolResult, buf, error, frame,
    generated_packets, nbt, packets, varint,
};
