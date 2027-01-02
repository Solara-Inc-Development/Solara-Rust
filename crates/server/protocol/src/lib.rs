//! Minecraft: Java Edition 26.4.1 (protocol 779) server-specific wire codecs and proxy forwarding.
//!
//! Core framing, VarInt, NBT, crypto, and shared packet primitives live in `solara-protocol`.

pub mod config_play;
pub mod entities;
pub mod generated_registries;
pub mod survival;
pub mod velocity;

pub use solara_protocol::{
    MINECRAFT_VERSION, PROTOCOL_VERSION, ProtocolError, ProtocolResult, buf, crypto, error, frame,
    generated_packets, nbt, packets, varint,
};
